// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Starts the desktop app; everything lives in the library's `run`. Started
/// as the isolated PDF reader (phase 14, deliverable 5b), it answers one
/// request and exits before any window, file or socket is opened. Started
/// as a meeting's voice separator (phase 20, deliverable 6b), it closes its
/// memory to other programs, answers until the meeting ends and exits.
fn main() {
    qn_leitor::serve_if_asked();
    qn_voice::separador::serve_if_asked(|| {
        // The same closing of memory as the app's own (`run`). Its stderr is
        // thrown away: what the system refuses here it refused the app too,
        // which said so when it started.
        let _ = qn_ask::sidecar::harden_process();
    });
    quark_notes_desktop::run();
}
