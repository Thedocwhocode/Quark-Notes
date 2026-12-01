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
        let rows = self.store.notes_of_kind(NoteKind::Memory)?;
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

    /// Remembers `text`.
    pub fn remember(&mut self, text: &str) -> Result<Fact> {
        let text = clean_fact(text)?;
        if self.store.notes_of_kind(NoteKind::Memory)?.len() >= MAX_FACTS {
            return Err(CoreError::Invalid(format!(
                "the assistant keeps at most {MAX_FACTS} memories; forget one first"
            )));
        }
        let note = self.create_note(None, NoteKind::Memory)?;
        let row = match self.set_note_text(&note.id, &text) {
            Ok(_) => self.store.note(&note.id)?,
            Err(e) => {
                // No half-made memory left behind.
                let _ = self.erase(&note.id);
                return Err(e);
            }
        };
        Ok(Fact {
            id: row.id,
            text,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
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
        self.erase(id)?;
        self.remember(&text)
    }

    /// Forgets a memory for good.
    pub fn forget_fact(&mut self, id: &str) -> Result<()> {
        self.require_kind(id, NoteKind::Memory)?;
        self.erase(id)
    }

    // ---------------------------------------------------------- conversations

    /// The conversations, most recent first.
    pub fn chats(&self) -> Result<Vec<ChatSummary>> {
        Ok(self
            .store
            .notes_of_kind(NoteKind::Chat)?
            .into_iter()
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

    /// Adds a message at the end of a conversation; returns it with its id.
    pub fn add_chat_message(
        &mut self,
        chat_id: &str,
        message: &ChatMessage,
    ) -> Result<ChatMessage> {
        self.require_kind(chat_id, NoteKind::Chat)?;
        if message.text.chars().count() > MAX_MESSAGE_CHARS {
            return Err(CoreError::Invalid(format!(
                "a message holds at most {MAX_MESSAGE_CHARS} characters"
            )));
        }
        let count = chat_messages_of(self.doc(chat_id)?).len();
        // The count keeps the order; the random part keeps two devices
        // writing at once from taking the same slot.
        let key = format!("{count:06}-{}", new_id());
        let mut stored = message.clone();
        stored.id = String::new();
        let json = serde_json::to_string(&stored)?;
        self.ensure_writable(chat_id)?;
        let update = self.doc(chat_id)?.canvas_put(&key, &json)?;
        self.after_change(chat_id, update)?;
        stored.id = key;
        Ok(stored)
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
