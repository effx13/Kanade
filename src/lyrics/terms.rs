//! What to search for, given what a player reports.

use crate::media::Track;

/// Title and artist pairs worth trying, best first. Videos put both into the
/// title and name the channel as the artist.
pub fn search_terms(track: &Track) -> Vec<(String, String)> {
    let title = strip_decorations(&track.title);
    let artist = track.artist.trim().trim_end_matches(" - Topic").to_owned();
    let mut terms = Vec::new();
    if let Some((left, right)) = title.split_once(" - ") {
        terms.push((right.trim().to_owned(), left.trim().to_owned()));
    }
    terms.push((title, artist));
    terms.retain(|(title, artist)| !title.is_empty() && !artist.is_empty());
    terms
}

/// Removes bracketed notes such as `(Official Video)` or `[MV]`.
fn strip_decorations(title: &str) -> String {
    const NOTES: [&str; 9] = [
        "official",
        "video",
        "audio",
        "lyric",
        "mv",
        "m/v",
        "visualizer",
        "feat",
        "ft.",
    ];
    let mut kept = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[', '【']) {
        let Some(length) = rest[open..].find([')', ']', '】']) else {
            break;
        };
        let close = open + length;
        let end = close + rest[close..].chars().next().map_or(0, char::len_utf8);
        let note = rest[open..end].to_lowercase();
        kept.push_str(&rest[..open]);
        if !NOTES.iter().any(|word| note.contains(word)) {
            kept.push_str(&rest[open..end]);
        }
        rest = &rest[end..];
    }
    kept.push_str(rest);
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Letters and digits only, so that punctuation and spacing don't matter.
pub fn normalize(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str) -> Track {
        Track {
            title: title.into(),
            artist: artist.into(),
            album: String::new(),
        }
    }

    #[test]
    fn video_titles_are_split_into_artist_and_song() {
        assert_eq!(
            search_terms(&track("Artist - Song (Official Video) [MV]", "Channel")),
            [
                ("Song".into(), "Artist".into()),
                ("Artist - Song".into(), "Channel".into())
            ]
        );
    }

    #[test]
    fn meaningful_brackets_stay() {
        assert_eq!(strip_decorations("Song (Acoustic)"), "Song (Acoustic)");
        assert_eq!(strip_decorations("曲名【Official Video】"), "曲名");
        assert_eq!(strip_decorations("Broken (official"), "Broken (official");
    }

    #[test]
    fn unknown_artist_is_not_searched() {
        assert!(search_terms(&track("Song", "")).is_empty());
    }

    #[test]
    fn spelling_details_do_not_matter() {
        assert_eq!(
            normalize("Don't Stop (Live)"),
            normalize("don’t stop - live")
        );
        assert_eq!(normalize("夜に、駆ける"), "夜に駆ける");
    }
}
