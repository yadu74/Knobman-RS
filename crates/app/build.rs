//! Embed the exe icon / version info on native Windows builds.
//! Cross-builds from Linux skip this (rc.exe / windres may not be present);
//! the resulting exe simply has no embedded icon.

fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    let target_windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    if target_windows && cfg!(windows) {
        let mut res = winres::WindowsResource::new();
        res.set_icon("icon.ico");
        res.set("FileDescription", "KnobMan-RS knob image editor");
        res.set("ProductName", "KnobMan-RS");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres skipped: {e}");
        }
    }
}
