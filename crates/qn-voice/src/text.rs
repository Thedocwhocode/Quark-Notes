//! From Whisper's segments to text for the note.
//!
//! Whisper learned from subtitled videos, so in silence or noise it
//! sometimes "hears" the credits: "Legendas pela comunidade Amara.org",
//! "Obrigado por assistir". Those lines are dropped here, but only when a
//! segment is nothing else, so a real sentence that mentions them stays.
//! The same goes for its notes on sounds, like "[Som de fundo]" or
//! "(risos)": a segment that is only such a note says nothing.

use serde::Serialize;

/// A stretch of speech and what was said in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Credit lines Whisper is known to invent, compared without case, accents
/// or punctuation. Single words like "música" or "risos" are not here: said
/// alone they can be real dictation, and wrapped as "[Música]" they are
/// already caught as a sound note.
const CREDITS: &[&str] = &[
    "legendas pela comunidade amaraorg",
    "legenda pela comunidade amaraorg",
    "legendas pela comunidade do amaraorg",
    "subtitles by the amaraorg community",
    "subtitulos realizados por la comunidad de amaraorg",
    "obrigado por assistir",
    "obrigada por assistir",
    "thanks for watching",
    "thank you for watching",
    "gracias por ver el video",
    "inscrevase no canal",
];

/// Lower case without Portuguese accents, keeping only letters, digits and single
/// spaces, to compare a segment with the known filler phrases.
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter_map(|c| {
            let c = match c {
                'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
                'é' | 'ê' | 'è' => 'e',
                'í' | 'ì' => 'i',
                'ó' | 'ô' | 'õ' | 'ò' => 'o',
                'ú' | 'ü' | 'ù' => 'u',
                'ç' => 'c',
                c => c,
            };
            if c.is_alphanumeric() || c == ' ' {
                Some(c)
            } else {
                None
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A note on a sound rather than words: "[Som de fundo]", "(risos)",
/// "♪ ... ♪" or "*tosse*".
fn sound_note(t: &str) -> bool {
    let pairs = [('[', ']'), ('(', ')'), ('♪', '♪'), ('*', '*')];
    (t.chars().count() >= 2
        && pairs.iter().any(|&(open, close)| {
            t.starts_with(open)
                && t.ends_with(close)
                && !t[open.len_utf8()..t.len() - close.len_utf8()].contains([open, close])
        }))
        || t.chars().all(|c| c == '♪' || c == '♫' || c.is_whitespace())
}

/// The segment's text, tidied, or `None` when there is nothing real in it.
pub fn clean(text: &str) -> Option<String> {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let folded = fold(&t);
    if folded.is_empty() || CREDITS.contains(&folded.as_str()) || sound_note(&t) {
        return None;
    }
    Some(t)
}

/// The words alone, as dictation puts them in the note.
pub fn plain(segments: &[Segment]) -> String {
    segments
        .iter()
        .filter_map(|s| clean(&s.text))
        .collect::<Vec<_>>()
        .join(" ")
}

/// One line per segment with its time, as an audio file's transcript.
pub fn timestamped(segments: &[Segment]) -> String {
    let long = segments.last().is_some_and(|s| s.start_ms >= 3_600_000);
    segments
        .iter()
        .filter_map(|s| clean(&s.text).map(|t| format!("[{}] {t}", stamp(s.start_ms, long))))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A time in milliseconds as `mm:ss`, or `hh:mm:ss` when `long`.
fn stamp(ms: u64, long: bool) -> String {
    let s = ms / 1000;
    if long {
        format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

/// Moves segments of a piece that started `offset_ms` into a recording.
pub fn shift(segments: &mut [Segment], offset_ms: u64) {
    for s in segments {
        s.start_ms += offset_ms;
        s.end_ms += offset_ms;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(start_ms: u64, text: &str) -> Segment {
        Segment {
            start_ms,
            end_ms: start_ms + 2_000,
            text: text.into(),
        }
    }

    #[test]
    fn invented_credits_are_dropped_but_real_sentences_stay() {
        assert_eq!(clean(" Legendas pela comunidade Amara.org "), None);
        assert_eq!(clean("Obrigado por assistir!"), None);
        assert_eq!(clean("[Música]"), None);
        assert_eq!(clean("..."), None);
        assert_eq!(clean(" [Som de fundo]"), None);
        assert_eq!(clean("(risos)"), None);
        assert_eq!(clean("♪ la la ♪"), None);
        assert_eq!(clean("*tosse*"), None);
        assert_eq!(clean("♪"), None);
        assert_eq!(clean("Música.").as_deref(), Some("Música."));
        assert_eq!(clean("risos").as_deref(), Some("risos"));
        assert_eq!(
            clean("[nota 1] e [nota 2]").as_deref(),
            Some("[nota 1] e [nota 2]")
        );
        assert_eq!(
            clean("A dose (em mg) foi alta.").as_deref(),
            Some("A dose (em mg) foi alta.")
        );
        assert_eq!(
            clean("  Ele disse   obrigado por assistir à aula. ").as_deref(),
            Some("Ele disse obrigado por assistir à aula.")
        );
    }

    #[test]
    fn dictation_joins_the_words() {
        let s = [
            seg(0, " Voltar ao cardiologista"),
            seg(2_000, "[Música]"),
            seg(4_000, "em março. "),
        ];
        assert_eq!(plain(&s), "Voltar ao cardiologista em março.");
    }

    #[test]
    fn a_transcript_carries_times() {
        let s = [seg(0, "Bom dia."), seg(65_000, "Próximo item.")];
        assert_eq!(timestamped(&s), "[00:00] Bom dia.\n[01:05] Próximo item.");
        let long = [seg(3_725_000, "Fim.")];
        assert_eq!(timestamped(&long), "[01:02:05] Fim.");
    }

    #[test]
    fn shifting_moves_a_piece_into_place() {
        let mut s = [seg(1_000, "a")];
        shift(&mut s, 10_000);
        assert_eq!((s[0].start_ms, s[0].end_ms), (11_000, 13_000));
    }
}
