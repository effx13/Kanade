//! Synced lyrics, from the best source that has the song.
//!
//! Apple Music keeps the lyrics it shows in a cache on this PC, timed to the
//! syllable. For other players there is the community's
//! [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db), also timed to the
//! syllable, and [LRCLIB](https://lrclib.net), which knows far more songs but
//! only times whole lines.

mod amll;
mod apple_music;
mod http;
mod lrc;
mod lrclib;
mod terms;
mod text;
mod ttml;

use std::time::{Duration, SystemTime};

use anyhow::Result;

use crate::{
    media::Track,
    platform::{system, winrt::join_apartment},
};
pub use text::{Fill, Lyrics};

/// How far the first lines of two versions may be apart and still be timed to
/// the same recording.
const START_TOLERANCE: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug)]
pub struct Query {
    /// The player's app user model id.
    pub source: String,
    pub track: Track,
    pub duration: Option<Duration>,
    /// When the song began, assuming it played without seeking.
    pub started: SystemTime,
}

/// Looks up synced lyrics. Blocks, so call it off the UI thread.
pub fn fetch(query: &Query) -> Result<Option<Lyrics>> {
    join_apartment()?;
    if let Some(lyrics) = apple_music::find(query) {
        return Ok(Some(lyrics));
    }
    let syllables = amll::find(query).unwrap_or_else(|error| {
        system::log(&format!("no lyrics from AMLL TTML DB: {error:#}"));
        None
    });
    let lines = lrclib::find(query);
    Ok(match (syllables, lines) {
        (Some(syllables), Ok(Some(lines))) if !same_recording(&syllables, &lines) => Some(lines),
        (Some(syllables), _) => Some(syllables),
        (None, lines) => lines?,
    })
}

/// AMLL TTML DB doesn't tell a recording's length, so a music video with an
/// intro would get the album's timing. LRCLIB's lyrics match the length.
fn same_recording(a: &Lyrics, b: &Lyrics) -> bool {
    match (a.first_sung(), b.first_sung()) {
        (Some(a), Some(b)) => a.abs_diff(b) <= START_TOLERANCE,
        _ => true,
    }
}
