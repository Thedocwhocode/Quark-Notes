// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Starts the desktop app; everything lives in the library's `run`.
fn main() {
    quark_notes_desktop::run();
}
