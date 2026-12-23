//! The settings window. It edits the settings file, and the widget process
//! picks up every change as it is written.

use std::path::PathBuf;

use anyhow::Result;
use gpui_kit::{
    App, AppContext as _, Bounds, Context, Entity, Global, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, TaskExt as _, TitlebarOptions, Window,
    WindowAppearance, WindowBounds, WindowOptions,
    component::{
        Disableable as _, Icon as KitIcon, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariant, ButtonVariants as _},
        color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState},
        h_flex,
        notification::Notification,
        setting::{
            NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage,
            Settings as SettingsView,
        },
        switch::Switch,
    },
    px, size,
};

use crate::{
    i18n::{Language, Strings},
    icons::{AppAssets, Icon},
    media::{Service, Source},
    platform::{process, system, taskbar},
    settings::{
        Accent, Background, Item, LYRICS_SHIFT_RANGE, LyricsMode, OFFSET_RANGE, RADIUS_RANGE,
        Settings, Side, TEXT_SIZE_RANGE, ThemeChoice, WIDTH_RANGE,
    },
    theme,
};

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

struct Model {
    settings: Settings,
    path: PathBuf,
    displays: usize,
    launches_at_startup: bool,
    sources: Vec<Source>,
}

impl Global for Model {}

impl Model {
    fn strings(&self) -> &'static Strings {
        self.language().strings()
    }

    fn language(&self) -> Language {
        self.settings
            .language
            .unwrap_or_else(system::display_language)
    }
}

/// Changes one setting, saves the file and restyles the window.
fn edit(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let model = cx.global_mut::<Model>();
    change(&mut model.settings);
    let result = model.settings.save(&model.path);
    report(result, cx);
    apply_look(cx);
}

/// Tells the user when a change did not reach the disk or the registry.
fn report(result: Result<()>, cx: &mut App) {
    let Err(error) = result else {
        return;
    };
    system::log(&format!("{error:#}"));
    let title = cx.global::<Model>().strings().save_failed;
    if let Some(window) = cx.active_window() {
        // Runs from inside the window's own update, so notify once it ends.
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                window
                    .push_notification(Notification::error(format!("{error:#}")).title(title), cx);
            });
        });
    }
}

fn apply_look(cx: &mut App) {
    let model = cx.global::<Model>();
    let (choice, accent) = (model.settings.theme, model.settings.accent);
    let locale = match model.language() {
        Language::English => "en",
        Language::Korean => "ko",
        Language::Japanese => "ja",
    };
    gpui_kit::component::set_locale(locale);
    // Also switches the native title bar.
    cx.set_window_appearance(match choice {
        ThemeChoice::System => None,
        ThemeChoice::Light => Some(WindowAppearance::Light),
        ThemeChoice::Dark => Some(WindowAppearance::Dark),
    });
    let system_is_light = matches!(
        cx.window_appearance(),
        WindowAppearance::Light | WindowAppearance::VibrantLight
    );
    theme::apply(theme::is_light(choice, system_is_light), accent, cx);
}

pub fn run(path: PathBuf) {
    gpui_kit::application()
        .with_assets(AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let settings = Settings::load(&path).unwrap_or_else(|error| {
                system::log(&format!("editing default settings: {error:#}"));
                Settings::default()
            });
            cx.set_global(Model {
                settings,
                path,
                displays: taskbar::count(),
                launches_at_startup: system::launches_at_startup(),
                sources: Vec::new(),
            });
            apply_look(cx);
            follow_sources(cx);

            let title = cx.global::<Model>().strings().settings_title;
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(860.), px(620.)),
                    cx,
                ))),
                window_min_size: Some(size(px(640.), px(440.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(title.into()),
                    ..TitlebarOptions::default()
                }),
                ..WindowOptions::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                window.activate_window();
                cx.new(|cx| SettingsWindow::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}

/// Lists the apps that play media, so the user can turn them off.
fn follow_sources(cx: &mut App) {
    let (service, snapshots) = Service::start(Vec::new());
    cx.spawn(async move |cx| {
        while let Ok(snapshot) = snapshots.recv().await {
            cx.update(|cx| {
                let model = cx.global_mut::<Model>();
                if model.sources != snapshot.sources {
                    model.sources = snapshot.sources;
                    cx.refresh_windows();
                }
            });
        }
        // The service stops when its last handle goes.
        drop(service);
    })
    .detach();
}

struct SettingsWindow {
    accent: Entity<ColorPickerState>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let color = theme::color(cx.global::<Model>().settings.accent.0);
        let accent = cx.new(|cx| ColorPickerState::new(window, cx).default_value(color));
        let subscriptions = vec![
            cx.subscribe(&accent, |_, _, event: &ColorPickerEvent, cx| {
                if let ColorPickerEvent::Change(Some(color)) = event {
                    let accent = theme::to_accent(*color);
                    edit(cx, |settings| settings.accent = accent);
                }
            }),
            // A reset changes the accent behind the picker's back.
            cx.observe_global_in::<Model>(window, |this, window, cx| {
                let accent = cx.global::<Model>().settings.accent;
                this.accent.update(cx, |picker, cx| {
                    if picker.value().map(theme::to_accent) != Some(accent) {
                        picker.set_value(theme::color(accent.0), window, cx);
                    }
                });
                cx.notify();
            }),
            cx.observe_window_appearance(window, |_, _, cx| apply_look(cx)),
        ];
        Self {
            accent,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<Model>();
        let strings = model.strings();
        window.set_window_title(strings.settings_title);
        SettingsView::new("settings")
            .sidebar_width(px(190.))
            .pages([
                general_page(strings, model.displays),
                appearance_page(strings, &self.accent),
                layout_page(strings, model),
                lyrics_page(strings),
                sources_page(strings, model),
                about_page(strings),
            ])
    }
}

fn general_page(strings: &'static Strings, displays: usize) -> SettingPage {
    let mut languages = vec![("system".into(), strings.system_default.into())];
    languages.extend(
        Language::ALL
            .map(|language| (language.native_name().into(), language.native_name().into())),
    );
    let mut position = vec![
        choice(
            strings.side,
            [
                (Side::Left, strings.side_left),
                (Side::Right, strings.side_right),
            ],
            |settings| &mut settings.side,
        ),
        number(
            strings.offset,
            (*OFFSET_RANGE.start(), *OFFSET_RANGE.end(), 10),
            |settings| &mut settings.offset,
        )
        .description(strings.offset_hint),
        number(
            strings.width,
            (*WIDTH_RANGE.start(), *WIDTH_RANGE.end(), 10),
            |settings| &mut settings.width,
        )
        .description(strings.width_hint),
    ];
    if displays > 1 {
        position.push(choice(
            strings.display,
            (0..displays).map(|index| {
                let name = if index == 0 {
                    strings.display_primary.to_owned()
                } else {
                    strings
                        .display_other
                        .replace("{n}", &(index + 1).to_string())
                };
                (index, name)
            }),
            |settings| &mut settings.display,
        ));
    }
    SettingPage::new(strings.page_general)
        .icon(icon(Icon::General))
        .default_open(true)
        .resettable(false)
        .group(
            SettingGroup::new().items([
                SettingItem::new(
                    strings.language,
                    SettingField::dropdown(
                        languages,
                        |cx| {
                            cx.global::<Model>()
                                .settings
                                .language
                                .map_or("system", Language::native_name)
                                .into()
                        },
                        |name, cx| {
                            let language = Language::ALL
                                .into_iter()
                                .find(|language| name == language.native_name());
                            edit(cx, |settings| settings.language = language);
                        },
                    ),
                ),
                SettingItem::new(
                    strings.launch_at_startup,
                    SettingField::switch(
                        |cx| cx.global::<Model>().launches_at_startup,
                        |enabled, cx| {
                            let result = system::set_launch_at_startup(enabled);
                            cx.global_mut::<Model>().launches_at_startup =
                                system::launches_at_startup();
                            report(result, cx);
                        },
                    ),
                )
                .description(strings.launch_at_startup_hint),
                toggle(strings.show_when_idle, |settings| {
                    &mut settings.show_when_idle
                })
                .description(strings.show_when_idle_hint),
            ]),
        )
        .group(
            SettingGroup::new()
                .title(strings.group_position)
                .items(position),
        )
}

fn appearance_page(strings: &'static Strings, accent: &Entity<ColorPickerState>) -> SettingPage {
    let accent = accent.clone();
    SettingPage::new(strings.page_appearance)
        .icon(icon(Icon::Appearance))
        .resettable(false)
        .group(
            SettingGroup::new().items([
                choice(
                    strings.theme,
                    [
                        (ThemeChoice::System, strings.system_default),
                        (ThemeChoice::Light, strings.theme_light),
                        (ThemeChoice::Dark, strings.theme_dark),
                    ],
                    |settings| &mut settings.theme,
                ),
                choice(
                    strings.widget_theme,
                    [
                        (ThemeChoice::System, strings.widget_theme_taskbar),
                        (ThemeChoice::Light, strings.theme_light),
                        (ThemeChoice::Dark, strings.theme_dark),
                    ],
                    |settings| &mut settings.widget_theme,
                )
                .description(strings.widget_theme_hint),
                SettingItem::new(
                    strings.accent,
                    SettingField::render(move |options, _, _| {
                        ColorPicker::new(&accent)
                            .accessibility_label(strings.accent)
                            .featured_colors(
                                Accent::PRESETS
                                    .map(|preset| theme::color(preset.0))
                                    .to_vec(),
                            )
                            .with_size(options.size())
                    }),
                ),
                choice(
                    strings.background,
                    [
                        (Background::None, strings.background_none),
                        (Background::Hover, strings.background_hover),
                        (Background::Always, strings.background_always),
                    ],
                    |settings| &mut settings.background,
                ),
                number(
                    strings.text_size,
                    (*TEXT_SIZE_RANGE.start(), *TEXT_SIZE_RANGE.end(), 1),
                    |settings| &mut settings.text_size,
                ),
                number(
                    strings.artwork_radius,
                    (*RADIUS_RANGE.start(), *RADIUS_RANGE.end(), 1),
                    |settings| &mut settings.artwork_radius,
                ),
            ]),
        )
}

fn layout_page(strings: &'static Strings, model: &Model) -> SettingPage {
    let slots = model.settings.layout.slots();
    let items = slots.iter().enumerate().map(|(position, slot)| {
        let item = slot.item;
        let visible = slot.visible;
        let (first, last) = (position == 0, position + 1 == slots.len());
        SettingItem::new(
            item_name(strings, item),
            SettingField::render(move |_, _, _| {
                let mover = |id, symbol, label: &'static str, towards, at_end| {
                    Button::new(id)
                        .icon(icon(symbol))
                        .ghost()
                        .small()
                        .tooltip(label)
                        .disabled(at_end)
                        .on_click(move |_, _, cx| {
                            edit(cx, |settings| settings.layout.shift(item, towards));
                        })
                };
                h_flex()
                    .gap_1()
                    .child(mover(
                        "earlier",
                        Icon::MoveUp,
                        strings.move_earlier,
                        Side::Left,
                        first,
                    ))
                    .child(mover(
                        "later",
                        Icon::MoveDown,
                        strings.move_later,
                        Side::Right,
                        last,
                    ))
                    .child(Switch::new("visible").checked(visible).ml_2().on_change(
                        move |visible, _, cx| {
                            let visible = *visible;
                            edit(cx, |settings| settings.layout.set_visible(item, visible));
                        },
                    ))
            }),
        )
        .id(format!("layout-{item:?}"))
    });
    SettingPage::new(strings.page_layout)
        .icon(icon(Icon::Layout))
        .description(strings.layout_hint)
        .resettable(false)
        .group(SettingGroup::new().items(items))
        .group(
            SettingGroup::new().item(
                toggle(strings.progress_bar, |settings| &mut settings.progress_bar)
                    .description(strings.progress_bar_hint),
            ),
        )
}

fn lyrics_page(strings: &'static Strings) -> SettingPage {
    SettingPage::new(strings.page_lyrics)
        .icon(icon(Icon::Lyrics))
        .resettable(false)
        .group(
            SettingGroup::new().items([
                choice(
                    strings.lyrics_mode,
                    [
                        (LyricsMode::Off, strings.lyrics_off),
                        (LyricsMode::BelowTitle, strings.lyrics_below_title),
                        (LyricsMode::TwoLines, strings.lyrics_two_lines),
                    ],
                    |settings| &mut settings.lyrics,
                )
                .description(strings.lyrics_mode_hint),
                toggle(strings.lyrics_hide_buttons, |settings| {
                    &mut settings.lyrics_hide_buttons
                })
                .description(strings.lyrics_hide_buttons_hint),
                number(
                    strings.lyrics_shift,
                    (*LYRICS_SHIFT_RANGE.start(), *LYRICS_SHIFT_RANGE.end(), 100),
                    |settings| &mut settings.lyrics_shift,
                )
                .description(strings.lyrics_shift_hint),
            ]),
        )
}

fn sources_page(strings: &'static Strings, model: &Model) -> SettingPage {
    // Hidden apps stay listed while closed, or they could not be turned on.
    let mut sources = model.sources.clone();
    for id in &model.settings.hidden_sources {
        if sources.iter().all(|source| source.id != *id) {
            sources.push(Source {
                id: id.clone(),
                name: system::app_name(id),
            });
        }
    }
    let page = SettingPage::new(strings.page_sources)
        .icon(icon(Icon::Sources))
        .description(strings.sources_hint)
        .resettable(false);
    if sources.is_empty() {
        return page.group(
            SettingGroup::new().item(SettingItem::render(move |_, _, _| strings.sources_empty)),
        );
    }
    page.group(SettingGroup::new().items(sources.into_iter().map(|source| {
        let shown_id = source.id.clone();
        let edited_id = source.id.clone();
        SettingItem::new(
            source.name,
            SettingField::switch(
                move |cx| {
                    !cx.global::<Model>()
                        .settings
                        .hidden_sources
                        .contains(&shown_id)
                },
                move |shown, cx| {
                    edit(cx, |settings| {
                        settings.hidden_sources.retain(|id| *id != edited_id);
                        if !shown {
                            settings.hidden_sources.push(edited_id.clone());
                        }
                    });
                },
            ),
        )
        .id(format!("source-{}", source.id))
    })))
}

fn about_page(strings: &'static Strings) -> SettingPage {
    let action = |title: &'static str, run: fn(&mut Window, &mut App)| {
        SettingItem::new(
            title,
            SettingField::render(move |options, _, _| {
                Button::new(title)
                    .label(title)
                    .outline()
                    .with_size(options.size())
                    .on_click(move |_, window, cx| run(window, cx))
            }),
        )
    };
    SettingPage::new(strings.page_about)
        .icon(icon(Icon::About))
        .description(strings.about_tagline)
        .resettable(false)
        .group(
            SettingGroup::new().items([
                SettingItem::new(
                    concat!("Kanade ", env!("CARGO_PKG_VERSION")),
                    SettingField::render(move |options, _, _| {
                        Button::new("source-code")
                            .label(strings.source_code)
                            .link()
                            .with_size(options.size())
                            .on_click(|_, _, cx| cx.open_url(REPOSITORY))
                    }),
                ),
                action(strings.reset, confirm_reset).description(strings.reset_hint),
                action(strings.quit_widget, |_, cx| {
                    process::quit_widget();
                    cx.quit();
                })
                .description(strings.quit_widget_hint),
            ]),
        )
}

fn confirm_reset(window: &mut Window, cx: &mut App) {
    let strings = cx.global::<Model>().strings();
    window.open_alert_dialog(cx, move |alert, _, _| {
        alert
            .title(strings.reset_question)
            .description(strings.reset_consequence)
            .confirm()
            .ok_text(strings.reset_confirm)
            .ok_variant(ButtonVariant::Danger)
            .on_ok(|_, _, cx| {
                edit(cx, |settings| *settings = Settings::default());
                true
            })
    });
}

/// A switch for one flag.
fn toggle(title: &'static str, field: fn(&mut Settings) -> &mut bool) -> SettingItem {
    SettingItem::new(
        title,
        SettingField::switch(
            move |cx| read(cx, field),
            move |value, cx| edit(cx, |settings| *field(settings) = value),
        ),
    )
}

/// A number box for one integer.
fn number<T>(
    title: &'static str,
    (min, max, step): (T, T, T),
    field: fn(&mut Settings) -> &mut T,
) -> SettingItem
where
    T: Copy + Into<f64> + TryFrom<i64> + 'static,
{
    SettingItem::new(
        title,
        SettingField::number_input(
            NumberFieldOptions {
                min: min.into(),
                max: max.into(),
                step: step.into(),
            },
            move |cx| read(cx, field).into(),
            move |value, cx| {
                let value = value.clamp(min.into(), max.into()).round() as i64;
                if let Ok(value) = T::try_from(value) {
                    edit(cx, |settings| *field(settings) = value);
                }
            },
        ),
    )
}

/// A dropdown for one of a few values.
fn choice<T, N>(
    title: &'static str,
    options: impl IntoIterator<Item = (T, N)>,
    field: fn(&mut Settings) -> &mut T,
) -> SettingItem
where
    T: Copy + PartialEq + 'static,
    N: Into<SharedString>,
{
    let (values, names): (Vec<T>, Vec<SharedString>) = options
        .into_iter()
        .map(|(value, name)| (value, name.into()))
        .unzip();
    // The dropdown identifies options by text. Their position never repeats.
    let key = |index: usize| SharedString::from(index.to_string());
    let options = names
        .into_iter()
        .enumerate()
        .map(|(index, name)| (key(index), name))
        .collect();
    let known = values.clone();
    SettingItem::new(
        title,
        SettingField::dropdown(
            options,
            move |cx| {
                let current = read(cx, field);
                known
                    .iter()
                    .position(|value| *value == current)
                    .map(key)
                    .unwrap_or_default()
            },
            move |chosen, cx| {
                if let Some(value) = chosen
                    .parse()
                    .ok()
                    .and_then(|index: usize| values.get(index))
                {
                    edit(cx, |settings| *field(settings) = *value);
                }
            },
        ),
    )
}

/// Reads through the same accessor that writes, so the two cannot disagree.
fn read<T: Copy>(cx: &App, field: fn(&mut Settings) -> &mut T) -> T {
    *field(&mut cx.global::<Model>().settings.clone())
}

fn icon(icon: Icon) -> KitIcon {
    KitIcon::empty().path(icon.path())
}

fn item_name(strings: &Strings, item: Item) -> &'static str {
    match item {
        Item::Artwork => strings.item_artwork,
        Item::Text => strings.item_text,
        Item::Time => strings.item_time,
        Item::Shuffle => strings.item_shuffle,
        Item::Previous => strings.item_previous,
        Item::PlayPause => strings.item_play_pause,
        Item::Next => strings.item_next,
        Item::Repeat => strings.item_repeat,
    }
}
