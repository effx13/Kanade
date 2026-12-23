//! Lines of lyrics on a clock.

use std::time::Duration;

/// The time between two steps of a syllable that is being sung.
const FRAME: Duration = Duration::from_millis(33);
/// The time between two steps of a line that rolls into place.
const ROLL_FRAME: Duration = Duration::from_millis(16);
/// How long a line takes to roll into place.
const ROLL: Duration = Duration::from_millis(400);
/// A pause this long between two lines gets dots that fill up.
const LONG_PAUSE: Duration = Duration::from_secs(5);
const DOTS: &str = "● ● ●";
/// Where each dot ends, in bytes.
const DOT_ENDS: [usize; 3] = [3, 7, 11];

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
pub struct Lyrics {
    lines: Vec<Line>,
    /// When each line takes the first row. That is before its first word if
    /// the line before leaves the time.
    turns: Vec<Duration>,
}

impl Lyrics {
    pub fn new(mut lines: Vec<Line>) -> Self {
        lines.sort_by_key(|line| line.at);
        let pauses: Vec<Line> = lines
            .windows(2)
            .filter_map(|pair| {
                let at = pair[0].end?;
                let length = pair[1].at.saturating_sub(at);
                (length >= LONG_PAUSE).then(|| Line {
                    at,
                    end: Some(pair[1].at),
                    text: DOTS.into(),
                    syllables: (0..3)
                        .map(|dot| Syllable {
                            start: at + length * dot / 3,
                            end: at + length * (dot + 1) / 3,
                            text_end: DOT_ENDS[dot as usize],
                        })
                        .collect(),
                })
            })
            .collect();
        lines.extend(pauses);
        lines.sort_by_key(|line| line.at);
        let turns = lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                let free = match index.checked_sub(1) {
                    Some(previous) => lines[previous].end.unwrap_or(line.at),
                    None => Duration::ZERO,
                };
                line.at.saturating_sub(ROLL).max(free).min(line.at)
            })
            .collect();
        Self { lines, turns }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The line in the first row at `position`, or `None` before any.
    pub fn index_at(&self, position: Duration) -> Option<usize> {
        self.turns
            .partition_point(|turn| *turn <= position)
            .checked_sub(1)
    }

    /// How far a line has rolled into the first row, from 0 to 1.
    pub fn turn(&self, index: usize, position: Duration) -> f32 {
        let since = self
            .turns
            .get(index)
            .map_or(ROLL, |turn| position.saturating_sub(*turn));
        since.div_duration_f32(ROLL).min(1.)
    }

    /// Whether a line is rolling, which needs more frames than singing.
    pub fn is_rolling(&self, position: Duration) -> bool {
        self.index_at(position)
            .is_some_and(|index| self.turn(index, position) < 1.)
    }

    pub fn text(&self, index: usize) -> Option<&str> {
        self.lines.get(index).map(|line| line.text.as_str())
    }

    pub fn first_sung(&self) -> Option<Duration> {
        self.lines
            .iter()
            .find(|line| line.text.chars().any(char::is_alphanumeric))
            .map(|line| line.at)
    }

    /// How far the singer is into a line, or `None` without syllable timing.
    pub fn fill(&self, index: usize, position: Duration) -> Option<Fill> {
        let syllables = &self.lines.get(index)?.syllables;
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

    /// When the picture changes next: a frame later during a movement, else at
    /// the next syllable or line.
    pub fn next_change(&self, position: Duration) -> Option<Duration> {
        if self.is_rolling(position) {
            return Some(position + ROLL_FRAME);
        }
        let current = self.index_at(position);
        let next_line = self.turns.get(current.map_or(0, |index| index + 1));
        let next_syllable = current.and_then(|current| {
            let syllables = &self.lines[current].syllables;
            let started = syllables.partition_point(|syllable| syllable.start <= position);
            let is_singing = started
                .checked_sub(1)
                .is_some_and(|current| position < syllables[current].end);
            if is_singing {
                Some(position + FRAME)
            } else {
                syllables.get(started).map(|syllable| syllable.start)
            }
        });
        next_line.copied().into_iter().chain(next_syllable).min()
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
    fn frames_are_only_needed_while_something_moves() {
        let next = |at| song().next_change(seconds(at)).unwrap();
        assert_eq!(next(0.), seconds(0.6));
        assert_eq!(next(0.7), seconds(0.7) + ROLL_FRAME);
        assert_eq!(next(1.5), seconds(1.5) + FRAME);
        assert_eq!(next(2.5), seconds(3.));
        assert_eq!(song().next_change(seconds(21.)), None);
    }

    #[test]
    fn a_line_rolls_in_before_it_is_sung() {
        let song = song();
        assert_eq!(song.index_at(seconds(0.5)), None);
        assert_eq!(song.index_at(seconds(0.7)), Some(0));
        assert!((song.turn(0, seconds(0.8)) - 0.5).abs() < 0.01);
        assert!((song.turn(0, seconds(1.)) - 1.).abs() < 0.01);
    }

    #[test]
    fn a_line_waits_for_the_one_before() {
        let song = Lyrics::new(vec![line(1., 2.9, "a", &[]), line(3., 4., "b", &[])]);
        assert_eq!(song.index_at(seconds(2.8)), Some(0));
        assert_eq!(song.index_at(seconds(2.95)), Some(1));
    }

    #[test]
    fn a_long_pause_gets_dots() {
        let song = song();
        let index = song.index_at(seconds(12.)).unwrap();
        assert_eq!(song.text(index), Some(DOTS));
        let fill = song.fill(index, seconds(12.)).unwrap();
        assert_eq!(&DOTS[fill.from..fill.to], " ●");
        assert_eq!(song.text(index + 1), Some("later"));
    }
}
