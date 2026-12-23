//! Lyrics from the Apple Music app's own cache.
//!
//! The app downloads a song's lyrics whenever it plays, and Windows keeps the
//! response among the app's temporary internet files. A file names its song
//! only by catalog number, so Apple's public lookup tells which song that is.
//! None of this is documented: if an update moves the cache, nothing is found
//! here and the other sources take over.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime},
};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use super::{Lyrics, Query, http, terms::normalize, ttml};
use crate::platform::system;

const APP: &str = "AppleInc.AppleMusicWin_";
/// The lyrics arrive a moment after the song starts.
const ATTEMPTS: u32 = 6;
const RETRY: Duration = Duration::from_secs(1);
/// Players round a song's length to seconds.
const LENGTH_TOLERANCE: Duration = Duration::from_millis(1500);
/// How long before or after the start of a song its lyrics are written.
const DOWNLOAD_WINDOW: Duration = Duration::from_secs(8);
/// The most catalog numbers one lookup takes.
const LOOKUP_LIMIT: usize = 150;

#[derive(Debug, Deserialize)]
struct Response {
    data: Vec<Resource>,
}

#[derive(Debug, Deserialize)]
struct Resource {
    id: String,
    attributes: Attributes,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attributes {
    ttml: Option<String>,
    ttml_localizations: Option<String>,
}

struct Cached {
    id: String,
    modified: SystemTime,
    ttml: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Song {
    title: String,
    artist: String,
    milliseconds: u64,
}

/// Catalog numbers and their songs, or `None` where Apple knows no song.
type Songs = HashMap<String, Option<Song>>;

pub fn find(query: &Query) -> Option<Lyrics> {
    let folder = cache_folder(&query.source)?;
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            thread::sleep(RETRY);
        }
        let files = read_cache(&folder);
        let songs = identify(&files).unwrap_or_else(|error| {
            system::log(&format!("cannot identify cached lyrics: {error:#}"));
            Songs::new()
        });
        if let Some(file) = choose(&files, &songs, query) {
            return ttml::parse(&file.ttml)
                .inspect_err(|error| {
                    system::log(&format!("cannot read Apple Music lyrics: {error:#}"));
                })
                .ok()
                .filter(|lyrics| !lyrics.is_empty());
        }
    }
    None
}

fn cache_folder(source: &str) -> Option<PathBuf> {
    let (package, _) = source.split_once('!')?;
    if !package.starts_with(APP) {
        return None;
    }
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(
        Path::new(&base)
            .join("Packages")
            .join(package)
            .join("AC")
            .join("INetCache"),
    )
}

/// Skips files that don't parse, since the app may still be writing them.
fn read_cache(folder: &Path) -> Vec<Cached> {
    let entries = |folder: &Path| fs::read_dir(folder).into_iter().flatten().flatten();
    entries(folder)
        .flat_map(|folder| entries(&folder.path()))
        .filter(|file| {
            file.file_name()
                .to_string_lossy()
                .starts_with("syllable-lyrics")
        })
        .filter_map(|file| {
            let modified = file.metadata().ok()?.modified().ok()?;
            let text = fs::read_to_string(file.path()).ok()?;
            let response: Response =
                serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
            let resource = response.data.into_iter().next()?;
            let attributes = resource.attributes;
            Some(Cached {
                id: resource.id,
                modified,
                ttml: attributes.ttml_localizations.or(attributes.ttml)?,
            })
        })
        .collect()
}

/// Names the cached songs. Remembers the answers, so that each song is looked
/// up once.
fn identify(files: &[Cached]) -> Result<Songs> {
    let path = system::cache_directory()?.join("apple-music-songs.json");
    let mut songs: Songs = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let unknown: Vec<&str> = files
        .iter()
        .map(|file| file.id.as_str())
        .filter(|id| !songs.contains_key(*id))
        .collect();
    if unknown.is_empty() {
        return Ok(songs);
    }
    for ids in unknown.chunks(LOOKUP_LIMIT) {
        let found = look_up(ids)?;
        songs.extend(
            ids.iter()
                .map(|id| ((*id).to_owned(), found.get(*id).cloned())),
        );
    }
    songs.retain(|id, _| files.iter().any(|file| file.id == *id));
    system::replace_file(&path, &serde_json::to_string(&songs)?)?;
    Ok(songs)
}

fn look_up(ids: &[&str]) -> Result<HashMap<String, Song>> {
    #[derive(Deserialize)]
    struct Answer {
        results: Vec<Found>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Found {
        track_id: Option<u64>,
        track_name: Option<String>,
        artist_name: Option<String>,
        track_time_millis: Option<u64>,
    }

    // Titles are translated per store, so ask the one the user likely uses.
    let body = http::get(&format!(
        "https://itunes.apple.com/lookup?id={}&country={}&lang={}",
        ids.join(","),
        system::region().unwrap_or_else(|| "US".into()),
        system::display_language().store_locale(),
    ))?;
    let answer: Answer = serde_json::from_str(&body).context("unexpected lookup answer")?;
    Ok(answer
        .results
        .into_iter()
        .filter_map(|found| {
            Some((
                found.track_id?.to_string(),
                Song {
                    title: found.track_name?,
                    artist: found.artist_name?,
                    milliseconds: found.track_time_millis?,
                },
            ))
        })
        .collect())
}

/// The file for the playing song. Its length must match, and so must its title
/// or artist, or the time it was written when the names are in another language.
fn choose<'a>(files: &'a [Cached], songs: &Songs, query: &Query) -> Option<&'a Cached> {
    let (title, artist) = (
        normalize(&query.track.title),
        normalize(&query.track.artist),
    );
    files
        .iter()
        .filter_map(|file| {
            let song = songs.get(&file.id).and_then(Option::as_ref);
            if let (Some(song), Some(length)) = (song, query.duration)
                && Duration::from_millis(song.milliseconds).abs_diff(length) > LENGTH_TOLERANCE
            {
                return None;
            }
            let same_title = song.is_some_and(|song| normalize(&song.title) == title);
            let same_artist = song.is_some_and(|song| normalize(&song.artist) == artist);
            let distance = match file.modified.duration_since(query.started) {
                Ok(after) => after,
                Err(before) => before.duration(),
            };
            let just_written = distance <= DOWNLOAD_WINDOW;
            (same_title || same_artist || just_written)
                .then_some(((same_title, same_artist, just_written), file))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, file)| file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Track;

    fn file(id: &str, modified: SystemTime) -> Cached {
        Cached {
            id: id.into(),
            modified,
            ttml: String::new(),
        }
    }

    fn song(title: &str, artist: &str, milliseconds: u64) -> Song {
        Song {
            title: title.into(),
            artist: artist.into(),
            milliseconds,
        }
    }

    fn query(title: &str, artist: &str, seconds: u64, started: SystemTime) -> Query {
        Query {
            source: String::new(),
            track: Track {
                title: title.into(),
                artist: artist.into(),
                album: String::new(),
            },
            duration: Some(Duration::from_secs(seconds)),
            started,
        }
    }

    #[test]
    fn the_playing_song_is_picked_from_the_cache() {
        let now = SystemTime::now();
        let old = now - Duration::from_hours(5);
        let files = [
            file("1", old),
            file("2", old),
            file("3", now),
            file("4", old),
        ];
        let songs = Songs::from([
            ("1".into(), Some(song("Algernon", "요루시카", 253_540))),
            ("2".into(), Some(song("Same Length", "Someone", 253_100))),
            ("3".into(), Some(song("Matasaburo", "요루시카", 229_360))),
            ("4".into(), None),
        ]);
        let pick = |query: &Query| choose(&files, &songs, query).map(|file| file.id.clone());
        assert_eq!(
            pick(&query("Algernon", "요루시카", 253, old)).as_deref(),
            Some("1")
        );
        // Another language's title, identified by the download.
        assert_eq!(
            pick(&query("又三郎", "ヨルシカ", 229, now)).as_deref(),
            Some("3")
        );
        // A song without lyrics must not borrow another's.
        assert_eq!(pick(&query("Instrumental", "Nobody", 253, now)), None);
        assert_eq!(pick(&query("Algernon", "요루시카", 300, now)), None);
    }

    /// Needs the network and an Apple Music that has played this song.
    #[test]
    #[ignore = "depends on this PC"]
    fn finds_a_song_in_the_real_cache() {
        let name = |key, default: &str| std::env::var(key).unwrap_or_else(|_| default.into());
        crate::platform::winrt::join_apartment().unwrap();
        let mut query = query(
            &name("KANADE_TITLE", "Algernon"),
            &name("KANADE_ARTIST", "요루시카"),
            name("KANADE_SECONDS", "253").parse().unwrap(),
            SystemTime::UNIX_EPOCH,
        );
        query.source = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App".into();
        let lyrics = find(&query).unwrap();
        let first = lyrics.first_sung().unwrap();
        assert!(
            lyrics
                .fill(lyrics.index_at(first).unwrap(), first)
                .is_some()
        );
    }

    #[test]
    fn other_players_have_no_such_cache() {
        assert_eq!(cache_folder("Spotify.exe"), None);
        assert_eq!(cache_folder("SpotifyAB.SpotifyMusic_x!Spotify"), None);
    }
}
