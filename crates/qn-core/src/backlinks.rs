//! The backlinks of a note (phase 18, deliverable 2): which notes link
//! to it, each with the passage around the link, and which text notes
//! name it without a link yet ("unlinked mentions"), each of which can be
//! turned into a link with one press.
//!
//! The links come from the encrypted link index (`note_links`, and
//! `board_links` for an arrow drawn between two cards on a board, which
//! shows the board instead of a passage) and the passages from the search
//! text already kept, so no note is opened to list them. The mentions are found by the word index first (a phrase
//! query on the title) and then read word for word in each candidate,
//! outside code, formulas, links and web addresses, so a match the index
//! finds loosely (other case, no accents) is shown only when the words are
//! really there.
//!
//! Analogy: the index at the back of a book. "Linked" is the list of pages
//! that cite this entry on purpose; "mentions" are the pages where the
//! word appears in passing, which the author may want to cite too.

use std::collections::HashMap;
use std::ops::Range;

use qn_store::{NoteKind, StoreError};
use serde::Serialize;
use unicode_normalization::char::is_combining_mark;

use crate::doc::TextEdit;
use crate::error::{CoreError, Result};
use crate::links::{LINK_OPEN, MISSING, blocks, escape_markup, is_note_id, spans};
use crate::workspace::{NoteSummary, Workspace, plain_line};

/// At most this many notes are listed under each heading of the panel (a
/// note cited by more shows the count of the rest).
pub const MAX_REFERRERS: usize = 200;
/// At most this many passages are shown for each note.
pub const MAX_SNIPPETS: usize = 3;
/// About this many characters are shown on each side of a link or mention.
const SIDE_CHARS: usize = 120;
/// Raw text read on each side of a link or mention before it is shortened:
/// enough for `SIDE_CHARS` once links are titled and markup is dropped.
const SIDE_BYTES: usize = 600;
/// A title shorter than this (letters, digits and marks) is too common a
/// word to look for in other notes.
const MIN_TITLE_CHARS: usize = 3;
/// Marks put around the link or mention while its passage is made plain,
/// so it can be found again once links are titled and markup is gone.
/// Private-use characters, removed from the note's own text first.
const MARK_OPEN: char = '\u{E000}';
const MARK_CLOSE: char = '\u{E001}';

/// A passage of a note around one link or mention: `mark` is what links
/// (the linked note's title) or what names the note (the words as written),
/// with the plain text before and after it (each keeping the space next to
/// the mark, so the three read as one text), cut with "…" when long.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Snippet {
    pub before: String,
    pub mark: String,
    pub after: String,
    /// Where the link or mention starts in the note's text, in bytes: what
    /// "turn into a link" sends back, so a note changed since the panel was
    /// read (here or on another device) never has other words linked in
    /// place of the ones shown; those are refused instead.
    pub at: usize,
}

/// A note that refers to another, with up to `MAX_SNIPPETS` passages,
/// the boards where an arrow links the two (phase 18, deliverable 4b) and
/// how many links or mentions its text has in all (the arrows are
/// listed apart, in `boards`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Referrer {
    pub note: NoteSummary,
    pub snippets: Vec<Snippet>,
    pub boards: Vec<BoardLink>,
    pub count: usize,
}

/// A board on which an arrow from one note's card to another's links
/// them: its id (to open it) and its title.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BoardLink {
    pub id: String,
    pub title: String,
}

/// The notes that refer to a note, most recently edited first, and how
/// many there are in all (only the first `MAX_REFERRERS` are listed).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Referrers {
    pub notes: Vec<Referrer>,
    pub total: usize,
}

impl Workspace {
    /// The notes outside the trash that link to note `id` (its backlinks),
    /// most recently edited first, each with the passages around its links.
    pub fn linked_references(&self, id: &str) -> Result<Referrers> {
        if !is_note_id(id) {
            return Err(CoreError::Invalid("not a note id".into()));
        }
        let srcs = self.store.links_to(id)?;
        let listed = &srcs[..srcs.len().min(MAX_REFERRERS)];
        let mut bodies = self.bodies(listed)?;
        let link = format!("{LINK_OPEN}{id}]]");
        let title = match self.store.note(id) {
            Ok(row) if row.kind.is_note() => row.title,
            Ok(_) | Err(StoreError::NotFound(_)) => MISSING.to_owned(),
            Err(e) => return Err(e.into()),
        };
        let mark = escape_markup(&title);
        // The boards where an arrow links each referrer here, read once.
        let mut drawn: HashMap<String, Vec<BoardLink>> = HashMap::new();
        for (src, id, title) in self.store.boards_linking_to(id)? {
            drawn.entry(src).or_default().push(BoardLink { id, title });
        }
        let mut notes = Vec::with_capacity(listed.len());
        for src in listed {
            // `links_to` lists only notes the vault holds, so each is there.
            let note = self.store.note(src)?.into();
            let body = bodies.remove(src).unwrap_or_default();
            let found: Vec<Range<usize>> = body
                .match_indices(&link)
                .map(|(at, l)| at..at + l.len())
                .collect();
            let mut r = self.referrer(note, &body, &found, Some(&mark));
            // An arrow drawn between the two notes' cards links them too;
            // it is listed apart, and `count` stays the links in the text.
            r.boards = drawn.remove(src).unwrap_or_default();
            notes.push(r);
        }
        Ok(Referrers {
            notes,
            total: srcs.len(),
        })
    }

    /// The text notes outside the trash that name note `id` by its title
    /// without linking to it there (case aside), most recently edited
    /// first, each with the passages around those words. None for a note
    /// in the trash, or whose title is shorter than three characters.
    pub fn unlinked_mentions(&self, id: &str) -> Result<Referrers> {
        let none = Referrers {
            notes: Vec::new(),
            total: 0,
        };
        let row = match self.store.note(id) {
            Ok(row) => row,
            Err(StoreError::NotFound(_)) => return Ok(none),
            Err(e) => return Err(e.into()),
        };
        let Some(words) = title_words(&row.title) else {
            return Ok(none);
        };
        if !row.kind.is_note() || row.trashed_at.is_some() {
            return Ok(none);
        }
        // Every note the word index finds is read word for word (a batch at
        // a time, so only one batch of texts is held), so the total counts
        // each real mention however many notes name the title, and a note
        // naming it only in code never crowds out one naming it in prose.
        let mut found = Vec::new();
        let candidates = self.store.text_notes_with_phrase(&row.title)?;
        let ids: Vec<String> = candidates.into_iter().filter(|c| c != id).collect();
        for batch in ids.chunks(crate::links::MAX_LOOKUP) {
            for (src, body) in self.bodies(batch)? {
                let at = mention_ranges(&body, &words);
                if !at.is_empty() {
                    found.push((self.store.note(&src)?, at));
                }
            }
        }
        // Most recently edited first, as the linked notes are listed.
        found.sort_by(|a, b| {
            b.0.updated_at
                .cmp(&a.0.updated_at)
                .then_with(|| a.0.id.cmp(&b.0.id))
        });
        let total = found.len();
        found.truncate(MAX_REFERRERS);
        // Only the texts of the notes shown are read again, for passages.
        let shown: Vec<String> = found.iter().map(|(row, _)| row.id.clone()).collect();
        let mut bodies = self.bodies(&shown)?;
        let notes = found
            .into_iter()
            .map(|(row, at)| {
                let body = bodies.remove(&row.id).unwrap_or_default();
                self.referrer(row.into(), &body, &at, None)
            })
            .collect();
        Ok(Referrers { notes, total })
    }

    /// Turns the unlinked mention of note `target` that starts at byte `at`
    /// of text note `src` (a `Snippet::at` from `unlinked_mentions`) into a
    /// link to `target`. The words are replaced by the link, which shows
    /// `target`'s title. Refused when `src` cannot be edited (in the trash,
    /// shared to read only) or no mention starts there any more (the note
    /// changed since the panel was read). Once the link is stored the
    /// change counts as made, even if the note's title or search text
    /// cannot be remade just then (they stay owed and are remade later):
    /// the panel then never reports as failed a link that landed.
    pub fn link_mention(&mut self, src: &str, target: &str, at: usize) -> Result<NoteSummary> {
        if src == target || !is_note_id(target) {
            return Err(CoreError::Invalid("a note cannot be linked there".into()));
        }
        let row = self.store.note(target)?;
        let words = title_words(&row.title)
            .filter(|_| row.kind.is_note() && row.trashed_at.is_none())
            .ok_or_else(|| CoreError::Invalid("that note cannot be linked".into()))?;
        let from_row = self.store.note(src)?;
        if from_row.kind != NoteKind::Doc {
            return Err(CoreError::Invalid("only a text note takes a link".into()));
        }
        if from_row.trashed_at.is_some() {
            return Err(CoreError::ReadOnly("it is in the trash".into()));
        }
        self.ensure_writable(src)?;
        let text = self.doc(src)?.text();
        let at = mention_ranges(&text, &words)
            .into_iter()
            .find(|m| m.start == at)
            .ok_or_else(|| CoreError::NotFound("the mention is no longer there".into()))?;
        // The editor's offsets count UTF-16 units, as `TextEdit` does.
        let from = text[..at.start].encode_utf16().count();
        let edit = TextEdit {
            from,
            to: from + text[at].encode_utf16().count(),
            insert: format!("{LINK_OPEN}{target}]]"),
        };
        let update = self.doc(src)?.apply_edits(&[edit])?;
        Ok(match self.after_change_kept(src, update)? {
            Some(summary) => summary,
            None => self.summary_after_kept(src, from_row.into()),
        })
    }

    /// The text of each of `ids`, by id: the search text kept (read in
    /// batches, so a long list never makes one oversized query), or, when
    /// it is owed (a change was stored but its search text could not be
    /// remade), the search text built afresh from the note as it is, the
    /// way its kind builds it (a board's includes its cards' links), so a
    /// passage's place always matches the note.
    fn bodies(&self, ids: &[String]) -> Result<HashMap<String, String>> {
        let mut out = HashMap::with_capacity(ids.len());
        for batch in ids.chunks(crate::links::MAX_LOOKUP) {
            for (id, _title, body) in self.store.indexed_texts(batch)? {
                out.insert(id, body);
            }
        }
        for id in ids.iter().filter(|id| self.summaries_owed.contains(*id)) {
            let kind = self.store.note(id)?.kind;
            let body = self.index_parts(kind, &self.load_doc(id)?).body;
            out.insert(id.clone(), body);
        }
        Ok(out)
    }

    /// `note` with the passages around the first `MAX_SNIPPETS` of
    /// `found` (byte ranges of `body`, in order). `mark` is what to show
    /// for each (escaped as `titled_links` escapes titles); none shows the
    /// words as written.
    fn referrer(
        &self,
        note: NoteSummary,
        body: &str,
        found: &[Range<usize>],
        mark: Option<&str>,
    ) -> Referrer {
        let all = blocks(body);
        let snippets = found
            .iter()
            .take(MAX_SNIPPETS)
            .map(|at| {
                // The block holding it, so a passage never runs into the
                // next paragraph, item or heading.
                let block = all
                    .iter()
                    .find(|(b, _)| b.contains(&at.start))
                    .map_or(0..body.len(), |(b, _)| b.clone());
                self.snippet(body, block, at.clone(), mark)
            })
            .collect();
        Referrer {
            note,
            snippets,
            boards: Vec::new(),
            count: found.len(),
        }
    }

    /// The passage of `body` around `at`, inside `block`, as plain text:
    /// links titled, markup dropped, lines joined, each side cut to about
    /// `SIDE_CHARS` characters at a word.
    fn snippet(
        &self,
        body: &str,
        block: Range<usize>,
        at: Range<usize>,
        mark: Option<&str>,
    ) -> Snippet {
        // Read a window of the block cut at spaces, so no link is cut in
        // half (a link holds no space) however long the paragraph is.
        let start = edge_before(body, block.start, at.start.saturating_sub(SIDE_BYTES));
        let end = edge_after(body, block.end, at.end + SIDE_BYTES);
        let mut marked = String::with_capacity(end - start + 8);
        marked.push_str(&unmarked(&body[start..at.start]));
        marked.push(MARK_OPEN);
        marked.push_str(&mark.map_or_else(|| unmarked(&body[at.clone()]), str::to_owned));
        marked.push(MARK_CLOSE);
        marked.push_str(&unmarked(&body[at.end..end]));
        let plain = self
            .titled_links(marked)
            .lines()
            .map(plain_line)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let (before, rest) = plain.split_once(MARK_OPEN).unwrap_or((&plain, ""));
        let (mark, after) = rest.split_once(MARK_CLOSE).unwrap_or((rest, ""));
        // The space on each side of the mark stays with its side, so the
        // three read as the text did when shown one after another.
        Snippet {
            before: tail(before),
            mark: mark.trim().to_owned(),
            after: head(after),
            at: at.start,
        }
    }
}

/// The words of `title`, lowercased, to look for in other notes; none
/// when the title is too short (or has no letter or digit) to tell apart
/// from common words.
fn title_words(title: &str) -> Option<Vec<Vec<char>>> {
    let letters = title.chars().filter(|c| c.is_alphanumeric()).count();
    if letters < MIN_TITLE_CHARS {
        return None;
    }
    Some(
        title
            .split_whitespace()
            .map(|w| w.to_lowercase().chars().collect())
            .collect(),
    )
}

/// Where `words` stand in `text` as prose, in order and without overlap:
/// case aside, any run of spaces between them, whole words only, and never
/// inside code, a formula, a link or a web address.
fn mention_ranges(text: &str, words: &[Vec<char>]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    for (block, prose) in blocks(text) {
        if !prose {
            continue;
        }
        let base = block.start;
        // Links and addresses are found in the whole block, before it is
        // cut at code and formulas: a link whose label holds `code` still
        // covers the label's words outside the code.
        let skip = unlinkable(&text[block.clone()]);
        spans(&text[block], &mut |piece, plain| {
            if !plain {
                return;
            }
            let s = &text[base + piece.start..base + piece.end];
            for at in words_in(s, words) {
                let (from, to) = (piece.start + at.start, piece.start + at.end);
                if !skip.iter().any(|k| k.start < to && from < k.end) {
                    out.push(base + from..base + to);
                }
            }
        });
    }
    out
}

/// Where `words` stand in `s`, as whole words, without overlap.
fn words_in(s: &str, words: &[Vec<char>]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut next = 0;
    let mut prev: Option<char> = None;
    for (i, c) in s.char_indices() {
        let starts = i >= next && !prev.is_some_and(is_word_char);
        prev = Some(c);
        if starts && let Some(end) = match_at(s, i, words) {
            out.push(i..end);
            next = end;
        }
    }
    out
}

/// The end of `words` if they stand in `s` from byte `at` (case aside,
/// spaces of any kind and number between them), followed by no letter or
/// digit.
fn match_at(s: &str, at: usize, words: &[Vec<char>]) -> Option<usize> {
    let mut chars = s[at..].char_indices().peekable();
    let mut end = at;
    for (k, word) in words.iter().enumerate() {
        if k > 0 {
            let mut gap = false;
            while chars.next_if(|(_, c)| c.is_whitespace()).is_some() {
                gap = true;
            }
            if !gap {
                return None;
            }
        }
        for &want in word {
            let (i, c) = chars.next()?;
            let mut lower = c.to_lowercase();
            if lower.next() != Some(want) || lower.next().is_some() {
                return None;
            }
            end = at + i + c.len_utf8();
        }
    }
    let ends_word = !s[end..].chars().next().is_some_and(is_word_char);
    ends_word.then_some(end)
}

/// A letter, a digit, an underscore or a combining mark (an accent typed
/// as its own character, as in "e\u{301}"): what a word is made of, so a
/// title never matches only the letters before an accent.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_combining_mark(c)
}

/// The parts of a piece of prose where a mention must not be turned into a
/// link, as byte ranges: a link already there, a Markdown link (`[text](
/// address)`, both parts) and a word that is a web or e-mail address.
fn unlinkable(s: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut rest = 0;
    while let Some(at) = s[rest..].find(LINK_OPEN) {
        let open = rest + at;
        let end = s[open..].find("]]").map_or(s.len(), |e| open + e + 2);
        out.push(open..end);
        rest = end;
    }
    let mut rest = 0;
    while let Some(at) = s[rest..].find("](") {
        let mid = rest + at;
        let open = s[..mid].rfind('[').unwrap_or(mid);
        let close = s[mid..].find(')').map_or(s.len(), |e| mid + e + 1);
        out.push(open..close);
        rest = close.max(mid + 2);
    }
    let mut at = 0;
    for word in s.split_inclusive(char::is_whitespace) {
        let bare = word.trim_end();
        if bare.contains("://") || bare.contains('@') || bare.starts_with("www.") {
            out.push(at..at + bare.len());
        }
        at += word.len();
    }
    out
}

/// `s` without the private-use characters that mark a passage.
fn unmarked(s: &str) -> String {
    s.replace([MARK_OPEN, MARK_CLOSE], "")
}

/// The byte where a window reaching back to `want` starts: `want` moved
/// back to just after a space (never inside a link), or `floor` (the
/// block's start) when there is none.
fn edge_before(body: &str, floor: usize, want: usize) -> usize {
    if want <= floor {
        return floor;
    }
    let mut want = want;
    while !body.is_char_boundary(want) {
        want -= 1;
    }
    body[floor..want]
        .rfind(char::is_whitespace)
        .map_or(floor, |i| floor + i + 1)
}

/// The byte where a window reaching on to `want` ends: `want` moved on to
/// the next space, or `ceiling` (the block's end) when there is none.
fn edge_after(body: &str, ceiling: usize, want: usize) -> usize {
    if want >= ceiling {
        return ceiling;
    }
    let mut want = want;
    while !body.is_char_boundary(want) {
        want += 1;
    }
    body[want..ceiling]
        .find(char::is_whitespace)
        .map_or(ceiling, |i| want + i)
}

/// The last `SIDE_CHARS` characters of `s` or so, from the start of a
/// word, after "…" when cut.
fn tail(s: &str) -> String {
    let n = s.chars().count();
    if n <= SIDE_CHARS {
        return s.to_owned();
    }
    let cut: String = s.chars().skip(n - SIDE_CHARS).collect();
    let word = cut.split_once(' ').map_or(cut.as_str(), |(_, w)| w);
    format!("…{word}")
}

/// The first `SIDE_CHARS` characters of `s` or so, to the end of a word,
/// before "…" when cut.
fn head(s: &str) -> String {
    if s.chars().count() <= SIDE_CHARS {
        return s.to_owned();
    }
    let cut: String = s.chars().take(SIDE_CHARS).collect();
    let word = cut.rsplit_once(' ').map_or(cut.as_str(), |(w, _)| w);
    format!("{word}…")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::ws;
    use crate::links::tests::{many_ids, note, plain_row};
    use crate::trabalho::work_time;

    /// The ids of the notes listed, in order.
    fn ids(found: &Referrers) -> Vec<&str> {
        found.notes.iter().map(|r| r.note.id.as_str()).collect()
    }

    /// Where each `needle` starts in note `id`'s text, in bytes.
    fn positions(w: &Workspace, id: &str, needle: &str) -> Vec<usize> {
        let body = w.load_doc(id).unwrap().text();
        body.match_indices(needle).map(|(at, _)| at).collect()
    }

    /// Where each mention of `target` listed for its first note starts.
    fn mention_starts(w: &Workspace, target: &str) -> Vec<usize> {
        let found = w.unlinked_mentions(target).unwrap();
        found.notes[0].snippets.iter().map(|s| s.at).collect()
    }

    /// Each passage of the first note listed, as "before [mark] after".
    fn passages(found: &Referrers) -> Vec<String> {
        found.notes[0]
            .snippets
            .iter()
            .map(|s| format!("{}[{}]{}", s.before, s.mark, s.after))
            .collect()
    }

    #[test]
    fn a_backlink_shows_the_paragraph_around_the_link() {
        let (_d, mut w) = ws();
        let krebs = note(&mut w, "# Ciclo de Krebs\n");
        let other = note(&mut w, "# Glicólise\n");
        let from = note(
            &mut w,
            &format!(
                "# Aula 3\n\nAntes, **leia** [[qn:{other}]] e depois [[qn:{krebs}]] com calma.\n\
                 Mesmo parágrafo.\n\nOutro parágrafo, longe."
            ),
        );
        let found = w.linked_references(&krebs).unwrap();
        assert_eq!(ids(&found), vec![from.as_str()]);
        assert_eq!((found.total, found.notes[0].count), (1, 1));
        // Links read as titles, markup goes and the next paragraph stays out.
        assert_eq!(
            passages(&found),
            vec!["Antes, leia Glicólise e depois [Ciclo de Krebs] com calma. Mesmo parágrafo."]
        );
        // A link to a note this vault lacks reads as such.
        let gone = "00000000-0000-4000-8000-00000000abcd";
        w.set_note_text(&from, &format!("# Aula\n[[qn:{gone}]] e [[qn:{krebs}]]"))
            .unwrap();
        let found = w.linked_references(&krebs).unwrap();
        assert_eq!(
            passages(&found),
            vec![format!("{MISSING} e [Ciclo de Krebs]")]
        );
    }

    #[test]
    fn a_long_paragraph_is_cut_at_words_and_only_three_passages_show() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Alvo\n");
        let words = "palavra ".repeat(100);
        let link = format!("[[qn:{target}]]");
        let from = note(
            &mut w,
            &format!("# A\n\n{words}{link} {words}\n\n{link}\n\n{link}\n\n{link}"),
        );
        let found = w.linked_references(&target).unwrap();
        let r = &found.notes[0];
        assert_eq!(r.note.id, from);
        assert_eq!(r.count, 4);
        assert_eq!(
            r.snippets.iter().map(|s| s.at).collect::<Vec<_>>(),
            positions(&w, &from, &link)[..3]
        );
        let first = &r.snippets[0];
        assert!(first.before.starts_with("…palavra"), "{}", first.before);
        assert!(first.after.ends_with("palavra…"), "{}", first.after);
        assert!(first.before.chars().count() <= SIDE_CHARS + 1);
        assert!(first.after.chars().count() <= SIDE_CHARS + 1);
        assert_eq!(first.mark, "Alvo");
    }

    #[test]
    fn a_note_in_the_trash_neither_lists_nor_is_mentioned() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Mitocôndria\n");
        let a = note(&mut w, &format!("# A\n[[qn:{target}]]"));
        let b = note(&mut w, "# B\nA mitocôndria produz energia.");
        w.trash_note(&a).unwrap();
        w.trash_note(&b).unwrap();
        assert_eq!(w.linked_references(&target).unwrap().total, 0);
        assert_eq!(w.unlinked_mentions(&target).unwrap().total, 0);
        // And a note in the trash looks for no mentions of itself.
        w.restore_note(&b).unwrap();
        w.trash_note(&target).unwrap();
        assert_eq!(w.unlinked_mentions(&target).unwrap().total, 0);
    }

    #[test]
    fn a_mention_is_the_title_in_prose_as_whole_words() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Ciclo de Krebs\n");
        let from = note(
            &mut w,
            &format!(
                "# Bioquímica\n\nO ciclo de\nKREBS produz ATP. Em código: `ciclo de krebs`.\n\n\
                 ```\nciclo de krebs\n```\n\n$ ciclo de krebs $ e [Ciclo de Krebs](https://x.org) \
                 e https://x.org/ciclo de krebs\n\nCiclo de Krebsiano não; [[qn:{target}]] já é link."
            ),
        );
        let found = w.unlinked_mentions(&target).unwrap();
        assert_eq!(ids(&found), vec![from.as_str()]);
        assert_eq!(found.notes[0].count, 1);
        assert_eq!(
            passages(&found),
            vec!["O [ciclo de KREBS] produz ATP. Em código: ciclo de krebs."]
        );
    }

    #[test]
    fn mentions_keep_accents_and_skip_short_titles_and_the_note_itself() {
        let (_d, mut w) = ws();
        let cell = note(&mut w, "# Célula\nUma célula é a unidade da vida.");
        let with = note(&mut w, "# A\nCada célula se divide.");
        note(&mut w, "# B\nCada celula se divide.");
        let found = w.unlinked_mentions(&cell).unwrap();
        assert_eq!(ids(&found), vec![with.as_str()]);
        let short = note(&mut w, "# pH\n");
        note(&mut w, "# C\nO pH do sangue.");
        assert_eq!(w.unlinked_mentions(&short).unwrap().total, 0);
    }

    #[test]
    fn a_mention_turns_into_a_link_where_it_stands() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Ciclo de Krebs\n");
        // An emoji counts two units in the editor's offsets.
        let from = note(
            &mut w,
            "# Aula\n😀 ciclo de krebs, e de novo Ciclo de Krebs.",
        );
        let starts = mention_starts(&w, &target);
        assert_eq!(starts.len(), 2);
        w.link_mention(&from, &target, starts[1]).unwrap();
        assert_eq!(
            w.read_note(&from).unwrap().body,
            format!("# Aula\n😀 ciclo de krebs, e de novo [[qn:{target}]].")
        );
        let left = w.unlinked_mentions(&target).unwrap();
        assert_eq!(left.notes[0].count, 1);
        assert_eq!(
            ids(&w.linked_references(&target).unwrap()),
            vec![from.as_str()]
        );
        // What is no longer there, or cannot be linked, is refused.
        assert!(matches!(
            w.link_mention(&from, &target, starts[1]),
            Err(CoreError::NotFound(_))
        ));
        assert!(w.link_mention(&from, &from, starts[0]).is_err());
        assert!(w.link_mention(&target, &target, starts[0]).is_err());
        w.trash_note(&from).unwrap();
        assert!(w.link_mention(&from, &target, starts[0]).is_err());
    }

    #[test]
    fn a_mention_read_before_the_note_changed_is_refused_not_moved() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Krebs\n");
        let from = note(&mut w, "# Aula\nUm Krebs aqui.");
        let shown = mention_starts(&w, &target);
        // Another device (or the note's own editor) adds an earlier mention.
        w.set_note_text(&from, "# Aula\nKrebs antes. Um Krebs aqui.")
            .unwrap();
        assert!(matches!(
            w.link_mention(&from, &target, shown[0]),
            Err(CoreError::NotFound(_))
        ));
        assert_eq!(
            w.read_note(&from).unwrap().body,
            "# Aula\nKrebs antes. Um Krebs aqui."
        );
    }

    #[test]
    fn a_link_stored_counts_as_made_even_when_its_search_text_is_owed() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Krebs\n");
        let from = note(&mut w, "# Aula\nKrebs e Krebs.");
        let starts = mention_starts(&w, &target);
        // The search text cannot be remade just now: the change still lands.
        w.fail_summarize = true;
        w.link_mention(&from, &target, starts[0]).unwrap();
        assert!(w.summaries_owed.contains(&from));
        assert_eq!(
            w.load_doc(&from).unwrap().text(),
            format!("# Aula\n[[qn:{target}]] e Krebs.")
        );
        // The panel reads the note itself while its search text is owed,
        // so the place it shows is the place in the text.
        let again = mention_starts(&w, &target);
        assert_eq!(again, positions(&w, &from, "Krebs."));
        w.link_mention(&from, &target, again[0]).unwrap();
    }

    #[test]
    fn a_link_label_with_code_or_an_accent_typed_apart_is_not_a_mention() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Celula\n");
        note(
            &mut w,
            "# A\n[Celula `x` viva](https://x.org) e Celula\u{301} com acento.",
        );
        assert_eq!(w.unlinked_mentions(&target).unwrap().total, 0);
        let plain = note(&mut w, "# B\nUma Celula sem acento.");
        assert_eq!(
            ids(&w.unlinked_mentions(&target).unwrap()),
            vec![plain.as_str()]
        );
    }

    #[test]
    fn every_note_naming_the_title_counts_past_the_first_listed() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Mitocôndria\n");
        // Notes naming it only in code come first by relevance, and must
        // not hide the ones naming it in prose.
        for _ in 0..60 {
            note(&mut w, "# C\n`mitocôndria mitocôndria mitocôndria`");
        }
        for _ in 0..(MAX_REFERRERS + 3) {
            note(
                &mut w,
                "# P\nA mitocôndria respira e muito texto em volta dela.",
            );
        }
        let found = w.unlinked_mentions(&target).unwrap();
        assert_eq!(found.total, MAX_REFERRERS + 3);
        assert_eq!(found.notes.len(), MAX_REFERRERS);
    }

    #[test]
    fn the_marks_a_passage_uses_cannot_come_from_the_note() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Alvo\n");
        note(
            &mut w,
            &format!("# A\nantes \u{E001}x\u{E000} [[qn:{target}]] \u{E000}depois"),
        );
        let found = w.linked_references(&target).unwrap();
        assert_eq!(passages(&found), vec!["antes x [Alvo] depois"]);
    }

    #[test]
    fn the_backlinks_and_mentions_of_a_note_open_quickly_in_a_big_vault() {
        // Ten thousand notes, fifty of which link to one and fifty name
        // it: the phase's measure of done (the panel opens in under 100 ms).
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Muito citada\n");
        let others = many_ids(9_999);
        let filler = "texto comum de uma nota qualquer ".repeat(20);
        w.store
            .transaction(|st| {
                for (i, id) in others.iter().enumerate() {
                    st.put_note(&plain_row(id, i))?;
                    let body = match i % 200 {
                        0 => format!("# Nota {i}\n{filler} [[qn:{target}]] {filler}"),
                        100 => format!("# Nota {i}\n{filler} muito citada {filler}"),
                        _ => format!("# Nota {i}\n{filler}"),
                    };
                    st.index_text(id, &format!("Nota {i}"), &body)?;
                    st.set_links(
                        id,
                        crate::links::FROM_TEXT,
                        &crate::links::link_targets(&body),
                    )?;
                }
                Ok(())
            })
            .unwrap();
        // The work is timed, not the wall clock, so a busy CI runner's
        // queue does not count (crate::trabalho); the bounds stay the same.
        let (linked, took) = work_time(|| w.linked_references(&target).unwrap());
        assert_eq!(linked.total, 50);
        assert!(took.as_millis() < 100, "backlinks took {took:?}");
        let (mentions, took) = work_time(|| w.unlinked_mentions(&target).unwrap());
        assert_eq!(mentions.total, 50);
        assert!(took.as_millis() < 100, "mentions took {took:?}");
    }
}
