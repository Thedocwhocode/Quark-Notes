//! One note as a Loro document. Text notes keep their body in the `body`
//! text container; canvas notes keep one JSON value per element in the
//! `elements` map, so two people moving different shapes never conflict.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use loro::{ExportMode, Frontiers, LoroDoc, LoroText, LoroValue, UpdateOptions, VersionVector};
use serde::Deserialize;

use crate::{CoreError, Result};

/// A change coming from the editor, in UTF-16 offsets as CodeMirror and the
/// browser count them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TextEdit {
    pub from: usize,
    pub to: usize,
    pub insert: String,
}

pub struct NoteDoc {
    doc: LoroDoc,
}

/// Wraps a Loro error as [`CoreError::Crdt`].
fn crdt(e: impl std::fmt::Display) -> CoreError {
    CoreError::Crdt(e.to_string())
}

/// Applies sequential editor edits to a text container, checking bounds.
fn apply_to(text: &LoroText, edits: &[TextEdit]) -> Result<()> {
    for e in edits {
        let len = text.len_utf16();
        if e.from > e.to || e.to > len {
            return Err(CoreError::Invalid(format!(
                "edit {}..{} outside text of length {len}",
                e.from, e.to
            )));
        }
        if e.to > e.from {
            text.delete_utf16(e.from, e.to - e.from).map_err(crdt)?;
        }
        if !e.insert.is_empty() {
            text.insert_utf16(e.from, &e.insert).map_err(crdt)?;
        }
    }
    Ok(())
}

impl NoteDoc {
    /// An empty note document whose edits carry this device's peer id.
    pub fn new(peer: u64) -> Result<Self> {
        let doc = LoroDoc::new();
        doc.set_peer_id(peer).map_err(crdt)?;
        Ok(Self { doc })
    }

    /// Rebuilds a note from its snapshot (if any) and the updates after it.
    pub fn load(peer: u64, snapshot: Option<&[u8]>, updates: &[Vec<u8>]) -> Result<Self> {
        let me = Self::new(peer)?;
        if let Some(s) = snapshot {
            me.doc.import(s).map_err(crdt)?;
        }
        if !updates.is_empty() {
            me.doc.import_batch(updates).map_err(crdt)?;
        }
        Ok(me)
    }

    /// The note's text as it stands.
    pub fn text(&self) -> String {
        self.doc.get_text("body").to_string()
    }

    /// The document's version: what it has seen from each peer.
    pub fn version(&self) -> VersionVector {
        self.doc.oplog_vv()
    }

    /// Applies editor edits and returns the CRDT update they produced (or
    /// `None` if nothing changed). Edits are applied in order, each against
    /// the text as left by the previous one, like CodeMirror's sequential
    /// change sets.
    pub fn apply_edits(&self, edits: &[TextEdit]) -> Result<Option<Vec<u8>>> {
        let before = self.version();
        apply_to(&self.doc.get_text("body"), edits)?;
        self.finish(&before)
    }

    /// Which text the editor is looking at: an opaque token for the current
    /// version, handed back with the next edits.
    pub fn version_token(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.doc.oplog_frontiers().encode())
    }

    /// Applies edits the editor made while showing the text at `base` (a
    /// [`version_token`](Self::version_token)). If other devices changed
    /// the note since, the edits are made on a copy at `base` and merged,
    /// so the CRDT moves them to where the user meant them instead of
    /// applying stale offsets to newer text. Returns the update and the
    /// token for the text the editor now shows (its base plus these edits,
    /// without the remote changes it has not seen yet).
    pub fn apply_edits_at(
        &self,
        base: &str,
        edits: &[TextEdit],
    ) -> Result<(Option<Vec<u8>>, String)> {
        let frontiers = URL_SAFE_NO_PAD
            .decode(base)
            .ok()
            .and_then(|b| Frontiers::decode(&b).ok())
            .ok_or_else(|| CoreError::Invalid("unknown note version".into()))?;
        if frontiers == self.doc.oplog_frontiers() {
            let update = self.apply_edits(edits)?;
            return Ok((update, self.version_token()));
        }
        let fork = self.doc.fork_at(&frontiers).map_err(crdt)?;
        let fork_before = fork.oplog_vv();
        apply_to(&fork.get_text("body"), edits)?;
        fork.commit();
        let seen = URL_SAFE_NO_PAD.encode(fork.oplog_frontiers().encode());
        if fork.oplog_vv() == fork_before {
            return Ok((None, seen));
        }
        let ops = fork
            .export(ExportMode::updates(&fork_before))
            .map_err(crdt)?;
        let before = self.version();
        self.doc.import(&ops).map_err(crdt)?;
        Ok((self.finish(&before)?, seen))
    }

    /// Replaces the whole body with `new_text`, recording only the diff.
    pub fn set_text(&self, new_text: &str) -> Result<Option<Vec<u8>>> {
        let before = self.version();
        self.doc
            .get_text("body")
            .update(new_text, UpdateOptions::default())
            .map_err(crdt)?;
        self.finish(&before)
    }

    /// Writes one element of the element map and returns the update it made
    /// (or `None` if nothing changed).
    pub fn canvas_put(&self, id: &str, element_json: &str) -> Result<Option<Vec<u8>>> {
        let before = self.version();
        self.doc
            .get_map("elements")
            .insert(id, element_json)
            .map_err(crdt)?;
        self.finish(&before)
    }

    /// Writes one element and, when given, the whole body, as one change:
    /// one stored update, so neither can be kept without the other.
    pub fn canvas_put_and_text(
        &self,
        id: &str,
        element_json: &str,
        text: Option<&str>,
    ) -> Result<Option<Vec<u8>>> {
        let before = self.version();
        self.doc
            .get_map("elements")
            .insert(id, element_json)
            .map_err(crdt)?;
        if let Some(text) = text {
            self.doc
                .get_text("body")
                .update(text, UpdateOptions::default())
                .map_err(crdt)?;
        }
        self.finish(&before)
    }

    /// Removes one element of the element map and returns the update it made
    /// (or `None` if nothing changed).
    pub fn canvas_remove(&self, id: &str) -> Result<Option<Vec<u8>>> {
        let before = self.version();
        self.doc.get_map("elements").delete(id).map_err(crdt)?;
        self.finish(&before)
    }

    /// Several element writes as one change (one undo step for peers, one
    /// stored update).
    pub fn canvas_apply(
        &self,
        puts: &[(String, String)],
        removes: &[String],
    ) -> Result<Option<Vec<u8>>> {
        let before = self.version();
        let map = self.doc.get_map("elements");
        for (id, json) in puts {
            map.insert(id, json.as_str()).map_err(crdt)?;
        }
        for id in removes {
            map.delete(id).map_err(crdt)?;
        }
        self.finish(&before)
    }

    /// Canvas elements as `(id, json)`, sorted by id for stable output.
    pub fn canvas_elements(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let LoroValue::Map(m) = self.doc.get_map("elements").get_value() {
            for (k, v) in m.iter() {
                if let LoroValue::String(s) = v {
                    out.push((k.clone(), s.to_string()));
                }
            }
        }
        out.sort();
        out
    }

    /// Merges an update from elsewhere (another device or a collaborator).
    pub fn import(&self, update: &[u8]) -> Result<()> {
        self.doc.import(update).map_err(crdt)?;
        Ok(())
    }

    /// The whole history as one update (what a fresh server needs).
    pub fn export_all(&self) -> Result<Vec<u8>> {
        self.updates_since(&VersionVector::default())
    }

    /// The whole document as one snapshot.
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        self.doc.export(ExportMode::Snapshot).map_err(crdt)
    }

    /// Everything the other side lacks, given its version.
    pub fn updates_since(&self, vv: &VersionVector) -> Result<Vec<u8>> {
        self.doc.export(ExportMode::updates(vv)).map_err(crdt)
    }

    /// Commits pending edits and returns what changed since `before`, or
    /// `None` when nothing did.
    fn finish(&self, before: &VersionVector) -> Result<Option<Vec<u8>>> {
        self.doc.commit();
        if &self.version() == before {
            return Ok(None);
        }
        Ok(Some(self.updates_since(before)?))
    }
}
