//! Meetings recorded on this device (phase 20, deliverable 5).
//!
//! The microphone and, when the person confirms it for that meeting, the
//! sound the computer plays are recorded side by side, each on its own
//! channel, the way a court stenographer keeps each speaker's microphone
//! on its own track. What happens to the sound is chosen before the
//! meeting starts:
//!
//! - **discarded** (the default): nothing of the sound is written down;
//!   only the record that a meeting happened, when, and what was agreed;
//! - **kept**: the sound goes into the encrypted vault, in pieces, with a
//!   deadline after which it erases itself.
//!
//! While it records, what is said becomes a transcript (deliverable 6),
//! one line per stretch of speech, marked with its channel and its time,
//! so "you" (the microphone) and "the others" (the computer's sound) are
//! told apart without guessing; the person may name each channel. The
//! transcript stays when the sound is discarded: the text is the point.
//!
//! A meeting never leaves this device: nothing of it is synced. Ideas from
//! Meetily (Zackriya Solutions, MIT) and OpenWhispr (MIT); no code from
//! either.

use std::io::Write;

use serde::Serialize;
use zeroize::{Zeroize, Zeroizing};

use crate::{CoreError, Result, Workspace, new_id};

/// Samples per second of the kept sound: what the transcription reads.
pub const MEETING_RATE: u32 = 16_000;
/// The microphone's channel.
pub const MICROPHONE: u8 = 0;
/// The channel of the sound the computer plays.
pub const SYSTEM_SOUND: u8 = 1;
/// The longest a recording goes on before it stops by itself: 4 hours.
/// Two channels of it fit a WAV file (under 4 GiB) with room to spare.
pub const MAX_MEETING_SECONDS: u64 = 4 * 3600;
/// The longest the sound of a meeting may be kept, in days.
pub const MAX_KEEP_DAYS: u32 = 90;
/// The longest deadline a meeting's transcript may be given, in days; with
/// none it stays until the person deletes the meeting.
pub const MAX_TRANSCRIPT_DAYS: u32 = 365;
/// The largest consent record the app may write down (JSON).
pub const MAX_CONSENT_BYTES: usize = 4096;

/// The longest a line of transcript may be, in bytes; longer text is cut
/// where a character starts. Whisper's lines are a sentence or two.
pub const MAX_LINE_BYTES: usize = 2048;
/// The longest name a speaker may be given, in characters.
pub const MAX_SPEAKER_CHARS: usize = 80;
/// The most voices told apart on the system sound (phase 20, deliverable
/// 6b), numbered from 1; 0 is the channel as a whole. Past it, a new voice
/// joins the closest one heard, so a crowded call does not split into
/// dozens of names to give.
pub const MAX_VOICES: u8 = 8;

/// One day, in milliseconds.
const DAY_MS: i64 = 86_400_000;

/// A meeting as the window lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Meeting {
    pub id: String,
    pub started_at: i64,
    /// None while it is being recorded.
    pub ended_at: Option<i64>,
    /// The microphone was recorded.
    pub microphone: bool,
    /// The computer's sound was recorded.
    pub system_sound: bool,
    /// What was agreed, as the app wrote it down (JSON).
    pub consent: String,
    /// The sound is kept in the vault.
    pub kept: bool,
    /// When the kept sound erases itself, or erased itself.
    pub delete_after: Option<i64>,
    /// Seconds of sound kept, of the longer channel.
    pub seconds: u64,
    /// Lines of transcript.
    pub lines: u64,
    /// When the transcript and the speakers' names erase themselves, or
    /// erased themselves; none keeps them until the meeting is deleted.
    pub transcript_delete_after: Option<i64>,
    /// The transcript is still kept: false once its time ran out.
    pub transcript_kept: bool,
    /// Some lines of the transcript were lost (a slow or failing model,
    /// the vault closed while it was still reading).
    pub transcript_incomplete: bool,
}

/// A line of a meeting's transcript. Its text wipes itself when the line
/// is dropped, wherever the line went (the vault, an event, a reply).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingLine {
    /// Who spoke: [`MICROPHONE`] or [`SYSTEM_SOUND`].
    pub source: u8,
    /// Which of the voices told apart on the system sound, from 1 to
    /// [`MAX_VOICES`]; 0 when the channel speaks as a whole (always on the
    /// microphone, and when the voices are not told apart).
    pub speaker: u8,
    /// When, in milliseconds from the start of the meeting.
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

impl Drop for MeetingLine {
    fn drop(&mut self) {
        self.text.zeroize();
    }
}

/// A name the person gave: to a channel as a whole (`speaker` 0) or to
/// one voice told apart on it. It wipes itself when dropped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingSpeaker {
    pub source: u8,
    pub speaker: u8,
    pub name: String,
}

impl Drop for MeetingSpeaker {
    fn drop(&mut self) {
        self.name.zeroize();
    }
}

/// A meeting's transcript and the names the person gave its speakers.
/// The lines and the names wipe themselves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingTranscript {
    pub lines: Vec<MeetingLine>,
    /// The speakers the person named.
    pub speakers: Vec<MeetingSpeaker>,
}

/// Whether `speaker` can speak on `source`: 0 anywhere, a voice from 1 to
/// [`MAX_VOICES`] only on the system sound.
fn speaker_fits(source: u8, speaker: u8) -> bool {
    source <= SYSTEM_SOUND && (speaker == 0 || (source == SYSTEM_SOUND && speaker <= MAX_VOICES))
}

/// `text` as a transcript keeps it: without the blanks around it and cut
/// at [`MAX_LINE_BYTES`] where a character starts. The scribe shows the
/// same text it stores, so a line read back matches the one seen live.
/// Blanks left at the end by the cut go too, so fitting a fitted line
/// changes nothing.
pub fn fit_line(text: &str) -> &str {
    let t = text.trim();
    t[..t.floor_char_boundary(MAX_LINE_BYTES)].trim_end()
}

impl From<qn_store::MeetingRow> for Meeting {
    fn from(m: qn_store::MeetingRow) -> Self {
        let samples = m.kept[0].max(m.kept[1]);
        Meeting {
            id: m.id,
            started_at: m.started_at,
            ended_at: m.ended_at,
            microphone: m.sources & 1 != 0,
            system_sound: m.sources & 2 != 0,
            consent: m.consent,
            kept: m.keep,
            delete_after: m.delete_after,
            seconds: samples / u64::from(m.rate.max(1)),
            lines: m.lines,
            transcript_delete_after: m.text_delete_after,
            transcript_kept: m.text_kept,
            transcript_incomplete: m.transcript_missing,
        }
    }
}

impl Workspace {
    /// Writes down a meeting starting at `now`, recording the microphone
    /// and, when `system_sound`, the computer's sound, with the consent
    /// record `consent`. `keep_days` keeps the sound for that many days
    /// after the meeting ends; none discards it. `transcript_days` erases
    /// the transcript and the speakers' names that many days after the end;
    /// none keeps them until the meeting is deleted. Returns its id.
    pub fn meeting_begin(
        &mut self,
        now: i64,
        system_sound: bool,
        consent: &str,
        keep_days: Option<u32>,
        transcript_days: Option<u32>,
    ) -> Result<String> {
        if consent.len() > MAX_CONSENT_BYTES
            || serde_json::from_str::<serde_json::Value>(consent).is_err()
        {
            return Err(CoreError::Invalid("meeting consent".into()));
        }
        if keep_days.is_some_and(|d| d == 0 || d > MAX_KEEP_DAYS) {
            return Err(CoreError::Invalid("meeting keep days".into()));
        }
        if transcript_days.is_some_and(|d| d == 0 || d > MAX_TRANSCRIPT_DAYS) {
            return Err(CoreError::Invalid("meeting transcript days".into()));
        }
        let id = new_id();
        self.store.meeting_begin(&qn_store::MeetingRow {
            id: id.clone(),
            started_at: now,
            ended_at: None,
            rate: MEETING_RATE,
            sources: 1 | if system_sound { 2 } else { 0 },
            consent: consent.to_owned(),
            keep: keep_days.is_some(),
            // Counted from the start for now, so the sound of a recording
            // the app never got to stop still erases itself; moved to
            // count from the end when it stops.
            delete_after: keep_days.map(|d| now + i64::from(d) * DAY_MS),
            kept: [0, 0],
            lines: 0,
            transcript_missing: false,
            // Counted from the start too, for the same reason.
            text_delete_after: transcript_days.map(|d| now + i64::from(d) * DAY_MS),
            text_kept: true,
        })?;
        Ok(id)
    }

    /// Keeps piece `seq` of `source`'s sound for meeting `id`, turned into
    /// 16-bit samples. Returns false, keeping nothing, when the meeting is
    /// gone or its sound is discarded.
    pub fn meeting_sound_put(
        &mut self,
        id: &str,
        source: u8,
        seq: u32,
        samples: &[f32],
    ) -> Result<bool> {
        if source > SYSTEM_SOUND {
            return Err(CoreError::Invalid("meeting source".into()));
        }
        let mut pcm = Zeroizing::new(Vec::with_capacity(samples.len() * 2));
        for s in samples {
            pcm.extend_from_slice(&to_i16(*s).to_le_bytes());
        }
        Ok(self.store.meeting_sound_put(id, source, seq, &pcm)?)
    }

    /// Marks meeting `id` stopped at `now`; its kept sound and its
    /// transcript now erase themselves the chosen number of days after this
    /// end. Returns false when the meeting is gone. A meeting that has
    /// already ended stays as it is: its deadlines were moved to count from
    /// that end once, and a second stop must not move them again.
    pub fn meeting_end(&mut self, id: &str, now: i64) -> Result<bool> {
        let Some(m) = self.store.meeting(id)? else {
            return Ok(false);
        };
        if m.ended_at.is_some() {
            return Ok(true);
        }
        let length = (now - m.started_at).max(0);
        Ok(self.store.meeting_end(
            id,
            now,
            m.delete_after.map(|d| d + length),
            m.text_delete_after.map(|d| d + length),
        )?)
    }

    /// Marks meeting `id` as being transcribed until it ends: if the app
    /// stops before the meeting does, the clean-up that closes it marks its
    /// transcript incomplete. Called before the first piece is heard, so a
    /// meeting is never left unmarked with pieces unwritten. Returns false
    /// when the meeting is gone.
    pub fn meeting_transcript_begin(&mut self, id: &str) -> Result<bool> {
        Ok(self.store.meeting_transcript_pending(id)?)
    }

    /// Marks meeting `id`'s transcript as missing lines, for the list to
    /// say so. Returns false when the meeting is gone.
    pub fn meeting_transcript_incomplete(&mut self, id: &str) -> Result<bool> {
        Ok(self.store.meeting_transcript_missing(id)?)
    }

    /// Adds `lines` to meeting `id`'s transcript, all or none. Blank lines
    /// are skipped and long ones cut at [`MAX_LINE_BYTES`]. Returns false,
    /// writing nothing, when the meeting is gone.
    pub fn meeting_lines_put(&mut self, id: &str, lines: &[MeetingLine]) -> Result<bool> {
        let mut rows = Vec::with_capacity(lines.len());
        for l in lines {
            if !speaker_fits(l.source, l.speaker) || l.end_ms < l.start_ms {
                return Err(CoreError::Invalid("meeting line".into()));
            }
            let text = fit_line(&l.text);
            if text.is_empty() {
                continue;
            }
            rows.push(qn_store::MeetingLineRow {
                source: l.source,
                speaker: l.speaker,
                start_ms: l.start_ms,
                end_ms: l.end_ms,
                text: text.to_owned(),
            });
        }
        Ok(self.store.meeting_lines_put(id, &rows)?)
    }

    /// Meeting `id`'s transcript, in the order it was said, with the
    /// names given to its speakers. Refused when the meeting is gone.
    pub fn meeting_transcript(&self, id: &str) -> Result<MeetingTranscript> {
        if self.store.meeting(id)?.is_none() {
            return Err(CoreError::NotFound(id.to_owned()));
        }
        Ok(MeetingTranscript {
            lines: self
                .store
                .meeting_lines(id)?
                .into_iter()
                .map(|mut l| MeetingLine {
                    source: l.source,
                    speaker: l.speaker,
                    start_ms: l.start_ms,
                    end_ms: l.end_ms,
                    // Moved, not copied: the row is left empty to wipe.
                    text: std::mem::take(&mut l.text),
                })
                .collect(),
            speakers: self
                .store
                .meeting_speakers(id)?
                .into_iter()
                // Moved, not copied: the row is left empty to wipe.
                .map(|mut s| MeetingSpeaker {
                    source: s.source,
                    speaker: s.speaker,
                    name: std::mem::take(&mut s.name),
                })
                .collect(),
        })
    }

    /// Names `speaker` of `source` in meeting `id` (0 for the channel as a
    /// whole, from 1 a voice told apart on the system sound), as the person
    /// calls them; a blank name takes the name away. The app never guesses
    /// a name. Returns false when the meeting is gone.
    pub fn meeting_speaker_name(
        &mut self,
        id: &str,
        source: u8,
        speaker: u8,
        name: &str,
    ) -> Result<bool> {
        let name = name.trim();
        if !speaker_fits(source, speaker) || name.chars().count() > MAX_SPEAKER_CHARS {
            return Err(CoreError::Invalid("meeting speaker".into()));
        }
        Ok(self
            .store
            .meeting_speaker_set(id, source, speaker, Some(name))?)
    }

    /// Every meeting, newest first.
    pub fn meetings(&self) -> Result<Vec<Meeting>> {
        Ok(self
            .store
            .meetings()?
            .into_iter()
            .map(Meeting::from)
            .collect())
    }

    /// Meeting `id`, if it is still here.
    pub fn meeting(&self, id: &str) -> Result<Option<Meeting>> {
        Ok(self.store.meeting(id)?.map(Meeting::from))
    }

    /// Erases meeting `id` and all of its sound. Returns false when it was
    /// already gone.
    pub fn meeting_delete(&mut self, id: &str) -> Result<bool> {
        Ok(self.store.meeting_delete(id)?)
    }

    /// Erases the kept sound whose time ran out by `now`, and closes the
    /// meetings an app that stopped mid-recording left open, other than
    /// `recording`. Returns how many meetings lost their sound.
    pub fn meetings_tidy(&mut self, now: i64, recording: Option<&str>) -> Result<u64> {
        Ok(self.store.meetings_tidy(now, recording)?)
    }

    /// Writes meeting `id`'s kept sound into `out` as a WAV file, one
    /// channel per source recorded (microphone first), the shorter channel
    /// padded with silence. Read piece by piece, so a long meeting is never
    /// all in memory. Refused when the meeting is gone or kept no sound.
    pub fn meeting_wav_into(&self, id: &str, out: &mut dyn Write) -> Result<()> {
        let m = self
            .store
            .meeting(id)?
            .ok_or_else(|| CoreError::NotFound(id.to_owned()))?;
        let sources: Vec<u8> = [MICROPHONE, SYSTEM_SOUND]
            .into_iter()
            .filter(|s| m.sources & (1 << s) != 0)
            .collect();
        let frames = sources
            .iter()
            .map(|s| m.kept[usize::from(*s)])
            .max()
            .unwrap_or(0);
        if frames == 0 {
            return Err(CoreError::Invalid("meeting has no kept sound".into()));
        }
        let channels = sources.len() as u16;
        let data = frames * 2 * u64::from(channels);
        let data = u32::try_from(data)
            .map_err(|_| CoreError::Invalid("meeting too long for WAV".into()))?;
        out.write_all(&wav_header(m.rate, channels, data))?;
        let mut readers: Vec<Pieces<'_>> =
            sources.iter().map(|s| Pieces::new(self, id, *s)).collect();
        // A block of frames at a time: each channel's bytes copied in bulk,
        // then laid side by side, so the file is written in large writes.
        let mut chans: Vec<Zeroizing<Vec<u8>>> = readers
            .iter()
            .map(|_| Zeroizing::new(vec![0; BLOCK_FRAMES * 2]))
            .collect();
        let mut block = Zeroizing::new(Vec::with_capacity(BLOCK_FRAMES * 2 * readers.len()));
        let mut left = frames;
        while left > 0 {
            let n = left.min(BLOCK_FRAMES as u64) as usize;
            for (r, c) in readers.iter_mut().zip(chans.iter_mut()) {
                r.fill(&mut c[..n * 2])?;
            }
            block.clear();
            if let [one] = chans.as_slice() {
                block.extend_from_slice(&one[..n * 2]);
            } else {
                for f in 0..n {
                    for c in &chans {
                        block.extend_from_slice(&c[f * 2..f * 2 + 2]);
                    }
                }
            }
            out.write_all(&block)?;
            left -= n as u64;
        }
        Ok(())
    }
}

/// Frames laid out per write of [`Workspace::meeting_wav_into`].
const BLOCK_FRAMES: usize = 4096;

/// One source's kept sound, read a piece at a time, then silence.
struct Pieces<'a> {
    ws: &'a Workspace,
    id: &'a str,
    source: u8,
    /// The number the next piece must have at least.
    next_seq: u32,
    piece: Zeroizing<Vec<u8>>,
    at: usize,
    /// No piece is left: the rest is silence.
    done: bool,
}

impl<'a> Pieces<'a> {
    /// The reader of `source`'s sound for meeting `id`.
    fn new(ws: &'a Workspace, id: &'a str, source: u8) -> Self {
        Pieces {
            ws,
            id,
            source,
            next_seq: 0,
            piece: Zeroizing::new(Vec::new()),
            at: 0,
            done: false,
        }
    }

    /// Fills `dst` with the next bytes of sound, silence after the last.
    fn fill(&mut self, dst: &mut [u8]) -> Result<()> {
        let mut at = 0;
        while at < dst.len() {
            if self.at >= self.piece.len() && !self.done {
                match self
                    .ws
                    .store
                    .meeting_sound_next(self.id, self.source, self.next_seq)?
                {
                    Some((seq, piece)) => {
                        self.next_seq = seq.saturating_add(1);
                        self.piece = piece;
                        self.at = 0;
                    }
                    None => self.done = true,
                }
                continue;
            }
            if self.done {
                dst[at..].fill(0);
                return Ok(());
            }
            let n = (dst.len() - at).min(self.piece.len() - self.at);
            dst[at..at + n].copy_from_slice(&self.piece[self.at..self.at + n]);
            self.at += n;
            at += n;
        }
        Ok(())
    }
}

/// A sample in -1..1 as a 16-bit one, clipped, a silent NaN.
fn to_i16(s: f32) -> i16 {
    if s.is_nan() {
        return 0;
    }
    (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16
}

/// The 44-byte header of a 16-bit PCM WAV file with `data` bytes of sound.
fn wav_header(rate: u32, channels: u16, data: u32) -> [u8; 44] {
    let block = channels * 2;
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&channels.to_le_bytes());
    h[24..28].copy_from_slice(&rate.to_le_bytes());
    h[28..32].copy_from_slice(&(rate * u32::from(block)).to_le_bytes());
    h[32..34].copy_from_slice(&block.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_clipped_and_nan_is_silence() {
        assert_eq!(to_i16(0.0), 0);
        assert_eq!(to_i16(1.0), i16::MAX);
        assert_eq!(to_i16(2.5), i16::MAX);
        assert_eq!(to_i16(-3.0), -i16::MAX);
        assert_eq!(to_i16(f32::NAN), 0);
        assert_eq!(to_i16(0.5), 16384);
    }

    #[test]
    fn the_wav_header_describes_the_sound() {
        let h = wav_header(16_000, 2, 400);
        assert_eq!(&h[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(h[4..8].try_into().unwrap()), 436);
        assert_eq!(u16::from_le_bytes(h[22..24].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(h[28..32].try_into().unwrap()), 64_000);
        assert_eq!(u16::from_le_bytes(h[32..34].try_into().unwrap()), 4);
        assert_eq!(u32::from_le_bytes(h[40..44].try_into().unwrap()), 400);
    }
}
