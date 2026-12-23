//! A media session to test the widget against, without touching real players.
//!
//! `cargo run --example fake_player [cover image]` publishes one track that
//! accepts every command, and prints each command it receives. An argument of
//! `--basic` publishes a session like a browser's, without shuffle or repeat.
//! The environment variables `KANADE_TITLE`, `KANADE_ARTIST` and
//! `KANADE_SECONDS` name another song.
#![allow(clippy::print_stdout, reason = "the printed commands are its purpose")]

use std::{
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        AutoRepeatModeChangeRequestedEventArgs, MediaPlaybackStatus, MediaPlaybackType,
        Playback::MediaPlayer, PlaybackPositionChangeRequestedEventArgs,
        ShuffleEnabledChangeRequestedEventArgs, SystemMediaTransportControls,
        SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsButtonPressedEventArgs,
        SystemMediaTransportControlsTimelineProperties,
    },
    Storage::{StorageFile, Streams::RandomAccessStreamReference},
    core::{HSTRING, Result, h},
};

fn setting(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

struct Player {
    controls: SystemMediaTransportControls,
    length: Duration,
    position: Duration,
    since: Instant,
    playing: bool,
    basic: bool,
}

impl Player {
    fn publish(&self) -> Result<()> {
        let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
        timeline.SetEndTime(span(self.length))?;
        timeline.SetMaxSeekTime(span(self.length))?;
        timeline.SetPosition(span(self.position()))?;
        self.controls.UpdateTimelineProperties(&timeline)?;
        self.controls.SetPlaybackStatus(if self.playing {
            MediaPlaybackStatus::Playing
        } else {
            MediaPlaybackStatus::Paused
        })
    }

    fn position(&self) -> Duration {
        let played = if self.playing {
            self.since.elapsed()
        } else {
            Duration::ZERO
        };
        (self.position + played).min(self.length)
    }

    fn change(&mut self, position: Duration, playing: bool) -> Result<()> {
        (self.position, self.playing, self.since) = (position, playing, Instant::now());
        self.publish()
    }
}

fn span(duration: Duration) -> TimeSpan {
    TimeSpan {
        duration: i64::try_from(duration.as_micros() * 10).unwrap_or(i64::MAX),
    }
}

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let basic = arguments.iter().any(|argument| argument == "--basic");
    let cover = arguments
        .iter()
        .find(|argument| !argument.starts_with("--"));

    let media = MediaPlayer::new()?;
    media.CommandManager()?.SetIsEnabled(false)?;
    let controls = media.SystemMediaTransportControls()?;
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(!basic)?;

    let display = controls.DisplayUpdater()?;
    display.SetType(MediaPlaybackType::Music)?;
    let music = display.MusicProperties()?;
    music.SetTitle(&HSTRING::from(setting("KANADE_TITLE", "Bohemian Rhapsody")))?;
    music.SetArtist(&HSTRING::from(setting("KANADE_ARTIST", "Queen")))?;
    music.SetAlbumTitle(h!("A Night at the Opera"))?;
    if let Some(cover) = cover {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(cover))?.join()?;
        display.SetThumbnail(&RandomAccessStreamReference::CreateFromFile(&file)?)?;
    }
    display.Update()?;

    let player = Arc::new(Mutex::new(Player {
        controls: controls.clone(),
        length: Duration::from_secs(setting("KANADE_SECONDS", "354").parse().unwrap_or(354)),
        position: Duration::from_secs(48),
        since: Instant::now(),
        playing: true,
        basic,
    }));
    connect(&controls, &player)?;
    loop {
        lock(&player).publish()?;
        thread::sleep(Duration::from_secs(5));
    }
}

fn lock(player: &Mutex<Player>) -> std::sync::MutexGuard<'_, Player> {
    player
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn connect(controls: &SystemMediaTransportControls, player: &Arc<Mutex<Player>>) -> Result<()> {
    let shared = player.clone();
    controls.ButtonPressed(&TypedEventHandler::<
        SystemMediaTransportControls,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(move |_, event| {
        let button = event.ok()?.Button()?;
        let mut player = lock(&shared);
        let (name, position, playing) = match button {
            Button::Play => ("play", player.position(), true),
            Button::Pause => ("pause", player.position(), false),
            Button::Next => ("next", Duration::ZERO, true),
            Button::Previous => ("previous", Duration::ZERO, true),
            _ => return Ok(()),
        };
        println!("{name}");
        player.change(position, playing)
    }))?;

    let shared = player.clone();
    controls.PlaybackPositionChangeRequested(&TypedEventHandler::<
        SystemMediaTransportControls,
        PlaybackPositionChangeRequestedEventArgs,
    >::new(move |_, event| {
        let ticks = event.ok()?.RequestedPlaybackPosition()?.duration;
        let position = Duration::from_micros(u64::try_from(ticks).unwrap_or(0) / 10);
        println!("seek {}", position.as_secs());
        let mut player = lock(&shared);
        let playing = player.playing;
        player.change(position, playing)
    }))?;

    if lock(player).basic {
        return Ok(());
    }
    controls.SetShuffleEnabled(false)?;
    controls.ShuffleEnabledChangeRequested(&TypedEventHandler::<
        SystemMediaTransportControls,
        ShuffleEnabledChangeRequestedEventArgs,
    >::new(|controls, event| {
        let enabled = event.ok()?.RequestedShuffleEnabled()?;
        println!("shuffle {enabled}");
        controls.ok()?.SetShuffleEnabled(enabled)
    }))?;
    controls.AutoRepeatModeChangeRequested(&TypedEventHandler::<
        SystemMediaTransportControls,
        AutoRepeatModeChangeRequestedEventArgs,
    >::new(|controls, event| {
        let mode = event.ok()?.RequestedAutoRepeatMode()?;
        println!("repeat {}", mode.0);
        controls.ok()?.SetAutoRepeatMode(mode)
    }))?;
    Ok(())
}
