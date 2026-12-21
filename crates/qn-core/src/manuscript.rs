//! The manuscript note (phase 17, deliverable 1): a thesis or an article
//! written as a tree of sections, each section a text note of its own,
//! put together into one document only when it is exported; with a word
//! goal for the whole and for each section.
//!
//! A manuscript lives in the note's element map (the one a dashboard and a
//! mind map use), one value per field, so two devices that change
//! different sections, or different fields of one section, keep both:
//!
//! - `title`: the manuscript's name;
//! - `goal`: the words the whole should reach (absent or 0: no goal);
//! - `s:<id>:note`: the text note the section is, written once when the
//!   section is made;
//! - `s:<id>:rank`: its place in reading order ([`qn_planner::rank`]);
//! - `s:<id>:depth`: its level, 1 (a chapter) to [`MAX_DEPTH`];
//! - `s:<id>:goal`: the words the section should reach;
//! - `s:<id>:gone`: a section taken out of the manuscript for good;
//! - `v:<id>:name`, `v:<id>:at`: a version (deliverable 1b), a dated copy
//!   of the whole text as the export put it together then, and its name;
//! - `v:<id>:body`: that copy's text, read only to compare or export it;
//! - `v:<id>:words`, `v:<id>:bytes`: its words and size, counted once;
//! - `v:<id>:gone`: a version deleted; its text leaves the note's history
//!   too (see `crate::history`);
//! - `t:<field>` and `s:<id>:part`: the thesis details and the part each
//!   section plays in the PDF (deliverable 2, see `crate::thesis`).
//!
//! The tree is kept as a list with a level per section, not as parents and
//! children: two devices that move sections at the same time can never
//! leave a section inside itself, and moving a chapter with its sections
//! is moving each of them after the other, like tasks in a list.
//!
//! Analogy: a ring binder. Each chapter is its own booklet, written
//! alone; the binder only holds them in order, with a tab of the right
//! height on each, and a sticky note saying how many pages it should have.
//! The book is bound (exported) from the booklets as they are that day.
//! A version is a photocopy of the bound book, dated and labelled ("before
//! the qualifying exam"), kept in the binder's back pocket to lay beside
//! another and see what changed.
//!
//! The manuscript stores only the order, the levels and the goals. What a
//! section says, its name (the note's title) and its word count are read
//! from the note itself, so they are always current and never copied.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use crate::LeftNote;
use crate::compare::Comparison;
use crate::fences::Fences;
use crate::keyed::prelude::*;
use crate::thesis::{ThesisDetails, check_part, part_value, read_part};
use qn_tese::abnt::Role;

/// Most sections a manuscript holds.
pub const MAX_MANUSCRIPT_SECTIONS: usize = 500;
/// Longest manuscript name, in characters.
pub const MAX_MANUSCRIPT_TITLE: usize = 200;
/// Deepest level a section may have: chapter, section, subsection.
pub const MAX_DEPTH: u8 = 3;
/// Largest word goal, for the whole or for one section.
pub const MAX_WORD_GOAL: u32 = 10_000_000;
/// Most changes one save may carry.
pub const MAX_MANUSCRIPT_OPS: usize = 500;
/// Deepest Markdown heading: the export never writes a deeper one.
const MAX_HEADING: usize = 6;
/// Most versions a manuscript keeps.
pub const MAX_MANUSCRIPT_VERSIONS: usize = 50;
/// Longest version name, in characters.
pub const MAX_VERSION_NAME: usize = 120;
/// Most text one version keeps, in bytes: a long thesis is well under a
/// mebibyte of Markdown.
pub const MAX_VERSION_BYTES: usize = 2 * 1024 * 1024;
/// Most text all the versions of a manuscript keep together, in bytes:
/// every device that syncs the manuscript holds them all, and the whole
/// note must fit in one update to the server (see
/// [`MAX_MANUSCRIPT_HISTORY`]).
pub const MAX_VERSIONS_BYTES: usize = 6 * 1024 * 1024;
/// Most bytes a manuscript note's whole history may take once a new
/// version is in it: one update to the sync server
/// (`ONE_UPDATE` in `doc.rs`), so a device that sets up sync sends it as
/// one (`Workspace::seed_sync`) and a fold of it stays far below the
/// largest base the server takes. A history past it (two devices merged)
/// still goes up, cut between changes ([`crate::NoteDoc::export_in_pieces`]). The history
/// holds the versions kept and whatever older text was not forgotten yet,
/// so it is measured, not worked out from [`MAX_VERSIONS_BYTES`].
///
/// These limits are checked on the device that keeps a version. Two
/// devices that each keep one while apart can, once they sync, go past
/// the count or the sizes: nothing already kept is dropped for it, every
/// reader takes any number of versions, and no new version is kept until
/// enough are deleted.
pub const MAX_MANUSCRIPT_HISTORY: usize = crate::doc::ONE_UPDATE;

/// Why a version was not kept, as the window explains it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionRefusal {
    /// The manuscript already keeps [`MAX_MANUSCRIPT_VERSIONS`].
    Full,
    /// The text is larger than [`MAX_VERSION_BYTES`].
    TooLarge,
    /// The versions kept and this one would pass [`MAX_VERSIONS_BYTES`].
    NoRoom,
    /// The manuscript's history with this version would pass
    /// [`MAX_MANUSCRIPT_HISTORY`]: too large to sync as one note.
    NoSyncRoom,
    /// No section has text to keep.
    Empty,
}

impl std::fmt::Display for VersionRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Full => "the manuscript keeps as many versions as it can",
            Self::TooLarge => "the text is too large for a version",
            Self::NoRoom => "the versions kept leave no room for this one",
            Self::NoSyncRoom => "with this version the manuscript would be too large to sync",
            Self::Empty => "no section has text to keep",
        })
    }
}

/// How a section's note stands, as the editor shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SectionState {
    /// A text note that can be read and exported.
    Ready,
    /// In the trash: left out of the export until it is restored.
    Trashed,
    /// Deleted, or not on this device (yet): left out of the export.
    Missing,
    /// Not a text note (only another device could link one): left out.
    NotText,
    /// A sensitive note read while the drawer is closed (phase 20, 8b2b):
    /// named by its title alone, without its words or its count.
    Held,
}

/// One section as the editor shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ManuscriptSection {
    pub id: String,
    /// The text note the section is.
    pub note: String,
    /// Its level, 1 to [`MAX_DEPTH`].
    pub depth: u8,
    /// The words it should reach; 0 for no goal.
    pub goal: u32,
    /// The note's title; empty when it cannot be read.
    pub title: String,
    /// The words the note holds now (see [`word_count`]).
    pub words: u64,
    pub state: SectionState,
    /// The part it plays in the thesis PDF ("texto", "resumo", "apendice"...).
    pub part: &'static str,
    /// Its note is sensitive (phase 20, 8b2b): the window holds it back the
    /// moment the drawer closes, before the vault's closed answer comes.
    pub guarded: bool,
}

/// One version as the editor lists it; its text stays in the vault until
/// it is compared or exported.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ManuscriptVersion {
    pub id: String,
    pub name: String,
    /// When it was taken, in milliseconds since 1970 (UTC).
    pub at: i64,
    /// The words it holds, counted as [`word_count`] does.
    pub words: u64,
}

/// A whole manuscript: its name, its goal and its sections in order, with
/// the words of the sections that can be read, and its versions, newest
/// first.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ManuscriptView {
    pub title: String,
    /// The words the whole should reach; 0 for no goal.
    pub goal: u32,
    /// The words of every section that can be read.
    pub words: u64,
    pub sections: Vec<ManuscriptSection>,
    pub versions: Vec<ManuscriptVersion>,
    /// The details the thesis PDF's first pages are made from.
    pub thesis: ThesisDetails,
}

/// A version kept: the manuscript's new summary, and how many sections
/// the version left out because their note could not be read.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VersionSaved {
    pub summary: NoteSummary,
    pub skipped: usize,
}

/// A manuscript put together for export: its name, for naming the file,
/// the text, and how many sections were left out because their note could
/// not be read.
#[derive(Clone, Debug, PartialEq)]
pub struct ManuscriptExport {
    pub title: String,
    pub text: String,
    pub skipped: usize,
    /// Sections left out because their note is sensitive and the person
    /// did not ask for them (phase 20, 8b2b).
    pub left_out: usize,
}

/// A manuscript's sections in order, as (note, level, part).
pub(crate) type SectionOrder = Vec<(String, u8, Role)>;

/// One change to a manuscript. `after` places a section after the one it
/// names; without it, the section goes first.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ManuscriptOp {
    SetTitle {
        title: String,
    },
    /// The words the whole should reach; 0 takes the goal away.
    SetGoal {
        words: u32,
    },
    /// Puts text note `note` in the manuscript as a new section.
    AddSection {
        id: String,
        note: String,
        #[serde(default)]
        after: Option<String>,
        #[serde(default = "first_level")]
        depth: u8,
    },
    MoveSection {
        id: String,
        #[serde(default)]
        after: Option<String>,
    },
    SetDepth {
        id: String,
        depth: u8,
    },
    /// The words a section should reach; 0 takes the goal away.
    SetSectionGoal {
        id: String,
        words: u32,
    },
    /// Takes a section out of the manuscript for good. Its note stays
    /// where it is, with what it says.
    RemoveSection {
        id: String,
    },
    /// Keeps `body`, the text the export makes now, as version `id`
    /// named `name`, taken at `at` (milliseconds since 1970). Made by the
    /// vault only ([`Workspace::manuscript_save_version`]), so the text
    /// kept is always what the sections said: the editor cannot send it.
    #[serde(skip_deserializing)]
    SaveVersion {
        id: String,
        name: String,
        at: i64,
        body: String,
    },
    RenameVersion {
        id: String,
        name: String,
    },
    /// Deletes a version for good, its text with it.
    RemoveVersion {
        id: String,
    },
    /// Sets the thesis details; only the fields that differ are written.
    /// `before` is what the dialog opened with: when given, the fields are
    /// compared with it rather than with the details now, so a field
    /// another device changed meanwhile, and left alone here, is kept.
    /// Boxed: the details are far larger than any other change.
    SetThesis {
        details: Box<ThesisDetails>,
        #[serde(default)]
        before: Option<Box<ThesisDetails>>,
    },
    /// The part a section plays in the thesis PDF, by its code.
    SetPart {
        id: String,
        part: String,
    },
}

/// The level a section takes when none is given: a chapter.
fn first_level() -> u8 {
    1
}

/// Refuses an op with a short reason, the same way for every check.
fn bad(why: &str) -> CoreError {
    CoreError::Invalid(format!("{}: {why}", Model::NAME))
}

/// Refuses a word goal larger than [`MAX_WORD_GOAL`].
fn check_goal(words: u32) -> Result<()> {
    if words > MAX_WORD_GOAL {
        return Err(bad(&format!("word goal over {MAX_WORD_GOAL}")));
    }
    Ok(())
}

/// Refuses a version name that is blank, too long or not on one line.
fn check_version_name(name: &str) -> Result<()> {
    check_label(Model::NAME, name, MAX_VERSION_NAME, "version name")?;
    if name.trim().is_empty() {
        return Err(bad("blank version name"));
    }
    Ok(())
}

/// Refuses a level outside 1 to [`MAX_DEPTH`].
fn check_depth(depth: u8) -> Result<()> {
    if !(1..=MAX_DEPTH).contains(&depth) {
        return Err(bad("bad section level"));
    }
    Ok(())
}

/// A word goal as stored: a number, removed when it is 0.
fn goal_value(words: u32) -> Option<String> {
    (words > 0).then(|| words.to_string())
}

/// A stored goal read back: a whole number within range; anything else
/// (malformed, or from a newer version) reads as no goal.
fn read_goal(v: &Value) -> u32 {
    v.as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n <= MAX_WORD_GOAL)
        .unwrap_or(0)
}

/// One live section while a save is checked.
#[derive(Clone, Debug)]
struct Section {
    note: String,
    rank: String,
    depth: u8,
    goal: u32,
    part: Role,
}

/// One version while a save is checked; its text is not read.
#[derive(Clone, Debug, Default)]
struct Version {
    name: String,
    at: i64,
    words: u64,
    bytes: u64,
}

/// Whether element `key` is read with the manuscript: every one but a
/// version's text, which can be megabytes and is read alone, only to
/// compare or export it.
pub(crate) fn wanted(key: &str) -> bool {
    !(key.starts_with("v:") && key.ends_with(":body"))
}

/// A manuscript read from its element map, changed op by op while a save
/// is checked, so every op sees the ones before it.
#[derive(Debug, Default)]
struct Model {
    title: String,
    goal: u32,
    /// Live sections by id.
    sections: HashMap<String, Section>,
    /// Ids taken out for good (tombstones), never reused.
    gone: HashSet<String>,
    /// Live sections hidden because one with a lower id holds the same
    /// note (two devices added it at once under different ids),
    /// by id, with their note: they neither show nor count, their ids are
    /// never reused, and taking the note out takes them out too.
    shadowed: HashMap<String, String>,
    /// Live versions by id.
    versions: HashMap<String, Version>,
    /// Ids of deleted versions, never reused.
    versions_gone: HashSet<String>,
    thesis: ThesisDetails,
}

/// Refuses a version of `body` when, with it, the manuscript's history
/// (`history` bytes now, as one update) would pass
/// [`MAX_MANUSCRIPT_HISTORY`]: the server could no longer take the note
/// whole when a device sets up sync.
fn check_sync_room(history: usize, body: &str) -> Result<()> {
    // The body is kept as a JSON string, escapes included.
    if history.saturating_add(json_str(body).len()) > MAX_MANUSCRIPT_HISTORY {
        return Err(CoreError::ManuscriptVersion(VersionRefusal::NoSyncRoom));
    }
    Ok(())
}

impl Model {
    /// Reads a manuscript from its element map. A section is live once it
    /// has a valid note and rank and was not taken out. A level or goal
    /// that is malformed, or of a newer version, reads as a chapter with
    /// no goal, so the section still shows.
    fn read(elements: &[(String, String)]) -> Self {
        let mut m = Self::default();
        let mut items = Items::default();
        // Versions as read so far: a name and a time make one whole.
        let mut versions: HashMap<String, (Option<String>, Option<i64>, Version)> = HashMap::new();
        for (parts, value) in entries(elements) {
            match (parts.as_slice(), value) {
                (["title"], Value::String(s)) => m.title = s,
                (["goal"], v) => m.goal = read_goal(&v),
                (["t", field], v) => m.thesis.read_field(field, v),
                (["s", id, field], value) if valid_id(id) => items.take(id, field, value),
                (["v", id, "gone"], _) if valid_id(id) => {
                    m.versions_gone.insert((*id).to_owned());
                }
                (["v", id, field], value) if valid_id(id) => {
                    let v = versions.entry((*id).to_owned()).or_default();
                    match (*field, value) {
                        ("name", Value::String(s)) => v.0 = Some(s),
                        ("at", value) => v.1 = value.as_i64(),
                        ("words", value) => v.2.words = value.as_u64().unwrap_or(0),
                        ("bytes", value) => v.2.bytes = value.as_u64().unwrap_or(0),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        for (id, (name, at, v)) in versions {
            if let (Some(name), Some(at), false) = (name, at, m.versions_gone.contains(&id)) {
                m.versions.insert(id, Version { name, at, ..v });
            }
        }
        for (id, rank) in items.live() {
            let Some(note) = items.text(id, "note").filter(|n| valid_note(n)) else {
                continue;
            };
            let depth = items
                .field(id, "depth")
                .and_then(Value::as_u64)
                .and_then(|n| u8::try_from(n).ok())
                .filter(|d| (1..=MAX_DEPTH).contains(d))
                .unwrap_or(1);
            let goal = items.field(id, "goal").map_or(0, read_goal);
            let part = read_part(items.text(id, "part"));
            let (note, rank) = (note.to_owned(), rank.clone());
            m.sections.insert(
                id.clone(),
                Section {
                    note,
                    rank,
                    depth,
                    goal,
                    part,
                },
            );
        }
        m.gone = items.gone;
        m.shadow_repeats();
        m
    }

    /// Keeps one section per note: when two devices added the same note
    /// at once, each under its own id, both arrive. The one with the
    /// lowest id stays, as if the other add had been refused the way one
    /// device refuses it; the others are set aside in `shadowed`, so the
    /// note is counted and exported once and every device keeps the same.
    /// The id, not the place, picks it: ids never change, so a move of
    /// the section shown (which writes only its own rank) keeps it shown,
    /// with its level, goal and new place, instead of bringing a hidden
    /// repeat back at the old place.
    fn shadow_repeats(&mut self) {
        let mut kept: HashMap<&str, &str> = HashMap::new();
        for (id, s) in &self.sections {
            let lowest = kept.entry(s.note.as_str()).or_insert(id.as_str());
            if id.as_str() < *lowest {
                *lowest = id.as_str();
            }
        }
        let hidden: Vec<String> = self
            .sections
            .iter()
            .filter(|(id, s)| kept[s.note.as_str()] != id.as_str())
            .map(|(id, _)| id.clone())
            .collect();
        for id in hidden {
            let s = self.sections.remove(&id).expect("listed above");
            self.shadowed.insert(id, s.note);
        }
    }

    /// Live sections' ids and ranks, in reading order.
    fn order(&self) -> Vec<(String, String)> {
        ordered(self.sections.iter().map(|(id, s)| (id, &s.rank)))
    }

    /// Live sections in reading order, with their ids.
    fn in_order(&self) -> Vec<(String, &Section)> {
        self.order()
            .into_iter()
            .map(|(id, _)| {
                let s = &self.sections[&id];
                (id, s)
            })
            .collect()
    }

    /// The live versions, newest first (by time, then by id).
    fn versions_newest_first(&self) -> Vec<ManuscriptVersion> {
        let mut out: Vec<ManuscriptVersion> = self
            .versions
            .iter()
            .map(|(id, v)| ManuscriptVersion {
                id: id.clone(),
                name: v.name.clone(),
                at: v.at,
                words: v.words,
            })
            .collect();
        out.sort_by(|a, b| (b.at, &b.id).cmp(&(a.at, &a.id)));
        out
    }

    /// Checks a new version `id` of `body` before it is kept: a fresh id,
    /// a name on one line, room among the versions kept, and text that is
    /// neither empty nor too large.
    fn check_new_version(&self, id: &str, name: &str, body: &str) -> Result<()> {
        check_new_item(
            Model::NAME,
            id,
            (
                self.versions.contains_key(id),
                self.versions_gone.contains(id),
            ),
            // How many are kept is checked below, with a reason of its own.
            (self.versions.len(), usize::MAX),
            "versions",
        )?;
        check_version_name(name)?;
        let refuse = |why| Err(CoreError::ManuscriptVersion(why));
        if self.versions.len() >= MAX_MANUSCRIPT_VERSIONS {
            return refuse(VersionRefusal::Full);
        }
        if body.trim().is_empty() {
            return refuse(VersionRefusal::Empty);
        }
        if body.len() > MAX_VERSION_BYTES {
            return refuse(VersionRefusal::TooLarge);
        }
        let kept: u64 = self.versions.values().map(|v| v.bytes).sum();
        if kept.saturating_add(body.len() as u64) > MAX_VERSIONS_BYTES as u64 {
            return refuse(VersionRefusal::NoRoom);
        }
        Ok(())
    }

    /// The live section `id`, or a refusal.
    fn section(&mut self, id: &str) -> Result<&mut Section> {
        self.sections
            .get_mut(id)
            .ok_or_else(|| bad("unknown section"))
    }

    /// Writes `id`'s rank so it sits after `after` (first when `None`),
    /// spreading every rank anew when the gap ran out. `id` may be new.
    fn put_after(&mut self, id: &str, after: Option<&str>, edits: &mut Edits) -> Result<String> {
        let order = self.order();
        let ranks = reorder(Model::NAME, order, id, after)?;
        let mut mine = String::new();
        for (other, r) in ranks {
            edits.insert(format!("s:{other}:rank"), Some(json_str(&r)));
            if other == id {
                mine = r;
            } else if let Some(s) = self.sections.get_mut(&other) {
                s.rank = r;
            }
        }
        Ok(mine)
    }

    /// Checks one op against the manuscript as earlier ops left it and,
    /// when it fits, applies it here and adds its keys to `edits`.
    fn apply(&mut self, op: &ManuscriptOp, edits: &mut Edits) -> Result<()> {
        match op {
            ManuscriptOp::SetTitle { title } => {
                check_label(Model::NAME, title, MAX_MANUSCRIPT_TITLE, "title")?;
                edits.insert("title".into(), Some(json_str(title)));
                self.title.clone_from(title);
            }
            ManuscriptOp::SetGoal { words } => {
                check_goal(*words)?;
                edits.insert("goal".into(), goal_value(*words));
                self.goal = *words;
            }
            ManuscriptOp::AddSection {
                id,
                note,
                after,
                depth,
            } => {
                check_new_item(
                    Model::NAME,
                    id,
                    (
                        self.sections.contains_key(id) || self.shadowed.contains_key(id),
                        self.gone.contains(id),
                    ),
                    (self.sections.len(), MAX_MANUSCRIPT_SECTIONS),
                    "sections",
                )?;
                if !valid_note(note) {
                    return Err(bad("bad note id"));
                }
                if self.sections.values().any(|s| &s.note == note) {
                    return Err(bad("note already in the manuscript"));
                }
                check_depth(*depth)?;
                let rank = self.put_after(id, after.as_deref(), edits)?;
                edits.insert(format!("s:{id}:note"), Some(json_str(note)));
                edits.insert(format!("s:{id}:depth"), Some(depth.to_string()));
                self.sections.insert(
                    id.clone(),
                    Section {
                        note: note.clone(),
                        rank,
                        depth: *depth,
                        goal: 0,
                        part: Role::default(),
                    },
                );
            }
            ManuscriptOp::MoveSection { id, after } => {
                self.section(id)?;
                let rank = self.put_after(id, after.as_deref(), edits)?;
                self.section(id)?.rank = rank;
            }
            ManuscriptOp::SetDepth { id, depth } => {
                check_depth(*depth)?;
                self.section(id)?.depth = *depth;
                edits.insert(format!("s:{id}:depth"), Some(depth.to_string()));
            }
            ManuscriptOp::SetSectionGoal { id, words } => {
                check_goal(*words)?;
                self.section(id)?.goal = *words;
                edits.insert(format!("s:{id}:goal"), goal_value(*words));
            }
            ManuscriptOp::RemoveSection { id } => {
                let note = self.section(id)?.note.clone();
                self.sections.remove(id);
                // A hidden repeat of the same note goes too: otherwise it
                // would show again, as if the removal had not taken.
                let repeats: Vec<String> = self
                    .shadowed
                    .iter()
                    .filter(|(_, n)| **n == note)
                    .map(|(other, _)| other.clone())
                    .collect();
                for gone in std::iter::once(id.clone()).chain(repeats) {
                    self.shadowed.remove(&gone);
                    // Only the tombstone is written: the other fields stay,
                    // so a change another device made at the same time lands
                    // on a section taken out and shows nowhere.
                    edits.insert(format!("s:{gone}:gone"), Some("true".into()));
                    self.gone.insert(gone);
                }
            }
            ManuscriptOp::SaveVersion { id, name, at, body } => {
                self.check_new_version(id, name, body)?;
                let (words, bytes) = (word_count(body), body.len() as u64);
                edits.insert(format!("v:{id}:name"), Some(json_str(name)));
                edits.insert(format!("v:{id}:at"), Some(at.to_string()));
                edits.insert(format!("v:{id}:body"), Some(json_str(body)));
                edits.insert(format!("v:{id}:words"), Some(words.to_string()));
                edits.insert(format!("v:{id}:bytes"), Some(bytes.to_string()));
                let name = name.clone();
                let at = *at;
                self.versions.insert(
                    id.clone(),
                    Version {
                        name,
                        at,
                        words,
                        bytes,
                    },
                );
            }
            ManuscriptOp::RenameVersion { id, name } => {
                check_version_name(name)?;
                let v = self
                    .versions
                    .get_mut(id)
                    .ok_or_else(|| bad("unknown version"))?;
                v.name.clone_from(name);
                edits.insert(format!("v:{id}:name"), Some(json_str(name)));
            }
            ManuscriptOp::SetThesis { details, before } => {
                details.check()?;
                let mut changed = Edits::new();
                details.changes(before.as_deref().unwrap_or(&self.thesis), &mut changed);
                self.thesis.apply(&changed);
                edits.extend(changed);
            }
            ManuscriptOp::SetPart { id, part } => {
                let role = check_part(part)?;
                self.section(id)?.part = role;
                edits.insert(format!("s:{id}:part"), part_value(role));
            }
            ManuscriptOp::RemoveVersion { id } => {
                remove_item(
                    Model::NAME,
                    (&mut self.versions, &mut self.versions_gone),
                    edits,
                    ("v", id, "version"),
                    &["name", "at", "body", "words", "bytes"],
                )?;
            }
        }
        Ok(())
    }
}

impl KeyedNote for Model {
    type Op = ManuscriptOp;
    const KIND: NoteKind = NoteKind::Manuscript;
    const NAME: &'static str = "manuscript";
    const MAX_OPS: usize = MAX_MANUSCRIPT_OPS;

    fn from_elements(elements: &[(String, String)]) -> Self {
        Model::read(elements)
    }

    fn wanted(key: &str) -> bool {
        wanted(key)
    }

    fn check(&mut self, op: &ManuscriptOp, edits: &mut Edits) -> Result<()> {
        self.apply(op, edits)
    }
}

/// The lines of `text`, each with whether it is prose: outside a code,
/// formula or math block and not one of the block's own fences (see
/// `crate::fences`).
fn prose_lines(text: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut fences = Fences::default();
    text.split_inclusive('\n')
        .map(move |line| (line, fences.prose(line)))
}

/// Whether `c` is in a script written without spaces between words: the
/// CJK ideographs (with their extensions and compatibility forms) and the
/// kana, halfwidth katakana included. Hangul is left out: Korean puts
/// spaces between words.
pub(crate) fn spaceless(c: char) -> bool {
    matches!(
        c,
        '\u{3040}'..='\u{30FF}'
            | '\u{FF65}'..='\u{FF9F}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{3134F}'
    )
}

/// Whether `c`, in a script without spaces, counts as a word of its own,
/// as word processors count Chinese and Japanese: its letters do, its
/// marks do not. The middle dots (`・`, `･`) are punctuation, and the
/// voicing marks (`゛`, `ﾞ`, `ﾟ`) go with the kana before them.
fn counts_alone(c: char) -> bool {
    spaceless(c) && c.is_alphanumeric() && !matches!(c, '\u{FF9E}' | '\u{FF9F}')
}

/// The words of one run of non-blank characters `run`, which starts at
/// byte `from` of the text, each passed to `word` as its byte range: each
/// CJK character on its own, plus each stretch between them that holds a
/// letter or digit ("我爱Rust" is three words; "#" and "**" are none). A
/// CJK mark is no word and starts no stretch.
fn run_words(run: &str, from: usize, word: &mut impl FnMut(Range<usize>)) {
    let mut stretch = 0;
    let mut letters = false;
    for (at, c) in run.char_indices() {
        if spaceless(c) {
            if counts_alone(c) {
                if letters {
                    word(from + stretch..from + at);
                }
                let end = at + c.len_utf8();
                word(from + at..from + end);
                (stretch, letters) = (end, false);
            }
        } else if c.is_alphanumeric() {
            letters = true;
        }
    }
    if letters {
        word(from + stretch..from + run.len());
    }
}

/// Every word of a note's Quarkdown text, as a writer counts them for a
/// goal, passed in order to `word` as its byte range: every run of
/// non-blank characters holding a letter or digit, outside code, formula
/// and math blocks, with each Chinese or Japanese character counted as
/// one word (the unit the zh-CN screen calls 字). Marks alone ("#", "-",
/// "**") are not words, and a heading's words count like any other.
fn each_word(text: &str, mut word: impl FnMut(Range<usize>)) {
    let mut at = 0;
    for (line, prose) in prose_lines(text) {
        if prose {
            let mut run: Option<usize> = None;
            let ends = std::iter::once((line.len(), ' '));
            for (i, c) in line.char_indices().chain(ends) {
                if c.is_whitespace() {
                    if let Some(start) = run.take() {
                        run_words(&line[start..i], at + start, &mut word);
                    }
                } else if run.is_none() {
                    run = Some(i);
                }
            }
        }
        at += line.len();
    }
}

/// How many words a note's text holds (see [`each_word`]).
pub fn word_count(text: &str) -> u64 {
    let mut n = 0u64;
    each_word(text, |_| n += 1);
    n
}

/// The words of a text as [`word_count`] counts them, each as its byte
/// range, in order: what a comparison needs to tell which words a change
/// touched.
pub(crate) fn word_spans(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    each_word(text, |w| out.push(w));
    out
}

/// `text` with every ATX heading outside code and math blocks moved
/// `by` levels deeper, no deeper than `######`: a chapter's "# Title" at
/// level 2 becomes "## Title". Up to three spaces before the marks stay,
/// as Markdown allows them; nothing else changes. Setext headings (a line
/// underlined with `===` or `---`) keep their level: the editor writes ATX
/// headings, and an underline alone can't tell a heading from a rule.
fn deepen_headings(text: &str, by: usize) -> String {
    if by == 0 {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + 64);
    for (line, prose) in prose_lines(text) {
        let indent = line.len() - line.trim_start_matches(' ').len();
        let rest = &line[indent..];
        let marks = rest.bytes().take_while(|b| *b == b'#').count();
        let heading = prose
            && indent <= 3
            && (1..=MAX_HEADING).contains(&marks)
            && rest[marks..]
                .chars()
                .next()
                .is_none_or(|c| c == ' ' || c == '\t' || c == '\n' || c == '\r');
        if heading {
            out.push_str(&line[..indent]);
            out.push_str(&"#".repeat((marks + by).min(MAX_HEADING)));
            out.push_str(&rest[marks..]);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// A manuscript's title, excerpt and search text, for the note list and
/// the search index: its name and nothing else. The sections' words are
/// searchable where they live, in their own notes, and the excerpt stays
/// empty rather than show chapter names that go stale when a note is
/// renamed.
pub(crate) fn manuscript_summary(elements: &[(String, String)]) -> (String, String, String) {
    let title = Model::read(elements).title.trim().to_owned();
    let shown: String = title.chars().take(80).collect();
    (shown, String::new(), SearchText::new(title).finish())
}

/// What a manuscript note itself holds, as "O que o servidor vê" shows it:
/// its name, its word goal, then one line per section in reading order,
/// indented two spaces per level below a chapter, with the id of the note
/// it is and its goal. Ids and numbers only: the chapters' titles and
/// text live in their own notes, which travel apart. Then each version,
/// newest first, by name and with the text it keeps: that text does
/// travel inside the manuscript.
pub(crate) fn manuscript_outline(elements: &[(String, String)]) -> String {
    // Writing into a String can't fail, so `write!`'s result is dropped.
    use std::fmt::Write as _;
    let m = Model::read(elements);
    let mut out = m.title.trim().to_owned();
    if m.goal > 0 {
        let _ = write!(out, "\n{}", m.goal);
    }
    for (_, s) in m.in_order() {
        out.push('\n');
        out.push_str(&"  ".repeat(usize::from(s.depth - 1)));
        out.push_str(&s.note);
        if s.goal > 0 {
            let _ = write!(out, " · {}", s.goal);
        }
    }
    for v in m.versions_newest_first() {
        let key = format!("v:{}:body", v.id);
        let body: String = elements
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, json)| serde_json::from_str(json).ok())
            .unwrap_or_default();
        let _ = write!(out, "\n\n{}\n{}", v.name.trim(), body.trim_end());
    }
    out
}

/// The paragraphs of a Quarkdown text, as a comparison lines them up:
/// runs of lines between blank ones, each without the line breaks at its
/// end. A code, formula or math block stays one with the text around it
/// even with blank lines inside.
fn paragraphs(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut at): (Option<usize>, usize) = (None, 0);
    for (line, prose) in prose_lines(text) {
        let blank = line.trim().is_empty();
        if blank && prose {
            if let Some(from) = start.take() {
                out.push(text[from..at].trim_end());
            }
        } else if start.is_none() && !blank {
            start = Some(at);
        }
        at += line.len();
    }
    if let Some(from) = start {
        out.push(text[from..].trim_end());
    }
    out
}

impl Workspace {
    /// How note `note` stands as a section, with its title and text when
    /// it can be read. When `hold`, a sensitive note is `Held` (its title,
    /// no text), phase 20, 8b2b: while the drawer is closed, or for an
    /// export the person did not ask to carry sensitive notes.
    pub(crate) fn section_note_as(
        &mut self,
        note: &str,
        hold: bool,
    ) -> (SectionState, String, Option<String>) {
        let Ok(row) = self.store.note(note) else {
            return (SectionState::Missing, String::new(), None);
        };
        // The trash and the kind come first: a trashed or non-text note
        // gives no text either way, and reads as what it is, so an export
        // counts it as skipped (opening the drawer would not bring it in)
        // and the editor keeps it from opening as a held chapter.
        if row.trashed_at.is_some() {
            return (SectionState::Trashed, row.title, None);
        }
        if row.kind != NoteKind::Doc {
            return (SectionState::NotText, row.title, None);
        }
        if hold && row.guarded {
            return (SectionState::Held, row.title, None);
        }
        match self.doc(note) {
            // Links read as the titles they point to, so an export never
            // shows a note's id (see `crate::links`).
            Ok(doc) => {
                let text = doc.text();
                (
                    SectionState::Ready,
                    row.title,
                    Some(self.titled_links(text)),
                )
            }
            Err(_) => (SectionState::Missing, row.title, None),
        }
    }

    /// A manuscript note as the editor shows it: its name, its goal and
    /// its sections in order, each with its note's title, words and state.
    pub fn manuscript_read(&mut self, id: &str) -> Result<ManuscriptView> {
        self.manuscript_read_as(id, false)
    }

    /// [`Self::manuscript_read`], with each sensitive section held (its
    /// title, no words) when `hold`: the drawer is closed (phase 20, 8b2b).
    /// The total leaves their words out too, so it says nothing of them.
    pub fn manuscript_read_as(&mut self, id: &str, hold: bool) -> Result<ManuscriptView> {
        let model = self.read_keyed::<Model>(id)?;
        let mut words = 0;
        let mut sections = Vec::with_capacity(model.sections.len());
        for (sid, s) in model.in_order() {
            let (state, title, text) = self.section_note_as(&s.note, hold);
            let guarded = self.store.note(&s.note).is_ok_and(|n| n.guarded);
            let count = text.as_deref().map_or(0, word_count);
            words += count;
            sections.push(ManuscriptSection {
                id: sid,
                note: s.note.clone(),
                depth: s.depth,
                goal: s.goal,
                title,
                words: count,
                state,
                part: s.part.code(),
                guarded,
            });
        }
        Ok(ManuscriptView {
            versions: model.versions_newest_first(),
            title: model.title,
            goal: model.goal,
            words,
            sections,
            thesis: model.thesis,
        })
    }

    /// Manuscript `id`'s title, thesis details and sections in order, as
    /// (note, level, part), for the thesis PDF (see `crate::thesis`).
    pub(crate) fn manuscript_parts(
        &mut self,
        id: &str,
    ) -> Result<(String, ThesisDetails, SectionOrder)> {
        let model = self.read_keyed::<Model>(id)?;
        let order = model
            .in_order()
            .into_iter()
            .map(|(_, s)| (s.note.clone(), s.depth, s.part))
            .collect();
        Ok((model.title, model.thesis, order))
    }

    /// Refuses `ops` when one adds a section for a note that is not a text
    /// note outside the trash (so never for the manuscript itself).
    fn check_section_notes(&mut self, ops: &[ManuscriptOp]) -> Result<()> {
        for op in ops {
            if let ManuscriptOp::AddSection { note, .. } = op {
                let text = self
                    .store
                    .note(note)
                    .ok()
                    .filter(|n| n.kind == NoteKind::Doc && n.trashed_at.is_none());
                if text.is_none() {
                    return Err(bad("not a text note"));
                }
            }
        }
        Ok(())
    }

    /// Checks `ops` in order against the manuscript and saves them all as
    /// one change, or none of them. A section may only be added for a
    /// text note not in the trash.
    /// A version is kept only through [`Self::manuscript_save_version`],
    /// which puts the text together itself. A change to the versions
    /// (renamed, deleted) counts as done once stored, like a version kept:
    /// a title that could not be remade stays owed. A deleted version's
    /// text then leaves the manuscript's history (see
    /// [`Self::forget_deleted_versions`]).
    pub fn manuscript_apply(&mut self, id: &str, ops: &[ManuscriptOp]) -> Result<NoteSummary> {
        if ops
            .iter()
            .any(|op| matches!(op, ManuscriptOp::SaveVersion { .. }))
        {
            return Err(bad("a version is kept only from the manuscript itself"));
        }
        self.check_section_notes(ops)?;
        let removes = ops
            .iter()
            .any(|op| matches!(op, ManuscriptOp::RemoveVersion { .. }));
        let renames = ops
            .iter()
            .any(|op| matches!(op, ManuscriptOp::RenameVersion { .. }));
        if !removes && !renames {
            return self.apply_keyed::<Model>(id, ops);
        }
        let before = self.store.note(id)?.into();
        // A deletion owes, in its own transaction, the scrub of this
        // device's history and (for a manuscript of ours that syncs) the
        // fold of the server's: a crash right after it never leaves the
        // deleted text with nothing asking to forget it.
        let fold = removes && self.server_history_ours(id)?;
        let owe = |st: &qn_store::Store| -> qn_store::Result<()> {
            if removes {
                crate::history::owe_scrubs(st, [id])?;
                if fold {
                    crate::history::owe_folds(st, [id])?;
                }
            }
            Ok(())
        };
        let made = self.apply_keyed_kept_with::<Model>(id, ops, Some(&owe))?;
        if removes {
            self.forget_deleted_versions(id);
        }
        Ok(made.unwrap_or_else(|| self.summary_after_kept(id, before)))
    }

    /// After a version is deleted (its scrub already owed, see
    /// [`Self::manuscript_apply`]): manuscript `id`'s history here
    /// forgets its text now, and the debt is paid. The deletion is stored
    /// already, so a failure here is not the person's to see: the debt
    /// stays and a later pass pays it. The server's copy, for a manuscript
    /// of ours that syncs, is folded at the next sync (the fold owed with
    /// the deletion).
    fn forget_deleted_versions(&mut self, id: &str) {
        let paid = self.scrub_note_history(id, false).and_then(|()| {
            Ok(self
                .store
                .transaction(|st| crate::history::scrubs_paid(st, [id]))?)
        });
        if let Err(e) = paid {
            eprintln!("could not forget a deleted manuscript version yet, will try again: {e}");
        }
    }

    /// Keeps the text manuscript `id` puts together now (what "Exportar
    /// .md" would write) as version `version`, named `name` and dated now.
    /// Says how many sections the version left out, their notes unread.
    pub fn manuscript_save_version(
        &mut self,
        id: &str,
        version: &str,
        name: &str,
    ) -> Result<VersionSaved> {
        // A version keeps the whole text, sensitive sections too: it stays
        // in the vault, inside the manuscript note. So the manuscript takes
        // the mark of each sensitive section it copies (see below), as a
        // translation does: otherwise its search text, its sync copy and
        // its exports would carry their words unguarded.
        let export = self.manuscript_export(id)?;
        let guarded = self.manuscript_guarded_sections(id)?;
        let name = name.trim();
        // The limits a version is held to are checked first, so a refusal
        // names the one passed; the check is made again with the change.
        self.read_keyed::<Model>(id)?
            .check_new_version(version, name, &export.text)?;
        check_sync_room(self.doc(id)?.export_all()?.len(), &export.text)?;
        let before = self.store.note(id)?.into();
        let op = ManuscriptOp::SaveVersion {
            id: version.to_owned(),
            name: name.to_owned(),
            at: crate::now_ms(),
            body: export.text,
        };
        // The marks go first: a version kept unmarked for a moment would
        // already be in the search text and on its way to sync. Each
        // chapter passes on its own mark as it stands (`mark_like`): one
        // marked itself marks the manuscript even when a marked folder
        // guards both, so taking that folder's mark off leaves the copy
        // guarded as the chapter stays.
        for note in &guarded {
            self.mark_like(note, id)?;
        }
        // Kept once stored: a title that could not be remade stays owed,
        // and the version is reported kept, since it is.
        let made = self.apply_keyed_kept::<Model>(id, std::slice::from_ref(&op))?;
        let summary = made.unwrap_or_else(|| self.summary_after_kept(id, before));
        Ok(VersionSaved {
            summary,
            skipped: export.skipped,
        })
    }

    /// The text version `version` of manuscript `model` (note `id`) keeps.
    fn version_body(&mut self, id: &str, model: &Model, version: &str) -> Result<String> {
        if !model.versions.contains_key(version) {
            return Err(bad("unknown version"));
        }
        self.doc(id)?
            .canvas_element(&format!("v:{version}:body"))
            .and_then(|json| serde_json::from_str(&json).ok())
            .ok_or_else(|| bad("version text unreadable"))
    }

    /// Two texts of manuscript `id` compared, paragraph by paragraph and,
    /// inside a paragraph rewritten, word by word: version `before` with
    /// version `after`, either one `None` for the text the sections make
    /// now (see [`crate::compare`]).
    pub fn manuscript_compare(
        &mut self,
        id: &str,
        before: Option<&str>,
        after: Option<&str>,
    ) -> Result<Comparison> {
        self.manuscript_compare_as(id, before, after, false)
    }

    /// [`Self::manuscript_compare`], with the sensitive sections left out
    /// of the text the sections make now when `hold`: the drawer is closed
    /// (phase 20, 8b2b).
    pub fn manuscript_compare_as(
        &mut self,
        id: &str,
        before: Option<&str>,
        after: Option<&str>,
        hold: bool,
    ) -> Result<Comparison> {
        let model = self.read_keyed::<Model>(id)?;
        let mut side = |v: Option<&str>| match v {
            Some(v) => self.version_body(id, &model, v),
            None => Ok(self.manuscript_export_as(id, !hold)?.text),
        };
        let (a, b) = (side(before)?, side(after)?);
        Ok(crate::compare::compare(
            &paragraphs(&a),
            &paragraphs(&b),
            word_spans,
        ))
    }

    /// Version `version` of manuscript `id` for export: named after the
    /// manuscript and the version ("Tese - Antes da qualificação"), with
    /// the text it keeps; no section is left out of a version's export.
    pub fn manuscript_export_version(
        &mut self,
        id: &str,
        version: &str,
    ) -> Result<ManuscriptExport> {
        let model = self.read_keyed::<Model>(id)?;
        let text = self.version_body(id, &model, version)?;
        let name = model.versions[version].name.trim();
        let title = match model.title.trim() {
            "" => name.to_owned(),
            whole => format!("{whole} - {name}"),
        };
        Ok(ManuscriptExport {
            title,
            text,
            skipped: 0,
            left_out: 0,
        })
    }

    /// Writes a new chapter for manuscript `id`: a text note in the
    /// manuscript's folder that starts with "# `title`", linked as section
    /// `section` at level `depth` after the last section the vault holds
    /// at that moment (not the last one a screen saw: a move stored in
    /// between could put it elsewhere). Everything that could refuse the
    /// section is checked before the note is made. The link counts once it
    /// is stored, even if the manuscript's summary could not be remade
    /// then (it stays owed); should it not be stored, the new note goes to
    /// the trash, or, when even that fails, the error names it so it is
    /// never left loose unseen. Gives the new note, for the editor to open.
    pub fn manuscript_add_chapter(
        &mut self,
        id: &str,
        section: &str,
        title: &str,
        depth: u8,
    ) -> Result<NoteSummary> {
        check_label(Model::NAME, title, MAX_MANUSCRIPT_TITLE, "chapter title")?;
        self.ensure_writable(id)?;
        let mut model = self.read_keyed::<Model>(id)?;
        let after = model.order().last().map(|(last, _)| last.clone());
        // A trial run on the manuscript as it is: a placeholder stands for
        // the note's id, which only exists once the note is made.
        let trial = |note: &str| ManuscriptOp::AddSection {
            id: section.to_owned(),
            note: note.to_owned(),
            after: after.clone(),
            depth,
        };
        model.apply(&trial("pending"), &mut Edits::new())?;
        let folder = self.store.note(id)?.folder_id;
        let chapter = self.create_note(folder.as_deref(), NoteKind::Doc)?;
        let heading = format!("# {}\n\n", title.trim());
        // On failure, the error with the note as last known (titled once
        // its heading is written), to name it should it stay in the folder.
        let linked = match self.set_note_text(&chapter.id, &heading) {
            Ok(made) => {
                let ops = [trial(&chapter.id)];
                self.check_section_notes(&ops)
                    .and_then(|()| self.apply_keyed_kept::<Model>(id, &ops))
                    .map_err(|e| (e, made.clone()))
                    .map(|_| made)
            }
            // The text may be stored even so (only the summary failed),
            // but the note's title as last known is still empty: name it
            // by the title asked for, so the person can find it.
            Err(e) => Err((
                e,
                NoteSummary {
                    title: title.trim().to_owned(),
                    ..chapter
                },
            )),
        };
        linked.map_err(|(e, note)| {
            if self.trashed_everywhere(&note.id) {
                return e;
            }
            // Neither the manifest nor the undo here took the trash: the
            // note sits in this device's trash, and the next projection of
            // the manifest brings it back to the folder. Said so, not
            // named as plainly in the folder.
            let trashed_here = self
                .store
                .note(&note.id)
                .is_ok_and(|r| r.trashed_at.is_some());
            CoreError::ChapterLeft {
                cause: Box::new(e),
                left: LeftNote::from(&note),
                trashed_here,
            }
        })
    }

    /// Manuscript `id` put together as one Quarkdown text for export: each
    /// readable section's note in order, its headings moved one level
    /// deeper per level of the section (a level-2 section's "# Title"
    /// becomes "## Title"), with a blank line between sections. A section
    /// whose note cannot be read is left out and counted.
    pub fn manuscript_export(&mut self, id: &str) -> Result<ManuscriptExport> {
        self.manuscript_export_as(id, true)
    }

    /// [`Self::manuscript_export`], with the sensitive sections left out
    /// and counted unless `guarded`: the person asked for them (phase 20,
    /// 8b2b). A file leaves the vault for good, so they go in only then.
    pub fn manuscript_export_as(&mut self, id: &str, guarded: bool) -> Result<ManuscriptExport> {
        let model = self.read_keyed::<Model>(id)?;
        let mut text = String::new();
        let mut skipped = 0;
        let mut left_out = 0;
        for (_, s) in model.in_order() {
            let (state, _, body) = self.section_note_as(&s.note, !guarded);
            let Some(body) = body else {
                if state == SectionState::Held {
                    left_out += 1;
                } else {
                    skipped += 1;
                }
                continue;
            };
            let part = deepen_headings(body.trim_end(), usize::from(s.depth - 1));
            if part.trim().is_empty() {
                continue;
            }
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(&part);
        }
        if !text.is_empty() {
            text.push('\n');
        }
        Ok(ManuscriptExport {
            title: model.title,
            text,
            skipped,
            left_out,
        })
    }

    /// Whether a note that is, or ever was, a section of manuscript `id`
    /// is guarded now (phase 20, 8b2b). A saved version keeps the text its
    /// sections had when it was kept, and a section taken out keeps its
    /// note in the map (only its tombstone is written), so this covers
    /// every note a version can hold words of, one marked after the
    /// version was kept included. A note deleted for good, or one that
    /// cannot be read, counts as guarded (phase 20, 8b2b3): whether it was
    /// marked can no longer be told, and a version may still hold its
    /// words, like a letter from someone who moved away.
    pub fn manuscript_chapters_guarded(&mut self, id: &str) -> Result<bool> {
        self.ensure_kind(id, Model::KIND)?;
        // Read without keeping it open: an export asks this of every
        // manuscript in the vault.
        let notes = self.peek_doc(id, |d| {
            d.canvas_elements_where(|k| k.starts_with("s:") && k.ends_with(":note"))
        })?;
        Ok(notes.iter().any(|(_, json)| {
            serde_json::from_str::<String>(json)
                .is_ok_and(|note| self.note_guarded_or_gone(&note).unwrap_or(true))
        }))
    }

    /// The notes of manuscript `id`'s sections that are sensitive now and
    /// whose text goes into what is made from it, in reading order (phase
    /// 20, 8b2b). A section gone, in the trash or not a text note adds no
    /// text, so it is not one.
    pub fn manuscript_guarded_sections(&mut self, id: &str) -> Result<Vec<String>> {
        let model = self.read_keyed::<Model>(id)?;
        let mut out = Vec::new();
        for (_, s) in model.in_order() {
            // Only a section whose text goes in: a text note out of the trash.
            let copied = self
                .store
                .note(&s.note)
                .is_ok_and(|n| n.guarded && n.trashed_at.is_none() && n.kind == NoteKind::Doc);
            if copied {
                out.push(s.note.clone());
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyed::{built, elements, stored};

    /// Adds section `id` for note `note` after `after`, as a chapter.
    fn add(id: &str, note: &str, after: Option<&str>) -> ManuscriptOp {
        ManuscriptOp::AddSection {
            id: id.into(),
            note: note.into(),
            after: after.map(Into::into),
            depth: 1,
        }
    }

    /// The ids of the live sections, in order.
    fn ids(m: &Model) -> Vec<String> {
        m.in_order().into_iter().map(|(id, _)| id).collect()
    }

    #[test]
    fn sections_keep_their_order_and_read_back_the_same() {
        let (m, edits) = built::<Model>(&[
            add("a", "n1", None),
            add("b", "n2", Some("a")),
            add("c", "n3", None),
            ManuscriptOp::SetDepth {
                id: "b".into(),
                depth: 2,
            },
            ManuscriptOp::SetSectionGoal {
                id: "b".into(),
                words: 3000,
            },
            ManuscriptOp::SetGoal { words: 80_000 },
            ManuscriptOp::SetTitle {
                title: "Tese".into(),
            },
            ManuscriptOp::MoveSection {
                id: "c".into(),
                after: Some("b".into()),
            },
        ])
        .unwrap();
        assert_eq!(ids(&m), ["a", "b", "c"]);
        let again = Model::read(&stored(&edits));
        assert_eq!(ids(&again), ["a", "b", "c"]);
        assert_eq!((again.title.as_str(), again.goal), ("Tese", 80_000));
        let b = &again.sections["b"];
        assert_eq!((b.note.as_str(), b.depth, b.goal), ("n2", 2, 3000));
    }

    #[test]
    fn a_thesis_change_writes_only_what_the_dialog_changed() {
        let opened = ThesisDetails {
            author: "Ana".into(),
            city: "Recife".into(),
            ..ThesisDetails::default()
        };
        // Another device set the city meanwhile; this dialog, opened
        // before, changed only the author.
        let (m, edits) = built::<Model>(&[
            ManuscriptOp::SetThesis {
                details: Box::new(opened.clone()),
                before: None,
            },
            ManuscriptOp::SetThesis {
                details: Box::new(ThesisDetails {
                    city: "Natal".into(),
                    ..opened.clone()
                }),
                before: None,
            },
            ManuscriptOp::SetThesis {
                details: Box::new(ThesisDetails {
                    author: "Ana Lima".into(),
                    ..opened.clone()
                }),
                before: Some(Box::new(opened)),
            },
        ])
        .unwrap();
        assert_eq!(
            (m.thesis.author.as_str(), m.thesis.city.as_str()),
            ("Ana Lima", "Natal")
        );
        let again = Model::read(&stored(&edits));
        assert_eq!(again.thesis.city, "Natal");
    }

    #[test]
    fn a_goal_of_zero_takes_the_goal_away() {
        let (_, edits) = built::<Model>(&[
            add("a", "n1", None),
            ManuscriptOp::SetSectionGoal {
                id: "a".into(),
                words: 0,
            },
            ManuscriptOp::SetGoal { words: 0 },
        ])
        .unwrap();
        assert_eq!(edits["goal"], None);
        assert_eq!(edits["s:a:goal"], None);
    }

    #[test]
    fn bad_changes_are_refused() {
        let base = [add("a", "n1", None)];
        let refused = |op: ManuscriptOp| {
            let mut ops = base.to_vec();
            ops.push(op);
            built::<Model>(&ops).unwrap_err().to_string()
        };
        assert!(refused(add("a", "n2", None)).contains("already used"));
        assert!(refused(add("b", "n1", None)).contains("already in the manuscript"));
        assert!(refused(add("b", "n:2", None)).contains("bad note id"));
        assert!(refused(add("B", "n2", None)).contains("malformed id"));
        assert!(refused(add("b", "n2", Some("zz"))).contains("unknown place"));
        assert!(
            refused(ManuscriptOp::SetDepth {
                id: "a".into(),
                depth: 4
            })
            .contains("level")
        );
        assert!(
            refused(ManuscriptOp::SetDepth {
                id: "a".into(),
                depth: 0
            })
            .contains("level")
        );
        assert!(
            refused(ManuscriptOp::SetGoal {
                words: MAX_WORD_GOAL + 1
            })
            .contains("goal")
        );
        assert!(
            refused(ManuscriptOp::MoveSection {
                id: "a".into(),
                after: Some("a".into())
            })
            .contains("follow itself")
        );
        assert!(
            refused(ManuscriptOp::SetTitle {
                title: "a\nb".into()
            })
            .contains("line break")
        );
        assert!(refused(ManuscriptOp::RemoveSection { id: "x".into() }).contains("unknown"));
    }

    #[test]
    fn a_removed_section_stays_removed_and_the_cap_holds() {
        let (m, edits) = built::<Model>(&[
            add("a", "n1", None),
            ManuscriptOp::RemoveSection { id: "a".into() },
        ])
        .unwrap();
        assert!(ids(&m).is_empty());
        // Its note may come back as a new section, under a new id only.
        let mut again = Model::read(&stored(&edits));
        let mut more = Edits::new();
        assert!(again.apply(&add("a", "n1", None), &mut more).is_err());
        again.apply(&add("b", "n1", None), &mut more).unwrap();
        // A full manuscript takes no more sections.
        let mut ops: Vec<ManuscriptOp> = (0..MAX_MANUSCRIPT_SECTIONS)
            .map(|i| add(&format!("s{i}"), &format!("n{i}"), None))
            .collect();
        built::<Model>(&ops).unwrap();
        ops.push(add("x", "nx", None));
        assert!(
            built::<Model>(&ops)
                .unwrap_err()
                .to_string()
                .contains("too many")
        );
    }

    #[test]
    fn a_damaged_or_newer_manuscript_still_opens() {
        let m = Model::read(&elements(&[
            ("title", "\"Tese\""),
            ("goal", "\"muitas\""),
            ("s:a:note", "\"n1\""),
            ("s:a:rank", "\"V\""),
            ("s:a:depth", "9"),
            ("s:a:goal", "-3"),
            ("s:b:note", "\"n2\""),
            ("s:c:rank", "\"W\""),
            ("s:d:note", "\"n:4\""),
            ("s:d:rank", "\"X\""),
            ("s:e:note", "\"n5\""),
            ("s:e:rank", "\"Y\""),
            ("s:e:gone", "true"),
            ("s:f:note", "{broken"),
        ]));
        assert_eq!(m.goal, 0);
        assert_eq!(ids(&m), ["a"]);
        let a = &m.sections["a"];
        assert_eq!((a.depth, a.goal), (1, 0));
        assert!(m.gone.contains("e"));
    }

    #[test]
    fn words_are_counted_outside_code_and_math() {
        let text = "# Introdução\n\nO sono **importa** - e muito.\n\n```rust\nlet x = 1;\n```\n\n$$\nx^2\n$$\n\n- item 2\n";
        // Introdução, O, sono, importa, e, muito., item, 2
        assert_eq!(word_count(text), 8);
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count("  ---  *** "), 0);
    }

    #[test]
    fn a_block_ends_only_at_its_own_fence() {
        // `$$` inside a tilde block is code: the heading under it stays a
        // code line, out of the count and of the deepening.
        let text = "~~~\n$$\n# sample\n~~~\nfim\n";
        assert_eq!(word_count(text), 1);
        assert_eq!(deepen_headings(text, 1), text);
        // A formula block, closed with or without an equation id.
        assert_eq!(word_count("$$$\nx^2\n$$$"), 0);
        assert_eq!(word_count("$$$\nx + y\n$$$ {#eq-soma}\ndepois\n"), 1);
    }

    #[test]
    fn chinese_and_japanese_count_one_word_per_character() {
        assert_eq!(word_count("我爱写作"), 4);
        assert_eq!(word_count("我爱Rust语言。"), 5);
        assert_eq!(word_count("ひらがな カタカナ"), 8);
        // Halfwidth katakana, as older Japanese systems wrote it.
        assert_eq!(word_count("ｶｷ"), 2);
        // Middle dots are punctuation; voicing marks go with their kana.
        assert_eq!(word_count("･ ・"), 0);
        assert_eq!(word_count("ｶﾞｷﾞ"), 2);
        assert_eq!(word_count("か゛"), 1);
        // Korean writes spaces between words: each run is one word.
        assert_eq!(word_count("한국어 문장"), 2);
        assert_eq!(word_count("# 第一章\n\n**重要**"), 5);
    }

    #[test]
    fn headings_move_deeper_outside_code_only() {
        let text = "# Métodos\n\nTexto #1\n## Coleta\n```\n# não é título\n```\n   ### Três espaços\n    # código\n#sem espaço\n###### Fundo\n#\n";
        let out = deepen_headings(text, 1);
        assert_eq!(
            out,
            "## Métodos\n\nTexto #1\n### Coleta\n```\n# não é título\n```\n   #### Três espaços\n    # código\n#sem espaço\n###### Fundo\n##\n"
        );
        assert_eq!(deepen_headings(text, 0), text);
        assert_eq!(deepen_headings("# A", 2), "### A");
    }

    #[test]
    fn the_outline_shows_what_the_note_itself_holds() {
        let (_, edits) = built::<Model>(&[
            ManuscriptOp::SetTitle {
                title: " Tese ".into(),
            },
            ManuscriptOp::SetGoal { words: 80_000 },
            add("a", "n1", None),
            ManuscriptOp::AddSection {
                id: "b".into(),
                note: "n2".into(),
                after: Some("a".into()),
                depth: 2,
            },
            ManuscriptOp::SetSectionGoal {
                id: "b".into(),
                words: 500,
            },
        ])
        .unwrap();
        assert_eq!(
            manuscript_outline(&stored(&edits)),
            "Tese\n80000\nn1\n  n2 · 500"
        );
        assert_eq!(manuscript_outline(&[]), "");
    }

    #[test]
    fn a_note_two_devices_added_at_once_shows_once() {
        // Both devices added note n1, each under its own section id.
        let (_, mut edits) =
            built::<Model>(&[add("a", "n0", None), add("x", "n1", Some("a"))]).unwrap();
        let (_, theirs) =
            built::<Model>(&[add("a", "n0", None), add("y", "n1", Some("a"))]).unwrap();
        edits.extend(theirs);
        let mut m = Model::read(&stored(&edits));
        // The lower id stays.
        let order: Vec<String> = m.order().into_iter().map(|(id, _)| id).collect();
        assert_eq!(order, ["a", "x"]);
        assert_eq!(m.shadowed.get("y").map(String::as_str), Some("n1"));
        // The hidden id is never reused, and the note can't come in again.
        let mut e = Edits::new();
        assert!(m.apply(&add("y", "n9", None), &mut e).is_err());
        assert!(m.apply(&add("z", "n1", None), &mut e).is_err());
        // Taking the note out takes its hidden repeat out too.
        let mut e = Edits::new();
        m.apply(&ManuscriptOp::RemoveSection { id: "x".into() }, &mut e)
            .unwrap();
        assert_eq!(e.get("s:y:gone"), Some(&Some("true".to_owned())));
        edits.extend(e);
        let after = Model::read(&stored(&edits));
        let left: Vec<String> = after.order().into_iter().map(|(id, _)| id).collect();
        assert_eq!(left, ["a"]);
        assert!(after.shadowed.is_empty());
    }

    #[test]
    fn a_repeat_stays_hidden_after_the_section_shown_moves() {
        // Note n1 came in twice at once, as x on one device and y on the
        // other, at the same place; b came after it on the first device.
        let (_, mut edits) = built::<Model>(&[
            add("a", "n0", None),
            add("x", "n1", Some("a")),
            add("b", "n2", Some("x")),
        ])
        .unwrap();
        let (_, theirs) =
            built::<Model>(&[add("a", "n0", None), add("y", "n1", Some("a"))]).unwrap();
        edits.extend(theirs);
        // x is shown and moves after b: only x's rank is written.
        let mut m = Model::read(&stored(&edits));
        let mut e = Edits::new();
        m.apply(
            &ManuscriptOp::MoveSection {
                id: "x".into(),
                after: Some("b".into()),
            },
            &mut e,
        )
        .unwrap();
        edits.extend(e);
        // Read again, x stays shown at its new place; y stays hidden.
        let after = Model::read(&stored(&edits));
        let order: Vec<String> = after.order().into_iter().map(|(id, _)| id).collect();
        assert_eq!(order, ["a", "b", "x"]);
        assert_eq!(after.shadowed.get("y").map(String::as_str), Some("n1"));
    }

    /// A vault with an empty manuscript; gives its id.
    fn vault_with_a_manuscript() -> (tempfile::TempDir, Workspace, String) {
        let (d, mut w) = crate::library::tests::ws();
        let id = w.create_note(None, NoteKind::Manuscript).unwrap().id;
        (d, w, id)
    }

    /// Three versions of `bytes` letters each, kept by device `peer` on its
    /// own copy of `base` (the manuscript's history before), as the change
    /// it sends. The letters vary, so nothing packs them smaller.
    fn versions_kept_apart(base: &[u8], peer: u64, bytes: usize) -> Vec<u8> {
        let device = crate::NoteDoc::new(peer).unwrap();
        device.import(base).unwrap();
        let before = device.version();
        let mut seed = peer;
        for n in 0..3 {
            let body: String = (0..bytes)
                .map(|_| {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    char::from(b'a' + (seed >> 59) as u8 % 26)
                })
                .collect();
            let v = format!("d{peer}n{n}");
            for (key, value) in [
                ("name", crate::keyed::json_str(&v)),
                ("at", "1000".to_string()),
                ("body", crate::keyed::json_str(&body)),
                ("words", "1".to_string()),
                ("bytes", bytes.to_string()),
            ] {
                device.canvas_put(&format!("v:{v}:{key}"), &value).unwrap();
            }
        }
        device.updates_since(&before).unwrap()
    }

    /// Two devices that each kept versions while apart, every one within
    /// the limits there, merge into a history larger than one update to the
    /// server. A move to a new server still sends the whole manuscript, in
    /// pieces the server takes, and every version comes back from them.
    #[test]
    fn versions_kept_apart_past_one_update_still_move_to_a_new_server() {
        let (_d, mut w, id) = vault_with_a_manuscript();
        let base = w.doc(&id).unwrap().export_all().unwrap();
        let bytes = MAX_VERSION_BYTES - 64 * 1024;
        for peer in [7, 8] {
            let change = versions_kept_apart(&base, peer, bytes);
            assert!(change.len() < MAX_MANUSCRIPT_HISTORY, "each alone fits");
            w.store.append_update(&id, &change, true, None).unwrap();
        }
        w.docs.remove(&id);
        let whole = w.doc(&id).unwrap().export_all().unwrap();
        assert!(
            whole.len() > MAX_MANUSCRIPT_HISTORY,
            "merged, past one update"
        );
        w.seed_sync().unwrap();
        let sent: Vec<Vec<u8>> = w
            .store
            .updates(&id)
            .unwrap()
            .into_iter()
            .filter(|u| !u.synced)
            .map(|u| u.data)
            .collect();
        assert!(sent.len() > 1);
        assert!(sent.iter().all(|u| u.len() <= MAX_MANUSCRIPT_HISTORY));
        // What a device joining the new server reads: those pieces alone.
        let joined = crate::NoteDoc::load(9, None, &sent).unwrap();
        assert_eq!(joined.version(), w.doc(&id).unwrap().version());
        assert_eq!(
            joined.canvas_elements(),
            w.doc(&id).unwrap().canvas_elements()
        );
        assert_eq!(w.manuscript_read(&id).unwrap().versions.len(), 6);
    }

    /// A manuscript whose one chapter holds a word that must not stay in
    /// any history once the version keeping it is deleted.
    fn manuscript_with_a_secret() -> (tempfile::TempDir, Workspace, String) {
        let (d, mut w, id) = vault_with_a_manuscript();
        let one = w.manuscript_add_chapter(&id, "a", "Um", 1).unwrap();
        w.set_note_text(&one.id, "# Um\n\nRASCUNHOSECRETO\n")
            .unwrap();
        (d, w, id)
    }

    #[test]
    fn a_chapter_stored_but_not_summarized_stays_linked() {
        let (_d, mut w, id) = vault_with_a_manuscript();
        // The manuscript's summary can't be remade right after the link.
        w.fail_summarize_of = Some(id.clone());
        let made = w.manuscript_add_chapter(&id, "c1", "Revisão", 1).unwrap();
        let v = w.manuscript_read(&id).unwrap();
        assert_eq!(v.sections[0].note, made.id);
        assert_eq!(v.sections[0].state, SectionState::Ready);
        assert!(w.trashed().unwrap().is_empty());
        assert!(w.summaries_owed.contains(&id));
    }

    /// Checks that `err` names a chapter's note left loose in the folder
    /// (not in the trash) under `title`.
    fn named_as_left(w: &Workspace, err: CoreError, title: &str) {
        let CoreError::ChapterLeft {
            left, trashed_here, ..
        } = err
        else {
            panic!("{err:?}");
        };
        assert_eq!(left.title, title);
        assert!(!trashed_here);
        assert!(w.store.note(&left.id).unwrap().trashed_at.is_none());
    }

    #[test]
    fn a_chapter_not_linked_goes_to_the_trash_or_is_named() {
        let (_d, mut w, id) = vault_with_a_manuscript();
        // The link can't be stored: the new note goes to the trash.
        w.fail_owed_writes = true;
        assert!(w.manuscript_add_chapter(&id, "c1", "Revisão", 1).is_err());
        assert_eq!(w.trashed().unwrap().len(), 1);
        // And when the trash fails too, the error names the note left.
        w.fail_trash = true;
        let err = w
            .manuscript_add_chapter(&id, "c2", "Métodos", 1)
            .unwrap_err();
        w.fail_owed_writes = false;
        named_as_left(&w, err, "Métodos");
        assert!(w.manuscript_read(&id).unwrap().sections.is_empty());
    }

    #[test]
    fn a_chapter_whose_trash_the_manifest_refused_is_named_as_left() {
        let (_d, mut w, id) = vault_with_a_manuscript();
        // The link fails; the manifest refuses the trash mark, so the row
        // goes back and the note, loose in the folder, is named.
        w.fail_owed_writes = true;
        w.fail_trash_mirror = 1;
        let err = w
            .manuscript_add_chapter(&id, "c1", "Revisão", 1)
            .unwrap_err();
        w.fail_owed_writes = false;
        assert_eq!(w.fail_trash_mirror, 0, "the manifest was asked");
        named_as_left(&w, err, "Revisão");
        assert!(w.trashed().unwrap().is_empty());
    }

    #[test]
    fn a_chapter_trashed_only_here_is_said_to_be_in_this_trash() {
        let (_d, mut w, id) = vault_with_a_manuscript();
        // The link fails; the manifest refuses the trash mark twice (the
        // trash and its retry), and the undo here fails between them.
        w.fail_owed_writes = true;
        w.fail_trash_mirror = 2;
        w.store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER keep_trash BEFORE UPDATE ON notes \
                 WHEN OLD.trashed_at IS NOT NULL AND NEW.trashed_at IS NULL \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        let err = w
            .manuscript_add_chapter(&id, "c1", "Revisão", 1)
            .unwrap_err();
        w.fail_owed_writes = false;
        assert_eq!(w.fail_trash_mirror, 0, "the retry was refused too");
        let CoreError::ChapterLeft {
            left, trashed_here, ..
        } = err
        else {
            panic!("{err:?}");
        };
        // Said to be in this device's trash, which it is, while the
        // manifest still has it in the folder.
        assert!(trashed_here);
        assert_eq!(left.title, "Revisão");
        assert!(w.store.note(&left.id).unwrap().trashed_at.is_some());
        let shared = w.manifest.notes();
        let shared = shared.iter().find(|n| n.id == left.id).unwrap();
        assert!(shared.trashed.is_none());
        // So the next projection brings it back, as the message warns.
        w.store
            .run_sql_for_tests("DROP TRIGGER keep_trash;")
            .unwrap();
        w.project_manifest().unwrap();
        assert!(w.store.note(&left.id).unwrap().trashed_at.is_none());
        assert!(w.manuscript_read(&id).unwrap().sections.is_empty());
    }

    #[test]
    fn a_chapter_whose_summary_failed_is_named_by_the_title_asked_for() {
        let (_d, mut w, id) = vault_with_a_manuscript();
        // The heading is written but its summary can't be remade, and the
        // trash fails too: the note left still carries the title asked for.
        w.fail_summarize = true;
        w.fail_trash = true;
        let err = w
            .manuscript_add_chapter(&id, "c1", "  Métodos ", 1)
            .unwrap_err();
        named_as_left(&w, err, "Métodos");
    }

    #[test]
    fn a_new_chapter_goes_after_the_last_section_stored() {
        let (_d, mut w, id) = vault_with_a_manuscript();
        w.manuscript_add_chapter(&id, "a", "Um", 1).unwrap();
        w.manuscript_add_chapter(&id, "b", "Dois", 1).unwrap();
        // A move stored after a screen saw [a, b]: b goes first.
        w.manuscript_apply(
            &id,
            &[ManuscriptOp::MoveSection {
                id: "b".into(),
                after: None,
            }],
        )
        .unwrap();
        w.manuscript_add_chapter(&id, "c", "Três", 1).unwrap();
        let v = w.manuscript_read(&id).unwrap();
        let order: Vec<&str> = v.sections.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(order, ["b", "a", "c"]);
    }

    /// Keeps `body` as version `id` named `name`, taken at `at`.
    fn keep(id: &str, name: &str, at: i64, body: &str) -> ManuscriptOp {
        ManuscriptOp::SaveVersion {
            id: id.into(),
            name: name.into(),
            at,
            body: body.into(),
        }
    }

    #[test]
    fn versions_are_kept_renamed_and_deleted_for_good() {
        let (m, edits) = built::<Model>(&[
            keep(
                "v1",
                "Antes da qualificação",
                1_000,
                "# Um\n\nTexto antigo.",
            ),
            keep(
                "v2",
                "Depois da revisão",
                2_000,
                "# Um\n\nTexto novo e maior.",
            ),
            ManuscriptOp::RenameVersion {
                id: "v1".into(),
                name: "Qualificação".into(),
            },
        ])
        .unwrap();
        let again = Model::read(&stored(&edits));
        let listed = again.versions_newest_first();
        let names: Vec<(&str, &str, i64, u64)> = listed
            .iter()
            .map(|v| (v.id.as_str(), v.name.as_str(), v.at, v.words))
            .collect();
        assert_eq!(
            names,
            [
                ("v2", "Depois da revisão", 2_000, 5),
                ("v1", "Qualificação", 1_000, 3),
            ]
        );
        assert_eq!(m.versions.len(), 2);
        // Deleted: its text and fields go, a tombstone stays, the id too.
        let mut m = again;
        let mut edits = Edits::new();
        m.apply(&ManuscriptOp::RemoveVersion { id: "v1".into() }, &mut edits)
            .unwrap();
        assert_eq!(edits["v:v1:body"], None);
        assert_eq!(edits["v:v1:gone"].as_deref(), Some("true"));
        let err = m.apply(&keep("v1", "De novo", 3_000, "x"), &mut Edits::new());
        assert!(matches!(err, Err(CoreError::Invalid(_))), "{err:?}");
        // A rename from another device after the delete brings nothing back.
        let late = elements(&[
            ("v:v1:name", "\"Tarde\""),
            ("v:v1:at", "1000"),
            ("v:v1:gone", "true"),
        ]);
        assert!(Model::read(&late).versions.is_empty());
    }

    #[test]
    fn a_version_is_refused_when_empty_too_large_or_past_the_caps() {
        let refused = |ops: &[ManuscriptOp]| match built::<Model>(ops) {
            Err(CoreError::ManuscriptVersion(why)) => Some(why),
            Err(e) => panic!("{e}"),
            Ok(_) => None,
        };
        assert_eq!(
            refused(&[keep("v", "Nome", 1, " \n ")]),
            Some(VersionRefusal::Empty)
        );
        let large = "a".repeat(MAX_VERSION_BYTES + 1);
        assert_eq!(
            refused(&[keep("v", "Nome", 1, &large)]),
            Some(VersionRefusal::TooLarge)
        );
        let full: Vec<ManuscriptOp> = (0..=MAX_MANUSCRIPT_VERSIONS)
            .map(|i| keep(&format!("v{i}"), "Nome", 1, "texto"))
            .collect();
        assert_eq!(refused(&full), Some(VersionRefusal::Full));
        let big = "a".repeat(MAX_VERSION_BYTES);
        let room: Vec<ManuscriptOp> = (0..=MAX_VERSIONS_BYTES / MAX_VERSION_BYTES)
            .map(|i| keep(&format!("v{i}"), "Nome", 1, &big))
            .collect();
        assert_eq!(refused(&room), Some(VersionRefusal::NoRoom));
        // A name must be on one line, not blank and not too long.
        for name in ["", "  ", "a\nb", &"n".repeat(MAX_VERSION_NAME + 1)] {
            let err = built::<Model>(&[keep("v", name, 1, "texto")]);
            assert!(matches!(err, Err(CoreError::Invalid(_))), "{name:?}");
        }
        let err = built::<Model>(&[ManuscriptOp::RenameVersion {
            id: "nada".into(),
            name: "Nome".into(),
        }]);
        assert!(matches!(err, Err(CoreError::Invalid(_))));
    }

    #[test]
    fn the_editor_cannot_send_a_version_text() {
        let sent = r#"{"op":"saveVersion","id":"v","name":"N","at":1,"body":"inventado"}"#;
        assert!(serde_json::from_str::<ManuscriptOp>(sent).is_err());
        let rename = r#"{"op":"renameVersion","id":"v","name":"N"}"#;
        assert!(serde_json::from_str::<ManuscriptOp>(rename).is_ok());
    }

    #[test]
    fn paragraphs_split_at_blank_lines_outside_code() {
        let text = "# Título\n\nUm\nparágrafo.\n\n\n```\ncódigo\n\nainda código\n```\n\nFim\n";
        assert_eq!(
            paragraphs(text),
            [
                "# Título",
                "Um\nparágrafo.",
                "```\ncódigo\n\nainda código\n```",
                "Fim"
            ]
        );
        assert!(paragraphs("\n \n").is_empty());
    }

    #[test]
    fn the_outline_shows_the_versions_and_their_text() {
        let (_, edits) = built::<Model>(&[
            ManuscriptOp::SetTitle {
                title: "Tese".into(),
            },
            keep("v1", "Primeira", 1, "Texto um\n"),
            keep("v2", "Segunda", 2, "Texto dois\n"),
        ])
        .unwrap();
        assert_eq!(
            manuscript_outline(&stored(&edits)),
            "Tese\n\nSegunda\nTexto dois\n\nPrimeira\nTexto um"
        );
        // Read for a save, the versions' text is left out.
        let kept = stored(&edits);
        let read: Vec<_> = kept.iter().filter(|(k, _)| wanted(k)).collect();
        assert!(read.iter().all(|(k, _)| !k.ends_with(":body")));
        assert_eq!(read.len(), kept.len() - 2);
    }

    #[test]
    fn a_version_keeps_the_text_of_its_day_and_compares_with_now() {
        let (_d, mut w, id) = vault_with_a_manuscript();
        let one = w.manuscript_add_chapter(&id, "a", "Introdução", 1).unwrap();
        w.set_note_text(&one.id, "# Introdução\n\nO estudo avaliou cem pacientes.\n")
            .unwrap();
        let saved = w
            .manuscript_save_version(&id, "v1", "  Qualificação ")
            .unwrap();
        assert_eq!(saved.skipped, 0);
        w.set_note_text(
            &one.id,
            "# Introdução\n\nO estudo avaliou duzentos pacientes.\n\nNovo parágrafo.\n",
        )
        .unwrap();
        let v = w.manuscript_read(&id).unwrap();
        assert_eq!(v.versions.len(), 1);
        assert_eq!(
            (v.versions[0].name.as_str(), v.versions[0].words),
            ("Qualificação", 6)
        );
        let c = w.manuscript_compare(&id, Some("v1"), None).unwrap();
        assert_eq!((c.added_words, c.removed_words), (3, 1));
        assert!(
            matches!(&c.paragraphs[0], crate::Paragraph::Same { text } if text == "# Introdução")
        );
        assert!(matches!(&c.paragraphs[1], crate::Paragraph::Changed { .. }));
        assert!(
            matches!(&c.paragraphs[2], crate::Paragraph::Added { text } if text == "Novo parágrafo.")
        );
        // The same text on both sides: nothing changed.
        let same = w.manuscript_compare(&id, Some("v1"), Some("v1")).unwrap();
        assert_eq!((same.added_words, same.removed_words), (0, 0));
        let out = w.manuscript_export_version(&id, "v1").unwrap();
        assert_eq!(out.title, "Qualificação");
        assert_eq!(
            out.text,
            "# Introdução\n\nO estudo avaliou cem pacientes.\n"
        );
        assert!(w.manuscript_compare(&id, Some("nada"), None).is_err());
        // The editor cannot hand the vault a version of its own.
        let forged = keep("v2", "Inventada", 1, "texto que nenhuma seção tem");
        assert!(w.manuscript_apply(&id, &[forged]).is_err());
    }

    #[test]
    fn a_manuscript_with_no_text_keeps_no_version() {
        let (_d, mut w, id) = vault_with_a_manuscript();
        let err = w.manuscript_save_version(&id, "v1", "Vazia").unwrap_err();
        assert!(
            matches!(err, CoreError::ManuscriptVersion(VersionRefusal::Empty)),
            "{err}"
        );
    }

    #[test]
    fn a_deleted_version_leaves_the_manuscript_history() {
        let (_d, mut w, id) = manuscript_with_a_secret();
        w.manuscript_save_version(&id, "v1", "Primeira").unwrap();
        let stored = crate::history::tests::stored_history;
        assert!(stored(&w, &id).contains("RASCUNHOSECRETO"));
        w.manuscript_apply(&id, &[ManuscriptOp::RemoveVersion { id: "v1".into() }])
            .unwrap();
        assert!(!stored(&w, &id).contains("RASCUNHOSECRETO"));
        assert!(
            !w.doc(&id)
                .unwrap()
                .history_json()
                .contains("RASCUNHOSECRETO")
        );
        assert!(w.manuscript_read(&id).unwrap().versions.is_empty());
        // Forgotten, so the debt the deletion owed is paid.
        assert!(w.store.meta(crate::history::NOTE_SCRUBS).unwrap().is_none());
    }

    #[test]
    fn a_version_change_stored_counts_as_done_when_the_title_fails() {
        let (_d, mut w, id) = manuscript_with_a_secret();
        // Kept: the title that could not be remade stays owed.
        w.fail_summarize_of = Some(id.clone());
        w.manuscript_save_version(&id, "v1", "Primeira").unwrap();
        assert!(w.summaries_owed.contains(&id));
        w.fail_summarize_of = Some(id.clone());
        let rename = ManuscriptOp::RenameVersion {
            id: "v1".into(),
            name: "Qualificação".into(),
        };
        w.manuscript_apply(&id, &[rename]).unwrap();
        assert_eq!(
            w.manuscript_read(&id).unwrap().versions[0].name,
            "Qualificação"
        );
        w.fail_summarize_of = Some(id.clone());
        w.manuscript_apply(&id, &[ManuscriptOp::RemoveVersion { id: "v1".into() }])
            .unwrap();
        assert!(w.manuscript_read(&id).unwrap().versions.is_empty());
        let stored = crate::history::tests::stored_history;
        assert!(!stored(&w, &id).contains("RASCUNHOSECRETO"));
        assert!(w.store.meta(crate::history::NOTE_SCRUBS).unwrap().is_none());
    }

    #[test]
    fn a_version_that_would_not_sync_whole_is_refused() {
        let room = MAX_MANUSCRIPT_HISTORY;
        // The body counts as kept: a JSON string, quotes and escapes in.
        assert!(check_sync_room(room - 12, "abcdefghij").is_ok());
        let err = check_sync_room(room - 11, "abcdefghij").unwrap_err();
        assert!(
            matches!(
                err,
                CoreError::ManuscriptVersion(VersionRefusal::NoSyncRoom)
            ),
            "{err}"
        );
        assert!(check_sync_room(room - 3, "\n").is_err());
    }

    #[test]
    fn versions_at_the_limits_still_sync_as_one_update() {
        let (_d, mut w, id) = vault_with_a_manuscript();
        // Lines of prose filling a version, each line break kept as an
        // escape: the room the versions take as the note keeps them.
        let line = "Uma frase de tese com palavras comuns e acentuação.\n";
        let body = line.repeat(MAX_VERSION_BYTES / line.len());
        let kept = MAX_VERSIONS_BYTES / MAX_VERSION_BYTES;
        for i in 0..kept {
            let history = w.doc(&id).unwrap().export_all().unwrap().len();
            check_sync_room(history, &body).unwrap();
            let v = keep(&format!("v{i}"), "Cheia", 1, &body);
            w.apply_keyed::<Model>(&id, &[v]).unwrap();
        }
        let history = w.doc(&id).unwrap().export_all().unwrap().len();
        assert!(history <= MAX_MANUSCRIPT_HISTORY, "{history}");
        const { assert!(MAX_MANUSCRIPT_HISTORY < qn_sync_proto::MAX_UPDATE) };
        // One more is refused for the room among versions, before the sync.
        let more = keep("mais", "Mais", 2, &body);
        let err = w.apply_keyed::<Model>(&id, &[more]).unwrap_err();
        assert!(
            matches!(err, CoreError::ManuscriptVersion(VersionRefusal::NoRoom)),
            "{err}"
        );
    }

    #[test]
    fn the_summary_names_only_the_manuscript() {
        let (_, edits) = built::<Model>(&[
            ManuscriptOp::SetTitle {
                title: "  Minha tese  ".into(),
            },
            add("a", "n1", None),
        ])
        .unwrap();
        let (title, excerpt, index) = manuscript_summary(&stored(&edits));
        assert_eq!((title.as_str(), excerpt.as_str()), ("Minha tese", ""));
        assert_eq!(index, "Minha tese");
    }
}
