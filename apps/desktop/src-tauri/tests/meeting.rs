//! Meeting recording through the window's commands (phase 20, deliverables
//! 5 and 6), with recorded "microphones" for the voice and the computer's
//! sound, so no sound card is needed, and a counting stand-in for Whisper.

use std::sync::Arc;

mod common;

use common::{BrokenMic, FailingMic, PW, RATE, RecordedMic, backend, tone};
use qn_core::Meeting;
use qn_voice::speakers::Voiceprinter;
use qn_voice::{CountingTranscriber, Options, Segment, Transcriber, VoiceError};
use quark_notes_desktop::backend::Backend;
use quark_notes_desktop::meeting::MeetingStart;
use quark_notes_desktop::msg::Msg;
use quark_notes_desktop::voice::{Block, Capture, Microphone};
use zeroize::Zeroizing;

/// A backend with an open vault, a 2-second microphone and a 1-second
/// computer sound, and the consent explanation already shown.
fn ready(dir: &std::path::Path) -> Arc<Backend> {
    let b = backend(dir);
    b.set_microphone(Arc::new(RecordedMic(tone(2.0, RATE))));
    b.set_system_sound(Arc::new(RecordedMic(tone(1.0, RATE))));
    b.meeting_explained().unwrap();
    b
}

/// The microphone and the computer's sound, confirmed, kept for `days`.
fn both(days: Option<u32>) -> MeetingStart {
    MeetingStart {
        system_sound: true,
        system_confirmed: true,
        keep_days: days,
        ..MeetingStart::default()
    }
}

/// The microphone only, its sound kept for `days` (none discards it).
fn mic_only(days: Option<u32>) -> MeetingStart {
    MeetingStart {
        keep_days: days,
        ..MeetingStart::default()
    }
}

#[test]
fn no_meeting_starts_before_the_consent_explanation_and_it_is_remembered() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.set_microphone(Arc::new(RecordedMic(tone(1.0, RATE))));
    assert!(!b.meeting_status().explained);
    let err = b.meeting_start(&mic_only(None)).unwrap_err();
    assert_eq!(err.code, "meeting_not_explained", "{err}");
    assert!(b.meetings().unwrap().is_empty(), "nothing written down");

    b.meeting_explained().unwrap();
    assert!(b.meeting_status().explained);
    // Read back by the next start of the app.
    let again = common::new_backend(&tmp.path().join("vault"));
    again.set_models_dir(tmp.path().join("modelos"));
    again.start_voice();
    assert!(again.meeting_status().explained);
}

#[test]
fn a_discarded_meeting_keeps_only_the_record_of_what_was_agreed() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    let now = b.meeting_start(&mic_only(None)).unwrap();
    assert_eq!((now.system_sound, now.keep_days), (false, None));
    let st = b.meeting_status();
    assert_eq!(
        st.recording.as_ref().map(|r| &r.id),
        Some(&now.id),
        "the notice shows it"
    );

    let m = b.meeting_stop().unwrap().expect("the meeting");
    assert!(!b.meeting_status().recording.is_some(), "the notice goes");
    assert!(m.microphone && !m.system_sound && !m.kept);
    assert_eq!(m.seconds, 0, "no sound was kept");
    assert!(m.ended_at.is_some());
    let consent: serde_json::Value = serde_json::from_str(&m.consent).unwrap();
    assert_eq!(consent["explained"], true);
    assert_eq!(consent["systemSound"], false);
    assert_eq!(consent["keepDays"], serde_json::Value::Null);
    let err = b
        .meeting_save_wav(tmp.path(), &m.id, "Reunião")
        .unwrap_err();
    assert_eq!(err.code, "meeting_no_sound", "{err}");
    assert_eq!(
        b.meeting_stop().unwrap(),
        None,
        "stopping when idle is harmless"
    );
}

#[test]
fn a_kept_meeting_saves_each_source_on_its_own_channel() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    // The computer's sound needs this meeting's confirmation.
    let err = b
        .meeting_start(&MeetingStart {
            system_confirmed: false,
            ..both(Some(7))
        })
        .unwrap_err();
    assert_eq!(err.code, "meeting_system_not_confirmed", "{err}");
    assert!(b.meetings().unwrap().is_empty());

    let now = b.meeting_start(&both(Some(7))).unwrap();
    assert_eq!((now.system_sound, now.keep_days), (true, Some(7)));
    let m = b.meeting_stop().unwrap().expect("the meeting");
    assert!(m.kept && m.microphone && m.system_sound);
    assert_eq!(m.seconds, 2, "the longer channel, at 16 kHz");
    let end = m.ended_at.expect("ended");
    assert_eq!(
        m.delete_after,
        Some(end + 7 * 86_400_000),
        "seven days after it ended"
    );
    let consent: serde_json::Value = serde_json::from_str(&m.consent).unwrap();
    assert_eq!(consent["systemConfirmed"], true);
    assert_eq!(consent["keepDays"], 7);

    let path = b
        .meeting_save_wav(tmp.path(), &m.id, "Reunião de pauta")
        .unwrap();
    assert_eq!(path.file_name().unwrap(), "Reunião de pauta.wav");
    let wav = std::fs::read(&path).unwrap();
    assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 2, "two channels");
    assert_eq!(
        wav.len(),
        44 + 32_000 * 4,
        "2 s of frames of two 16-bit samples"
    );
    // The computer's channel goes silent after its one second.
    let last = &wav[wav.len() - 4..];
    assert_eq!(&last[2..], &[0, 0]);
}

#[test]
fn long_meetings_are_kept_in_pieces() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    // 12 s: two full pieces of 5 s and the rest.
    b.set_microphone(Arc::new(RecordedMic(tone(12.0, RATE))));
    b.meeting_start(&mic_only(Some(1))).unwrap();
    let m = b.meeting_stop().unwrap().expect("the meeting");
    assert_eq!(m.seconds, 12);
    let wav = std::fs::read(b.meeting_save_wav(tmp.path(), &m.id, "longa").unwrap()).unwrap();
    assert_eq!(wav.len(), 44 + 12 * 16_000 * 2);
}

#[test]
fn a_meeting_and_dictation_never_share_the_microphone() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.use_transcriber(Arc::new(CountingTranscriber));
    b.meeting_start(&mic_only(None)).unwrap();
    assert_eq!(b.dictation_start().unwrap_err().code, "meeting_in_use");
    assert_eq!(
        b.meeting_start(&mic_only(None)).unwrap_err().code,
        "meeting_in_use"
    );
    b.meeting_stop().unwrap();

    b.dictation_start().unwrap();
    assert!(b.meeting_status().dictating);
    assert_eq!(
        b.meeting_start(&mic_only(None)).unwrap_err().code,
        "meeting_dictating"
    );
    b.dictation_stop().unwrap();
    assert_eq!(b.meetings().unwrap().len(), 1, "only the first meeting");
}

#[test]
fn locking_the_vault_ends_the_meeting_with_its_sound_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    let now = b.meeting_start(&mic_only(Some(3))).unwrap();
    b.lock();
    assert!(b.meeting_status().recording.is_none());
    b.unlock(PW).unwrap();
    let m = b.meetings().unwrap().pop().expect("the meeting");
    assert_eq!(m.id, now.id);
    assert!(m.ended_at.is_some(), "ended before the vault closed");
    assert_eq!(m.seconds, 2, "its last piece was written");
}

#[test]
fn a_source_that_will_not_open_leaves_nothing_behind() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.set_system_sound(Arc::new(BrokenMic));
    let err = b.meeting_start(&both(Some(1))).unwrap_err();
    assert_eq!(err.code, "system_sound_open_failed", "{err}");
    assert!(b.meeting_status().recording.is_none());
    assert!(
        b.meetings().unwrap().is_empty(),
        "the half-started meeting is erased"
    );
    // The microphone was let go: a meeting without the computer's sound starts.
    b.meeting_start(&mic_only(None)).unwrap();
    b.meeting_stop().unwrap();

    b.set_microphone(Arc::new(BrokenMic));
    assert_eq!(
        b.meeting_start(&mic_only(None)).unwrap_err().code,
        "mic_open_failed"
    );
}

#[test]
fn deleting_the_meeting_being_recorded_stops_it_and_erases_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    let now = b.meeting_start(&both(Some(1))).unwrap();
    b.meeting_delete(&now.id).unwrap();
    assert!(b.meeting_status().recording.is_none());
    assert!(b.meetings().unwrap().is_empty());
    let err = b.meeting_save_wav(tmp.path(), &now.id, "x").unwrap_err();
    assert!(!err.code.is_empty());
}

#[test]
fn no_meeting_starts_with_the_vault_locked() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.lock();
    assert_eq!(
        b.meeting_start(&mic_only(None)).unwrap_err().code,
        "vault_locked"
    );
    assert!(b.meeting_status().recording.is_none());
}

#[test]
fn a_device_that_fails_mid_meeting_shows_on_the_notice_and_at_the_stop() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.set_system_sound(Arc::new(FailingMic(tone(1.0, RATE))));
    b.meeting_start(&both(Some(1))).unwrap();
    // Seen while the meeting still records, not only at the end.
    let trouble = b
        .meeting_status()
        .recording
        .expect("recording")
        .trouble
        .expect("the device's error");
    assert_eq!(trouble.code, "system_sound_stream_failed");
    let err = b.meeting_stop().unwrap_err();
    assert_eq!(err.code, "meeting_sound_not_all_kept", "{err}");
    // What came before the error is kept, and the meeting is closed.
    let m = b.meetings().unwrap().pop().expect("the meeting");
    assert!(m.ended_at.is_some() && m.kept);
}

#[test]
fn the_cleanup_round_erases_sound_on_its_day_without_anyone_looking() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.meeting_start(&mic_only(Some(1))).unwrap();
    let m = b.meeting_stop().unwrap().expect("the meeting");
    let day = m.delete_after.expect("a deadline");
    // A minute before its day: kept.
    b.meetings_tidy_round(day - 60_000).unwrap();
    assert!(b.meetings().unwrap()[0].kept);
    // On its day the round erases it, though nobody opened the list.
    b.meetings_tidy_round(day).unwrap();
    let after = b.meetings().unwrap().pop().expect("the record stays");
    assert!(!after.kept);
    assert_eq!(
        b.meeting_save_wav(tmp.path(), &m.id, "x").unwrap_err().code,
        "meeting_no_sound",
        "erased sound is never saved"
    );
    // With the vault closed there is nothing to clean.
    b.lock();
    assert_eq!(b.meetings_tidy_round(day).unwrap_err().code, "vault_locked");
}

/// A "model" that never hears anything: every piece fails.
struct DeafTranscriber;

impl Transcriber for DeafTranscriber {
    fn model_id(&self) -> &str {
        "teste-surdo"
    }

    fn transcribe(&self, _: &[f32], _: &Options) -> qn_voice::Result<Vec<Segment>> {
        Err(VoiceError::Model("sem som".into()))
    }
}

#[test]
fn a_transcript_needs_a_model_and_is_refused_before_anything_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    assert!(!b.meeting_status().transcriber);
    let err = b
        .meeting_start(&MeetingStart {
            transcribe: true,
            ..mic_only(None)
        })
        .unwrap_err();
    assert_eq!(err.code, "voice_model_missing", "{err}");
    assert!(b.meetings().unwrap().is_empty(), "nothing written down");
    assert!(b.meeting_status().recording.is_none());
}

#[test]
fn each_channel_is_written_down_in_order_and_stays_when_the_sound_is_discarded() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.use_transcriber(Arc::new(CountingTranscriber));
    assert!(b.meeting_status().transcriber);
    let started = std::time::Instant::now();
    let now = b
        .meeting_start(&MeetingStart {
            transcribe: true,
            ..both(None)
        })
        .unwrap();
    assert!(now.transcribing);
    let opened = std::time::Instant::now() - started;
    let m = b.meeting_stop().unwrap().expect("the meeting");
    assert!(!m.kept, "the sound was discarded");
    assert!(!m.transcript_incomplete);
    assert_eq!(m.lines, 3, "two seconds of voice, one of the others");
    let consent: serde_json::Value = serde_json::from_str(&m.consent).unwrap();
    assert_eq!(consent["transcribe"], true);

    let t = b.meeting_transcript(&m.id).unwrap();
    let said: Vec<_> = t
        .lines
        .iter()
        .map(|l| (l.source, l.end_ms - l.start_ms, l.text.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            (0, 1000, "palavra1"),
            (1, 1000, "palavra1"),
            (0, 1000, "palavra2")
        ],
        "by time on one clock"
    );
    // The microphone opened first and sets the clock; the computer's sound
    // starts where that clock stood when it opened, within the start call.
    let starts: Vec<_> = t.lines.iter().map(|l| l.start_ms).collect();
    assert_eq!((starts[0], starts[2]), (0, 1000));
    let late = u64::try_from(opened.as_millis()).unwrap();
    assert!(
        starts[1] <= late,
        "{} ms after a start of {late} ms",
        starts[1]
    );
    assert!(t.speakers.is_empty(), "no name is guessed");
}

/// A stand-in voice separator: a loud stretch is one voice, a soft one
/// another, and under a tenth of a second is too short to tell.
struct ByLoudness;

impl Voiceprinter for ByLoudness {
    fn voiceprint(&mut self, pcm: &[f32]) -> qn_voice::Result<Option<Zeroizing<Vec<f32>>>> {
        if pcm.len() < 1_600 {
            return Ok(None);
        }
        let loud = qn_voice::audio::rms(pcm) > 0.15;
        Ok(Some(Zeroizing::new(if loud {
            vec![1.0, 0.0]
        } else {
            vec![0.0, 1.0]
        })))
    }
}

/// Records a transcribed meeting started as `how` and stops it: the
/// meeting, and whether its consent says the voices were told apart.
fn transcribed(b: &Arc<Backend>, how: MeetingStart) -> (Meeting, bool) {
    b.meeting_start(&MeetingStart {
        transcribe: true,
        ..how
    })
    .unwrap();
    let m = b.meeting_stop().unwrap().expect("the meeting");
    let consent: serde_json::Value = serde_json::from_str(&m.consent).unwrap();
    let voices = consent["voices"] == true;
    (m, voices)
}

#[test]
fn the_voices_of_the_computers_sound_are_told_apart_and_the_microphone_is_one() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    // One second of a loud voice, then one of a soft one.
    let mut other = tone(1.0, RATE);
    other.extend(tone(1.0, RATE).iter().map(|x| x * 0.3));
    b.set_system_sound(Arc::new(RecordedMic(other)));
    b.use_transcriber(Arc::new(CountingTranscriber));
    assert!(!b.meeting_status().voices, "no separator yet");
    b.use_voiceprinter(|| Ok(Box::new(ByLoudness) as Box<dyn Voiceprinter>));
    assert!(b.meeting_status().voices);
    let (m, voices) = transcribed(&b, both(None));
    assert!(voices, "the consent says the voices were told apart");
    let t = b.meeting_transcript(&m.id).unwrap();
    let mut heard: Vec<_> = t
        .lines
        .iter()
        .map(|l| (l.source, l.speaker, l.text.as_str()))
        .collect();
    heard.sort_unstable();
    assert_eq!(
        heard,
        [
            (0, 0, "palavra1"),
            (0, 0, "palavra2"),
            (1, 1, "palavra1"),
            (1, 2, "palavra2")
        ]
    );
    assert!(t.speakers.is_empty(), "no name is guessed");
}

#[test]
fn a_separator_that_fails_to_load_is_shown_and_the_computers_sound_speaks_as_one() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.use_transcriber(Arc::new(CountingTranscriber));
    b.use_voiceprinter(|| Err(Msg::new("voices_load_failed").with("detail", "arquivo ruim")));
    b.meeting_start(&MeetingStart {
        transcribe: true,
        ..both(None)
    })
    .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let seen = loop {
        let now = b.meeting_status().recording.expect("recording");
        if let Some(m) = now.voices_trouble {
            assert!(now.trouble.is_none() && now.transcript_trouble.is_none());
            break m;
        }
        assert!(std::time::Instant::now() < deadline, "never shown");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!(seen.code, "meeting_voices_failed");
    assert_eq!(seen.cause.as_ref().unwrap().code, "voices_load_failed");
    // Nothing was lost, so the meeting ends without an error.
    let m = b.meeting_stop().unwrap().expect("the meeting");
    let t = b.meeting_transcript(&m.id).unwrap();
    assert!(!t.lines.is_empty());
    assert!(t.lines.iter().all(|l| l.speaker == 0));
}

#[test]
fn voices_are_not_told_apart_without_the_computers_sound() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.use_transcriber(Arc::new(CountingTranscriber));
    b.use_voiceprinter(|| panic!("never loaded for the microphone alone"));
    let (_, voices) = transcribed(&b, mic_only(None));
    assert!(!voices);
}

/// Meeting `id`'s named voices as (source, speaker, name).
fn names(b: &Backend, id: &str) -> Vec<(u8, u8, String)> {
    b.meeting_transcript(id)
        .unwrap()
        .speakers
        .iter()
        .map(|s| (s.source, s.speaker, s.name.clone()))
        .collect()
}

#[test]
fn the_speakers_names_are_the_persons_to_give_and_to_take_away() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.use_transcriber(Arc::new(CountingTranscriber));
    b.meeting_start(&MeetingStart {
        transcribe: true,
        ..mic_only(None)
    })
    .unwrap();
    let m = b.meeting_stop().unwrap().expect("the meeting");
    b.meeting_speaker_name(&m.id, 0, 0, "  Ana  ").unwrap();
    b.meeting_speaker_name(&m.id, 1, 0, "Equipe do hospital")
        .unwrap();
    b.meeting_speaker_name(&m.id, 1, 2, "Dr. Rui").unwrap();
    assert_eq!(
        names(&b, &m.id),
        [
            (0, 0, "Ana".to_owned()),
            (1, 0, "Equipe do hospital".to_owned()),
            (1, 2, "Dr. Rui".to_owned())
        ]
    );
    b.meeting_speaker_name(&m.id, 1, 0, " ").unwrap();
    assert_eq!(
        names(&b, &m.id),
        [(0, 0, "Ana".to_owned()), (1, 2, "Dr. Rui".to_owned())],
        "a blank name takes it away, and only that voice's"
    );
    let err = b.meeting_speaker_name(&m.id, 2, 0, "Outro").unwrap_err();
    assert_eq!(err.code, "invalid_input", "{err}");
    let err = b.meeting_speaker_name(&m.id, 0, 1, "Outro").unwrap_err();
    assert_eq!(
        err.code, "invalid_input",
        "the microphone is one voice: {err}"
    );
    b.meeting_delete(&m.id).unwrap();
    assert!(b.meeting_speaker_name(&m.id, 0, 0, "Ana").is_err());
    assert!(
        b.meeting_transcript(&m.id).is_err(),
        "gone with the meeting"
    );
}

/// The deadline chosen for a transcript counts from the end of the
/// meeting and is written in the consent record; without a transcript
/// there is nothing to give a deadline to.
#[test]
fn a_transcript_deadline_is_kept_only_with_a_transcript() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.use_transcriber(Arc::new(CountingTranscriber));
    assert_eq!(b.meeting_status().max_transcript_days, 365);
    b.meeting_start(&MeetingStart {
        transcribe: true,
        transcript_days: Some(3),
        ..mic_only(None)
    })
    .unwrap();
    let m = b.meeting_stop().unwrap().expect("the meeting");
    let end = m.ended_at.expect("stopped");
    assert_eq!(m.transcript_delete_after, Some(end + 3 * 86_400_000));
    assert!(m.transcript_kept);
    assert!(m.consent.contains(r#""transcriptDays":3"#), "{}", m.consent);

    b.meeting_start(&MeetingStart {
        transcript_days: Some(3),
        ..mic_only(None)
    })
    .unwrap();
    let m = b.meeting_stop().unwrap().expect("the meeting");
    assert_eq!(
        m.transcript_delete_after, None,
        "no transcript, no deadline"
    );
    assert!(
        m.consent.contains(r#""transcriptDays":null"#),
        "{}",
        m.consent
    );
}

#[test]
fn a_model_that_fails_leaves_the_sound_kept_and_says_lines_are_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.use_transcriber(Arc::new(DeafTranscriber));
    b.meeting_start(&MeetingStart {
        transcribe: true,
        ..mic_only(Some(1))
    })
    .unwrap();
    let err = b.meeting_stop().unwrap_err();
    assert_eq!(err.code, "meeting_transcript_incomplete", "{err}");
    let m = b.meetings().unwrap().pop().expect("the meeting");
    assert!(m.ended_at.is_some() && m.kept, "the sound is still kept");
    assert_eq!(m.lines, 0);
    assert!(m.transcript_incomplete, "the list says lines are missing");
}

/// A "model" that hears nothing until it is let go, as a slow computer
/// would: each piece waits for the gate to open.
struct SlowTranscriber(Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>);

impl Transcriber for SlowTranscriber {
    fn model_id(&self) -> &str {
        "teste-lento"
    }

    fn transcribe(&self, pcm: &[f32], o: &Options) -> qn_voice::Result<Vec<Segment>> {
        let (open, turn) = &*self.0;
        let mut open = open.lock().unwrap();
        while !*open {
            open = turn.wait(open).unwrap();
        }
        CountingTranscriber.transcribe(pcm, o)
    }
}

#[test]
fn a_model_slower_than_the_meeting_leaves_pieces_out_instead_of_holding_them_all() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    // Three minutes without a pause: nine pieces of 20 s, more than the
    // queue holds while the first waits for the model.
    b.set_microphone(Arc::new(RecordedMic(tone(180.0, RATE))));
    let gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
    b.use_transcriber(Arc::new(SlowTranscriber(Arc::clone(&gate))));
    b.meeting_start(&MeetingStart {
        transcribe: true,
        ..mic_only(None)
    })
    .unwrap();
    // The recording goes on without waiting for the model, and says at
    // once that lines are missing.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let behind = loop {
        let now = b.meeting_status().recording.expect("recording");
        if let Some(m) = now.transcript_trouble {
            break m;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the queue never filled"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!(behind.code, "meeting_transcript_behind");
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    let err = b.meeting_stop().unwrap_err();
    assert_eq!(err.code, "meeting_transcript_incomplete", "{err}");
    let m = b.meetings().unwrap().pop().expect("the meeting");
    assert!(m.ended_at.is_some() && m.transcript_incomplete);
    // What the queue held was still written, and what it left out was not.
    assert!(m.lines > 0 && m.lines < 180, "{} lines", m.lines);
}

/// A "model" that works on its piece until it is told to stop, as a slow
/// computer would, for at most two minutes. It notes when it starts and
/// whether the stop reached it.
#[derive(Default)]
struct StoppableTranscriber {
    working: std::sync::atomic::AtomicBool,
    stopped: std::sync::atomic::AtomicBool,
}

impl Transcriber for StoppableTranscriber {
    fn model_id(&self) -> &str {
        "teste-paravel"
    }

    fn transcribe(&self, _: &[f32], o: &Options) -> qn_voice::Result<Vec<Segment>> {
        use std::sync::atomic::Ordering::SeqCst;
        self.working.store(true, SeqCst);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
        while std::time::Instant::now() < until {
            if o.stop.as_ref().is_some_and(qn_voice::Stop::is_set) {
                self.stopped.store(true, SeqCst);
                return Err(VoiceError::Model("parado".into()));
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        Ok(Vec::new())
    }
}

/// Starts a meeting on the microphone set in `b` (sound kept `days`, if
/// any) written down by a model that works until it is told to stop, and
/// waits until the model is on its first piece. Returns the model and the
/// meeting's id.
fn transcribing_slowly(b: &Arc<Backend>, days: Option<u32>) -> (Arc<StoppableTranscriber>, String) {
    let model = Arc::new(StoppableTranscriber::default());
    b.use_transcriber(Arc::clone(&model) as Arc<dyn Transcriber>);
    let now = b
        .meeting_start(&MeetingStart {
            transcribe: true,
            ..mic_only(days)
        })
        .unwrap();
    wait_for(&model.working, "the model never started");
    (model, now.id)
}

/// After the vault was locked on `model`: checks the model was told to
/// stop, opens the vault again and returns meeting `id`, which must be
/// ended and marked incomplete.
fn cut_and_marked(b: &Arc<Backend>, model: &StoppableTranscriber, id: &str) -> Meeting {
    assert!(
        model.stopped.load(std::sync::atomic::Ordering::SeqCst),
        "the model was told to stop"
    );
    b.unlock(PW).unwrap();
    let m = b.meetings().unwrap().pop().expect("the meeting");
    assert_eq!(m.id, id);
    assert!(m.ended_at.is_some() && m.transcript_incomplete);
    m
}

#[test]
fn locking_the_vault_stops_a_slow_model_and_marks_the_transcript_incomplete() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    // Thirty seconds without a pause: a 20-second piece reaches the model
    // while the meeting is still recording.
    b.set_microphone(Arc::new(RecordedMic(tone(30.0, RATE))));
    let (model, now) = transcribing_slowly(&b, Some(1));
    b.lock();
    let m = cut_and_marked(&b, &model, &now);
    assert_eq!(m.seconds, 30, "the sound was all kept");
    assert_eq!(m.lines, 0);
}

/// Waits up to a minute for `flag` to turn on; fails with `never` if it
/// does not.
fn wait_for(flag: &std::sync::atomic::AtomicBool, never: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !flag.load(std::sync::atomic::Ordering::SeqCst) {
        assert!(std::time::Instant::now() < deadline, "{never}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// A microphone that plays `sound` and turns `closed` on when it is
/// closed: the sign that a stop has begun and holds the dictation lock.
struct ClosingMic {
    sound: Vec<f32>,
    closed: Arc<std::sync::atomic::AtomicBool>,
}

/// What [`ClosingMic`] hands back: keeps the belt open until closed.
struct ClosingCapture {
    _belt: std::sync::mpsc::Sender<Block>,
    closed: Arc<std::sync::atomic::AtomicBool>,
}

impl Capture for ClosingCapture {
    fn rate(&self) -> u32 {
        RATE
    }
}

impl Drop for ClosingCapture {
    fn drop(&mut self) {
        self.closed.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Microphone for ClosingMic {
    fn open(&self, belt: std::sync::mpsc::Sender<Block>) -> Result<Box<dyn Capture>, Msg> {
        belt.send(Block::now(self.sound.clone()))
            .map_err(Msg::internal)?;
        Ok(Box::new(ClosingCapture {
            _belt: belt,
            closed: Arc::clone(&self.closed),
        }))
    }
}

/// The thread where a meeting's "Stop" runs, and what that stop returns.
type Stopping = std::thread::JoinHandle<Result<Option<Meeting>, Msg>>;

/// Starts a meeting written down by a model that works until it is told
/// to stop, then stops it on another thread and waits until that stop
/// holds the dictation lock and waits for the model, which would take two
/// minutes. Returns the model, the meeting's id and the stop's thread.
fn stopping_slowly(b: &Arc<Backend>) -> (Arc<StoppableTranscriber>, String, Stopping) {
    let closed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    b.set_microphone(Arc::new(ClosingMic {
        sound: tone(30.0, RATE),
        closed: Arc::clone(&closed),
    }));
    let (model, now) = transcribing_slowly(b, None);
    let stopping = {
        let b = Arc::clone(b);
        std::thread::spawn(move || b.meeting_stop())
    };
    wait_for(&closed, "the stop never began");
    (model, now, stopping)
}

/// Runs `cut` against a stop waiting for the model and checks it did not
/// wait for the model: the stop ends at once and says lines are missing.
fn cuts_at_once(stopping: Stopping, cut: impl FnOnce()) {
    let asked = std::time::Instant::now();
    cut();
    assert!(
        asked.elapsed() < std::time::Duration::from_secs(60),
        "the cut waited for the model"
    );
    let err = stopping
        .join()
        .unwrap()
        .expect_err("the stop says lines are missing");
    assert_eq!(err.code, "meeting_transcript_incomplete", "{err}");
}

#[test]
fn locking_the_vault_cuts_a_stop_still_waiting_for_a_slow_model() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    let (model, now, stopping) = stopping_slowly(&b);
    cuts_at_once(stopping, || b.lock());
    cut_and_marked(&b, &model, &now);
}

#[test]
fn deleting_the_meeting_being_stopped_cuts_the_wait_for_a_slow_model() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    let (model, now, stopping) = stopping_slowly(&b);
    cuts_at_once(stopping, || b.meeting_delete(&now).unwrap());
    assert!(
        model.stopped.load(std::sync::atomic::Ordering::SeqCst),
        "the model was told to stop"
    );
    assert!(b.meetings().unwrap().is_empty(), "the meeting was erased");
}

/// A "model" that takes half a second over each piece.
struct UnhurriedTranscriber;

impl Transcriber for UnhurriedTranscriber {
    fn model_id(&self) -> &str {
        "teste-sem-pressa"
    }

    fn transcribe(&self, pcm: &[f32], o: &Options) -> qn_voice::Result<Vec<Segment>> {
        std::thread::sleep(std::time::Duration::from_millis(500));
        CountingTranscriber.transcribe(pcm, o)
    }
}

#[test]
fn a_meeting_ends_when_its_sound_stops_not_when_its_last_line_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.use_transcriber(Arc::new(UnhurriedTranscriber));
    b.meeting_start(&MeetingStart {
        transcribe: true,
        ..mic_only(None)
    })
    .unwrap();
    let m = b.meeting_stop().unwrap().expect("the meeting");
    let returned = qn_core::now_ms();
    assert_eq!(m.lines, 2, "the stop still waited for the last lines");
    let ended = m.ended_at.expect("the end");
    // The last piece reached the model only once the devices had closed.
    assert!(
        returned - ended >= 500,
        "ended {} ms before",
        returned - ended
    );
}

/// Plays the cloud model and counts how often it is built: the minutes of
/// a meeting must never ask for it, even with the cloud switched on.
fn cloud_never_asked(b: &Backend) -> Arc<std::sync::atomic::AtomicUsize> {
    let built = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = Arc::clone(&built);
    b.use_cloud_maker(move |_| {
        count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Arc::new(qn_ask::ScriptedLlm::new("SUMMARY [00:00] da nuvem"))
    });
    b.cloud_set_key(Zeroizing::new(
        "sk-ant-api03-chave-de-teste-ABCDEFGHIJKLMNOPQRSTUVWXYZ".to_owned(),
    ))
    .unwrap();
    b.cloud_use(true).unwrap();
    built
}

/// A meeting begun at noon on December 15, 2026, as the window says it.
const AT_NOON: (&str, u64) = ("2026-12-15", 12 * 3_600_000);

#[test]
fn the_minutes_are_written_by_the_model_on_this_computer_into_a_new_note() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.use_transcriber(Arc::new(CountingTranscriber));
    let (m, _) = transcribed(&b, mic_only(None));
    let t = b.meeting_transcript(&m.id).unwrap();
    // Where each line starts depends on how soon the recorded microphone
    // opened, so the times come from the transcript; they are written
    // with this test's own "mm:ss" (whole seconds), not the app's.
    let mmss = |ms: u64| format!("{:02}:{:02}", ms / 60_000, ms / 1000 % 60);
    let [first, second] = [0, 1].map(|i| mmss(t.lines[i].start_ms));
    assert_ne!(first, second, "the fixture's two lines are a second apart");
    let cloud = cloud_never_asked(&b);
    let llm = qn_ask::ScriptedLlm::new(&format!(
        "SUMMARY [{first}] Pauta da reunião\nTASK [{second}] Ana envia o relatório\nTASK [59:59] Inventado"
    ));
    let seen = Arc::clone(&llm.seen);
    b.use_llm(Arc::new(llm));

    let made = b
        .meeting_summarize(&m.id, "Reunião de teste", "pt-BR", AT_NOON, None)
        .unwrap();
    assert_eq!(
        made.folder_id, None,
        "the note goes to the top of the vault"
    );
    assert_eq!(made.title, "Reunião de teste");
    let body = b.read_note(&made.id).unwrap().body;
    assert!(
        body.contains(&format!("## Resumo\n\n- Pauta da reunião «· {first}»\n")),
        "{body}"
    );
    assert!(
        body.contains(&format!(
            "## Tarefas\n\n- [ ] Ana envia o relatório «· {second} · 2026-12-15»\n"
        )),
        "{body}"
    );
    assert!(
        !body.contains("Inventado"),
        "a made-up time is dropped: {body}"
    );
    assert!(body.contains("Escrito pelo modelo local"), "{body}");
    // The transcript lost no lines, so the note claims no gaps.
    assert!(!body.contains("sem transcrição"), "{body}");
    // The model read each line with its time and the voice's name.
    let (_, user) = seen.lock().unwrap().clone().unwrap();
    assert!(
        user.contains(&format!("[{first}] Você: palavra1")),
        "{user}"
    );
    assert_eq!(
        cloud.load(std::sync::atomic::Ordering::Relaxed),
        0,
        "the transcript never goes to the cloud"
    );

    // A name the person gave the microphone is the one the model reads.
    b.meeting_speaker_name(&m.id, 0, 0, "Ana").unwrap();
    b.meeting_summarize(&m.id, "De novo", "en", AT_NOON, None)
        .unwrap();
    let (_, user) = seen.lock().unwrap().clone().unwrap();
    assert!(user.contains("Ana: palavra1"), "{user}");
}

#[test]
fn no_minutes_while_recording_without_a_transcript_or_with_nothing_found() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.use_llm(Arc::new(qn_ask::ScriptedLlm::new("NONE")));
    let code = |id: &str| {
        b.meeting_summarize(id, "Reunião", "pt-BR", AT_NOON, None)
            .unwrap_err()
            .code
    };

    // Recorded without a transcript: nothing to read.
    b.meeting_start(&mic_only(None)).unwrap();
    let plain = b.meeting_stop().unwrap().expect("the meeting");
    assert_eq!(code(&plain.id), "minutes_no_lines");

    // Still recording: no end to sum up yet.
    b.use_transcriber(Arc::new(CountingTranscriber));
    let now = b
        .meeting_start(&MeetingStart {
            transcribe: true,
            ..mic_only(None)
        })
        .unwrap();
    assert_eq!(code(&now.id), "minutes_still_recording");
    let m = b.meeting_stop().unwrap().expect("the meeting");

    // The model found nothing tied to a line: no note is made.
    let before = b.notes(None).unwrap().len();
    assert_eq!(code(&m.id), "minutes_nothing");
    assert_eq!(b.notes(None).unwrap().len(), before);

    // What the window hands in is checked before the model is asked.
    let bad = b
        .meeting_summarize(&m.id, "Reunião", "xx", AT_NOON, None)
        .unwrap_err();
    assert_eq!(bad.code, "invalid_input");
    let bad = b
        .meeting_summarize(&m.id, "  ", "en", AT_NOON, None)
        .unwrap_err();
    assert_eq!(bad.code, "invalid_input");
    // The day the meeting began has to be a real day, and the time into
    // it no longer than a day.
    for began in [
        ("15/12/2026", 0),
        ("2026-02-30", 0),
        ("2026-12-15", 25 * 3_600_000),
    ] {
        let bad = b
            .meeting_summarize(&m.id, "Reunião", "en", began, None)
            .unwrap_err();
        assert_eq!(bad.code, "invalid_input", "{began:?}");
    }
}
