//! The mind map note (phase 11, deliverable 2): a central idea and the
//! short texts that branch from it, kept in the vault and synced encrypted
//! like any other note.
//!
//! A map lives in the note's element map (the one a board and a table
//! use), one value per field, so two devices that change different nodes,
//! or different fields of one node, keep both changes:
//!
//! - `n:<id>:text`: a node's text; the central idea is the node `root`;
//! - `n:<id>:parent`, `n:<id>:rank`: where a node hangs and its place among
//!   its siblings (the central idea has neither);
//! - `n:<id>:fold`: a node whose branches are folded away;
//! - `n:<id>:gone`: a node removed for good. Its `parent` stays, so a node
//!   another device added under it at the same time climbs to the nearest
//!   ancestor still there instead of being lost.
//!
//! Analogy: a family tree drawn on index cards, each card naming its
//! parent. Pulling out a card leaves a "removed" card with the parent's
//! name on it, so a late card that names the removed one is pinned one
//! generation up rather than dropped.
//!
//! Two devices can move two nodes under each other at the same time; read
//! together, the two would form a loop cut off from the central idea. Every
//! device then breaks the loop the same way: the node of the loop with the
//! smallest id hangs from the central idea. Siblings are ordered by
//! fractional ranks ([`qn_planner::rank`]), like the tasks and the table.

use std::collections::{HashMap, HashSet};

use crate::keyed::prelude::*;
use crate::library::{escape_line, fill_or_trash};

/// The id of the central idea, always there.
pub const MINDMAP_ROOT: &str = "root";
/// Most nodes a map holds, the central idea included.
pub const MAX_MINDMAP_NODES: usize = 2_000;
/// Longest text of a node, in characters.
pub const MAX_NODE_TEXT: usize = 1_000;
/// Deepest a node may hang below the central idea (its children are 1).
pub const MAX_MINDMAP_DEPTH: usize = 64;
/// Most changes one save may carry.
pub const MAX_MINDMAP_OPS: usize = 5_000;

/// One node as the editor shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MindNode {
    pub id: String,
    /// The node it hangs from; `None` only for the central idea.
    pub parent: Option<String>,
    pub text: String,
    /// Whether its branches are folded away.
    pub fold: bool,
}

/// A whole map: the central idea first, then every node after its parent
/// and its older siblings (depth first, siblings in their order).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MindmapView {
    pub nodes: Vec<MindNode>,
}

/// One change to a map. `after` places a node after the sibling it names;
/// without it, the node goes first among its siblings.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum MindmapOp {
    SetText {
        id: String,
        text: String,
    },
    AddNode {
        id: String,
        parent: String,
        #[serde(default)]
        after: Option<String>,
        #[serde(default)]
        text: String,
    },
    /// Hangs a node (with its branches) elsewhere.
    MoveNode {
        id: String,
        parent: String,
        #[serde(default)]
        after: Option<String>,
    },
    /// Removes a node and all its branches, for good.
    RemoveNode {
        id: String,
    },
    /// Removes a node just added and left without a name. Another device may
    /// have named it, hung branches on it or removed it meanwhile: then
    /// nothing changes, since a dropped draft must not erase shared work.
    RemoveBlank {
        id: String,
    },
    SetFold {
        id: String,
        fold: bool,
    },
}

/// Refuses an op with a short reason, the same way for every check.
fn bad(why: &str) -> CoreError {
    CoreError::Invalid(format!("{}: {why}", Model::NAME))
}

/// Refuses a node text that is too long or holds a line break or another
/// control character (a node is one line; the outline keeps it so).
fn check_text(text: &str) -> Result<()> {
    if too_long(text, MAX_NODE_TEXT) {
        return Err(bad(&format!("text longer than {MAX_NODE_TEXT} characters")));
    }
    if text.chars().any(char::is_control) {
        return Err(bad("text holds a line break or control character"));
    }
    Ok(())
}

/// A map read from its element map, changed op by op while a save is
/// checked, so every op sees the ones before it. It always holds a tree:
/// every live node but the central idea hangs from a live node, with no
/// loops.
#[derive(Debug, Default)]
struct Model {
    /// Live nodes' texts, the central idea included.
    text: HashMap<String, String>,
    /// Live nodes' parents as read (after climbing and loop breaking); the
    /// central idea has none.
    parent: HashMap<String, String>,
    /// Live nodes' ranks among their siblings.
    rank: HashMap<String, String>,
    /// Live nodes folded away.
    fold: HashSet<String>,
    /// Ids removed for good (tombstones), never reused.
    gone: HashSet<String>,
    /// Nodes hung from the central idea to cut a loop when the map was
    /// read; the next save writes that parent, so the cut is stored and a
    /// later move cannot bring the loop back the other way round.
    cut: Vec<String>,
}

impl Model {
    /// Reads a map from its element map. Anything malformed (a bad id, a
    /// bad rank, JSON that is not what the key holds) is left out, so a map
    /// written by a newer version, or damaged, still opens.
    fn read(elements: &[(String, String)]) -> Self {
        let mut m = Self::default();
        let mut stored_parent: HashMap<String, String> = HashMap::new();
        for (parts, value) in entries(elements) {
            let (["n", id, field], value) = (parts.as_slice(), value) else {
                continue;
            };
            if !valid_id(id) {
                continue;
            }
            let id = (*id).to_owned();
            match (*field, value) {
                ("text", Value::String(s)) => {
                    m.text.insert(id, s);
                }
                ("parent", Value::String(p)) if valid_id(&p) => {
                    stored_parent.insert(id, p);
                }
                ("rank", Value::String(r)) if rank::is_valid(&r) => {
                    m.rank.insert(id, r);
                }
                ("fold", Value::Bool(true)) => {
                    m.fold.insert(id);
                }
                ("gone", _) => {
                    m.gone.insert(id);
                }
                _ => {}
            }
        }
        // Live: the central idea, and every node with a rank not removed.
        m.gone.remove(MINDMAP_ROOT);
        m.rank.remove(MINDMAP_ROOT);
        let gone = &m.gone;
        m.rank.retain(|id, _| !gone.contains(id));
        m.text
            .retain(|id, _| id == MINDMAP_ROOT || m.rank.contains_key(id));
        // A live node whose text never arrived reads as empty.
        for id in m.rank.keys() {
            m.text.entry(id.clone()).or_default();
        }
        m.text.entry(MINDMAP_ROOT.to_owned()).or_default();
        let live = &m.text;
        m.fold.retain(|id| live.contains_key(id));
        // Each live node hangs from its parent, or, when that is gone or
        // unknown, from the nearest live ancestor named along the way.
        for id in m.rank.keys() {
            let mut seen = HashSet::new();
            let mut at = stored_parent.get(id);
            let parent = loop {
                match at {
                    Some(p) if live.contains_key(p) && p != id => break p.clone(),
                    Some(p) if seen.insert(p.clone()) => at = stored_parent.get(p),
                    _ => break MINDMAP_ROOT.to_owned(),
                }
            };
            m.parent.insert(id.clone(), parent);
        }
        m.break_loops();
        m
    }

    /// Hangs every loop cut off from the central idea from it, by the
    /// loop's node with the smallest id, the same way on every device.
    fn break_loops(&mut self) {
        let mut reached = self.subtree(MINDMAP_ROOT);
        let mut ids: Vec<String> = self.parent.keys().cloned().collect();
        ids.sort();
        for start in ids {
            if reached.contains(&start) {
                continue;
            }
            // Not reached, so its ancestors lead into a loop: walk up until
            // a node comes back, then gather the loop from there.
            let mut path = Vec::new();
            let mut at = start;
            while !path.contains(&at) {
                let up = self.parent[&at].clone();
                path.push(std::mem::replace(&mut at, up));
            }
            let from = path.iter().position(|p| *p == at).unwrap_or(0);
            let cut = path[from..].iter().min().cloned().unwrap_or(at);
            self.parent.insert(cut.clone(), MINDMAP_ROOT.to_owned());
            reached.extend(self.subtree(&cut));
            self.cut.push(cut);
        }
    }

    /// The children of `id`, in their order, as `(id, rank)`.
    fn children(&self, id: &str) -> Vec<(String, String)> {
        ordered(
            self.parent
                .iter()
                .filter(|(_, p)| p.as_str() == id)
                .map(|(c, _)| (c, &self.rank[c])),
        )
    }

    /// Each node's children, unordered, built once per check.
    fn by_parent(&self) -> HashMap<&str, Vec<&str>> {
        let mut by_parent: HashMap<&str, Vec<&str>> = HashMap::new();
        for (c, p) in &self.parent {
            by_parent.entry(p.as_str()).or_default().push(c.as_str());
        }
        by_parent
    }

    /// `id` and every node below it.
    fn subtree(&self, id: &str) -> HashSet<String> {
        let by_parent = self.by_parent();
        let mut out = HashSet::from([id.to_owned()]);
        let mut todo = vec![id];
        while let Some(n) = todo.pop() {
            for &c in by_parent.get(n).into_iter().flatten() {
                if out.insert(c.to_owned()) {
                    todo.push(c);
                }
            }
        }
        out
    }

    /// How far `id` hangs below the central idea (the idea itself is 0).
    fn depth(&self, id: &str) -> usize {
        let mut d = 0;
        let mut at = id;
        while let Some(p) = self.parent.get(at) {
            d += 1;
            at = p;
        }
        d
    }

    /// How many levels hang below `id` (0 for a leaf), walked level by
    /// level so each node is visited once.
    fn height(&self, id: &str) -> usize {
        let by_parent = self.by_parent();
        let mut level = vec![id];
        let mut h = 0;
        loop {
            let next: Vec<&str> = level
                .iter()
                .flat_map(|n| by_parent.get(n).into_iter().flatten().copied())
                .collect();
            if next.is_empty() {
                return h;
            }
            h += 1;
            level = next;
        }
    }

    /// The map as the editor shows it, depth first.
    fn view(&self) -> MindmapView {
        let mut by_parent: HashMap<&str, Vec<(&String, &String)>> = HashMap::new();
        for (c, p) in &self.parent {
            by_parent
                .entry(p.as_str())
                .or_default()
                .push((c, &self.rank[c]));
        }
        let mut nodes = Vec::with_capacity(self.text.len());
        let mut todo = vec![MINDMAP_ROOT.to_owned()];
        while let Some(id) = todo.pop() {
            let kids = by_parent.remove(id.as_str()).unwrap_or_default();
            // Pushed last to first, so the first child comes out next.
            todo.extend(ordered(kids.into_iter()).into_iter().rev().map(|(c, _)| c));
            nodes.push(MindNode {
                parent: self.parent.get(&id).cloned(),
                text: self.text[&id].clone(),
                fold: self.fold.contains(&id),
                id,
            });
        }
        MindmapView { nodes }
    }

    /// Refuses `id` unless it names a live node.
    fn live(&self, id: &str) -> Result<()> {
        if self.text.contains_key(id) {
            Ok(())
        } else {
            Err(bad("unknown node"))
        }
    }

    /// New ranks for placing `id` under `parent` after `after`, with `id`
    /// left out of the siblings it is placed among.
    fn place_under(
        &self,
        id: &str,
        parent: &str,
        after: Option<&str>,
    ) -> Result<Vec<(String, String)>> {
        if after == Some(id) {
            return Err(bad("a node cannot follow itself"));
        }
        let siblings: Vec<_> = self
            .children(parent)
            .into_iter()
            .filter(|(c, _)| c != id)
            .collect();
        place(&siblings, id, after).ok_or_else(|| bad("unknown place"))
    }

    /// Records new ranks in the model and the save.
    fn set_ranks(&mut self, ranks: Vec<(String, String)>, edits: &mut Edits) {
        for (id, r) in ranks {
            edits.insert(format!("n:{id}:rank"), Some(json_str(&r)));
            self.rank.insert(id, r);
        }
    }

    /// Checks one op against the map as the earlier ops left it, then
    /// records it in the model and in `edits`.
    fn apply(&mut self, op: &MindmapOp, edits: &mut Edits) -> Result<()> {
        // Stores the loop cuts made on read with the first op of a save; a
        // later op in the same save that moves the node overwrites it.
        for id in std::mem::take(&mut self.cut) {
            edits.insert(format!("n:{id}:parent"), Some(json_str(MINDMAP_ROOT)));
        }
        match op {
            MindmapOp::SetText { id, text } => {
                self.live(id)?;
                check_text(text)?;
                edits.insert(format!("n:{id}:text"), Some(json_str(text)));
                self.text.insert(id.clone(), text.clone());
            }
            MindmapOp::AddNode {
                id,
                parent,
                after,
                text,
            } => {
                if !valid_id(id) {
                    return Err(bad("malformed id"));
                }
                if self.text.contains_key(id) || self.gone.contains(id) {
                    return Err(bad("id already used"));
                }
                self.live(parent)?;
                if self.text.len() >= MAX_MINDMAP_NODES {
                    return Err(bad("too many nodes"));
                }
                if self.depth(parent) + 1 > MAX_MINDMAP_DEPTH {
                    return Err(bad("too deep"));
                }
                check_text(text)?;
                let ranks = self.place_under(id, parent, after.as_deref())?;
                edits.insert(format!("n:{id}:text"), Some(json_str(text)));
                edits.insert(format!("n:{id}:parent"), Some(json_str(parent)));
                self.text.insert(id.clone(), text.clone());
                self.parent.insert(id.clone(), parent.clone());
                // A rank is set below; the placeholder keeps `children` whole.
                self.rank.insert(id.clone(), String::new());
                self.set_ranks(ranks, edits);
            }
            MindmapOp::MoveNode { id, parent, after } => {
                if id == MINDMAP_ROOT {
                    return Err(bad("the central idea stays in the middle"));
                }
                self.live(id)?;
                self.live(parent)?;
                if self.subtree(id).contains(parent) {
                    return Err(bad("a node cannot hang below itself"));
                }
                if self.depth(parent) + 1 + self.height(id) > MAX_MINDMAP_DEPTH {
                    return Err(bad("too deep"));
                }
                let ranks = self.place_under(id, parent, after.as_deref())?;
                edits.insert(format!("n:{id}:parent"), Some(json_str(parent)));
                self.parent.insert(id.clone(), parent.clone());
                self.set_ranks(ranks, edits);
            }
            MindmapOp::RemoveNode { id } => {
                if id == MINDMAP_ROOT {
                    return Err(bad("the central idea cannot be removed"));
                }
                self.live(id)?;
                for n in self.subtree(id) {
                    // The parent stays, for nodes added below at the same time.
                    for field in ["text", "rank", "fold"] {
                        edits.insert(format!("n:{n}:{field}"), None);
                    }
                    edits.insert(format!("n:{n}:gone"), Some("true".into()));
                    self.text.remove(&n);
                    self.parent.remove(&n);
                    self.rank.remove(&n);
                    self.fold.remove(&n);
                    self.gone.insert(n);
                }
            }
            MindmapOp::RemoveBlank { id } => {
                let named = self.text.get(id).is_some_and(|t| !t.trim().is_empty());
                if id != MINDMAP_ROOT
                    && self.live(id).is_ok()
                    && !named
                    && self.subtree(id).len() == 1
                {
                    return self.apply(&MindmapOp::RemoveNode { id: id.clone() }, edits);
                }
            }
            MindmapOp::SetFold { id, fold } => {
                self.live(id)?;
                let key = format!("n:{id}:fold");
                if *fold {
                    edits.insert(key, Some("true".into()));
                    self.fold.insert(id.clone());
                } else {
                    edits.insert(key, None);
                    self.fold.remove(id);
                }
            }
        }
        Ok(())
    }
}

/// Mind map document `doc` as its Markdown outline, for a reader that
/// already holds the document (the export reads each note once, without
/// keeping it open).
pub(crate) fn outline_of(doc: &crate::doc::NoteDoc) -> String {
    mindmap_outline(&Model::from_elements(&doc.canvas_elements_where(Model::wanted)).view())
}

/// The map as a Markdown outline: the central idea as the heading, its
/// branches as nested bullets (folded branches too: folding only hides).
pub(crate) fn mindmap_outline(view: &MindmapView) -> String {
    let mut depth: HashMap<&str, usize> = HashMap::new();
    let mut out = String::new();
    for n in &view.nodes {
        let d = n
            .parent
            .as_deref()
            .map_or(0, |p| depth.get(p).map_or(1, |d| d + 1));
        depth.insert(&n.id, d);
        let line = escape_line(n.text.trim());
        if d == 0 {
            if !line.is_empty() {
                out.push_str("# ");
                out.push_str(&line);
                out.push_str("\n\n");
            }
        } else {
            out.push_str(&"  ".repeat(d - 1));
            out.push_str(format!("- {line}").trim_end());
            out.push('\n');
        }
    }
    out
}

/// A map's title, excerpt and search text, for the note list and the
/// search index: the central idea, its first branches as the excerpt, and
/// every node's text.
pub(crate) fn mindmap_summary(elements: &[(String, String)]) -> (String, String, String) {
    let view = Model::read(elements).view();
    let root = view.nodes[0].text.trim();
    let title: String = root.chars().take(80).collect();
    let first: Vec<&str> = view
        .nodes
        .iter()
        .filter(|n| n.parent.as_deref() == Some(MINDMAP_ROOT))
        .map(|n| n.text.trim())
        .filter(|t| !t.is_empty())
        .collect();
    let excerpt: String = first.join(" · ").chars().take(160).collect();
    let mut index = SearchText::new(root.to_owned());
    for n in &view.nodes[1..] {
        index.add(n.text.trim());
    }
    (title, excerpt, index.finish())
}

impl KeyedNote for Model {
    type Op = MindmapOp;
    const KIND: NoteKind = NoteKind::Mindmap;
    const NAME: &'static str = "mind map";
    const MAX_OPS: usize = MAX_MINDMAP_OPS;

    fn from_elements(elements: &[(String, String)]) -> Self {
        Model::read(elements)
    }

    fn check(&mut self, op: &MindmapOp, edits: &mut Edits) -> Result<()> {
        self.apply(op, edits)
    }
}

impl Workspace {
    /// A mind map note as the editor shows it: the central idea first, then
    /// every node after its parent, siblings in their order.
    pub fn mindmap_read(&mut self, id: &str) -> Result<MindmapView> {
        Ok(self.read_keyed::<Model>(id)?.view())
    }

    /// Checks `ops` in order against the map and saves them all as one
    /// change, or none of them: a refused op keeps the map as it was.
    pub fn mindmap_apply(&mut self, id: &str, ops: &[MindmapOp]) -> Result<NoteSummary> {
        self.apply_keyed::<Model>(id, ops)
    }

    /// Mind map `id` as a Markdown outline: the central idea as the
    /// heading, its branches as nested bullets.
    pub fn mindmap_outline(&mut self, id: &str) -> Result<String> {
        Ok(mindmap_outline(&self.mindmap_read(id)?))
    }

    /// A new text note, in the map's folder, holding the map as a Markdown
    /// outline. The map stays as it is; a note whose text could not be
    /// written goes to the trash rather than stay behind empty.
    pub fn mindmap_to_note(&mut self, id: &str) -> Result<NoteSummary> {
        let outline = self.mindmap_outline(id)?;
        let folder = self.store.note(id)?.folder_id;
        let note = self.create_note(folder.as_deref(), NoteKind::Doc)?;
        fill_or_trash(
            self,
            &note,
            |ws, made| {
                // Marked before the text goes in, so the copy is never open.
                ws.mark_like(id, made)?;
                ws.set_note_text(made, &outline)
            },
            |ws, made| ws.trash_note(made).map(|_| ()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyed::stored;

    /// A model read from nothing, with the given ops applied.
    fn built(ops: &[MindmapOp]) -> Result<(Model, Edits)> {
        crate::keyed::built(ops)
    }

    /// Adds node `id` under `parent`, after `after`, with its id as text.
    fn add(id: &str, parent: &str, after: Option<&str>) -> MindmapOp {
        MindmapOp::AddNode {
            id: id.into(),
            parent: parent.into(),
            after: after.map(Into::into),
            text: id.to_uppercase(),
        }
    }

    /// Moves node `id` under `parent`, after `after`.
    fn mv(id: &str, parent: &str, after: Option<&str>) -> MindmapOp {
        MindmapOp::MoveNode {
            id: id.into(),
            parent: parent.into(),
            after: after.map(Into::into),
        }
    }

    /// The view's ids with their parents, in order.
    fn shape(v: &MindmapView) -> Vec<(String, Option<String>)> {
        v.nodes
            .iter()
            .map(|n| (n.id.clone(), n.parent.clone()))
            .collect()
    }

    /// `(id, parent)` pairs, for comparing shapes.
    fn pairs(list: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
        list.iter()
            .map(|(i, p)| ((*i).to_owned(), p.map(str::to_owned)))
            .collect()
    }

    #[test]
    fn nodes_come_depth_first_with_siblings_in_order() {
        let (m, e) = built(&[
            add("a", "root", None),
            add("c", "root", Some("a")),
            add("b", "root", Some("a")),
            add("a1", "a", None),
            add("a0", "a", None),
        ])
        .unwrap();
        let v = m.view();
        let want = pairs(&[
            ("root", None),
            ("a", Some("root")),
            ("a0", Some("a")),
            ("a1", Some("a")),
            ("b", Some("root")),
            ("c", Some("root")),
        ]);
        assert_eq!(shape(&v), want);
        // What was saved reads back the same.
        assert_eq!(Model::read(&stored(&e)).view(), v);
    }

    #[test]
    fn an_empty_map_is_one_empty_central_idea() {
        let v = Model::read(&[]).view();
        assert_eq!(v.nodes.len(), 1);
        assert_eq!(v.nodes[0].id, MINDMAP_ROOT);
        assert_eq!(v.nodes[0].text, "");
    }

    #[test]
    fn removing_takes_the_branches_and_leaves_tombstones() {
        let (mut m, mut e) = built(&[
            add("a", "root", None),
            add("b", "a", None),
            add("c", "root", None),
        ])
        .unwrap();
        m.apply(&MindmapOp::RemoveNode { id: "a".into() }, &mut e)
            .unwrap();
        assert_eq!(
            shape(&m.view()),
            pairs(&[("root", None), ("c", Some("root"))])
        );
        assert_eq!(e.get("n:b:gone"), Some(&Some("true".into())));
        assert_eq!(e.get("n:b:text"), Some(&None));
        // The parent stays, so a late child can climb.
        assert!(e.get("n:b:parent").is_some_and(Option::is_some));
        // A removed id is never used again.
        assert!(m.apply(&add("a", "root", None), &mut e).is_err());
    }

    #[test]
    fn a_dropped_draft_takes_only_a_node_still_without_a_name() {
        let blank = |id: &str| MindmapOp::AddNode {
            id: id.into(),
            parent: "root".into(),
            after: None,
            text: String::new(),
        };
        let drop = |id: &str| MindmapOp::RemoveBlank { id: id.into() };
        let (mut m, mut e) =
            built(&[blank("a"), blank("b"), blank("c"), add("d", "c", None)]).unwrap();
        // Another device named `a` before the draft was dropped here.
        let name = MindmapOp::SetText {
            id: "a".into(),
            text: "Choque".into(),
        };
        m.apply(&name, &mut e).unwrap();
        for id in ["a", "b", "c", "root", "never"] {
            m.apply(&drop(id), &mut e).unwrap();
        }
        let gone: Vec<_> = e.keys().filter(|k| k.ends_with(":gone")).collect();
        assert_eq!(gone, ["n:b:gone"]);
        assert_eq!(m.text.get("a").map(String::as_str), Some("Choque"));
    }

    #[test]
    fn a_child_added_elsewhere_under_a_removed_node_climbs() {
        let (_, e) = built(&[
            add("a", "root", None),
            add("b", "a", None),
            add("c", "b", None),
        ])
        .unwrap();
        let mut elements = stored(&e);
        // Another device removed a and b; this one had added c under b.
        elements.retain(|(k, _)| !k.starts_with("n:a:rank") && !k.starts_with("n:b:rank"));
        elements.push(("n:a:gone".into(), "true".into()));
        elements.push(("n:b:gone".into(), "true".into()));
        let v = Model::read(&elements).view();
        assert_eq!(shape(&v), pairs(&[("root", None), ("c", Some("root"))]));
        // With only b removed, c climbs to a.
        let mut elements = stored(&e);
        elements.retain(|(k, _)| k != "n:b:rank");
        elements.push(("n:b:gone".into(), "true".into()));
        let v = Model::read(&elements).view();
        assert_eq!(
            shape(&v),
            pairs(&[("root", None), ("a", Some("root")), ("c", Some("a"))])
        );
    }

    #[test]
    fn two_moves_that_make_a_loop_are_cut_the_same_way() {
        let (_, e) = built(&[
            add("x", "root", None),
            add("y", "root", Some("x")),
            add("z", "y", None),
        ])
        .unwrap();
        let mut elements = stored(&e);
        // One device hung x under y while another hung y under x.
        for (k, v) in &mut elements {
            match k.as_str() {
                "n:x:parent" => *v = json_str("y"),
                "n:y:parent" => *v = json_str("x"),
                _ => {}
            }
        }
        let v = Model::read(&elements).view();
        // x has the smallest id of the loop, so it hangs from the idea.
        assert_eq!(
            shape(&v),
            pairs(&[
                ("root", None),
                ("x", Some("root")),
                ("y", Some("x")),
                ("z", Some("y"))
            ])
        );
        // The order the keys are read in changes nothing.
        elements.reverse();
        assert_eq!(Model::read(&elements).view(), v);
    }

    #[test]
    fn a_loop_cut_on_read_is_stored_with_the_next_save() {
        let (_, e) = built(&[add("x", "root", None), add("y", "root", Some("x"))]).unwrap();
        let mut elements = stored(&e);
        for (k, v) in &mut elements {
            match k.as_str() {
                "n:x:parent" => *v = json_str("y"),
                "n:y:parent" => *v = json_str("x"),
                _ => {}
            }
        }
        // Read as root > x > y; moving y up must not turn x into y's child.
        let mut m = Model::read(&elements);
        let mut edits = Edits::new();
        m.apply(&mv("y", "root", Some("x")), &mut edits).unwrap();
        for (k, v) in edits {
            elements.retain(|(key, _)| *key != k);
            if let Some(v) = v {
                elements.push((k, v));
            }
        }
        assert_eq!(
            shape(&Model::read(&elements).view()),
            pairs(&[("root", None), ("x", Some("root")), ("y", Some("root"))])
        );
    }

    #[test]
    fn a_node_cannot_move_below_itself_and_the_idea_stays() {
        let (mut m, mut e) = built(&[add("a", "root", None), add("b", "a", None)]).unwrap();
        assert!(m.apply(&mv("a", "b", None), &mut e).is_err());
        assert!(m.apply(&mv("a", "a", None), &mut e).is_err());
        assert!(m.apply(&mv("root", "a", None), &mut e).is_err());
        assert!(
            m.apply(&MindmapOp::RemoveNode { id: "root".into() }, &mut e)
                .is_err()
        );
        assert!(m.apply(&mv("b", "root", Some("b")), &mut e).is_err());
        m.apply(&mv("b", "root", Some("a")), &mut e).unwrap();
        assert_eq!(
            shape(&m.view()),
            pairs(&[("root", None), ("a", Some("root")), ("b", Some("root"))])
        );
    }

    #[test]
    fn texts_ids_depth_and_size_are_checked() {
        let (mut m, mut e) = built(&[]).unwrap();
        let text = |t: &str| MindmapOp::SetText {
            id: "root".into(),
            text: t.into(),
        };
        assert!(
            m.apply(&text(&"x".repeat(MAX_NODE_TEXT + 1)), &mut e)
                .is_err()
        );
        assert!(m.apply(&text("two\nlines"), &mut e).is_err());
        m.apply(&text(&"é".repeat(MAX_NODE_TEXT)), &mut e).unwrap();
        assert!(m.apply(&add("Bad", "root", None), &mut e).is_err());
        assert!(m.apply(&add("root", "root", None), &mut e).is_err());
        assert!(m.apply(&add("a", "nope", None), &mut e).is_err());
        assert!(m.apply(&add("a", "root", Some("nope")), &mut e).is_err());
        // A chain as deep as allowed, and not one level more.
        let mut parent = "root".to_owned();
        for i in 0..MAX_MINDMAP_DEPTH {
            let id = format!("d{i}");
            m.apply(&add(&id, &parent, None), &mut e).unwrap();
            parent = id;
        }
        assert!(m.apply(&add("deeper", &parent, None), &mut e).is_err());
        // Moving a branch so it would hang too deep is refused too.
        m.apply(&add("t", "root", None), &mut e).unwrap();
        m.apply(&add("t1", "t", None), &mut e).unwrap();
        assert!(m.apply(&mv("t", "d62", None), &mut e).is_err());
        m.apply(&mv("t1", "d62", None), &mut e).unwrap();
    }

    #[test]
    fn a_full_map_takes_no_more_nodes() {
        let ops: Vec<_> = (1..MAX_MINDMAP_NODES)
            .map(|i| add(&format!("n{i}"), "root", None))
            .collect();
        let (mut m, mut e) = built(&ops).unwrap();
        assert!(m.apply(&add("one", "root", None), &mut e).is_err());
        m.apply(&MindmapOp::RemoveNode { id: "n1".into() }, &mut e)
            .unwrap();
        m.apply(&add("one", "root", None), &mut e).unwrap();
    }

    #[test]
    fn folding_is_stored_and_cleared() {
        let (mut m, mut e) = built(&[add("a", "root", None)]).unwrap();
        m.apply(
            &MindmapOp::SetFold {
                id: "a".into(),
                fold: true,
            },
            &mut e,
        )
        .unwrap();
        assert!(Model::read(&stored(&e)).view().nodes[1].fold);
        m.apply(
            &MindmapOp::SetFold {
                id: "a".into(),
                fold: false,
            },
            &mut e,
        )
        .unwrap();
        assert!(!Model::read(&stored(&e)).view().nodes[1].fold);
    }

    #[test]
    fn junk_in_the_map_is_left_out() {
        let elements: Vec<(String, String)> = [
            ("n:a:rank", "\"not a rank!\""),
            ("n:B:rank", "\"m\""),
            ("n:c:text", "\"no rank, not shown\""),
            ("n:d:rank", "\"m\""),
            ("n:d:parent", "\"d\""),
            ("n:root:gone", "true"),
            ("n:root:parent", "\"d\""),
            ("other", "{}"),
            ("n:e:rank", "not json"),
        ]
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
        let v = Model::read(&elements).view();
        assert_eq!(shape(&v), pairs(&[("root", None), ("d", Some("root"))]));
    }

    #[test]
    fn ops_read_from_the_app() {
        let ops: Vec<MindmapOp> = serde_json::from_str(
            r#"[{"op":"addNode","id":"a","parent":"root"},
                {"op":"setText","id":"a","text":"Ideia"},
                {"op":"moveNode","id":"a","parent":"root","after":null},
                {"op":"setFold","id":"a","fold":true},
                {"op":"removeNode","id":"a"}]"#,
        )
        .unwrap();
        assert!(built(&ops).is_ok());
    }

    #[test]
    fn the_outline_nests_and_keeps_markdown_quiet() {
        let (mut m, mut e) = built(&[
            add("a", "root", None),
            add("b", "a", None),
            add("c", "root", Some("a")),
        ])
        .unwrap();
        let set = |id: &str, t: &str| MindmapOp::SetText {
            id: id.into(),
            text: t.into(),
        };
        for op in [
            set("root", "Tese"),
            set("a", "# Método"),
            set("b", "1. passo"),
            set("c", ""),
        ] {
            m.apply(&op, &mut e).unwrap();
        }
        m.apply(
            &MindmapOp::SetFold {
                id: "a".into(),
                fold: true,
            },
            &mut e,
        )
        .unwrap();
        assert_eq!(
            mindmap_outline(&m.view()),
            "# Tese\n\n- \\# Método\n  - 1\\. passo\n-\n"
        );
        // An untitled map starts with its branches.
        m.apply(&set("root", ""), &mut e).unwrap();
        assert!(mindmap_outline(&m.view()).starts_with("- \\# Método"));
        // Math, fences, links and Quarkdown calls mid-line read as written.
        m.apply(&set("c", "~~~ $5 em [x] .pdf"), &mut e).unwrap();
        assert!(mindmap_outline(&m.view()).ends_with("- \\~\\~\\~ \\$5 em \\[x\\] \\.pdf\n"));
    }

    #[test]
    fn the_summary_names_the_map() {
        let (mut m, mut e) = built(&[
            add("a", "root", None),
            add("b", "root", Some("a")),
            add("c", "a", None),
        ])
        .unwrap();
        m.apply(
            &MindmapOp::SetText {
                id: "root".into(),
                text: " Projeto ".into(),
            },
            &mut e,
        )
        .unwrap();
        let (title, excerpt, index) = mindmap_summary(&stored(&e));
        assert_eq!(title, "Projeto");
        assert_eq!(excerpt, "A · B");
        assert_eq!(index, "Projeto\nA\nC\nB");
    }
}
