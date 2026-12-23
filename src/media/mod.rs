//! What is playing, as reported by Windows' media transport controls. Every
//! app that shows up in the volume flyout is covered, browsers included.

mod artwork;
mod service;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::RenderImage;

pub use service::Service;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// The app user model id.
    pub id: String,
    pub name: String,
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub now_playing: Option<NowPlaying>,
    /// Every app with a media session, hidden ones included.
    pub sources: Vec<Source>,
}

#[derive(Clone)]
pub struct NowPlaying {
    /// The app user model id of the player.
    pub source: String,
    pub track: Track,
    pub artwork: Option<Arc<RenderImage>>,
    pub playing: bool,
    pub timeline: Option<Timeline>,
    pub shuffle: Toggle<bool>,
    pub repeat: Toggle<Repeat>,
    pub can_go_previous: bool,
    pub can_go_next: bool,
    pub can_play_pause: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
}

/// A mode the playing app may or may not let others change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Toggle<T> {
    pub value: T,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

/// Apps report the position only now and then, so it is extrapolated between
/// reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timeline {
    pub start: Duration,
    pub duration: Duration,
    /// Offset from `start` at `reported_at`.
    pub position: Duration,
    pub reported_at: Instant,
    /// Zero while paused.
    pub rate: f64,
    pub can_seek: bool,
}

impl Timeline {
    pub fn position_at(&self, now: Instant) -> Duration {
        let elapsed = now.saturating_duration_since(self.reported_at);
        let played = Duration::try_from_secs_f64(elapsed.as_secs_f64() * self.rate.max(0.))
            .unwrap_or_default();
        (self.position + played).min(self.duration)
    }

    /// Recovers the fraction that players such as Apple Music cut off when
    /// they report whole seconds. A report of 5 means anything up to 6, so
    /// `previous` stays right for as long as it agrees with that.
    fn refine(mut self, previous: &Self) -> Self {
        const SECOND: Duration = Duration::from_secs(1);
        let expected = previous.position_at(self.reported_at);
        let is_cut = self.position.subsec_millis() == 0;
        if is_cut
            && previous.duration == self.duration
            && expected.abs_diff(self.position) < SECOND * 2
        {
            self.position = expected.clamp(self.position, self.position + SECOND);
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    PlayPause,
    Previous,
    Next,
    SetShuffle(bool),
    SetRepeat(Repeat),
    /// An absolute position, `Timeline::start` included.
    Seek(Duration),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timeline(rate: f64) -> Timeline {
        Timeline {
            start: Duration::ZERO,
            duration: Duration::from_secs(100),
            position: Duration::from_secs(90),
            reported_at: Instant::now(),
            rate,
            can_seek: true,
        }
    }

    #[test]
    fn position_advances_with_the_rate_and_stops_at_the_end() {
        let playing = timeline(2.);
        let at = |seconds| playing.position_at(playing.reported_at + Duration::from_secs(seconds));
        assert_eq!(at(0), Duration::from_secs(90));
        assert_eq!(at(4), Duration::from_secs(98));
        assert_eq!(at(60), Duration::from_secs(100));
    }

    #[test]
    fn whole_second_reports_keep_the_known_fraction() {
        let start = timeline(1.);
        let report = |after: f64, position: f64| Timeline {
            position: Duration::from_secs_f64(position),
            reported_at: start.reported_at + Duration::from_secs_f64(after),
            ..start
        };
        let refined = |after, position| report(after, position).refine(&start).position;
        // 92.4 was cut to 92.
        assert_eq!(refined(2.4, 92.), Duration::from_secs_f64(92.4));
        // The clock was behind.
        assert_eq!(refined(2.4, 93.), Duration::from_secs(93));
        // A seek, and a player that reports fractions.
        assert_eq!(refined(2.4, 10.), Duration::from_secs(10));
        assert_eq!(refined(2.4, 92.1), Duration::from_secs_f64(92.1));
    }

    #[test]
    fn paused_position_stays() {
        let paused = timeline(0.);
        assert_eq!(
            paused.position_at(paused.reported_at + Duration::from_secs(30)),
            Duration::from_secs(90)
        );
    }
}
