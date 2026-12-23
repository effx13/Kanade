#![windows_subsystem = "windows"]
//! Kanade, a now-playing widget for the Windows taskbar.

mod i18n;
mod icons;
mod lyrics;
mod media;
mod platform;
mod settings;
mod settings_window;
mod theme;
mod widget;

use anyhow::Result;

use i18n::Language;
use platform::{process, system};
use settings::Settings;

fn main() {
    if let Err(error) = run() {
        system::log(&format!("{error:#}"));
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let settings_path = Settings::path()?;
    if std::env::args().any(|argument| argument == process::SETTINGS_ARGUMENT) {
        let Some(_lock) = process::claim_settings()? else {
            process::focus_settings(
                Language::ALL.map(|language| language.strings().settings_title),
            );
            return Ok(());
        };
        settings_window::run(settings_path);
        return Ok(());
    }
    // Starting the app again is how to reach a hidden widget's settings.
    let Some(_lock) = process::claim_widget()? else {
        return process::open_settings();
    };
    widget::run(settings_path)
}
