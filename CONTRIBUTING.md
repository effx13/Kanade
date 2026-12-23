# Contributing

`rust-toolchain.toml` pins the compiler, and rustup installs it on first use.
Run what CI runs before you push:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo deny check   # cargo install cargo-deny
```

## Code layout

One program plays two roles, each in its own process. The settings window
writes `settings.json`, and the widget watches it. Closing the window returns
all the memory its components used.

| Path | What it holds |
| --- | --- |
| `src/widget/` | The widget's view, and the loop that keeps its window in the taskbar |
| `src/settings_window.rs` | The settings window |
| `src/media/` | Media sessions, album art and playback position |
| `src/lyrics/` | The lyrics sources, tried in order by `mod.rs`, and their parsers |
| `src/platform/` | Everything that calls Win32 |
| `src/settings.rs`, `src/i18n.rs`, `src/theme.rs` | Preferences, interface text and colors |

`unsafe` is denied. A file under `src/platform/` that needs it opts in with a
reason, and every block states why it is sound.

A new language is a new `Strings` value in `src/i18n.rs`. The compiler lists
the texts that are missing.

## Try it without a music player

```sh
cargo run --example fake_player -- C:\path\to\cover.png
```

It publishes a track that accepts every command, and prints each one it gets.
Add `--basic` for a session like a browser's, without shuffle or repeat.
