//! The voice separator started as a child process, without the model: what
//! it says when the model is missing or changed, and a meeting cut before
//! it starts. The checks with the real model are in `voiceprint_real`.
#![cfg(feature = "falantes")]

use std::path::Path;

use qn_voice::model::VOICES;
use qn_voice::separador::SeparatorProcess;
use qn_voice::{Stop, VoiceError};

/// The separator on its own, built with these tests.
fn program() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_qn-voz-separador"))
}

#[test]
fn a_missing_model_is_told_by_the_child_as_by_a_load_here() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        SeparatorProcess::start(program(), dir.path(), Stop::default()),
        Err(VoiceError::NotInstalled)
    ));
}

#[test]
fn a_model_changed_on_disk_is_refused_by_the_child() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(VOICES.name), b"changed on disk").unwrap();
    assert!(matches!(
        SeparatorProcess::start(program(), dir.path(), Stop::default()),
        Err(VoiceError::Checksum { .. })
    ));
}

#[test]
fn a_cut_meeting_starts_no_separator() {
    let dir = tempfile::tempdir().unwrap();
    let stop = Stop::default();
    stop.set();
    assert!(matches!(
        SeparatorProcess::start(program(), dir.path(), stop),
        Err(VoiceError::Stopped)
    ));
}

#[test]
fn a_program_that_cannot_start_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        SeparatorProcess::start(&dir.path().join("missing"), dir.path(), Stop::default()),
        Err(VoiceError::Io(_))
    ));
}
