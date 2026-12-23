//! Puts a GPUI window inside the taskbar. As a child it hides, slides and
//! stacks with the taskbar, including below full-screen apps.
#![allow(unsafe_code, reason = "calls Win32 through the windows crate")]

use anyhow::{Context as _, Result, bail};
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{
            GWL_EXSTYLE, GWL_STYLE, HWND_TOP, IsWindow, MA_NOACTIVATE, SW_HIDE, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_SHOWWINDOW, SetParent, SetWindowLongPtrW, SetWindowPos, ShowWindow,
            WM_MOUSEACTIVATE, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE,
            WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
        },
    },
};

use super::taskbar::Dock;

/// The native side of the widget's window.
///
/// Moving or showing it calls straight back into GPUI, so do that only while
/// no GPUI context is borrowed, such as between `await`s of a foreground task.
#[derive(Clone, Copy, Debug)]
pub struct HostedWindow(HWND);

impl HostedWindow {
    pub fn new(window: &Window) -> Result<Self> {
        // `Window` has an inherent method of the same name.
        let handle = HasWindowHandle::window_handle(window)
            .map_err(|error| anyhow::anyhow!("the window has no handle: {error}"))?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            bail!("not a Win32 window");
        };
        Ok(Self(HWND(handle.hwnd.get() as *mut _)))
    }

    /// Makes the window a child of the taskbar. Call once.
    pub fn embed(self, dock: &Dock) -> Result<()> {
        let style = (WS_CHILD | WS_CLIPSIBLINGS).0 as isize;
        let ex_style = (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP).0 as isize;
        // SAFETY: the handle belongs to this thread. `keep_inactive` is a
        // static function that needs no data.
        unsafe {
            SetWindowLongPtrW(self.0, GWL_STYLE, style);
            SetWindowLongPtrW(self.0, GWL_EXSTYLE, ex_style);
            SetParent(self.0, Some(dock.taskbar.hwnd()))
                .context("the taskbar refused the widget")?;
            SetWindowSubclass(self.0, Some(keep_inactive), 1, 0)
                .ok()
                .context("cannot filter window messages")
        }
    }

    pub fn show_at(self, dock: &Dock) -> Result<()> {
        // SAFETY: a stale handle makes the call fail.
        unsafe {
            SetWindowPos(
                self.0,
                Some(HWND_TOP),
                dock.left,
                0,
                dock.width,
                dock.height,
                SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            )
        }
        .context("cannot move the widget")
    }

    pub fn hide(self) {
        // SAFETY: a stale handle makes the call fail.
        let _ = unsafe { ShowWindow(self.0, SW_HIDE) };
    }

    /// False once Explorer restarted and took its child windows with it.
    pub fn exists(self) -> bool {
        // SAFETY: any value is allowed; the call only checks it.
        unsafe { IsWindow(Some(self.0)) }.as_bool()
    }
}

/// GPUI activates its windows on click, which would take the focus from the
/// app the user is working in.
unsafe extern "system" fn keep_inactive(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    // SAFETY: forwards the arguments Windows passed in.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}
