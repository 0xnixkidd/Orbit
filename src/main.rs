#![windows_subsystem = "windows"]
mod browser;
mod cleanup;
mod controls;
mod discovery;
mod display;
mod embed;
mod gfx;
mod library;
mod menu;
mod network;
mod power;
mod sound;
mod system;
mod windows;
fn main() {
    windows::run();
}
