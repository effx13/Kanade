//! User preferences and the JSON file that carries them.
//!
//! The settings window and the widget run as separate processes, and this file
//! is their only contract: the window writes it, the widget watches it.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use crate::{i18n::Language, platform::system::replace_file};

pub const WIDTH_RANGE: std::ops::RangeInclusive<u16> = 160..=640;
pub const OFFSET_RANGE: std::ops::RangeInclusive<u16> = 0..=1200;
pub const TEXT_SIZE_RANGE: std::ops::RangeInclusive<u8> = 10..=16;
pub const LYRICS_SHIFT_RANGE: std::ops::RangeInclusive<i16> = -3000..=3000;
pub const RADIUS_RANGE: std::ops::RangeInclusive<u8> = 0..=20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `None` follows the Windows display language.
    pub language: Option<Language>,
    /// The settings window's theme.
    pub theme: ThemeChoice,
    /// The widget's theme, where `System` matches the taskbar it sits on.
    pub widget_theme: ThemeChoice,
    pub accent: Accent,
    pub side: Side,
    /// Logical pixels between the widget and the edge it is docked to.
    pub offset: u16,
    /// Which taskbar hosts the widget, with 0 being the primary one.
    pub display: usize,
    pub width: u16,
    pub text_size: u8,
    pub artwork_radius: u8,
    pub background: Background,
    pub layout: Layout,
    pub progress_bar: bool,
    pub lyrics: LyricsMode,
    /// Gives the buttons' space to lyrics until the pointer comes.
    pub lyrics_hide_buttons: bool,
    /// Milliseconds by which lyrics run ahead, or behind when negative.
    pub lyrics_shift: i16,
    pub show_when_idle: bool,
    /// App user model ids whose playback is ignored.
    pub hidden_sources: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: None,
            theme: ThemeChoice::System,
            widget_theme: ThemeChoice::System,
            accent: Accent::default(),
            side: Side::Right,
            offset: 0,
            display: 0,
            width: 340,
            text_size: 12,
            artwork_radius: 6,
            background: Background::Hover,
            layout: Layout::default(),
            progress_bar: true,
            lyrics: LyricsMode::Off,
            lyrics_hide_buttons: true,
            lyrics_shift: 0,
            show_when_idle: true,
            hidden_sources: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Background {
    None,
    Hover,
    Always,
}

/// Where synced lyrics go. Every mode fits the two text lines a taskbar has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricsMode {
    Off,
    /// The current line replaces the artist.
    BelowTitle,
    /// The current and next lines replace both title and artist.
    TwoLines,
}

/// An `0xRRGGBB` color, stored as `"#RRGGBB"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Accent(pub u32);

impl Accent {
    pub const PRESETS: [Self; 6] = [
        Self(0x00FE_E7B5),
        Self(0x00FF_C9C9),
        Self(0x00E3_CCF4),
        Self(0x00BF_D9FF),
        Self(0x00B5_EAD7),
        Self(0x00D9_D9D9),
    ];
}

impl Default for Accent {
    fn default() -> Self {
        Self::PRESETS[0]
    }
}

impl TryFrom<String> for Accent {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.strip_prefix('#')
            .filter(|hex| hex.len() == 6)
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(Self)
            .ok_or_else(|| format!("expected a color like #FEE7B5, got {text:?}"))
    }
}

impl From<Accent> for String {
    fn from(accent: Accent) -> Self {
        format!("#{:06X}", accent.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Item {
    Artwork,
    Text,
    Time,
    Shuffle,
    Previous,
    PlayPause,
    Next,
    Repeat,
}

impl Item {
    pub const ALL: [Self; 8] = [
        Self::Artwork,
        Self::Text,
        Self::Time,
        Self::Shuffle,
        Self::Previous,
        Self::PlayPause,
        Self::Next,
        Self::Repeat,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub item: Item,
    pub visible: bool,
}

/// The widget's items from left to right. Holds every [`Item`] exactly once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<Slot>", into = "Vec<Slot>")]
pub struct Layout(Vec<Slot>);

impl Default for Layout {
    fn default() -> Self {
        Self(
            Item::ALL
                .map(|item| Slot {
                    item,
                    visible: item != Item::Time,
                })
                .to_vec(),
        )
    }
}

impl From<Vec<Slot>> for Layout {
    /// Drops duplicates and appends missing items, so a hand-edited or older
    /// file still yields a complete layout.
    fn from(slots: Vec<Slot>) -> Self {
        let mut layout: Vec<Slot> = Vec::with_capacity(Item::ALL.len());
        for slot in slots.into_iter().chain(Self::default().0) {
            if layout.iter().all(|known| known.item != slot.item) {
                layout.push(slot);
            }
        }
        Self(layout)
    }
}

impl From<Layout> for Vec<Slot> {
    fn from(layout: Layout) -> Self {
        layout.0
    }
}

impl Layout {
    pub fn slots(&self) -> &[Slot] {
        &self.0
    }

    pub fn visible(&self) -> impl Iterator<Item = Item> + '_ {
        self.0
            .iter()
            .filter(|slot| slot.visible)
            .map(|slot| slot.item)
    }

    pub fn set_visible(&mut self, item: Item, visible: bool) {
        if let Some(slot) = self.0.iter_mut().find(|slot| slot.item == item) {
            slot.visible = visible;
        }
    }

    /// Swaps `item` with its neighbor. Does nothing at either end.
    pub fn shift(&mut self, item: Item, towards: Side) {
        let Some(from) = self.0.iter().position(|slot| slot.item == item) else {
            return;
        };
        let to = match towards {
            Side::Left => from.checked_sub(1),
            Side::Right => Some(from + 1).filter(|to| *to < self.0.len()),
        };
        if let Some(to) = to {
            self.0.swap(from, to);
        }
    }
}

impl Settings {
    pub fn directory() -> Result<PathBuf> {
        let base = std::env::var_os("APPDATA").context("APPDATA is not set")?;
        Ok(Path::new(&base).join("Kanade"))
    }

    pub fn path() -> Result<PathBuf> {
        Ok(Self::directory()?.join("settings.json"))
    }

    /// Reads `path`. A missing file yields the defaults, a malformed one an error.
    pub fn load(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => {
                return Err(error).with_context(|| format!("cannot read {}", path.display()));
            }
        };
        let settings: Self = serde_json::from_str(&text)
            .with_context(|| format!("cannot parse {}", path.display()))?;
        Ok(settings.clamped())
    }

    /// Replaces `path` in one step, so the watching widget never reads half a file.
    pub fn save(&self, path: &Path) -> Result<()> {
        replace_file(path, &serde_json::to_string_pretty(self)?)
    }

    fn clamped(mut self) -> Self {
        self.width = self.width.clamp(*WIDTH_RANGE.start(), *WIDTH_RANGE.end());
        self.offset = self.offset.min(*OFFSET_RANGE.end());
        self.text_size = self
            .text_size
            .clamp(*TEXT_SIZE_RANGE.start(), *TEXT_SIZE_RANGE.end());
        self.lyrics_shift = self
            .lyrics_shift
            .clamp(*LYRICS_SHIFT_RANGE.start(), *LYRICS_SHIFT_RANGE.end());
        self.artwork_radius = self.artwork_radius.min(*RADIUS_RANGE.end());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Settings {
        serde_json::from_str::<Settings>(text).unwrap().clamped()
    }

    #[test]
    fn saved_settings_load_back_unchanged() {
        let directory = std::env::temp_dir().join(format!("kanade-test-{}", std::process::id()));
        let path = directory.join("settings.json");
        let mut settings = Settings {
            language: Some(Language::Japanese),
            accent: Accent(0x00BF_D9FF),
            lyrics: LyricsMode::TwoLines,
            hidden_sources: vec!["Chrome".into()],
            ..Settings::default()
        };
        settings.layout.set_visible(Item::Shuffle, false);
        settings.save(&path).unwrap();
        // A second save must replace the existing file.
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), settings);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn missing_file_and_missing_fields_use_defaults() {
        assert_eq!(
            Settings::load(Path::new("does/not/exist.json")).unwrap(),
            Settings::default()
        );
        assert_eq!(parse(r#"{"width": 300}"#).text_size, 12);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let settings = parse(r#"{"width": 9000, "text_size": 1, "artwork_radius": 200}"#);
        assert_eq!(
            (settings.width, settings.text_size, settings.artwork_radius),
            (640, 10, 20)
        );
    }

    #[test]
    fn malformed_accent_is_rejected() {
        assert!(serde_json::from_str::<Settings>(r#"{"accent": "teal"}"#).is_err());
        assert_eq!(
            parse(r##"{"accent": "#fee7b5"}"##).accent,
            Accent::default()
        );
    }

    #[test]
    fn partial_layout_is_completed_without_duplicates() {
        let settings = parse(
            r#"{"layout": [{"item":"next","visible":true},{"item":"next","visible":false},{"item":"artwork","visible":false}]}"#,
        );
        let items: Vec<_> = settings
            .layout
            .slots()
            .iter()
            .map(|slot| slot.item)
            .collect();
        assert_eq!(items.len(), Item::ALL.len());
        assert_eq!(items[..2], [Item::Next, Item::Artwork]);
        assert!(settings.layout.visible().any(|item| item == Item::Next));
        assert!(settings.layout.visible().all(|item| item != Item::Artwork));
    }

    #[test]
    fn shifting_stops_at_the_ends() {
        let mut layout = Layout::default();
        layout.shift(Item::Artwork, Side::Left);
        layout.shift(Item::Repeat, Side::Right);
        assert_eq!(layout, Layout::default());
        layout.shift(Item::Text, Side::Left);
        assert_eq!(layout.slots()[0].item, Item::Text);
    }
}
