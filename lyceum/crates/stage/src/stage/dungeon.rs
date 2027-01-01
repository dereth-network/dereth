//! The dungeon a view shows: how large it is, and its floors.

use std::cell::OnceCell;
use std::collections::HashMap;

use glam::{DVec2, DVec3};

use super::point::LEVEL;
use super::Stage;

/// Floors nearer to each other than this, in meters, are one: steps, and the edges of a pool.
const STEP: f64 = 2.0;
/// Rooms whose floors differ by less, in meters, stand equally high.
const EVEN: f64 = 0.5;
/// How many square meters of one floor may lie above another for both to be one: a door's step.
const LITTLE: usize = 2;

/// The rooms of a landblock that aren't a building's.
pub(super) struct Dungeon {
    block: u16,
    /// How many rooms it has, once that is known.
    rooms: Option<usize>,
    shape: OnceCell<Shape>,
}

/// What is known of a dungeon once all of it is read.
struct Shape {
    low: DVec3,
    high: DVec3,
    floors: Vec<f64>,
}

/// What one can stand on in a room: how low it begins, and how high it is in the middle of each
/// square meter of the plan.
#[derive(Default)]
struct Floor {
    low: f64,
    at: Vec<([i32; 2], f64)>,
}

impl Dungeon {
    pub(super) const fn new(block: u16, rooms: Option<usize>) -> Self {
        Self {
            block,
            rooms,
            shape: OnceCell::new(),
        }
    }

    pub(super) const fn block(&self) -> u16 {
        self.block
    }
}

impl Stage {
    /// The box around the rooms of the dungeon `block`, by its lowest and its highest corner in
    /// world meters, for a camera that is to show all of them. Nothing until
    /// [`Place::Dungeon`](crate::Place::Dungeon) shows them and they are read.
    #[must_use]
    pub fn dungeon(&self, block: u16) -> Option<(DVec3, DVec3)> {
        self.shape(block).map(|s| (s.low, s.high))
    }

    /// How high the floors of that dungeon begin, in world meters, the lowest first: as few as
    /// there can be for none of a floor to lie above another part of it, so that each can be seen
    /// whole from above. None until [`Self::dungeon`] knows it.
    #[must_use]
    pub fn floors(&self, block: u16) -> &[f64] {
        self.shape(block).map_or(&[], |s| &s.floors)
    }

    fn shape(&self, block: u16) -> Option<&Shape> {
        let dungeon = self.dungeon.as_ref().filter(|d| d.block == block)?;
        if dungeon.shape.get().is_none() {
            let _ = dungeon.shape.set(self.measure(block, dungeon.rooms?)?);
        }
        dungeon.shape.get()
    }

    /// Measures the dungeon `block`, when all of its `count` rooms are read.
    fn measure(&self, block: u16, count: usize) -> Option<Shape> {
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let (mut all, mut read) = (Vec::new(), 0);
        for room in self.rooms(block) {
            if !self.kept.is_read(room.model()) {
                return None;
            }
            let mut floor = Floor {
                low: f64::INFINITY,
                at: Vec::new(),
            };
            for face in self.kept.triangles(room.model()) {
                let face = face.map(|corner| room.place(corner));
                for at in face {
                    (low, high) = (low.min(at), high.max(at));
                }
                floor.take(face);
            }
            // The upper half of a high room is a room of its own, without one.
            if floor.low.is_finite() {
                all.push(floor);
            }
            read += 1;
        }
        (read >= count && low.x <= high.x).then(|| Shape {
            low,
            high,
            floors: floors(all),
        })
    }
}

impl Floor {
    /// Takes `face` in when one can stand on it.
    fn take(&mut self, [a, b, c]: [DVec3; 3]) {
        let n = (b - a).cross(c - a);
        if n.normalize_or_zero().z <= f64::from(LEVEL) {
            return;
        }
        let (low, high) = (a.min(b).min(c), a.max(b).max(c));
        self.low = self.low.min(low.z);
        // LINT-OK: places in the world, in meters.
        #[allow(clippy::cast_possible_truncation)]
        let [from, to] = [low, high].map(|v| [v.x.floor() as i32, v.y.floor() as i32]);
        for x in from[0]..=to[0] {
            for y in from[1]..=to[1] {
                let p = DVec2::new(f64::from(x), f64::from(y)) + 0.5;
                let left = |a: DVec3, b: DVec3| {
                    let (a, b) = (a.truncate(), b.truncate());
                    (b - a).perp_dot(p - a) >= 0.0
                };
                if left(a, b) && left(b, c) && left(c, a) {
                    let off = p - a.truncate();
                    let z = a.z - (n.x * off.x + n.y * off.y) / n.z;
                    self.at.push(([x, y], z));
                }
            }
        }
    }
}

/// How high the floors begin that those of the rooms make, from the lowest up: another begins
/// with the first room's that lies above some of the last.
fn floors(mut all: Vec<Floor>) -> Vec<f64> {
    all.sort_by(|a, b| a.low.total_cmp(&b.low));
    let mut out: Vec<f64> = Vec::new();
    // The first room of the last floor, and how high that floor is.
    let (mut first, mut last) = (0, HashMap::new());
    for (i, floor) in all.iter().enumerate() {
        let above = floor.at.iter().filter(|(at, z)| {
            let under: Option<&f64> = last.get(at);
            under.is_some_and(|under| z - under >= STEP)
        });
        if out.is_empty() || above.count() > LITTLE {
            // What is as high as it is, and was taken for the floor below, is of this one.
            while floor.low - all[first].low >= EVEN {
                first += 1;
            }
            last.clear();
            last.extend(all[first..i].iter().flat_map(|f| f.at.iter().copied()));
            out.push(all[first].low);
        }
        last.extend(floor.at.iter().copied());
    }
    out
}
