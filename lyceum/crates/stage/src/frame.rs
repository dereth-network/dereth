//! What the card is told of one picture: where it is seen from, the month, and how everything in
//! it looks.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};

use crate::land::{Land, BLOCK, ROAD};
use crate::lens::{landblock, Lens};
use crate::look::{Look, Paint, Place};

/// The place that stands for the outdoors.
const OUTDOORS: u32 = u32::MAX;

/// Higher above the ground than anything stands.
const EVERYTHING: f32 = 1e9;

/// The bits of [`Frame::shows`].
pub(crate) mod show {
    pub const GHOSTS: u32 = 1;
    pub const LAND: u32 = 2;
    pub const BUILDINGS: u32 = 4;
    pub const OBJECTS: u32 = 8;
    pub const GROWTH: u32 = 16;
    pub const GRID: u32 = 32;
    /// Something is selected.
    pub const OUTLINES: u32 = 64;
    /// Some things are faint.
    pub const FAINT: u32 = 128;
    /// Only marked land keeps its colors.
    pub const ALONE: u32 = 256;
}

/// What the card holds of the world's things.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Things {
    pub slots: usize,
    /// Whether any is selected, and whether some may be faint.
    pub chosen: bool,
    pub faint: bool,
    /// Whether any land is marked.
    pub marked: bool,
    /// Where in the row of bits that of the rooms in buildings begins.
    pub housed: usize,
}

/// One picture's facts, laid out as the shaders read them.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Frame {
    clip: [[f32; 4]; 4],
    planes: [[f32; 4]; 4],
    /// The camera's directions. With them: how many points a meter covers ([`Lens::scale`]),
    /// whether the camera is flat, and how many points the screen's own unit has.
    right: [f32; 4],
    up: [f32; 4],
    ahead: [f32; 4],
    /// The eye in the meters of `block`, and whether the edges of the land's patches hang down to
    /// close the gaps between coarse ones and fine: not for an eye under the land, which would
    /// see them, nor for a flat camera, to which all are alike.
    eye: [f32; 4],
    /// Toward the light.
    light: [f32; 4],
    /// The cut, in meters around the eye, and how high above the ground everything is cut off.
    low: [f32; 4],
    high: [f32; 4],
    /// The colors of roads, and of what lies behind everything.
    road: [f32; 4],
    sky: [f32; 4],
    size: [f32; 2],
    /// The landblock the eye is over, which may be off the map.
    block: [i32; 2],
    month: u32,
    place: u32,
    pub shows: u32,
    /// How many slots there are.
    slots: u32,
    /// Where in the row of bits that of the rooms in buildings begins, and what is laid over
    /// marked land; the rest is nothing.
    housed: [u32; 4],
    /// For each when its tint, and 1 when it is shown.
    whens: [[u32; 4]; 7],
    /// Two kinds each: its marker's color with whether it is shown, and its tint.
    kinds: [[u32; 4]; 128],
    heights: [[f32; 4]; 64],
}

impl Frame {
    /// The facts of the picture of `land` and what is in `things` that `look` asks for through
    /// `lens`.
    pub fn new(look: &Look, lens: &Lens, land: &Land, things: &Things) -> Self {
        let side = f64::from(BLOCK);
        let block = (lens.eye.truncate() / side)
            .floor()
            .clamp(glam::DVec2::splat(-1e6), glam::DVec2::splat(1e6));
        let eye = lens.eye - (block * side).extend(0.0);
        let (under, at) = landblock(lens.eye);
        let over = at.z >= land.ground(under, at.x, at.y).0;
        let bit = |on: bool, bit: u32| if on { bit } else { 0 };
        let own = &look.own;
        let kind = |i: usize| {
            let k = look.kinds.get(i).copied().unwrap_or_default();
            let [r, g, b] = k.marker;
            [
                u32::from_le_bytes([r, g, b, u8::from(k.shown)]),
                u32::from_le_bytes(k.tint),
            ]
        };
        let tint = |p: Paint| u32::from_le_bytes(p);
        let around = |at: DVec3| {
            let far = DVec3::splat(1e9);
            (at.clamp(-far, far) - lens.eye)
                .as_vec3()
                .extend(0.0)
                .to_array()
        };
        let with = |v: DVec3, w: f64| v.as_vec3().extend(narrow(w)).to_array();
        Self {
            clip: lens.clip().to_cols_array_2d(),
            planes: lens.planes().map(|p| p.to_array()),
            right: with(lens.right, lens.scale),
            up: with(lens.up, f64::from(u8::from(lens.flat))),
            ahead: with(lens.ahead, f64::from(look.density)),
            eye: with(eye, f64::from(u8::from(!lens.flat && over))),
            light: light(lens).extend(0.0).to_array(),
            low: {
                let [x, y, z, _] = around(look.cut.low);
                [x, y, z, look.cut.above_ground.unwrap_or(EVERYTHING)]
            },
            high: around(look.cut.high),
            road: land.grounds[ROAD].map(|c| f32::from(c) / 255.0),
            sky: match (look.place, lens.flat) {
                (Place::Dungeon(_), _) => [0.095, 0.105, 0.12, 1.0],
                (Place::Outdoors, true) => [0.13, 0.145, 0.165, 1.0],
                (Place::Outdoors, false) => [0.72, 0.78, 0.83, 1.0],
            },
            size: lens.size.as_vec2().to_array(),
            block: block.as_ivec2().to_array(),
            month: u32::from(look.month),
            place: match look.place {
                Place::Outdoors => OUTDOORS,
                Place::Dungeon(block) => u32::from(block),
            },
            shows: bit(look.ghosts, show::GHOSTS)
                | bit(own.land, show::LAND)
                | bit(own.buildings, show::BUILDINGS)
                | bit(own.objects, show::OBJECTS)
                | bit(own.growth, show::GROWTH)
                | bit(look.grid, show::GRID)
                | bit(things.chosen, show::OUTLINES)
                | bit(things.faint, show::FAINT)
                | bit(look.alone && things.marked, show::ALONE),
            slots: u32::try_from(things.slots).unwrap_or(u32::MAX),
            housed: [
                u32::try_from(things.housed).unwrap_or(0),
                tint(look.marked),
                0,
                0,
            ],
            whens: look.whens.map(|w| [tint(w.tint), u32::from(w.shown), 0, 0]),
            kinds: std::array::from_fn(|i| {
                let ([a, b], [c, d]) = (kind(2 * i), kind(2 * i + 1));
                [a, b, c, d]
            }),
            heights: std::array::from_fn(|i| std::array::from_fn(|j| land.heights[4 * i + j])),
        }
    }
}

/// Toward the light: over the viewer's left shoulder, and always well above, so that whichever
/// way a camera is turned the sides it sees differ and level ground looks the same.
fn light(lens: &Lens) -> Vec3 {
    let level = |v: DVec3| DVec3::new(v.x, v.y, 0.0).normalize_or_zero();
    let away = if lens.ahead.z.abs() > 0.999 {
        // Straight down or up there is no ahead: light from the picture's upper left.
        lens.up
    } else {
        -level(lens.ahead)
    };
    (level(lens.right) * -0.45 + away * 0.42 + DVec3::Z * 0.8)
        .normalize()
        .as_vec3()
}

fn narrow(v: f64) -> f32 {
    // LINT-OK: a length or a count of points.
    #[allow(clippy::cast_possible_truncation)]
    let v = v as f32;
    v
}
