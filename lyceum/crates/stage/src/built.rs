//! Which buildings something is at: a door in its doorway, a sign on its wall, whoever stands on its
//! porch. What is there belongs to the building, however high the ground around it is.

use dereth_assets::{GfxObj, LandblockInfo, Setup};
use dereth_dat::{divine_type, DbType};
use dereth_primitives::frame::localtoglobal;
use dereth_primitives::{DataId, Frame, Vec3};

use crate::files::{cell, portal, Files};
use crate::mesh::{corner_of, posed};

/// How far from a wall something is at it still, in meters, seen from above.
const NEAR: f32 = 0.5;
/// How far below its feet and above them a building is where it stands: the floor, a roof.
const BELOW: f32 = 1.0;
const ABOVE: f32 = 6.0;

/// A building of a landblock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Built {
    model: DataId,
    frame: Frame,
}

impl Built {
    /// Whether `other` is the same building at the same place.
    #[must_use]
    pub fn is(&self, other: &Self) -> bool {
        let parts = |f: &Frame| {
            let (o, r) = (f.origin, f.rotation);
            [o.x, o.y, o.z, r.w, r.x, r.y, r.z]
        };
        let near = |(a, b): (f32, f32)| (a - b).abs() < 1e-3;
        let (a, b) = (parts(&self.frame), parts(&other.frame));
        self.model == other.model && a.into_iter().zip(b).all(near)
    }
}

/// The buildings of the landblock `block` in `files` that what stands at `at` is at, in the
/// landblock's own meters. It reads their models.
#[must_use]
pub fn buildings_at(files: &dyn Files, block: u16, at: [f32; 3]) -> Vec<Built> {
    let info = DataId(u32::from(block) << 16 | 0xFFFE);
    let all = cell::<LandblockInfo>(files, info).map_or_else(Vec::new, |i| i.buildings);
    let all = all.iter().map(|b| Built {
        model: b.id,
        frame: b.frame,
    });
    all.filter(|b| reaches(files, b, at)).collect()
}

/// Whether any of the faces of `b` is where `at` is.
fn reaches(files: &dyn Files, b: &Built, at: [f32; 3]) -> bool {
    let parts = match divine_type(b.model) {
        Some(DbType::Setup) => {
            portal::<Setup>(files, b.model).map_or_else(Vec::new, |setup| posed(&setup).collect())
        }
        _ => vec![(b.model, Frame::default(), Vec3::new(1.0, 1.0, 1.0))],
    };
    parts.iter().any(|(id, frame, scale)| {
        let Some(part) = portal::<GfxObj>(files, *id) else {
            return false;
        };
        let place = |v: Vec3| {
            let v = Vec3::new(v.x * scale.x, v.y * scale.y, v.z * scale.z);
            localtoglobal(&b.frame, localtoglobal(frame, v))
        };
        part.polygons.iter().any(|p| {
            let corners = p.vertex_ids.iter();
            let corners = corners.filter_map(|i| corner_of(&part.vertex_array, *i));
            let corners = corners.map(|i| place(part.vertex_array.vertices[i].position));
            is_at(&corners.collect::<Vec<_>>(), at)
        })
    })
}

/// Whether `at` is on the face with these corners as seen from above, or near its edge, and about as
/// high.
fn is_at(face: &[Vec3], [x, y, z]: [f32; 3]) -> bool {
    let lowest = face.iter().map(|c| c.z).fold(f32::INFINITY, f32::min);
    let highest = face.iter().map(|c| c.z).fold(f32::NEG_INFINITY, f32::max);
    if lowest > z + ABOVE || highest < z - BELOW {
        return false;
    }
    let edges = || face.iter().zip(face.iter().cycle().skip(1));
    let crossed = edges()
        .filter(|(a, b)| (a.y > y) != (b.y > y) && x < (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x);
    let near = |(a, b): (&Vec3, &Vec3)| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let long = dx * dx + dy * dy;
        let along = ((x - a.x) * dx + (y - a.y) * dy) / long.max(1e-9);
        let along = along.clamp(0.0, 1.0);
        let (off_x, off_y) = (x - a.x - along * dx, y - a.y - along * dy);
        off_x * off_x + off_y * off_y <= NEAR * NEAR
    };
    crossed.count() % 2 == 1 || edges().any(near)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's view)
    use super::*;
    use crate::toy::{Toy, BOX_AT, HOME, HOUSE_AT, NORTH};

    #[test]
    fn what_is_in_a_building_or_at_its_wall_is_at_it_and_nothing_beside_it_is() {
        let toy = Toy::village();
        let at = |x: f32, y: f32, z: f32| {
            let [hx, hy, hz] = HOUSE_AT;
            buildings_at(&toy, HOME, [hx + x, hy + y, hz + z]).len()
        };
        // The house is ten meters each way and five high.
        assert_eq!(
            [at(0.0, 0.0, 0.0), at(5.0, 1.0, 0.0), at(5.4, 0.0, 0.0)],
            [1; 3]
        );
        assert_eq!(
            [at(6.0, 0.0, 0.0), at(0.0, -6.0, 0.0), at(0.0, 0.0, 9.0)],
            [0; 3]
        );
        // A box is no building, and the land to the north has none.
        assert!(buildings_at(&toy, HOME, BOX_AT).is_empty());
        assert!(buildings_at(&toy, NORTH, HOUSE_AT).is_empty());
        let one = buildings_at(&toy, HOME, HOUSE_AT)[0];
        let mut moved = one;
        moved.frame.origin.z += 1.0;
        assert!(one.is(&one) && !one.is(&moved));
    }
}
