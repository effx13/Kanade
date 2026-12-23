//! Small questions for Windows: names, languages, colors, startup.
#![allow(unsafe_code, reason = "calls Win32 through the windows crate")]

use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        Globalization::{GetUserDefaultGeoName, GetUserDefaultUILanguage},
        System::{
            Com::CoTaskMemFree,
            Registry::{
                HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegDeleteKeyValueW,
                RegGetValueW, RegSetKeyValueW,
            },
        },
        UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY},
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::i18n::Language;

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("Kanade");

/// `%LOCALAPPDATA%\Kanade`, for files that may be deleted at any time.
pub fn cache_directory() -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    Ok(Path::new(&base).join("Kanade"))
}

/// Writes `path` in one step, so that nobody reads half a file.
pub fn replace_file(path: &Path, text: &str) -> Result<()> {
    let directory = path.parent().context("the file has no folder")?;
    fs::create_dir_all(directory)
        .with_context(|| format!("cannot create {}", directory.display()))?;
    let staged = path.with_extension("tmp");
    fs::write(&staged, text).with_context(|| format!("cannot write {}", staged.display()))?;
    fs::rename(&staged, path).with_context(|| format!("cannot replace {}", path.display()))
}

/// Appends to `%LOCALAPPDATA%\Kanade\kanade.log`. The app has no console.
///
/// Not in the settings directory: the widget reloads when a file there
/// changes, so logging a failed reload would trigger the next one.
pub fn log(message: &str) {
    let Ok(directory) = cache_directory() else {
        return;
    };
    // Logging is best effort: a full disk must not take the widget down.
    let _ = fs::create_dir_all(&directory);
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join("kanade.log"))
    {
        let _ = writeln!(file, "{message}");
    }
}

pub fn display_language() -> Language {
    // SAFETY: takes no arguments and only reads the user's setting.
    let id = unsafe { GetUserDefaultUILanguage() };
    // The low ten bits hold the primary language.
    Language::from_locale(match id & 0x3FF {
        0x12 => "ko",
        0x11 => "ja",
        _ => "en",
    })
}

/// The user's country as a two-letter code, if Windows knows it.
pub fn region() -> Option<String> {
    let mut name = [0; 8];
    // SAFETY: the call gets the buffer's length with the buffer.
    let length = unsafe { GetUserDefaultGeoName(&mut name) };
    // The length includes the terminating zero.
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    let name = String::from_utf16(name.get(..length)?).ok()?;
    // Regions such as "Europe" have numbers for names.
    (name.len() == 2).then_some(name)
}

/// Whether the taskbar, unlike apps, uses the light theme.
pub fn taskbar_is_light() -> bool {
    let mut value = 0u32;
    let mut size = u32::try_from(size_of::<u32>()).unwrap_or(4);
    // SAFETY: `value` and `size` outlive the call, and `size` is `value`'s size.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&raw mut size),
        )
    };
    status == ERROR_SUCCESS && value != 0
}

/// The name an app has in the Start menu, or one made from its id.
pub fn app_name(id: &str) -> String {
    shell_name(id)
        .filter(|name| !name.is_empty() && name != id)
        .unwrap_or_else(|| name_from_id(id))
}

fn shell_name(id: &str) -> Option<String> {
    let path = HSTRING::from(format!("shell:AppsFolder\\{id}"));
    // SAFETY: `path` outlives the call. The returned string is copied before it
    // is freed, once, by the allocator the shell documents for it.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&path, None).ok()?;
        let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let copy = name.to_string().ok();
        CoTaskMemFree(Some(name.as_ptr().cast()));
        copy
    }
}

fn name_from_id(id: &str) -> String {
    let file = id.rsplit('\\').next().unwrap_or(id);
    let name = file.split('!').next().unwrap_or(file);
    let name = name.strip_suffix(".exe").unwrap_or(name);
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

pub fn launches_at_startup() -> bool {
    // SAFETY: only asks whether the value exists, so no buffer is passed.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            RUN_VALUE,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    };
    status == ERROR_SUCCESS
}

pub fn set_launch_at_startup(enabled: bool) -> Result<()> {
    if enabled {
        let program = std::env::current_exe().context("cannot find the program's path")?;
        set_run_value(&program)
    } else {
        // SAFETY: the key and value names are static strings.
        let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE) };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        status.ok().context("cannot remove the startup entry")
    }
}

fn set_run_value(program: &Path) -> Result<()> {
    let command = HSTRING::from(format!("\"{}\"", program.display()));
    // The stored size counts bytes and includes the terminating zero.
    let size = u32::try_from((command.len() + 1) * size_of::<u16>())?;
    // SAFETY: `command` is zero terminated and holds `size` readable bytes.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            RUN_VALUE,
            REG_SZ.0,
            Some(command.as_ptr().cast()),
            size,
        )
    };
    status.ok().context("cannot write the startup entry")
}

#[cfg(test)]
mod tests {
    use super::name_from_id;

    #[test]
    fn unregistered_apps_get_a_readable_name() {
        assert_eq!(name_from_id("cider.exe"), "Cider");
        assert_eq!(name_from_id("C:\\Apps\\foobar2000.exe"), "Foobar2000");
        assert_eq!(name_from_id("Vendor.Player_abc!App"), "Vendor.Player_abc");
        assert_eq!(name_from_id(""), "");
    }
}
