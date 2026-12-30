//! The rooms of a dungeon or a building, and the ways between them: a map of the inside with no
//! polygons in it, for a plan that goes room by room (a patrol, a search, a way out).
//!
//! A room is one of the cells the inside is built of, the game's own unit of it. A way is a portal
//! between two of them, or out to the land: where it is, how wide, the door standing in it, and
//! what a body finds there, a walk through, a drop down a ledge (one way), or neither (something
//! placed in it, a wall the portal only looks through).

use dereth_physics::geom::polygon::Polygon;
use dereth_physics::EnvCellGeometry;
use dereth_primitives::frame::localtoglobal;
use dereth_primitives::{CellId, Frame, ObjectId, Position, Vec3};

/// The most cells the rooms of one inside are read from.
pub const MAX_ROOM_CELLS: usize = 4096;

/// What a place is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomsKind {
    /// The land: no rooms.
    Outdoors,
    /// A building's inside: cells that open onto the land.
    Building,
    /// A dungeon: cells that open onto none.
    Dungeon,
}

impl RoomsKind {
    /// Its name, as plugins read it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Outdoors => "outdoors",
            Self::Building => "building",
            Self::Dungeon => "dungeon",
        }
    }
}

/// One room.
#[derive(Debug, Clone, PartialEq)]
pub struct Room {
    /// Its number, from 1, in the order of its cells.
    pub id: u32,
    /// The cells it is.
    pub cells: Vec<CellId>,
    /// A place a body stands in it, the one nearest its middle; `None` where it has none.
    pub middle: Option<Position>,
    /// The floor a body stands on in it, square metres.
    pub size: f32,
}

/// One way between two rooms, or out of one.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    /// The room it leads from; for a drop, the room above.
    pub a: u32,
    /// The room it leads to; `None` for a way out to the land.
    pub b: Option<u32>,
    /// Its middle.
    pub at: Position,
    /// How wide it is, metres.
    pub width: f32,
    /// The door standing in it.
    pub door: Option<ObjectId>,
    /// How far a body drops going through, metres, where it is a ledge rather than a walk.
    pub drop: Option<f32>,
    /// Whether a body goes through it one way only (down a drop).
    pub one_way: bool,
    /// Whether no body goes through it: something placed in it, or a portal the walls only look
    /// through.
    pub blocked: bool,
}

/// The rooms of an inside, and the ways between them.
#[derive(Debug, Clone, PartialEq)]
pub struct Rooms {
    /// What the place asked about is in.
    pub kind: RoomsKind,
    /// The rooms, in the order of their cells.
    pub rooms: Vec<Room>,
    /// The ways, in the order of the rooms they lead from.
    pub ways: Vec<Way>,
}

impl Rooms {
    /// The land's: none.
    #[must_use]
    pub fn outdoors() -> Self {
        Self {
            kind: RoomsKind::Outdoors,
            rooms: Vec::new(),
            ways: Vec::new(),
        }
    }
}

/// The middle of the doorway a room opens onto the land with, in its landblock; `None` for a room
/// that opens only onto other rooms.
#[must_use]
pub fn land_doorway(room: &EnvCellGeometry) -> Option<Vec3> {
    room.portals
        .iter()
        .find(|p| p.other_cell_id == u32::MAX)
        .map(|p| measure_portal(&p.portal, &room.frame).0)
}

/// A portal's middle in its landblock, and how wide it is: its polygon placed by its cell's frame,
/// measured across, level, in its own plane (for a portal in a floor, its narrower side).
pub(crate) fn measure_portal(poly: &Polygon, frame: &Frame) -> (Vec3, f32) {
    let points: Vec<Vec3> = poly
        .vertices
        .iter()
        .map(|v| localtoglobal(frame, *v))
        .collect();
    if points.is_empty() {
        return (frame.origin, 0.0);
    }
    #[allow(clippy::cast_precision_loss)] // a polygon's few vertices
    let n = points.len() as f32;
    let middle = Vec3::new(
        points.iter().map(|p| p.x).sum::<f32>() / n,
        points.iter().map(|p| p.y).sum::<f32>() / n,
        points.iter().map(|p| p.z).sum::<f32>() / n,
    );
    let extent = |ax: f32, ay: f32| {
        let along = points.iter().map(|p| p.x * ax + p.y * ay);
        let lo = along.clone().fold(f32::MAX, f32::min);
        let hi = along.fold(f32::MIN, f32::max);
        hi - lo
    };
    // The portal's plane normal, as placed: level when the portal stands in a wall.
    let normal = localtoglobal(&Frame::new(Vec3::ZERO, frame.rotation), poly.plane.normal);
    let level = (normal.x * normal.x + normal.y * normal.y).sqrt();
    let width = if level > 0.5 {
        // Across the wall it stands in: level, at right angles to its normal.
        extent(-normal.y / level, normal.x / level)
    } else {
        extent(1.0, 0.0).min(extent(0.0, 1.0))
    };
    (middle, width)
}
