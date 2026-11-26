//! Snezhok — snow on the desktop. Entry point.

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod render;
#[cfg(windows)]
mod sysapi;
#[cfg(windows)]
mod tray;

#[cfg(windows)]
fn main() {
    unsafe { app::run() };
}

#[cfg(not(windows))]
fn main() {
    println!("Снежок запускается только на Windows.");
}
