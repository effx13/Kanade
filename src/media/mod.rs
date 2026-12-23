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
    /// How much further than `position` the player may really be. Not zero for
    /// players that cut their reports to whole seconds.
    pub spread: Duration,
    pub reported_at: Instant,
    /// Zero while paused.
    pub rate: f64,
    pub can_seek: bool,
}

impl Timeline {
    /// The best guess, halfway through what is possible.
    pub fn position_at(&self, now: Instant) -> Duration {
        (self.earliest_at(now) + self.spread / 2).min(self.duration)
    }

    fn earliest_at(&self, now: Instant) -> Duration {
        let elapsed = now.saturating_duration_since(self.reported_at);
        let played = Duration::try_from_secs_f64(elapsed.as_secs_f64() * self.rate.max(0.))
            .unwrap_or_default();
        self.position + played
    }

    /// Reads a report that was cut to whole seconds: 5 means anything up to 6.
    ///
    /// Apple Music sends one about every 1.02 seconds, so each falls on a
    /// different fraction. What `previous` allows and what the report allows
    /// overlap less every time, which narrows the position down.
    fn narrow(mut self, previous: Option<&Self>) -> Self {
        const SECOND: Duration = Duration::from_secs(1);
        /// Reports arrive with a delay that varies this much.
        const JITTER: Duration = Duration::from_millis(60);

        let (from, to) = (self.position, self.position + SECOND);
        if let Some(previous) = previous
            && previous.duration == self.duration
            && !previous.position.is_zero()
        {
            // A start that was heard is dated ahead of the reports.
            let at = self.reported_at.max(previous.reported_at);
            let earliest = previous.earliest_at(at);
            let latest = earliest + previous.spread;
            // Anything else is a seek or a stall, after which only the report
            // counts.
            if earliest <= to + JITTER && latest + JITTER >= from {
                self.reported_at = at;
                self.position = earliest.clamp(from, to);
                self.spread = latest.clamp(from, to).saturating_sub(self.position);
                return self;
            }
        }
        // Zero is also what a player says while a song still loads.
        if !self.position.is_zero() {
            self.spread = SECOND;
        }
        self
    }

    /// The same position with a new rate, for when only the rate changed.
    fn continued(&self, now: Instant, rate: f64) -> Self {
        if (rate - self.rate).abs() < f64::EPSILON {
            return *self;
        }
        let now = now.max(self.reported_at);
        Self {
            position: self.earliest_at(now).min(self.duration),
            reported_at: now,
            rate,
            ..*self
        }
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
            spread: Duration::ZERO,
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

    /// Reports from the Apple Music app in milliseconds since the first, for a
    /// song whose real position, known from the jump at the end, was 222.734
    /// to 222.766 at that moment.
    const REPORTS: [(u64, u64); 13] = [
        (0, 222),
        (1021, 223),
        (2044, 224),
        (3066, 225),
        (4084, 226),
        (5116, 227),
        (6145, 228),
        (7161, 229),
        (8182, 230),
        (9202, 231),
        (10_234, 232),
        (11_266, 234),
        (12_285, 235),
    ];

    fn follow(reports: &[(u64, u64)]) -> Timeline {
        let start = timeline(1.);
        reports
            .iter()
            .fold(None, |previous: Option<Timeline>, &(at, seconds)| {
                let report = Timeline {
                    duration: Duration::from_secs(253),
                    position: Duration::from_secs(seconds),
                    reported_at: start.reported_at + Duration::from_millis(at),
                    ..start
                };
                Some(report.narrow(previous.as_ref()))
            })
            .unwrap()
    }

    fn error(timeline: &Timeline, at: u64) -> Duration {
        timeline
            .position_at(timeline.reported_at)
            .abs_diff(Duration::from_millis(222_750 + at))
    }

    #[test]
    fn whole_second_reports_narrow_the_position_down() {
        for count in 1..REPORTS.len() {
            let now = follow(&REPORTS[..count]);
            assert!(error(&now, REPORTS[count - 1].0) <= Duration::from_millis(500));
        }
        let end = follow(&REPORTS);
        assert!(error(&end, 12_285) <= Duration::from_millis(30), "{end:?}");
        assert!(end.spread <= Duration::from_millis(60), "{end:?}");
    }

    #[test]
    fn a_heard_start_survives_the_first_reports() {
        // The song was heard to start 1.7 s before the report of 1, while the
        // player still said 0.
        let heard = Timeline {
            duration: Duration::from_secs(253),
            position: Duration::from_millis(1),
            spread: Duration::from_millis(80),
            ..timeline(1.)
        };
        let report = |at, seconds| Timeline {
            position: Duration::from_secs(seconds),
            spread: Duration::ZERO,
            reported_at: heard.reported_at + Duration::from_millis(at),
            ..heard
        };
        let after = report(1700, 1).narrow(Some(&report(500, 0).narrow(Some(&heard))));
        assert_eq!(after.position, Duration::from_millis(1701));
        assert_eq!(after.spread, Duration::from_millis(80));
    }

    #[test]
    fn a_heard_start_dated_ahead_is_kept() {
        let now = Instant::now();
        let heard = Timeline {
            position: Duration::from_millis(1),
            spread: Duration::from_millis(100),
            reported_at: now + Duration::from_millis(720),
            ..timeline(1.)
        };
        let zero = Timeline {
            position: Duration::ZERO,
            spread: Duration::ZERO,
            reported_at: now + Duration::from_millis(500),
            ..heard
        };
        for after in [heard.continued(now, 1.), zero.narrow(Some(&heard))] {
            assert_eq!(after.position, heard.position);
            assert_eq!(after.reported_at, heard.reported_at);
        }
    }

    #[test]
    fn a_seek_starts_over() {
        let mut reports = REPORTS.to_vec();
        reports.push((13_000, 40));
        let after = follow(&reports);
        assert_eq!(after.position, Duration::from_secs(40));
        assert_eq!(after.spread, Duration::from_secs(1));
    }

    #[test]
    fn a_pause_is_not_counted_as_played() {
        let paused = timeline(0.);
        let later = paused.reported_at + Duration::from_secs(30);
        let resumed = paused.continued(later, 1.);
        assert_eq!(
            resumed.position_at(later + Duration::from_secs(1)),
            Duration::from_secs(91)
        );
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
