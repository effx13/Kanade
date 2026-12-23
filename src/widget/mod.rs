//! The widget process: keeps one view alive and a window for it in the taskbar.

mod karaoke;
mod layout;
mod view;

use std::path::PathBuf;

use anyhow::Result;
use async_channel as channel;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Entity, QuitMode,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, point, px, size,
};

use crate::{
    icons::AppAssets,
    media::Service,
    platform::{
        host::HostedWindow,
        process::{self, Signal},
        system,
        taskbar::{self, Dock, Wish},
    },
    settings::Settings,
};
use view::Widget;

pub fn run(settings_path: PathBuf) -> Result<()> {
    let directory = Settings::directory()?;
    let signals = process::watch(&directory)?;
    gpui_kit::application()
        .with_assets(AppAssets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| start(settings_path, signals, cx));
    Ok(())
}

fn start(settings_path: PathBuf, signals: channel::Receiver<Signal>, cx: &mut App) {
    let settings = Settings::load(&settings_path).unwrap_or_else(|error| {
        system::log(&format!("using default settings: {error:#}"));
        Settings::default()
    });
    let (wishes, statuses) = taskbar::track(Wish::from(&settings));
    let (media, snapshots) = Service::start(settings.hidden_sources.clone());
    let widget = cx.new(|_| Widget::new(settings, media.clone()));

    // One slot is enough: a pending note already covers later changes.
    let (relayout, layouts) = channel::bounded(1);
    cx.observe(&widget, move |_, _| {
        let _ = relayout.try_send(());
    })
    .detach();
    cx.spawn({
        let widget = widget.clone();
        async move |cx| keep_window(widget, layouts, cx).await
    })
    .detach();

    cx.spawn({
        let widget = widget.clone();
        async move |cx| {
            while let Ok(status) = statuses.recv().await {
                widget.update(cx, |widget, cx| widget.set_status(status, cx));
            }
        }
    })
    .detach();
    cx.spawn({
        let widget = widget.clone();
        async move |cx| {
            while let Ok(snapshot) = snapshots.recv().await {
                widget.update(cx, |widget, cx| widget.set_snapshot(snapshot, cx));
            }
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok(signal) = signals.recv().await {
            if signal == Signal::Quit {
                cx.update(|cx| cx.quit());
                return;
            }
            // Half-written or mistyped files keep the last good settings.
            match Settings::load(&settings_path) {
                Ok(settings) => {
                    let _ = wishes.send(Wish::from(&settings));
                    media.hide(settings.hidden_sources.clone());
                    widget.update(cx, |widget, cx| widget.set_settings(settings, cx));
                }
                Err(error) => system::log(&format!("ignored new settings: {error:#}")),
            }
        }
    })
    .detach();
}

struct Hosted {
    window: AnyWindowHandle,
    native: HostedWindow,
    dock: Dock,
    shown: bool,
}

/// Opens, moves and hides the window to follow the widget's wishes. Native
/// calls happen between borrows of `cx`, as [`HostedWindow`] requires.
async fn keep_window(widget: Entity<Widget>, layouts: channel::Receiver<()>, cx: &mut AsyncApp) {
    let mut hosted: Option<Hosted> = None;
    loop {
        let wanted = widget.read_with(cx, |widget, _| widget.wanted_dock());
        if let Some(old) = hosted.take_if(|hosted| {
            !hosted.native.exists()
                || wanted.is_some_and(|dock| {
                    dock.taskbar != hosted.dock.taskbar || dock.dpi != hosted.dock.dpi
                })
        }) {
            // Fails when Explorer already took the window down.
            let _ = old.window.update(cx, |_, window, _| window.remove_window());
        }
        let result = match (wanted, &mut hosted) {
            (Some(dock), Some(hosted)) if !hosted.shown || hosted.dock != dock => {
                hosted.dock = dock;
                hosted.shown = true;
                hosted.native.show_at(&dock)
            }
            (Some(dock), None) => open(&widget, dock, cx)
                .await
                .map(|opened| hosted = Some(opened)),
            (None, Some(hosted)) if hosted.shown => {
                hosted.shown = false;
                hosted.native.hide();
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(error) = result {
            system::log(&format!("cannot place the widget: {error:#}"));
        }
        if layouts.recv().await.is_err() {
            return;
        }
    }
}

async fn open(widget: &Entity<Widget>, dock: Dock, cx: &mut AsyncApp) -> Result<Hosted> {
    let bounds = Bounds::new(
        point(px(0.), px(0.)),
        size(
            px(dock.width as f32 / dock.scale()),
            px(dock.height as f32 / dock.scale()),
        ),
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    };
    let widget = widget.clone();
    let window = cx.open_window(options, move |_, _| widget).await?;
    let native = window.update(cx, |_, window, _| HostedWindow::new(window))??;
    native.embed(&dock)?;
    native.show_at(&dock)?;
    Ok(Hosted {
        window: window.into(),
        native,
        dock,
        shown: true,
    })
}
