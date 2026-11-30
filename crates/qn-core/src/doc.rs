//! One note as a Loro document. Text notes keep their body in the `body`
//! text container; canvas notes keep one JSON value per element in the
//! `elements` map, so two people moving different shapes never conflict.

use loro::{ExportMode, LoroDoc, LoroValue, UpdateOptions, VersionVector};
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

fn crdt(e: impl std::fmt::Display) -> CoreError {
    CoreError::Crdt(e.to_string())
}

impl NoteDoc {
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

    pub fn text(&self) -> String {
        self.doc.get_text("body").to_string()
    }

    pub fn version(&self) -> VersionVector {
        self.doc.oplog_vv()
    }

    /// Applies editor edits and returns the CRDT update they produced (or
    /// `None` if nothing changed). Edits are applied in order, each against
    /// the text as left by the previous one, like CodeMirror's sequential
    /// change sets.
    pub fn apply_edits(&self, edits: &[TextEdit]) -> Result<Option<Vec<u8>>> {
        let before = self.version();
        let text = self.doc.get_text("body");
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
        self.finish(&before)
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

    pub fn canvas_put(&self, id: &str, element_json: &str) -> Result<Option<Vec<u8>>> {
        let before = self.version();
        self.doc
            .get_map("elements")
            .insert(id, element_json)
            .map_err(crdt)?;
        self.finish(&before)
    }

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
                    out.push((k.to_string(), s.to_string()));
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

    pub fn snapshot(&self) -> Result<Vec<u8>> {
        self.doc.export(ExportMode::Snapshot).map_err(crdt)
    }

    /// Everything the other side lacks, given its version.
    pub fn updates_since(&self, vv: &VersionVector) -> Result<Vec<u8>> {
        self.doc.export(ExportMode::updates(vv)).map_err(crdt)
    }

    fn finish(&self, before: &VersionVector) -> Result<Option<Vec<u8>>> {
        self.doc.commit();
        if &self.version() == before {
            return Ok(None);
        }
        Ok(Some(self.updates_since(before)?))
    }
}
