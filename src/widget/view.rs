use std::time::{Duration, Instant, SystemTime};

use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, CursorStyle, Font, FontFallbacks, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Task, Window, accesskit::Role,
    div, font, img, prelude::FluentBuilder as _, px, relative, svg,
};

use super::{
    karaoke::{self, Rows},
    layout::{BUTTON, GAP, PADDING, TIME, fit},
};
use crate::{
    i18n::Strings,
    icons::Icon,
    lyrics::{self, Lyrics, Query},
    media::{Command, NowPlaying, Repeat, Service, Snapshot, Track},
    platform::{
        host,
        menu::{self, Entry},
        process, system,
        taskbar::{Dock, Status},
    },
    settings::{Background, Item, LyricsMode, Settings},
    theme::{self, Palette},
};

/// What Windows sets the taskbar in.
const FONT: &str = "Segoe UI Variable Text";
/// For what the font above lacks. Japanese comes first because the Korean and
/// Chinese fonts have kana of their own, which look out of place in lyrics.
const FALLBACK_FONTS: [&str; 3] = ["Yu Gothic UI", "Malgun Gothic", "Microsoft YaHei UI"];
const GROUP: &str = "widget";

pub struct Widget {
    settings: Settings,
    media: Service,
    snapshot: Snapshot,
    status: Option<Status>,
    preferred: Option<String>,
    lyrics: LyricsState,
    /// Where the progress bar is held, from 0 to 1.
    scrub: Option<f32>,
    hovered: bool,
    /// Redraws when the time or the lyric line changes.
    tick: Option<Task<()>>,
}

enum LyricsState {
    None,
    Loading {
        track: Track,
        _task: Task<()>,
    },
    Ready {
        track: Track,
        lyrics: Option<Lyrics>,
    },
}

impl LyricsState {
    fn track(&self) -> Option<&Track> {
        match self {
            Self::None => None,
            Self::Loading { track, .. } | Self::Ready { track, .. } => Some(track),
        }
    }

    fn found(&self) -> Option<&Lyrics> {
        match self {
            Self::Ready { lyrics, .. } => lyrics.as_ref(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
enum MenuAction {
    Prefer(Option<String>),
    OpenSettings,
    Quit,
}

impl Widget {
    pub fn new(settings: Settings, media: Service) -> Self {
        Self {
            settings,
            media,
            snapshot: Snapshot::default(),
            status: None,
            preferred: None,
            lyrics: LyricsState::None,
            scrub: None,
            hovered: false,
            tick: None,
        }
    }

    /// Where the widget should be, or `None` while it should stay hidden.
    pub fn wanted_dock(&self) -> Option<Dock> {
        let has_content = self.snapshot.now_playing.is_some() || self.settings.show_when_idle;
        self.status?.dock.filter(|_| has_content)
    }

    pub fn set_status(&mut self, status: Status, cx: &mut Context<Self>) {
        self.status = Some(status);
        cx.notify();
    }

    pub fn set_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        self.settings = settings;
        self.refresh(cx);
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.snapshot, snapshot);
        let artwork = |snapshot: &Snapshot| snapshot.now_playing.as_ref()?.artwork.clone();
        if let Some(old) = artwork(&old)
            && artwork(&self.snapshot).is_none_or(|new| new.id != old.id)
        {
            cx.drop_image(old, None);
        }
        self.refresh(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.load_lyrics(cx);
        self.schedule_tick(cx);
        cx.notify();
    }

    fn strings(&self) -> &'static Strings {
        self.settings
            .language
            .unwrap_or_else(system::display_language)
            .strings()
    }

    fn palette(&self) -> Palette {
        Palette::new(
            self.settings.widget_theme,
            self.status.is_some_and(|status| status.light),
            self.settings.accent,
        )
    }

    fn load_lyrics(&mut self, cx: &mut Context<Self>) {
        let Some(now) = &self.snapshot.now_playing else {
            self.lyrics = LyricsState::None;
            return;
        };
        if self.settings.lyrics == LyricsMode::Off || now.track.title.is_empty() {
            self.lyrics = LyricsState::None;
            return;
        }
        if self.lyrics.track() == Some(&now.track) {
            return;
        }
        let track = now.track.clone();
        let position = now.timeline.map_or(Duration::ZERO, |timeline| {
            timeline.position_at(Instant::now())
        });
        let query = Query {
            source: now.source.clone(),
            track: track.clone(),
            duration: now.timeline.map(|timeline| timeline.duration),
            started: SystemTime::now() - position,
        };
        let fetch = cx.background_spawn(async move { lyrics::fetch(&query) });
        let task = cx.spawn({
            let track = track.clone();
            async move |this, cx| {
                let lyrics = fetch.await.unwrap_or_else(|error| {
                    system::log(&format!("no lyrics: {error:#}"));
                    None
                });
                // Fails only when the widget is gone.
                let _ = this.update(cx, |this, cx| {
                    this.lyrics = LyricsState::Ready { track, lyrics };
                    this.schedule_tick(cx);
                    cx.notify();
                });
            }
        });
        self.lyrics = LyricsState::Loading { track, _task: task };
    }

    /// Sleeps until something on screen changes, instead of animating.
    fn schedule_tick(&mut self, cx: &mut Context<Self>) {
        self.tick = self.next_change().map(|delay| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update(cx, |this, cx| {
                    this.schedule_tick(cx);
                    cx.notify();
                });
            })
        });
    }

    fn next_change(&self) -> Option<Duration> {
        let timeline = self.snapshot.now_playing.as_ref()?.timeline?;
        if timeline.rate <= 0. {
            return None;
        }
        let position = timeline.position_at(Instant::now());
        let shows_time = self.settings.progress_bar
            || self
                .settings
                .layout
                .visible()
                .any(|item| item == Item::Time);
        let next_second = shows_time.then(|| Duration::from_secs(position.as_secs() + 1));
        let until_second = next_second.map(|next| next.saturating_sub(position));
        let sung = self.lyrics_position(position);
        let until_line = self
            .lyrics
            .found()
            .and_then(|lyrics| lyrics.next_change(sung))
            .map(|next| next.saturating_sub(sung));
        let next = until_second.into_iter().chain(until_line).min()?;
        let wait = next.as_secs_f64() / timeline.rate;
        // Waking a touch late keeps rounding from causing a second wake-up.
        Duration::try_from_secs_f64(wait + 0.005).ok()
    }

    /// Where the lyrics should be, with the user's correction.
    fn lyrics_position(&self, position: Duration) -> Duration {
        let shift = self.settings.lyrics_shift;
        let amount = Duration::from_millis(shift.unsigned_abs().into());
        if shift < 0 {
            position.saturating_sub(amount)
        } else {
            position + amount
        }
    }

    fn send(&self, command: Command) {
        self.media.send(command);
    }

    fn finish_scrub(&mut self, cx: &mut Context<Self>) {
        let Some(fraction) = self.scrub.take() else {
            return;
        };
        if let Some(timeline) = self
            .snapshot
            .now_playing
            .as_mut()
            .and_then(|now| now.timeline.as_mut())
        {
            let position = timeline.duration.mul_f32(fraction);
            // Show the target right away. The app's own report follows.
            timeline.position = position;
            timeline.spread = Duration::ZERO;
            timeline.reported_at = Instant::now();
            let target = timeline.start + position;
            self.send(Command::Seek(target));
        }
        self.schedule_tick(cx);
        cx.notify();
    }

    fn open_menu(&mut self, cx: &mut Context<Self>) {
        let strings = self.strings();
        let mut entries = Vec::new();
        if self.snapshot.sources.len() > 1 {
            let mut sources = vec![Entry::Action {
                label: strings.menu_source_auto.into(),
                checked: self.preferred.is_none(),
                action: MenuAction::Prefer(None),
            }];
            sources.extend(self.snapshot.sources.iter().map(|source| Entry::Action {
                label: source.name.clone(),
                checked: self.preferred.as_ref() == Some(&source.id),
                action: MenuAction::Prefer(Some(source.id.clone())),
            }));
            entries.push(Entry::Submenu {
                label: strings.menu_source.into(),
                entries: sources,
            });
            entries.push(Entry::Separator);
        }
        for (label, action) in [
            (strings.menu_settings, MenuAction::OpenSettings),
            (strings.menu_quit, MenuAction::Quit),
        ] {
            entries.push(Entry::Action {
                label: label.into(),
                checked: false,
                action,
            });
        }
        let light = theme::is_light(
            self.settings.widget_theme,
            self.status.is_some_and(|status| status.light),
        );
        let choice = menu::open(entries, !light);
        cx.spawn(async move |this, cx| {
            let Ok(action) = choice.recv().await else {
                return;
            };
            let _ = this.update(cx, |this, cx| match action {
                MenuAction::Prefer(source) => {
                    this.preferred.clone_from(&source);
                    this.media.prefer(source);
                }
                MenuAction::OpenSettings => {
                    if let Err(error) = process::open_settings() {
                        system::log(&format!("{error:#}"));
                    }
                }
                MenuAction::Quit => cx.quit(),
            });
        })
        .detach();
    }

    /// The line of lyrics to show and the position it is at, if lyrics are on
    /// and the song has reached them.
    fn lyrics_now(&self) -> Option<(&Lyrics, usize, Duration)> {
        if self.settings.lyrics == LyricsMode::Off || self.scrub.is_some() {
            return None;
        }
        let lyrics = self.lyrics.found()?;
        let timeline = self.snapshot.now_playing.as_ref()?.timeline?;
        let position = self.lyrics_position(timeline.position_at(Instant::now()));
        Some((lyrics, lyrics.index_at(position)?, position))
    }

    fn render_track(&self, now: &NowPlaying, height: Pixels) -> AnyElement {
        let title: SharedString = if now.track.title.is_empty() {
            self.strings().unknown_title.into()
        } else {
            now.track.title.clone().into()
        };
        if let (Some(fraction), Some(timeline)) = (self.scrub, now.timeline) {
            let target = timeline.duration.mul_f32(fraction);
            let time = format_progress(target, timeline.duration);
            return self
                .render_text(title, Some(time.into()))
                .into_any_element();
        }
        let Some((lyrics, index, position)) = self.lyrics_now() else {
            let artist = now.track.artist.clone();
            return self
                .render_text(title, Some(artist.into()))
                .into_any_element();
        };
        let palette = self.palette();
        let size = f32::from(self.settings.text_size);
        let column = div()
            .flex_1()
            .min_w_0()
            .px(px(4.))
            .flex()
            .flex_col()
            .font_weight(FontWeight::MEDIUM);
        let block = |rows: &Rows| karaoke::block(lyrics, index, position, rows, palette.text);
        if self.settings.lyrics == LyricsMode::TwoLines {
            let rows = Rows::new(&[size + 2., size - 1.], height.into());
            return column.child(block(&rows)).into_any_element();
        }
        let title_size = px(size - 2.);
        let title_height = title_size * 1.3;
        let rows = Rows::new(&[size + 2.], (height - title_height).into());
        column
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::NORMAL)
                    .text_size(title_size)
                    .line_height(title_height)
                    .text_color(palette.muted)
                    .child(title),
            )
            .child(block(&rows))
            .into_any_element()
    }

    /// The chosen items, without modes the player doesn't let others change,
    /// and without any buttons while lyrics use their space.
    fn items(&self, now: &NowPlaying) -> impl Iterator<Item = Item> {
        let is_narrowed =
            self.settings.lyrics_hide_buttons && !self.hovered && self.lyrics_now().is_some();
        let has_shuffle = now.shuffle.enabled;
        let has_repeat = now.repeat.enabled;
        self.settings
            .layout
            .visible()
            .filter(move |item| match item {
                Item::Shuffle => has_shuffle && !is_narrowed,
                Item::Repeat => has_repeat && !is_narrowed,
                Item::Previous | Item::PlayPause | Item::Next => !is_narrowed,
                Item::Artwork | Item::Text | Item::Time => true,
            })
    }

    fn render_item(
        &self,
        item: Item,
        now: &NowPlaying,
        artwork: Pixels,
        height: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let strings = self.strings();
        let palette = self.palette();
        match item {
            Item::Artwork => self.render_artwork(Some(now), artwork).into_any_element(),
            Item::Text => {
                // The progress bar and the padding need the rest.
                self.render_track(now, height - px(9.))
            }
            Item::Time => {
                let text = now.timeline.map(|timeline| {
                    format_progress(timeline.position_at(Instant::now()), timeline.duration)
                });
                div()
                    .w(px(TIME))
                    .flex_none()
                    .text_center()
                    .text_size(px(11.))
                    .text_color(palette.muted)
                    .children(text)
                    .into_any_element()
            }
            Item::Shuffle => self
                .button(
                    "shuffle",
                    Icon::Shuffle,
                    strings.item_shuffle,
                    now.shuffle.enabled,
                    now.shuffle.value,
                )
                .on_click({
                    let next = !now.shuffle.value;
                    cx.listener(move |this, _: &ClickEvent, _, _| {
                        this.send(Command::SetShuffle(next));
                    })
                })
                .into_any_element(),
            Item::Previous => self
                .button(
                    "previous",
                    Icon::Previous,
                    strings.item_previous,
                    now.can_go_previous,
                    false,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, _| this.send(Command::Previous)))
                .into_any_element(),
            Item::PlayPause => self
                .button(
                    "play-pause",
                    if now.playing { Icon::Pause } else { Icon::Play },
                    strings.item_play_pause,
                    now.can_play_pause,
                    false,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, _| this.send(Command::PlayPause)))
                .into_any_element(),
            Item::Next => self
                .button(
                    "next",
                    Icon::Next,
                    strings.item_next,
                    now.can_go_next,
                    false,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, _| this.send(Command::Next)))
                .into_any_element(),
            Item::Repeat => self
                .button(
                    "repeat",
                    if now.repeat.value == Repeat::One {
                        Icon::RepeatOne
                    } else {
                        Icon::Repeat
                    },
                    strings.item_repeat,
                    now.repeat.enabled,
                    now.repeat.value != Repeat::Off,
                )
                .on_click({
                    let next = now.repeat.value.next();
                    cx.listener(move |this, _: &ClickEvent, _, _| {
                        this.send(Command::SetRepeat(next));
                    })
                })
                .into_any_element(),
        }
    }

    fn render_artwork(&self, now: Option<&NowPlaying>, side: Pixels) -> impl IntoElement {
        let palette = self.palette();
        let radius = px(f32::from(self.settings.artwork_radius)).min(side / 2.);
        let frame = div()
            .size(side)
            .flex_none()
            .rounded(radius)
            .overflow_hidden();
        match now.and_then(|now| now.artwork.clone()) {
            Some(image) => frame.child(
                img(image)
                    .size_full()
                    .rounded(radius)
                    .object_fit(ObjectFit::Cover),
            ),
            None => frame
                .flex()
                .items_center()
                .justify_center()
                .bg(palette.track)
                .child(
                    svg()
                        .path(Icon::Music.path())
                        .size(side / 2.)
                        .text_color(palette.muted),
                ),
        }
    }

    fn render_text(&self, first: SharedString, second: Option<SharedString>) -> impl IntoElement {
        let palette = self.palette();
        let size = px(f32::from(self.settings.text_size));
        div()
            .flex_1()
            .min_w_0()
            .px(px(4.))
            .flex()
            .flex_col()
            .child(
                div()
                    .truncate()
                    .text_size(size)
                    .line_height(relative(1.35))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.text)
                    .child(first),
            )
            .children(second.filter(|text| !text.is_empty()).map(|text| {
                div()
                    .truncate()
                    .text_size(size - px(1.))
                    .line_height(relative(1.35))
                    .text_color(palette.muted)
                    .child(text)
            }))
    }

    /// Clicks on a disabled button go nowhere, because it blocks no handler
    /// but has none that acts: the media app would refuse the command.
    fn button(
        &self,
        id: &'static str,
        icon: Icon,
        label: &'static str,
        enabled: bool,
        active: bool,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let palette = self.palette();
        let color = match (enabled, active) {
            (false, _) => palette.disabled,
            (true, true) => palette.accent,
            (true, false) => palette.text,
        };
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .relative()
            .size(px(BUTTON))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .when(enabled, |button| {
                button
                    .hover(|style| style.bg(palette.hover))
                    .active(|style| style.bg(palette.track))
            })
            .child(svg().path(icon.path()).size(px(16.)).text_color(color))
            // A dot marks active modes for people who can't tell the colors.
            .when(active, |button| {
                button.child(
                    div()
                        .absolute()
                        .bottom(px(2.))
                        .size(px(3.))
                        .rounded_full()
                        .bg(color),
                )
            })
    }

    fn render_progress(&self, now: &NowPlaying, cx: &mut Context<Self>) -> Option<AnyElement> {
        let timeline = now.timeline.filter(|_| self.settings.progress_bar)?;
        let palette = self.palette();
        let played = self.scrub.unwrap_or_else(|| {
            timeline
                .position_at(Instant::now())
                .div_duration_f32(timeline.duration)
        });
        let thickness = if self.scrub.is_some() { px(4.) } else { px(2.) };
        let bar = |color| div().h(thickness).rounded_full().bg(color);
        Some(
            div()
                .id("progress")
                .role(Role::Slider)
                .aria_label(self.strings().progress_bar)
                .absolute()
                .left(px(PADDING))
                .right(px(PADDING))
                .bottom_0()
                // Taller than it looks, to be easy to hit.
                .h(px(9.))
                .flex()
                .flex_col()
                .justify_end()
                .pb(px(2.))
                .child(
                    bar(palette.track)
                        .group_hover(GROUP, |style| style.h(px(4.)))
                        .child(
                            bar(palette.accent)
                                .group_hover(GROUP, |style| style.h(px(4.)))
                                .w(relative(played.clamp(0., 1.))),
                        ),
                )
                .when(timeline.can_seek, |bar| {
                    bar.cursor(CursorStyle::PointingHand).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            this.scrub = Some(fraction_at(event.position.x, window));
                            cx.notify();
                        }),
                    )
                })
                .into_any_element(),
        )
    }
}

impl Render for Widget {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette();
        let viewport = window.viewport_size();
        // Leaves room for the progress bar below.
        let artwork = (viewport.height - px(14.)).clamp(px(16.), px(40.));
        let now = self.snapshot.now_playing.clone();
        host::set_smooth(
            self.lyrics_now()
                .is_some_and(|(lyrics, _, position)| lyrics.is_rolling(position)),
        );
        let content: Vec<AnyElement> = match &now {
            Some(now) => fit(self.items(now), viewport.width.into(), artwork.into())
                .into_iter()
                .map(|item| self.render_item(item, now, artwork, viewport.height, cx))
                .collect(),
            None => vec![
                self.render_artwork(None, artwork).into_any_element(),
                self.render_text(self.strings().nothing_playing.into(), None)
                    .into_any_element(),
            ],
        };
        div()
            .id(GROUP)
            .group(GROUP)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .relative()
            .size_full()
            .font(Font {
                fallbacks: Some(FontFallbacks::from_fonts(
                    FALLBACK_FONTS.map(Into::into).to_vec(),
                )),
                ..font(FONT)
            })
            .py(px(2.))
            .child(
                div()
                    .size_full()
                    .px(px(PADDING))
                    .pb(px(3.))
                    .flex()
                    .items_center()
                    .gap(px(GAP))
                    .rounded(px(6.))
                    .overflow_hidden()
                    .when_some(palette.plate, gpui_kit::Styled::bg)
                    .map(|content| match self.settings.background {
                        Background::None => content,
                        Background::Hover => {
                            content.group_hover(GROUP, |style| style.bg(palette.surface))
                        }
                        Background::Always => content.bg(palette.surface),
                    })
                    .children(content),
            )
            .children(now.and_then(|now| self.render_progress(&now, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _: &MouseDownEvent, _, cx| this.open_menu(cx)),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.scrub.is_some() {
                    this.scrub = Some(fraction_at(event.position.x, window));
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.finish_scrub(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.finish_scrub(cx)),
            )
    }
}

fn fraction_at(x: Pixels, window: &Window) -> f32 {
    let length = window.viewport_size().width - px(PADDING * 2.);
    ((x - px(PADDING)) / length).clamp(0., 1.)
}

fn format_progress(position: Duration, duration: Duration) -> String {
    format!("{} / {}", format_time(position), format_time(duration))
}

fn format_time(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_like_a_player() {
        assert_eq!(format_time(Duration::from_secs(65)), "1:05");
        assert_eq!(format_time(Duration::from_secs(3725)), "1:02:05");
    }
}
