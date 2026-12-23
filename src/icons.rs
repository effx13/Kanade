//! The Phosphor icons this app draws, and the asset source that serves them.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString, assets::Assets};
use phosphor_svgs::style::{bold, fill, regular};

macro_rules! icons {
    ($($name:ident => $svg:expr),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon { $($name),* }

        impl Icon {
            const ALL: &[Self] = &[$(Self::$name),*];

            pub const fn path(self) -> &'static str {
                match self { $(Self::$name => concat!("kanade/", stringify!($name), ".svg")),* }
            }

            const fn svg(self) -> &'static str {
                match self { $(Self::$name => $svg),* }
            }
        }
    };
}

icons! {
    Play => fill::PLAY,
    Pause => fill::PAUSE,
    Previous => fill::SKIP_BACK,
    Next => fill::SKIP_FORWARD,
    Shuffle => bold::SHUFFLE,
    Repeat => bold::REPEAT,
    RepeatOne => bold::REPEAT_ONCE,
    Music => fill::MUSIC_NOTES,
    General => regular::GEAR_SIX,
    Appearance => regular::PALETTE,
    Layout => regular::COLUMNS,
    Lyrics => regular::MICROPHONE_STAGE,
    Sources => regular::SPEAKER_HIGH,
    About => regular::INFO,
    MoveLeft => bold::CARET_LEFT,
    MoveRight => bold::CARET_RIGHT,
}

/// Serves [`Icon`]s, then falls back to the icons GPUI Kit's components use.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Icon::ALL.iter().find(|icon| icon.path() == path) {
            Some(icon) => Ok(Some(Cow::Borrowed(icon.svg().as_bytes()))),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Assets.list(path)
    }
}
