//! A separator that stops answering: one that never says it is ready and
//! one that goes quiet over a voiceprint. Alone in its own test program,
//! and both cases in one test: each fake separator is a script written just
//! before it starts, and another test starting a process at that moment
//! could keep the file busy.
#![cfg(all(feature = "falantes", unix))]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use qn_voice::separador::SeparatorProcess;
use qn_voice::speakers::Voiceprinter;
use qn_voice::{Stop, VoiceError};

/// The times the stuck separators are given, far below the app's.
const SHORT: Duration = Duration::from_millis(300);

/// Writes `script` as an executable fake separator in `dir`. The
/// environment is empty, so no `PATH`: commands go by their full path.
fn fake(dir: &Path, name: &str, script: &str) -> std::path::PathBuf {
    let program = dir.join(name);
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    program
}

/// Whether the process `id` is gone (Linux; elsewhere nothing to look at).
fn gone(id: u32) -> bool {
    !cfg!(target_os = "linux") || !Path::new(&format!("/proc/{id}")).exists()
}

#[test]
fn a_separator_that_stops_answering_is_ended_without_waiting_for_the_meeting() {
    let dir = tempfile::tempdir().unwrap();

    // Never says it is ready: the start gives up on its own, though the
    // meeting's stop is never set.
    let silent = fake(dir.path(), "silent", "#!/bin/sh\nexec /bin/sleep 30\n");
    let started =
        SeparatorProcess::start_within(&silent, dir.path(), Stop::default(), SHORT, SHORT);
    assert!(
        matches!(&started, Err(VoiceError::Model(m)) if m.contains("not ready in time")),
        "{:?}",
        started.as_ref().err()
    );

    // Says it is ready, then never answers: the voiceprint gives up on its
    // own, the child is killed, and every later call fails at once.
    let stuck = fake(
        dir.path(),
        "stuck",
        "#!/bin/sh\nprintf 'QNV1\\000'\nexec /bin/sleep 30\n",
    );
    let mut separator =
        SeparatorProcess::start_within(&stuck, dir.path(), Stop::default(), SHORT, SHORT).unwrap();
    let id = separator.id();
    let first = separator.voiceprint(&[0.0; 16]);
    assert!(
        matches!(&first, Err(VoiceError::Model(m)) if m.contains("took longer")),
        "{first:?}"
    );
    assert!(matches!(
        separator.voiceprint(&[0.0; 16]),
        Err(VoiceError::Model(_))
    ));
    drop(separator);
    assert!(gone(id));
}
