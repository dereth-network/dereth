//! The water as the drawn ground lays it: where the world's water lies and the level it lies at,
//! worked out once from the landscape vertices, a value pair a vertex; the bed lowered under it;
//! and the floor the land beside it keeps. The presentation's shaders do the same arithmetic over
//! the same values, so what stands in the water or on its banks is drawn where the ground is.
//!
//! - **How far inside the water**, meters: a water vertex lies as far inside it as the nearest
//!   vertex that is not water lies from it, less half a cell; a vertex that is not water lies
//!   outside it by as far as the nearest water vertex, less half a cell. So the water's edge runs
//!   halfway between a water vertex and the land beside it, where retail's blend between their
//!   pictures is even, and the edge is rounded about lone water vertices as the distance is.
//!   Between the vertices the distance is drawn smoothly through them, and the edge is broken by
//!   a little noise, so it neither runs straight along the cells nor in the same curve about every
//!   lone water vertex.
//! - **The water's level**, as how far below the vertex it lies: nought at a water vertex, whose
//!   own height retail draws its water at; on land within three vertices of water, as far as the
//!   mean height of the nearest water vertices lies below the vertex, so the water stays level up
//!   to and past its edge where the bank rises, and slopes with the ground where the land beside
//!   it lies lower (a river on a hillside).
//! - **The bed**, under the water's surface at retail's ground, is drawn where a body standing in
//!   the water stands: as deep under retail's ground as physics sinks it there, by its square's
//!   water corners (on the default grid the square is the cell), eased where one depth meets the
//!   next, and sloping up to nought at the water's edge. On a grid finer than a cell, physics
//!   stands a body in a square all of water as at a shore where the vertex nearest it is wading
//!   water, so the bed lies there too. Nothing else by the water is lowered.
//! - **The values are held as half floats**, as the presentation holds them ([`held`]): each
//!   value rounded to one, and kept as its 16 bits, which read back exactly as the rounded value.
//!   So the scene and the presentation read the same numbers, in half the room of single floats.

use super::{lattice_hash, smoothstep};
use dereth_primitives::land_grid::LandGrid;
use dereth_primitives::num::floor_to_i32;

/// A landscape cell's side, meters.
pub const CELL: f32 = 24.0;
/// The farthest inside or outside the water the field tells apart, meters: past it every value is
/// the same.
pub const REACH: f32 = 960.0;
/// How far outside the water a point lies at most, meters, for the smooth distance and its noise:
/// farther out, the edge is not near, and the land keeps no floor.
pub const NEAR: f32 = 40.0;
/// How far below the water's level the land beside it may lie, meters for each meter it lies
/// outside the water's edge: none at the edge, so the bank never dips under the water beside it,
/// and soon none that a rounded bank reaches.
pub const FALL: f32 = 0.25;

/// Whether terrain word `word` names water.
#[must_use]
pub const fn is_water(word: u16) -> bool {
    let t = (word >> 2) & 0x1F;
    t >= 16 && t <= 20
}

/// Whether terrain word `word` names wading water, the shallow sea's two kinds: on a grid finer
/// than a cell, physics stands a body in a square all of water as at a shore where the vertex
/// nearest it is one of these.
#[must_use]
pub const fn is_wading(word: u16) -> bool {
    let t = (word >> 2) & 0x1F;
    t == 18 || t == 19
}

/// How far from the water, in vertices, the land takes the water's level as its own level: so
/// near the water's edge the level is the water's, whichever side of the edge a point lies, and
/// where the water is met along a line of sight does not hang on which side a point was taken.
const LEVEL_REACH: i64 = 3;

/// Squared distance standing for "none": far past any the world holds, and exact in an f64 with
/// a squared distance added to it.
const NONE: f64 = 1e15;
/// [`NONE`] as a grid of squared distances holds it.
const FAR: u32 = u32::MAX;

/// A squared distance as a grid holds it: every one the transform makes is a whole number of
/// vertices squared, at most twice the side's square (well inside a `u32` for any world's side),
/// or [`NONE`]; so the grid holds each exactly, in half the room of an `f64`.
fn held_distance(d: f64) -> u32 {
    if d >= NONE {
        return FAR;
    }
    debug_assert!(d.fract() == 0.0 && d < f64::from(FAR), "{d}");
    // LINT-OK: a whole number under u32::MAX, as above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let held = d as u32;
    held
}

/// A squared distance a grid holds, as the transform works with it.
fn distance(d: u32) -> f64 {
    if d == FAR {
        NONE
    } else {
        f64::from(d)
    }
}

#[derive(Default)]
struct Scratch {
    f: Vec<f64>,
    v: Vec<usize>,
    z: Vec<f64>,
}

/// The squared distance, in vertices, from each point of `line` to the nearest point along it at
/// the squared distance `line` holds for it, written over them: one pass of the exact distance
/// transform (the lower envelope of parabolas).
fn transform_line(line: &mut [u32], scratch: &mut Scratch) {
    let n = line.len();
    let Scratch { f, v, z } = scratch;
    f.clear();
    f.extend(line.iter().map(|&d| distance(d)));
    v.clear();
    v.resize(n, 0);
    z.clear();
    z.resize(n + 1, 0.0);
    // LINT-OK: vertex indices, far inside f64's exact range.
    #[allow(clippy::cast_precision_loss)]
    let at = |i: usize| i as f64;
    let meet = |f: &[f64], q: usize, p: usize| {
        ((f[q] + at(q) * at(q)) - (f[p] + at(p) * at(p))) / (2.0 * at(q) - 2.0 * at(p))
    };
    let mut k = 0usize;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    for q in 1..n {
        let mut s = meet(f, q, v[k]);
        while s <= z[k] {
            k -= 1;
            s = meet(f, q, v[k]);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }
    let mut k = 0usize;
    for (q, out) in line.iter_mut().enumerate() {
        while z[k + 1] < at(q) {
            k += 1;
        }
        let p = v[k];
        *out = held_distance(((at(q) - at(p)) * (at(q) - at(p)) + f[p]).min(NONE));
    }
}

/// The threads the field is worked out on: the machine's, or the calling thread alone where it
/// has none to share.
fn threads() -> usize {
    #[cfg(target_arch = "wasm32")]
    {
        1
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
    }
}

/// Run `work` over each of `bands`, on as many threads as there are bands: the first on the
/// calling thread, and all of them there where there is only one.
fn in_bands<B: Send>(bands: Vec<B>, work: &(dyn Fn(B) + Sync)) {
    let alone = bands.len() == 1;
    let mut bands = bands.into_iter();
    let Some(first) = bands.next() else {
        return;
    };
    if alone {
        work(first);
        return;
    }
    std::thread::scope(|scope| {
        for band in bands {
            scope.spawn(move || work(band));
        }
        work(first);
    });
}

/// The squared distance, in vertices, from each vertex of a `side` by `side` grid to the nearest
/// vertex `target` says yes to, as [`held_distance`] holds it; [`FAR`] where there is none. It is
/// worked out on `threads` threads: the rows shared among them, then the columns. Each line's
/// distances are its own, so the grid is the same on any number of them.
fn squared_distances_on(side: usize, target: impl Fn(usize) -> bool, threads: usize) -> Vec<u32> {
    let mut grid: Vec<u32> = (0..side * side)
        .map(|i| if target(i) { 0 } else { FAR })
        .collect();
    if side == 0 {
        return grid;
    }
    let bands = threads.clamp(1, side);
    let per = side.div_ceil(bands);
    // The rows, a band of whole rows a thread.
    in_bands(
        grid.chunks_mut(per * side).collect(),
        &|band: &mut [u32]| {
            let mut scratch = Scratch::default();
            for row in band.chunks_mut(side) {
                transform_line(row, &mut scratch);
            }
        },
    );
    // The columns, a band of columns a thread: each row's part in the band is the thread's.
    let mut columns: Vec<Vec<&mut [u32]>> = (0..bands).map(|_| Vec::with_capacity(side)).collect();
    for row in grid.chunks_mut(side) {
        for (band, part) in columns.iter_mut().zip(row.chunks_mut(per)) {
            band.push(part);
        }
    }
    in_bands(columns, &|mut rows: Vec<&mut [u32]>| {
        let mut scratch = Scratch::default();
        let mut line = vec![0u32; side];
        let width = rows.first().map_or(0, |r| r.len());
        for column in 0..width {
            for (d, row) in line.iter_mut().zip(rows.iter()) {
                *d = row[column];
            }
            transform_line(&mut line, &mut scratch);
            for (d, row) in line.iter().zip(rows.iter_mut()) {
                row[column] = *d;
            }
        }
    });
    grid
}

/// For each vertex of a `side` by `side` grid of landscape vertices a land cell apart, row by row
/// from the south (`north * side + east`), with heights `heights` and terrain words `words`: how
/// far inside the water it lies, meters (negative outside it, within [`REACH`] either way), and
/// how far the water's level there lies below it, meters (nought or more).
#[must_use]
pub fn water_field(side: usize, heights: &[f32], words: &[u16]) -> Vec<[f32; 2]> {
    water_field_spaced(side, CELL, heights, words)
}

/// [`water_field`] over vertices `spacing` meters apart.
#[must_use]
pub fn water_field_spaced(
    side: usize,
    spacing: f32,
    heights: &[f32],
    words: &[u16],
) -> Vec<[f32; 2]> {
    field_with(side, spacing, heights, words, |inside, below| {
        [inside, below]
    })
}

/// [`water_field_spaced`] as [`held`] holds it, each pair rounded as it is made, so the single
/// floats are never held all at once.
#[must_use]
pub fn held_field_spaced(
    side: usize,
    spacing: f32,
    heights: &[f32],
    words: &[u16],
) -> Vec<[u16; 2]> {
    field_with(side, spacing, heights, words, |inside, below| {
        [held_value(inside), held_value(below)]
    })
}

/// The field's pair at each vertex, as `pair` makes it of how far inside the water the vertex
/// lies and how far below it the water's level lies.
fn field_with<T: Clone + Send>(
    side: usize,
    spacing: f32,
    heights: &[f32],
    words: &[u16],
    pair: impl Fn(f32, f32) -> T + Sync,
) -> Vec<T> {
    field_with_on(side, spacing, heights, words, pair, threads())
}

/// [`field_with`] worked out on `threads` threads, a band of rows a thread. Each vertex's pair is
/// its own, so the field is the same on any number of them.
fn field_with_on<T: Clone + Send>(
    side: usize,
    spacing: f32,
    heights: &[f32],
    words: &[u16],
    pair: impl Fn(f32, f32) -> T + Sync,
    threads: usize,
) -> Vec<T> {
    let count = side * side;
    if side == 0 || heights.len() < count || words.len() < count {
        return vec![pair(-REACH, 0.0); count];
    }
    let wet = |i: usize| is_water(words[i]);
    // Each vertex's squared distance to the nearest vertex of the other kind: to land from water,
    // to water from land; the only one of the two each vertex reads.
    let mut other = squared_distances_on(side, wet, threads);
    {
        let to_land = squared_distances_on(side, |i| !wet(i), threads);
        for (i, d) in other.iter_mut().enumerate() {
            if wet(i) {
                *d = to_land[i];
            }
        }
    }
    // LINT-OK: three steps squared, exact in f64.
    #[allow(clippy::cast_precision_loss)]
    let level_reach = (LEVEL_REACH * LEVEL_REACH) as f64;
    let at = |i: usize| {
        let to_other = distance(other[i]);
        // LINT-OK: a distance within the field's reach, meters.
        #[allow(clippy::cast_possible_truncation)]
        let inside = if wet(i) {
            ((to_other.sqrt() - 0.5) as f32 * spacing).min(REACH)
        } else {
            (-(to_other.sqrt() - 0.5) as f32 * spacing).max(-REACH)
        };
        let mut below = 0.0;
        if !wet(i) && to_other <= level_reach {
            // The nearest water vertices about it: those no farther than the nearest by more than
            // a step (so a vertex beside the water takes the water beside it and on its
            // diagonals).
            let (x, y) = (i % side, i / side);
            let mut sum = 0.0;
            let mut n = 0.0;
            for dy in -LEVEL_REACH..=LEVEL_REACH {
                for dx in -LEVEL_REACH..=LEVEL_REACH {
                    // LINT-OK: vertex coordinates, a few thousand.
                    #[allow(clippy::cast_possible_wrap)]
                    let (Ok(nx), Ok(ny)) = (
                        usize::try_from(x as i64 + dx),
                        usize::try_from(y as i64 + dy),
                    ) else {
                        continue;
                    };
                    if nx >= side || ny >= side {
                        continue;
                    }
                    let j = ny * side + nx;
                    // LINT-OK: a few steps squared, exact in f64.
                    #[allow(clippy::cast_precision_loss)]
                    let d2 = (dx * dx + dy * dy) as f64;
                    if wet(j) && d2 <= to_other + 1.0 {
                        sum += heights[j];
                        n += 1.0;
                    }
                }
            }
            if n > 0.0 {
                below = (heights[i] - sum / n).max(0.0);
            }
        }
        pair(inside, below)
    };
    let mut out = vec![pair(-REACH, 0.0); count];
    let per = side.div_ceil(threads.clamp(1, side)) * side;
    in_bands(out.chunks_mut(per).enumerate().collect(), &|(
        band,
        values,
    ): (
        usize,
        &mut [T],
    )| {
        for (k, v) in values.iter_mut().enumerate() {
            *v = at(band * per + k);
        }
    });
    out
}

/// `v` rounded to the nearest half float, as the presentation's texture holds it.
#[must_use]
pub fn half(v: f32) -> f32 {
    // A single-precision float's 23 stored mantissa bits, and the leading one they leave out.
    const MANTISSA: u32 = (1 << 23) - 1;
    const LEADING: u32 = 1 << 23;
    let bits = v.to_bits();
    let sign = if bits >> 31 == 0 { 1.0 } else { -1.0 };
    // LINT-OK: an 8-bit exponent field.
    #[allow(clippy::cast_possible_wrap)]
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & MANTISSA;
    if exp == 0xFF {
        return v;
    }
    let e = exp - 127 + 15;
    if e >= 0x1F {
        return sign * f32::INFINITY;
    }
    if e <= 0 {
        if e < -10 {
            return sign * 0.0;
        }
        // LINT-OK: a shift of 1 to 11.
        #[allow(clippy::cast_sign_loss)]
        let m = (mant | LEADING) >> (1 - e);
        let units = (m + 0x1000) >> 13;
        // LINT-OK: under 0x400 plus a carry, exact in f32.
        #[allow(clippy::cast_precision_loss)]
        return sign * units as f32 * (2.0f32).powi(-24);
    }
    let m = mant + 0x1000;
    let (e, m) = if m & LEADING != 0 { (e + 1, 0) } else { (e, m) };
    if e >= 0x1F {
        return sign * f32::INFINITY;
    }
    // LINT-OK: ten bits of mantissa, exact in f32.
    #[allow(clippy::cast_precision_loss)]
    let fraction = 1.0 + (m >> 13) as f32 / 1024.0;
    sign * fraction * (2.0f32).powi(e - 15)
}

/// The field as the presentation holds it: each value rounded to a half float ([`half`]), kept
/// as the half float's bits ([`dereth_primitives::half`]).
#[must_use]
pub fn held(field: &[[f32; 2]]) -> Vec<[u16; 2]> {
    field
        .iter()
        .map(|&[a, b]| [held_value(a), held_value(b)])
        .collect()
}

/// `v` rounded to a half float, as its bits.
fn held_value(v: f32) -> u16 {
    dereth_primitives::half::bits(half(v))
}

/// The value of a pair of the field as [`held`] holds it: each value as it was rounded.
#[must_use]
pub fn held_pair(pair: [u16; 2]) -> [f32; 2] {
    pair.map(dereth_primitives::half::value)
}

/// How far a body standing in a cell all of whose corners are water stands under retail's ground,
/// meters, as physics stands it.
pub const SINK_DEEP: f32 = 0.9;
/// How far a body standing in a cell with some water corners stands under retail's ground where
/// the corner nearest it is water, meters.
pub const SINK_WET: f32 = 0.45;
/// The same where the corner nearest it is land, meters.
pub const SINK_DRY: f32 = 0.1;
/// How far either side of where two of those sinkings meet the bed eases from one to the other,
/// meters: physics steps from one to the next, the drawn bed slopes.
pub const SINK_EASE: f32 = 0.75;

/// The lowest the land `inside` meters inside the water (negative outside it) is drawn, where the
/// water's level there is `level`: the level at the edge, falling away by [`FALL`] a meter out.
#[must_use]
pub fn floor(level: f32, inside: f32) -> f32 {
    level + inside.min(0.0) * FALL
}

/// Catmull-Rom weights at `t`.
fn catmull(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        0.5 * (-t3 + 2.0 * t2 - t),
        0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
        0.5 * (-3.0 * t3 + 4.0 * t2 + t),
        0.5 * (t3 - t2),
    ]
}

/// Smooth noise over a lattice `cell` meters wide, 0..1, as the shore's shader works it.
fn noise(x: f32, y: f32, cell: f32) -> f32 {
    let (qx, qy) = (x / cell, y / cell);
    let (ix, iy) = (floor_to_i32(qx), floor_to_i32(qy));
    let (fx, fy) = (qx - qx.floor(), qy - qy.floor());
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let mix = |a: f32, b: f32, t: f32| a * (1.0 - t) + b * t;
    let a = lattice_hash(ix, iy);
    let b = lattice_hash(ix + 1, iy);
    let c = lattice_hash(ix, iy + 1);
    let d = lattice_hash(ix + 1, iy + 1);
    mix(mix(a, b, sx), mix(c, d, sx), sy)
}

/// How much of a wander `cell` meters across shows in a pixel that covers `foot` meters: all of it
/// while the pixel is a quarter of it or less, none once it is half of it.
fn resolved(cell: f32, foot: f32) -> f32 {
    1.0 - smoothstep(0.25 * cell, 0.5 * cell, foot)
}

/// How much the water's edge is moved at world `(x, y)`, meters, out into the land where
/// positive, as a pixel covering `foot` meters sees it (nought for all of it).
fn wander(x: f32, y: f32, foot: f32) -> f32 {
    (noise(x, y, 9.0) - 0.5) * 6.0 * resolved(9.0, foot)
        + (noise(x + 31.7, y + 12.9, 3.5) - 0.5) * 2.0 * resolved(3.5, foot)
}

/// The water of a world of landscape vertices, as the drawn ground lays it.
#[derive(Debug, Clone, Copy)]
pub struct Shore<'a> {
    /// Vertices a side.
    pub side: usize,
    /// The world's land grid: [`LandGrid::DEFAULT`] for the default grid.
    pub grid: LandGrid,
    /// Each vertex's height, row by row from the south.
    pub heights: &'a [f32],
    /// Each vertex's terrain word, in the same order; empty where no water is told apart from
    /// other water (on the default grid physics tells none apart).
    pub words: &'a [u16],
    /// Each vertex's pair of the field, as [`held`] holds it, in the same order.
    pub field: &'a [[u16; 2]],
    /// One bit a vertex, in the same order, least significant first: set when the square whose
    /// south-west corner it is is cut from that corner to its north-east one. Empty for the
    /// default grid's hash.
    pub cuts: &'a [u8],
}

impl<'a> Shore<'a> {
    /// The water of a world on the default grid, its squares cut by the default grid's hash.
    #[must_use]
    pub fn on_default_grid(side: usize, heights: &'a [f32], field: &'a [[u16; 2]]) -> Self {
        Self {
            side,
            grid: LandGrid::DEFAULT,
            heights,
            words: &[],
            field,
            cuts: &[],
        }
    }

    /// The vertices a land cell holds a side: one on the default grid.
    fn steps(&self) -> i32 {
        i32::try_from(self.grid.vertices_per_cell)
            .unwrap_or(1)
            .max(1)
    }

    /// The index of vertex `(gx, gy)`, clamped to the world.
    fn index(&self, gx: i32, gy: i32) -> usize {
        // LINT-OK: the side, a few thousand.
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let last = self.side as i32 - 1;
        // LINT-OK: clamped to the world.
        #[allow(clippy::cast_sign_loss)]
        let k = gy.clamp(0, last.max(0)) as usize * self.side + gx.clamp(0, last.max(0)) as usize;
        k
    }

    /// Whether the square whose south-west vertex is `(gx, gy)` is cut from that corner to its
    /// north-east one.
    fn cut(&self, gx: i32, gy: i32) -> bool {
        if self.cuts.is_empty() {
            return crate::land::mesh::sw_to_ne_cut(gx, gy);
        }
        let k = self.index(gx, gy);
        self.cuts
            .get(k / 8)
            .is_some_and(|b| (b >> (k % 8)) & 1 != 0)
    }

    /// Whether vertex `(gx, gy)` is wading water.
    fn wading(&self, gx: i32, gy: i32) -> bool {
        self.words
            .get(self.index(gx, gy))
            .is_some_and(|w| is_wading(*w))
    }
}

impl Shore<'_> {
    /// The field's pair at vertex `(gx, gy)`, clamped to the world.
    fn texel(&self, gx: i32, gy: i32) -> [f32; 2] {
        self.field
            .get(self.index(gx, gy))
            .map_or([-REACH, 0.0], |p| held_pair(*p))
    }

    /// The height of vertex `(gx, gy)`, clamped to the world.
    fn height(&self, gx: i32, gy: i32) -> f32 {
        self.heights.get(self.index(gx, gy)).copied().unwrap_or(0.0)
    }

    /// The square `(x, y)` lies in (by its south-west vertex) and where in it, 0..1 each way.
    fn cell_of(&self, x: f32, y: f32) -> ((i32, i32), (f32, f32)) {
        let spacing = self.grid.vertex_spacing();
        let (qx, qy) = (x / spacing, y / spacing);
        let c = (floor_to_i32(qx), floor_to_i32(qy));
        // LINT-OK: cell coordinates of points inside the world, exact in f32.
        #[allow(clippy::cast_precision_loss)]
        let f = (
            (qx - c.0 as f32).clamp(0.0, 1.0),
            (qy - c.1 as f32).clamp(0.0, 1.0),
        );
        (c, f)
    }

    /// How far inside the water world `(x, y)` lies, meters, negative on land, as a pixel
    /// covering `foot` meters sees it (nought for all of it); far from any water, the field's own
    /// coarse value.
    #[must_use]
    pub fn distance(&self, x: f32, y: f32, foot: f32) -> f32 {
        let ((cx, cy), (fx, fy)) = self.cell_of(x, y);
        let a = self.texel(cx, cy)[0];
        let b = self.texel(cx + 1, cy)[0];
        let d = self.texel(cx, cy + 1)[0];
        let e = self.texel(cx + 1, cy + 1)[0];
        let nearest = a.max(b).max(d.max(e));
        let mix = |p: f32, q: f32, t: f32| p * (1.0 - t) + q * t;
        if nearest < -NEAR {
            return mix(mix(a, b, fx), mix(d, e, fx), fy);
        }
        let (wx, wy) = (catmull(fx), catmull(fy));
        let mut s = 0.0;
        for (i, wxi) in wx.iter().enumerate() {
            let mut column = 0.0;
            for (j, wyj) in wy.iter().enumerate() {
                // LINT-OK: a stencil index, 0..4.
                #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
                let (di, dj) = (i as i32 - 1, j as i32 - 1);
                column += wyj * self.texel(cx + di, cy + dj)[0];
            }
            s += wxi * column;
        }
        s + wander(x, y, foot)
    }

    /// Whether vertex `(gx, gy)` is water.
    fn wet(&self, gx: i32, gy: i32) -> bool {
        self.texel(gx, gy)[0] > 0.0
    }

    /// How far physics stands a body under retail's ground in quarter `(qx, qy)` of a square (the
    /// squares' quarters counted from the world's south-west, two a square each way), by the
    /// square's own corners: nought in a square with no water corner; [`SINK_DEEP`] in one all of
    /// water, but on a grid finer than a cell [`SINK_WET`] where the corner the quarter holds is
    /// wading water; otherwise by that corner, [`SINK_WET`] for water and [`SINK_DRY`] for land.
    fn quarter_sink(&self, qx: i32, qy: i32) -> f32 {
        let (sx, sy) = (qx.div_euclid(2), qy.div_euclid(2));
        let (nx, ny) = (sx + qx.rem_euclid(2), sy + qy.rem_euclid(2));
        let at = |k: usize| i32::try_from(k).unwrap_or(0);
        let (any, all) =
            dereth_primitives::land_grid::water_of(1, |a, b| self.wet(sx + at(a), sy + at(b)));
        if all {
            if self.steps() > 1 && self.wading(nx, ny) {
                SINK_WET
            } else {
                SINK_DEEP
            }
        } else if !any {
            0.0
        } else if self.wet(nx, ny) {
            SINK_WET
        } else {
            SINK_DRY
        }
    }

    /// How far physics stands a body at world `(x, y)` under retail's ground, meters, where it
    /// stands on retail's ground: [`Self::quarter_sink`] of the quarter it is in, eased over
    /// [`SINK_EASE`] either side of where quarters meet.
    #[must_use]
    pub fn sink(&self, x: f32, y: f32) -> f32 {
        let half = 0.5 * self.grid.vertex_spacing();
        let (bx, by) = ((x / half).round(), (y / half).round());
        let tx = smoothstep(-SINK_EASE, SINK_EASE, x - bx * half);
        let ty = smoothstep(-SINK_EASE, SINK_EASE, y - by * half);
        let (qx, qy) = (floor_to_i32(bx + 0.5), floor_to_i32(by + 0.5));
        let mix = |p: f32, q: f32, t: f32| p * (1.0 - t) + q * t;
        mix(
            mix(
                self.quarter_sink(qx - 1, qy - 1),
                self.quarter_sink(qx, qy - 1),
                tx,
            ),
            mix(self.quarter_sink(qx - 1, qy), self.quarter_sink(qx, qy), tx),
            ty,
        )
    }

    /// How far under retail's ground the water's bed is drawn at world `(x, y)`, meters, where it
    /// lies `inside` meters inside the water ([`Self::distance`]): where a body
    /// standing there stands ([`Self::sink`]), sloping up to nought over `slope` meters to the
    /// water's edge, and nought outside it.
    #[must_use]
    pub fn bed(&self, x: f32, y: f32, inside: f32, slope: f32) -> f32 {
        if inside <= 0.0 {
            return 0.0;
        }
        self.sink(x, y) * smoothstep(0.0, slope, inside)
    }

    /// The water's level at world `(x, y)`: each vertex's level (its height, less how far below it
    /// the water lies) across retail's triangles, as retail draws its surface.
    #[must_use]
    pub fn level(&self, x: f32, y: f32) -> f32 {
        let ((cx, cy), (fx, fy)) = self.cell_of(x, y);
        let at = |gx: i32, gy: i32| self.height(gx, gy) - self.texel(gx, gy)[1];
        let (h00, h10, h01, h11) = (
            at(cx, cy),
            at(cx + 1, cy),
            at(cx, cy + 1),
            at(cx + 1, cy + 1),
        );
        if self.cut(cx, cy) {
            if fx >= fy {
                return h00 + fx * (h10 - h00) + fy * (h11 - h10);
            }
            return h00 + fy * (h01 - h00) + fx * (h11 - h01);
        }
        if fx + fy <= 1.0 {
            return h00 + fx * (h10 - h00) + fy * (h01 - h00);
        }
        h11 + (1.0 - fx) * (h01 - h11) + (1.0 - fy) * (h10 - h11)
    }
}

#[cfg(test)]
mod tests;
