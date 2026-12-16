//! A separator that answers garbage. Alone in its own test program: the
//! fake separator is a script written just before it starts, and another
//! test starting a process at that moment could keep the file busy.
#![cfg(all(feature = "falantes", unix))]

use std::os::unix::fs::PermissionsExt;

use qn_voice::separador::SeparatorProcess;
use qn_voice::speakers::Voiceprinter;
use qn_voice::{Stop, VoiceError};

#[test]
fn a_garbled_answer_ends_the_separator_and_every_later_call_fails() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("fake-separator");
    // Says it is ready, then answers anything with bytes that are not an
    // answer, and stays alive. The environment is empty, so no `PATH`.
    std::fs::write(
        &program,
        "#!/bin/sh\nprintf 'QNV1\\000'\nprintf 'XXXX'\nexec /bin/sleep 30\n",
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut separator = SeparatorProcess::start(&program, dir.path(), Stop::default()).unwrap();
    let id = separator.id();
    let first = separator.voiceprint(&[0.0; 16]);
    assert!(
        matches!(&first, Err(VoiceError::Model(m)) if m.contains("stopped answering")),
        "{first:?}"
    );
    // The child was killed: the next call cannot read the rest of the
    // garbage as a voiceprint.
    assert!(matches!(
        separator.voiceprint(&[0.0; 16]),
        Err(VoiceError::Model(_))
    ));
    drop(separator);
    if cfg!(target_os = "linux") {
        assert!(!std::path::Path::new(&format!("/proc/{id}")).exists());
    }
}
