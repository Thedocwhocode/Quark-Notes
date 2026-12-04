//! The scene model. Field names follow the Excalidraw JSON format so that
//! drawings can be imported, and unknown fields survive a round trip.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::geom::{Pt, Rect, pt};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Rectangle,
    Ellipse,
    Diamond,
    Line,
    Arrow,
    Freedraw,
    Text,
}

impl Kind {
    /// Whether the element is drawn from its points (line, arrow, free hand).
    pub fn is_linear(self) -> bool {
        matches!(self, Kind::Line | Kind::Arrow | Kind::Freedraw)
    }

    /// Whether the element can take a fill (box, ellipse, diamond).
    pub fn has_fill(self) -> bool {
        matches!(self, Kind::Rectangle | Kind::Ellipse | Kind::Diamond)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum FillStyle {
    #[default]
    Hachure,
    CrossHatch,
    Solid,
    Zigzag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StrokeStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arrowhead {
    Arrow,
    Triangle,
    Bar,
    Dot,
}

/// Font families, numbered like Excalidraw: 1 hand-drawn, 2 normal, 3 code.
pub fn font_css(family: u8) -> &'static str {
    match family {
        2 => "\"Inter Variable\", Inter, system-ui, sans-serif",
        3 => "\"JetBrains Mono Variable\", \"JetBrains Mono\", ui-monospace, monospace",
        _ => "\"Caveat Variable\", Caveat, \"Comic Sans MS\", cursive",
    }
}

pub const LINE_HEIGHT: f64 = 1.25;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Element {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub angle: f64,
    #[serde(default = "default_stroke")]
    pub stroke_color: String,
    #[serde(default = "default_bg")]
    pub background_color: String,
    #[serde(default)]
    pub fill_style: FillStyle,
    #[serde(default = "default_stroke_width")]
    pub stroke_width: f64,
    #[serde(default)]
    pub stroke_style: StrokeStyle,
    #[serde(default = "default_roughness")]
    pub roughness: f64,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub version: u64,
    #[serde(default)]
    pub version_nonce: u64,
    #[serde(default)]
    pub is_deleted: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub group_ids: Vec<String>,
    /// Ordering key: lower draws first. Fractional so inserting between two
    /// elements never renumbers the others (which matters when merging
    /// concurrent edits from several people).
    #[serde(default, rename = "index")]
    pub z: Option<String>,
    /// For line, arrow and freedraw: points relative to `(x, y)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_arrowhead: Option<Arrowhead>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_arrowhead: Option<Arrowhead>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_align: Option<TextAlign>,
    /// Anything else Excalidraw (or a newer version of this app) stored.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Stroke color of an element saved without one.
fn default_stroke() -> String {
    "#1e1e1e".into()
}
/// Fill of an element saved without one: none.
fn default_bg() -> String {
    "transparent".into()
}
/// Stroke width of an element saved without one.
fn default_stroke_width() -> f64 {
    2.0
}
/// Roughness of an element saved without one.
fn default_roughness() -> f64 {
    1.0
}
/// Opacity (percent) of an element saved without one.
fn default_opacity() -> f64 {
    100.0
}

/// The look applied to new elements and changed from the style panel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Style {
    pub stroke_color: String,
    pub background_color: String,
    pub fill_style: FillStyle,
    pub stroke_width: f64,
    pub stroke_style: StrokeStyle,
    pub roughness: f64,
    pub opacity: f64,
    pub font_size: f64,
    pub font_family: u8,
    pub text_align: TextAlign,
    pub end_arrowhead: Option<Arrowhead>,
    pub start_arrowhead: Option<Arrowhead>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            stroke_color: default_stroke(),
            background_color: default_bg(),
            fill_style: FillStyle::Hachure,
            stroke_width: 2.0,
            stroke_style: StrokeStyle::Solid,
            roughness: 1.0,
            opacity: 100.0,
            font_size: 20.0,
            font_family: 1,
            text_align: TextAlign::Left,
            end_arrowhead: Some(Arrowhead::Arrow),
            start_arrowhead: None,
        }
    }
}

impl Element {
    /// A new element of `kind` at `at`, with the current style (a fill only
    /// where the kind takes one), one point for lines and arrows, and the
    /// font settings for text.
    pub fn new(id: String, kind: Kind, at: Pt, style: &Style, seed: u64) -> Element {
        let mut e = Element {
            id,
            kind,
            x: at.x,
            y: at.y,
            width: 0.0,
            height: 0.0,
            angle: 0.0,
            stroke_color: style.stroke_color.clone(),
            background_color: if kind.has_fill() {
                style.background_color.clone()
            } else {
                default_bg()
            },
            fill_style: style.fill_style,
            stroke_width: style.stroke_width,
            stroke_style: style.stroke_style,
            roughness: style.roughness,
            opacity: style.opacity,
            seed,
            version: 1,
            version_nonce: 0,
            is_deleted: false,
            locked: false,
            group_ids: Vec::new(),
            z: None,
            points: Vec::new(),
            start_arrowhead: None,
            end_arrowhead: None,
            text: None,
            font_size: None,
            font_family: None,
            text_align: None,
            extra: Map::new(),
        };
        match kind {
            Kind::Line | Kind::Freedraw => e.points = vec![[0.0, 0.0]],
            Kind::Arrow => {
                e.points = vec![[0.0, 0.0]];
                e.start_arrowhead = style.start_arrowhead;
                e.end_arrowhead = style.end_arrowhead;
            }
            Kind::Text => {
                e.text = Some(String::new());
                e.font_size = Some(style.font_size);
                e.font_family = Some(style.font_family);
                e.text_align = Some(style.text_align);
            }
            _ => {}
        }
        e
    }

    /// The element's `(x, y)` in world coordinates.
    pub fn origin(&self) -> Pt {
        pt(self.x, self.y)
    }

    /// The element's points, relative to its origin.
    pub fn local_points(&self) -> Vec<Pt> {
        self.points.iter().map(|p| pt(p[0], p[1])).collect()
    }

    /// The box the element occupies in its own (unrotated) frame, relative
    /// to `(x, y)`.
    pub fn local_bounds(&self) -> Rect {
        if self.kind.is_linear() {
            Rect::bounding(self.local_points()).unwrap_or(Rect {
                min: pt(0.0, 0.0),
                max: pt(0.0, 0.0),
            })
        } else {
            Rect::from_points(pt(0.0, 0.0), pt(self.width, self.height))
        }
    }

    /// Rotation pivot in the element's own frame.
    pub fn local_center(&self) -> Pt {
        self.local_bounds().center()
    }

    /// The middle of the element in world coordinates.
    pub fn center(&self) -> Pt {
        self.origin() + self.local_center()
    }

    /// A point of the element's own frame in world coordinates, rotated
    /// around the element's center.
    pub fn to_world(&self, local: Pt) -> Pt {
        let c = self.local_center();
        (local - c).rotate(self.angle) + c + self.origin()
    }

    /// A world point in the element's own (unrotated) frame; the inverse of
    /// [`Element::to_world`].
    pub fn to_local(&self, world: Pt) -> Pt {
        let c = self.local_center();
        (world - self.origin() - c).rotate(-self.angle) + c
    }

    /// Axis-aligned world box around the (possibly rotated) element.
    pub fn world_bounds(&self) -> Rect {
        let b = self.local_bounds();
        let r = Rect::bounding(b.corners().map(|p| self.to_world(p))).expect("four corners");
        r.inflate(self.stroke_width / 2.0)
    }

    /// The element's points in world coordinates.
    pub fn world_points(&self) -> Vec<Pt> {
        self.local_points()
            .into_iter()
            .map(|p| self.to_world(p))
            .collect()
    }

    /// Rebuilds `x`, `y` and `points` from world positions, keeping the
    /// angle: the first point becomes the local origin, as in Excalidraw.
    pub fn set_world_points(&mut self, world: &[Pt]) {
        if world.is_empty() {
            return;
        }
        let local: Vec<Pt> = world.iter().map(|p| p.rotate(-self.angle)).collect();
        let b = Rect::bounding(local.iter().copied()).expect("non-empty");
        let center_world = b.center().rotate(self.angle);
        let first = local[0];
        let c = b.center() - first;
        let origin = center_world - c;
        self.x = origin.x;
        self.y = origin.y;
        self.points = local
            .iter()
            .map(|p| [p.x - first.x, p.y - first.y])
            .collect();
        let lb = self.local_bounds();
        self.width = lb.width();
        self.height = lb.height();
    }

    /// The text split into lines (one empty line for no text).
    pub fn text_lines(&self) -> Vec<&str> {
        self.text.as_deref().unwrap_or("").split('\n').collect()
    }

    /// The font size, 20 when the element has none.
    pub fn font_size(&self) -> f64 {
        self.font_size.unwrap_or(20.0)
    }

    /// The CSS font for measuring and drawing the text.
    pub fn font(&self) -> String {
        format!(
            "{}px {}",
            self.font_size(),
            font_css(self.font_family.unwrap_or(1))
        )
    }

    /// Applies a style, each part only where the kind uses it (fill on
    /// shapes, font on text, arrowheads on arrows).
    pub fn apply_style(&mut self, s: &Style) {
        self.stroke_color.clone_from(&s.stroke_color);
        if self.kind.has_fill() {
            self.background_color.clone_from(&s.background_color);
            self.fill_style = s.fill_style;
        }
        self.stroke_width = s.stroke_width;
        self.stroke_style = s.stroke_style;
        self.roughness = s.roughness;
        self.opacity = s.opacity;
        if self.kind == Kind::Text {
            self.font_size = Some(s.font_size);
            self.font_family = Some(s.font_family);
            self.text_align = Some(s.text_align);
        }
        if self.kind == Kind::Arrow {
            self.start_arrowhead = s.start_arrowhead;
            self.end_arrowhead = s.end_arrowhead;
        }
    }

    /// The element's own style, with the defaults for what its kind lacks.
    pub fn style(&self) -> Style {
        let d = Style::default();
        Style {
            stroke_color: self.stroke_color.clone(),
            background_color: self.background_color.clone(),
            fill_style: self.fill_style,
            stroke_width: self.stroke_width,
            stroke_style: self.stroke_style,
            roughness: self.roughness,
            opacity: self.opacity,
            font_size: self.font_size.unwrap_or(d.font_size),
            font_family: self.font_family.unwrap_or(d.font_family),
            text_align: self.text_align.unwrap_or(d.text_align),
            end_arrowhead: if self.kind == Kind::Arrow {
                self.end_arrowhead
            } else {
                d.end_arrowhead
            },
            start_arrowhead: if self.kind == Kind::Arrow {
                self.start_arrowhead
            } else {
                d.start_arrowhead
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excalidraw_json_round_trips_with_unknown_fields() {
        let src = r##"{"id":"a1","type":"rectangle","x":10,"y":20,"width":100,"height":50,
            "angle":0,"strokeColor":"#1e1e1e","backgroundColor":"#ffc9c9","fillStyle":"cross-hatch",
            "strokeWidth":2,"strokeStyle":"dashed","roughness":1,"opacity":100,"seed":7,
            "version":3,"versionNonce":9,"isDeleted":false,"groupIds":[],"roundness":{"type":3},
            "boundElements":null,"frameId":null}"##;
        let e: Element = serde_json::from_str(src).unwrap();
        assert_eq!(e.kind, Kind::Rectangle);
        assert_eq!(e.fill_style, FillStyle::CrossHatch);
        assert_eq!(e.stroke_style, StrokeStyle::Dashed);
        assert!(e.extra.contains_key("roundness"));
        let back: Value = serde_json::to_value(&e).unwrap();
        assert_eq!(back["roundness"]["type"], 3);
        assert_eq!(back["type"], "rectangle");
        assert_eq!(back["backgroundColor"], "#ffc9c9");
    }

    #[test]
    fn linear_world_points_round_trip_under_rotation() {
        let mut e = Element::new("l".into(), Kind::Line, pt(0.0, 0.0), &Style::default(), 1);
        e.angle = 0.7;
        let world = [pt(10.0, 10.0), pt(80.0, 40.0), pt(30.0, 90.0)];
        e.set_world_points(&world);
        for (a, b) in e.world_points().iter().zip(world) {
            assert!(a.dist(b) < 1e-9, "{a:?} vs {b:?}");
        }
        assert_eq!(e.points[0], [0.0, 0.0]);
    }

    #[test]
    fn local_world_inverse() {
        let mut e = Element::new(
            "r".into(),
            Kind::Rectangle,
            pt(5.0, 7.0),
            &Style::default(),
            1,
        );
        e.width = 40.0;
        e.height = 20.0;
        e.angle = 1.2;
        let p = pt(33.0, -4.0);
        assert!(e.to_world(e.to_local(p)).dist(p) < 1e-9);
        assert!(e.center().dist(pt(25.0, 17.0)) < 1e-9);
    }
}
