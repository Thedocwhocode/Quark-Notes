//! Voice through the window's commands, with a recorded "microphone" and the
//! counting stand-in for Whisper, so no model or sound card is needed.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod common;

use common::new_backend as backend;
use qn_voice::{CountingTranscriber, Transcriber};
use quark_notes_desktop::msg::Msg;
use quark_notes_desktop::voice::{Capture, Microphone, VoiceEvent};

const RATE: u32 = 48_000;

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
    fn open(&self, belt: Sender<Vec<f32>>) -> Result<Box<dyn Capture>, Msg> {
        for block in self.0.chunks(RATE as usize / 100) {
            belt.send(block.to_vec()).map_err(Msg::internal)?;
        }
        Ok(Box::new(RecordedCapture(belt)))
    }
}

struct BrokenMic;

impl Microphone for BrokenMic {
    fn open(&self, _: Sender<Vec<f32>>) -> Result<Box<dyn Capture>, Msg> {
        Err(Msg::new("mic_none"))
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
    assert_eq!(err.code, "voice_model_missing", "{err}");
    let err = b.voice_transcribe(wav(&tone(1.0, 16_000), 16_000), Some("wav"));
    assert_eq!(err.unwrap_err().code, "voice_model_missing");
    assert!(b.voice_choose("small-q5_1").unwrap_err().code == "voice_model_not_downloaded");
    assert!(b.voice_choose("gigante").unwrap_err().code == "voice_model_unknown");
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
    assert_eq!(err.code, "audio_no_speech", "{err}");
    let err = b
        .voice_transcribe(b"isto nao e audio".to_vec(), None)
        .unwrap_err();
    assert_eq!(err.code, "audio_read_failed", "{err}");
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
    assert!(b.voice_remove("small-q5_1").unwrap_err().code == "voice_stop_dictation_first");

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
    assert!(b.dictation_start().unwrap_err().code == "mic_unavailable");

    b.set_microphone(Arc::new(BrokenMic));
    let err = b.dictation_start().unwrap_err();
    assert_eq!(err.code, "mic_open_failed", "{err}");
    assert_eq!(
        err.cause.as_deref().map(|c| c.code),
        Some("mic_none"),
        "{err}"
    );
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

// ---------------------------------------------------------------------------
// The dictation shortcut (phase 20, deliverable 4): a press starts listening,
// the next hands the words to a new note or to the clipboard.
// ---------------------------------------------------------------------------

use quark_notes_desktop::notices::Notice;
use quark_notes_desktop::shortcut::{Delivered, Pressed};
use tauri_plugin_global_shortcut::Shortcut;

/// What the fakes of one shortcut test saw: notices shown, text copied,
/// events sent to the window and key combinations registered.
#[derive(Default)]
struct Seen {
    notices: Mutex<Vec<Notice>>,
    copied: Mutex<Vec<String>>,
    events: Mutex<Vec<VoiceEvent>>,
    registered: Mutex<Vec<Option<String>>>,
}

impl Seen {
    /// The titles of the notices shown so far.
    fn titles(&self) -> Vec<String> {
        self.notices
            .lock()
            .unwrap()
            .iter()
            .map(|n| n.title.clone())
            .collect()
    }
}

/// A backend with a vault open, the counting transcriber, a microphone that
/// plays `recording`, and fakes for the notices, the clipboard and the
/// system's shortcuts. `focused` says whether Quark Notes is in focus; the
/// clipboard refuses when `clipboard_works` is false.
fn shortcut_backend(
    dir: &std::path::Path,
    recording: Vec<f32>,
    focused: bool,
    clipboard_works: bool,
) -> (Arc<quark_notes_desktop::backend::Backend>, Arc<Seen>) {
    let b = common::backend(dir);
    let seen = Arc::new(Seen::default());
    b.use_transcriber(Arc::new(CountingTranscriber));
    b.set_microphone(Arc::new(RecordedMic(recording)));
    b.notices_zone(-180, "pt-BR");
    let sink = Arc::clone(&seen);
    b.set_notice_sink(
        move |n| {
            sink.notices.lock().unwrap().push(n.clone());
            Ok(())
        },
        move || focused,
        |_| {},
    );
    let sink = Arc::clone(&seen);
    b.set_clipboard(move |text| {
        if !clipboard_works {
            return Err("clipboard busy".into());
        }
        sink.copied.lock().unwrap().push(text.to_owned());
        Ok(())
    });
    let sink = Arc::clone(&seen);
    b.set_voice_notifier(move |e| sink.events.lock().unwrap().push(e));
    let sink = Arc::clone(&seen);
    b.set_shortcut_registrar(move |keys| {
        sink.registered
            .lock()
            .unwrap()
            .push(keys.map(Shortcut::into_string));
        Ok(())
    });
    (b, seen)
}

#[test]
fn away_from_the_app_a_shortcut_dictation_goes_to_the_clipboard() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, seen) = shortcut_backend(tmp.path(), tone(2.0, RATE), false, true);

    assert_eq!(b.shortcut_press(), Pressed::Started);
    assert!(b.voice_status().unwrap().shortcut.listening);
    // The window can neither start a second dictation nor stop this one.
    assert_eq!(b.dictation_start().unwrap_err().code, "dictation_in_use");
    assert_eq!(b.dictation_stop().unwrap(), "");
    assert!(b.voice_status().unwrap().shortcut.listening);

    assert_eq!(b.shortcut_press(), Pressed::Stopped(Delivered::Clipboard));
    assert!(!b.voice_status().unwrap().shortcut.listening);
    assert_eq!(
        seen.copied.lock().unwrap().clone(),
        vec!["palavra1 palavra2".to_owned()]
    );
    assert_eq!(
        seen.titles(),
        vec!["Ditando".to_owned(), "Texto ditado copiado".to_owned()]
    );
    assert!(
        seen.events.lock().unwrap().is_empty(),
        "the words never pass through the window"
    );
}

#[test]
fn in_the_app_a_shortcut_dictation_becomes_a_note_the_window_opens() {
    let tmp = tempfile::tempdir().unwrap();
    let mut recording = tone(3.0, RATE);
    recording.extend(silence(1.0, RATE));
    recording.extend(tone(2.0, RATE));
    let (b, seen) = shortcut_backend(tmp.path(), recording, true, true);

    assert_eq!(b.shortcut_press(), Pressed::Started);
    let Pressed::Stopped(Delivered::Note(id)) = b.shortcut_press() else {
        panic!("expected a note");
    };
    let note = b.read_note(&id).unwrap();
    assert!(note.body.starts_with("# Ditado 20"), "{}", note.body);
    assert!(
        note.body
            .contains("\n\npalavra1 palavra2 palavra3 palavra1 palavra2"),
        "every phrase, in order: {}",
        note.body
    );
    assert_eq!(
        seen.events.lock().unwrap().clone(),
        vec![VoiceEvent::Saved { note: id }],
        "the window hears of the note, not of the words"
    );
    assert!(seen.copied.lock().unwrap().is_empty());
    assert_eq!(seen.titles(), vec!["Ditando".to_owned()]);
}

#[test]
fn a_locked_vault_sends_the_words_to_the_clipboard_and_a_refused_clipboard_to_a_note() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, seen) = shortcut_backend(tmp.path(), tone(2.0, RATE), true, true);
    b.lock();
    b.shortcut_press();
    assert_eq!(b.shortcut_press(), Pressed::Stopped(Delivered::Clipboard));
    assert_eq!(seen.copied.lock().unwrap().len(), 1);

    let tmp = tempfile::tempdir().unwrap();
    let (b, seen) = shortcut_backend(tmp.path(), tone(2.0, RATE), false, false);
    b.shortcut_press();
    let Pressed::Stopped(Delivered::Note(id)) = b.shortcut_press() else {
        panic!("expected a note");
    };
    assert!(b.read_note(&id).unwrap().body.contains("palavra1 palavra2"));
    assert_eq!(
        seen.titles().last().map(String::as_str),
        Some("Ditado guardado numa nota")
    );

    // Neither place takes them: the notice says the dictation was lost.
    b.lock();
    b.shortcut_press();
    assert_eq!(b.shortcut_press(), Pressed::Stopped(Delivered::Lost));
    assert_eq!(
        seen.titles().last().map(String::as_str),
        Some("O ditado não foi guardado")
    );
}

#[test]
fn the_shortcut_leaves_a_note_dictation_alone_and_says_when_nothing_was_heard() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, seen) = shortcut_backend(tmp.path(), silence(2.0, RATE), false, true);

    b.dictation_start().unwrap();
    assert_eq!(b.shortcut_press(), Pressed::Busy);
    assert!(b.voice_status().unwrap().recording);
    assert!(!b.voice_status().unwrap().shortcut.listening);
    b.dictation_stop().unwrap();

    assert_eq!(b.shortcut_press(), Pressed::Started);
    assert_eq!(b.shortcut_press(), Pressed::Stopped(Delivered::Nothing));
    assert!(seen.copied.lock().unwrap().is_empty());
    assert_eq!(
        seen.titles(),
        vec![
            "O microfone está em uso".to_owned(),
            "Ditando".to_owned(),
            "Nada foi ouvido".to_owned()
        ]
    );

    // Without a model the press says what is missing and nothing listens.
    let tmp = tempfile::tempdir().unwrap();
    let b = common::backend(tmp.path());
    let err = match b.shortcut_press() {
        Pressed::Refused(e) => e,
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert_eq!(err.code, "voice_model_missing");
    assert!(!b.voice_status().unwrap().shortcut.listening);
}

#[test]
fn the_keys_are_checked_registered_and_kept_and_a_refusal_puts_back_the_old_ones() {
    let tmp = tempfile::tempdir().unwrap();
    let plain = common::backend(tmp.path());
    assert_eq!(
        plain.shortcut_set(true, "Ctrl+Alt+D").unwrap_err().code,
        "shortcut_unavailable",
        "a build without shortcuts says so"
    );

    let tmp = tempfile::tempdir().unwrap();
    let (b, seen) = shortcut_backend(tmp.path(), tone(2.0, RATE), false, true);
    let status = b.voice_status().unwrap().shortcut;
    assert!(!status.on, "off until the person turns it on");
    assert_eq!(status.keys, "CommandOrControl+Shift+Space");

    for (keys, code) in [
        ("", "shortcut_invalid"),
        ("Ctrl+Banana", "shortcut_invalid"),
        ("Ctrl+C+Shift", "shortcut_invalid"),
        ("Shift+A", "shortcut_needs_modifier"),
        ("A", "shortcut_needs_modifier"),
    ] {
        assert_eq!(b.shortcut_set(true, keys).unwrap_err().code, code, "{keys}");
    }
    assert!(
        seen.registered.lock().unwrap().is_empty(),
        "nothing asked of the system"
    );

    let on = b.shortcut_set(true, " Ctrl+Alt+D ").unwrap();
    assert!(on.on && on.error.is_none());
    assert_eq!(on.keys, "Ctrl+Alt+D");
    assert!(
        b.shortcut_set(true, "F9").is_ok(),
        "a function key may stand alone"
    );
    assert!(b.shortcut_set(true, "Ctrl+Alt+D").is_ok());

    // The system refuses new keys: the old ones are registered again.
    let sink = Arc::clone(&seen);
    b.set_shortcut_registrar(move |keys| {
        let keys = keys.map(Shortcut::into_string);
        if keys.as_deref().is_some_and(|k| k.contains("KeyQ")) {
            return Err("taken by another app".into());
        }
        sink.registered.lock().unwrap().push(keys);
        Ok(())
    });
    let err = b.shortcut_set(true, "Ctrl+Alt+Q").unwrap_err();
    assert_eq!(err.code, "shortcut_refused", "{err}");
    let status = b.voice_status().unwrap().shortcut;
    assert!(status.on);
    assert_eq!(status.keys, "Ctrl+Alt+D");
    let last = seen.registered.lock().unwrap().last().cloned().flatten();
    assert!(
        last.is_some_and(|k| k.contains("KeyD")),
        "the old keys are back"
    );

    // The choice outlives the app and is registered again at start.
    let again = common::new_backend(&tmp.path().join("vault"));
    again.set_models_dir(tmp.path().join("modelos"));
    again.start_voice();
    let registered: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = Arc::clone(&registered);
    again.set_shortcut_registrar(move |keys| {
        sink.lock().unwrap().extend(keys.map(Shortcut::into_string));
        Ok(())
    });
    again.start_shortcut();
    assert_eq!(registered.lock().unwrap().len(), 1);
    assert_eq!(again.voice_status().unwrap().shortcut.keys, "Ctrl+Alt+D");

    // Turning it off while it listens hands over what was heard.
    assert_eq!(b.shortcut_press(), Pressed::Started);
    let off = b.shortcut_set(false, "Ctrl+Alt+D").unwrap();
    assert!(!off.on && !off.listening);
    assert_eq!(seen.copied.lock().unwrap().len(), 1);
    assert_eq!(seen.registered.lock().unwrap().last(), Some(&None));
}

#[test]
fn a_held_key_is_one_press() {
    let tmp = tempfile::tempdir().unwrap();
    let (b, seen) = shortcut_backend(tmp.path(), tone(2.0, RATE), false, true);
    b.shortcut_pressed();
    b.shortcut_pressed();
    b.shortcut_pressed();
    let deadline = Instant::now() + Duration::from_secs(10);
    while seen.notices.lock().unwrap().is_empty() {
        assert!(Instant::now() < deadline, "the press never started");
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(b.voice_status().unwrap().shortcut.listening);
    assert_eq!(seen.titles(), vec!["Ditando".to_owned()]);
    assert_eq!(b.shortcut_press(), Pressed::Stopped(Delivered::Clipboard));
}
