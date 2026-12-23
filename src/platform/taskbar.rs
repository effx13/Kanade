//! Finds the taskbars and keeps track of where the widget fits.
#![allow(unsafe_code, reason = "calls Win32 through the windows crate")]

use std::{sync::mpsc, thread, time::Duration};

use async_channel as channel;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        },
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                EnumChildWindows, FindWindowExW, GetWindowRect, GetWindowThreadProcessId,
                IsWindowVisible,
            },
        },
    },
    core::{BOOL, PCWSTR, w},
};

use super::{
    occupancy::ButtonReader,
    placement::{Request, Span, place},
    system,
};
use crate::settings::{Settings, Side};

const PRIMARY: PCWSTR = w!("Shell_TrayWnd");
const SECONDARY: PCWSTR = w!("Shell_SecondaryTrayWnd");
const TRAY: PCWSTR = w!("TrayNotifyWnd");
/// How often the taskbar is looked at. Nothing announces moving buttons.
const INTERVAL: Duration = Duration::from_secs(2);
const MIN_WIDTH: f32 = 140.;
const MARGIN: f32 = 4.;

/// A window handle that can travel to the UI thread, where it is only passed
/// back to Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taskbar(isize);

impl Taskbar {
    fn new(window: HWND) -> Self {
        Self(window.0 as isize)
    }

    pub fn hwnd(self) -> HWND {
        HWND(self.0 as *mut _)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dock {
    pub taskbar: Taskbar,
    pub dpi: u32,
    /// Physical pixels relative to the taskbar.
    pub left: i32,
    pub width: i32,
    pub height: i32,
}

impl Dock {
    pub fn scale(&self) -> f32 {
        scale(self.dpi)
    }
}

fn scale(dpi: u32) -> f32 {
    dpi as f32 / 96.
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Status {
    /// `None` while the taskbar is missing, vertical or full.
    pub dock: Option<Dock>,
    pub light: bool,
}

/// The part of [`Settings`] that decides the position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    pub side: Side,
    pub offset: u16,
    pub width: u16,
    pub display: usize,
}

impl From<&Settings> for Wish {
    fn from(settings: &Settings) -> Self {
        Self {
            side: settings.side,
            offset: settings.offset,
            width: settings.width,
            display: settings.display,
        }
    }
}

pub fn count() -> usize {
    find().len()
}

fn find() -> Vec<HWND> {
    let mut found = Vec::new();
    for class in [PRIMARY, SECONDARY] {
        let mut previous = None;
        // SAFETY: the class names are static, and a stale `previous` fails.
        while let Ok(window) = unsafe { FindWindowExW(None, previous, class, None) } {
            found.push(window);
            previous = Some(window);
        }
    }
    found
}

/// Sends the current [`Status`] and then every different one.
pub fn track(wish: Wish) -> (mpsc::Sender<Wish>, channel::Receiver<Status>) {
    let (wishes, inbox) = mpsc::channel();
    let (statuses, receiver) = channel::unbounded();
    thread::Builder::new()
        .name("taskbar".into())
        .spawn(move || {
            let mut wish = wish;
            let mut tracker = Tracker {
                reader: ButtonReader::new()
                    .inspect_err(|error| system::log(&format!("no taskbar buttons: {error:#}")))
                    .ok(),
                buttons: Vec::new(),
                measured: None,
            };
            let mut last = None;
            loop {
                let status = Status {
                    dock: tracker.dock(wish),
                    light: system::taskbar_is_light(),
                };
                if last != Some(status) {
                    last = Some(status);
                    if statuses.send_blocking(status).is_err() {
                        return;
                    }
                }
                match inbox.recv_timeout(INTERVAL) {
                    Ok(next) => wish = next,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
        })
        .expect("the OS can start a thread");
    (wishes, receiver)
}

struct Tracker {
    reader: Option<ButtonReader>,
    /// Button positions relative to `measured`, kept while the taskbar hides.
    buttons: Vec<Span>,
    measured: Option<Taskbar>,
}

impl Tracker {
    fn dock(&mut self, wish: Wish) -> Option<Dock> {
        let taskbars = find();
        let window = *taskbars.get(wish.display).or_else(|| taskbars.first())?;
        let bounds = window_rect(window)?;
        let (length, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        if length <= height {
            return None;
        }
        let taskbar = Taskbar::new(window);
        if self.measured != Some(taskbar) {
            self.buttons.clear();
        }
        if (self.measured != Some(taskbar) || is_shown(window, bounds))
            && let Some(reader) = &self.reader
            && let Ok(buttons) = reader.read(window)
        {
            self.buttons = buttons
                .into_iter()
                .map(|button| Span::new(button.left - bounds.left, button.right - bounds.left))
                .collect();
            self.measured = Some(taskbar);
        }
        let mut obstacles = self.buttons.clone();
        obstacles.extend(
            foreign_children(window)
                .into_iter()
                .map(|child| Span::new(child.left - bounds.left, child.right - bounds.left)),
        );
        // SAFETY: a stale parent handle makes the call fail.
        if let Ok(tray) = unsafe { FindWindowExW(Some(window), None, TRAY, None) }
            && let Some(tray) = window_rect(tray)
        {
            obstacles.push(Span::new(tray.left - bounds.left, length));
        }

        // SAFETY: a stale handle yields 0, which `max` turns into 100%.
        let dpi = unsafe { GetDpiForWindow(window) }.max(96);
        let physical = |logical: f32| (logical * scale(dpi)).round() as i32;
        let span = place(
            Span::new(0, length),
            &obstacles,
            Request {
                side: wish.side,
                width: physical(f32::from(wish.width)),
                min_width: physical(MIN_WIDTH),
                offset: physical(f32::from(wish.offset)),
                margin: physical(MARGIN),
            },
        )?;
        Some(Dock {
            taskbar,
            dpi,
            left: span.start,
            width: span.len(),
            height,
        })
    }
}

fn window_rect(window: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: `rect` outlives the call, and a stale handle makes it fail.
    unsafe { GetWindowRect(window, &raw mut rect) }.ok()?;
    Some(rect)
}

/// An auto-hiding taskbar slides almost fully out of its monitor.
fn is_shown(window: HWND, bounds: RECT) -> bool {
    let mut info = MONITORINFO {
        cbSize: u32::try_from(size_of::<MONITORINFO>()).unwrap_or_default(),
        ..MONITORINFO::default()
    };
    // SAFETY: `info` is writable and carries its own size.
    let known = unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &raw mut info).as_bool()
    };
    let visible = bounds.bottom.min(info.rcMonitor.bottom) - bounds.top.max(info.rcMonitor.top);
    known && visible >= bounds.bottom - bounds.top
}

/// Other programs' widgets inside the taskbar.
fn foreign_children(taskbar: HWND) -> Vec<RECT> {
    struct Search {
        explorer: u32,
        found: Vec<RECT>,
    }

    unsafe extern "system" fn visit(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: `search` is the exclusive reference passed below, which
        // outlives the enumeration.
        let search = unsafe { &mut *(search.0 as *mut Search) };
        let process = process_of(window);
        // SAFETY: a stale handle yields false.
        let visible = unsafe { IsWindowVisible(window) }.as_bool();
        if process != search.explorer && process != std::process::id() && visible {
            search.found.extend(window_rect(window));
        }
        true.into()
    }

    let mut search = Search {
        explorer: process_of(taskbar),
        found: Vec::new(),
    };
    // SAFETY: `search` is only used by `visit`, during this call.
    unsafe {
        let _ = EnumChildWindows(Some(taskbar), Some(visit), LPARAM(&raw mut search as isize));
    }
    search.found
}

fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    // SAFETY: `process` outlives the call; a stale handle leaves it at zero.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
    process
}
