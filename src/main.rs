#![windows_subsystem = "windows"]
mod browser;
mod cleanup;
mod discovery;
mod embed;
mod gfx;
mod library;
mod menu;
mod system;
mod windows;
fn main() {
    windows::run();
}
