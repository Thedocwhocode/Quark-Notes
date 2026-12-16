//! Checks with the real voice separator (CAM++ from 3D-Speaker, Apache-2.0,
//! as exported by sherpa-onnx). They need the files, so they run only when
//! QN_VOZ_DIR points at a folder holding the model and the four-speaker
//! sample recording (the CI job "voz" downloads them):
//!
//! QN_VOZ_DIR=/path cargo test --release -p qn-voice --features falantes,arquivos --test voiceprint_real -- --ignored
#![cfg(all(feature = "falantes", feature = "arquivos"))]

use qn_voice::speakers::{SAME_VOICE, Speakers, Voiceprinter};
use qn_voice::{CamPlus, decode};
use std::path::PathBuf;

/// sherpa-onnx's sample (Apache-2.0): 57 seconds of four people taking
/// turns, in Chinese, 16 kHz mono.
const SAMPLE: &str = "0-four-speakers-zh.wav";

/// Stretches of the sample (who, from, to, in seconds), in the order they
/// are said, each 1.5 s or longer and each spoken by one person alone, as
/// heard and as the model's own likeness of each stretch to the others
/// shows. "D" is read once as one long line, so a line longer than the
/// model's three-second stretch is covered too.
const LINES: &[(char, f32, f32)] = &[
    ('A', 0.0, 2.0),
    ('A', 2.0, 4.0),
    ('A', 4.0, 6.0),
    ('B', 7.0, 9.0),
    ('B', 9.0, 11.0),
    ('B', 11.0, 12.5),
    ('C', 13.5, 15.5),
    ('C', 15.5, 17.0),
    ('A', 21.0, 23.0),
    ('A', 23.0, 24.5),
    ('D', 27.0, 38.5),
    ('D', 30.0, 32.0),
    ('D', 33.0, 35.0),
    ('D', 36.0, 38.0),
    ('C', 47.5, 49.5),
    ('A', 52.0, 54.0),
];

/// The folder with the files; its absence is an error, never "nothing to check".
fn dir() -> PathBuf {
    PathBuf::from(std::env::var("QN_VOZ_DIR").expect("set QN_VOZ_DIR"))
}

/// The model, which loading checks against its pinned SHA-256.
fn separator() -> CamPlus {
    CamPlus::load(&dir()).expect("the separator matches its checksum and loads")
}

/// The sample's samples at 16 kHz.
fn sample() -> Vec<f32> {
    let bytes = std::fs::read(dir().join(SAMPLE)).expect("the sample recording");
    decode::decode(bytes, Some("wav")).unwrap().to_vec()
}

/// The samples from `from` to `to` seconds.
fn cut(pcm: &[f32], from: f32, to: f32) -> &[f32] {
    &pcm[(from * 16_000.0) as usize..(to * 16_000.0) as usize]
}

#[test]
#[ignore = "needs the model files"]
fn four_people_get_four_numbers_and_each_keeps_theirs() {
    let pcm = sample();
    let mut cam = separator();
    let mut speakers = Speakers::new(SAME_VOICE, 8);
    let mut given: Vec<(char, u8)> = Vec::new();
    for &(who, from, to) in LINES {
        let print = cam
            .voiceprint(cut(&pcm, from, to))
            .unwrap()
            .expect("long enough to tell");
        given.push((who, speakers.who(&print)));
    }
    let numbers: String = given.iter().map(|(w, n)| format!("{w}{n} ")).collect();
    println!("{numbers}");
    for (who, n) in [('A', 1), ('B', 2), ('C', 3), ('D', 4)] {
        assert!(
            given.iter().filter(|g| g.0 == who).all(|g| g.1 == n),
            "{who} should always be {n}: {numbers}"
        );
    }
}

#[test]
#[ignore = "needs the model files"]
fn a_line_of_one_second_is_too_short_to_tell() {
    let pcm = sample();
    let mut cam = separator();
    assert!(cam.voiceprint(cut(&pcm, 27.0, 28.0)).unwrap().is_none());
    assert!(cam.voiceprint(cut(&pcm, 27.0, 28.5)).unwrap().is_some());
}

#[test]
#[ignore = "needs the model files"]
fn a_stop_gives_up_a_voiceprint_under_way_and_the_separator_still_works() {
    let pcm = sample();
    let mut cam = separator();
    // Already set: given up before the line is read.
    let stop = qn_voice::Stop::default();
    cam.stop_on(stop.clone());
    stop.set();
    assert!(matches!(
        cam.voiceprint(cut(&pcm, 0.0, 2.0)),
        Err(qn_voice::VoiceError::Stopped)
    ));
    // Set while the whole recording (about forty overlapping stretches of three
    // seconds, some seconds of work) is being read: given up midway.
    let stop = qn_voice::Stop::default();
    cam.stop_on(stop.clone());
    let setter = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(50));
        stop.set();
    });
    assert!(matches!(
        cam.voiceprint(&pcm),
        Err(qn_voice::VoiceError::Stopped)
    ));
    setter.join().unwrap();
    // A new meeting's switch: the same separator reads again.
    cam.stop_on(qn_voice::Stop::default());
    assert!(cam.voiceprint(cut(&pcm, 0.0, 2.0)).unwrap().is_some());
}

#[test]
#[ignore = "needs the model files"]
fn the_runs_on_silence_leave_every_voiceprint_as_it_was() {
    let pcm = sample();
    let (a, b) = (cut(&pcm, 0.0, 2.0), cut(&pcm, 7.0, 9.0));
    // A fresh separator, first on A: its run on silence comes first.
    let first = separator().voiceprint(a).unwrap().expect("long enough");
    // Another one that read B first, in a thread whose working areas the
    // first one's scrub on drop has just filled with sums of zeros.
    let mut used = separator();
    used.voiceprint(b).unwrap().expect("long enough");
    let again = used.voiceprint(a).unwrap().expect("long enough");
    assert_eq!(first.len(), again.len());
    for (x, y) in first.iter().zip(again.iter()) {
        assert!((x - y).abs() < 1e-6, "{x} != {y}");
    }
    // The scrub on drop runs even once the vault is closing.
    let stop = qn_voice::Stop::default();
    used.stop_on(stop.clone());
    stop.set();
    drop(used);
}

/// The separator on its own, built with these tests, to start as a child.
fn program() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_qn-voz-separador"))
}

#[test]
#[ignore = "needs the model files"]
fn the_separator_in_its_own_process_gives_the_same_voiceprints() {
    let pcm = sample();
    let mut here = separator();
    let mut apart =
        qn_voice::separador::SeparatorProcess::start(&program(), &dir(), qn_voice::Stop::default())
            .expect("the child loads the model");
    for &(_, from, to) in LINES {
        let a = here.voiceprint(cut(&pcm, from, to)).unwrap().unwrap();
        let b = apart.voiceprint(cut(&pcm, from, to)).unwrap().unwrap();
        for (x, y) in a.iter().zip(b.iter()) {
            assert!((x - y).abs() < 1e-5, "{x} != {y}");
        }
    }
    // Too short is too short there as well.
    assert!(apart.voiceprint(cut(&pcm, 0.0, 1.0)).unwrap().is_none());
    // Once dropped, the child is gone (its memory is the system's again).
    let id = apart.id();
    drop(apart);
    if cfg!(target_os = "linux") {
        assert!(!std::path::Path::new(&format!("/proc/{id}")).exists());
    }
}

#[test]
#[ignore = "needs the model files"]
fn a_stop_kills_the_separator_process_mid_voiceprint() {
    let pcm = sample();
    let stop = qn_voice::Stop::default();
    let mut apart = qn_voice::separador::SeparatorProcess::start(&program(), &dir(), stop.clone())
        .expect("the child loads the model");
    let setter = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(50));
        stop.set();
    });
    let started = std::time::Instant::now();
    // The whole recording takes some seconds: the kill ends it well before.
    assert!(matches!(
        apart.voiceprint(&pcm),
        Err(qn_voice::VoiceError::Stopped)
    ));
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    setter.join().unwrap();
    // And it stays given up.
    assert!(matches!(
        apart.voiceprint(cut(&pcm, 0.0, 2.0)),
        Err(qn_voice::VoiceError::Stopped)
    ));
}
