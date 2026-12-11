//! The dashboard note (phase 11, deliverable 1c): a page of blocks laid on a
//! 12-column grid, each block showing something else of the vault (another
//! note, a list of notes, the week's tasks, a count), kept in the vault and
//! synced encrypted like any other note.
//!
//! A dashboard lives in the note's element map (the one a board, a table
//! and a mind map use), one value per field, so two devices that change
//! different blocks, or different fields of one block, keep both changes:
//!
//! - `title`: the dashboard's name;
//! - `b:<id>:kind`: what a block shows (`note`, `list`, `tasks`, `counter`),
//!   written once when the block is made;
//! - `b:<id>:rank`: its place in reading order ([`qn_planner::rank`]);
//! - `b:<id>:w`, `b:<id>:h`: its width in columns (1 to 12) and its height
//!   in rows (1 to 6);
//! - `b:<id>:title`: an optional label over the block;
//! - `b:<id>:source`: what the block reads, as its kind wants it (which
//!   note, which folder and how many, which count);
//! - `b:<id>:gone`: a block removed for good.
//!
//! Blocks have no stored position on the grid: they flow in their order,
//! row by row, each as wide and tall as it says. So two devices can never
//! leave two blocks on the same cells, and moving a block is placing it
//! after another, like a task in a list.
//!
//! Analogy: a cork board of index cards in a row. Each card says how big it
//! is and what it points to (a note, a shelf, the week's to-dos); the board
//! lays them out in order and never stacks one card on another.
//!
//! The dashboard stores only the layout and what each block points to. What
//! a block shows (the note's excerpt, the tasks, the numbers) is read by the
//! app when it draws the block, so it is always current and never copied.

use std::collections::{HashMap, HashSet};

use crate::keyed::prelude::*;

/// Most blocks a dashboard holds.
pub const MAX_DASHBOARD_BLOCKS: usize = 64;
/// Longest dashboard name, in characters.
pub const MAX_DASHBOARD_TITLE: usize = 200;
/// Longest block label, in characters.
pub const MAX_BLOCK_TITLE: usize = 80;
/// Columns of the grid: a block is 1 to this many wide.
pub const DASHBOARD_COLUMNS: u8 = 12;
/// Tallest a block may be, in rows.
pub const MAX_BLOCK_ROWS: u8 = 6;
/// Fewest and most notes a list block shows.
pub const LIST_LIMITS: (u8, u8) = (3, 20);
/// Most changes one save may carry.
pub const MAX_DASHBOARD_OPS: usize = 500;
/// Longest id of a note or folder a block points to (a UUID is 36).
const MAX_TARGET_ID: usize = 64;

/// What a block shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlockKind {
    /// Another note: its title and excerpt, opened with a click.
    Note,
    /// The newest notes, of one folder or of the whole vault.
    List,
    /// Open tasks due in the next seven days.
    Tasks,
    /// One number: notes, open tasks, tasks due this week, done this week.
    Counter,
}

impl BlockKind {
    /// The name stored under `b:<id>:kind`.
    fn as_str(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::List => "list",
            Self::Tasks => "tasks",
            Self::Counter => "counter",
        }
    }

    /// The kind stored as `s`; `None` for a name this version does not know.
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "note" => Self::Note,
            "list" => Self::List,
            "tasks" => Self::Tasks,
            "counter" => Self::Counter,
            _ => return None,
        })
    }

    /// Width and height a new block of this kind starts with.
    fn default_size(self) -> (u8, u8) {
        match self {
            Self::Note => (4, 2),
            Self::List => (4, 3),
            Self::Tasks => (6, 3),
            Self::Counter => (3, 1),
        }
    }

    /// What a new block of this kind reads until told otherwise: no note
    /// yet, the whole vault's 5 newest notes, the week, the number of notes.
    fn default_source(self) -> Value {
        match self {
            Self::Note => serde_json::json!({ "note": null }),
            Self::List => serde_json::json!({ "folder": null, "limit": 5 }),
            Self::Tasks => serde_json::json!({}),
            Self::Counter => serde_json::json!({ "count": "notes" }),
        }
    }
}

/// The numbers a counter block can show.
const COUNTS: [&str; 4] = ["notes", "openTasks", "dueWeek", "doneWeek"];

/// One block as the editor shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DashBlock {
    pub id: String,
    pub kind: BlockKind,
    /// Width in columns, 1 to [`DASHBOARD_COLUMNS`].
    pub w: u8,
    /// Height in rows, 1 to [`MAX_BLOCK_ROWS`].
    pub h: u8,
    /// The label over the block; empty for the kind's own label.
    pub title: String,
    /// What the block reads, checked for its kind.
    pub source: Value,
}

/// A whole dashboard: its name and its blocks in reading order.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DashboardView {
    pub title: String,
    pub blocks: Vec<DashBlock>,
}

/// One change to a dashboard. `after` places a block after the one it
/// names; without it, the block goes first.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum DashboardOp {
    SetTitle {
        title: String,
    },
    /// A new block; size and source start from the kind's defaults when
    /// not given.
    AddBlock {
        id: String,
        kind: BlockKind,
        #[serde(default)]
        after: Option<String>,
        #[serde(default)]
        w: Option<u8>,
        #[serde(default)]
        h: Option<u8>,
        #[serde(default)]
        source: Option<Value>,
    },
    MoveBlock {
        id: String,
        #[serde(default)]
        after: Option<String>,
    },
    Resize {
        id: String,
        w: u8,
        h: u8,
    },
    SetBlockTitle {
        id: String,
        title: String,
    },
    SetSource {
        id: String,
        source: Value,
    },
    /// Removes a block for good.
    RemoveBlock {
        id: String,
    },
}

/// Refuses an op with a short reason, the same way for every check.
fn bad(why: &str) -> CoreError {
    CoreError::Invalid(format!("{}: {why}", Model::NAME))
}

/// Refuses a name or label that is too long or holds a line break or
/// another control character (both show on one line).
fn check_label(text: &str, max: usize, what: &str) -> Result<()> {
    if too_long(text, max) {
        return Err(bad(&format!("{what} longer than {max} characters")));
    }
    if text.chars().any(char::is_control) {
        return Err(bad(&format!(
            "{what} holds a line break or control character"
        )));
    }
    Ok(())
}

/// Whether `s` may name a note or folder a block points to: short, and only
/// letters, digits and `-`, as the vault's ids are.
fn valid_target(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_TARGET_ID
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// A target id or nothing: `null`, or a string [`valid_target`] accepts.
fn target(v: Option<&Value>) -> Option<Option<String>> {
    match v {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(s)) if valid_target(s) => Some(Some(s.clone())),
        _ => None,
    }
}

/// `source` checked and written plainly for a block of `kind`: only the
/// fields that kind reads, each in range. `None` when it does not fit.
fn clean_source(kind: BlockKind, source: &Value) -> Option<Value> {
    let obj = source.as_object()?;
    Some(match kind {
        BlockKind::Note => serde_json::json!({ "note": target(obj.get("note"))? }),
        BlockKind::List => {
            let folder = target(obj.get("folder"))?;
            let limit = obj.get("limit")?.as_u64()?;
            let (lo, hi) = LIST_LIMITS;
            if limit < u64::from(lo) || limit > u64::from(hi) {
                return None;
            }
            serde_json::json!({ "folder": folder, "limit": limit })
        }
        BlockKind::Tasks => serde_json::json!({}),
        BlockKind::Counter => {
            let count = obj.get("count")?.as_str()?;
            if !COUNTS.contains(&count) {
                return None;
            }
            serde_json::json!({ "count": count })
        }
    })
}

/// Whether `w` columns by `h` rows is a size a block may have.
fn valid_size(w: u8, h: u8) -> bool {
    (1..=DASHBOARD_COLUMNS).contains(&w) && (1..=MAX_BLOCK_ROWS).contains(&h)
}

/// One live block while a save is checked.
#[derive(Clone, Debug)]
struct Block {
    kind: BlockKind,
    rank: String,
    w: u8,
    h: u8,
    title: String,
    source: Value,
}

/// A dashboard read from its element map, changed op by op while a save is
/// checked, so every op sees the ones before it.
#[derive(Debug, Default)]
struct Model {
    title: String,
    /// Live blocks by id.
    blocks: HashMap<String, Block>,
    /// Ids removed for good (tombstones), never reused.
    gone: HashSet<String>,
}

impl Model {
    /// Reads a dashboard from its element map. A block is live once it has
    /// a kind this version knows and a rank, and is not removed. A size or
    /// source that is malformed, or of a newer version, reads as the
    /// kind's default, so the block still shows.
    fn read(elements: &[(String, String)]) -> Self {
        #[derive(Default)]
        struct Raw {
            kind: Option<BlockKind>,
            rank: Option<String>,
            w: Option<u8>,
            h: Option<u8>,
            title: String,
            source: Option<Value>,
        }
        let mut m = Self::default();
        let mut raw: HashMap<String, Raw> = HashMap::new();
        for (parts, value) in entries(elements) {
            match (parts.as_slice(), value) {
                (["title"], Value::String(s)) => m.title = s,
                (["b", id, field], value) if valid_id(id) => {
                    let r = raw.entry((*id).to_owned()).or_default();
                    let small = |v: &Value| v.as_u64().and_then(|n| u8::try_from(n).ok());
                    match (*field, value) {
                        ("kind", Value::String(s)) => r.kind = BlockKind::parse(&s),
                        ("rank", Value::String(s)) if rank::is_valid(&s) => r.rank = Some(s),
                        ("w", v) => r.w = small(&v),
                        ("h", v) => r.h = small(&v),
                        ("title", Value::String(s)) => r.title = s,
                        ("source", v) => r.source = Some(v),
                        ("gone", _) => {
                            m.gone.insert((*id).to_owned());
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        for (id, r) in raw {
            let (Some(kind), Some(rank)) = (r.kind, r.rank) else {
                continue;
            };
            if m.gone.contains(&id) {
                continue;
            }
            let (dw, dh) = kind.default_size();
            let w =
                r.w.filter(|w| (1..=DASHBOARD_COLUMNS).contains(w))
                    .unwrap_or(dw);
            let h =
                r.h.filter(|h| (1..=MAX_BLOCK_ROWS).contains(h))
                    .unwrap_or(dh);
            let source = r
                .source
                .and_then(|s| clean_source(kind, &s))
                .unwrap_or_else(|| kind.default_source());
            m.blocks.insert(
                id,
                Block {
                    kind,
                    rank,
                    w,
                    h,
                    title: r.title,
                    source,
                },
            );
        }
        m
    }

    /// Live blocks' ids and ranks, in order.
    fn order(&self) -> Vec<(String, String)> {
        ordered(self.blocks.iter().map(|(id, b)| (id, &b.rank)))
    }

    /// The dashboard as the editor shows it.
    fn view(&self) -> DashboardView {
        DashboardView {
            title: self.title.clone(),
            blocks: self
                .order()
                .into_iter()
                .map(|(id, _)| {
                    let b = &self.blocks[&id];
                    DashBlock {
                        id,
                        kind: b.kind,
                        w: b.w,
                        h: b.h,
                        title: b.title.clone(),
                        source: b.source.clone(),
                    }
                })
                .collect(),
        }
    }

    /// The live block `id`, or a refusal.
    fn block(&mut self, id: &str) -> Result<&mut Block> {
        self.blocks.get_mut(id).ok_or_else(|| bad("unknown block"))
    }

    /// Writes `id`'s rank so it sits after `after` (first when `None`),
    /// spreading every rank anew when the gap ran out. `id` may be new.
    fn put_after(&mut self, id: &str, after: Option<&str>, edits: &mut Edits) -> Result<String> {
        if after == Some(id) {
            return Err(bad("a block cannot go after itself"));
        }
        let order: Vec<(String, String)> =
            self.order().into_iter().filter(|(o, _)| o != id).collect();
        let ranks = place(&order, id, after).ok_or_else(|| bad("unknown block to go after"))?;
        let mut mine = String::new();
        for (other, r) in ranks {
            edits.insert(format!("b:{other}:rank"), Some(json_str(&r)));
            if other == id {
                mine = r;
            } else if let Some(b) = self.blocks.get_mut(&other) {
                b.rank = r;
            }
        }
        Ok(mine)
    }

    /// Checks one op against the dashboard as earlier ops left it and, when
    /// it fits, applies it here and adds its keys to `edits`.
    fn apply(&mut self, op: &DashboardOp, edits: &mut Edits) -> Result<()> {
        match op {
            DashboardOp::SetTitle { title } => {
                check_label(title, MAX_DASHBOARD_TITLE, "title")?;
                edits.insert("title".into(), Some(json_str(title)));
                self.title.clone_from(title);
            }
            DashboardOp::AddBlock {
                id,
                kind,
                after,
                w,
                h,
                source,
            } => {
                if !valid_id(id) {
                    return Err(bad("bad block id"));
                }
                if self.blocks.contains_key(id) || self.gone.contains(id) {
                    return Err(bad("block id already used"));
                }
                if self.blocks.len() >= MAX_DASHBOARD_BLOCKS {
                    return Err(bad(&format!("more than {MAX_DASHBOARD_BLOCKS} blocks")));
                }
                let (dw, dh) = kind.default_size();
                let (w, h) = (w.unwrap_or(dw), h.unwrap_or(dh));
                if !valid_size(w, h) {
                    return Err(bad("bad block size"));
                }
                let source = match source {
                    Some(s) => clean_source(*kind, s).ok_or_else(|| bad("bad block source"))?,
                    None => kind.default_source(),
                };
                let rank = self.put_after(id, after.as_deref(), edits)?;
                edits.insert(format!("b:{id}:kind"), Some(json_str(kind.as_str())));
                edits.insert(format!("b:{id}:w"), Some(w.to_string()));
                edits.insert(format!("b:{id}:h"), Some(h.to_string()));
                edits.insert(format!("b:{id}:source"), Some(source.to_string()));
                self.blocks.insert(
                    id.clone(),
                    Block {
                        kind: *kind,
                        rank,
                        w,
                        h,
                        title: String::new(),
                        source,
                    },
                );
            }
            DashboardOp::MoveBlock { id, after } => {
                self.block(id)?;
                let rank = self.put_after(id, after.as_deref(), edits)?;
                self.block(id)?.rank = rank;
            }
            DashboardOp::Resize { id, w, h } => {
                if !valid_size(*w, *h) {
                    return Err(bad("bad block size"));
                }
                let b = self.block(id)?;
                (b.w, b.h) = (*w, *h);
                edits.insert(format!("b:{id}:w"), Some(w.to_string()));
                edits.insert(format!("b:{id}:h"), Some(h.to_string()));
            }
            DashboardOp::SetBlockTitle { id, title } => {
                check_label(title, MAX_BLOCK_TITLE, "block title")?;
                self.block(id)?.title.clone_from(title);
                edits.insert(format!("b:{id}:title"), Some(json_str(title)));
            }
            DashboardOp::SetSource { id, source } => {
                let b = self.block(id)?;
                let clean = clean_source(b.kind, source).ok_or_else(|| bad("bad block source"))?;
                edits.insert(format!("b:{id}:source"), Some(clean.to_string()));
                b.source = clean;
            }
            DashboardOp::RemoveBlock { id } => {
                self.block(id)?;
                self.blocks.remove(id);
                self.gone.insert(id.clone());
                // Only the tombstone is written: the other fields stay, so a
                // change another device made at the same time lands on a
                // removed block and shows nowhere.
                edits.insert(format!("b:{id}:gone"), Some("true".into()));
            }
        }
        Ok(())
    }
}

/// A dashboard's title, excerpt and search text, for the note list and the
/// search index: its name, the labels of its blocks as the excerpt, and
/// those labels again for search. What the blocks show is other notes' and
/// tasks' text, already searchable where it lives.
pub(crate) fn dashboard_summary(elements: &[(String, String)]) -> (String, String, String) {
    let view = Model::read(elements).view();
    let title: String = view.title.trim().chars().take(80).collect();
    let labels: Vec<&str> = view
        .blocks
        .iter()
        .map(|b| b.title.trim())
        .filter(|t| !t.is_empty())
        .collect();
    let excerpt: String = labels.join(" · ").chars().take(160).collect();
    let mut index = SearchText::new(view.title.trim().to_owned());
    for l in &labels {
        index.add(l);
    }
    (title, excerpt, index.finish())
}

impl KeyedNote for Model {
    type Op = DashboardOp;
    const KIND: NoteKind = NoteKind::Dashboard;
    const NAME: &'static str = "dashboard";
    const MAX_OPS: usize = MAX_DASHBOARD_OPS;

    fn from_elements(elements: &[(String, String)]) -> Self {
        Model::read(elements)
    }

    fn check(&mut self, op: &DashboardOp, edits: &mut Edits) -> Result<()> {
        self.apply(op, edits)
    }
}

impl Workspace {
    /// A dashboard note as the editor shows it: its name and its blocks in
    /// reading order.
    pub fn dashboard_read(&mut self, id: &str) -> Result<DashboardView> {
        Ok(self.read_keyed::<Model>(id)?.view())
    }

    /// Checks `ops` in order against the dashboard and saves them all as
    /// one change, or none of them: a refused op keeps it as it was.
    pub fn dashboard_apply(&mut self, id: &str, ops: &[DashboardOp]) -> Result<NoteSummary> {
        self.apply_keyed::<Model>(id, ops)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyed::{built, stored};

    /// Adds a block `id` of `kind` after `after`, with the kind's defaults.
    fn add(id: &str, kind: BlockKind, after: Option<&str>) -> DashboardOp {
        DashboardOp::AddBlock {
            id: id.into(),
            kind,
            after: after.map(Into::into),
            w: None,
            h: None,
            source: None,
        }
    }

    /// The ids of the view's blocks, in order.
    fn ids(m: &Model) -> Vec<String> {
        m.view().blocks.into_iter().map(|b| b.id).collect()
    }

    #[test]
    fn blocks_flow_in_order_with_their_kinds_defaults() {
        let (m, edits) = built::<Model>(&[
            add("a", BlockKind::Note, None),
            add("b", BlockKind::Counter, Some("a")),
            add("c", BlockKind::Tasks, None),
        ])
        .unwrap();
        assert_eq!(ids(&m), ["c", "a", "b"]);
        let v = m.view();
        assert_eq!((v.blocks[0].w, v.blocks[0].h), (6, 3));
        assert_eq!(v.blocks[2].source, serde_json::json!({ "count": "notes" }));
        // What was saved reads back the same.
        let again = Model::read(&stored(&edits));
        assert_eq!(again.view(), v);
    }

    #[test]
    fn moving_resizing_and_labels_are_checked() {
        let (mut m, mut edits) = built::<Model>(&[
            add("a", BlockKind::Note, None),
            add("b", BlockKind::List, Some("a")),
        ])
        .unwrap();
        m.apply(
            &DashboardOp::MoveBlock {
                id: "b".into(),
                after: None,
            },
            &mut edits,
        )
        .unwrap();
        assert_eq!(ids(&m), ["b", "a"]);
        for (w, h) in [(0, 1), (13, 1), (1, 0), (1, 7)] {
            let op = DashboardOp::Resize {
                id: "a".into(),
                w,
                h,
            };
            assert!(m.apply(&op, &mut edits).is_err(), "{w}x{h}");
        }
        let op = DashboardOp::Resize {
            id: "a".into(),
            w: 12,
            h: 6,
        };
        m.apply(&op, &mut edits).unwrap();
        let long = "x".repeat(MAX_BLOCK_TITLE + 1);
        for title in [long.as_str(), "two\nlines"] {
            let op = DashboardOp::SetBlockTitle {
                id: "a".into(),
                title: title.into(),
            };
            assert!(m.apply(&op, &mut edits).is_err());
        }
        let after_self = DashboardOp::MoveBlock {
            id: "a".into(),
            after: Some("a".into()),
        };
        assert!(m.apply(&after_self, &mut edits).is_err());
        let unknown = DashboardOp::MoveBlock {
            id: "a".into(),
            after: Some("zz".into()),
        };
        assert!(m.apply(&unknown, &mut edits).is_err());
        assert_eq!(Model::read(&stored(&edits)).view(), m.view());
    }

    #[test]
    fn a_source_must_fit_its_kind() {
        let (mut m, mut edits) = built::<Model>(&[
            add("n", BlockKind::Note, None),
            add("l", BlockKind::List, None),
            add("c", BlockKind::Counter, None),
        ])
        .unwrap();
        let set = |id: &str, source: Value| DashboardOp::SetSource {
            id: id.into(),
            source,
        };
        let good = [
            set(
                "n",
                serde_json::json!({ "note": "0b7f1c2e-aaaa-4bbb-8ccc-123456789abc" }),
            ),
            set("l", serde_json::json!({ "folder": null, "limit": 20 })),
            set("c", serde_json::json!({ "count": "doneWeek" })),
        ];
        for op in &good {
            m.apply(op, &mut edits).unwrap();
        }
        let bad_ones = [
            set("n", serde_json::json!({ "note": "../x" })),
            set("n", serde_json::json!("note")),
            set("l", serde_json::json!({ "folder": null, "limit": 2 })),
            set("l", serde_json::json!({ "folder": null, "limit": 21 })),
            set("c", serde_json::json!({ "count": "words" })),
            set("zz", serde_json::json!({})),
        ];
        for op in &bad_ones {
            assert!(m.apply(op, &mut edits).is_err(), "{op:?}");
        }
        // Fields a kind does not read are dropped, not stored.
        let extra = set(
            "l",
            serde_json::json!({ "folder": "f1", "limit": 3, "x": 1 }),
        );
        m.apply(&extra, &mut edits).unwrap();
        assert_eq!(
            edits["b:l:source"].as_deref(),
            Some(r#"{"folder":"f1","limit":3}"#)
        );
    }

    #[test]
    fn removed_ids_stay_removed_and_the_block_cap_holds() {
        let (mut m, mut edits) = built::<Model>(&[add("a", BlockKind::Tasks, None)]).unwrap();
        m.apply(&DashboardOp::RemoveBlock { id: "a".into() }, &mut edits)
            .unwrap();
        assert!(
            m.apply(&add("a", BlockKind::Tasks, None), &mut edits)
                .is_err()
        );
        assert!(
            m.apply(&DashboardOp::RemoveBlock { id: "a".into() }, &mut edits)
                .is_err()
        );
        // A change another device made to the removed block shows nowhere.
        let mut late = stored(&edits);
        late.push(("b:a:w".into(), "2".into()));
        assert!(Model::read(&late).view().blocks.is_empty());
        for i in 0..MAX_DASHBOARD_BLOCKS {
            m.apply(&add(&format!("k{i}"), BlockKind::Counter, None), &mut edits)
                .unwrap();
        }
        assert!(
            m.apply(&add("more", BlockKind::Counter, None), &mut edits)
                .is_err()
        );
    }

    #[test]
    fn a_damaged_or_newer_dashboard_still_opens() {
        let elements: Vec<(String, String)> = [
            ("title", r#""Semana""#),
            ("b:a:kind", r#""note""#),
            ("b:a:rank", r#""V""#),
            ("b:a:w", "40"),
            ("b:a:source", r#"{"note":"../../etc"}"#),
            ("b:b:kind", r#""hologram""#),
            ("b:b:rank", r#""W""#),
            ("b:c:kind", r#""counter""#),
            ("b:BAD:kind", r#""note""#),
            ("b:BAD:rank", r#""X""#),
            ("b:d:kind", "not json"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
        let v = Model::read(&elements).view();
        assert_eq!(v.title, "Semana");
        // Only `a` is live: `b` has an unknown kind, `c` no rank, `BAD` a bad id.
        assert_eq!(v.blocks.len(), 1);
        assert_eq!((v.blocks[0].w, v.blocks[0].h), (4, 2));
        assert_eq!(v.blocks[0].source, serde_json::json!({ "note": null }));
    }

    #[test]
    fn the_summary_names_the_dashboard_and_its_labels() {
        let (_, edits) = built::<Model>(&[
            DashboardOp::SetTitle {
                title: "Minha semana".into(),
            },
            add("a", BlockKind::Tasks, None),
            DashboardOp::SetBlockTitle {
                id: "a".into(),
                title: "A fazer".into(),
            },
            add("b", BlockKind::Counter, Some("a")),
        ])
        .unwrap();
        let (title, excerpt, index) = dashboard_summary(&stored(&edits));
        assert_eq!(title, "Minha semana");
        assert_eq!(excerpt, "A fazer");
        assert_eq!(index, "Minha semana\nA fazer");
    }
}
