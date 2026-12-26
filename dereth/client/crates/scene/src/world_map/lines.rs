//! The map's roads and buildings as the shapes they are drawn by, kept by the landcell they touch.
//!
//! The land marks a road at its vertices alone. Here each road vertex is joined to the road
//! vertices beside it, to one across a corner only where no other joins them, and the line is
//! eased so that it bends rather than steps. A building is drawn as the ground its model covers,
//! where it stands and as it is turned: a bridge is a row of buildings, so a road crosses its river
//! on them.

use std::collections::HashMap;

use super::{LAST, VERTS};

/// The most a road is moved off its vertices to ease it, in landcells.
const EASED: f32 = 0.6;
/// Fewer road vertices joined than this are a yard, too small to draw on the whole map.
const YARD: usize = 9;
/// How far from a shape its landcells are kept, in landcells: half the widest road and its edge.
const REACH: f32 = 1.6;

/// A shape on the map, in landcells from the world's south-west corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// A stretch of road between two points; `yard` when it belongs to a small patch of road.
    Road {
        from: [f32; 2],
        to: [f32; 2],
        yard: bool,
    },
    /// A landcell that is road at all four corners, by its south-west one.
    Paved { at: [f32; 2], yard: bool },
    /// The ground a building covers.
    Building(Footprint),
}

/// The ground a building covers: its middle, which way its own east points, and half its sides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Footprint {
    pub middle: [f32; 2],
    pub east: [f32; 2],
    pub half: [f32; 2],
    /// Whether it stands over water, as a bridge does.
    pub over_water: bool,
}

impl Footprint {
    /// `(u, v)` as the building lies: how far along its own east and north from its middle.
    #[must_use]
    pub fn along(&self, (u, v): (f32, f32)) -> (f32, f32) {
        let (dx, dy) = (u - self.middle[0], v - self.middle[1]);
        let [ex, ey] = self.east;
        (dx * ex + dy * ey, dy * ex - dx * ey)
    }
}

/// How far `at` is from the stretch between `from` and `to`.
#[must_use]
pub fn distance((u, v): (f32, f32), from: [f32; 2], to: [f32; 2]) -> f32 {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let (px, py) = (u - from[0], v - from[1]);
    let along = ((px * dx + py * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    let (ox, oy) = (px - along * dx, py - along * dy);
    (ox * ox + oy * oy).sqrt()
}

/// Every shape, and which touch each landcell.
#[derive(Debug, Default)]
pub struct Lines {
    shapes: Vec<Shape>,
    /// Whether a landcell has any, a bit each.
    any: Vec<u64>,
    // ORDER-OK: only ever looked up by landcell.
    cells: HashMap<u32, Vec<u32>>,
}

impl Lines {
    /// The shapes of the road vertices `road` holds and of `buildings`.
    #[must_use]
    pub fn new(road: &[bool], buildings: &[Footprint]) -> Self {
        let mut lines = Self {
            shapes: Vec::new(),
            any: vec![0; (VERTS * VERTS).div_ceil(64)],
            cells: HashMap::new(),
        };
        for shape in roads(road) {
            lines.add(shape);
        }
        for b in buildings {
            lines.add(Shape::Building(*b));
        }
        lines
    }

    fn add(&mut self, shape: Shape) {
        let (low, high) = match shape {
            Shape::Road { from, to, .. } => (
                [from[0].min(to[0]), from[1].min(to[1])],
                [from[0].max(to[0]), from[1].max(to[1])],
            ),
            Shape::Paved { at, .. } => (at, [at[0] + 1.0, at[1] + 1.0]),
            Shape::Building(b) => {
                let [ex, ey] = [b.east[0].abs(), b.east[1].abs()];
                let half = [
                    ex * b.half[0] + ey * b.half[1],
                    ey * b.half[0] + ex * b.half[1],
                ];
                (
                    [b.middle[0] - half[0], b.middle[1] - half[1]],
                    [b.middle[0] + half[0], b.middle[1] + half[1]],
                )
            }
        };
        let index = u32::try_from(self.shapes.len()).unwrap_or(u32::MAX);
        self.shapes.push(shape);
        for y in cell(low[1] - REACH)..=cell(high[1] + REACH) {
            for x in cell(low[0] - REACH)..=cell(high[0] + REACH) {
                let i = y * VERTS + x;
                self.any[i / 64] |= 1 << (i % 64);
                self.cells.entry(super::index(i)).or_default().push(index);
            }
        }
    }

    /// The shapes near landcell `(x, y)`, by its south-west vertex.
    #[must_use]
    pub fn near(&self, (x, y): (usize, usize)) -> &[u32] {
        let i = y * VERTS + x;
        if self.any[i / 64] >> (i % 64) & 1 == 0 {
            return &[];
        }
        self.cells.get(&super::index(i)).map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn shape(&self, index: u32) -> &Shape {
        &self.shapes[index as usize]
    }

    #[must_use]
    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }
}

/// The landcell `at` falls in, along one axis.
fn cell(at: f32) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // LINT-OK: held to the world.
    let cell = at.max(0.0) as usize;
    cell.min(LAST)
}

/// The road vertices of `road` joined into stretches and paved landcells.
fn roads(road: &[bool]) -> Vec<Shape> {
    let vertices: Vec<usize> = (0..road.len()).filter(|&i| road[i]).collect();
    // ORDER-OK: only ever looked up by vertex.
    let known: HashMap<usize, usize> = vertices.iter().enumerate().map(|(n, &i)| (i, n)).collect();
    let step = |i: usize, dx: isize, dy: isize| -> Option<usize> {
        let x = (i % VERTS).checked_add_signed(dx).filter(|x| *x <= LAST)?;
        let y = (i / VERTS).checked_add_signed(dy).filter(|y| *y <= LAST)?;
        known.get(&(y * VERTS + x)).copied()
    };
    // Each stretch once: from a vertex to those east and north of it, and across the corners.
    let mut joined: Vec<(usize, usize)> = Vec::new();
    let mut paved: Vec<usize> = Vec::new();
    for (n, &i) in vertices.iter().enumerate() {
        let (east, north) = (step(i, 1, 0), step(i, 0, 1));
        joined.extend(east.map(|m| (n, m)));
        joined.extend(north.map(|m| (n, m)));
        let corner = step(i, 1, 1);
        if east.is_none() && north.is_none() {
            joined.extend(corner.map(|m| (n, m)));
        }
        if north.is_none() && step(i, -1, 0).is_none() {
            joined.extend(step(i, -1, 1).map(|m| (n, m)));
        }
        if east.is_some() && north.is_some() && corner.is_some() {
            paved.push(n);
        }
    }
    let mut beside: Vec<Vec<usize>> = vec![Vec::new(); vertices.len()];
    for &(a, b) in &joined {
        beside[a].push(b);
        beside[b].push(a);
    }
    let yard = yards(&beside);
    #[allow(clippy::cast_precision_loss)] // LINT-OK: a vertex within 0..2041.
    let stands: Vec<[f32; 2]> = (vertices.iter())
        .map(|i| [(i % VERTS) as f32, (i / VERTS) as f32])
        .collect();
    let eased = ease(&stands, &beside);
    let mut out: Vec<Shape> = joined
        .iter()
        .map(|&(a, b)| Shape::Road {
            from: eased[a],
            to: eased[b],
            yard: yard[a],
        })
        .collect();
    out.extend(paved.iter().map(|&n| Shape::Paved {
        at: stands[n],
        yard: yard[n],
    }));
    out
}

/// Whether each road vertex belongs to fewer than [`YARD`] joined.
fn yards(beside: &[Vec<usize>]) -> Vec<bool> {
    let mut yard = vec![None; beside.len()];
    for start in 0..beside.len() {
        if yard[start].is_some() {
            continue;
        }
        let mut patch = vec![start];
        yard[start] = Some(false);
        let mut next = 0;
        while next < patch.len() {
            for &m in &beside[patch[next]] {
                if yard[m].is_none() {
                    yard[m] = Some(false);
                    patch.push(m);
                }
            }
            next += 1;
        }
        if patch.len() < YARD {
            for n in patch {
                yard[n] = Some(true);
            }
        }
    }
    yard.into_iter().map(|y| y.unwrap_or(false)).collect()
}

/// Where each road vertex is drawn: one on the way between two others drawn toward the line
/// between them, a few times over, and no further than [`EASED`] from where it stands. Ends and
/// crossings stay.
fn ease(stands: &[[f32; 2]], beside: &[Vec<usize>]) -> Vec<[f32; 2]> {
    let mut at = stands.to_vec();
    for _ in 0..4 {
        let was = at.clone();
        for (n, near) in beside.iter().enumerate() {
            let &[a, b] = near.as_slice() else { continue };
            for c in 0..2 {
                let to = 0.5 * was[n][c] + 0.25 * (was[a][c] + was[b][c]);
                at[n][c] = to.clamp(stands[n][c] - EASED, stands[n][c] + EASED);
            }
        }
    }
    at
}

#[cfg(test)]
#[path = "lines_tests.rs"]
mod tests;
