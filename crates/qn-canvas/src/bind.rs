//! Arrows held to note cards (phase 18, deliverable 4b): an arrow whose
//! end is dropped on a card stays attached to it. Moving or resizing the
//! card takes the end along, always on the card's edge facing the other
//! end, and an arrow between two cards links the two notes (the vault's
//! index reads it, in `qn-core`).
//!
//! The attachment is kept where Excalidraw keeps its own,
//! `startBinding` and `endBinding` (`{"elementId", "focus", "gap"}`), so a
//! board opened in Excalidraw, or on a device on an older version of this
//! app, keeps the arrow as drawn and loses nothing: the older device only
//! stops taking the end along when the card moves.
//!
//! Only cards hold arrows: a binding is what makes an arrow a link, and a
//! plain shape has no note to link.
//!
//! Analogy: a string tied to two pins on a cork board. Move a pin and the
//! string follows; the string itself says which two notes are related.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::card::card_note;
use crate::geom::{Pt, pt};
use crate::model::{Element, Kind};

/// The space between a card's edge and the tip of an arrow held to it.
pub const GAP: f64 = 6.0;

/// One of the two ends of an arrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The arrow's first point, where it was drawn from.
    Start,
    /// The arrow's last point, where it was drawn to.
    End,
}

impl End {
    /// The opposite end of the arrow.
    pub fn other(self) -> End {
        match self {
            End::Start => End::End,
            End::End => End::Start,
        }
    }

    /// The end that point `index` of an arrow with `len` points is, if it
    /// is an end at all (a middle point is neither).
    pub fn at(index: usize, len: usize) -> Option<End> {
        match index {
            0 => Some(End::Start),
            i if len > 1 && i == len - 1 => Some(End::End),
            _ => None,
        }
    }

    /// The key Excalidraw keeps this end's binding under.
    fn key(self) -> &'static str {
        match self {
            End::Start => "startBinding",
            End::End => "endBinding",
        }
    }
}

/// The element the end `end` of arrow `e` is held to, if it is held.
pub fn bound(e: &Element, end: End) -> Option<&str> {
    if e.kind != Kind::Arrow || e.is_deleted {
        return None;
    }
    target_in(e.extra.get(end.key()))
}

/// Whether either end of arrow `e` is held to an element for which
/// `to` says yes (say, one of the cards a step moved).
pub fn holds_any(e: &Element, mut to: impl FnMut(&str) -> bool) -> bool {
    [End::Start, End::End]
        .iter()
        .any(|&end| bound(e, end).is_some_and(&mut to))
}

/// The same as [`bound`], read straight from an arrow's stored JSON: the
/// vault's index (in `qn-core`) reads it, so the board and the index
/// agree on which arrows are held.
pub fn bound_in_json(v: &Value, end: End) -> Option<&str> {
    let live = v.get("isDeleted").and_then(Value::as_bool) != Some(true);
    let arrow = v.get("type").and_then(Value::as_str) == Some("arrow");
    if !(live && arrow) {
        return None;
    }
    target_in(v.get(end.key()))
}

/// The element id kept in a binding value, if there is one.
fn target_in(binding: Option<&Value>) -> Option<&str> {
    binding?
        .get("elementId")?
        .as_str()
        .filter(|id| !id.is_empty())
}

/// Holds end `end` of arrow `e` to element `to`, or lets it go (`None`).
/// Nothing else of the arrow changes.
pub fn set_bound(e: &mut Element, end: End, to: Option<&str>) {
    match to {
        Some(id) => {
            let mut b = Map::new();
            b.insert("elementId".into(), Value::String(id.to_owned()));
            b.insert("focus".into(), Value::from(0.0));
            b.insert("gap".into(), Value::from(GAP));
            e.extra.insert(end.key().into(), Value::Object(b));
        }
        None => {
            e.extra.remove(end.key());
        }
    }
}

/// Points end `end` of `e`, if it is held, at element `to` instead,
/// keeping the rest of its binding as it came (an Excalidraw drawing's
/// own `focus`, `gap` and any other field), or lets it go when `to` is
/// none: for a pasted copy, whose ends follow the copies of their cards.
pub fn remap(e: &mut Element, end: End, to: Option<&str>) {
    match (to, e.extra.get_mut(end.key())) {
        (Some(id), Some(Value::Object(b))) => {
            b.insert("elementId".into(), Value::String(id.to_owned()));
        }
        _ => {
            e.extra.remove(end.key());
        }
    }
}

/// Lets both ends of `e` go: a copy of an arrow (duplicate, paste) is
/// never held, since the cards it was held to are never copied with it.
pub fn unbind(e: &mut Element) {
    set_bound(e, End::Start, None);
    set_bound(e, End::End, None);
}

/// Whether any end of `e` is held.
pub fn is_bound(e: &Element) -> bool {
    bound(e, End::Start).is_some() || bound(e, End::End).is_some()
}

/// The world point of end `end` of arrow `e`.
pub fn end_point(e: &Element, end: End) -> Option<Pt> {
    let w = e.world_points();
    match end {
        End::Start => w.first().copied(),
        End::End => w.last().copied(),
    }
}

/// Whether world point `p` lies on card `card`, or within `slack` of its
/// edge (an arrow's tip sits `GAP` outside the edge, so a slack of at
/// least that keeps a held end on its card).
pub fn on_card(card: &Element, p: Pt, slack: f64) -> bool {
    card_note(card).is_some()
        && card
            .local_bounds()
            .inflate(slack)
            .contains(card.to_local(p))
}

/// The point where an arrow aimed from the middle of `card` towards world
/// point `aim` leaves the card, `GAP` beyond its edge. `None` when `aim`
/// is the card's middle (no direction to leave by).
pub fn edge_point(card: &Element, aim: Pt) -> Option<Pt> {
    let b = card.local_bounds();
    let c = b.center();
    let d = card.to_local(aim) - c;
    let len = d.len();
    if len < 1e-9 {
        return None;
    }
    // How far along `d` the edge is: the first side it reaches.
    let half = pt(b.width() / 2.0, b.height() / 2.0);
    let t = [(d.x, half.x), (d.y, half.y)]
        .into_iter()
        .filter(|(v, _)| v.abs() > 1e-12)
        .map(|(v, h)| h / v.abs())
        .fold(f64::INFINITY, f64::min);
    let edge = c + d * t + d * (GAP / len);
    Some(card.to_world(edge))
}

/// Arrow `arrow` with each held end placed on the edge of its card, aimed
/// at the next point along the arrow (or, for a straight arrow held at
/// both ends, at the other card's middle, so the two ends face each
/// other). `cards` looks a card up by element id; an end held to an
/// element that is not there (deleted, or not a card) stays where it is.
/// `None` when nothing moves.
pub fn rerouted(arrow: &Element, cards: &HashMap<&str, &Element>) -> Option<Element> {
    let card_of = |end| {
        bound(arrow, end)
            .and_then(|id| cards.get(id).copied())
            .filter(|c| card_note(c).is_some())
    };
    let (start, end) = (card_of(End::Start), card_of(End::End));
    if start.is_none() && end.is_none() {
        return None;
    }
    let mut world = arrow.world_points();
    let n = world.len();
    if n < 2 {
        return None;
    }
    let straight = n == 2;
    let start_aim = match end {
        Some(c) if straight => c.center(),
        _ => world[1],
    };
    let end_aim = match start {
        Some(c) if straight => c.center(),
        _ => world[n - 2],
    };
    let before = world.clone();
    if let Some(p) = start.and_then(|c| edge_point(c, start_aim)) {
        world[0] = p;
    }
    if let Some(p) = end.and_then(|c| edge_point(c, end_aim)) {
        world[n - 1] = p;
    }
    let moved = world
        .iter()
        .zip(&before)
        .any(|(a, b): (&Pt, &Pt)| a.dist(*b) > 1e-6);
    if !moved {
        return None;
    }
    let mut out = arrow.clone();
    out.set_world_points(&world);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::mark_card;
    use crate::model::Style;

    const A: &str = "11111111-1111-4111-8111-111111111111";

    /// A note card `id` at world point (`x`, `y`).
    fn card(id: &str, x: f64, y: f64) -> Element {
        let mut e = Element::new(id.into(), Kind::Rectangle, pt(x, y), &Style::default(), 1);
        e.width = 200.0;
        e.height = 100.0;
        mark_card(&mut e, A);
        e
    }

    /// A straight arrow drawn from `a` to `b`, held to nothing.
    fn arrow(a: Pt, b: Pt) -> Element {
        let mut e = Element::new("ar".into(), Kind::Arrow, a, &Style::default(), 2);
        e.set_world_points(&[a, b]);
        e
    }

    #[test]
    fn a_binding_round_trips_in_excalidraws_keys() {
        let mut e = arrow(pt(0.0, 0.0), pt(10.0, 0.0));
        set_bound(&mut e, End::Start, Some("c1"));
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["startBinding"]["elementId"], "c1");
        assert_eq!(json["startBinding"]["gap"], GAP);
        assert_eq!(bound_in_json(&json, End::Start), Some("c1"));
        assert_eq!(bound_in_json(&json, End::End), None);
        unbind(&mut e);
        assert!(!is_bound(&e));
        // A line is never read as held, whatever it carries.
        let mut line = json;
        line["type"] = "line".into();
        assert_eq!(bound_in_json(&line, End::Start), None);
    }

    #[test]
    fn the_edge_point_faces_the_aim_from_outside_the_card() {
        let c = card("c1", 0.0, 0.0);
        // Straight to the right of the middle (100, 50): the right edge.
        let p = edge_point(&c, pt(500.0, 50.0)).unwrap();
        assert!((p.x - (200.0 + GAP)).abs() < 1e-9 && (p.y - 50.0).abs() < 1e-9);
        // Straight below: the bottom edge.
        let p = edge_point(&c, pt(100.0, 400.0)).unwrap();
        assert!((p.y - (100.0 + GAP)).abs() < 1e-9 && (p.x - 100.0).abs() < 1e-9);
        assert_eq!(edge_point(&c, c.center()), None);
    }

    #[test]
    fn an_arrow_held_at_both_ends_runs_between_the_facing_edges() {
        let a = card("ca", 0.0, 0.0);
        let b = card("cb", 600.0, 0.0);
        let mut ar = arrow(pt(50.0, 50.0), pt(650.0, 50.0));
        set_bound(&mut ar, End::Start, Some("ca"));
        set_bound(&mut ar, End::End, Some("cb"));
        let cards = HashMap::from([("ca", &a), ("cb", &b)]);
        let r = rerouted(&ar, &cards).unwrap();
        let w = r.world_points();
        assert!((w[0].x - (200.0 + GAP)).abs() < 1e-9, "{w:?}");
        assert!((w[1].x - (600.0 - GAP)).abs() < 1e-9, "{w:?}");
        // Placed already: nothing more to move.
        assert!(rerouted(&r, &cards).is_none());
    }

    #[test]
    fn an_end_held_to_a_missing_card_stays_where_it_is() {
        let ar = {
            let mut e = arrow(pt(0.0, 0.0), pt(100.0, 0.0));
            set_bound(&mut e, End::End, Some("gone"));
            e
        };
        assert!(rerouted(&ar, &HashMap::new()).is_none());
        // A plain rectangle is not a card: it holds nothing either.
        let mut plain = card("pl", 300.0, 0.0);
        plain.extra.clear();
        let mut held = ar;
        set_bound(&mut held, End::End, Some("pl"));
        assert!(rerouted(&held, &HashMap::from([("pl", &plain)])).is_none());
    }

    #[test]
    fn on_card_counts_the_slack_around_the_edge() {
        let c = card("c1", 0.0, 0.0);
        assert!(on_card(&c, pt(100.0, 50.0), 0.0));
        assert!(!on_card(&c, pt(205.0, 50.0), 0.0));
        assert!(on_card(&c, pt(205.0, 50.0), GAP));
    }
}
