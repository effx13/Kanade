//! The native context menu. It runs its own message loop, so it gets its own
//! thread instead of re-entering GPUI's.
#![allow(unsafe_code, reason = "calls Win32 through the windows crate")]

use std::thread;

use anyhow::{Context as _, Result};
use async_channel as channel;
use windows::{
    Win32::{
        Foundation::{LPARAM, POINT, WPARAM},
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
        UI::WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, CreateWindowExW, DestroyMenu, DestroyWindow,
            GetCursorPos, HMENU, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, PostMessageW,
            SetForegroundWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
            TrackPopupMenuEx, WM_NULL, WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
    core::{HSTRING, PCSTR, w},
};

#[derive(Clone, Debug)]
pub enum Entry<A> {
    Action {
        label: String,
        checked: bool,
        action: A,
    },
    Submenu {
        label: String,
        entries: Vec<Entry<A>>,
    },
    Separator,
}

/// Opens a menu at the pointer. The receiver yields the chosen action, or
/// closes without one when the menu is dismissed.
pub fn open<A: Send + 'static>(entries: Vec<Entry<A>>, dark: bool) -> channel::Receiver<A> {
    let (choice, receiver) = channel::bounded(1);
    thread::spawn(move || {
        if let Ok(Some(action)) = run(entries, dark) {
            let _ = choice.send_blocking(action);
        }
    });
    receiver
}

fn run<A>(entries: Vec<Entry<A>>, dark: bool) -> Result<Option<A>> {
    set_dark(dark);
    let mut actions = Vec::new();
    // SAFETY: the menu and its owner window are created, used and destroyed on
    // this thread, and every string outlives the call that copies it.
    unsafe {
        let menu = build(entries, &mut actions)?;
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(GetModuleHandleW(None)?.into()),
            None,
        )?;
        let mut pointer = POINT::default();
        GetCursorPos(&raw mut pointer)?;
        // Without the foreground the menu would stay open after a click away.
        let _ = SetForegroundWindow(owner);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
        let chosen = TrackPopupMenuEx(menu, flags.0, pointer.x, pointer.y, owner, None).0;
        // Documented follow-up that lets the next menu open right away.
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        let _ = DestroyWindow(owner);
        // Commands count from 1, because 0 means dismissed.
        let index = usize::try_from(chosen).unwrap_or(0).checked_sub(1);
        Ok(index
            .filter(|index| *index < actions.len())
            .map(|index| actions.swap_remove(index)))
    }
}

/// # Safety
/// The caller must destroy the returned menu on this thread.
unsafe fn build<A>(entries: Vec<Entry<A>>, actions: &mut Vec<A>) -> Result<HMENU> {
    // SAFETY: labels outlive the calls that copy them, and a submenu's
    // ownership moves to its parent.
    unsafe {
        let menu = CreatePopupMenu().context("cannot create a menu")?;
        for entry in entries {
            match entry {
                Entry::Action {
                    label,
                    checked,
                    action,
                } => {
                    actions.push(action);
                    let flags = if checked {
                        MF_STRING | MF_CHECKED
                    } else {
                        MF_STRING
                    };
                    AppendMenuW(menu, flags, actions.len(), &escape(&label))?;
                }
                Entry::Submenu { label, entries } => {
                    let submenu = build(entries, actions)?;
                    AppendMenuW(menu, MF_POPUP, submenu.0 as usize, &escape(&label))?;
                }
                Entry::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, None)?,
            }
        }
        Ok(menu)
    }
}

/// Menus underline the letter after an ampersand.
fn escape(label: &str) -> HSTRING {
    HSTRING::from(label.replace('&', "&&"))
}

/// Win32 menus are light unless the process opts in through an export that is
/// only known by number. Explorer and most tray apps rely on it. When it is
/// missing the menu stays light.
fn set_dark(dark: bool) {
    const SET_PREFERRED_APP_MODE: usize = 135;
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    // SAFETY: since Windows 10 1903 the ordinal is
    // `SetPreferredAppMode(PreferredAppMode) -> PreferredAppMode`, both ints.
    unsafe {
        let Ok(theme) = LoadLibraryW(w!("uxtheme.dll")) else {
            return;
        };
        if let Some(function) = GetProcAddress(theme, PCSTR(SET_PREFERRED_APP_MODE as *const u8)) {
            let set_mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(function);
            set_mode(if dark { FORCE_DARK } else { FORCE_LIGHT });
        }
    }
}
