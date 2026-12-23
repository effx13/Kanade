//! [LRCLIB](https://lrclib.net), a free community database.

use std::time::Duration;

use anyhow::Result;
use serde::Deserialize;

use super::{Lyrics, Query, http, lrc, terms::search_terms};

/// How far a recording's length may differ and still be the same one.
const DURATION_TOLERANCE: f64 = 4.;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    duration: Option<f64>,
    synced_lyrics: Option<String>,
}

pub fn find(query: &Query) -> Result<Option<Lyrics>> {
    for (title, artist) in search_terms(&query.track) {
        let body = http::get(&format!(
            "https://lrclib.net/api/search?track_name={}&artist_name={}",
            http::escape(&title)?,
            http::escape(&artist)?,
        ))?;
        let records: Vec<Record> = serde_json::from_str(&body)?;
        if let Some(lyrics) = best_match(&records, query.duration) {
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
            let lyrics = lrc::parse(record.synced_lyrics.as_deref()?);
            (!lyrics.is_empty()).then(|| (distance(record), lyrics))
        })
        .min_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(_, lyrics)| lyrics)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
