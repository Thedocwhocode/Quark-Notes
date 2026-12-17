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
//! The conversations forget too (see [`Workspace::settle_chat_forgets`]):
//! the exchange that saved a memory goes when the memory goes, and each
//! answer drawn from a note deleted for good loses its text and the
//! note's title.

use std::collections::{BTreeMap, BTreeSet};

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
    /// Guarded notes an answer drew on through the earlier answers it read,
    /// apart from its numbered sources (phase 20, 8b2): it may repeat what
    /// they said, so it is held, and forgotten, as they are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inherited: Vec<String>,
    /// Notes an answer may have read through earlier answers, guessed and
    /// not recorded (phase 20, 8b2): an answer kept with no record of what
    /// it read ([`trace_untraced`]), or one that read such an answer. Held
    /// while any of them is guarded, like an unlabelled jar kept with the
    /// poisons until someone knows what is in it; never erased when one is
    /// deleted, as a guess is no proof that it repeats that note.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guessed: Vec<String>,
    /// Whether `inherited` was recorded as the answer was written (from
    /// v0.10.20 on, phase 20, 8b2): an empty list then means it read no
    /// earlier answer. An answer kept before, or by an older version on
    /// another device, has no such record; read back, it is given every
    /// note the answers before it drew on as `guessed`
    /// ([`trace_untraced`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub traced: bool,
    #[serde(default)]
    pub not_found: bool,
    /// This message saved a memory (its text, as saved).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remembered: Option<String>,
    /// The id of the memory this message saved, so the exchange goes when
    /// the memory is forgotten or edited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fact: Option<String>,
    /// An answer drawn from a note deleted for good since: its text and
    /// that note's title were taken out, and the window says so in their
    /// place. Older versions read it as an empty answer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub forgotten: bool,
    /// An answer drawn from a guarded note, read while the sensitive notes
    /// are closed (phase 20, 8b2): its text and sources were taken out of
    /// what the window gets. Set by the app as it hands the conversation
    /// out, never kept: a stored value is not even read back.
    #[serde(
        default,
        skip_deserializing,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub held: bool,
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
            inherited: Vec::new(),
            guessed: Vec::new(),
            traced: false,
            not_found: false,
            remembered: None,
            fact: None,
            forgotten: false,
            held: false,
            at: now_ms(),
        }
    }

    /// Every note this message drew on: its numbered sources, then the
    /// guarded notes it read through earlier answers.
    pub fn drawn_on(&self) -> impl Iterator<Item = &str> {
        self.sources
            .iter()
            .map(|s| s.note_id.as_str())
            .chain(self.inherited.iter().map(String::as_str))
    }

    /// Every note that holds this message while it is guarded: the ones it
    /// drew on ([`Self::drawn_on`]), then the ones it may have read
    /// (`guessed`). Only the first erase it when one is deleted.
    pub fn held_by(&self) -> impl Iterator<Item = &str> {
        self.drawn_on()
            .chain(self.guessed.iter().map(String::as_str))
    }

    /// A message the assistant wrote, stamped with the time now: what it
    /// read through earlier answers goes in `inherited` as it is kept.
    pub fn assistant(text: &str) -> Self {
        Self {
            role: Role::Assistant,
            traced: true,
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
    /// Its messages could not be read to make the excerpt again while the
    /// sensitive notes are closed (phase 20, 8b2): listed with no excerpt,
    /// never the one kept in the vault, and the window says why. Set by
    /// the app as it hands the list out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unreadable: bool,
}

/// The excerpt a conversation's line shows for `messages`: its last
/// message with words, on one line. For a list made from messages some of
/// which were held back (phase 20, 8b2), worked out from those messages
/// and not taken from the line kept in the vault, which may come from an
/// answer that is held now.
pub fn chat_excerpt(messages: &[ChatMessage]) -> String {
    crate::workspace::chat_title_and_excerpt(messages).1
}

/// The messages of a conversation, oldest first. Values that do not read
/// as a message (written by a newer version, say) are skipped. An answer
/// kept with no record of what it read through earlier answers is given
/// one ([`trace_untraced`]).
pub(crate) fn chat_messages_of(doc: &NoteDoc) -> Vec<ChatMessage> {
    let mut messages: Vec<ChatMessage> = doc
        .canvas_elements()
        .into_iter()
        .filter_map(|(id, json)| {
            let mut m: ChatMessage = serde_json::from_str(&json).ok()?;
            m.id = id;
            Some(m)
        })
        .collect();
    trace_untraced(&mut messages);
    messages
}

/// Gives each answer kept with no record of the notes it read through
/// earlier answers ([`ChatMessage::traced`]) every note the answers before
/// it drew on or may have read, as `guessed` (phase 20, 8b2): it may
/// repeat any of them, so it is held while they are guarded, but it is not
/// erased when one is deleted, since it may as well have read none. A
/// memory kept on request is the person's own sentence, and a forgotten
/// answer has no words left; neither is given any.
fn trace_untraced(messages: &mut [ChatMessage]) {
    let mut before: Vec<String> = Vec::new();
    for m in messages.iter_mut().filter(|m| m.role == Role::Assistant) {
        if !m.traced && m.remembered.is_none() && !m.forgotten {
            for id in &before {
                if !m.held_by().any(|own| own == id) {
                    m.guessed.push(id.clone());
                }
            }
            m.traced = true;
        }
        for id in m.held_by() {
            if !before.iter().any(|b| b == id) {
                before.push(id.to_owned());
            }
        }
    }
}

/// The meta value that lists what the conversations still have to forget:
/// notes deleted for good, whose titles and answers go, and memories
/// forgotten or edited, whose "remember" exchange goes. It is a JSON map
/// from the id to the memory's text when this device erased it (an
/// exchange saved before v0.9.47 does not name its memory, so its text is
/// what finds it), or `null`. It is written in the same transaction that
/// deletes the note (here or, through the manifest, on another device), so
/// a crash before the conversations are rewritten leaves the debt, not a
/// title that stays forever.
pub(crate) const CHAT_FORGETS: &str = "chat_forgets";

/// The debt in [`CHAT_FORGETS`]: each id, with the memory's text when it
/// is known.
type Owed = BTreeMap<String, Option<String>>;

/// Adds `gone` to the debt in [`CHAT_FORGETS`], inside the caller's
/// transaction. A text already known is kept.
pub(crate) fn owe_chat_forgets<'a>(
    st: &qn_store::Store,
    gone: impl IntoIterator<Item = (&'a str, Option<String>)>,
) -> qn_store::Result<()> {
    let mut owed = owed_chat_forgets(st)?;
    let before = owed.clone();
    for (id, text) in gone {
        let entry = owed.entry(id.to_owned()).or_default();
        if text.is_some() {
            *entry = text;
        }
    }
    if owed == before {
        return Ok(());
    }
    set_owed(st, &owed)
}

/// What the conversations still have to forget. A value this version
/// cannot read is dropped rather than kept forever.
fn owed_chat_forgets(st: &qn_store::Store) -> qn_store::Result<Owed> {
    crate::history::json_meta(st, CHAT_FORGETS)
}

/// Writes the debt back, or takes it out when nothing is left.
fn set_owed(st: &qn_store::Store, owed: &Owed) -> qn_store::Result<()> {
    crate::history::set_json_meta(st, CHAT_FORGETS, owed, owed.is_empty())
}

/// The debt as the messages are matched against it.
struct Gone {
    /// Notes and memories that are gone.
    ids: BTreeSet<String>,
    /// The text of memories this device erased, for the exchanges that do
    /// not name their memory.
    facts: BTreeSet<String>,
}

impl Gone {
    /// The debt read for matching: every id, and the texts known.
    fn of(owed: &Owed) -> Self {
        Gone {
            ids: owed.keys().cloned().collect(),
            facts: owed.values().flatten().cloned().collect(),
        }
    }

    /// Whether `m` saved a memory that is gone.
    fn saved(&self, m: &ChatMessage) -> bool {
        match (&m.fact, &m.remembered) {
            (Some(id), _) => self.ids.contains(id),
            (None, Some(text)) => self.facts.contains(text),
            (None, None) => false,
        }
    }
}

/// Takes the notes in `gone` out of one message. An answer drawn from any
/// of them loses its text (it may repeat what the note said, cited or
/// not), its citations and the titles of those notes; the other notes it
/// drew from stay, so they can still be opened. A note it was only
/// guessed to have read (`guessed`) is taken off the list and the text
/// stays. Returns whether anything changed: a message already forgotten
/// is left as it is.
fn forget_in_message(m: &mut ChatMessage, gone: &Gone) -> bool {
    let drew = m.drawn_on().any(|id| gone.ids.contains(id));
    let guessed = m.guessed.iter().any(|id| gone.ids.contains(id));
    if !drew && !guessed {
        return false;
    }
    m.guessed.retain(|id| !gone.ids.contains(id));
    if !drew {
        return true;
    }
    m.sources.retain(|s| !gone.ids.contains(&s.note_id));
    m.inherited.retain(|id| !gone.ids.contains(id));
    if m.role == Role::Assistant {
        m.text.clear();
        m.cited.clear();
        m.forgotten = true;
    }
    true
}

/// Messages to write (key and JSON) and keys to take out of a
/// conversation, in one change.
type ChatChange = (Vec<(String, String)>, Vec<String>);

/// How a conversation forgets what is in `gone`, as one change: the
/// messages rewritten, each under its own key, and the keys taken out. An
/// exchange that saved a memory now gone is taken out whole, question
/// and all, since both are the memory's own words.
fn forget_change(doc: &NoteDoc, gone: &Gone) -> Result<ChatChange> {
    let msgs = chat_messages_of(doc);
    let mut puts = Vec::new();
    let mut removes = Vec::new();
    for (i, m) in msgs.iter().enumerate() {
        if m.role == Role::Assistant && gone.saved(m) {
            if let Some(q) = i.checked_sub(1).map(|j| &msgs[j])
                && q.role == Role::User
            {
                removes.push(q.id.clone());
            }
            removes.push(m.id.clone());
            continue;
        }
        let mut m = m.clone();
        if forget_in_message(&mut m, gone) {
            let key = std::mem::take(&mut m.id);
            puts.push((key, serde_json::to_string(&m)?));
        }
    }
    Ok((puts, removes))
}

/// Keys for messages added together to a conversation. They sort by
/// position (see [`next_position`]), then by the batch, then by place in
/// the batch. Two devices that add an exchange at the same point before
/// they sync both keep theirs, and each question stays next to its answer.
pub(crate) fn message_keys(at: usize, n: usize) -> Vec<String> {
    let batch = new_id();
    (0..n).map(|i| format!("{at:06}-{batch}-{i:04}")).collect()
}

/// The position for messages added after `msgs`: past the highest one
/// there, so a new exchange sorts after every older one even when
/// forgetting took messages out (counting them would reuse a position).
pub(crate) fn next_position(msgs: &[ChatMessage]) -> usize {
    msgs.iter()
        .filter_map(|m| m.id.split('-').next()?.parse::<usize>().ok())
        .max()
        .map_or(0, |p| p + 1)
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
    /// manifest, taking `replacing` (its id and old text) out in the same
    /// change, which also leaves the conversations owing to forget the
    /// exchange that saved it. Until that one change is stored, a failure
    /// takes the new memory out without another manifest write, so nothing
    /// is ever half-made or listed twice.
    fn write_fact(&mut self, text: String, replacing: Option<(&str, String)>) -> Result<Fact> {
        let note = self.make_note(None, NoteKind::Memory)?;
        let made = self.set_note_text(&note.id, &text).and_then(|summary| {
            let listed = self.manifest_note(&note.id)?;
            self.write_manifest_with(
                |_, m| {
                    m.put_note(&listed)?;
                    match &replacing {
                        Some((old, _)) => m.remove_note(old),
                        None => Ok(()),
                    }
                },
                |st| match &replacing {
                    Some((old, was)) => owe_chat_forgets(st, [(*old, Some(was.clone()))]),
                    None => Ok(()),
                },
            )?;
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
        let was = self.doc(id)?.text();
        if was == text {
            return self
                .facts()?
                .into_iter()
                .find(|f| f.id == id)
                .ok_or_else(|| CoreError::NotFound(format!("memory {id}")));
        }
        // The new one is written and swapped for the old one in a single
        // manifest change: a failure before it leaves the old one alone.
        // It replaces one already counted, so the limit does not apply.
        let fact = self.write_fact(text, Some((id, was)))?;
        // The edit is made. Wiping the old row is tidying: if it fails,
        // the row is no longer listed, so it is not shown, and it is
        // wiped when the vault is next opened (or synced). The wipe also
        // has the conversations forget the old wording; if it fails, that
        // stays owed and the next opening pays it.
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
                unreadable: false,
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

    /// A new, empty conversation. Tests only: the app starts a conversation
    /// with its first messages, through [`Workspace::start_chat_with`].
    #[cfg(test)]
    pub(crate) fn start_chat(&mut self) -> Result<ChatSummary> {
        let note = self.create_note(None, NoteKind::Chat)?;
        Ok(ChatSummary {
            id: note.id,
            title: String::new(),
            excerpt: String::new(),
            created_at: note.created_at,
            updated_at: note.updated_at,
            unreadable: false,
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
                    unreadable: false,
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
        let mut messages = messages.to_vec();
        self.forget_gone_sources(&mut messages);
        let at = next_position(&chat_messages_of(self.doc(chat_id)?));
        let keys = message_keys(at, messages.len());
        let mut staged = Vec::with_capacity(messages.len());
        for (key, mut stored) in keys.into_iter().zip(messages) {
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
            .and_then(|update| self.store_change_kept(chat_id, update));
        match stored {
            Err(e) => {
                self.docs.remove(chat_id);
                return Err(e);
            }
            // Kept: what follows only tidies, so the messages are not
            // reported as lost (a second try would add them twice).
            Ok(Some(_)) => self.after_stored_change(chat_id),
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

    /// Pays the debt in [`CHAT_FORGETS`]: every conversation forgets the
    /// notes listed there (see [`forget_in_message`]) and the exchanges
    /// that saved a memory listed there. Each conversation is rewritten in
    /// place, message by message under the same keys, so the change merges
    /// with messages another device adds meanwhile, and the other devices
    /// get the clean text through the sync like any edit. The debt is
    /// cleared only once every conversation was rewritten; one that fails
    /// keeps it, and the next deletion, sync or opening of the vault tries
    /// again (a rewrite already made changes nothing).
    pub(crate) fn settle_chat_forgets(&mut self) -> Result<()> {
        let owed = owed_chat_forgets(&self.store)?;
        if owed.is_empty() {
            return Ok(());
        }
        let gone = Gone::of(&owed);
        let mut failed = None;
        for row in self.store.notes_of_kind(NoteKind::Chat)? {
            if gone.ids.contains(&row.id) {
                continue;
            }
            if let Err(e) = self.forget_in_chat(&row.id, &gone) {
                failed.get_or_insert(e);
            }
        }
        if let Some(e) = failed {
            return Err(e);
        }
        // Only what was read: a deletion that came meanwhile stays owed.
        self.store.transaction(|st| {
            let mut left = owed_chat_forgets(st)?;
            left.retain(|id, _| !owed.contains_key(id));
            set_owed(st, &left)
        })?;
        Ok(())
    }

    /// Rewrites the messages of one conversation that drew on a note in
    /// `gone` or saved a memory in it, in one change. Its title and excerpt
    /// are made again without moving it in the list: nobody wrote in it.
    fn forget_in_chat(&mut self, id: &str, gone: &Gone) -> Result<()> {
        #[cfg(test)]
        if std::mem::take(&mut self.fail_chat_forget) {
            return Err(CoreError::Invalid("test: chat forget".into()));
        }
        // Every conversation is read; the ones not open stay out of memory.
        let cached = self.docs.contains_key(id);
        let (puts, removes) = forget_change(self.doc(id)?, gone)?;
        let changed = !puts.is_empty() || !removes.is_empty();
        if changed {
            // What the conversation forgot is still in its history: the
            // history forgets it too, here and, ours as it is, on the
            // server (see `Workspace::settle_note_scrubs`). The debts go in
            // the transaction that stores the change: kept without them, a
            // retry would find nothing to change and never owe them.
            let stored = self.server_history_ours(id).and_then(|fold| {
                let update = self.doc(id)?.canvas_apply(&puts, &removes)?;
                let Some(update) = update else {
                    return Ok(false);
                };
                self.store.transaction(|st| {
                    st.append_update(id, &update, false, None)?;
                    crate::history::owe_scrubs(st, [id])?;
                    if fold {
                        crate::history::owe_folds(st, [id])?;
                    }
                    Ok(())
                })?;
                Ok(true)
            });
            match stored {
                Err(e) => {
                    self.docs.remove(id);
                    return Err(e);
                }
                Ok(true) => self.after_quiet_change(id),
                Ok(false) => {}
            }
        }
        // The list's title and excerpt, made again while they differ from
        // the messages: also after an earlier rewrite that was kept but
        // whose title could not be made, so the debt stays until it is.
        let (title, excerpt) =
            crate::workspace::chat_title_and_excerpt(&chat_messages_of(self.doc(id)?));
        let row = self.store.note(id)?;
        if row.title != title || row.excerpt != excerpt {
            self.summarize(id, false)?;
        }
        if !cached && !changed {
            self.docs.remove(id);
        }
        Ok(())
    }

    /// [`Workspace::settle_chat_forgets`] where a failure only waits for the
    /// next try (the debt is kept): the deletion it follows is already
    /// made, so the failure is said, not returned.
    pub(crate) fn settle_chat_forgets_or_say(&mut self) {
        if let Err(e) = self.settle_chat_forgets() {
            eprintln!(
                "could not have the conversations forget what was deleted, will try again: {e}"
            );
        }
        // The conversations just rewritten owe their history a scrub.
        self.settle_note_scrubs_or_say();
    }

    /// Takes out of messages about to be kept the notes they drew on that
    /// were deleted for good meanwhile (an answer is written without the
    /// vault held, so a note can go before its answer is kept, after the
    /// conversations were rewritten): the answer is kept already forgotten.
    fn forget_gone_sources(&self, messages: &mut [ChatMessage]) {
        let ids: BTreeSet<String> = messages
            .iter()
            .flat_map(ChatMessage::drawn_on)
            .filter(|id| !self.manifest.has_note(id))
            .map(str::to_owned)
            .collect();
        if ids.is_empty() {
            return;
        }
        let gone = Gone {
            ids,
            facts: BTreeSet::new(),
        };
        for m in messages {
            forget_in_message(m, &gone);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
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
            role,
            at: 0,
            ..ChatMessage::user(text)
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
            let puts: Vec<_> = message_keys(next_position(&chat_messages_of(doc)), 2)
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
        assert_eq!(texts_in(&mut ws, &chat.id), ["Pergunta", "Resposta"]);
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
        ws.add_chat_messages(&chat.id, &[ChatMessage::user("Outra pergunta")])
            .unwrap();
        assert_eq!(texts_in(&mut ws, &chat.id), ["Outra pergunta"]);
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert_eq!(texts_in(&mut ws, &chat.id), ["Outra pergunta"]);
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
        assert_eq!(texts_in(&mut ws, &chat.id), ["Pergunta", "Resposta"]);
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
        let note = ws.create_note(None, Kind::Doc).unwrap().id;
        let mut answer = ChatMessage::assistant("Em março [1].");
        answer.sources = vec![ChatSource {
            n: 1,
            note_id: note,
            title: "Consulta".into(),
            seq: 0,
        }];
        answer.cited = vec![1];
        for m in [
            ChatMessage::user("Quando   volto ao\ncardiologista?"),
            answer.clone(),
            ChatMessage::user("E o exame?"),
        ] {
            ws.add_chat_messages(&chat.id, &[m]).unwrap();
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
        // The notes list shows only the note it drew on, not the conversation.
        let notes: Vec<_> = ws.notes(None).unwrap().into_iter().map(|n| n.id).collect();
        assert_eq!(notes, [msgs[1].sources[0].note_id.clone()]);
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
            ws.add_chat_messages(&chat_id, &[ChatMessage::user("Oi?")])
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
        ws.add_chat_messages(&chat.id, &[ChatMessage::user("segredo")])
            .unwrap();
        ws.delete_chat(&chat.id).unwrap();
        assert!(ws.chats().unwrap().is_empty());
        assert!(ws.store().updates(&chat.id).unwrap().is_empty());
    }

    /// Two new notes `a` and `b`, and a conversation with two answers: the
    /// first drew on `a` and `b`, the second (the last message) only on `a`.
    /// Returns `(a, b, chat)`.
    fn chat_citing(ws: &mut Workspace) -> (String, String, String) {
        let a = ws.create_note(None, Kind::Doc).unwrap().id;
        let b = ws.create_note(None, Kind::Doc).unwrap().id;
        let (a, b) = (a.as_str(), b.as_str());
        let source = |n, note_id: &str, title: &str| ChatSource {
            n,
            note_id: note_id.into(),
            title: title.into(),
            seq: 0,
        };
        let mut first = ChatMessage::assistant("Em março [1], com o eletro [2].");
        first.sources = vec![source(1, a, "Consulta secreta"), source(2, b, "Exames")];
        first.cited = vec![1, 2];
        let mut last = ChatMessage::assistant("A dose foi ajustada [1].");
        last.sources = vec![source(1, a, "Consulta secreta")];
        last.cited = vec![1];
        let (chat, _) = ws
            .start_chat_with(&[
                ChatMessage::user("Quando volto ao cardiologista?"),
                first,
                ChatMessage::user("E a dose?"),
                last,
            ])
            .unwrap();
        (a.to_owned(), b.to_owned(), chat.id)
    }

    /// Checks that the conversation forgot `a` and kept `b`.
    fn forgot(ws: &mut Workspace, chat: &str, b: &str) {
        let msgs = ws.chat(chat).unwrap();
        assert_eq!(msgs[0].text, "Quando volto ao cardiologista?");
        assert_eq!(msgs[2].text, "E a dose?");
        for m in [&msgs[1], &msgs[3]] {
            assert!(m.forgotten);
            assert!(m.text.is_empty());
            assert!(m.cited.is_empty());
        }
        let kept: Vec<_> = msgs[1].sources.iter().map(|s| s.note_id.as_str()).collect();
        assert_eq!(kept, [b]);
        assert!(msgs[3].sources.is_empty());
        let json = serde_json::to_string(&msgs).unwrap();
        assert!(!json.contains("Consulta secreta") && !json.contains("dose foi"));
        let listed = ws.chats().unwrap();
        assert_eq!(listed[0].excerpt, "E a dose?");
        assert!(ws.store().meta(CHAT_FORGETS).unwrap().is_none());
    }

    #[test]
    fn a_note_deleted_for_good_leaves_the_conversations() {
        let (_d, mut ws) = ws();
        let (a, b, chat) = chat_citing(&mut ws);
        let before = ws.chats().unwrap()[0].updated_at;
        ws.trash_note(&a).unwrap();
        ws.purge_note(&a).unwrap();
        forgot(&mut ws, &chat, &b);
        // Nobody wrote in it: it keeps its place in the list.
        assert_eq!(ws.chats().unwrap()[0].updated_at, before);
        // A note it never drew on changes nothing in it.
        let updates = ws.store().updates(&chat).unwrap().len();
        let c = ws.create_note(None, Kind::Doc).unwrap().id;
        ws.trash_note(&c).unwrap();
        ws.purge_note(&c).unwrap();
        assert_eq!(ws.store().updates(&chat).unwrap().len(), updates);
        // The other source goes when its note goes.
        ws.trash_note(&b).unwrap();
        ws.purge_note(&b).unwrap();
        assert_eq!(ws.chat(&chat).unwrap()[1].sources, vec![]);
    }

    #[test]
    fn a_note_deleted_on_another_device_leaves_the_conversations_here() {
        let (_d, mut ws) = ws();
        let (a, b, chat) = chat_citing(&mut ws);
        // What the manifest brings when another device deleted it.
        ws.write_manifest(|_, m| m.remove_note(&a)).unwrap();
        let erased = ws.project_manifest().unwrap();
        assert!(erased.contains(&a));
        forgot(&mut ws, &chat, &b);
    }

    #[test]
    fn a_rewrite_that_fails_stays_owed_until_the_vault_opens_again() {
        let (d, mut ws) = ws();
        let (a, b, chat) = chat_citing(&mut ws);
        ws.trash_note(&a).unwrap();
        ws.fail_chat_forget = true;
        // The note goes all the same; the conversation owes it.
        ws.purge_note(&a).unwrap();
        assert!(ws.store().note(&a).is_err());
        assert_eq!(ws.chat(&chat).unwrap()[3].text, "A dose foi ajustada [1].");
        assert!(ws.store().meta(CHAT_FORGETS).unwrap().is_some());
        drop(ws);
        let mut ws = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        forgot(&mut ws, &chat, &b);
    }

    #[test]
    fn a_conversation_forgets_without_losing_what_another_device_added() {
        let gone = Gone::of(&Owed::from([("nota-apagada".to_owned(), None)]));
        let mut answer = said(Role::Assistant, "Segundo a nota [1].");
        answer.sources = vec![ChatSource {
            n: 1,
            note_id: "nota-apagada".into(),
            title: "Segredo".into(),
            seq: 0,
        }];
        let here = NoteDoc::new(1).unwrap();
        let puts: Vec<_> = message_keys(0, 2)
            .into_iter()
            .zip([said(Role::User, "Pergunta"), answer])
            .map(|(k, m)| (k, serde_json::to_string(&m).unwrap()))
            .collect();
        here.canvas_apply(&puts, &[]).unwrap();
        let there = NoteDoc::new(2).unwrap();
        there.import(&here.export_all().unwrap()).unwrap();
        // Offline, the other device asks again while this one forgets.
        let more: Vec<_> = message_keys(2, 1)
            .into_iter()
            .zip([said(Role::User, "Outra pergunta")])
            .map(|(k, m)| (k, serde_json::to_string(&m).unwrap()))
            .collect();
        there.canvas_apply(&more, &[]).unwrap();
        let (puts, removes) = forget_change(&here, &gone).unwrap();
        here.canvas_apply(&puts, &removes).unwrap();
        // Forgetting twice writes nothing.
        assert_eq!(forget_change(&here, &gone).unwrap(), (vec![], vec![]));
        there.import(&here.export_all().unwrap()).unwrap();
        here.import(&there.export_all().unwrap()).unwrap();
        for doc in [&here, &there] {
            let msgs = chat_messages_of(doc);
            let texts: Vec<_> = msgs.iter().map(|m| m.text.as_str()).collect();
            assert_eq!(texts, ["Pergunta", "", "Outra pergunta"]);
            assert!(msgs[1].forgotten && msgs[1].sources.is_empty());
        }
    }

    /// A conversation where `fact` was saved, between two other exchanges.
    /// `named` says whether the saving answer names its memory (exchanges
    /// saved before v0.9.47 do not).
    pub(crate) fn chat_saving(ws: &mut Workspace, fact: &Fact, named: bool) -> String {
        let mut saved = ChatMessage::assistant(&fact.text);
        saved.remembered = Some(fact.text.clone());
        saved.fact = named.then(|| fact.id.clone());
        let (chat, _) = ws
            .start_chat_with(&[
                ChatMessage::user("Oi"),
                ChatMessage::assistant("Olá"),
                ChatMessage::user(&format!("lembre que {}", fact.text)),
                saved,
                ChatMessage::user("E agora?"),
                ChatMessage::assistant("Pronto"),
            ])
            .unwrap();
        chat.id
    }

    /// The texts of a conversation's messages, in order.
    fn texts_in(ws: &mut Workspace, chat: &str) -> Vec<String> {
        ws.chat(chat).unwrap().into_iter().map(|m| m.text).collect()
    }

    /// Checks that the conversation lost the exchange that saved a memory,
    /// and only it.
    pub(crate) fn lost_the_exchange(ws: &mut Workspace, chat: &str) {
        let msgs = ws.chat(chat).unwrap();
        let texts: Vec<_> = msgs.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["Oi", "Olá", "E agora?", "Pronto"]);
        assert!(!serde_json::to_string(&msgs).unwrap().contains("losartana"));
    }

    #[test]
    fn forgetting_a_memory_takes_its_exchange_out_of_the_conversations() {
        let (_d, mut ws) = ws();
        let fact = ws.remember("Tomo losartana às 8h").unwrap();
        let other = ws.remember("Prefiro respostas curtas").unwrap();
        let named = chat_saving(&mut ws, &fact, true);
        let older = chat_saving(&mut ws, &fact, false);
        let kept = chat_saving(&mut ws, &other, true);
        ws.forget_fact(&fact.id).unwrap();
        lost_the_exchange(&mut ws, &named);
        lost_the_exchange(&mut ws, &older);
        assert_eq!(ws.chat(&kept).unwrap().len(), 6);
        assert!(ws.store().meta(CHAT_FORGETS).unwrap().is_none());
    }

    #[test]
    fn editing_a_memory_takes_the_old_wording_out_of_the_conversations() {
        let (_d, mut ws) = ws();
        let fact = ws.remember("Tomo losartana às 8h").unwrap();
        let named = chat_saving(&mut ws, &fact, true);
        let older = chat_saving(&mut ws, &fact, false);
        ws.edit_fact(&fact.id, "Tomo o remédio às 9h").unwrap();
        lost_the_exchange(&mut ws, &named);
        lost_the_exchange(&mut ws, &older);
    }

    #[test]
    fn a_memory_forgotten_on_another_device_takes_its_exchange_out_here() {
        let (_d, mut ws) = ws();
        let fact = ws.remember("Tomo losartana às 8h").unwrap();
        let chat = chat_saving(&mut ws, &fact, true);
        // Saved before exchanges named their memory: found by its text,
        // read here before the memory is erased.
        let older = chat_saving(&mut ws, &fact, false);
        ws.write_manifest(|_, m| m.remove_note(&fact.id)).unwrap();
        ws.project_manifest().unwrap();
        lost_the_exchange(&mut ws, &chat);
        lost_the_exchange(&mut ws, &older);
    }

    #[test]
    fn a_memory_that_could_not_be_read_is_not_erased_until_it_is() {
        let (_d, mut ws) = ws();
        let fact = ws.remember("Tomo losartana às 8h").unwrap();
        let older = chat_saving(&mut ws, &fact, false);
        ws.write_manifest(|_, m| m.remove_note(&fact.id)).unwrap();
        // Without its text the old exchange could never be found again:
        // the projection stops, and the memory stays until it is read.
        ws.fail_fact_read = true;
        assert!(ws.project_manifest().is_err());
        assert!(ws.store().note(&fact.id).is_ok());
        ws.project_manifest().unwrap();
        lost_the_exchange(&mut ws, &older);
    }

    /// A note deleted on another device whose rewrite failed during the
    /// sync that brought it: gives the note still cited and the
    /// conversation, with the debt left owed.
    fn owed_after_a_failed_sync(ws: &mut Workspace) -> (String, String) {
        let (a, b, chat) = chat_citing(ws);
        ws.write_manifest(|_, m| m.remove_note(&a)).unwrap();
        ws.fail_chat_forget = true;
        ws.project_manifest().unwrap();
        assert!(ws.store().meta(CHAT_FORGETS).unwrap().is_some());
        (b, chat)
    }

    #[test]
    fn a_rewrite_that_fails_during_a_sync_is_tried_again_by_the_next_one() {
        let (_d, mut ws) = ws();
        let (b, chat) = owed_after_a_failed_sync(&mut ws);
        // The next sync erases nothing new and still pays the debt.
        assert!(ws.project_manifest().unwrap().is_empty());
        forgot(&mut ws, &chat, &b);
    }

    #[test]
    fn a_rewrite_that_fails_is_tried_again_by_a_poll_without_a_new_manifest() {
        let (_d, mut ws) = ws();
        let (b, chat) = owed_after_a_failed_sync(&mut ws);
        // Nothing more comes from the other devices: the next poll pays it.
        ws.sync_poll(&mut crate::sync::SyncSession::ready_for_tests())
            .unwrap();
        assert!(ws.store().meta(CHAT_FORGETS).unwrap().is_none());
        forgot(&mut ws, &chat, &b);
    }

    #[test]
    fn a_title_that_could_not_be_remade_keeps_the_debt_until_it_is() {
        let (_d, mut ws) = ws();
        let fact = ws.remember("Tomo losartana às 8h").unwrap();
        let mut saved = ChatMessage::assistant(&fact.text);
        saved.remembered = Some(fact.text.clone());
        saved.fact = Some(fact.id.clone());
        let (chat, _) = ws
            .start_chat_with(&[ChatMessage::user("lembre que Tomo losartana às 8h"), saved])
            .unwrap();
        ws.add_chat_messages(
            &chat.id,
            &[ChatMessage::user("Oi"), ChatMessage::assistant("Olá")],
        )
        .unwrap();
        ws.fail_summarize = true;
        ws.forget_fact(&fact.id).unwrap();
        // The exchange is out, but the list still shows it: still owed.
        assert_eq!(ws.chat(&chat.id).unwrap().len(), 2);
        assert!(ws.chats().unwrap()[0].title.contains("losartana"));
        assert!(ws.store().meta(CHAT_FORGETS).unwrap().is_some());
        // The next try has nothing to rewrite and still remakes the title.
        ws.settle_chat_forgets().unwrap();
        assert_eq!(ws.chats().unwrap()[0].title, "Oi");
        assert!(ws.store().meta(CHAT_FORGETS).unwrap().is_none());
    }

    #[test]
    fn an_answer_kept_after_its_note_was_deleted_is_kept_forgotten() {
        let (_d, mut ws) = ws();
        let a = ws.create_note(None, Kind::Doc).unwrap().id;
        let b = ws.create_note(None, Kind::Doc).unwrap().id;
        // The answer was written while `a` was being deleted.
        ws.trash_note(&a).unwrap();
        ws.purge_note(&a).unwrap();
        let source = |n, note_id: &str| ChatSource {
            n,
            note_id: note_id.into(),
            title: "Título".into(),
            seq: 0,
        };
        let mut answer = ChatMessage::assistant("Segundo a nota [1] e [2].");
        answer.sources = vec![source(1, &a), source(2, &b)];
        answer.cited = vec![1, 2];
        let mut fine = ChatMessage::assistant("Só a outra [1].");
        fine.sources = vec![source(1, &b)];
        // Drew on `a` only through an earlier answer: it goes too.
        let mut through = ChatMessage::assistant("Como disse antes [1].");
        through.sources = vec![source(1, &b)];
        through.inherited = vec![a.clone()];
        let (chat, _) = ws
            .start_chat_with(&[
                ChatMessage::user("Pergunta"),
                answer,
                ChatMessage::user("Outra"),
                fine.clone(),
                ChatMessage::user("E então?"),
                through,
            ])
            .unwrap();
        let msgs = ws.chat(&chat.id).unwrap();
        assert!(msgs[1].forgotten && msgs[1].text.is_empty() && msgs[1].cited.is_empty());
        assert_eq!(msgs[1].sources, vec![source(2, &b)]);
        assert_eq!(msgs[3].text, fine.text);
        assert!(!msgs[3].forgotten);
        assert!(msgs[5].forgotten && msgs[5].text.is_empty() && msgs[5].inherited.is_empty());
        assert_eq!(msgs[5].sources, vec![source(1, &b)]);
    }

    /// An answer kept before v0.10.20 has no record of the notes it read
    /// through earlier answers: read back, it is guessed to have read every
    /// note the answers before it drew on, so marking one holds it; a
    /// recorded empty list stays empty, and the person's own memory
    /// sentence is given nothing.
    #[test]
    fn an_answer_kept_with_no_record_is_guessed_to_read_what_came_before() {
        let (_d, mut ws) = ws();
        let guarded = ws.create_note(None, Kind::Doc).unwrap().id;
        let open = ws.create_note(None, Kind::Doc).unwrap().id;
        let source = |note_id: &str| ChatSource {
            n: 1,
            note_id: note_id.into(),
            title: "Título".into(),
            seq: 0,
        };
        let mut first = ChatMessage::assistant("Segundo a nota [1].");
        first.sources = vec![source(&guarded)];
        // Kept by an older version: no record of what it read.
        let mut old = ChatMessage::assistant("Como disse antes [1].");
        old.sources = vec![source(&open)];
        old.traced = false;
        // Kept now, having read nothing earlier.
        let mut recorded = ChatMessage::assistant("Outra coisa [1].");
        recorded.sources = vec![source(&open)];
        let mut memory = ChatMessage::assistant("Vou lembrar.");
        memory.remembered = Some("Moro em Campinas".into());
        memory.traced = false;
        let (chat, _) = ws
            .start_chat_with(&[
                ChatMessage::user("Pergunta"),
                first,
                ChatMessage::user("E então?"),
                old,
                ChatMessage::user("Outra"),
                recorded,
                ChatMessage::user("Lembre"),
                memory,
            ])
            .unwrap();
        let msgs = ws.chat(&chat.id).unwrap();
        assert_eq!(msgs[3].guessed, vec![guarded.clone()]);
        assert!(
            msgs[3].inherited.is_empty(),
            "a guess was taken as a record"
        );
        assert!(msgs[3].held_by().any(|id| id == guarded));
        assert!(msgs[3].traced);
        assert!(msgs[5].guessed.is_empty(), "a recorded list was widened");
        assert!(msgs[7].guessed.is_empty(), "a memory was given notes");
    }

    /// A guess holds an answer and never erases it: deleting a note an old
    /// answer was only guessed to have read takes the note off its list and
    /// keeps its words, while the answer that cited it loses them; an answer
    /// that read the old one is guessed to have read the same.
    #[test]
    fn deleting_a_note_only_guessed_keeps_the_old_answer() {
        let (_d, mut ws) = ws();
        let gone = ws.create_note(None, Kind::Doc).unwrap().id;
        let open = ws.create_note(None, Kind::Doc).unwrap().id;
        let source = |note_id: &str| ChatSource {
            n: 1,
            note_id: note_id.into(),
            title: "Título".into(),
            seq: 0,
        };
        let mut first = ChatMessage::assistant("Segundo a nota [1].");
        first.sources = vec![source(&gone)];
        // Kept by an older version, saying the notes did not have it.
        let mut old = ChatMessage::assistant("Não está nas suas notas.");
        old.not_found = true;
        old.traced = false;
        let (chat, _) = ws
            .start_chat_with(&[
                ChatMessage::user("Pergunta"),
                first,
                ChatMessage::user("Outra"),
                old,
            ])
            .unwrap();
        // Read back, it carries the guess, and an answer that read it is
        // guessed to have read the same.
        let mut read = ws.chat(&chat.id).unwrap();
        assert_eq!(read[3].guessed, vec![gone.clone()]);
        let mut next = ChatMessage::assistant("Como antes [1].");
        next.sources = vec![source(&open)];
        next.guessed.clone_from(&read[3].guessed);
        ws.add_chat_messages(&chat.id, &[ChatMessage::user("E agora?"), next])
            .unwrap();
        ws.trash_note(&gone).unwrap();
        ws.purge_note(&gone).unwrap();
        read = ws.chat(&chat.id).unwrap();
        assert!(read[1].forgotten && read[1].text.is_empty());
        assert!(!read[3].forgotten, "a guess erased an answer");
        assert_eq!(read[3].text, "Não está nas suas notas.");
        assert!(read[3].guessed.is_empty(), "{:?}", read[3].guessed);
        assert!(!read[5].forgotten && read[5].text == "Como antes [1].");
        assert!(read[5].guessed.is_empty(), "{:?}", read[5].guessed);
        assert!(ws.store().meta(CHAT_FORGETS).unwrap().is_none());
    }

    #[test]
    fn a_new_exchange_sorts_after_the_older_ones_once_some_were_forgotten() {
        let (_d, mut ws) = ws();
        let x = ws.remember("Tomo losartana às 8h").unwrap();
        let y = ws.remember("Moro em Campinas").unwrap();
        let pair = |fact: &Fact| {
            let mut saved = ChatMessage::assistant(&fact.text);
            saved.remembered = Some(fact.text.clone());
            saved.fact = Some(fact.id.clone());
            [
                ChatMessage::user(&format!("lembre que {}", fact.text)),
                saved,
            ]
        };
        let (chat, _) = ws.start_chat_with(&pair(&x)).unwrap();
        ws.add_chat_messages(&chat.id, &pair(&y)).unwrap();
        ws.add_chat_messages(
            &chat.id,
            &[ChatMessage::user("Oi"), ChatMessage::assistant("Olá")],
        )
        .unwrap();
        ws.forget_fact(&x.id).unwrap();
        ws.forget_fact(&y.id).unwrap();
        ws.add_chat_messages(
            &chat.id,
            &[
                ChatMessage::user("Nova"),
                ChatMessage::assistant("Resposta"),
            ],
        )
        .unwrap();
        assert_eq!(
            texts_in(&mut ws, &chat.id),
            ["Oi", "Olá", "Nova", "Resposta"]
        );
    }

    #[test]
    fn a_message_too_long_is_refused() {
        let (_d, mut ws) = ws();
        let chat = ws.start_chat().unwrap();
        let long = ChatMessage::user(&"x".repeat(MAX_MESSAGE_CHARS + 1));
        assert!(ws.add_chat_messages(&chat.id, &[long]).is_err());
    }
}
