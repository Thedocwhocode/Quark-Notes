//! Turns elements into a display list: plain path and text commands that a
//! thin backend (Canvas 2D in the browser, or a test recorder) replays.
//! Hand-drawn shapes come from `roughr`, seeded per element so a shape looks
//! the same every time it is drawn.

use std::collections::HashMap;

use roughr::Srgba;
use roughr::core::{Drawable, FillStyle as RoughFill, OpSetType, OpType, Options};
use roughr::generator::Generator;

use crate::geom::{Pt, pt};
use crate::model::{Arrowhead, Element, FillStyle, Kind, LINE_HEIGHT, StrokeStyle, TextAlign};

#[derive(Clone, Debug, PartialEq)]
pub enum PathOp {
    Move(f64, f64),
    Line(f64, f64),
    Cubic(f64, f64, f64, f64, f64, f64),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// Save state, move to the element's frame and rotate around its pivot.
    Begin {
        origin: Pt,
        pivot: Pt,
        angle: f64,
        alpha: f64,
    },
    End,
    Stroke {
        path: Vec<PathOp>,
        color: String,
        width: f64,
        dash: Vec<f64>,
        round: bool,
    },
    Fill {
        path: Vec<PathOp>,
        color: String,
    },
    Text {
        lines: Vec<String>,
        x: f64,
        y: f64,
        font: String,
        size: f64,
        color: String,
        align: TextAlign,
    },
}

/// Caches the expensive rough geometry per element version, and the
/// laid-out text of each note card per version and round of card texts.
#[derive(Default)]
pub struct Renderer {
    cache: HashMap<String, (u64, u64, Vec<Cmd>)>,
    cards: HashMap<String, (CardKey, Vec<Cmd>)>,
}

/// What a card's laid-out text depends on: the element's version and
/// nonce, and the round of card texts.
type CardKey = (u64, u64, u64);

impl Renderer {
    /// The drawing commands of an element, made again only when its version
    /// changed since the last call.
    pub fn element(&mut self, e: &Element) -> &[Cmd] {
        let key = (e.version, e.version_nonce);
        let fresh = self
            .cache
            .get(&e.id)
            .is_some_and(|(v, n, _)| (*v, *n) == key);
        if !fresh {
            self.cache
                .insert(e.id.clone(), (key.0, key.1, draw_element(e)));
        }
        &self.cache[&e.id].2
    }

    /// The commands that write card `e`'s note text, made by `make` again
    /// only when the card changed or the texts' `round` went up.
    pub fn card(&mut self, e: &Element, round: u64, make: impl FnOnce() -> Vec<Cmd>) -> &[Cmd] {
        let key = (e.version, e.version_nonce, round);
        let fresh = self.cards.get(&e.id).is_some_and(|(k, _)| *k == key);
        if !fresh {
            self.cards.insert(e.id.clone(), (key, make()));
        }
        &self.cards[&e.id].1
    }

    /// Drops cached geometry for elements that no longer exist.
    pub fn retain(&mut self, alive: impl Fn(&str) -> bool) {
        self.cache.retain(|id, _| alive(id));
        self.cards.retain(|id, _| alive(id));
    }
}

/// Reads `#rgb`, `#rrggbb` or `#rrggbbaa`; empty or `transparent` gives `None`.
pub fn parse_color(s: &str) -> Option<Srgba> {
    let s = s.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("transparent") {
        return None;
    }
    let hex = s.strip_prefix('#')?;
    let (r, g, b, a) = match hex.len() {
        3 => {
            let d: Vec<u8> = hex
                .bytes()
                .map(|c| (c as char).to_digit(16).map(|v| v as u8 * 17))
                .collect::<Option<_>>()?;
            (d[0], d[1], d[2], 255)
        }
        6 | 8 => {
            let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
            (
                byte(0)?,
                byte(2)?,
                byte(4)?,
                if hex.len() == 8 { byte(6)? } else { 255 },
            )
        }
        _ => return None,
    };
    Some(Srgba::new(
        r as f32 / 255.0,
        g as f32 / 255.0,
        b as f32 / 255.0,
        a as f32 / 255.0,
    ))
}

/// The dash pattern of the element's stroke style, widening with the stroke.
fn dash_for(e: &Element) -> Vec<f64> {
    match e.stroke_style {
        StrokeStyle::Solid => vec![],
        StrokeStyle::Dashed => vec![8.0, 8.0 + e.stroke_width],
        StrokeStyle::Dotted => vec![1.5, 6.0 + e.stroke_width],
    }
}

/// The rough.js options for an element: its seed (plus `seed_offset`),
/// roughness (calmer for small shapes), stroke, fill and fill style.
fn options(e: &Element, seed_offset: u64) -> Options {
    let sw = e.stroke_width.max(0.5) as f32;
    let solid = e.stroke_style == StrokeStyle::Solid;
    let fill = if e.kind.has_fill() {
        parse_color(&e.background_color)
    } else {
        None
    };
    // Small shapes look scribbled at full roughness; tone it down like Excalidraw.
    let b = e.local_bounds();
    let size = b.width().abs().max(b.height().abs());
    let mut rough = e.roughness.clamp(0.0, 3.0) as f32;
    if size < 10.0 {
        rough = rough.min(0.5);
    }
    Options {
        seed: Some(e.seed.wrapping_add(seed_offset).max(1)),
        roughness: Some(rough),
        bowing: Some(1.0),
        stroke: parse_color(&e.stroke_color).or(Some(Srgba::new(0.0, 0.0, 0.0, 0.0))),
        stroke_width: Some(if solid { sw } else { sw + 0.5 }),
        fill,
        fill_style: Some(match e.fill_style {
            FillStyle::Hachure => RoughFill::Hachure,
            FillStyle::CrossHatch => RoughFill::CrossHatch,
            FillStyle::Solid => RoughFill::Solid,
            FillStyle::Zigzag => RoughFill::ZigZag,
        }),
        fill_weight: Some(sw / 2.0),
        hachure_gap: Some(sw * 4.0),
        disable_multi_stroke: Some(!solid),
        preserve_vertices: Some(rough < 2.0),
        curve_fitting: Some(1.0),
        ..Options::default()
    }
}

/// Turns roughr's drawing operations into this crate's path steps.
fn ops_to_path(ops: &[roughr::core::Op<f64>]) -> Vec<PathOp> {
    ops.iter()
        .filter_map(|op| match (&op.op, op.data.as_slice()) {
            (OpType::Move, [x, y, ..]) => Some(PathOp::Move(*x, *y)),
            (OpType::LineTo, [x, y, ..]) => Some(PathOp::Line(*x, *y)),
            (OpType::BCurveTo, [a, b, c, d, x, y, ..]) => {
                Some(PathOp::Cubic(*a, *b, *c, *d, *x, *y))
            }
            _ => None,
        })
        .collect()
}

/// Appends the commands of one roughr drawable: strokes for outlines,
/// fills, and the fill's sketch lines.
fn drawable_cmds(d: &Drawable<f64>, e: &Element, out: &mut Vec<Cmd>) {
    let dash = dash_for(e);
    let sw = d.options.stroke_width.unwrap_or(1.0) as f64;
    for set in &d.sets {
        let path = ops_to_path(&set.ops);
        match set.op_set_type {
            OpSetType::Path => out.push(Cmd::Stroke {
                path,
                color: e.stroke_color.clone(),
                width: sw,
                dash: dash.clone(),
                round: false,
            }),
            OpSetType::FillPath => {
                let mut path = path;
                path.push(PathOp::Close);
                out.push(Cmd::Fill {
                    path,
                    color: e.background_color.clone(),
                })
            }
            OpSetType::FillSketch => out.push(Cmd::Stroke {
                path,
                color: e.background_color.clone(),
                width: d.options.fill_weight.map(f64::from).unwrap_or(sw / 2.0),
                dash: vec![],
                round: false,
            }),
        }
    }
}

/// The strokes of an arrowhead at `tip`, pointing away from `from`, sized
/// to the segment and stroke width (a dot is drawn elsewhere).
fn arrowhead_lines(tip: Pt, from: Pt, kind: Arrowhead, sw: f64) -> Vec<(Pt, Pt)> {
    let dir = tip - from;
    let len = dir.len();
    if len < 1e-6 {
        return vec![];
    }
    let size = (len * 0.5).min(20.0 + sw * 2.0).max(6.0);
    let unit = dir * (1.0 / len);
    let back = tip - unit * size;
    let wing = |a: f64| (back - tip).rotate(a) + tip;
    match kind {
        Arrowhead::Arrow | Arrowhead::Triangle => vec![(wing(0.45), tip), (wing(-0.45), tip)],
        Arrowhead::Bar => {
            let n = pt(-unit.y, unit.x) * (size / 2.0);
            vec![(tip + n, tip - n)]
        }
        Arrowhead::Dot => vec![],
    }
}

/// Every drawing command of one element, in its own rotated frame.
pub fn draw_element(e: &Element) -> Vec<Cmd> {
    let g = Generator::default();
    let mut out = vec![Cmd::Begin {
        origin: e.origin(),
        pivot: e.local_center(),
        angle: e.angle,
        alpha: (e.opacity / 100.0).clamp(0.0, 1.0),
    }];
    let o = Some(options(e, 0));
    match e.kind {
        Kind::Rectangle => {
            drawable_cmds(&g.rectangle(0.0, 0.0, e.width, e.height, &o), e, &mut out)
        }
        Kind::Ellipse => drawable_cmds(
            &g.ellipse(e.width / 2.0, e.height / 2.0, e.width, e.height, &o),
            e,
            &mut out,
        ),
        Kind::Diamond => {
            let (w, h) = (e.width, e.height);
            let pts = [
                pt(w / 2.0, 0.0),
                pt(w, h / 2.0),
                pt(w / 2.0, h),
                pt(0.0, h / 2.0),
            ]
            .map(|p| roughr::Point2D::new(p.x, p.y));
            drawable_cmds(&g.polygon(&pts, &o), e, &mut out)
        }
        Kind::Line | Kind::Arrow => {
            let pts = e.local_points();
            if pts.len() >= 2 {
                let rp: Vec<_> = pts.iter().map(|p| roughr::Point2D::new(p.x, p.y)).collect();
                let d = if rp.len() == 2 {
                    g.line(rp[0].x, rp[0].y, rp[1].x, rp[1].y, &o)
                } else {
                    g.curve(&rp, &o)
                };
                drawable_cmds(&d, e, &mut out);
                if e.kind == Kind::Arrow {
                    let n = pts.len();
                    let heads = [
                        (e.end_arrowhead, pts[n - 1], pts[n - 2], 11),
                        (e.start_arrowhead, pts[0], pts[1], 23),
                    ];
                    for (head, tip, from, salt) in heads {
                        let Some(kind) = head else { continue };
                        if kind == Arrowhead::Dot {
                            let r = 4.0 + e.stroke_width;
                            let oo = Some(Options {
                                fill: parse_color(&e.stroke_color),
                                fill_style: Some(RoughFill::Solid),
                                ..options(e, salt)
                            });
                            let d = g.ellipse(tip.x, tip.y, r * 2.0, r * 2.0, &oo);
                            let mut tmp = e.clone();
                            tmp.background_color.clone_from(&e.stroke_color);
                            drawable_cmds(&d, &tmp, &mut out);
                            continue;
                        }
                        let oo = Some(options(e, salt));
                        let mut tmp = e.clone();
                        tmp.stroke_style = StrokeStyle::Solid;
                        for (a, b) in arrowhead_lines(tip, from, kind, e.stroke_width) {
                            drawable_cmds(&g.line(a.x, a.y, b.x, b.y, &oo), &tmp, &mut out);
                        }
                    }
                }
            }
        }
        Kind::Freedraw => {
            let pts = e.local_points();
            if !pts.is_empty() {
                out.push(Cmd::Stroke {
                    path: smooth_path(&pts),
                    color: e.stroke_color.clone(),
                    width: e.stroke_width * 1.5,
                    dash: vec![],
                    round: true,
                });
            }
        }
        Kind::Text => {
            let size = e.font_size();
            let align = e.text_align.unwrap_or_default();
            let x = match align {
                TextAlign::Left => 0.0,
                TextAlign::Center => e.width / 2.0,
                TextAlign::Right => e.width,
            };
            out.push(Cmd::Text {
                lines: e.text_lines().into_iter().map(str::to_owned).collect(),
                x,
                y: 0.0,
                font: e.font(),
                size,
                color: e.stroke_color.clone(),
                align,
            });
        }
    }
    out.push(Cmd::End);
    out
}

/// Quadratic smoothing through midpoints: a pen stroke without corners.
pub fn smooth_path(pts: &[Pt]) -> Vec<PathOp> {
    let mut path = vec![PathOp::Move(pts[0].x, pts[0].y)];
    if pts.len() == 1 {
        path.push(PathOp::Line(pts[0].x + 0.01, pts[0].y));
        return path;
    }
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let m = (a + b) * 0.5;
        // Quadratic a→m with control a, written as a cubic.
        let prev = match path.last() {
            Some(PathOp::Move(x, y) | PathOp::Line(x, y)) | Some(PathOp::Cubic(.., x, y)) => {
                pt(*x, *y)
            }
            _ => a,
        };
        let c1 = prev + (a - prev) * (2.0 / 3.0);
        let c2 = m + (a - m) * (2.0 / 3.0);
        path.push(PathOp::Cubic(c1.x, c1.y, c2.x, c2.y, m.x, m.y));
    }
    let last = pts[pts.len() - 1];
    path.push(PathOp::Line(last.x, last.y));
    path
}

/// Text box size given a measuring function for one line's width.
pub fn text_size(text: &str, font_size: f64, measure: &dyn Fn(&str) -> f64) -> (f64, f64) {
    let lines: Vec<&str> = text.split('\n').collect();
    let w = lines.iter().map(|l| measure(l)).fold(0.0, f64::max);
    (
        w.max(font_size * 0.5),
        lines.len() as f64 * font_size * LINE_HEIGHT,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Style;

    fn rect(seed: u64) -> Element {
        let mut e = Element::new(
            "r".into(),
            Kind::Rectangle,
            pt(10.0, 10.0),
            &Style::default(),
            seed,
        );
        e.width = 100.0;
        e.height = 60.0;
        e
    }

    #[test]
    fn colors() {
        assert!(parse_color("transparent").is_none());
        let c = parse_color("#ff8000").unwrap();
        assert!((c.red - 1.0).abs() < 1e-6 && (c.green - 128.0 / 255.0).abs() < 1e-6);
        assert!(parse_color("#abc").is_some());
        assert!(parse_color("red").is_none());
    }

    #[test]
    fn rough_shapes_are_deterministic_per_seed() {
        let a = draw_element(&rect(42));
        let b = draw_element(&rect(42));
        let c = draw_element(&rect(43));
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(matches!(a[0], Cmd::Begin { .. }) && matches!(a.last(), Some(Cmd::End)));
        assert!(a.iter().any(|c| matches!(c, Cmd::Stroke { .. })));
    }

    #[test]
    fn fills_follow_the_background() {
        let mut e = rect(1);
        e.background_color = "#ffc9c9".into();
        e.fill_style = FillStyle::Solid;
        assert!(
            draw_element(&e)
                .iter()
                .any(|c| matches!(c, Cmd::Fill { color, .. } if color == "#ffc9c9"))
        );
        e.fill_style = FillStyle::Hachure;
        assert!(
            draw_element(&e)
                .iter()
                .any(|c| matches!(c, Cmd::Stroke { color, .. } if color == "#ffc9c9"))
        );
    }

    #[test]
    fn every_kind_draws() {
        let s = Style::default();
        for kind in [
            Kind::Rectangle,
            Kind::Ellipse,
            Kind::Diamond,
            Kind::Line,
            Kind::Arrow,
            Kind::Freedraw,
            Kind::Text,
        ] {
            let mut e = Element::new("x".into(), kind, pt(0.0, 0.0), &s, 5);
            e.width = 50.0;
            e.height = 40.0;
            if kind.is_linear() {
                e.points = vec![[0.0, 0.0], [30.0, 10.0], [50.0, 40.0]];
            }
            if kind == Kind::Text {
                e.text = Some("olá\nmundo".into());
            }
            let cmds = draw_element(&e);
            assert!(cmds.len() >= 3, "{kind:?} drew {cmds:?}");
        }
    }

    #[test]
    fn cache_refreshes_on_new_version() {
        let mut r = Renderer::default();
        let mut e = rect(9);
        let a = r.element(&e).to_vec();
        e.width = 200.0;
        assert_eq!(
            r.element(&e),
            a.as_slice(),
            "same version is served from cache"
        );
        e.version += 1;
        assert_ne!(r.element(&e), a.as_slice());
    }
}
