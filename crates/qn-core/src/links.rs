//! Links between notes (phase 18, deliverable 1): `[[qn:<id>]]` in a
//! note's text points to another note by its id, never by its title.
//!
//! The link keeps only the id, so renaming the note it points to breaks
//! nothing (the editor always shows the title the vault holds now), and a
//! shared note reveals no title to whoever receives it: on a device that
//! lacks the note, the link reads "a note you don't have".
//!
//! Which note points to which is worked out on this device only, from
//! each note's text whenever it changes, and kept in the encrypted
//! database (`note_links`); the sync server keeps relaying sealed changes
//! and never learns who points to whom.
//!
//! Analogy: a library call number written on an index card. The card says
//! "see shelf 3, book 17", not the book's title, so a book given a new
//! cover is still found, and a reader with another library simply finds
//! no such book on their shelves.

use std::collections::HashSet;
use std::ops::Range;

use qn_store::{NoteKind, NoteRow};

use crate::error::{CoreError, Result};
use crate::workspace::{NoteSummary, Workspace};

/// What opens a link in the text, before the note's id.
pub const LINK_OPEN: &str = "[[qn:";
/// What closes a link in the text.
const LINK_CLOSE: &str = "]]";
/// A note id: a UUID written in lowercase, as `new_id` makes it.
const ID_LEN: usize = 36;
/// At most this many links of one note are indexed (a note with more
/// keeps working; only the extra ones are left out of the index).
pub const MAX_LINKS: usize = 2_000;

/// The ids `text` links to, each once, in the order they first appear.
/// Anything that is not exactly `[[qn:` + a lowercase UUID + `]]` is left
/// alone: a link with a title, spaces or another case was not written by
/// the app and is not a link.
pub fn link_targets(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(LINK_OPEN) {
        let after = &rest[at + LINK_OPEN.len()..];
        if let Some(id) = after.get(..ID_LEN)
            && is_note_id(id)
            && after[ID_LEN..].starts_with(LINK_CLOSE)
        {
            if out.len() >= MAX_LINKS {
                break;
            }
            if seen.insert(id) {
                out.push(id.to_owned());
            }
            rest = &after[ID_LEN + LINK_CLOSE.len()..];
        } else {
            rest = after;
        }
    }
    out
}

/// Whether `s` is a note id as the vault writes them: 8-4-4-4-12
/// lowercase hexadecimal digits. One rule for links and for the board's
/// note cards, kept in `qn-canvas` (which the board runs without this crate).
pub use qn_canvas::card::is_note_id;

/// `text` with every link outside code and math replaced by `title(id)`,
/// or by `missing` when the vault has no such note: what an export and
/// the notes list show in place of the ids. A link written inside code (a
/// fenced block, or an inline span between backticks) or inside a formula
/// (`$ … $`) is part of that code or formula and stays as written, as the
/// preview shows it.
///
/// Inline spans are read as the engine reads them (engine/qd-engine/src/
/// inline.rs): within one block of text, so a span may go on to the next
/// line of a paragraph or list item but never past a blank line, a heading
/// or a table row. Analogy: quotation marks in a paragraph; an unclosed
/// one at the paragraph's end quotes nothing in the next.
pub fn with_titles(text: &str, title: impl Fn(&str) -> Option<String>, missing: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (block, prose) in blocks(text) {
        if !prose {
            out.push_str(&text[block]);
            continue;
        }
        let base = block.start;
        spans(&text[block], &mut |piece, plain| {
            let piece = base + piece.start..base + piece.end;
            if plain {
                titles_in(&text[piece], &title, missing, &mut out);
            } else {
                out.push_str(&text[piece]);
            }
        });
    }
    out
}

/// The blocks of `text` in order, as byte ranges that cover all of it, each
/// with whether it is prose (a line of a fenced code or math block is a
/// block of its own that is not). A paragraph or a list item runs on until
/// a blank line or the next block; a heading or a table row is a block of
/// one line; a blank line goes with the block after it.
pub(crate) fn blocks(text: &str) -> Vec<(Range<usize>, bool)> {
    let mut out = Vec::new();
    let mut fences = crate::fences::Fences::default();
    // The prose block being read: it always ends where the next line starts.
    let mut block = 0..0;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let here = at..at + line.len();
        at = here.end;
        let prose = fences.prose(line);
        let lead = line.trim_start();
        if prose && !lead.is_empty() && !starts_block(lead) {
            block.end = here.end;
            continue;
        }
        if !block.is_empty() {
            out.push((block.clone(), true));
        }
        block = here.end..here.end;
        if !prose {
            out.push((here, false));
        } else if lead.starts_with('#') || lead.starts_with('|') {
            out.push((here, true));
        } else {
            // A blank line, or a list item that starts a block of its own.
            block = here;
        }
    }
    if !block.is_empty() {
        out.push((block, true));
    }
    out
}

/// Whether a line (without its indent) starts a block of its own: a
/// heading, a table row or a list item.
fn starts_block(lead: &str) -> bool {
    if lead.starts_with('#') || lead.starts_with('|') {
        return true;
    }
    if ["- ", "* ", "+ "].iter().any(|m| lead.starts_with(m)) {
        return true;
    }
    let digits = lead.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && (lead[digits..].starts_with(". ") || lead[digits..].starts_with(") "))
}

/// Calls `visit` for the pieces of `text` (one block) in order, as byte
/// ranges that cover all of it, each with whether it is plain prose: an
/// inline code span (a run of backticks up to the next run of the same
/// length) and a formula (`$ … $`) are not. A backslash makes the mark
/// after it a character, and a run or a `$` with no closer is plain text.
pub(crate) fn spans(text: &str, visit: &mut dyn FnMut(Range<usize>, bool)) {
    let b = text.as_bytes();
    // `from` is where the plain text not yet visited starts.
    let (mut i, mut from) = (0, 0);
    while i < b.len() {
        let (span_end, step) = match b[i] {
            b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => (None, 2),
            b'`' => {
                let run = b[i..].iter().take_while(|c| **c == b'`').count();
                let end = closing_run(&text[i + run..], run).map(|close| i + run + close);
                (end, run)
            }
            b'$' => (math_end(text, i), 1),
            _ => (None, 1),
        };
        match span_end {
            Some(end) => {
                if from < i {
                    visit(from..i, true);
                }
                visit(i..end, false);
                i = end;
                from = end;
            }
            None => i += step,
        }
    }
    if from < b.len() {
        visit(from..b.len(), true);
    }
}

/// Where the formula opened by the `$` at `i` ends (just past its closing
/// `$`), if one opens there. As the engine reads it: the `$` starts a word
/// and is followed by a space or a tab; the closing one follows a space or
/// a tab and is followed by a space, a punctuation mark or the end; and a
/// formula with nothing in it is no formula ("custa $5" is money).
fn math_end(s: &str, i: usize) -> Option<usize> {
    let b = s.as_bytes();
    let starts_word = s[..i]
        .chars()
        .next_back()
        .is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '"' | '\'' | '{' | '“'));
    if !starts_word || !matches!(b.get(i + 1), Some(b' ' | b'\t')) {
        return None;
    }
    let mut j = i + 2;
    while j < b.len() {
        let closes = b[j] == b'$'
            && matches!(b[j - 1], b' ' | b'\t')
            && s[j + 1..]
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace() || c.is_ascii_punctuation());
        if closes {
            return (!s[i + 1..j].trim().is_empty()).then_some(j + 1);
        }
        j += 1;
    }
    None
}

/// Where the first run of exactly `n` backticks in `s` ends, if any.
fn closing_run(s: &str, n: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'`' {
            i += 1;
            continue;
        }
        let run = b[i..].iter().take_while(|c| **c == b'`').count();
        if run == n {
            return Some(i + run);
        }
        i += run;
    }
    None
}

/// Writes `text` (no code in it) to `out` with each link titled.
fn titles_in(text: &str, title: &dyn Fn(&str) -> Option<String>, missing: &str, out: &mut String) {
    let mut rest = text;
    while let Some(at) = rest.find(LINK_OPEN) {
        out.push_str(&rest[..at]);
        let after = &rest[at + LINK_OPEN.len()..];
        match after.get(..ID_LEN) {
            Some(id) if is_note_id(id) && after[ID_LEN..].starts_with(LINK_CLOSE) => {
                out.push_str(&title(id).unwrap_or_else(|| missing.to_owned()));
                rest = &after[ID_LEN + LINK_CLOSE.len()..];
            }
            _ => {
                out.push_str(LINK_OPEN);
                rest = after;
            }
        }
    }
    out.push_str(rest);
}

/// `title` with a backslash before each mark Quarkdown reads as markup
/// (emphasis, links, code, calls, headings, lists, math...), so a title
/// such as "*importante*" reads in an export as the words the note list
/// shows, not as emphasis. The engine reads a backslash before any ASCII
/// punctuation as that character (engine/qd-engine/src/inline.rs).
pub(crate) fn escape_markup(title: &str) -> String {
    let mut out = String::with_capacity(title.len() + 8);
    for c in title.chars() {
        if c.is_ascii_punctuation() && !matches!(c, ',' | ';' | ':' | '?' | '\'' | '"' | '%' | '/')
        {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Where the links found in a note's text are kept in the index.
pub(crate) const FROM_TEXT: &str = "text";
/// At most this many ids are looked up in one call (the editor asks for
/// the links it shows).
pub const MAX_LOOKUP: usize = 500;
/// What an export shows for a link to a note this device does not have.
pub(crate) const MISSING: &str = "nota indisponível";
/// Meta key set once the links of notes stored before phase 18 were indexed.
const BACKFILLED: &str = "links_backfilled";
/// How many notes' texts are read from the index at a time by the backfill.
const BACKFILL_BATCH: usize = 500;

/// A title as the `[[` menu compares it: lowercase, spaces collapsed.
fn title_key(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl Workspace {
    /// The notes among `ids` this vault holds as notes (in or out of the
    /// trash), each with its current title, in the order asked. An id it
    /// does not hold (a note shared with us links to one of the sender's),
    /// or that is a conversation or a memory, is left out: the editor shows
    /// it as a note you don't have. A database that cannot be read is an
    /// error, never "a note you don't have".
    pub fn link_titles(&self, ids: &[String]) -> Result<Vec<NoteSummary>> {
        if ids.len() > MAX_LOOKUP {
            return Err(CoreError::Invalid("too many notes asked at once".into()));
        }
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if !is_note_id(id) {
                continue;
            }
            match self.store.note(id) {
                Ok(row) if row.kind.is_note() => out.push(row.into()),
                Ok(_) | Err(qn_store::StoreError::NotFound(_)) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(out)
    }

    /// The note outside the trash titled `title` (case and runs of spaces
    /// aside), other than the note `except`, when there is one. The `[[`
    /// menu offers it in place of "create a note", however far down the
    /// ranked search puts it, so a second note with the same title is never
    /// made by mistake.
    pub fn note_titled(&self, title: &str, except: &str) -> Result<Option<NoteSummary>> {
        let wanted = title_key(title);
        if wanted.is_empty() {
            return Ok(None);
        }
        Ok(self
            .store
            .notes(None)?
            .into_iter()
            .find(|row| row.id != except && title_key(&row.title) == wanted)
            .map(Into::into))
    }

    /// A new text note titled `title`, for a `[[` link typed in the note
    /// `from` to a note that does not exist yet. It goes in `from`'s folder
    /// (the top level when `from` is in the trash or unknown), where the
    /// person was writing. The title is one line, trimmed and cut to 120
    /// characters; an empty one is refused. Made in full on this device
    /// before the manifest lists it, so a failure leaves nothing.
    pub fn create_linked_note(&mut self, from: &str, title: &str) -> Result<NoteSummary> {
        let title: String = title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(120)
            .collect();
        if title.is_empty() {
            return Err(CoreError::Invalid("a linked note needs a title".into()));
        }
        let folder = match self.store.note(from) {
            Ok(row) if row.trashed_at.is_none() => row.folder_id,
            _ => None,
        };
        let row = self.make_note(folder.as_deref(), NoteKind::Doc)?;
        let made = self
            .set_note_text(&row.id, &format!("# {title}\n\n"))
            .and_then(|summary| self.mirror_note(&row.id).map(|()| summary));
        if made.is_err() {
            self.drop_unlisted(&row.id);
        }
        made
    }

    /// `text` with each link written as the title of the note it points to
    /// (in or out of the trash), or as "nota indisponível". The text is
    /// read again as Quarkdown, by a manuscript's exports (PDF, Word, word
    /// counts) and by the notes list's title and excerpt, so each title is
    /// escaped: its characters stay characters ("*importante*", ".csv")
    /// and never become emphasis or a call.
    pub(crate) fn titled_links(&self, text: String) -> String {
        if !text.contains(LINK_OPEN) {
            return text;
        }
        let title = |id: &str| {
            self.store
                .note(id)
                .ok()
                .filter(|row| row.kind.is_note())
                .map(|row| escape_markup(&row.title))
        };
        with_titles(&text, title, MISSING)
    }

    /// The title note `row` goes by in an invite: worked out from its own
    /// document with every link read as "nota indisponível", never as the
    /// title of the note it points to, which the person invited may not be
    /// given (the list here shows the linked titles; see
    /// `Workspace::summarize`). Read from the document itself, not from the
    /// search text or the stored title, so a note whose index or title was
    /// not rewritten after a change still never hands out a linked title.
    /// The person's device writes the titles of the notes it has once the
    /// text arrives.
    pub(crate) fn share_title(&self, row: &NoteRow) -> Result<String> {
        if row.kind != NoteKind::Doc {
            return Ok(row.title.clone());
        }
        let body = match self.docs.get(&row.id) {
            Some(doc) => doc.text(),
            None => self.load_doc(&row.id)?.text(),
        };
        Ok(crate::workspace::title_and_excerpt(&with_titles(&body, |_| None, MISSING)).0)
    }

    /// Indexes the links of every note stored before links existed, once,
    /// from the search text already kept (no note is opened). A note whose
    /// links cannot be written now is done by its next change.
    pub(crate) fn backfill_links(&mut self) -> Result<()> {
        if self.store.meta(BACKFILLED)?.is_some() {
            return Ok(());
        }
        let ids = self.store.all_note_ids()?;
        for batch in ids.chunks(BACKFILL_BATCH) {
            let texts = self.store.indexed_texts(batch)?;
            self.store.transaction(|st| {
                for (id, _, body) in &texts {
                    st.set_links(id, FROM_TEXT, &link_targets(body))?;
                }
                Ok(())
            })?;
        }
        self.store.set_meta(BACKFILLED, b"1")?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const A: &str = "3f2a0c1e-5b6d-4e7f-8a9b-0c1d2e3f4a5b";
    const B: &str = "00000000-0000-4000-8000-000000000001";

    #[test]
    fn finds_each_link_once_in_order() {
        let text = format!("veja [[qn:{B}]] e [[qn:{A}]], de novo [[qn:{B}]]");
        assert_eq!(link_targets(&text), vec![B.to_owned(), A.to_owned()]);
    }

    #[test]
    fn leaves_alone_what_the_app_did_not_write() {
        let upper = A.to_uppercase();
        for text in [
            format!("[[qn:{upper}]]"),
            format!("[[qn:{A}|Título]]"),
            format!("[[qn: {A}]]"),
            format!("[[qn:{A}]"),
            format!("[[{A}]]"),
            "[[qn:3f2a0c1e-5b6d-4e7f-8a9b-0c1d2e3f4a5]]".into(),
            "[[qn:3f2a0c1e_5b6d-4e7f-8a9b-0c1d2e3f4a5b]]".into(),
            "[[Uma nota]]".into(),
            "[[qn:".into(),
        ] {
            assert!(link_targets(&text).is_empty(), "{text}");
        }
    }

    #[test]
    fn a_broken_link_does_not_hide_the_next() {
        let text = format!("[[qn:[[qn:{A}]]");
        assert_eq!(link_targets(&text), vec![A.to_owned()]);
        // Multibyte text right after the opening is not cut mid-character.
        assert!(link_targets("[[qn:ééééééééééééééééééééééé]]").is_empty());
    }

    #[test]
    fn stops_at_the_limit() {
        let text: String = (0..MAX_LINKS + 5)
            .map(|i| format!("[[qn:00000000-0000-4000-8000-{i:012x}]]"))
            .collect();
        assert_eq!(link_targets(&text).len(), MAX_LINKS);
    }

    #[test]
    fn writes_titles_in_place_of_links() {
        let text = format!("ver [[qn:{A}]], [[qn:{B}]] e [[qn:x]]");
        let title = |id: &str| (id == A).then(|| "Sepse".to_owned());
        assert_eq!(
            with_titles(&text, title, "nota ausente"),
            "ver Sepse, nota ausente e [[qn:x]]"
        );
        assert_eq!(with_titles("sem links", title, "?"), "sem links");
    }

    use crate::library::tests::ws;

    /// A text note holding `text`; gives its id (also used by the
    /// backlinks tests).
    pub(crate) fn note(w: &mut Workspace, text: &str) -> String {
        let id = w.create_note(None, NoteKind::Doc).unwrap().id;
        w.set_note_text(&id, text).unwrap();
        id
    }

    /// `n` made-up note ids in a fixed order, for big vaults filled straight
    /// into the store (also used by the backlinks and graph tests).
    pub(crate) fn many_ids(n: usize) -> Vec<String> {
        (0..n)
            .map(|i| format!("00000000-0000-4000-8000-{i:012x}"))
            .collect()
    }

    /// A plain text note row titled "Nota `i`", edited at time `i`, for
    /// vaults filled straight into the store.
    pub(crate) fn plain_row(id: &str, i: usize) -> qn_store::NoteRow {
        qn_store::NoteRow {
            id: id.into(),
            folder_id: None,
            kind: NoteKind::Doc,
            title: format!("Nota {i}"),
            excerpt: String::new(),
            pinned: false,
            created_at: i as i64,
            updated_at: i as i64,
            trashed_at: None,
            key_version: 1,
        }
    }

    /// The notes that link to `id`, as the references panel lists them.
    fn backlinks(w: &Workspace, id: &str) -> Vec<NoteSummary> {
        let found = w.linked_references(id).unwrap();
        found.notes.into_iter().map(|r| r.note).collect()
    }

    /// The ids of `notes`, in order.
    fn ids(notes: Vec<NoteSummary>) -> Vec<String> {
        notes.into_iter().map(|n| n.id).collect()
    }

    #[test]
    fn renaming_a_note_keeps_the_links_to_it() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Sepse\n");
        let from = note(&mut w, &format!("# Plantão\nver [[qn:{target}]]"));
        w.set_note_text(&target, "# Choque séptico\n").unwrap();
        assert_eq!(ids(backlinks(&w, &target)), vec![from.clone()]);
        let found = w.link_titles(std::slice::from_ref(&target)).unwrap();
        assert_eq!(found[0].title, "Choque séptico");
        // The linking note's text still holds only the id.
        let body = w.read_note(&from).unwrap().body;
        assert!(body.contains(&format!("[[qn:{target}]]")) && !body.contains("Sepse"));
    }

    #[test]
    fn the_notes_list_shows_a_linked_title_not_an_id() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Método\n");
        let src = note(
            &mut w,
            &format!(
                "# Sobre {LINK_OPEN}{target}{LINK_CLOSE}\nVer {LINK_OPEN}{target}{LINK_CLOSE}."
            ),
        );
        let row = w
            .notes(None)
            .unwrap()
            .into_iter()
            .find(|n| n.id == src)
            .unwrap();
        assert_eq!(row.title, "Sobre Método");
        assert_eq!(row.excerpt, "Ver Método.");
        // The search text keeps the id: the link is still indexed.
        assert_eq!(ids(backlinks(&w, &target)), vec![src.clone()]);

        // Renaming the target writes its new title in the note linking to
        // it, which keeps its place in the list (it was not edited).
        let before = w.store.note(&src).unwrap();
        w.set_note_text(&target, "# Métodos mistos\n").unwrap();
        let after = w.store.note(&src).unwrap();
        assert_eq!(after.title, "Sobre Métodos mistos");
        assert_eq!(after.excerpt, "Ver Métodos mistos.");
        assert_eq!(after.updated_at, before.updated_at);
        assert_eq!(backlinks(&w, &target)[0].title, "Sobre Métodos mistos");
        // Only one step: the target's own list title is its own.
        assert_eq!(w.store.note(&target).unwrap().title, "Métodos mistos");
    }

    #[test]
    fn a_linking_note_that_cannot_be_rewritten_stays_as_it_was() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Método\n");
        let src = note(&mut w, &format!("# Plano\nVer [[qn:{target}]] amanhã."));
        // Its links cannot be written now: the rewrite after the rename
        // fails half way, after the row and the search entry.
        w.store
            .run_sql_for_tests(&format!(
                "CREATE TEMP TRIGGER fail_links BEFORE INSERT ON note_links \
                 WHEN NEW.src = '{src}' BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;"
            ))
            .unwrap();
        w.set_note_text(&target, "# Métodos mistos\n").unwrap();
        // The rename is kept; the linking note keeps its old row, its
        // search entry and its links, all of one piece.
        assert_eq!(w.store.note(&target).unwrap().title, "Métodos mistos");
        assert_eq!(w.store.note(&src).unwrap().excerpt, "Ver Método amanhã.");
        assert!(w.search("amanhã").unwrap().iter().any(|h| h.note.id == src));
        assert_eq!(w.store.links_to(&target).unwrap(), vec![src.clone()]);
        // Its next change writes it whole.
        w.store
            .run_sql_for_tests("DROP TRIGGER fail_links")
            .unwrap();
        w.set_note_text(&src, &format!("# Plano\nVer [[qn:{target}]] hoje."))
            .unwrap();
        assert_eq!(
            w.store.note(&src).unwrap().excerpt,
            "Ver Métodos mistos hoje."
        );
    }

    #[test]
    fn a_title_is_found_however_it_is_spaced_or_cased() {
        let (_d, mut w) = ws();
        let a = note(&mut w, "# Revisão  Sistemática\n");
        let found =
            |w: &Workspace, t: &str, except: &str| w.note_titled(t, except).unwrap().map(|n| n.id);
        assert_eq!(found(&w, " revisão sistemática ", ""), Some(a.clone()));
        // The open note is never its own match, nor is a note in the trash.
        assert_eq!(found(&w, "Revisão Sistemática", &a), None);
        w.trash_note(&a).unwrap();
        assert_eq!(found(&w, "Revisão Sistemática", ""), None);
        assert_eq!(found(&w, "   ", ""), None);
    }

    #[test]
    fn an_invite_never_carries_a_linked_title() {
        let (_d, mut w) = ws();
        let private = note(&mut w, "# Diagnóstico reservado\n");
        let src = note(
            &mut w,
            &format!("# Sobre {LINK_OPEN}{private}{LINK_CLOSE}\ntexto"),
        );
        let row = w.store.note(&src).unwrap();
        // The list here reads the title; the invite reads none.
        assert_eq!(row.title, "Sobre Diagnóstico reservado");
        assert_eq!(w.share_title(&row).unwrap(), format!("Sobre {MISSING}"));
        // A note without links goes by its title as it is.
        let plain = w.store.note(&private).unwrap();
        assert_eq!(w.share_title(&plain).unwrap(), "Diagnóstico reservado");
    }

    #[test]
    fn an_invite_reads_the_note_itself_when_its_index_is_gone() {
        let (_d, mut w) = ws();
        let private = note(&mut w, "# Diagnóstico reservado\n");
        let src = note(
            &mut w,
            &format!("# Sobre {LINK_OPEN}{private}{LINK_CLOSE}\ntexto"),
        );
        // A write that never reached the search text, and a stored title
        // that still names the linked note: neither is what the invite
        // reads, from this device's memory or from the disk.
        w.store.unindex(&src).unwrap();
        let mut row = w.store.note(&src).unwrap();
        row.title = "Sobre Diagnóstico reservado".into();
        w.store.put_note(&row).unwrap();
        assert_eq!(w.share_title(&row).unwrap(), format!("Sobre {MISSING}"));
        w.docs.clear();
        assert_eq!(w.share_title(&row).unwrap(), format!("Sobre {MISSING}"));
    }

    #[test]
    fn a_link_written_on_a_board_card_counts_too() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Alvo\n");
        let board = w.create_note(None, NoteKind::Canvas).unwrap().id;
        let text = format!("Ver {}{target}{}", LINK_OPEN, LINK_CLOSE);
        let json = serde_json::json!({ "type": "text", "text": text, "x": 0, "y": 0 }).to_string();
        w.canvas_put_with_text(&board, "el-1", &json, Some(&text))
            .unwrap();
        assert_eq!(ids(backlinks(&w, &target)), vec![board]);
    }

    /// A note card as the board writes it: a rectangle carrying the note's
    /// id in `customData.qnNote`, at `(x, y)`.
    fn card(note: &str, x: f64, y: f64) -> String {
        serde_json::json!({
            "type": "rectangle", "x": x, "y": y, "width": 240, "height": 160,
            "customData": { "qnNote": note },
        })
        .to_string()
    }

    #[test]
    fn a_note_pinned_as_a_card_links_the_board_to_it_without_naming_the_board() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Ciclo de Krebs\nresumo");
        let other = note(&mut w, "# Glicólise\n");
        let board = w.create_note(None, NoteKind::Canvas).unwrap().id;
        let title =
            serde_json::json!({ "type": "text", "text": "Metabolismo", "x": 500, "y": 900 });
        let puts = vec![
            // The card sits above the board's only text, and still the
            // text names the board.
            ("c1".to_owned(), card(&target, 0.0, 0.0)),
            ("c2".to_owned(), card(&target, 300.0, 0.0)),
            ("c3".to_owned(), card(&other, 0.0, 300.0)),
            ("t".to_owned(), title.to_string()),
        ];
        let summary = w.canvas_apply(&board, &puts, &[]).unwrap();
        assert_eq!(summary.title, "Metabolismo");
        assert_eq!(ids(backlinks(&w, &target)), vec![board.clone()]);
        assert_eq!(ids(backlinks(&w, &other)), vec![board.clone()]);
        // The same note twice is one link, and the passage shows its title.
        let refs = w.linked_references(&target).unwrap();
        assert_eq!(refs.notes[0].count, 1);
        assert_eq!(refs.notes[0].snippets[0].mark, "Ciclo de Krebs");
        // The graph draws the board beside the note.
        let near = w.note_graph(&target, 1).unwrap().lay_out();
        assert!(near.nodes.iter().any(|n| n.id == board));
        // Taking the card off unlinks the board from that note only.
        w.canvas_apply(&board, &[], &["c3".to_owned()]).unwrap();
        assert!(backlinks(&w, &other).is_empty());
        assert_eq!(ids(backlinks(&w, &target)), vec![board]);
    }

    #[test]
    fn a_board_whose_search_text_is_owed_still_shows_its_card_in_the_references() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Ciclo de Krebs\nresumo");
        let board = w.create_note(None, NoteKind::Canvas).unwrap().id;
        w.canvas_apply(&board, &[("c1".to_owned(), card(&target, 0.0, 0.0))], &[])
            .unwrap();
        // A later change lands while the search text cannot be remade.
        w.fail_summarize = true;
        let title = serde_json::json!({ "type": "text", "text": "Metabolismo", "x": 0, "y": 400 });
        let _ = w.canvas_apply(&board, &[("t".to_owned(), title.to_string())], &[]);
        assert!(w.summaries_owed.contains(&board));
        // The panel builds the board's text as the index does: the card's
        // link is still there, with its passage.
        let refs = w.linked_references(&target).unwrap();
        let found: Vec<&str> = refs.notes.iter().map(|r| r.note.id.as_str()).collect();
        assert_eq!(found, vec![board.as_str()]);
        assert_eq!(refs.notes[0].count, 1);
        assert_eq!(refs.notes[0].snippets[0].mark, "Ciclo de Krebs");
    }

    #[test]
    fn only_a_live_box_with_a_note_id_is_a_card() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Alvo\n");
        let board = w.create_note(None, NoteKind::Canvas).unwrap().id;
        let mut deleted: serde_json::Value =
            serde_json::from_str(&card(&target, 0.0, 0.0)).unwrap();
        deleted["isDeleted"] = true.into();
        let mut ellipse: serde_json::Value =
            serde_json::from_str(&card(&target, 0.0, 0.0)).unwrap();
        ellipse["type"] = "ellipse".into();
        let puts = vec![
            ("a".to_owned(), deleted.to_string()),
            ("b".to_owned(), ellipse.to_string()),
            ("c".to_owned(), card(&target.to_uppercase(), 0.0, 0.0)),
            ("d".to_owned(), card("Alvo]] [[qn:x", 0.0, 0.0)),
        ];
        let summary = w.canvas_apply(&board, &puts, &[]).unwrap();
        assert!(backlinks(&w, &target).is_empty());
        assert!(w.store.links_to(&target.to_uppercase()).unwrap().is_empty());
        // Nothing a card holds ever names the board.
        assert_eq!(summary.title, "");
    }

    /// An arrow as the board writes it, its start held to element
    /// `from` and its end to element `to`, with the heads given.
    fn arrow(from: &str, to: &str, start_head: bool, end_head: bool) -> String {
        let head = |on: bool| {
            if on {
                "arrow".into()
            } else {
                serde_json::Value::Null
            }
        };
        serde_json::json!({
            "type": "arrow", "x": 0, "y": 0, "points": [[0, 0], [100, 0]],
            "startBinding": { "elementId": from, "focus": 0, "gap": 6 },
            "endBinding": { "elementId": to, "focus": 0, "gap": 6 },
            "startArrowhead": head(start_head), "endArrowhead": head(end_head),
        })
        .to_string()
    }

    #[test]
    fn an_arrow_between_two_cards_links_their_notes_the_way_it_points() {
        let (_d, mut w) = ws();
        let a = note(
            &mut w,
            "# Hipótese
",
        );
        let b = note(
            &mut w,
            "# Resultado
",
        );
        let board = w.create_note(None, NoteKind::Canvas).unwrap().id;
        let title = serde_json::json!({ "type": "text", "text": "Mapa", "x": 0, "y": -100 });
        let puts = vec![
            ("ca".to_owned(), card(&a, 0.0, 0.0)),
            ("cb".to_owned(), card(&b, 600.0, 0.0)),
            ("ar".to_owned(), arrow("ca", "cb", false, true)),
            ("t".to_owned(), title.to_string()),
        ];
        w.canvas_apply(&board, &puts, &[]).unwrap();
        // A points to B: B's references list A, through the board.
        let refs = w.linked_references(&b).unwrap();
        let a_ref = refs.notes.iter().find(|r| r.note.id == a).unwrap();
        assert!(a_ref.snippets.is_empty());
        // The arrow is listed apart; the count is of the text alone.
        assert_eq!(a_ref.count, 0);
        assert_eq!(a_ref.boards.len(), 1);
        assert_eq!(
            (a_ref.boards[0].id.as_str(), a_ref.boards[0].title.as_str()),
            (board.as_str(), "Mapa")
        );
        // And not the other way round: A's references hold only the board.
        assert_eq!(ids(backlinks(&w, &a)), vec![board.clone()]);
        // The graph draws the line between the two notes.
        assert!(
            w.store
                .note_link_pairs()
                .unwrap()
                .contains(&(a.clone(), b.clone()))
        );
        // A head at the start only turns it round; both heads link each way.
        w.canvas_apply(
            &board,
            &[("ar".to_owned(), arrow("ca", "cb", true, false))],
            &[],
        )
        .unwrap();
        assert!(!ids(backlinks(&w, &b)).contains(&a));
        assert!(ids(backlinks(&w, &a)).contains(&b));
        w.canvas_apply(
            &board,
            &[("ar".to_owned(), arrow("ca", "cb", true, true))],
            &[],
        )
        .unwrap();
        assert!(ids(backlinks(&w, &a)).contains(&b) && ids(backlinks(&w, &b)).contains(&a));
        // The board in the trash takes its arrows' links with it; back, they
        // return; erased, they are gone for good.
        w.trash_note(&board).unwrap();
        assert!(backlinks(&w, &b).is_empty());
        assert!(w.store.note_link_pairs().unwrap().is_empty());
        w.restore_note(&board).unwrap();
        assert!(ids(backlinks(&w, &b)).contains(&a));
        w.trash_note(&board).unwrap();
        w.purge_note(&board).unwrap();
        assert!(w.store.boards_linking_to(&b).unwrap().is_empty());
    }

    #[test]
    fn only_an_arrow_held_at_both_ends_to_two_live_cards_links() {
        let (_d, mut w) = ws();
        let a = note(
            &mut w, "# A
",
        );
        let b = note(
            &mut w, "# B
",
        );
        let board = w.create_note(None, NoteKind::Canvas).unwrap().id;
        let mut gone: serde_json::Value = serde_json::from_str(&card(&b, 0.0, 0.0)).unwrap();
        gone["isDeleted"] = true.into();
        let mut loose: serde_json::Value =
            serde_json::from_str(&arrow("ca", "cb", false, true)).unwrap();
        loose["endBinding"] = serde_json::Value::Null;
        let plain = serde_json::json!({ "type": "rectangle", "x": 0, "y": 0 });
        let puts = vec![
            ("ca".to_owned(), card(&a, 0.0, 0.0)),
            ("ca2".to_owned(), card(&a, 0.0, 300.0)),
            ("cb".to_owned(), gone.to_string()),
            ("r".to_owned(), plain.to_string()),
            // To a deleted card, to a plain box, held at one end only, and
            // between two cards of the same note: none of them links.
            ("x1".to_owned(), arrow("ca", "cb", false, true)),
            ("x2".to_owned(), arrow("ca", "r", false, true)),
            ("x3".to_owned(), loose.to_string()),
            ("x4".to_owned(), arrow("ca", "ca2", false, true)),
        ];
        w.canvas_apply(&board, &puts, &[]).unwrap();
        assert!(
            w.store
                .note_link_pairs()
                .unwrap()
                .iter()
                .all(|(s, d)| s == &board || d == &board)
        );
        assert!(!ids(backlinks(&w, &b)).contains(&a));
        assert!(!ids(backlinks(&w, &a)).contains(&a));
    }

    #[test]
    fn the_index_follows_the_text_and_the_trash() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Alvo\n");
        let a = note(&mut w, &format!("# A\n[[qn:{target}]]"));
        let b = note(&mut w, &format!("# B\n[[qn:{target}]] e [[qn:{target}]]"));
        let mut both = ids(backlinks(&w, &target));
        both.sort();
        let mut want = vec![a.clone(), b.clone()];
        want.sort();
        assert_eq!(both, want);
        // The link taken out of the text leaves the index.
        w.set_note_text(&a, "# A\nsem link").unwrap();
        assert_eq!(ids(backlinks(&w, &target)), vec![b.clone()]);
        // A note in the trash no longer counts; brought back, it does again.
        w.trash_note(&b).unwrap();
        assert!(backlinks(&w, &target).is_empty());
        w.restore_note(&b).unwrap();
        assert_eq!(ids(backlinks(&w, &target)), vec![b.clone()]);
        // Erased for good, its rows go with it.
        w.trash_note(&b).unwrap();
        w.purge_note(&b).unwrap();
        assert!(w.store.links_to(&target).unwrap().is_empty());
    }

    #[test]
    fn a_link_to_a_note_you_dont_have_shows_no_title() {
        let (_d, mut theirs) = ws();
        let (_e, mut mine) = ws();
        let private = note(&mut theirs, "# Diário do orientador\n");
        let shared = note(&mut mine, &format!("# Tese\n[[qn:{private}]]"));
        assert!(
            mine.link_titles(std::slice::from_ref(&private))
                .unwrap()
                .is_empty()
        );
        // The text says nothing of the title; the index still knows the id.
        assert!(!mine.read_note(&shared).unwrap().body.contains("Diário"));
        assert_eq!(mine.store.links_to(&private).unwrap(), vec![shared]);
        assert_eq!(
            mine.titled_links(format!("ver [[qn:{private}]]")),
            "ver nota indisponível"
        );
    }

    #[test]
    fn only_notes_are_looked_up_and_only_so_many() {
        let (_d, mut w) = ws();
        let fact = w.remember("Prefiro artigos de revisão").unwrap();
        let text = note(&mut w, "# Texto\n");
        let asked = vec![fact.id.clone(), text.clone(), "não-é-id".into()];
        assert_eq!(ids(w.link_titles(&asked).unwrap()), vec![text]);
        let many = vec![fact.id; MAX_LOOKUP + 1];
        assert!(w.link_titles(&many).is_err());
    }

    #[test]
    fn a_link_to_a_title_that_does_not_exist_makes_the_note() {
        let (_d, mut w) = ws();
        let folder = w.create_folder("Tese", None).unwrap().id;
        let from = w.create_note(Some(&folder), NoteKind::Doc).unwrap().id;
        let made = w.create_linked_note(&from, "  Novo\n  conceito  ").unwrap();
        assert_eq!(made.title, "Novo conceito");
        // It lands beside the note the link was typed in.
        assert_eq!(made.folder_id.as_deref(), Some(folder.as_str()));
        assert!(ids(w.notes(None).unwrap()).contains(&made.id));
        assert_eq!(w.read_note(&made.id).unwrap().body, "# Novo conceito\n\n");
        assert!(w.create_linked_note(&from, " \n ").is_err());
        let long = "x".repeat(300);
        assert_eq!(
            w.create_linked_note("não-existe", &long)
                .unwrap()
                .title
                .chars()
                .count(),
            120
        );
    }

    #[test]
    fn notes_stored_before_links_are_indexed_once_on_open() {
        let (dir, mut w) = ws();
        let target = note(&mut w, "# Alvo\n");
        let from = note(&mut w, &format!("# De\n[[qn:{target}]]"));
        // As an older version left it: no rows, no mark.
        w.store.set_links(&from, FROM_TEXT, &[]).unwrap();
        w.store.delete_meta(BACKFILLED).unwrap();
        drop(w);
        let w = Workspace::unlock(dir.path(), "senha-de-teste-longa").unwrap();
        assert_eq!(ids(backlinks(&w, &target)), vec![from]);
        assert!(w.store.meta(BACKFILLED).unwrap().is_some());
    }

    #[test]
    fn manuscript_exports_read_titles_in_place_of_links() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Método\n");
        let section = note(&mut w, &format!("# Introdução\nComo em [[qn:{target}]]."));
        let (_, _, text) = w.section_note(&section);
        assert_eq!(text.unwrap(), "# Introdução\nComo em Método.");
    }

    #[test]
    fn an_exported_title_stays_words_and_code_keeps_its_link() {
        let (_d, mut w) = ws();
        // A title with marks Quarkdown reads as markup: the export escapes
        // them, so it reads as the words the notes list shows.
        let target = note(&mut w, "# *importante* [ver]\n");
        let link = format!("{LINK_OPEN}{target}{LINK_CLOSE}");
        let section = note(
            &mut w,
            &format!("# Seção\nComo em {link}, escrito `{link}`.\n```\n{link}\n```\n"),
        );
        let (_, _, text) = w.section_note(&section);
        assert_eq!(
            text.unwrap(),
            format!(
                "# Seção\nComo em \\*importante\\* \\[ver\\], escrito `{link}`.\n```\n{link}\n```\n"
            )
        );
        // The notes list reads the title's own characters, never markup.
        let listed = note(&mut w, &format!("# Lista\n{link} e `{link}`\n"));
        let row = w.store.note(&listed).unwrap();
        assert_eq!(row.excerpt, format!("*importante* [ver] e {link}"));
    }

    #[test]
    fn a_linked_title_that_looks_like_markup_stays_in_the_excerpt() {
        let (_d, mut w) = ws();
        // A title opening with a dot would read as a block call, and its
        // line would leave the excerpt; escaped, it stays as written.
        let target = note(&mut w, "# .csv\n");
        let source = note(&mut w, &format!("# Origem\n[[qn:{target}]]\n"));
        let row = w.store.note(&source).unwrap();
        assert_eq!(row.title, "Origem");
        assert_eq!(row.excerpt, ".csv");
        // A link in the title line reads as the title it points to.
        let titled = note(&mut w, &format!("# [[qn:{target}]]\n"));
        assert_eq!(w.store.note(&titled).unwrap().title, ".csv");
    }

    #[test]
    fn a_formula_keeps_its_link_and_the_prose_around_it_is_titled() {
        let title = |_: &str| Some("T".to_owned());
        let l = format!("{LINK_OPEN}{A}{LINK_CLOSE}");
        assert_eq!(
            with_titles(&format!("{l} e $ x + {l} $, {l}"), title, "?"),
            format!("T e $ x + {l} $, T")
        );
        // Money is no formula, nor is an escaped dollar or an empty one.
        assert_eq!(
            with_titles(&format!("custa $5 {l} e $6"), title, "?"),
            "custa $5 T e $6"
        );
        assert_eq!(with_titles(&format!("\\$ {l} $"), title, "?"), "\\$ T $");
        assert_eq!(with_titles(&format!("$ $ {l}"), title, "?"), "$ $ T");
        // A formula goes on to the next line of its paragraph, never past
        // a blank line or into a heading.
        assert_eq!(
            with_titles(&format!("a $ x\n{l} $\n\n$ {l}\n# {l} $"), title, "?"),
            format!("a $ x\n{l} $\n\n$ T\n# T $")
        );
        // An escaped backtick opens no code span.
        assert_eq!(with_titles(&format!("\\` {l} `"), title, "?"), "\\` T `");
    }

    #[test]
    fn code_keeps_links_as_written() {
        let title = |_: &str| Some("T".to_owned());
        let l = format!("{LINK_OPEN}{A}{LINK_CLOSE}");
        // Inline spans close only at a run of their own length; a run with
        // no closer is plain text, and so is what follows it.
        assert_eq!(
            with_titles(&format!("``a ` {l}`` {l}"), title, "?"),
            format!("``a ` {l}`` T")
        );
        assert_eq!(with_titles(&format!("` {l}"), title, "?"), "` T");
        // A fenced block (here a tilde one) is code to its own closer.
        assert_eq!(
            with_titles(&format!("{l}\n~~~\n{l}\n```\n{l}\n~~~\n{l}"), title, "?"),
            format!("T\n~~~\n{l}\n```\n{l}\n~~~\nT")
        );
    }
}
