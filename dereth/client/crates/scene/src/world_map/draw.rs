//! How the map is colored: any part of the world at any size, a pixel at a time.
//!
//! The land's vertices stand 24 meters apart, so the outlines between land and water and between
//! kinds of ground are drawn as the smooth curves their vertices suggest, a little uneven, rather
//! than as steps. The ground takes its kind's color, lit by its slope, large and small, and by how
//! high it stands. The coast has an outline, and the sea grows darker from it with two rings, as
//! the game's own painted maps have.

use dereth_map_picture::{mix, smoothstep, Rows};

use super::lines::{Lines, Shape};
use super::{at, LAST, PAGE_GRID, PAGE_SEA, VERTS};

/// How strongly the grid lines are drawn, from 0 for none to 1 for solid.
pub const GRID_STRENGTH: f32 = 0.16;
/// The grid lines' strength in the closest views.
const GRID_CLOSE: f32 = 0.09;
const GRID_COLOR: [f32; 3] = [24.0, 28.0, 34.0];
/// The grid's spacing, in landcells: five units.
const GRID_CELLS: f32 = 50.0;

/// The color of a terrain the palette does not name.
const UNNAMED: Ground = Ground([128.0, 128.0, 128.0], 0.05);

/// A kind of ground: its color, and how uneven it is.
#[derive(Debug, Clone, Copy)]
struct Ground([f32; 3], f32);

/// Each kind of ground by its terrain's name, after the game's painted maps.
const PALETTE: &[(&str, Ground)] = &[
    ("BarrenRock", Ground([140.0, 118.0, 74.0], 0.11)),
    ("Grassland", Ground([112.0, 114.0, 48.0], 0.06)),
    ("Ice", Ground([182.0, 191.0, 194.0], 0.03)),
    ("LushGrass", Ground([90.0, 106.0, 42.0], 0.08)),
    ("MarshSparseSwamp", Ground([88.0, 96.0, 56.0], 0.12)),
    ("MudRichDirt", Ground([112.0, 94.0, 62.0], 0.09)),
    ("ObsidianPlain", Ground([62.0, 57.0, 58.0], 0.08)),
    ("PackedDirt", Ground([140.0, 110.0, 64.0], 0.07)),
    ("PatchyDirt", Ground([120.0, 108.0, 54.0], 0.09)),
    ("PatchyGrassland", Ground([124.0, 118.0, 55.0], 0.08)),
    ("sand-yellow", Ground([178.0, 143.0, 78.0], 0.04)),
    ("sand-grey", Ground([132.0, 124.0, 88.0], 0.05)),
    ("sand-rockStrewn", Ground([160.0, 124.0, 70.0], 0.09)),
    ("SedimentaryRock", Ground([144.0, 110.0, 64.0], 0.11)),
    ("SemiBarrenRock", Ground([124.0, 118.0, 74.0], 0.11)),
    ("Snow", Ground([204.0, 203.0, 198.0], 0.02)),
    ("forestfloor", Ground([58.0, 82.0, 36.0], 0.2)),
    ("SeaSlime", Ground([126.0, 131.0, 121.0], 0.05)),
    ("Argila", Ground([158.0, 146.0, 110.0], 0.07)),
    ("Volcano1", Ground([58.0, 52.0, 48.0], 0.08)),
    ("Volcano2", Ground([88.0, 68.0, 54.0], 0.1)),
    ("BlueIce", Ground([166.0, 186.0, 194.0], 0.03)),
    ("Moss", Ground([96.0, 104.0, 60.0], 0.1)),
    ("DarkMoss", Ground([84.0, 96.0, 58.0], 0.1)),
    ("olthoi", Ground([92.0, 78.0, 62.0], 0.1)),
    ("DesolateLands", Ground([112.0, 133.0, 137.0], 0.06)),
];

/// The water at the shore, the open sea, and the sea far from any land.
const SHORE: [f32; 3] = [122.0, 164.0, 170.0];
const SEA: [f32; 3] = [82.0, 118.0, 150.0];
const DEEP: [f32; 3] = [66.0, 97.0, 133.0];
/// The rings round the coasts: how many landcells out, and how strongly drawn.
const RINGS: [(f32, f32); 2] = [(8.0, 0.55), (20.0, 0.45)];
const RING: [f32; 3] = [132.0, 176.0, 180.0];
/// The coast's outline.
const COAST: [f32; 3] = [50.0, 42.0, 32.0];
const ROAD: [f32; 3] = [214.0, 196.0, 154.0];
const ROAD_EDGE: [f32; 3] = [72.0, 58.0, 38.0];
/// A roof's side toward the light, its side away, and its edge; and a bridge.
const ROOF: [[f32; 3]; 2] = [[150.0, 104.0, 74.0], [104.0, 68.0, 50.0]];
const ROOF_EDGE: [f32; 3] = [44.0, 32.0, 26.0];
const BRIDGE: [f32; 3] = [186.0, 176.0, 156.0];

/// The sea's color, for a map that is not drawn yet.
#[must_use]
pub fn open_sea() -> [u8; 3] {
    DEEP.map(byte)
}

/// Landcells to a full step of the kept shore distances.
const SHORE_STEPS: f32 = 4.0;
/// Past this many landcells from the shore the sea is drawn alike.
pub const FAR_FROM_SHORE: f32 = 63.0;
/// The light's kept steps to a whole.
const LIGHT_STEPS: f32 = 160.0;

/// A color channel as it is written.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
// LINT-OK: held to a byte's range.
fn byte(c: f32) -> u8 {
    (c + 0.5).clamp(0.0, 255.0) as u8
}

/// The world as the map is drawn from it.
pub struct Land {
    /// Terrain index by vertex.
    kind: Vec<u8>,
    /// How much of the ground about each vertex is water, of 255.
    wet: Vec<u8>,
    /// Whether the sixteen vertices about a landcell are all of one kind, and all land or all
    /// water, a bit each.
    plain: Vec<u64>,
    /// Distance from the shore by vertex, in quarters of a landcell.
    shore: Vec<u8>,
    light: Vec<u8>,
    /// How far from the shore the water gets near each square of [`OPEN_CELLS`] landcells.
    open: Vec<f32>,
    lines: Lines,
    ground: Vec<Ground>,
    water: Vec<bool>,
    uneven: Uneven,
}

impl std::fmt::Debug for Land {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Land")
            .field("terrains", &self.ground.len())
            .field("shapes", &self.lines.shapes().len())
            .finish_non_exhaustive()
    }
}

/// Landcells to a side of the squares [`Land::open`] is kept by, and squares to a side of the world.
const OPEN_CELLS: f32 = 8.0;
const OPEN_SIDE: usize = VERTS.div_ceil(8);

/// The most of `distance` within some thirty landcells, by square.
fn open(distance: &[f32]) -> Vec<f32> {
    let mut most = vec![0.0f32; OPEN_SIDE * OPEN_SIDE];
    for (i, d) in distance.iter().enumerate() {
        let square = &mut most[i / VERTS / 8 * OPEN_SIDE + i % VERTS / 8];
        *square = square.max(*d);
    }
    for _ in 0..3 {
        let was = most.clone();
        for (i, square) in most.iter_mut().enumerate() {
            let (x, y) = (i % OPEN_SIDE, i / OPEN_SIDE);
            for v in y.saturating_sub(1)..=(y + 1).min(OPEN_SIDE - 1) {
                for u in x.saturating_sub(1)..=(x + 1).min(OPEN_SIDE - 1) {
                    *square = square.max(was[v * OPEN_SIDE + u]);
                }
            }
        }
    }
    most
}

/// How much of the ground about each vertex is water: the mean of the nine about it, so a coast
/// that runs across the vertices in steps is drawn as the slope they stand for. A vertex keeps to
/// its own side, so a stream or a spit a vertex wide is still there.
fn wetness(kind: &[u8], water: &[bool]) -> Vec<u8> {
    let raw: Vec<u8> = kind
        .iter()
        .map(|k| u8::from(water.get(usize::from(*k)).copied().unwrap_or(true)) * 255)
        .collect();
    let mut out = blurred(&raw);
    for (out, raw) in out.iter_mut().zip(&raw) {
        *out = if *raw > 0 {
            (*out).max(215)
        } else {
            (*out).min(72)
        };
    }
    out
}

/// `of`, by vertex, each blurred with the eight about it.
fn blurred(of: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; of.len()];
    dereth_map_picture::in_bands(&mut out, VERTS, 64, &|first, band| {
        for (r, out) in band.chunks_mut(VERTS).enumerate() {
            let y = first + r;
            let row = |y: usize| &of[y * VERTS..][..VERTS];
            let (south, here, north) = (row(y.saturating_sub(1)), row(y), row((y + 1).min(LAST)));
            let column =
                |x: usize| u16::from(south[x]) + 2 * u16::from(here[x]) + u16::from(north[x]);
            let (mut west, mut at) = (column(0), column(0));
            for (x, out) in out.iter_mut().enumerate() {
                let east = column((x + 1).min(LAST));
                // LINT-OK: a mean of bytes.
                #[allow(clippy::cast_possible_truncation)]
                let mean = ((west + 2 * at + east + 8) / 16) as u8;
                *out = mean;
                (west, at) = (at, east);
            }
        }
    });
    out
}

/// The shore distances as they are kept, their corners rounded.
fn smooth_shore(distance: &[f32]) -> Vec<u8> {
    let kept: Vec<u8> = distance.iter().map(|d| kept(*d, SHORE_STEPS)).collect();
    (0..3).fold(kept, |of, _| blurred(&of))
}

/// Whether the sixteen vertices about each landcell are of one kind and all land or all water.
fn plain(kind: &[u8], wet: &[u8]) -> Vec<u64> {
    // How many vertices from each one east are alike, it counted, up to four.
    let mut run = vec![0u8; kind.len()];
    for y in 0..VERTS {
        for x in (0..VERTS).rev() {
            let i = y * VERTS + x;
            run[i] = if x < LAST && kind[i] == kind[i + 1] && wet[i] == wet[i + 1] {
                (run[i + 1] + 1).min(4)
            } else {
                1
            };
        }
    }
    let mut out = vec![0u64; kind.len().div_ceil(64)];
    for y in 1..LAST - 1 {
        for x in 1..LAST - 1 {
            let first = (y - 1) * VERTS + x - 1;
            if matches!(wet[first], 0 | 255)
                && (0..4).all(|r| {
                    let i = first + r * VERTS;
                    run[i] == 4 && kind[i] == kind[first] && wet[i] == wet[first]
                })
            {
                let i = y * VERTS + x;
                out[i / 64] |= 1 << (i % 64);
            }
        }
    }
    out
}

/// `v` as a byte of `steps` to a whole.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
// LINT-OK: held to a byte's range.
fn kept(v: f32, steps: f32) -> u8 {
    (v * steps + 0.5).clamp(0.0, 255.0) as u8
}

impl Land {
    /// The land whose vertices have the terrains `kind`, of `names`, `water` saying which are
    /// water; the shore `distance` away and lit by `light`.
    #[must_use]
    pub fn new(
        names: &[String],
        water: Vec<bool>,
        kind: Vec<u8>,
        distance: &[f32],
        light: &[f32],
        lines: Lines,
    ) -> Self {
        let ground = names
            .iter()
            .map(|n| (PALETTE.iter().find(|(name, _)| name == n)).map_or(UNNAMED, |(_, g)| *g))
            .collect();
        let wet = wetness(&kind, &water);
        Self {
            plain: plain(&kind, &wet),
            open: open(distance),
            shore: smooth_shore(distance),
            light: light.iter().map(|l| kept(*l, LIGHT_STEPS)).collect(),
            kind,
            wet,
            lines,
            ground,
            water,
            uneven: Uneven::new(),
        }
    }

    fn is_water(&self, kind: u8) -> bool {
        self.water.get(usize::from(kind)).copied().unwrap_or(true)
    }

    fn ground(&self, kind: u8) -> Ground {
        self.ground
            .get(usize::from(kind))
            .copied()
            .unwrap_or(UNNAMED)
    }

    /// The color at `(u, v)`, landcells east and north, of a pixel `step` landcells a side.
    fn color(&self, (u, v): (f32, f32), step: f32, page: bool) -> [f32; 3] {
        let around = Around::at(u, v);
        let i = around.corner;
        let (wet, ground) = if self.plain[i / 64] >> (i % 64) & 1 == 1 {
            let kind = self.kind[i];
            let wet = if self.is_water(kind) { 1.0 } else { 0.0 };
            (wet, self.ground(kind))
        } else {
            // Where kinds meet the place asked about is a little off, so the edge is uneven: a
            // coast's less than the ground's.
            let (du, dv) = self.uneven.pair(u * 0.7, v * 0.7);
            let mut wet = 0.0;
            Around::at(u + du * 0.15, v + dv * 0.15).each(|i, w| wet += w * f32::from(self.wet[i]));
            let ground = self.meeting(&Around::at(u + du * 0.4, v + dv * 0.4));
            (wet / 255.0, ground)
        };
        // Landcells into the water, from the curve where water has nearly half; and how much of
        // the pixel is water.
        let into = (wet - 0.46) / 0.6;
        // A pixel wider than the curve reaches is not a mix of the two away from the coast.
        let sea = (into / step.min(1.5) + 0.5).clamp(0.0, 1.0);
        let mut rgb = [0.0; 3];
        if sea < 1.0 {
            rgb = self.land_color((u, v), step, ground, &around);
        }
        if sea > 0.0 {
            let water = if page {
                self.page_sea((u, v))
            } else {
                self.sea_color((u, v), step)
            };
            rgb = mix(rgb, water, sea);
        }
        if wet > 0.0 && wet < 1.0 {
            let half = (0.4 * step).clamp(0.07, 0.35);
            let line = ((half - (into + half).abs()) / step + 0.5).clamp(0.0, 1.0);
            // None where the last of the water's share runs out.
            rgb = mix(rgb, COAST, 0.72 * line * smoothstep(0.0, 0.2, wet));
        }
        rgb
    }

    /// The ground where kinds meet: each land kind's by its share of the vertices about, the most
    /// of them much the strongest.
    fn meeting(&self, around: &Around) -> Ground {
        let mut kinds: [(u8, f32); 16] = [(0, 0.0); 16];
        let mut n = 0;
        around.each(|i, w| {
            let k = self.kind[i];
            if let Some(known) = kinds[..n].iter_mut().find(|(kind, _)| *kind == k) {
                known.1 += w;
            } else if !self.is_water(k) {
                kinds[n] = (k, w);
                n += 1;
            }
        });
        let mut ground = Ground([0.0; 3], 0.0);
        let mut total = 0.0;
        for &(k, w) in &kinds[..n] {
            let w = w * w * w;
            let g = self.ground(k);
            for c in 0..3 {
                ground.0[c] += g.0[c] * w;
            }
            ground.1 += g.1 * w;
            total += w;
        }
        if total > 0.0 {
            ground.0 = ground.0.map(|c| c / total);
            ground.1 /= total;
        }
        ground
    }

    fn land_color(
        &self,
        (u, v): (f32, f32),
        step: f32,
        Ground(color, uneven): Ground,
        around: &Around,
    ) -> [f32; 3] {
        let mut light = 0.0;
        if step < 0.5 {
            around.each(|i, w| light += w * f32::from(self.light[i]));
        } else {
            light = between(&self.light, u, v);
        }
        light /= LIGHT_STEPS;
        // Broad patches at every size, and a grain where there is room for one.
        let mut grain = 0.6 * self.uneven.one(u * 0.11, v * 0.11);
        if step < 0.7 {
            grain += self.uneven.one(u * 1.3 + 31.7, v * 1.3 + 11.1);
        }
        if step < 0.2 {
            grain += 0.7 * self.uneven.one(u * 3.7 + 7.3, v * 3.7 + 53.9);
        }
        light *= 1.0 + uneven * grain;
        if light <= 1.0 {
            // The shade a little cooler than the light.
            [
                color[0] * light,
                color[1] * light,
                color[2] * (light + 0.12 * (1.0 - light)),
            ]
        } else {
            let up = light - 1.0;
            color.map(|c| c + (c * 0.55).min((255.0 - c) * 0.9) * up)
        }
    }

    fn sea_color(&self, (u, v): (f32, f32), step: f32) -> [f32; 3] {
        let mut far = between(&self.shore, u, v) / SHORE_STEPS;
        if step < 0.5 && far < FAR_FROM_SHORE - 1.0 {
            far = 0.0;
            Around::at(u, v).each(|i, w| far += w * f32::from(self.shore[i]));
            far /= SHORE_STEPS;
        }
        if far >= FAR_FROM_SHORE - 1.0 {
            return DEEP;
        }
        let mut rgb = mix(SHORE, SEA, smoothstep(0.5, 9.0, far));
        rgb = mix(rgb, DEEP, smoothstep(8.0, 60.0, far));
        let wander = far + 0.9 * self.uneven.one(u * 0.23, v * 0.23);
        // Only in open water: in a river or a lake the rings would meet.
        let open = self.open(u, v);
        for (out, strength) in RINGS {
            if open <= 0.0 {
                break;
            }
            let half = (1.2 * step).max(0.35);
            let on = 1.0 - smoothstep(0.3 * half, half + 0.4, (wander - out).abs());
            rgb = mix(rgb, RING, strength * open * on);
        }
        rgb
    }

    /// How open the water about `(u, v)` is, from 0 for a river or a lake to 1 for the sea.
    fn open(&self, u: f32, v: f32) -> f32 {
        let (x, fx) = whole(u / OPEN_CELLS - 0.5, OPEN_SIDE - 2);
        let (y, fy) = whole(v / OPEN_CELLS - 0.5, OPEN_SIDE - 2);
        let i = y * OPEN_SIDE + x;
        let row = |i: usize| self.open[i] * (1.0 - fx) + self.open[i + 1] * fx;
        smoothstep(26.0, 34.0, row(i) * (1.0 - fy) + row(i + OPEN_SIDE) * fy)
    }

    /// The water of a map page's picture: the open sea's one color, lighter along the shore.
    fn page_sea(&self, (u, v): (f32, f32)) -> [f32; 3] {
        let far = between(&self.shore, u, v) / SHORE_STEPS;
        mix(SHORE, PAGE_SEA.map(f32::from), smoothstep(1.0, 4.0, far))
    }

    /// The roads and buildings near landcell `cell` drawn over `rgb`.
    fn over(&self, mut rgb: [f32; 3], cell: (usize, usize), at: (f32, f32), step: f32) -> [f32; 3] {
        let near = self.lines.near(cell);
        if near.is_empty() {
            return rgb;
        }
        let whole = step > 0.5;
        // From the middle of the nearest road.
        let mut road = f32::MAX;
        let half = if whole {
            0.75 * step
        } else {
            (0.95 * step).max(0.2)
        };
        for &i in near {
            match *self.lines.shape(i) {
                Shape::Road { from, to, yard } if !(yard && whole) => {
                    road = road.min(super::lines::distance(at, from, to));
                }
                Shape::Paved { at: [x, y], yard } if !(yard && whole) => {
                    let out = (x - at.0)
                        .max(at.0 - x - 1.0)
                        .max(y - at.1)
                        .max(at.1 - y - 1.0);
                    road = road.min(out.max(0.0));
                }
                _ => {}
            }
        }
        if road < half + 2.0 * step {
            let edge = ((half + 0.8 * step - road) / step + 0.5).clamp(0.0, 1.0);
            let on = ((half - road) / step + 0.5).clamp(0.0, 1.0);
            rgb = mix(rgb, ROAD_EDGE, 0.55 * edge);
            rgb = mix(rgb, ROAD, on);
        }
        for &i in near {
            let Shape::Building(b) = self.lines.shape(i) else {
                continue;
            };
            let (x, y) = b.along(at);
            // Too small to tell from a speck, unless it is part of a bridge.
            if !b.over_water && b.half[0] * b.half[1] < 0.9 * step * step {
                continue;
            }
            let least = 0.6 * step;
            let (hx, hy) = (b.half[0].max(least), b.half[1].max(least));
            let inside = (hx - x.abs()).min(hy - y.abs());
            let on = (inside / step + 0.5).clamp(0.0, 1.0);
            if on <= 0.0 {
                continue;
            }
            if b.over_water {
                rgb = mix(rgb, BRIDGE, on);
                continue;
            }
            // Lit on the side of its ridge toward the north-west.
            let ridge = if hx >= hy {
                [-b.east[1], b.east[0]]
            } else {
                b.east
            };
            let up = ridge[1] - ridge[0] > 0.0;
            let side = if hx >= hy { y } else { x };
            let lit = (if up { side } else { -side } / step + 0.5).clamp(0.0, 1.0);
            let mut roof = mix(ROOF[1], ROOF[0], lit);
            let edge = ((step - inside) / step + 0.5).clamp(0.0, 1.0);
            roof = mix(roof, ROOF_EDGE, 0.7 * edge);
            rgb = mix(rgb, roof, on);
        }
        rgb
    }
}

/// `of`, by vertex, at `(u, v)` between the four vertices about it.
fn between(of: &[u8], u: f32, v: f32) -> f32 {
    let (x, fx) = whole(u, LAST - 1);
    let (y, fy) = whole(v, LAST - 1);
    let i = y * VERTS + x;
    let row = |i: usize| f32::from(of[i]) * (1.0 - fx) + f32::from(of[i + 1]) * fx;
    row(i) * (1.0 - fy) + row(i + VERTS) * fy
}

/// `v` as a whole number up to `most` and the rest.
fn whole(v: f32, most: usize) -> (usize, f32) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // LINT-OK: held to the grid.
    let n = (v.max(0.0) as usize).min(most);
    #[allow(clippy::cast_precision_loss)] // LINT-OK: within the grid.
    let rest = (v - n as f32).clamp(0.0, 1.0);
    (n, rest)
}

/// The sixteen vertices about a point and how much each counts, by a smooth curve.
struct Around {
    /// The nearest vertex to the south-west.
    corner: usize,
    columns: [usize; 4],
    rows: [usize; 4],
    across: [f32; 4],
    up: [f32; 4],
}

impl Around {
    fn at(u: f32, v: f32) -> Self {
        let (x, fx) = whole(u, LAST - 1);
        let (y, fy) = whole(v, LAST - 1);
        let four = |n: usize| [n.saturating_sub(1), n, n + 1, (n + 2).min(LAST)];
        Self {
            corner: y * VERTS + x,
            columns: four(x),
            rows: four(y).map(|y| y * VERTS),
            across: curve(fx),
            up: curve(fy),
        }
    }

    /// Hand each vertex and its share to `seen`.
    fn each(&self, mut seen: impl FnMut(usize, f32)) {
        for (row, up) in self.rows.iter().zip(self.up) {
            for (column, across) in self.columns.iter().zip(self.across) {
                seen(row + column, up * across);
            }
        }
    }
}

/// How much each of four vertices in a line counts, `t` of the way from the second to the third.
fn curve(t: f32) -> [f32; 4] {
    let r = 1.0 - t;
    let (t2, r2) = (t * t, r * r);
    [
        r2 * r / 6.0,
        (4.0 - 6.0 * t2 + 3.0 * t2 * t) / 6.0,
        (4.0 - 6.0 * r2 + 3.0 * r2 * r) / 6.0,
        t2 * t / 6.0,
    ]
}

/// Smooth unevenness from −1 to 1, the same for the same place always.
struct Uneven(Vec<f32>);

impl Uneven {
    const SIDE: usize = 256;

    fn new() -> Self {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        Self(
            (0..Self::SIDE * Self::SIDE)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    #[allow(clippy::cast_precision_loss)] // LINT-OK: sixteen bits.
                    let part = (state >> 48) as f32 / 65535.0;
                    part * 2.0 - 1.0
                })
                .collect(),
        )
    }

    fn one(&self, u: f32, v: f32) -> f32 {
        // A whole table along, so the place asked about is past zero and its whole part is the
        // number cut short.
        let part = |v: f32| {
            let v = v + Self::SIDE as f32;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            // LINT-OK: past zero, as above.
            let n = v as u32;
            #[allow(clippy::cast_precision_loss)] // LINT-OK: a few thousand.
            let t = v - n as f32;
            let n = n as usize % Self::SIDE;
            (n, (n + 1) % Self::SIDE, t * t * (3.0 - 2.0 * t))
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (part(u), part(v));
        let of = |x: usize, y: usize| self.0[y * Self::SIDE + x];
        let south = of(x0, y0) + (of(x1, y0) - of(x0, y0)) * fx;
        let north = of(x0, y1) + (of(x1, y1) - of(x0, y1)) * fx;
        south + (north - south) * fy
    }

    fn pair(&self, u: f32, v: f32) -> (f32, f32) {
        (self.one(u, v), self.one(u + 91.3, v + 47.9))
    }
}

/// The whole world drawn at a size: `side` pixels a side.
#[derive(Debug, Clone, Copy)]
pub struct Sheet<'a> {
    pub land: &'a Land,
    pub side: usize,
    /// Whether it is a map page's picture, whose open sea is plain ([`PAGE_SEA`]).
    pub page: bool,
}

impl Sheet<'_> {
    /// Landcells to a pixel.
    #[allow(clippy::cast_precision_loss)] // LINT-OK: sides of a few thousand.
    fn step(self) -> f32 {
        VERTS as f32 / self.side as f32
    }
}

impl Rows for Sheet<'_> {
    fn size(&self) -> (usize, usize) {
        (self.side, self.side)
    }

    fn draw_row(&self, j: usize, i0: usize, out: &mut [u8]) {
        let step = self.step();
        #[allow(clippy::cast_precision_loss)] // LINT-OK: a pixel within the picture.
        let v = VERTS as f32 - (j as f32 + 0.5) * step - 0.5;
        let grid = if step < 0.2 {
            GRID_CLOSE
        } else {
            // A line is a pixel wide at least: on a coarser picture they stand closer and would
            // gray it all, so they fade.
            GRID_STRENGTH / step.max(1.0).powi(2)
        };
        // How much of a pixel a grid line a pixel wide covers.
        let line = |cells: f32, zero: f32| {
            // Counted from well west and south of the world, so the count is past zero.
            let lines = (cells - zero) / GRID_CELLS + 64.0;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            // LINT-OK: past zero, as above.
            let whole = lines as u32;
            #[allow(clippy::cast_precision_loss)] // LINT-OK: under a hundred.
            let off = (lines - whole as f32) * GRID_CELLS;
            (1.0 - off.min(GRID_CELLS - off) / step).clamp(0.0, 1.0)
        };
        let color = if self.page {
            PAGE_GRID.map(f32::from)
        } else {
            GRID_COLOR
        };
        let across = line(v, zero_north());
        for (n, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)] // LINT-OK: as above.
            let u = ((i0 + n) as f32 + 0.5) * step - 0.5;
            let mut rgb = self.land.color((u, v), step, self.page);
            let cell = (whole(u, LAST).0, whole(v, LAST).0);
            rgb = self.land.over(rgb, cell, (u, v), step);
            let on = across.max(line(u, zero_east()));
            if on > 0.0 {
                rgb = mix(rgb, color, grid * on);
            }
            *px = [byte(rgb[2]), byte(rgb[1]), byte(rgb[0]), 255];
        }
    }
}

/// Where 0E stands, in landcells from the west.
#[allow(clippy::cast_possible_truncation)] // LINT-OK: about 1020.
fn zero_east() -> f32 {
    (-at(0) * 10.0) as f32
}

/// Where 0N stands, in landcells from the south.
fn zero_north() -> f32 {
    zero_east()
}

/// Each vertex's light over ground of heights `height`: 1 on flat, low ground; more on a slope
/// facing the north-west and on high ground, less on a slope facing away and in a hollow. The
/// shape of the land over some hundreds of meters counts as well as each slope, and no slope is
/// drawn darker than a little over half.
#[must_use]
pub fn light(height: impl Fn(usize) -> f32) -> Vec<f32> {
    /// Vertices to a side of the squares the broad shape is taken over.
    const BROAD: usize = 4;
    let side = VERTS.div_ceil(BROAD);
    let mut broad = vec![0.0f32; side * side];
    let mut count = vec![0.0f32; side * side];
    for y in 0..VERTS {
        for x in 0..VERTS {
            let b = y / BROAD * side + x / BROAD;
            broad[b] += height(y * VERTS + x);
            count[b] += 1.0;
        }
    }
    for (b, n) in broad.iter_mut().zip(&count) {
        *b /= n;
    }
    for _ in 0..3 {
        broad = smoothed(&broad, side);
    }
    let large = |x: usize, y: usize| {
        #[allow(clippy::cast_precision_loss)] // LINT-OK: within the grid.
        let at = |n: usize| ((n as f32 + 0.5) / BROAD as f32 - 0.5).max(0.0);
        let (bx, fx) = whole(at(x), side - 2);
        let (by, fy) = whole(at(y), side - 2);
        let i = by * side + bx;
        let row = |i: usize| broad[i] * (1.0 - fx) + broad[i + 1] * fx;
        row(i) * (1.0 - fy) + row(i + side) * fy
    };
    // How a rise of `r` a meter toward the light, `steep` times over, changes it: evenly while
    // gentle, and less and less as it steepens.
    let lit = |r: f32, steep: f32| {
        let s = steep * r;
        s / (1.0 + s * s).sqrt()
    };
    let mut above = vec![0.0f32; VERTS * VERTS];
    for y in 0..VERTS {
        for x in 0..VERTS {
            above[y * VERTS + x] = large(x, y);
        }
    }
    let toward = |of: &dyn Fn(usize) -> f32, x: usize, y: usize, by: usize| {
        let (w, e) = (x.saturating_sub(by), (x + by).min(LAST));
        let (s, n) = (y.saturating_sub(by), (y + by).min(LAST));
        #[allow(clippy::cast_precision_loss)] // LINT-OK: a few vertices.
        let (across, up) = ((e - w) as f32 * 24.0, (n - s) as f32 * 24.0);
        let east = (of(y * VERTS + e) - of(y * VERTS + w)) / across;
        let north = (of(n * VERTS + x) - of(s * VERTS + x)) / up;
        // Ground falling to the north-west faces the light.
        (east - north) * std::f32::consts::FRAC_1_SQRT_2
    };
    let mut out = vec![1.0f32; VERTS * VERTS];
    let near = |i: usize| height(i);
    let far = |i: usize| above[i];
    for y in 0..VERTS {
        for x in 0..VERTS {
            let i = y * VERTS + x;
            let h = height(i);
            let slope =
                0.42 * lit(toward(&near, x, y, 1), 2.1) + 0.2 * lit(toward(&far, x, y, BROAD), 3.5);
            let stands = 0.08 * lit((h - above[i]) / 40.0, 1.0);
            let high = 0.12 * (h / 400.0).clamp(0.0, 1.0);
            out[i] = 1.0 + slope + stands + high;
        }
    }
    out
}

/// `of`, `side` a side, each the mean of the nine about it.
fn smoothed(of: &[f32], side: usize) -> Vec<f32> {
    let mut out = vec![0.0; of.len()];
    for y in 0..side {
        for x in 0..side {
            let (mut sum, mut n) = (0.0, 0.0);
            for v in y.saturating_sub(1)..=(y + 1).min(side - 1) {
                for u in x.saturating_sub(1)..=(x + 1).min(side - 1) {
                    sum += of[v * side + u];
                    n += 1.0;
                }
            }
            out[y * side + x] = sum / n;
        }
    }
    out
}
