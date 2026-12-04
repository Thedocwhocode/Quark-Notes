//! Loose actions on the board: connect two shapes, line them up, space
//! them evenly, or add a new one.
//!
//! A model (or a person) writes them as short lines of text, one action a
//! line, about shapes it knows only by number from a list the board made:
//!
//! ```text
//! add box "Revisão"
//! connect 2 4 "sim"
//! align left 1 2 3
//! distribute vertical 1 2 3
//! ```
//!
//! Like a work order handed to a carpenter: it names pieces by the number
//! on the plan, and the carpenter checks every line against the plan
//! before picking up a tool. Here [`parse`] refuses any line it does not
//! understand, any number not on the list and any action that makes no
//! sense (an arrow from a shape to itself, a line of one shape), with the
//! line it stopped at; nothing is guessed. What [`plan`] then makes are
//! plain elements, which the editor puts on the board in one step, so one
//! Ctrl+Z takes every action back.

use std::fmt;

use crate::geom::{Pt, Rect, pt};
use crate::mermaid::{self, Edge, Ids, Line, MAX_LABEL, Shape};
use crate::model::{Arrowhead, Element, Kind, Style};

/// Longest text read, in bytes.
pub const MAX_INPUT: usize = 4000;
/// Most actions in one go.
pub const MAX_ACTIONS: usize = 20;
/// Most shapes a list can hold: past this a small model loses track of
/// which number is which, so the person picks fewer first.
pub const MAX_SHAPES: usize = 40;

/// Space between the shapes already there and a column of new ones.
const ADD_GAP_X: f64 = 90.0;
/// Space between new shapes stacked in that column.
const ADD_GAP_Y: f64 = 60.0;

/// Which edge or middle line shapes are lined up on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

/// The direction shapes are spaced along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// One checked action. Shapes are numbered from 1, in the order of the
/// list the board made, then in the order they were added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Connect {
        from: usize,
        to: usize,
        label: Option<String>,
    },
    Align {
        how: Align,
        shapes: Vec<usize>,
    },
    Distribute {
        axis: Axis,
        shapes: Vec<usize>,
    },
    Add {
        shape: Shape,
        label: String,
    },
}

/// Why a text was not turned into actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// No action at all.
    Empty,
    /// More than [`MAX_INPUT`] bytes.
    TooLong,
    /// More than [`MAX_ACTIONS`] actions.
    TooMany,
    /// A line that is not an action, and its number from 1.
    Syntax { line: usize, text: String },
    /// A shape number that is not on the list (nor added before).
    UnknownShape { line: usize, number: usize },
    /// An arrow from a shape to itself.
    SameShape { line: usize },
    /// A line-up of fewer than two shapes, or spacing of fewer than three.
    TooFew { line: usize },
    /// A label longer than [`MAX_LABEL`] characters, or empty.
    BadLabel { line: usize },
    /// The board is in the middle of something (a drag, a text being
    /// typed), so nothing was changed. The actions are fine; try again.
    Busy,
    /// A shape on the list was deleted, locked or changed since the list
    /// was made, so the numbers no longer point where they did.
    Gone,
}

impl Problem {
    /// A stable name the window turns into a sentence in its own language.
    pub fn code(&self) -> &'static str {
        match self {
            Problem::Empty => "actions_empty",
            Problem::TooLong => "actions_too_long",
            Problem::TooMany => "actions_too_many",
            Problem::Syntax { .. } => "actions_syntax",
            Problem::UnknownShape { .. } => "actions_unknown_shape",
            Problem::SameShape { .. } => "actions_same_shape",
            Problem::TooFew { .. } => "actions_too_few",
            Problem::BadLabel { .. } => "actions_bad_label",
            Problem::Busy => "actions_busy",
            Problem::Gone => "actions_gone",
        }
    }

    /// The line it is about, counted from 1, when there is one.
    pub fn line(&self) -> Option<usize> {
        match self {
            Problem::Syntax { line, .. }
            | Problem::UnknownShape { line, .. }
            | Problem::SameShape { line }
            | Problem::TooFew { line }
            | Problem::BadLabel { line } => Some(*line),
            _ => None,
        }
    }
}

/// In English, for the model: it is told what to fix when it tries again.
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Empty => write!(f, "it has no actions"),
            Problem::TooLong => write!(f, "it is longer than {MAX_INPUT} bytes"),
            Problem::TooMany => write!(f, "it has more than {MAX_ACTIONS} actions"),
            Problem::Syntax { line, text } => {
                write!(f, "line {line} is not one of the actions: {text}")
            }
            Problem::UnknownShape { line, number } => write!(
                f,
                "line {line} uses shape {number}, which is not on the list nor added before it"
            ),
            Problem::SameShape { line } => {
                write!(f, "line {line} connects a shape to itself")
            }
            Problem::TooFew { line } => write!(
                f,
                "line {line} needs more shapes: align takes two or more, distribute three or more"
            ),
            Problem::BadLabel { line } => write!(
                f,
                "the label on line {line} is empty or longer than {MAX_LABEL} characters"
            ),
            Problem::Busy => write!(f, "the board is busy"),
            Problem::Gone => write!(f, "a shape on the list is no longer there"),
        }
    }
}

/// One piece of a line: a word, or a quoted label.
#[derive(Debug, PartialEq)]
enum Token {
    Word(String),
    Label(String),
}

/// Splits a line into words and quoted labels ("…" or “…”). An opened
/// quote that never closes is an error: most likely a reply cut midway.
fn tokens(line: &str) -> Option<Vec<Token>> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c == '"' || c == '“' {
            chars.next();
            let close = if c == '"' { '"' } else { '”' };
            let mut label = String::new();
            loop {
                match chars.next() {
                    Some(x) if x == close => break,
                    Some(x) => label.push(x),
                    None => return None,
                }
            }
            out.push(Token::Label(label));
            continue;
        }
        let mut word = String::new();
        while let Some(&x) = chars.peek() {
            if x.is_whitespace() || x == '"' || x == '“' {
                break;
            }
            word.push(x);
            chars.next();
        }
        out.push(Token::Word(word));
    }
    Some(out)
}

/// The line without a list mark a model may put before it (`- `, `* `,
/// `3. `), when what follows is a word.
fn unmarked(line: &str) -> &str {
    let t = line.trim();
    let rest = if let Some(r) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
        r
    } else {
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        match t[digits..]
            .strip_prefix(". ")
            .or_else(|| t[digits..].strip_prefix(") "))
        {
            Some(r) if digits > 0 => r,
            _ => t,
        }
    };
    let rest = rest.trim_start();
    if rest.chars().next().is_some_and(char::is_alphabetic) {
        rest
    } else {
        t
    }
}

/// Reads `src` as actions on a list of `known` shapes. Blank lines are
/// skipped; every other line must be an action. A new shape takes the next
/// number, and only lines after it may use that number.
pub fn parse(src: &str, known: usize) -> Result<Vec<Action>, Problem> {
    if src.len() > MAX_INPUT {
        return Err(Problem::TooLong);
    }
    let mut out = Vec::new();
    let mut count = known;
    for (i, raw) in src.lines().enumerate() {
        let line = i + 1;
        let text = unmarked(raw);
        if text.is_empty() {
            continue;
        }
        let bad = || Problem::Syntax {
            line,
            text: text.chars().take(80).collect(),
        };
        let toks = tokens(text).ok_or_else(bad)?;
        let word = |t: &Token| match t {
            Token::Word(w) => Some(w.to_lowercase()),
            Token::Label(_) => None,
        };
        let number = |t: &Token| -> Result<usize, Problem> {
            let w = word(t).ok_or_else(bad)?;
            let n: usize = w.parse().map_err(|_| bad())?;
            if n == 0 || n > count {
                return Err(Problem::UnknownShape { line, number: n });
            }
            Ok(n)
        };
        let label = |s: &str| -> Result<String, Problem> {
            let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
            if s.is_empty() || s.chars().count() > MAX_LABEL {
                return Err(Problem::BadLabel { line });
            }
            Ok(s)
        };
        let keyword = toks.first().and_then(word).ok_or_else(bad)?;
        let action = match keyword.as_str() {
            "connect" => {
                // `connect 1 2`, `connect 1 -> 2` or `connect 1 to 2`, with
                // an optional label at the end; a joining word anywhere
                // else (`connect to 1 2`) is not read.
                let mut rest: Vec<&Token> = toks[1..].iter().collect();
                let label = match rest.last() {
                    Some(Token::Label(s)) => {
                        let l = label(s)?;
                        rest.pop();
                        Some(l)
                    }
                    _ => None,
                };
                let joins = |t: &Token| matches!(word(t).as_deref(), Some("->" | "→" | "to"));
                let (a, b) = match rest[..] {
                    [a, b] => (a, b),
                    [a, j, b] if joins(j) => (a, b),
                    _ => return Err(bad()),
                };
                let (from, to) = (number(a)?, number(b)?);
                if from == to {
                    return Err(Problem::SameShape { line });
                }
                Action::Connect { from, to, label }
            }
            "align" => {
                let how = match toks.get(1).and_then(word).as_deref() {
                    Some("left") => Align::Left,
                    Some("center" | "centre") => Align::Center,
                    Some("right") => Align::Right,
                    Some("top") => Align::Top,
                    Some("middle") => Align::Middle,
                    Some("bottom") => Align::Bottom,
                    _ => return Err(bad()),
                };
                let shapes = distinct(toks[2..].iter().map(number).collect::<Result<_, _>>()?);
                if shapes.len() < 2 {
                    return Err(Problem::TooFew { line });
                }
                Action::Align { how, shapes }
            }
            "distribute" => {
                let axis = match toks.get(1).and_then(word).as_deref() {
                    Some("horizontal" | "horizontally") => Axis::Horizontal,
                    Some("vertical" | "vertically") => Axis::Vertical,
                    _ => return Err(bad()),
                };
                let shapes = distinct(toks[2..].iter().map(number).collect::<Result<_, _>>()?);
                if shapes.len() < 3 {
                    return Err(Problem::TooFew { line });
                }
                Action::Distribute { axis, shapes }
            }
            "add" => {
                let shape = match toks.get(1).and_then(word).as_deref() {
                    Some("box" | "rectangle") => Shape::Box,
                    Some("ellipse" | "circle") => Shape::Ellipse,
                    Some("diamond") => Shape::Diamond,
                    _ => return Err(bad()),
                };
                let (Some(Token::Label(s)), 3) = (toks.get(2), toks.len()) else {
                    return Err(bad());
                };
                count += 1;
                Action::Add {
                    shape,
                    label: label(s)?,
                }
            }
            _ => return Err(bad()),
        };
        out.push(action);
        if out.len() > MAX_ACTIONS {
            return Err(Problem::TooMany);
        }
    }
    if out.is_empty() {
        return Err(Problem::Empty);
    }
    Ok(out)
}

/// The numbers in their first order, each once.
fn distinct(ns: Vec<usize>) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::with_capacity(ns.len());
    for n in ns {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// One shape on the list: a lone element, or every element of a group (a
/// box and its label move together).
#[derive(Clone, Debug)]
pub(crate) struct Unit {
    pub els: Vec<Element>,
}

impl Unit {
    /// The box around every element of the unit, in world coordinates.
    fn bounds(&self) -> Rect {
        self.els
            .iter()
            .map(Element::world_bounds)
            .reduce(Rect::union)
            .expect("a unit has an element")
    }

    /// The outline an arrow stops at: the shape's own when the unit has one
    /// unrotated box, ellipse or diamond, else the box around the unit.
    fn outline(&self) -> (Shape, Pt, Pt) {
        let mut shapes = self.els.iter().filter(|e| e.kind.has_fill());
        if let (Some(e), None) = (shapes.next(), shapes.next())
            && e.angle == 0.0
        {
            let shape = match e.kind {
                Kind::Ellipse => Shape::Ellipse,
                Kind::Diamond => Shape::Diamond,
                _ => Shape::Box,
            };
            return (shape, e.center(), pt(e.width, e.height));
        }
        let b = self.bounds();
        (Shape::Box, b.center(), pt(b.width(), b.height()))
    }

    /// Moves the unit by `d`; whether it moved at all.
    fn shift(&mut self, d: Pt) -> bool {
        if d.x == 0.0 && d.y == 0.0 {
            return false;
        }
        for e in &mut self.els {
            e.x += d.x;
            e.y += d.y;
        }
        true
    }
}

/// What [`plan`] makes of the actions.
#[derive(Debug)]
pub(crate) struct Planned {
    /// The elements to put on the board, in order: shapes that moved, new
    /// shapes, arrows and their labels. A shape an action named but left
    /// where it was is not among them, so it is not written again.
    pub put: Vec<Element>,
    /// The ids to leave picked: every shape the actions lined up, spaced
    /// or added, moved or not, and the new arrows.
    pub picked: Vec<String>,
}

/// The most air left between an arrow's end and an outline.
const ARROW_AIR: f64 = 6.0;

/// Carries out `actions` on `units` (the list, in order) and returns every
/// element that changed or is new, in the order to put them. New shapes
/// come first, in a column to the right of the list's shapes (or around
/// `at` when the list is empty); then the shapes are lined up and spaced,
/// in the order written; arrows come last, so they join the shapes where
/// they ended up, whatever order the lines were in.
pub(crate) fn plan(
    actions: &[Action],
    mut units: Vec<Unit>,
    style: &Style,
    measure: &dyn Fn(&str, &str) -> f64,
    ids: &mut Ids<'_>,
    at: Pt,
) -> Planned {
    let known = units.len();
    // Named by a line-up or a spacing (picked afterwards), and moved by one
    // (written again).
    let mut named = vec![false; known];
    let mut moved = vec![false; known];
    // Where each listed shape started: one that ends up there again after
    // several actions is not written back either.
    let start: Vec<Pt> = units.iter().map(|u| pt(u.els[0].x, u.els[0].y)).collect();
    let column = units.iter().map(Unit::bounds).reduce(Rect::union);
    let mut next_top = column.map(|b| b.min.y);
    for a in actions {
        let Action::Add { shape, label } = a else {
            continue;
        };
        let (gid, _) = ids();
        let mut text = mermaid::text_element(label, style, style.font_size, measure, ids);
        let size = mermaid::box_size(*shape, text.width, text.height);
        let center = match (column, next_top) {
            (Some(b), Some(top)) => pt(b.max.x + ADD_GAP_X + size.x / 2.0, top + size.y / 2.0),
            _ => match next_top {
                Some(top) => pt(at.x, top + size.y / 2.0),
                None => at,
            },
        };
        next_top = Some(center.y + size.y / 2.0 + ADD_GAP_Y);
        let (id, seed) = ids();
        let kind = match shape {
            Shape::Box => Kind::Rectangle,
            Shape::Ellipse => Kind::Ellipse,
            Shape::Diamond => Kind::Diamond,
        };
        let mut e = Element::new(id, kind, center - size * 0.5, style, seed);
        e.width = size.x;
        e.height = size.y;
        e.group_ids = vec![gid.clone()];
        text.x = center.x - text.width / 2.0;
        text.y = center.y - text.height / 2.0;
        text.group_ids = vec![gid];
        units.push(Unit { els: vec![e, text] });
        named.push(true);
        moved.push(true);
    }
    for a in actions {
        match a {
            Action::Align { how, shapes } => {
                let all = shapes
                    .iter()
                    .map(|&n| units[n - 1].bounds())
                    .reduce(Rect::union)
                    .expect("two shapes or more");
                for &n in shapes {
                    let b = units[n - 1].bounds();
                    let d = match how {
                        Align::Left => pt(all.min.x - b.min.x, 0.0),
                        Align::Right => pt(all.max.x - b.max.x, 0.0),
                        Align::Center => pt(all.center().x - b.center().x, 0.0),
                        Align::Top => pt(0.0, all.min.y - b.min.y),
                        Align::Bottom => pt(0.0, all.max.y - b.max.y),
                        Align::Middle => pt(0.0, all.center().y - b.center().y),
                    };
                    moved[n - 1] |= units[n - 1].shift(d);
                    named[n - 1] = true;
                }
            }
            Action::Distribute { axis, shapes } => {
                // The two outermost stay; the ones between are spread so
                // the gaps between neighbours are equal, as in a drawing
                // program's "distribute" command. Shapes too wide to fit
                // between the outer two (the gap would come out below
                // zero) are set side by side with no gap instead, from the
                // first one on and in the same order, so the last one ends
                // up past where it was: overlapping or turned around, they
                // would be worse than spaced.
                let along = |r: Rect| match axis {
                    Axis::Horizontal => (r.min.x, r.max.x),
                    Axis::Vertical => (r.min.y, r.max.y),
                };
                let mut order: Vec<usize> = shapes.clone();
                order.sort_by(|&a, &b| {
                    let (a, b) = (units[a - 1].bounds(), units[b - 1].bounds());
                    let (a0, a1) = along(a);
                    let (b0, b1) = along(b);
                    (a0 + a1).total_cmp(&(b0 + b1))
                });
                let spans: Vec<(f64, f64)> = order
                    .iter()
                    .map(|&n| along(units[n - 1].bounds()))
                    .collect();
                let start = spans[0].0;
                let end = spans[spans.len() - 1].1;
                let used: f64 = spans.iter().map(|(a, b)| b - a).sum();
                let gap = ((end - start - used) / (spans.len() - 1) as f64).max(0.0);
                let mut cursor = start;
                for (k, &n) in order.iter().enumerate() {
                    let (a, b) = spans[k];
                    let move_by = cursor - a;
                    cursor += (b - a) + gap;
                    let d = match axis {
                        Axis::Horizontal => pt(move_by, 0.0),
                        Axis::Vertical => pt(0.0, move_by),
                    };
                    moved[n - 1] |= units[n - 1].shift(d);
                    named[n - 1] = true;
                }
            }
            _ => {}
        }
    }
    for (i, s) in start.iter().enumerate() {
        let now = pt(units[i].els[0].x, units[i].els[0].y);
        if moved[i] && (now.x - s.x).abs() < 1e-9 && (now.y - s.y).abs() < 1e-9 {
            moved[i] = false;
        }
    }
    let mut picked: Vec<String> = units
        .iter()
        .zip(&named)
        .filter(|(_, t)| **t)
        .flat_map(|(u, _)| u.els.iter().map(|e| e.id.clone()))
        .collect();
    let mut out: Vec<Element> = units
        .iter()
        .zip(&moved)
        .filter(|(_, t)| **t)
        .flat_map(|(u, _)| u.els.iter().cloned())
        .collect();
    for a in actions {
        let Action::Connect { from, to, label } = a else {
            continue;
        };
        let (su, cu, zu) = units[from - 1].outline();
        let (sv, cv, zv) = units[to - 1].outline();
        let points = arrow_ends((su, cu, zu), (sv, cv, zv));
        let edge = Edge {
            from: 0,
            to: 0,
            label: None,
            line: Line::Solid,
            start: None,
            end: Some(Arrowhead::Arrow),
        };
        let (gid, _) = ids();
        let mut arrow = mermaid::arrow_element(&points, &edge, style, ids);
        if let Some(label) = label {
            let mut t = mermaid::text_element(label, style, style.font_size * 0.8, measure, ids);
            // Above the line (left of it when it runs up and down), so the
            // line never crosses out the words.
            let at = mermaid::beside(&arrow, t.width, t.height, pt(-0.5, -1.0));
            t.x = at.x - t.width / 2.0;
            t.y = at.y - t.height / 2.0;
            arrow.group_ids = vec![gid.clone()];
            t.group_ids = vec![gid];
            picked.push(arrow.id.clone());
            picked.push(t.id.clone());
            out.push(arrow);
            out.push(t);
        } else {
            picked.push(arrow.id.clone());
            out.push(arrow);
        }
    }
    Planned { put: out, picked }
}

/// Where an arrow from one outline to another starts and ends: on the line
/// between their middles, just outside each. The air at each end is at
/// most [`ARROW_AIR`] and never more than a third of the space between the
/// outlines, so shapes close together still get an arrow that points from
/// the first to the second; shapes that touch or overlap get one from
/// middle to middle.
fn arrow_ends(from: (Shape, Pt, Pt), to: (Shape, Pt, Pt)) -> [Pt; 2] {
    let ((su, cu, zu), (sv, cv, zv)) = (from, to);
    let d = cv - cu;
    let len = d.len();
    if len < 1e-9 {
        return [cu, cv];
    }
    let p = mermaid::boundary_gap(su, cu, zu, cv, 0.0);
    let q = mermaid::boundary_gap(sv, cv, zv, cu, 0.0);
    let along = |x: Pt| ((x.x - cu.x) * d.x + (x.y - cu.y) * d.y) / len;
    let free = along(q) - along(p);
    if free <= 1e-9 {
        return [cu, cv];
    }
    let air = ARROW_AIR.min(free / 3.0);
    [
        mermaid::boundary_gap(su, cu, zu, cv, air),
        mermaid::boundary_gap(sv, cv, zv, cu, air),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(src: &str, known: usize) -> Vec<Action> {
        parse(src, known).unwrap_or_else(|e| panic!("{src:?}: {e}"))
    }

    #[test]
    fn each_action_is_read() {
        let got = ok(
            "connect 1 2\nconnect 2 -> 3 \"sim\"\nalign left 1 2 3\ndistribute vertical 3 1 2\nadd diamond \"Pronto?\"\nconnect 3 to 4",
            3,
        );
        assert_eq!(
            got,
            vec![
                Action::Connect {
                    from: 1,
                    to: 2,
                    label: None
                },
                Action::Connect {
                    from: 2,
                    to: 3,
                    label: Some("sim".into())
                },
                Action::Align {
                    how: Align::Left,
                    shapes: vec![1, 2, 3]
                },
                Action::Distribute {
                    axis: Axis::Vertical,
                    shapes: vec![3, 1, 2]
                },
                Action::Add {
                    shape: Shape::Diamond,
                    label: "Pronto?".into()
                },
                Action::Connect {
                    from: 3,
                    to: 4,
                    label: None
                },
            ]
        );
    }

    #[test]
    fn list_marks_curly_quotes_and_case_are_forgiven() {
        let got = ok("- CONNECT 1 2 “não”\n2. Align Top 1 2\n\n", 2);
        assert_eq!(got.len(), 2);
        assert_eq!(
            got[0],
            Action::Connect {
                from: 1,
                to: 2,
                label: Some("não".into())
            }
        );
    }

    #[test]
    fn a_number_off_the_list_is_refused_with_its_line() {
        assert_eq!(
            parse("align left 1 2\nconnect 1 5", 3),
            Err(Problem::UnknownShape { line: 2, number: 5 })
        );
        assert_eq!(
            parse("connect 0 1", 3),
            Err(Problem::UnknownShape { line: 1, number: 0 })
        );
    }

    #[test]
    fn a_new_shape_is_numbered_only_from_its_own_line_on() {
        assert_eq!(
            parse("connect 1 2\nadd box \"X\"", 1),
            Err(Problem::UnknownShape { line: 1, number: 2 })
        );
        assert!(parse("add box \"X\"\nconnect 1 2", 1).is_ok());
    }

    #[test]
    fn actions_that_make_no_sense_are_refused() {
        assert_eq!(parse("connect 2 2", 3), Err(Problem::SameShape { line: 1 }));
        assert_eq!(parse("align left 1 1", 3), Err(Problem::TooFew { line: 1 }));
        assert_eq!(
            parse("distribute horizontal 1 2", 3),
            Err(Problem::TooFew { line: 1 })
        );
        assert_eq!(
            parse("add box \"  \"", 3),
            Err(Problem::BadLabel { line: 1 })
        );
        let long = format!("add box \"{}\"", "a".repeat(MAX_LABEL + 1));
        assert_eq!(parse(&long, 0), Err(Problem::BadLabel { line: 1 }));
    }

    #[test]
    fn anything_else_is_a_syntax_error_never_a_guess() {
        for bad in [
            "move 1 to 2",
            "connect 1",
            "connect 1 2 3",
            "connect to 1 2",
            "connect 1 2 to",
            "connect 1 -> -> 2",
            "connect -> 1 2 \"sim\"",
            "align diagonal 1 2",
            "add box Label",
            "add box \"open",
            "add box \"a\" extra",
            "connect one two",
            "Sure! Here are the actions:",
        ] {
            assert!(
                matches!(parse(bad, 3), Err(Problem::Syntax { line: 1, .. })),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn nothing_too_much_or_too_long_is_refused() {
        assert_eq!(parse(" \n\n", 3), Err(Problem::Empty));
        let many = "connect 1 2\n".repeat(MAX_ACTIONS + 1);
        assert_eq!(parse(&many, 3), Err(Problem::TooMany));
        assert_eq!(parse(&"x".repeat(MAX_INPUT + 1), 3), Err(Problem::TooLong));
    }

    fn unit(id: &str, x: f64, y: f64, w: f64, h: f64) -> Unit {
        let mut e = Element::new(id.into(), Kind::Rectangle, pt(x, y), &Style::default(), 1);
        e.width = w;
        e.height = h;
        Unit { els: vec![e] }
    }

    fn run(actions: &str, units: Vec<Unit>) -> Vec<Element> {
        plan_of(actions, units).put
    }

    fn plan_of(actions: &str, units: Vec<Unit>) -> Planned {
        let known = units.len();
        let acts = ok(actions, known);
        let mut n = 0;
        let mut ids = || {
            n += 1;
            (format!("n{n}"), n)
        };
        plan(
            &acts,
            units,
            &Style::default(),
            &|_, l| l.chars().count() as f64 * 10.0,
            &mut ids,
            pt(0.0, 0.0),
        )
    }

    fn by_id<'a>(els: &'a [Element], id: &str) -> &'a Element {
        els.iter().find(|e| e.id == id).unwrap()
    }

    #[test]
    fn align_left_lines_shapes_up_on_the_leftmost_edge() {
        let out = run(
            "align left 1 2",
            vec![
                unit("a", 10.0, 0.0, 50.0, 20.0),
                unit("b", 40.0, 100.0, 80.0, 20.0),
            ],
        );
        assert_eq!(by_id(&out, "b").x, 10.0);
        assert_eq!(by_id(&out, "b").y, 100.0);
        // `a` already sat on that edge: it is not written again.
        assert!(!out.iter().any(|e| e.id == "a"));
    }

    #[test]
    fn a_shape_moved_back_to_where_it_was_is_not_put() {
        let got = plan_of(
            "align left 1 2\nalign right 2 3",
            vec![
                unit("a", 0.0, 0.0, 40.0, 40.0),
                unit("b", 100.0, 100.0, 40.0, 40.0),
                unit("c", 100.0, 200.0, 40.0, 40.0),
            ],
        );
        // `b` goes left to 0, then right back to 100: unchanged.
        assert!(!got.put.iter().any(|e| e.id == "b"), "{:?}", got.put);
        assert!(got.picked.iter().any(|i| i == "b"));
    }

    #[test]
    fn a_shape_named_but_not_moved_is_picked_but_not_put() {
        let got = plan_of(
            "align top 1 2\nconnect 1 2",
            vec![
                unit("a", 0.0, 0.0, 40.0, 40.0),
                unit("b", 200.0, 50.0, 40.0, 40.0),
            ],
        );
        let put: Vec<&str> = got.put.iter().map(|e| e.id.as_str()).collect();
        assert!(!put.contains(&"a"), "{put:?}");
        assert!(put.contains(&"b"));
        assert!(got.picked.iter().any(|i| i == "a"));
        assert!(got.picked.iter().any(|i| i == "b"));
        let arrow = got.put.iter().find(|e| e.kind == Kind::Arrow).unwrap();
        assert!(got.picked.contains(&arrow.id));
    }

    #[test]
    fn align_middle_centres_shapes_on_one_line() {
        let out = run(
            "align middle 1 2",
            vec![
                unit("a", 0.0, 0.0, 50.0, 20.0),
                unit("b", 100.0, 80.0, 50.0, 40.0),
            ],
        );
        let (a, b) = (by_id(&out, "a"), by_id(&out, "b"));
        assert!((a.center().y - b.center().y).abs() < 1e-9);
    }

    #[test]
    fn distribute_leaves_equal_gaps_and_keeps_the_ends() {
        let out = run(
            "distribute horizontal 1 2 3",
            vec![
                unit("a", 0.0, 0.0, 20.0, 20.0),
                unit("b", 30.0, 0.0, 40.0, 20.0),
                unit("c", 200.0, 0.0, 20.0, 20.0),
            ],
        );
        // The ends stay where they were, so only `b` is written again.
        assert!(!out.iter().any(|e| e.id == "a" || e.id == "c"));
        let b = by_id(&out, "b");
        let gap1 = b.x - 20.0;
        let gap2 = 200.0 - (b.x + b.width);
        assert!((gap1 - gap2).abs() < 1e-9, "{gap1} vs {gap2}");
    }

    #[test]
    fn shapes_too_wide_to_space_are_set_side_by_side_in_order() {
        // 3 x 100 wide between ends 0 and 150: the gap would be -75.
        let out = run(
            "distribute horizontal 1 2 3",
            vec![
                unit("a", 0.0, 0.0, 100.0, 20.0),
                unit("b", 20.0, 0.0, 100.0, 20.0),
                unit("c", 50.0, 0.0, 100.0, 20.0),
            ],
        );
        let x = |id: &str| out.iter().find(|e| e.id == id).map_or(0.0, |e| e.x);
        let (a, b, c) = (x("a"), x("b"), x("c"));
        // Edge to edge (the outline takes in half the stroke), in order,
        // the first one where it was.
        assert_eq!(a, 0.0);
        assert!(b >= 100.0, "{b}");
        assert!(((c - b) - (b - a)).abs() < 1e-9, "{a} {b} {c}");
    }

    #[test]
    fn an_arrow_joins_the_outlines_after_the_shapes_moved() {
        // The arrow is written first, but drawn after the line-up, so it
        // joins the shapes where they ended up.
        let out = run(
            "connect 1 2\nalign top 1 2",
            vec![
                unit("a", 0.0, 0.0, 40.0, 40.0),
                unit("b", 200.0, 100.0, 40.0, 40.0),
            ],
        );
        let arrow = out.iter().find(|e| e.kind == Kind::Arrow).unwrap();
        let pts = arrow.world_points();
        assert_eq!(pts.len(), 2);
        // Both shapes now span y 0..40, so the arrow runs level between
        // their facing sides, just outside each.
        assert!((pts[0].y - 20.0).abs() < 1e-6 && (pts[1].y - 20.0).abs() < 1e-6);
        assert!(pts[0].x > 40.0 && pts[0].x < 50.0, "{:?}", pts[0]);
        assert!(pts[1].x < 200.0 && pts[1].x > 190.0, "{:?}", pts[1]);
        assert_eq!(arrow.end_arrowhead, Some(Arrowhead::Arrow));
    }

    #[test]
    fn shapes_close_together_get_an_arrow_that_still_points_the_right_way() {
        // Two units apart: six of air at each end would cross the ends.
        let out = run(
            "connect 1 2",
            vec![
                unit("a", 0.0, 0.0, 40.0, 40.0),
                unit("b", 42.0, 0.0, 40.0, 40.0),
            ],
        );
        let pts = out
            .iter()
            .find(|e| e.kind == Kind::Arrow)
            .unwrap()
            .world_points();
        assert!(pts[0].x < pts[1].x, "{pts:?}");
        assert!(pts[0].x >= 40.0 && pts[1].x <= 42.0, "{pts:?}");
        // Overlapping shapes: middle to middle, still from the first.
        let out = run(
            "connect 1 2",
            vec![
                unit("a", 0.0, 0.0, 40.0, 40.0),
                unit("b", 20.0, 0.0, 40.0, 40.0),
            ],
        );
        let pts = out
            .iter()
            .find(|e| e.kind == Kind::Arrow)
            .unwrap()
            .world_points();
        assert!(pts[0].x < pts[1].x, "{pts:?}");
    }

    #[test]
    fn a_flat_ellipse_or_diamond_still_gets_a_finite_arrow() {
        for kind in [Kind::Ellipse, Kind::Diamond] {
            let mut flat = unit("a", 0.0, 0.0, 0.0, 40.0);
            flat.els[0].kind = kind;
            let mut wide = unit("b", 200.0, 100.0, 60.0, 0.0);
            wide.els[0].kind = kind;
            // Diagonal, and level or plumb with the flat side, where the
            // curved outline would read 0 / 0.
            let mut level = unit("c", 200.0, 0.0, 60.0, 40.0);
            level.els[0].kind = kind;
            let mut plumb = unit("d", -10.0, 200.0, 20.0, 40.0);
            plumb.els[0].kind = kind;
            let out = run(
                "connect 1 2\nconnect 2 1\nconnect 1 3\nconnect 1 4\nconnect 3 2",
                vec![flat, wide, level, plumb],
            );
            assert_eq!(out.iter().filter(|e| e.kind == Kind::Arrow).count(), 5);
            for arrow in out.iter().filter(|e| e.kind == Kind::Arrow) {
                for p in arrow.world_points() {
                    assert!(p.x.is_finite() && p.y.is_finite(), "{kind:?}: {p:?}");
                }
            }
        }
    }

    #[test]
    fn a_labelled_arrow_shares_a_group_with_its_label() {
        let out = run(
            "connect 1 2 \"sim\"",
            vec![
                unit("a", 0.0, 0.0, 40.0, 40.0),
                unit("b", 200.0, 0.0, 40.0, 40.0),
            ],
        );
        let arrow = out.iter().find(|e| e.kind == Kind::Arrow).unwrap();
        let text = out.iter().find(|e| e.kind == Kind::Text).unwrap();
        assert_eq!(text.text.as_deref(), Some("sim"));
        assert!(!arrow.group_ids.is_empty());
        assert_eq!(arrow.group_ids, text.group_ids);
        // Beside the line, not on it: the words are not crossed out.
        let words = text.world_bounds().inflate(-1.0);
        let pts = arrow.world_points();
        let (p, q) = (pts[0], pts[pts.len() - 1]);
        assert!(
            (0..=20).all(|i| !words.contains(p + (q - p) * (i as f64 / 20.0))),
            "{words:?} on the line {p:?}-{q:?}"
        );
        // Shapes that did not move are not handed back.
        assert!(!out.iter().any(|e| e.id == "a" || e.id == "b"));
    }

    #[test]
    fn a_new_shape_goes_in_a_column_beside_the_others_and_can_be_joined() {
        let out = run(
            "add box \"Novo\"\nadd ellipse \"Outro\"\nconnect 1 2",
            vec![unit("a", 0.0, 0.0, 100.0, 50.0)],
        );
        let boxes: Vec<&Element> = out.iter().filter(|e| e.kind.has_fill()).collect();
        assert_eq!(boxes.len(), 2);
        let (first, second) = (boxes[0], boxes[1]);
        assert_eq!(first.kind, Kind::Rectangle);
        assert_eq!(second.kind, Kind::Ellipse);
        assert!(first.x >= 100.0 + ADD_GAP_X - 1e-9);
        // Level with the top of the shapes already there (their outline
        // includes half the stroke).
        assert!(first.y.abs() <= 1.0, "{}", first.y);
        assert!(second.y >= first.y + first.height + ADD_GAP_Y - 1e-9);
        // The new box and its label move together.
        let label = out
            .iter()
            .find(|e| e.text.as_deref() == Some("Novo"))
            .unwrap();
        assert_eq!(label.group_ids, first.group_ids);
        assert_eq!(out.iter().filter(|e| e.kind == Kind::Arrow).count(), 1);
    }

    #[test]
    fn on_an_empty_list_a_new_shape_lands_where_asked() {
        let out = run("add box \"Só\"", vec![]);
        let b = out.iter().find(|e| e.kind.has_fill()).unwrap();
        assert!(b.center().x.abs() < 1e-9 && b.center().y.abs() < 1e-9);
    }
}
