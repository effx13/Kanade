//! Interface text. Each language fills in the whole [`Strings`] struct, so a
//! missing translation is a compile error.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "en")]
    English,
    #[serde(rename = "ko")]
    Korean,
    #[serde(rename = "ja")]
    Japanese,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::English, Self::Korean, Self::Japanese];

    /// The language's name in that language, the same in every locale.
    pub fn native_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Korean => "한국어",
            Self::Japanese => "日本語",
        }
    }

    /// The name Apple's store has for the language.
    pub fn store_locale(self) -> &'static str {
        match self {
            Self::English => "en_us",
            Self::Korean => "ko_kr",
            Self::Japanese => "ja_jp",
        }
    }

    pub fn from_locale(locale: &str) -> Self {
        match locale.split(['-', '_']).next() {
            Some("ko") => Self::Korean,
            Some("ja") => Self::Japanese,
            _ => Self::English,
        }
    }

    pub fn strings(self) -> &'static Strings {
        match self {
            Self::English => &ENGLISH,
            Self::Korean => &KOREAN,
            Self::Japanese => &JAPANESE,
        }
    }
}

pub struct Strings {
    pub nothing_playing: &'static str,
    pub unknown_title: &'static str,

    pub menu_settings: &'static str,
    pub menu_source: &'static str,
    pub menu_source_auto: &'static str,
    pub menu_quit: &'static str,

    pub settings_title: &'static str,
    pub page_general: &'static str,
    pub page_appearance: &'static str,
    pub page_layout: &'static str,
    pub page_lyrics: &'static str,
    pub page_sources: &'static str,
    pub page_about: &'static str,

    pub system_default: &'static str,
    pub language: &'static str,
    pub launch_at_startup: &'static str,
    pub launch_at_startup_hint: &'static str,
    pub show_when_idle: &'static str,
    pub show_when_idle_hint: &'static str,

    pub group_position: &'static str,
    pub side: &'static str,
    pub side_left: &'static str,
    pub side_right: &'static str,
    pub offset: &'static str,
    pub offset_hint: &'static str,
    pub display: &'static str,
    pub display_primary: &'static str,
    pub display_other: &'static str,
    pub width: &'static str,
    pub width_hint: &'static str,

    pub theme: &'static str,
    pub widget_theme: &'static str,
    pub widget_theme_hint: &'static str,
    pub widget_theme_taskbar: &'static str,
    pub theme_light: &'static str,
    pub theme_dark: &'static str,
    pub accent: &'static str,
    pub background: &'static str,
    pub background_none: &'static str,
    pub background_hover: &'static str,
    pub background_always: &'static str,
    pub text_size: &'static str,
    pub artwork_radius: &'static str,

    pub layout_hint: &'static str,
    pub item_artwork: &'static str,
    pub item_text: &'static str,
    pub item_time: &'static str,
    pub item_shuffle: &'static str,
    pub item_previous: &'static str,
    pub item_play_pause: &'static str,
    pub item_next: &'static str,
    pub item_repeat: &'static str,
    pub move_earlier: &'static str,
    pub move_later: &'static str,
    pub progress_bar: &'static str,
    pub progress_bar_hint: &'static str,

    pub lyrics_mode: &'static str,
    pub lyrics_mode_hint: &'static str,
    pub lyrics_off: &'static str,
    pub lyrics_below_title: &'static str,
    pub lyrics_two_lines: &'static str,
    pub lyrics_hide_buttons: &'static str,
    pub lyrics_hide_buttons_hint: &'static str,
    pub lyrics_shift: &'static str,
    pub lyrics_shift_hint: &'static str,

    pub sources_hint: &'static str,
    pub sources_empty: &'static str,

    pub about_tagline: &'static str,
    pub source_code: &'static str,
    pub quit_widget: &'static str,
    pub quit_widget_hint: &'static str,
    pub reset: &'static str,
    pub reset_hint: &'static str,
    pub reset_question: &'static str,
    pub reset_consequence: &'static str,
    pub reset_confirm: &'static str,
    pub save_failed: &'static str,
}

static ENGLISH: Strings = Strings {
    nothing_playing: "Nothing playing",
    unknown_title: "Unknown title",

    menu_settings: "Settings",
    menu_source: "Source",
    menu_source_auto: "Automatic",
    menu_quit: "Quit Kanade",

    settings_title: "Kanade Settings",
    page_general: "General",
    page_appearance: "Appearance",
    page_layout: "Layout",
    page_lyrics: "Lyrics",
    page_sources: "Sources",
    page_about: "About",

    system_default: "System default",
    language: "Language",
    launch_at_startup: "Start with Windows",
    launch_at_startup_hint: "Show the widget when you sign in.",
    show_when_idle: "Show when nothing is playing",
    show_when_idle_hint: "If the widget is hidden, run Kanade again to open settings.",

    group_position: "Position",
    side: "Taskbar side",
    side_left: "Left",
    side_right: "Right, next to the tray",
    offset: "Distance from the edge",
    offset_hint: "The widget still avoids taskbar buttons.",
    display: "Display",
    display_primary: "Main display",
    display_other: "Display {n}",
    width: "Width",
    width_hint: "The widget shrinks when the taskbar is full.",

    theme: "Settings window theme",
    widget_theme: "Widget color",
    widget_theme_hint: "Light and Dark put a plate of that color behind the widget.",
    widget_theme_taskbar: "Match the taskbar",
    theme_light: "Light",
    theme_dark: "Dark",
    accent: "Accent color",
    background: "Background",
    background_none: "None",
    background_hover: "On hover",
    background_always: "Always",
    text_size: "Text size",
    artwork_radius: "Album art corners",

    layout_hint: "Choose what the widget shows, from left to right.",
    item_artwork: "Album art",
    item_text: "Title and artist",
    item_time: "Time",
    item_shuffle: "Shuffle",
    item_previous: "Previous",
    item_play_pause: "Play and pause",
    item_next: "Next",
    item_repeat: "Repeat",
    move_earlier: "Move left in the widget",
    move_later: "Move right in the widget",
    progress_bar: "Progress bar",
    progress_bar_hint: "Click or drag it to seek.",

    lyrics_mode: "Synced lyrics",
    lyrics_mode_hint: "For Apple Music, uses the syllable-timed lyrics the app has downloaded, and sends song numbers to Apple to learn their names. For other apps, looks in AMLL TTML DB on GitHub and on lrclib.net, which receives each title and artist.",
    lyrics_off: "Off",
    lyrics_below_title: "Below the title",
    lyrics_two_lines: "Two lines, no title",
    lyrics_hide_buttons: "Wide lyrics",
    lyrics_hide_buttons_hint: "Hides the buttons while lyrics show. They come back when you point at the widget.",
    lyrics_shift: "Timing, in milliseconds",
    lyrics_shift_hint: "Raise it when lyrics come late. Lower it when they come early, such as with Bluetooth headphones.",

    sources_hint: "Turn off apps the widget should ignore.",
    sources_empty: "Play something and its app will appear here.",

    about_tagline: "A lightweight now-playing widget for the Windows taskbar.",
    source_code: "Source code",
    quit_widget: "Quit Kanade",
    quit_widget_hint: "Removes the widget from the taskbar until you start it again.",
    reset: "Reset settings",
    reset_hint: "Restores every setting in this window to its default.",
    reset_question: "Reset all settings?",
    reset_consequence: "Your layout, colors and other choices are lost.",
    reset_confirm: "Reset",
    save_failed: "Settings weren’t saved",
};

static KOREAN: Strings = Strings {
    nothing_playing: "재생 중인 곡 없음",
    unknown_title: "제목 없음",

    menu_settings: "설정",
    menu_source: "재생 앱",
    menu_source_auto: "자동",
    menu_quit: "Kanade 종료",

    settings_title: "Kanade 설정",
    page_general: "일반",
    page_appearance: "모양",
    page_layout: "배치",
    page_lyrics: "가사",
    page_sources: "재생 앱",
    page_about: "정보",

    system_default: "시스템 기본값",
    language: "언어",
    launch_at_startup: "Windows 시작 시 실행",
    launch_at_startup_hint: "로그인하면 위젯을 바로 표시합니다.",
    show_when_idle: "재생 중이 아닐 때도 표시",
    show_when_idle_hint: "위젯이 숨겨져 있으면 Kanade를 다시 실행해 설정을 열 수 있습니다.",

    group_position: "위치",
    side: "작업 표시줄 위치",
    side_left: "왼쪽",
    side_right: "오른쪽, 트레이 옆",
    offset: "가장자리와의 거리",
    offset_hint: "거리를 바꿔도 작업 표시줄 버튼과 겹치지 않습니다.",
    display: "디스플레이",
    display_primary: "주 디스플레이",
    display_other: "디스플레이 {n}",
    width: "너비",
    width_hint: "작업 표시줄에 자리가 부족하면 자동으로 줄어듭니다.",

    theme: "설정 창 테마",
    widget_theme: "위젯 색",
    widget_theme_hint: "라이트나 다크로 고정하면 위젯 뒤에 그 색의 판이 깔립니다.",
    widget_theme_taskbar: "작업 표시줄에 맞춤",
    theme_light: "라이트",
    theme_dark: "다크",
    accent: "강조 색",
    background: "배경",
    background_none: "없음",
    background_hover: "마우스를 올릴 때",
    background_always: "항상",
    text_size: "글자 크기",
    artwork_radius: "앨범 아트 모서리",

    layout_hint: "위젯에 표시할 항목을 왼쪽부터 순서대로 정합니다.",
    item_artwork: "앨범 아트",
    item_text: "제목과 아티스트",
    item_time: "재생 시간",
    item_shuffle: "셔플",
    item_previous: "이전 곡",
    item_play_pause: "재생/일시정지",
    item_next: "다음 곡",
    item_repeat: "반복",
    move_earlier: "위젯에서 왼쪽으로",
    move_later: "위젯에서 오른쪽으로",
    progress_bar: "재생 바",
    progress_bar_hint: "클릭하거나 끌어서 재생 위치를 바꿉니다.",

    lyrics_mode: "실시간 가사",
    lyrics_mode_hint: "Apple Music은 앱이 받아 둔 음절 단위 가사를 쓰고, 곡 이름을 알기 위해 Apple에 곡 번호를 보냅니다. 다른 앱의 가사는 GitHub의 AMLL TTML DB와 lrclib.net에서 찾으며, 곡 제목과 아티스트를 lrclib.net으로 보냅니다.",
    lyrics_off: "끔",
    lyrics_below_title: "제목 아래",
    lyrics_two_lines: "가사만 두 줄로",
    lyrics_hide_buttons: "가사 넓게 보기",
    lyrics_hide_buttons_hint: "가사가 나오는 동안 버튼을 숨깁니다. 위젯에 마우스를 올리면 다시 나타납니다.",
    lyrics_shift: "싱크 조절(밀리초)",
    lyrics_shift_hint: "가사가 늦으면 올리고, 블루투스 이어폰처럼 소리가 늦어 가사가 빠르면 내리세요.",

    sources_hint: "위젯에 표시하지 않을 앱을 끄세요.",
    sources_empty: "음악이나 영상을 재생하면 앱이 여기에 표시됩니다.",

    about_tagline: "Windows 작업 표시줄을 위한 가벼운 미디어 위젯입니다.",
    source_code: "소스 코드",
    quit_widget: "Kanade 종료",
    quit_widget_hint: "다시 실행할 때까지 작업 표시줄에서 위젯을 없앱니다.",
    reset: "설정 초기화",
    reset_hint: "이 창의 모든 설정을 기본값으로 되돌립니다.",
    reset_question: "모든 설정을 초기화할까요?",
    reset_consequence: "배치와 색을 비롯해 바꾼 설정이 모두 사라집니다.",
    reset_confirm: "초기화",
    save_failed: "설정을 저장하지 못했습니다",
};

static JAPANESE: Strings = Strings {
    nothing_playing: "再生中の曲はありません",
    unknown_title: "タイトルなし",

    menu_settings: "設定",
    menu_source: "再生アプリ",
    menu_source_auto: "自動",
    menu_quit: "Kanade を終了",

    settings_title: "Kanade の設定",
    page_general: "全般",
    page_appearance: "外観",
    page_layout: "レイアウト",
    page_lyrics: "歌詞",
    page_sources: "再生アプリ",
    page_about: "情報",

    system_default: "システムの既定",
    language: "言語",
    launch_at_startup: "Windows の起動時に開始",
    launch_at_startup_hint: "サインインするとウィジェットを表示します。",
    show_when_idle: "再生していないときも表示",
    show_when_idle_hint: "非表示のときは、Kanade をもう一度起動すると設定が開きます。",

    group_position: "位置",
    side: "タスクバーの位置",
    side_left: "左",
    side_right: "右（トレイの隣）",
    offset: "端からの距離",
    offset_hint: "距離を変えてもタスクバーのボタンには重なりません。",
    display: "ディスプレイ",
    display_primary: "メインディスプレイ",
    display_other: "ディスプレイ {n}",
    width: "幅",
    width_hint: "タスクバーに空きがないときは自動で縮みます。",

    theme: "設定ウィンドウのテーマ",
    widget_theme: "ウィジェットの色",
    widget_theme_hint: "ライトまたはダークに固定すると、その色の背景がウィジェットに付きます。",
    widget_theme_taskbar: "タスクバーに合わせる",
    theme_light: "ライト",
    theme_dark: "ダーク",
    accent: "アクセントカラー",
    background: "背景",
    background_none: "なし",
    background_hover: "ホバー時",
    background_always: "常に表示",
    text_size: "文字サイズ",
    artwork_radius: "アートワークの角丸",

    layout_hint: "ウィジェットに表示する項目を左から順に選びます。",
    item_artwork: "アートワーク",
    item_text: "タイトルとアーティスト",
    item_time: "再生時間",
    item_shuffle: "シャッフル",
    item_previous: "前の曲",
    item_play_pause: "再生/一時停止",
    item_next: "次の曲",
    item_repeat: "リピート",
    move_earlier: "ウィジェットで左へ",
    move_later: "ウィジェットで右へ",
    progress_bar: "再生バー",
    progress_bar_hint: "クリックまたはドラッグで再生位置を変更します。",

    lyrics_mode: "同期歌詞",
    lyrics_mode_hint: "Apple Music では、アプリが取得済みの音節単位の歌詞を使い、曲名を調べるため曲番号を Apple に送信します。ほかのアプリの歌詞は GitHub の AMLL TTML DB と lrclib.net で探し、曲名とアーティスト名を lrclib.net に送信します。",
    lyrics_off: "オフ",
    lyrics_below_title: "タイトルの下",
    lyrics_two_lines: "歌詞のみ 2 行",
    lyrics_hide_buttons: "歌詞を広く表示",
    lyrics_hide_buttons_hint: "歌詞の表示中はボタンを隠します。ウィジェットにマウスを重ねると、また現れます。",
    lyrics_shift: "タイミング調整(ミリ秒)",
    lyrics_shift_hint: "歌詞が遅いときは上げ、Bluetooth イヤホンなどで歌詞が早いときは下げてください。",

    sources_hint: "ウィジェットに表示しないアプリをオフにします。",
    sources_empty: "何か再生すると、ここにアプリが表示されます。",

    about_tagline: "Windows タスクバーのための軽量メディアウィジェットです。",
    source_code: "ソースコード",
    quit_widget: "Kanade を終了",
    quit_widget_hint: "もう一度起動するまで、タスクバーからウィジェットを消します。",
    reset: "設定をリセット",
    reset_hint: "このウィンドウのすべての設定を既定値に戻します。",
    reset_question: "すべての設定をリセットしますか？",
    reset_consequence: "レイアウトや色など、変更した内容はすべて失われます。",
    reset_confirm: "リセット",
    save_failed: "設定を保存できませんでした",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_names_pick_a_supported_language() {
        assert_eq!(Language::from_locale("ko-KR"), Language::Korean);
        assert_eq!(Language::from_locale("ja"), Language::Japanese);
        assert_eq!(Language::from_locale("en-GB"), Language::English);
        assert_eq!(Language::from_locale("fr-FR"), Language::English);
    }
}
