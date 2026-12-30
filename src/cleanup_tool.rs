//! Only included in the optional, explicitly selected uninstaller component.
#![windows_subsystem = "windows"]
mod cleanup;
fn main() {
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--remove-orbit-data")) {
        std::process::exit(2);
    }
    if !cleanup::clear() {
        std::process::exit(1);
    }
}
