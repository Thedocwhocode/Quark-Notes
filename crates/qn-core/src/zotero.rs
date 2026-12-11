//! The vault's side of the Zotero bridge: references read from the Zotero
//! installed on this computer (`qn_ask::zotero` reads them) become
//! reference notes, and importing the same collections again keeps those
//! notes up to date.
//!
//! Each record brought from Zotero carries the item's key
//! ([`ZOTERO_KEY`]) and a fingerprint of the record as Zotero gave it
//! ([`ZOTERO_SOURCE`]). A later import finds the note by that key. While
//! Zotero gives the same record, the note is left as it is, so what the
//! person filled in the app stays. When the record changed, Zotero's takes
//! over, with three things kept from the note: its citation key (every
//! `.cite` in the person's texts must still find it), the app's own fields
//! (the kind of study) and any field Zotero left empty that the note had.
//! The fingerprint, not Zotero's item version, tells a change: that
//! version moves only when Zotero syncs.
//!
//! The bridge only reads: nothing goes back to Zotero, and an item that
//! left Zotero leaves its note alone.

use std::collections::{HashMap, HashSet};

use qn_cite::Reference;
use serde::Serialize;
use serde_json::Value;

use crate::library::reference_text;
use crate::{
    CSL_ELEMENT, ImportError, MAX_IMPORT_REFS, NoteSummary, Result, TITLE_FROM_FILE, Workspace,
};

/// A key of the record: the Zotero item it was read from (eight letters
/// and digits, as Zotero writes them).
pub const ZOTERO_KEY: &str = "quark-zotero-key";
/// A key of the record: the fingerprint of the record Zotero gave when it
/// was read (`qn_ask::zotero` makes it).
pub const ZOTERO_SOURCE: &str = "quark-zotero-source";
/// The local setting (inside the vault, on this device only, never synced)
/// that keeps, per folder, the Zotero collections last imported into it.
const PICKED: &str = "zotero_picked:";

/// What an import from Zotero did.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize)]
pub struct ZoteroReport {
    /// The notes made, one per item the vault did not have, in Zotero's
    /// order.
    pub added: Vec<NoteSummary>,
    /// Ids of the notes already brought from Zotero whose record Zotero
    /// changed since, brought up to date: their open editors reread them.
    pub updated: Vec<String>,
    /// Notes already brought from Zotero that Zotero has not changed.
    pub unchanged: usize,
    /// Items left out: the vault had the work from another source (same
    /// DOI, or same title, year and first author), or its note (from
    /// Zotero or from a file) is in the trash, where the person put it.
    pub duplicates: usize,
    /// Notes Zotero changed that this device may not change (shared with
    /// it to read only).
    pub read_only: usize,
}

impl Workspace {
    /// Takes the references read from Zotero into `folder_id`: a new note
    /// for each item the vault does not have, and the notes it already
    /// has from Zotero brought up to date (see the module's notes). Items
    /// without a Zotero key, which the reader never hands over, are
    /// ignored. Updates are written first, each one whole; the new notes
    /// then come all or none, as in a file import.
    pub fn import_from_zotero(
        &mut self,
        folder_id: Option<&str>,
        incoming: Vec<Reference>,
    ) -> Result<ZoteroReport> {
        if let Some(f) = folder_id {
            self.require_folder(f)?;
        }
        if incoming.len() > MAX_IMPORT_REFS {
            return Err(ImportError::TooMany(incoming.len()).into());
        }
        // An item that sits in two chosen collections comes once.
        let mut seen = HashSet::new();
        let incoming: Vec<Reference> = incoming
            .into_iter()
            .filter(|r| zotero_key(r).is_some_and(|k| seen.insert(k.to_owned())))
            .collect();

        let existing = self.references(None)?;
        // Two notes with the same item (a copy the person made): the oldest
        // one is the one kept up to date.
        let mut linked: HashMap<&str, (&str, &Reference)> = HashMap::new();
        for (id, r) in &existing {
            if let Some(k) = zotero_key(r) {
                linked.entry(k).or_insert((id.as_str(), r));
            }
        }
        let trashed = self.trashed_references()?;
        let trashed_keys: HashSet<&str> = trashed.iter().filter_map(zotero_key).collect();

        let mut report = ZoteroReport::default();
        let mut fresh = Vec::new();
        // The records written, by note: the new items are checked against
        // the vault as it is after those writes.
        let mut written: HashMap<&str, Reference> = HashMap::new();
        for r in incoming {
            let key = zotero_key(&r).unwrap_or_default();
            if let Some(&(id, old)) = linked.get(key) {
                if old.extra.get(ZOTERO_SOURCE) == r.extra.get(ZOTERO_SOURCE) {
                    report.unchanged += 1;
                    continue;
                }
                let new = merged(old, r);
                if new == *old {
                    report.unchanged += 1;
                } else if !self.is_writable(id)? {
                    report.read_only += 1;
                } else {
                    self.replace_reference(id, old, &new)?;
                    written.insert(id, new);
                    report.updated.push(id.to_owned());
                }
            } else if trashed_keys.contains(key) {
                report.duplicates += 1;
            } else {
                fresh.push(r);
            }
        }

        // The new ones go by the file import's rules: the vault's works
        // (from any source, as they are now) and repeats among them are
        // left out, and each gets a citation key no other reference has.
        // The trash's works are left out too: a work the person threw away
        // does not come back because Zotero still has it.
        let mut refs: Vec<Reference> = existing
            .iter()
            .map(|(id, r)| written.remove(id.as_str()).unwrap_or_else(|| r.clone()))
            .collect();
        refs.extend(trashed.iter().cloned());
        let (added, left_out) = self.add_new_references(folder_id, &refs, fresh)?;
        report.added = added;
        report.duplicates += left_out;
        Ok(report)
    }

    /// Writes `new` as note `id`'s record. The text is written again from
    /// it only while it is still the text made from `old`: once the person
    /// wrote in the note, the text is theirs.
    fn replace_reference(&mut self, id: &str, old: &Reference, new: &Reference) -> Result<()> {
        let untouched = self.read_note(id)?.body == reference_text(old);
        let text = untouched.then(|| reference_text(new));
        self.canvas_put_with_text(id, CSL_ELEMENT, &qn_cite::to_csl_item(new), text.as_deref())?;
        Ok(())
    }
}

impl Workspace {
    /// The Zotero collections last imported into `folder_id` on this
    /// device, so the picker ticks them again.
    pub fn zotero_picked(&self, folder_id: Option<&str>) -> Result<Vec<String>> {
        let raw = self.store.meta(&picked_key(folder_id))?.unwrap_or_default();
        Ok(String::from_utf8_lossy(&raw)
            .split('\n')
            .filter(|k| !k.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// Keeps `keys` (Zotero collection keys, which hold no line break) as
    /// the collections last imported into `folder_id`.
    pub fn remember_zotero_picked(
        &mut self,
        folder_id: Option<&str>,
        keys: &[String],
    ) -> Result<()> {
        self.store
            .set_meta(&picked_key(folder_id), keys.join("\n").as_bytes())?;
        Ok(())
    }
}

/// The setting's key for `folder_id` (the vault's top level when `None`).
fn picked_key(folder_id: Option<&str>) -> String {
    format!("{PICKED}{}", folder_id.unwrap_or(""))
}

/// The Zotero item a record was read from, if it was.
pub fn zotero_key(r: &Reference) -> Option<&str> {
    r.extra
        .get(ZOTERO_KEY)
        .and_then(Value::as_str)
        .filter(|k| !k.is_empty())
}

/// Zotero's record `new` for a note whose record is `old`: the note's
/// citation key, the app's own fields and what Zotero left empty (named
/// fields and the other CSL fields, such as the edition) come from `old`,
/// everything else from Zotero.
fn merged(old: &Reference, mut new: Reference) -> Reference {
    new.id.clone_from(&old.id);
    match old.extra.get("citation-key") {
        Some(k) => {
            new.extra.insert("citation-key".into(), k.clone());
        }
        None => {
            new.extra.remove("citation-key");
        }
    }
    for (k, v) in &old.extra {
        // Zotero's marks come from the new record; a title taken from a
        // file name gives way to Zotero's title; the citation key was
        // settled above and a date in words goes with the date below.
        let settled = [
            ZOTERO_KEY,
            ZOTERO_SOURCE,
            TITLE_FROM_FILE,
            "citation-key",
            "issued",
        ];
        if settled.contains(&k.as_str()) || is_blank(v) {
            continue;
        }
        if new.extra.get(k).is_none_or(is_blank) {
            new.extra.insert(k.clone(), v.clone());
        }
    }
    keep_if_empty(&mut new.title, &old.title);
    keep_if_empty(&mut new.container, &old.container);
    keep_if_empty(&mut new.volume, &old.volume);
    keep_if_empty(&mut new.issue, &old.issue);
    keep_if_empty(&mut new.pages, &old.pages);
    keep_if_empty(&mut new.doi, &old.doi);
    keep_if_empty(&mut new.url, &old.url);
    keep_if_empty(&mut new.isbn, &old.isbn);
    keep_if_empty(&mut new.issn, &old.issn);
    keep_if_empty(&mut new.publisher, &old.publisher);
    keep_if_empty(&mut new.place, &old.place);
    keep_if_empty(&mut new.abstract_, &old.abstract_);
    keep_if_empty(&mut new.language, &old.language);
    if new.authors.is_empty() {
        new.authors.clone_from(&old.authors);
    }
    if new.editors.is_empty() {
        new.editors.clone_from(&old.editors);
    }
    if new.keywords.is_empty() {
        new.keywords.clone_from(&old.keywords);
    }
    if new.issued.is_none() && !new.extra.contains_key("issued") {
        new.issued = old.issued;
        if let Some(literal) = old.extra.get("issued") {
            new.extra.insert("issued".into(), literal.clone());
        }
    }
    new
}

/// Whether a CSL field holds nothing: missing value, or blank text.
fn is_blank(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        _ => false,
    }
}

/// Puts `old` in `field` when Zotero left it blank.
fn keep_if_empty(field: &mut String, old: &str) {
    if field.trim().is_empty() && !old.trim().is_empty() {
        old.clone_into(field);
    }
}

#[cfg(test)]
mod tests;
