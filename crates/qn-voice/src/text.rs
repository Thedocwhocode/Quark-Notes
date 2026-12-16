//! From Whisper's segments to text for the note.
//!
//! Whisper learned from subtitled videos, so in silence or noise it
//! sometimes "hears" the credits: "Legendas pela comunidade Amara.org",
//! "Obrigado por assistir". Those lines are dropped here, but only when a
//! segment is nothing else, so a real sentence that mentions them stays.
//! The same goes for its notes on sounds, like "[Som de fundo]" or
//! "(risos)": a segment that is only such a note says nothing.

use serde::Serialize;
use zeroize::{Zeroize, Zeroizing};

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
/// spaces, to compare a segment with the known filler phrases. Built in
/// one buffer that wipes itself, so no copy of what was said is left behind.
fn fold(s: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(s.len()));
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' => 'e',
            'í' | 'ì' => 'i',
            'ó' | 'ô' | 'õ' | 'ò' => 'o',
            'ú' | 'ü' | 'ù' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_alphanumeric() {
            push_wiped(&mut out, c.encode_utf8(&mut [0; 4]));
        } else if c.is_whitespace() && !out.is_empty() && !out.ends_with(' ') {
            push_wiped(&mut out, " ");
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Adds `s` to `buf` without leaving an unwiped copy behind: when `buf` is
/// full it moves to a buffer twice as large, and the old one is wiped as
/// it is dropped (a plain `String` would grow by copying and freeing).
pub fn push_wiped(buf: &mut Zeroizing<String>, s: &str) {
    if buf.len() + s.len() > buf.capacity() {
        let mut bigger = Zeroizing::new(String::with_capacity(
            (buf.capacity() * 2).max(buf.len() + s.len()),
        ));
        bigger.push_str(buf);
        *buf = bigger;
    }
    buf.push_str(s);
}

/// Adds `piece` after what `buf` holds, with a space between, as
/// [`push_wiped`] does.
pub fn join_wiped(buf: &mut Zeroizing<String>, piece: &str) {
    if !buf.is_empty() {
        push_wiped(buf, " ");
    }
    push_wiped(buf, piece);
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
/// The working copies wipe themselves; the caller wipes what is returned.
pub fn clean(text: &str) -> Option<String> {
    // Joining with single spaces never makes the text longer, so this
    // buffer never grows (and never leaves a copy behind).
    let mut t = Zeroizing::new(String::with_capacity(text.len()));
    for word in text.split_whitespace() {
        if !t.is_empty() {
            t.push(' ');
        }
        t.push_str(word);
    }
    let folded = fold(&t);
    if folded.is_empty() || CREDITS.contains(&folded.as_str()) || sound_note(&t) {
        return None;
    }
    Some(std::mem::take(&mut *t))
}

/// The words alone, as dictation puts them in the note. Each cleaned
/// segment is wiped once it is joined; the caller wipes what is returned.
pub fn plain(segments: &[Segment]) -> String {
    let mut out = Zeroizing::new(String::new());
    for s in segments {
        if let Some(mut t) = clean(&s.text) {
            join_wiped(&mut out, &t);
            t.zeroize();
        }
    }
    std::mem::take(&mut *out)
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
    fn folding_keeps_letters_and_single_spaces() {
        assert_eq!(
            fold(" Obrigado,  por - ASSISTIR! ").as_str(),
            "obrigado por assistir"
        );
        assert_eq!(fold("Inscreva-se no canal").as_str(), "inscrevase no canal");
        assert_eq!(fold("Ação Já").as_str(), "acao ja");
        assert_eq!(fold("...").as_str(), "");
    }

    #[test]
    fn a_wiped_buffer_grows_without_losing_what_it_held() {
        let mut b = Zeroizing::new(String::with_capacity(1));
        for c in "ação 和 ok".chars() {
            push_wiped(&mut b, c.encode_utf8(&mut [0; 4]));
        }
        join_wiped(&mut b, "fim");
        assert_eq!(b.as_str(), "ação 和 ok fim");
        let mut e = Zeroizing::new(String::new());
        join_wiped(&mut e, "só");
        assert_eq!(e.as_str(), "só");
    }

    #[test]
    fn shifting_moves_a_piece_into_place() {
        let mut s = [seg(1_000, "a")];
        shift(&mut s, 10_000);
        assert_eq!((s[0].start_ms, s[0].end_ms), (11_000, 13_000));
    }
}
