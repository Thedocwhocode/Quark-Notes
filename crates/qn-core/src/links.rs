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
/// lowercase hexadecimal digits.
pub fn is_note_id(s: &str) -> bool {
    s.len() == ID_LEN
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        })
}

/// `text` with every link outside code replaced by `title(id)`, or by
/// `missing` when the vault has no such note: what an export and the
/// notes list show in place of the ids. A link written inside code (a
/// fenced block, or an inline span between backticks on one line) is an
/// example of the syntax and stays as written, as the preview shows it.
pub fn with_titles(text: &str, title: impl Fn(&str) -> Option<String>, missing: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fences = crate::fences::Fences::default();
    for line in text.split_inclusive('\n') {
        if fences.prose(line) {
            titles_outside_spans(line, &title, missing, &mut out);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Writes `line` to `out` with its links titled, leaving each inline code
/// span (a run of backticks up to the next run of the same length) as it
/// is. A run with no closer on the line is plain text.
fn titles_outside_spans(
    line: &str,
    title: &dyn Fn(&str) -> Option<String>,
    missing: &str,
    out: &mut String,
) {
    let mut rest = line;
    while let Some(at) = rest.find('`') {
        titles_in(&rest[..at], title, missing, out);
        let run = rest[at..].bytes().take_while(|b| *b == b'`').count();
        let after = &rest[at + run..];
        let end = closing_run(after, run).map_or(run, |close| run + close);
        out.push_str(&rest[at..at + end]);
        rest = &rest[at + end..];
    }
    titles_in(rest, title, missing, out);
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
fn escape_markup(title: &str) -> String {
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
const MISSING: &str = "nota indisponível";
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
    /// Indexes the links of note `id`, found in `text` (what its search
    /// text holds): what it points to now replaces what it pointed to.
    pub(crate) fn index_links(&self, id: &str, text: &str) -> Result<()> {
        Ok(self.store.set_links(id, FROM_TEXT, &link_targets(text))?)
    }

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

    /// The notes outside the trash that link to note `id`, most recently
    /// edited first.
    pub fn backlinks(&self, id: &str) -> Result<Vec<NoteSummary>> {
        let mut out = Vec::new();
        // `links_to` lists only notes the vault holds, so each is there.
        for src in self.store.links_to(id)? {
            out.push(self.store.note(&src)?.into());
        }
        Ok(out)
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
    /// (in or out of the trash), or as "nota indisponível": what the notes
    /// list reads. Plain text: the title's characters as they are.
    pub(crate) fn titled_links(&self, text: String) -> String {
        self.titles_for(text, false)
    }

    /// [`Self::titled_links`] for text that is read again as Quarkdown (a
    /// manuscript's exports, PDF and word counts): each title is escaped,
    /// so its characters stay characters and never become markup.
    pub(crate) fn titled_links_markup(&self, text: String) -> String {
        self.titles_for(text, true)
    }

    /// The links of `text` written as titles, escaped as markup or not.
    fn titles_for(&self, text: String, markup: bool) -> String {
        if !text.contains(LINK_OPEN) {
            return text;
        }
        let title = |id: &str| {
            self.store
                .note(id)
                .ok()
                .filter(|row| row.kind.is_note())
                .map(|row| {
                    if markup {
                        escape_markup(&row.title)
                    } else {
                        row.title
                    }
                })
        };
        with_titles(&text, title, MISSING)
    }

    /// The title note `row` goes by in an invite: worked out from its own
    /// text with every link read as "nota indisponível", never as the title
    /// of the note it points to, which the person invited may not be given
    /// (the list here shows the linked titles; see `Workspace::summarize`).
    /// The person's device writes the titles of the notes it has once the
    /// text arrives.
    pub(crate) fn share_title(&self, row: &NoteRow) -> Result<String> {
        if row.kind != NoteKind::Doc {
            return Ok(row.title.clone());
        }
        // The search text of a text note is its text as written.
        let texts = self.store.indexed_texts(std::slice::from_ref(&row.id))?;
        match texts.into_iter().next() {
            Some((_, _, body)) if body.contains(LINK_OPEN) => {
                Ok(crate::workspace::title_and_excerpt(&with_titles(&body, |_| None, MISSING)).0)
            }
            _ => Ok(row.title.clone()),
        }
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
mod tests {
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
    use std::time::Instant;

    /// A text note holding `text`; gives its id.
    fn note(w: &mut Workspace, text: &str) -> String {
        let id = w.create_note(None, NoteKind::Doc).unwrap().id;
        w.set_note_text(&id, text).unwrap();
        id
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
        assert_eq!(ids(w.backlinks(&target).unwrap()), vec![from.clone()]);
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
        assert_eq!(ids(w.backlinks(&target).unwrap()), vec![src.clone()]);

        // Renaming the target writes its new title in the note linking to
        // it, which keeps its place in the list (it was not edited).
        let before = w.store.note(&src).unwrap();
        w.set_note_text(&target, "# Métodos mistos\n").unwrap();
        let after = w.store.note(&src).unwrap();
        assert_eq!(after.title, "Sobre Métodos mistos");
        assert_eq!(after.excerpt, "Ver Métodos mistos.");
        assert_eq!(after.updated_at, before.updated_at);
        assert_eq!(
            w.backlinks(&target).unwrap()[0].title,
            "Sobre Métodos mistos"
        );
        // Only one step: the target's own list title is its own.
        assert_eq!(w.store.note(&target).unwrap().title, "Métodos mistos");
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
    fn a_link_written_on_a_board_card_counts_too() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Alvo\n");
        let board = w.create_note(None, NoteKind::Canvas).unwrap().id;
        let text = format!("Ver {}{target}{}", LINK_OPEN, LINK_CLOSE);
        let json = serde_json::json!({ "type": "text", "text": text, "x": 0, "y": 0 }).to_string();
        w.canvas_put_with_text(&board, "el-1", &json, Some(&text))
            .unwrap();
        assert_eq!(ids(w.backlinks(&target).unwrap()), vec![board]);
    }

    #[test]
    fn the_index_follows_the_text_and_the_trash() {
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Alvo\n");
        let a = note(&mut w, &format!("# A\n[[qn:{target}]]"));
        let b = note(&mut w, &format!("# B\n[[qn:{target}]] e [[qn:{target}]]"));
        let mut both = ids(w.backlinks(&target).unwrap());
        both.sort();
        let mut want = vec![a.clone(), b.clone()];
        want.sort();
        assert_eq!(both, want);
        // The link taken out of the text leaves the index.
        w.set_note_text(&a, "# A\nsem link").unwrap();
        assert_eq!(ids(w.backlinks(&target).unwrap()), vec![b.clone()]);
        // A note in the trash no longer counts; brought back, it does again.
        w.trash_note(&b).unwrap();
        assert!(w.backlinks(&target).unwrap().is_empty());
        w.restore_note(&b).unwrap();
        assert_eq!(ids(w.backlinks(&target).unwrap()), vec![b.clone()]);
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
        assert_eq!(ids(w.backlinks(&target).unwrap()), vec![from]);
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
        // The notes list keeps the title's own characters.
        assert_eq!(
            w.titled_links(format!("{link} e `{link}`")),
            format!("*importante* [ver] e `{link}`")
        );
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

    #[test]
    fn the_backlinks_of_a_note_open_quickly_in_a_big_vault() {
        // Ten thousand notes, fifty of which link to one: the phase's
        // measure of done (the panel opens in under 100 ms).
        let (_d, mut w) = ws();
        let target = note(&mut w, "# Muito citada\n");
        let others: Vec<String> = (0..9_999)
            .map(|i| format!("00000000-0000-4000-8000-{i:012x}"))
            .collect();
        w.store
            .transaction(|st| {
                for (i, id) in others.iter().enumerate() {
                    st.put_note(&NoteRow {
                        id: id.clone(),
                        folder_id: None,
                        kind: NoteKind::Doc,
                        title: format!("Nota {i}"),
                        excerpt: String::new(),
                        pinned: false,
                        created_at: i as i64,
                        updated_at: i as i64,
                        trashed_at: None,
                        key_version: 1,
                    })?;
                    let dst = if i % 200 == 0 {
                        target.clone()
                    } else {
                        others[(i + 1) % others.len()].clone()
                    };
                    st.set_links(id, FROM_TEXT, &[dst])?;
                }
                Ok(())
            })
            .unwrap();
        let started = Instant::now();
        let found = w.backlinks(&target).unwrap();
        let took = started.elapsed();
        assert_eq!(found.len(), 50);
        assert!(took.as_millis() < 100, "took {took:?}");
    }
}
