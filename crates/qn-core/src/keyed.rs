//! What the notes kept as a keyed element map share: the table
//! ([`crate::table`]) and the mind map ([`crate::mindmap`]) store one value
//! per field in the note's element map, check every change against the note
//! as the earlier changes left it, and save them all at once or not at all.
//!
//! Analogy: two card boxes of the same make. A spreadsheet and a family
//! tree file different cards, but the box, the rule for naming a card and
//! the way cards are slotted in order are the same.

use std::collections::{BTreeMap, HashMap, HashSet};

use qn_planner::rank;
use serde_json::Value;

use qn_store::NoteKind;

use crate::{CoreError, NoteSummary, Result, Workspace};

/// Longest id of an item (a column, a row, a node): lowercase letters and
/// digits only, so an id can never hold the `:` that separates the parts of
/// a key.
pub(crate) const MAX_ID: usize = 24;

/// The most text of one note the search index takes, in bytes: enough for
/// anything read by a person, and a bound for the largest note allowed.
pub(crate) const MAX_INDEX: usize = 512 * 1024;

/// The keys to write (with their JSON) or remove (`None`) in one save; the
/// last change to a key wins.
pub(crate) type Edits = BTreeMap<String, Option<String>>;

/// Edits split into the elements to write and the keys to take out, as
/// the note's element map takes them.
pub(crate) fn split_edits(edits: Edits) -> (Vec<(String, String)>, Vec<String>) {
    let mut puts = Vec::new();
    let mut removes = Vec::new();
    for (key, value) in edits {
        match value {
            Some(json) => puts.push((key, json)),
            None => removes.push(key),
        }
    }
    (puts, removes)
}

/// Refuses elements whose value is not JSON: every reader parses them.
pub(crate) fn check_json(puts: &[(String, String)]) -> Result<()> {
    for (_, json) in puts {
        serde_json::from_str::<Value>(json)?;
    }
    Ok(())
}

/// Whether `id` may name an item.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// Longest id of a note another note points to (a UUID is 36).
const MAX_NOTE_ID: usize = 64;

/// Whether `s` may name a note that another note points to (a matrix row's
/// article, a screening record's article, a manuscript's section): short,
/// and only letters, digits and `-`, as the vault's ids are.
pub(crate) fn valid_note(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_NOTE_ID
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Whether `s` is longer than `max` characters (code points, as a person
/// counts them, not bytes).
pub(crate) fn too_long(s: &str, max: usize) -> bool {
    s.chars().count() > max
}

/// Refuses a name or label of a note of kind `name` (as "dashboard") that
/// is longer than `max` characters or holds a line break or another
/// control character: names and labels show on one line.
pub(crate) fn check_label(name: &str, text: &str, max: usize, what: &str) -> Result<()> {
    if too_long(text, max) {
        return Err(CoreError::Invalid(format!(
            "{name}: {what} longer than {max} characters"
        )));
    }
    if text.chars().any(char::is_control) {
        return Err(CoreError::Invalid(format!(
            "{name}: {what} holds a line break or control character"
        )));
    }
    Ok(())
}

/// A JSON string value, as stored.
pub(crate) fn json_str(s: &str) -> String {
    Value::String(s.to_owned()).to_string()
}

/// Ids in their order: by rank, then by id when two ranks are equal.
pub(crate) fn ordered<'a>(
    items: impl Iterator<Item = (&'a String, &'a String)>,
) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = items.map(|(id, r)| (id.clone(), r.clone())).collect();
    v.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
    v
}

/// New ranks for placing `id` after `after` (first when `None`) in `order`
/// (ids and ranks, `id` already left out or not there yet). Returns the
/// rank keys to write: usually one, or every item's when the gap between
/// the neighbors ran out and the list is spread anew. `None` when `after`
/// is not in `order`.
pub(crate) fn place(
    order: &[(String, String)],
    id: &str,
    after: Option<&str>,
) -> Option<Vec<(String, String)>> {
    let at = match after {
        None => 0,
        Some(a) => order.iter().position(|(o, _)| o == a)? + 1,
    };
    let prev = at.checked_sub(1).map(|i| order[i].1.as_str());
    let next = order.get(at).map(|(_, r)| r.as_str());
    let fresh = rank::between(prev, next);
    if prev != next && rank::has_room(&fresh) {
        return Some(vec![(id.to_owned(), fresh)]);
    }
    let mut ids: Vec<&str> = order.iter().map(|(o, _)| o.as_str()).collect();
    ids.insert(at, id);
    Some(
        ids.into_iter()
            .map(str::to_owned)
            .zip(rank::spread(order.len() + 1))
            .collect(),
    )
}

/// Refuses, for a note of kind `name`, a new item id that is malformed or
/// already used, by a live item (`live`) or a removed one (`gone`): a
/// removed id stays taken, so a late edit from another device cannot bring
/// back a different item under it. Also refuses the item when `count`
/// items of its kind (`what`, as "columns") already reach `max`.
pub(crate) fn check_new_item(
    name: &str,
    id: &str,
    (live, gone): (bool, bool),
    (count, max): (usize, usize),
    what: &str,
) -> Result<()> {
    let refuse = |why: &str| Err(CoreError::Invalid(format!("{name}: {why}")));
    if !valid_id(id) {
        return refuse("malformed id");
    }
    if live || gone {
        return refuse("id already used");
    }
    if count >= max {
        return refuse(&format!("too many {what}"));
    }
    Ok(())
}

/// New ranks, for a note of kind `name`, for moving `id` after `after`
/// (first when `None`) in `order`, which may still hold `id` itself.
/// Refuses an item placed after itself or after an unknown item.
pub(crate) fn reorder(
    name: &str,
    order: Vec<(String, String)>,
    id: &str,
    after: Option<&str>,
) -> Result<Vec<(String, String)>> {
    if after == Some(id) {
        return Err(CoreError::Invalid(format!(
            "{name}: an item cannot follow itself"
        )));
    }
    let rest: Vec<_> = order.into_iter().filter(|(o, _)| o != id).collect();
    place(&rest, id, after).ok_or_else(|| CoreError::Invalid(format!("{name}: unknown place")))
}

/// Removes item `id` (a `what`, as "row") from the `live` items of a note
/// of kind `name` and records it under `prefix` (as "r") in `edits`: its
/// `fields` cleared and a `gone` mark left, the tombstone that keeps its id
/// from coming back. Refuses an item that is not live.
pub(crate) fn remove_item<T>(
    name: &str,
    (live, gone): (&mut HashMap<String, T>, &mut HashSet<String>),
    edits: &mut Edits,
    (prefix, id, what): (&str, &str, &str),
    fields: &[&str],
) -> Result<T> {
    let item = live
        .remove(id)
        .ok_or_else(|| CoreError::Invalid(format!("{name}: unknown {what}")))?;
    gone.insert(id.to_owned());
    for field in fields {
        edits.insert(format!("{prefix}:{id}:{field}"), None);
    }
    edits.insert(format!("{prefix}:{id}:gone"), Some("true".into()));
    Ok(item)
}

/// Reads what every grid note (a table, a matrix) keeps in its element
/// map: the title, the columns under "c" and the rows under "r". Every
/// other entry keyed `kind:row:col` with valid ids, a cell, goes to `cell`.
/// Anything malformed is left out, so a damaged note still opens.
pub(crate) fn read_grid(
    elements: &[(String, String)],
    mut cell: impl FnMut(&str, (String, String), Value),
) -> (String, Items, Items) {
    let (mut title, mut cols, mut rows) = (String::new(), Items::default(), Items::default());
    for (parts, value) in entries(elements) {
        match (parts.as_slice(), &value) {
            (["title"], Value::String(s)) => title.clone_from(s),
            (["c", id, field], _) if valid_id(id) => cols.take(id, field, value),
            (["r", id, field], _) if valid_id(id) => rows.take(id, field, value),
            ([kind, row, col], _) if valid_id(row) && valid_id(col) => {
                cell(kind, ((*row).to_owned(), (*col).to_owned()), value);
            }
            _ => {}
        }
    }
    (title, cols, rows)
}

/// The note-list title, the excerpt and the start of the search text of a
/// grid note (a table, a matrix) titled `title` with column `names`: the
/// title, or untitled the first named column; the names as the excerpt;
/// the title and the names to search, cells added by the caller.
pub(crate) fn grid_heading(title: &str, names: &[&str]) -> (String, String, SearchText) {
    let names: Vec<&str> = names
        .iter()
        .map(|n| n.trim())
        .filter(|n| !n.is_empty())
        .collect();
    let shown = match title.trim() {
        "" => names.first().copied().unwrap_or_default(),
        t => t,
    };
    let shown: String = shown.chars().take(80).collect();
    let excerpt: String = names.join(" · ").chars().take(160).collect();
    let index = SearchText::new(format!("{title}\n{}", names.join("\n")));
    (shown, excerpt, index)
}

/// What an element map holds about the items under one prefix (a grid's
/// columns or rows), gathered while it is read: each item's rank when it is
/// a valid one, the removed items, and every other field as stored.
///
/// Analogy: sorting a pile of index cards into one folder per item before
/// deciding which folders make a whole item.
#[derive(Default)]
pub(crate) struct Items {
    ranks: HashMap<String, String>,
    /// The ids of removed items: their tombstones.
    pub(crate) gone: HashSet<String>,
    fields: HashMap<(String, String), Value>,
}

impl Items {
    /// Keeps field `field` of item `id`, read from the map: a rank only
    /// when valid, a `gone` mark whatever its value.
    pub(crate) fn take(&mut self, id: &str, field: &str, value: Value) {
        match (field, &value) {
            ("rank", Value::String(r)) if rank::is_valid(r) => {
                self.ranks.insert(id.to_owned(), r.clone());
            }
            ("rank", _) => {}
            ("gone", _) => {
                self.gone.insert(id.to_owned());
            }
            _ => {
                self.fields.insert((id.to_owned(), field.to_owned()), value);
            }
        }
    }

    /// The live items as `(id, rank)`: those with a rank and no tombstone.
    pub(crate) fn live(&self) -> impl Iterator<Item = (&String, &String)> {
        self.ranks.iter().filter(|(id, _)| !self.gone.contains(*id))
    }

    /// Field `field` of item `id`, if stored.
    pub(crate) fn field(&self, id: &str, field: &str) -> Option<&Value> {
        self.fields.get(&(id.to_owned(), field.to_owned()))
    }

    /// Field `field` of item `id` as text, if stored as a string.
    pub(crate) fn text(&self, id: &str, field: &str) -> Option<&str> {
        self.field(id, field).and_then(Value::as_str)
    }
}

/// What every keyed note's module uses, in one import.
pub(crate) mod prelude {
    pub(crate) use super::{
        Edits, Items, KeyedNote, SearchText, check_label, check_new_item, entries, grid_heading,
        json_str, ordered, place, read_grid, remove_item, reorder, too_long, valid_id, valid_note,
    };
    pub(crate) use crate::{CoreError, NoteSummary, Result, Workspace};
    pub(crate) use qn_planner::rank;
    pub(crate) use qn_store::NoteKind;
    pub(crate) use serde::{Deserialize, Serialize};
    pub(crate) use serde_json::Value;
}

/// The entries of an element map a keyed note reads: each key split at its
/// `:` separators, with its JSON parsed. An entry whose JSON does not parse
/// is left out, so a damaged entry never keeps a note from opening.
pub(crate) fn entries(elements: &[(String, String)]) -> impl Iterator<Item = (Vec<&str>, Value)> {
    elements.iter().filter_map(|(key, json)| {
        Some((key.split(':').collect(), serde_json::from_str(json).ok()?))
    })
}

/// The rules of one kind of keyed note: how it is read from its element map
/// and how one change is checked against it and turned into edits.
pub(crate) trait KeyedNote: Sized {
    /// One change, as the editor sends it.
    type Op;
    /// The kind of note these rules are for.
    const KIND: NoteKind;
    /// How a refusal names the note, as "table: unknown row".
    const NAME: &'static str;
    /// Most changes one save may carry.
    const MAX_OPS: usize;
    /// The note as its element map holds it.
    fn from_elements(elements: &[(String, String)]) -> Self;
    /// Whether element `key` is read into the note; a key left out (a
    /// large value read alone when needed) is neither copied nor parsed.
    fn wanted(_key: &str) -> bool {
        true
    }
    /// Checks `op` against the note as earlier changes left it; when it
    /// fits, applies it here and adds its keys to `edits`.
    fn check(&mut self, op: &Self::Op, edits: &mut Edits) -> Result<()>;
}

/// A note of rules `N` read from nothing, with `ops` applied: for tests.
#[cfg(test)]
pub(crate) fn built<N: KeyedNote>(ops: &[N::Op]) -> Result<(N, Edits)> {
    let mut note = N::from_elements(&[]);
    let mut edits = Edits::new();
    for op in ops {
        note.check(op, &mut edits)?;
    }
    Ok((note, edits))
}

/// Stored elements written as `(key, json)` pairs: for tests.
#[cfg(test)]
pub(crate) fn elements(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// The stored elements a save of `edits` would leave, from nothing: for tests.
#[cfg(test)]
pub(crate) fn stored(edits: &Edits) -> Vec<(String, String)> {
    edits
        .iter()
        .filter_map(|(k, v)| v.clone().map(|v| (k.clone(), v)))
        .collect()
}

/// A note's search text, built from many small texts: each distinct text
/// once, so repeats (a status, a year, a word on many nodes) cost their
/// text once. A text that no longer fits is skipped, and smaller ones after
/// it still go in, until [`MAX_INDEX`].
pub(crate) struct SearchText {
    text: String,
    seen: HashSet<String>,
}

impl SearchText {
    /// Starts from `head` (a title, names), always kept whole.
    pub(crate) fn new(head: String) -> Self {
        Self {
            text: head,
            seen: HashSet::new(),
        }
    }

    /// Adds `text` on a line of its own, unless it is empty, already in or
    /// would pass the cap.
    pub(crate) fn add(&mut self, text: &str) {
        if !text.is_empty()
            && self.text.len() + text.len() < MAX_INDEX
            && self.seen.insert(text.to_owned())
        {
            self.text.push('\n');
            self.text.push_str(text);
        }
    }

    /// The text for the index.
    pub(crate) fn finish(self) -> String {
        self.text
    }
}

impl Workspace {
    /// This vault's pseudonym for one use (`label`): the same in every note,
    /// different for each label, and never the vault's id itself, which a
    /// shared note would then carry to everyone it is shared with.
    pub(crate) fn pseudonym(&self, label: &[u8]) -> String {
        let mut seed = label.to_vec();
        seed.extend_from_slice(&self.header.vault_id);
        qn_crypto::file_fingerprint(&seed)
            .chars()
            .take(MAX_ID)
            .collect()
    }

    /// The change that saves `edits` to the element map of note `id`,
    /// made in memory only; the caller stores it.
    pub(crate) fn edits_update(&mut self, id: &str, edits: Edits) -> Result<Option<Vec<u8>>> {
        let (puts, removes) = split_edits(edits);
        self.canvas_update(id, &puts, &removes)
    }

    /// Keyed note `id` read under rules `N`; refused unless it is of their kind.
    pub(crate) fn read_keyed<N: KeyedNote>(&mut self, id: &str) -> Result<N> {
        self.ensure_kind(id, N::KIND)?;
        Ok(N::from_elements(
            &self.doc(id)?.canvas_elements_where(N::wanted),
        ))
    }

    /// Checks `ops` in order against keyed note `id` and saves them all as
    /// one change, or none of them: a refused op keeps the note as it was.
    pub(crate) fn apply_keyed<N: KeyedNote>(
        &mut self,
        id: &str,
        ops: &[N::Op],
    ) -> Result<NoteSummary> {
        let update = self.keyed_update::<N>(id, ops)?;
        self.after_change(id, update)
    }

    /// Like `apply_keyed`, but done once the change is stored: a title or
    /// search text that could not be remade stays owed instead of failing
    /// a write that landed. An error here always means nothing was stored.
    /// Gives the note's new summary when it was remade with the write.
    pub(crate) fn apply_keyed_kept<N: KeyedNote>(
        &mut self,
        id: &str,
        ops: &[N::Op],
    ) -> Result<Option<NoteSummary>> {
        self.apply_keyed_kept_with::<N>(id, ops, None)
    }

    /// Like `apply_keyed_kept`, with `also` written in the same
    /// transaction as the change (see `after_change_kept_with`).
    pub(crate) fn apply_keyed_kept_with<N: KeyedNote>(
        &mut self,
        id: &str,
        ops: &[N::Op],
        also: Option<&crate::workspace::StoreHook<'_>>,
    ) -> Result<Option<NoteSummary>> {
        let update = self.keyed_update::<N>(id, ops)?;
        self.after_change_kept_with(id, update, also)
    }

    /// The one change `ops` make to keyed note `id`, checked in order and
    /// made in memory only (a refused op makes none); the caller stores it.
    fn keyed_update<N: KeyedNote>(&mut self, id: &str, ops: &[N::Op]) -> Result<Option<Vec<u8>>> {
        self.ensure_kind(id, N::KIND)?;
        if ops.len() > N::MAX_OPS {
            return Err(CoreError::Invalid(format!(
                "{}: too many changes at once",
                N::NAME
            )));
        }
        let mut note = self.read_keyed::<N>(id)?;
        let mut edits = Edits::new();
        for op in ops {
            note.check(op, &mut edits)?;
        }
        self.edits_update(id, edits)
    }

    /// Refuses note `id` unless it is of `kind`.
    pub(crate) fn ensure_kind(&self, id: &str, kind: NoteKind) -> Result<()> {
        if self.store.note(id)?.kind != kind {
            return Err(CoreError::Invalid(format!(
                "note {id} is not a {}",
                kind.as_str()
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_short_lowercase_and_digits() {
        assert!(valid_id("a1") && valid_id(&"z".repeat(MAX_ID)));
        for bad in ["", "A", "a:b", "é", &"z".repeat(MAX_ID + 1)] {
            assert!(!valid_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_search_text_skips_repeats_empties_and_what_does_not_fit() {
        let mut s = SearchText::new("head".into());
        s.add("a");
        s.add("a");
        s.add("");
        s.add(&"x".repeat(MAX_INDEX));
        s.add("b");
        assert_eq!(s.finish(), "head\na\nb");
    }

    #[test]
    fn placing_after_an_unknown_item_is_refused() {
        assert!(place(&[], "a", Some("b")).is_none());
        let first = place(&[], "a", None).unwrap();
        assert_eq!(first.len(), 1);
    }
}
