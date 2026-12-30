#![windows_subsystem = "windows"]
mod browser;
mod cleanup;
mod controls;
mod discovery;
mod display;
mod embed;
mod gfx;
mod keyboard;
mod library;
mod menu;
mod network;
mod power;
mod sound;
mod system;
mod update_api;
mod updates;
mod windows;
fn main() {
    update_api::dispatch_install();
    windows::run();
}
