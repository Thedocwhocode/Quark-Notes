//! Small 2D helpers. Everything is `f64` in world units (CSS pixels at 100%).

use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

/// A point at `(x, y)`.
pub const fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

impl Add for Pt {
    type Output = Pt;
    fn add(self, o: Pt) -> Pt {
        pt(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Pt {
    type Output = Pt;
    fn sub(self, o: Pt) -> Pt {
        pt(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f64> for Pt {
    type Output = Pt;
    fn mul(self, k: f64) -> Pt {
        pt(self.x * k, self.y * k)
    }
}

impl Pt {
    /// Length of the point seen as a vector from the origin.
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }

    /// Distance to another point.
    pub fn dist(self, o: Pt) -> f64 {
        (self - o).len()
    }

    /// Rotates around the origin by `angle` radians (clockwise on screen,
    /// because y grows downwards).
    pub fn rotate(self, angle: f64) -> Pt {
        if angle == 0.0 {
            return self;
        }
        let (s, c) = angle.sin_cos();
        pt(self.x * c - self.y * s, self.x * s + self.y * c)
    }

    /// Rotates around `center` by `angle` radians (clockwise on screen).
    pub fn rotate_around(self, center: Pt, angle: f64) -> Pt {
        (self - center).rotate(angle) + center
    }
}

/// Axis-aligned box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: Pt,
    pub max: Pt,
}

impl Rect {
    /// The box with two opposite corners at `a` and `b`, in any order.
    pub fn from_points(a: Pt, b: Pt) -> Rect {
        Rect {
            min: pt(a.x.min(b.x), a.y.min(b.y)),
            max: pt(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    /// The smallest box holding every point, or `None` for no points.
    pub fn bounding(points: impl IntoIterator<Item = Pt>) -> Option<Rect> {
        let mut it = points.into_iter();
        let first = it.next()?;
        let mut r = Rect {
            min: first,
            max: first,
        };
        for p in it {
            r.min.x = r.min.x.min(p.x);
            r.min.y = r.min.y.min(p.y);
            r.max.x = r.max.x.max(p.x);
            r.max.y = r.max.y.max(p.y);
        }
        Some(r)
    }

    /// The smallest box holding both boxes.
    pub fn union(self, o: Rect) -> Rect {
        Rect {
            min: pt(self.min.x.min(o.min.x), self.min.y.min(o.min.y)),
            max: pt(self.max.x.max(o.max.x), self.max.y.max(o.max.y)),
        }
    }

    /// Width of the box.
    pub fn width(self) -> f64 {
        self.max.x - self.min.x
    }

    /// Height of the box.
    pub fn height(self) -> f64 {
        self.max.y - self.min.y
    }

    /// The middle of the box.
    pub fn center(self) -> Pt {
        pt(
            (self.min.x + self.max.x) / 2.0,
            (self.min.y + self.max.y) / 2.0,
        )
    }

    /// Whether the point is inside the box or on its edge.
    pub fn contains(self, p: Pt) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }

    /// Whether the other box lies wholly inside this one.
    pub fn contains_rect(self, o: Rect) -> bool {
        self.contains(o.min) && self.contains(o.max)
    }

    /// Whether the two boxes overlap or touch.
    pub fn intersects(self, o: Rect) -> bool {
        self.min.x <= o.max.x
            && self.max.x >= o.min.x
            && self.min.y <= o.max.y
            && self.max.y >= o.min.y
    }

    /// The box grown by `by` on every side (shrunk when negative).
    pub fn inflate(self, by: f64) -> Rect {
        Rect {
            min: pt(self.min.x - by, self.min.y - by),
            max: pt(self.max.x + by, self.max.y + by),
        }
    }

    /// The four corners, clockwise from the top left.
    pub fn corners(self) -> [Pt; 4] {
        [
            self.min,
            pt(self.max.x, self.min.y),
            self.max,
            pt(self.min.x, self.max.y),
        ]
    }
}

/// Distance from `p` to the segment `a`–`b`.
pub fn dist_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let ab = b - a;
    let len2 = ab.x * ab.x + ab.y * ab.y;
    if len2 == 0.0 {
        return p.dist(a);
    }
    let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len2).clamp(0.0, 1.0);
    p.dist(a + ab * t)
}

/// Distance from `p` to the nearest segment of the line through `pts`;
/// `closed` also counts the segment from the last point back to the first.
pub fn dist_to_polyline(p: Pt, pts: &[Pt], closed: bool) -> f64 {
    match pts.len() {
        0 => f64::INFINITY,
        1 => p.dist(pts[0]),
        n => {
            let mut best = f64::INFINITY;
            for i in 0..n - 1 {
                best = best.min(dist_to_segment(p, pts[i], pts[i + 1]));
            }
            if closed {
                best = best.min(dist_to_segment(p, pts[n - 1], pts[0]));
            }
            best
        }
    }
}

/// Even-odd point in polygon.
pub fn point_in_polygon(p: Pt, poly: &[Pt]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Approximate distance from `p` to the outline of the ellipse inscribed in
/// `[0,w]×[0,h]`, plus whether `p` is inside it.
pub fn ellipse_hit(p: Pt, w: f64, h: f64) -> (f64, bool) {
    let (rx, ry) = (w.abs() / 2.0, h.abs() / 2.0);
    let c = pt(w / 2.0, h / 2.0);
    let d = p - c;
    if rx < 1e-9 || ry < 1e-9 {
        return (dist_to_segment(p, pt(0.0, 0.0), pt(w, h)), false);
    }
    let norm = (d.x / rx).powi(2) + (d.y / ry).powi(2);
    // Sample the outline: cheap and exact enough for a hit tolerance.
    let mut best = f64::INFINITY;
    let steps = 64;
    for i in 0..steps {
        let t = i as f64 / steps as f64 * std::f64::consts::TAU;
        best = best.min(p.dist(c + pt(rx * t.cos(), ry * t.sin())));
    }
    (best, norm <= 1.0)
}

/// Snaps `angle` to multiples of 15° when `snap` is set.
pub fn snap_angle(angle: f64, snap: bool) -> f64 {
    if !snap {
        return angle;
    }
    let step = std::f64::consts::PI / 12.0;
    (angle / step).round() * step
}

/// Normalizes an angle into `[0, 2π)`.
pub fn norm_angle(a: f64) -> f64 {
    let t = std::f64::consts::TAU;
    let r = a % t;
    if r < 0.0 { r + t } else { r }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_round_trips() {
        let p = pt(3.0, 4.0);
        let q = p
            .rotate_around(pt(1.0, 1.0), 1.1)
            .rotate_around(pt(1.0, 1.0), -1.1);
        assert!(p.dist(q) < 1e-9);
        let r = pt(1.0, 0.0).rotate(std::f64::consts::FRAC_PI_2);
        assert!(r.dist(pt(0.0, 1.0)) < 1e-12);
    }

    #[test]
    fn segment_distance() {
        assert_eq!(
            dist_to_segment(pt(5.0, 3.0), pt(0.0, 0.0), pt(10.0, 0.0)),
            3.0
        );
        assert_eq!(
            dist_to_segment(pt(-4.0, 3.0), pt(0.0, 0.0), pt(10.0, 0.0)),
            5.0
        );
    }

    #[test]
    fn polygon_and_ellipse() {
        let sq = [pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0)];
        assert!(point_in_polygon(pt(5.0, 5.0), &sq));
        assert!(!point_in_polygon(pt(15.0, 5.0), &sq));
        let (d, inside) = ellipse_hit(pt(50.0, 25.0), 100.0, 50.0);
        assert!(inside && d > 20.0);
        let (d, inside) = ellipse_hit(pt(100.0, 25.0), 100.0, 50.0);
        assert!(d < 0.5 && inside);
    }

    #[test]
    fn angles() {
        assert!((snap_angle(0.27, true) - std::f64::consts::PI / 12.0).abs() < 1e-12);
        assert!((norm_angle(-0.5) - (std::f64::consts::TAU - 0.5)).abs() < 1e-12);
    }
}
