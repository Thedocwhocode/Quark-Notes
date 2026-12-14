//! Merging a history that holds changes this device holds too, scrubbed on
//! one side and not on the other.
//!
//! A scrub (the manifest's, finding 4, or a note's, deliverable 9) keeps
//! every change's id and forgets only what the document no longer shows: a
//! map value no longer shown reads as null, a deleted character as a
//! blank of the same length. A device that scrubbed and one that did not
//! then hold the same ids with other contents, and Loro turns such an
//! import back, as it would two devices that wrote under one peer id. Here
//! the changes held on both sides are compared first: they may differ
//! only by what one side could have forgotten (never what is shown), else
//! the import is turned back as Loro turned it. Then only the changes this
//! side lacks are merged.

use std::collections::{BTreeMap, HashMap, HashSet};

use loro::json::{JsonChange, JsonOpContent, ListOp, MapOp, MovableListOp, TextOp};
use loro::{ContainerID, ContainerTrait, ID, LoroDoc, LoroValue, VersionVector};

use crate::comments::orphan_reply_keys;
use crate::doc::{crdt, is_blank, is_elements, shown_chars};
use crate::{CoreError, Result};

/// What [`import_scrubbed`] says when the changes held on both sides
/// differ by more than a scrub.
const REFUSED: &str = "an update reuses changes this document holds";

/// Whether `e` is [`import_scrubbed`] turning an update back (see
/// [`REFUSED`]), as opposed to a failure of the store or of Loro.
pub(crate) fn is_refusal(e: &CoreError) -> bool {
    matches!(e, CoreError::Crdt(m) if m == REFUSED)
}

/// A change's id, as `(peer, counter)`.
type OpId = (u64, i32);

/// What [`import_scrubbed`] merged.
pub(crate) struct Merged {
    /// The changes this side lacked, as one update: what was merged, and
    /// what to store in place of the update that came.
    pub missing: Vec<u8>,
    /// The other side forgot something this side still holds: this side
    /// owes the same scrub.
    pub we_hold_more: bool,
}

/// One step of a change (what Loro counts as one counter), in a form
/// that does not depend on how the steps were grouped into operations:
/// two documents holding the same changes may group them differently (a
/// history read back from JSON merges what a device received apart).
#[derive(PartialEq)]
enum Atom {
    /// A character inserted at `pos` in a text.
    Char {
        container: ContainerID,
        pos: u32,
        ch: char,
    },
    /// A value written under `key` in a map.
    Put {
        container: ContainerID,
        key: String,
        value: LoroValue,
    },
    /// Anything else, as the one-step operation it is (in JSON); it
    /// either is the same on both sides or tells two changes apart.
    Other(ContainerID, serde_json::Value),
}

/// One step of a history with the steps it comes right after: its
/// change's dependencies for a change's first step, else the step before
/// it under the same peer. Told this way, it does not depend on how the
/// steps were grouped into changes either (a change cut in two depends,
/// in its second half, on the step before), and two copies that wrote the
/// same step under one peer id after different histories tell apart even
/// when what they wrote is the same: the field they won is not.
#[derive(PartialEq)]
struct Step {
    /// What the step does.
    atom: Atom,
    /// The steps it comes right after, sorted.
    deps: Vec<OpId>,
}

/// How the same step compares on both sides (see [`compare`]).
#[derive(PartialEq)]
enum Scrubbed {
    /// The same step.
    Same,
    /// A value this side holds as null where the other kept it: perhaps
    /// this side scrubbed it.
    Here,
    /// A value the other side holds as null where this side kept it:
    /// perhaps the other side scrubbed it.
    There,
    /// A character this side holds as a blank: perhaps scrubbed here.
    BlankHere,
    /// A character the other side holds as a blank: perhaps scrubbed there.
    BlankThere,
}

/// Whether one step under the same id (`mine`, `theirs`) is the same on
/// both sides, but perhaps for what one side scrubbed and the other kept
/// (a null value, a blank character); `None` when they differ in anything
/// else.
fn compare(mine: &Atom, theirs: &Atom) -> Option<Scrubbed> {
    match (mine, theirs) {
        (
            Atom::Char {
                container: ca,
                pos: pa,
                ch: a,
            },
            Atom::Char {
                container: cb,
                pos: pb,
                ch: b,
            },
        ) if ca == cb && pa == pb => {
            if a == b {
                Some(Scrubbed::Same)
            } else if is_blank(*a, *b) {
                Some(Scrubbed::BlankHere)
            } else if is_blank(*b, *a) {
                Some(Scrubbed::BlankThere)
            } else {
                None
            }
        }
        (
            Atom::Put {
                container: ca,
                key: ka,
                value: va,
            },
            Atom::Put {
                container: cb,
                key: kb,
                value: vb,
            },
        ) if ca == cb && ka == kb => match (va, vb) {
            _ if va == vb => Some(Scrubbed::Same),
            // No scrub writes a null over a container (the manifest's
            // keeps them, the note's leaves them out): such a pair is a
            // forgery, not a scrub. Any other value may have been scrubbed.
            (LoroValue::Null, LoroValue::Container(_))
            | (LoroValue::Container(_), LoroValue::Null) => None,
            (LoroValue::Null, _) => Some(Scrubbed::Here),
            (_, LoroValue::Null) => Some(Scrubbed::There),
            _ => None,
        },
        (Atom::Other(ca, a), Atom::Other(cb, b)) if ca == cb && a == b => Some(Scrubbed::Same),
        _ => None,
    }
}

/// The place and the deleted character's id at step `k` of a deletion
/// `pos`, `len`, `start_id`, as Loro slices one: a backward deletion
/// (backspaces, `len` below zero) counts its places down and its ids from
/// the far end. A one-step deletion has no direction (a lone backspace is
/// written forward), so every step is told as a forward one.
fn deletion_step(pos: i32, len: i32, start_id: ID, k: i32) -> (i32, ID) {
    if len > 0 {
        (pos, ID::new(start_id.peer, start_id.counter + k))
    } else {
        let far = start_id.counter + len.abs() - 1;
        (pos - k, ID::new(start_id.peer, far - k))
    }
}

/// `doc`'s whole history, each change naming its peer (no compression),
/// read once and shared by [`atoms`] and [`winners`].
fn history(doc: &LoroDoc) -> Result<Vec<JsonChange>> {
    Ok(doc
        .export_json_updates_without_peer_compression(&VersionVector::default(), &doc.oplog_vv())
        .map_err(crdt)?
        .changes)
}

/// Every step of `changes` (a [`history`]) within `common`, by id (see
/// [`Atom`]): a step is kept when its counter lies below `common`'s for
/// its peer, wherever its operation was cut.
fn atoms(changes: Vec<JsonChange>, common: &VersionVector) -> BTreeMap<OpId, Step> {
    let mut out = BTreeMap::new();
    atoms_in(changes, &mut out);
    out.retain(|(peer, counter), _| common.get(peer).is_some_and(|end| counter < end));
    out
}

/// Adds every step of `changes` to `out`, by id, with what it comes right
/// after (see [`atoms`] and [`Step`]).
fn atoms_in(changes: Vec<JsonChange>, out: &mut BTreeMap<OpId, Step>) {
    let one = |c: &ContainerID, content: JsonOpContent| {
        Atom::Other(c.clone(), serde_json::to_value(content).unwrap_or_default())
    };
    for change in changes {
        let peer = change.id.peer;
        let start = change.id.counter;
        let mut first: Vec<OpId> = change.deps.iter().map(|d| (d.peer, d.counter)).collect();
        first.sort_unstable();
        let mut steps: Vec<(OpId, Atom)> = Vec::new();
        for op in change.ops {
            let c = op.container;
            let at = |k: usize| (peer, op.counter + k as i32);
            match op.content {
                JsonOpContent::Text(TextOp::Insert { pos, text }) => {
                    for (k, ch) in text.chars().enumerate() {
                        let pos = pos + k as u32;
                        steps.push((
                            at(k),
                            Atom::Char {
                                container: c.clone(),
                                pos,
                                ch,
                            },
                        ));
                    }
                }
                JsonOpContent::Map(MapOp::Insert { key, value }) => {
                    steps.push((
                        at(0),
                        Atom::Put {
                            container: c,
                            key,
                            value,
                        },
                    ));
                }
                JsonOpContent::List(ListOp::Insert { pos, value })
                | JsonOpContent::MovableList(MovableListOp::Insert { pos, value }) => {
                    for (k, v) in value.into_iter().enumerate() {
                        let step = ListOp::Insert {
                            pos: pos + k as u32,
                            value: vec![v],
                        };
                        steps.push((at(k), one(&c, JsonOpContent::List(step))));
                    }
                }
                JsonOpContent::Text(TextOp::Delete { pos, len, start_id })
                | JsonOpContent::List(ListOp::Delete { pos, len, start_id })
                | JsonOpContent::MovableList(MovableListOp::Delete { pos, len, start_id }) => {
                    for k in 0..len.abs() {
                        let (pos, start_id) = deletion_step(pos, len, start_id, k);
                        let step = ListOp::Delete {
                            pos,
                            len: 1,
                            start_id,
                        };
                        steps.push((at(k as usize), one(&c, JsonOpContent::List(step))));
                    }
                }
                // One step each (a mark, a move, a tree change, a removal
                // from a map...): kept whole.
                content => {
                    steps.push((at(0), one(&c, content)));
                }
            }
        }
        for ((peer, counter), atom) in steps {
            let deps = if counter == start {
                first.clone()
            } else {
                vec![(peer, counter - 1)]
            };
            out.insert((peer, counter), Step { atom, deps });
        }
    }
}

/// For each field of each root map in `changes` (a [`history`]), the
/// change that wins it (the one Loro shows: the highest Lamport time, then
/// the highest peer), a removal included.
fn winners(changes: &[JsonChange]) -> HashMap<(ContainerID, String), OpId> {
    let mut best: HashMap<(ContainerID, String), ((u32, u64), OpId)> = HashMap::new();
    for c in changes {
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
    best.into_iter().map(|(k, (_, id))| (k, id)).collect()
}

/// Whether the null under `key` in `container`, written as change `id`
/// in `doc`, may be a scrubbed value: the
/// scrub forgets only what is no longer shown (an entry since removed, or a
/// field since written again), never the value that wins a field. A null
/// that wins its field was written as null, so the other side's value
/// under the same id is another change: two devices under one peer id.
fn may_be_scrubbed(
    doc: &LoroDoc,
    winners: &HashMap<(ContainerID, String), OpId>,
    id: OpId,
    container: &ContainerID,
    key: &str,
) -> bool {
    if !container.is_root() {
        return false;
    }
    doc.get_map(container.clone()).is_deleted()
        || winners.get(&(container.clone(), key.to_owned())) != Some(&id)
}

/// One side of the comparison: its document, the fields each change wins
/// and, filled as needed, the characters each text shows.
struct Side<'a> {
    doc: &'a LoroDoc,
    won: HashMap<(ContainerID, String), OpId>,
    shown: HashMap<ContainerID, HashSet<ID>>,
}

impl Side<'_> {
    /// Whether this side no longer shows the character `id` inserted in
    /// `container`: a blank may stand only for one of those.
    fn hides(&mut self, container: &ContainerID, id: OpId) -> bool {
        let shown = self
            .shown
            .entry(container.clone())
            .or_insert_with(|| shown_chars(self.doc, container));
        !shown.contains(&ID::new(id.0, id.1))
    }
}

/// Merges `update` into `doc`, where a plain import was turned back
/// because `update` holds changes `doc` holds too, with other contents:
/// fine only where one side scrubbed what the other kept, and then only
/// the changes `doc` lacks are merged (see the module's text).
pub(crate) fn import_scrubbed(doc: &LoroDoc, update: &[u8]) -> Result<Merged> {
    let refused = || CoreError::Crdt(REFUSED.into());
    let mut other = LoroDoc::new();
    if other.import(update).map_err(crdt)?.pending.is_some() {
        // An update that builds on changes it does not carry (one
        // delivered again after a scrub here): compared on top of the
        // history it builds on, as held here.
        let meta = LoroDoc::decode_import_blob_meta(update, false).map_err(crdt)?;
        other = doc.fork_at(&meta.start_frontiers).map_err(|_| refused())?;
        if other
            .import(update)
            .map_err(|_| refused())?
            .pending
            .is_some()
        {
            return Err(refused());
        }
    }
    let mine = doc.oplog_vv();
    let theirs = other.oplog_vv();
    let mut common = VersionVector::default();
    for (peer, counter) in mine.iter() {
        if let Some(t) = theirs.get(peer) {
            common.insert(*peer, (*counter).min(*t));
        }
    }
    let (ours, others) = (history(doc)?, history(&other)?);
    let mut here = Side {
        doc,
        won: winners(&ours),
        shown: HashMap::new(),
    };
    let mut there = Side {
        doc: &other,
        won: winners(&others),
        shown: HashMap::new(),
    };
    let (a, b) = (atoms(ours, &common), atoms(others, &common));
    if a.len() != b.len() || !a.keys().eq(b.keys()) {
        return Err(refused());
    }
    let mut we_hold_more = false;
    // The words of replies left by a thread removed elsewhere, which a
    // copy that may only read forgets in its own history although they
    // still win their fields (see `comments::orphan_reply_keys`): never
    // shown on either side, so the null here may stand for them. Read
    // from the other side only when such a null comes up.
    let mut there_orphans: Option<HashSet<String>> = None;
    for ((id, step_a), step_b) in a.iter().zip(b.values()) {
        // The same step after other steps: two copies under one peer id,
        // whatever they wrote (the field each won is not the same).
        if step_a.deps != step_b.deps {
            return Err(refused());
        }
        let (sa, sb) = (&step_a.atom, &step_b.atom);
        let fits = match (compare(sa, sb), sa, sb) {
            (Some(Scrubbed::Same), ..) => true,
            (Some(Scrubbed::Here), Atom::Put { container, key, .. }, _) => {
                may_be_scrubbed(here.doc, &here.won, *id, container, key)
                    || (is_elements(container)
                        && there_orphans
                            .get_or_insert_with(|| orphan_reply_keys(there.doc))
                            .contains(key.as_str()))
            }
            (Some(Scrubbed::There), _, Atom::Put { container, key, .. }) => {
                we_hold_more = true;
                may_be_scrubbed(there.doc, &there.won, *id, container, key)
            }
            (Some(Scrubbed::BlankHere), Atom::Char { container, .. }, _) => {
                here.hides(container, *id)
            }
            (Some(Scrubbed::BlankThere), _, Atom::Char { container, .. }) => {
                we_hold_more = true;
                there.hides(container, *id)
            }
            _ => false,
        };
        if !fits {
            return Err(refused());
        }
    }
    let missing = other
        .export(loro::ExportMode::updates(&mine))
        .map_err(crdt)?;
    doc.import(&missing).map_err(crdt)?;
    Ok(Merged {
        missing,
        we_hold_more,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A history cut in two inside an insertion and inside deletions both
    /// ways, the way Loro cuts operations itself, gives the same steps as
    /// the history in one piece: how changes were grouped never decides.
    #[test]
    fn steps_do_not_depend_on_where_operations_were_cut() {
        let doc = LoroDoc::new();
        doc.set_peer_id(1).unwrap();
        let text = doc.get_text("t");
        text.insert(0, "Plano SEGREDO").unwrap();
        doc.commit();
        let mut early = BTreeMap::new();
        for at in (6..13).rev() {
            text.delete(at, 1).unwrap(); // backspaces: one backward deletion
            doc.commit();
            if at == 12 {
                // What a device that got only the first backspace holds:
                // a lone deletion, written forward.
                early = atoms(history(&doc).unwrap(), &doc.oplog_vv());
            }
        }
        text.insert(6, "final").unwrap();
        text.delete(0, 6).unwrap(); // one forward deletion
        doc.commit();
        let whole = atoms(history(&doc).unwrap(), &doc.oplog_vv());
        assert_eq!(whole.len(), 13 + 7 + 5 + 6);
        assert_eq!(early.len(), 14);
        assert!(early.iter().all(|(id, step)| whole.get(id) == Some(step)));

        for cut in [3, 10, 15, 26] {
            let mid = VersionVector::from_iter([(1, cut)]);
            let mut halves = BTreeMap::new();
            for (from, to) in [
                (VersionVector::default(), mid.clone()),
                (mid, doc.oplog_vv()),
            ] {
                let json = doc
                    .export_json_updates_without_peer_compression(&from, &to)
                    .unwrap();
                atoms_in(json.changes, &mut halves);
            }
            assert!(halves == whole, "a cut at {cut} gave other steps");
        }
    }

    /// A null over a value the map no longer shows (written over since)
    /// is what a scrub writes, but no scrub writes one over a container:
    /// such an update is turned back, while the same null over a plain
    /// value is taken.
    #[test]
    fn a_null_over_a_container_is_not_a_scrub() {
        let doc = LoroDoc::new();
        doc.set_peer_id(1).unwrap();
        let map = doc.get_map("m");
        map.insert_container("k", loro::LoroText::new()).unwrap();
        map.insert("j", "antes").unwrap();
        doc.commit();
        map.insert("k", "depois").unwrap();
        map.insert("j", "depois").unwrap();
        doc.commit();
        let json = doc
            .export_json_updates_without_peer_compression(
                &VersionVector::default(),
                &doc.oplog_vv(),
            )
            .unwrap();
        let text = serde_json::to_string(&json).unwrap();
        let rewrite = |from: &str| {
            let forged = text.replacen(from, "null", 1);
            assert_ne!(forged, text, "the value was in the JSON");
            let other = LoroDoc::new();
            other.import_json_updates(forged.as_str()).unwrap();
            other.export(loro::ExportMode::Snapshot).unwrap()
        };
        let here = |at: &LoroDoc| {
            LoroDoc::from_snapshot(&at.export(loro::ExportMode::Snapshot).unwrap()).unwrap()
        };
        assert!(import_scrubbed(&here(&doc), &rewrite("\"🦜:cid:0@1:Text\"")).is_err());
        assert!(import_scrubbed(&here(&doc), &rewrite("\"antes\"")).is_ok());
    }

    /// Two copies under one peer id write the same value under the same
    /// id, but only one has first taken in another writer's value for the
    /// field: the same steps, after other histories, and the field each
    /// shows differs. Turned back both ways, though nothing written differs.
    #[test]
    fn the_same_step_after_another_history_is_turned_back() {
        let writer = LoroDoc::new();
        writer.set_peer_id(2).unwrap();
        writer.get_map("m").insert("k", "q").unwrap();
        writer.commit();
        let theirs = writer.export(loro::ExportMode::Snapshot).unwrap();

        let saw = LoroDoc::new();
        saw.set_peer_id(1).unwrap();
        saw.import(&theirs).unwrap();
        saw.get_map("m").insert("k", "p").unwrap();
        saw.commit();
        let blind = LoroDoc::new();
        blind.set_peer_id(1).unwrap();
        blind.get_map("m").insert("k", "p").unwrap();
        blind.commit();

        let snapshot = |d: &LoroDoc| d.export(loro::ExportMode::Snapshot).unwrap();
        let (one, two) = (snapshot(&saw), snapshot(&blind));
        assert!(import_scrubbed(&LoroDoc::from_snapshot(&one).unwrap(), &two).is_err());
        assert!(import_scrubbed(&LoroDoc::from_snapshot(&two).unwrap(), &one).is_err());

        // The same steps after the same history still merge.
        let again = LoroDoc::from_snapshot(&one).unwrap();
        assert!(import_scrubbed(&again, &one).is_ok());
    }
}
