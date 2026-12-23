# Kanade

Read [CONTRIBUTING.md](CONTRIBUTING.md) for the code layout and the checks CI runs.

- Load the `rust-skills` skill before you write or review Rust.
- Load `gpui-kit` before you use a GPUI API, and `gpui-kit-design-guides` before you change something visible.
- Test the widget against `cargo run --example fake_player`, not the user's own player.
- Native window calls re-enter GPUI. Make them between borrows of `cx`, as `widget::keep_window` does.
