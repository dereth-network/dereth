//! From where a map is looked at: straight from above, from the front or a side, or freely; and
//! which part of the world.

use dereth_primitives::num::math;
use egui::{Pos2, Vec2};
use glam::{DVec2, DVec3};
use lyceum_stage::{Camera, Cut, Lens, Place, Side};
use serde::{Deserialize, Serialize};

use super::sight::World;

/// How much a free eye sees from top to bottom, in degrees.
const WIDE: f64 = 45.0;
/// How many meters of the world a picture is high at least and at most.
const NEAREST: f64 = 3.0;
const FARTHEST: f64 = 60_000.0;
/// The world's side, in meters.
const WORLD: f64 = 48_960.0;
/// How high a picture is at least that is to show some things among what is around them.
const AROUND: f64 = 40.0;

/// How far above the ground everything is cut off outdoors, step by step, in meters: above any
/// house, above a ground floor, and through it.
pub(super) const CUTS: [f32; 3] = [6.0, 3.0, 1.5];
/// How far below its floor a story begins: a floor isn't flat everywhere.
const BELOW: f64 = 0.5;

/// The side a map is looked at from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Way {
    Top,
    Front,
    Side,
    Free,
}

impl Way {
    pub const ALL: [Self; 4] = [Self::Top, Self::Front, Self::Side, Self::Free];

    /// What a button says for it, and what the pointer is told there.
    pub const fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Top => ("Top", "View from above"),
            Self::Front => ("Front", "View from the side, facing north"),
            Self::Side => ("Side", "View from the side, facing west"),
            Self::Free => ("Free", "Free camera. Right-drag to look around."),
        }
    }

    /// Whether it looks along the ground, so that what is before hides what is behind.
    pub const fn is_level(self) -> bool {
        matches!(self, Self::Front | Self::Side)
    }
}

/// Where a map is looked at, and from where.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Eye {
    pub way: Way,
    /// Quarter turns clockwise of a straight look.
    turns: u8,
    /// What is in the middle of the picture, and how many meters the picture is high there.
    #[serde(with = "point")]
    pub center: DVec3,
    pub height: f64,
    /// Where a free eye looks: in degrees clockwise from north, and how far up.
    heading: f64,
    pitch: f64,
}

impl Default for Eye {
    /// The whole island from above.
    fn default() -> Self {
        Self {
            way: Way::Top,
            turns: 0,
            center: DVec3::new(WORLD / 2.0, WORLD / 2.0, 0.0),
            height: 51_000.0,
            heading: 20.0,
            pitch: -40.0,
        }
    }
}

impl Eye {
    /// The camera of the view.
    pub fn camera(&self) -> Camera {
        let flat = |side| Camera::Flat {
            side,
            turns: self.turns,
            center: self.center,
            height: self.height,
        };
        match self.way {
            Way::Top => flat(Side::Top),
            Way::Front => flat(Side::Front),
            Way::Side => flat(Side::Side),
            Way::Free => {
                let (hs, hc) = math::sin_cos(self.heading.to_radians());
                let (ps, pc) = math::sin_cos(self.pitch.to_radians());
                let ahead = DVec3::new(pc * hs, pc * hc, ps);
                let far = self.height * 0.5 / math::tan((WIDE * 0.5).to_radians());
                Camera::Free {
                    eye: self.center - ahead * far,
                    heading: self.heading,
                    pitch: self.pitch,
                    fov: WIDE,
                }
            }
        }
    }

    /// How a point of a picture `size` points large sees.
    pub fn lens(&self, size: [u32; 2]) -> Lens {
        Lens::new(&self.camera(), size)
    }

    /// Where north is in the picture, in degrees clockwise from its top.
    pub fn north(&self) -> f64 {
        let lens = self.lens([1, 1]);
        let (right, ahead) = (lens.right(), lens.up() + lens.ahead());
        math::atan2(right.y, ahead.y).to_degrees()
    }

    /// Comes `by` times nearer to `at`, which stays where it is in the picture.
    pub fn zoom(&mut self, by: f64, at: DVec3) {
        let height = (self.height / by).clamp(NEAREST, FARTHEST);
        let by = self.height / height;
        self.center = at + (self.center - at) / by;
        self.height = height;
        self.stay();
    }

    /// Moves so that what was at `from` in the world comes to `to`.
    pub fn pan(&mut self, from: DVec3, to: DVec3) {
        self.center += from - to;
        self.stay();
    }

    /// Turns the world under a straight look by a quarter, and goes around it by half of one with
    /// a free eye.
    pub fn turn(&mut self) {
        if self.way == Way::Free {
            self.heading = (self.heading + 45.0).rem_euclid(360.0);
        } else {
            self.turns = (self.turns + 1) % 4;
        }
    }

    /// Goes around what a free eye looks at, by as many points as the pointer moved.
    pub fn orbit(&mut self, by: Vec2) {
        self.heading = (self.heading + f64::from(by.x) * 0.3).rem_euclid(360.0);
        self.pitch = (self.pitch - f64::from(by.y) * 0.3).clamp(-89.0, -3.0);
    }

    /// Looks at everything between the corners `low` and `high`, in a picture `wide` times as
    /// wide as it is high.
    pub fn frame(&mut self, low: DVec3, high: DVec3, wide: f64) {
        let size = high - low;
        let lens = self.lens([1, 1]);
        let across = size.dot(lens.right().abs()) / wide.max(0.1);
        let up = match self.way {
            Way::Free => size.max_element(),
            _ => size.dot(lens.up().abs()),
        };
        self.center = (low + high) * 0.5;
        self.height = (across.max(up) * 1.25).clamp(AROUND, FARTHEST);
        self.stay();
    }

    /// Looks at all of the landblocks `blocks`, in a picture `wide` times as wide as it is high.
    pub fn over(&mut self, blocks: &[u16], wide: f64) {
        /// A landblock's side, in meters.
        const SIDE: f64 = 192.0;
        let all = |at: fn(u16) -> u16| blocks.iter().map(move |b| f64::from(at(*b)) * SIDE);
        let [xs, ys] = [|b| b >> 8, |b| b & 0xFF].map(|at| {
            let (low, high) = (all(at).reduce(f64::min), all(at).reduce(f64::max));
            low.zip(high)
        });
        if let (Some(x), Some(y)) = (xs, ys) {
            let high = DVec3::new(x.1 + SIDE, y.1 + SIDE, 0.0);
            self.frame(DVec3::new(x.0, y.0, 0.0), high, wide);
        }
    }

    /// Looks at the whole island, in a picture `wide` times as wide as it is high.
    pub fn whole(&mut self, wide: f64) {
        let all = Self::default();
        self.center = all.center;
        self.height = (all.height / wide.min(1.0)).min(FARTHEST);
    }

    /// Keeps the middle over the world.
    fn stay(&mut self) {
        let at = self.center.truncate();
        let at = at.clamp(DVec2::ZERO, DVec2::splat(WORLD));
        self.center = at.extend(self.center.z.clamp(-2_000.0, 4_000.0));
    }
}

/// Where a map is looked at: from where, which part of the world, and how much of it is cut away.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Stood {
    pub(super) eye: Eye,
    #[serde(with = "part")]
    pub(super) place: Place,
    /// From where the land was looked at last: where one comes back to out of a dungeon.
    land: Eye,
    /// How far down it is cut, in steps: nothing, then [`CUTS`], or a dungeon's floors from the
    /// highest on.
    pub(super) step: usize,
    land_step: usize,
}

/// How a place of the world is kept between starts.
mod point {
    use glam::DVec3;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(at: &DVec3, to: S) -> Result<S::Ok, S::Error> {
        at.to_array().serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<DVec3, D::Error> {
        <[f64; 3]>::deserialize(from).map(DVec3::from_array)
    }
}

/// How a part of the world is: a dungeon by its landblock.
mod part {
    use lyceum_stage::Place;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    // LINT-OK: serde's own signature.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub fn serialize<S: Serializer>(place: &Place, to: S) -> Result<S::Ok, S::Error> {
        let block = match place {
            Place::Outdoors => None,
            Place::Dungeon(block) => Some(*block),
        };
        block.serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Place, D::Error> {
        let block = Option::<u16>::deserialize(from)?;
        Ok(block.map_or(Place::Outdoors, Place::Dungeon))
    }
}

impl Stood {
    /// Over the whole island, in a picture `wide` times as wide as it is high.
    pub fn new(wide: f64) -> Self {
        let mut eye = Eye::default();
        eye.whole(wide);
        Self {
            eye,
            place: Place::Outdoors,
            land: eye,
            step: 0,
            land_step: 0,
        }
    }

    /// Goes to the rooms of `block`, or stays there.
    pub fn enter(&mut self, block: u16) {
        if self.place == Place::Outdoors {
            (self.land, self.land_step) = (self.eye, self.step);
        }
        if self.place != Place::Dungeon(block) {
            (self.place, self.step) = (Place::Dungeon(block), 0);
        }
    }

    /// Goes back to where the land was looked at from.
    pub fn leave(&mut self) {
        if self.place != Place::Outdoors {
            self.place = Place::Outdoors;
            (self.eye, self.step) = (self.land, self.land_step);
        }
    }

    /// Whether something in `cell` is in the part of the world that is shown.
    pub(super) fn has(&self, world: &World, cell: u32) -> bool {
        let inside = cell & 0xFFFF >= 0x100;
        match self.place {
            Place::Outdoors => !inside || world.stage.is_housed(cell),
            Place::Dungeon(block) => inside && cell >> 16 == u32::from(block),
        }
    }

    /// How many steps there are to cut, in a dungeon with floors at the heights `floors`.
    pub fn steps(&self, floors: &[f64]) -> usize {
        match self.place {
            Place::Outdoors => CUTS.len(),
            Place::Dungeon(_) if floors.len() < 2 => 0,
            Place::Dungeon(_) => floors.len(),
        }
    }

    /// What of the world is shown, in a dungeon with floors at the heights `floors`.
    pub fn cut(&self, floors: &[f64]) -> Cut {
        let mut cut = Cut::default();
        let step = self.step.min(self.steps(floors));
        if let Some(step) = step.checked_sub(1) {
            match self.place {
                Place::Outdoors => cut.above_ground = Some(CUTS[step]),
                Place::Dungeon(_) => {
                    let floor = floors.len() - 1 - step;
                    if floor > 0 {
                        cut.low.z = floors[floor] - BELOW;
                    }
                    if let Some(next) = floors.get(floor + 1) {
                        cut.high.z = next - BELOW;
                    }
                }
            }
        }
        if self.eye.way.is_level() {
            // What is well before the middle would hide it.
            let ahead = self.eye.lens([1, 1]).ahead();
            let height = self.eye.height;
            let (from, to) = (
                self.eye.center - ahead * height * 0.5,
                self.eye.center + ahead * height * 4.0,
            );
            for i in 0..2 {
                if ahead[i].abs() > 0.5 {
                    cut.low[i] = from[i].min(to[i]);
                    cut.high[i] = from[i].max(to[i]);
                }
            }
        }
        cut
    }

    /// What a person reads of how much is cut away.
    pub fn says(&self, floors: &[f64]) -> String {
        let step = self.step.min(self.steps(floors));
        match (self.place, step.checked_sub(1)) {
            (Place::Outdoors, None) => "No height limit".to_owned(),
            (Place::Outdoors, Some(step)) => format!("{} m height limit", CUTS[step]),
            (Place::Dungeon(_), None) if floors.len() < 2 => "1 floor".to_owned(),
            (Place::Dungeon(_), None) => format!("All {} floors", floors.len()),
            (Place::Dungeon(_), Some(step)) => {
                format!("Floor {} of {}", floors.len() - step, floors.len())
            }
        }
    }
}

/// Where a picture is in the window: its upper left corner, and how many of its points make one
/// of the window's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sheet {
    pub corner: Pos2,
    pub density: f32,
}

impl Sheet {
    /// A point of the window as one of the picture.
    pub fn point(&self, at: Pos2) -> DVec2 {
        let v = (at - self.corner) * self.density;
        DVec2::new(f64::from(v.x), f64::from(v.y))
    }

    /// A point of the picture as one of the window.
    pub fn place(&self, at: DVec2) -> Pos2 {
        // LINT-OK: a point of the window, or one far outside it.
        #[allow(clippy::cast_possible_truncation)]
        let v = Vec2::new(at.x.clamp(-1e6, 1e6) as f32, at.y.clamp(-1e6, 1e6) as f32);
        self.corner + v / self.density
    }

    /// The point of the picture `at` is in, for a look at what it shows.
    pub fn pixel(&self, at: Pos2) -> [u32; 2] {
        let p = self.point(at);
        // LINT-OK: a point of a picture; one before it is none.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        [p.x, p.y].map(|v| v.max(0.0) as u32)
    }
}
