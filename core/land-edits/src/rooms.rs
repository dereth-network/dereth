//! A retail building's rooms as a copy of it reads them: which cells they are, and how two copies
//! laid out alike are matched room for room.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use dereth_assets::world::{BuildInfo, EnvCell};
use dereth_assets::Decode;
use dereth_primitives::frame::combine;
use dereth_primitives::{DataId, EraId, Frame, Quat, Vec3};

use crate::cells::{inverse, FIRST_CELL};

/// A building of the files: its landblock and its place in that landblock's building list,
/// written `3B9C/3`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Site {
    pub landblock: u16,
    pub index: usize,
}

impl Site {
    /// A site as written, `3B9C/3`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        let (lb, i) = s.trim().split_once('/')?;
        let landblock = (lb.len() == 4)
            .then(|| u16::from_str_radix(lb, 16).ok())
            .flatten()?;
        Some(Self {
            landblock,
            index: i.parse().ok()?,
        })
    }
}

impl fmt::Display for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04X}/{}", self.landblock, self.index)
    }
}

/// How near two frames are the same: meters, and each quaternion component.
const SAME_PLACE: f32 = 0.02;

const SAME_TURN: f32 = 0.002;

/// Where a room's portal leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Way {
    Out,
    /// Another room, by its place in the layout.
    Room(usize),
    /// A cell that is not one of the rooms: a dungeon's, under an entrance.
    Other(u16),
}

/// A room of a building, in the building's frame.
#[derive(Clone, Debug)]
pub struct Room {
    pub number: u16,
    pub environment: u32,
    pub piece: u16,
    pub surfaces: Vec<u32>,
    pub frame: Frame,
    /// Each portal: its flags, its polygon, where it leads and that portal's place there.
    pub portals: Vec<(u16, u16, Way, i16)>,
    pub statics: Vec<(u32, Frame)>,
}

/// A building's rooms and doorways, in its frame, its rooms in ascending order of number.
#[derive(Clone, Debug)]
pub struct Shape {
    pub rooms: Vec<Room>,
    /// Each doorway: its flags, the room it leads into and that room's portal.
    pub doorways: Vec<(u16, Way, i16)>,
}

/// How much of two layouts is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// The pieces, their places and the ways.
    Geometry,
    /// And the surfaces.
    Surfaces,
    /// And the rooms' statics.
    Statics,
}

/// The rooms of a building: the cells its doorways' lists name, and those its doorways lead
/// into, of `cells`.
#[must_use]
pub fn rooms(b: &BuildInfo, cells: &BTreeMap<u16, EnvCell>) -> BTreeSet<u16> {
    b.portals
        .iter()
        .flat_map(|p| p.stab_list.iter().copied().chain([p.other_cell_id]))
        .filter(|c| cells.contains_key(c))
        .collect()
}

/// A quaternion with `w` not negative.
fn canon(q: Quat) -> Quat {
    if q.w < 0.0 {
        Quat::new(-q.w, -q.x, -q.y, -q.z)
    } else {
        q
    }
}

#[must_use]
pub fn near(a: Vec3, b: Vec3, t: f32) -> bool {
    (a.x - b.x).abs() <= t && (a.y - b.y).abs() <= t && (a.z - b.z).abs() <= t
}

#[must_use]
pub fn turned_alike(a: Quat, b: Quat, t: f32) -> bool {
    let d = |s: f32| {
        (a.w - s * b.w).abs() <= t
            && (a.x - s * b.x).abs() <= t
            && (a.y - s * b.y).abs() <= t
            && (a.z - s * b.z).abs() <= t
    };
    d(1.0) || d(-1.0)
}

/// `f` in the frame `of` stands in.
#[must_use]
pub fn relative(of: &Frame, f: &Frame) -> Frame {
    let r = combine(&inverse(of), f);
    Frame::new(r.origin, canon(r.rotation))
}

/// Building `b`'s rooms `rooms` of `cells`, in its frame.
pub fn shape(b: &BuildInfo, cells: &BTreeMap<u16, EnvCell>, rooms: &BTreeSet<u16>) -> Shape {
    let numbers: Vec<u16> = rooms
        .iter()
        .copied()
        .filter(|c| cells.contains_key(c))
        .collect();
    let place: BTreeMap<u16, usize> = numbers.iter().enumerate().map(|(i, c)| (*c, i)).collect();
    let way = |c: u16| place.get(&c).map_or(Way::Other(c), |i| Way::Room(*i));
    let rooms = numbers
        .iter()
        .map(|n| {
            let c = &cells[n];
            Room {
                number: *n,
                environment: c.environment.raw(),
                piece: c.cell_struct,
                surfaces: c.surfaces.iter().map(|s| s.raw()).collect(),
                frame: relative(&b.frame, &c.frame),
                portals: c
                    .portals
                    .iter()
                    .map(|p| {
                        #[allow(clippy::cast_possible_truncation)] // a cell's number is 16 bits
                        let to = if p.flags & 4 != 0 {
                            Way::Out
                        } else {
                            way(p.other_cell_id as u16)
                        };
                        (p.flags, p.polygon_id, to, p.other_portal_id)
                    })
                    .collect(),
                statics: c
                    .static_objects
                    .iter()
                    .map(|s| (s.id.raw(), relative(&b.frame, &s.frame)))
                    .collect(),
            }
        })
        .collect();
    Shape {
        rooms,
        doorways: b
            .portals
            .iter()
            .map(|p| (p.flags, way(p.other_cell_id), p.other_portal_id))
            .collect(),
    }
}

/// Whether two rooms' statics are the same, in any order.
fn same_statics(a: &[(u32, Frame)], b: &[(u32, Frame)]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut taken = vec![false; b.len()];
    a.iter().all(|(id, f)| {
        let k = (0..b.len()).find(|k| {
            !taken[*k]
                && b[*k].0 == *id
                && near(b[*k].1.origin, f.origin, SAME_PLACE)
                && turned_alike(b[*k].1.rotation, f.rotation, SAME_TURN)
        });
        k.is_some_and(|k| {
            taken[k] = true;
            true
        })
    })
}

/// Which room of `b` each room of `a` is, when the two are one layout at `level`: the same
/// pieces in the same places, joined the same way.
pub fn matching(a: &Shape, b: &Shape, level: Level) -> Option<Vec<usize>> {
    let n = a.rooms.len();
    if n != b.rooms.len() || a.doorways.len() != b.doorways.len() {
        return None;
    }
    let mut map = vec![usize::MAX; n];
    let mut used = vec![false; n];
    for (i, r) in a.rooms.iter().enumerate() {
        let j = (0..n).find(|j| {
            let s = &b.rooms[*j];
            !used[*j]
                && s.environment == r.environment
                && s.piece == r.piece
                && s.portals.len() == r.portals.len()
                && (level == Level::Geometry || s.surfaces == r.surfaces)
                && near(s.frame.origin, r.frame.origin, SAME_PLACE)
                && turned_alike(s.frame.rotation, r.frame.rotation, SAME_TURN)
        })?;
        used[j] = true;
        map[i] = j;
    }
    let mapped = |w: Way| match w {
        Way::Room(i) => Way::Room(map[i]),
        other => other,
    };
    for (i, r) in a.rooms.iter().enumerate() {
        let s = &b.rooms[map[i]];
        let mut x: Vec<_> = r
            .portals
            .iter()
            .map(|(f, p, w, o)| (*f, *p, mapped(*w), *o))
            .collect();
        let mut y = s.portals.clone();
        x.sort_unstable();
        y.sort_unstable();
        if x != y || (level == Level::Statics && !same_statics(&r.statics, &s.statics)) {
            return None;
        }
    }
    let mut x: Vec<_> = a
        .doorways
        .iter()
        .map(|(f, w, p)| (*f, mapped(*w), *p))
        .collect();
    let mut y = b.doorways.clone();
    x.sort_unstable();
    y.sort_unstable();
    (x == y).then_some(map)
}

/// The land cell `(x, y)` (landblock meters) is in, `0..8` each way.
#[must_use]
pub fn land_cell(x: f32, y: f32) -> (i32, i32) {
    (
        dereth_primitives::num::floor_to_i32(x / 24.0),
        dereth_primitives::num::floor_to_i32(y / 24.0),
    )
}

/// The cells of landblock `lb` that `read` reads (records of the files of `era`), from `0x0100`
/// on while there is one.
#[must_use]
pub fn read_cells(
    read: &dyn Fn(u32) -> Option<Vec<u8>>,
    lb: u16,
    era: EraId,
) -> BTreeMap<u16, EnvCell> {
    let mut out = BTreeMap::new();
    let first = u32::from(lb) << 16;
    let mut n = FIRST_CELL;
    while n < 0xFFFE {
        let id = first | u32::from(n);
        let Some(c) = read(id).and_then(|b| EnvCell::decode_payload_for(era, DataId(id), &b).ok())
        else {
            break;
        };
        out.insert(n, c);
        n += 1;
    }
    out
}
