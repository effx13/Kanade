use std::time::Duration;

use anyhow::{Result, ensure};
use serde::Deserialize;
use windows::{
    Foundation::Uri,
    Web::Http::{HttpClient, HttpStatusCode},
    core::{HSTRING, h},
};

use super::Lyrics;
use crate::{
    media::Track,
    platform::winrt::{join_apartment, wait_with_progress},
};

const TIMEOUT: Duration = Duration::from_secs(10);
/// How far a recording's length may differ and still be the same one.
const DURATION_TOLERANCE: f64 = 4.;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    duration: Option<f64>,
    synced_lyrics: Option<String>,
}

/// Looks up synced lyrics. Blocks, so call it off the UI thread.
pub fn fetch(track: &Track, duration: Option<Duration>) -> Result<Option<Lyrics>> {
    join_apartment()?;
    let client = HttpClient::new()?;
    client
        .DefaultRequestHeaders()?
        .UserAgent()?
        .TryParseAdd(h!("taskbar-media-widget/0.1"))?;
    for (title, artist) in search_terms(track) {
        let uri = Uri::CreateUri(&HSTRING::from(format!(
            "https://lrclib.net/api/search?track_name={}&artist_name={}",
            Uri::EscapeComponent(&HSTRING::from(title))?.to_string_lossy(),
            Uri::EscapeComponent(&HSTRING::from(artist))?.to_string_lossy(),
        )))?;
        let response = wait_with_progress(&client.GetAsync(&uri)?, TIMEOUT)?;
        ensure!(
            response.StatusCode()? == HttpStatusCode::Ok,
            "lrclib.net answered {:?}",
            response.StatusCode()?
        );
        let body = wait_with_progress(&response.Content()?.ReadAsStringAsync()?, TIMEOUT)?;
        let records: Vec<Record> = serde_json::from_str(&body.to_string_lossy())?;
        if let Some(lyrics) = best_match(&records, duration) {
            return Ok(Some(lyrics));
        }
    }
    Ok(None)
}

/// Lyrics are timed to one recording, so a wrong length means wrong timing.
fn best_match(records: &[Record], duration: Option<Duration>) -> Option<Lyrics> {
    let distance = |record: &Record| match (duration, record.duration) {
        (Some(wanted), Some(found)) => (wanted.as_secs_f64() - found).abs(),
        _ => 0.,
    };
    records
        .iter()
        .filter(|record| distance(record) <= DURATION_TOLERANCE)
        .filter_map(|record| {
            let lyrics = Lyrics::parse(record.synced_lyrics.as_deref()?);
            (!lyrics.is_empty()).then(|| (distance(record), lyrics))
        })
        .min_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(_, lyrics)| lyrics)
}

/// Title and artist pairs worth trying, best first. Videos put both into the
/// title and name the channel as the artist.
fn search_terms(track: &Track) -> Vec<(String, String)> {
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
    fn the_closest_synced_recording_wins() {
        let record = |duration, text: Option<&str>| Record {
            duration: Some(duration),
            synced_lyrics: text.map(Into::into),
        };
        let records = [
            record(200., None),
            record(203., Some("[00:01.00] near")),
            record(200.5, Some("[00:01.00] nearest")),
            record(260., Some("[00:01.00] remix")),
        ];
        let found = best_match(&records, Some(Duration::from_secs(200))).unwrap();
        assert_eq!(found.text(0), Some("nearest"));
        assert!(best_match(&records, Some(Duration::from_secs(300))).is_none());
    }

    #[test]
    #[ignore = "needs the network"]
    fn finds_lyrics_online() {
        let found = fetch(&track("Bohemian Rhapsody", "Queen"), None).unwrap();
        assert!(found.is_some());
    }
}
