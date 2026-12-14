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

use qn_store::NoteKind;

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

/// `text` with every link replaced by `title(id)`, or by `missing` when
/// the vault has no such note: what an export shows in place of the ids.
pub fn with_titles(text: &str, title: impl Fn(&str) -> Option<String>, missing: &str) -> String {
    let mut out = String::with_capacity(text.len());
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
    /// (in or out of the trash), or as "nota indisponível": what a
    /// manuscript's exports and word counts read.
    pub(crate) fn titled_links(&self, text: String) -> String {
        if !text.contains(LINK_OPEN) {
            return text;
        }
        let title = |id: &str| {
            self.store
                .note(id)
                .ok()
                .filter(|row| row.kind.is_note())
                .map(|row| row.title)
        };
        with_titles(&text, title, MISSING)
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
    use qn_store::NoteRow;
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
        assert!(!row.excerpt.contains(LINK_OPEN), "{}", row.excerpt);
        // The search text keeps the id: the link is still indexed.
        assert_eq!(ids(w.backlinks(&target).unwrap()), vec![src]);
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
