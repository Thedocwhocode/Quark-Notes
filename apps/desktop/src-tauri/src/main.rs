// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Starts the desktop app; everything lives in the library's `run`. Started
/// as the isolated PDF reader (phase 14, deliverable 5b), it answers one
/// request and exits before any window, file or socket is opened.
fn main() {
    qn_leitor::serve_if_asked();
    quark_notes_desktop::run();
}
