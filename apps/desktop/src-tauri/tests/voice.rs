//! Voice through the window's commands, with a recorded "microphone" and the
//! counting stand-in for Whisper, so no model or sound card is needed.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use qn_core::KdfParams;
use qn_engine_client::EngineClient;
use qn_voice::{CountingTranscriber, Transcriber};
use quark_notes_desktop::backend::{Backend, engine_path};
use quark_notes_desktop::voice::{Capture, Microphone, VoiceEvent};

const RATE: u32 = 48_000;

fn backend(dir: &std::path::Path) -> Arc<Backend> {
    Arc::new(Backend::new(
        dir,
        EngineClient::new(engine_path()),
        KdfParams::insecure_fast(),
    ))
}

fn tone(seconds: f32, rate: u32) -> Vec<f32> {
    let n = (seconds * rate as f32) as usize;
    (0..n)
        .map(|i| 0.3 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / rate as f32).sin())
        .collect()
}

fn silence(seconds: f32, rate: u32) -> Vec<f32> {
    vec![0.0; (seconds * rate as f32) as usize]
}

/// Plays a fixed recording into the belt, in 10 ms blocks, as a sound card
/// would. The belt stays open until the capture is dropped.
struct RecordedMic(Vec<f32>);

struct RecordedCapture(#[allow(dead_code)] Sender<Vec<f32>>);

impl Capture for RecordedCapture {
    fn rate(&self) -> u32 {
        RATE
    }
}

impl Microphone for RecordedMic {
    fn open(&self, belt: Sender<Vec<f32>>) -> Result<Box<dyn Capture>, String> {
        for block in self.0.chunks(RATE as usize / 100) {
            belt.send(block.to_vec()).map_err(|e| e.to_string())?;
        }
        Ok(Box::new(RecordedCapture(belt)))
    }
}

struct BrokenMic;

impl Microphone for BrokenMic {
    fn open(&self, _: Sender<Vec<f32>>) -> Result<Box<dyn Capture>, String> {
        Err("nenhum microfone encontrado".into())
    }
}

/// A 16-bit mono WAV file, as a recorder app would save it.
fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

#[test]
fn without_a_model_every_action_says_what_to_do() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let st = b.voice_status().unwrap();
    assert_eq!(st.models.len(), 3);
    assert!(st.models.iter().all(|m| !m.installed));
    assert!(st.chosen.is_none() && !st.ready && !st.recording && !st.microphone);
    assert_eq!(st.language, "pt");

    let err = b.dictation_start().unwrap_err();
    assert!(err.contains("Baixe um modelo"), "{err}");
    let err = b.voice_transcribe(wav(&tone(1.0, 16_000), 16_000), Some("wav"));
    assert!(err.unwrap_err().contains("Baixe um modelo"));
    assert!(
        b.voice_choose("small-q5_1")
            .unwrap_err()
            .contains("ainda não foi baixado")
    );
    assert!(
        b.voice_choose("gigante")
            .unwrap_err()
            .contains("desconhecido")
    );
    assert_eq!(
        b.dictation_stop().unwrap(),
        "",
        "stopping when idle is harmless"
    );
}

#[test]
fn the_language_is_kept_between_sessions() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.voice_language("en").unwrap();
    assert!(b.voice_language("klingon").is_err());
    assert_eq!(b.voice_status().unwrap().language, "en");

    let again = backend(tmp.path());
    again.start_voice();
    assert_eq!(again.voice_status().unwrap().language, "en");
}

#[test]
fn an_audio_file_becomes_text_with_times_and_silence_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_transcriber(Arc::new(CountingTranscriber));

    let mut speech = tone(2.0, 44_100);
    speech.extend(silence(1.0, 44_100));
    let text = b
        .voice_transcribe(wav(&speech, 44_100), Some("wav"))
        .unwrap();
    assert_eq!(text, "[00:00] palavra1\n[00:01] palavra2");

    let err = b
        .voice_transcribe(wav(&silence(2.0, 16_000), 16_000), Some("wav"))
        .unwrap_err();
    assert!(err.contains("Não ouvi fala"), "{err}");
    let err = b
        .voice_transcribe(b"isto nao e audio".to_vec(), None)
        .unwrap_err();
    assert!(err.contains("Não consegui ler o áudio"), "{err}");
}

#[test]
fn dictation_sends_each_phrase_as_it_ends_and_stop_returns_the_last() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_transcriber(Arc::new(CountingTranscriber));
    let heard = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&heard);
    b.set_voice_notifier(move |e| sink.lock().unwrap().push(e));

    // A phrase of three seconds, a pause, then two more seconds of talk
    // that is still going when the user presses stop.
    let mut recording = tone(3.0, RATE);
    recording.extend(silence(1.0, RATE));
    recording.extend(tone(2.0, RATE));
    b.set_microphone(Arc::new(RecordedMic(recording)));

    b.dictation_start().unwrap();
    b.dictation_start().unwrap();
    assert!(b.voice_status().unwrap().recording);
    assert!(
        b.voice_remove("small-q5_1")
            .unwrap_err()
            .contains("Pare o ditado")
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    while heard.lock().unwrap().is_empty() {
        assert!(Instant::now() < deadline, "the first phrase never arrived");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        heard.lock().unwrap()[0],
        VoiceEvent::Text {
            text: "palavra1 palavra2 palavra3".into()
        },
        "the pause ends the first phrase before stop is pressed"
    );

    let last = b.dictation_stop().unwrap();
    assert!(last.starts_with("palavra1 palavra2"), "{last}");
    assert!(!b.voice_status().unwrap().recording);
    assert_eq!(
        heard.lock().unwrap().len(),
        1,
        "the last piece is returned, not sent"
    );
}

#[test]
fn a_missing_microphone_is_reported_and_nothing_is_left_recording() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.use_transcriber(Arc::new(CountingTranscriber));
    assert!(
        b.dictation_start()
            .unwrap_err()
            .contains("não tem acesso ao microfone")
    );

    b.set_microphone(Arc::new(BrokenMic));
    let err = b.dictation_start().unwrap_err();
    assert!(err.contains("nenhum microfone encontrado"), "{err}");
    assert!(!b.voice_status().unwrap().recording);
}

/// Puts files of the right size where the model would be. They hold
/// zeros, so loading them fails, which is fine for these checks.
fn fake_install(models: &std::path::Path, id: &str) {
    let m = qn_voice::model::find(id).unwrap();
    let dir = models.join("whisper");
    std::fs::create_dir_all(&dir).unwrap();
    for f in m.files() {
        let file = std::fs::File::create(dir.join(f.name)).unwrap();
        file.set_len(f.bytes).unwrap();
    }
}

#[test]
fn a_load_that_finishes_after_the_model_was_removed_is_dropped() {
    let tmp = tempfile::tempdir().unwrap();
    let models = tmp.path().join("modelos");
    let b = backend(&tmp.path().join("cofre"));
    b.set_models_dir(&models);
    fake_install(&models, "small-q5_1");
    fake_install(&models, "base-q5_1");

    b.voice_choose("small-q5_1").unwrap();
    let st = b.voice_status().unwrap();
    assert_eq!(st.chosen.as_deref(), Some("small-q5_1"));
    let loading = b.voice_generation();

    // The user removes the model while it is still loading.
    b.voice_remove("small-q5_1").unwrap();
    let late: Arc<dyn Transcriber> = Arc::new(CountingTranscriber);
    b.finish_voice_load(loading, Ok(late));
    let st = b.voice_status().unwrap();
    assert!(!st.ready && st.chosen.is_none());

    // The detector stays while another model needs it, and goes with the last.
    let vad = models.join("whisper").join(qn_voice::model::VAD.name);
    assert!(vad.exists());
    b.voice_remove("base-q5_1").unwrap();
    assert!(!vad.exists());
    assert!(
        b.voice_status()
            .unwrap()
            .models
            .iter()
            .all(|m| !m.installed)
    );
}
