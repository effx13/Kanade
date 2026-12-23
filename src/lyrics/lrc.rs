//! The LRC format: lines of text, each prefixed by one or more `[mm:ss.xx]` tags.

use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub at: Duration,
    pub text: String,
}

/// Synced lyrics in time order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lyrics(Vec<Line>);

impl Lyrics {
    /// Skips lines without a timestamp, which covers metadata such as `[ar:…]`.
    pub fn parse(source: &str) -> Self {
        let mut lines = Vec::new();
        for raw in source.lines() {
            let mut rest = raw.trim();
            let mut stamps = Vec::new();
            while let Some((tag, tail)) = rest
                .strip_prefix('[')
                .and_then(|after| after.split_once(']'))
            {
                let Some(at) = parse_timestamp(tag) else {
                    break;
                };
                stamps.push(at);
                rest = tail.trim_start();
            }
            lines.extend(stamps.into_iter().map(|at| Line {
                at,
                text: rest.to_owned(),
            }));
        }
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

    /// When the line after `position` starts.
    pub fn next_change(&self, position: Duration) -> Option<Duration> {
        self.0
            .get(self.0.partition_point(|line| line.at <= position))
            .map(|line| line.at)
    }
}

fn parse_timestamp(tag: &str) -> Option<Duration> {
    let (minutes, seconds) = tag.split_once(':')?;
    let minutes: u32 = minutes.trim().parse().ok()?;
    let seconds: f64 = seconds.trim().parse().ok()?;
    Duration::try_from_secs_f64(f64::from(minutes) * 60. + seconds).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str =
        "[ar:Someone]\n[00:12.50] first\n[01:00.00][00:20.00] chorus\nno tag\n[00:30.1]\n";

    fn text_at(lyrics: &Lyrics, seconds: u64) -> Option<&str> {
        lyrics
            .index_at(Duration::from_secs(seconds))
            .and_then(|index| lyrics.text(index))
    }

    #[test]
    fn finds_the_line_for_a_position() {
        let lyrics = Lyrics::parse(SONG);
        assert_eq!(text_at(&lyrics, 5), None);
        assert_eq!(text_at(&lyrics, 13), Some("first"));
        assert_eq!(text_at(&lyrics, 20), Some("chorus"));
        assert_eq!(text_at(&lyrics, 31), Some(""));
        assert_eq!(text_at(&lyrics, 600), Some("chorus"));
    }

    #[test]
    fn reports_when_the_next_line_starts() {
        let lyrics = Lyrics::parse(SONG);
        assert_eq!(
            lyrics.next_change(Duration::ZERO),
            Some(Duration::from_millis(12_500))
        );
        assert_eq!(lyrics.next_change(Duration::from_secs(60)), None);
    }

    #[test]
    fn text_without_timestamps_is_not_synced() {
        assert!(Lyrics::parse("just\nwords [not a tag]").is_empty());
        assert!(Lyrics::parse("[-1:xx] odd\n[00:nan] odd").is_empty());
    }
}
