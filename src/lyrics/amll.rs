//! [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db), lyrics timed by
//! hand to the syllable and released under CC0.
//!
//! It has no search, but an index of about half a megabyte to download.

use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

use anyhow::Result;
use serde::Deserialize;

use super::{
    Lyrics, Query, http,
    terms::{normalize, search_terms},
    ttml,
};
use crate::platform::system;

const BASE: &str = "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/main";
const MAX_AGE: Duration = Duration::from_hours(3 * 24);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    metadata: Vec<(String, Vec<String>)>,
    raw_lyric_file: String,
}

impl Entry {
    fn values(&self, key: &str) -> impl Iterator<Item = String> {
        self.metadata
            .iter()
            .filter(move |(name, _)| name == key)
            .flat_map(|(_, values)| values)
            .map(|value| normalize(value))
    }
}

pub fn find(query: &Query) -> Result<Option<Lyrics>> {
    let terms = search_terms(&query.track);
    if terms.is_empty() {
        return Ok(None);
    }
    let index = load_index(&system::cache_directory()?.join("amll-index.jsonl"))?;
    let Some(file) = search(&index, &terms) else {
        return Ok(None);
    };
    let lyrics = ttml::parse(&http::get(&format!("{BASE}/raw-lyrics/{file}"))?)?;
    Ok(Some(lyrics).filter(|lyrics| !lyrics.is_empty()))
}

/// The downloaded index, refreshed once it is old. An old one is better than
/// none, so a failed refresh is no error.
fn load_index(path: &Path) -> Result<String> {
    let is_fresh = fs::metadata(path)
        .and_then(|file| file.modified())
        .is_ok_and(|modified| {
            SystemTime::now()
                .duration_since(modified)
                .is_ok_and(|age| age < MAX_AGE)
        });
    if !is_fresh {
        match http::get(&format!("{BASE}/metadata/raw-lyrics-index.jsonl")) {
            Ok(index) => {
                system::replace_file(path, &index)?;
                return Ok(index);
            }
            Err(error) if !path.exists() => return Err(error),
            Err(_) => {}
        }
    }
    Ok(fs::read_to_string(path)?)
}

/// The newest file whose title matches exactly and whose artist overlaps.
fn search(index: &str, terms: &[(String, String)]) -> Option<String> {
    terms.iter().find_map(|(title, artist)| {
        let (title, artist) = (normalize(title), normalize(artist));
        if title.is_empty() || artist.is_empty() {
            return None;
        }
        index
            .lines()
            .filter_map(|line| serde_json::from_str::<Entry>(line).ok())
            .filter(|entry| {
                entry.values("musicName").any(|name| name == title)
                    && entry
                        .values("artists")
                        .any(|name| !name.is_empty() && artist.contains(&name))
            })
            // Names start with the time of the upload.
            .max_by(|a, b| a.raw_lyric_file.cmp(&b.raw_lyric_file))
            .map(|entry| entry.raw_lyric_file)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_and_artist_must_both_match() {
        let index = r#"{"id":"1","metadata":[["musicName",["Song"]],["artists",["Someone"]]],"rawLyricFile":"1-a.ttml"}
{"id":"2","metadata":[["musicName",["Song","歌"]],["artists",["Singer","Other"]]],"rawLyricFile":"2-b.ttml"}
{"id":"3","metadata":[["musicName",["Song"]],["artists",["Singer"]]],"rawLyricFile":"3-c.ttml"}
broken"#;
        let search = |title: &str, artist: &str| search(index, &[(title.into(), artist.into())]);
        assert_eq!(
            search("song", "Singer & Friend").as_deref(),
            Some("3-c.ttml")
        );
        assert_eq!(search("歌", "Singer").as_deref(), Some("2-b.ttml"));
        assert_eq!(search("Song (Live)", "Singer"), None);
        assert_eq!(search("Song", "Nobody"), None);
    }
}
