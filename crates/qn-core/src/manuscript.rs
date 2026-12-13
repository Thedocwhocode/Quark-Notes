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
//! - `s:<id>:gone`: a section taken out of the manuscript for good.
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
//!
//! The manuscript stores only the order, the levels and the goals. What a
//! section says, its name (the note's title) and its word count are read
//! from the note itself, so they are always current and never copied.

use std::collections::{HashMap, HashSet};

use crate::LeftNote;
use crate::fences::Fences;
use crate::keyed::prelude::*;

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
}

/// A whole manuscript: its name, its goal and its sections in order, with
/// the words of the sections that can be read.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ManuscriptView {
    pub title: String,
    /// The words the whole should reach; 0 for no goal.
    pub goal: u32,
    /// The words of every section that can be read.
    pub words: u64,
    pub sections: Vec<ManuscriptSection>,
}

/// A manuscript put together for export: its name, for naming the file,
/// the text, and how many sections were left out because their note could
/// not be read.
#[derive(Clone, Debug, PartialEq)]
pub struct ManuscriptExport {
    pub title: String,
    pub text: String,
    pub skipped: usize,
}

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
}

impl Model {
    /// Reads a manuscript from its element map. A section is live once it
    /// has a valid note and rank and was not taken out. A level or goal
    /// that is malformed, or of a newer version, reads as a chapter with
    /// no goal, so the section still shows.
    fn read(elements: &[(String, String)]) -> Self {
        let mut m = Self::default();
        let mut items = Items::default();
        for (parts, value) in entries(elements) {
            match (parts.as_slice(), value) {
                (["title"], Value::String(s)) => m.title = s,
                (["goal"], v) => m.goal = read_goal(&v),
                (["s", id, field], value) if valid_id(id) => items.take(id, field, value),
                _ => {}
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
            let (note, rank) = (note.to_owned(), rank.clone());
            m.sections.insert(
                id.clone(),
                Section {
                    note,
                    rank,
                    depth,
                    goal,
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
fn spaceless(c: char) -> bool {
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

/// The words of one run of non-blank characters: each CJK character on
/// its own, plus each stretch between them that holds a letter or digit
/// ("我爱Rust" is three words; "#" and "**" are none). A CJK mark is no
/// word and starts no stretch.
fn token_words(token: &str) -> u64 {
    let mut words = 0u64;
    let mut stretch = false;
    for c in token.chars() {
        if spaceless(c) {
            if counts_alone(c) {
                words += 1 + u64::from(stretch);
                stretch = false;
            }
        } else if c.is_alphanumeric() {
            stretch = true;
        }
    }
    words + u64::from(stretch)
}

/// The words of a note's Quarkdown text, as a writer counts them for a
/// goal: every run of non-blank characters holding a letter or digit,
/// outside code, formula and math blocks, with each Chinese or Japanese
/// character counted as one word (the unit the zh-CN screen calls 字).
/// Marks alone ("#", "-", "**") are not words, and a heading's words
/// count like any other.
pub fn word_count(text: &str) -> u64 {
    prose_lines(text)
        .filter(|(_, prose)| *prose)
        .flat_map(|(line, _)| line.split_whitespace())
        .map(token_words)
        .sum()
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
/// text live in their own notes, which travel apart.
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
    out
}

impl Workspace {
    /// How note `note` stands as a section, with its title and text when
    /// it can be read.
    fn section_note(&mut self, note: &str) -> (SectionState, String, Option<String>) {
        let Ok(row) = self.store.note(note) else {
            return (SectionState::Missing, String::new(), None);
        };
        if row.trashed_at.is_some() {
            return (SectionState::Trashed, row.title, None);
        }
        if row.kind != NoteKind::Doc {
            return (SectionState::NotText, row.title, None);
        }
        match self.doc(note) {
            Ok(doc) => (SectionState::Ready, row.title, Some(doc.text())),
            Err(_) => (SectionState::Missing, row.title, None),
        }
    }

    /// A manuscript note as the editor shows it: its name, its goal and
    /// its sections in order, each with its note's title, words and state.
    pub fn manuscript_read(&mut self, id: &str) -> Result<ManuscriptView> {
        let model = self.read_keyed::<Model>(id)?;
        let mut words = 0;
        let mut sections = Vec::with_capacity(model.sections.len());
        for (sid, s) in model.in_order() {
            let (state, title, text) = self.section_note(&s.note);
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
            });
        }
        Ok(ManuscriptView {
            title: model.title,
            goal: model.goal,
            words,
            sections,
        })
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
    pub fn manuscript_apply(&mut self, id: &str, ops: &[ManuscriptOp]) -> Result<NoteSummary> {
        self.check_section_notes(ops)?;
        self.apply_keyed::<Model>(id, ops)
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
        let model = self.read_keyed::<Model>(id)?;
        let mut text = String::new();
        let mut skipped = 0;
        for (_, s) in model.in_order() {
            let (_, _, body) = self.section_note(&s.note);
            let Some(body) = body else {
                skipped += 1;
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
        })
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
