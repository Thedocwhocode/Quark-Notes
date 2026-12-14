//! The interactive editor: tools, selection, gestures, undo and the list of
//! changes the host must persist. Coordinates coming in are screen pixels
//! (CSS px relative to the canvas); the scene lives in world units.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use serde::Serialize;

use crate::bind::{self, End};
use crate::card::{
    CARD_GAP, CARD_HEIGHT, CARD_WIDTH, CardText, CardView, MAX_CARDS_AT_ONCE, card_note,
    card_text_cmds, mark_card,
};
use crate::geom::{Pt, Rect, dist_to_polyline, ellipse_hit, point_in_polygon, pt, snap_angle};
use crate::model::{
    Element, FillStyle, Kind, LINE_HEIGHT, StrokeStyle, Style, TextAlign, font_css,
};
use crate::render::{Cmd, parse_color, text_size};
use crate::zindex::{key_between, spread};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Select,
    Hand,
    Rectangle,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Freedraw,
    Text,
    Eraser,
}

impl Tool {
    /// The tool for its name as the toolbar sends it (`"select"`, `"arrow"`...).
    pub fn parse(s: &str) -> Option<Tool> {
        Some(match s {
            "select" => Tool::Select,
            "hand" => Tool::Hand,
            "rectangle" => Tool::Rectangle,
            "diamond" => Tool::Diamond,
            "ellipse" => Tool::Ellipse,
            "arrow" => Tool::Arrow,
            "line" => Tool::Line,
            "freedraw" => Tool::Freedraw,
            "text" => Tool::Text,
            "eraser" => Tool::Eraser,
            _ => return None,
        })
    }

    /// The element kind a drag-to-draw tool creates; `None` for tools that
    /// don't draw by dragging (select, hand, free hand, text, eraser).
    fn shape(self) -> Option<Kind> {
        Some(match self {
            Tool::Rectangle => Kind::Rectangle,
            Tool::Diamond => Kind::Diamond,
            Tool::Ellipse => Kind::Ellipse,
            Tool::Arrow => Kind::Arrow,
            Tool::Line => Kind::Line,
            _ => return None,
        })
    }
}

/// What the host must write to storage (or send to collaborators).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Put(String),
    Remove(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Handle {
    N,
    S,
    E,
    W,
    NE,
    NW,
    SE,
    SW,
    Rotate,
    Point(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// World coordinate shown at the canvas' top-left corner.
    pub scroll: Pt,
    pub zoom: f64,
    pub size: Pt,
}

impl Viewport {
    /// A screen point in world coordinates.
    pub fn to_world(&self, s: Pt) -> Pt {
        s * (1.0 / self.zoom) + self.scroll
    }

    /// A world point in screen coordinates; the inverse of [`Viewport::to_world`].
    pub fn to_screen(&self, w: Pt) -> Pt {
        (w - self.scroll) * self.zoom
    }

    /// The part of the world the screen shows.
    pub fn world_rect(&self) -> Rect {
        Rect::from_points(self.scroll, self.to_world(self.size))
    }
}

pub const MIN_ZOOM: f64 = 0.1;
pub const MAX_ZOOM: f64 = 30.0;
const HANDLE_HIT: f64 = 9.0;
const ROTATE_OFFSET: f64 = 26.0;
const SEL_PAD: f64 = 6.0;

/// The host overlays a text box here while the user types.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextEdit {
    pub id: String,
    pub text: String,
    /// Screen position of the element's centre, plus its size on screen.
    pub center_x: f64,
    pub center_y: f64,
    pub width: f64,
    pub height: f64,
    pub angle: f64,
    pub font_family: String,
    pub font_size: f64,
    pub line_height: f64,
    pub color: String,
    pub align: TextAlign,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SelectionBox {
    /// Screen-space corners, clockwise from top-left.
    pub corners: [Pt; 4],
    pub handles: Vec<(Handle, Pt)>,
    pub dashed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub boxes: Vec<SelectionBox>,
    pub marquee: Option<[Pt; 2]>,
}

#[derive(Clone, Debug)]
enum Gesture {
    None,
    Pan {
        last: Pt,
    },
    Create {
        id: String,
        start: Pt,
    },
    Freedraw {
        id: String,
    },
    Move {
        start: Pt,
        originals: Vec<Element>,
    },
    Resize {
        handle: Handle,
        originals: Vec<Element>,
        group: Rect,
        offset: Pt,
    },
    Rotate {
        start: Pt,
        center: Pt,
        originals: Vec<Element>,
    },
    MovePoint {
        id: String,
        index: usize,
        original: Box<Element>,
        /// How far the pointer was from the point when grabbed, so a click
        /// a little off the handle's centre does not make the point jump.
        offset: Pt,
    },
    Marquee {
        start: Pt,
        current: Pt,
        base: Vec<String>,
    },
    Erase {
        hits: HashSet<String>,
    },
}

type Measure = Box<dyn Fn(&str, &str) -> f64>;

#[derive(Clone, Debug, Default)]
struct HistoryEntry {
    items: Vec<(String, Option<Element>, Option<Element>)>,
    selection_before: Vec<String>,
    selection_after: Vec<String>,
}

/// A shape as the loose actions list it: the id of its outline (or of
/// its text, for a lone text), what it is, the words written in it, and
/// the ids of every element that moves with it, sorted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ShapeInfo {
    pub id: String,
    pub kind: &'static str,
    pub label: String,
    pub members: Vec<String>,
}

/// A shape as handed back to [`Editor::apply_actions`]: its id and the
/// elements it held when it was listed. Should another element have
/// joined it since (a label synced in from another device) or one left
/// it, the list is out of date and nothing is changed.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct ListedShape {
    pub id: String,
    pub members: Vec<String>,
}

pub struct Editor {
    els: Vec<Element>,
    pub selection: Vec<String>,
    pub tool: Tool,
    pub tool_locked: bool,
    pub style: Style,
    pub view: Viewport,
    gesture: Gesture,
    undo: Vec<HistoryEntry>,
    redo: Vec<HistoryEntry>,
    pending: HashMap<String, Option<Element>>,
    pending_order: Vec<String>,
    pending_selection: Option<Vec<String>>,
    changes: Vec<Change>,
    rng: u64,
    editing: Option<String>,
    /// The text being typed as the label of a shape (double-click on it),
    /// with that shape's id: once it has words, the two are grouped.
    label_of: Option<(String, String)>,
    text_request: Option<TextEdit>,
    /// The note of the card the user asked to open (double click, or
    /// Enter on a picked card); the host polls it, as it does texts.
    card_request: Option<String>,
    /// What each card writes inside its box, by note id, as the host last
    /// handed it in; `card_round` goes up each time it changes, so the
    /// drawing of every card's text is made again.
    card_texts: HashMap<String, CardText>,
    card_round: u64,
    measure: Measure,
    space: bool,
    last_pointer: Pt,
    pub dirty: bool,
}

/// A rough text width (0.55 of the font size per character), used until
/// the host gives a real measure with [`Editor::set_measure`].
fn approx_measure(font: &str, line: &str) -> f64 {
    let size: f64 = font
        .split("px")
        .next()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(20.0);
    line.chars().count() as f64 * size * 0.55
}

impl Editor {
    /// An empty editor at 100% zoom with the select tool; `seed` starts the
    /// random ids and stroke seeds.
    pub fn new(seed: u64) -> Editor {
        Editor {
            els: Vec::new(),
            selection: Vec::new(),
            tool: Tool::Select,
            tool_locked: false,
            style: Style::default(),
            view: Viewport {
                scroll: pt(0.0, 0.0),
                zoom: 1.0,
                size: pt(800.0, 600.0),
            },
            gesture: Gesture::None,
            undo: Vec::new(),
            redo: Vec::new(),
            pending: HashMap::new(),
            pending_order: Vec::new(),
            pending_selection: None,
            changes: Vec::new(),
            rng: seed | 1,
            editing: None,
            label_of: None,
            text_request: None,
            card_request: None,
            card_texts: HashMap::new(),
            card_round: 0,
            measure: Box::new(approx_measure),
            space: false,
            last_pointer: pt(0.0, 0.0),
            dirty: true,
        }
    }

    /// Sets how text is measured: `m(font, line)` gives the line's width.
    pub fn set_measure(&mut self, m: impl Fn(&str, &str) -> f64 + 'static) {
        self.measure = Box::new(m);
    }

    // ---- randomness and ids ----

    /// The next pseudo-random number (xorshift64*).
    fn next(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A new 20-character element id from the random stream.
    fn new_id(&mut self) -> String {
        const A: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
        let mut s = String::with_capacity(20);
        let (mut a, mut b) = (self.next(), self.next());
        for i in 0..20 {
            let v = if i < 10 { &mut a } else { &mut b };
            s.push(A[(*v % 62) as usize] as char);
            *v /= 62;
        }
        s
    }

    // ---- scene access ----

    /// The elements in drawing order.
    pub fn elements(&self) -> &[Element] {
        &self.els
    }

    /// The element with this id.
    pub fn get(&self, id: &str) -> Option<&Element> {
        self.els.iter().find(|e| e.id == id)
    }

    /// The position of the element with this id.
    fn index_of(&self, id: &str) -> Option<usize> {
        self.els.iter().position(|e| e.id == id)
    }

    /// Puts the elements back in drawing order (z key, then id).
    fn sort(&mut self) {
        self.els
            .sort_by(|a, b| a.z.cmp(&b.z).then_with(|| a.id.cmp(&b.id)));
    }

    /// Replaces the whole scene (opening a drawing). Clears history.
    pub fn load(&mut self, mut elements: Vec<Element>) {
        elements.retain(|e| !e.is_deleted);
        self.els = elements;
        self.order_keys();
        self.selection.clear();
        self.undo.clear();
        self.redo.clear();
        self.pending.clear();
        self.pending_order.clear();
        self.changes.clear();
        self.gesture = Gesture::None;
        self.editing = None;
        self.label_of = None;
        self.text_request = None;
        self.dirty = true;
    }

    /// Sorts the scene and gives elements without an order key one, in
    /// memory; they are written back the next time each element changes.
    fn order_keys(&mut self) {
        self.sort();
        if self.els.iter().any(|e| e.z.is_none()) {
            let keys = spread(self.els.len());
            for (e, k) in self.els.iter_mut().zip(keys) {
                if e.z.is_none() {
                    e.z = Some(k);
                }
            }
            self.sort();
        }
    }

    /// Whether the user is in the middle of something (a drag, typing, a
    /// change not yet taken) that reloading the scene would cut short.
    pub fn busy(&self) -> bool {
        !matches!(self.gesture, Gesture::None)
            || self.editing.is_some()
            || !self.pending.is_empty()
            || !self.changes.is_empty()
    }

    /// Takes the scene the vault holds after a sync. The vault has already
    /// merged every device's edits, so it wins over the copy in memory, even
    /// where a version number says otherwise. The view, the history of
    /// elements nobody else touched and the part of the selection that still
    /// exists are kept. While the user is
    /// busy nothing changes and this returns false, to be tried again.
    pub fn reload_stored(&mut self, mut elements: Vec<Element>) -> bool {
        if self.busy() {
            return false;
        }
        elements.retain(|e| !e.is_deleted);
        // Undo steps that touch an element someone else changed would put
        // back a copy from before the merge. Drop those parts of the history
        // and keep the rest: undo stays useful without undoing a colleague.
        let old: HashMap<&str, &Element> = self.els.iter().map(|e| (e.id.as_str(), e)).collect();
        let new: HashMap<&str, &Element> = elements.iter().map(|e| (e.id.as_str(), e)).collect();
        let changed: HashSet<String> = old
            .keys()
            .chain(new.keys())
            .filter(|id| old.get(*id) != new.get(*id))
            .map(std::string::ToString::to_string)
            .collect();
        if !changed.is_empty() {
            for stack in [&mut self.undo, &mut self.redo] {
                for entry in stack.iter_mut() {
                    entry.items.retain(|(id, _, _)| !changed.contains(id));
                }
                stack.retain(|entry| !entry.items.is_empty());
            }
        }
        self.els = elements;
        self.order_keys();
        let ids: HashSet<&str> = self.els.iter().map(|e| e.id.as_str()).collect();
        self.selection.retain(|s| ids.contains(s.as_str()));
        self.dirty = true;
        true
    }

    /// An element changed elsewhere (another window or a collaborator).
    pub fn apply_remote_put(&mut self, e: Element) {
        if e.is_deleted {
            self.apply_remote_remove(&e.id);
            return;
        }
        match self.index_of(&e.id) {
            Some(i) if self.els[i].version > e.version => return,
            Some(i) => self.els[i] = e,
            None => self.els.push(e),
        }
        self.sort();
        self.dirty = true;
    }

    /// Removes an element another device deleted, without recording it for undo.
    pub fn apply_remote_remove(&mut self, id: &str) {
        self.els.retain(|e| e.id != id);
        self.selection.retain(|s| s != id);
        self.dirty = true;
    }

    // ---- change tracking ----

    /// Remembers an element's state (and the selection) before the first
    /// change in the current step, so the step can be undone.
    fn touch(&mut self, id: &str) {
        if !self.pending.contains_key(id) {
            let before = self.get(id).cloned();
            self.pending.insert(id.to_owned(), before);
            self.pending_order.push(id.to_owned());
        }
        if self.pending_selection.is_none() {
            self.pending_selection = Some(self.selection.clone());
        }
    }

    /// Marks an element as changed: a new version and a new version nonce.
    fn bump(&mut self, e: &mut Element) {
        e.version += 1;
        e.version_nonce = self.next() >> 11;
    }

    /// Inserts or replaces an element, recording it for undo.
    fn put(&mut self, mut e: Element) {
        self.touch(&e.id);
        self.bump(&mut e);
        match self.index_of(&e.id) {
            Some(i) => {
                let z_changed = self.els[i].z != e.z;
                self.els[i] = e;
                if z_changed {
                    self.sort();
                }
            }
            None => {
                if e.z.is_none() {
                    e.z = key_between(self.els.last().and_then(|l| l.z.as_deref()), None);
                }
                self.els.push(e);
                self.sort();
            }
        }
        self.dirty = true;
    }

    /// Deletes an element, recording it for undo.
    fn remove(&mut self, id: &str) {
        if self.get(id).is_none() {
            return;
        }
        self.touch(id);
        self.els.retain(|e| e.id != id);
        self.selection.retain(|s| s != id);
        self.dirty = true;
    }

    /// Closes the current operation into one undo step and queues changes.
    fn commit(&mut self) {
        self.settle_arrows();
        let order = std::mem::take(&mut self.pending_order);
        let mut pending = std::mem::take(&mut self.pending);
        let mut entry = HistoryEntry {
            selection_before: self.pending_selection.take().unwrap_or_default(),
            selection_after: self.selection.clone(),
            ..Default::default()
        };
        for id in order {
            let before = pending.remove(&id).flatten();
            let after = self.get(&id).cloned();
            if before == after {
                continue;
            }
            match &after {
                Some(_) => self.changes.push(Change::Put(id.clone())),
                None if before.is_some() => self.changes.push(Change::Remove(id.clone())),
                None => continue,
            }
            entry.items.push((id, before, after));
        }
        if !entry.items.is_empty() {
            self.undo.push(entry);
            self.redo.clear();
            if self.undo.len() > 500 {
                self.undo.remove(0);
            }
        }
    }

    // ---- arrows held to note cards (phase 18, deliverable 4b) ----

    /// The topmost note card under world point `p` (within the gap a held
    /// end keeps from the edge, plus the pointer's reach), other than the
    /// one with id `skip`. The same reach as [`Self::settle_arrows`] lets
    /// go with, so a held end clicked or nudged at any zoom stays held.
    fn card_under(&self, p: Pt, skip: Option<&str>) -> Option<&Element> {
        let reach = bind::GAP + self.tolerance();
        self.els
            .iter()
            .rev()
            .filter(|c| Some(c.id.as_str()) != skip)
            .find(|c| bind::on_card(c, p, reach))
    }

    /// Holds end `end` of arrow `id` to the card under it, or lets it go
    /// when it is over none. The other end's card is skipped, so an arrow
    /// never holds to the same card at both ends.
    fn hold_end(&mut self, id: &str, end: End) {
        let Some(a) = self.get(id).filter(|e| e.kind == Kind::Arrow) else {
            return;
        };
        let Some(p) = bind::end_point(a, end) else {
            return;
        };
        let card = self
            .card_under(p, bind::bound(a, end.other()))
            .map(|c| c.id.clone());
        // An end held to a plain shape (from an Excalidraw drawing) keeps
        // it unless it is dragged onto a card, as `settle_arrows` keeps it.
        let plain = bind::bound(a, end)
            .and_then(|c| self.get(c))
            .is_some_and(|c| card_note(c).is_none());
        if card.is_none() && plain {
            return;
        }
        if bind::bound(a, end) != card.as_deref() {
            let mut a = a.clone();
            bind::set_bound(&mut a, end, card.as_deref());
            self.put_versioned(a);
        }
    }

    /// The cards to outline while an arrow is drawn (where it starts and
    /// where it would end) or while one of its ends is dragged.
    fn arrow_targets(&self) -> Vec<&Element> {
        match &self.gesture {
            Gesture::Create { id, start } => {
                let Some(a) = self.get(id).filter(|e| e.kind == Kind::Arrow) else {
                    return vec![];
                };
                let from = self.card_under(*start, None);
                let to = bind::end_point(a, End::End)
                    .and_then(|p| self.card_under(p, from.map(|c| c.id.as_str())));
                from.into_iter().chain(to).collect()
            }
            Gesture::MovePoint { id, index, .. } => {
                let Some(a) = self.get(id).filter(|e| e.kind == Kind::Arrow) else {
                    return vec![];
                };
                let Some(end) = End::at(*index, a.points.len()) else {
                    return vec![];
                };
                bind::end_point(a, end)
                    .and_then(|p| self.card_under(p, bind::bound(a, end.other())))
                    .into_iter()
                    .collect()
            }
            _ => vec![],
        }
    }

    /// While cards move, resize or turn (`moving`), the arrows held to
    /// them follow. An arrow moving with them is left alone: it moves as
    /// the user drags it, and lets go at the end if it left its card.
    fn follow_cards(&mut self, moving: &[Element]) {
        let ids: HashSet<&str> = moving.iter().map(|e| e.id.as_str()).collect();
        let cards: HashSet<&str> = moving
            .iter()
            .filter(|e| card_note(e).is_some())
            .map(|e| e.id.as_str())
            .collect();
        if cards.is_empty() {
            return;
        }
        let held: Vec<String> = self
            .els
            .iter()
            .filter(|a| !ids.contains(a.id.as_str()))
            .filter(|a| bind::holds_any(a, |c| cards.contains(c)))
            .map(|a| a.id.clone())
            .collect();
        self.reroute(&held);
    }

    /// Places the held ends of arrows `ids` on the edges of their cards.
    fn reroute(&mut self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        // `bind::rerouted` holds an end only to a note card, so the map
        // need not be sorted here.
        let cards: HashMap<&str, &Element> = self.els.iter().map(|e| (e.id.as_str(), e)).collect();
        let moved: Vec<Element> = ids
            .iter()
            .filter_map(|id| self.get(id))
            .filter_map(|a| bind::rerouted(a, &cards))
            .collect();
        for a in moved {
            self.put_versioned(a);
        }
    }

    /// Before a step closes: an end this step moved off its card (the
    /// card itself left as it was) lets go of it, and every arrow held to a card changed in it (or changed
    /// itself) is placed on its cards' edges again. Only an end the step
    /// moved can let go, so an arrow left out of place by another device
    /// (one that moved the card but not the arrow) snaps back instead of
    /// letting go when it is only restyled here. An end held to something
    /// that is not a note card (an arrow from an Excalidraw drawing, held
    /// to a plain shape) keeps its binding as it came. A held end whose
    /// card is gone (deleted) stays held, so undoing the delete brings the
    /// link back with the card.
    fn settle_arrows(&mut self) {
        if self.pending_order.is_empty() {
            return;
        }
        let slack = bind::GAP + self.tolerance();
        let touched: HashSet<String> = self.pending_order.iter().cloned().collect();
        let mut released = Vec::new();
        for a in self.els.iter().filter(|e| touched.contains(&e.id)) {
            for end in [End::Start, End::End] {
                let Some(cid) = bind::bound(a, end) else {
                    continue;
                };
                let now = bind::end_point(a, end);
                // Where the end was when the step began (none: drawn now).
                let moved = match self.pending.get(&a.id) {
                    Some(Some(before)) => bind::end_point(before, end) != now,
                    _ => true,
                };
                // A card changed in the same step (moved, resized or turned
                // with the arrow) keeps the end: it is placed on the card's
                // edge again below, however far the shared change took it.
                let left = match (self.get(cid), now) {
                    (Some(c), Some(p))
                        if moved && !touched.contains(cid) && card_note(c).is_some() =>
                    {
                        !bind::on_card(c, p, slack)
                    }
                    _ => false,
                };
                if left {
                    released.push((a.id.clone(), end));
                }
            }
        }
        for (id, end) in released {
            if let Some(mut a) = self.get(&id).cloned() {
                bind::set_bound(&mut a, end, None);
                self.put_versioned(a);
            }
        }
        let ids: Vec<String> = self
            .els
            .iter()
            .filter(|a| bind::is_bound(a))
            .filter(|a| touched.contains(&a.id) || bind::holds_any(a, |c| touched.contains(c)))
            .map(|a| a.id.clone())
            .collect();
        self.reroute(&ids);
    }

    /// The elements changed since the last call, for saving and syncing,
    /// with repeated changes to the same element kept once (the last).
    pub fn take_changes(&mut self) -> Vec<Change> {
        // Collapse repeated writes to the same id, keeping the last.
        let mut seen = HashSet::new();
        let mut out: Vec<Change> = std::mem::take(&mut self.changes)
            .into_iter()
            .rev()
            .filter(|c| match c {
                Change::Put(id) | Change::Remove(id) => seen.insert(id.clone()),
            })
            .collect();
        out.reverse();
        out
    }

    /// Puts back saved element states (undo or redo): each one replaces the
    /// current element, with a version above the current one so it wins on
    /// other devices, or deletes it when the saved state is `None`.
    fn restore(&mut self, items: Vec<(String, Option<Element>)>, selection: Vec<String>) {
        for (id, state) in items {
            match state {
                Some(mut e) => {
                    let cur_version = self.get(&id).map(|c| c.version).unwrap_or(e.version);
                    e.version = cur_version.max(e.version);
                    self.bump(&mut e);
                    match self.index_of(&id) {
                        Some(i) => self.els[i] = e,
                        None => self.els.push(e),
                    }
                    self.changes.push(Change::Put(id));
                }
                None => {
                    if self.index_of(&id).is_some() {
                        self.els.retain(|e| e.id != id);
                        self.changes.push(Change::Remove(id));
                    }
                }
            }
        }
        self.sort();
        self.selection = selection
            .into_iter()
            .filter(|s| self.get(s).is_some())
            .collect();
        self.dirty = true;
    }

    /// Whether there is a step to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is a step to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Undoes the last step; does nothing during a gesture or text edit.
    pub fn undo(&mut self) {
        if !matches!(self.gesture, Gesture::None) || self.editing.is_some() {
            return;
        }
        if let Some(entry) = self.undo.pop() {
            let items = entry
                .items
                .iter()
                .rev()
                .map(|(id, before, _)| (id.clone(), before.clone()))
                .collect();
            self.restore(items, entry.selection_before.clone());
            self.redo.push(entry);
        }
    }

    /// Redoes the last undone step; does nothing during a gesture or text edit.
    pub fn redo(&mut self) {
        if !matches!(self.gesture, Gesture::None) || self.editing.is_some() {
            return;
        }
        if let Some(entry) = self.redo.pop() {
            let items = entry
                .items
                .iter()
                .map(|(id, _, after)| (id.clone(), after.clone()))
                .collect();
            self.restore(items, entry.selection_after.clone());
            self.undo.push(entry);
        }
    }

    // ---- hit testing ----

    /// How near the pointer must be to hit a stroke: 8 screen pixels in world units.
    fn tolerance(&self) -> f64 {
        8.0 / self.view.zoom
    }

    /// Whether world point `p` touches the element: its outline within `tol`
    /// (plus half the stroke), or anywhere inside a filled shape.
    pub fn hit(e: &Element, p: Pt, tol: f64) -> bool {
        if e.is_deleted {
            return false;
        }
        let q = e.to_local(p);
        let sw = e.stroke_width / 2.0;
        let filled = parse_color(&e.background_color).is_some();
        match e.kind {
            Kind::Rectangle | Kind::Diamond => {
                let (w, h) = (e.width, e.height);
                let poly: Vec<Pt> = if e.kind == Kind::Rectangle {
                    vec![pt(0.0, 0.0), pt(w, 0.0), pt(w, h), pt(0.0, h)]
                } else {
                    vec![
                        pt(w / 2.0, 0.0),
                        pt(w, h / 2.0),
                        pt(w / 2.0, h),
                        pt(0.0, h / 2.0),
                    ]
                };
                dist_to_polyline(q, &poly, true) <= tol + sw
                    || (filled && point_in_polygon(q, &poly))
            }
            Kind::Ellipse => {
                let (d, inside) = ellipse_hit(q, e.width, e.height);
                d <= tol + sw || (filled && inside)
            }
            Kind::Text => e.local_bounds().inflate(tol).contains(q),
            Kind::Line | Kind::Arrow | Kind::Freedraw => {
                dist_to_polyline(q, &e.local_points(), false) <= tol + sw * 1.5
            }
        }
    }

    /// Topmost element under a world point.
    pub fn element_at(&self, p: Pt) -> Option<String> {
        let tol = self.tolerance();
        self.els
            .iter()
            .rev()
            .find(|e| !e.locked && Self::hit(e, p, tol))
            .map(|e| e.id.clone())
    }

    /// Copies of the selected elements, in drawing order.
    fn selected(&self) -> Vec<Element> {
        self.els
            .iter()
            .filter(|e| self.selection.contains(&e.id))
            .cloned()
            .collect()
    }

    /// The world box around the whole selection.
    fn selection_bounds(&self) -> Option<Rect> {
        self.selected()
            .iter()
            .map(Element::world_bounds)
            .reduce(Rect::union)
    }

    /// Whether the element is edited by its points (lines, arrows) rather than a box.
    fn uses_point_handles(e: &Element) -> bool {
        matches!(e.kind, Kind::Line | Kind::Arrow)
    }

    /// Handles of the current selection in screen space.
    /// Handles of the current selection in screen space: one per point for a
    /// line or arrow; corners, side handles (when big enough, not for text)
    /// and rotation for one shape; corners and rotation for several.
    fn handles(&self) -> Vec<(Handle, Pt)> {
        let sel = self.selected();
        let z = self.view.zoom;
        match sel.as_slice() {
            [] => vec![],
            [e] if Self::uses_point_handles(e) => e
                .world_points()
                .into_iter()
                .enumerate()
                .map(|(i, p)| (Handle::Point(i), self.view.to_screen(p)))
                .collect(),
            [e] => {
                let b = e.local_bounds().inflate(SEL_PAD / z);
                let (l, t, r, bt) = (b.min.x, b.min.y, b.max.x, b.max.y);
                let (cx, cy) = (b.center().x, b.center().y);
                let mut hs = vec![
                    (Handle::NW, pt(l, t)),
                    (Handle::NE, pt(r, t)),
                    (Handle::SE, pt(r, bt)),
                    (Handle::SW, pt(l, bt)),
                ];
                let big = b.width() * z > 40.0 && b.height() * z > 40.0;
                if e.kind != Kind::Text && big {
                    hs.extend([
                        (Handle::N, pt(cx, t)),
                        (Handle::S, pt(cx, bt)),
                        (Handle::E, pt(r, cy)),
                        (Handle::W, pt(l, cy)),
                    ]);
                }
                hs.push((Handle::Rotate, pt(cx, t - ROTATE_OFFSET / z)));
                hs.into_iter()
                    .map(|(h, p)| (h, self.view.to_screen(e.to_world(p))))
                    .collect()
            }
            _ => {
                let b = self
                    .selection_bounds()
                    .expect("non-empty")
                    .inflate(SEL_PAD / z);
                let mut hs = vec![
                    (Handle::NW, b.min),
                    (Handle::NE, pt(b.max.x, b.min.y)),
                    (Handle::SE, b.max),
                    (Handle::SW, pt(b.min.x, b.max.y)),
                ];
                hs.push((
                    Handle::Rotate,
                    pt(b.center().x, b.min.y - ROTATE_OFFSET / z),
                ));
                hs.into_iter()
                    .map(|(h, p)| (h, self.view.to_screen(p)))
                    .collect()
            }
        }
    }

    /// The handle under screen point `s`, when the select tool is on and
    /// nothing selected is locked.
    fn handle_at(&self, s: Pt) -> Option<Handle> {
        if self.tool != Tool::Select || self.selected().iter().any(|e| e.locked) {
            return None;
        }
        self.handles()
            .into_iter()
            .find(|(_, p)| p.dist(s) <= HANDLE_HIT)
            .map(|(h, _)| h)
    }

    // ---- pointer input ----

    /// Holding space turns any drag into panning.
    pub fn set_space(&mut self, down: bool) {
        self.space = down;
    }

    /// Starts a gesture at screen point `s`: pan (middle or right button,
    /// space, hand tool), select, erase, text, free hand or drawing a shape.
    pub fn pointer_down(&mut self, s: Pt, button: i16, m: Mods) {
        self.last_pointer = s;
        if self.editing.is_some() {
            return;
        }
        let p = self.view.to_world(s);
        if button == 1 || button == 2 || self.space || self.tool == Tool::Hand {
            self.gesture = Gesture::Pan { last: s };
            return;
        }
        if button != 0 {
            return;
        }
        match self.tool {
            Tool::Select => self.select_down(s, p, m),
            Tool::Eraser => {
                let mut hits = HashSet::new();
                if let Some(id) = self.element_at(p) {
                    hits.insert(id);
                }
                self.gesture = Gesture::Erase { hits };
                self.dirty = true;
            }
            Tool::Text => {
                self.start_text_at(p, None);
            }
            Tool::Freedraw => {
                let id = self.new_id();
                let seed = self.next() >> 33;
                let e = Element::new(id.clone(), Kind::Freedraw, p, &self.style, seed);
                self.selection.clear();
                self.put(e);
                self.gesture = Gesture::Freedraw { id };
            }
            tool => {
                let kind = tool.shape().expect("shape tool");
                let id = self.new_id();
                let seed = self.next() >> 33;
                let mut e = Element::new(id.clone(), kind, p, &self.style, seed);
                if kind.is_linear() {
                    e.points = vec![[0.0, 0.0], [0.0, 0.0]];
                }
                self.selection.clear();
                self.put(e);
                self.gesture = Gesture::Create { id, start: p };
            }
        }
    }

    /// Pointer down with the select tool: grab a handle (rotate, move a point,
    /// resize), toggle with shift, start a marquee on empty space, or start
    /// moving the selection (alt moves a copy).
    fn select_down(&mut self, s: Pt, p: Pt, m: Mods) {
        if let Some(h) = self.handle_at(s) {
            let originals = self.selected();
            self.touch_all(&originals);
            match h {
                Handle::Rotate => {
                    let center = self
                        .selection_bounds()
                        .map(super::geom::Rect::center)
                        .unwrap_or(p);
                    let center = if originals.len() == 1 {
                        originals[0].center()
                    } else {
                        center
                    };
                    self.gesture = Gesture::Rotate {
                        start: p,
                        center,
                        originals,
                    };
                }
                Handle::Point(index) => {
                    let original = Box::new(originals[0].clone());
                    let grabbed = original.world_points().get(index).copied().unwrap_or(p);
                    self.gesture = Gesture::MovePoint {
                        id: original.id.clone(),
                        index,
                        original,
                        offset: p - grabbed,
                    };
                }
                handle => {
                    let group = self.selection_bounds().unwrap_or(Rect { min: p, max: p });
                    // Handles sit a little outside the shape; remember how far,
                    // so the edge follows the pointer instead of jumping to it.
                    let grabbed = if originals.len() == 1 {
                        let e = &originals[0];
                        e.to_world(handle_anchor(e.local_bounds(), handle))
                    } else {
                        handle_anchor(group, handle)
                    };
                    self.gesture = Gesture::Resize {
                        handle,
                        originals,
                        group,
                        offset: p - grabbed,
                    };
                }
            }
            return;
        }
        let hit = self.element_at(p);
        // Clicking inside the current selection's box drags it, even between strokes.
        let in_selection =
            self.selection.len() > 1 && self.selection_bounds().is_some_and(|b| b.contains(p));
        match hit {
            Some(id) if m.shift => {
                if let Some(i) = self.selection.iter().position(|s| *s == id) {
                    self.selection.remove(i);
                } else {
                    self.selection.push(id);
                }
                self.dirty = true;
                if self.selection.is_empty() {
                    return;
                }
            }
            Some(id) => {
                if !self.selection.contains(&id) {
                    self.selection = self.expand_groups(vec![id]);
                }
            }
            None if in_selection => {}
            None => {
                self.gesture = Gesture::Marquee {
                    start: p,
                    current: p,
                    base: if m.shift {
                        self.selection.clone()
                    } else {
                        vec![]
                    },
                };
                if !m.shift {
                    self.selection.clear();
                }
                self.dirty = true;
                return;
            }
        }
        if m.alt {
            self.duplicate_selection(0.0);
        }
        let originals = self.selected();
        self.touch_all(&originals);
        self.gesture = Gesture::Move {
            start: p,
            originals,
        };
        self.dirty = true;
    }

    /// Records each element's state before a change, for undo.
    fn touch_all(&mut self, els: &[Element]) {
        for e in els {
            self.touch(&e.id);
        }
    }

    /// The ids plus every element that shares their innermost group, so
    /// clicking one member selects the whole group.
    fn expand_groups(&self, ids: Vec<String>) -> Vec<String> {
        let groups: HashSet<&String> = ids
            .iter()
            .filter_map(|id| self.get(id))
            .filter_map(|e| e.group_ids.last())
            .collect();
        if groups.is_empty() {
            return ids;
        }
        let mut out = ids.clone();
        for e in &self.els {
            if e.group_ids.last().is_some_and(|g| groups.contains(g)) && !out.contains(&e.id) {
                out.push(e.id.clone());
            }
        }
        out
    }

    /// Moves the current gesture along to screen point `s`.
    pub fn pointer_move(&mut self, s: Pt, m: Mods) {
        let prev = self.last_pointer;
        self.last_pointer = s;
        let p = self.view.to_world(s);
        let gesture = std::mem::replace(&mut self.gesture, Gesture::None);
        let gesture = match gesture {
            Gesture::None => Gesture::None,
            Gesture::Pan { last } => {
                self.view.scroll = self.view.scroll - (s - last) * (1.0 / self.view.zoom);
                self.dirty = true;
                Gesture::Pan { last: s }
            }
            Gesture::Create { id, start } => {
                self.drag_create(&id, start, p, m);
                Gesture::Create { id, start }
            }
            Gesture::Freedraw { id } => {
                if let Some(mut e) = self.get(&id).cloned() {
                    let local = p - e.origin();
                    let last = e.points.last().map(|l| pt(l[0], l[1])).unwrap_or(local);
                    if last.dist(local) * self.view.zoom >= 1.5 {
                        e.points.push([local.x, local.y]);
                        let b = e.local_bounds();
                        e.width = b.width();
                        e.height = b.height();
                        self.put(e);
                    }
                }
                Gesture::Freedraw { id }
            }
            Gesture::Move { start, originals } => {
                let mut d = p - start;
                if m.shift {
                    if d.x.abs() > d.y.abs() {
                        d.y = 0.0
                    } else {
                        d.x = 0.0
                    }
                }
                for o in &originals {
                    let mut e = o.clone();
                    e.version = self.get(&o.id).map(|c| c.version).unwrap_or(o.version);
                    e.x += d.x;
                    e.y += d.y;
                    self.put(e);
                }
                self.follow_cards(&originals);
                Gesture::Move { start, originals }
            }
            Gesture::Resize {
                handle,
                originals,
                group,
                offset,
            } => {
                let p = p - offset;
                if originals.len() == 1 {
                    let e = resize_single(&originals[0], handle, p, m, &*self.measure);
                    self.put_versioned(e);
                } else {
                    for e in resize_group(&originals, group, handle, p) {
                        self.put_versioned(e);
                    }
                }
                self.follow_cards(&originals);
                Gesture::Resize {
                    handle,
                    originals,
                    group,
                    offset,
                }
            }
            Gesture::Rotate {
                start,
                center,
                originals,
            } => {
                let a0 = (start.y - center.y).atan2(start.x - center.x);
                let a1 = (p.y - center.y).atan2(p.x - center.x);
                let mut delta = a1 - a0;
                if m.shift && originals.len() == 1 {
                    delta = snap_angle(originals[0].angle + delta, true) - originals[0].angle;
                } else if m.shift {
                    delta = snap_angle(delta, true);
                }
                for o in &originals {
                    self.put_versioned(rotate_about(o, center, delta));
                }
                self.follow_cards(&originals);
                Gesture::Rotate {
                    start,
                    center,
                    originals,
                }
            }
            Gesture::MovePoint {
                id,
                index,
                original,
                offset,
            } => {
                let p = p - offset;
                let mut world = original.world_points();
                if index < world.len() {
                    // Shift snaps the point to an angle from its neighbour.
                    let target = if m.shift && world.len() > 1 {
                        let anchor = if index == 0 {
                            world[1]
                        } else {
                            world[index - 1]
                        };
                        snap_to_angle(anchor, p)
                    } else {
                        p
                    };
                    world[index] = target;
                    let mut e = (*original).clone();
                    e.set_world_points(&world);
                    self.put_versioned(e);
                }
                Gesture::MovePoint {
                    id,
                    index,
                    original,
                    offset,
                }
            }
            Gesture::Marquee { start, base, .. } => {
                let r = Rect::from_points(start, p);
                let mut sel = base.clone();
                for e in &self.els {
                    if !e.locked && r.contains_rect(e.world_bounds()) && !sel.contains(&e.id) {
                        sel.push(e.id.clone());
                    }
                }
                self.selection = self.expand_groups(sel);
                self.dirty = true;
                Gesture::Marquee {
                    start,
                    current: p,
                    base,
                }
            }
            Gesture::Erase { mut hits } => {
                // Sample along the drag so fast strokes don't skip elements.
                let a = self.view.to_world(prev);
                let steps = ((p.dist(a) * self.view.zoom) / 4.0).ceil().max(1.0) as usize;
                for i in 0..=steps {
                    let q = a + (p - a) * (i as f64 / steps as f64);
                    if let Some(id) = self.element_at(q) {
                        hits.insert(id);
                    }
                }
                self.dirty = true;
                Gesture::Erase { hits }
            }
        };
        self.gesture = gesture;
    }

    /// Puts an element back with the current version of the one in the scene,
    /// so a copy taken at the start of a gesture doesn't go backwards.
    fn put_versioned(&mut self, mut e: Element) {
        e.version = self.get(&e.id).map(|c| c.version).unwrap_or(e.version);
        self.put(e);
    }

    /// Resizes the element being drawn to the drag from `start` to `p`: a
    /// line's end point (shift snaps the angle), or a box (shift makes it
    /// square, alt grows it from the center).
    fn drag_create(&mut self, id: &str, start: Pt, p: Pt, m: Mods) {
        let Some(mut e) = self.get(id).cloned() else {
            return;
        };
        if e.kind.is_linear() {
            let end = if m.shift { snap_to_angle(start, p) } else { p };
            e.x = start.x;
            e.y = start.y;
            e.points = vec![[0.0, 0.0], [end.x - start.x, end.y - start.y]];
            let b = e.local_bounds();
            e.width = b.width();
            e.height = b.height();
        } else {
            let mut d = p - start;
            if m.shift {
                let side = d.x.abs().max(d.y.abs());
                d = pt(side * d.x.signum(), side * d.y.signum());
            }
            let (a, b) = if m.alt {
                (start - d, start + d)
            } else {
                (start, start + d)
            };
            let r = Rect::from_points(a, b);
            e.x = r.min.x;
            e.y = r.min.y;
            e.width = r.width();
            e.height = r.height();
        }
        self.put(e);
    }

    /// Ends the gesture: drops a shape too small to see, removes what the
    /// eraser touched, and records the step for undo.
    pub fn pointer_up(&mut self, s: Pt, m: Mods) {
        self.pointer_move(s, m);
        let gesture = std::mem::replace(&mut self.gesture, Gesture::None);
        match gesture {
            Gesture::Create { id, .. } => {
                let tiny = self.get(&id).is_none_or(|e| {
                    let b = e.local_bounds();
                    b.width() * self.view.zoom < 3.0 && b.height() * self.view.zoom < 3.0
                });
                if tiny {
                    self.remove(&id);
                } else {
                    // An arrow drawn from or onto a note card holds to it.
                    self.hold_end(&id, End::Start);
                    self.hold_end(&id, End::End);
                    self.selection = vec![id];
                }
                if !self.tool_locked {
                    self.tool = Tool::Select;
                }
                self.commit();
            }
            Gesture::Erase { hits } => {
                for id in hits {
                    self.remove(&id);
                }
                self.commit();
            }
            Gesture::Marquee { .. } => {
                self.pending_selection = None;
            }
            Gesture::MovePoint {
                id,
                index,
                original,
                ..
            } => {
                // An end dragged onto a card holds to it, and one dragged
                // off its card lets go. An end only clicked (not moved)
                // keeps its binding as it was.
                let len = self.get(&id).map_or(0, |e| e.points.len());
                if let Some(end) = End::at(index, len) {
                    let now = self.get(&id).and_then(|a| bind::end_point(a, end));
                    if now != bind::end_point(&original, end) {
                        self.hold_end(&id, end);
                    }
                }
                self.commit();
            }
            Gesture::Pan { .. } | Gesture::None => {}
            _ => self.commit(),
        }
        self.dirty = true;
    }

    /// Double click: opens a card's note, edits a text, types a label on a
    /// shape, or starts a new text where there is nothing.
    pub fn double_click(&mut self, s: Pt) {
        if self.editing.is_some() || self.tool != Tool::Select {
            return;
        }
        let p = self.view.to_world(s);
        match self.element_at(p).and_then(|id| self.get(&id).cloned()) {
            // A card opens its note; its box takes no label of its own.
            Some(e) if card_note(&e).is_some() => {
                self.card_request = card_note(&e).map(str::to_owned);
            }
            Some(e) if e.kind == Kind::Text => self.begin_text_edit(&e.id),
            Some(e) if e.kind.has_fill() => {
                self.start_text_at(e.center(), Some(TextAlign::Center));
                self.label_of = self.editing.clone().map(|t| (t, e.id.clone()));
            }
            _ => self.start_text_at(p, None),
        }
    }

    /// Wheel: scrolls the view (shift scrolls sideways), or zooms at the
    /// pointer with ctrl.
    pub fn wheel(&mut self, s: Pt, dx: f64, dy: f64, m: Mods) {
        if m.ctrl {
            let factor = (-dy * 0.01).clamp(-0.5, 0.5).exp();
            self.zoom_at(s, self.view.zoom * factor);
        } else {
            let (dx, dy) = if m.shift && dx == 0.0 {
                (dy, 0.0)
            } else {
                (dx, dy)
            };
            self.view.scroll = self.view.scroll + pt(dx, dy) * (1.0 / self.view.zoom);
        }
        self.dirty = true;
    }

    /// Zooms to `zoom` (clamped) keeping the world point under screen point `s` in place.
    pub fn zoom_at(&mut self, s: Pt, zoom: f64) {
        let before = self.view.to_world(s);
        self.view.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.view.scroll = before - s * (1.0 / self.view.zoom);
        self.dirty = true;
    }

    /// Zooms to the next preset step up or down, around the screen center.
    pub fn zoom_step(&mut self, up: bool) {
        let center = self.view.size * 0.5;
        let z = self.view.zoom;
        let steps = [
            0.1, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 30.0,
        ];
        let next = if up {
            steps
                .iter()
                .copied()
                .find(|s| *s > z + 1e-9)
                .unwrap_or(MAX_ZOOM)
        } else {
            steps
                .iter()
                .rev()
                .copied()
                .find(|s| *s < z - 1e-9)
                .unwrap_or(MIN_ZOOM)
        };
        self.zoom_at(center, next);
    }

    /// Back to 100%, around the screen center.
    pub fn reset_zoom(&mut self) {
        self.zoom_at(self.view.size * 0.5, 1.0);
    }

    /// Fits all content (or the selection) on screen, never zooming past 100%.
    pub fn zoom_to_fit(&mut self, selection_only: bool) {
        let b = if selection_only && !self.selection.is_empty() {
            self.selection_bounds()
        } else {
            self.els
                .iter()
                .map(Element::world_bounds)
                .reduce(Rect::union)
        };
        let Some(b) = b else {
            self.view.scroll = pt(0.0, 0.0) - self.view.size * 0.5;
            self.view.zoom = 1.0;
            self.dirty = true;
            return;
        };
        let b = b.inflate(40.0);
        let zx = self.view.size.x / b.width().max(1.0);
        let zy = self.view.size.y / b.height().max(1.0);
        self.view.zoom = zx.min(zy).min(1.0).clamp(MIN_ZOOM, MAX_ZOOM);
        self.view.scroll = b.center() - self.view.size * (0.5 / self.view.zoom);
        self.dirty = true;
    }

    /// The screen size changed.
    pub fn resize_view(&mut self, w: f64, h: f64) {
        self.view.size = pt(w, h);
        self.dirty = true;
    }

    // ---- text ----

    /// Creates an empty text element at `p` and starts editing it.
    fn start_text_at(&mut self, p: Pt, align: Option<TextAlign>) {
        let id = self.new_id();
        let seed = self.next() >> 33;
        let mut style = self.style.clone();
        if let Some(a) = align {
            style.text_align = a;
        }
        let size = style.font_size;
        let mut e = Element::new(id.clone(), Kind::Text, p, &style, seed);
        e.height = size * LINE_HEIGHT;
        e.width = size * 0.5;
        e.y -= e.height / 2.0;
        if align == Some(TextAlign::Center) {
            e.x -= e.width / 2.0;
        }
        self.selection.clear();
        self.put(e);
        if !self.tool_locked {
            self.tool = Tool::Select;
        }
        self.begin_text_edit(&id);
    }

    /// Starts editing a text element: selects it and asks the host for the text box.
    pub fn begin_text_edit(&mut self, id: &str) {
        self.editing = Some(id.to_owned());
        self.touch(id);
        self.selection = vec![id.to_owned()];
        self.text_request = self.text_edit_info(id);
        self.dirty = true;
    }

    /// The id of the text being edited.
    pub fn editing(&self) -> Option<&str> {
        self.editing.as_deref()
    }

    /// The host polls this after input to know when to show its text box.
    pub fn take_text_request(&mut self) -> Option<TextEdit> {
        self.text_request.take()
    }

    /// Where and how the host should show the text box for an element, in screen units.
    pub fn text_edit_info(&self, id: &str) -> Option<TextEdit> {
        let e = self.get(id)?;
        let z = self.view.zoom;
        let c = self.view.to_screen(e.center());
        Some(TextEdit {
            id: id.to_owned(),
            text: e.text.clone().unwrap_or_default(),
            center_x: c.x,
            center_y: c.y,
            width: e.width * z,
            height: e.height * z,
            angle: e.angle,
            font_family: font_css(e.font_family.unwrap_or(1)).to_owned(),
            font_size: e.font_size() * z,
            line_height: LINE_HEIGHT,
            color: e.stroke_color.clone(),
            align: e.text_align.unwrap_or_default(),
        })
    }

    /// Live update while typing, so the box grows with the text.
    pub fn update_text(&mut self, id: &str, text: &str) {
        if let Some(mut e) = self.get(id).cloned() {
            self.fit_text(&mut e, text);
            self.put(e);
        }
    }

    /// Sets the element's text and resizes it to fit, keeping the side its
    /// alignment anchors (left edge, center or right edge) in place.
    fn fit_text(&self, e: &mut Element, text: &str) {
        let font = e.font();
        let (w, h) = text_size(text, e.font_size(), &|l| (self.measure)(&font, l));
        // Keep the anchor implied by the alignment where the user clicked.
        let center = e.center();
        let old_w = e.width;
        e.text = Some(text.to_owned());
        e.width = w;
        e.height = h;
        match e.text_align.unwrap_or_default() {
            TextAlign::Left => {}
            TextAlign::Center => e.x = center.x - w / 2.0,
            TextAlign::Right => e.x += old_w - w,
        }
    }

    /// Ends a text edit: an empty text is removed; a label typed on a shape
    /// joins the shape's group (or a new group with it).
    pub fn commit_text(&mut self, id: &str, text: &str) {
        if self.editing.as_deref() != Some(id) {
            return;
        }
        self.editing = None;
        let shape = match self.label_of.take() {
            Some((t, shape)) if t == id => Some(shape),
            _ => None,
        };
        if text.trim().is_empty() {
            self.remove(id);
        } else if let Some(mut e) = self.get(id).cloned() {
            self.fit_text(&mut e, text);
            // A label typed on a shape belongs to it: grouped, the two
            // move together and count as one shape. If the shape is in
            // groups already, the label joins them all.
            if let Some(mut owner) = shape.and_then(|s| self.get(&s).cloned())
                && !owner.locked
            {
                if owner.group_ids.is_empty() {
                    owner.group_ids.push(self.new_id());
                    e.group_ids.clone_from(&owner.group_ids);
                    self.put(owner);
                } else {
                    e.group_ids.clone_from(&owner.group_ids);
                }
            }
            self.put(e);
        }
        self.commit();
        self.dirty = true;
    }

    // ---- commands ----

    /// Switches tools, ending any gesture; other tools clear the selection.
    pub fn set_tool(&mut self, t: Tool) {
        self.abandon_gesture();
        self.tool = t;
        if t != Tool::Select {
            self.selection.clear();
        }
        self.dirty = true;
    }

    /// Ends a gesture cut short (Escape, another tool) and puts back what
    /// it had changed so far. Left in place, a half-drawn shape would ride
    /// along with the next undo step, whatever that step was.
    fn abandon_gesture(&mut self) {
        self.gesture = Gesture::None;
        // A text being typed holds its own open step, which its commit
        // closes; that one is not a gesture to take back.
        if self.editing.is_some() {
            return;
        }
        let order = std::mem::take(&mut self.pending_order);
        let mut pending = std::mem::take(&mut self.pending);
        if order.is_empty() {
            self.pending_selection = None;
            return;
        }
        for id in order.into_iter().rev() {
            match pending.remove(&id).flatten() {
                Some(before) => match self.index_of(&id) {
                    Some(i) => self.els[i] = before,
                    None => self.els.push(before),
                },
                None => self.els.retain(|e| e.id != id),
            }
        }
        if let Some(sel) = self.pending_selection.take() {
            self.selection = sel;
        }
        self.selection
            .retain(|id| self.els.iter().any(|e| &e.id == id));
        self.sort();
        self.dirty = true;
    }

    /// Selects every unlocked element.
    pub fn select_all(&mut self) {
        self.selection = self
            .els
            .iter()
            .filter(|e| !e.locked)
            .map(|e| e.id.clone())
            .collect();
        self.tool = Tool::Select;
        self.dirty = true;
    }

    /// Deletes the selected elements as one undo step.
    pub fn delete_selection(&mut self) {
        for id in self.selection.clone() {
            self.remove(&id);
        }
        self.commit();
    }

    /// Moves the selection by `(dx, dy)` as one undo step.
    pub fn nudge(&mut self, dx: f64, dy: f64) {
        for mut e in self.selected() {
            e.x += dx;
            e.y += dy;
            self.put(e);
        }
        self.commit();
    }

    /// Copies the selection `offset` away with new ids and new groups (copies
    /// stay grouped like the originals) and selects the copies.
    ///
    /// A note card is never copied, since a note has one card per board:
    /// it stays itself and selected, so an Alt-drag moves it instead.
    fn duplicate_selection(&mut self, offset: f64) {
        let mut new_sel = Vec::new();
        let mut group_map: HashMap<String, String> = HashMap::new();
        for mut e in self.selected() {
            if card_note(&e).is_some() {
                new_sel.push(e.id);
                continue;
            }
            e.id = self.new_id();
            e.seed = self.next() >> 33;
            e.x += offset;
            e.y += offset;
            e.z = None;
            e.version = 0;
            // The cards stay (one per note), so the copy holds to none.
            bind::unbind(&mut e);
            e.group_ids = e
                .group_ids
                .iter()
                .map(|g| {
                    if let Some(n) = group_map.get(g) {
                        return n.clone();
                    }
                    let n = self.new_id();
                    group_map.insert(g.clone(), n.clone());
                    n
                })
                .collect();
            new_sel.push(e.id.clone());
            self.put(e);
        }
        self.selection = new_sel;
    }

    /// Duplicates the selection a little to the side, as one undo step.
    pub fn duplicate(&mut self) {
        self.duplicate_selection(10.0);
        self.commit();
    }

    /// Selection as Excalidraw clipboard JSON.
    pub fn copy(&self) -> Option<String> {
        let sel = self.selected();
        if sel.is_empty() {
            return None;
        }
        serde_json::to_string(
            &serde_json::json!({ "type": "excalidraw/clipboard", "elements": sel }),
        )
        .ok()
    }

    /// Copies the selection (see [`Editor::copy`]) and deletes it.
    pub fn cut(&mut self) -> Option<String> {
        let out = self.copy();
        self.delete_selection();
        out
    }

    /// Pastes clipboard JSON (ours or Excalidraw's) centred on the pointer.
    /// Plain text becomes a text element. A pasted note card whose note
    /// the board already shows (or that the clipboard holds twice) stays
    /// out, so a note keeps one card per board; on another board it comes
    /// in. Returns whether anything was added.
    pub fn paste(&mut self, data: &str) -> bool {
        let parsed: Option<Vec<Element>> = serde_json::from_str::<serde_json::Value>(data)
            .ok()
            .and_then(|v| {
                let arr = if v.is_array() {
                    v
                } else {
                    v.get("elements")?.clone()
                };
                serde_json::from_value(arr).ok()
            });
        let at = self.view.to_world(self.last_pointer);
        // Deleted elements and cards for notes already here stay out.
        let mut pinned = self.pinned_notes();
        let parsed = parsed.map(|els| {
            els.into_iter()
                .filter(|e| !e.is_deleted)
                .filter(|e| card_note(e).is_none_or(|n| pinned.insert(n.to_owned())))
                .collect::<Vec<_>>()
        });
        match parsed {
            Some(els) if els.is_empty() => false,
            Some(els) => {
                let b = els
                    .iter()
                    .map(Element::world_bounds)
                    .reduce(Rect::union)
                    .expect("non-empty");
                let d = at - b.center();
                let mut ids = Vec::new();
                let mut group_map: HashMap<String, String> = HashMap::new();
                // Every pasted element gets a new id; an arrow held to a
                // card pasted with it holds to the new card, and lets go
                // of any card left behind.
                let new_ids: HashMap<String, String> =
                    els.iter().map(|e| (e.id.clone(), self.new_id())).collect();
                for mut e in els {
                    for end in [End::Start, End::End] {
                        let to = bind::bound(&e, end).and_then(|c| new_ids.get(c)).cloned();
                        bind::remap(&mut e, end, to.as_deref());
                    }
                    let id = new_ids[&e.id].clone();
                    e.id = id;
                    e.x += d.x;
                    e.y += d.y;
                    e.z = None;
                    e.version = 0;
                    e.group_ids = e
                        .group_ids
                        .iter()
                        .map(|g| {
                            group_map
                                .entry(g.clone())
                                .or_insert_with(|| g.clone() + "-p")
                                .clone()
                        })
                        .collect();
                    ids.push(e.id.clone());
                    self.put(e);
                }
                self.selection = ids;
                self.tool = Tool::Select;
                self.commit();
                true
            }
            _ if !data.trim().is_empty() && data.len() < 20_000 => {
                let id = self.new_id();
                let seed = self.next() >> 33;
                let mut e = Element::new(id.clone(), Kind::Text, at, &self.style, seed);
                self.fit_text(&mut e, data.trim_end());
                self.put(e);
                self.selection = vec![id];
                self.commit();
                true
            }
            _ => false,
        }
    }

    /// Draws a Mermaid flowchart in the middle of the view, in the current
    /// style, as one step: a single Ctrl+Z takes the whole diagram back,
    /// and its elements reach the vault (and sync) like any other edit.
    /// The new elements are left selected, and the view zooms out when
    /// they do not fit. Returns how many elements came in; none while a
    /// drag or a text edit is under way, which the diagram would cut into.
    pub fn insert_mermaid(&mut self, src: &str) -> Result<usize, crate::mermaid::Problem> {
        let diagram = crate::mermaid::parse(src)?;
        // Mid-gesture or mid-typing nothing is added, and the caller is
        // told so: the text stays where it is, ready for another try. Any
        // change not yet closed into an undo step counts too, or the
        // diagram's step would carry it and Ctrl+Z would take both. Changes
        // already closed and only waiting to be saved do not matter here.
        if !self.free_to_insert() {
            return Err(crate::mermaid::Problem::Busy);
        }
        // Ids drawn first: the layout borrows the measure, not the editor.
        let wanted = 4 * (diagram.nodes.len() + diagram.edges.len());
        let mut fresh: Vec<(String, u64)> = (0..wanted)
            .map(|_| (self.new_id(), self.next() >> 33))
            .collect();
        fresh.reverse();
        let mut ids = || fresh.pop().expect("enough ids for the layout");
        let els = crate::mermaid::layout(&diagram, &self.style, &*self.measure, &mut ids);
        let at = self.free_spot_for(&els);
        let added = self.add_selected(els, at);
        // Too big even at the farthest zoom: rather than its middle, with
        // both ends off screen, the view shows where it starts, like a
        // long letter opened at its first line.
        if let (false, Some(b)) = (self.selection_in_view(), self.selection_bounds()) {
            self.show_start(b, diagram.direction);
        }
        Ok(added)
    }

    /// Whether something may be added to the board now: not in the middle
    /// of a drag or a text edit, and with no change still open (it would
    /// ride in the new undo step, and Ctrl+Z would take both). Changes
    /// already closed and only waiting to be saved do not matter here.
    pub fn free_to_insert(&self) -> bool {
        matches!(self.gesture, Gesture::None) && self.editing.is_none() && self.pending.is_empty()
    }

    /// Whether the whole selection is on screen.
    fn selection_in_view(&self) -> bool {
        self.selection_bounds()
            .is_some_and(|b| self.view.world_rect().contains_rect(b))
    }

    /// Adds the new elements `els`, moved by `by`, as one undo step, and
    /// leaves them selected and in view with the select tool on. Returns
    /// how many were added. Shared by the Mermaid diagram and the cards.
    fn add_selected(&mut self, els: Vec<Element>, by: Pt) -> usize {
        let mut added = Vec::with_capacity(els.len());
        for mut e in els {
            e.x += by.x;
            e.y += by.y;
            added.push(e.id.clone());
            self.put(e);
        }
        let count = added.len();
        self.selection = added;
        self.tool = Tool::Select;
        self.commit();
        self.reveal_selection();
        count
    }

    /// Takes what the cards write (phase 18, deliverable 4a), by note id;
    /// the board draws again when it changed.
    pub fn set_card_texts(&mut self, texts: HashMap<String, CardText>) {
        if texts != self.card_texts {
            self.card_texts = texts;
            self.card_round += 1;
            self.dirty = true;
        }
    }

    /// Goes up each time the cards' texts change (see `set_card_texts`).
    pub fn card_round(&self) -> u64 {
        self.card_round
    }

    /// The commands that write the note's text inside card `e`: none for
    /// a box that is not a card, or whose note's text was not handed in.
    pub fn card_text(&self, e: &Element) -> Vec<Cmd> {
        card_note(e)
            .and_then(|note| self.card_texts.get(note))
            .map(|text| card_text_cmds(e, text, &*self.measure))
            .unwrap_or_default()
    }

    /// Zooms out to the selection when part of it is off screen.
    fn reveal_selection(&mut self) {
        if !self.selection_in_view() {
            self.zoom_to_fit(true);
        }
    }

    /// The notes the board already shows as cards: a note has one card per
    /// board, so adding, pasting and duplicating all check this first.
    fn pinned_notes(&self) -> HashSet<String> {
        self.els
            .iter()
            .filter_map(card_note)
            .map(str::to_owned)
            .collect()
    }

    /// Pins cards for the notes `notes` (phase 18, deliverable 4a), as one
    /// undo step: a grid of cards, in the order given, centred on the
    /// screen point `at` (where a note was dropped), or else in the middle
    /// of the view when that is clear and below the drawing otherwise.
    /// Ids that are not note ids are skipped, and at most
    /// `MAX_CARDS_AT_ONCE` come in. The cards are left selected, and the
    /// view zooms out when they do not fit. A point `at` that is not a
    /// number counts as none. Returns how many came in;
    /// none while the user is busy (see `free_to_insert`).
    pub fn insert_cards(&mut self, notes: &[String], at: Option<Pt>) -> usize {
        if !self.free_to_insert() {
            return 0;
        }
        // One card per note: a note the board already shows, or one named
        // twice, comes in once at most.
        let mut pinned = self.pinned_notes();
        let notes: Vec<&String> = notes
            .iter()
            .filter(|n| crate::card::is_note_id(n) && pinned.insert((*n).clone()))
            .take(MAX_CARDS_AT_ONCE)
            .collect();
        if notes.is_empty() {
            return 0;
        }
        // A plain, solid card: it reads as paper, whatever the pen is.
        let style = Style {
            background_color: "#ffffff".into(),
            fill_style: FillStyle::Solid,
            roughness: 0.0,
            stroke_width: 1.0,
            stroke_style: StrokeStyle::Solid,
            opacity: 100.0,
            ..self.style.clone()
        };
        // A grid as square as the count allows, laid out around (0, 0).
        let cols = (notes.len() as f64).sqrt().ceil() as usize;
        let rows = notes.len().div_ceil(cols);
        let step = pt(CARD_WIDTH + CARD_GAP, CARD_HEIGHT + CARD_GAP);
        let half = pt(
            (cols as f64 * step.x - CARD_GAP) / 2.0,
            (rows as f64 * step.y - CARD_GAP) / 2.0,
        );
        let mut cards = Vec::with_capacity(notes.len());
        for (i, note) in notes.into_iter().enumerate() {
            let corner = pt((i % cols) as f64 * step.x, (i / cols) as f64 * step.y) - half;
            let (id, seed) = (self.new_id(), self.next() >> 33);
            let mut e = Element::new(id, Kind::Rectangle, corner, &style, seed);
            e.width = CARD_WIDTH;
            e.height = CARD_HEIGHT;
            mark_card(&mut e, note);
            cards.push(e);
        }
        // A point that is not a number (a drop with no position) counts as
        // no point: the cards then go where there is room.
        let by = match at.filter(|s| s.x.is_finite() && s.y.is_finite()) {
            Some(s) => self.view.to_world(s),
            None => self.free_spot_for(&cards),
        };
        self.add_selected(cards, by)
    }

    /// Every card on the board, in drawing order (see [`CardView`]): the
    /// host reads their notes once, so a card scrolled into view already
    /// has its text, and a screen reader hears all of them.
    pub fn cards(&self) -> Vec<CardView> {
        self.els
            .iter()
            .filter_map(|e| {
                card_note(e).map(|note| CardView {
                    id: e.id.clone(),
                    note: note.to_owned(),
                })
            })
            .collect()
    }

    /// A short fingerprint of [`Editor::cards`]: it changes when a card
    /// comes, goes or is moved in the drawing order, and stays put while
    /// the user pans, zooms or drags. The host asks for it after each
    /// frame and reads the list only when it moved, so no list is built
    /// sixty times a second during a gesture.
    pub fn cards_key(&self) -> u32 {
        let mut h = std::hash::DefaultHasher::new();
        for e in &self.els {
            if let Some(note) = card_note(e) {
                (&e.id, note).hash(&mut h);
            }
        }
        // Fewer bits than the hash, enough for "did it change".
        h.finish() as u32
    }

    /// The host polls this after input to know when to open a card's note.
    pub fn take_card_request(&mut self) -> Option<String> {
        self.card_request.take()
    }

    /// Where a laid-out diagram goes: the middle of the view when that
    /// spot is clear, or else just below everything already on the board,
    /// so it never lands on top of the user's drawing. The view follows it
    /// afterwards.
    fn free_spot_for(&self, els: &[Element]) -> Pt {
        let center = self.view.world_rect().center();
        let Some(own) = els.iter().map(Element::world_bounds).reduce(Rect::union) else {
            return center;
        };
        let moved = |r: Rect, by: Pt| Rect {
            min: r.min + by,
            max: r.max + by,
        };
        let taken: Vec<Rect> = self.els.iter().map(Element::world_bounds).collect();
        if !taken.iter().any(|t| t.intersects(moved(own, center))) {
            return center;
        }
        let all = taken
            .into_iter()
            .reduce(Rect::union)
            .expect("something is in the way");
        // Its top edge one gap below the lowest drawing, left edges lined up.
        pt(all.min.x - own.min.x, all.max.y + 80.0 - own.min.y)
    }

    /// Scrolls so the end of `b` the flow starts from sits at the matching
    /// edge of the view, centred across it.
    fn show_start(&mut self, b: Rect, dir: crate::mermaid::Direction) {
        use crate::mermaid::Direction;
        let seen = self.view.size * (1.0 / self.view.zoom);
        let margin = 20.0 / self.view.zoom;
        let c = b.center();
        self.view.scroll = match dir {
            Direction::Down => pt(c.x - seen.x / 2.0, b.min.y - margin),
            Direction::Up => pt(c.x - seen.x / 2.0, b.max.y + margin - seen.y),
            Direction::Right => pt(b.min.x - margin, c.y - seen.y / 2.0),
            Direction::Left => pt(b.max.x + margin - seen.x, c.y - seen.y / 2.0),
        };
        self.dirty = true;
    }

    /// The shapes the loose actions may name, in reading order (top to
    /// bottom, then left to right): the ones picked, or every shape on the
    /// board when none is. A group counts once, by its outline (a box and
    /// its label are one shape); arrows, lines, freehand strokes and
    /// locked shapes are left out, since an action would only bend or
    /// break them.
    pub fn shapes(&self) -> Vec<ShapeInfo> {
        // Each element's unit is found once, by its outermost group, so a
        // full board is listed in one pass rather than one per element.
        let units = self.units();
        let picked: Option<HashSet<&str>> = (!self.selection.is_empty()).then(|| {
            let chosen: HashSet<&str> = self.selection.iter().map(String::as_str).collect();
            self.els
                .iter()
                .filter(|e| chosen.contains(e.id.as_str()))
                .map(unit_key)
                .collect()
        });
        let mut seen: HashSet<&str> = HashSet::new();
        let mut out: Vec<(Pt, ShapeInfo)> = Vec::new();
        for e in &self.els {
            let key = unit_key(e);
            if picked.as_ref().is_some_and(|p| !p.contains(key)) || !seen.insert(key) {
                continue;
            }
            if let Some(info) = unit_info(&units[key]) {
                out.push(info);
            }
        }
        out.sort_by(|(a, _), (b, _)| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        out.into_iter().map(|(_, i)| i).collect()
    }

    /// Every element by the unit it moves with (its outermost group, or
    /// itself), in drawing order.
    fn units(&self) -> HashMap<&str, Vec<&Element>> {
        let mut out: HashMap<&str, Vec<&Element>> = HashMap::new();
        for e in &self.els {
            out.entry(unit_key(e)).or_default().push(e);
        }
        out
    }
}

/// The unit an element moves with: its outermost group, or itself.
fn unit_key(e: &Element) -> &str {
    e.group_ids.last().map_or(e.id.as_str(), String::as_str)
}

/// How the unit `els` is listed, with the top-left corner it is sorted
/// by; `None` when it is not a shape the actions may name.
fn unit_info(els: &[&Element]) -> Option<(Pt, ShapeInfo)> {
    if els.is_empty() || els.iter().any(|e| e.locked || e.kind.is_linear()) {
        return None;
    }
    let main = els
        .iter()
        .find(|e| e.kind.has_fill())
        .or_else(|| els.first())?;
    let kind = match main.kind {
        Kind::Rectangle => "box",
        Kind::Ellipse => "ellipse",
        Kind::Diamond => "diamond",
        _ => "text",
    };
    let label = els
        .iter()
        .filter_map(|e| e.text.as_deref())
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" / ");
    let corner = els
        .iter()
        .map(|e| e.world_bounds())
        .reduce(Rect::union)?
        .min;
    let mut members: Vec<String> = els.iter().map(|e| e.id.clone()).collect();
    members.sort();
    Some((
        corner,
        ShapeInfo {
            id: main.id.clone(),
            kind,
            label,
            members,
        },
    ))
}

impl Editor {
    /// Carries out loose actions (see [`crate::actions`]) on the shapes
    /// `ids` names, in the order of the list they were numbered from, as
    /// one step: a single Ctrl+Z takes every action back, and the changes
    /// reach the vault (and sync) like any other edit. Nothing changes
    /// when a line is refused, while a drag or a text edit is under way,
    /// or when a shape on the list was deleted, locked or grouped into
    /// another since. Returns how many actions were carried out.
    pub fn apply_actions(
        &mut self,
        src: &str,
        listed: &[ListedShape],
    ) -> Result<usize, crate::actions::Problem> {
        use crate::actions::{Problem, Unit, parse, plan};
        if listed.len() > crate::actions::MAX_SHAPES {
            return Err(Problem::Gone);
        }
        let actions = parse(src, listed.len())?;
        if !matches!(self.gesture, Gesture::None)
            || self.editing.is_some()
            || !self.pending.is_empty()
        {
            return Err(Problem::Busy);
        }
        let mut units = Vec::with_capacity(listed.len());
        {
            let by_unit = self.units();
            let mut keys: HashSet<&str> = HashSet::new();
            for shape in listed {
                // Still there, still a shape, still listed by this id, made
                // of the same elements as when it was listed, and not the
                // same shape twice under two numbers.
                let key = self.get(&shape.id).map(unit_key).ok_or(Problem::Gone)?;
                let els = &by_unit[key];
                let (_, info) = unit_info(els).ok_or(Problem::Gone)?;
                let mut members = shape.members.clone();
                members.sort();
                if info.id != shape.id || info.members != members || !keys.insert(key) {
                    return Err(Problem::Gone);
                }
                units.push(Unit {
                    els: els.iter().map(|e| (*e).clone()).collect(),
                });
            }
        }
        // Ids drawn first: the plan borrows the measure, not the editor.
        let wanted = 4 * actions.len();
        let mut fresh: Vec<(String, u64)> = (0..wanted)
            .map(|_| (self.new_id(), self.next() >> 33))
            .collect();
        fresh.reverse();
        let mut take = || fresh.pop().expect("enough ids for the actions");
        let at = self.view.world_rect().center();
        let planned = plan(&actions, units, &self.style, &*self.measure, &mut take, at);
        for e in planned.put {
            self.put(e);
        }
        self.selection = planned.picked;
        self.tool = Tool::Select;
        self.commit();
        let fits = self
            .selection_bounds()
            .is_none_or(|b| self.view.world_rect().contains_rect(b));
        if !fits {
            self.zoom_to_fit(true);
        }
        Ok(actions.len())
    }

    /// Applies the style panel to the selection (or to new elements only).
    pub fn set_style(&mut self, style: Style) {
        // Only the fields the user changed spread to the selection, so a
        // mixed selection keeps its other differences.
        let old = self.current_style();
        self.style = style.clone();
        let sel = self.selected();
        if sel.is_empty() {
            return;
        }
        for mut e in sel {
            let mut own = e.style();
            macro_rules! take {
                ($($f:ident),*) => { $( if style.$f != old.$f { own.$f = style.$f.clone(); } )* };
            }
            take!(
                stroke_color,
                background_color,
                fill_style,
                stroke_width,
                stroke_style,
                roughness,
                opacity,
                font_size,
                font_family,
                text_align,
                end_arrowhead,
                start_arrowhead
            );
            e.apply_style(&own);
            if e.kind == Kind::Text {
                let text = e.text.clone().unwrap_or_default();
                self.fit_text(&mut e, &text);
            }
            self.put(e);
        }
        self.commit();
    }

    /// Style shown in the panel: the first selected element's, else the
    /// style for new elements.
    pub fn current_style(&self) -> Style {
        self.selected()
            .first()
            .map(Element::style)
            .unwrap_or_else(|| self.style.clone())
    }

    /// The different kinds in the selection, for showing the right style controls.
    pub fn selected_kinds(&self) -> Vec<Kind> {
        let mut out: Vec<Kind> = Vec::new();
        for e in self.selected() {
            if !out.contains(&e.kind) {
                out.push(e.kind);
            }
        }
        out
    }

    /// Moves the selection in the stacking order. `to_end` jumps all the way.
    pub fn reorder(&mut self, forward: bool, to_end: bool) {
        if self.selection.is_empty() {
            return;
        }
        let sel: HashSet<String> = self.selection.iter().cloned().collect();
        let order: Vec<Element> = self.els.clone();
        let (mut moving, rest): (Vec<Element>, Vec<Element>) =
            order.into_iter().partition(|e| sel.contains(&e.id));
        let mut rest = rest;
        let insert_at = if to_end {
            if forward { rest.len() } else { 0 }
        } else {
            // Step past the nearest overlapping non-selected element.
            let first = self
                .els
                .iter()
                .position(|e| sel.contains(&e.id))
                .unwrap_or(0);
            let last = self
                .els
                .iter()
                .rposition(|e| sel.contains(&e.id))
                .unwrap_or(0);
            let before_last = self.els[..=last]
                .iter()
                .filter(|e| !sel.contains(&e.id))
                .count();
            let before_first = self.els[..first]
                .iter()
                .filter(|e| !sel.contains(&e.id))
                .count();
            if forward {
                (before_last + 1).min(rest.len())
            } else {
                before_first.saturating_sub(1)
            }
        };
        let tail = rest.split_off(insert_at);
        let lo = rest.last().and_then(|e| e.z.clone());
        let hi = tail.first().and_then(|e| e.z.clone());
        let mut prev = lo;
        let mut ok = true;
        for e in moving.iter_mut() {
            match key_between(prev.as_deref(), hi.as_deref()) {
                Some(k) => {
                    e.z = Some(k.clone());
                    prev = Some(k);
                }
                None => ok = false,
            }
        }
        if ok {
            for e in moving {
                self.put_versioned(e);
            }
        } else {
            // No room between neighbours: renumber the whole scene.
            let mut all = rest;
            all.extend(moving);
            all.extend(tail);
            for (e, k) in all.iter_mut().zip(spread(self.els.len())) {
                e.z = Some(k);
            }
            for e in all {
                self.put_versioned(e);
            }
        }
        self.commit();
    }

    /// Groups the selection (two or more) under a new group.
    pub fn group(&mut self) {
        if self.selection.len() < 2 {
            return;
        }
        let g = self.new_id();
        for mut e in self.selected() {
            e.group_ids.push(g.clone());
            self.put(e);
        }
        self.commit();
    }

    /// Takes the selection out of its innermost group.
    pub fn ungroup(&mut self) {
        for mut e in self.selected() {
            if e.group_ids.pop().is_some() {
                self.put(e);
            }
        }
        self.commit();
    }

    /// Locks the selection, or unlocks it when all of it is locked; locking
    /// clears the selection.
    pub fn toggle_lock(&mut self) {
        let lock = !self.selected().iter().all(|e| e.locked);
        for mut e in self.selected() {
            e.locked = lock;
            self.put(e);
        }
        if lock {
            self.selection.clear();
        }
        self.commit();
    }

    /// Keyboard shortcuts. Returns whether the key was used.
    pub fn key_down(&mut self, key: &str, m: Mods) -> bool {
        if self.editing.is_some() {
            return false;
        }
        let k = key.to_lowercase();
        if m.ctrl {
            match k.as_str() {
                "z" if m.shift => self.redo(),
                "z" => self.undo(),
                "y" => self.redo(),
                "a" => self.select_all(),
                "d" => self.duplicate(),
                "g" if m.shift => self.ungroup(),
                "g" => self.group(),
                "]" | "}" => self.reorder(true, m.shift),
                "[" | "{" => self.reorder(false, m.shift),
                "=" | "+" => self.zoom_step(true),
                "-" => self.zoom_step(false),
                "0" => self.reset_zoom(),
                "l" if m.shift => self.toggle_lock(),
                _ => return false,
            }
            return true;
        }
        let step = if m.shift { 10.0 } else { 1.0 };
        match k.as_str() {
            "delete" | "backspace" => self.delete_selection(),
            "arrowleft" => self.nudge(-step, 0.0),
            "arrowright" => self.nudge(step, 0.0),
            "arrowup" => self.nudge(0.0, -step),
            "arrowdown" => self.nudge(0.0, step),
            "escape" => {
                self.abandon_gesture();
                self.selection.clear();
                self.tool = Tool::Select;
            }
            "enter" => {
                let sel = self.selected();
                match sel.as_slice() {
                    [e] if card_note(e).is_some() => {
                        self.card_request = card_note(e).map(str::to_owned);
                    }
                    [e] if e.kind == Kind::Text => {
                        let id = e.id.clone();
                        self.begin_text_edit(&id);
                    }
                    _ => return false,
                }
            }
            "!" if m.shift => self.zoom_to_fit(false),
            "@" if m.shift => self.zoom_to_fit(true),
            "q" => self.tool_locked = !self.tool_locked,
            _ => {
                let tool = match k.as_str() {
                    "v" | "1" => Tool::Select,
                    "h" => Tool::Hand,
                    "r" | "2" => Tool::Rectangle,
                    "d" | "3" => Tool::Diamond,
                    "o" | "4" => Tool::Ellipse,
                    "a" | "5" => Tool::Arrow,
                    "l" | "6" => Tool::Line,
                    "p" | "x" | "7" => Tool::Freedraw,
                    "t" | "8" => Tool::Text,
                    "e" | "0" => Tool::Eraser,
                    _ => return false,
                };
                self.set_tool(tool);
            }
        }
        self.dirty = true;
        true
    }

    // ---- view state for drawing ----

    /// The elements the eraser has touched in the current drag, to draw them faded.
    pub fn erasing(&self) -> HashSet<String> {
        match &self.gesture {
            Gesture::Erase { hits } => hits.clone(),
            _ => HashSet::new(),
        }
    }

    /// What to draw over the scene: the marquee and the selection boxes with
    /// their handles (none while drawing or with another tool).
    pub fn overlay(&self) -> Overlay {
        let mut o = Overlay::default();
        if let Gesture::Marquee { start, current, .. } = &self.gesture {
            o.marquee = Some([self.view.to_screen(*start), self.view.to_screen(*current)]);
        }
        // The cards an arrow being drawn, or an end being dragged, would
        // hold to, outlined so the user sees where it will hold.
        for c in self.arrow_targets() {
            let b = c.local_bounds().inflate(SEL_PAD / self.view.zoom);
            o.boxes.push(SelectionBox {
                corners: b.corners().map(|p| self.view.to_screen(c.to_world(p))),
                handles: vec![],
                dashed: true,
            });
        }
        let creating = matches!(
            self.gesture,
            Gesture::Create { .. } | Gesture::Freedraw { .. }
        );
        if creating || self.tool != Tool::Select {
            return o;
        }
        let sel = self.selected();
        let z = self.view.zoom;
        let outline = |e: &Element| {
            let b = e.local_bounds().inflate(SEL_PAD / z);
            b.corners().map(|p| self.view.to_screen(e.to_world(p)))
        };
        if sel.len() == 1 {
            let e = &sel[0];
            let corners = outline(e);
            let editing = self.editing.as_deref() == Some(e.id.as_str());
            o.boxes.push(SelectionBox {
                corners,
                handles: if editing || e.locked {
                    vec![]
                } else {
                    self.handles()
                },
                dashed: false,
            });
        } else if sel.len() > 1 {
            for e in &sel {
                o.boxes.push(SelectionBox {
                    corners: outline(e),
                    handles: vec![],
                    dashed: true,
                });
            }
            let b = self
                .selection_bounds()
                .expect("non-empty")
                .inflate(SEL_PAD / z);
            o.boxes.push(SelectionBox {
                corners: b.corners().map(|p| self.view.to_screen(p)),
                handles: self.handles(),
                dashed: false,
            });
        }
        o
    }

    /// The CSS cursor for screen point `s`: grab while panning, a resize arrow
    /// turned with the shape over a handle, move over an element.
    pub fn cursor(&self, s: Pt) -> &'static str {
        if matches!(self.gesture, Gesture::Pan { .. }) {
            return "grabbing";
        }
        if self.space || self.tool == Tool::Hand {
            return "grab";
        }
        match self.tool {
            Tool::Select => {
                if let Some(h) = self.handle_at(s) {
                    let angle = self
                        .selected()
                        .first()
                        .filter(|_| self.selection.len() == 1)
                        .map(|e| e.angle)
                        .unwrap_or(0.0);
                    return handle_cursor(h, angle);
                }
                if self.element_at(self.view.to_world(s)).is_some() {
                    "move"
                } else {
                    "default"
                }
            }
            Tool::Text => "text",
            Tool::Eraser => "cell",
            _ => "crosshair",
        }
    }
}

/// The point on an unpadded box that a handle stands for.
fn handle_anchor(b: Rect, h: Handle) -> Pt {
    let c = b.center();
    match h {
        Handle::N => pt(c.x, b.min.y),
        Handle::S => pt(c.x, b.max.y),
        Handle::E => pt(b.max.x, c.y),
        Handle::W => pt(b.min.x, c.y),
        Handle::NE => pt(b.max.x, b.min.y),
        Handle::NW => b.min,
        Handle::SE => b.max,
        Handle::SW => pt(b.min.x, b.max.y),
        Handle::Rotate | Handle::Point(_) => c,
    }
}

/// The resize cursor for a handle on a shape rotated by `angle`, rounded
/// to the nearest of the four CSS resize directions.
fn handle_cursor(h: Handle, angle: f64) -> &'static str {
    let base = match h {
        Handle::Rotate => return "grab",
        Handle::Point(_) => return "pointer",
        Handle::N | Handle::S => 90.0,
        Handle::E | Handle::W => 0.0,
        Handle::NE | Handle::SW => 135.0,
        Handle::NW | Handle::SE => 45.0,
    };
    let deg = (base + angle.to_degrees()).rem_euclid(180.0);
    match ((deg + 22.5) / 45.0) as i32 % 4 {
        0 => "ew-resize",
        1 => "nwse-resize",
        2 => "ns-resize",
        _ => "nesw-resize",
    }
}

/// Moves `p` onto the nearest snap angle from `anchor`, keeping its distance.
fn snap_to_angle(anchor: Pt, p: Pt) -> Pt {
    let d = p - anchor;
    let a = snap_angle(d.y.atan2(d.x), true);
    let len = d.len();
    anchor + pt(a.cos() * len, a.sin() * len)
}

/// Rotates an element by `delta` around a world point.
pub fn rotate_about(o: &Element, center: Pt, delta: f64) -> Element {
    let mut e = o.clone();
    if o.kind.is_linear() {
        let world: Vec<Pt> = o
            .world_points()
            .into_iter()
            .map(|p| p.rotate_around(center, delta))
            .collect();
        e.angle = o.angle + delta;
        e.set_world_points(&world);
    } else {
        let c = o.center().rotate_around(center, delta);
        e.angle = o.angle + delta;
        let lc = e.local_center();
        e.x = c.x - lc.x;
        e.y = c.y - lc.y;
    }
    e.angle = crate::geom::norm_angle(e.angle);
    e
}

/// Resizes one element by dragging `handle` to world point `p`.
pub fn resize_single(
    o: &Element,
    handle: Handle,
    p: Pt,
    m: Mods,
    measure: &dyn Fn(&str, &str) -> f64,
) -> Element {
    let b = o.local_bounds();
    let q = o.to_local(p);
    let (l0, t0, r0, b0) = (b.min.x, b.min.y, b.max.x, b.max.y);
    let (mut l, mut t, mut r, mut bt) = (l0, t0, r0, b0);
    let pad = 0.0;
    match handle {
        Handle::N => t = q.y + pad,
        Handle::S => bt = q.y - pad,
        Handle::E => r = q.x - pad,
        Handle::W => l = q.x + pad,
        Handle::NE => (t, r) = (q.y, q.x),
        Handle::NW => (t, l) = (q.y, q.x),
        Handle::SE => (bt, r) = (q.y, q.x),
        Handle::SW => (bt, l) = (q.y, q.x),
        Handle::Rotate | Handle::Point(_) => return o.clone(),
    }
    let corner = matches!(handle, Handle::NE | Handle::NW | Handle::SE | Handle::SW);
    let keep_ratio = corner && (m.shift || o.kind == Kind::Text);
    let (w0, h0) = ((r0 - l0).max(1e-9), (b0 - t0).max(1e-9));
    if keep_ratio {
        let s = ((r - l) / w0).abs().max(((bt - t) / h0).abs());
        let sx = if (r - l) < 0.0 { -s } else { s };
        let sy = if (bt - t) < 0.0 { -s } else { s };
        match handle {
            Handle::SE => (r, bt) = (l + w0 * sx, t + h0 * sy),
            Handle::NE => (r, t) = (l + w0 * sx, bt - h0 * sy),
            Handle::SW => (l, bt) = (r - w0 * sx, t + h0 * sy),
            Handle::NW => (l, t) = (r - w0 * sx, bt - h0 * sy),
            _ => {}
        }
    }
    if m.alt {
        let c = b.center();
        if l != l0 {
            r = 2.0 * c.x - l;
        }
        if r != r0 {
            l = 2.0 * c.x - r;
        }
        if t != t0 {
            bt = 2.0 * c.y - t;
        }
        if bt != b0 {
            t = 2.0 * c.y - bt;
        }
    }
    let mut e = o.clone();
    if o.kind.is_linear() {
        let map = |p: Pt| {
            pt(
                l + (p.x - l0) / w0 * (r - l),
                t + (p.y - t0) / h0 * (bt - t),
            )
        };
        let world: Vec<Pt> = o
            .local_points()
            .into_iter()
            .map(|p| o.to_world(map(p)))
            .collect();
        e.set_world_points(&world);
        return e;
    }
    let nb = Rect::from_points(pt(l, t), pt(r, bt));
    let (w, h) = (nb.width().max(1.0), nb.height().max(1.0));
    if o.kind == Kind::Text {
        let scale = h / h0;
        let size = (o.font_size() * scale).clamp(4.0, 800.0);
        e.font_size = Some(size);
        let font = e.font();
        let (tw, th) = text_size(e.text.as_deref().unwrap_or(""), size, &|line| {
            measure(&font, line)
        });
        e.width = tw;
        e.height = th;
    } else {
        e.width = w;
        e.height = h;
    }
    let center_world = o.to_world(nb.center());
    e.x = center_world.x - e.width / 2.0;
    e.y = center_world.y - e.height / 2.0;
    e
}

/// Uniformly scales several elements by dragging a corner of their box.
pub fn resize_group(originals: &[Element], g: Rect, handle: Handle, p: Pt) -> Vec<Element> {
    let anchor = match handle {
        Handle::SE => g.min,
        Handle::NW => g.max,
        Handle::NE => pt(g.min.x, g.max.y),
        Handle::SW => pt(g.max.x, g.min.y),
        _ => return originals.to_vec(),
    };
    let corner = match handle {
        Handle::SE => g.max,
        Handle::NW => g.min,
        Handle::NE => pt(g.max.x, g.min.y),
        _ => pt(g.min.x, g.max.y),
    };
    let d0 = corner - anchor;
    let d1 = p - anchor;
    let s = ((d1.x * d0.x + d1.y * d0.y) / (d0.x * d0.x + d0.y * d0.y).max(1e-9)).max(0.05);
    originals
        .iter()
        .map(|o| {
            let mut e = o.clone();
            if o.kind.is_linear() {
                let world: Vec<Pt> = o
                    .world_points()
                    .into_iter()
                    .map(|q| anchor + (q - anchor) * s)
                    .collect();
                e.stroke_width = o.stroke_width;
                e.set_world_points(&world);
            } else {
                let c = anchor + (o.center() - anchor) * s;
                e.width = o.width * s;
                e.height = o.height * s;
                if o.kind == Kind::Text {
                    e.font_size = Some((o.font_size() * s).clamp(4.0, 800.0));
                }
                e.x = c.x - e.width / 2.0;
                e.y = c.y - e.height / 2.0;
            }
            e
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO: Mods = Mods {
        shift: false,
        alt: false,
        ctrl: false,
    };
    const SHIFT: Mods = Mods {
        shift: true,
        alt: false,
        ctrl: false,
    };

    fn drag(ed: &mut Editor, a: (f64, f64), b: (f64, f64), m: Mods) {
        ed.pointer_down(pt(a.0, a.1), 0, m);
        let steps = 5;
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            ed.pointer_move(pt(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), m);
        }
        ed.pointer_up(pt(b.0, b.1), m);
    }

    fn rect(ed: &mut Editor, a: (f64, f64), b: (f64, f64)) -> String {
        ed.set_tool(Tool::Rectangle);
        drag(ed, a, b, NO);
        ed.selection[0].clone()
    }

    #[test]
    fn draws_a_rectangle_and_returns_to_select() {
        let mut ed = Editor::new(7);
        let id = rect(&mut ed, (100.0, 100.0), (300.0, 200.0));
        let e = ed.get(&id).unwrap();
        assert_eq!((e.x, e.y, e.width, e.height), (100.0, 100.0, 200.0, 100.0));
        assert_eq!(ed.tool, Tool::Select);
        assert_eq!(ed.take_changes(), vec![Change::Put(id)]);
        assert!(ed.take_changes().is_empty());
    }

    #[test]
    fn a_click_with_a_shape_tool_adds_nothing() {
        let mut ed = Editor::new(1);
        ed.set_tool(Tool::Ellipse);
        drag(&mut ed, (50.0, 50.0), (51.0, 51.0), NO);
        assert!(ed.elements().is_empty());
        assert!(ed.take_changes().is_empty());
        assert!(!ed.can_undo());
    }

    #[test]
    fn shift_makes_a_square_and_locked_tool_stays() {
        let mut ed = Editor::new(1);
        ed.tool_locked = true;
        ed.set_tool(Tool::Rectangle);
        drag(&mut ed, (0.0, 0.0), (100.0, 40.0), SHIFT);
        let e = &ed.elements()[0];
        assert_eq!((e.width, e.height), (100.0, 100.0));
        assert_eq!(ed.tool, Tool::Rectangle);
    }

    #[test]
    fn undo_and_redo_restore_the_scene() {
        let mut ed = Editor::new(3);
        let id = rect(&mut ed, (0.0, 0.0), (100.0, 100.0));
        drag(&mut ed, (0.0, 30.0), (100.0, 80.0), NO);
        assert_eq!(ed.get(&id).unwrap().x, 100.0);
        ed.take_changes();
        ed.undo();
        assert_eq!(ed.get(&id).unwrap().x, 0.0);
        assert_eq!(ed.take_changes(), vec![Change::Put(id.clone())]);
        ed.undo();
        assert!(ed.get(&id).is_none());
        assert_eq!(ed.take_changes(), vec![Change::Remove(id.clone())]);
        ed.redo();
        ed.redo();
        assert_eq!(ed.get(&id).unwrap().x, 100.0);
        assert!(!ed.can_redo());
        // Versions only ever grow, so collaborators accept the restored state.
        let v = ed.get(&id).unwrap().version;
        ed.undo();
        assert!(ed.get(&id).unwrap().version > v);
    }

    #[test]
    fn moving_with_shift_keeps_one_axis() {
        let mut ed = Editor::new(3);
        let id = rect(&mut ed, (0.0, 0.0), (100.0, 100.0));
        // Shift held only while dragging (a shift-click would toggle selection).
        ed.pointer_down(pt(0.0, 30.0), 0, NO);
        ed.pointer_move(pt(40.0, 40.0), SHIFT);
        ed.pointer_up(pt(80.0, 50.0), SHIFT);
        let e = ed.get(&id).unwrap();
        assert_eq!((e.x, e.y), (80.0, 0.0));
    }

    #[test]
    fn resize_from_a_corner_keeps_the_opposite_corner_on_rotated_shapes() {
        let mut ed = Editor::new(3);
        let id = rect(&mut ed, (0.0, 0.0), (100.0, 50.0));
        let mut e = ed.get(&id).unwrap().clone();
        e.angle = 0.6;
        let anchor = e.to_world(pt(0.0, 0.0));
        let corner = e.to_world(pt(100.0, 50.0));
        let target = corner + (corner - anchor) * 0.5;
        let r = resize_single(&e, Handle::SE, target, NO, &approx_measure);
        assert!((r.width - 150.0).abs() < 1e-6 && (r.height - 75.0).abs() < 1e-6);
        assert!(r.to_world(pt(0.0, 0.0)).dist(anchor) < 1e-6);
        // Dragging past the anchor flips instead of collapsing.
        let flipped = resize_single(
            &e,
            Handle::E,
            e.to_world(pt(-40.0, 25.0)),
            NO,
            &approx_measure,
        );
        assert!((flipped.width - 40.0).abs() < 1e-6);
    }

    #[test]
    fn handles_drive_resize_and_rotation() {
        let mut ed = Editor::new(5);
        let id = rect(&mut ed, (100.0, 100.0), (200.0, 200.0));
        let hs = ed.handles();
        let se = hs.iter().find(|(h, _)| *h == Handle::SE).unwrap().1;
        drag(&mut ed, (se.x, se.y), (se.x + 50.0, se.y + 50.0), NO);
        let e = ed.get(&id).unwrap();
        assert!((e.width - 150.0).abs() < 1e-6, "{}", e.width);
        let rot = ed
            .handles()
            .into_iter()
            .find(|(h, _)| *h == Handle::Rotate)
            .unwrap()
            .1;
        let c = ed.get(&id).unwrap().center();
        // Drag the rotate handle a quarter turn clockwise around the centre.
        let r = rot.dist(c);
        drag(&mut ed, (rot.x, rot.y), (c.x + r, c.y), SHIFT);
        let a = ed.get(&id).unwrap().angle;
        assert!((a - std::f64::consts::FRAC_PI_2).abs() < 1e-6, "{a}");
        assert!(ed.get(&id).unwrap().center().dist(c) < 1e-6);
    }

    #[test]
    fn marquee_selects_whole_shapes_and_groups_travel_together() {
        let mut ed = Editor::new(9);
        let a = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        let b = rect(&mut ed, (100.0, 0.0), (150.0, 50.0));
        let c = rect(&mut ed, (300.0, 0.0), (350.0, 50.0));
        drag(&mut ed, (-10.0, -10.0), (200.0, 80.0), NO);
        assert_eq!(ed.selection, vec![a, b.clone()]);
        ed.group();
        ed.selection.clear();
        drag(&mut ed, (0.0, 25.0), (0.0, 125.0), NO);
        assert_eq!(ed.get(&b).unwrap().y, 100.0, "grouped element moved too");
        assert_eq!(ed.get(&c).unwrap().y, 0.0);
    }

    #[test]
    fn hit_testing_follows_fill_and_stroke() {
        let mut ed = Editor::new(2);
        let id = rect(&mut ed, (0.0, 0.0), (100.0, 100.0));
        assert_eq!(ed.element_at(pt(1.0, 50.0)), Some(id.clone()));
        assert_eq!(ed.element_at(pt(50.0, 50.0)), None, "transparent inside");
        let mut st = ed.style.clone();
        st.background_color = "#ffc9c9".into();
        ed.selection = vec![id.clone()];
        ed.set_style(st);
        assert_eq!(ed.element_at(pt(50.0, 50.0)), Some(id));
    }

    #[test]
    fn style_changes_touch_only_the_changed_field() {
        let mut ed = Editor::new(2);
        let a = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        let mut st = ed.current_style();
        st.stroke_width = 4.0;
        ed.set_style(st);
        let b = rect(&mut ed, (100.0, 0.0), (150.0, 50.0));
        let mut st = ed.style.clone();
        st.stroke_width = 1.0;
        ed.selection = vec![b.clone()];
        ed.set_style(st);
        ed.selection = vec![a.clone(), b.clone()];
        let mut st = ed.current_style();
        st.stroke_color = "#e03131".into();
        ed.set_style(st);
        let (ea, eb) = (ed.get(&a).unwrap(), ed.get(&b).unwrap());
        assert_eq!((ea.stroke_width, eb.stroke_width), (4.0, 1.0));
        assert!(ea.stroke_color == "#e03131" && eb.stroke_color == "#e03131");
    }

    #[test]
    fn arrow_points_edit_and_snap() {
        let mut ed = Editor::new(4);
        ed.set_tool(Tool::Arrow);
        drag(&mut ed, (0.0, 0.0), (100.0, 8.0), SHIFT);
        let id = ed.selection[0].clone();
        let pts = ed.get(&id).unwrap().world_points();
        assert!((pts[1].y).abs() < 1e-6, "snapped to horizontal");
        let end = ed
            .handles()
            .into_iter()
            .find(|(h, _)| *h == Handle::Point(1))
            .unwrap()
            .1;
        drag(&mut ed, (end.x, end.y), (50.0, 200.0), NO);
        let pts = ed.get(&id).unwrap().world_points();
        assert!(pts[1].dist(pt(50.0, 200.0)) < 1e-6);
        assert!(pts[0].dist(pt(0.0, 0.0)) < 1e-6);
    }

    #[test]
    fn eraser_removes_what_it_touches() {
        let mut ed = Editor::new(4);
        let a = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        let b = rect(&mut ed, (100.0, 0.0), (150.0, 50.0));
        ed.take_changes();
        ed.set_tool(Tool::Eraser);
        drag(&mut ed, (-20.0, 25.0), (60.0, 25.0), NO);
        assert!(ed.get(&a).is_none() && ed.get(&b).is_some());
        assert_eq!(ed.take_changes(), vec![Change::Remove(a)]);
    }

    #[test]
    fn freedraw_records_points() {
        let mut ed = Editor::new(4);
        ed.set_tool(Tool::Freedraw);
        drag(&mut ed, (0.0, 0.0), (100.0, 50.0), NO);
        let e = &ed.elements()[0];
        assert_eq!(e.kind, Kind::Freedraw);
        assert!(e.points.len() >= 5);
        assert_eq!(ed.take_changes().len(), 1);
        ed.undo();
        assert!(ed.elements().is_empty());
    }

    #[test]
    fn text_is_created_edited_and_empty_text_vanishes() {
        let mut ed = Editor::new(6);
        ed.set_tool(Tool::Text);
        ed.pointer_down(pt(100.0, 100.0), 0, NO);
        ed.pointer_up(pt(100.0, 100.0), NO);
        let req = ed.take_text_request().expect("text box requested");
        ed.update_text(&req.id, "Olá");
        ed.commit_text(&req.id, "Olá\nmundo");
        let e = ed.get(&req.id).unwrap();
        assert_eq!(e.text.as_deref(), Some("Olá\nmundo"));
        assert!((e.height - 2.0 * 20.0 * LINE_HEIGHT).abs() < 1e-6);
        assert!(ed.take_changes().contains(&Change::Put(req.id.clone())));
        ed.undo();
        assert!(ed.get(&req.id).is_none(), "one undo removes the new text");

        ed.set_tool(Tool::Text);
        ed.pointer_down(pt(0.0, 0.0), 0, NO);
        let req = ed.take_text_request().unwrap();
        ed.commit_text(&req.id, "   ");
        assert!(ed.get(&req.id).is_none());
        assert!(
            ed.take_changes()
                .iter()
                .all(|c| !matches!(c, Change::Put(id) if *id == req.id))
        );
    }

    #[test]
    fn double_click_on_a_shape_adds_a_centred_label() {
        let mut ed = Editor::new(6);
        rect(&mut ed, (0.0, 0.0), (200.0, 100.0));
        ed.double_click(pt(1.0, 50.0));
        let req = ed.take_text_request().unwrap();
        ed.commit_text(&req.id, "Ideia");
        let t = ed.get(&req.id).unwrap();
        assert!(t.center().dist(pt(100.0, 50.0)) < 1e-6);
    }

    #[test]
    fn zoom_keeps_the_point_under_the_cursor() {
        let mut ed = Editor::new(1);
        let s = pt(300.0, 200.0);
        let before = ed.view.to_world(s);
        ed.wheel(s, 0.0, -120.0, Mods { ctrl: true, ..NO });
        assert!(ed.view.zoom > 1.0);
        assert!(ed.view.to_world(s).dist(before) < 1e-9);
        ed.zoom_at(s, 1000.0);
        assert_eq!(ed.view.zoom, MAX_ZOOM);
    }

    #[test]
    fn copy_paste_round_trips_excalidraw_json() {
        let mut ed = Editor::new(8);
        let id = rect(&mut ed, (0.0, 0.0), (100.0, 100.0));
        let data = ed.copy().unwrap();
        assert!(data.contains("excalidraw/clipboard"));
        ed.pointer_move(pt(500.0, 500.0), NO);
        assert!(ed.paste(&data));
        let new = ed.selection[0].clone();
        assert_ne!(new, id);
        assert!(ed.get(&new).unwrap().center().dist(pt(500.0, 500.0)) < 1e-6);
        assert!(ed.paste("só texto"));
        assert_eq!(ed.get(&ed.selection[0]).unwrap().kind, Kind::Text);
    }

    #[test]
    fn reorder_moves_selection_through_the_stack() {
        let mut ed = Editor::new(8);
        let a = rect(&mut ed, (0.0, 0.0), (100.0, 100.0));
        let b = rect(&mut ed, (10.0, 10.0), (110.0, 110.0));
        let c = rect(&mut ed, (20.0, 20.0), (120.0, 120.0));
        let order = |ed: &Editor| {
            ed.elements()
                .iter()
                .map(|e| e.id.clone())
                .collect::<Vec<_>>()
        };
        ed.selection = vec![a.clone()];
        ed.reorder(true, false);
        assert_eq!(order(&ed), vec![b.clone(), a.clone(), c.clone()]);
        ed.reorder(true, true);
        assert_eq!(order(&ed), vec![b.clone(), c.clone(), a.clone()]);
        ed.selection = vec![a.clone()];
        ed.reorder(false, true);
        assert_eq!(order(&ed), vec![a, b, c]);
    }

    #[test]
    fn shortcuts_switch_tools_and_delete() {
        let mut ed = Editor::new(8);
        assert!(ed.key_down("r", NO));
        assert_eq!(ed.tool, Tool::Rectangle);
        assert!(ed.key_down("5", NO));
        assert_eq!(ed.tool, Tool::Arrow);
        let id = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        ed.key_down("ArrowRight", SHIFT);
        assert_eq!(ed.get(&id).unwrap().x, 10.0);
        ed.key_down("Delete", NO);
        assert!(ed.elements().is_empty());
        ed.key_down("z", Mods { ctrl: true, ..NO });
        assert_eq!(ed.elements().len(), 1);
        assert!(!ed.key_down("k", NO));
    }

    #[test]
    fn remote_updates_respect_versions() {
        let mut ed = Editor::new(8);
        let id = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        let mut stale = ed.get(&id).unwrap().clone();
        stale.version = 0;
        stale.x = 999.0;
        ed.apply_remote_put(stale);
        assert_eq!(ed.get(&id).unwrap().x, 0.0);
        let mut newer = ed.get(&id).unwrap().clone();
        newer.version += 5;
        newer.x = 7.0;
        ed.apply_remote_put(newer);
        assert_eq!(ed.get(&id).unwrap().x, 7.0);
        ed.apply_remote_remove(&id);
        assert!(ed.elements().is_empty() && ed.selection.is_empty());
    }

    #[test]
    fn reloading_from_the_vault_wins_but_waits_for_the_user() {
        let mut ed = Editor::new(9);
        let a = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        let b = rect(&mut ed, (100.0, 0.0), (150.0, 50.0));
        ed.take_changes();
        // The vault kept another device's older-numbered copy of `a` and
        // dropped `b`.
        let mut merged = ed.get(&a).unwrap().clone();
        merged.version = 0;
        merged.x = 42.0;
        ed.selection = vec![a.clone(), b.clone()];
        // Mid-drag, nothing changes.
        ed.pointer_down(pt(200.0, 200.0), 0, NO);
        assert!(ed.busy());
        assert!(!ed.reload_stored(vec![merged.clone()]));
        assert!(ed.get(&b).is_some());
        ed.pointer_up(pt(200.0, 200.0), NO);
        ed.take_changes();
        ed.selection = vec![a.clone(), b.clone()];
        assert!(ed.reload_stored(vec![merged]));
        assert_eq!(ed.get(&a).unwrap().x, 42.0);
        assert!(ed.get(&b).is_none());
        assert_eq!(ed.selection, vec![a]);
        assert!(ed.take_changes().is_empty());
    }

    #[test]
    fn undo_after_a_reload_never_brings_back_a_copy_from_before_the_merge() {
        let mut ed = Editor::new(21);
        let a = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        let b = rect(&mut ed, (100.0, 0.0), (150.0, 50.0));
        ed.take_changes();
        // Another device moved `a`; `b` is untouched.
        let mut moved = ed.get(&a).unwrap().clone();
        moved.version += 3;
        moved.x = 300.0;
        let same_b = ed.get(&b).unwrap().clone();
        assert!(ed.reload_stored(vec![moved, same_b]));
        // The only step left is creating `b`; undoing it leaves `a` where
        // the other device put it.
        assert!(ed.can_undo());
        ed.undo();
        assert!(ed.get(&b).is_none());
        assert_eq!(ed.get(&a).unwrap().x, 300.0);
        assert!(!ed.can_undo());
        ed.redo();
        assert!(ed.get(&b).is_some());
        assert_eq!(ed.get(&a).unwrap().x, 300.0);
    }

    #[test]
    fn load_assigns_order_keys_and_ids_are_unique() {
        let mut ed = Editor::new(11);
        let mut els = Vec::new();
        for i in 0..5 {
            let mut e = Element::new(
                format!("e{i}"),
                Kind::Rectangle,
                pt(i as f64, 0.0),
                &Style::default(),
                1,
            );
            e.width = 10.0;
            e.height = 10.0;
            els.push(e);
        }
        ed.load(els);
        let keys: Vec<_> = ed.elements().iter().map(|e| e.z.clone().unwrap()).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);
        let ids: HashSet<String> = (0..1000).map(|_| ed.new_id()).collect();
        assert_eq!(ids.len(), 1000);
    }

    #[test]
    fn overlay_shows_handles_only_for_select() {
        let mut ed = Editor::new(2);
        rect(&mut ed, (0.0, 0.0), (100.0, 100.0));
        let o = ed.overlay();
        assert_eq!(o.boxes.len(), 1);
        assert_eq!(o.boxes[0].handles.len(), 9);
        ed.set_tool(Tool::Rectangle);
        assert!(ed.overlay().boxes.is_empty());
    }

    // Note cards (phase 18, deliverable 4a).

    const NOTE_A: &str = "3f2a0c1e-5b6d-4e7f-8a9b-0c1d2e3f4a5b";
    const NOTE_B: &str = "00000000-0000-4000-8000-000000000001";

    fn notes(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn cards_come_in_as_one_step_centred_where_the_note_was_dropped() {
        let mut ed = Editor::new(21);
        ed.resize_view(1000.0, 800.0);
        let n = ed.insert_cards(&notes(&[NOTE_A, NOTE_B]), Some(pt(500.0, 400.0)));
        assert_eq!(n, 2);
        let cards: Vec<&Element> = ed.elements().iter().collect();
        assert_eq!(
            cards.iter().map(|e| card_note(e)).collect::<Vec<_>>(),
            vec![Some(NOTE_A), Some(NOTE_B)]
        );
        // Side by side, the pair centred on the drop point, the size of a card.
        let b = ed.selection_bounds().unwrap();
        assert!(b.center().dist(pt(500.0, 400.0)) < 2.0, "{:?}", b.center());
        assert_eq!((cards[0].width, cards[0].height), (CARD_WIDTH, CARD_HEIGHT));
        assert_eq!(cards[1].x - cards[0].x, CARD_WIDTH + CARD_GAP);
        assert_eq!(cards[0].y, cards[1].y);
        assert_eq!(ed.selection.len(), 2);
        assert_eq!(ed.take_changes().len(), 2);
        // One Ctrl+Z takes both back.
        ed.undo();
        assert!(ed.elements().is_empty());
    }

    #[test]
    fn cards_skip_what_is_not_a_note_id_and_wait_while_the_user_is_busy() {
        let mut ed = Editor::new(22);
        assert_eq!(ed.insert_cards(&notes(&["x", "", "NOTA"]), None), 0);
        assert!(ed.elements().is_empty() && !ed.can_undo());
        let id = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        ed.begin_text_edit(&id);
        ed.take_changes();
        assert_eq!(ed.insert_cards(&notes(&[NOTE_A]), None), 0);
        assert_eq!(ed.elements().len(), 1);
        assert!(ed.take_changes().is_empty());
    }

    #[test]
    fn at_most_fifty_cards_come_in_at_once_in_a_square_grid() {
        let mut ed = Editor::new(23);
        let many: Vec<String> = (0..60)
            .map(|i| format!("00000000-0000-4000-8000-{i:012x}"))
            .collect();
        assert_eq!(ed.insert_cards(&many, None), MAX_CARDS_AT_ONCE);
        // 50 cards: 8 columns, so 7 rows.
        let xs: HashSet<i64> = ed.elements().iter().map(|e| e.x as i64).collect();
        let ys: HashSet<i64> = ed.elements().iter().map(|e| e.y as i64).collect();
        assert_eq!((xs.len(), ys.len()), (8, 7));
        // All of them on screen afterwards.
        assert!(ed.selection_in_view());
    }

    #[test]
    fn cards_away_from_the_drawing_land_below_it() {
        let mut ed = Editor::new(24);
        ed.resize_view(800.0, 600.0);
        rect(&mut ed, (0.0, 0.0), (800.0, 600.0));
        ed.take_changes();
        ed.insert_cards(&notes(&[NOTE_A]), None);
        let card = ed
            .elements()
            .iter()
            .find(|e| card_note(e).is_some())
            .unwrap();
        assert!(card.y >= 600.0, "{}", card.y);
        // A drop that came with no position lands the same way, never at NaN.
        ed.insert_cards(&notes(&[NOTE_B]), Some(pt(f64::NAN, 10.0)));
        let b = ed
            .elements()
            .iter()
            .find(|e| card_note(e) == Some(NOTE_B))
            .unwrap();
        assert!(b.x.is_finite() && b.y >= 600.0, "{} {}", b.x, b.y);
    }

    #[test]
    fn the_host_sees_every_card_and_hears_of_it_only_when_cards_change() {
        let mut ed = Editor::new(25);
        ed.resize_view(1000.0, 800.0);
        let empty = ed.cards_key();
        ed.insert_cards(&notes(&[NOTE_A]), Some(pt(500.0, 400.0)));
        rect(&mut ed, (10.0, 10.0), (60.0, 60.0));
        let seen = ed.cards();
        let card = ed
            .elements()
            .iter()
            .find(|e| card_note(e).is_some())
            .unwrap()
            .clone();
        assert_eq!(
            seen,
            vec![CardView {
                id: card.id.clone(),
                note: NOTE_A.into()
            }]
        );
        // The card is centred on the drop point, at its usual size.
        let c = ed.view.to_screen(card.center());
        assert!((c.x - 500.0).abs() < 1e-9 && (c.y - 400.0).abs() < 1e-9);
        assert_eq!((card.width, card.height), (CARD_WIDTH, CARD_HEIGHT));
        let key = ed.cards_key();
        assert_ne!(key, empty);
        // Zooming or scrolling it out of sight changes nothing the host is
        // told: the card is still listed, with the same key.
        ed.zoom_at(pt(500.0, 400.0), 0.5);
        ed.view.scroll = pt(50_000.0, 50_000.0);
        assert_eq!((ed.cards(), ed.cards_key()), (seen, key));
        // Another card changes the key; undoing it brings the first back.
        ed.insert_cards(&notes(&[NOTE_B]), None);
        assert_eq!(ed.cards().len(), 2);
        assert_ne!(ed.cards_key(), key);
        ed.undo();
        assert_eq!(ed.cards_key(), key);
    }

    #[test]
    fn a_note_comes_in_as_one_card_however_often_it_is_added() {
        let mut ed = Editor::new(26);
        ed.resize_view(1000.0, 800.0);
        // Named twice in one go: one card.
        assert_eq!(ed.insert_cards(&notes(&[NOTE_A, NOTE_A, NOTE_B]), None), 2);
        // Already on the board: nothing comes in, and nothing is undone.
        assert_eq!(ed.insert_cards(&notes(&[NOTE_A, NOTE_B]), None), 0);
        assert_eq!(ed.cards().len(), 2);
        // Once their cards are deleted, the notes can come back.
        ed.select_all();
        ed.delete_selection();
        assert!(ed.cards().is_empty());
        assert_eq!(ed.insert_cards(&notes(&[NOTE_A]), None), 1);
    }

    #[test]
    fn duplicating_or_pasting_never_makes_a_second_card_for_a_note() {
        let mut ed = Editor::new(28);
        ed.resize_view(1000.0, 800.0);
        ed.insert_cards(&notes(&[NOTE_A]), None);
        let card = ed.cards()[0].id.clone();
        rect(&mut ed, (600.0, 600.0), (700.0, 700.0));
        let count = |ed: &Editor| ed.elements().iter().filter(|e| !e.is_deleted).count();
        // Ctrl+D copies the shape but not the card, which stays selected.
        ed.select_all();
        let data = ed.copy().unwrap();
        ed.duplicate();
        assert_eq!(ed.cards().len(), 1);
        assert_eq!(count(&ed), 3);
        assert!(ed.selection.contains(&card));
        // Pasting on the same board brings the shape, not the card again.
        assert!(ed.paste(&data));
        assert_eq!(ed.cards().len(), 1);
        assert_eq!(count(&ed), 4);
        // A clipboard of cards only for notes already here adds nothing.
        ed.selection = vec![card];
        let only_card = ed.copy().unwrap();
        assert!(!ed.paste(&only_card));
        // On another board the card comes in, once.
        let mut other = Editor::new(29);
        other.resize_view(1000.0, 800.0);
        assert!(other.paste(&data));
        assert_eq!(other.cards().len(), 1);
    }

    #[test]
    fn a_card_writes_the_text_handed_in_for_its_note_and_redraws_when_it_changes() {
        let mut ed = Editor::new(27);
        ed.resize_view(1000.0, 800.0);
        ed.insert_cards(&notes(&[NOTE_A, NOTE_B]), None);
        let card = ed
            .elements()
            .iter()
            .find(|e| card_note(e) == Some(NOTE_A))
            .unwrap()
            .clone();
        let other = ed
            .elements()
            .iter()
            .find(|e| card_note(e) == Some(NOTE_B))
            .unwrap()
            .clone();
        // Nothing handed in yet: the box only.
        assert!(ed.card_text(&card).is_empty());
        ed.dirty = false;
        let text = |title: &str| CardText {
            title: title.into(),
            ..CardText::default()
        };
        ed.set_card_texts(HashMap::from([(NOTE_A.to_owned(), text("Métodos"))]));
        assert!(ed.dirty && ed.card_round() == 1);
        let written = ed.card_text(&card);
        assert!(
            written
                .iter()
                .any(|c| matches!(c, Cmd::Text { lines, .. } if lines == &["Métodos"]))
        );
        assert!(ed.card_text(&other).is_empty());
        // The same texts again: no new round, nothing to draw again.
        ed.dirty = false;
        ed.set_card_texts(HashMap::from([(NOTE_A.to_owned(), text("Métodos"))]));
        assert!(!ed.dirty && ed.card_round() == 1);
        // A plain box never writes, whatever was handed in.
        rect(&mut ed, (2000.0, 2000.0), (2100.0, 2100.0));
        let plain = ed.elements().last().unwrap().clone();
        assert!(ed.card_text(&plain).is_empty());
    }

    #[test]
    fn a_double_click_or_enter_on_a_card_opens_its_note_and_types_no_label() {
        let mut ed = Editor::new(26);
        ed.resize_view(1000.0, 800.0);
        ed.insert_cards(&notes(&[NOTE_A]), Some(pt(500.0, 400.0)));
        ed.take_changes();
        ed.double_click(pt(500.0, 400.0));
        assert_eq!(ed.take_card_request().as_deref(), Some(NOTE_A));
        assert_eq!(ed.take_card_request(), None);
        assert!(ed.editing().is_none());
        assert_eq!(ed.elements().len(), 1);
        assert!(ed.key_down("Enter", NO));
        assert_eq!(ed.take_card_request().as_deref(), Some(NOTE_A));
        // A plain box still takes a label.
        let id = rect(&mut ed, (0.0, 0.0), (100.0, 100.0));
        ed.double_click(pt(50.0, 50.0));
        assert_eq!(ed.take_card_request(), None);
        assert!(ed.editing().is_some_and(|t| t != id));
    }

    #[test]
    fn a_mermaid_diagram_while_text_is_being_typed_is_refused_not_lost() {
        let mut ed = Editor::new(12);
        let id = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        ed.begin_text_edit(&id);
        ed.take_changes();
        assert_eq!(
            ed.insert_mermaid("flowchart TD\nA --> B"),
            Err(crate::mermaid::Problem::Busy)
        );
        assert_eq!(ed.elements().len(), 1);
        assert!(ed.take_changes().is_empty());
    }

    #[test]
    fn a_mermaid_diagram_comes_in_as_one_step_that_undo_takes_back_whole() {
        let mut ed = Editor::new(11);
        let before = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        ed.take_changes();
        let n = ed
            .insert_mermaid("flowchart TD\nA[Nota] --> B{Ler?}\nB -->|sim| C[Diagrama]")
            .unwrap();
        // Three boxes, three labels, two arrows and the arrow label.
        assert_eq!(n, 9);
        assert_eq!(ed.elements().len(), 10);
        assert_eq!(ed.selection.len(), 9);
        assert!(!ed.selection.contains(&before));
        let changes = ed.take_changes();
        assert_eq!(changes.len(), 9);
        assert!(changes.iter().all(|c| matches!(c, Change::Put(_))));
        // Centred in the view.
        let b = ed
            .selection
            .iter()
            .filter_map(|id| ed.get(id))
            .map(Element::world_bounds)
            .reduce(Rect::union)
            .unwrap();
        assert!(b.center().dist(ed.view.world_rect().center()) < 1.0);
        ed.undo();
        assert_eq!(ed.elements().len(), 1);
        assert_eq!(ed.get(&before).map(|e| e.id.clone()), Some(before.clone()));
        let removed = ed.take_changes();
        assert_eq!(removed.len(), 9);
        assert!(removed.iter().all(|c| matches!(c, Change::Remove(_))));
        ed.redo();
        assert_eq!(ed.elements().len(), 10);
    }

    #[test]
    fn a_diagram_never_lands_on_top_of_what_is_already_drawn() {
        let mut ed = Editor::new(12);
        // A box right in the middle of the view, where a diagram would go.
        let c = ed.view.world_rect().center();
        let mine = rect(&mut ed, (c.x - 60.0, c.y - 40.0), (c.x + 60.0, c.y + 40.0));
        let other = rect(
            &mut ed,
            (c.x - 300.0, c.y + 100.0),
            (c.x - 200.0, c.y + 150.0),
        );
        ed.take_changes();
        ed.insert_mermaid("flowchart LR\nA[Ideia] --> B[Rascunho]\nB --> C{Revisar}")
            .unwrap();
        let taken = [&mine, &other]
            .into_iter()
            .map(|id| ed.get(id).unwrap().world_bounds())
            .reduce(Rect::union)
            .unwrap();
        let diagram = ed
            .selection
            .iter()
            .filter_map(|id| ed.get(id))
            .map(Element::world_bounds)
            .reduce(Rect::union)
            .unwrap();
        assert!(!diagram.intersects(taken), "{diagram:?} over {taken:?}");
        assert!(diagram.min.y > taken.max.y, "below what is there");
        assert!(
            (diagram.min.x - taken.min.x).abs() < 1.0,
            "lined up on the left"
        );
        // And the view moves to show it.
        assert!(ed.view.world_rect().contains_rect(diagram));
        // One Ctrl+Z still takes the whole diagram back.
        ed.undo();
        assert_eq!(ed.elements().len(), 2);
    }

    #[test]
    fn a_shape_dropped_with_escape_does_not_ride_along_with_the_diagram() {
        let mut ed = Editor::new(13);
        ed.set_tool(Tool::Rectangle);
        ed.pointer_down(pt(0.0, 0.0), 0, NO);
        ed.pointer_move(pt(80.0, 60.0), NO);
        assert_eq!(ed.elements().len(), 1);
        // Escape before the button is let go: the half-drawn shape goes.
        assert!(ed.key_down("Escape", NO));
        ed.pointer_up(pt(80.0, 60.0), NO);
        assert!(ed.elements().is_empty());
        assert!(ed.take_changes().is_empty() && !ed.can_undo());
        ed.insert_mermaid("flowchart TD\nA --> B").unwrap();
        // One Ctrl+Z takes back the diagram and leaves no stray box behind.
        ed.undo();
        assert!(ed.elements().is_empty(), "{:?}", ed.elements());
        assert!(!ed.can_undo());
        // Changing tool mid-drag is the same: nothing is left half done.
        ed.set_tool(Tool::Ellipse);
        ed.pointer_down(pt(0.0, 0.0), 0, NO);
        ed.pointer_move(pt(50.0, 50.0), NO);
        ed.set_tool(Tool::Select);
        assert!(ed.elements().is_empty());
        assert!(ed.insert_mermaid("flowchart TD\nA --> B").is_ok());
    }

    #[test]
    fn a_diagram_too_big_for_the_farthest_zoom_opens_at_its_start() {
        for dir in ["TD", "BT", "LR", "RL"] {
            let mut ed = Editor::new(14);
            let chain: String = (0..59).map(|i| format!("N{i} --> N{}\n", i + 1)).collect();
            ed.insert_mermaid(&format!("flowchart {dir}\n{chain}"))
                .unwrap();
            assert_eq!(ed.view.zoom, MIN_ZOOM, "{dir}");
            let view = ed.view.world_rect();
            let label = |t: &str| {
                ed.elements()
                    .iter()
                    .find(|e| e.text.as_deref() == Some(t))
                    .map(Element::world_bounds)
                    .unwrap()
            };
            // The first box is on screen; the last one is not.
            assert!(view.contains_rect(label("N0")), "{dir}: {view:?}");
            assert!(!view.contains_rect(label("N59")), "{dir}");
        }
    }

    #[test]
    fn a_bad_diagram_changes_nothing_and_a_big_one_zooms_out_to_fit() {
        let mut ed = Editor::new(5);
        let err = ed.insert_mermaid("flowchart TD\nA -> B").unwrap_err();
        assert_eq!(err.line(), Some(2));
        assert!(ed.elements().is_empty() && !ed.can_undo());
        assert!(ed.take_changes().is_empty());
        let chain: String = (0..20).map(|i| format!("N{i} --> N{}\n", i + 1)).collect();
        ed.insert_mermaid(&chain).unwrap();
        let b = ed
            .elements()
            .iter()
            .map(Element::world_bounds)
            .reduce(Rect::union)
            .unwrap();
        assert!(ed.view.zoom < 1.0);
        assert!(ed.view.world_rect().contains_rect(b));
    }

    #[test]
    fn the_shape_list_counts_a_group_once_and_leaves_out_lines_and_locked() {
        let mut ed = Editor::new(21);
        ed.insert_mermaid("flowchart TD\nA[Um] --> B{Dois?}")
            .unwrap();
        ed.selection.clear();
        let loose = rect(&mut ed, (900.0, 900.0), (950.0, 950.0));
        let locked = rect(&mut ed, (1000.0, 900.0), (1050.0, 950.0));
        ed.selection = vec![locked];
        ed.toggle_lock();
        ed.selection.clear();
        let list = ed.shapes();
        // Two boxes with their labels and the loose box; the arrow and
        // the locked box are not on the list.
        let kinds: Vec<&str> = list.iter().map(|s| s.kind).collect();
        assert_eq!(kinds, vec!["box", "diamond", "box"]);
        assert_eq!(list[0].label, "Um");
        assert_eq!(list[1].label, "Dois?");
        assert_eq!(list[2].id, loose);
        assert_eq!(list[2].label, "");
        // With a pick, only what is picked.
        ed.selection = vec![loose];
        assert_eq!(ed.shapes().len(), 1);
    }

    /// The list as the window hands it back: every shape on the board.
    fn listed(ed: &mut Editor) -> Vec<ListedShape> {
        ed.selection.clear();
        ed.shapes()
            .into_iter()
            .map(|s| ListedShape {
                id: s.id,
                members: s.members,
            })
            .collect()
    }

    #[test]
    fn loose_actions_land_as_one_step_that_undo_takes_back() {
        let mut ed = Editor::new(22);
        let a = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        let b = rect(&mut ed, (100.0, 80.0), (150.0, 130.0));
        let list = listed(&mut ed);
        assert_eq!(list[0].id, a);
        ed.take_changes();
        let n = ed
            .apply_actions(
                "align top 1 2\nadd box \"Novo\"\nconnect 1 3 \"sim\"",
                &list,
            )
            .unwrap();
        assert_eq!(n, 3);
        assert_eq!(ed.get(&b).unwrap().y, ed.get(&a).unwrap().y);
        // Two boxes, a new box and its label, an arrow and its label.
        assert_eq!(ed.elements().len(), 6);
        let changed = ed.take_changes();
        // `a` already sat at the top: it is picked, but not written again.
        assert!(
            !changed
                .iter()
                .any(|c| matches!(c, Change::Put(id) if *id == a)),
            "{changed:?}"
        );
        assert!(ed.selection.contains(&a) && ed.selection.contains(&b));
        ed.undo();
        assert_eq!(ed.elements().len(), 2);
        assert_eq!(ed.get(&b).unwrap().y, 80.0);
        assert!(!ed.can_undo() || ed.can_redo());
    }

    #[test]
    fn loose_actions_change_nothing_when_refused_busy_or_out_of_date() {
        let mut ed = Editor::new(23);
        let a = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        let b = rect(&mut ed, (100.0, 80.0), (150.0, 130.0));
        let list = listed(&mut ed);
        ed.take_changes();
        let err = ed
            .apply_actions("align top 1 2\nconnect 1 9", &list)
            .unwrap_err();
        assert_eq!(err.line(), Some(2));
        assert_eq!(ed.get(&b).unwrap().y, 80.0);
        // A text being typed elsewhere: nothing moves.
        ed.double_click(pt(600.0, 600.0));
        let typing = ed.take_text_request().unwrap().id;
        assert_eq!(
            ed.apply_actions("align top 1 2", &list),
            Err(crate::actions::Problem::Busy)
        );
        ed.commit_text(&typing, "");
        assert!(ed.get(&a).is_some() && ed.get(&b).is_some());
        assert_eq!(ed.get(&b).unwrap().y, 80.0);
        ed.take_changes();
        // The same live shape under two numbers is refused.
        let twice = vec![list[0].clone(), list[0].clone()];
        assert_eq!(
            ed.apply_actions("align top 1 2", &twice),
            Err(crate::actions::Problem::Gone)
        );
        // `b` locked since the list was made, with `a` still fine: the
        // numbers no longer point where they did.
        ed.selection = vec![b.clone()];
        ed.toggle_lock();
        ed.selection.clear();
        ed.take_changes();
        assert_eq!(
            ed.apply_actions("align top 1 2", &list),
            Err(crate::actions::Problem::Gone)
        );
        assert_eq!(ed.get(&b).unwrap().y, 80.0);
        assert!(ed.take_changes().is_empty());
    }

    #[test]
    fn a_shape_that_gained_an_element_since_it_was_listed_is_out_of_date() {
        let mut ed = Editor::new(24);
        let a = rect(&mut ed, (0.0, 0.0), (50.0, 50.0));
        let b = rect(&mut ed, (100.0, 80.0), (150.0, 130.0));
        let list = listed(&mut ed);
        // Meanwhile (say, from another device) a text is grouped with `b`.
        ed.double_click(pt(600.0, 600.0));
        let t = ed.take_text_request().unwrap().id;
        ed.commit_text(&t, "nota");
        ed.selection = vec![b.clone(), t.clone()];
        ed.group();
        ed.selection.clear();
        ed.take_changes();
        let before = ed.get(&t).unwrap().clone();
        assert_eq!(
            ed.apply_actions("align top 1 2", &list),
            Err(crate::actions::Problem::Gone)
        );
        assert_eq!(ed.get(&t).unwrap(), &before);
        assert_eq!(ed.get(&b).unwrap().y, 80.0);
        assert!(ed.get(&a).is_some());
        // Listed again, the actions go through and the text moves with `b`.
        let fresh = listed(&mut ed);
        ed.apply_actions("align top 1 2", &fresh).unwrap();
        assert_eq!(ed.get(&b).unwrap().y, ed.get(&a).unwrap().y);
        assert_ne!(ed.get(&t).unwrap().y, before.y);
    }

    #[test]
    fn a_label_typed_on_a_shape_is_listed_with_it_and_a_loose_text_alone() {
        let mut ed = Editor::new(25);
        let a = rect(&mut ed, (0.0, 0.0), (200.0, 100.0));
        ed.double_click(pt(1.0, 50.0));
        let label = ed.take_text_request().unwrap().id;
        ed.commit_text(&label, "Coleta");
        // Grouped: one shape, with its words, and the two move together.
        let box_ = ed.get(&a).unwrap();
        assert!(!box_.group_ids.is_empty());
        assert_eq!(ed.get(&label).unwrap().group_ids, box_.group_ids);
        // A text typed on empty board stays a shape of its own.
        ed.double_click(pt(600.0, 600.0));
        let loose = ed.take_text_request().unwrap().id;
        ed.commit_text(&loose, "solto");
        ed.selection.clear();
        let list = ed.shapes();
        assert_eq!(list.len(), 2, "{list:?}");
        assert_eq!(list[0].id, a);
        assert_eq!((list[0].kind, list[0].label.as_str()), ("box", "Coleta"));
        assert_eq!(list[0].members.len(), 2);
        assert_eq!((list[1].kind, list[1].label.as_str()), ("text", "solto"));
        assert!(ed.get(&loose).unwrap().group_ids.is_empty());
        // An empty label leaves the shape as it was, with no group.
        let b = rect(&mut ed, (0.0, 300.0), (100.0, 400.0));
        ed.double_click(pt(1.0, 350.0));
        let none = ed.take_text_request().unwrap().id;
        ed.commit_text(&none, "  ");
        assert!(ed.get(&b).unwrap().group_ids.is_empty());
    }

    // Arrows held to note cards (phase 18, deliverable 4b).

    /// Two cards side by side, NOTE_A's at x 260..500 and NOTE_B's at
    /// 520..760 (y 320..480), with nothing selected; returns their ids.
    fn two_cards(ed: &mut Editor) -> (String, String) {
        ed.resize_view(1000.0, 800.0);
        ed.insert_cards(&notes(&[NOTE_A, NOTE_B]), Some(pt(510.0, 400.0)));
        ed.selection.clear();
        ed.take_changes();
        let id = |n| {
            ed.elements()
                .iter()
                .find(|e| card_note(e) == Some(n))
                .unwrap()
                .id
                .clone()
        };
        (id(NOTE_A), id(NOTE_B))
    }

    /// Draws an arrow from screen point `a` to `b` and returns it as
    /// the board holds it once the step closes.
    fn arrow_from(ed: &mut Editor, a: (f64, f64), b: (f64, f64)) -> Element {
        ed.set_tool(Tool::Arrow);
        drag(ed, a, b, NO);
        ed.get(&ed.selection[0]).unwrap().clone()
    }

    /// A new board with what is selected on `ed` copied and pasted on it.
    fn pasted_on_another_board(ed: &Editor) -> Editor {
        let data = ed.copy().unwrap();
        let mut other = Editor::new(46);
        other.resize_view(1000.0, 800.0);
        assert!(other.paste(&data));
        other
    }

    /// The first arrow on board `ed`.
    fn first_arrow(ed: &Editor) -> &Element {
        ed.elements()
            .iter()
            .find(|e| e.kind == Kind::Arrow)
            .unwrap()
    }

    #[test]
    fn an_arrow_drawn_between_two_cards_holds_to_both_and_meets_their_edges() {
        let mut ed = Editor::new(41);
        let (a, b) = two_cards(&mut ed);
        let ar = arrow_from(&mut ed, (300.0, 400.0), (700.0, 400.0));
        assert_eq!(bind::bound(&ar, End::Start), Some(a.as_str()));
        assert_eq!(bind::bound(&ar, End::End), Some(b.as_str()));
        let w = ar.world_points();
        let (ca, cb) = (ed.get(&a).unwrap(), ed.get(&b).unwrap());
        assert!(
            (w[0].x - (ca.x + ca.width + bind::GAP)).abs() < 1e-6,
            "{w:?}"
        );
        assert!((w[1].x - (cb.x - bind::GAP)).abs() < 1e-6, "{w:?}");
        // One step: a single undo takes the arrow away.
        ed.undo();
        assert!(ed.get(&ar.id).is_none());
    }

    #[test]
    fn moving_a_card_takes_the_held_end_along_in_the_same_step() {
        let mut ed = Editor::new(42);
        let (_, b) = two_cards(&mut ed);
        let ar = arrow_from(&mut ed, (300.0, 400.0), (700.0, 400.0));
        ed.take_changes();
        // Drag card B down 300: the end follows, aimed at it.
        drag(&mut ed, (700.0, 400.0), (700.0, 700.0), NO);
        let moved = ed.get(&ar.id).unwrap();
        let cb = ed.get(&b).unwrap();
        let end = *moved.world_points().last().unwrap();
        assert!(bind::on_card(cb, end, bind::GAP + 1e-6), "{end:?}");
        assert!(end.y > 600.0, "{end:?}");
        let changes = ed.take_changes();
        assert!(changes.contains(&Change::Put(ar.id.clone())));
        // Undo puts card and arrow back together.
        ed.undo();
        assert_eq!(ed.get(&ar.id).unwrap().world_points(), ar.world_points());
    }

    #[test]
    fn an_arrow_dragged_off_its_cards_lets_go_and_one_on_empty_space_holds_nothing() {
        let mut ed = Editor::new(43);
        two_cards(&mut ed);
        let ar = arrow_from(&mut ed, (300.0, 400.0), (700.0, 400.0));
        // Select the arrow alone and move it far away: both ends let go.
        ed.selection = vec![ar.id.clone()];
        let mid = ar.world_points()[0] + (ar.world_points()[1] - ar.world_points()[0]) * 0.5;
        drag(&mut ed, (mid.x, mid.y), (mid.x, mid.y + 300.0), NO);
        assert!(!bind::is_bound(ed.get(&ar.id).unwrap()));
        let free = arrow_from(&mut ed, (100.0, 100.0), (200.0, 150.0));
        assert!(!bind::is_bound(&free));
    }

    #[test]
    fn zoomed_in_a_held_end_nudged_on_its_handle_stays_held() {
        let mut ed = Editor::new(47);
        let (a, _) = two_cards(&mut ed);
        let ar = arrow_from(&mut ed, (300.0, 400.0), (700.0, 400.0));
        // At zoom 2 the pointer reaches 4 units, less than the gap a held
        // end keeps from its card: the end still counts as on it.
        ed.zoom_at(pt(500.0, 400.0), 2.0);
        ed.selection = vec![ar.id.clone()];
        let s = ed.view.to_screen(ar.world_points()[0]);
        drag(&mut ed, (s.x, s.y), (s.x + 2.0, s.y), NO);
        let held = ed.get(&ar.id).unwrap();
        assert_eq!(bind::bound(held, End::Start), Some(a.as_str()));
        let ca = ed.get(&a).unwrap();
        assert!(bind::on_card(ca, held.world_points()[0], bind::GAP + 1e-6));
    }

    #[test]
    fn an_arrow_held_to_a_plain_shape_keeps_its_binding_when_moved_a_little() {
        let mut ed = Editor::new(48);
        ed.resize_view(1000.0, 800.0);
        let shape = rect(&mut ed, (100.0, 100.0), (300.0, 200.0));
        let ar = arrow_from(&mut ed, (500.0, 150.0), (306.0, 150.0));
        // As an Excalidraw drawing brings it: held to the plain rectangle.
        let mut held = ar.clone();
        bind::set_bound(&mut held, End::End, Some(&shape));
        held.version += 1;
        ed.apply_remote_put(held);
        ed.selection = vec![ar.id.clone()];
        ed.nudge(0.0, 3.0);
        assert_eq!(
            bind::bound(ed.get(&ar.id).unwrap(), End::End),
            Some(shape.as_str())
        );
    }

    #[test]
    fn an_arrow_left_behind_by_another_device_snaps_back_when_restyled() {
        let mut ed = Editor::new(49);
        let (_, b) = two_cards(&mut ed);
        let ar = arrow_from(&mut ed, (300.0, 400.0), (700.0, 400.0));
        // Another device moved card B down without moving the arrow.
        let mut moved = ed.get(&b).unwrap().clone();
        moved.y += 300.0;
        moved.version += 1;
        ed.apply_remote_put(moved);
        // Here only the arrow's colour changes: it stays held, and its
        // end goes back to card B's edge.
        ed.selection = vec![ar.id.clone()];
        let mut style = ed.current_style();
        style.stroke_color = "#e03131".into();
        ed.set_style(style);
        let now = ed.get(&ar.id).unwrap();
        assert_eq!(bind::bound(now, End::End), Some(b.as_str()));
        let end = *now.world_points().last().unwrap();
        assert!(
            bind::on_card(ed.get(&b).unwrap(), end, bind::GAP + 1e-6),
            "{end:?}"
        );
    }

    #[test]
    fn dragging_an_end_onto_a_card_holds_it_and_off_lets_go() {
        let mut ed = Editor::new(44);
        let (_, b) = two_cards(&mut ed);
        let ar = arrow_from(&mut ed, (300.0, 400.0), (510.0, 700.0));
        assert_eq!(bind::bound(&ar, End::End), None);
        // Drag the end point onto card B.
        let end = *ar.world_points().last().unwrap();
        drag(&mut ed, (end.x, end.y), (650.0, 420.0), NO);
        let held = ed.get(&ar.id).unwrap().clone();
        assert_eq!(bind::bound(&held, End::End), Some(b.as_str()));
        // And off again, into empty space.
        let end = *held.world_points().last().unwrap();
        ed.selection = vec![ar.id.clone()];
        drag(&mut ed, (end.x, end.y), (650.0, 700.0), NO);
        assert_eq!(bind::bound(ed.get(&ar.id).unwrap(), End::End), None);
    }

    #[test]
    fn copies_of_a_held_arrow_hold_to_nothing_left_behind() {
        let mut ed = Editor::new(45);
        let (a, _) = two_cards(&mut ed);
        let ar = arrow_from(&mut ed, (300.0, 400.0), (700.0, 400.0));
        ed.selection = vec![ar.id.clone()];
        ed.duplicate();
        let copy = ed.get(&ed.selection[0]).unwrap().clone();
        assert_ne!(copy.id, ar.id);
        assert!(!bind::is_bound(&copy));
        // Pasted with card A on another board: the copy holds to the new
        // card A, and lets go of card B, which stayed behind.
        ed.selection = vec![ar.id, a];
        let other = pasted_on_another_board(&ed);
        let pasted = first_arrow(&other);
        let new_card = other.cards()[0].id.clone();
        assert_eq!(bind::bound(pasted, End::Start), Some(new_card.as_str()));
        assert_eq!(bind::bound(pasted, End::End), None);
    }

    #[test]
    fn cards_resized_together_with_their_arrow_keep_it_held() {
        let mut ed = Editor::new(50);
        let (a, b) = two_cards(&mut ed);
        let ar = arrow_from(&mut ed, (300.0, 400.0), (700.0, 400.0));
        // Both cards and the arrow, made three times bigger from a corner:
        // the gap to each edge grows with them, and the arrow stays held.
        ed.set_tool(Tool::Select);
        ed.selection = vec![a.clone(), b.clone(), ar.id.clone()];
        let (_, se) = ed
            .handles()
            .into_iter()
            .find(|(h, _)| *h == Handle::SE)
            .unwrap();
        let g = ed.selection_bounds().unwrap();
        let (w, h) = (g.max.x - g.min.x, g.max.y - g.min.y);
        drag(&mut ed, (se.x, se.y), (se.x + 2.0 * w, se.y + 2.0 * h), NO);
        let now = ed.get(&ar.id).unwrap();
        assert_eq!(bind::bound(now, End::Start), Some(a.as_str()));
        assert_eq!(bind::bound(now, End::End), Some(b.as_str()));
        let w = now.world_points();
        assert!(
            bind::on_card(ed.get(&a).unwrap(), w[0], bind::GAP + 1e-6),
            "{w:?}"
        );
        assert!(
            bind::on_card(ed.get(&b).unwrap(), w[1], bind::GAP + 1e-6),
            "{w:?}"
        );
    }

    #[test]
    fn an_end_only_clicked_keeps_its_binding_even_to_a_card_that_is_gone() {
        let mut ed = Editor::new(51);
        let (_, b) = two_cards(&mut ed);
        let ar = arrow_from(&mut ed, (300.0, 400.0), (700.0, 400.0));
        // Another device deleted card B; here the end handle is clicked.
        ed.apply_remote_remove(&b);
        ed.set_tool(Tool::Select);
        ed.selection = vec![ar.id.clone()];
        let end = *ar.world_points().last().unwrap();
        drag(&mut ed, (end.x, end.y), (end.x, end.y), NO);
        // A click a little off the handle's centre neither moves the end
        // nor lets go of the card.
        drag(
            &mut ed,
            (end.x + 2.0, end.y - 2.0),
            (end.x + 2.0, end.y - 2.0),
            NO,
        );
        let now = ed.get(&ar.id).unwrap();
        assert_eq!(bind::bound(now, End::End), Some(b.as_str()));
        assert_eq!(*now.world_points().last().unwrap(), end);
    }

    #[test]
    fn an_end_held_to_a_plain_shape_keeps_it_when_clicked_or_dragged_off_a_card() {
        let mut ed = Editor::new(52);
        ed.resize_view(1000.0, 800.0);
        let shape = rect(&mut ed, (100.0, 100.0), (300.0, 200.0));
        let ar = arrow_from(&mut ed, (500.0, 150.0), (306.0, 150.0));
        let mut held = ar.clone();
        bind::set_bound(&mut held, End::End, Some(&shape));
        held.version += 1;
        ed.apply_remote_put(held);
        ed.set_tool(Tool::Select);
        ed.selection = vec![ar.id.clone()];
        let end = *ar.world_points().last().unwrap();
        // Clicked, then dragged a little: no card there, so it keeps the shape.
        drag(&mut ed, (end.x, end.y), (end.x, end.y), NO);
        drag(&mut ed, (end.x, end.y), (end.x - 4.0, end.y + 3.0), NO);
        assert_eq!(
            bind::bound(ed.get(&ar.id).unwrap(), End::End),
            Some(shape.as_str())
        );
    }

    #[test]
    fn a_pasted_arrow_keeps_the_rest_of_an_excalidraw_binding() {
        let mut ed = Editor::new(53);
        ed.resize_view(1000.0, 800.0);
        let shape = rect(&mut ed, (100.0, 100.0), (300.0, 200.0));
        let ar = arrow_from(&mut ed, (500.0, 150.0), (312.0, 150.0));
        // As Excalidraw writes it: its own focus and gap, and a field of its own.
        let mut held = ar.clone();
        held.extra.insert(
            "endBinding".into(),
            serde_json::json!({ "elementId": shape, "focus": 0.5, "gap": 12, "mode": "orbit" }),
        );
        held.version += 1;
        ed.apply_remote_put(held);
        ed.selection = vec![ar.id, shape];
        let other = pasted_on_another_board(&ed);
        let pasted = first_arrow(&other);
        let new_shape = &other
            .elements()
            .iter()
            .find(|e| e.kind == Kind::Rectangle)
            .unwrap()
            .id;
        let b = &pasted.extra["endBinding"];
        assert_eq!(b["elementId"], serde_json::json!(new_shape));
        assert_eq!(
            (b["focus"].clone(), b["gap"].clone(), b["mode"].clone()),
            (
                serde_json::json!(0.5),
                serde_json::json!(12),
                serde_json::json!("orbit")
            )
        );
    }

    #[test]
    fn the_overlay_outlines_the_cards_a_new_arrow_would_hold_to() {
        let mut ed = Editor::new(47);
        two_cards(&mut ed);
        ed.set_tool(Tool::Arrow);
        ed.pointer_down(pt(300.0, 400.0), 0, NO);
        ed.pointer_move(pt(500.0, 300.0), NO);
        // Only the card it starts on, so far.
        assert_eq!(ed.overlay().boxes.len(), 1);
        ed.pointer_move(pt(700.0, 400.0), NO);
        let o = ed.overlay();
        assert_eq!(o.boxes.len(), 2);
        assert!(o.boxes.iter().all(|b| b.dashed && b.handles.is_empty()));
        ed.pointer_up(pt(700.0, 400.0), NO);
    }
}
