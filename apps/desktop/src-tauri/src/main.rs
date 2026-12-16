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
        // The same closing of memory as the app's own (`run`), done again
        // because it does not pass on to a new program. A separator the
        // system leaves open takes no sound: the meeting goes on with the
        // computer's sound as a whole and says why.
        qn_ask::sidecar::harden_process().memory_as_promised()
    });
    quark_notes_desktop::run();
}
