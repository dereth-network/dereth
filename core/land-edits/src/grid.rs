//! A landblock's vertices and its ground, on the land grid of the world.

use dereth_assets::world::CellLandblock;
use dereth_assets::Region;
use dereth_landscape::WorldGrid;
use dereth_primitives::land_grid::LandGrid;
use dereth_primitives::Quat;

use crate::rows::Rotation;
use crate::vertices::Field;

/// The world grid of land grid `land`: 255 landblocks a side, as every world has.
#[must_use]
pub const fn world_grid(land: LandGrid) -> WorldGrid {
    WorldGrid {
        land,
        ..WorldGrid::DEFAULT
    }
}

/// Vertex `(x, y)` of landblock `lb`'s grid: its height index and its terrain word, or `None` off
/// the block.
#[must_use]
pub fn vertex(lb: &CellLandblock, x: usize, y: usize) -> Option<(u8, u16)> {
    let side = 8 * lb.vertex_steps() + 1;
    if x >= side || y >= side {
        return None;
    }
    let i = x * side + y;
    Some((*lb.grid_height().get(i)?, *lb.grid_terrain().get(i)?))
}

/// A terrain word's ground: its type (bits 2-6) and its variant (bits 7-10, which a retail land
/// leaves clear). A terrain value is the two together, the type plus 32 times the variant, so
/// setting a type alone clears the variant.
pub const GROUND_BITS: u16 = 0x07FC;

/// The highest terrain value: type 31, variant 15.
pub const GROUND_MAX: u16 = 0x1FF;

/// Set one field of vertex `(x, y)` of landblock `lb`'s grid. A height set on a finer grid stands
/// at its table entry: the vertex's fine height is cleared. A vertex at a land cell corner is set
/// in the corner arrays too, which the readers that work per land cell read.
pub fn set(lb: &mut CellLandblock, x: usize, y: usize, field: Field, value: u16) {
    let steps = lb.vertex_steps();
    let side = 8 * steps + 1;
    if x >= side || y >= side {
        return;
    }
    let apply = |height: &mut u8, word: &mut u16| match field {
        Field::Height => *height = u8::try_from(value).unwrap_or(u8::MAX),
        Field::Road => *word = (*word & !0x0003) | (value & 0x3),
        Field::Terrain => *word = (*word & !GROUND_BITS) | ((value & GROUND_MAX) << 2),
        Field::Scene => *word = (*word & !0xF800) | ((value & 0x1F) << 11),
    };
    if let Some(d) = lb.dense.as_mut() {
        let i = x * side + y;
        apply(&mut d.height[i], &mut d.terrain[i]);
        if field == Field::Height {
            d.fine[i] = 0;
        }
    }
    if x.is_multiple_of(steps) && y.is_multiple_of(steps) {
        let i = (x / steps) * 9 + y / steps;
        apply(&mut lb.height[i], &mut lb.terrain[i]);
    }
}

/// The landblock that owns world vertex `(gx, gy)` of land grid `grid` when no file sets it yet,
/// and its local coordinates there: local 0 to one short of the block's squares inside a
/// landblock, so an east or north edge belongs to the next one; the world's own far edge to the
/// last.
#[must_use]
pub fn vertex_owner(grid: &LandGrid, gx: u32, gy: u32) -> (u16, u8, u8) {
    world_grid(*grid).owner(gx, gy)
}

/// The outdoor cell of landblock meters `(x, y)`, `1` to `0x40`.
#[must_use]
pub fn outdoor_cell(x: f32, y: f32) -> u32 {
    let cell = |v: f32| {
        u32::try_from(dereth_primitives::num::floor_to_i32(v / 24.0).clamp(0, 7)).unwrap_or(0)
    };
    1 + cell(x) * 8 + cell(y)
}

/// The quaternion of a heading: degrees clockwise from north, a turn about up. North is +y,
/// which a model faces unturned.
#[must_use]
pub fn heading_quat(degrees: f32) -> Quat {
    Quat::from_heading(degrees)
}

/// The quaternion a rotation names.
#[must_use]
pub fn quat_of(r: Rotation) -> Quat {
    match r {
        Rotation::Heading(h) => heading_quat(h),
        Rotation::Quat([w, x, y, z]) => Quat::new(w, x, y, z),
    }
}

/// The ground's height at landblock-local `(x, y)`: the plane of the terrain triangle under it,
/// as the client and the server split the square, on the region's land grid.
#[must_use]
pub fn ground(lb: &CellLandblock, region: &Region, landblock: u16, x: f32, y: f32) -> f32 {
    dereth_terrain::land::mesh::ground_height(lb, region, landblock, x, y)
}
