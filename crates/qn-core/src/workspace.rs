use std::collections::HashMap;
use std::path::{Path, PathBuf};

use qn_crypto::{
    CryptoError, Identity, KdfParams, MasterKey, NoteKey, PublicIdentity, RecoveryPhrase, Vault,
    VaultHeader, WrappedNoteKey,
};
use qn_store::{Folder, NoteKind, NoteRow, Store};
use serde::Serialize;

use crate::{CoreError, NoteDoc, Result, TextEdit, new_id, now_ms};

const HEADER_FILE: &str = "vault.json";
const DB_FILE: &str = "notes.db";
/// Fold updates into a snapshot once a note has this many.
const COMPACT_AFTER: usize = 200;
const EXCERPT_CHARS: usize = 160;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NoteSummary {
    pub id: String,
    pub folder_id: Option<String>,
    pub kind: &'static str,
    pub title: String,
    pub excerpt: String,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub trashed: bool,
}

impl From<NoteRow> for NoteSummary {
    fn from(r: NoteRow) -> Self {
        Self {
            id: r.id,
            folder_id: r.folder_id,
            kind: match r.kind {
                NoteKind::Doc => "doc",
                NoteKind::Canvas => "canvas",
            },
            title: r.title,
            excerpt: r.excerpt,
            pinned: r.pinned,
            created_at: r.created_at,
            updated_at: r.updated_at,
            trashed: r.trashed_at.is_some(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NoteContent {
    pub note: NoteSummary,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SearchHit {
    pub note: NoteSummary,
    pub snippet: String,
}

/// An unlocked vault. Dropping it wipes the keys from memory.
pub struct Workspace {
    dir: PathBuf,
    header: VaultHeader,
    mk: MasterKey,
    identity: Identity,
    store: Store,
    peer: u64,
    docs: HashMap<String, NoteDoc>,
}

impl std::fmt::Debug for Workspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workspace")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl Workspace {
    pub fn exists(dir: &Path) -> bool {
        dir.join(HEADER_FILE).is_file()
    }

    /// Creates a new vault in `dir`. Show the returned phrase to the user
    /// once; it is the only way back in without the password.
    pub fn create(dir: &Path, password: &str, kdf: KdfParams) -> Result<(Self, RecoveryPhrase)> {
        if Self::exists(dir) {
            return Err(CoreError::VaultExists);
        }
        if password.chars().count() < 8 {
            return Err(CoreError::Invalid(
                "the password needs at least 8 characters".into(),
            ));
        }
        std::fs::create_dir_all(dir)?;
        let (header, mk, phrase) = Vault::create(password, kdf)?;
        write_header(dir, &header)?;
        let ws = Self::open(dir, header, mk)?;
        Ok((ws, phrase))
    }

    pub fn unlock(dir: &Path, password: &str) -> Result<Self> {
        let header = read_header(dir)?;
        let mk = Vault::unlock(&header, password, 0).map_err(|e| match e {
            CryptoError::Decrypt => CoreError::WrongPassword,
            other => other.into(),
        })?;
        Self::open(dir, header, mk)
    }

    /// Opens the vault with the recovery phrase and sets a new password.
    pub fn recover(dir: &Path, phrase: &str, new_password: &str, kdf: KdfParams) -> Result<Self> {
        let header = read_header(dir)?;
        let phrase = RecoveryPhrase::parse(phrase).map_err(|_| CoreError::WrongRecoveryPhrase)?;
        let mk = Vault::recover(&header, &phrase, 0).map_err(|e| match e {
            CryptoError::Decrypt => CoreError::WrongRecoveryPhrase,
            other => other.into(),
        })?;
        let mut ws = Self::open(dir, header, mk)?;
        ws.change_password(new_password, kdf)?;
        Ok(ws)
    }

    fn open(dir: &Path, header: VaultHeader, mk: MasterKey) -> Result<Self> {
        let store = Store::open(&dir.join(DB_FILE), &mk.database_key())?;
        // Rollback guard: the database (encrypted, local) remembers the
        // newest header generation this device has seen.
        let seen = store
            .meta("seen_generation")?
            .and_then(|v| v.try_into().ok())
            .map(u64::from_be_bytes)
            .unwrap_or(0);
        if header.generation < seen {
            return Err(CoreError::StaleVault);
        }
        store.set_meta("seen_generation", &header.generation.to_be_bytes())?;
        let peer = match store.meta("peer_id")? {
            Some(v) if v.len() == 8 => u64::from_be_bytes(v.try_into().expect("8 bytes")),
            _ => {
                let p = u64::from_be_bytes(qn_crypto::random_bytes()?);
                store.set_meta("peer_id", &p.to_be_bytes())?;
                p
            }
        };
        let identity = Identity::from_master(&mk);
        Ok(Self {
            dir: dir.to_owned(),
            header,
            mk,
            identity,
            store,
            peer,
            docs: HashMap::new(),
        })
    }

    pub fn change_password(&mut self, new_password: &str, kdf: KdfParams) -> Result<()> {
        if new_password.chars().count() < 8 {
            return Err(CoreError::Invalid(
                "the password needs at least 8 characters".into(),
            ));
        }
        let next = Vault::change_password(&self.header, &self.mk, new_password, kdf)?;
        write_header(&self.dir, &next)?;
        self.store
            .set_meta("seen_generation", &next.generation.to_be_bytes())?;
        self.header = next;
        Ok(())
    }

    /// Issues a new recovery phrase; the old one stops opening this vault.
    pub fn rotate_recovery(&mut self) -> Result<RecoveryPhrase> {
        let (next, phrase) = Vault::rotate_recovery(&self.header, &self.mk)?;
        write_header(&self.dir, &next)?;
        self.store
            .set_meta("seen_generation", &next.generation.to_be_bytes())?;
        self.header = next;
        Ok(phrase)
    }

    pub fn public_identity(&self) -> PublicIdentity {
        self.identity.public()
    }

    pub fn header(&self) -> &VaultHeader {
        &self.header
    }

    // ---------------------------------------------------------------- folders

    pub fn folders(&self) -> Result<Vec<Folder>> {
        Ok(self.store.folders()?)
    }

    pub fn create_folder(&self, name: &str, parent_id: Option<&str>) -> Result<Folder> {
        let name = clean_name(name)?;
        if let Some(p) = parent_id {
            self.require_folder(p)?;
        }
        let sort = self.store.folders()?.len() as i64;
        let f = Folder {
            id: new_id(),
            parent_id: parent_id.map(Into::into),
            name,
            sort,
        };
        self.store.put_folder(&f)?;
        Ok(f)
    }

    pub fn rename_folder(&self, id: &str, name: &str) -> Result<Folder> {
        let mut f = self.require_folder(id)?;
        f.name = clean_name(name)?;
        self.store.put_folder(&f)?;
        Ok(f)
    }

    /// Moves a folder under another (or to the root). Refuses cycles.
    pub fn move_folder(&self, id: &str, parent_id: Option<&str>) -> Result<Folder> {
        let mut f = self.require_folder(id)?;
        if let Some(p) = parent_id {
            let all = self.store.folders()?;
            let mut cursor = Some(p.to_owned());
            while let Some(c) = cursor {
                if c == id {
                    return Err(CoreError::Invalid(
                        "a folder cannot go inside itself".into(),
                    ));
                }
                cursor = all
                    .iter()
                    .find(|x| x.id == c)
                    .and_then(|x| x.parent_id.clone());
            }
            self.require_folder(p)?;
        }
        f.parent_id = parent_id.map(Into::into);
        self.store.put_folder(&f)?;
        Ok(f)
    }

    pub fn delete_folder(&self, id: &str) -> Result<()> {
        Ok(self.store.delete_folder(id)?)
    }

    fn require_folder(&self, id: &str) -> Result<Folder> {
        self.store
            .folders()?
            .into_iter()
            .find(|f| f.id == id)
            .ok_or_else(|| CoreError::NotFound(format!("folder {id}")))
    }

    // ------------------------------------------------------------------ notes

    pub fn create_note(&mut self, folder_id: Option<&str>, kind: NoteKind) -> Result<NoteSummary> {
        if let Some(f) = folder_id {
            self.require_folder(f)?;
        }
        let id = new_id();
        let now = now_ms();
        let row = NoteRow {
            id: id.clone(),
            folder_id: folder_id.map(Into::into),
            kind,
            title: String::new(),
            excerpt: String::new(),
            pinned: false,
            created_at: now,
            updated_at: now,
            trashed_at: None,
            key_version: 1,
        };
        let key = NoteKey::generate()?;
        let wrapped = key.wrap(&self.mk, &id)?;
        self.store.put_note(&row)?;
        self.store
            .put_note_key(&id, wrapped.version, &serde_json::to_vec(&wrapped)?)?;
        self.docs.insert(id.clone(), NoteDoc::new(self.peer)?);
        Ok(row.into())
    }

    pub fn notes(&self, folder: Option<&str>) -> Result<Vec<NoteSummary>> {
        Ok(self
            .store
            .notes(folder)?
            .into_iter()
            .map(Into::into)
            .collect())
    }

    pub fn trashed(&self) -> Result<Vec<NoteSummary>> {
        Ok(self.store.trashed()?.into_iter().map(Into::into).collect())
    }

    pub fn read_note(&mut self, id: &str) -> Result<NoteContent> {
        let row = self.store.note(id)?;
        let body = self.doc(id)?.text();
        Ok(NoteContent {
            note: row.into(),
            body,
        })
    }

    /// Applies editor edits, persists the CRDT update and refreshes the
    /// title, excerpt and search index. Returns the new summary.
    pub fn edit_note(&mut self, id: &str, edits: &[TextEdit]) -> Result<NoteSummary> {
        let update = self.doc(id)?.apply_edits(edits)?;
        self.after_change(id, update)
    }

    /// Replaces the whole body (paste, import). Only the diff is stored.
    pub fn set_note_text(&mut self, id: &str, text: &str) -> Result<NoteSummary> {
        let update = self.doc(id)?.set_text(text)?;
        self.after_change(id, update)
    }

    pub fn canvas_elements(&mut self, id: &str) -> Result<Vec<(String, String)>> {
        Ok(self.doc(id)?.canvas_elements())
    }

    pub fn canvas_put(&mut self, id: &str, element_id: &str, json: &str) -> Result<NoteSummary> {
        serde_json::from_str::<serde_json::Value>(json)?;
        let update = self.doc(id)?.canvas_put(element_id, json)?;
        self.after_change(id, update)
    }

    pub fn canvas_remove(&mut self, id: &str, element_id: &str) -> Result<NoteSummary> {
        let update = self.doc(id)?.canvas_remove(element_id)?;
        self.after_change(id, update)
    }

    pub fn canvas_apply(
        &mut self,
        id: &str,
        puts: &[(String, String)],
        removes: &[String],
    ) -> Result<NoteSummary> {
        for (_, json) in puts {
            serde_json::from_str::<serde_json::Value>(json)?;
        }
        let update = self.doc(id)?.canvas_apply(puts, removes)?;
        self.after_change(id, update)
    }

    /// Merges an update received from sync or a collaborator.
    pub fn import_update(&mut self, id: &str, update: &[u8]) -> Result<NoteSummary> {
        self.doc(id)?.import(update)?;
        self.store.append_update(id, update, true)?;
        self.refresh_summary(id)
    }

    pub fn rename_note_folder(&self, id: &str, folder_id: Option<&str>) -> Result<NoteSummary> {
        if let Some(f) = folder_id {
            self.require_folder(f)?;
        }
        let mut row = self.store.note(id)?;
        row.folder_id = folder_id.map(Into::into);
        row.updated_at = now_ms();
        self.store.put_note(&row)?;
        Ok(row.into())
    }

    pub fn set_pinned(&self, id: &str, pinned: bool) -> Result<NoteSummary> {
        let mut row = self.store.note(id)?;
        row.pinned = pinned;
        self.store.put_note(&row)?;
        Ok(row.into())
    }

    pub fn trash_note(&self, id: &str) -> Result<NoteSummary> {
        let mut row = self.store.note(id)?;
        row.trashed_at = Some(now_ms());
        self.store.put_note(&row)?;
        Ok(row.into())
    }

    pub fn restore_note(&self, id: &str) -> Result<NoteSummary> {
        let mut row = self.store.note(id)?;
        row.trashed_at = None;
        self.store.put_note(&row)?;
        Ok(row.into())
    }

    /// Deletes a note for good. Only notes already in the trash.
    pub fn purge_note(&mut self, id: &str) -> Result<()> {
        let row = self.store.note(id)?;
        if row.trashed_at.is_none() {
            return Err(CoreError::Invalid(
                "move the note to the trash first".into(),
            ));
        }
        self.docs.remove(id);
        Ok(self.store.purge_note(id)?)
    }

    pub fn search(&self, query: &str) -> Result<Vec<SearchHit>> {
        let mut out = Vec::new();
        for (id, snippet) in self.store.search(query, 50)? {
            if let Ok(row) = self.store.note(&id) {
                out.push(SearchHit {
                    note: row.into(),
                    snippet,
                });
            }
        }
        Ok(out)
    }

    /// The note's current key, for sync and sharing.
    pub fn note_key(&self, id: &str) -> Result<NoteKey> {
        let (_, raw) = self
            .store
            .note_keys(id)?
            .pop()
            .ok_or_else(|| CoreError::NotFound(format!("key for note {id}")))?;
        let wrapped: WrappedNoteKey = serde_json::from_slice(&raw)?;
        Ok(wrapped.unwrap(&self.mk)?)
    }

    /// Full CRDT state of a note, e.g. for a first sync.
    pub fn note_snapshot(&mut self, id: &str) -> Result<Vec<u8>> {
        self.doc(id)?.snapshot()
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    // --------------------------------------------------------------- internal

    fn doc(&mut self, id: &str) -> Result<&NoteDoc> {
        if !self.docs.contains_key(id) {
            self.store.note(id)?;
            let snapshot = self.store.snapshot(id)?;
            let updates: Vec<Vec<u8>> = self
                .store
                .updates(id)?
                .into_iter()
                .map(|u| u.data)
                .collect();
            let doc = NoteDoc::load(self.peer, snapshot.as_deref(), &updates)?;
            self.docs.insert(id.to_owned(), doc);
        }
        Ok(self.docs.get(id).expect("inserted above"))
    }

    fn after_change(&mut self, id: &str, update: Option<Vec<u8>>) -> Result<NoteSummary> {
        let Some(update) = update else {
            return Ok(self.store.note(id)?.into());
        };
        let seq = self.store.append_update(id, &update, false)?;
        let summary = self.refresh_summary(id)?;
        self.maybe_compact(id, seq)?;
        Ok(summary)
    }

    fn refresh_summary(&mut self, id: &str) -> Result<NoteSummary> {
        let mut row = self.store.note(id)?;
        let (title, excerpt, index_body) = match row.kind {
            NoteKind::Doc => {
                let body = self.doc(id)?.text();
                let (t, e) = title_and_excerpt(&body);
                (t, e, body)
            }
            NoteKind::Canvas => {
                let texts = self
                    .doc(id)?
                    .canvas_elements()
                    .into_iter()
                    .filter_map(|(_, j)| {
                        serde_json::from_str::<serde_json::Value>(&j)
                            .ok()
                            .and_then(|v| v.get("text").and_then(|t| t.as_str()).map(str::to_owned))
                    });
                let all: Vec<String> = texts.collect();
                let title = all.first().cloned().unwrap_or_default();
                (
                    title.chars().take(80).collect(),
                    String::new(),
                    all.join("\n"),
                )
            }
        };
        row.title = title;
        row.excerpt = excerpt;
        row.updated_at = now_ms();
        self.store.put_note(&row)?;
        self.store.index_text(id, &row.title, &index_body)?;
        Ok(row.into())
    }

    fn maybe_compact(&mut self, id: &str, last_seq: i64) -> Result<()> {
        let updates = self.store.updates(id)?;
        if updates.len() < COMPACT_AFTER {
            return Ok(());
        }
        // With sync off, local updates have nowhere to go: fold them all.
        if self.store.meta("sync_enabled")?.is_none() {
            let seqs: Vec<i64> = updates.iter().map(|u| u.seq).collect();
            self.store.mark_synced(&seqs)?;
        }
        let snapshot = self.doc(id)?.snapshot()?;
        self.store.compact(id, &snapshot, last_seq)?;
        Ok(())
    }
}

fn clean_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 120 {
        return Err(CoreError::Invalid(
            "folder names need 1 to 120 characters".into(),
        ));
    }
    Ok(n.to_owned())
}

/// Title = first non-empty line without Markdown heading marks; excerpt =
/// the following text, flattened, up to [`EXCERPT_CHARS`].
fn title_and_excerpt(body: &str) -> (String, String) {
    let mut lines = body.lines().map(str::trim).filter(|l| !l.is_empty());
    let title = lines
        .next()
        .map(|l| {
            l.trim_start_matches('#')
                .trim_start_matches('!')
                .trim()
                .to_owned()
        })
        .unwrap_or_default();
    let title: String = title.chars().take(120).collect();
    let rest: Vec<&str> = lines.take(8).collect();
    let excerpt: String = rest.join(" ").chars().take(EXCERPT_CHARS).collect();
    (title, excerpt)
}

fn read_header(dir: &Path) -> Result<VaultHeader> {
    let path = dir.join(HEADER_FILE);
    if !path.is_file() {
        return Err(CoreError::NoVault);
    }
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

/// Writes atomically (temp file + rename) so a crash never leaves a
/// half-written header, which would lock the user out.
fn write_header(dir: &Path, header: &VaultHeader) -> Result<()> {
    let tmp = dir.join(format!("{HEADER_FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(header)?)?;
    std::fs::rename(tmp, dir.join(HEADER_FILE))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::title_and_excerpt;

    #[test]
    fn titles_come_from_the_first_line() {
        let (t, e) = title_and_excerpt("\n# Plano  \n\nprimeiro\nsegundo");
        assert_eq!(t, "Plano");
        assert_eq!(e, "primeiro segundo");
        assert_eq!(title_and_excerpt("").0, "");
    }
}
