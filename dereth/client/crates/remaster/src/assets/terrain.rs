//! The ground's surface: retail's per-vertex normals of a block's drawn grid, and each drawn cell's
//! picture.

use super::{Kind, TextureKey};
use crate::scene::Terrain;

/// How short a summed normal may be before it is taken as straight up.
const SHORT: f32 = 2.0e-4;

/// The most overlays one cell's splat blends.
pub const SPLAT_OVERLAYS: usize = 5;

/// One ground cell's picture as retail composites it, kept as its layers so they are blended per
/// pixel: the base tile, repeated `base_tiling` times across the cell, then each overlay in turn.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Splat {
    pub base: Option<TextureKey>,
    pub base_tiling: u32,
    /// The terrain type the base's picture is of, when it is of one.
    pub base_ground: Option<u32>,
    /// The base's normal and surface pictures, when a pack's ground brings them.
    pub base_maps: Option<GroundMaps>,
    /// The retail picture the pack's base replaces, for its broad patches.
    pub base_broad: Option<BroadPicture>,
    pub overlays: Vec<SplatOverlay>,
    /// What each layer lays on steep ground, the base's first, then each overlay's in turn; empty
    /// where nothing is laid by the slope.
    pub slopes: Vec<LayerSlopes>,
    /// What a pack's ground lays by the water; `None` where no pack's ground is drawn.
    pub bank: Option<SplatBank>,
}

/// A retail ground's picture, kept under the pack's material that replaces it: the material is laid
/// out in its broad patches of light, dark and color, so the ground keeps its character from afar.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BroadPicture {
    pub picture: TextureKey,
    /// Its repeats across a cell.
    pub tiling: u32,
}

/// What a pack's ground lays by the water, while the water is drawn over its bed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SplatBank {
    /// The grass grown in over a muddy bank.
    pub grass: SteepTile,
    /// The land beside the water, laid in place of retail's water ground at its edge and above it,
    /// and whether that land is mud.
    pub land: SteepTile,
    pub land_is_mud: bool,
    /// The bed well inside the water.
    pub bed: SteepTile,
}

/// What a pack's ground lays in a layer's place on steep ground.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct LayerSlopes {
    /// Where it is steep, and where it is steeper; `None` where the layer is not the pack's.
    pub scree: Option<SteepTile>,
    pub rock: Option<SteepTile>,
    /// Whether the layer is snow or ice, which keep most of their own look.
    pub snow: bool,
}

/// A picture laid on steep ground, its maps, and whether it is the ground's own material for its
/// slopes rather than the generic scree or rock.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SteepTile {
    pub tile: TextureKey,
    pub tiling: u32,
    pub maps: Option<GroundMaps>,
    pub own: bool,
}

/// A ground layer's maps beyond its picture, laid as its picture is: a normal picture (its red and
/// green the normal's lean along the picture's first coordinate and up its rows) and a surface
/// picture (its red the roughness), each optional, and how strongly the normal is bent; and a
/// detail picture, a fine grain multiplied in at twice its value close by, with its own repeats
/// and strength.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroundMaps {
    pub normal: Option<TextureKey>,
    pub surface: Option<TextureKey>,
    /// The normal's strength, in thousandths: 1000 as it was made.
    pub normal_scale: u32,
    pub detail: Option<TextureKey>,
    /// The detail picture's repeats across a ground cell, in thousandths.
    pub detail_repeats: u32,
    /// How strongly the detail picture changes the ground, in thousandths: 1000 as it was made.
    pub detail_strength: u32,
}

/// Where the presentation's own pebbles may lie: on each terrain type's ground, its flat and its
/// slopes, and along the road's edges. Everywhere, unless the ground drawn there keeps them off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PebbleGrounds {
    /// By terrain type.
    pub types: [bool; 32],
    /// Along the road's edges.
    pub road: bool,
}

impl Default for PebbleGrounds {
    fn default() -> Self {
        Self {
            types: [true; 32],
            road: true,
        }
    }
}

/// One layer of a [`Splat`]: where its alpha map keeps what is beneath it (alpha 1) and where it
/// lays its tile (alpha 0). The alpha map spans the cell once, turned by `rotation` quarter turns;
/// the tile repeats `tiling` times across the cell. A missing tile lays retail's debug green.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SplatOverlay {
    pub alpha: TextureKey,
    pub rotation: u8,
    /// For a road's layer, the road's corners (bit 1 south-west, 2 south-east, 4 north-east, 8
    /// north-west), 0 for any other: on a grid finer than a square a cell, a square lays the part
    /// of a road's alpha map that its cell's own square at those corners would, as the composite
    /// does.
    pub road: u8,
    pub tile: Option<TextureKey>,
    pub tiling: u32,
    /// The terrain type the tile's picture is of, when it is of one (the road's for a road).
    pub ground: Option<u32>,
    /// The tile's normal and surface pictures, when a pack's ground brings them.
    pub maps: Option<GroundMaps>,
    /// The retail picture the pack's tile replaces, for its broad patches.
    pub broad: Option<BroadPicture>,
}

/// The terrain variants a type can carry (a terrain word's bits 7-10), its own the first.
pub const VARIANTS: usize = 16;

/// Each terrain type's color far off, and each of its variants': row `type + 32 * variant`,
/// [`VARIANTS`] times 32 rows. A variant the ground gives no picture of its own has its type's.
pub type GroundColors = Vec<[f32; 4]>;

/// The splat a ground cell's merge key draws: the key without its detail level, which changes the
/// composite's size and nothing of its layers.
#[must_use]
pub const fn splat_key(merge_key: u64) -> u64 {
    merge_key & !0xF000_0000
}

/// One drawn ground cell: its picture, the quarter turns its corners' texture coordinates are
/// rotated by, and its kind (water when every corner is).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TerrainCell {
    pub texture: TextureKey,
    pub rotation: u8,
    pub kind: Kind,
}

/// The terrain words at the four corners of drawn cell `(i, j)` of a grid of `side` cells, SW,
/// SE, NE and NW, from the block's full-detail words, `full` squares a side (9 × 9 words, 8
/// squares, on the default grid).
#[must_use]
pub fn cell_corners(words: &[u16], full: usize, side: usize, i: usize, j: usize) -> [u16; 4] {
    let full = full.max(1);
    let step = full / side.clamp(1, full);
    let n = full + 1;
    let at = |x: usize, y: usize| words.get(x * step * n + y * step).copied().unwrap_or(0);
    [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]
}

/// One block's ground surface.
#[derive(Debug, Clone, PartialEq)]
pub struct TerrainSurface {
    /// One per vertex of the block's [`Terrain`], in its order: the normal retail lights the
    /// vertex with.
    pub normals: Vec<[f32; 3]>,
    /// One per drawn cell, in the terrain's cell order.
    pub cells: Vec<TerrainCell>,
}

/// The two triangles cell `(i, j)` of a grid of `side` cells is drawn as, as vertex indices: SW,
/// SE, NE and NW of a cell cut from its south-west corner to its north-east one, and SW, SE, NW,
/// NE, NW, SE of one cut the other way, each wound counter-clockwise seen from above.
#[must_use]
pub fn cell_triangles(side: usize, i: usize, j: usize, cut: bool) -> [[usize; 3]; 2] {
    let v = |a: usize, b: usize| a * (side + 1) + b;
    let (sw, se, ne, nw) = (v(i, j), v(i + 1, j), v(i + 1, j + 1), v(i, j + 1));
    if cut {
        [[sw, se, ne], [sw, ne, nw]]
    } else {
        [[sw, se, nw], [ne, nw, se]]
    }
}

/// A triangle's unit normal: `(b − a) × (c − a)`, divided by its length, worked as the client
/// works a land triangle's plane, to the bit; straight up for a triangle with no area.
fn plane_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    use dereth_primitives::shape::{Plane, PlaneArithmetic};
    use dereth_primitives::Vec3;
    let v = |p: [f32; 3]| Vec3::new(p[0], p[1], p[2]);
    let n = Plane::of_triangle(v(a), v(b), v(c), PlaneArithmetic::Double).normal;
    [n.x, n.y, n.z]
}

/// Retail's per-vertex normals of a block's drawn grid: at each vertex the sum of the unit normals
/// of the triangles that use it, within the block alone, divided by its length (straight up when
/// it is shorter than 0.0002). Every triangle weighs the same, whatever its area, and a vertex on
/// the block's edge sees only the block's own triangles, as retail lights it.
#[must_use]
pub fn normals(t: &Terrain) -> Vec<[f32; 3]> {
    let side = usize::from(t.side);
    let at = |i: usize| -> [f32; 3] { t.vertices.get(i).map_or([0.0; 3], |v| [v.x, v.y, v.z]) };
    let mut sum = vec![[0.0f32; 3]; t.vertices.len()];
    for i in 0..side {
        for j in 0..side {
            let cut = t.cuts.get(i * side + j).copied().unwrap_or(false);
            for tri in cell_triangles(side, i, j, cut) {
                let n = plane_normal(at(tri[0]), at(tri[1]), at(tri[2]));
                for &k in &tri {
                    if let Some(s) = sum.get_mut(k) {
                        s[0] += n[0];
                        s[1] += n[1];
                        s[2] += n[2];
                    }
                }
            }
        }
    }
    sum.into_iter()
        .map(|s| {
            let len = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
            if len < SHORT {
                [0.0, 0.0, 1.0]
            } else {
                let inv = 1.0 / len;
                [s[0] * inv, s[1] * inv, s[2] * inv]
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (experimental)
    use super::*;
    use glam::Vec3;

    fn grid(side: u8, height: impl Fn(usize, usize) -> f32, cut: bool) -> Terrain {
        let n = usize::from(side);
        let step = 192.0 / f32::from(side);
        let mut vertices = Vec::new();
        for i in 0..=n {
            for j in 0..=n {
                #[allow(clippy::cast_precision_loss)] // grid indices, at most 8
                vertices.push(Vec3::new(i as f32 * step, j as f32 * step, height(i, j)));
            }
        }
        Terrain {
            side,
            vertices,
            cuts: vec![cut; n * n],
            words: vec![0; 81],
            steps: 1,
        }
    }

    /// **A triangle's normal is worked as the client works a land triangle's plane, to the last
    /// bit**: on this steep triangle a float at every step lands one bit off in x and y.
    #[test]
    fn a_triangles_normal_is_the_clients_to_the_last_bit() {
        let n = plane_normal([48.0, 24.0, 43.5], [72.0, 24.0, 0.5], [48.0, 48.0, 46.0]);
        assert_eq!(n, [0.872_074_6, -0.050_702_013, 0.486_739_34]);
    }

    /// **Flat ground's normals are straight up, and a uniform slope's are its plane's normal at
    /// every vertex**, inside the block and on its edges, whichever way the cells are cut.
    #[test]
    fn flat_and_evenly_sloped_ground_has_its_planes_normal_everywhere() {
        for cut in [false, true] {
            for n in normals(&grid(8, |_, _| 12.0, cut)) {
                assert_eq!(n, [0.0, 0.0, 1.0]);
            }
            // A rise of 6 m a 24 m cell eastward: the normal leans west.
            let slope = grid(
                8,
                |i, _| {
                    #[allow(clippy::cast_precision_loss)]
                    let x = i as f32;
                    x * 6.0
                },
                cut,
            );
            let want = Vec3::new(-6.0, 0.0, 24.0).normalize();
            for n in normals(&slope) {
                let d = Vec3::from(n) - want;
                assert!(d.length() < 1e-6, "{n:?} against {want:?}");
            }
        }
    }

    /// **A drawn cell's corners are its own on the block's grid**: on a grid of three steps a land
    /// cell (25 × 25 words), a cell of the full-detail grid takes the words of its own square's
    /// corners, and a cell of a coarser one every second, fourth or eighth square's; on the default
    /// grid's 9 × 9, the land cell's.
    #[test]
    fn a_cells_corners_are_its_own_squares_on_the_blocks_grid() {
        let fine: Vec<u16> = (0..25 * 25)
            .map(|k| u16::try_from(k).unwrap_or(0))
            .collect();
        let at = |x: u16, y: u16| x * 25 + y;
        assert_eq!(
            cell_corners(&fine, 24, 24, 5, 7),
            [at(5, 7), at(6, 7), at(6, 8), at(5, 8)]
        );
        assert_eq!(
            cell_corners(&fine, 24, 12, 5, 7),
            [at(10, 14), at(12, 14), at(12, 16), at(10, 16)]
        );
        assert_eq!(
            cell_corners(&fine, 24, 3, 2, 1),
            [at(16, 8), at(24, 8), at(24, 16), at(16, 16)]
        );
        let retail: Vec<u16> = (0..81).collect();
        assert_eq!(cell_corners(&retail, 8, 8, 3, 4), [31, 40, 41, 32]);
        assert_eq!(cell_corners(&retail, 8, 4, 1, 2), [22, 40, 42, 24]);
    }

    /// **Each triangle weighs the same, whatever its size, and the block's edge sees only the
    /// block**: a single raised vertex in a corner leans the corner's normal by its one or two
    /// triangles alone.
    #[test]
    fn each_incident_triangle_counts_once_and_the_block_edge_sees_only_its_own() {
        let t = grid(1, |i, j| if (i, j) == (1, 1) { 24.0 } else { 0.0 }, true);
        let n = normals(&t);
        // Cut from SW to NE, the north-east corner is in both triangles; the south-east one is in
        // the first alone, whose plane rises toward the north-east corner.
        let tri0 = plane_normal([0.0, 0.0, 0.0], [192.0, 0.0, 0.0], [192.0, 192.0, 24.0]);
        assert!(
            (Vec3::from(n[2]) - Vec3::from(tri0)).length() < 1e-6,
            "the south-east corner takes its one triangle: {:?} against {tri0:?}",
            n[2]
        );
        let tri1 = plane_normal([0.0, 0.0, 0.0], [192.0, 192.0, 24.0], [0.0, 192.0, 0.0]);
        let sum = Vec3::from(tri0) + Vec3::from(tri1);
        let both = sum / sum.length();
        assert!((Vec3::from(n[3]) - both).length() < 1e-7);
        assert!((Vec3::from(n[0]) - both).length() < 1e-7);
    }
}
