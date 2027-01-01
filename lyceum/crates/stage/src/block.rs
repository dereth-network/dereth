//! What the data files stand on a landblock: its objects and buildings outdoors, its rooms and
//! what is fixed in them, and the plants and rocks that grow from its ground.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Mutex;

use dereth_assets::world::ObjectEntry;
use dereth_assets::{CellLandblock, EnvCell, GfxObj, LandblockInfo, Region, Scene, Setup};
use dereth_dat::{divine_type, DbType};
use dereth_primitives::{DataId, Frame, Vec3};
use dereth_terrain::land::mesh::{generate_landblock, Direction};
use dereth_terrain::scenery::{
    generate_scenery, outside_cell_index, PlacedScenery, SceneryEnv, WithinBlockShape,
};

use crate::files::{cell, held, portal, Changed, Files, Noted};
use crate::mesh::RoomShape;

/// The number of a landblock's first room.
pub const FIRST_ROOM: u16 = 0x100;

/// The rooms of a landblock and how they hang together.
#[derive(Debug, Default)]
pub struct Rooms {
    pub rooms: Vec<Room>,
    /// The rooms that belong to a building: every room its doors lead to, near or far. The rest
    /// are a dungeon's.
    pub housed: BTreeSet<u16>,
}

/// A room of the data files.
#[derive(Debug)]
pub struct Room {
    /// Its number in the landblock.
    pub number: u16,
    pub shape: RoomShape,
    pub frame: Frame,
    /// What is fixed in it, each in the landblock's own meters.
    pub objects: Vec<ObjectEntry>,
}

/// The record of what stands on `block`.
pub fn info(files: &dyn Files, block: u16) -> Option<LandblockInfo> {
    cell(files, DataId(u32::from(block) << 16 | 0xFFFE))
}

/// The cell of `block` a thing at `at` outdoors stands in; the first when it stands beyond it.
pub fn cell_at(block: u16, at: Vec3) -> u32 {
    let inside = |v: f32| (0.0..192.0).contains(&v);
    let cell = if inside(at.x) && inside(at.y) {
        outside_cell_index(at.x, at.y)
    } else {
        1
    };
    u32::from(block) << 16 | u32::from(cell)
}

/// The rooms of `block`, whose record is `info`.
pub fn rooms(files: &dyn Files, block: u16, info: &LandblockInfo) -> Rooms {
    let mut leads: HashMap<u16, Vec<u16>> = HashMap::new();
    let last = u16::try_from(info.num_cells).unwrap_or(u16::MAX - FIRST_ROOM);
    let rooms = (0..last)
        .filter_map(|i| {
            let number = FIRST_ROOM.checked_add(i)?;
            let r: EnvCell = cell(files, DataId(u32::from(block) << 16 | u32::from(number)))?;
            // LINT-OK: a room's number is the low half of its cell's.
            #[allow(clippy::cast_possible_truncation)]
            let beyond = |p: &dereth_assets::world::CellPortal| p.other_cell_id as u16;
            leads.insert(number, r.portals.iter().map(beyond).collect());
            Some(Room {
                number,
                shape: RoomShape {
                    environment: r.environment,
                    structure: r.cell_struct,
                    surfaces: r.surfaces.into(),
                },
                frame: r.frame,
                objects: r.static_objects,
            })
        })
        .collect();
    let mut housed = BTreeSet::new();
    let mut todo: Vec<u16> = info
        .buildings
        .iter()
        .flat_map(|b| b.portals.iter().map(|p| p.other_cell_id))
        .collect();
    while let Some(room) = todo.pop() {
        if let Some(next) = leads.get(&room).filter(|_| !housed.contains(&room)) {
            housed.insert(room);
            todo.extend(next);
        }
    }
    Rooms { rooms, housed }
}

/// What the land grows from: the whole world plants the same few scenes and models over and
/// over, so each is read once.
#[derive(Debug, Default)]
pub struct Seeds {
    scenes: Mutex<HashMap<DataId, Option<Scene>>>,
    shapes: Mutex<HashMap<DataId, Option<WithinBlockShape>>>,
    /// Every record that was asked for to read them.
    from: Mutex<HashSet<DataId>>,
}

impl Seeds {
    /// The same for files that have nothing but `changed` otherwise; nothing when that is part of
    /// any.
    pub fn after(&self, changed: &Changed) -> Option<Self> {
        let from = held(&self.from);
        let same = !changed.portal.iter().any(|id| from.contains(id));
        same.then(|| Self {
            scenes: Mutex::new(held(&self.scenes).clone()),
            shapes: Mutex::new(held(&self.shapes).clone()),
            from: Mutex::new(from.clone()),
        })
    }

    /// The plants and rocks that grow on `block`, as the game grows them there: from its ground,
    /// its buildings and the region.
    pub fn grow(&self, files: &dyn Files, region: &Region, block: u16) -> Vec<PlacedScenery> {
        let ground = DataId(u32::from(block) << 16 | 0xFFFF);
        let steps = region.land_defs.land_grid().vertices_per_cell;
        let land = cell::<CellLandblock>(files, ground);
        let Some(land) = land.filter(|l| l.vertex_steps() == steps) else {
            return Vec::new();
        };
        let (x, y) = (i32::from(block >> 8), i32::from(block & 0xFF));
        let mesh = generate_landblock(&land, region, x, y, 1, Direction::InViewerBlock);
        let built: BTreeSet<u16> = info(files, block)
            .iter()
            .flat_map(|i| &i.buildings)
            .map(|b| outside_cell_index(b.frame.origin.x, b.frame.origin.y))
            .collect();
        let noted = Noted::new(files, &self.from);
        let env = SceneryEnv {
            scenes: &|id| once(&self.scenes, id, || portal(&noted, id)),
            has_building: &|cell| built.contains(&cell),
            shape: &|id| once(&self.shapes, id, || shape(&noted, id)),
        };
        generate_scenery(&land, &mesh, region, x, y, &env)
    }
}

/// What `known` has for `id`, read by `read` the first time it is asked for.
fn once<T: Clone>(
    known: &Mutex<HashMap<DataId, Option<T>>>,
    id: DataId,
    read: impl FnOnce() -> Option<T>,
) -> Option<T> {
    if let Some(known) = held(known).get(&id) {
        return known.clone();
    }
    let new = read();
    held(known).insert(id, new.clone());
    new
}

/// What of the model `id` decides whether it fits on its landblock: whether anything of it is
/// solid, and how far that reaches.
fn shape(files: &dyn Files, id: DataId) -> Option<WithinBlockShape> {
    let solid = |part: DataId| {
        let g: GfxObj = portal(files, part)?;
        g.physics_bsp.filter(|t| !t.nodes.is_empty())
    };
    match divine_type(id)? {
        DbType::GfxObj => {
            portal::<GfxObj>(files, id)?;
            let tree = solid(id);
            let around = tree.as_ref().and_then(|t| t.nodes[0].sphere);
            Some(WithinBlockShape {
                physics_mesh: tree.is_some(),
                sorting_sphere: around.map_or((Vec3::ZERO, 0.0), |s| (s.center, s.radius)),
                ..WithinBlockShape::default()
            })
        }
        DbType::Setup => {
            let s: Setup = portal(files, id)?;
            Some(WithinBlockShape {
                physics_mesh: s.parts.iter().any(|p| solid(*p).is_some()),
                cylinders: s.cylspheres.iter().map(|c| (c.low_pt, c.radius)).collect(),
                has_spheres: !s.spheres.is_empty(),
                sorting_sphere: (s.sorting_sphere.center, s.sorting_sphere.radius),
            })
        }
        _ => None,
    }
}
