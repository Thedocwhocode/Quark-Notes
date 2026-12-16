//! Meeting recording through the window's commands (phase 20, deliverable
//! 5), with recorded "microphones" for the voice and the computer's sound,
//! so no sound card is needed.

use std::sync::Arc;

mod common;

use common::{BrokenMic, FailingMic, PW, RATE, RecordedMic, backend, tone};
use qn_voice::CountingTranscriber;
use quark_notes_desktop::backend::Backend;
use quark_notes_desktop::meeting::MeetingStart;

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

#[test]
fn sound_whose_day_passed_while_locked_is_erased_on_unlock() {
    let tmp = tempfile::tempdir().unwrap();
    let b = ready(tmp.path());
    b.lock();
    // A meeting kept for one day, three days ago, written while the app
    // was closed: its day passed with nobody to clean.
    let three_days_ago = qn_core::now_ms() - 3 * 86_400_000;
    let id = {
        let mut ws = qn_core::Workspace::unlock(b.dir(), PW).unwrap();
        let id = ws
            .meeting_begin(three_days_ago, false, "{}", Some(1))
            .unwrap();
        assert!(ws.meeting_sound_put(&id, 0, 0, &tone(0.1, 16_000)).unwrap());
        assert!(ws.meeting_end(&id, three_days_ago + 1_000).unwrap());
        assert!(ws.meeting(&id).unwrap().expect("the meeting").kept);
        id
    };
    // Opening the vault erases it at once, before any list or round (the
    // clean-up thread's first round only comes a minute later).
    b.unlock(PW).unwrap();
    b.lock();
    let ws = qn_core::Workspace::unlock(b.dir(), PW).unwrap();
    let m = ws.meeting(&id).unwrap().expect("the record stays");
    assert!(!m.kept, "the sound is erased on unlock");
}
