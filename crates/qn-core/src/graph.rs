//! The note graph (phase 18, deliverable 3): the notes as dots and their
//! links as lines, for one note (its neighbours up to two steps away) or
//! for the whole vault (with filters by folder, kind and date).
//!
//! The lines come from the encrypted link index (`note_links`, and
//! `board_links` for arrows drawn between cards on a board), so no note
//! is opened to draw them, and the positions are computed here, in memory
//! only: nothing about the graph is written to disk or sent anywhere.
//! Reading the vault and laying the graph out are two steps, so the vault
//! is held only while the notes and links are read ([`GraphParts`]), and
//! the layout ([`GraphParts::lay_out`]) runs after it is let go.
//!
//! Analogy: the investigation wall. Each card is a note, each string a link;
//! the graph of a note is that card with the cards tied to it and the ones
//! tied to those, and the whole wall shows from afar what clusters and what
//! was left alone.

mod layout;

use std::collections::{HashMap, HashSet, VecDeque};

use qn_store::{NoteKind, NoteRow, StoreError};
use serde::Serialize;

use crate::error::{CoreError, Result};
use crate::links::is_note_id;
use crate::workspace::Workspace;

/// The whole-vault graph shows at most this many notes (the most linked
/// ones); the count of all that matched goes with it.
pub const MAX_GRAPH_NOTES: usize = 20_000;
/// The graph of a note shows at most this many notes: its own neighbours
/// first, then theirs, so a hub's graph stays readable.
pub const MAX_NOTE_GRAPH: usize = 2_000;
/// The graph of a note reaches at most this many steps from it.
pub const MAX_STEPS: u8 = 2;

/// Which notes the whole-vault graph shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphFilter {
    /// `None` for every folder, `Some("")` for the notes outside any folder,
    /// and a folder's id for that folder and the folders inside it.
    pub folder: Option<String>,
    /// The kinds to show; empty shows every kind.
    pub kinds: Vec<NoteKind>,
    /// Only notes edited at or after this time (ms since 1970).
    pub since: Option<i64>,
}

/// One dot of the graph.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GraphNode {
    pub id: String,
    pub title: String,
    pub folder_id: Option<String>,
    pub kind: &'static str,
    /// How many other notes of this graph it is linked to (either way):
    /// the size of its dot.
    pub links: u32,
    pub x: f32,
    pub y: f32,
}

/// A graph ready to draw: its notes, its lines (pairs of indexes into
/// `nodes`, each pair once, whichever note holds the link) and how many
/// notes matched before the cap.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<[u32; 2]>,
    pub total: usize,
    /// For the graph of a note, the index of that note.
    pub center: Option<u32>,
}

/// The notes and lines of a graph, read from the vault but not laid out
/// yet: what is read while the vault is held.
#[derive(Debug)]
pub struct GraphParts {
    rows: Vec<NoteRow>,
    edges: Vec<[u32; 2]>,
    total: usize,
    center: Option<u32>,
}

impl GraphParts {
    /// Places the notes (see [`layout`]) and gives the graph to draw.
    pub fn lay_out(self) -> Graph {
        let at = layout::lay_out(self.rows.len(), &self.edges);
        let mut links = vec![0u32; self.rows.len()];
        for &[a, b] in &self.edges {
            links[a as usize] += 1;
            links[b as usize] += 1;
        }
        let nodes = self
            .rows
            .into_iter()
            .zip(at)
            .zip(links)
            .map(|((r, [x, y]), links)| GraphNode {
                id: r.id,
                title: r.title,
                folder_id: r.folder_id,
                kind: r.kind.as_str(),
                links,
                x,
                y,
            })
            .collect();
        Graph {
            nodes,
            edges: self.edges,
            total: self.total,
            center: self.center,
        }
    }
}

/// The lines among `rows`: each linked pair once, as indexes into `rows`,
/// in a fixed order. Links that leave `rows` are dropped.
fn lines(rows: &[NoteRow], pairs: &[(String, String)]) -> Vec<[u32; 2]> {
    let at: HashMap<&str, u32> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| (r.id.as_str(), i as u32))
        .collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (src, dst) in pairs {
        if let (Some(&a), Some(&b)) = (at.get(src.as_str()), at.get(dst.as_str())) {
            let pair = [a.min(b), a.max(b)];
            if seen.insert(pair) {
                out.push(pair);
            }
        }
    }
    out.sort_unstable();
    out
}

impl Workspace {
    /// The notes and lines of the whole-vault graph that `filter` lets in.
    /// Past [`MAX_GRAPH_NOTES`], the most linked notes are kept.
    pub fn vault_graph(&self, filter: &GraphFilter) -> Result<GraphParts> {
        let folders = match &filter.folder {
            None => None,
            Some(f) if f.is_empty() => Some(HashSet::new()),
            Some(f) => {
                self.require_folder(f)?;
                Some(self.folder_and_inside(f)?.into_iter().collect())
            }
        };
        let mut rows: Vec<NoteRow> = self
            .store
            .notes(None)?
            .into_iter()
            .filter(|r| match &folders {
                None => true,
                Some(set) => match &r.folder_id {
                    None => filter.folder.as_deref() == Some(""),
                    Some(id) => set.contains(id.as_str()),
                },
            })
            .filter(|r| filter.kinds.is_empty() || filter.kinds.contains(&r.kind))
            .filter(|r| filter.since.is_none_or(|t| r.updated_at >= t))
            .collect();
        // A fixed order, so the same vault always gives the same drawing.
        rows.sort_by(|a, b| a.id.cmp(&b.id));
        let pairs = self.store.note_link_pairs()?;
        let total = rows.len();
        let mut edges = lines(&rows, &pairs);
        if rows.len() > MAX_GRAPH_NOTES {
            let mut links = vec![0u32; rows.len()];
            for &[a, b] in &edges {
                links[a as usize] += 1;
                links[b as usize] += 1;
            }
            let mut keep: Vec<usize> = (0..rows.len()).collect();
            keep.sort_by_key(|&i| (std::cmp::Reverse(links[i]), i));
            keep.truncate(MAX_GRAPH_NOTES);
            keep.sort_unstable();
            let mut all: Vec<Option<NoteRow>> = rows.into_iter().map(Some).collect();
            rows = keep.into_iter().filter_map(|i| all[i].take()).collect();
            edges = lines(&rows, &pairs);
        }
        Ok(GraphParts {
            rows,
            edges,
            total,
            center: None,
        })
    }

    /// The notes and lines of the graph of note `id`: the note, the notes
    /// it links to or that link to it, and, when `steps` is 2, theirs too
    /// (nearest first, up to [`MAX_NOTE_GRAPH`] notes).
    pub fn note_graph(&self, id: &str, steps: u8) -> Result<GraphParts> {
        if !is_note_id(id) {
            return Err(CoreError::Invalid("not a note id".into()));
        }
        if !(1..=MAX_STEPS).contains(&steps) {
            return Err(CoreError::Invalid(
                "the graph of a note reaches 1 or 2 steps".into(),
            ));
        }
        let me = match self.store.note(id) {
            Ok(r) if r.kind.is_note() && r.trashed_at.is_none() => r,
            Ok(_) | Err(StoreError::NotFound(_)) => return Err(CoreError::NotFound(id.into())),
            Err(e) => return Err(e.into()),
        };
        let pairs = self.store.note_link_pairs()?;
        let mut next: HashMap<&str, Vec<&str>> = HashMap::new();
        for (a, b) in &pairs {
            next.entry(a.as_str()).or_default().push(b.as_str());
            next.entry(b.as_str()).or_default().push(a.as_str());
        }
        for list in next.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        // Breadth first: every note one step away before any two steps away.
        let mut reached: Vec<&str> = vec![me.id.as_str()];
        let mut seen: HashSet<&str> = HashSet::from([me.id.as_str()]);
        let mut queue = VecDeque::from([(me.id.as_str(), 0u8)]);
        let mut found = 1usize;
        while let Some((at, depth)) = queue.pop_front() {
            if depth == steps {
                continue;
            }
            for &n in next.get(at).map(Vec::as_slice).unwrap_or_default() {
                if seen.insert(n) {
                    // Past the cap a note is still walked, so the count says
                    // how many notes are really this close.
                    found += 1;
                    if reached.len() < MAX_NOTE_GRAPH {
                        reached.push(n);
                    }
                    queue.push_back((n, depth + 1));
                }
            }
        }
        let mut rows = Vec::with_capacity(reached.len());
        rows.push(me.clone());
        for n in &reached[1..] {
            // The link index lists only notes the vault holds outside the
            // trash, so each is there.
            rows.push(self.store.note(n)?);
        }
        let edges = lines(&rows, &pairs);
        Ok(GraphParts {
            rows,
            edges,
            total: found,
            center: Some(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::trabalho::work_time;

    use super::*;
    use crate::library::tests::ws;
    use crate::links::tests::{many_ids, note, plain_row};

    /// The titles of the graph's notes, sorted, and its lines as title pairs.
    fn shape(g: &Graph) -> (Vec<&str>, Vec<(&str, &str)>) {
        let mut titles: Vec<&str> = g.nodes.iter().map(|n| n.title.as_str()).collect();
        titles.sort_unstable();
        let mut lines: Vec<(&str, &str)> = g
            .edges
            .iter()
            .map(|&[a, b]| {
                let (a, b) = (&g.nodes[a as usize].title, &g.nodes[b as usize].title);
                if a < b {
                    (a.as_str(), b.as_str())
                } else {
                    (b.as_str(), a.as_str())
                }
            })
            .collect();
        lines.sort_unstable();
        (titles, lines)
    }

    fn link(id: &str) -> String {
        format!("[[qn:{id}]]")
    }

    #[test]
    fn the_vault_graph_draws_each_link_once_and_leaves_the_trash_out() {
        let (_d, mut w) = ws();
        let a = note(&mut w, "# A\n");
        let b = note(&mut w, &format!("# B\n{} {}", link(&a), link(&a)));
        // C links back to B: still one line between them.
        let c = note(
            &mut w,
            &format!("# C\n{} {}", link(&b), link(&c_placeholder())),
        );
        w.set_note_text(&a, &format!("# A\n{}", link(&b))).unwrap();
        let gone = note(&mut w, &format!("# Lixo\n{}", link(&a)));
        w.trash_note(&gone).unwrap();
        let g = w.vault_graph(&GraphFilter::default()).unwrap().lay_out();
        let (titles, lines) = shape(&g);
        assert_eq!(titles, ["A", "B", "C"]);
        assert_eq!(lines, [("A", "B"), ("B", "C")]);
        assert_eq!(g.total, 3);
        let b_node = g.nodes.iter().find(|n| n.id == b).unwrap();
        assert_eq!(b_node.links, 2);
        assert_eq!(g.nodes.iter().find(|n| n.id == c).unwrap().links, 1);
        assert_eq!(g.center, None);
    }

    /// A note id the vault does not hold (a note shared by someone else).
    fn c_placeholder() -> String {
        "00000000-0000-4000-8000-00000000abcd".into()
    }

    #[test]
    fn a_link_to_itself_or_to_a_note_the_vault_lacks_draws_no_line() {
        let (_d, mut w) = ws();
        let a = note(&mut w, "# A\n");
        w.set_note_text(&a, &format!("# A\n{} {}", link(&a), link(&c_placeholder())))
            .unwrap();
        let g = w.vault_graph(&GraphFilter::default()).unwrap().lay_out();
        assert_eq!(shape(&g), (vec!["A"], vec![]));
    }

    #[test]
    fn the_folder_filter_takes_the_folders_inside_and_the_root_alone() {
        let (_d, mut w) = ws();
        let top = w.create_folder("Tese", None).unwrap().id;
        let inner = w.create_folder("Capítulos", Some(&top)).unwrap().id;
        let elsewhere = w.create_folder("Outra", None).unwrap().id;
        let a = note(&mut w, "# Na tese\n");
        w.rename_note_folder(&a, Some(&top)).unwrap();
        let b = note(&mut w, &format!("# No capítulo\n{}", link(&a)));
        w.rename_note_folder(&b, Some(&inner)).unwrap();
        let c = note(&mut w, &format!("# Fora\n{}", link(&a)));
        w.rename_note_folder(&c, Some(&elsewhere)).unwrap();
        note(&mut w, &format!("# Solta\n{}", link(&b)));
        let only = |folder: &str| GraphFilter {
            folder: Some(folder.into()),
            ..GraphFilter::default()
        };
        let g = w.vault_graph(&only(&top)).unwrap().lay_out();
        assert_eq!(
            shape(&g),
            (
                vec!["Na tese", "No capítulo"],
                vec![("Na tese", "No capítulo")]
            )
        );
        let g = w.vault_graph(&only("")).unwrap().lay_out();
        assert_eq!(shape(&g), (vec!["Solta"], vec![]));
        let missing = only("00000000-0000-4000-8000-000000000000");
        assert!(matches!(
            w.vault_graph(&missing),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn the_kind_and_date_filters_keep_only_what_matches() {
        let (_d, mut w) = ws();
        let text = note(&mut w, "# Texto\n");
        let table = w.create_note(None, NoteKind::Table).unwrap().id;
        let kinds = GraphFilter {
            kinds: vec![NoteKind::Table],
            ..GraphFilter::default()
        };
        let g = w.vault_graph(&kinds).unwrap().lay_out();
        assert_eq!(g.nodes.len(), 1);
        assert_eq!(g.nodes[0].id, table);
        assert_eq!(g.nodes[0].kind, "table");
        let mut old = w.store.note(&text).unwrap();
        old.updated_at = 1_000;
        w.store.put_note(&old).unwrap();
        let recent = GraphFilter {
            since: Some(2_000),
            ..GraphFilter::default()
        };
        let g = w.vault_graph(&recent).unwrap().lay_out();
        assert_eq!(
            g.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            [table.as_str()]
        );
    }

    #[test]
    fn the_graph_of_a_note_reaches_one_or_two_steps_either_way() {
        let (_d, mut w) = ws();
        let center = note(&mut w, "# Centro\n");
        let out = note(&mut w, "# Vizinha\n");
        w.set_note_text(&center, &format!("# Centro\n{}", link(&out)))
            .unwrap();
        // Links in: "Aponta" links to the centre.
        note(&mut w, &format!("# Aponta\n{}", link(&center)));
        let far = note(&mut w, "# Longe\n");
        w.set_note_text(&out, &format!("# Vizinha\n{}", link(&far)))
            .unwrap();
        note(&mut w, &format!("# Mais longe\n{}", link(&far)));
        let one = w.note_graph(&center, 1).unwrap().lay_out();
        assert_eq!(
            shape(&one),
            (
                vec!["Aponta", "Centro", "Vizinha"],
                vec![("Aponta", "Centro"), ("Centro", "Vizinha")]
            )
        );
        assert_eq!(one.center, Some(0));
        assert_eq!(one.nodes[0].id, center);
        let two = w.note_graph(&center, 2).unwrap().lay_out();
        assert_eq!(
            shape(&two).0,
            ["Aponta", "Centro", "Longe", "Vizinha"],
            "three steps away is left out"
        );
        assert_eq!(two.total, 4);
    }

    #[test]
    fn the_graph_of_a_note_refuses_what_it_cannot_draw() {
        let (_d, mut w) = ws();
        let a = note(&mut w, "# A\n");
        assert!(matches!(w.note_graph("x", 1), Err(CoreError::Invalid(_))));
        assert!(matches!(w.note_graph(&a, 0), Err(CoreError::Invalid(_))));
        assert!(matches!(w.note_graph(&a, 3), Err(CoreError::Invalid(_))));
        w.trash_note(&a).unwrap();
        assert!(matches!(w.note_graph(&a, 1), Err(CoreError::NotFound(_))));
        assert!(matches!(
            w.note_graph(&c_placeholder(), 1),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn the_graph_of_a_hub_stops_at_the_cap_and_counts_the_rest() {
        let (_d, mut w) = ws();
        let hub = note(&mut w, "# Hub\n");
        let ids = many_ids(MAX_NOTE_GRAPH + 5);
        fill(&mut w, &ids, |_| vec![hub.clone()]);
        // Two steps away, behind a spoke that did not fit.
        let far = ["00000000-0000-4000-9000-000000000000".to_owned()];
        fill(&mut w, &far, |_| vec![ids[ids.len() - 1].clone()]);
        let g = w.note_graph(&hub, 1).unwrap().lay_out();
        assert_eq!(g.nodes.len(), MAX_NOTE_GRAPH);
        assert_eq!(g.total, MAX_NOTE_GRAPH + 6);
        assert_eq!(g.edges.len(), MAX_NOTE_GRAPH - 1);
        // The count reaches past the cap: the far note is counted too.
        let g = w.note_graph(&hub, 2).unwrap().lay_out();
        assert_eq!(g.nodes.len(), MAX_NOTE_GRAPH);
        assert_eq!(g.total, MAX_NOTE_GRAPH + 7);
    }

    /// Puts `ids` in the vault as plain text notes, note `i` linking to the
    /// notes `to(i)` names.
    fn fill(w: &mut Workspace, ids: &[String], to: impl Fn(usize) -> Vec<String>) {
        w.store
            .transaction(|st| {
                for (i, id) in ids.iter().enumerate() {
                    st.put_note(&plain_row(id, i))?;
                    st.set_links(id, crate::links::FROM_TEXT, &to(i))?;
                }
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn the_vault_graph_of_ten_thousand_notes_is_read_quickly() {
        // The phase's measure of done is that the graph of a 10,000-note
        // vault opens and moves without stalling. Reading it is timed here;
        // the layout is timed in an optimised build (see the plan), since
        // this crate's tests run without optimisation.
        let (_d, mut w) = ws();
        let ids = many_ids(10_000);
        fill(&mut w, &ids, |i| {
            [1, 7, 31]
                .iter()
                .map(|k| ids[(i * k + 13) % ids.len()].clone())
                .collect()
        });
        // The work is timed, not the wall clock: CI runs hundreds of tests
        // at once on a few cores, and a read there can wait its turn for
        // far longer than it works (1.7 s against 0.15 s alone, even as the
        // fastest of three). The bound stays the same; only the waiting is
        // left out (crate::trabalho). The fastest of three reads still
        // leaves out a cold cache.
        let mut took = std::time::Duration::MAX;
        for _ in 0..3 {
            let (parts, work) = work_time(|| w.vault_graph(&GraphFilter::default()).unwrap());
            took = took.min(work);
            assert_eq!(parts.rows.len(), 10_000);
            assert!(parts.edges.len() > 20_000);
        }
        assert!(took.as_millis() < 1_000, "reading took {took:?}");
    }
}
