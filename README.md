# <img src="assets/icon.png" width="32" alt=""> Kanade

A lightweight now-playing widget that lives inside the Windows taskbar.
Written in Rust with [GPUI](https://gpui.rs) and [GPUI Kit](https://gpui-kit.com). No web view.

[한국어](README.ko.md) · [日本語](README.ja.md)

<img src="docs/widget.png" width="340" alt="The widget playing a song">

<img src="docs/settings.png" width="600" alt="The settings window">

## What it does

- Shows album art, title and artist, with shuffle, previous, play, next and repeat.
- Seeks when you click or drag the progress bar.
- Works with every app that reports to Windows' media controls: Apple Music,
  Spotify, Cider, foobar2000, and YouTube or any other site in Chrome, Edge and Firefox.
- Shows synced lyrics in the same two lines, so the taskbar stays as thin as it was.
  They fill up syllable by syllable where the timing is known, and take over the
  space of the buttons until you point at the widget.
- Takes its colors from the taskbar, so it looks like part of it.
- Hides and slides with the taskbar, stays below full-screen apps, and makes room for taskbar buttons.
- Lets you choose the items and their order, width, position, colors, text size and more.
- Speaks English, Korean and Japanese, in light and dark.

A button is dimmed when the playing app doesn't support it, and shuffle and
repeat are hidden. Apple Music and browsers offer neither.

## Requirements

Windows 11, or Windows 10 1903 and later with a horizontal taskbar.

## Use

Run `kanade.exe`. Right-click the widget for its menu, which opens the settings
and picks the app to follow. Run it again to open the settings when the widget
is hidden.

Settings are stored in `%APPDATA%\Kanade\settings.json`. Edits to the file
apply at once.

## Privacy

Kanade makes no network requests unless you turn on lyrics. Then it looks in
these places, in this order:

1. For Apple Music, the lyrics the app has already downloaded to this PC. To
   learn which song a file belongs to, Kanade sends its catalog number to Apple.
   Apple doesn't document this cache, so an update of the app may end it.
2. [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db) on GitHub. Kanade
   downloads its index and the file of the song it finds there.
3. [LRCLIB](https://lrclib.net), which receives the title and artist. Its
   lyrics are timed by line.

## Build

Install [rustup](https://rustup.rs) and the Visual Studio C++ build tools, then:

```sh
cargo build --release
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the code layout and checks.

## License

[MIT](LICENSE). Icons are from [Phosphor](https://phosphoricons.com) (MIT).
The agent skills in `.claude/skills` keep their own licenses.
