//! Checks with the real Whisper. They need the files, so they run only
//! when QN_VOZ_DIR points at a folder holding the default model, the voice
//! detector and the sample recording (the CI job "voz" downloads them):
//!
//! QN_VOZ_DIR=/path cargo test --release -p qn-voice --features whisper,arquivos -- --ignored --test-threads=1
//!
//! One at a time: each test uses every core, and two at once would
//! measure the fight between them rather than the speed.
#![cfg(all(feature = "whisper", feature = "arquivos"))]

use qn_voice::model::{SMALL, VAD};
use qn_voice::{Options, Transcriber, WhisperTranscriber, decode, text};
use std::path::PathBuf;
use std::time::Instant;

/// whisper.cpp's sample: eleven seconds of John F. Kennedy's 1961
/// inaugural address, in the public domain.
const SAMPLE: &str = "jfk.wav";

fn dir() -> PathBuf {
    PathBuf::from(std::env::var("QN_VOZ_DIR").expect("set QN_VOZ_DIR"))
}

fn whisper() -> WhisperTranscriber {
    let d = dir();
    SMALL
        .file
        .verify(&d)
        .expect("the model matches its pinned checksum");
    VAD.verify(&d)
        .expect("the detector matches its pinned checksum");
    WhisperTranscriber::load(SMALL.id, &d.join(SMALL.file.name), Some(&d.join(VAD.name)))
        .expect("the model loads")
}

fn words(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn sample() -> qn_voice::Pcm {
    let bytes = std::fs::read(dir().join(SAMPLE)).unwrap();
    decode::decode(bytes, Some("wav")).unwrap()
}

#[test]
#[ignore = "needs the model files"]
fn transcribes_the_sample() {
    let w = whisper();
    let segments = w.transcribe(&sample(), &Options::default()).unwrap();
    let said = words(&text::plain(&segments));
    println!("{said}");
    assert!(
        said.contains("ask not what your country can do for you"),
        "{said}"
    );
    assert!(text::timestamped(&segments).starts_with("[00:0"));
}

/// The plan's goal: a minute of speech in under a minute, with no GPU.
/// Whisper always works on 30-second windows, so an 11-second clip would
/// pay for a whole window; five copies of the sample with a pause between
/// them make about a minute, the length the goal is about.
#[test]
#[ignore = "needs the model files"]
fn a_minute_of_speech_takes_under_a_minute() {
    let w = whisper();
    let one = sample();
    let pause = vec![0.0f32; 16_000];
    let mut minute = Vec::new();
    for _ in 0..5 {
        minute.extend_from_slice(&one);
        minute.extend_from_slice(&pause);
    }
    let minute = qn_voice::Pcm::new(minute);
    let spoken = minute.duration_ms();
    let started = Instant::now();
    let segments = w.transcribe(&minute, &Options::default()).unwrap();
    let took = started.elapsed().as_millis() as u64;
    let said = words(&text::plain(&segments));
    println!("{spoken} ms of speech in {took} ms");
    assert!(said.matches("ask not").count() >= 4, "{said}");
    assert!(took < spoken, "{took} ms for {spoken} ms of speech");
}

#[test]
#[ignore = "needs the model files"]
fn silence_and_hum_give_no_text() {
    let w = whisper();
    // Five seconds of a faint 50 Hz hum and noise: no one is talking.
    let mut seed = 7u32;
    let pcm: Vec<f32> = (0..80_000)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 9) as f32 / (1u32 << 23) as f32 - 0.5;
            0.003 * (2.0 * std::f32::consts::PI * 50.0 * i as f32 / 16_000.0).sin() + 0.002 * noise
        })
        .collect();
    let segments = w
        .transcribe(
            &pcm,
            &Options {
                language: Some("pt".into()),
                ..Options::default()
            },
        )
        .unwrap();
    assert_eq!(text::plain(&segments), "", "{segments:?}");
}
