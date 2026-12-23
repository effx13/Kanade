//! The app's colors. The only place with raw color values.

use gpui_kit::{
    App, Hsla, Rgba,
    component::{Theme, ThemeMode},
    rgb,
};

use crate::settings::{Accent, ThemeChoice};

const WHITE: u32 = 0x00FD_FDFD;
const INK: u32 = 0x0024_211B;
const NIGHT: u32 = 0x001C_1B19;
/// One step away from the page, for the sidebar.
const PAPER: u32 = 0x00F6_F4EF;
const MIDNIGHT: u32 = 0x0016_1513;
/// WCAG's minimum for controls and other graphics.
const MIN_CONTRAST: f32 = 3.;

/// What the widget paints with, on top of whatever the taskbar shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub text: Hsla,
    pub muted: Hsla,
    pub disabled: Hsla,
    pub hover: Hsla,
    /// A tint as faint as the one behind a hovered taskbar button.
    pub surface: Hsla,
    pub plate: Option<Hsla>,
    pub track: Hsla,
    pub accent: Hsla,
}

impl Palette {
    /// Follows the taskbar with [`ThemeChoice::System`]. A fixed theme brings
    /// its own plate, since its text may not be readable on the taskbar.
    pub fn new(choice: ThemeChoice, taskbar_is_light: bool, accent: Accent) -> Self {
        let light = is_light(choice, taskbar_is_light);
        let is_fixed = choice != ThemeChoice::System;
        let text = color(if light { INK } else { WHITE });
        let page = color(if light { WHITE } else { NIGHT });
        Self {
            text,
            muted: text.opacity(0.68),
            disabled: text.opacity(0.28),
            hover: text.opacity(0.1),
            surface: if is_fixed {
                page.opacity(0.85)
            } else {
                text.opacity(0.05)
            },
            plate: is_fixed.then(|| page.opacity(0.7)),
            track: text.opacity(0.18),
            accent: visible_accent(accent, light),
        }
    }
}

/// Dresses GPUI Kit's components for the settings window.
pub fn apply(light: bool, accent: Accent, cx: &mut App) {
    let mode = if light {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    Theme::change(mode, None, cx);
    let fill = color(accent.0);
    let line = visible_accent(accent, light);
    let shade = |amount| {
        let mut shaded = fill;
        shaded.l *= amount;
        shaded
    };
    Theme::update(cx, |theme| {
        if light {
            theme.background = color(WHITE);
            theme.foreground = color(INK);
            theme.sidebar = color(PAPER);
        } else {
            theme.background = color(NIGHT);
            theme.foreground = color(WHITE);
            theme.sidebar = color(MIDNIGHT);
        }
        // Switches and sliders sit right on the background, so they need the
        // visible accent. Buttons carry their own label and keep the true one.
        theme.primary = line;
        theme.ring = line;
        theme.slider_bar = line;
        theme.button_primary = fill;
        theme.button_primary_hover = shade(0.96);
        theme.button_primary_active = shade(0.92);
        theme.button_primary_foreground = color(INK);
    });
}

pub fn is_light(choice: ThemeChoice, system_is_light: bool) -> bool {
    match choice {
        ThemeChoice::System => system_is_light,
        ThemeChoice::Light => true,
        ThemeChoice::Dark => false,
    }
}

pub fn color(value: u32) -> Hsla {
    rgb(value).into()
}

pub fn to_accent(color: Hsla) -> Accent {
    let color: Rgba = color.into();
    let byte = |channel: f32| (channel.clamp(0., 1.) * 255.).round() as u32;
    Accent(byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b))
}

/// The accent, darkened or lightened until it stands out from the background.
fn visible_accent(accent: Accent, light: bool) -> Hsla {
    let background = rgb(if light { WHITE } else { NIGHT });
    let mut accent = color(accent.0);
    while contrast(accent.into(), background) < MIN_CONTRAST {
        accent.l += if light { -0.02 } else { 0.02 };
        if !(0. ..=1.).contains(&accent.l) {
            break;
        }
    }
    accent
}

fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Relative luminance as WCAG 2 defines it.
fn luminance(color: Rgba) -> f32 {
    let linear = |channel: f32| {
        if channel <= 0.040_45 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_visible_on_both_themes() {
        for accent in Accent::PRESETS
            .into_iter()
            .chain([Accent(0), Accent(0x00FF_FFFF)])
        {
            for (light, background) in [(true, WHITE), (false, NIGHT)] {
                let shown = visible_accent(accent, light);
                assert!(
                    contrast(shown.into(), rgb(background)) >= MIN_CONTRAST - 0.01,
                    "{accent:?} light={light}"
                );
            }
        }
    }

    #[test]
    fn only_a_fixed_theme_covers_the_taskbar() {
        let plate = |choice| Palette::new(choice, false, Accent::default()).plate;
        assert_eq!(plate(ThemeChoice::System), None);
        assert!(plate(ThemeChoice::Light).is_some());
    }

    #[test]
    fn colors_survive_the_picker() {
        for accent in Accent::PRESETS {
            assert_eq!(to_accent(color(accent.0)), accent);
        }
    }

    #[test]
    fn the_accent_is_untouched_where_it_already_works() {
        assert_eq!(
            visible_accent(Accent::default(), false),
            color(Accent::default().0)
        );
    }
}
