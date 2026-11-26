fn main() {
    // Embed icon/manifest resources only when actually building on Windows.
    // (A `cargo check --target x86_64-pc-windows-msvc` from Linux skips this:
    // winresource would try to invoke rc.exe, which only exists on Windows.)
    let target_windows =
        std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let host_windows = std::env::consts::OS == "windows";
    if target_windows && host_windows {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icons/icon.ico");
        res.compile().expect("failed to embed icon resource");
    }
    println!("cargo:rerun-if-changed=icons/icon.ico");
}
