//! The manifest: one encrypted Loro document per account that lists its
//! folders and notes (with each note's wrapped key). It is the table of
//! contents a new device downloads to rebuild the vault, and how folder
//! moves, pins and trash travel between devices.
//!
//! Each folder and note is a nested map, one field per property, so two
//! devices that change different properties of the same note at the same
//! time (one pins it, the other moves it) both keep their change. Only
//! edits to the same property resolve by last writer.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use loro::{
    ContainerID, ContainerTrait, Frontiers, LoroDoc, LoroMap, LoroValue, ValueOrContainer,
    VersionVector,
};

use crate::{CoreError, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestFolder {
    pub id: String,
    pub name: String,
    pub parent: Option<String>,
    pub sort: i64,
    /// `set:name`; a version that does not know icons leaves the field as
    /// it is when it writes the folder.
    pub icon: Option<String>,
    /// A palette name or `#rrggbb`.
    pub color: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestNote {
    pub id: String,
    /// `"doc"`, `"canvas"`, `"chat"` or `"memory"` (older versions read
    /// a kind they do not know as `"doc"`).
    pub kind: String,
    pub folder: Option<String>,
    pub pinned: bool,
    pub trashed: Option<i64>,
    pub created: i64,
    /// The note key wrapped under the Master Key (JSON), latest version.
    pub key: String,
    /// The owning account (hex) for notes shared with us; `None` for ours.
    pub owner: Option<String>,
    /// Earlier versions of the key (wrapped JSON, oldest first), so a new
    /// device can still open edits made before a rotation.
    pub old_keys: Vec<String>,
    /// The first key version from which the note takes only signed edits,
    /// once a device of the account learned it (see `edits.rs`).
    pub signed_from: Option<u32>,
    /// The first key version from which the note takes only edits signed
    /// with both keys (ML-DSA part c3), once a device learned it.
    pub edits_pq_from: Option<u32>,
    /// The owner's newest pass letting this account edit a note shared with
    /// it: `"<version>:<hex>"`, the hex as long as the pass (classic or
    /// hybrid).
    pub pass: Option<String>,
}

/// A file attached to a note, as the account's other devices learn of it.
/// The file itself travels apart, as sealed pieces in a document of its own;
/// this entry holds what opens and checks it there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestAttachment {
    pub id: String,
    pub note: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub doi: Option<String>,
    /// The file's key wrapped under the Master Key (JSON).
    pub key: String,
    /// The account's keyed name for the file (`AssetIndex::fingerprint`),
    /// never its plain hash.
    pub fingerprint: String,
    /// How many sealed pieces the file has.
    pub pieces: u32,
    pub created: i64,
}

/// A cover template someone wrote, as the account's devices share it. The
/// built-in ones live in the app and are never listed here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestCover {
    pub id: String,
    pub name: String,
    /// `"scientific"` or `"note"`.
    pub kind: String,
    /// The template, in Quarkdown.
    pub source: String,
    pub created: i64,
}

/// One person on one of our notes, as the owner's devices recorded it:
/// every share (`added`), removal (`removed`) and role change (`roles`),
/// each with the owner's signature (base64). Every decision is its own
/// entry, under a key no other decision uses, so two devices that decide
/// at the same time both keep theirs; what they add up to is worked out on
/// reading (see [`crate::Workspace::decided_members`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManifestMember {
    pub note: String,
    /// Their account id (hex).
    pub account: String,
    /// Their share code.
    pub code: Option<String>,
    /// `(key version, seq, role, signature)` for each share.
    pub added: Vec<(u32, u64, String, String)>,
    /// `(key version, signature)` for each removal.
    pub removed: Vec<(u32, String)>,
    /// `(key version, seq, role, signature)` for each role change: the
    /// version is the newest key the deciding device knew.
    pub roles: Vec<(u32, u64, String, String)>,
}

/// One signed decision about a person on one of our notes, as
/// [`Manifest::resign_members`] hands it over (see [`ManifestMember`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberRecord<'a> {
    Added {
        version: u32,
        seq: u64,
        role: &'a str,
        code: &'a str,
    },
    Removed {
        version: u32,
    },
    Role {
        version: u32,
        seq: u64,
        role: &'a str,
    },
}

/// The manifest's root maps: one entry per folder, note, attached file,
/// cover template and person on one of our notes.
const ROOTS: [&str; 5] = ["folders", "notes", "attachments", "covers", "members"];

pub struct Manifest {
    doc: LoroDoc,
    /// Set when an entry leaves one of the [`ROOTS`], by a change made here
    /// or one imported, until [`Manifest::take_removed`] reads it: the
    /// values that entry held stay in the history until it is scrubbed
    /// (see [`Manifest::scrubbed_snapshot`]).
    removed: Arc<AtomicBool>,
}

/// Wraps a Loro error as [`CoreError::Crdt`].
fn crdt(e: impl std::fmt::Display) -> CoreError {
    CoreError::Crdt(e.to_string())
}

/// An optional string as a Loro value, `None` as null.
fn opt_str(v: &Option<String>) -> LoroValue {
    match v {
        Some(s) => LoroValue::from(s.as_str()),
        None => LoroValue::Null,
    }
}

/// An optional number as a Loro value, `None` as null.
fn opt_i64(v: Option<i64>) -> LoroValue {
    match v {
        Some(n) => LoroValue::from(n),
        None => LoroValue::Null,
    }
}

/// Writes `value` under `key` only if it differs, so an unchanged field
/// does not overwrite a concurrent change from another device. A missing
/// field already reads as null, so null is never written to an empty slot.
fn set(map: &LoroMap, key: &str, value: LoroValue) -> Result<()> {
    let current = match map.get(key) {
        Some(ValueOrContainer::Value(v)) => v,
        _ => LoroValue::Null,
    };
    if current != value {
        map.insert(key, value).map_err(crdt)?;
    }
    Ok(())
}

/// Writes the mark `v` under `key` only when it is lower than the one
/// there, or none is (a value that is not a version counts as none): the
/// marks from which a note takes only signed edits only ever move down,
/// on every device as in the manifest.
///
/// Two devices may lower a mark at once (2 on one, 3 on the other) before
/// they sync; the plain value under `key` then holds whichever write the
/// merge keeps, perhaps 3. So each lowering also leaves `"{key}@{v}"`, a
/// key of its own that no other write touches, and the merge keeps both;
/// [`field_mark`] reads the lowest of them all (CodeRabbit on PR 88). The
/// plain value stays for the apps from before, which read only it.
fn set_lower(map: &LoroMap, key: &str, v: u32) -> Result<()> {
    let plain = match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::I64(n))) => u32::try_from(n).ok(),
        _ => None,
    };
    let current = map
        .keys()
        .filter_map(|k| mark_in_key(&k, key))
        .chain(plain)
        .min();
    if current.is_none_or(|c| c > v) {
        map.insert(key, LoroValue::from(i64::from(v)))
            .map_err(crdt)?;
        map.insert(&format!("{key}@{v}"), LoroValue::from(true))
            .map_err(crdt)?;
    }
    Ok(())
}

/// The version a key `"{key}@{v}"` left by [`set_lower`] names, if `k` is
/// one for `key`.
fn mark_in_key(k: &str, key: &str) -> Option<u32> {
    k.strip_prefix(key)?.strip_prefix('@')?.parse().ok()
}

/// The lowest mark under `key` in an entry: the plain value or any
/// `"{key}@{v}"` key [`set_lower`] left, whichever names the lower version.
fn field_mark(f: &Fields, key: &str) -> Option<u32> {
    f.keys()
        .filter_map(|k| mark_in_key(k, key))
        .chain(field_i64(f, key).and_then(|v| u32::try_from(v).ok()))
        .min()
}

/// How two changes under the same id compare (see [`compare`]).
#[derive(PartialEq)]
enum Scrubbed {
    /// The same change.
    Same,
    /// The same change, but this side holds null where the other kept a
    /// value: perhaps this side scrubbed it.
    Here,
    /// The same change, but the other side holds null where this side kept
    /// a value: perhaps the other side scrubbed it.
    There,
}

/// Whether two changes under the same id (`mine`, `theirs`) are the same
/// change, but perhaps for a value one side scrubbed (null) and the other
/// kept; `None` when they differ in anything else.
fn compare(mine: &loro::json::JsonOp, theirs: &loro::json::JsonOp) -> Option<Scrubbed> {
    use loro::json::{JsonOpContent, MapOp};
    if mine.container != theirs.container {
        return None;
    }
    if let (
        JsonOpContent::Map(MapOp::Insert { key: ka, value: va }),
        JsonOpContent::Map(MapOp::Insert { key: kb, value: vb }),
    ) = (&mine.content, &theirs.content)
    {
        return match (ka == kb, va, vb) {
            (false, ..) => None,
            _ if va == vb => Some(Scrubbed::Same),
            (true, LoroValue::Null, _) => Some(Scrubbed::Here),
            (true, _, LoroValue::Null) => Some(Scrubbed::There),
            _ => None,
        };
    }
    match (
        serde_json::to_value(&mine.content),
        serde_json::to_value(&theirs.content),
    ) {
        (Ok(x), Ok(y)) if x == y => Some(Scrubbed::Same),
        _ => None,
    }
}

/// A change's id, as `(peer, counter)`.
type OpId = (u64, i32);

/// For each field of each root map in `doc`'s history up to `vv`, the
/// change that wins it (the one Loro shows: the highest Lamport time, then
/// the highest peer), a removal included.
fn winners(doc: &LoroDoc, vv: &VersionVector) -> Result<HashMap<(ContainerID, String), OpId>> {
    use loro::json::{JsonOpContent, MapOp};
    let json = doc
        .export_json_updates_without_peer_compression(&VersionVector::default(), vv)
        .map_err(crdt)?;
    let mut best: HashMap<(ContainerID, String), ((u32, u64), OpId)> = HashMap::new();
    for c in &json.changes {
        for op in &c.ops {
            let (JsonOpContent::Map(MapOp::Insert { key, .. })
            | JsonOpContent::Map(MapOp::Delete { key })) = &op.content
            else {
                continue;
            };
            if !op.container.is_root() {
                continue;
            }
            // An op's Lamport time counts on from its change's.
            let lamport = c.lamport + (op.counter - c.id.counter) as u32;
            let rank = (lamport, c.id.peer);
            let slot = best
                .entry((op.container.clone(), key.clone()))
                .or_insert((rank, (c.id.peer, op.counter)));
            if rank > slot.0 {
                *slot = (rank, (c.id.peer, op.counter));
            }
        }
    }
    Ok(best.into_iter().map(|(k, (_, id))| (k, id)).collect())
}

/// Whether the null `op` (id `id`) in `doc` may be a scrubbed value: the
/// scrub forgets only what is no longer shown (an entry since removed, or a
/// field since written again), never the value that wins a field. A null
/// that wins its field was written as null, so the other side's value
/// under the same id is another change: two devices under one peer id.
fn may_be_scrubbed(
    doc: &LoroDoc,
    winners: &HashMap<(ContainerID, String), OpId>,
    id: OpId,
    op: &loro::json::JsonOp,
) -> bool {
    use loro::json::{JsonOpContent, MapOp};
    let JsonOpContent::Map(MapOp::Insert { key, .. }) = &op.content else {
        return false;
    };
    if !op.container.is_root() {
        return false;
    }
    doc.get_map(op.container.clone()).is_deleted()
        || winners.get(&(op.container.clone(), key.clone())) != Some(&id)
}

/// Whether a change takes an entry out of one of the [`ROOTS`] (an entry's
/// own map is a root container too, under another name, and does not count).
fn removes_an_entry(d: &loro::event::ContainerDiff<'_>) -> bool {
    let ContainerID::Root { name, .. } = d.target else {
        return false;
    };
    if !ROOTS.contains(&name.as_str()) {
        return false;
    }
    match &d.diff {
        loro::event::Diff::Map(m) => m.updated.values().any(Option::is_none),
        _ => false,
    }
}

type Fields = HashMap<String, LoroValue>;

/// The string under `k`, if the entry has one.
fn field_str(f: &Fields, k: &str) -> Option<String> {
    match f.get(k) {
        Some(LoroValue::String(s)) => Some(s.to_string()),
        _ => None,
    }
}

/// The number under `k`, if the entry has one (a float is truncated).
fn field_i64(f: &Fields, k: &str) -> Option<i64> {
    match f.get(k) {
        Some(LoroValue::I64(n)) => Some(*n),
        Some(LoroValue::Double(d)) => Some(*d as i64),
        _ => None,
    }
}

/// Whether `k` holds `true`; anything else, or nothing, is false.
fn field_bool(f: &Fields, k: &str) -> bool {
    matches!(f.get(k), Some(LoroValue::Bool(true)))
}

/// The entries of a root map whose values are maps, as `(key, fields)`.
fn entries(root: LoroValue) -> Vec<(String, Fields)> {
    let mut out = Vec::new();
    if let LoroValue::Map(m) = root {
        for (k, v) in m.iter() {
            if let LoroValue::Map(fields) = v {
                let f: Fields = fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                out.push((k.clone(), f));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

impl Manifest {
    /// Rebuilds the manifest from its snapshot (if any) and the updates after
    /// it, with edits made here carrying this device's peer id.
    pub fn load(peer: u64, snapshot: Option<&[u8]>, updates: &[Vec<u8>]) -> Result<Self> {
        let fresh = || -> Result<Self> {
            let doc = LoroDoc::new();
            doc.set_peer_id(peer).map_err(crdt)?;
            if let Some(s) = snapshot {
                doc.import(s).map_err(crdt)?;
            }
            Ok(Self {
                doc,
                removed: Arc::new(AtomicBool::new(false)),
            })
        };
        let mut m = fresh()?;
        if !updates.is_empty() {
            match m.doc.import_batch(updates) {
                Ok(_) => {}
                // A scrubbed copy and a whole one of the same changes were
                // both stored (a base that came while a scrub was owed):
                // merged one by one, each as an update from elsewhere is,
                // into a manifest the batch did not touch. The flag set
                // below makes the next write scrub what was stored.
                Err(loro::LoroError::UsedOpID { .. }) => {
                    m = fresh()?;
                    for u in updates {
                        m.import(u)?;
                    }
                    // The store holds the same changes twice, and one copy
                    // keeps what the other forgot: scrubbed, it holds one.
                    m.removed.store(true, Ordering::Relaxed);
                }
                Err(e) => return Err(crdt(e)),
            }
        }
        // Watched only from here on: what loading brought back was already
        // there, and already counted when it first came.
        let flag = m.removed.clone();
        m.doc
            .subscribe_root(Arc::new(move |e| {
                if e.events.iter().any(removes_an_entry) {
                    flag.store(true, Ordering::Relaxed);
                }
            }))
            // The watch lives as long as the document; nothing ends it sooner.
            .detach();
        Ok(m)
    }

    /// Whether an entry left the manifest since the last time this was
    /// asked, here or in an update from elsewhere.
    pub fn take_removed(&self) -> bool {
        self.removed.swap(false, Ordering::Relaxed)
    }

    /// The entry `id` of the root map `root`, made if missing. An entry
    /// that comes back after a removal finds the fields it had then (or,
    /// where the history was scrubbed, the same fields emptied), so it
    /// starts over: every old field goes, and every new one is written.
    /// Writing only what differs would leave a field out wherever the old
    /// value equals the new one, and a device that scrubbed it would read
    /// that field as missing. With the old fields gone, [`set`] writes
    /// every new one.
    fn entry(&self, root: &str, id: &str) -> Result<LoroMap> {
        let parent = self.doc.get_map(root);
        let fresh = parent.get(id).is_none();
        let m = parent.ensure_mergeable_map(id).map_err(crdt)?;
        if fresh {
            // `keys` hands back a copy of the keys, so deleting is safe.
            for k in m.keys() {
                m.delete(&k).map_err(crdt)?;
            }
        }
        Ok(m)
    }

    /// Where the history stands now, to come back to with [`Manifest::at`].
    pub fn frontiers(&self) -> Frontiers {
        self.doc.oplog_frontiers()
    }

    /// The manifest as it was at `version`, without anything made after it.
    pub fn at(&self, peer: u64, version: &Frontiers) -> Result<Self> {
        let snapshot = self
            .doc
            .export(loro::ExportMode::snapshot_at(version))
            .map_err(crdt)?;
        Self::load(peer, Some(&snapshot), &[])
    }

    /// The manifest's version: what it has seen from each peer.
    fn version(&self) -> VersionVector {
        self.doc.oplog_vv()
    }

    /// Runs several writes as one change and returns the update they made.
    pub fn change(&self, f: impl FnOnce(&Self) -> Result<()>) -> Result<Option<Vec<u8>>> {
        let before = self.version();
        f(self)?;
        self.doc.commit();
        if self.version() == before {
            return Ok(None);
        }
        self.doc
            .export(loro::ExportMode::updates(&before))
            .map(Some)
            .map_err(crdt)
    }

    /// Writes a folder's entry, field by field, changing only what differs.
    pub fn put_folder(&self, f: &ManifestFolder) -> Result<()> {
        let m = self.entry("folders", &f.id)?;
        set(&m, "name", LoroValue::from(f.name.as_str()))?;
        set(&m, "parent", opt_str(&f.parent))?;
        set(&m, "sort", LoroValue::from(f.sort))?;
        set(&m, "icon", opt_str(&f.icon))?;
        set(&m, "color", opt_str(&f.color))
    }

    /// Removes a folder's entry, if there is one.
    pub fn remove_folder(&self, id: &str) -> Result<()> {
        let folders = self.doc.get_map("folders");
        if folders.get(id).is_some() {
            folders.delete(id).map_err(crdt)?;
        }
        Ok(())
    }

    /// Writes a note's entry, field by field, changing only what differs.
    pub fn put_note(&self, n: &ManifestNote) -> Result<()> {
        let m = self.entry("notes", &n.id)?;
        set(&m, "kind", LoroValue::from(n.kind.as_str()))?;
        set(&m, "folder", opt_str(&n.folder))?;
        set(&m, "pinned", LoroValue::from(n.pinned))?;
        set(&m, "trashed", opt_i64(n.trashed))?;
        set(&m, "created", LoroValue::from(n.created))?;
        set(&m, "key", LoroValue::from(n.key.as_str()))?;
        if !n.old_keys.is_empty() {
            let old = serde_json::to_string(&n.old_keys)?;
            set(&m, "old_keys", LoroValue::from(old.as_str()))?;
        }
        // Written only when known, and only downwards: a device that has
        // not learned them yet, or not yet read the lower mark another of
        // our devices wrote, does not erase or raise it (CodeRabbit on PR
        // 88).
        if let Some(v) = n.signed_from {
            set_lower(&m, "signed_from", v)?;
        }
        if let Some(v) = n.edits_pq_from {
            set_lower(&m, "edits_pq_from", v)?;
        }
        if let Some(p) = &n.pass {
            set(&m, "pass", LoroValue::from(p.as_str()))?;
        }
        set(&m, "owner", opt_str(&n.owner))
    }

    /// Removes a note's entry, if there is one.
    pub fn remove_note(&self, id: &str) -> Result<()> {
        let notes = self.doc.get_map("notes");
        if notes.get(id).is_some() {
            notes.delete(id).map_err(crdt)?;
        }
        Ok(())
    }

    /// Whether the manifest lists this note.
    pub fn has_note(&self, id: &str) -> bool {
        self.doc.get_map("notes").get(id).is_some()
    }

    /// Writes an attached file's entry, field by field, changing only what differs.
    pub fn put_attachment(&self, a: &ManifestAttachment) -> Result<()> {
        let m = self.entry("attachments", &a.id)?;
        set(&m, "note", LoroValue::from(a.note.as_str()))?;
        set(&m, "name", LoroValue::from(a.name.as_str()))?;
        set(&m, "mime", LoroValue::from(a.mime.as_str()))?;
        set(&m, "size", LoroValue::from(a.size as i64))?;
        set(&m, "doi", opt_str(&a.doi))?;
        set(&m, "key", LoroValue::from(a.key.as_str()))?;
        set(&m, "fingerprint", LoroValue::from(a.fingerprint.as_str()))?;
        set(&m, "pieces", LoroValue::from(a.pieces as i64))?;
        set(&m, "created", LoroValue::from(a.created))
    }

    /// Removes an attached file's entry, if there is one.
    pub fn remove_attachment(&self, id: &str) -> Result<()> {
        let attachments = self.doc.get_map("attachments");
        if attachments.get(id).is_some() {
            attachments.delete(id).map_err(crdt)?;
        }
        Ok(())
    }

    /// Attachments with every required field present and sane numbers; a
    /// half-written entry is skipped, never guessed at.
    pub fn attachments(&self) -> Vec<ManifestAttachment> {
        entries(self.doc.get_map("attachments").get_deep_value())
            .into_iter()
            .filter_map(|(id, f)| {
                Some(ManifestAttachment {
                    note: field_str(&f, "note")?,
                    name: field_str(&f, "name")?,
                    mime: field_str(&f, "mime")?,
                    size: u64::try_from(field_i64(&f, "size")?).ok()?,
                    doi: field_str(&f, "doi"),
                    key: field_str(&f, "key")?,
                    fingerprint: field_str(&f, "fingerprint")?,
                    pieces: u32::try_from(field_i64(&f, "pieces")?)
                        .ok()
                        .filter(|&n| n > 0)?,
                    created: field_i64(&f, "created").unwrap_or(0),
                    id,
                })
            })
            .collect()
    }

    /// Writes a cover template's entry, field by field, changing only what differs.
    pub fn put_cover(&self, c: &ManifestCover) -> Result<()> {
        let m = self.entry("covers", &c.id)?;
        set(&m, "name", LoroValue::from(c.name.as_str()))?;
        set(&m, "kind", LoroValue::from(c.kind.as_str()))?;
        set(&m, "source", LoroValue::from(c.source.as_str()))?;
        set(&m, "created", LoroValue::from(c.created))
    }

    /// Removes a cover template's entry, if there is one.
    pub fn remove_cover(&self, id: &str) -> Result<()> {
        let covers = self.doc.get_map("covers");
        if covers.get(id).is_some() {
            covers.delete(id).map_err(crdt)?;
        }
        Ok(())
    }

    /// Cover templates with every field present. Whether each one is sane
    /// (its kind, its size) is for `crate::cover` to judge.
    pub fn covers(&self) -> Vec<ManifestCover> {
        entries(self.doc.get_map("covers").get_deep_value())
            .into_iter()
            .filter_map(|(id, f)| {
                Some(ManifestCover {
                    name: field_str(&f, "name")?,
                    kind: field_str(&f, "kind")?,
                    source: field_str(&f, "source")?,
                    created: field_i64(&f, "created").unwrap_or(0),
                    id,
                })
            })
            .collect()
    }

    /// The attached file with this id, if its entry is whole.
    pub fn attachment(&self, id: &str) -> Option<ManifestAttachment> {
        self.attachments().into_iter().find(|a| a.id == id)
    }

    /// Folders with a name; an entry without one is skipped.
    pub fn folders(&self) -> Vec<ManifestFolder> {
        entries(self.doc.get_map("folders").get_deep_value())
            .into_iter()
            .filter_map(|(id, f)| {
                Some(ManifestFolder {
                    name: field_str(&f, "name")?,
                    parent: field_str(&f, "parent"),
                    sort: field_i64(&f, "sort").unwrap_or(0),
                    icon: field_str(&f, "icon"),
                    color: field_str(&f, "color"),
                    id,
                })
            })
            .collect()
    }

    /// Notes with every required field present. A half-written entry (a
    /// concurrent delete raced a field edit) is skipped, never guessed at.
    pub fn notes(&self) -> Vec<ManifestNote> {
        entries(self.doc.get_map("notes").get_deep_value())
            .into_iter()
            .filter_map(|(id, f)| {
                Some(ManifestNote {
                    kind: field_str(&f, "kind")?,
                    folder: field_str(&f, "folder"),
                    pinned: field_bool(&f, "pinned"),
                    trashed: field_i64(&f, "trashed"),
                    created: field_i64(&f, "created").unwrap_or(0),
                    key: field_str(&f, "key")?,
                    owner: field_str(&f, "owner"),
                    old_keys: field_str(&f, "old_keys")
                        .and_then(|j| serde_json::from_str(&j).ok())
                        .unwrap_or_default(),
                    signed_from: field_mark(&f, "signed_from"),
                    edits_pq_from: field_mark(&f, "edits_pq_from"),
                    pass: field_str(&f, "pass"),
                    id,
                })
            })
            .collect()
    }

    /// The map of decisions about one account on one note, made if
    /// missing (started over if it was removed, see [`Manifest::entry`]).
    fn member_map(&self, note: &str, account: &str) -> Result<LoroMap> {
        self.entry("members", &format!("{note}/{account}"))
    }

    /// Removes every decision about the people on `note` (the note itself
    /// is gone for good, so who had it no longer matters anywhere).
    pub fn remove_members(&self, note: &str) -> Result<()> {
        let members = self.doc.get_map("members");
        let prefix = format!("{note}/");
        // `keys` hands back a copy of the keys, so deleting is safe.
        for k in members.keys().filter(|k| k.starts_with(&prefix)) {
            members.delete(&k).map_err(crdt)?;
        }
        Ok(())
    }

    /// Records that `account` was given the key of `version` on `note`.
    /// `id` makes the entry's key unique (two devices may record a share
    /// under the same key version, with different roles).
    #[allow(clippy::too_many_arguments)]
    pub fn put_member_added(
        &self,
        note: &str,
        account: &str,
        code: &str,
        version: u32,
        seq: u64,
        id: &str,
        role: &str,
        sig: &str,
    ) -> Result<()> {
        let m = self.member_map(note, account)?;
        set(&m, "code", LoroValue::from(code))?;
        let entry = serde_json::json!({ "role": role, "sig": sig }).to_string();
        set(
            &m,
            &format!("a{version}.{seq}.{id}"),
            LoroValue::from(entry.as_str()),
        )
    }

    /// Records that `account` was left out of the key of `version` on `note`.
    pub fn put_member_removed(
        &self,
        note: &str,
        account: &str,
        version: u32,
        sig: &str,
    ) -> Result<()> {
        let m = self.member_map(note, account)?;
        set(&m, &format!("r{version}"), LoroValue::from(sig))
    }

    /// Records what `account` may do on `note` from decision `seq` on,
    /// decided under the key of `version`.
    #[allow(clippy::too_many_arguments)]
    pub fn put_member_role(
        &self,
        note: &str,
        account: &str,
        version: u32,
        seq: u64,
        id: &str,
        role: &str,
        sig: &str,
    ) -> Result<()> {
        let m = self.member_map(note, account)?;
        let entry = serde_json::json!({ "role": role, "sig": sig }).to_string();
        set(
            &m,
            &format!("o{version}.{seq}.{id}"),
            LoroValue::from(entry.as_str()),
        )
    }

    /// Signs every recorded decision about the people on our notes again:
    /// `sign` gets the note, the account (hex), the decision and its
    /// signature, and returns the new signature, or `None` to leave the
    /// entry as it is. Each entry keeps its key, so a device that wrote the
    /// same decision meanwhile ends with one entry, not two.
    pub fn resign_members(
        &self,
        sign: impl Fn(&str, &str, &MemberRecord<'_>, &str) -> Option<String>,
    ) -> Result<()> {
        #[derive(serde::Deserialize)]
        struct Entry {
            role: String,
            sig: String,
        }
        /// Reads `version.seq.id` after the `a` of an add entry's key.
        fn version_seq(rest: &str) -> Option<(u32, u64)> {
            let mut parts = rest.splitn(3, '.');
            let version = parts.next()?.parse().ok()?;
            let seq = parts.next()?.parse().ok()?;
            parts.next()?;
            Some((version, seq))
        }
        for (key, f) in entries(self.doc.get_map("members").get_deep_value()) {
            let Some((note, account)) = key.split_once('/') else {
                continue;
            };
            let code = field_str(&f, "code");
            let m = self.member_map(note, account)?;
            for (k, v) in &f {
                let LoroValue::String(text) = v else { continue };
                if let Some(rest) = k.strip_prefix('a') {
                    let (Some((version, seq)), Some(code), Ok(e)) = (
                        version_seq(rest),
                        code.as_deref(),
                        serde_json::from_str::<Entry>(text),
                    ) else {
                        continue;
                    };
                    let record = MemberRecord::Added {
                        version,
                        seq,
                        role: &e.role,
                        code,
                    };
                    if let Some(sig) = sign(note, account, &record, &e.sig) {
                        let entry = serde_json::json!({ "role": e.role, "sig": sig }).to_string();
                        set(&m, k, LoroValue::from(entry.as_str()))?;
                    }
                } else if let Some(version) =
                    k.strip_prefix('r').and_then(|n| n.parse::<u32>().ok())
                {
                    let record = MemberRecord::Removed { version };
                    if let Some(sig) = sign(note, account, &record, text) {
                        set(&m, k, LoroValue::from(sig.as_str()))?;
                    }
                } else if let Some(rest) = k.strip_prefix('o') {
                    let (Some((version, seq)), Ok(e)) =
                        (version_seq(rest), serde_json::from_str::<Entry>(text))
                    else {
                        continue;
                    };
                    let record = MemberRecord::Role {
                        version,
                        seq,
                        role: &e.role,
                    };
                    if let Some(sig) = sign(note, account, &record, &e.sig) {
                        let entry = serde_json::json!({ "role": e.role, "sig": sig }).to_string();
                        set(&m, k, LoroValue::from(entry.as_str()))?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Every person recorded on our notes, unchecked: the signatures are
    /// for the caller to verify.
    pub fn members(&self) -> Vec<ManifestMember> {
        #[derive(serde::Deserialize)]
        struct Entry {
            role: String,
            sig: String,
        }
        let mut out = Vec::new();
        for (key, f) in entries(self.doc.get_map("members").get_deep_value()) {
            let Some((note, account)) = key.split_once('/') else {
                continue;
            };
            let mut m = ManifestMember {
                note: note.to_owned(),
                account: account.to_owned(),
                code: field_str(&f, "code"),
                ..Default::default()
            };
            for (k, v) in &f {
                let LoroValue::String(text) = v else { continue };
                if let Some(rest) = k.strip_prefix('a') {
                    let mut parts = rest.splitn(3, '.');
                    let (Some(Ok(version)), Some(Ok(seq))) = (
                        parts.next().map(str::parse::<u32>),
                        parts.next().map(str::parse::<u64>),
                    ) else {
                        continue;
                    };
                    if let Ok(e) = serde_json::from_str::<Entry>(text) {
                        m.added.push((version, seq, e.role, e.sig));
                    }
                } else if let Some(version) =
                    k.strip_prefix('r').and_then(|n| n.parse::<u32>().ok())
                {
                    m.removed.push((version, text.to_string()));
                } else if let Some(rest) = k.strip_prefix('o') {
                    let mut parts = rest.splitn(3, '.');
                    let (Some(Ok(version)), Some(Ok(seq)), Some(_)) = (
                        parts.next().map(str::parse::<u32>),
                        parts.next().map(str::parse::<u64>),
                        parts.next(),
                    ) else {
                        continue;
                    };
                    if let Ok(e) = serde_json::from_str::<Entry>(text) {
                        m.roles.push((version, seq, e.role, e.sig));
                    }
                }
            }
            m.added.sort();
            m.removed.sort();
            m.roles.sort();
            out.push(m);
        }
        out
    }

    /// Merges an update from another device or the server, and says
    /// whether it brought any change this manifest lacked (one delivered
    /// again, or a base folded from changes all here, brings none).
    pub fn import(&self, update: &[u8]) -> Result<bool> {
        let before = self.version();
        match self.doc.import(update) {
            Ok(_) => {}
            // Changes this manifest holds already, with other contents:
            // perhaps one side scrubbed them and the other did not.
            Err(loro::LoroError::UsedOpID { .. }) => self.import_scrubbed(update)?,
            Err(e) => return Err(crdt(e)),
        }
        Ok(self.version() != before)
    }

    /// Whether the removal debt is set, without clearing it (see
    /// [`Manifest::take_removed`]), so it can be stored before the change
    /// that set it.
    pub fn removal_pending(&self) -> bool {
        self.removed.load(Ordering::Relaxed)
    }

    /// Merges a whole history (a base another device folded, or everything
    /// a device sent up to a new server), or a change delivered again, that
    /// holds changes this manifest holds too, scrubbed on one side and not on the other (see
    /// [`Manifest::scrubbed_snapshot`]). Loro turns such an import back, as
    /// it would two devices that wrote under the same peer id, so here the
    /// changes held on both sides are compared first: they may differ only
    /// by values one side could have forgotten (never the value that wins
    /// its field, see [`may_be_scrubbed`]), else the import is turned back
    /// as Loro turned it. Then only the changes this manifest lacks are
    /// merged, and the scrub is owed only if the other side forgot a value
    /// this side still holds.
    fn import_scrubbed(&self, update: &[u8]) -> Result<()> {
        let refused = || CoreError::Crdt("an update reuses changes this manifest holds".into());
        let mut other = LoroDoc::new();
        if other.import(update).map_err(crdt)?.pending.is_some() {
            // An update that builds on changes it does not carry (one
            // delivered again after a scrub here): compared on top of the
            // history it builds on, as held here.
            let meta = LoroDoc::decode_import_blob_meta(update, false).map_err(crdt)?;
            other = self
                .doc
                .fork_at(&meta.start_frontiers)
                .map_err(|_| refused())?;
            if other
                .import(update)
                .map_err(|_| refused())?
                .pending
                .is_some()
            {
                return Err(refused());
            }
        }
        let mine = self.version();
        let theirs = other.oplog_vv();
        let mut common = VersionVector::default();
        for (peer, counter) in mine.iter() {
            if let Some(t) = theirs.get(peer) {
                common.insert(*peer, (*counter).min(*t));
            }
        }
        let ops = |d: &LoroDoc| -> Result<std::collections::BTreeMap<OpId, loro::json::JsonOp>> {
            let json = d
                .export_json_updates_without_peer_compression(&VersionVector::default(), &common)
                .map_err(crdt)?;
            Ok(json
                .changes
                .into_iter()
                .flat_map(|c| {
                    let peer = c.id.peer;
                    c.ops.into_iter().map(move |op| ((peer, op.counter), op))
                })
                .collect())
        };
        let (a, b) = (ops(&self.doc)?, ops(&other)?);
        if a.len() != b.len() || !a.keys().eq(b.keys()) {
            return Err(refused());
        }
        let (won_here, won_there) = (winners(&self.doc, &mine)?, winners(&other, &theirs)?);
        let mut we_hold_more = false;
        for ((id, oa), ob) in a.iter().zip(b.values()) {
            let fits = match compare(oa, ob) {
                Some(Scrubbed::Same) => true,
                Some(Scrubbed::Here) => may_be_scrubbed(&self.doc, &won_here, *id, oa),
                Some(Scrubbed::There) => {
                    we_hold_more = true;
                    may_be_scrubbed(&other, &won_there, *id, ob)
                }
                None => false,
            };
            if !fits {
                return Err(refused());
            }
        }
        let missing = other
            .export(loro::ExportMode::updates(&mine))
            .map_err(crdt)?;
        self.doc.import(&missing).map_err(crdt)?;
        // What this device holds needs the scrub the other had.
        if we_hold_more {
            self.removed.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    /// The whole manifest as one snapshot.
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        self.doc.export(loro::ExportMode::Snapshot).map_err(crdt)
    }

    /// The whole manifest as one snapshot that keeps every change of its
    /// history but forgets what the entries no longer show (finding 4):
    /// each value written into an entry that was later removed, or under a
    /// field a later write replaced, reads as null. What the manifest shows
    /// stays the same, and so does every change's id, so a device that
    /// kept the whole history and one that holds this merge as before, and
    /// an edit made offline meanwhile still lands. What stays: the entries'
    /// ids (random: note, folder and file ids, and the account ids of the
    /// people on our notes) and the names of their fields.
    ///
    /// Done the way `loro::json::redact` does it (values to null, ids and
    /// the order of changes kept), choosing value by value instead of by a
    /// range of versions. Only values in root containers are looked at: the
    /// manifest keeps nothing else (an entry's own map is one, by name).
    pub fn scrubbed_snapshot(&self) -> Result<Vec<u8>> {
        Ok(self.scrubbed(&[])?.0)
    }

    /// [`Manifest::scrubbed_snapshot`], with each of `updates` (changes
    /// this manifest holds, kept apart because they are not sent yet) made
    /// again from the scrubbed history: the same changes, scrubbed the same
    /// way. Kept as written, such an update would hold under the same ids
    /// what the snapshot forgot, and the two would not load together.
    pub fn scrubbed(&self, updates: &[Vec<u8>]) -> Result<(Vec<u8>, Vec<Vec<u8>>)> {
        let clean = self.scrubbed_doc()?;
        let snapshot = clean.export(loro::ExportMode::Snapshot).map_err(crdt)?;
        let again = updates
            .iter()
            .map(|u| {
                let meta = LoroDoc::decode_import_blob_meta(u, false).map_err(crdt)?;
                let spans: Vec<loro::IdSpan> = meta
                    .partial_end_vv
                    .iter()
                    .filter_map(|(peer, end)| {
                        let start = meta.partial_start_vv.get(peer).copied().unwrap_or(0);
                        (start < *end).then(|| loro::IdSpan::new(*peer, start, *end))
                    })
                    .collect();
                clean
                    .export(loro::ExportMode::updates_in_range(spans))
                    .map_err(crdt)
            })
            .collect::<Result<Vec<_>>>()?;
        Ok((snapshot, again))
    }

    /// The history with what the entries no longer show forgotten (see
    /// [`Manifest::scrubbed_snapshot`]), as a document of its own.
    fn scrubbed_doc(&self) -> Result<LoroDoc> {
        use loro::json::{JsonOpContent, MapOp};
        let mut json = self
            .doc
            .export_json_updates(&VersionVector::default(), &self.version())
            .map_err(crdt)?;
        for op in json.changes.iter_mut().flat_map(|c| c.ops.iter_mut()) {
            let JsonOpContent::Map(MapOp::Insert { key, value }) = &mut op.content else {
                continue;
            };
            // Containers, and the marks that tie an entry's map to its key,
            // carry nothing of the entry; a null has nothing to forget.
            if matches!(
                value,
                LoroValue::Null | LoroValue::Binary(_) | LoroValue::Container(_)
            ) || !op.container.is_root()
            {
                continue;
            }
            let map = self.doc.get_map(op.container.clone());
            let shown = !map.is_deleted()
                && matches!(map.get(key), Some(ValueOrContainer::Value(v)) if v == *value);
            if !shown {
                *value = LoroValue::Null;
            }
        }
        let clean = LoroDoc::new();
        clean.import_json_updates(json).map_err(crdt)?;
        // Never hand on a manifest that shows anything else, or lacks a change.
        let same = clean.oplog_vv() == self.version()
            && ROOTS.iter().all(|r| {
                clean.get_map(*r).get_deep_value() == self.doc.get_map(*r).get_deep_value()
            });
        if !same {
            return Err(CoreError::Crdt(
                "the scrubbed manifest does not match the manifest".into(),
            ));
        }
        Ok(clean)
    }

    /// The whole history as one update (what a fresh server needs).
    pub fn export_all(&self) -> Result<Vec<u8>> {
        self.doc
            .export(loro::ExportMode::updates(&VersionVector::default()))
            .map_err(crdt)
    }
}

/// Folder parents as the store can hold them: a parent that no longer
/// exists becomes the root, and a cycle (two devices moved two folders into
/// each other at the same time) is broken by sending the folder with the
/// smallest id in the loop to the root. Every device reaches the same tree.
pub(crate) fn sane_parents(folders: &[ManifestFolder]) -> Vec<(String, Option<String>)> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut parent: BTreeMap<&str, Option<&str>> = folders
        .iter()
        .map(|f| (f.id.as_str(), f.parent.as_deref()))
        .collect();
    let ids: BTreeSet<&str> = parent.keys().copied().collect();
    for p in parent.values_mut() {
        if let Some(x) = p
            && !ids.contains(x)
        {
            *p = None;
        }
    }
    loop {
        let mut broke = false;
        for &start in &ids {
            let mut path = vec![start];
            let mut cur = parent[start];
            while let Some(c) = cur {
                if let Some(pos) = path.iter().position(|&x| x == c) {
                    let cycle = &path[pos..];
                    let smallest = *cycle.iter().min().expect("cycle is non-empty");
                    parent.insert(smallest, None);
                    broke = true;
                    break;
                }
                path.push(c);
                cur = parent[c];
            }
            if broke {
                break;
            }
        }
        if !broke {
            break;
        }
    }
    parent
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.map(str::to_owned)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(id: &str, parent: Option<&str>) -> ManifestFolder {
        ManifestFolder {
            id: id.into(),
            name: id.to_uppercase(),
            parent: parent.map(Into::into),
            sort: 0,
            icon: None,
            color: None,
        }
    }

    #[test]
    fn a_version_that_does_not_know_icons_keeps_them_when_it_writes_the_folder() {
        let m = Manifest::load(1, None, &[]).unwrap();
        let mut f = folder("a", None);
        f.icon = Some("lucide:book".into());
        f.color = Some("teal".into());
        m.change(|m| m.put_folder(&f)).unwrap();
        // What an older version writes when it renames the folder: only the
        // fields it knows.
        let older = Manifest::load(2, Some(&m.snapshot().unwrap()), &[]).unwrap();
        let up = older
            .change(|o| {
                let map = o
                    .doc
                    .get_map("folders")
                    .ensure_mergeable_map("a")
                    .map_err(crdt)?;
                set(&map, "name", LoroValue::from("Renomeada"))?;
                set(&map, "parent", LoroValue::Null)?;
                set(&map, "sort", LoroValue::from(0))
            })
            .unwrap()
            .unwrap();
        m.import(&up).unwrap();
        let got = &m.folders()[0];
        assert_eq!(got.name, "Renomeada");
        assert_eq!(got.icon.as_deref(), Some("lucide:book"));
        assert_eq!(got.color.as_deref(), Some("teal"));
    }

    fn note(id: &str) -> ManifestNote {
        ManifestNote {
            id: id.into(),
            kind: "doc".into(),
            folder: None,
            pinned: false,
            trashed: None,
            created: 1,
            key: "{}".into(),
            owner: None,
            old_keys: vec![],
            signed_from: None,
            edits_pq_from: None,
            pass: None,
        }
    }

    #[test]
    fn concurrent_edits_to_different_fields_both_survive() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let base = a.change(|m| m.put_note(&note("n"))).unwrap().unwrap();
        let b = Manifest::load(2, None, &[base]).unwrap();

        let ua = a
            .change(|m| {
                m.put_note(&ManifestNote {
                    pinned: true,
                    ..note("n")
                })
            })
            .unwrap()
            .unwrap();
        let ub = b
            .change(|m| {
                m.put_note(&ManifestNote {
                    folder: Some("f".into()),
                    ..note("n")
                })
            })
            .unwrap()
            .unwrap();
        a.import(&ub).unwrap();
        b.import(&ua).unwrap();
        for m in [&a, &b] {
            let n = &m.notes()[0];
            assert!(n.pinned);
            assert_eq!(n.folder.as_deref(), Some("f"));
        }
        // Writing the same values again records nothing.
        assert!(a.change(|m| m.put_note(&a.notes()[0])).unwrap().is_none());
    }

    fn attachment(id: &str, note: &str) -> ManifestAttachment {
        ManifestAttachment {
            id: id.into(),
            note: note.into(),
            name: "artigo.pdf".into(),
            mime: "application/pdf".into(),
            size: 2_000_000,
            doi: Some("10.1/x".into()),
            key: "{}".into(),
            fingerprint: "ab".repeat(32),
            pieces: 2,
            created: 5,
        }
    }

    #[test]
    fn attachments_travel_in_the_manifest_and_half_entries_are_skipped() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let up = a
            .change(|m| {
                m.put_attachment(&attachment("a1", "n1"))?;
                m.put_attachment(&attachment("a2", "n1"))
            })
            .unwrap()
            .unwrap();
        let b = Manifest::load(2, None, &[up]).unwrap();
        assert_eq!(
            b.attachments(),
            vec![attachment("a1", "n1"), attachment("a2", "n1")]
        );
        assert_eq!(b.attachment("a2"), Some(attachment("a2", "n1")));
        let gone = b.change(|m| m.remove_attachment("a1")).unwrap().unwrap();
        a.import(&gone).unwrap();
        assert_eq!(a.attachments(), vec![attachment("a2", "n1")]);
        assert_eq!(a.attachment("a1"), None);
        // An entry with no pieces, a negative size or no key is not read.
        a.change(|m| {
            let map = m
                .doc
                .get_map("attachments")
                .ensure_mergeable_map("bad")
                .unwrap();
            for (k, v) in [
                ("note", "n1"),
                ("name", "x"),
                ("mime", "y"),
                ("fingerprint", "f"),
            ] {
                map.insert(k, v).unwrap();
            }
            map.insert("size", -1i64).unwrap();
            map.insert("pieces", 0i64).unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!(a.attachments(), vec![attachment("a2", "n1")]);
    }

    #[test]
    fn removal_and_snapshot_round_trip() {
        let a = Manifest::load(1, None, &[]).unwrap();
        a.change(|m| {
            m.put_folder(&folder("f", None))?;
            m.put_note(&note("n"))?;
            m.put_note(&note("gone"))
        })
        .unwrap();
        a.change(|m| m.remove_note("gone")).unwrap();
        let b = Manifest::load(3, Some(&a.snapshot().unwrap()), &[]).unwrap();
        assert_eq!(b.folders(), vec![folder("f", None)]);
        assert_eq!(b.notes(), vec![note("n")]);
        assert!(!b.has_note("gone"));
    }

    #[test]
    fn two_devices_creating_the_same_entry_merge_their_fields() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let b = Manifest::load(2, None, &[]).unwrap();
        let ua = a
            .change(|m| {
                m.put_note(&ManifestNote {
                    pinned: true,
                    ..note("n")
                })
            })
            .unwrap()
            .unwrap();
        // B touches only one field of the same entry (a partial write, as a
        // concurrent folder move would be). Mergeable child maps give both
        // devices the same container, so A's fields are not replaced.
        let ub = b
            .change(|m| {
                let e = m
                    .doc
                    .get_map("notes")
                    .ensure_mergeable_map("n")
                    .map_err(crdt)?;
                set(&e, "folder", LoroValue::from("f"))
            })
            .unwrap()
            .unwrap();
        a.import(&ub).unwrap();
        b.import(&ua).unwrap();
        assert_eq!(a.notes(), b.notes());
        let n = &a.notes()[0];
        assert!(n.pinned);
        assert_eq!(n.folder.as_deref(), Some("f"));
        // Removing and re-adding still works.
        a.change(|m| m.remove_note("n")).unwrap();
        assert!(a.notes().is_empty());
        a.change(|m| m.put_note(&note("n"))).unwrap();
        assert_eq!(a.notes(), vec![note("n")]);
    }

    #[test]
    fn dangling_parents_and_cycles_are_repaired_the_same_everywhere() {
        let fs = vec![
            folder("a", Some("b")),
            folder("b", Some("a")),
            folder("c", Some("missing")),
            folder("d", Some("c")),
        ];
        let p = sane_parents(&fs);
        let get = |id: &str| p.iter().find(|(k, _)| k == id).unwrap().1.clone();
        assert_eq!(get("a"), None);
        assert_eq!(get("b").as_deref(), Some("a"));
        assert_eq!(get("c"), None);
        assert_eq!(get("d").as_deref(), Some("c"));
        let mut reversed = fs;
        reversed.reverse();
        assert_eq!(sane_parents(&reversed), p);
    }
    #[test]
    fn cover_templates_travel_in_the_manifest_and_go_when_deleted() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let cover = ManifestCover {
            id: "u-1".into(),
            name: "Pôster".into(),
            kind: "note".into(),
            source: "# .read {titulo}".into(),
            created: 7,
        };
        let up = a.change(|m| m.put_cover(&cover)).unwrap().unwrap();
        let b = Manifest::load(2, None, &[up]).unwrap();
        assert_eq!(b.covers(), vec![cover.clone()]);
        // A snapshot (what compaction keeps and a new device downloads)
        // still has it.
        let c = Manifest::load(3, Some(&b.snapshot().unwrap()), &[]).unwrap();
        assert_eq!(c.covers(), vec![cover]);
        let gone = c.change(|m| m.remove_cover("u-1")).unwrap().unwrap();
        a.import(&gone).unwrap();
        assert!(a.covers().is_empty());
    }

    /// Note "n1" with these two marks.
    fn marked(signed_from: Option<u32>, edits_pq_from: Option<u32>) -> ManifestNote {
        ManifestNote {
            signed_from,
            edits_pq_from,
            ..note("n1")
        }
    }

    /// The two marks note "n1" holds in `m`.
    fn marks(m: &Manifest) -> (Option<u32>, Option<u32>) {
        let n = m.notes().into_iter().find(|n| n.id == "n1").unwrap();
        (n.signed_from, n.edits_pq_from)
    }

    /// The marks from which a note takes only signed edits only move
    /// down: a device that writes a higher one, or none, leaves the lower
    /// one another device wrote (CodeRabbit on PR 88).
    #[test]
    fn the_signed_edit_marks_only_move_down() {
        let m = Manifest::load(1, None, &[]).unwrap();
        let with = marked;
        m.change(|m| m.put_note(&with(Some(3), Some(4)))).unwrap();
        assert_eq!(marks(&m), (Some(3), Some(4)));
        m.change(|m| m.put_note(&with(Some(5), Some(6)))).unwrap();
        assert_eq!(marks(&m), (Some(3), Some(4)), "never raised");
        m.change(|m| m.put_note(&with(None, None))).unwrap();
        assert_eq!(marks(&m), (Some(3), Some(4)), "never erased");
        m.change(|m| m.put_note(&with(Some(2), Some(1)))).unwrap();
        assert_eq!(marks(&m), (Some(2), Some(1)), "lowered");
    }

    /// Two devices lower the same mark at once, to 2 and to 3, before
    /// they sync: after the merge, both read 2, whichever plain value the
    /// merge kept, and so does a device that only now loads the manifest
    /// (CodeRabbit on PR 88).
    #[test]
    fn marks_lowered_on_two_devices_at_once_keep_the_lowest() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let first = a.change(|m| m.put_note(&note("n1"))).unwrap().unwrap();
        let b = Manifest::load(2, None, &[]).unwrap();
        b.import(&first).unwrap();
        let with = |v| marked(Some(v), Some(v));
        let from_a = a.change(|m| m.put_note(&with(2))).unwrap().unwrap();
        let from_b = b.change(|m| m.put_note(&with(3))).unwrap().unwrap();
        a.import(&from_b).unwrap();
        b.import(&from_a).unwrap();
        assert_eq!(marks(&a), (Some(2), Some(2)));
        assert_eq!(marks(&b), (Some(2), Some(2)));
        let c = Manifest::load(3, None, &[]).unwrap();
        c.import(&first).unwrap();
        c.import(&from_a).unwrap();
        c.import(&from_b).unwrap();
        assert_eq!(marks(&c), (Some(2), Some(2)));
        // A later write of 3 from either side still changes nothing.
        b.change(|m| m.put_note(&with(3))).unwrap();
        assert_eq!(marks(&b), (Some(2), Some(2)));
    }

    /// Every string value the manifest's history holds, as JSON.
    fn history(m: &Manifest) -> String {
        let json = m
            .doc
            .export_json_updates(&VersionVector::default(), &m.version())
            .unwrap();
        serde_json::to_string(&json).unwrap()
    }

    fn secret_note(id: &str, key: &str) -> ManifestNote {
        ManifestNote {
            key: key.into(),
            pass: Some(format!("pass-{key}")),
            signed_from: Some(2),
            edits_pq_from: None,
            ..note(id)
        }
    }

    #[test]
    fn a_scrubbed_manifest_forgets_removed_and_replaced_values_only() {
        let a = Manifest::load(1, None, &[]).unwrap();
        a.change(|m| {
            m.put_note(&secret_note("x", "CHAVE-APAGADA"))?;
            m.put_note(&secret_note("y", "CHAVE-VIVA"))?;
            m.put_folder(&ManifestFolder {
                name: "Nome antigo".into(),
                ..folder("f", None)
            })?;
            m.put_member_added("x", "conta", "codigo", 1, 1, "i", "editor", "ASSINATURA")?;
            m.put_member_added(
                "y",
                "conta",
                "codigo",
                1,
                1,
                "i",
                "editor",
                "ASSINATURA-VIVA",
            )
        })
        .unwrap();
        a.change(|m| {
            m.put_folder(&ManifestFolder {
                name: "Nome novo".into(),
                ..folder("f", None)
            })?;
            m.remove_note("x")?;
            m.remove_members("x")
        })
        .unwrap();
        let before = history(&a);
        assert!(before.contains("CHAVE-APAGADA") && before.contains("Nome antigo"));

        let scrubbed = Manifest::load(1, Some(&a.scrubbed_snapshot().unwrap()), &[]).unwrap();
        let after = history(&scrubbed);
        for gone in [
            "CHAVE-APAGADA",
            "pass-CHAVE-APAGADA",
            "Nome antigo",
            "\"ASSINATURA\"",
        ] {
            assert!(!after.contains(gone), "{gone} is still in the history");
        }
        for kept in [
            "CHAVE-VIVA",
            "pass-CHAVE-VIVA",
            "Nome novo",
            "ASSINATURA-VIVA",
        ] {
            assert!(after.contains(kept), "{kept} went missing");
        }
        // It shows the same, with the same changes.
        assert_eq!(scrubbed.notes(), a.notes());
        assert_eq!(scrubbed.folders(), a.folders());
        assert_eq!(scrubbed.members(), a.members());
        assert_eq!(scrubbed.version(), a.version());
    }

    #[test]
    fn a_scrubbed_device_and_one_with_the_whole_history_still_merge() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let base = a
            .change(|m| {
                m.put_note(&secret_note("x", "CHAVE-APAGADA"))?;
                m.put_note(&note("y"))
            })
            .unwrap()
            .unwrap();
        let b = Manifest::load(2, None, &[base]).unwrap();
        // Offline on B: a pin.
        let pin = b
            .change(|m| {
                m.put_note(&ManifestNote {
                    pinned: true,
                    ..note("y")
                })
            })
            .unwrap()
            .unwrap();
        // On A, at the same time: the removal, then the scrub.
        let removal = a.change(|m| m.remove_note("x")).unwrap().unwrap();
        let a = Manifest::load(1, Some(&a.scrubbed_snapshot().unwrap()), &[]).unwrap();
        a.import(&pin).unwrap();
        b.import(&removal).unwrap();
        assert_eq!(a.notes(), b.notes());
        assert!(a.notes()[0].pinned);
        // B's whole history, the old values with it, changes nothing on A.
        a.import(&b.export_all().unwrap()).unwrap();
        assert!(!history(&a).contains("CHAVE-APAGADA"));
        assert_eq!(a.notes(), b.notes());
        // And A's scrubbed history changes nothing on B.
        b.import(&a.export_all().unwrap()).unwrap();
        assert_eq!(a.notes(), b.notes());
    }

    #[test]
    fn an_entry_that_comes_back_is_whole_on_every_device() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let made = a
            .change(|m| m.put_note(&secret_note("x", "K")))
            .unwrap()
            .unwrap();
        let removal = a.change(|m| m.remove_note("x")).unwrap().unwrap();
        // B kept the whole history; A scrubbed its own.
        let b = Manifest::load(2, None, &[made, removal]).unwrap();
        let a = Manifest::load(1, Some(&a.scrubbed_snapshot().unwrap()), &[]).unwrap();
        // B brings the note back with the same key and no pass: the key is
        // written though it equals the old one, and the old pass goes.
        let back = ManifestNote {
            pass: None,
            signed_from: None,
            edits_pq_from: None,
            ..secret_note("x", "K")
        };
        let up = b.change(|m| m.put_note(&back)).unwrap().unwrap();
        a.import(&up).unwrap();
        assert_eq!(b.notes(), vec![back.clone()]);
        assert_eq!(a.notes(), vec![back]);
    }

    #[test]
    fn removing_an_entry_is_noticed_here_and_from_elsewhere() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let made = a.change(|m| m.put_note(&note("x"))).unwrap().unwrap();
        assert!(!a.take_removed());
        let renamed = a
            .change(|m| {
                m.put_note(&ManifestNote {
                    pinned: true,
                    ..note("x")
                })
            })
            .unwrap()
            .unwrap();
        assert!(!a.take_removed(), "a change of field is not a removal");
        let removal = a.change(|m| m.remove_note("x")).unwrap().unwrap();
        assert!(a.take_removed());
        assert!(!a.take_removed(), "asked once, it is cleared");
        let b = Manifest::load(2, None, &[made]).unwrap();
        b.import(&renamed).unwrap();
        assert!(!b.take_removed());
        b.import(&removal).unwrap();
        assert!(b.take_removed());
        // Loading a history with removals in it is not news.
        let c = Manifest::load(3, Some(&b.snapshot().unwrap()), &[]).unwrap();
        assert!(!c.take_removed());
    }

    #[test]
    fn removing_a_notes_people_leaves_the_other_notes_people() {
        let a = Manifest::load(1, None, &[]).unwrap();
        a.change(|m| {
            m.put_member_added("x", "ana", "c", 1, 1, "i", "editor", "s")?;
            m.put_member_added("x", "bia", "c", 1, 1, "i", "editor", "s")?;
            m.put_member_added("xy", "ana", "c", 1, 1, "i", "editor", "s")
        })
        .unwrap();
        a.change(|m| m.remove_members("x")).unwrap();
        let left: Vec<_> = a.members().into_iter().map(|m| m.note).collect();
        assert_eq!(left, vec!["xy".to_string()]);
    }

    #[test]
    fn a_history_that_differs_by_more_than_a_scrub_is_turned_back() {
        // Two devices that wrote under the same peer id: the same change id,
        // another field. That is not a scrub, and stays refused.
        let a = Manifest::load(7, None, &[]).unwrap();
        a.change(|m| m.put_note(&note("x"))).unwrap();
        let b = Manifest::load(7, None, &[]).unwrap();
        b.change(|m| m.put_folder(&folder("x", None))).unwrap();
        assert!(a.import(&b.export_all().unwrap()).is_err());
        assert_eq!(a.notes(), vec![note("x")]);
        assert!(a.folders().is_empty());
        // The same change with another value, neither one null, too.
        let c = Manifest::load(7, None, &[]).unwrap();
        c.change(|m| {
            m.put_note(&ManifestNote {
                kind: "canvas".into(),
                ..note("x")
            })
        })
        .unwrap();
        assert!(a.import(&c.export_all().unwrap()).is_err());
        assert_eq!(a.notes(), vec![note("x")]);
    }

    #[test]
    fn a_folded_base_reaches_a_device_that_kept_part_of_the_history() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let first = a
            .change(|m| m.put_note(&secret_note("x", "CHAVE-VELHA")))
            .unwrap()
            .unwrap();
        // B read only the first change before A went on.
        let b = Manifest::load(2, None, &[first]).unwrap();
        a.change(|m| {
            m.put_note(&secret_note("x", "CHAVE-NOVA"))?;
            m.put_note(&secret_note("z", "CHAVE-SUMIDA"))
        })
        .unwrap();
        a.change(|m| m.remove_note("z")).unwrap();
        a.take_removed();
        // The base A folds: B holds the first change unscrubbed.
        let base = a.scrubbed_snapshot().unwrap();
        b.import(&base).unwrap();
        assert_eq!(b.notes(), a.notes());
        assert_eq!(b.version(), a.version());
        // What B lacked came scrubbed; what B held stays until B scrubs it.
        let held = history(&b);
        assert!(!held.contains("CHAVE-SUMIDA"));
        assert!(held.contains("CHAVE-VELHA"));
        assert!(b.take_removed(), "B is told to scrub what it holds");
        let b = Manifest::load(2, Some(&b.scrubbed_snapshot().unwrap()), &[]).unwrap();
        assert!(!history(&b).contains("CHAVE-VELHA"));
        assert_eq!(b.notes(), a.notes());
    }

    #[test]
    fn a_stored_history_with_a_scrubbed_and_a_whole_copy_still_opens() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let whole = a
            .change(|m| {
                m.put_note(&secret_note("x", "CHAVE-VIVA"))?;
                m.put_note(&secret_note("z", "CHAVE-SUMIDA"))
            })
            .unwrap()
            .unwrap();
        let gone = a.change(|m| m.remove_note("z")).unwrap().unwrap();
        // The snapshot was scrubbed; a base folded elsewhere, from before
        // the scrub, was stored after it.
        let clean = a.scrubbed_snapshot().unwrap();
        let m = Manifest::load(2, Some(&clean), &[whole, gone]).unwrap();
        assert_eq!(m.notes(), a.notes());
        assert_eq!(m.version(), a.version());
        assert!(m.take_removed(), "what was stored is owed a scrub");
        // The loaded copy is not watched twice: a later removal still counts.
        m.change(|m| m.remove_note("x")).unwrap();
        assert!(m.take_removed());
    }

    /// A change delivered again after this device scrubbed what it held
    /// (its stored copy was folded away meanwhile) is held already: it
    /// brings nothing, is not turned back, and leaves nothing to scrub.
    #[test]
    fn a_change_delivered_again_after_a_scrub_is_held_already() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let made = a
            .change(|m| m.put_folder(&folder("f", None)))
            .unwrap()
            .unwrap();
        // Builds on `made`, which it does not carry, and names the secret.
        let renamed = a
            .change(|m| {
                m.put_folder(&ManifestFolder {
                    name: "pasta-segredo".into(),
                    ..folder("f", None)
                })
            })
            .unwrap()
            .unwrap();
        let gone = a.change(|m| m.remove_folder("f")).unwrap().unwrap();
        let clean = Manifest::load(2, Some(&a.scrubbed_snapshot().unwrap()), &[]).unwrap();
        for u in [&made, &renamed, &gone] {
            assert!(!clean.import(u).unwrap(), "nothing new");
        }
        assert!(!clean.take_removed());
        assert!(!history(&clean).contains("pasta-segredo"));
    }

    /// A null that wins its field was written as null, never scrubbed: the
    /// same change id holding a value elsewhere is two devices under one
    /// peer id, and is turned back.
    #[test]
    fn a_null_written_under_a_reused_change_id_is_turned_back() {
        let a = Manifest::load(7, None, &[]).unwrap();
        let first = a
            .change(|m| {
                m.put_note(&ManifestNote {
                    trashed: Some(1),
                    ..note("x")
                })
            })
            .unwrap()
            .unwrap();
        let b = Manifest::load(7, None, &[first]).unwrap();
        // The same next change id: A empties the field, B writes another
        // value in it.
        a.change(|m| m.put_note(&note("x"))).unwrap();
        b.change(|m| {
            m.put_note(&ManifestNote {
                trashed: Some(2),
                ..note("x")
            })
        })
        .unwrap();
        assert!(a.import(&b.export_all().unwrap()).is_err());
        assert_eq!(a.notes(), vec![note("x")]);
    }

    /// A device that scrubbed already owes no scrub for a whole history
    /// of the same changes (it holds nothing that history forgot), and a
    /// device holding no more than a scrubbed base owes none either.
    #[test]
    fn a_whole_history_reaching_a_scrubbed_device_owes_no_scrub() {
        let a = Manifest::load(1, None, &[]).unwrap();
        a.change(|m| m.put_note(&secret_note("z", "CHAVE-SUMIDA")))
            .unwrap();
        a.change(|m| m.remove_note("z")).unwrap();
        a.take_removed();
        let clean = Manifest::load(2, Some(&a.scrubbed_snapshot().unwrap()), &[]).unwrap();
        assert!(!clean.import(&a.export_all().unwrap()).unwrap());
        assert!(
            !clean.take_removed(),
            "nothing held here was forgotten there"
        );
        let again = Manifest::load(3, Some(&a.scrubbed_snapshot().unwrap()), &[]).unwrap();
        assert!(!again.import(&clean.scrubbed_snapshot().unwrap()).unwrap());
        assert!(!again.take_removed());
    }

    /// An entry made and removed within one update never shows, yet its
    /// values are in the history all the same: the watch still counts the
    /// removal (Loro reports the field it touched), so the scrub is owed.
    #[test]
    fn an_entry_made_and_removed_in_one_update_owes_the_scrub() {
        let a = Manifest::load(1, None, &[]).unwrap();
        let both = a
            .change(|m| {
                m.put_folder(&ManifestFolder {
                    name: "pasta-relampago".into(),
                    ..folder("f", None)
                })?;
                m.remove_folder("f")
            })
            .unwrap()
            .unwrap();
        let b = Manifest::load(2, None, &[]).unwrap();
        assert!(b.import(&both).unwrap());
        assert!(b.folders().is_empty());
        assert!(b.take_removed());
    }
}
