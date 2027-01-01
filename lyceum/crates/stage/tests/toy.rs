//! A small world in memory: a few landblocks of land, a village of boxes on one of them, a house
//! with two rooms, and a dungeon beneath. Its records are encoded as the data files hold them, and
//! it counts who reads what.

// Each test binary uses its own part of it.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;

use dereth_assets::common::{BspNode, BspTree, Polygon, SwVertex, VertexArray};
use dereth_assets::geometry::{CellStruct, Placement, SetupOrder};
use dereth_assets::region::{GameTime, LandDefs, LandSurf, TerrainType, TexMerge};
use dereth_assets::world::{
    BuildInfo, BuildingPortal, CellPortal, DenseLand, EnvCell, ObjectEntry,
};
use dereth_assets::{
    CellLandblock, Decode, Environment, GfxObj, LandblockInfo, Region, RenderSurface, Setup,
    Surface, SurfaceTexture,
};
use dereth_dat::ContainerEra;
use dereth_primitives::num::math;
use dereth_primitives::shape::Sphere;
use dereth_primitives::{DataId, Frame, Quat, Vec3};
use lyceum_stage::Files;

/// The landblock the village and the dungeon are on, its neighbor to the north, and to the east.
pub const HOME: u16 = 0x1010;
pub const NORTH: u16 = 0x1011;
pub const EAST: u16 = 0x1110;
/// How high the land lies, in meters, and the number of that height.
pub const LEVEL: f32 = 20.0;
const LEVEL_NUMBER: u8 = 10;

/// A cube of two meters standing on its origin, red but for its green top.
pub const BOX: DataId = DataId(0x0100_0001);
/// The house: a blue box of ten meters each way and five high, without a floor.
pub const HOUSE: DataId = DataId(0x0100_0002);
/// An upright pane of four meters whose west half is a hole, seen from the south.
pub const PANE: DataId = DataId(0x0100_0003);
/// A box, and on it another half as large and turned by a quarter.
pub const TOWER: DataId = DataId(0x0200_0001);

const RED: DataId = DataId(0x0800_0001);
const GREEN: DataId = DataId(0x0800_0002);
const BLUE: DataId = DataId(0x0800_0003);
const STONE: DataId = DataId(0x0800_0004);
pub const HOLED: DataId = DataId(0x0800_0005);
const PICTURE: DataId = DataId(0x0500_0001);
/// The picture with the hole, sixteen points each way.
pub const PIXELS: DataId = DataId(0x0600_0001);
const ROOMS: DataId = DataId(0x0D00_0001);
/// The number a picture's record gives this form of its points.
const A8R8G8B8: u32 = 21;

/// Where the village's box, its tower and its house stand, in the landblock's meters.
pub const BOX_AT: [f32; 3] = [30.0, 40.0, LEVEL];
pub const TOWER_AT: [f32; 3] = [60.0, 40.0, LEVEL];
pub const HOUSE_AT: [f32; 3] = [100.0, 100.0, LEVEL];
/// The house's two rooms, and the dungeon's one.
pub const HALL: u32 = 0x1010_0100;
pub const CHAMBER: u32 = 0x1010_0101;
pub const VAULT: u32 = 0x1010_0102;
pub const VAULT_AT: [f32; 3] = [50.0, 50.0, -30.0];

/// The data files of the small world.
#[derive(Default)]
pub struct Toy {
    portal: BTreeMap<u32, Vec<u8>>,
    cell: BTreeMap<u32, Vec<u8>>,
    read: Mutex<Vec<(u32, ThreadId)>>,
}

impl Files for Toy {
    fn portal(&self, id: DataId) -> Option<Vec<u8>> {
        let record = self.portal.get(&id.0)?;
        self.reading(id);
        Some(record.clone())
    }

    fn cell(&self, id: DataId) -> Option<Vec<u8>> {
        let record = self.cell.get(&id.0)?;
        self.reading(id);
        Some(record.clone())
    }

    fn era(&self, _: DataId) -> ContainerEra {
        ContainerEra::Modern
    }

    fn cell_era(&self) -> ContainerEra {
        ContainerEra::Modern
    }
}

impl Toy {
    fn reading(&self, id: DataId) {
        let mut read = self.read.lock().expect("the readings");
        read.push((id.0, std::thread::current().id()));
    }

    /// How often the record `id` was read.
    pub fn times_read(&self, id: DataId) -> usize {
        let read = self.read.lock().expect("the readings");
        read.iter().filter(|(i, _)| *i == id.0).count()
    }

    /// The threads that read anything.
    pub fn readers(&self) -> HashSet<ThreadId> {
        let read = self.read.lock().expect("the readings");
        read.iter().map(|(_, thread)| *thread).collect()
    }

    /// The whole small world.
    pub fn village() -> Self {
        let mut out = Self::default();
        out.put_portal(REGION, region().encode().expect("a region"));
        for (id, color) in [
            (RED, 0xFFC8_3C32),
            (GREEN, 0xFF32_C83C),
            (BLUE, 0xFF32_3CC8),
            (STONE, 0xFF96_9696),
        ] {
            out.put_portal(id, plain(color).encode());
        }
        out.put_holed();
        out.put_portal(BOX, block(BOX, [2.0, 2.0, 2.0], RED, GREEN, true).encode());
        let house = block(HOUSE, [10.0, 10.0, 5.0], BLUE, BLUE, false);
        out.put_portal(HOUSE, house.encode());
        out.put_portal(PANE, pane().encode());
        out.put_portal(TOWER, tower().encode());
        out.put_portal(ROOMS, rooms().encode());
        out.put_land(HOME, |_, _| (LEVEL_NUMBER, 0));
        // The land to the north is another color, and rises to the east.
        out.put_land(NORTH, |_, _| (LEVEL_NUMBER, 1 << 2));
        out.put_land(EAST, |x, _| (LEVEL_NUMBER + x, 0));
        out.stand(BOX_AT);
        for (number, frame, environment, to) in [
            (0x100, at([100.0, 100.0, LEVEL]), 0, vec![0xFFFF, 0x101]),
            (0x101, at([100.0, 100.0, LEVEL - 6.0]), 0, vec![0x100]),
            (0x102, at(VAULT_AT), 1, vec![]),
        ] {
            out.put_room(number, frame, environment, &to);
        }
        out
    }

    /// The village's own things, the box at `at`.
    pub fn stand(&mut self, box_at: [f32; 3]) {
        let info = LandblockInfo {
            id: DataId(u32::from(HOME) << 16 | 0xFFFE),
            num_cells: 3,
            objects: vec![
                ObjectEntry {
                    id: BOX,
                    frame: at(box_at),
                },
                ObjectEntry {
                    id: TOWER,
                    frame: turned(TOWER_AT, 90.0),
                },
            ],
            pack_mask: 0,
            buildings: vec![BuildInfo {
                id: HOUSE,
                frame: at(HOUSE_AT),
                num_leaves: 0,
                portals: vec![BuildingPortal {
                    flags: 0,
                    other_cell_id: 0x100,
                    other_portal_id: 0,
                    stab_list: Vec::new(),
                }],
            }],
            restrictions: None,
        };
        self.put_cell(info.id, info.encode());
    }

    /// A landblock whose vertex `(x, y)` has the height and the ground `at` says.
    pub fn put_land(&mut self, block: u16, at: impl Fn(u8, u8) -> (u8, u16)) {
        let mut land = CellLandblock {
            id: DataId(u32::from(block) << 16 | 0xFFFF),
            lbi_exists: u32::from(block == HOME),
            terrain: [0; 81],
            height: [0; 81],
            dense: None,
        };
        for x in 0..9u8 {
            for y in 0..9u8 {
                let i = usize::from(x) * 9 + usize::from(y);
                (land.height[i], land.terrain[i]) = at(x, y);
            }
        }
        self.put_cell(land.id, land.encode());
    }

    /// The same small world on a finer land, each cell's side cut into three: hills of which no
    /// two vertices beside each other are as high, most of them between two heights of the table,
    /// cut as no rule would cut them, with a road along the village's south.
    pub fn finer() -> Self {
        let mut out = Self::village();
        let mut region = region();
        region.land_defs.vertex_per_cell = 3;
        out.put_portal(REGION, region.encode().expect("a region"));
        for block in [HOME, NORTH, EAST] {
            out.put_finer(block);
        }
        out
    }

    /// Hills on the landblock `block`, in 24 squares a side.
    pub fn put_finer(&mut self, block: u16) {
        const STEPS: usize = 3;
        const SIDE: usize = 8 * STEPS + 1;
        let mut land = DenseLand {
            steps: STEPS,
            terrain: vec![0; SIDE * SIDE].into(),
            height: vec![0; SIDE * SIDE].into(),
            split: vec![0; DenseLand::split_bytes(STEPS)].into(),
            fine: DenseLand::no_fine(STEPS),
        };
        let first = |at: u16| usize::from(at) * (SIDE - 1);
        for i in 0..SIDE * SIDE {
            let (x, y) = (first(block >> 8) + i / SIDE, first(block & 0xFF) + i % SIDE);
            // Of where the vertex lies in the world: landblocks meet.
            let mixed = (x * 31 + y * 57 + x * y * 7) % 251;
            land.height[i] = LEVEL_NUMBER + u8::try_from(mixed % 5).expect("a few");
            land.fine[i] = u8::try_from(mixed).expect("a byte");
            if block == HOME && i % SIDE == 2 {
                land.terrain[i] = 1;
            }
        }
        for i in (0..(SIDE - 1) * (SIDE - 1)).filter(|i| i % 3 == 0 || i % 7 == 2) {
            land.split[i / 8] |= 1 << (i % 8);
        }
        let id = DataId(u32::from(block) << 16 | 0xFFFF);
        let land = CellLandblock::from_dense(id, u32::from(block == HOME), land);
        self.put_cell(id, land.encode());
    }

    /// The landblock `block` and the region, as the game reads them.
    pub fn land(&self, block: u16) -> (CellLandblock, Region) {
        let id = DataId(u32::from(block) << 16 | 0xFFFF);
        let land = CellLandblock::decode_payload(id, &self.cell[&id.0]).expect("land");
        let region = Region::decode_payload(REGION, &self.portal[&REGION.0]).expect("a region");
        (land, region)
    }

    /// Puts a room like the vault, and nothing else, into the landblock `block`.
    pub fn put_dungeon(&mut self, block: u16) {
        let info = LandblockInfo {
            id: DataId(u32::from(block) << 16 | 0xFFFE),
            num_cells: 1,
            objects: Vec::new(),
            pack_mask: 0,
            buildings: Vec::new(),
            restrictions: None,
        };
        self.put_cell(info.id, info.encode());
        self.put_room_in(block, 0x100, at(VAULT_AT), 1, &[]);
    }

    fn put_room(&mut self, number: u16, frame: Frame, structure: u16, to: &[u16]) {
        self.put_room_in(HOME, number, frame, structure, to);
    }

    fn put_room_in(&mut self, block: u16, number: u16, frame: Frame, structure: u16, to: &[u16]) {
        let id = DataId(u32::from(block) << 16 | u32::from(number));
        let portals = to.iter().map(|&other| CellPortal {
            flags: if other == 0xFFFF { 4 } else { 0 },
            polygon_id: 0,
            other_cell_id: u32::from(other),
            other_portal_id: 0,
        });
        // Something is fixed in the middle of each room, on its floor.
        let fixed = ObjectEntry { id: BOX, frame };
        let room = EnvCell {
            id,
            flags: 2,
            cell_id_repeat: id.0,
            surfaces: vec![STONE],
            environment: ROOMS,
            cell_struct: structure,
            frame,
            portals: portals.collect(),
            visible_cells: Vec::new(),
            static_objects: vec![fixed],
            restriction_obj: None,
        };
        self.put_cell(id, room.encode());
    }

    /// The surface of a picture whose west half is a hole.
    fn put_holed(&mut self) {
        let side = 16;
        let pixels: Vec<u8> = (0..side * side)
            .flat_map(|i| [200, 200, 40, if i % side < side / 2 { 0 } else { 255 }])
            .collect();
        let picture = RenderSurface {
            id: PIXELS,
            data_category: 4,
            width: side,
            height: side,
            format: A8R8G8B8,
            image_size: side * side * 4,
            data_offset: 0x18,
            default_palette_id: None,
        };
        self.put_portal(PIXELS, picture.encode(&pixels));
        let texture = SurfaceTexture {
            id: PICTURE,
            data_category: 0,
            unknown_byte: 2,
            source_levels: vec![PIXELS],
        };
        self.put_portal(PICTURE, texture.encode());
        let surface = Surface {
            surface_type: 4,
            orig_texture_id: Some(PICTURE),
            orig_palette_id: Some(DataId(0)),
            color_value: None,
            translucency: 0.0,
            luminosity: 0.0,
            diffuse: 1.0,
        };
        self.put_portal(HOLED, surface.encode());
    }

    pub fn put_portal(&mut self, id: DataId, record: Vec<u8>) {
        self.portal.insert(id.0, record);
    }

    /// Takes the portal record `id` out.
    pub fn take_portal(&mut self, id: DataId) -> Vec<u8> {
        self.portal.remove(&id.0).expect("a record")
    }

    /// Makes the box `side` meters each way.
    pub fn grow_box(&mut self, side: f32) {
        self.put_portal(BOX, block(BOX, [side; 3], RED, GREEN, true).encode());
    }

    /// Makes the sides of boxes of another color, and says which record that is.
    pub fn paint_boxes(&mut self, color: u32) -> DataId {
        self.put_portal(RED, plain(color).encode());
        RED
    }

    pub fn put_cell(&mut self, id: DataId, record: Vec<u8>) {
        self.cell.insert(id.0, record);
    }

    /// Every record of the portal file and of the cell file.
    pub fn records(&self) -> [&BTreeMap<u32, Vec<u8>>; 2] {
        [&self.portal, &self.cell]
    }

    /// The numbers of every record of the cell file.
    pub fn cells(&self) -> BTreeSet<u32> {
        self.cell.keys().copied().collect()
    }

    pub fn shared(self) -> Arc<Self> {
        Arc::new(self)
    }
}

const REGION: DataId = DataId(0x1300_0000);

/// Upright at `at`.
pub fn at([x, y, z]: [f32; 3]) -> Frame {
    Frame::new(Vec3::new(x, y, z), Quat::new(1.0, 0.0, 0.0, 0.0))
}

/// At `at`, turned `degrees` counterclockwise seen from above.
pub fn turned([x, y, z]: [f32; 3], degrees: f32) -> Frame {
    let (s, c) = math::sin_cosf(degrees.to_radians() * 0.5);
    Frame::new(Vec3::new(x, y, z), Quat::new(c, 0.0, 0.0, s))
}

fn plain(argb: u32) -> Surface {
    Surface {
        surface_type: 1,
        orig_texture_id: None,
        orig_palette_id: None,
        color_value: Some(argb),
        translucency: 0.0,
        luminosity: 0.0,
        diffuse: 1.0,
    }
}

fn vertex(id: i16, at: [f32; 3], normal: [f32; 3], uv: (f32, f32)) -> SwVertex {
    SwVertex {
        id,
        position: Vec3::new(at[0], at[1], at[2]),
        normal: Vec3::new(normal[0], normal[1], normal[2]),
        uvs: vec![uv],
    }
}

/// A square through four vertices, counterclockwise from the side it shows.
fn square(id: i16, surface: u16, first: u16) -> Polygon {
    Polygon {
        poly_id: id,
        num_pts: 4,
        stippling: 0,
        sides_type: 0,
        pos_surface: surface,
        neg_surface: surface,
        vertex_ids: (first..first + 4).collect(),
        pos_uv_indices: Some(vec![0; 4]),
        neg_uv_indices: None,
    }
}

/// The sides of a box `size` large that stands on its origin: south, east, north, west, top and
/// bottom, seen from outside or from `within`.
fn sides([x, y, z]: [f32; 3], within: bool) -> Vec<SwVertex> {
    let (x, y) = (x * 0.5, y * 0.5);
    let corners = [
        (
            [0.0, -1.0, 0.0],
            [[-x, -y, 0.0], [x, -y, 0.0], [x, -y, z], [-x, -y, z]],
        ),
        (
            [1.0, 0.0, 0.0],
            [[x, -y, 0.0], [x, y, 0.0], [x, y, z], [x, -y, z]],
        ),
        (
            [0.0, 1.0, 0.0],
            [[x, y, 0.0], [-x, y, 0.0], [-x, y, z], [x, y, z]],
        ),
        (
            [-1.0, 0.0, 0.0],
            [[-x, y, 0.0], [-x, -y, 0.0], [-x, -y, z], [-x, y, z]],
        ),
        (
            [0.0, 0.0, 1.0],
            [[-x, -y, z], [x, -y, z], [x, y, z], [-x, y, z]],
        ),
        (
            [0.0, 0.0, -1.0],
            [[-x, y, 0.0], [x, y, 0.0], [x, -y, 0.0], [-x, -y, 0.0]],
        ),
    ];
    let mut out = Vec::new();
    for (normal, mut four) in corners {
        let mut normal = normal;
        if within {
            four.reverse();
            normal = normal.map(|n: f32| -n);
        }
        for p in four {
            let id = i16::try_from(out.len()).expect("a few");
            out.push(vertex(id, p, normal, (0.0, 0.0)));
        }
    }
    out
}

/// A box on its origin, its top of another color, with a bottom or without.
fn block(id: DataId, size: [f32; 3], color: DataId, top: DataId, bottom: bool) -> GfxObj {
    let polygons = (0..if bottom { 6 } else { 5 })
        .map(|i: i16| square(i, u16::from(i == 4), i.unsigned_abs() * 4))
        .collect();
    model(id, vec![color, top], sides(size, false), polygons)
}

fn model(
    id: DataId,
    surfaces: Vec<DataId>,
    vertices: Vec<SwVertex>,
    polygons: Vec<Polygon>,
) -> GfxObj {
    GfxObj {
        id,
        flags: 2,
        surfaces,
        vertex_array: VertexArray {
            vertex_type: 1,
            vertices,
        },
        physics_polygons: Vec::new(),
        physics_bsp: None,
        sort_center: Vec3::ZERO,
        polygons,
        drawing_bsp: Some(leaf()),
        did_degrade: None,
    }
}

fn pane() -> GfxObj {
    let south = [0.0, -1.0, 0.0];
    let vertices = vec![
        vertex(0, [-2.0, 0.0, 0.0], south, (0.0, 1.0)),
        vertex(1, [2.0, 0.0, 0.0], south, (1.0, 1.0)),
        vertex(2, [2.0, 0.0, 4.0], south, (1.0, 0.0)),
        vertex(3, [-2.0, 0.0, 4.0], south, (0.0, 0.0)),
    ];
    model(PANE, vec![HOLED], vertices, vec![square(0, 0, 0)])
}

fn tower() -> Setup {
    let sphere = Sphere {
        center: Vec3::new(0.0, 0.0, 1.5),
        radius: 2.0,
    };
    let frames = vec![at([0.0, 0.0, 0.0]), turned([0.0, 0.0, 2.0], 90.0)];
    let resting = Placement {
        frames,
        hooks: Vec::new(),
    };
    // Where the game never shows it.
    let elsewhere = Placement {
        frames: vec![at([9.0, 9.0, 9.0]); 2],
        hooks: Vec::new(),
    };
    Setup {
        id: TOWER,
        flags: 2,
        parts: vec![BOX, BOX],
        parent_index: None,
        default_scale: Some(vec![Vec3::new(1.0, 1.0, 1.0), Vec3::new(0.5, 0.5, 0.5)]),
        allow_free_heading: false,
        has_physics_bsp: false,
        holding_locations: BTreeMap::new(),
        connection_points: BTreeMap::new(),
        placement_frames: BTreeMap::from([(0, elsewhere), (0x65, resting)]),
        cylspheres: Vec::new(),
        spheres: Vec::new(),
        height: 3.0,
        radius: 1.0,
        step_up_height: 0.0,
        step_down_height: 0.0,
        sorting_sphere: sphere,
        selection_sphere: sphere,
        lights: BTreeMap::new(),
        default_anim_id: DataId(0),
        default_script_id: DataId(0),
        default_mtable_id: DataId(0),
        default_stable_id: DataId(0),
        default_phstable_id: DataId(0),
        written_order: SetupOrder::default(),
    }
}

/// The smallest tree there is.
fn leaf() -> BspTree {
    BspTree {
        nodes: vec![BspNode {
            tag: u32::from_be_bytes(*b"LEAF"),
            leaf_index: Some(0),
            solid: Some(0),
            sphere: Some(Sphere::default()),
            ..BspNode::default()
        }],
    }
}

/// Two shapes of rooms, seen from within: one of eight meters each way and four high whose south
/// side is a doorway, and a closed one of twenty meters and six high.
fn rooms() -> Environment {
    let shape = |number, size, portals| CellStruct {
        cellstruct_id: number,
        vertex_array: VertexArray {
            vertex_type: 1,
            vertices: sides(size, true),
        },
        polygons: (0..6)
            .map(|i: i16| square(i, 0, i.unsigned_abs() * 4))
            .collect(),
        portals,
        cell_bsp: leaf(),
        physics_polygons: Vec::new(),
        physics_bsp: leaf(),
        drawing_bsp: None,
    };
    Environment {
        id: ROOMS,
        cells: vec![
            shape(0, [8.0, 8.0, 4.0], vec![0]),
            shape(1, [20.0, 20.0, 6.0], vec![]),
        ],
    }
}

fn region() -> Region {
    let ground = |name: &str, color| TerrainType {
        terrain_name: name.to_owned(),
        terrain_color: color,
        scene_types: Vec::new(),
    };
    Region {
        id: REGION,
        region_number: 1,
        version: 3,
        region_name: "Toy".to_owned(),
        land_defs: LandDefs {
            num_block_length: 255,
            num_block_width: 255,
            square_length: 24.0,
            lblock_length: 8,
            vertex_per_cell: 1,
            max_obj_height: 200.0,
            sky_height: 1000.0,
            road_width: 5.0,
            land_height_table: (0..=255u8).map(|h| f32::from(h) * 2.0).collect(),
        },
        game_time: GameTime {
            zero_time_of_year: 0.0,
            zero_year: 0,
            day_length: 1.0,
            days_per_year: 1,
            year_spec: String::new(),
            times_of_day: Vec::new(),
            days_of_the_week: Vec::new(),
            seasons: Vec::new(),
        },
        parts_mask: 0,
        sky_info: None,
        sound_info: None,
        scene_info: None,
        terrain_types: vec![ground("Grass", 0xFF3C_8C3C), ground("Sand", 0xFFC8_B478)],
        land_surf: LandSurf {
            surf_type: 0,
            tex_merge: Some(TexMerge {
                base_tex_size: 1024,
                corner_terrain_maps: Vec::new(),
                side_terrain_maps: Vec::new(),
                road_maps: Vec::new(),
                terrain_desc: Vec::new(),
                roads_across_cells: false,
            }),
            pal_shift: None,
        },
        region_misc: None,
    }
}
