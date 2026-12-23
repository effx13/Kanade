//! Synced lyrics from [LRCLIB](https://lrclib.net), a free community database.

mod lrc;
mod lrclib;

pub use lrc::Lyrics;
pub use lrclib::fetch;
