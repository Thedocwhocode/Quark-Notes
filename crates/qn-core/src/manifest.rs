//! The manifest: one encrypted Loro document per account that lists its
//! folders and notes (with each note's wrapped key). It is the table of
//! contents a new device downloads to rebuild the vault, and how folder
//! moves, pins and trash travel between devices.
//!
//! Each folder and note is a nested map, one field per property, so two
//! devices that change different properties of the same note at the same
//! time (one pins it, the other moves it) both keep their change. Only
//! edits to the same property resolve by last writer.

use loro::{Frontiers, LoroDoc, LoroMap, LoroValue, ValueOrContainer, VersionVector};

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
    /// The owner's newest pass letting this account edit a note shared with
    /// it: `"<version>:<hex>"`.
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

pub struct Manifest {
    doc: LoroDoc,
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

type Fields = std::collections::HashMap<String, LoroValue>;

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
        let doc = LoroDoc::new();
        doc.set_peer_id(peer).map_err(crdt)?;
        if let Some(s) = snapshot {
            doc.import(s).map_err(crdt)?;
        }
        if !updates.is_empty() {
            doc.import_batch(updates).map_err(crdt)?;
        }
        Ok(Self { doc })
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
        let m = self
            .doc
            .get_map("folders")
            .ensure_mergeable_map(&f.id)
            .map_err(crdt)?;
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
        let m = self
            .doc
            .get_map("notes")
            .ensure_mergeable_map(&n.id)
            .map_err(crdt)?;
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
        // Written only when known: a device that has not learned them yet
        // does not erase what another wrote.
        if let Some(v) = n.signed_from {
            set(&m, "signed_from", LoroValue::from(i64::from(v)))?;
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
        let m = self
            .doc
            .get_map("attachments")
            .ensure_mergeable_map(&a.id)
            .map_err(crdt)?;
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
        let m = self
            .doc
            .get_map("covers")
            .ensure_mergeable_map(&c.id)
            .map_err(crdt)?;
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
                    signed_from: field_i64(&f, "signed_from").and_then(|v| u32::try_from(v).ok()),
                    pass: field_str(&f, "pass"),
                    id,
                })
            })
            .collect()
    }

    /// The map of decisions about one account on one note, made if missing.
    fn member_map(&self, note: &str, account: &str) -> Result<LoroMap> {
        self.doc
            .get_map("members")
            .ensure_mergeable_map(&format!("{note}/{account}"))
            .map_err(crdt)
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

    /// Merges an update from another device or the server.
    pub fn import(&self, update: &[u8]) -> Result<()> {
        self.doc.import(update).map_err(crdt)?;
        Ok(())
    }

    /// The whole manifest as one snapshot.
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        self.doc.export(loro::ExportMode::Snapshot).map_err(crdt)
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
}
