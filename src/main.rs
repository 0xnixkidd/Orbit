#![windows_subsystem = "windows"]
mod gfx;
mod helios;
mod library;
mod menu;
mod system;
mod windows;
fn main() {
    windows::run();
}
