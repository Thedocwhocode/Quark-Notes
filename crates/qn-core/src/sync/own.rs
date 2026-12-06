//! Our own changes to a note past the cursor.
//!
//! The server never sends a device its own changes, neither live nor when
//! it catches up, so the cursor of a note only this device writes would
//! stay where it was, and a fold (which covers up to the cursor) would
//! leave every change of ours on the server: the history fold of
//! [`crate::history`] could never forget what they carried. As the
//! manifest does ([`super::MANIFEST_OWN`]), each place the server gives a
//! change of ours is kept until the cursor steps over it, which it does
//! as soon as nothing unread lies before it (see [`super::skip_own_places`]).

use std::collections::BTreeMap;

use qn_sync_proto::DocId;

use super::{add_own_place, skip_own_places};
use crate::history::{json_meta, set_json_meta};
use crate::{Result, Workspace};

/// Meta key: JSON map from a note's document (hex) to the places in its
/// log, past this device's cursor, that the server gave changes of ours.
/// A note's entry goes once the cursor passes them all, so the map holds
/// only notes where another device's change is still on its way.
pub(crate) const NOTE_OWN: &str = "note_own";

/// The key of `doc` in [`NOTE_OWN`].
fn key(doc: DocId) -> String {
    doc.to_hex()
}

impl Workspace {
    /// The server stored a change of ours to the note behind `doc` (an
    /// edit, a key epoch or a fold's base) as `seq`: the cursor moves past
    /// it when nothing unread lies before it, and it is kept until then.
    pub(crate) fn note_acked(&mut self, doc: DocId, seq: u64) -> Result<()> {
        self.settle_note_own(doc, Some(seq))
    }

    /// Moves the cursor of the note behind `doc` over our own changes
    /// right after it, once what lay before them was read.
    pub(crate) fn note_skip_own(&mut self, doc: DocId) -> Result<()> {
        self.settle_note_own(doc, None)
    }

    /// The server follows the note behind `doc` for us, its log at `head`
    /// when it began sending what this device lacked. It reads the head
    /// first and then sends every change past the cursor that is not this
    /// device's, all before saying so, so whatever up to `head` did not
    /// come is ours: the cursor steps over it. Without this, a note whose
    /// changes of ours were answered before their places were kept (a vault
    /// from before v0.9.57, or an answer lost with a connection) would keep
    /// its cursor short of them, and a fold would leave them on the server.
    pub(crate) fn note_subscribed(&mut self, doc: DocId, head: u64) -> Result<()> {
        if head > self.store.cursor(&doc.0)? {
            self.store.advance_cursor(&doc.0, head)?;
        }
        self.note_skip_own(doc)
    }

    /// Whether the server holds a change of ours to the note behind `doc`
    /// past the cursor: a fold now would leave it there.
    pub(crate) fn note_own_past_cursor(&self, doc: DocId) -> Result<bool> {
        let all: BTreeMap<String, Vec<u64>> = json_meta(&self.store, NOTE_OWN)?;
        Ok(all.contains_key(&key(doc)))
    }

    /// The work of [`Workspace::note_acked`] and
    /// [`Workspace::note_skip_own`]. The map is written only when it
    /// changed: a note only this device writes steps over each change as
    /// it is answered and never touches it.
    fn settle_note_own(&mut self, doc: DocId, seq: Option<u64>) -> Result<()> {
        let mut all: BTreeMap<String, Vec<u64>> = json_meta(&self.store, NOTE_OWN)?;
        let k = key(doc);
        let mut own = all.get(&k).cloned().unwrap_or_default();
        let cursor = self.store.cursor(&doc.0)?;
        if let Some(seq) = seq {
            add_own_place(&mut own, seq, cursor);
        }
        let (to, left) = skip_own_places(cursor, &own);
        // The cursor first: a stop before the map is written leaves only
        // places already passed in it, which the next step drops.
        if to > cursor {
            self.store.advance_cursor(&doc.0, to)?;
        }
        if all.get(&k).map_or(left.is_empty(), |held| *held == left) {
            return Ok(());
        }
        if left.is_empty() {
            all.remove(&k);
        } else {
            all.insert(k, left);
        }
        set_json_meta(&self.store, NOTE_OWN, &all, all.is_empty())?;
        Ok(())
    }
}
