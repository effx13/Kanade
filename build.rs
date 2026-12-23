//! Embeds the program's icon and version details.
#![allow(clippy::print_stdout, reason = "how build scripts talk to Cargo")]

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "Kanade")
        .set("FileDescription", "Kanade")
        .compile()
}
