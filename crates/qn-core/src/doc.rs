//! One note as a Loro document. Text notes keep their body in the `body`
//! text container; canvas notes keep one JSON value per element in the
//! `elements` map, so two people moving different shapes never conflict.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use loro::cursor::Side;
use loro::{
    ContainerID, ContainerTrait, ExportMode, Frontiers, ID, LoroDoc, LoroText, LoroValue,
    UpdateOptions, ValueOrContainer, VersionVector,
};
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
    /// Deleted characters that anchors point to, each with a live
    /// character standing in for it (see [`StandIn`]), so they are looked
    /// up in the note's past once, not on every reading.
    stand_ins: Mutex<HashMap<ID, StandIn>>,
    /// Characters anchors point to that a reading found still there: they
    /// need no shared look into the past ([`past_places`]) when the next
    /// reading counts what it does not know yet.
    seen_live: Mutex<HashSet<ID>>,
    /// How many deleted characters readings have had to look up in the
    /// note's past (no stand-in held them yet): what the stand-ins save is
    /// counted, not timed (see [`NoteDoc::looked_back`]).
    looked_back: std::sync::atomic::AtomicUsize,
    /// How many times readings have gone through the note's history: each
    /// deleted character Loro looked up alone, each shared look
    /// ([`past_places`]) by its passes. Counted, not timed, so a test can
    /// tell work that grows with the history from a slow runner.
    history_passes: std::sync::atomic::AtomicUsize,
}

/// Most stand-ins one note keeps; past this the cache starts again empty
/// (each comment pins two characters, see `comments::MAX_COMMENTS`).
const MAX_STAND_INS: usize = 8192;

/// Where a deleted character stood, held by a character still there: a
/// deleted character is found only by going back through the note's past
/// to where it was deleted and forward again, which costs the whole
/// history since then (Loro's cursor fallback). Once found, the live
/// character at that spot (or the one just before it, at the end of the
/// text) takes its place, as Loro's own "updated cursor" does.
///
/// Analogy: a house that was torn down is found once in the old city
/// plans; from then on its place is given as "right before the bakery",
/// and only if the bakery closes too are the old plans opened again.
#[derive(Clone, Debug)]
struct StandIn {
    /// The live character.
    id: ID,
    /// The deleted one stood just after it (at the end of the text),
    /// not just before it.
    after: bool,
    /// The version it was found at: it holds for versions that include
    /// it, where the character is deleted too (a deletion is for good).
    since: VersionVector,
}

/// Fewer characters than this to place for the first time are looked up
/// in the note's past one by one (Loro's cursor fallback): the shared look
/// ([`past_places`]) costs about three passes over the history, one each
/// costs the history since its deletion.
const SHARED_PAST_MIN: usize = 4;

/// Where the characters `gone` (deleted at `doc`'s version, the text in
/// root container `body`) stood, as Unicode offsets into that text, found
/// together: the history is read once to learn when each was written and
/// deleted; the note is opened at the fewest versions where they all still
/// stand (in Lamport order, any first part of the history is a version),
/// each found there, and the change from that version to `doc`'s carries
/// them forward, landing where the deleted stretch was. A character this
/// cannot place for certain (written and deleted in one change, or with
/// text written right where it was deleted, which only the note's own
/// order settles) is left out, for Loro to look up alone.
///
/// Also returns how many passes over the history that took (the read,
/// then one per version opened), which readings count
/// ([`NoteDoc::history_passes`]).
///
/// Analogy: rather than opening the city archives once per demolished
/// house, open the plans of the year before the demolitions began, mark
/// every house there, then follow one list of the changes since.
fn past_places(doc: &LoroDoc, body: &ContainerID, gone: &[ID]) -> (HashMap<ID, usize>, usize) {
    use loro::json::{JsonOpContent, TextOp};
    let mut out = HashMap::new();
    if gone.len() < SHARED_PAST_MIN {
        return (out, 0);
    }
    let Ok(json) = doc
        .export_json_updates_without_peer_compression(&VersionVector::default(), &doc.oplog_vv())
    else {
        return (out, 0);
    };
    // The read of the whole history above, then one per version opened.
    let mut passes = 1;
    let mut changes: Vec<_> = json.changes.iter().collect();
    changes.sort_by_key(|c| (c.lamport, c.id.peer));
    let index: HashMap<ID, usize> = changes.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
    // The first change that deletes each of `gone`.
    let mut by_peer: HashMap<u64, Vec<i32>> = HashMap::new();
    for id in gone {
        by_peer.entry(id.peer).or_default().push(id.counter);
    }
    for counters in by_peer.values_mut() {
        counters.sort_unstable();
    }
    let mut deleted_in: HashMap<ID, usize> = HashMap::new();
    for (i, change) in changes.iter().enumerate() {
        for op in change.ops.iter().filter(|op| &op.container == body) {
            let JsonOpContent::Text(TextOp::Delete { len, start_id, .. }) = &op.content else {
                continue;
            };
            let Some(counters) = by_peer.get(&start_id.peer) else {
                continue;
            };
            let end = start_id.counter.saturating_add(len.unsigned_abs() as i32);
            let first = counters.partition_point(|&c| c < start_id.counter);
            for &c in counters[first..].iter().take_while(|&&c| c < end) {
                deleted_in.entry(ID::new(start_id.peer, c)).or_insert(i);
            }
        }
    }
    // Each character stands in the versions `written..deleted`; the fewest
    // versions that hold them all are picked, latest end first (interval
    // stabbing).
    let mut spans: Vec<(usize, usize, ID)> = gone
        .iter()
        .filter_map(|id| {
            let written = *index.get(&doc.get_change(*id)?.id)?;
            let deleted = *deleted_in.get(id)?;
            // `then_some` would compute `deleted - 1` even when nothing
            // stood before the deletion (deleted 0): checked first.
            if deleted > written {
                Some((written, deleted - 1, *id))
            } else {
                None
            }
        })
        .collect();
    spans.sort_by_key(|s| s.1);
    let mut groups: Vec<(usize, Vec<ID>)> = Vec::new();
    for (written, last, id) in spans {
        match groups.last_mut() {
            Some((at, ids)) if written <= *at => ids.push(id),
            _ => groups.push((last, vec![id])),
        }
    }
    let target = doc.oplog_frontiers();
    let mut vv = VersionVector::default();
    let mut upto = 0;
    for (at, ids) in groups {
        while upto <= at {
            let id = changes[upto].id;
            if let Some(meta) = doc.get_change(id) {
                vv.extend_to_include_last_id(ID::new(id.peer, id.counter + meta.len as i32 - 1));
            }
            upto += 1;
        }
        // One character alone costs Loro no more than this would.
        if ids.len() < 2 {
            continue;
        }
        let then = doc.vv_to_frontiers(&vv);
        out.extend(carried_forward(doc, body, &then, &target, &ids));
        passes += 1;
    }
    (out, passes)
}

/// [`past_places`] for the characters `ids`, all standing at version
/// `then` and deleted by `target` (a later version of `doc`): where each
/// stood, in `target`'s text, when that is certain.
fn carried_forward(
    doc: &LoroDoc,
    body: &ContainerID,
    then: &Frontiers,
    target: &Frontiers,
    ids: &[ID],
) -> Vec<(ID, usize)> {
    use loro::TextDelta;
    let Ok(old) = doc.fork_at(then) else {
        return Vec::new();
    };
    let text = old.get_text(body.clone());
    let mut at: Vec<(usize, ID)> = ids
        .iter()
        .filter_map(|id| {
            let cursor = loro::cursor::Cursor::new(Some(*id), body.clone(), Side::Middle, 0);
            let pos = old.get_cursor_pos(&cursor).ok()?.current.pos;
            let here = text.get_cursor(pos, Side::Middle).and_then(|c| c.id) == Some(*id);
            here.then_some((pos, *id))
        })
        .collect();
    at.sort_unstable();
    let Ok(diff) = doc.diff(then, target) else {
        return Vec::new();
    };
    let Some(deltas) = diff.iter().find_map(|(c, d)| match d {
        loro::event::Diff::Text(t) if c == body => Some(t),
        _ => None,
    }) else {
        return Vec::new();
    };
    let inserts = |i: usize| matches!(deltas.get(i), Some(TextDelta::Insert { .. }));
    let mut out = Vec::new();
    let (mut old_pos, mut new_pos, mut next) = (0, 0, 0);
    for (i, delta) in deltas.iter().enumerate() {
        match delta {
            TextDelta::Retain { retain, .. } => {
                old_pos += retain;
                new_pos += retain;
            }
            TextDelta::Insert { insert, .. } => new_pos += insert.chars().count(),
            TextDelta::Delete { delete } => {
                let end = old_pos + delete;
                // Text written right where these were deleted: which side
                // of it they stood on is the note's own order to say.
                let certain = !(i > 0 && inserts(i - 1)) && !inserts(i + 1);
                while next < at.len() && at[next].0 < end {
                    if at[next].0 >= old_pos && certain {
                        out.push((at[next].1, new_pos));
                    }
                    next += 1;
                }
                old_pos = end;
            }
        }
        // Characters passed over by a retain were not deleted after all.
        while next < at.len() && at[next].0 < old_pos {
            next += 1;
        }
    }
    out
}

/// The most a note's update may hold here to go to the sync server as
/// one: [`qn_sync_proto::MAX_UPDATE`] less a mebibyte for the signature,
/// the seal and the padding around it.
pub const ONE_UPDATE: usize = qn_sync_proto::MAX_UPDATE - 1024 * 1024;

/// Wraps a Loro error as [`CoreError::Crdt`].
pub(crate) fn crdt(e: impl std::fmt::Display) -> CoreError {
    CoreError::Crdt(e.to_string())
}

/// The same changes as each of `updates`, read again from `clean`: a
/// document that holds every one of them, maybe with what they carried
/// forgotten (a scrubbed history). Kept as written, an update would hold
/// under the same ids what the clean snapshot forgot.
pub(crate) fn same_changes(clean: &LoroDoc, updates: &[Vec<u8>]) -> Result<Vec<Vec<u8>>> {
    updates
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
                .export(ExportMode::updates_in_range(spans))
                .map_err(crdt)
        })
        .collect()
}

/// The ids of the characters text container `id` shows now: one per
/// character, read from a stable position at each index (in this build
/// an index counts Unicode scalars, as the history's inserts do).
pub(crate) fn shown_chars(doc: &LoroDoc, id: &ContainerID) -> HashSet<ID> {
    let text = doc.get_text(id.clone());
    if text.is_deleted() {
        return HashSet::new();
    }
    (0..text.len_unicode())
        .filter_map(|i| text.get_cursor(i, Side::Middle).and_then(|c| c.id))
        .collect()
}

/// What a note shows, root by root, leaving out the roots that show
/// nothing: reading a root container (the element map of a note that
/// never had elements, when its comments are read) makes it show, empty,
/// though no change holds it, so a copy rebuilt from the changes lacks it.
fn shown_content(doc: &LoroDoc) -> Vec<(String, LoroValue)> {
    let LoroValue::Map(roots) = doc.get_deep_value() else {
        return Vec::new();
    };
    let mut out: Vec<(String, LoroValue)> = roots
        .iter()
        .filter(|(_, v)| match v {
            LoroValue::Map(m) => !m.is_empty(),
            LoroValue::List(l) => !l.is_empty(),
            LoroValue::String(t) => !t.is_empty(),
            _ => true,
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// One entry of a note's element map in an open form: the JSON it holds,
/// when it holds JSON text (as every element does), else the value itself.
fn element_json(value: &LoroValue) -> serde_json::Value {
    match value {
        LoroValue::String(s) => {
            serde_json::from_str(s).unwrap_or_else(|_| serde_json::Value::from(s.to_string()))
        }
        other => loro_json(other),
    }
}

/// A CRDT value as JSON: maps with their keys in order, bytes as base64, a
/// number that JSON cannot hold (not finite) as null.
fn loro_json(value: &LoroValue) -> serde_json::Value {
    use base64::Engine as _;
    match value {
        LoroValue::Null | LoroValue::Container(_) => serde_json::Value::Null,
        LoroValue::Bool(b) => (*b).into(),
        LoroValue::Double(d) => {
            serde_json::Number::from_f64(*d).map_or(serde_json::Value::Null, Into::into)
        }
        LoroValue::I64(i) => (*i).into(),
        LoroValue::String(s) => s.to_string().into(),
        LoroValue::Binary(b) => {
            let bytes: &[u8] = b;
            base64::engine::general_purpose::STANDARD
                .encode(bytes)
                .into()
        }
        LoroValue::List(l) => l.iter().map(loro_json).collect::<Vec<_>>().into(),
        LoroValue::Map(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            keys.into_iter()
                .map(|k| (k.clone(), loro_json(&m[k])))
                .collect::<serde_json::Map<_, _>>()
                .into()
        }
    }
}

/// Whether `id` is the root map `elements` (a canvas's elements, a text
/// note's comments).
pub(crate) fn is_elements(id: &ContainerID) -> bool {
    matches!(id, ContainerID::Root { name, .. } if name.as_str() == "elements")
}

/// The entries of `doc`'s `elements` map whose key `keep` accepts, as
/// `(key, JSON)` sorted by key (see [`NoteDoc::canvas_elements_where`]).
pub(crate) fn elements_where(doc: &LoroDoc, keep: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    let mut out = Vec::new();
    doc.get_map("elements").for_each(|k, v| {
        if let (true, ValueOrContainer::Value(LoroValue::String(s))) = (keep(k), v) {
            out.push((k.to_owned(), s.to_string()));
        }
    });
    out.sort();
    out
}

/// `shown` ([`shown_content`]) with the `elements` keys in `hidden` left
/// out: what a scrub that forgets them must still match.
fn without(
    mut shown: Vec<(String, LoroValue)>,
    hidden: &HashSet<String>,
) -> Vec<(String, LoroValue)> {
    if hidden.is_empty() {
        return shown;
    }
    for (root, value) in shown.iter_mut() {
        if let (true, LoroValue::Map(map)) = (root == "elements", &*value) {
            let kept: HashMap<String, LoroValue> = map
                .iter()
                .filter(|(k, _)| !hidden.contains(k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            *value = LoroValue::Map(kept.into());
        }
    }
    shown
}

/// What stands in the history for a character the note no longer shows:
/// one as long in UTF-16 as the one it replaces (and one scalar, as all
/// are), so offsets into an older version (see [`NoteDoc::apply_edits_at`])
/// still fall where they fell.
fn blank(c: char) -> char {
    if c.len_utf16() == 1 {
        '\u{FFFD}'
    } else {
        '\u{10FFFD}'
    }
}

/// Whether `c` is the blank a scrub put in place of `original` (see
/// [`blank`]).
pub(crate) fn is_blank(c: char, original: char) -> bool {
    c != original && c == blank(original)
}

/// Character offset `at` of `text` as a UTF-16 offset (the editor's).
fn unicode_to_utf16(text: &LoroText, at: usize) -> Option<usize> {
    text.convert_pos(
        at,
        loro::cursor::PosType::Unicode,
        loro::cursor::PosType::Utf16,
    )
}

/// UTF-16 offset `at` of `text` (the editor's) as a character offset;
/// `None` when it falls between the two halves of one character, which
/// the conversion would otherwise round silently.
fn utf16_to_unicode(text: &LoroText, at: usize) -> Option<usize> {
    let unicode = text.convert_pos(
        at,
        loro::cursor::PosType::Utf16,
        loro::cursor::PosType::Unicode,
    )?;
    (unicode_to_utf16(text, unicode)? == at).then_some(unicode)
}

/// The version a [`NoteDoc::version_token`] names.
fn decode_frontiers(token: &str) -> Result<Frontiers> {
    URL_SAFE_NO_PAD
        .decode(token)
        .ok()
        .and_then(|b| Frontiers::decode(&b).ok())
        .ok_or_else(|| CoreError::Invalid("unknown note version".into()))
}

/// A stretch of a note's text held by its first and last characters'
/// ids, not by offsets (see [`NoteDoc::anchor`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub first: ID,
    pub last: ID,
}

impl Anchor {
    /// The anchor as stored: `peer.counter-peer.counter`.
    pub fn encode(&self) -> String {
        let one = |id: &ID| format!("{}.{}", id.peer, id.counter);
        format!("{}-{}", one(&self.first), one(&self.last))
    }

    /// An anchor read back from [`Anchor::encode`]; `None` for anything
    /// else (a damaged or forged value), never a panic.
    pub fn decode(s: &str) -> Option<Self> {
        let one = |part: &str| {
            let (peer, counter) = part.split_once('.')?;
            let counter: i32 = counter.parse().ok().filter(|c| *c >= 0)?;
            Some(ID::new(peer.parse().ok()?, counter))
        };
        let (first, last) = s.split_once('-')?;
        Some(Self {
            first: one(first)?,
            last: one(last)?,
        })
    }
}

/// Where an [`Anchor`] falls in the text now, in UTF-16 offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchored {
    pub from: usize,
    pub to: usize,
    /// Every character of the stretch was deleted: `from == to` marks
    /// where it stood.
    pub gone: bool,
}

/// Where an [`Anchor`] falls in the text at a given version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placing {
    /// Its words, or the place where they stood.
    At(Anchored),
    /// Its words were written after that version (on another device, and
    /// the editor has not shown them yet).
    Later,
    /// The note cannot tell (its history forgotten, or a forged anchor).
    Unknown,
}

/// `s` with every line break as `\n`: `\r\n` and a lone `\r` both become
/// `\n`. The body never holds a `\r`, because the editor (CodeMirror)
/// shows `\r\n` as one character: offsets it sends, for edits and for
/// comments, would land one place further per such break than the body
/// counts. Analogy: a ruler and the page must agree on what one step is.
pub(crate) fn plain_breaks(s: &str) -> std::borrow::Cow<'_, str> {
    if s.contains('\r') {
        std::borrow::Cow::Owned(s.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        std::borrow::Cow::Borrowed(s)
    }
}

/// Applies sequential editor edits to a text container, checking bounds;
/// inserted text keeps only `\n` breaks ([`plain_breaks`]).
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
            text.insert_utf16(e.from, &plain_breaks(&e.insert))
                .map_err(crdt)?;
        }
    }
    Ok(())
}

impl NoteDoc {
    /// An empty note document whose edits carry this device's peer id.
    pub fn new(peer: u64) -> Result<Self> {
        let doc = LoroDoc::new();
        doc.set_peer_id(peer).map_err(crdt)?;
        Ok(Self {
            doc,
            stand_ins: Mutex::default(),
            seen_live: Mutex::default(),
            looked_back: Default::default(),
            history_passes: Default::default(),
        })
    }

    /// Rebuilds a note from its snapshot (if any) and the updates after it.
    pub fn load(peer: u64, snapshot: Option<&[u8]>, updates: &[Vec<u8>]) -> Result<Self> {
        let me = Self::new(peer)?;
        if let Some(s) = snapshot {
            me.doc.import(s).map_err(crdt)?;
        }
        if !updates.is_empty() {
            match me.doc.import_batch(updates) {
                Ok(_) => {}
                // A change stored as it came, holding what the history here
                // forgot (or the other way round): merged one by one, each
                // as `import` would (see `crate::scrub_merge`).
                Err(loro::LoroError::UsedOpID { .. }) => {
                    for u in updates {
                        me.import(u)?;
                    }
                }
                Err(e) => return Err(crdt(e)),
            }
        }
        Ok(me)
    }

    /// The note's text as it stands.
    pub fn text(&self) -> String {
        self.doc.get_text("body").to_string()
    }

    /// Everything the note holds, in an open form (phase 20, deliverable
    /// 8d): its text as `text`, each entry of its element map under
    /// `elements` (an entry kept as JSON text is given as that JSON), and
    /// any other root under its own name. Bytes go as base64.
    pub fn portable(&self) -> serde_json::Value {
        let mut out = serde_json::Map::new();
        out.insert("text".into(), self.text().into());
        if let LoroValue::Map(roots) = self.doc.get_deep_value() {
            let mut names: Vec<&String> = roots.keys().collect();
            names.sort();
            for name in names {
                let value = &roots[name];
                match (name.as_str(), value) {
                    ("body", _) => {}
                    ("elements", LoroValue::Map(m)) => {
                        let mut keys: Vec<&String> = m.keys().collect();
                        keys.sort();
                        let elements = keys
                            .into_iter()
                            .map(|k| (k.clone(), element_json(&m[k])))
                            .collect::<serde_json::Map<_, _>>();
                        out.insert("elements".into(), elements.into());
                    }
                    _ => {
                        out.insert(name.clone(), loro_json(value));
                    }
                }
            }
        }
        out.into()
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
        let frontiers = decode_frontiers(base)?;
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
    /// Line breaks are stored as `\n` ([`plain_breaks`]).
    pub fn set_text(&self, new_text: &str) -> Result<Option<Vec<u8>>> {
        let before = self.version();
        self.doc
            .get_text("body")
            .update(&plain_breaks(new_text), UpdateOptions::default())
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
                .update(&plain_breaks(text), UpdateOptions::default())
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
        self.put_elements(puts, removes)?;
        self.finish(&before)
    }

    /// Writes `puts` into the element map and takes `removes` out, without
    /// committing: the caller makes it one change with anything else.
    fn put_elements(&self, puts: &[(String, String)], removes: &[String]) -> Result<()> {
        let map = self.doc.get_map("elements");
        for (id, json) in puts {
            map.insert(id, json.as_str()).map_err(crdt)?;
        }
        for id in removes {
            map.delete(id).map_err(crdt)?;
        }
        Ok(())
    }

    /// Canvas elements as `(id, json)`, sorted by id for stable output.
    pub fn canvas_elements(&self) -> Vec<(String, String)> {
        self.canvas_elements_where(|_| true)
    }

    /// The elements whose id `keep` accepts, sorted by id: the others'
    /// JSON is never copied (a manuscript's versions, megabytes each).
    pub fn canvas_elements_where(&self, keep: impl Fn(&str) -> bool) -> Vec<(String, String)> {
        elements_where(&self.doc, keep)
    }

    /// Element `id`'s JSON, when the map holds it.
    pub fn canvas_element(&self, id: &str) -> Option<String> {
        match self.doc.get_map("elements").get(id) {
            Some(ValueOrContainer::Value(LoroValue::String(s))) => Some(s.to_string()),
            _ => None,
        }
    }

    /// The places of the first and the last character of the stretch
    /// `from..to` (UTF-16 offsets into the text at version `base`, a
    /// [`version_token`](Self::version_token)) as stable anchors, with the
    /// stretch's text. An anchor names a character, not an offset, so it
    /// stays on the same words while text is written before them, on this
    /// device or another (see [`NoteDoc::anchored_at`]). Refuses an empty or
    /// out-of-bounds stretch, or a version this note does not know.
    ///
    /// Analogy: a sticky flag pressed onto two letters of the page, not a
    /// note saying "line 12": whatever is added above, the flags stay on
    /// the same letters.
    pub fn anchor(&self, base: &str, from: usize, to: usize) -> Result<(Anchor, String)> {
        let mut one = self.anchors(base, &[(from, to, None)])?;
        Ok(one.remove(0))
    }

    /// [`anchor`](Self::anchor) for several stretches at once, read in the
    /// same text: the note is forked at `base` once for all of them.
    ///
    /// Each stretch may come with the words the editor showed there.
    /// Refuses a stretch of an older version holding words the note has
    /// forgotten since ("Forget earlier versions" leaves a blank in their
    /// place, see [`blank`]): the blank would be kept as the words. A
    /// deleted character that reads as a blank is taken for one, unless
    /// the editor showed that same character there: a real U+FFFD deleted
    /// since, not a forgotten word.
    pub fn anchors(
        &self,
        base: &str,
        stretches: &[(usize, usize, Option<&str>)],
    ) -> Result<Vec<(Anchor, String)>> {
        let fork = self.fork_unless_current(base)?;
        let text = fork.as_ref().unwrap_or(&self.doc).get_text("body");
        let len = text.len_utf16();
        let id_at = |at: usize| {
            text.get_cursor(at, Side::Middle)
                .and_then(|c| c.id)
                .ok_or_else(|| CoreError::Invalid("no character to anchor to".into()))
        };
        // The characters the note shows now, read only when a stretch of an
        // older version holds what may be a blank.
        let mut shown: Option<HashSet<ID>> = None;
        stretches
            .iter()
            .map(|&(from, to, seen)| {
                if from >= to || to > len {
                    return Err(CoreError::Invalid(format!(
                        "stretch {from}..{to} outside text of length {len}"
                    )));
                }
                let unicode = |at: usize| {
                    utf16_to_unicode(&text, at).ok_or_else(|| {
                        CoreError::Invalid(format!("offset {at} splits a character"))
                    })
                };
                let (start, end) = (unicode(from)?, unicode(to)?);
                let anchor = Anchor {
                    first: id_at(start)?,
                    last: id_at(end - 1)?,
                };
                let quote = text.slice(start, end).map_err(crdt)?;
                // A deleted character of an older version that still reads
                // as itself was not forgotten; a blank there may stand for
                // one that was (the note's own text never holds a blank of
                // a scrub: only deleted characters are blanked), unless the
                // editor showed that very character there.
                if fork.is_some() {
                    let seen: Option<Vec<char>> = seen
                        .map(|s| s.chars().collect())
                        .filter(|s: &Vec<char>| s.len() == quote.chars().count());
                    for (i, c) in quote.chars().enumerate() {
                        let shown_so = seen.as_ref().is_some_and(|s| s[i] == c);
                        if c != blank(c) || shown_so {
                            continue;
                        }
                        let now = shown.get_or_insert_with(|| shown_chars(&self.doc, &text.id()));
                        if !now.contains(&id_at(start + i)?) {
                            return Err(CoreError::Invalid(
                                "those words were forgotten since; read the note again".into(),
                            ));
                        }
                    }
                }
                Ok((anchor, quote))
            })
            .collect()
    }

    /// Whether `base` is the version the note is at now (so nothing,
    /// from this device or another, was written since). Refuses a token
    /// that is not a version.
    pub fn is_current(&self, base: &str) -> Result<bool> {
        Ok(decode_frontiers(base)? == self.doc.oplog_frontiers())
    }

    /// The note as it was at version `base` when that is not the version
    /// it is at now (`None`: use the note itself). Refuses a version this
    /// note does not know.
    fn fork_unless_current(&self, base: &str) -> Result<Option<LoroDoc>> {
        if self.is_current(base)? {
            return Ok(None);
        }
        self.doc
            .fork_at(&decode_frontiers(base)?)
            .map(Some)
            .map_err(crdt)
    }

    /// How many deleted characters [`NoteDoc::anchored_at`] has looked up
    /// in the note's past so far: a second reading that finds them all
    /// held by stand-ins adds none.
    #[cfg(test)]
    pub(crate) fn looked_back(&self) -> usize {
        self.looked_back.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// How many passes over the note's history readings have made so far
    /// (see the field of the same name).
    #[cfg(test)]
    pub(crate) fn history_passes(&self) -> usize {
        self.history_passes
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Where each of `anchors` falls in the text as it was at version
    /// `base` (the one the editor shows), as UTF-16 offsets: from its first
    /// character to just after its last. When those characters were
    /// deleted the stretch shrinks to what is left of it, or to the empty
    /// place where it stood ([`Anchored::gone`]). An anchor on characters
    /// written after `base` is [`Placing::Later`]; one the note cannot
    /// place (its history forgotten, or a forged anchor) is
    /// [`Placing::Unknown`]. The text is forked at `base` once for all.
    ///
    /// A deleted character is looked up in the note's past the first
    /// time only: a live character is then kept standing in for it
    /// ([`StandIn`]), so reading a note with many deleted stretches again,
    /// after each keystroke, costs no more than reading its live ones.
    pub fn anchored_at(&self, base: &str, anchors: &[Anchor]) -> Result<Vec<Placing>> {
        let fork = self.fork_unless_current(base)?;
        let doc = fork.as_ref().unwrap_or(&self.doc);
        let known = doc.oplog_vv();
        let everything = self.doc.oplog_vv();
        let text = doc.get_text("body");
        let body = text.id();
        let mut stand_ins = self
            .stand_ins
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Many characters this note has not placed yet (its first reading,
        // or many words deleted at once): the deleted ones among them are
        // looked up in the past together, once, rather than one by one.
        let past = {
            let mut seen_live = self
                .seen_live
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut unknown: Vec<ID> = anchors
                .iter()
                .flat_map(|a| [a.first, a.last])
                .filter(|id| {
                    known.includes_id(*id)
                        && !seen_live.contains(id)
                        && !stand_ins
                            .get(id)
                            .is_some_and(|s| known.includes_vv(&s.since))
                })
                .collect();
            unknown.sort();
            unknown.dedup();
            if unknown.len() < SHARED_PAST_MIN {
                HashMap::new()
            } else {
                let shown = shown_chars(doc, &body);
                if seen_live.len() >= MAX_STAND_INS {
                    seen_live.clear();
                }
                let (live, gone): (Vec<ID>, Vec<ID>) =
                    unknown.into_iter().partition(|id| shown.contains(id));
                seen_live.extend(live);
                let (places, passes) = past_places(doc, &body, &gone);
                self.history_passes
                    .fetch_add(passes, std::sync::atomic::Ordering::Relaxed);
                places
            }
        };
        // Where a character stands at `base` (or where it stood, when it
        // was deleted: Loro looks that up in the note's past, slowly).
        let pos_of = |id: ID| {
            if let Some(&pos) = past.get(&id) {
                return Some(pos);
            }
            let cursor = loro::cursor::Cursor::new(Some(id), body.clone(), Side::Middle, 0);
            let pos = doc.get_cursor_pos(&cursor).ok()?.current.pos;
            // Not standing there: Loro went through the history for it.
            if text.get_cursor(pos, Side::Middle).and_then(|c| c.id) != Some(id) {
                self.history_passes
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            Some(pos)
        };
        let id_at = |pos: usize| text.get_cursor(pos, Side::Middle).and_then(|c| c.id);
        // The stand-in for a character deleted at `base` that stood at `pos`.
        let stand_in = |pos: usize| {
            let (id, after) = match id_at(pos) {
                Some(id) => (id, false),
                None => (id_at(pos.checked_sub(1)?)?, true),
            };
            Some(StandIn {
                id,
                after,
                since: known.clone(),
            })
        };
        // Where a character stands at `base`, and whether it is still there.
        let mut place = |id: ID| -> Option<(usize, bool)> {
            let known_gone = stand_ins
                .get(&id)
                .filter(|s| known.includes_vv(&s.since))
                .cloned();
            let (pos, here) = match known_gone {
                Some(s) => {
                    let at = pos_of(s.id)?;
                    // A stand-in deleted since was looked up in the past
                    // itself: the deleted character stood at the same spot.
                    let live = id_at(at) == Some(s.id);
                    if live {
                        return Some((at + usize::from(s.after), false));
                    }
                    (at, false)
                }
                None => {
                    let pos = pos_of(id)?;
                    (pos, id_at(pos) == Some(id))
                }
            };
            if !here {
                self.looked_back
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if stand_ins.len() >= MAX_STAND_INS {
                    stand_ins.clear();
                }
                match stand_in(pos) {
                    Some(s) => stand_ins.insert(id, s),
                    None => stand_ins.remove(&id),
                };
            }
            Some((pos, here))
        };
        let utf16 = |at: usize| unicode_to_utf16(&text, at);
        let mut one = |anchor: &Anchor| -> Option<Anchored> {
            let (start, _) = place(anchor.first)?;
            let (last, here) = place(anchor.last)?;
            // A deleted last character resolves to the one after it: the
            // stretch then ends there; a present one ends just after it.
            let end = (if here { last + 1 } else { last }).max(start);
            Some(Anchored {
                from: utf16(start)?,
                to: utf16(end)?,
                gone: start == end,
            })
        };
        Ok(anchors
            .iter()
            .map(|anchor| {
                let ids = [anchor.first, anchor.last];
                if ids.iter().any(|id| !known.includes_id(*id))
                    && ids.iter().all(|id| everything.includes_id(*id))
                {
                    return Placing::Later;
                }
                one(anchor).map_or(Placing::Unknown, Placing::At)
            })
            .collect())
    }

    /// Replaces the words `anchor` holds now with `insert` and writes the
    /// element-map changes `puts` and `removes`, all as one change: an
    /// accepted suggestion (see `crate::suggestions`). Refused unless the
    /// words are all there and still read `expect`: nobody changed them
    /// since they were suggested on. Element `mark` followed by this
    /// device's peer id records the acceptance: the anchor of the
    /// characters written, or "" when `insert` is empty. Two devices that
    /// accept the same suggestion at once each write their own record, so
    /// the copy of the words written twice can be told apart and taken
    /// back ([`NoteDoc::drop_runs`]).
    ///
    /// Analogy: crossing out the advisor's flagged words and writing the
    /// proposed ones above, in one stroke of the pen, then signing the
    /// margin with the pen's own number.
    pub fn replace_stretch(
        &self,
        anchor: &Anchor,
        expect: &str,
        insert: &str,
        mark: &str,
        (puts, removes): (&[(String, String)], &[String]),
    ) -> Result<Option<Vec<u8>>> {
        let changed = || {
            Err(CoreError::Invalid(
                "suggestions: the words changed since; read the note again".into(),
            ))
        };
        let token = self.version_token();
        let Some(Placing::At(at)) = self.anchored_at(&token, &[*anchor])?.pop() else {
            return changed();
        };
        let text = self.doc.get_text("body");
        let (Some(start), Some(end)) = (
            utf16_to_unicode(&text, at.from),
            utf16_to_unicode(&text, at.to),
        ) else {
            return changed();
        };
        if at.gone || text.slice(start, end).map_err(crdt)? != expect {
            return changed();
        }
        let before = self.version();
        text.delete(start, end - start).map_err(crdt)?;
        let insert = plain_breaks(insert);
        let mut written = String::new();
        if !insert.is_empty() {
            text.insert(start, &insert).map_err(crdt)?;
            let id_at = |at: usize| text.get_cursor(at, Side::Middle).and_then(|c| c.id);
            let last = start + insert.chars().count() - 1;
            if let (Some(first), Some(last)) = (id_at(start), id_at(last)) {
                written = Anchor { first, last }.encode();
            }
        }
        let record = serde_json::Value::String(written).to_string();
        let signed = [(format!("{mark}{}", self.doc.peer_id()), record)];
        self.put_elements(puts, removes)?;
        self.put_elements(&signed, &[])?;
        self.finish(&before)
    }

    /// Deletes, as one change, the characters of each of `runs` still in
    /// the text: each run was written at once by one device (the words of
    /// an acceptance, see [`NoteDoc::replace_stretch`]), so its characters'
    /// ids follow one another, and only those go; anything typed among
    /// them since stays. A run already gone changes nothing, so two
    /// devices that take the same run back at once agree.
    pub fn drop_runs(&self, runs: &[Anchor]) -> Result<Option<Vec<u8>>> {
        let text = self.doc.get_text("body");
        let body = text.id();
        let before = self.version();
        let pos_of = |id: ID| {
            let cursor = loro::cursor::Cursor::new(Some(id), body.clone(), Side::Middle, 0);
            self.doc.get_cursor_pos(&cursor).ok().map(|p| p.current.pos)
        };
        for run in runs {
            let (first, last) = (run.first, run.last);
            if first.peer != last.peer || first.counter > last.counter {
                continue;
            }
            let ours = |id: Option<ID>| {
                id.is_some_and(|id| {
                    id.peer == first.peer && (first.counter..=last.counter).contains(&id.counter)
                })
            };
            let (Some(a), Some(b)) = (pos_of(first), pos_of(last)) else {
                continue;
            };
            // From the end back, so each deletion leaves the places before
            // it where they were.
            for at in (a.min(b)..=a.max(b)).rev() {
                if ours(text.get_cursor(at, Side::Middle).and_then(|c| c.id)) {
                    text.delete(at, 1).map_err(crdt)?;
                }
            }
        }
        self.finish(&before)
    }

    /// Merges an update from elsewhere (another device or a collaborator).
    ///
    /// An update that holds changes this note holds too, scrubbed on one
    /// side and not on the other (a fold of its owner's, everything a
    /// device sent up to a new server), is merged by what it adds only
    /// (see [`crate::scrub_merge`]): that part is returned, to be stored in
    /// place of the update, which would not load with the history here.
    pub fn import(&self, update: &[u8]) -> Result<Option<Vec<u8>>> {
        match self.doc.import(update) {
            Ok(_) => Ok(None),
            Err(loro::LoroError::UsedOpID { .. }) => Ok(Some(
                crate::scrub_merge::import_scrubbed(&self.doc, update)?.missing,
            )),
            Err(e) => Err(crdt(e)),
        }
    }

    /// The whole history as one update (what a fresh server needs).
    pub fn export_all(&self) -> Result<Vec<u8>> {
        self.updates_since(&VersionVector::default())
    }

    /// The whole history as updates of at most `limit` bytes each where it
    /// can be cut that way: one update when it fits (as [`NoteDoc::export_all`]),
    /// else runs of changes in Lamport order, halved until each fits. Such a
    /// run holds every change it depends on or an earlier run does, since a
    /// change always comes after what it builds on: each update merges
    /// as it comes, with nothing left waiting. A single change larger than
    /// `limit` goes alone, as it is.
    ///
    /// > Analogy: a thesis too thick for one envelope goes in several, the
    /// > chapters in order, so whoever opens them one by one never holds a
    /// > page that points to one not yet arrived.
    pub fn export_in_pieces(&self, limit: usize) -> Result<Vec<Vec<u8>>> {
        let all = self.export_all()?;
        if all.len() <= limit {
            return Ok(vec![all]);
        }
        let mut changes = Vec::new();
        for (&peer, &end) in self.version().iter() {
            let mut counter = 0;
            while counter < end {
                let meta = self
                    .doc
                    .get_change(ID::new(peer, counter))
                    .ok_or_else(|| CoreError::Crdt("a change of the note is missing".into()))?;
                // The change holding `counter`, from there to its end: one
                // that began earlier only lends its later ops, whose Lamport
                // times follow its own.
                let to = meta.id.counter + i32::try_from(meta.len).map_err(crdt)?;
                if to <= counter {
                    return Err(CoreError::Crdt("a change of the note is empty".into()));
                }
                let skipped = u32::try_from(counter - meta.id.counter).map_err(crdt)?;
                changes.push((meta.lamport + skipped, peer, counter, to));
                counter = to;
            }
        }
        changes.sort_unstable();
        let mut pieces = Vec::new();
        // Runs still to send, the next one on top: each run that does not
        // fit goes back as its two halves, the first half on top.
        let mut runs = vec![&changes[..]];
        while let Some(run) = runs.pop() {
            let spans: Vec<loro::IdSpan> = run
                .iter()
                .map(|&(_, peer, from, to)| loro::IdSpan::new(peer, from, to))
                .collect();
            let piece = self
                .doc
                .export(ExportMode::updates_in_range(spans))
                .map_err(crdt)?;
            if piece.len() <= limit || run.len() == 1 {
                pieces.push(piece);
            } else {
                let (first, second) = run.split_at(run.len() / 2);
                runs.push(second);
                runs.push(first);
            }
        }
        Ok(pieces)
    }

    /// The whole document as one snapshot.
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        self.doc.export(ExportMode::Snapshot).map_err(crdt)
    }

    /// Everything the other side lacks, given its version.
    pub fn updates_since(&self, vv: &VersionVector) -> Result<Vec<u8>> {
        self.doc.export(ExportMode::updates(vv)).map_err(crdt)
    }

    /// The history with what the note no longer shows forgotten, as a
    /// snapshot, and `unsent` (our updates the server does not have yet)
    /// written again from it. Every change keeps its id, place and length,
    /// so the result merges with any copy of the note as the full history
    /// would; only the content goes: each character inserted and later
    /// deleted becomes a placeholder, and each element value no longer
    /// shown becomes null. Fails, handing on nothing, if the clean history
    /// would show anything else or lack a change.
    pub fn scrubbed(&self, unsent: &[Vec<u8>]) -> Result<(Vec<u8>, Vec<Vec<u8>>)> {
        self.scrubbed_hiding(unsent, &HashSet::new())
    }

    /// [`NoteDoc::scrubbed`], with the values of the `elements` keys in
    /// `hidden` forgotten too though the map still holds them: entries the
    /// note never shows and this copy may not remove (a note we may only
    /// read; see `Workspace::comment_orphan_keys`). This copy then reads
    /// them as empty, which shows nothing new, so the clean history must
    /// match the note everywhere else.
    pub fn scrubbed_hiding(
        &self,
        unsent: &[Vec<u8>],
        hidden: &HashSet<String>,
    ) -> Result<(Vec<u8>, Vec<Vec<u8>>)> {
        let clean = self.scrubbed_doc(hidden)?;
        let snapshot = clean.export(ExportMode::Snapshot).map_err(crdt)?;
        Ok((snapshot, same_changes(&clean, unsent)?))
    }

    /// [`NoteDoc::scrubbed_hiding`]'s clean history, as a document of its own.
    fn scrubbed_doc(&self, hidden: &HashSet<String>) -> Result<LoroDoc> {
        use loro::json::{JsonOp, JsonOpContent, MapOp, TextOp};
        // Without peer compression every change names its peer, so a
        // character's id is the change's peer and the op's counter plus
        // its place in the insert.
        let mut json = self
            .doc
            .export_json_updates_without_peer_compression(
                &VersionVector::default(),
                &self.version(),
            )
            .map_err(crdt)?;
        let mut shown: HashMap<ContainerID, HashSet<ID>> = HashMap::new();
        for change in json.changes.iter_mut() {
            let peer = change.id.peer;
            for JsonOp {
                content,
                container,
                counter,
            } in change.ops.iter_mut()
            {
                match content {
                    JsonOpContent::Text(TextOp::Insert { text, .. }) => {
                        let ids = shown
                            .entry(container.clone())
                            .or_insert_with(|| shown_chars(&self.doc, container));
                        *text = text
                            .chars()
                            .zip(*counter..)
                            .map(|(c, n)| {
                                if ids.contains(&ID::new(peer, n)) {
                                    c
                                } else {
                                    blank(c)
                                }
                            })
                            .collect();
                    }
                    // An element no longer shown (removed, or written over):
                    // its value goes. Containers and nulls carry nothing.
                    JsonOpContent::Map(MapOp::Insert { key, value })
                        if container.is_root()
                            && !matches!(value, LoroValue::Null | LoroValue::Container(_)) =>
                    {
                        let map = self.doc.get_map(container.clone());
                        // A root map is never deleted.
                        let still =
                            matches!(map.get(key), Some(ValueOrContainer::Value(v)) if v == *value);
                        if !still || (is_elements(container) && hidden.contains(key.as_str())) {
                            *value = LoroValue::Null;
                        }
                    }
                    _ => {}
                }
            }
        }
        let clean = LoroDoc::new();
        clean.import_json_updates(json).map_err(crdt)?;
        // Never hand on a note that shows anything else, or lacks a change.
        let shown = |d: &LoroDoc| without(shown_content(d), hidden);
        if clean.oplog_vv() != self.version() || shown(&clean) != shown(&self.doc) {
            return Err(CoreError::Crdt(
                "the scrubbed note does not match the note".into(),
            ));
        }
        Ok(clean)
    }

    /// Every content the history holds, in every version, as JSON text:
    /// what someone holding the note's key could read from it.
    #[cfg(test)]
    pub(crate) fn history_json(&self) -> String {
        let json = self
            .doc
            .export_json_updates_without_peer_compression(
                &VersionVector::default(),
                &self.version(),
            )
            .unwrap();
        serde_json::to_string(&json).unwrap()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Two devices that wrote in turns, each building on the other's last
    /// change: a history of many changes from both peers.
    fn written_in_turns(turns: usize) -> NoteDoc {
        let (a, b) = (NoteDoc::new(1).unwrap(), NoteDoc::new(2).unwrap());
        for i in 0..turns {
            let mine = a
                .canvas_put(&format!("a{i}"), &"x".repeat(200))
                .unwrap()
                .unwrap();
            b.import(&mine).unwrap();
            let theirs = b
                .canvas_put(&format!("b{i}"), &"y".repeat(200))
                .unwrap()
                .unwrap();
            a.import(&theirs).unwrap();
        }
        a
    }

    /// Characters deleted on two devices, in edits made apart and merged:
    /// those found together in the past land just where Loro, looking up
    /// each alone, puts them.
    #[test]
    fn deleted_characters_found_together_land_where_loro_puts_them() {
        for seed in [5u64, 11, 23, 42, 77, 101, 313, 999] {
            found_together_as_loro_finds_them(seed);
        }
    }

    /// [`deleted_characters_found_together_land_where_loro_puts_them`]
    /// for one run of edits, drawn from `seed`.
    fn found_together_as_loro_finds_them(mut seed: u64) {
        let (a, b) = (NoteDoc::new(1).unwrap(), NoteDoc::new(2).unwrap());
        let words: Vec<String> = (0..60).map(|i| format!("w{i:02}")).collect();
        b.import(&a.set_text(&words.join(" ")).unwrap().unwrap())
            .unwrap();
        let body = a.doc.get_text("body").id();
        let first = shown_chars(&a.doc, &body);
        let mut rand = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        for round in 0..40 {
            let doc = if round % 3 == 0 { &b } else { &a };
            let len = doc.doc.get_text("body").len_utf16();
            let from = rand(len);
            let to = (from + 1 + rand(6)).min(len);
            // Plain deletions, and now and then text typed in their place.
            let insert = if rand(4) == 0 {
                "novo".to_owned()
            } else {
                String::new()
            };
            doc.apply_edits(&[TextEdit { from, to, insert }]).unwrap();
            if round % 5 == 4 {
                b.import(&a.export_all().unwrap()).unwrap();
                a.import(&b.export_all().unwrap()).unwrap();
            }
        }
        a.import(&b.export_all().unwrap()).unwrap();
        let now = shown_chars(&a.doc, &body);
        let gone: Vec<ID> = first
            .iter()
            .filter(|id| !now.contains(id))
            .copied()
            .collect();
        let (found, passes) = past_places(&a.doc, &body, &gone);
        // One look at the past and a pass per version opened, not per char.
        assert!(passes * 10 < gone.len().max(10), "{passes} passes");
        // Most are found together; those with text typed where they were
        // deleted are left to Loro.
        assert!(
            found.len() * 3 > gone.len(),
            "{} of {}",
            found.len(),
            gone.len()
        );
        for (id, pos) in found {
            let cursor = loro::cursor::Cursor::new(Some(id), body.clone(), Side::Middle, 0);
            assert_eq!(
                pos,
                a.doc.get_cursor_pos(&cursor).unwrap().current.pos,
                "{id:?}"
            );
        }
    }

    /// A history larger than one update goes in several, each within the
    /// limit, and merged one by one in order they leave nothing waiting
    /// and rebuild the same note.
    #[test]
    fn a_history_too_large_for_one_update_goes_in_pieces_that_merge_in_order() {
        let a = written_in_turns(40);
        let limit = 2_000;
        assert!(a.export_all().unwrap().len() > limit);
        let pieces = a.export_in_pieces(limit).unwrap();
        assert!(pieces.len() > 1);
        let fresh = LoroDoc::new();
        for piece in &pieces {
            assert!(piece.len() <= limit, "a piece of {} bytes", piece.len());
            let status = fresh.import(piece).unwrap();
            assert!(status.pending.is_none(), "a piece waited for a later one");
        }
        assert_eq!(fresh.oplog_vv(), a.version());
        assert_eq!(fresh.get_deep_value(), a.doc.get_deep_value());
    }

    /// A history that fits goes as one update, the same as `export_all`.
    #[test]
    fn a_history_that_fits_goes_as_one_update() {
        let a = written_in_turns(3);
        let all = a.export_all().unwrap();
        assert_eq!(a.export_in_pieces(all.len()).unwrap(), vec![all]);
    }

    /// A change larger than the limit cannot be cut: it goes alone, whole.
    #[test]
    fn a_change_larger_than_the_limit_goes_alone() {
        let a = NoteDoc::new(1).unwrap();
        a.canvas_put("big", &"z".repeat(5_000)).unwrap();
        let pieces = a.export_in_pieces(1_000).unwrap();
        assert_eq!(pieces.len(), 1);
        let fresh = LoroDoc::new();
        fresh.import(&pieces[0]).unwrap();
        assert_eq!(fresh.get_deep_value(), a.doc.get_deep_value());
    }

    /// Text typed and deleted leaves the history; what the note shows, the
    /// ids and the old versions' offsets stay.
    #[test]
    fn a_root_only_read_never_stops_the_scrub() {
        // The comments of a note that never had any are read: its element
        // map shows, empty, with no change holding it.
        let d = note("abc DEF");
        d.apply_edits(&[TextEdit {
            from: 3,
            to: 7,
            insert: String::new(),
        }])
        .unwrap();
        assert!(d.canvas_elements_where(|_| true).is_empty());
        let (snapshot, _) = d.scrubbed(&[]).unwrap();
        let clean = NoteDoc::load(2, Some(&snapshot), &[]).unwrap();
        assert_eq!(clean.text(), "abc");
        assert!(!clean.history_json().contains("DEF"));
    }

    #[test]
    fn scrub_forgets_deleted_text_and_keeps_the_rest() {
        let a = NoteDoc::new(1).unwrap();
        a.set_text("bom dia SEGREDO 🦀 fim").unwrap();
        let old = a.version_token();
        a.set_text("bom dia 🦀 fim").unwrap();
        a.canvas_put("x", "{\"v\":\"ELEMENTO-VELHO\"}").unwrap();
        a.canvas_put("x", "{\"v\":\"novo\"}").unwrap();
        a.canvas_put("y", "{\"v\":\"APAGADO\"}").unwrap();
        a.canvas_remove("y").unwrap();
        assert!(a.history_json().contains("SEGREDO"));

        let (snapshot, again) = a.scrubbed(&[]).unwrap();
        assert!(again.is_empty());
        let b = NoteDoc::load(2, Some(&snapshot), &[]).unwrap();
        let h = b.history_json();
        for gone in ["SEGREDO", "ELEMENTO-VELHO", "APAGADO"] {
            assert!(!h.contains(gone), "{gone} is still in the history");
        }
        assert!(h.contains("novo") && h.contains('🦀'));
        assert_eq!(b.text(), a.text());
        assert_eq!(b.canvas_elements(), a.canvas_elements());
        assert_eq!(b.version(), a.version());

        // An edit made on the old version lands where it was meant, on the
        // scrubbed copy as on the full one.
        let edit = [TextEdit {
            from: 0,
            to: 3,
            insert: "Boa".into(),
        }];
        a.apply_edits_at(&old, &edit).unwrap();
        b.apply_edits_at(&old, &edit).unwrap();
        assert_eq!(b.text(), a.text());
        assert_eq!(b.text(), "Boa dia 🦀 fim");
    }

    /// A scrubbed copy and a full one merge as two full ones would, both
    /// ways, with edits made apart.
    #[test]
    fn scrubbed_copy_merges_with_a_full_one() {
        let a = NoteDoc::new(1).unwrap();
        a.set_text("um dois três").unwrap();
        a.set_text("um três").unwrap();
        let (snapshot, _) = a.scrubbed(&[]).unwrap();
        let b = NoteDoc::load(2, Some(&snapshot), &[]).unwrap();
        let from_a = a.set_text("um três quatro").unwrap().unwrap();
        let from_b = b.set_text("zero um três").unwrap().unwrap();
        a.import(&from_b).unwrap();
        b.import(&from_a).unwrap();
        assert_eq!(a.text(), b.text());
        assert_eq!(a.text(), "zero um três quatro");
        // The full copy's history still holds what the scrub forgot, and
        // the scrubbed one gets none of it back from the merge.
        assert!(!b.history_json().contains("dois"));
    }

    /// A fold made from the scrubbed history reaches a copy that kept the
    /// whole of it (a member's): the same changes with other contents,
    /// which Loro alone turns back. Merged by what it adds, and the copy
    /// learns it owes the scrub; forged contents in a change both hold
    /// (a character that is still shown) are turned back.
    #[test]
    fn a_full_copy_takes_a_scrubbed_fold_and_refuses_a_forged_one() {
        let a = NoteDoc::new(1).unwrap();
        a.set_text("Plano").unwrap();
        a.set_text("Plano SEGREDO").unwrap();
        a.set_text("Plano final").unwrap();
        let c = NoteDoc::load(3, Some(&a.snapshot().unwrap()), &[]).unwrap();
        let mine = c.set_text("Plano final da c").unwrap().unwrap();
        a.import(&mine).unwrap();
        let after = a.set_text("Plano final da c e mais").unwrap().unwrap();
        let (snapshot, _) = a.scrubbed(&[]).unwrap();
        let _ = after;

        // The copy as it stood before the fold: what the import returns
        // is replayed on it, so the check shows what that update adds.
        let before = c.snapshot().unwrap();
        let merged = c
            .import(&snapshot)
            .unwrap()
            .expect("merged by what it adds");
        assert_eq!(c.text(), "Plano final da c e mais");
        let again = NoteDoc::load(4, Some(&before), &[]).unwrap();
        assert_eq!(again.text(), "Plano final da c");
        again.import(&merged).unwrap();
        assert_eq!(again.text(), c.text());

        // A "fold" that blanks a character still shown is not a scrub.
        let forged = NoteDoc::load(5, Some(&a.snapshot().unwrap()), &[]).unwrap();
        let json = forged
            .doc
            .export_json_updates_without_peer_compression(
                &VersionVector::default(),
                &forged.version(),
            )
            .unwrap();
        let mut text = serde_json::to_string(&json).unwrap();
        text = text.replacen("Plano", "\u{FFFD}lano", 1);
        let bad = LoroDoc::new();
        bad.import_json_updates(text.as_str()).unwrap();
        let fresh = NoteDoc::load(6, Some(&a.snapshot().unwrap()), &[]).unwrap();
        assert!(
            fresh
                .import(&bad.export(ExportMode::Snapshot).unwrap())
                .is_err()
        );
    }

    /// A copy that got the owner's typing one key at a time (and its
    /// backspaces) holds the same changes grouped otherwise than the
    /// scrubbed history read back in one piece; it still takes the fold.
    #[test]
    fn a_copy_fed_key_by_key_takes_a_scrubbed_fold() {
        let a = NoteDoc::new(1).unwrap();
        let mut sent = Vec::new();
        let mut typed = String::new();
        for ch in "Plano SEGREDO".chars() {
            typed.push(ch);
            sent.extend(a.set_text(&typed).unwrap());
        }
        // Backspaces from the end, then a word typed again.
        while typed.len() > "Plano ".len() {
            typed.pop();
            sent.extend(a.set_text(&typed).unwrap());
        }
        sent.extend(a.set_text("Plano final").unwrap());
        // Then a deletion at the start, forward this time.
        sent.extend(a.set_text("final").unwrap());

        let b = NoteDoc::new(2).unwrap();
        for u in &sent {
            b.import(u).unwrap();
        }
        assert_eq!(b.text(), "final");
        let (snapshot, _) = a.scrubbed(&[]).unwrap();
        // b as it stood before the fold, to replay what the import returns.
        let before = b.snapshot().unwrap();
        let merged = b.import(&snapshot).unwrap().expect("a scrub merged");
        assert_eq!(b.text(), "final");
        // b held every change already: what the import returns loads on
        // the copy as it was and changes nothing it shows.
        let again = NoteDoc::load(3, Some(&before), &[]).unwrap();
        again.import(&merged).unwrap();
        assert_eq!(again.text(), "final");
        assert_eq!(again.version(), b.version());
    }

    /// Our updates not sent yet are written again from the scrubbed
    /// history: they forget the same text and load with the snapshot.
    #[test]
    fn unsent_updates_are_scrubbed_too() {
        let a = NoteDoc::new(1).unwrap();
        a.set_text("fica").unwrap();
        // What the server has, before the two edits not sent yet.
        let base = a.snapshot().unwrap();
        let typed = a.set_text("fica SUMIU").unwrap().unwrap();
        let deleted = a.set_text("fica").unwrap().unwrap();
        let (snapshot, again) = a.scrubbed(&[typed.clone(), deleted]).unwrap();
        assert_eq!(again.len(), 2);
        let b = NoteDoc::load(2, Some(&snapshot), &again).unwrap();
        assert_eq!(b.text(), "fica");
        // The rewritten edits alone carry what they did, on the base: the
        // first types placeholders where the word was, the second deletes
        // them, and the copy ends with every change of `a` and no word.
        let c = NoteDoc::load(3, Some(&base), &[]).unwrap();
        c.import(&again[0]).unwrap();
        assert_eq!(c.text(), format!("fica{}", "\u{FFFD}".repeat(6)));
        c.import(&again[1]).unwrap();
        assert_eq!(c.text(), "fica");
        assert_eq!(c.version(), a.version());
        assert!(!c.history_json().contains("SUMIU"));
        // Small updates are stored as written, so their bytes show what
        // they carry: the update as typed holds the word, the scrubbed
        // ones do not.
        for u in &again {
            assert!(!String::from_utf8_lossy(u).contains("SUMIU"));
        }
        assert!(String::from_utf8_lossy(&typed).contains("SUMIU"));
    }

    /// A note holding `text`, written by peer 1.
    fn note(text: &str) -> NoteDoc {
        let d = NoteDoc::new(1).unwrap();
        d.set_text(text).unwrap();
        d
    }

    /// Where `a` falls in `d`'s text as it is now.
    fn placed(d: &NoteDoc, a: &Anchor) -> Placing {
        d.anchored_at(&d.version_token(), &[*a]).unwrap()[0]
    }

    /// Where `a`'s words stand in `d`'s text now; they must be placed.
    fn here(d: &NoteDoc, a: &Anchor) -> Anchored {
        match placed(d, a) {
            Placing::At(at) => at,
            other => panic!("not placed: {other:?}"),
        }
    }

    #[test]
    fn an_anchor_stays_on_its_words_while_text_moves_around_them() {
        let d = note("O gato dorme no sofá.");
        let (a, quote) = d.anchor(&d.version_token(), 2, 6).unwrap();
        assert_eq!(quote, "gato");
        // Text written before and inside the stretch, on another device.
        let other = NoteDoc::load(2, Some(&d.snapshot().unwrap()), &[]).unwrap();
        let up = other
            .apply_edits(&[
                TextEdit {
                    from: 0,
                    to: 0,
                    insert: "Hoje, ".into(),
                },
                TextEdit {
                    from: 9,
                    to: 9,
                    insert: "r".into(),
                },
            ])
            .unwrap()
            .unwrap();
        d.import(&up).unwrap();
        assert_eq!(d.text(), "Hoje, O grato dorme no sofá.");
        let at = here(&d, &a);
        assert_eq!(&d.text()[at.from..at.to], "grato");
        assert!(!at.gone);
        // The anchor survives being stored and read back.
        assert_eq!(Anchor::decode(&a.encode()), Some(a));
    }

    #[test]
    fn an_anchor_made_on_an_older_version_names_the_same_words() {
        let d = note("um dois três");
        let old = d.version_token();
        d.apply_edits(&[TextEdit {
            from: 0,
            to: 0,
            insert: "zero ".into(),
        }])
        .unwrap();
        // The editor still showed the old text when the stretch was picked.
        let (a, quote) = d.anchor(&old, 3, 7).unwrap();
        assert_eq!(quote, "dois");
        let at = here(&d, &a);
        assert_eq!(&d.text()[at.from..at.to], "dois");
    }

    #[test]
    fn deleted_words_leave_what_is_left_or_the_place_they_stood() {
        let d = note("abc DEF ghi");
        let (a, _) = d.anchor(&d.version_token(), 4, 7).unwrap();
        // The last letter goes: the stretch keeps the rest.
        d.apply_edits(&[TextEdit {
            from: 6,
            to: 7,
            insert: String::new(),
        }])
        .unwrap();
        let at = here(&d, &a);
        assert_eq!(&d.text()[at.from..at.to], "DE");
        // All of it goes: an empty stretch where it was.
        d.apply_edits(&[TextEdit {
            from: 4,
            to: 6,
            insert: String::new(),
        }])
        .unwrap();
        let at = here(&d, &a);
        assert!(at.gone);
        assert_eq!((at.from, at.to), (4, 4));
        assert_eq!(d.text(), "abc  ghi");
    }

    #[test]
    fn a_deleted_word_is_looked_up_in_the_past_once_and_stays_right() {
        let d = note("um dois três quatro cinco");
        let v0 = d.version_token();
        let (dois, _) = d.anchor(&v0, 3, 7).unwrap();
        let (cinco, _) = d.anchor(&v0, 20, 25).unwrap();
        let both = [dois, cinco];
        let cut = |from, to| TextEdit {
            from,
            to,
            insert: String::new(),
        };
        // "cinco" goes from the end of the text, then "dois".
        d.apply_edits(&[cut(19, 25), cut(2, 7)]).unwrap();
        assert_eq!(d.text(), "um três quatro");
        // The same history read fresh, with nothing kept from before:
        // what Loro alone says, for each version.
        let fresh = |at: &str| {
            let f = NoteDoc::load(3, None, &[d.export_all().unwrap()]).unwrap();
            f.anchored_at(at, &both).unwrap()
        };
        let agrees = |at: &str| assert_eq!(d.anchored_at(at, &both).unwrap(), fresh(at));
        let gone_at = |from| {
            Placing::At(Anchored {
                from,
                to: from,
                gone: true,
            })
        };
        let now = d.version_token();
        assert_eq!(
            d.anchored_at(&now, &both).unwrap(),
            vec![gone_at(2), gone_at(14)]
        );
        // Each deleted end now has a live character standing in for it.
        assert_eq!(d.stand_ins.lock().unwrap().len(), 4);
        // Text written around them, away from where they stood.
        d.apply_edits(&[
            TextEdit {
                from: 0,
                to: 0,
                insert: "zero ".into(),
            },
            TextEdit {
                from: 12,
                to: 12,
                insert: "+".into(),
            },
        ])
        .unwrap();
        assert_eq!(d.text(), "zero um três+ quatro");
        agrees(&d.version_token());
        assert_eq!(
            d.anchored_at(&d.version_token(), &both).unwrap(),
            vec![gone_at(7), gone_at(20)]
        );
        // The version the words were still there at: no stand-in holds.
        agrees(&v0);
        agrees(&now);
        // The characters standing in are deleted too: the past is read
        // again, once, and new ones stand in.
        d.apply_edits(&[cut(7, 13), cut(13, 14)]).unwrap();
        assert_eq!(d.text(), "zero um quatr");
        agrees(&d.version_token());
        assert_eq!(
            d.anchored_at(&d.version_token(), &both).unwrap(),
            vec![gone_at(7), gone_at(13)]
        );
    }

    #[test]
    fn places_are_given_in_the_text_the_editor_shows() {
        let d = note("um dois três");
        let shown = d.version_token();
        let (dois, _) = d.anchor(&shown, 3, 7).unwrap();
        // Another device writes before the words and adds new words the
        // editor has not shown yet; a comment is pinned to those.
        let other = NoteDoc::load(2, Some(&d.snapshot().unwrap()), &[]).unwrap();
        other
            .apply_edits(&[TextEdit {
                from: 0,
                to: 0,
                insert: "zero ".into(),
            }])
            .unwrap();
        let (zero, _) = other.anchor(&other.version_token(), 0, 4).unwrap();
        d.import(&other.export_all().unwrap()).unwrap();
        // In the editor's text, "dois" is where it was and "zero" is not
        // there yet; in the note's text now, both are.
        let old = d.anchored_at(&shown, &[dois, zero]).unwrap();
        assert_eq!(
            old,
            vec![
                Placing::At(Anchored {
                    from: 3,
                    to: 7,
                    gone: false
                }),
                Placing::Later
            ]
        );
        let now = d.anchored_at(&d.version_token(), &[dois, zero]).unwrap();
        assert_eq!(
            now,
            vec![
                Placing::At(Anchored {
                    from: 8,
                    to: 12,
                    gone: false
                }),
                Placing::At(Anchored {
                    from: 0,
                    to: 4,
                    gone: false
                }),
            ]
        );
        assert!(d.anchored_at("não é versão", &[dois]).is_err());
    }

    #[test]
    fn offsets_count_utf16_like_the_editor() {
        let d = note("😀 olá mundo");
        // The emoji is two UTF-16 units: "olá" starts at 3.
        let (a, quote) = d.anchor(&d.version_token(), 3, 6).unwrap();
        assert_eq!(quote, "olá");
        let at = here(&d, &a);
        assert_eq!((at.from, at.to), (3, 6));
    }

    #[test]
    fn bad_stretches_and_forged_anchors_are_refused_quietly() {
        let d = note("curto");
        let v = d.version_token();
        assert!(d.anchor(&v, 3, 3).is_err());
        assert!(d.anchor(&v, 4, 2).is_err());
        assert!(d.anchor(&v, 0, 6).is_err());
        assert!(d.anchor("não é versão", 0, 1).is_err());
        // An anchor on a character this note never had, or on an element
        // of its map, resolves to nothing; malformed text decodes to none.
        let elsewhere = Anchor {
            first: ID::new(99, 0),
            last: ID::new(99, 3),
        };
        assert_eq!(placed(&d, &elsewhere), Placing::Unknown);
        let map_op = d.canvas_put("x", "1").unwrap();
        assert!(map_op.is_some());
        let v = d.version();
        let peer = 1;
        let counter = v.get(&peer).copied().unwrap_or(1) - 1;
        let on_map = Anchor {
            first: ID::new(peer, counter),
            last: ID::new(peer, counter),
        };
        assert_eq!(placed(&d, &on_map), Placing::Unknown);
        for s in [
            "",
            "1.2",
            "1.2-",
            "a.b-c.d",
            "1.-2-1.2",
            "1.2-3.4-5.6",
            "1.2.3-4.5",
        ] {
            assert_eq!(Anchor::decode(s), None, "{s}");
        }
    }
}
