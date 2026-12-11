//! What the notes kept as a keyed element map share: the table
//! ([`crate::table`]) and the mind map ([`crate::mindmap`]) store one value
//! per field in the note's element map, check every change against the note
//! as the earlier changes left it, and save them all at once or not at all.
//!
//! Analogy: two card boxes of the same make. A spreadsheet and a family
//! tree file different cards, but the box, the rule for naming a card and
//! the way cards are slotted in order are the same.

use std::collections::{BTreeMap, HashSet};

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

/// Whether `id` may name an item.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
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

/// What every keyed note's module uses, in one import.
pub(crate) mod prelude {
    pub(crate) use super::{
        Edits, KeyedNote, SearchText, check_label, entries, json_str, ordered, place, too_long,
        valid_id,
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
    /// Saves `edits` to the element map of note `id` as one change.
    pub(crate) fn save_edits(&mut self, id: &str, edits: Edits) -> Result<NoteSummary> {
        let mut puts = Vec::new();
        let mut removes = Vec::new();
        for (key, value) in edits {
            match value {
                Some(json) => puts.push((key, json)),
                None => removes.push(key),
            }
        }
        self.canvas_apply(id, &puts, &removes)
    }

    /// Keyed note `id` read under rules `N`; refused unless it is of their kind.
    pub(crate) fn read_keyed<N: KeyedNote>(&mut self, id: &str) -> Result<N> {
        self.ensure_kind(id, N::KIND)?;
        Ok(N::from_elements(&self.doc(id)?.canvas_elements()))
    }

    /// Checks `ops` in order against keyed note `id` and saves them all as
    /// one change, or none of them: a refused op keeps the note as it was.
    pub(crate) fn apply_keyed<N: KeyedNote>(
        &mut self,
        id: &str,
        ops: &[N::Op],
    ) -> Result<NoteSummary> {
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
        self.save_edits(id, edits)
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
