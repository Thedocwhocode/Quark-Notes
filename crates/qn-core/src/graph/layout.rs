//! Where each note of the graph is drawn: a force layout computed in Rust,
//! off the interface thread, so the screen only has to draw dots and lines.
//!
//! Every pair of notes pushes apart (like charges), every link pulls its two
//! notes together (like a spring) and a soft pull toward the middle keeps
//! notes without links from drifting away. The pushes between far notes are
//! summed by groups (Barnes–Hut): a distant cluster acts as one heavy note at
//! its centre, which turns the n² pairs into about n·log n. The moves shrink
//! step by step ("cooling") until the drawing settles.
//!
//! Nothing here is random: the same notes and links always give the same
//! drawing, so the graph does not jump each time it is opened.
//!
//! Analogy: magnets on a table tied by rubber bands, inside a bowl. The
//! magnets spread out, the bands keep friends close, the bowl keeps the
//! loners on the table, and shaking less and less lets everything settle.

/// The length a link tends to have, in drawing units.
const SPRING: f64 = 30.0;
/// How far a group may be, relative to its size, to count as one note.
const THETA: f64 = 0.9;
/// How strongly every note is pulled toward the middle.
const GRAVITY: f64 = 1.0;
/// A quadtree cell this deep holds all its notes in one leaf (notes at the
/// very same place would otherwise split forever).
const MAX_DEPTH: u32 = 24;
/// A leaf holds up to this many notes before it is split.
const LEAF: usize = 8;

/// How many cooling steps a graph of `n` notes gets: fewer for big graphs,
/// whose many notes already settle each other, so a 10,000-note vault still
/// opens in about a second.
fn rounds(n: usize) -> usize {
    match n {
        0..=500 => 300,
        501..=2_000 => 200,
        2_001..=8_000 => 120,
        _ => 80,
    }
}

/// The position of each of `n` notes, linked by `edges` (pairs of indexes
/// below `n`), centred on (0, 0). Notes with more links start nearer the
/// middle, on a sunflower spiral, so the hubs end up in the centre.
pub fn lay_out(n: usize, edges: &[[u32; 2]]) -> Vec<[f32; 2]> {
    if n == 0 {
        return Vec::new();
    }
    let mut degree = vec![0u32; n];
    for &[a, b] in edges {
        degree[a as usize] += 1;
        degree[b as usize] += 1;
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(degree[i]), i));
    let mut pos = vec![[0.0f64; 2]; n];
    // The golden angle spreads the spiral evenly at any count.
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    for (rank, &i) in order.iter().enumerate() {
        let r = SPRING * (rank as f64).sqrt();
        let a = rank as f64 * golden;
        pos[i] = [r * a.cos(), r * a.sin()];
    }
    let total = rounds(n);
    let start = SPRING * (n as f64).sqrt() / 8.0 + SPRING;
    let mut tree = Tree::default();
    let mut force = vec![[0.0f64; 2]; n];
    for round in 0..total {
        let heat = start * (1.0 - round as f64 / total as f64) + SPRING / 20.0;
        tree.build(&pos);
        for (i, f) in force.iter_mut().enumerate() {
            *f = tree.push(i, &pos);
            // The bowl: a pull that grows with the distance from the middle.
            f[0] -= GRAVITY * pos[i][0];
            f[1] -= GRAVITY * pos[i][1];
        }
        for &[a, b] in edges {
            let (a, b) = (a as usize, b as usize);
            let dx = pos[b][0] - pos[a][0];
            let dy = pos[b][1] - pos[a][1];
            let d = (dx * dx + dy * dy).sqrt();
            // The spring: d²/SPRING along the link, so d·(dx/SPRING).
            let pull = d / SPRING;
            force[a][0] += dx * pull;
            force[a][1] += dy * pull;
            force[b][0] -= dx * pull;
            force[b][1] -= dy * pull;
        }
        for (p, f) in pos.iter_mut().zip(&force) {
            let len = (f[0] * f[0] + f[1] * f[1]).sqrt();
            if len > 0.0 {
                let step = len.min(heat) / len;
                p[0] += f[0] * step;
                p[1] += f[1] * step;
            }
        }
    }
    let (sx, sy) = pos
        .iter()
        .fold((0.0, 0.0), |(x, y), p| (x + p[0], y + p[1]));
    let (mx, my) = (sx / n as f64, sy / n as f64);
    pos.iter()
        .map(|p| [(p[0] - mx) as f32, (p[1] - my) as f32])
        .collect()
}

/// One square of the quadtree: its middle and half its side, the weight and
/// centre of the notes inside, and either its four children or, for a
/// leaf, the range of `Tree::items` it holds.
#[derive(Clone, Copy, Default)]
struct Cell {
    cx: f64,
    cy: f64,
    half: f64,
    mass: f64,
    mx: f64,
    my: f64,
    /// Index of the first child; the four children are consecutive. Zero
    /// for a leaf (cell 0 is the root, never anyone's child).
    kids: usize,
    from: usize,
    to: usize,
}

/// The Barnes–Hut quadtree, rebuilt each round in the same buffers.
#[derive(Default)]
struct Tree {
    cells: Vec<Cell>,
    items: Vec<usize>,
    /// Cells still to visit in `push`, kept to save an allocation per note.
    stack: Vec<usize>,
}

impl Tree {
    /// Rebuilds the tree over `pos`.
    fn build(&mut self, pos: &[[f64; 2]]) {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for p in pos {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        let half = ((x1 - x0).max(y1 - y0) / 2.0).max(1.0) * 1.0001;
        self.cells.clear();
        self.items.clear();
        self.items.extend(0..pos.len());
        self.cells.push(Cell {
            cx: (x0 + x1) / 2.0,
            cy: (y0 + y1) / 2.0,
            half,
            to: pos.len(),
            ..Cell::default()
        });
        self.split(0, pos, 0);
    }

    /// Fills in cell `at` (its items are `from..to`): its weight and centre,
    /// and, when it holds too many notes, its four children.
    fn split(&mut self, at: usize, pos: &[[f64; 2]], depth: u32) {
        let Cell {
            cx,
            cy,
            half,
            from,
            to,
            ..
        } = self.cells[at];
        let (mut sx, mut sy) = (0.0, 0.0);
        for &i in &self.items[from..to] {
            sx += pos[i][0];
            sy += pos[i][1];
        }
        let mass = (to - from) as f64;
        let cell = &mut self.cells[at];
        cell.mass = mass;
        cell.mx = sx / mass;
        cell.my = sy / mass;
        if to - from <= LEAF || depth >= MAX_DEPTH {
            return;
        }
        // Sort the items into the four quarters in place: west/east first,
        // then north/south within each half.
        let items = &mut self.items[from..to];
        let mid = partition(items, |i| pos[i][0] < cx);
        let (west, east) = items.split_at_mut(mid);
        let wn = partition(west, |i| pos[i][1] < cy);
        let en = partition(east, |i| pos[i][1] < cy);
        let bounds = [
            (from, from + wn, -1.0, -1.0),
            (from + wn, from + mid, -1.0, 1.0),
            (from + mid, from + mid + en, 1.0, -1.0),
            (from + mid + en, to, 1.0, 1.0),
        ];
        let kids = self.cells.len();
        self.cells[at].kids = kids;
        let q = half / 2.0;
        for (a, b, sx, sy) in bounds {
            self.cells.push(Cell {
                cx: cx + sx * q,
                cy: cy + sy * q,
                half: q,
                from: a,
                to: b,
                ..Cell::default()
            });
        }
        for k in kids..kids + 4 {
            if self.cells[k].to > self.cells[k].from {
                self.split(k, pos, depth + 1);
            }
        }
    }

    /// The push every other note gives note `i`: SPRING²/d away from each,
    /// with far groups counted as one note of their weight.
    fn push(&mut self, i: usize, pos: &[[f64; 2]]) -> [f64; 2] {
        let k2 = SPRING * SPRING;
        let [x, y] = pos[i];
        let mut f = [0.0, 0.0];
        self.stack.clear();
        self.stack.push(0);
        while let Some(at) = self.stack.pop() {
            let c = self.cells[at];
            if c.mass == 0.0 {
                continue;
            }
            let (dx, dy) = (x - c.mx, y - c.my);
            let d2 = dx * dx + dy * dy;
            if c.kids == 0 {
                for &j in &self.items[c.from..c.to] {
                    if j != i {
                        add_push(&mut f, x - pos[j][0], y - pos[j][1], 1.0, k2, i, j);
                    }
                }
            } else if (2.0 * c.half) * (2.0 * c.half) < THETA * THETA * d2 {
                add_push(&mut f, dx, dy, c.mass, k2, i, at);
            } else {
                self.stack.extend(c.kids..c.kids + 4);
            }
        }
        f
    }
}

/// Adds the push of a weight `mass` at offset (`dx`, `dy`) from the note.
/// Two notes at the very same place are nudged apart in a direction taken
/// from their indexes, so the layout stays the same from run to run.
fn add_push(f: &mut [f64; 2], dx: f64, dy: f64, mass: f64, k2: f64, i: usize, j: usize) {
    let d2 = dx * dx + dy * dy;
    if d2 < 1e-9 {
        let a = ((i * 31 + j * 17) % 360) as f64 * std::f64::consts::PI / 180.0;
        f[0] += a.cos() * SPRING;
        f[1] += a.sin() * SPRING;
        return;
    }
    // k²·m/d along the unit vector (dx, dy)/d: k²·m·(dx, dy)/d².
    let s = k2 * mass / d2;
    f[0] += dx * s;
    f[1] += dy * s;
}

/// Moves the items for which `left` holds to the front, keeping no order,
/// and gives back how many there are.
fn partition(items: &mut [usize], left: impl Fn(usize) -> bool) -> usize {
    let mut at = 0;
    for k in 0..items.len() {
        if left(items[k]) {
            items.swap(at, k);
            at += 1;
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
    }

    #[test]
    fn nothing_to_lay_out_gives_nothing() {
        assert!(lay_out(0, &[]).is_empty());
    }

    #[test]
    fn one_note_sits_in_the_middle() {
        assert_eq!(lay_out(1, &[]), vec![[0.0, 0.0]]);
    }

    #[test]
    fn the_same_graph_is_always_drawn_the_same() {
        let edges: Vec<[u32; 2]> = (0..40).map(|i| [i, (i * 7 + 3) % 50]).collect();
        assert_eq!(lay_out(50, &edges), lay_out(50, &edges));
    }

    #[test]
    fn linked_notes_end_up_closer_than_unlinked_ones() {
        // Two triangles with no link between them: each triangle's notes
        // sit closer to each other than to the other triangle's.
        let edges = [[0, 1], [1, 2], [2, 0], [3, 4], [4, 5], [5, 3]];
        let p = lay_out(6, &edges);
        let inside = dist(p[0], p[1]).max(dist(p[3], p[4]));
        let across = dist(p[0], p[3]).min(dist(p[2], p[5]));
        assert!(inside < across, "inside {inside}, across {across}");
    }

    #[test]
    fn the_positions_are_finite_and_spread_out() {
        // A star and a crowd of notes without links, some of them made to
        // start on top of each other by the same degree: none is lost to
        // infinity or left on top of another.
        let edges: Vec<[u32; 2]> = (1..30).map(|i| [0, i]).collect();
        let p = lay_out(300, &edges);
        assert!(p.iter().all(|q| q[0].is_finite() && q[1].is_finite()));
        let mut close = 0;
        for a in 0..p.len() {
            for b in a + 1..p.len() {
                if dist(p[a], p[b]) < 1.0 {
                    close += 1;
                }
            }
        }
        assert_eq!(close, 0);
    }

    #[test]
    fn notes_at_the_same_place_are_pushed_apart() {
        let mut f = [0.0, 0.0];
        add_push(&mut f, 0.0, 0.0, 1.0, 1.0, 3, 5);
        assert!(f[0] != 0.0 || f[1] != 0.0);
    }
}
