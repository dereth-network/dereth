//! AC2's roads on the converted grid: which converted vertices carry a road, and AC2's road
//! masks as AC1's road alpha maps.
//!
//! AC2 draws a road from its vertices' road values on its 10 m squares, each square laying the
//! road through a mask for the corners that carry one: along a side, a diagonal or round a corner,
//! the road reaching about a third of the square in from them (a road along a line of vertices is
//! some 6.4 m wide). AC1 draws the same way on its own squares, with its own masks.
//!
//! **The vertices** ([`RoadGrid`]). AC2 joins its road vertices side by side, or across a square
//! whose other two corners carry none. Each chain of joined vertices, from a junction or an end to
//! the next, is cut into straight runs, as long as some line holds every vertex of a run in a strip
//! less than a square wide; and each run is laid on the converted grid as an even line between the
//! converted vertices nearest its ends, a step along each vertex and across where the line has
//! gone half a vertex. AC2's 10 m and the converted 8 m grids meet only every 40 m, so laying each
//! AC2 vertex on its own nearest converted vertex would put a kink in a road every 40 m and break
//! a steady slope into uneven steps; laid as lines, a road is the straightest the converted grid
//! allows, one vertex wide where AC2's is, and unbroken. A road vertex joined to none lands on its
//! nearest converted vertex, and an AC2 square that is road at all four corners covers every
//! converted vertex from its south-west corner's to its north-east corner's. Where roads meet, a
//! converted vertex takes the road of the AC2 road vertex nearest it.
//!
//! **The masks** ([`Masks`]): AC2's own, turned to each AC1 map's corners and stretched by AC2's
//! square over the converted one, so the road reaches as many meters into an 8 m square as AC2's
//! reaches into its 10 m one.

use crate::ac2_world::ground::Ac2Ground;

/// The converted vertex (its index along one axis, `step` meters apart) nearest a point `m` meters
/// along that axis; the lower of the two on a tie.
#[must_use]
pub fn snap(m: f64, step: f64) -> i64 {
    // LINT-OK: world coordinates, a few thousand vertices.
    #[allow(clippy::cast_possible_truncation)]
    let j = (m / step - 0.5).ceil() as i64;
    j
}

/// The road value of AC2 vertex `(i, k)` (world-wide indices), 0 off the world or where there is
/// none.
fn road_of(g: &Ac2Ground, i: i64, k: i64) -> u8 {
    let side = i64::try_from(g.side()).unwrap_or(0);
    if !(0..side).contains(&i) || !(0..side).contains(&k) {
        return 0;
    }
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let v = (i * side + k) as usize;
    g.road[v]
}

/// The roads laid on the converted grid: each converted vertex's road, 0 for none (see the
/// module's notes).
#[derive(Debug, Clone)]
pub struct RoadGrid {
    /// Converted vertices along each side.
    side: i64,
    /// Each road vertex's road and its squared distance to the AC2 road vertex it came from: the
    /// nearest wins where roads meet.
    road: std::collections::HashMap<(i64, i64), (f64, u8)>,
}

impl RoadGrid {
    /// AC2's roads laid on a grid of `side` converted vertices a side, `step` meters apart.
    #[must_use]
    pub fn lay(g: &Ac2Ground, step: f64, side: usize) -> Self {
        let mut grid = Self {
            side: i64::try_from(side).unwrap_or(i64::MAX),
            road: std::collections::HashMap::new(),
        };
        let l = g.square_len;
        #[allow(clippy::cast_precision_loss)]
        let at = |i: i64| i as f64 * l;
        let n = i64::try_from(g.side()).unwrap_or(0);
        let road = |(i, k): (i64, i64)| road_of(g, i, k) != 0;
        let joined = joins(g);
        let snap_of = |(i, k): (i64, i64)| (snap(at(i), step), snap(at(k), step));
        let mark = |grid: &mut Self, (jx, jy): (i64, i64), from: (i64, i64)| {
            if !(0..grid.side).contains(&jx) || !(0..grid.side).contains(&jy) {
                return;
            }
            #[allow(clippy::cast_precision_loss)]
            let d =
                (at(from.0) - jx as f64 * step).powi(2) + (at(from.1) - jy as f64 * step).powi(2);
            let cell = grid.road.entry((jx, jy)).or_insert((f64::INFINITY, 0));
            if d < cell.0 {
                *cell = (d, road_of(g, from.0, from.1));
            }
        };
        // A road vertex AC2 joins to none lands on its nearest converted vertex.
        for i in 0..n {
            for k in 0..n {
                if road((i, k)) && !joined.contains_key(&(i, k)) {
                    mark(&mut grid, snap_of((i, k)), (i, k));
                }
            }
        }
        // Each chain of joined vertices, in straight runs, each laid as an even line between its
        // ends' converted vertices.
        for chain in chains(&joined) {
            for run in straight_runs(&chain) {
                let (a, b) = (snap_of(run[0]), snap_of(run[run.len() - 1]));
                for p in line(a, b) {
                    // The run's vertex nearest the converted vertex gives it its road.
                    #[allow(clippy::cast_precision_loss)]
                    let from = run
                        .iter()
                        .copied()
                        .min_by(|u, v| {
                            let d = |w: &(i64, i64)| {
                                (at(w.0) - p.0 as f64 * step).powi(2)
                                    + (at(w.1) - p.1 as f64 * step).powi(2)
                            };
                            d(u).total_cmp(&d(v))
                        })
                        .unwrap_or(run[0]);
                    mark(&mut grid, p, from);
                }
            }
        }
        // A square that is road at all four corners covers what lies between its corners'
        // converted vertices, each taking its nearest corner's road.
        for i in 0..n {
            for k in 0..n {
                let corners = [(i, k), (i + 1, k), (i + 1, k + 1), (i, k + 1)];
                if !corners.into_iter().all(road) {
                    continue;
                }
                let ((x0, y0), (x1, y1)) = (snap_of((i, k)), snap_of((i + 1, k + 1)));
                for jx in x0..=x1 {
                    for jy in y0..=y1 {
                        #[allow(clippy::cast_precision_loss)]
                        let near = corners
                            .into_iter()
                            .min_by(|u, v| {
                                let d = |w: &(i64, i64)| {
                                    (at(w.0) - jx as f64 * step).powi(2)
                                        + (at(w.1) - jy as f64 * step).powi(2)
                                };
                                d(u).total_cmp(&d(v))
                            })
                            .unwrap_or((i, k));
                        mark(&mut grid, (jx, jy), near);
                    }
                }
            }
        }
        grid
    }

    /// The road converted vertex `(jx, jy)` carries, 0 for none or off the grid.
    #[must_use]
    pub fn at(&self, jx: i64, jy: i64) -> u8 {
        self.road.get(&(jx, jy)).map_or(0, |r| r.1)
    }
}

/// The vertices AC2 joins each road vertex to: those side by side with it, and those across a
/// square whose other two corners carry none.
fn joins(g: &Ac2Ground) -> Joined {
    let n = i64::try_from(g.side()).unwrap_or(0);
    let road = |(i, k): (i64, i64)| road_of(g, i, k) != 0;
    let mut joined = Joined::new();
    let mut join = |a: (i64, i64), b: (i64, i64)| {
        joined.entry(a).or_default().push(b);
        joined.entry(b).or_default().push(a);
    };
    for i in 0..n {
        for k in 0..n {
            let sw = (i, k);
            if !road(sw) {
                continue;
            }
            let (se, ne, nw) = ((i + 1, k), (i + 1, k + 1), (i, k + 1));
            for b in [se, nw] {
                if road(b) {
                    join(sw, b);
                }
            }
            if road(ne) && !road(se) && !road(nw) {
                join(sw, ne);
            }
        }
    }
    for i in 0..n {
        for k in 0..n {
            let (se, nw, sw, ne) = ((i + 1, k), (i, k + 1), (i, k), (i + 1, k + 1));
            if road(se) && road(nw) && !road(sw) && !road(ne) {
                join(se, nw);
            }
        }
    }
    joined
}

/// Each joined road vertex and those it is joined to.
type Joined = std::collections::BTreeMap<(i64, i64), Vec<(i64, i64)>>;

/// The chains of joined vertices: each from a vertex not joined to exactly two others to the next,
/// through vertices that are; then each loop of vertices all joined to two.
fn chains(
    joined: &std::collections::BTreeMap<(i64, i64), Vec<(i64, i64)>>,
) -> Vec<Vec<(i64, i64)>> {
    let mut walked: std::collections::BTreeSet<((i64, i64), (i64, i64))> =
        std::collections::BTreeSet::new();
    let edge = |a: (i64, i64), b: (i64, i64)| if a < b { (a, b) } else { (b, a) };
    let mut out = Vec::new();
    let walk = |from: (i64, i64), next: (i64, i64), walked: &mut std::collections::BTreeSet<_>| {
        let mut chain = vec![from];
        let (mut prev, mut here) = (from, next);
        walked.insert(edge(prev, here));
        loop {
            chain.push(here);
            let on = &joined[&here];
            if on.len() != 2 || here == from {
                break;
            }
            let Some(&n) = on
                .iter()
                .find(|&&n| n != prev && !walked.contains(&edge(here, n)))
            else {
                break;
            };
            walked.insert(edge(here, n));
            (prev, here) = (here, n);
        }
        chain
    };
    for (&v, on) in joined {
        if on.len() != 2 {
            for &n in on {
                if !walked.contains(&edge(v, n)) {
                    out.push(walk(v, n, &mut walked));
                }
            }
        }
    }
    for (&v, on) in joined {
        for &n in on {
            if !walked.contains(&edge(v, n)) {
                out.push(walk(v, n, &mut walked));
            }
        }
    }
    out
}

/// One coordinate of a vertex.
type Axis = fn((i64, i64)) -> i64;

/// A chain cut into straight runs, each sharing its last vertex with the next's first: as long as
/// the run goes on along its main direction and some line holds every vertex of it in a strip less
/// than a square wide (measured across that direction, as a line drawn on AC2's grid rounds), the
/// run goes on.
fn straight_runs(chain: &[(i64, i64)]) -> Vec<&[(i64, i64)]> {
    let straight = |run: &[(i64, i64)]| {
        let (a, b) = (run[0], run[run.len() - 1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        // Along the main axis, the other across it.
        let (along, across): (Axis, Axis) = if dx.abs() >= dy.abs() {
            (|p| p.0, |p| p.1)
        } else {
            (|p| p.1, |p| p.0)
        };
        let da = along(b) - along(a);
        if da == 0 {
            return run.len() <= 2;
        }
        let mut last = along(a);
        let forward = run.iter().all(|&p| {
            let on = (along(p) - last) * da.signum() >= 0;
            last = along(p);
            on
        });
        // The strip's width across lines of slope `k`, which is convex in `k`: its least over the
        // slopes a run along its main direction can take, by a search of thirds.
        #[allow(clippy::cast_precision_loss)]
        let width = |k: f64| {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for &p in run {
                let off = (across(p) - across(a)) as f64 - k * (along(p) - along(a)) as f64;
                (lo, hi) = (lo.min(off), hi.max(off));
            }
            hi - lo
        };
        let (mut k0, mut k1) = (-1.0f64, 1.0f64);
        for _ in 0..60 {
            let (m0, m1) = (k0 + (k1 - k0) / 3.0, k1 - (k1 - k0) / 3.0);
            if width(m0) <= width(m1) {
                k1 = m1;
            } else {
                k0 = m0;
            }
        }
        forward && width((k0 + k1) / 2.0) < 1.0 - 1e-9
    };
    let mut out = Vec::new();
    let mut start = 0;
    while start + 1 < chain.len() {
        let mut end = start + 1;
        while end + 1 < chain.len() && straight(&chain[start..=end + 1]) {
            end += 1;
        }
        // A run straight along one direction but for a single step another way is AC2's own
        // jog, or a turn at its end: laid as one line, it would lean across it all along. It is
        // cut at that step, which then starts the next run.
        let run = &chain[start..=end];
        let steps: Vec<(i64, i64)> = run
            .windows(2)
            .map(|w| (w[1].0 - w[0].0, w[1].1 - w[0].1))
            .collect();
        if steps.len() > TURN_AFTER {
            let most = steps
                .iter()
                .max_by_key(|s| steps.iter().filter(|t| t == s).count())
                .copied()
                .unwrap_or(steps[0]);
            let other: Vec<usize> = (0..steps.len()).filter(|&k| steps[k] != most).collect();
            let last = steps.len() - 1;
            // A turn at either end, the steps beside it straight.
            let turns_first =
                other.first() == Some(&0) && other.get(1).is_none_or(|&k| k > TURN_AFTER);
            let turns_last = other.last() == Some(&last)
                && other.len() >= 2
                && other[other.len() - 2] < last - TURN_AFTER;
            if turns_first {
                out.push(&chain[start..=start + 1]);
                start += 1;
                continue;
            }
            if turns_last {
                end -= 1;
            } else if let [k] = other[..] {
                end = start + k;
            }
        }
        out.push(&chain[start..=end]);
        start = end;
    }
    out
}

/// The steps past which a run that goes another way at a single step is cut there.
const TURN_AFTER: usize = 3;

/// The converted vertices of an even line from `a` to `b`, both included: a step along the main
/// axis each, and across it where the line has gone half a vertex or more, so each touches the
/// next, corner to corner at most.
fn line(a: (i64, i64), b: (i64, i64)) -> Vec<(i64, i64)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.abs().max(dy.abs());
    if n == 0 {
        return vec![a];
    }
    // `d * t / n` rounded, a half up.
    let r = |d: i64, t: i64| (2 * d * t + n).div_euclid(2 * n);
    (0..=n).map(|t| (a.0 + r(dx, t), a.1 + r(dy, t))).collect()
}

/// The shapes AC1's road alpha maps take, by the corners a map's code names (bit 1 south-west,
/// 2 south-east, 4 north-east, 8 north-west).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// One corner.
    Corner,
    /// Two corners on one side.
    Side,
    /// Two opposite corners.
    Diagonal,
}

/// The corners' places in a road alpha map, as AC1's own maps lay them (`u` east, `v` south, each
/// 0 to 1): south-west, south-east, north-east, north-west.
const CORNERS: [(f64, f64); 4] = [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)];

/// The shape a road code draws and its corners' places; `None` for a code of no one shape.
#[must_use]
pub fn shape_of(code: u32) -> Option<(Shape, Vec<(f64, f64)>)> {
    let corners: Vec<(f64, f64)> = (0..4)
        .filter(|b| code & (1 << b) != 0)
        .map(|b| CORNERS[b])
        .collect();
    match corners.as_slice() {
        [_] => Some((Shape::Corner, corners)),
        [a, b] if a.0 == b.0 || a.1 == b.1 => Some((Shape::Side, corners)),
        [_, _] => Some((Shape::Diagonal, corners)),
        _ => None,
    }
}

/// One of AC2's road masks: its texels' road share (0 to 1), rows from the top, as AC2 lays it in
/// its own picture: a side's road along the top, a corner's at the top left, and a diagonal's from
/// the bottom left to the top right.
pub struct Mask<'a> {
    pub width: usize,
    pub height: usize,
    pub share: &'a [f32],
}

impl Mask<'_> {
    /// The road share at `(u, v)` (0 to 1 across and down), bilinear between texel centers and
    /// clamped at the edges.
    #[must_use]
    pub fn at(&self, u: f64, v: f64) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let (w, h) = (self.width as f64, self.height as f64);
        let (fx, fy) = (
            (u * w - 0.5).clamp(0.0, w - 1.0),
            (v * h - 0.5).clamp(0.0, h - 1.0),
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        #[allow(clippy::cast_precision_loss)]
        let (tx, ty) = (fx - x0 as f64, fy - y0 as f64);
        let s = |x: usize, y: usize| f64::from(self.share[y * self.width + x]);
        let top = s(x0, y0) * (1.0 - tx) + s(x1, y0) * tx;
        let bottom = s(x0, y1) * (1.0 - tx) + s(x1, y1) * tx;
        top * (1.0 - ty) + bottom * ty
    }
}

/// AC2's masks for the three shapes.
pub struct Masks<'a> {
    pub corner: Mask<'a>,
    pub side: Mask<'a>,
    pub diagonal: Mask<'a>,
}

/// The road share at `(u, v)` of an AC1 road alpha map of shape `shape` at `corners` (from
/// [`shape_of`]), drawn from AC2's mask of that shape with its depth stretched by `stretch` (AC2's
/// square over the converted one): what lies `d` of the way in from the road's corners or side
/// takes AC2's share `d / stretch` of the way in.
#[must_use]
pub fn share_at(
    m: &Masks<'_>,
    shape: Shape,
    corners: &[(f64, f64)],
    stretch: f64,
    u: f64,
    v: f64,
) -> f64 {
    match shape {
        Shape::Corner => {
            let (cu, cv) = corners[0];
            m.corner
                .at((u - cu).abs() / stretch, (v - cv).abs() / stretch)
        }
        Shape::Side => {
            let (a, b) = (corners[0], corners[1]);
            // Depth in from the side, and the way along it from its first corner.
            let (depth, along) = if a.0 == b.0 {
                ((u - a.0).abs(), (v - a.1).abs())
            } else {
                ((v - a.1).abs(), (u - a.0).abs())
            };
            m.side.at(along, depth / stretch)
        }
        Shape::Diagonal => {
            // From the first corner towards the other, and across that line.
            let (a, b) = (corners[0], corners[1]);
            let (du, dv) = (b.0 - a.0, b.1 - a.1);
            let (pu, pv) = (u - a.0, v - a.1);
            let along = (pu * du + pv * dv) / 2.0;
            let across = (pu * dv - pv * du) / 2.0 / stretch;
            // AC2's own diagonal runs from (0, 1) to (1, 0): along it `(t, 1 - t)`, and across
            // it `(s, s)`.
            m.diagonal.at(along + across, 1.0 - along + across)
        }
    }
}

/// An AC1 road alpha map `size` texels a side for road code `code`, as AC1's alpha maps hold
/// it (one byte a texel, rows from the top, 0 where the road is laid and 255 where the ground
/// beneath stays); `None` for a code of no one shape.
#[must_use]
pub fn alpha_map(m: &Masks<'_>, code: u32, stretch: f64, size: usize) -> Option<Vec<u8>> {
    let (shape, corners) = shape_of(code)?;
    #[allow(clippy::cast_precision_loss)]
    let n = size as f64;
    let mut out = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            #[allow(clippy::cast_precision_loss)]
            let (u, v) = ((x as f64 + 0.5) / n, (y as f64 + 0.5) / n);
            let s = share_at(m, shape, &corners, stretch, u, v).clamp(0.0, 1.0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            out.push(((1.0 - s) * 255.0).round() as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the AC2 world's roads)
    use super::*;

    fn cut_all(_: i32, _: i32) -> bool {
        true
    }

    /// AC2 ground of 10 m squares, `n` a side in one block, with roads at `roads` (vertex indices).
    fn ground(n: usize, roads: &[(usize, usize)]) -> Ac2Ground {
        let mut g = Ac2Ground::new(1, n, 10.0, cut_all);
        let v = (n + 1) * (n + 1);
        let mut road = vec![0u8; v];
        for &(i, k) in roads {
            road[i * (n + 1) + k] = 1;
        }
        g.put_block(0, 0, &vec![100.0; v], &vec![1; v], &vec![0; v], &road);
        g
    }

    /// The converted vertices (8 m apart) carrying a road, over `side` of them each way.
    fn converted(g: &Ac2Ground, side: i64) -> Vec<(i64, i64)> {
        let roads = RoadGrid::lay(g, 8.0, usize::try_from(side).unwrap());
        let mut out = Vec::new();
        for jx in 0..side {
            for jy in 0..side {
                if roads.at(jx, jy) != 0 {
                    out.push((jx, jy));
                }
            }
        }
        out
    }

    #[test]
    fn a_point_snaps_to_the_nearest_vertex_and_the_lower_on_a_tie() {
        assert_eq!(snap(0.0, 8.0), 0);
        assert_eq!(snap(10.0, 8.0), 1);
        assert_eq!(snap(20.0, 8.0), 2);
        assert_eq!(snap(30.0, 8.0), 4);
        assert_eq!(snap(40.0, 8.0), 5);
        assert_eq!(snap(60.0, 8.0), 7);
        assert_eq!(snap(-4.0, 8.0), -1);
    }

    /// A road along a line of AC2 vertices is one converted vertex wide wherever the line lies
    /// (the line at 20 m too, halfway between two converted vertices), and unbroken along it.
    #[test]
    fn a_road_one_vertex_wide_stays_one_vertex_wide_and_unbroken() {
        for line in 0..=4usize {
            let roads: Vec<_> = (0..=8).map(|k| (line, k)).collect();
            let g = ground(8, &roads);
            let got = converted(&g, 11);
            let columns: std::collections::BTreeSet<i64> = got.iter().map(|p| p.0).collect();
            assert_eq!(columns.len(), 1, "line {line}: {got:?}");
            let col = *columns.iter().next().unwrap();
            assert!(
                (col as f64 * 8.0 - line as f64 * 10.0).abs() <= 4.0,
                "line {line} at column {col}"
            );
            assert_eq!(
                got.iter().map(|p| p.1).collect::<Vec<_>>(),
                (0..=10).collect::<Vec<_>>(),
                "line {line}"
            );
        }
    }

    /// A diagonal road, and one that steps one way then the other, stay one vertex wide and
    /// unbroken, each converted road vertex touching the next, corner to corner at most, and
    /// within a vertex of every AC2 road vertex's own.
    #[test]
    fn a_winding_road_stays_unbroken_and_one_vertex_wide() {
        let diagonal: Vec<_> = (0..=8).map(|k| (k, k)).collect();
        let knight: Vec<_> = (0..=8).map(|k| (k / 2 + 2, k)).collect();
        for path in [diagonal, knight] {
            let g = ground(8, &path);
            let got = converted(&g, 11);
            // The road stays by AC2's: a road vertex within one of each AC2 vertex's own.
            for &(i, k) in &path {
                let own = (snap(i as f64 * 10.0, 8.0), snap(k as f64 * 10.0, 8.0));
                assert!(
                    got.iter()
                        .any(|p| (p.0 - own.0).abs() <= 1 && (p.1 - own.1).abs() <= 1),
                    "{path:?}"
                );
            }
            // Unbroken: every road vertex reached from the first through touching ones.
            let mut seen = vec![got[0]];
            let mut k = 0;
            while k < seen.len() {
                let (x, y) = seen[k];
                for &p in &got {
                    if (p.0 - x).abs() <= 1 && (p.1 - y).abs() <= 1 && !seen.contains(&p) {
                        seen.push(p);
                    }
                }
                k += 1;
            }
            assert_eq!(seen.len(), got.len(), "{got:?}");
            // One vertex wide: no converted square is road at all four corners.
            for &(x, y) in &got {
                let square = [(x + 1, y), (x, y + 1), (x + 1, y + 1)];
                assert!(!square.iter().all(|p| got.contains(p)), "{got:?}");
            }
        }
        // The straight diagonal is one vertex a row.
        let g = ground(8, &(0..=8).map(|k| (k, k)).collect::<Vec<_>>());
        assert_eq!(
            converted(&g, 11),
            (0..=10).map(|k| (k, k)).collect::<Vec<_>>()
        );
    }

    /// A square that is road at all four corners covers every converted vertex between its
    /// corners'; a lone road vertex is one converted vertex.
    #[test]
    fn a_square_of_road_is_covered_and_a_lone_road_vertex_is_one_vertex() {
        let g = ground(4, &[(1, 1), (2, 1), (1, 2), (2, 2)]);
        assert_eq!(converted(&g, 7), vec![(1, 1), (1, 2), (2, 1), (2, 2)]);
        let g = ground(4, &[(1, 1), (2, 1), (1, 2), (2, 2), (3, 1), (3, 2)]);
        // From 10 m to 30 m: converted 1 to 4.
        assert_eq!(converted(&g, 7).len(), 8);
        let g = ground(4, &[(3, 3)]);
        assert_eq!(converted(&g, 7), vec![(4, 4)]);
    }

    /// The converted road vertices, by column (`x`), each column's rows.
    fn by_column(got: &[(i64, i64)]) -> std::collections::BTreeMap<i64, Vec<i64>> {
        let mut out: std::collections::BTreeMap<i64, Vec<i64>> = std::collections::BTreeMap::new();
        for &(x, y) in got {
            out.entry(x).or_default().push(y);
        }
        out
    }

    /// **A straight road with one jog keeps it where AC2 has it**: AC2's road straight north, a
    /// step to the east, and straight north again is two straight converted roads joined at the
    /// jog, not one line leaning across the whole of it; and a road that turns at its end goes
    /// straight up to the turn.
    #[test]
    fn a_straight_road_with_one_jog_keeps_it_where_ac2_has_it() {
        let jog: Vec<_> = (0..=20usize)
            .map(|k| (if k <= 10 { 4 } else { 5 }, k))
            .collect();
        let got = converted(&ground(20, &jog), 30);
        let (below, above) = (snap(100.0, 8.0), snap(110.0, 8.0));
        for &(x, y) in &got {
            if y <= below {
                assert_eq!(x, snap(40.0, 8.0), "below the jog: {got:?}");
            } else if y >= above {
                assert_eq!(x, snap(50.0, 8.0), "above the jog: {got:?}");
            }
        }
        let turn: Vec<_> = (0..=10usize).map(|k| (4, k)).chain([(5, 11)]).collect();
        let got = converted(&ground(20, &turn), 30);
        for &(x, y) in &got {
            if y <= snap(100.0, 8.0) {
                assert_eq!(x, snap(40.0, 8.0), "up to the turn: {got:?}");
            }
        }
    }

    /// **A road at a steady slope is an even staircase**: AC2's road one square up for every two
    /// along, over a block, is one converted vertex in every column it crosses, and its steps up
    /// come at even intervals, every run along as long as every other or one apart, and the road
    /// never more than half a vertex from the straight line between its ends, so the 10 m and
    /// 8 m grids' meeting every 40 m leaves no wobble on it. A diagonal is a diagonal.
    #[test]
    fn a_road_at_a_steady_slope_is_an_even_staircase() {
        for (rise, len) in [(1, 2), (1, 3), (2, 3), (1, 1)] {
            let path: Vec<_> = (0..=30usize).map(|i| (i, i * rise / len)).collect();
            let g = ground(30, &path);
            let got = converted(&g, 40);
            let columns = by_column(&got);
            assert!(
                columns.values().all(|rows| rows.len() == 1),
                "{rise}/{len}: one road vertex a column: {columns:?}"
            );
            let rows: Vec<i64> = columns.values().map(|r| r[0]).collect();
            let mut runs = Vec::new();
            let mut run = 1;
            for w in rows.windows(2) {
                if w[1] == w[0] {
                    run += 1;
                } else {
                    runs.push(run);
                    run = 1;
                }
            }
            // The first and last runs end where the road does.
            let inner = &runs[1..runs.len().saturating_sub(1).max(1)];
            let (lo, hi) = (
                inner.iter().min().copied().unwrap_or(1),
                inner.iter().max().copied().unwrap_or(1),
            );
            assert!(hi - lo <= 1, "{rise}/{len}: runs along {runs:?}");
            let ((x0, y0), (x1, y1)) = (
                (*columns.keys().next().unwrap(), rows[0]),
                (*columns.keys().last().unwrap(), rows[rows.len() - 1]),
            );
            for (&x, r) in &columns {
                #[allow(clippy::cast_precision_loss)]
                let on = y0 as f64 + (x - x0) as f64 * (y1 - y0) as f64 / (x1 - x0) as f64;
                #[allow(clippy::cast_precision_loss)]
                let off = (r[0] as f64 - on).abs();
                assert!(off <= 0.5, "{rise}/{len}: column {x} is {off} off the line");
            }
        }
    }

    /// Two road vertices across a square whose other corners are road too are not joined across
    /// it: the road goes round by the third corner, as AC2 draws it.
    #[test]
    fn a_diagonal_is_joined_only_where_the_square_has_no_third_road_corner() {
        let g = ground(4, &[(2, 2), (3, 3)]);
        assert_eq!(converted(&g, 7), vec![(2, 2), (3, 3), (4, 4)]);
        let g = ground(4, &[(2, 2), (3, 3), (3, 2)]);
        assert!(
            !converted(&g, 7).contains(&(3, 3)),
            "{:?}",
            converted(&g, 7)
        );
    }

    #[test]
    fn a_codes_corners_give_its_shape() {
        assert_eq!(shape_of(8).map(|s| s.0), Some(Shape::Corner));
        assert_eq!(shape_of(9).map(|s| s.0), Some(Shape::Side));
        assert_eq!(shape_of(6).map(|s| s.0), Some(Shape::Side));
        assert_eq!(shape_of(10).map(|s| s.0), Some(Shape::Diagonal));
        assert_eq!(shape_of(5).map(|s| s.0), Some(Shape::Diagonal));
        assert!(shape_of(7).is_none() && shape_of(0).is_none() && shape_of(15).is_none());
    }

    /// AC2-like masks: a side's road the top `depth` of it, a corner's within `depth` of the top
    /// left, a diagonal's within `depth` across of the line from the bottom left to the top right.
    fn masks(n: usize, depth: f64) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let cell = |f: &dyn Fn(f64, f64) -> bool| -> Vec<f32> {
            let mut out = Vec::new();
            for y in 0..n {
                for x in 0..n {
                    let (u, v) = ((x as f64 + 0.5) / n as f64, (y as f64 + 0.5) / n as f64);
                    out.push(if f(u, v) { 1.0 } else { 0.0 });
                }
            }
            out
        };
        (
            cell(&|_, v| v < depth),
            cell(&|u, v| (u * u + v * v).sqrt() < depth),
            cell(&|u, v| (u - (1.0 - v)).abs() / 2.0 < depth / 2.0),
        )
    }

    /// Each AC1 map lays the road at its own corners, and as far in as AC2's reaches into its own
    /// square, stretched: a side's road a third of the way into AC2's square reaches 1.25 thirds
    /// into the map at a stretch of 1.25.
    #[test]
    fn each_map_lays_the_road_at_its_corners_stretched_by_the_squares() {
        let (side, corner, diagonal) = masks(128, 0.3);
        let m = Masks {
            corner: Mask {
                width: 128,
                height: 128,
                share: &corner,
            },
            side: Mask {
                width: 128,
                height: 128,
                share: &side,
            },
            diagonal: Mask {
                width: 128,
                height: 128,
                share: &diagonal,
            },
        };
        let size = 200;
        let road = |a: &[u8], u: f64, v: f64| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let (x, y) = ((u * size as f64) as usize, (v * size as f64) as usize);
            a[y * size + x] < 128
        };
        // West side (south-west and north-west): the road 0.375 in from the left.
        let west = alpha_map(&m, 9, 1.25, size).unwrap();
        assert!(
            road(&west, 0.36, 0.5)
                && !road(&west, 0.39, 0.5)
                && road(&west, 0.1, 0.02)
                && road(&west, 0.1, 0.98)
        );
        // East side.
        let east = alpha_map(&m, 6, 1.25, size).unwrap();
        assert!(road(&east, 0.64, 0.5) && !road(&east, 0.61, 0.5));
        // North-west corner.
        let nw = alpha_map(&m, 8, 1.25, size).unwrap();
        assert!(road(&nw, 0.25, 0.25) && !road(&nw, 0.28, 0.28) && !road(&nw, 0.9, 0.9));
        // The diagonal from south-east to north-west: on it, and off it to either side.
        let d = alpha_map(&m, 10, 1.25, size).unwrap();
        assert!(road(&d, 0.5, 0.5) && road(&d, 0.1, 0.1) && road(&d, 0.9, 0.9));
        assert!(road(&d, 0.6, 0.4) && !road(&d, 0.9, 0.1) && !road(&d, 0.1, 0.9));
        // The other diagonal.
        let d = alpha_map(&m, 5, 1.25, size).unwrap();
        assert!(
            road(&d, 0.1, 0.9) && road(&d, 0.9, 0.1) && !road(&d, 0.1, 0.1) && !road(&d, 0.9, 0.9)
        );
    }
}
