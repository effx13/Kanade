//! Coordination between the widget process and the settings process.
#![allow(unsafe_code, reason = "calls Win32 through the windows crate")]

use std::{path::Path, process::Command, thread};

use anyhow::{Context as _, Result};
use async_channel as channel;
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0},
        Storage::FileSystem::{
            FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
            FindFirstChangeNotificationW, FindNextChangeNotification,
        },
        System::Threading::{
            CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
            WaitForMultipleObjects,
        },
        UI::WindowsAndMessaging::{FindWindowW, SW_RESTORE, SetForegroundWindow, ShowWindow},
    },
    core::{HSTRING, Owned, PCWSTR, w},
};

const WIDGET_LOCK: PCWSTR = w!("Local\\KanadeWidget");
const SETTINGS_LOCK: PCWSTR = w!("Local\\KanadeSettings");
const QUIT_EVENT: PCWSTR = w!("Local\\KanadeQuit");
pub const SETTINGS_ARGUMENT: &str = "--settings";

/// Held for as long as this process plays its role.
pub struct Lock(
    #[expect(dead_code, reason = "closing the handle releases the role")] Owned<HANDLE>,
);

/// `None` when another process is the widget already.
pub fn claim_widget() -> Result<Option<Lock>> {
    claim(WIDGET_LOCK)
}

/// `None` when a settings window is open already.
pub fn claim_settings() -> Result<Option<Lock>> {
    claim(SETTINGS_LOCK)
}

fn claim(name: PCWSTR) -> Result<Option<Lock>> {
    // SAFETY: `name` is a static string. `GetLastError` runs right after the
    // call whose outcome it reports, and `Owned` takes over a fresh handle.
    unsafe {
        let handle = CreateMutexW(None, false, name).context("cannot create the instance lock")?;
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        let handle = Owned::new(handle);
        Ok((!taken).then_some(Lock(handle)))
    }
}

pub fn open_settings() -> Result<()> {
    let program = std::env::current_exe().context("cannot find the program's path")?;
    Command::new(program)
        .arg(SETTINGS_ARGUMENT)
        .spawn()
        .context("cannot start the settings window")?;
    Ok(())
}

pub fn focus_settings(titles: impl IntoIterator<Item = &'static str>) {
    for title in titles {
        // SAFETY: the title outlives the call, and a stale handle only fails.
        unsafe {
            if let Ok(window) = FindWindowW(None, &HSTRING::from(title)) {
                let _ = ShowWindow(window, SW_RESTORE);
                let _ = SetForegroundWindow(window);
                return;
            }
        }
    }
}

/// Asks a running widget to quit. Does nothing when there is none.
pub fn quit_widget() {
    // SAFETY: the name is static and `Owned` closes the handle it was given.
    unsafe {
        if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, QUIT_EVENT) {
            let event = Owned::new(event);
            let _ = SetEvent(*event);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    SettingsChanged,
    Quit,
}

/// Reports changes to files in `directory` and quit requests.
pub fn watch(directory: &Path) -> Result<channel::Receiver<Signal>> {
    std::fs::create_dir_all(directory)
        .with_context(|| format!("cannot create {}", directory.display()))?;
    let path = HSTRING::from(directory);
    let (signals, receiver) = channel::unbounded();
    thread::Builder::new()
        .name("signals".into())
        .spawn(move || {
            // SAFETY: both handles stay open for the thread's lifetime, and
            // `path` outlives the call that reads it.
            unsafe {
                let Ok(changes) = FindFirstChangeNotificationW(
                    &path,
                    false,
                    FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                ) else {
                    return;
                };
                let Ok(quit) = CreateEventW(None, false, false, QUIT_EVENT) else {
                    return;
                };
                loop {
                    let wait = WaitForMultipleObjects(&[changes, quit], false, INFINITE);
                    let signal = if wait == WAIT_OBJECT_0 {
                        Signal::SettingsChanged
                    } else {
                        Signal::Quit
                    };
                    if signals.send_blocking(signal).is_err()
                        || signal == Signal::Quit
                        || FindNextChangeNotification(changes).is_err()
                    {
                        return;
                    }
                }
            }
        })?;
    Ok(receiver)
}
