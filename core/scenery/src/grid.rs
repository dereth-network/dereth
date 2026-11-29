//! Scenery grown at a terrain grid's vertices.
//!
//! A world with no scenery layer grows its scenery from its terrain: each vertex of a landblock's
//! full-detail grid (nine a side, a cell apart, across the 192 m block) picks one of the scenes
//! its terrain offers, and the scene's objects are placed about the vertex, turned and scaled,
//! and kept only where the placement rules allow. Scenery is not stored per landblock: it is
//! **generated** from a hash of global vertex coordinates so that every client and the server put
//! the same tree in the same spot.
//!
//! What the scenes stand on comes from a [`GridGround`], the [`Ground`] the layer's generator
//! uses: the triangle under a point, the road, and the height the grid sets on a triangle. The
//! scenes each vertex chooses among come from [`GridScenes`].
//!
//! Two facts govern this file.
//!
//! * **ACE follows the client here, with one exception.** Its hashes, its strict block bounds,
//!   its road test, its slope test, its slope alignment and its four-way within-block test are
//!   the client's; where an out-of-range scene index makes the client skip the vertex, ACE
//!   clamps the index to 0.
//! * Scene generation returns immediately unless the landblock is at full detail, so
//!   **LOD blocks carry no scenery at all**. The caller, which holds the block's detail, applies
//!   that guard.
//!
//! Every hash is 32-bit wrapping signed multiply/add, reinterpreted **unsigned** and scaled by
//! 2⁻³² — never a 64-bit intermediate. A different constant or a signed conversion moves the entire
//! world's scenery, and it looks plausible.

use dereth_primitives::frame::{localtoglobal, set_heading, vector_get_heading, V3};
use dereth_primitives::num::math;
use dereth_primitives::{CellId, DataId, Frame, LandblockId, Vec3};

use crate::grow::{Facet, Ground};

/// A landblock side, meters.
pub const BLOCK_LENGTH: f32 = 192.0;

/// One cell of the grid, meters.
pub const CELL_SIZE: f32 = 24.0;

/// The grid's vertices along a landblock side, indexed `x * 9 + y` — **x major**.
pub const SIDE_VERTEX_COUNT: usize = 9;

/// 2⁻³². The client's literal is `2.3283064e-10`.
pub const INV_2_32: f32 = 2.328_306_4e-10;

/// A `usize` index as `u32`, saturating.
fn u32_of(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

/// A `usize` index as `i32`, saturating.
fn i32_of(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// An `i32` index as `u16`; negative saturates to 0.
fn u16_of_i32(v: i32) -> u16 {
    u16::try_from(v).unwrap_or(0)
}

/// `(uint32)v * 2^-32` — the *unsigned* reinterpretation of a 32-bit product, as a float in
/// `[0, 1)`. Doing this signed, or through a 64-bit intermediate, moves every tree.
#[inline]
#[must_use]
pub fn unit(v: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)] // the loss is the client's; it converts u32 to float too
    {
        (v as f32) * INV_2_32
    }
}

/// The per-object placement hash shared by the placement, frame and scale steps:
///
/// ```text
/// hash(gx, gy, s) = (uint32)(gy*0x6C1AC587 - (gx*gy*0x5111BFEF + 0x70892FB7)*s
///                            + gx*(-0x421BE3BD)) * 2^-32
/// ```
///
/// The retail scene fetch hoists the three terms, kept here as `cell_x_mat`, `cell_y_mat` and
/// `cell_mat`.
#[inline]
#[must_use]
pub fn scenery_hash(gx: i32, gy: i32, salt: u32) -> f32 {
    let (gx, gy) = (gx as u32, gy as u32);
    let cell_x_mat = gx.wrapping_mul(0xBDE4_1C43); // gx * -0x421BE3BD
    let cell_y_mat = gy.wrapping_mul(0x6C1A_C587);
    let cell_mat = gx
        .wrapping_mul(gy)
        .wrapping_mul(0x5111_BFEF)
        .wrapping_add(0x7089_2FB7);
    unit(
        cell_y_mat
            .wrapping_sub(cell_mat.wrapping_mul(salt))
            .wrapping_add(cell_x_mat),
    )
}

/// The salts, each named for the operation that uses it.
pub mod salt {
    /// Scenery generation's frequency draw: `noise = hash(gx, gy, 0x5B67 + k)`.
    pub const FREQ: u32 = 0x5B67;
    /// Placement displacement along x.
    pub const DISPLACE_X: u32 = 0xB2CD;
    /// Placement displacement along y.
    pub const DISPLACE_Y: u32 = 0x1_1C0F;
    /// Placement heading.
    pub const ROTATION: u32 = 0xF697;
    /// Scale exponent: the scale step hashes the object index plus this, and scales by
    /// `pow(max / min, r) * min`.
    pub const SCALE: u32 = 0x7F51;
}

/// The scene fetch's scene-index hash, which uses a **different** first constant
/// (`0x2A7F2B89`, not `0x5111BFEF`) and a different tail:
///
/// ```text
/// v = (gx*0x2A7F2B89 + 0x6C1AC587)*gy + gx*(-0x421BE3BD) + 0x7F8CDA01
/// sceneIndex = (int)floor(((uint32)v * 2^-32) * count)
/// ```
///
/// Only evaluated when `count != 1`; a single-scene list takes index 0 without hashing.
#[must_use]
pub fn scene_index(gx: i32, gy: i32, count: usize) -> usize {
    if count == 1 {
        return 0;
    }
    let (gxu, gyu) = (gx as u32, gy as u32);
    let v = gxu
        .wrapping_mul(0x2A7F_2B89)
        .wrapping_add(0x6C1A_C587)
        .wrapping_mul(gyu)
        .wrapping_add(gxu.wrapping_mul(0xBDE4_1C43))
        .wrapping_add(0x7F8C_DA01);
    #[allow(clippy::cast_precision_loss)]
    let f = unit(v) * (count as f32);
    let i = dereth_primitives::num::floor_to_i32(f);
    i.max(0) as usize
}

/// One object of a scene, with its placement rules: the scene record's object, as the grid
/// reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridObject {
    /// The object placed: a setup or a graphics object.
    pub obj_id: DataId,
    /// Its frame about the vertex, before displacement, the quadrant flip and the turn.
    pub base_loc: Frame,
    /// The chance it is placed at all.
    pub freq: f32,
    /// How far it is displaced along x and along y, by hash; nothing when not positive.
    pub displace_x: f32,
    pub displace_y: f32,
    pub min_scale: f32,
    pub max_scale: f32,
    /// The most it is turned, degrees.
    pub max_rot: f32,
    /// The ground's normal height it accepts, both bounds inclusive.
    pub min_slope: f32,
    pub max_slope: f32,
    /// Nonzero to face down the slope instead of turning by hash.
    pub align: i32,
    /// Nonzero for a spot the server fills ([`SceneSlot`]), which the client never grows.
    pub weenie_obj: i32,
}

/// One placed object, as the client's static-object add would have received it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedScenery {
    /// Graphics-object id passed to object creation.
    pub gfxobj: DataId,
    /// Block-local frame: origin in `[0, 192)²` with z dropped onto the terrain plane.
    pub frame: Frame,
    pub scale: f32,
    /// The outdoor cell the object was added to.
    pub cell: CellId,
    /// The grid vertex whose scene placed the object, as an index into the landblock's terrain
    /// words (`i * 9 + j`): that word's terrain type and scene type chose the scene.
    pub vertex: usize,
}

/// The slope check for a scenery object.
///
/// The retail client tests `min_slope <= n && ((n < max_slope) != (n == max_slope))`, and that
/// second clause is `n <= max_slope` written the long way — so **both bounds are inclusive**.
/// An earlier description printed it as `min_slope <= N.z < max_slope`; that description was
/// corrected.
#[must_use]
pub fn check_slope(obj: &GridObject, normal_z: f32) -> bool {
    obj.min_slope <= normal_z && normal_z <= obj.max_slope
}

/// The scale step:
/// `min_scale == max_scale ? max_scale : pow(max_scale/min_scale, hash) * min_scale`.
#[must_use]
pub fn scale_obj(obj: &GridObject, gx: i32, gy: i32, k: usize) -> f32 {
    if obj.min_scale == obj.max_scale {
        return obj.max_scale;
    }
    // LINT-OK: k indexes a scene's object list, far inside u32.
    let r = scenery_hash(gx, gy, salt::SCALE.wrapping_add(u32_of(k)));
    math::powf(obj.max_scale / obj.min_scale, r) * obj.min_scale
}

/// Compute displacement inside the cell and apply the quadrant flip.
///
/// Returns the cell-local `(x, y, z)` before the `+ i*24, + j*24` cell offset the caller adds.
#[must_use]
pub fn place(obj: &GridObject, gx: i32, gy: i32, k: usize) -> Vec3 {
    // LINT-OK: k indexes a scene's object list, far inside u32.
    let k = u32_of(k);
    let mut x = obj.base_loc.origin.x;
    let mut y = obj.base_loc.origin.y;
    let z = obj.base_loc.origin.z;
    if obj.displace_x > 0.0 {
        x += scenery_hash(gx, gy, salt::DISPLACE_X.wrapping_add(k)) * obj.displace_x;
    }
    if obj.displace_y > 0.0 {
        y += scenery_hash(gx, gy, salt::DISPLACE_Y.wrapping_add(k)) * obj.displace_y;
    }
    // The quadrant flip has its own hash, with no per-object salt.
    let (gxu, gyu) = (gx as u32, gy as u32);
    let q = unit(
        gyu.wrapping_mul(0x6C1A_C587)
            .wrapping_sub(gxu.wrapping_mul(gyu.wrapping_mul(0x6F7B_D965).wrapping_add(0x421B_E3BD)))
            .wrapping_sub(0x17FC_EDFD),
    );
    let (x, y) = if q < 0.25 {
        (x, y)
    } else if q < 0.5 {
        (-y, x)
    } else if q < 0.75 {
        (-x, -y)
    } else {
        (y, -x)
    };
    Vec3::new(x, y, z)
}

/// Build the placed frame: copy `base_loc`, move the origin to the placed point, and
/// (when `max_rot > 0`) set the heading from the rotation hash. `max_rot` is in **degrees**; ACE
/// multiplies the same expression by `0.0174533`.
#[must_use]
pub fn get_obj_frame(obj: &GridObject, gx: i32, gy: i32, k: usize, p: Vec3) -> Frame {
    let mut f = Frame::new(p, obj.base_loc.rotation);
    if obj.max_rot > 0.0 {
        // LINT-OK: k indexes a scene's object list, far inside u32.
        let r = scenery_hash(gx, gy, salt::ROTATION.wrapping_add(u32_of(k)));
        set_heading(&mut f, r * obj.max_rot);
    }
    f
}

/// When `align != 0`, copy `base_loc`, move the origin, and turn the object to face down the
/// slope of the ground whose unit normal is `normal`.
///
/// Only the heading changes: the downhill direction is the negated polygon normal's horizontal
/// part, and the heading step keeps the frame's own forward tilt (`base_loc`'s), so the object is
/// turned about the vertical and **not** pitched to lie along the slope. Level ground has no
/// downhill direction and gives heading 0. `orient` is serialized but read by nothing, so `align`
/// is the only field that matters.
#[must_use]
pub fn obj_align(obj: &GridObject, normal: Vec3, p: Vec3) -> Frame {
    let mut f = Frame::new(p, obj.base_loc.rotation);
    let mut downhill = Vec3::new(-normal.x, -normal.y, 0.0);
    let heading = if downhill.normalize_check_small() {
        0.0
    } else {
        vector_get_heading(downhill)
    };
    set_heading(&mut f, heading);
    f
}

/// The block-bounds half of the within-block test: a point, with a clearance `radius`, is inside
/// the 192 m block when `radius <= x < 192 - radius` on both axes (inclusive at the near edges,
/// strict at the far ones).
#[must_use]
pub fn within_block(p: Vec3, radius: f32) -> bool {
    radius <= p.x && radius <= p.y && p.x < BLOCK_LENGTH - radius && p.y < BLOCK_LENGTH - radius
}

/// What the within-block test reads of an object, in object space and at the object's own size:
/// the test runs on the placed frame **before** the object is scaled, so nothing here is scaled.
///
/// For a setup this is the setup's cylinders, spheres and sorting sphere, plus whether any part's
/// graphics object carries a physics mesh. A bare graphics-object id is wrapped in a one-part
/// setup with no cylinders and no spheres whose sorting sphere is the mesh's physics sphere (its
/// drawing sphere when it has no physics mesh), so it can only take the mesh or the origin arm.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WithinBlockShape {
    /// Some part's graphics object carries a physics mesh. (Not the setup record's own
    /// physics flag, which the test never reads.)
    pub physics_mesh: bool,
    /// Every cylinder's low point and radius.
    pub cylinders: Vec<(Vec3, f32)>,
    /// The setup lists at least one collision sphere.
    pub has_spheres: bool,
    /// The sorting sphere's centre and radius.
    pub sorting_sphere: (Vec3, f32),
}

impl WithinBlockShape {
    /// Whether the object, placed at `frame`, stays inside its block. The first arm that applies
    /// decides:
    ///
    /// 1. a physics mesh: the sorting sphere must clear every edge by its radius;
    /// 2. cylinders: **every** cylinder's low point must clear every edge by that cylinder's
    ///    radius, so a tree whose trunk stands inside is kept however far its canopy reaches;
    /// 3. collision spheres: the sorting sphere, as in arm 1;
    /// 4. nothing: the origin alone, with no clearance.
    #[must_use]
    pub fn within_block(&self, frame: &Frame) -> bool {
        let sorting = || {
            let (centre, radius) = self.sorting_sphere;
            within_block(localtoglobal(frame, centre), radius)
        };
        if self.physics_mesh {
            sorting()
        } else if !self.cylinders.is_empty() {
            self.cylinders
                .iter()
                .all(|&(low, radius)| within_block(localtoglobal(frame, low), radius))
        } else if self.has_spheres {
            sorting()
        } else {
            within_block(frame.origin, 0.0)
        }
    }
}

/// Outdoor cell index `1 + cellY + cellX*8` for a block-local point.
#[must_use]
pub fn outside_cell_index(x: f32, y: f32) -> u16 {
    let cx = dereth_primitives::num::floor_to_i32(x / CELL_SIZE).clamp(0, 7);
    let cy = dereth_primitives::num::floor_to_i32(y / CELL_SIZE).clamp(0, 7);
    // LINT-OK: both clamped to 0..=7.
    u16_of_i32(1 + cy + cx * 8)
}

/// The id of block `(block_x, block_y)`.
#[must_use]
pub fn block_id_of(block_x: i32, block_y: i32) -> LandblockId {
    // LINT-OK: a landblock id is two bytes, one per axis, each 0..=0xFE.
    LandblockId((u16_of_i32(block_x & 0xFF) << 8) | u16_of_i32(block_y & 0xFF))
}

/// What a landblock's grid scenery stands on, in the block's frame (meters from its south-west
/// corner, x east and y north): the [`Ground`] the layer's generator stands on, whose
/// [`Ground::facet_at`] is the grid's triangle under a point, carrying that triangle's own plane,
/// and whose [`Ground::on_road`] is the grid's road test; and the height the grid sets on it.
pub trait GridGround: Ground {
    /// The height the grid sets at `(x, y)` on `facet`, the triangle [`Ground::facet_at`] found
    /// there, or `None` where it sets none (a facet standing on its edge).
    fn height_on(&self, facet: &Facet, x: f32, y: f32) -> Option<f32>;
}

/// The scenes a landblock's grid vertices choose among.
pub trait GridScenes {
    /// How many scenes grid vertex `(i, j)` chooses among: 0 grows nothing there.
    fn scene_count(&self, i: usize, j: usize) -> usize;
    /// The objects of scene `index` of vertex `(i, j)`'s choices, in order, or `None` where it
    /// grows nothing (an index past the choices, or a scene that cannot be read).
    fn scene(&self, i: usize, j: usize, index: usize) -> Option<Vec<GridObject>>;
}

/// One server-placed spot in a landblock's scenes: an object of the vertex's scene marked as the
/// server's (`weenie_obj` set), which the client never grows, kept where the scene pass would
/// have kept it. Retail's server stood an outdoor encounter on such a spot, and only there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneSlot {
    /// The grid vertex whose scene holds the slot, as an index into the landblock's terrain words
    /// (`i * 9 + j`). An edge vertex is shared with the neighboring block, and the slot belongs to
    /// whichever block its placed point lands in.
    pub vertex: usize,
    /// The slot's index in its scene's object list. A scene can hold more than one slot, and the
    /// draws may keep several at one vertex, in this order.
    pub index: usize,
    /// Block-local frame: the placed point in `[0, 192)²` with z dropped onto the terrain plane,
    /// turned as the scene pass turns an object.
    pub frame: Frame,
    /// The outdoor cell the placed point is in.
    pub cell: CellId,
}

/// The scene pass's selection, shared by the scenery the client grows and the slots the server
/// fills: each of the full-detail grid's 81 vertices picks its scene, and `f` receives every
/// object of it that its frequency draw keeps, with the vertex `(i, j)`, its global vertex
/// `(gx, gy)` and the object's index in the scene.
fn for_each_drawn_object(
    scenes: &dyn GridScenes,
    block_x: i32,
    block_y: i32,
    mut f: impl FnMut(Drawn, &GridObject),
) {
    for i in 0..SIDE_VERTEX_COUNT {
        for j in 0..SIDE_VERTEX_COUNT {
            let count = scenes.scene_count(i, j);
            if count == 0 {
                continue;
            }
            // LINT-OK: index arithmetic over the 9x9 grid.
            let (gx, gy) = (block_x * 8 + i32_of(i), block_y * 8 + i32_of(j));
            let si = scene_index(gx, gy, count);
            let Some(scene) = scenes.scene(i, j, si) else {
                // No scene for an out-of-range index, and the vertex is skipped. ACE clamps to 0
                // here, which invents trees the client never places.
                continue;
            };

            for (k, obj) in scene.iter().enumerate() {
                // LINT-OK: k indexes a scene's object list, far inside u32.
                let noise = scenery_hash(gx, gy, salt::FREQ.wrapping_add(u32_of(k)));
                // The client's test is the negated `!(noise < obj.freq)`, not `noise >=
                // obj.freq`. The two differ on NaN, and the negated form is what shipped.
                #[allow(clippy::neg_cmp_op_on_partial_ord)]
                let rejected = !(noise < obj.freq);
                if rejected {
                    continue;
                }
                f(Drawn { i, j, gx, gy, k }, obj);
            }
        }
    }
}

/// A scene object its frequency draw kept: the grid vertex `(i, j)`, the global vertex
/// `(gx, gy)` and the object's index `k` in the scene.
#[derive(Clone, Copy)]
struct Drawn {
    i: usize,
    j: usize,
    gx: i32,
    gy: i32,
    k: usize,
}

/// Where a drawn object stands, or `None` when the scene pass drops it: its placed point must be
/// inside the block, off the road when `roads` asks, in a cell with no building, over a terrain
/// polygon whose slope the object allows. Returns the point on the ground, the polygon and the
/// outdoor cell index.
fn ground_point(
    ground: &dyn GridGround,
    has_building: &dyn Fn(u16) -> bool,
    obj: &GridObject,
    d: Drawn,
    roads: bool,
) -> Option<(Vec3, Facet, u16)> {
    let p = place(obj, d.gx, d.gy, d.k);
    #[allow(clippy::cast_precision_loss)] // i, j <= 8
    let mut p = Vec3::new(
        p.x + d.i as f32 * CELL_SIZE,
        p.y + d.j as f32 * CELL_SIZE,
        p.z,
    );
    // Filter 1: strict bounds, `0 <= x < 192` on both axes, as ACE has them too.
    if !(0.0..BLOCK_LENGTH).contains(&p.x) || !(0.0..BLOCK_LENGTH).contains(&p.y) {
        return None;
    }
    // Filter 2: roads.
    if roads && ground.on_road(p.x, p.y) {
        return None;
    }
    // Filter 3: no scenery in a cell that owns a building.
    let cell_index = outside_cell_index(p.x, p.y);
    if has_building(cell_index) {
        return None;
    }
    let facet = ground.facet_at(p.x, p.y)?;
    // Filter 4: slope, with inclusive bounds (ACE's slope test is the same).
    if !check_slope(obj, facet.normal.z) {
        return None;
    }
    p.z = ground.height_on(&facet, p.x, p.y)?;
    Some((p, facet, cell_index))
}

/// The placed frame of a drawn object standing at `p` on ground whose normal is `normal`: turned
/// to face downhill when the object aligns to the slope, else by its rotation draw.
fn drawn_frame(obj: &GridObject, d: Drawn, normal: Vec3, p: Vec3) -> Frame {
    if obj.align == 0 {
        get_obj_frame(obj, d.gx, d.gy, d.k, p)
    } else {
        obj_align(obj, normal, p)
    }
}

/// The landblock's scene fetch, for a block at full detail.
///
/// Iterates all **81 vertices** `(i, j)` — not the 64 cells — of the full-detail grid, and applies
/// all five filters in the client's order: strict bounds, the road, no building in the cell
/// (`has_building`, by outdoor cell index `1..=64`), [`check_slope`], within-block (`shape`,
/// what the test reads of the object an id makes; `None` is an object that cannot be made, and
/// nothing is placed for it). Entries with `weenie_obj != 0` are skipped before any of that,
/// because the server owns those ([`scene_slots`]).
#[must_use]
pub fn generate_scenery(
    ground: &dyn GridGround,
    scenes: &dyn GridScenes,
    block_x: i32,
    block_y: i32,
    has_building: &dyn Fn(u16) -> bool,
    shape: &dyn Fn(DataId) -> Option<WithinBlockShape>,
) -> Vec<PlacedScenery> {
    let mut out = Vec::new();
    let block_id = block_id_of(block_x, block_y);
    for_each_drawn_object(scenes, block_x, block_y, |d, obj| {
        if obj.weenie_obj != 0 {
            return;
        }
        let Some((p, facet, cell_index)) = ground_point(ground, has_building, obj, d, true) else {
            return;
        };
        let frame = drawn_frame(obj, d, facet.normal, p);
        // Filter 5: the object is made, then must stay within the block on the unscaled
        // frame (the scale is applied only to an object that passes). ACE runs the same
        // four-way test.
        let Some(shape) = shape(obj.obj_id) else {
            return;
        };
        if !shape.within_block(&frame) {
            return;
        }
        out.push(PlacedScenery {
            gfxobj: obj.obj_id,
            frame,
            scale: scale_obj(obj, d.gx, d.gy, d.k),
            cell: block_id.cell(cell_index),
            vertex: d.i * SIDE_VERTEX_COUNT + d.j,
        });
    });
    out
}

/// The landblock's live scene slots, for a block at full detail: the objects [`generate_scenery`]
/// skips as the server's, put through the same selection (scene pick and frequency draw) and kept
/// by the same placement filters (strict block bounds, no building in the cell, the slope check)
/// except the road test, which is the client's filter for what it grows. A slot carries no model,
/// so the within-block test reduces to the bounds.
///
/// An edge vertex is shared with the neighboring block, which draws the same object at the same
/// world point; the strict bounds keep it in exactly one of the two.
#[must_use]
pub fn scene_slots(
    ground: &dyn GridGround,
    scenes: &dyn GridScenes,
    block_x: i32,
    block_y: i32,
    has_building: &dyn Fn(u16) -> bool,
) -> Vec<SceneSlot> {
    let mut out = Vec::new();
    let block_id = block_id_of(block_x, block_y);
    for_each_drawn_object(scenes, block_x, block_y, |d, obj| {
        if obj.weenie_obj == 0 {
            return;
        }
        let Some((p, facet, cell_index)) = ground_point(ground, has_building, obj, d, false) else {
            return;
        };
        out.push(SceneSlot {
            vertex: d.i * SIDE_VERTEX_COUNT + d.j,
            index: d.k,
            frame: drawn_frame(obj, d, facet.normal, p),
            cell: block_id.cell(cell_index),
        });
    });
    out
}
