//! The assistant's memory: conversations that carry on where they stopped,
//! and things the user asked it to remember.
//!
//! Both live in the vault as notes of their own kinds, so they are
//! encrypted, kept in the database and synced like any note, but never
//! listed, searched or shared with the notes:
//!
//! - a **memory** ([`NoteKind::Memory`]) is one note whose text is the
//!   thing to remember;
//! - a **conversation** ([`NoteKind::Chat`]) is one note whose messages
//!   sit in its element map, one JSON value each, so two devices adding
//!   to the same conversation never overwrite each other.
//!
//! Forgetting is real: the note is erased from the database (with
//! `secure_delete` on), and through the manifest from the account's other
//! devices. A memory is never indexed for search, so there is no vector
//! or word index left to clean. Editing a memory replaces it with a new
//! note, so the old wording does not stay behind in its edit history.

use qn_store::NoteKind;
use serde::{Deserialize, Serialize};

use crate::{CoreError, NoteDoc, Result, Workspace, new_id, now_ms};

/// The longest memory, in characters.
pub const MAX_FACT_CHARS: usize = 500;
/// How many memories the vault keeps.
pub const MAX_FACTS: usize = 100;
/// The longest message, in characters.
pub const MAX_MESSAGE_CHARS: usize = 8000;

/// Something the user asked the assistant to remember.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fact {
    pub id: String,
    pub text: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

/// A note an answer was drawn from, as the conversation keeps it: enough
/// to show its title and open it, not a copy of the passage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSource {
    pub n: usize,
    pub note_id: String,
    pub title: String,
    pub seq: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Set when read back; the order of the conversation.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub role: Role,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<ChatSource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cited: Vec<usize>,
    #[serde(default)]
    pub not_found: bool,
    /// This message saved a memory (its text, as saved).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remembered: Option<String>,
    pub at: i64,
}

impl ChatMessage {
    /// A message the person wrote, stamped with the time now.
    pub fn user(text: &str) -> Self {
        Self {
            id: String::new(),
            role: Role::User,
            text: text.to_owned(),
            sources: Vec::new(),
            cited: Vec::new(),
            not_found: false,
            remembered: None,
            at: now_ms(),
        }
    }

    /// A message the assistant wrote, stamped with the time now.
    pub fn assistant(text: &str) -> Self {
        Self {
            role: Role::Assistant,
            ..Self::user(text)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChatSummary {
    pub id: String,
    /// The first question, on one line.
    pub title: String,
    /// The last message, on one line.
    pub excerpt: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// The messages of a conversation, oldest first. Values that do not read
/// as a message (written by a newer version, say) are skipped.
pub(crate) fn chat_messages_of(doc: &NoteDoc) -> Vec<ChatMessage> {
    doc.canvas_elements()
        .into_iter()
        .filter_map(|(id, json)| {
            let mut m: ChatMessage = serde_json::from_str(&json).ok()?;
            m.id = id;
            Some(m)
        })
        .collect()
}

/// Keys for messages added together to a conversation. They sort by how
/// many messages came before, then by the batch, then by place in the
/// batch. Two devices that add an exchange at the same point before they
/// sync both keep theirs, and each question stays next to its answer.
pub(crate) fn message_keys(count: usize, n: usize) -> Vec<String> {
    let batch = new_id();
    (0..n)
        .map(|i| format!("{count:06}-{batch}-{i:04}"))
        .collect()
}

/// Trims a fact to remember, refusing it empty or over the length limit.
fn clean_fact(text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(CoreError::Invalid("write what to remember".into()));
    }
    if text.chars().count() > MAX_FACT_CHARS {
        return Err(CoreError::Invalid(format!(
            "a memory holds at most {MAX_FACT_CHARS} characters"
        )));
    }
    Ok(text.to_owned())
}

impl Workspace {
    /// The note's row, but only when it is of the given kind.
    fn require_kind(&self, id: &str, kind: NoteKind) -> Result<qn_store::NoteRow> {
        let row = self.store.note(id)?;
        if row.kind != kind {
            return Err(CoreError::NotFound(format!("{} {id}", kind.as_str())));
        }
        Ok(row)
    }

    /// Erases one of the assistant's notes for good, here and (through the
    /// manifest) on the account's other devices.
    fn erase(&mut self, id: &str) -> Result<()> {
        self.erase_note(id)
    }

    // --------------------------------------------------------------- memories

    /// Everything the assistant remembers, newest first.
    pub fn facts(&mut self) -> Result<Vec<Fact>> {
        let rows = self.listed_memories()?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let text = self.doc(&row.id)?.text();
            out.push(Fact {
                id: row.id,
                text,
                created_at: row.created_at,
                updated_at: row.updated_at,
            });
        }
        Ok(out)
    }

    /// Memory rows the manifest lists. A row it does not list is the old
    /// wording of an edit whose wipe failed: it is no longer a memory.
    fn listed_memories(&self) -> Result<Vec<qn_store::NoteRow>> {
        let mut rows = self.store.notes_of_kind(NoteKind::Memory)?;
        rows.retain(|r| self.manifest.has_note(&r.id));
        Ok(rows)
    }

    /// Remembers `text`.
    pub fn remember(&mut self, text: &str) -> Result<Fact> {
        let text = clean_fact(text)?;
        if self.listed_memories()?.len() >= MAX_FACTS {
            return Err(CoreError::Invalid(format!(
                "the assistant keeps at most {MAX_FACTS} memories; forget one first"
            )));
        }
        self.write_fact(text, None)
    }

    /// A new memory note holding `text` (already cleaned), or nothing.
    /// Writes a memory in full on this device, then lists it in the
    /// manifest, taking `replacing` out in the same change. Until that one
    /// change is stored, a failure takes the new memory out without
    /// another manifest write, so nothing is ever half-made or listed twice.
    fn write_fact(&mut self, text: String, replacing: Option<&str>) -> Result<Fact> {
        let note = self.make_note(None, NoteKind::Memory)?;
        let made = self.set_note_text(&note.id, &text).and_then(|summary| {
            let listed = self.manifest_note(&note.id)?;
            self.write_manifest(|_, m| {
                m.put_note(&listed)?;
                match replacing {
                    Some(old) => m.remove_note(old),
                    None => Ok(()),
                }
            })?;
            Ok(summary)
        });
        match made {
            Ok(summary) => Ok(Fact {
                id: note.id,
                text,
                created_at: summary.created_at,
                updated_at: summary.updated_at,
            }),
            Err(e) => {
                // Only a memory the manifest does not list is taken out.
                if !self.manifest.has_note(&note.id) {
                    self.drop_unlisted(&note.id);
                }
                Err(e)
            }
        }
    }

    /// Rewrites a memory. The old one is erased and a new one takes its
    /// place (with a new id), so the old wording is gone for good.
    pub fn edit_fact(&mut self, id: &str, text: &str) -> Result<Fact> {
        self.require_kind(id, NoteKind::Memory)?;
        let text = clean_fact(text)?;
        if self.doc(id)?.text() == text {
            return self
                .facts()?
                .into_iter()
                .find(|f| f.id == id)
                .ok_or_else(|| CoreError::NotFound(format!("memory {id}")));
        }
        // The new one is written and swapped for the old one in a single
        // manifest change: a failure before it leaves the old one alone.
        // It replaces one already counted, so the limit does not apply.
        let fact = self.write_fact(text, Some(id))?;
        // The edit is made. Wiping the old row is tidying: if it fails,
        // the row is no longer listed, so it is not shown, and it is
        // wiped when the vault is next opened (or synced).
        let _ = self.erase(id);
        Ok(fact)
    }

    /// Forgets a memory for good.
    pub fn forget_fact(&mut self, id: &str) -> Result<()> {
        self.require_kind(id, NoteKind::Memory)?;
        self.erase(id)
    }

    // ---------------------------------------------------------- conversations

    /// The conversations, most recent first.
    pub fn chats(&self) -> Result<Vec<ChatSummary>> {
        #[cfg(test)]
        if self.fail_chat_list {
            return Err(CoreError::Invalid("test: chat list".into()));
        }
        Ok(self
            .store
            .notes_of_kind(NoteKind::Chat)?
            .into_iter()
            // A row the manifest does not list is a leftover, not a
            // conversation.
            .filter(|r| self.manifest.has_note(&r.id))
            .map(|r| ChatSummary {
                id: r.id,
                title: r.title,
                excerpt: r.excerpt,
                created_at: r.created_at,
                updated_at: r.updated_at,
            })
            .collect())
    }

    /// The messages of one conversation, oldest first.
    pub fn chat(&mut self, id: &str) -> Result<Vec<ChatMessage>> {
        self.require_kind(id, NoteKind::Chat)?;
        if !self.manifest.has_note(id) {
            return Err(CoreError::NotFound(format!("conversation {id}")));
        }
        Ok(chat_messages_of(self.doc(id)?))
    }

    /// A new, empty conversation.
    pub fn start_chat(&mut self) -> Result<ChatSummary> {
        let note = self.create_note(None, NoteKind::Chat)?;
        Ok(ChatSummary {
            id: note.id,
            title: String::new(),
            excerpt: String::new(),
            created_at: note.created_at,
            updated_at: note.updated_at,
        })
    }

    /// A new conversation holding `messages`, or nothing: it is listed in
    /// the manifest (and so reaches other devices) only once its messages
    /// are kept, and a failure before that takes it out without another
    /// manifest write.
    pub fn start_chat_with(
        &mut self,
        messages: &[ChatMessage],
    ) -> Result<(ChatSummary, Vec<ChatMessage>)> {
        let note = self.make_note(None, NoteKind::Chat)?;
        let id = note.id.clone();
        let made = self
            .add_chat_messages(&id, messages)
            .and_then(|added| self.mirror_note(&id).map(|()| added));
        match made {
            // Kept and listed: the summary comes from what was kept, not
            // from reading the list again, so a failing read cannot report
            // as lost a conversation that exists (a second try would
            // start another one).
            Ok(added) => {
                let (title, excerpt) = crate::workspace::chat_title_and_excerpt(&added);
                let summary = ChatSummary {
                    id,
                    title,
                    excerpt,
                    created_at: note.created_at,
                    updated_at: now_ms(),
                };
                Ok((summary, added))
            }
            Err(e) => {
                if !self.manifest.has_note(&id) {
                    self.drop_unlisted(&id);
                }
                Err(e)
            }
        }
    }

    /// Adds a message at the end of a conversation; returns it with its id.
    pub fn add_chat_message(
        &mut self,
        chat_id: &str,
        message: &ChatMessage,
    ) -> Result<ChatMessage> {
        let mut added = self.add_chat_messages(chat_id, std::slice::from_ref(message))?;
        Ok(added.remove(0))
    }

    /// Adds several messages in order, all or none: every one is checked
    /// before the first is written, and a failure midway takes back the
    /// ones already written.
    pub fn add_chat_messages(
        &mut self,
        chat_id: &str,
        messages: &[ChatMessage],
    ) -> Result<Vec<ChatMessage>> {
        self.require_kind(chat_id, NoteKind::Chat)?;
        if messages.is_empty() {
            return Err(CoreError::Invalid("no message to add".into()));
        }
        if messages
            .iter()
            .any(|m| m.text.chars().count() > MAX_MESSAGE_CHARS)
        {
            return Err(CoreError::Invalid(format!(
                "a message holds at most {MAX_MESSAGE_CHARS} characters"
            )));
        }
        self.ensure_writable(chat_id)?;
        let count = chat_messages_of(self.doc(chat_id)?).len();
        let keys = message_keys(count, messages.len());
        let mut staged = Vec::with_capacity(messages.len());
        for (key, message) in keys.into_iter().zip(messages) {
            let mut stored = message.clone();
            stored.id = String::new();
            staged.push((key, serde_json::to_string(&stored)?, stored));
        }
        // One change for all of them, so the store keeps every message
        // or none. When writing fails, the copy in memory is dropped and
        // read again from the store, so it never holds what was not kept.
        let puts: Vec<(String, String)> = staged
            .iter()
            .map(|(key, json, _)| (key.clone(), json.clone()))
            .collect();
        let stored = self
            .doc(chat_id)
            .and_then(|d| d.canvas_apply(&puts, &[]))
            .and_then(|update| self.store_change(chat_id, update));
        match stored {
            Err(e) => {
                self.docs.remove(chat_id);
                return Err(e);
            }
            // Kept: what follows only tidies, so the messages are not
            // reported as lost (a second try would add them twice).
            Ok(Some(seq)) => self.after_stored_change(chat_id, seq),
            Ok(None) => {}
        }
        let out = staged
            .into_iter()
            .map(|(key, _, mut stored)| {
                stored.id = key;
                stored
            })
            .collect();
        Ok(out)
    }

    /// Erases a conversation for good.
    pub fn delete_chat(&mut self, id: &str) -> Result<()> {
        self.require_kind(id, NoteKind::Chat)?;
        self.erase(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KdfParams, NoteKind as Kind};

    fn ws() -> (tempfile::TempDir, Workspace) {
        let dir = tempfile::tempdir().unwrap();
        let (ws, _) = Workspace::create(
            dir.path(),
            "senha-de-teste-longa",
            KdfParams::insecure_fast(),
        )
        .unwrap();
        (dir, ws)
    }

    #[test]
    fn memories_are_kept_newest_first_and_never_listed_with_the_notes() {
        let (_d, mut ws) = ws();
        let note = ws.create_note(None, Kind::Doc).unwrap();
        ws.set_note_text(&note.id, "# Café\ncoado").unwrap();
        let a = ws.remember("  Prefiro respostas curtas  ").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        let b = ws.remember("Me chame de Luiz").unwrap();
        assert_eq!(a.text, "Prefiro respostas curtas");
        let facts: Vec<_> = ws.facts().unwrap().into_iter().map(|f| f.text).collect();
        assert_eq!(facts, ["Me chame de Luiz", "Prefiro respostas curtas"]);
        let listed: Vec<_> = ws.notes(None).unwrap().into_iter().map(|n| n.id).collect();
        assert_eq!(listed, [note.id]);
        assert!(ws.search("luiz").unwrap().is_empty());
        assert!(ws.store().indexed_texts(&[b.id]).unwrap().is_empty());
    }

    #[test]
    fn a_memory_must_say_something_and_not_too_much() {
        let (_d, mut ws) = ws();
        assert!(ws.remember("   ").is_err());
        assert!(ws.remember(&"a".repeat(MAX_FACT_CHARS + 1)).is_err());
        assert!(ws.remember(&"a".repeat(MAX_FACT_CHARS)).is_ok());
        assert_eq!(ws.facts().unwrap().len(), 1);
    }

    #[test]
    fn forgetting_erases_the_note_and_its_history() {
        let (_d, mut ws) = ws();
        let f = ws.remember("PALAVRA-QUE-SOME").unwrap();
        ws.forget_fact(&f.id).unwrap();
        assert!(ws.facts().unwrap().is_empty());
        assert!(ws.store().note(&f.id).is_err());
        assert!(ws.store().updates(&f.id).unwrap().is_empty());
        assert!(ws.store().note_keys(&f.id).unwrap().is_empty());
        assert!(!ws.manifest.has_note(&f.id));
    }

    const FAIL_NEW_NOTES: &str = "CREATE TEMP TRIGGER fail_notes BEFORE INSERT ON notes \
        BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;";
    const FAIL_NOTE_UPDATES: &str = "CREATE TEMP TRIGGER fail_note_updates BEFORE INSERT ON note_updates \
        BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;";
    const FAIL_WIPE: &str = "CREATE TEMP TRIGGER fail_wipe BEFORE DELETE ON notes \
        BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;";
    const FAIL_TIDY_MANIFEST: &str = "CREATE TEMP TRIGGER fail_tidy BEFORE DELETE ON manifest_updates \
        BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;";
    const FAIL_TITLE: &str = "CREATE TEMP TRIGGER fail_title BEFORE UPDATE ON notes \
        BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;";
    const FAIL_MANIFEST: &str = "CREATE TEMP TRIGGER fail_manifest BEFORE INSERT ON manifest_updates \
        BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;";

    fn said(role: Role, text: &str) -> ChatMessage {
        ChatMessage {
            id: String::new(),
            role,
            text: text.into(),
            sources: vec![],
            cited: vec![],
            not_found: false,
            remembered: None,
            at: 0,
        }
    }

    #[test]
    fn exchanges_added_at_the_same_point_on_two_devices_stay_together() {
        // Two devices hold the same empty conversation and each adds a
        // question and its answer before they sync.
        let base = NoteDoc::new(1).unwrap();
        let other = NoteDoc::new(2).unwrap();
        other.import(&base.export_all().unwrap()).unwrap();
        let add = |doc: &NoteDoc, q: &str, a: &str| {
            let puts: Vec<_> = message_keys(chat_messages_of(doc).len(), 2)
                .into_iter()
                .zip([said(Role::User, q), said(Role::Assistant, a)])
                .map(|(k, m)| (k, serde_json::to_string(&m).unwrap()))
                .collect();
            doc.canvas_apply(&puts, &[]).unwrap();
        };
        add(&base, "Pergunta A", "Resposta A");
        add(&other, "Pergunta B", "Resposta B");
        base.import(&other.export_all().unwrap()).unwrap();
        let texts: Vec<_> = chat_messages_of(&base)
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert_eq!(texts.len(), 4);
        let pairs: Vec<_> = texts.chunks(2).map(|c| c.join(" / ")).collect();
        for pair in &pairs {
            assert!(
                pair == "Pergunta A / Resposta A" || pair == "Pergunta B / Resposta B",
                "messages out of place: {texts:?}"
            );
        }
        assert_ne!(pairs[0], pairs[1]);
    }

    #[test]
    fn a_note_the_manifest_could_not_take_is_not_left_behind() {
        let (d, mut ws) = ws();
        ws.store().run_sql_for_tests(FAIL_MANIFEST).unwrap();
        assert!(ws.remember("Nunca chegou ao manifesto").is_err());
        assert!(ws.create_note(None, Kind::Doc).is_err());
        ws.store()
            .run_sql_for_tests("DROP TRIGGER fail_manifest")
            .unwrap();
        assert!(ws.facts().unwrap().is_empty());
        assert!(ws.notes(None).unwrap().is_empty());
        assert!(ws.docs.is_empty());
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert!(ws.facts().unwrap().is_empty());
        assert!(ws.notes(None).unwrap().is_empty());
    }

    #[test]
    fn an_edit_that_fails_keeps_the_memory_it_was_replacing() {
        let (_d, mut ws) = ws();
        let old = ws.remember("Moro em Campinas").unwrap();
        ws.store().run_sql_for_tests(FAIL_NEW_NOTES).unwrap();
        assert!(ws.edit_fact(&old.id, "Moro em São Paulo").is_err());
        ws.store()
            .run_sql_for_tests("DROP TRIGGER fail_notes")
            .unwrap();
        let facts: Vec<_> = ws.facts().unwrap().into_iter().map(|f| f.id).collect();
        assert_eq!(facts, std::slice::from_ref(&old.id));
        assert!(ws.manifest.has_note(&old.id));
    }

    #[test]
    fn an_edit_works_with_the_memory_list_full() {
        let (_d, mut ws) = ws();
        let mut last = None;
        for i in 0..MAX_FACTS {
            last = Some(ws.remember(&format!("Fato {i}")).unwrap());
        }
        let new = ws.edit_fact(&last.unwrap().id, "Fato trocado").unwrap();
        assert_eq!(ws.facts().unwrap().len(), MAX_FACTS);
        assert_eq!(new.text, "Fato trocado");
    }

    #[test]
    fn a_forget_that_fails_can_be_tried_again_and_reaches_the_manifest() {
        let (d, mut ws) = ws();
        let f = ws.remember("Lembrança teimosa").unwrap();
        ws.store().run_sql_for_tests(FAIL_MANIFEST).unwrap();
        assert!(ws.forget_fact(&f.id).is_err());
        ws.store()
            .run_sql_for_tests("DROP TRIGGER fail_manifest")
            .unwrap();
        // Still here, so the user can try again, and the try finishes it.
        assert_eq!(ws.facts().unwrap().len(), 1);
        ws.forget_fact(&f.id).unwrap();
        assert!(ws.facts().unwrap().is_empty());
        assert!(!ws.manifest.has_note(&f.id));
        // The second try was stored too, not only kept in memory.
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert!(!ws.manifest.has_note(&f.id));
        assert!(ws.facts().unwrap().is_empty());
    }

    #[test]
    fn an_edit_whose_old_row_cannot_be_wiped_is_kept_and_shown_once() {
        let (d, mut ws) = ws();
        let old = ws.remember("Moro em Campinas").unwrap();
        // The swap reaches the manifest, then wiping the old row fails.
        ws.store().run_sql_for_tests(FAIL_WIPE).unwrap();
        let new = ws.edit_fact(&old.id, "Moro em São Paulo").unwrap();
        ws.store()
            .run_sql_for_tests("DROP TRIGGER fail_wipe")
            .unwrap();
        let facts: Vec<_> = ws.facts().unwrap().into_iter().map(|f| f.id).collect();
        assert_eq!(facts, std::slice::from_ref(&new.id));
        assert!(ws.manifest.has_note(&new.id));
        assert!(!ws.manifest.has_note(&old.id));
        // The old wording is wiped for good on the next opening.
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert!(ws.store().note(&old.id).is_err());
        let facts: Vec<_> = ws.facts().unwrap().into_iter().map(|f| f.text).collect();
        assert_eq!(facts, ["Moro em São Paulo"]);
    }

    #[test]
    fn an_edit_reaches_the_manifest_in_one_change() {
        let (_d, mut ws) = ws();
        let old = ws.remember("Moro em Campinas").unwrap();
        // The manifest takes one more change, and no other.
        ws.store()
            .run_sql_for_tests(
                "CREATE TEMP TABLE temp_limit AS SELECT count(*) AS value FROM manifest_updates",
            )
            .unwrap();
        ws.store()
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_second BEFORE INSERT ON manifest_updates \
                 WHEN (SELECT count(*) FROM manifest_updates) > (SELECT value FROM temp_limit) \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        let new = ws.edit_fact(&old.id, "Moro em São Paulo").unwrap();
        let facts: Vec<_> = ws.facts().unwrap().into_iter().map(|f| f.id).collect();
        assert_eq!(facts, [new.id]);
        assert!(!ws.manifest.has_note(&old.id));
    }

    #[test]
    fn an_edit_whose_manifest_cannot_be_stored_or_read_again_keeps_the_old_memory() {
        let (_d, mut ws) = ws();
        let old = ws.remember("Moro em Campinas").unwrap();
        // Storing the change fails, and so does reading the manifest again.
        ws.store().run_sql_for_tests(FAIL_MANIFEST).unwrap();
        ws.fail_manifest_reload = true;
        assert!(ws.edit_fact(&old.id, "Moro em São Paulo").is_err());
        let facts: Vec<_> = ws.facts().unwrap().into_iter().map(|f| f.text).collect();
        assert_eq!(facts, ["Moro em Campinas"]);
    }

    #[test]
    fn a_new_conversation_is_listed_only_once_its_messages_are_kept() {
        let (_d, mut ws) = ws();
        let pair = [said(Role::User, "Oi?"), said(Role::Assistant, "Olá.")];
        // The messages cannot be kept.
        ws.store()
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_chat BEFORE INSERT ON note_updates \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        assert!(ws.start_chat_with(&pair).is_err());
        ws.store()
            .run_sql_for_tests("DROP TRIGGER fail_chat")
            .unwrap();
        // The messages are kept, but the manifest cannot take the new one.
        ws.store().run_sql_for_tests(FAIL_MANIFEST).unwrap();
        assert!(ws.start_chat_with(&pair).is_err());
        assert!(ws.chats().unwrap().is_empty());
        assert!(ws.store().notes_of_kind(Kind::Chat).unwrap().is_empty());
        // Nor can the manifest be read again after that failure.
        ws.fail_manifest_reload = true;
        assert!(ws.start_chat_with(&pair).is_err());
        assert!(ws.chats().unwrap().is_empty());
        assert!(ws.store().notes_of_kind(Kind::Chat).unwrap().is_empty());
        ws.store()
            .run_sql_for_tests("DROP TRIGGER fail_manifest")
            .unwrap();
        let (chat, added) = ws.start_chat_with(&pair).unwrap();
        assert_eq!(added.len(), 2);
        assert!(ws.manifest.has_note(&chat.id));
        assert_eq!(ws.chats().unwrap().len(), 1);
        assert_eq!(ws.chat(&chat.id).unwrap().len(), 2);
    }

    #[test]
    fn a_new_conversation_is_kept_even_when_the_list_cannot_be_read_after() {
        let (_d, mut ws) = ws();
        let pair = [said(Role::User, "Oi?"), said(Role::Assistant, "Olá.")];
        ws.fail_chat_list = true;
        let (chat, added) = ws.start_chat_with(&pair).unwrap();
        assert_eq!(added.len(), 2);
        assert_eq!(
            (chat.title.as_str(), chat.excerpt.as_str()),
            ("Oi?", "Olá.")
        );
        ws.fail_chat_list = false;
        let listed = ws.chats().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, chat.id);
        assert_eq!(
            (listed[0].title.as_str(), listed[0].excerpt.as_str()),
            ("Oi?", "Olá.")
        );
    }

    #[test]
    fn a_forget_whose_manifest_could_not_be_read_again_still_reaches_it() {
        let (d, mut ws) = ws();
        let f = ws.remember("PALAVRA-QUE-SOME").unwrap();
        // Storing the change fails, and so does reading the manifest again.
        ws.store().run_sql_for_tests(FAIL_MANIFEST).unwrap();
        ws.fail_manifest_reload = true;
        assert!(ws.forget_fact(&f.id).is_err());
        ws.store()
            .run_sql_for_tests("DROP TRIGGER fail_manifest")
            .unwrap();
        ws.forget_fact(&f.id).unwrap();
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert!(!ws.manifest.has_note(&f.id));
        assert!(ws.facts().unwrap().is_empty());
    }

    #[test]
    fn an_edit_is_kept_when_tidying_the_manifest_fails() {
        let (d, mut ws) = ws();
        let old = ws.remember("Moro em Campinas").unwrap();
        // Enough stored updates that the next change folds them, and
        // folding fails after the change itself was stored.
        for _ in 0..crate::workspace::COMPACT_AFTER_FOR_TESTS {
            ws.store()
                .run_sql_for_tests(
                    "INSERT INTO manifest_updates (data, synced, update_id) \
                     SELECT data, synced, randomblob(16) FROM manifest_updates LIMIT 1",
                )
                .unwrap();
        }
        ws.store().run_sql_for_tests(FAIL_TIDY_MANIFEST).unwrap();
        let new = ws.edit_fact(&old.id, "Moro em São Paulo").unwrap();
        ws.store()
            .run_sql_for_tests("DROP TRIGGER fail_tidy")
            .unwrap();
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert!(ws.manifest.has_note(&new.id));
        assert!(!ws.manifest.has_note(&old.id));
        let facts: Vec<_> = ws.facts().unwrap().into_iter().map(|f| f.text).collect();
        assert_eq!(facts, ["Moro em São Paulo"]);
    }

    #[test]
    fn messages_once_stored_are_kept_even_if_the_title_cannot_be_redone() {
        let (d, mut ws) = ws();
        let chat = ws.start_chat().unwrap();
        ws.store().run_sql_for_tests(FAIL_TITLE).unwrap();
        // Stored, so reported as kept: a second try would add them twice.
        let added = ws
            .add_chat_messages(
                &chat.id,
                &[
                    ChatMessage::user("Pergunta"),
                    ChatMessage::assistant("Resposta"),
                ],
            )
            .unwrap();
        assert_eq!(added.len(), 2);
        ws.store()
            .run_sql_for_tests("DROP TRIGGER fail_title")
            .unwrap();
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        let texts: Vec<_> = ws
            .chat(&chat.id)
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert_eq!(texts, ["Pergunta", "Resposta"]);
    }

    #[test]
    fn a_memory_an_older_app_kept_as_a_note_is_set_right_on_opening() {
        let (d, mut ws) = ws();
        let f = ws.remember("Lembrança vinda de app antigo").unwrap();
        ws.store()
            .run_sql_for_tests(&format!(
                "UPDATE notes SET kind = 'doc' WHERE id = '{}'",
                f.id
            ))
            .unwrap();
        ws.set_note_text(&f.id, "Lembrança vinda de app antigo, reescrita lá")
            .unwrap();
        assert!(!ws.search("antigo").unwrap().is_empty());
        // Nothing changes in the manifest: opening the vault is enough.
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        let facts: Vec<_> = ws.facts().unwrap().into_iter().map(|f| f.text).collect();
        assert_eq!(facts, ["Lembrança vinda de app antigo, reescrita lá"]);
        assert!(ws.search("antigo").unwrap().is_empty());
        assert!(ws.notes(None).unwrap().is_empty());
    }

    #[test]
    fn messages_that_could_not_be_stored_are_not_shown_either() {
        let (d, mut ws) = ws();
        let chat = ws.start_chat().unwrap();
        ws.store().run_sql_for_tests(FAIL_NOTE_UPDATES).unwrap();
        assert!(
            ws.add_chat_messages(
                &chat.id,
                &[
                    ChatMessage::user("Pergunta"),
                    ChatMessage::assistant("Resposta")
                ],
            )
            .is_err()
        );
        assert!(ws.chat(&chat.id).unwrap().is_empty());
        ws.store()
            .run_sql_for_tests("DROP TRIGGER fail_note_updates")
            .unwrap();
        ws.add_chat_message(&chat.id, &ChatMessage::user("Outra pergunta"))
            .unwrap();
        let texts = |ws: &mut Workspace| -> Vec<String> {
            ws.chat(&chat.id)
                .unwrap()
                .into_iter()
                .map(|m| m.text)
                .collect()
        };
        assert_eq!(texts(&mut ws), ["Outra pergunta"]);
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert_eq!(texts(&mut ws), ["Outra pergunta"]);
    }

    #[test]
    fn a_memory_an_older_app_kept_as_a_note_turns_back_into_a_memory() {
        let (_d, mut ws) = ws();
        let f = ws.remember("Lembrança vinda de app antigo").unwrap();
        // What an older version leaves: the same note, stored as text and
        // indexed like any other.
        ws.store()
            .run_sql_for_tests(&format!(
                "UPDATE notes SET kind = 'doc' WHERE id = '{}'",
                f.id
            ))
            .unwrap();
        ws.set_note_text(&f.id, "Lembrança vinda de app antigo, reescrita lá")
            .unwrap();
        assert!(!ws.search("antigo").unwrap().is_empty());
        assert!(ws.facts().unwrap().is_empty());

        ws.project_manifest().unwrap();
        let facts: Vec<_> = ws.facts().unwrap().into_iter().map(|f| f.text).collect();
        assert_eq!(facts, ["Lembrança vinda de app antigo, reescrita lá"]);
        assert!(ws.search("antigo").unwrap().is_empty());
        assert!(ws.notes(None).unwrap().is_empty());
        assert!(ws.store().indexed_texts(&[f.id]).unwrap().is_empty());
    }

    #[test]
    fn messages_added_together_are_kept_together_or_not_at_all() {
        let (_d, mut ws) = ws();
        let chat = ws.start_chat().unwrap();
        let too_long = ChatMessage::assistant(&"a".repeat(MAX_MESSAGE_CHARS + 1));
        assert!(
            ws.add_chat_messages(&chat.id, &[ChatMessage::user("Pergunta"), too_long])
                .is_err()
        );
        assert!(ws.chat(&chat.id).unwrap().is_empty());
        let both = ws
            .add_chat_messages(
                &chat.id,
                &[
                    ChatMessage::user("Pergunta"),
                    ChatMessage::assistant("Resposta"),
                ],
            )
            .unwrap();
        assert_eq!(both.len(), 2);
        let texts: Vec<_> = ws
            .chat(&chat.id)
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert_eq!(texts, ["Pergunta", "Resposta"]);
    }

    #[test]
    fn editing_a_memory_replaces_it_so_the_old_words_are_gone() {
        let (_d, mut ws) = ws();
        let old = ws.remember("Moro em Campinas").unwrap();
        let new = ws.edit_fact(&old.id, "Moro em São Paulo").unwrap();
        assert_ne!(new.id, old.id);
        assert!(ws.store().note(&old.id).is_err());
        assert!(ws.store().updates(&old.id).unwrap().is_empty());
        let facts: Vec<_> = ws.facts().unwrap().into_iter().map(|f| f.text).collect();
        assert_eq!(facts, ["Moro em São Paulo"]);
        // The same words again change nothing.
        let same = ws.edit_fact(&new.id, " Moro em São Paulo ").unwrap();
        assert_eq!(same.id, new.id);
    }

    #[test]
    fn memory_calls_refuse_other_kinds_of_note() {
        let (_d, mut ws) = ws();
        let note = ws.create_note(None, Kind::Doc).unwrap();
        assert!(ws.forget_fact(&note.id).is_err());
        assert!(ws.edit_fact(&note.id, "x").is_err());
        assert!(ws.delete_chat(&note.id).is_err());
        assert!(ws.chat(&note.id).is_err());
        assert!(ws.store().note(&note.id).is_ok());
    }

    #[test]
    fn a_conversation_keeps_its_messages_in_order_and_names_itself() {
        let (_d, mut ws) = ws();
        let chat = ws.start_chat().unwrap();
        let mut answer = ChatMessage::assistant("Em março [1].");
        answer.sources = vec![ChatSource {
            n: 1,
            note_id: "nota".into(),
            title: "Consulta".into(),
            seq: 0,
        }];
        answer.cited = vec![1];
        for m in [
            ChatMessage::user("Quando   volto ao\ncardiologista?"),
            answer.clone(),
            ChatMessage::user("E o exame?"),
        ] {
            ws.add_chat_message(&chat.id, &m).unwrap();
        }
        let msgs = ws.chat(&chat.id).unwrap();
        let texts: Vec<_> = msgs.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Quando   volto ao\ncardiologista?",
                "Em março [1].",
                "E o exame?"
            ]
        );
        assert_eq!(msgs[1].sources, answer.sources);
        assert_eq!(msgs[1].cited, vec![1]);
        let list = ws.chats().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Quando volto ao cardiologista?");
        assert_eq!(list[0].excerpt, "E o exame?");
        assert!(ws.notes(None).unwrap().is_empty());
    }

    #[test]
    fn conversations_and_memories_survive_locking_the_vault() {
        let dir = tempfile::tempdir().unwrap();
        let chat_id;
        {
            let (mut ws, _) = Workspace::create(
                dir.path(),
                "senha-de-teste-longa",
                KdfParams::insecure_fast(),
            )
            .unwrap();
            ws.remember("Responda em português").unwrap();
            chat_id = ws.start_chat().unwrap().id;
            ws.add_chat_message(&chat_id, &ChatMessage::user("Oi?"))
                .unwrap();
        }
        let mut ws = Workspace::unlock(dir.path(), "senha-de-teste-longa").unwrap();
        assert_eq!(ws.facts().unwrap()[0].text, "Responda em português");
        assert_eq!(ws.chat(&chat_id).unwrap()[0].text, "Oi?");
    }

    #[test]
    fn deleting_a_conversation_erases_it() {
        let (_d, mut ws) = ws();
        let chat = ws.start_chat().unwrap();
        ws.add_chat_message(&chat.id, &ChatMessage::user("segredo"))
            .unwrap();
        ws.delete_chat(&chat.id).unwrap();
        assert!(ws.chats().unwrap().is_empty());
        assert!(ws.store().updates(&chat.id).unwrap().is_empty());
    }

    #[test]
    fn a_message_too_long_is_refused() {
        let (_d, mut ws) = ws();
        let chat = ws.start_chat().unwrap();
        let long = ChatMessage::user(&"x".repeat(MAX_MESSAGE_CHARS + 1));
        assert!(ws.add_chat_message(&chat.id, &long).is_err());
    }
}
