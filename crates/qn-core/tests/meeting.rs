//! Meetings recorded on this device (phase 20, deliverable 5): what is
//! written down, what is kept, and the WAV file made from it.

mod common;

use common::fresh;
use qn_core::{
    MAX_KEEP_DAYS, MAX_LINE_BYTES, MAX_SPEAKER_CHARS, MAX_TRANSCRIPT_DAYS, MAX_VOICES,
    MEETING_RATE, MICROPHONE, MeetingLine, SYSTEM_SOUND, fit_line,
};

const CONSENT: &str = r#"{"explained":true,"systemConfirmed":true}"#;
const DAY: i64 = 86_400_000;

#[test]
fn a_discarded_meeting_writes_down_only_that_it_happened() {
    let (_d, mut ws) = fresh();
    let id = ws.meeting_begin(1_000, false, CONSENT, None, None).unwrap();
    assert!(
        !ws.meeting_sound_put(&id, MICROPHONE, 0, &[0.5; 160])
            .unwrap(),
        "no sound kept"
    );
    assert!(ws.meeting_end(&id, 61_000).unwrap());
    let m = ws.meeting(&id).unwrap().expect("the record");
    assert!(m.microphone && !m.system_sound && !m.kept);
    assert_eq!(
        (m.started_at, m.ended_at, m.seconds),
        (1_000, Some(61_000), 0)
    );
    assert_eq!(m.consent, CONSENT, "what was agreed is kept");
    assert!(
        ws.meeting_wav_into(&id, &mut Vec::new()).is_err(),
        "nothing to export"
    );
}

#[test]
fn kept_sound_erases_itself_the_chosen_days_after_the_meeting_ends() {
    let (_d, mut ws) = fresh();
    let id = ws
        .meeting_begin(1_000, true, CONSENT, Some(7), None)
        .unwrap();
    assert_eq!(
        ws.meeting(&id).unwrap().unwrap().delete_after,
        Some(1_000 + 7 * DAY),
        "from the start while recording"
    );
    assert!(
        ws.meeting_sound_put(&id, MICROPHONE, 0, &vec![0.1; MEETING_RATE as usize])
            .unwrap()
    );
    assert!(ws.meeting_end(&id, 1_000 + 3_600_000).unwrap());
    let m = ws.meeting(&id).unwrap().unwrap();
    assert_eq!(
        m.delete_after,
        Some(1_000 + 3_600_000 + 7 * DAY),
        "from the end once stopped"
    );
    assert_eq!(m.seconds, 1);

    assert_eq!(
        ws.meetings_tidy(1_000 + 3_600_000 + 7 * DAY - 1, None)
            .unwrap(),
        0,
        "not yet"
    );
    assert_eq!(
        ws.meetings_tidy(1_000 + 3_600_000 + 7 * DAY, None).unwrap(),
        1
    );
    let m = ws.meeting(&id).unwrap().expect("the record stays");
    assert!(!m.kept);
    assert_eq!(m.seconds, 0, "the sound is gone");
}

/// A transcript given a deadline erases itself, names and all, that many
/// days after the meeting ends; the sound keeps its own deadline and the
/// record of the meeting stays.
#[test]
fn a_transcript_erases_itself_the_chosen_days_after_the_meeting_ends() {
    let (_d, mut ws) = fresh();
    let id = ws
        .meeting_begin(1_000, true, CONSENT, Some(30), Some(7))
        .unwrap();
    assert_eq!(
        ws.meeting(&id).unwrap().unwrap().transcript_delete_after,
        Some(1_000 + 7 * DAY),
        "from the start while recording"
    );
    let line = |text: &str| MeetingLine {
        source: MICROPHONE,
        speaker: 0,
        start_ms: 0,
        end_ms: 500,
        text: text.into(),
    };
    assert!(ws.meeting_lines_put(&id, &[line("bom dia")]).unwrap());
    assert!(ws.meeting_speaker_name(&id, MICROPHONE, 0, "Eu").unwrap());
    let end = 1_000 + 3_600_000;
    assert!(ws.meeting_end(&id, end).unwrap());
    let m = ws.meeting(&id).unwrap().unwrap();
    assert_eq!(
        m.transcript_delete_after,
        Some(end + 7 * DAY),
        "from the end"
    );
    assert!(m.transcript_kept);
    // A second stop changes nothing: the days are counted from the end
    // once, not once per stop.
    assert!(ws.meeting_end(&id, end).unwrap());
    let again = ws.meeting(&id).unwrap().unwrap();
    assert_eq!(again.transcript_delete_after, Some(end + 7 * DAY));
    assert_eq!(again.delete_after, m.delete_after);
    assert_eq!(again.ended_at, Some(end));

    assert_eq!(ws.meetings_tidy(end + 7 * DAY - 1, None).unwrap(), 0);
    assert_eq!(ws.meetings_tidy(end + 7 * DAY, None).unwrap(), 1);
    let m = ws.meeting(&id).unwrap().expect("the record stays");
    assert!(!m.transcript_kept);
    assert_eq!(m.lines, 0);
    let t = ws.meeting_transcript(&id).unwrap();
    assert!(t.lines.is_empty() && t.speakers.is_empty(), "names go too");
    assert!(
        !ws.meeting_lines_put(&id, &[line("tarde demais")]).unwrap(),
        "nothing more written"
    );
    assert_eq!(
        m.delete_after,
        Some(end + 30 * DAY),
        "the sound keeps its own"
    );
    assert!(m.kept);
}

#[test]
fn bad_starts_are_refused() {
    let (_d, mut ws) = fresh();
    assert!(ws.meeting_begin(1, false, "not json", None, None).is_err());
    assert!(
        ws.meeting_begin(1, false, &format!("\"{}\"", "x".repeat(5000)), None, None)
            .is_err(),
        "too big"
    );
    assert!(ws.meeting_begin(1, false, CONSENT, Some(0), None).is_err());
    assert!(
        ws.meeting_begin(1, false, CONSENT, Some(MAX_KEEP_DAYS + 1), None)
            .is_err()
    );
    assert!(
        ws.meeting_begin(1, false, CONSENT, Some(MAX_KEEP_DAYS), None)
            .is_ok()
    );
    assert!(ws.meeting_begin(1, false, CONSENT, None, Some(0)).is_err());
    assert!(
        ws.meeting_begin(1, false, CONSENT, None, Some(MAX_TRANSCRIPT_DAYS + 1))
            .is_err()
    );
    let id = ws.meeting_begin(1, false, CONSENT, Some(1), None).unwrap();
    assert!(
        ws.meeting_sound_put(&id, 2, 0, &[0.0]).is_err(),
        "no third source"
    );
    assert!(
        ws.meetings().unwrap().len() == 2,
        "only the good ones were written down"
    );
}

#[test]
fn the_wav_has_one_channel_per_source_and_pads_the_shorter() {
    let (_d, mut ws) = fresh();
    let id = ws
        .meeting_begin(1_000, true, CONSENT, Some(1), None)
        .unwrap();
    // Mic: 3 samples in two pieces; system: 1 sample.
    assert!(
        ws.meeting_sound_put(&id, MICROPHONE, 0, &[0.5, -0.5])
            .unwrap()
    );
    assert!(ws.meeting_sound_put(&id, MICROPHONE, 1, &[1.0]).unwrap());
    assert!(ws.meeting_sound_put(&id, SYSTEM_SOUND, 0, &[0.25]).unwrap());
    let mut wav = Vec::new();
    ws.meeting_wav_into(&id, &mut wav).unwrap();
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 2, "two channels");
    assert_eq!(
        u32::from_le_bytes(wav[24..28].try_into().unwrap()),
        MEETING_RATE
    );
    let samples: Vec<i16> = wav[44..]
        .chunks(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]))
        .collect();
    // Frames of (mic, system), the system padded with silence.
    assert_eq!(samples, [16384, 8192, -16384, 0, 32767, 0]);
}

#[test]
fn a_microphone_only_wav_is_one_channel_across_many_blocks() {
    let (_d, mut ws) = fresh();
    let id = ws
        .meeting_begin(1_000, false, CONSENT, Some(1), None)
        .unwrap();
    // 10,000 samples in pieces of 3,000: more than one block of the writer.
    let all: Vec<f32> = (0..10_000).map(|i| (i % 200) as f32 / 1000.0).collect();
    for (seq, piece) in all.chunks(3_000).enumerate() {
        assert!(
            ws.meeting_sound_put(&id, MICROPHONE, seq as u32, piece)
                .unwrap()
        );
    }
    let mut wav = Vec::new();
    ws.meeting_wav_into(&id, &mut wav).unwrap();
    assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1);
    assert_eq!(wav.len(), 44 + 20_000);
    let back: Vec<i16> = wav[44..]
        .chunks(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]))
        .collect();
    let want: Vec<i16> = all.iter().map(|s| (s * 32767.0).round() as i16).collect();
    assert_eq!(back, want);
}

#[test]
fn a_deleted_meeting_is_gone_with_its_sound() {
    let (_d, mut ws) = fresh();
    let id = ws
        .meeting_begin(1_000, false, CONSENT, Some(1), None)
        .unwrap();
    assert!(ws.meeting_sound_put(&id, MICROPHONE, 0, &[0.1]).unwrap());
    assert!(ws.meeting_delete(&id).unwrap());
    assert!(ws.meeting(&id).unwrap().is_none());
    assert!(
        !ws.meeting_sound_put(&id, MICROPHONE, 1, &[0.1]).unwrap(),
        "late piece dropped"
    );
    assert!(ws.meeting_wav_into(&id, &mut Vec::new()).is_err());
}

#[test]
fn the_window_reads_a_meeting_by_these_names() {
    // The window's `Meeting` type (apps/desktop/src/lib/types.ts) uses
    // exactly these names; a change on either side breaks the list.
    let (_d, mut ws) = fresh();
    let id = ws
        .meeting_begin(1_000, true, CONSENT, Some(1), None)
        .unwrap();
    let m = ws.meeting(&id).unwrap().expect("the meeting");
    let json = serde_json::to_value(&m).unwrap();
    let mut names: Vec<&str> = json
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "consent",
            "deleteAfter",
            "endedAt",
            "id",
            "kept",
            "lines",
            "microphone",
            "seconds",
            "startedAt",
            "systemSound",
            "transcriptDeleteAfter",
            "transcriptIncomplete",
            "transcriptKept"
        ]
    );
}

/// A line of transcript from `source` at `start_ms`.
fn line(source: u8, start_ms: u64, text: &str) -> MeetingLine {
    MeetingLine {
        source,
        speaker: 0,
        start_ms,
        end_ms: start_ms + 1_000,
        text: text.into(),
    }
}

#[test]
fn the_transcript_stays_when_the_sound_is_discarded_and_goes_with_the_meeting() {
    let (_d, mut ws) = fresh();
    let id = ws.meeting_begin(1_000, true, CONSENT, None, None).unwrap();
    assert!(
        ws.meeting_lines_put(
            &id,
            &[
                line(SYSTEM_SOUND, 2_000, "  Bom dia a todos.  "),
                line(MICROPHONE, 500, "Começamos?"),
                line(MICROPHONE, 900, "   "),
            ]
        )
        .unwrap()
    );
    assert!(ws.meeting_end(&id, 61_000).unwrap());
    let m = ws.meeting(&id).unwrap().unwrap();
    assert!(!m.kept, "no sound kept");
    assert_eq!(m.lines, 2, "a blank line is skipped");
    let t = ws.meeting_transcript(&id).unwrap();
    let said: Vec<_> = t
        .lines
        .iter()
        .map(|l| (l.source, l.speaker, l.text.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            (MICROPHONE, 0, "Começamos?"),
            (SYSTEM_SOUND, 0, "Bom dia a todos.")
        ]
    );
    assert!(
        t.speakers.is_empty(),
        "nobody is named until the person does it"
    );

    assert!(
        ws.meeting_speaker_name(&id, SYSTEM_SOUND, 0, " Dra. Ana ")
            .unwrap()
    );
    assert!(
        ws.meeting_speaker_name(&id, SYSTEM_SOUND, 3, "Dr. Rui")
            .unwrap()
    );
    let names: Vec<_> = ws
        .meeting_transcript(&id)
        .unwrap()
        .speakers
        .iter()
        .map(|s| (s.source, s.speaker, s.name.clone()))
        .collect();
    assert_eq!(
        names,
        [
            (SYSTEM_SOUND, 0, "Dra. Ana".to_owned()),
            (SYSTEM_SOUND, 3, "Dr. Rui".to_owned())
        ]
    );
    assert!(ws.meeting_speaker_name(&id, SYSTEM_SOUND, 0, "  ").unwrap());
    assert!(ws.meeting_speaker_name(&id, SYSTEM_SOUND, 3, "").unwrap());
    assert!(ws.meeting_transcript(&id).unwrap().speakers.is_empty());

    assert!(ws.meeting_delete(&id).unwrap());
    assert!(ws.meeting_transcript(&id).is_err(), "gone with the meeting");
    assert!(
        !ws.meeting_lines_put(&id, &[line(MICROPHONE, 0, "tarde")])
            .unwrap()
    );
    assert!(!ws.meeting_speaker_name(&id, MICROPHONE, 0, "Eu").unwrap());
}

#[test]
fn bad_lines_and_names_are_refused_and_long_lines_cut_on_a_character() {
    let (_d, mut ws) = fresh();
    let id = ws.meeting_begin(1_000, false, CONSENT, None, None).unwrap();
    assert!(ws.meeting_lines_put(&id, &[line(2, 0, "quem?")]).is_err());
    let mut backwards = line(MICROPHONE, 20, "ao contrário");
    backwards.end_ms = 10;
    assert!(
        ws.meeting_lines_put(&id, &[line(MICROPHONE, 0, "ok"), backwards])
            .is_err()
    );
    assert_eq!(ws.meeting(&id).unwrap().unwrap().lines, 0, "all or none");
    assert!(ws.meeting_speaker_name(&id, 2, 0, "Ana").is_err());
    // Voices are told apart on the system sound only, up to MAX_VOICES.
    assert!(ws.meeting_speaker_name(&id, MICROPHONE, 1, "Ana").is_err());
    assert!(
        ws.meeting_speaker_name(&id, SYSTEM_SOUND, MAX_VOICES + 1, "Ana")
            .is_err()
    );
    assert!(
        ws.meeting_speaker_name(&id, SYSTEM_SOUND, MAX_VOICES, "Ana")
            .unwrap()
    );
    let mut mic_voice = line(MICROPHONE, 0, "eu?");
    mic_voice.speaker = 1;
    assert!(ws.meeting_lines_put(&id, &[mic_voice]).is_err());
    let mut too_many = line(SYSTEM_SOUND, 0, "nona voz");
    too_many.speaker = MAX_VOICES + 1;
    assert!(ws.meeting_lines_put(&id, &[too_many]).is_err());
    let long_name = "a".repeat(MAX_SPEAKER_CHARS + 1);
    assert!(
        ws.meeting_speaker_name(&id, MICROPHONE, 0, &long_name)
            .is_err()
    );

    // "ç" takes two bytes: a cut at an odd byte steps back to keep it whole.
    let long = "ç".repeat(MAX_LINE_BYTES);
    assert!(
        ws.meeting_lines_put(&id, &[line(MICROPHONE, 0, &long)])
            .unwrap()
    );
    let kept = &ws.meeting_transcript(&id).unwrap().lines[0].text;
    assert!(kept.len() <= MAX_LINE_BYTES);
    assert_eq!(kept.chars().count(), MAX_LINE_BYTES / 2);
}

#[test]
fn a_transcript_that_lost_lines_says_so_in_the_list() {
    let (_d, mut ws) = fresh();
    let id = ws.meeting_begin(1_000, false, CONSENT, None, None).unwrap();
    assert!(!ws.meeting(&id).unwrap().unwrap().transcript_incomplete);
    assert!(ws.meeting_transcript_incomplete(&id).unwrap());
    assert!(ws.meeting(&id).unwrap().unwrap().transcript_incomplete);
    assert!(ws.meeting_delete(&id).unwrap());
    assert!(!ws.meeting_transcript_incomplete(&id).unwrap(), "gone");
}

#[test]
fn a_transcript_cut_short_by_the_app_stopping_says_so_when_closed() {
    let (_d, mut ws) = fresh();
    // Being transcribed when the app stopped: pieces heard were never
    // written.
    let cut = ws.meeting_begin(1_000, false, CONSENT, None, None).unwrap();
    assert!(ws.meeting_transcript_begin(&cut).unwrap());
    // Not transcribed, and transcribed but stopped by the person.
    let silent = ws.meeting_begin(2_000, false, CONSENT, None, None).unwrap();
    let ended = ws.meeting_begin(3_000, false, CONSENT, None, None).unwrap();
    assert!(ws.meeting_transcript_begin(&ended).unwrap());
    assert!(ws.meeting_end(&ended, 4_000).unwrap());
    ws.meetings_tidy(10_000, None).unwrap();
    let incomplete = |ws: &qn_core::Workspace, id: &str| {
        let m = ws.meeting(id).unwrap().expect("the meeting");
        assert!(m.ended_at.is_some(), "closed");
        m.transcript_incomplete
    };
    assert!(incomplete(&ws, &cut));
    assert!(!incomplete(&ws, &silent));
    assert!(!incomplete(&ws, &ended));
    assert!(ws.meeting_delete(&cut).unwrap());
    assert!(!ws.meeting_transcript_begin(&cut).unwrap(), "gone");
}

#[test]
fn the_line_shown_is_the_line_kept() {
    assert_eq!(fit_line("  olá  "), "olá");
    let long = "é".repeat(MAX_LINE_BYTES);
    let fitted = fit_line(&long);
    assert!(fitted.len() <= MAX_LINE_BYTES && fitted.chars().all(|c| c == 'é'));
    let (_d, mut ws) = fresh();
    let id = ws.meeting_begin(1_000, false, CONSENT, None, None).unwrap();
    assert!(
        ws.meeting_lines_put(&id, &[line(MICROPHONE, 0, &long)])
            .unwrap()
    );
    assert_eq!(ws.meeting_transcript(&id).unwrap().lines[0].text, fitted);
    // A blank right where the cut falls: the scribe fits the line before
    // showing it, the vault fits it again, and both must agree.
    let edge = format!("{} b", "a".repeat(MAX_LINE_BYTES - 1));
    let shown = fit_line(&edge);
    assert_eq!(fit_line(shown), shown, "fitting twice changes nothing");
    assert!(!shown.ends_with(' '));
    assert!(
        ws.meeting_lines_put(&id, &[line(MICROPHONE, 1, shown)])
            .unwrap()
    );
    assert_eq!(ws.meeting_transcript(&id).unwrap().lines[1].text, shown);
}
