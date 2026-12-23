//! Puts a GPUI window inside the taskbar. As a child it hides, slides and
//! stacks with the taskbar, including below full-screen apps.
#![allow(unsafe_code, reason = "calls Win32 through the windows crate")]

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail};
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WAIT_TIMEOUT, WPARAM},
    Graphics::Gdi::ValidateRect,
    UI::{
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{
            GWL_EXSTYLE, GWL_STYLE, HWND_TOP, IsWindow, MA_NOACTIVATE, MWMO_INPUTAVAILABLE,
            MsgWaitForMultipleObjectsEx, QS_ALLINPUT, QS_PAINT, SW_HIDE, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_SHOWWINDOW, SetParent, SetWindowLongPtrW, SetWindowPos, ShowWindow,
            WM_MOUSEACTIVATE, WM_PAINT, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE,
            WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
        },
    },
};

use super::taskbar::Dock;

/// The shortest time between two paints, about 30 a second, and 60 while
/// something moves.
const PAINT_INTERVAL: Duration = Duration::from_millis(32);
const SMOOTH_INTERVAL: Duration = Duration::from_millis(15);

thread_local! {
    static SMOOTH: Cell<bool> = const { Cell::new(false) };
    static LAST_PAINT: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Paints more often from now on, or less again. Call on the UI thread.
pub fn set_smooth(smooth: bool) {
    SMOOTH.set(smooth);
}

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
        // SAFETY: the handle belongs to this thread. `filter_messages` is a
        // static function that needs no data.
        unsafe {
            SetWindowLongPtrW(self.0, GWL_STYLE, style);
            SetWindowLongPtrW(self.0, GWL_EXSTYLE, ex_style);
            SetParent(self.0, Some(dock.taskbar.hwnd()))
                .context("the taskbar refused the widget")?;
            SetWindowSubclass(self.0, Some(filter_messages), 1, 0)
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

/// Changes two GPUI habits that suit an app's own window but not a widget.
///
/// It activates its windows on click, which would take the focus from the app
/// the user is working in. It also invalidates every window at each refresh of
/// the display, changed or not. A skipped paint is not lost, because the next
/// refresh asks again.
unsafe extern "system" fn filter_messages(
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
    if message == WM_PAINT && !wait_to_paint() {
        // SAFETY: Windows passed in a live window. Without this it would send
        // the message again at once.
        let _ = unsafe { ValidateRect(Some(window), None) };
        return LRESULT(0);
    }
    // SAFETY: forwards the arguments Windows passed in.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

/// Sleeps until the next paint is due. Returns false if another message came
/// first, which must not wait for the paint.
///
/// The window stays invalid during the sleep, so the display's refreshes
/// don't wake the thread. Skipping paints without sleeping saved little,
/// because most of the cost was waking up.
fn wait_to_paint() -> bool {
    let interval = if SMOOTH.get() {
        SMOOTH_INTERVAL
    } else {
        PAINT_INTERVAL
    };
    let due = LAST_PAINT.get().map(|last| last + interval);
    let left = due.map_or(Duration::ZERO, |due| {
        due.saturating_duration_since(Instant::now())
    });
    if !left.is_zero() {
        let milliseconds = u32::try_from(left.as_millis()).unwrap_or(0) + 1;
        let other_messages = QS_ALLINPUT & !QS_PAINT;
        // SAFETY: waits on this thread's message queue and no handles.
        let woken = unsafe {
            MsgWaitForMultipleObjectsEx(None, milliseconds, other_messages, MWMO_INPUTAVAILABLE)
        };
        if woken != WAIT_TIMEOUT {
            return false;
        }
    }
    LAST_PAINT.set(Some(Instant::now()));
    true
}
