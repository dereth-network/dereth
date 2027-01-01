//! What the game's own code makes of the retail data files: where it stands everything, and the
//! faces it draws it with. The view is held to this.

// Each test binary uses its own part of it.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use dereth_animation::data::DegradeInfo;
use dereth_animation::parts::{get_degrade, DegradeSettings};
use dereth_assets::{
    CellLandblock, Decode, GfxObj, GfxObjDegradeInfo, LandblockInfo, Region, Surface,
};
use dereth_client_runtime::models::{resolve_parts, triangulate, triangulate_cell, SurfaceGroup};
use dereth_client_runtime::world_build::{land_content, read_landblock, read_lbi};
use dereth_dat::testing::{open_classic_store_or_fail, open_store_or_fail};
use dereth_dat::RetailDatStore;
use dereth_primitives::frame::localtoglobal;
use dereth_primitives::{DataId, Vec3};
use dereth_terrain::land::mesh::{generate_landblock, Direction};
use dereth_world_data::env_cells::{building_cells, DecodedCell, EnvCellLoader};
use dereth_world_data::landblock::load_region;
use lyceum_stage::{Stand, What};

/// The retail files of the last month, opened once.
pub fn last() -> &'static Arc<RetailDatStore> {
    static STORE: OnceLock<Arc<RetailDatStore>> = OnceLock::new();
    STORE.get_or_init(|| Arc::new(open_store_or_fail()))
}

/// The files of February 2005, in the older layout, opened once.
pub fn older() -> &'static Arc<RetailDatStore> {
    static STORE: OnceLock<Arc<RetailDatStore>> = OnceLock::new();
    STORE.get_or_init(|| Arc::new(open_classic_store_or_fail()))
}

/// A set of data files as the game reads it.
pub struct Game {
    pub store: &'static RetailDatStore,
    pub region: Region,
    models: std::cell::RefCell<BTreeMap<DataId, Arc<Vec<Face>>>>,
}

/// Something the game stands on a landblock or in a room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub what: What,
    pub stand: Stand,
}

/// A triangle the game draws, wound so that it shows to where it is counterclockwise.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub corners: [Vec3; 3],
    pub surface: DataId,
}

/// A room, and what is fixed in it.
pub struct Room {
    pub placed: Placed,
    /// Whether it belongs to a building.
    pub housed: bool,
    pub walls: Vec<Face>,
    /// The faces that are its ways to other rooms. The game draws whatever is pictured on them,
    /// if anything is.
    pub ways: Vec<Face>,
    pub fixed: Vec<Placed>,
}

impl Game {
    pub fn new(store: &'static RetailDatStore) -> Self {
        Self {
            store,
            region: load_region(store).expect("the region"),
            models: Default::default(),
        }
    }

    pub fn land(&self, block: u16) -> Option<CellLandblock> {
        let (x, y) = split(block);
        read_landblock(self.store, x, y)
    }

    pub fn info(&self, block: u16) -> Option<LandblockInfo> {
        let (x, y) = split(block);
        read_lbi(self.store, x, y)
    }

    /// The buildings, the objects and what grows on `block`, as the game stands them.
    pub fn outdoors(&self, block: u16) -> Vec<Placed> {
        let Some(land) = self.land(block) else {
            return Vec::new();
        };
        let (x, y) = split(block);
        let mesh = generate_landblock(&land, &self.region, x, y, 1, Direction::InViewerBlock);
        let content = land_content(self.store, &self.region, &land, &mesh, x, y, true);
        let mut out = Vec::new();
        for (index, g) in (0..).zip(&content.placed) {
            out.push(Placed {
                what: What::Growth { block, index },
                stand: Stand {
                    cell: g.cell.0,
                    frame: g.frame,
                    size: g.scale,
                    model: Some(g.gfxobj),
                },
            });
        }
        let Some(info) = &content.lbi else {
            return out;
        };
        let first = u32::from(block) << 16 | 1;
        for (index, (o, slot)) in (0..).zip(info.objects.iter().zip(&content.object_slots)) {
            // One that lies beyond the landblock is in none of its cells, and is drawn there.
            let stand = slot.map_or((first, 1.0), |(cell, at)| {
                let there = &content.land_statics[at];
                assert_eq!((there.id, there.frame), (o.id, o.frame));
                (cell.0, there.scale)
            });
            out.push(Placed {
                what: What::Object { block, index },
                stand: Stand {
                    cell: stand.0,
                    frame: o.frame,
                    size: stand.1,
                    model: Some(o.id),
                },
            });
        }
        for (index, b) in (0..).zip(&info.buildings) {
            let at = b.frame.origin;
            let cell = dereth_terrain::scenery::outside_cell_index(at.x, at.y);
            out.push(Placed {
                what: What::Building { block, index },
                stand: Stand {
                    cell: u32::from(block) << 16 | u32::from(cell),
                    frame: b.frame,
                    size: 1.0,
                    model: Some(b.id),
                },
            });
        }
        out
    }

    /// The rooms of `block`, its houses' and its dungeon's.
    pub fn rooms(&self, block: u16) -> Vec<Room> {
        let cells = EnvCellLoader::new().load_block(self.store, block);
        let info = self.info(block);
        let buildings = info.map_or_else(Vec::new, |i| i.buildings);
        let housed: BTreeSet<_> = building_cells(block, &buildings, &cells)
            .into_iter()
            .flatten()
            .collect();
        let room = |d: &DecodedCell| {
            let cell = d.id.0;
            let place = |what, frame, model| Placed {
                what,
                stand: Stand {
                    cell,
                    frame,
                    size: 1.0,
                    model,
                },
            };
            let some = |ways: bool| {
                let mut some = d.structure.clone();
                let mut i = 0..;
                let is_way = |i| d.structure.portals.contains(&i);
                some.polygons
                    .retain(|_| i.next().is_some_and(is_way) == ways);
                faces(&triangulate_cell(&some, &d.cell.surfaces))
            };
            let fixed = (0..)
                .zip(&d.cell.static_objects)
                .map(|(index, o)| place(What::Fixture { cell, index }, o.frame, Some(o.id)));
            Room {
                placed: place(What::Room { cell }, d.cell.frame, None),
                housed: housed.contains(&d.id),
                walls: some(false),
                ways: some(true),
                fixed: fixed.collect(),
            }
        };
        cells.iter().map(room).collect()
    }

    /// The faces the model `id` is drawn with up close, in its own meters.
    pub fn model(&self, id: DataId) -> Arc<Vec<Face>> {
        if let Some(known) = self.models.borrow().get(&id) {
            return known.clone();
        }
        let mut out = Vec::new();
        for part in resolve_parts(self.store, id) {
            let Some(drawn) = self.near(part.gfxobj) else {
                continue;
            };
            let s = part.scale;
            for f in faces(&triangulate(&drawn)) {
                let placed = |p: Vec3| {
                    localtoglobal(&part.frame, Vec3::new(p.x * s.x, p.y * s.y, p.z * s.z))
                };
                let mut corners = f.corners.map(placed);
                if s.x * s.y * s.z < 0.0 {
                    corners.swap(1, 2);
                }
                out.push(Face { corners, ..f });
            }
        }
        let out = Arc::new(out);
        self.models.borrow_mut().insert(id, out.clone());
        out
    }

    /// The part the game draws for `id` up close; nothing when it draws none.
    pub fn near(&self, id: DataId) -> Option<GfxObj> {
        let own: GfxObj = self.read(id)?;
        let levels: Option<GfxObjDegradeInfo> = own.did_degrade.and_then(|d| self.read(d));
        let Some(levels) = levels else {
            return Some(own);
        };
        let info = DegradeInfo {
            degrades: levels.degrades,
        };
        let (level, _) = get_degrade(&info, 0.0, DegradeSettings::default());
        let near = info.degrades.get(level as usize)?.gfxobj_id;
        if near == id {
            return Some(own);
        }
        (near.0 != 0).then(|| self.read(near)).flatten()
    }

    pub fn read<T: Decode>(&self, id: DataId) -> Option<T> {
        let bytes = self.store.read_portal(id).ok()?;
        T::decode_payload_in(self.store.era_of(id), id, &bytes).ok()
    }

    /// Whether the surface `id` hides whatever is behind it.
    pub fn hides(&self, id: DataId) -> bool {
        self.read::<Surface>(id)
            // No picture with holes, and none laid over what is behind it.
            .is_some_and(|s| s.surface_type & 0x1_0104 == 0 && s.translucency == 0.0)
    }
}

fn split(block: u16) -> (i32, i32) {
    (i32::from(block >> 8), i32::from(block & 0xFF))
}

/// The triangles of `groups`, and of what shows from both sides those of its other side too.
fn faces(groups: &[SurfaceGroup]) -> Vec<Face> {
    let mut out = Vec::new();
    for g in groups {
        let surface = g.surface.unwrap_or(DataId(0));
        for t in g.vertices.as_chunks::<3>().0 {
            let corners = t.map(|(p, _, _)| p);
            out.push(Face { corners, surface });
            if g.two_sided {
                let [a, b, c] = corners;
                let corners = [a, c, b];
                out.push(Face { corners, surface });
            }
        }
    }
    out
}

/// The box around `points`: its middle, and how far the farthest of them is from there.
pub fn around(points: impl Iterator<Item = Vec3> + Clone) -> Option<(Vec3, f32)> {
    let of = |v: Vec3| glam::Vec3::new(v.x, v.y, v.z);
    let low = points.clone().map(of).reduce(glam::Vec3::min)?;
    let high = points.clone().map(of).reduce(glam::Vec3::max)?;
    let middle = (low + high) * 0.5;
    let far = points.map(|p| of(p).distance(middle)).fold(0.0, f32::max);
    Some((Vec3::new(middle.x, middle.y, middle.z), far))
}
