//! Owns the media sessions on one thread. Windows raises its events on pool
//! threads; they only leave a note here about what to read again.

use std::{
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::Result;
use async_channel as channel;
use gpui_kit::RenderImage;
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        MediaPlaybackAutoRepeatMode as RepeatMode,
    },
};

use super::{Command, NowPlaying, Repeat, Snapshot, Source, Timeline, Toggle, Track, artwork};
use crate::platform::{
    apple_music, sound, system,
    winrt::{join_apartment, wait},
};

/// Songs begin with a short silence, about 0.1 s in most.
const HEARD_SPREAD: Duration = Duration::from_millis(100);
/// How long a song may take to load.
const LISTEN: Duration = Duration::from_secs(4);
const TIMEOUT: Duration = Duration::from_secs(2);
/// Seconds between the `WinRT` epoch (1601) and the Unix epoch.
const EPOCH_GAP: u64 = 11_644_473_600;

enum Message {
    SessionsChanged,
    MediaChanged,
    PlaybackChanged,
    Command(Command),
    /// The song that is playing was heard to start, or go on, at a position.
    Heard {
        track: Track,
        at: Instant,
        position: Duration,
    },
    Hide(Vec<String>),
    Prefer(Option<String>),
}

/// Handle to the media thread.
#[derive(Clone)]
pub struct Service {
    messages: mpsc::Sender<Message>,
}

impl Service {
    /// Starts the thread. It sends a [`Snapshot`] now and after every change,
    /// and stops when the receiver is dropped.
    pub fn start(hidden: Vec<String>) -> (Self, channel::Receiver<Snapshot>) {
        let (messages, inbox) = mpsc::channel();
        let (snapshots, receiver) = channel::unbounded();
        let service = Self {
            messages: messages.clone(),
        };
        thread::Builder::new()
            .name("media".into())
            .spawn(move || {
                // Without media sessions the widget still shows its idle state.
                if let Err(error) = run(hidden, messages, &inbox, &snapshots) {
                    system::log(&format!("media service stopped: {error:#}"));
                }
            })
            .expect("the OS can start a thread");
        (service, receiver)
    }

    pub fn send(&self, command: Command) {
        self.post(Message::Command(command));
    }

    pub fn hide(&self, sources: Vec<String>) {
        self.post(Message::Hide(sources));
    }

    /// Sticks to one source while it exists. `None` follows whatever plays.
    pub fn prefer(&self, source: Option<String>) {
        self.post(Message::Prefer(source));
    }

    fn post(&self, message: Message) {
        // Fails only after the thread stopped, when nothing can be controlled.
        let _ = self.messages.send(message);
    }
}

fn run(
    hidden: Vec<String>,
    messages: mpsc::Sender<Message>,
    inbox: &mpsc::Receiver<Message>,
    snapshots: &channel::Sender<Snapshot>,
) -> Result<()> {
    join_apartment()?;
    let manager = wait(&Manager::RequestAsync()?, TIMEOUT)?;
    let notify = messages.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = notify.send(Message::SessionsChanged);
        Ok(())
    }))?;
    let notify = messages.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = notify.send(Message::PlaybackChanged);
        Ok(())
    }))?;

    let mut state = State {
        manager,
        messages,
        hidden,
        preferred: None,
        watched: Vec::new(),
        media: None,
        clock: None,
        exact_sources: Vec::new(),
    };
    state.watch_sessions();
    loop {
        if snapshots.send_blocking(state.snapshot()).is_err() {
            return Ok(());
        }
        let Ok(first) = inbox.recv() else {
            return Ok(());
        };
        // A track change raises a burst of events. Answer it with one read.
        state.handle(first);
        while let Ok(message) = inbox.recv_timeout(Duration::from_millis(30)) {
            state.handle(message);
        }
    }
}

struct State {
    manager: Manager,
    messages: mpsc::Sender<Message>,
    hidden: Vec<String>,
    preferred: Option<String>,
    watched: Vec<Watched>,
    /// The last track read, so timeline updates don't decode its art again.
    media: Option<Media>,
    clock: Option<Clock>,
    /// Sources that have reported a fraction of a second, so don't cut it.
    exact_sources: Vec<String>,
}

/// The last timeline, with what it was worked out from.
struct Clock {
    track: Track,
    report: Report,
    timeline: Timeline,
}

struct Media {
    source: String,
    track: Track,
    artwork: Option<Arc<RenderImage>>,
    stale: bool,
}

impl State {
    fn handle(&mut self, message: Message) {
        match message {
            Message::SessionsChanged => self.watch_sessions(),
            Message::MediaChanged => {
                if let Some(media) = &mut self.media {
                    media.stale = true;
                }
            }
            Message::PlaybackChanged => {}
            Message::Hide(sources) => self.hidden = sources,
            Message::Prefer(source) => self.preferred = source,
            Message::Heard {
                track,
                at,
                position,
            } => {
                // Reports run behind, so they get there later.
                let at = at + apple_music::REPORT_LAG;
                if let Some(clock) = &mut self.clock
                    && clock.track == track
                    && clock.timeline.rate > 0.
                    // A song whose reports have moved on was heard too late.
                    && (!position.is_zero() || clock.report.position == 0)
                {
                    clock.timeline = Timeline {
                        // Zero would mean that the song is still loading.
                        position: position.max(Duration::from_millis(1)),
                        spread: HEARD_SPREAD,
                        reported_at: at,
                        ..clock.timeline
                    };
                }
            }
            Message::Command(command) => {
                let Some(watched) = self.active() else {
                    return;
                };
                let result = match command {
                    Command::Seek(position) if apple_music::is_app(&watched.source.id) => {
                        if let Some(clock) = &self.clock {
                            self.listen(clock.track.clone(), position);
                        }
                        apple_music::seek(position)
                    }
                    _ => execute(&watched.session, command).map_err(Into::into),
                };
                if let Err(error) = result {
                    system::log(&format!("{command:?} failed: {error:#}"));
                }
            }
        }
    }

    fn watch_sessions(&mut self) {
        let sessions = self
            .manager
            .GetSessions()
            .map(|list| list.into_iter().collect());
        let sessions: Vec<Session> = sessions.unwrap_or_default();
        let known = std::mem::take(&mut self.watched);
        self.watched = sessions
            .into_iter()
            .filter_map(|session| Watched::new(session, &known, &self.messages).ok())
            .collect();
        if let Some(media) = &mut self.media {
            media.stale = true;
        }
    }

    /// The preferred source, else the one Windows considers current, unless
    /// that one is silent while another plays.
    fn active(&self) -> Option<&Watched> {
        let candidates = || {
            self.watched
                .iter()
                .filter(|watched| !self.hidden.contains(&watched.source.id))
        };
        let current = self
            .manager
            .GetCurrentSession()
            .and_then(|session| session.SourceAppUserModelId())
            .map(|id| id.to_string_lossy())
            .ok();
        candidates().max_by_key(|watched| {
            (
                Some(&watched.source.id) == self.preferred.as_ref(),
                watched.is_playing(),
                Some(&watched.source.id) == current.as_ref(),
            )
        })
    }

    fn snapshot(&mut self) -> Snapshot {
        let mut sources: Vec<Source> = Vec::new();
        for watched in &self.watched {
            if !sources.contains(&watched.source) {
                sources.push(watched.source.clone());
            }
        }
        let active = self
            .active()
            .map(|watched| (watched.session.clone(), watched.source.id.clone()));
        let now_playing = active.and_then(|(session, source)| self.read(&session, source).ok());
        Snapshot {
            now_playing,
            sources,
        }
    }

    fn read(&mut self, session: &Session, source: String) -> Result<NowPlaying> {
        if self
            .media
            .as_ref()
            .is_none_or(|media| media.stale || media.source != source)
        {
            self.media = Some(read_media(session, source.clone(), self.media.take())?);
        }
        let media = self.media.as_ref();
        let playback = session.GetPlaybackInfo()?;
        let controls = playback.Controls()?;
        let playing = playback.PlaybackStatus()? == Status::Playing;
        // The rate and the modes are optional, and most apps leave some out.
        let rate = playback
            .PlaybackRate()
            .and_then(|rate| rate.Value())
            .unwrap_or(1.);
        let can_seek = controls.IsPlaybackPositionEnabled()? || apple_music::is_app(&source);
        let track = media.map(|media| media.track.clone()).unwrap_or_default();
        let artwork = media.and_then(|media| media.artwork.clone());
        let rate = if playing { rate } else { 0. };
        let timeline = self.read_timeline(session, &source, &track, rate, can_seek)?;
        Ok(NowPlaying {
            source,
            track,
            artwork,
            playing,
            timeline,
            shuffle: Toggle {
                value: playback
                    .IsShuffleActive()
                    .and_then(|active| active.Value())
                    .unwrap_or(false),
                enabled: controls.IsShuffleEnabled()?,
            },
            repeat: Toggle {
                value: playback
                    .AutoRepeatMode()
                    .and_then(|mode| mode.Value())
                    .map(|mode| match mode {
                        RepeatMode::List => Repeat::All,
                        RepeatMode::Track => Repeat::One,
                        _ => Repeat::Off,
                    })
                    .unwrap_or_default(),
                enabled: controls.IsRepeatEnabled()?,
            },
            can_go_previous: controls.IsPreviousEnabled()?,
            can_go_next: controls.IsNextEnabled()?,
            can_play_pause: controls.IsPlayPauseToggleEnabled()?
                || controls.IsPlayEnabled()?
                || controls.IsPauseEnabled()?,
        })
    }

    fn read_timeline(
        &mut self,
        session: &Session,
        source: &str,
        track: &Track,
        rate: f64,
        can_seek: bool,
    ) -> Result<Option<Timeline>> {
        let Some((report, mut timeline)) = read_report(session, rate, can_seek)? else {
            self.clock = None;
            return Ok(None);
        };
        let mut is_exact = self.exact_sources.iter().any(|id| id == source);
        if !is_exact && timeline.position.subsec_millis() != 0 {
            is_exact = true;
            self.exact_sources.push(source.to_owned());
        }
        let previous = self.clock.as_ref().filter(|clock| clock.track == *track);
        let is_new = previous.is_none();
        if let Some(clock) = previous.filter(|clock| clock.report == report) {
            timeline = Timeline {
                can_seek,
                ..clock.timeline.continued(Instant::now(), rate)
            };
        } else if !is_exact {
            timeline = timeline.narrow(previous.map(|clock| &clock.timeline));
        }
        self.clock = Some(Clock {
            track: track.clone(),
            report,
            timeline,
        });
        if apple_music::is_app(source) {
            if is_new && rate > 0. && timeline.position.is_zero() {
                self.listen(track.clone(), Duration::ZERO);
            }
            if rate > 0. {
                // Moving the date, not the position, keeps a heard start at zero.
                if !timeline.position.is_zero()
                    && let Some(at) = timeline.reported_at.checked_sub(apple_music::REPORT_LAG)
                {
                    timeline.reported_at = at;
                }
            } else if !timeline.position.is_zero() {
                timeline.position += apple_music::REPORT_LAG;
            }
        }
        Ok(Some(timeline))
    }

    /// Reports when Apple Music is next heard to start, which is at `position`.
    fn listen(&self, track: Track, position: Duration) {
        let messages = self.messages.clone();
        thread::spawn(move || {
            match sound::next_onset(apple_music::PLAYER, LISTEN) {
                Ok(Some(at)) => {
                    // Fails only when the widget is closing.
                    let _ = messages.send(Message::Heard {
                        track,
                        at,
                        position,
                    });
                }
                Ok(None) => {}
                Err(error) => system::log(&format!("cannot hear Apple Music: {error:#}")),
            }
        });
    }
}

/// A session with its event subscriptions, which end when it is dropped.
struct Watched {
    session: Session,
    source: Source,
    media_token: i64,
    playback_token: i64,
    timeline_token: i64,
}

impl Watched {
    fn new(
        session: Session,
        known: &[Self],
        messages: &mpsc::Sender<Message>,
    ) -> windows::core::Result<Self> {
        let id = session.SourceAppUserModelId()?.to_string_lossy();
        // Asking the shell for a name is slow, so keep the ones we have.
        let name = known
            .iter()
            .find(|watched| watched.source.id == id)
            .map_or_else(
                || system::app_name(&id),
                |watched| watched.source.name.clone(),
            );
        let notify = messages.clone();
        let media_token =
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = notify.send(Message::MediaChanged);
                Ok(())
            }))?;
        let notify = messages.clone();
        let playback_token =
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = notify.send(Message::PlaybackChanged);
                Ok(())
            }))?;
        let notify = messages.clone();
        let timeline_token =
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = notify.send(Message::PlaybackChanged);
                Ok(())
            }))?;
        Ok(Self {
            session,
            source: Source { id, name },
            media_token,
            playback_token,
            timeline_token,
        })
    }

    fn is_playing(&self) -> bool {
        self.session
            .GetPlaybackInfo()
            .and_then(|playback| playback.PlaybackStatus())
            .is_ok_and(|status| status == Status::Playing)
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        // The app may be gone already, and its subscriptions with it.
        let _ = self.session.RemoveMediaPropertiesChanged(self.media_token);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback_token);
        let _ = self
            .session
            .RemoveTimelinePropertiesChanged(self.timeline_token);
    }
}

fn read_media(session: &Session, source: String, previous: Option<Media>) -> Result<Media> {
    let properties = wait(&session.TryGetMediaPropertiesAsync()?, TIMEOUT)?;
    let (artist, album) = split_artist(
        &properties.Artist()?.to_string_lossy(),
        properties.AlbumTitle()?.to_string_lossy(),
    );
    let artwork = properties
        .Thumbnail()
        .map_err(anyhow::Error::from)
        .and_then(|thumbnail| artwork::decode(&thumbnail))
        .ok()
        .map(|new| {
            // Reusing the old image spares a texture upload.
            previous
                .and_then(|media| media.artwork)
                .filter(|old| old.as_bytes(0) == new.as_bytes(0))
                .unwrap_or(new)
        });
    Ok(Media {
        source,
        track: Track {
            title: properties.Title()?.to_string_lossy(),
            artist,
            album,
        },
        artwork,
        stale: false,
    })
}

/// Apple Music reports `Artist — Album` as the artist and no album.
fn split_artist(artist: &str, album: String) -> (String, String) {
    match artist.split_once(" — ") {
        Some((artist, joined)) if album.is_empty() || album == joined => {
            (artist.to_owned(), joined.to_owned())
        }
        _ => (artist.to_owned(), album),
    }
}

/// What a player last said, to tell a new report from an old one.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Report {
    position: i64,
    updated: i64,
}

fn read_report(session: &Session, rate: f64, can_seek: bool) -> Result<Option<(Report, Timeline)>> {
    let timeline = session.GetTimelineProperties()?;
    let start = to_duration(timeline.StartTime()?);
    let duration = to_duration(timeline.EndTime()?).saturating_sub(start);
    if duration.is_zero() {
        return Ok(None);
    }
    let position = timeline.Position()?;
    let updated = timeline.LastUpdatedTime()?.universal_time;
    // Apps that never set the time leave it at zero, decades in the past.
    let age = u64::try_from(updated)
        .ok()
        .and_then(|ticks| from_ticks(ticks).checked_sub(Duration::from_secs(EPOCH_GAP)))
        .and_then(|since_epoch| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH + since_epoch)
                .ok()
        })
        .filter(|age| *age < Duration::from_hours(24))
        .unwrap_or_default();
    let now = Instant::now();
    let report = Report {
        position: position.duration,
        updated,
    };
    let timeline = Timeline {
        start,
        duration,
        position: to_duration(position).saturating_sub(start),
        spread: Duration::ZERO,
        reported_at: now.checked_sub(age).unwrap_or(now),
        rate,
        can_seek,
    };
    Ok(Some((report, timeline)))
}

fn execute(session: &Session, command: Command) -> windows::core::Result<()> {
    // The answers are ignored: the session's events report what happened.
    match command {
        Command::PlayPause => session.TryTogglePlayPauseAsync(),
        Command::Previous => session.TrySkipPreviousAsync(),
        Command::Next => session.TrySkipNextAsync(),
        Command::SetShuffle(active) => session.TryChangeShuffleActiveAsync(active),
        Command::SetRepeat(repeat) => session.TryChangeAutoRepeatModeAsync(match repeat {
            Repeat::Off => RepeatMode::None,
            Repeat::All => RepeatMode::List,
            Repeat::One => RepeatMode::Track,
        }),
        Command::Seek(position) => {
            let ticks = i64::try_from(position.as_nanos() / 100).unwrap_or(i64::MAX);
            session.TryChangePlaybackPositionAsync(ticks)
        }
    }
    .map(drop)
}

/// A `TimeSpan` counts 100 ns ticks. Negative spans become zero.
fn to_duration(span: TimeSpan) -> Duration {
    from_ticks(u64::try_from(span.duration).unwrap_or_default())
}

fn from_ticks(ticks: u64) -> Duration {
    Duration::from_micros(ticks / 10)
}

#[cfg(test)]
mod tests {
    use super::split_artist;

    #[test]
    fn apple_music_artist_is_separated_from_the_album() {
        assert_eq!(
            split_artist("YOASOBI — THE BOOK", String::new()),
            ("YOASOBI".into(), "THE BOOK".into())
        );
        assert_eq!(
            split_artist("AC — DC", "Powerage".into()),
            ("AC — DC".into(), "Powerage".into())
        );
    }
}
