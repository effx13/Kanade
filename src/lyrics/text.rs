//! Lines of lyrics on a clock.

use std::time::Duration;

/// The time between two steps of a syllable that is being sung.
const FRAME: Duration = Duration::from_millis(33);
/// A pause this long between two lines is shown as one.
const LONG_PAUSE: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub at: Duration,
    /// When the singer finishes, if known.
    pub end: Option<Duration>,
    pub text: String,
    /// In time order. Empty when only the whole line is timed.
    pub syllables: Vec<Syllable>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Syllable {
    pub start: Duration,
    pub end: Duration,
    /// Where it stops in the line's text, in bytes. It starts where the one
    /// before stops.
    pub text_end: usize,
}

/// How much of a line has been sung: everything before `from`, and `fraction`
/// of what is between `from` and `to`. Both count bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    pub from: usize,
    pub to: usize,
    pub fraction: f32,
}

/// Synced lyrics in time order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lyrics(Vec<Line>);

impl Lyrics {
    pub fn new(mut lines: Vec<Line>) -> Self {
        lines.sort_by_key(|line| line.at);
        let pauses: Vec<Line> = lines
            .windows(2)
            .filter_map(|pair| {
                let at = pair[0].end?;
                (pair[1].at.saturating_sub(at) >= LONG_PAUSE).then(|| Line {
                    at,
                    ..Line::default()
                })
            })
            .collect();
        lines.extend(pauses);
        lines.sort_by_key(|line| line.at);
        Self(lines)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The line being sung at `position`, or `None` before the first one.
    pub fn index_at(&self, position: Duration) -> Option<usize> {
        self.0
            .partition_point(|line| line.at <= position)
            .checked_sub(1)
    }

    pub fn text(&self, index: usize) -> Option<&str> {
        self.0.get(index).map(|line| line.text.as_str())
    }

    pub fn first_sung(&self) -> Option<Duration> {
        self.0
            .iter()
            .find(|line| !line.text.is_empty())
            .map(|line| line.at)
    }

    /// How far the singer is into a line, or `None` without syllable timing.
    pub fn fill(&self, index: usize, position: Duration) -> Option<Fill> {
        let syllables = &self.0.get(index)?.syllables;
        if syllables.is_empty() {
            return None;
        }
        let started = syllables.partition_point(|syllable| syllable.start <= position);
        let Some(current) = started.checked_sub(1) else {
            return Some(Fill {
                from: 0,
                to: 0,
                fraction: 0.,
            });
        };
        let Syllable {
            start,
            end,
            text_end,
        } = syllables[current];
        let length = end.saturating_sub(start);
        Some(Fill {
            from: current
                .checked_sub(1)
                .map_or(0, |previous| syllables[previous].text_end),
            to: text_end,
            fraction: if length.is_zero() {
                1.
            } else {
                position
                    .saturating_sub(start)
                    .div_duration_f32(length)
                    .min(1.)
            },
        })
    }

    /// When the picture changes next: a frame later during a syllable, else
    /// at the next syllable or line.
    pub fn next_change(&self, position: Duration) -> Option<Duration> {
        let next = self.0.partition_point(|line| line.at <= position);
        let next_line = self.0.get(next).map(|line| line.at);
        let next_syllable = next.checked_sub(1).and_then(|current| {
            let syllables = &self.0[current].syllables;
            let started = syllables.partition_point(|syllable| syllable.start <= position);
            let singing = started
                .checked_sub(1)
                .is_some_and(|current| position < syllables[current].end);
            if singing {
                Some(position + FRAME)
            } else {
                syllables.get(started).map(|syllable| syllable.start)
            }
        });
        next_line.into_iter().chain(next_syllable).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(value: f64) -> Duration {
        Duration::from_secs_f64(value)
    }

    fn line(at: f64, end: f64, text: &str, syllables: &[(f64, f64, usize)]) -> Line {
        Line {
            at: seconds(at),
            end: Some(seconds(end)),
            text: text.into(),
            syllables: syllables
                .iter()
                .map(|&(start, end, text_end)| Syllable {
                    start: seconds(start),
                    end: seconds(end),
                    text_end,
                })
                .collect(),
        }
    }

    fn song() -> Lyrics {
        Lyrics::new(vec![
            line(1., 4., "ab cd", &[(1., 2., 2), (3., 4., 5)]),
            line(20., 22., "later", &[]),
        ])
    }

    #[test]
    fn a_syllable_stays_full_until_the_next_one() {
        let fill = |at| song().fill(0, seconds(at)).unwrap();
        let expect = |from, to, fraction| Fill { from, to, fraction };
        assert_eq!(fill(0.5), expect(0, 0, 0.));
        assert_eq!(fill(1.5), expect(0, 2, 0.5));
        assert_eq!(fill(2.5), expect(0, 2, 1.));
        assert_eq!(fill(3.5), expect(2, 5, 0.5));
        assert_eq!(fill(9.), expect(2, 5, 1.));
    }

    #[test]
    fn frames_are_only_needed_while_singing() {
        let next = |at| song().next_change(seconds(at)).unwrap();
        assert_eq!(next(0.), seconds(1.));
        assert_eq!(next(1.5), seconds(1.5) + FRAME);
        assert_eq!(next(2.5), seconds(3.));
        assert_eq!(next(4.), seconds(20.));
    }

    #[test]
    fn a_long_pause_gets_an_empty_line() {
        let song = song();
        let index = song.index_at(seconds(10.)).unwrap();
        assert_eq!(song.text(index), Some(""));
        assert_eq!(song.text(index + 1), Some("later"));
    }
}
