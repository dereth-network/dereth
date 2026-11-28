//! Terrain brushes: what one dab of a brush sets, vertex by vertex, over the world grid.
//!
//! A brush works on the world's own land grid ([`crate::land`]), so on a finer land it covers
//! more vertices for the same radius and steps in that grid's spacing. It covers every world vertex
//! within its radius of its center, whichever landblocks they lie in; [`crate::edit`] writes each one where it belongs, so a dab across a landblock's edge or
//! corner changes every copy of the vertices it covers. Heights move over the region's height
//! table: raising by one is the next entry of the table, and smoothing settles each vertex on the
//! entry nearest the mean of it and its eight neighbors.
//!
//! The scenery brush paints the world's scenery layer instead: a kind at every point of the
//! layer's own lattice within its radius ([`scenery_dab`]), which steps in the layer's spacing
//! whatever the land's spacing is.

use dereth_landscape::WorldGrid;
use dereth_primitives::land_grid::LandGrid;

use crate::compile::Field;
use crate::edit::{PointSet, Session, VertexSet};

/// The world's landblocks and land cells: 255 landblocks a side, each 8 cells of 24 meters, with a
/// vertex at every cell corner. Every world's blocks and cells are these; a finer land cuts the
/// cells into more vertices ([`crate::land::world_grid`]).
pub const WORLD: WorldGrid = WorldGrid::DEFAULT;

/// The spacing of the land cell corners, in meters.
pub const GRID: f32 = WORLD.spacing();

/// The highest land cell corner on either axis: 255 landblocks of 8 cells.
pub const GRID_MAX: u32 = WORLD.last_point();

/// What a brush does to each vertex it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    /// Up the height table by this many entries.
    Raise(u8),
    /// Down the height table by this many entries.
    Lower(u8),
    /// To one height-table entry: the one given, or the center vertex's.
    Flatten(Option<u8>),
    /// To the entry nearest the mean of the vertex and its eight neighbors.
    Smooth,
    /// The terrain type, 0 to 31.
    Terrain(u16),
    /// The scene type, 0 to 31.
    Scene(u16),
    /// A road (any value but 0; a vertex on a road already keeps its own), or none (0).
    Road(u16),
    /// A kind of the world's scenery layer, by its number in the layer (1 the first), or none
    /// (0), at each point of the layer's lattice ([`scenery_dab`]).
    Scenery(u8),
}

impl Brush {
    /// Whether the brush sets a value at each vertex it covers (a terrain type, a scene type, a
    /// road) rather than moving the ground: the world editor centers it on a vertex and sizes it
    /// in whole vertices.
    #[must_use]
    pub const fn by_vertex(self) -> bool {
        matches!(self, Self::Terrain(_) | Self::Scene(_) | Self::Road(_))
    }
}

/// The radius brush `b` takes from `r` meters moved `steps` steps on land grid `grid`: whole
/// vertices, a step of one grid space, as the ground has a height, a terrain and a scene only at
/// its vertices. A brush that sets each vertex goes from none (the one vertex under it) to ten;
/// one that moves the ground, from one to ten.
#[must_use]
pub fn step_radius(grid: &LandGrid, b: Brush, r: f32, steps: i32) -> f32 {
    #[allow(clippy::cast_precision_loss)] // a few steps
    let steps = steps as f32;
    let g = grid.vertex_spacing();
    let least = if b.by_vertex() { 0.0 } else { g };
    ((r / g).round() * g + steps * g).clamp(least, 10.0 * g)
}

/// The radius a brush starts with when it is chosen over brush `from` at `r` meters: the road
/// brush starts at the one vertex under it, as a road is painted vertex by vertex; any other keeps
/// the radius it had, sized as it is sized ([`step_radius`]). Painting and erasing road are one
/// brush, so turning from one to the other keeps the radius too.
#[must_use]
pub fn chosen_radius(grid: &LandGrid, from: Brush, to: Brush, r: f32) -> f32 {
    if matches!(to, Brush::Road(_)) && !matches!(from, Brush::Road(_)) {
        0.0
    } else {
        step_radius(grid, to, r, 0)
    }
}

/// The radius the scenery brush takes from `r` meters moved `steps` steps over a layer of
/// lattice spacing `spacing`: whole points, from none (the one point under it) to ten.
#[must_use]
pub fn step_scenery_radius(spacing: f32, r: f32, steps: i32) -> f32 {
    #[allow(clippy::cast_precision_loss)] // a few steps
    let steps = steps as f32;
    ((r / spacing).round() * spacing + steps * spacing).clamp(0.0, 10.0 * spacing)
}

/// The point of the scenery layer `layer` nearest world meters `(x, y)`, counted from its origin
/// as [`PointSet`] counts them; `None` west or south of the layer.
#[must_use]
pub fn nearest_point(layer: &dereth_scenery::Layer, x: f32, y: f32) -> Option<(u32, u32)> {
    let h = &layer.head;
    let at = |v: f32, o: f32| {
        let p = ((v - o) / h.spacing).round();
        // LINT-OK: lattice points, a few hundred thousand at most.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        (p >= 0.0).then_some(p as u32)
    };
    Some((at(x, h.origin[0])?, at(y, h.origin[1])?))
}

/// World meters of scenery point `p` of `layer`.
#[must_use]
pub fn point_meters(layer: &dereth_scenery::Layer, p: (u32, u32)) -> (f32, f32) {
    let h = &layer.head;
    #[allow(clippy::cast_precision_loss)]
    (
        h.origin[0] + p.0 as f32 * h.spacing,
        h.origin[1] + p.1 as f32 * h.spacing,
    )
}

/// Every point of the scenery layer `layer` within `radius` meters of world meters `(x, y)`
/// (with radius 0, the nearest), nearest the center first, ties by lattice order.
#[must_use]
pub fn covered_points(
    layer: &dereth_scenery::Layer,
    x: f32,
    y: f32,
    radius: f32,
) -> Vec<(u32, u32)> {
    let Some(center) = nearest_point(layer, x, y) else {
        return Vec::new();
    };
    // LINT-OK: ten points at most.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let reach = (radius / layer.head.spacing).ceil().max(0.0) as i64 + 1;
    let mut out = Vec::new();
    for dx in -reach..=reach {
        for dy in -reach..=reach {
            let (Ok(px), Ok(py)) = (
                u32::try_from(i64::from(center.0) + dx),
                u32::try_from(i64::from(center.1) + dy),
            ) else {
                continue;
            };
            let (mx, my) = point_meters(layer, (px, py));
            let d = dereth_primitives::num::math::hypotf(mx - x, my - y);
            if (px, py) == center || d <= radius + 0.001 {
                out.push((d, (px, py)));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    out.into_iter().map(|(_, p)| p).collect()
}

/// The kind of scenery point `p` as `session`'s compiled world holds it: 0 for none.
#[must_use]
pub fn point_kind(session: &Session, layer: &dereth_scenery::Layer, p: (u32, u32)) -> u8 {
    let n = layer.head.squares;
    session
        .scenery_tile(p.0 / n, p.1 / n)
        .and_then(|t| {
            t.kinds
                .get(usize::try_from((p.0 % n) * n + p.1 % n).ok()?)
                .copied()
        })
        .unwrap_or(0)
}

/// What one dab of the scenery brush painting kind `kind` (its number in the layer, 0 for none)
/// at world meters `(x, y)` with radius `radius` sets: one entry for each covered point whose
/// kind it changes, and none for one it leaves as it is. Nothing in a world without a layer.
#[must_use]
pub fn scenery_dab(session: &Session, kind: u8, x: f32, y: f32, radius: f32) -> Vec<PointSet> {
    let Some(layer) = session.scenery_layer() else {
        return Vec::new();
    };
    let name = (kind != 0)
        .then(|| {
            layer
                .head
                .kinds
                .get(usize::from(kind) - 1)
                .map(|(n, _)| n.clone())
        })
        .flatten();
    if kind != 0 && name.is_none() {
        return Vec::new();
    }
    covered_points(&layer, x, y, radius)
        .into_iter()
        .filter(|p| point_kind(session, &layer, *p) != kind)
        .map(|(px, py)| PointSet {
            px,
            py,
            kind: name.clone(),
        })
        .collect()
}

/// The vertex of land grid `grid` nearest world meters `(x, y)`, in world meters.
#[must_use]
pub fn nearest_vertex(grid: &LandGrid, x: f32, y: f32) -> (f32, f32) {
    crate::land::world_grid(*grid).nearest_vertex(x, y)
}

/// Every vertex of land grid `grid` within `radius` meters of world meters `(x, y)`, nearest the
/// center first (ties by grid order).
#[must_use]
pub fn covered(grid: &LandGrid, x: f32, y: f32, radius: f32) -> Vec<(u32, u32)> {
    crate::land::world_grid(*grid).within(x, y, radius)
}

/// The height-table entry nearest `z` meters.
#[must_use]
pub fn nearest_height(table: &[f32], z: f32) -> u8 {
    let mut best = (f32::INFINITY, 0usize);
    for (i, h) in table.iter().enumerate().take(256) {
        let d = (h - z).abs();
        if d < best.0 {
            best = (d, i);
        }
    }
    u8::try_from(best.1).unwrap_or(u8::MAX)
}

/// What one dab of `brush` at world meters `(x, y)` with radius `radius` sets: one entry for each
/// covered vertex whose value it changes, and none for one it leaves as it is.
#[must_use]
pub fn dab(session: &Session, brush: Brush, x: f32, y: f32, radius: f32) -> Vec<VertexSet> {
    if matches!(brush, Brush::Scenery(_)) {
        // The scenery layer is painted by [`scenery_dab`].
        return Vec::new();
    }
    let table = session
        .region()
        .map(dereth_terrain::land::mesh::height_table);
    let points = covered(&session.grid(), x, y, radius);
    let center = points.first().copied();
    let mut out = Vec::new();
    for (gx, gy) in points {
        let Some(v) = session.vertex(gx, gy) else {
            continue;
        };
        let (field, now, new) = match brush {
            Brush::Raise(n) => (Field::Height, v.height, v.height.saturating_add(n)),
            Brush::Lower(n) => (Field::Height, v.height, v.height.saturating_sub(n)),
            Brush::Flatten(to) => {
                let Some(to) = to.or_else(|| {
                    center
                        .and_then(|(cx, cy)| session.vertex(cx, cy))
                        .map(|c| c.height)
                }) else {
                    continue;
                };
                (Field::Height, v.height, to)
            }
            Brush::Smooth => {
                let Some(table) = table.as_ref() else {
                    continue;
                };
                let mut sum = 0.0;
                let mut n = 0.0;
                for dx in -1i64..=1 {
                    for dy in -1i64..=1 {
                        let (Ok(nx), Ok(ny)) = (
                            u32::try_from(i64::from(gx) + dx),
                            u32::try_from(i64::from(gy) + dy),
                        ) else {
                            continue;
                        };
                        if let Some(w) = session.vertex(nx, ny) {
                            sum += w.z;
                            n += 1.0;
                        }
                    }
                }
                (Field::Height, v.height, nearest_height(table, sum / n))
            }
            Brush::Terrain(t) => {
                out.extend((v.terrain != t).then_some(VertexSet {
                    gx,
                    gy,
                    field: Field::Terrain,
                    value: t,
                }));
                continue;
            }
            Brush::Scene(s) => {
                out.extend((v.scene != s).then_some(VertexSet {
                    gx,
                    gy,
                    field: Field::Scene,
                    value: s,
                }));
                continue;
            }
            Brush::Road(r) => {
                let kept = r != 0 && v.road != 0;
                out.extend((!kept && v.road != r).then_some(VertexSet {
                    gx,
                    gy,
                    field: Field::Road,
                    value: r,
                }));
                continue;
            }
            Brush::Scenery(_) => continue,
        };
        if now != new {
            out.push(VertexSet {
                gx,
                gy,
                field,
                value: u16::from(new),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the reach of a terrain brush)
    use super::*;

    const D: LandGrid = LandGrid::DEFAULT;

    #[test]
    fn a_brush_covers_the_grid_points_within_its_radius_nearest_first() {
        // At a vertex, a radius just under the grid covers that vertex alone, and one just over
        // it its four nearest neighbors too.
        assert_eq!(covered(&D, 48.0, 48.0, 23.0), [(2, 2)]);
        assert_eq!(
            covered(&D, 48.0, 48.0, 25.0),
            [(2, 2), (1, 2), (2, 1), (2, 3), (3, 2)]
        );
        // Between four vertices, a radius over half a diagonal covers all four.
        assert_eq!(
            covered(&D, 12.0, 12.0, 17.0),
            [(0, 0), (0, 1), (1, 0), (1, 1)]
        );
        // Never off the world.
        assert!(covered(&D, 1.0, 1.0, 30.0)
            .iter()
            .all(|(x, y)| *x <= 1 && *y <= 1));
    }

    #[test]
    fn every_brush_is_sized_in_whole_vertices_and_one_that_sets_vertices_is_centered_on_one() {
        let road = Brush::Road(1);
        assert!(road.by_vertex() && Brush::Terrain(3).by_vertex() && Brush::Scene(0).by_vertex());
        assert!(!Brush::Raise(1).by_vertex() && !Brush::Smooth.by_vertex());
        // From a height brush's 30 meters, the nearest whole vertex; then a vertex a step, down
        // to the one vertex under it and up to ten.
        assert_eq!(step_radius(&D, road, 30.0, 0), 24.0);
        assert_eq!(step_radius(&D, road, 24.0, 1), 48.0);
        assert_eq!(step_radius(&D, road, 24.0, -1), 0.0);
        assert_eq!(step_radius(&D, road, 0.0, -1), 0.0);
        assert_eq!(step_radius(&D, road, 240.0, 1), 240.0);
        assert_eq!(
            covered(&D, 48.0, 48.0, step_radius(&D, road, 0.0, 0)),
            [(2, 2)]
        );
        // A height brush too, from one vertex.
        assert_eq!(step_radius(&D, Brush::Raise(1), 0.0, 0), 24.0);
        assert_eq!(step_radius(&D, Brush::Raise(1), 30.0, 1), 48.0);
        assert_eq!(step_radius(&D, Brush::Smooth, 24.0, -1), 24.0);
        // The vertex nearest a point, never off the world.
        assert_eq!(nearest_vertex(&D, 35.0, 37.0), (24.0, 48.0));
        assert_eq!(nearest_vertex(&D, -5.0, 1e6), (0.0, 2040.0 * GRID));
    }

    #[test]
    fn the_road_brush_starts_at_one_vertex_and_keeps_its_size_between_painting_and_erasing() {
        for from in [Brush::Raise(1), Brush::Terrain(3), Brush::Smooth] {
            let r = chosen_radius(&D, from, Brush::Road(1), 48.0);
            assert_eq!(covered(&D, 48.0, 48.0, r), [(2, 2)], "{from:?}");
        }
        assert_eq!(
            chosen_radius(&D, Brush::Road(1), Brush::Road(0), 48.0),
            48.0
        );
        assert_eq!(
            chosen_radius(&D, Brush::Road(0), Brush::Road(1), 24.0),
            24.0
        );
        // Another brush keeps the size it had, in its own steps.
        assert_eq!(
            chosen_radius(&D, Brush::Raise(1), Brush::Terrain(2), 30.0),
            24.0
        );
        assert_eq!(
            chosen_radius(&D, Brush::Road(1), Brush::Raise(1), 0.0),
            24.0
        );
    }

    #[test]
    fn on_a_finer_land_a_brush_covers_its_vertices_and_steps_in_its_spacing() {
        let fine = crate::land::grid_of_steps(3);
        // 8 meters apart: a vertex between two of the files' corners, and its four neighbors.
        assert_eq!(covered(&fine, 16.0, 16.0, 7.0), [(2, 2)]);
        assert_eq!(
            covered(&fine, 16.0, 16.0, 9.0),
            [(2, 2), (1, 2), (2, 1), (2, 3), (3, 2)]
        );
        assert_eq!(nearest_vertex(&fine, 13.0, 3.0), (16.0, 0.0));
        assert_eq!(step_radius(&fine, Brush::Raise(1), 30.0, 1), 40.0);
        assert_eq!(step_radius(&fine, Brush::Raise(1), 0.0, 0), 8.0);
        assert_eq!(step_radius(&fine, Brush::Road(1), 500.0, 0), 80.0);
        // The world's far edge is three times as many vertices away.
        assert_eq!(nearest_vertex(&fine, 1e6, 0.0), (2040.0 * GRID, 0.0));
        assert_eq!(covered(&fine, 2040.0 * GRID, 0.0, 1.0), [(3 * 2040, 0)]);
    }

    #[test]
    fn a_height_settles_on_the_nearest_entry_of_the_table() {
        let table = [0.0, 2.0, 4.0, 8.0];
        assert_eq!(nearest_height(&table, 2.9), 1);
        assert_eq!(nearest_height(&table, 3.1), 2);
        assert_eq!(nearest_height(&table, 100.0), 3);
    }
}
