//! Building the world with no device: the [`WorldState`] a scene starts from, each landblock's
//! simulation content, and the physics registration of that content.
//!
//! Every presentation builds its world through here. A presentation that draws does its GPU work
//! beside these calls: it bakes the same placements [`land_content`] returns into batches and
//! pairs its particle emitters with the bodies [`init_cell_statics`] hands back. A presentation
//! that draws nothing calls them and nothing else. Either way the placements, the collision
//! records and the order they are registered in come from one place.
//!
//! **One landblock's simulation content** is [`BlockStatics`]: the static objects of its interior
//! cells, the scenery and landblock-information statics of its outdoor land cells, and the house
//! restrictions of both. Each presentation keeps one per resident block, alongside whatever it
//! draws the block with, because the block's lifetime (re-mesh, release) is the presentation's.
//!
//! [`WorldState`]: crate::world_state::WorldState
//! [`land_content`]: crate::world_build::land_content
//! [`init_cell_statics`]: crate::world_build::init_cell_statics
//! [`BlockStatics`]: crate::world_build::BlockStatics

use std::collections::BTreeMap;

use dereth_assets::world::{CellLandblock, LandblockInfo, Scene};
use dereth_assets::{Decode, Region};
use dereth_dat::{DbType, RetailDatStore};
use dereth_physics::obj::PhysicsState;
use dereth_physics::PhysHandle;
use dereth_primitives::{CellId, DataId, ObjectId, Vec3};
use dereth_terrain::buildings::{Building, SortCells};
use dereth_terrain::land::mesh::LandblockMesh;
use dereth_terrain::layer::{LandBlock, LandLayer, LandSource};
use dereth_terrain::scenery::{
    generate_scenery, outside_cell_index, PlacedScenery, SceneryEnv, WithinBlockShape,
};

use crate::camera::FreeCamera;
use crate::environment::EnvironmentOverrideState;
use crate::scene::SceneConfig;
use crate::world_state::WorldState;
use {dereth_world_data::env_cells::CellStatic, dereth_world_data::env_cells::DecodedCell};
use {dereth_world_data::landblock::landblock_did, dereth_world_data::landblock::lbi_did};

impl WorldState {
    /// The world as a scene starts it: no body, no objects, nothing resident yet, the calendar
    /// set from the configuration and the camera at the origin until the centre block's height
    /// is known.
    ///
    /// The clock is set before anything is built, because the landscape's vertex lighting is
    /// baked from the sky's light at the current time of day and every block generated after
    /// this reads it.
    #[must_use]
    pub fn new(region: &Region, cfg: &SceneConfig) -> Self {
        let mut clock = crate::game_clock::GameClock::new(region);
        // `game_time` first: it fixes the whole calendar, and the calendar is what the
        // present-day-group calculation hashes into a day group, so it decides the colour ramp
        // as well as the hour. `time_of_day` moves the hour alone and leaves the date at
        // whatever a zero current-time origin gives.
        if let Some(s) = cfg.game_time {
            clock.set_game_time(0.0, s);
        } else if let Some(f) = cfg.time_of_day {
            clock.set_time_of_day(0.0, f);
        } else {
            clock.use_time(0.0);
        }
        Self {
            // Replaced once the centre block's height is known.
            camera: FreeCamera::new(Vec3::ZERO, 0.0, -0.42),
            fly_speed: None,
            streamer: crate::world_stream::WorldStreamer::with_spec(
                cfg.land_radius,
                cfg.window_spec(),
            ),
            released_interiors: Vec::new(),
            released_rooms: Vec::new(),
            released_land: Vec::new(),
            entering_world: Vec::new(),
            sweeps_seen: None,
            character: None,
            free_camera_cell: None,
            ortho_height: None,
            rooms: std::collections::BTreeMap::new(),
            cell_static_objects: dereth_world_data::env_cells::CellStaticObjects::new(),
            restricted_cells: 0,
            objects: BTreeMap::new(),
            pending_sound: Vec::new(),
            pending_restriction_effects: Vec::new(),
            last_object_time: 0.0,
            last_bodyless_tick: 0.0,
            // Nothing has been dispatched yet, so the server holds no control.
            player_movement_applied: false,
            smooth_animation: false,
            smooth_movement: false,
            blocking_for_cells: false,
            other_worlds_drawn: false,
            player_object: None,
            character_state: PhysicsState::DEFAULT,
            character_sound_table: None,
            camera_translucency: 0.0,
            anim_assets: None,
            drawn_points: crate::body_top::DrawnPoints::default(),
            clock,
            next_tick: 0.0,
            next_light_tick: 0.0,
            environment_override: EnvironmentOverrideState::default(),
            // Off by default in retail.
            always_daylight: false,
            // The day's own until the player asks for another.
            weather: crate::weather::Weather::Auto,
            // Behind and a little above, looking slightly down: the client camera's own
            // defaults are explicitly not reproduced here (see [`crate::camera`]).
            camera_orbit: (0.0, -0.20),
            camera_distance: 4.5,
        }
    }
}

/// The landblock record at block coordinates `(bx, by)`, or `None` outside the world or when the
/// cell file does not have it.
#[must_use]
pub fn read_landblock(store: &RetailDatStore, bx: i32, by: i32) -> Option<CellLandblock> {
    let id = landblock_did(block_id(bx, by)?);
    let bytes = store.read_typed(DbType::LandBlock, id).ok()?;
    CellLandblock::decode_payload_in(store.era_of(id), id, &bytes).ok()
}

/// [`read_landblock`] in a world laid on `grid`: `None` also for a record not on it
/// ([`dereth_world_data::landblock::on_world_grid`]), which every reader of the land's shape treats
/// as missing.
#[must_use]
pub fn read_landblock_on(
    store: &RetailDatStore,
    grid: &dereth_primitives::land_grid::LandGrid,
    bx: i32,
    by: i32,
) -> Option<CellLandblock> {
    read_landblock(store, bx, by).filter(|lb| dereth_world_data::landblock::on_world_grid(lb, grid))
}

/// The landblock-information record at block coordinates `(bx, by)`: the block's buildings,
/// statics and restriction table, when it has any.
#[must_use]
pub fn read_lbi(store: &RetailDatStore, bx: i32, by: i32) -> Option<LandblockInfo> {
    let id = lbi_did(block_id(bx, by)?);
    let bytes = store.read_typed(DbType::Lbi, id).ok()?;
    LandblockInfo::decode_payload_in(store.era_of(id), id, &bytes).ok()
}

/// A scenery-selection record.
#[must_use]
pub fn read_scene(store: &RetailDatStore, id: DataId) -> Option<Scene> {
    let bytes = store.read_typed(DbType::Scene, id).ok()?;
    Scene::decode_payload_in(store.era_of(id), id, &bytes).ok()
}

/// The 16-bit landblock id of `(bx, by)`, when both are inside the world.
fn block_id(bx: i32, by: i32) -> Option<u16> {
    let x = u16::try_from(bx).ok().filter(|&x| x <= 0xFE)?;
    let y = u16::try_from(by).ok().filter(|&y| y <= 0xFE)?;
    Some((x << 8) | y)
}

/// One landblock's outdoor contents: what static-object initialization places in its land cells.
#[derive(Debug, Default, Clone)]
pub struct LandContent {
    /// The landblock-information record, when the block has one.
    pub lbi: Option<LandblockInfo>,
    /// Whether objects of any kind are placed: at full detail, or always when the level-of-detail
    /// guard is off.
    pub full_detail: bool,
    /// The generated scenery, in placement order. Each one's collision record is
    /// `land_statics[i]` for its index `i` here, up to [`LandContent::frills_from`].
    pub placed: Vec<PlacedScenery>,
    /// Where the frills begin in [`LandContent::placed`]: decorations a world's scenery layer
    /// grows, drawn and never collided with, so they have no collision record. The length of
    /// `placed` when there are none.
    pub frills_from: usize,
    /// For each of the landblock-information record's statics, in record order (and only when
    /// objects are placed), the land cell it resolved to and the index of its collision record in
    /// `land_statics`; `None` for one whose cell lookup found no cell of this block.
    pub object_slots: Vec<Option<(CellId, usize)>>,
    /// Every outdoor collision record: the scenery first, then the resolved statics.
    pub land_statics: Vec<CellStatic>,
    /// The land cells a house fences, from the block's restriction table.
    pub cell_restrictions: Vec<(CellId, ObjectId)>,
}

/// Place one landblock's outdoor contents: the scenery generated over its mesh (never in a cell
/// that owns a building), and the landblock-information statics resolved to the land cell their
/// origin falls in.
///
/// **Objects of every kind need full detail.** Static-object, building and scenery
/// initialization all refuse unless `side_cell_count == 8`, so a block on an outer ring is bare
/// terrain; `lod_object_guard` off lifts that for every population alike.
///
/// Statics are resolved as static-object initialization resolves them: the cell is derived from
/// the block and the origin, and a placement whose origin lands in a *neighbouring* block is
/// dropped rather than registered next door, because the cell lookup only answers a cell whose
/// id matches exactly. Such a placement has no collision record.
#[must_use]
pub fn land_content(
    store: &RetailDatStore,
    region: &Region,
    lb: &CellLandblock,
    mesh: &LandblockMesh,
    bx: i32,
    by: i32,
    lod_object_guard: bool,
) -> LandContent {
    let lbi = read_lbi(store, bx, by);
    let block = block_id(bx, by).unwrap_or(0);
    let full_detail = !lod_object_guard || mesh.side_cell_count == 8;
    let mut cells = SortCells::new();
    if let Some(info) = &lbi {
        if full_detail {
            for b in &info.buildings {
                let cell = outside_cell_index(b.frame.origin.x, b.frame.origin.y);
                // Building registration adds each building to exactly one land cell -- the
                // one its origin is in.
                cells.add_building(
                    cell,
                    Building {
                        id: b.id,
                        frame: b.frame,
                    },
                );
            }
        }
    }
    let placed = {
        // A block places the same few objects many times, so each id's shape is read once.
        let shapes: std::cell::RefCell<BTreeMap<u32, Option<WithinBlockShape>>> =
            std::cell::RefCell::new(BTreeMap::new());
        let env = SceneryEnv {
            scenes: &|id| read_scene(store, id),
            has_building: &|cell| cells.has_building(cell),
            // The object's cylinders, spheres, sorting sphere and physics mesh -- the last
            // scenery filter's whole input.
            shape: &|id| {
                shapes
                    .borrow_mut()
                    .entry(id.0)
                    .or_insert_with(|| crate::models::within_block_shape(store, id))
                    .clone()
            },
        };
        block_scenery(store, region, lb, mesh, bx, by, &env)
    };
    let (placed, frills_from) = placed;
    // Every generated tree, rock and bush is a physics body in its land cell, which is the list
    // collision traversal walks; there is no solidity flag, the setup decides. A frill has none.
    let mut land_statics: Vec<CellStatic> = placed[..frills_from]
        .iter()
        .map(|p| CellStatic {
            cell: p.cell,
            id: p.gfxobj,
            frame: p.frame,
            scale: p.scale,
        })
        .collect();
    let mut object_slots = Vec::new();
    let mut cell_restrictions = Vec::new();
    if let Some(info) = lbi.as_ref().filter(|_| full_detail) {
        for o in &info.objects {
            let mut cell = CellId((u32::from(block) << 16) | 1);
            let mut origin = o.frame.origin;
            let placed_cell = dereth_physics::landdefs::adjust_to_outside(&mut cell, &mut origin)
                .then_some(cell)
                .filter(|c| (c.0 >> 16) == u32::from(block));
            object_slots.push(placed_cell.map(|c| {
                // Inserted at the ORIGINAL frame, with no scale set.
                land_statics.push(CellStatic {
                    cell: c,
                    id: o.id,
                    frame: o.frame,
                    scale: 1.0,
                });
                (c, land_statics.len() - 1)
            }));
        }
        // Each land cell's restriction object is looked up by the cell's id and stored when it
        // is non-zero; zero is skipped rather than stored.
        if let Some(t) = info.restrictions.as_ref() {
            for &(cell, iid) in &t.entries {
                if iid != 0 && (cell >> 16) == u32::from(block) {
                    cell_restrictions.push((CellId(cell), ObjectId(iid)));
                }
            }
        }
    }
    LandContent {
        lbi,
        full_detail,
        placed,
        frills_from,
        object_slots,
        land_statics,
        cell_restrictions,
    }
}

/// A full-detail block's scenery, and where its frills begin: grown by the world's scenery layer
/// when its portal holds one ([`scenery_layer`]), the frills after the rest; else the region's
/// scenes ([`generate_scenery`]), which grow no frills.
#[must_use]
pub fn block_scenery(
    store: &RetailDatStore,
    region: &Region,
    lb: &CellLandblock,
    mesh: &LandblockMesh,
    bx: i32,
    by: i32,
    env: &SceneryEnv<'_>,
) -> (Vec<PlacedScenery>, usize) {
    let Some(layer) = scenery_layer(store) else {
        let placed = generate_scenery(lb, mesh, region, bx, by, env);
        let n = placed.len();
        return (placed, n);
    };
    // Scenery of any kind needs full detail, as the region's scenes do.
    let Some(block) = block_id(bx, by).filter(|_| mesh.side_cell_count == 8) else {
        return (Vec::new(), 0);
    };
    let land = StoreLand::new(store, region, layer.layer().head.squares);
    let grown = layer.block_scenery(region, bx, by, &land);
    let frills_from = grown.iter().filter(|p| !p.frill).count();
    let placed = grown
        .into_iter()
        .map(|p| PlacedScenery {
            gfxobj: p.object,
            frame: p.frame,
            scale: p.scale,
            cell: dereth_primitives::LandblockId(block).cell(p.cell),
            vertex: 0,
        })
        .collect();
    (placed, frills_from)
}

/// The scenery layer of the world `store` holds, read once for its files: `None` for a world
/// whose portal holds no layer head (every retail world), which grows its region's scenes. A store
/// over other files (another overlay, a reload, an editor's next write) reads its own, with tiles
/// grown afresh; one whose files are gone takes its layer with it.
#[must_use]
pub fn scenery_layer(store: &RetailDatStore) -> Option<std::sync::Arc<LandLayer>> {
    use std::sync::{Arc, Weak};
    type Files = (Weak<dereth_dat::DatFile>, Weak<dereth_dat::DatFile>);
    type Kept = Vec<(Files, Option<Arc<LandLayer>>)>;
    static LAYERS: std::sync::OnceLock<std::sync::Mutex<Kept>> = std::sync::OnceLock::new();
    let (portal, cell) = (store.portal_file(), store.cell_file());
    let mut kept = LAYERS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // A weak handle keeps its file's allocation, so a file kept here is never mistaken for a new
    // one made where it was.
    kept.retain(|((p, c), _)| p.strong_count() > 0 && c.strong_count() > 0);
    let ours = |(p, c): &Files| {
        Weak::ptr_eq(p, &Arc::downgrade(portal)) && Weak::ptr_eq(c, &Arc::downgrade(cell))
    };
    if let Some((_, layer)) = kept.iter().find(|(files, _)| ours(files)) {
        return layer.clone();
    }
    let layer = store
        .portal()
        .read(DataId(dereth_scenery::layer::HEAD))
        .ok()
        .and_then(|head| match dereth_scenery::Layer::new(&head) {
            Ok(layer) => Some(Arc::new(LandLayer::new(layer))),
            Err(e) => {
                tracing::warn!("the world's scenery layer does not read: {e}");
                None
            }
        });
    kept.push((
        (Arc::downgrade(portal), Arc::downgrade(cell)),
        layer.clone(),
    ));
    layer
}

/// The world's land as a scenery layer stands on it: its landblocks at full detail, its tiles
/// and what its landblocks place outside.
struct StoreLand<'a> {
    store: &'a RetailDatStore,
    region: &'a Region,
    table: [f32; 256],
    squares: u32,
}

impl<'a> StoreLand<'a> {
    fn new(store: &'a RetailDatStore, region: &'a Region, squares: u32) -> Self {
        Self {
            store,
            region,
            table: dereth_terrain::land::mesh::height_table(region),
            squares,
        }
    }
}

impl LandSource for StoreLand<'_> {
    fn block(&self, bx: i32, by: i32) -> Option<std::sync::Arc<LandBlock>> {
        let lb = read_landblock_on(self.store, &self.region.land_defs.land_grid(), bx, by)?;
        let mesh = dereth_terrain::land::mesh::generate_landblock_with_table(
            &lb,
            self.region,
            &self.table,
            bx,
            by,
            1,
            dereth_landscape::Direction::InViewerBlock,
        );
        Some(std::sync::Arc::new(LandBlock { lb, mesh }))
    }

    fn tile(&self, tx: u32, ty: u32) -> Option<dereth_scenery::Tile> {
        let id = dereth_scenery::layer::tile_record(tx, ty)?;
        let bytes = self.store.portal().read(DataId(id)).ok()?;
        dereth_scenery::Tile::decode(&bytes, self.squares).ok()
    }

    fn placed(&self, bx: i32, by: i32) -> Vec<(DataId, dereth_primitives::Frame)> {
        read_lbi(self.store, bx, by).map_or_else(Vec::new, |info| {
            info.objects
                .iter()
                .map(|o| (o.id, o.frame))
                .chain(info.buildings.iter().map(|b| (b.id, b.frame)))
                .collect()
        })
    }
}

/// One landblock's outdoor placements at full detail, as the world places them: the generated
/// scenery with its scale, then the landblock-information statics. Empty for a block the cell
/// file does not have.
#[must_use]
pub fn land_placements(store: &RetailDatStore, region: &Region, block: u16) -> Vec<CellStatic> {
    let (bx, by) = dereth_world_data::landblock::block_xy(block);
    let Some(lb) = read_landblock_on(store, &region.land_defs.land_grid(), bx, by) else {
        return Vec::new();
    };
    let table = dereth_terrain::land::mesh::height_table(region);
    let mesh = dereth_terrain::land::mesh::generate_landblock_with_table(
        &lb,
        region,
        &table,
        bx,
        by,
        1,
        dereth_landscape::Direction::InViewerBlock,
    );
    land_content(store, region, &lb, &mesh, bx, by, true).land_statics
}

/// One landblock's interior contents, from its decoded cells in load order: the house
/// restriction each cell record names, and each cell's static objects when `want_statics`.
///
/// A cell's statics are `per_cell[k]` for the `k`th decoded cell; concatenated in that order they
/// are the block's interior collision records, so the `i`th static of cell `k` is record
/// `per_cell[..k]`'s total length plus `i`.
#[must_use]
pub fn interior_content(
    decoded: &[DecodedCell],
    want_statics: bool,
) -> (Vec<(CellId, ObjectId)>, Vec<Vec<CellStatic>>) {
    // The interior half of the house barrier: cell loading reads a restriction object id
    // straight out of the cell record and stores it in the cell's own restriction field. It names
    // the *house* object, not the slumlord.
    let restrictions = decoded
        .iter()
        .filter_map(|d| {
            d.cell
                .restriction_obj
                .filter(|o| *o != 0)
                .map(|o| (d.id, ObjectId(o)))
        })
        .collect();
    let per_cell = decoded
        .iter()
        .map(|d| {
            if want_statics {
                dereth_world_data::env_cells::cell_statics(d)
            } else {
                Vec::new()
            }
        })
        .collect();
    (restrictions, per_cell)
}

/// One landblock's simulation content, and whether each half of it has been registered with
/// physics yet.
#[derive(Debug, Default, Clone)]
pub struct BlockStatics {
    /// Every static object of the block's interior cells.
    pub cell_statics: Vec<CellStatic>,
    /// The block's outdoor land cells' scenery and landblock-information statics, each with the
    /// land cell it resolved to.
    pub land_statics: Vec<CellStatic>,
    /// The house restriction for every cell of this block that has one: land cells from the
    /// landblock restriction table, interior cells from their records.
    pub cell_restrictions: Vec<(CellId, ObjectId)>,
    /// Whether [`init_cell_statics`] has given those placements bodies. A re-mesh keeps the
    /// placements, and registering them twice would stand two chairs in every chair.
    pub statics_registered: bool,
    /// Whether [`init_cell_restrictions`] has written the restrictions into their cells.
    pub restrictions_registered: bool,
}

/// The bodies one block's statics were given, by index into its two lists; `None` for a
/// placement that got no body.
#[derive(Debug, Default, Clone)]
pub struct StaticBodies {
    pub cell: Vec<Option<PhysHandle>>,
    pub land: Vec<Option<PhysHandle>>,
}

/// Give every resident block's not-yet-registered statics physics bodies, interior cells first
/// and then the land cells, in the order `blocks` yields them. Returns, for each block that was
/// registered, its position in that order and the bodies it was given, so that a caller holding
/// anything paired with those placements (a particle emitter on a torch) can attach it.
///
/// Nothing happens while `cell_statics` is off in the configuration, or while there is no body
/// (the physics world is the body's).
pub fn init_cell_statics<'a>(
    ws: &mut WorldState,
    store: &RetailDatStore,
    cfg: &SceneConfig,
    blocks: impl IntoIterator<Item = &'a mut BlockStatics>,
) -> Vec<(usize, StaticBodies)> {
    let mut out = Vec::new();
    if !cfg.cell_statics {
        return out;
    }
    let before = ws.cell_static_objects.len();
    // Set here rather than at construction because the configuration arrives after; it never
    // changes during a run.
    ws.cell_static_objects.mesh_collision = cfg.mesh_collision;
    {
        let WorldState {
            character,
            cell_static_objects,
            ..
        } = ws;
        let Some(c) = character.as_mut() else {
            return out;
        };
        for (position, block) in blocks.into_iter().enumerate() {
            // Both populations, both halves of this guard: a block with no interior cells but a
            // hundred trees must not be skipped by `cell_statics.is_empty()` alone.
            if block.statics_registered
                || (block.cell_statics.is_empty() && block.land_statics.is_empty())
            {
                continue;
            }
            block.statics_registered = true;
            let cell = cell_static_objects.init(store, &mut c.world, &block.cell_statics);
            // Interior cells first, then landblock statics, so that a cell holding both keeps
            // the interior order visible-cell registration produces; the sweep is
            // order-independent but the counters are not.
            let land = cell_static_objects.init(store, &mut c.world, &block.land_statics);
            out.push((position, StaticBodies { cell, land }));
        }
    }
    // Printed on a change, because "the world looks right and nothing collides" is exactly the
    // failure this line exposes.
    let s = ws.cell_static_objects.stats;
    if ws.cell_static_objects.len() != before {
        tracing::debug!(
            "{} cell static(s) solid of {} placement(s) -- {} intangible \
             (no geometry at all), {} on the part-BSP arm and {} on the \
             cylsphere arm, {} simple setups (a GfxObj id: HAS_PHYSICS_BSP_PS), \
             {} undecodable, {} in a cell physics has not been \
             given",
            s.created - s.intangible,
            s.placements,
            s.intangible,
            s.bsp_arm,
            s.cylsphere_arm,
            s.simple_setup,
            s.undecodable,
            s.unplaced
        );
    }
    out
}

/// Write every resident block's not-yet-written house restrictions into their cells, so that the
/// restriction check on a transition finds them. Nothing happens while there is no body.
pub fn init_cell_restrictions<'a>(
    ws: &mut WorldState,
    blocks: impl IntoIterator<Item = &'a mut BlockStatics>,
) {
    let Some(c) = ws.character.as_mut() else {
        return;
    };
    let mut registered = 0usize;
    for block in blocks {
        if block.restrictions_registered {
            continue;
        }
        block.restrictions_registered = true;
        registered += crate::object_step::register_cell_restrictions(c, &block.cell_restrictions);
    }
    if registered != 0 {
        ws.restricted_cells += registered;
        tracing::debug!(
            "{registered} cell(s) fenced by a house restriction object \
             ({} in this scene so far)",
            ws.restricted_cells
        );
    }
}

/// A new body at the middle of the configured landblock, with the profile's camera and
/// mouse-look preferences applied before its first frame.
///
/// # Errors
/// [`CharacterError`](crate::character::CharacterError) when the body's setup, motion table or
/// part array will not load.
pub fn body_for(
    store: &std::sync::Arc<RetailDatStore>,
    region: &Region,
    cfg: &SceneConfig,
) -> Result<crate::character::Character, crate::character::CharacterError> {
    // The middle of the viewer's own block, which is where the free camera already looks.
    let mid = dereth_terrain::consts::BLOCK_LENGTH * 0.5;
    let mut character = crate::character::Character::new(store, region, cfg.landblock, (mid, mid))?;
    // The three camera preference registrations and the camera-set setter's stiffness hand-off,
    // i.e. the profile's `Camera.*` values reaching the camera before its first frame.
    character.camera.apply_preferences(&cfg.camera);
    // The same hand-off for the four `Input.*` mouse-look preferences, one of which decides
    // whether a mouse turn reaches the body.
    character.camera.prefs = cfg.mouse_look;
    Ok(character)
}

/// The sound table installed by the body's own setup record: what a `SoundType` animation hook
/// on the body resolves against. A body rebuilt from the server's setup record gets a different
/// one, so this is read again whenever it is.
#[must_use]
pub fn body_sound_table(c: &crate::character::Character) -> Option<DataId> {
    c.driver()
        .part_array
        .setup
        .as_ref()
        .and_then(|s| s.default_sound_table)
        .or(Some(crate::character::ALUVIAN_MALE_SOUND_TABLE))
}

/// Put `character` in the world: the interior cells of every block already resident are loaded
/// into its land source (the window was built before the body existed, so nothing has prefetched
/// them), and it becomes the world's body. The caller registers the blocks' statics and
/// restrictions next, because those were built with no physics world to add them to.
///
/// Each block comes with whether the window has built it with its static objects: a block whose
/// objects are still being made, or one beyond the scenery radius that grows none, is held without
/// its rooms, and the server's objects wait to enter it until they are in.
pub fn place_body(
    ws: &mut WorldState,
    cfg: &SceneConfig,
    character: crate::character::Character,
    resident: impl IntoIterator<Item = ((i32, i32), bool)>,
) {
    character
        .land()
        .set_rooms_by_sight(!cfg.whole_blocks_held && !cfg.outer_rooms_solid);
    character
        .land()
        .set_rooms_wait_for_statics(cfg.cell_statics);
    character.land().hold_rooms_for(character.position().cell);
    for ((bx, by), built) in resident {
        if let Some(id) = block_id(bx, by) {
            let id = dereth_primitives::LandblockId(id);
            if built {
                character.land().load_built_block_cells(id);
            } else {
                character.land().hold_block_without_rooms(id);
                if cfg.outer_rooms_solid {
                    character.land().load_block_cells(id);
                }
            }
        }
    }
    ws.character = Some(character);
}

/// `--start-cell`: stand the body at the configured interior cell's standable point, facing the
/// cell's furthest static object (a dungeon corridor's first standable point is against a wall,
/// and the chase camera sits behind the body). Offline only: a connected run is put where the
/// server says, which teleports over this.
pub fn stand_at_start_cell(ws: &mut WorldState, store: &RetailDatStore, cfg: &SceneConfig) {
    let Some(cell) = cfg.start_cell else {
        return;
    };
    if let Some(c) = ws.character.as_ref() {
        c.land().hold_rooms_for(cell);
    }
    let Some(p) = ws.standable_point(cell) else {
        tracing::warn!(
            "--start-cell {:#010X} is not a resident interior cell with \
             a standable point; the body stays outdoors",
            cell.0
        );
        return;
    };
    // The placements are re-read from the dat rather than taken from the block, so that
    // `--no-cell-statics` looks at the *same* room from the same angle: a control that also
    // turned the camera would not be one.
    let block = u16::try_from(cell.0 >> 16).unwrap_or(0);
    let heading = dereth_world_data::env_cells::EnvCellLoader::new()
        .load_block(store, block)
        .iter()
        .filter(|d| d.id == cell)
        .flat_map(dereth_world_data::env_cells::cell_statics)
        .map(|s| (s.frame.origin.x - p.x, s.frame.origin.y - p.y))
        .max_by(|a, b| {
            dereth_primitives::num::math::hypotf(a.0, a.1)
                .total_cmp(&dereth_primitives::num::math::hypotf(b.0, b.1))
        })
        .map_or(dereth_primitives::Quat::IDENTITY, |(dx, dy)| {
            // Rotating the body's local +y by `t` about z gives `(-sin t, cos t)`, so this is the
            // yaw that points at `(dx, dy)`.
            let t = dereth_primitives::num::math::atan2f(-dx, dy) * 0.5;
            dereth_primitives::Quat::new(
                dereth_primitives::num::math::cosf(t),
                0.0,
                0.0,
                dereth_primitives::num::math::sinf(t),
            )
        });
    if let Some(c) = ws.character.as_mut() {
        c.teleport(dereth_primitives::Position::new(
            cell,
            dereth_primitives::Frame::new(p, heading),
        ));
    }
    tracing::info!(
        "standing in cell {:#010X} at ({:.2}, {:.2}, {:.2})",
        cell.0,
        p.x,
        p.y,
        p.z
    );
}

/// What [`release_block_interiors`] released, and what [`hold_block`] and
/// [`hold_the_players_rooms`] let go.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct InteriorRelease {
    pub cell_statics_destroyed: u64,
    pub cells_released: u64,
    pub buildings_released: u64,
    pub blocks_released: u64,
    /// Rooms let go while their block stayed in the window.
    pub rooms_let_go: u64,
}

impl std::ops::AddAssign for InteriorRelease {
    fn add_assign(&mut self, o: Self) {
        self.cell_statics_destroyed += o.cell_statics_destroyed;
        self.cells_released += o.cells_released;
        self.buildings_released += o.buildings_released;
        self.blocks_released += o.blocks_released;
        self.rooms_let_go += o.rooms_let_go;
    }
}

/// Give the body's physics `block` as the window has just built it.
///
/// The game holds a block's rooms, and the buildings and static objects in them, only while the
/// block is one of the nearest blocks, at full detail, and lets them go when it moves out of
/// them; a cell lookup never brings a room in. So: a block built with its objects
/// (`with_objects`) has its rooms loaded with them; one of the nearest blocks whose objects are
/// still being made is held without loading anything more; and one beyond them lets its rooms go,
/// all but the player's own room and what it sees, and is held without them. The rooms that are
/// solid are then the rooms that are drawn.
///
/// With [`SceneConfig::outer_rooms_solid`] every block's rooms are loaded, the control.
pub fn hold_block(
    ws: &mut WorldState,
    cfg: &SceneConfig,
    block: dereth_primitives::LandblockId,
    with_objects: bool,
    nearest: bool,
) -> InteriorRelease {
    let Some(land) = ws
        .character
        .as_ref()
        .map(|c| std::sync::Arc::clone(c.land()))
    else {
        return InteriorRelease::default();
    };
    land.set_rooms_by_sight(!cfg.whole_blocks_held && !cfg.outer_rooms_solid);
    land.set_rooms_wait_for_statics(cfg.cell_statics);
    if with_objects {
        land.load_built_block_cells(block);
        return InteriorRelease::default();
    }
    if cfg.outer_rooms_solid {
        land.hold_block_without_rooms(block);
        land.load_block_cells(block);
        return InteriorRelease::default();
    }
    let mut out = InteriorRelease::default();
    if !nearest && cfg.release_interiors && land.holds_rooms_of(block) {
        out = let_rooms_go(ws, &land, block);
    }
    land.hold_block_without_rooms(block);
    out
}

/// The player's room and the rooms it sees, when the player stands in a room of `block`.
fn players_rooms_in(
    ws: &WorldState,
    land: &dereth_world_data::land_source::DatLandSource,
    block: u16,
) -> Vec<CellId> {
    let Some(cell) = ws.character.as_ref().map(|c| c.position().cell) else {
        return Vec::new();
    };
    if cell.0 & 0xFFFF < 0x100 || cell.landblock().0 != block {
        return Vec::new();
    }
    let mut keep = vec![cell];
    if let Some(g) = dereth_physics::LandSource::env_cell(land, cell) {
        keep.extend(g.stab_list.iter().copied());
    }
    keep
}

/// Let `block`'s rooms go while it stays in the window, all but the player's own room and what it
/// sees: their static objects' bodies first, as a body may not outlive its cell, then the rooms,
/// their building shells and wiring, then their house restrictions. The objects standing in them
/// and on the block's land leave the world at the next object sync, and the block waits for its
/// static objects again, as the game releases a block's rooms, objects, buildings and statics
/// when it leaves full detail and takes them back only when it returns to it. Its land's statics
/// keep their bodies meanwhile, and are not made twice when it returns.
fn let_rooms_go(
    ws: &mut WorldState,
    land: &dereth_world_data::land_source::DatLandSource,
    block: dereth_primitives::LandblockId,
) -> InteriorRelease {
    let keep = players_rooms_in(ws, land, block.0);
    let base = u32::from(block.0) << 16;
    let mut out = InteriorRelease::default();
    {
        let WorldState {
            character,
            cell_static_objects,
            ..
        } = ws;
        if let Some(c) = character.as_mut() {
            let rooms: Vec<CellId> = cell_static_objects
                .registered_cells()
                .into_iter()
                .filter(|r| r.0 & 0xFFFF_0000 == base && r.0 & 0xFFFF >= 0x100 && !keep.contains(r))
                .collect();
            out.cell_statics_destroyed += cell_static_objects.release_cells(&mut c.world, &rooms);
        }
    }
    let shells = land.building_stats().released;
    let gone = land.let_rooms_go(block, &keep, ws.last_object_time);
    out.buildings_released += land.building_stats().released - shells;
    out.rooms_let_go += gone.len() as u64;
    if let Some(c) = ws.character.as_mut() {
        c.world.release_shadows_from_rooms(&gone);
        for &room in &gone {
            c.world.set_cell_restriction(room, None);
        }
    }
    ws.released_rooms.extend(gone);
    ws.released_land.push(block);
    out
}

/// Hold the player's own room and the rooms it sees, and let go of those held for the player
/// before that it no longer stands in or sees, as the game does on every change of the player's
/// cell. Held as the game holds them (unless [`SceneConfig::whole_blocks_held`]), they are held
/// wherever they are; and in a room that does not see outside they are the only rooms held: every
/// block lets its buildings' rooms go, and holds them again when the player leaves. The rooms let
/// go are kept a while, as the game keeps them, so one held again soon is not read again. Their
/// objects leave the world at the next object sync.
pub fn hold_the_players_rooms(ws: &mut WorldState, cfg: &SceneConfig) -> InteriorRelease {
    let Some(c) = ws.character.as_ref() else {
        return InteriorRelease::default();
    };
    let land = std::sync::Arc::clone(c.land());
    land.set_rooms_by_sight(!cfg.whole_blocks_held && !cfg.outer_rooms_solid);
    land.set_rooms_wait_for_statics(cfg.cell_statics);
    let by_sight = land.rooms_by_sight();
    let now = ws.last_object_time;
    land.use_time(now);
    let cell = c.position().cell;
    let mut gone = land.hold_the_players_rooms((cell.0 != 0).then_some(cell), now);
    let in_a_dungeon = by_sight
        && cell.0 & 0xFFFF >= 0x100
        && dereth_physics::LandSource::env_cell(land.as_ref(), cell)
            .is_some_and(|g| !g.seen_outside);
    land.set_in_a_dungeon(in_a_dungeon);
    if in_a_dungeon {
        let keep = land.players_rooms();
        for block in land.blocks_holding_rooms() {
            gone.extend(land.let_building_rooms_go(block, &keep, now));
        }
    } else if by_sight {
        land.hold_building_rooms_again();
    }
    let mut out = InteriorRelease::default();
    if gone.is_empty() {
        return out;
    }
    {
        let WorldState {
            character,
            cell_static_objects,
            ..
        } = ws;
        if let Some(c) = character.as_mut() {
            out.cell_statics_destroyed += cell_static_objects.release_cells(&mut c.world, &gone);
            c.world.release_shadows_from_rooms(&gone);
            for &room in &gone {
                c.world.set_cell_restriction(room, None);
            }
        }
    }
    out.rooms_let_go += gone.len() as u64;
    ws.released_rooms.extend(gone);
    out
}

/// Release the departed blocks' visible cells and their static objects: the middle step of
/// whole-block release, between releasing the block's objects and the block itself.
///
/// It mirrors streaming in: that loads the block's cells into the land source and then gives
/// their statics bodies, and this destroys the bodies and then releases the cells, because a body
/// may not outlive the cell it stands in. Decode memos (the environment and geometry caches)
/// survive, so a re-entered block re-registers rather than re-decoding.
///
/// The object half is queued in [`WorldState::released_interiors`] even with no body, because
/// the object table is the server's; the geometry half needs the body's physics world.
pub fn release_block_interiors(
    ws: &mut WorldState,
    cfg: &SceneConfig,
    departed: &[(i32, i32)],
) -> InteriorRelease {
    let mut out = InteriorRelease::default();
    if departed.is_empty() || !cfg.release_interiors {
        return out;
    }
    ws.released_interiors.extend(
        departed
            .iter()
            .filter_map(|&(bx, by)| block_id(bx, by).map(dereth_primitives::LandblockId)),
    );
    let WorldState {
        character,
        cell_static_objects,
        ..
    } = ws;
    let Some(c) = character.as_mut() else {
        return out;
    };
    let land = std::sync::Arc::clone(c.land());
    for &(bx, by) in departed {
        let Some(block) = block_id(bx, by) else {
            continue;
        };
        // The bodies first: a shadow left in a cell that no longer exists is the one ordering
        // that would leave the table inconsistent.
        out.cell_statics_destroyed += cell_static_objects.release_block(&mut c.world, block);
        let (cells, buildings) = land.release_visible_cells(dereth_primitives::LandblockId(block));
        out.cells_released += cells;
        out.buildings_released += buildings;
        c.world
            .forget_empty_cells(dereth_primitives::LandblockId(block));
        out.blocks_released += 1;
    }
    out
}

/// Place the camera for a scene with no body yet: over the middle of the viewer's block, high
/// enough to see it, looking north and down. Fixed, so a capture of it is a regression test.
///
/// # Errors
/// [`WorldError::NoSuchLandblock`](dereth_world_data::landblock::WorldError::NoSuchLandblock) when no block of the window has a mesh.
pub fn place_load_camera(
    ws: &mut WorldState,
    cfg: &SceneConfig,
) -> Result<(), dereth_world_data::landblock::WorldError> {
    use crate::world_stream::SlotMesh;
    let window = &ws.streamer.window;
    let r = window.mid_radius();
    let w = window.mid_width();
    let ground = window
        .slot(r, r)
        .and_then(|s| s.mesh.as_ref())
        .and_then(SlotMesh::get::<LandblockMesh>)
        .map(|m| m.max_zval)
        .or_else(|| {
            (0..w)
                .flat_map(|xi| (0..w).map(move |yi| (xi, yi)))
                .find_map(|(xi, yi)| {
                    window
                        .slot(xi, yi)
                        .and_then(|s| s.mesh.as_ref())
                        .and_then(SlotMesh::get::<LandblockMesh>)
                        .map(|m| m.max_zval)
                })
        })
        .ok_or(dereth_world_data::landblock::WorldError::NoSuchLandblock(
            cfg.landblock,
        ))?
        - dereth_terrain::consts::MAX_OBJECT_HEIGHT;
    let length = dereth_terrain::consts::BLOCK_LENGTH;
    ws.camera = FreeCamera::new(
        Vec3::new(length * 0.5, -length * 0.35, ground + cfg.camera_height),
        0.0,
        -0.42,
    );
    Ok(())
}

/// What a resident block's next build has to do: everything, or the mesh alone (its ring or
/// stitch direction changed and its objects stay). A full build covers a re-mesh, so `Full` is
/// never downgraded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockWork {
    Full,
    Mesh,
}

/// One resident block of a world with no device.
#[derive(Debug, Default)]
struct ResidentBlock {
    statics: BlockStatics,
    /// Whether the block was built with its objects: a block enters the window at the outermost
    /// ring, normally outside the scenery radius, and only later scrolls into it.
    with_objects: bool,
    /// The mesh's side cell count those objects were placed at; objects of every kind need full
    /// detail, so a change of detail level must not reuse them.
    side_cell_count: u8,
}

/// The resident landblocks of a world with no device, and the work queued for them: the
/// counterpart of a drawing presentation's own block table, holding only what physics needs.
///
/// It follows the streaming window as a drawing presentation does: a slot that arrives is built
/// in full, one whose ring or stitch changed is re-meshed and keeps its objects when its detail
/// level did not change, a block that scrolls into or out of the scenery radius gains or loses
/// its objects, and a block that leaves the window releases its interiors.
#[derive(Debug)]
pub struct BlockResidency {
    region: Region,
    table: [f32; dereth_terrain::consts::LAND_HEIGHT_TABLE_LEN],
    cells: dereth_world_data::env_cells::EnvCellLoader,
    pending: BTreeMap<(i32, i32), BlockWork>,
    blocks: BTreeMap<(i32, i32), ResidentBlock>,
    /// What streaming has let go of rooms while their blocks stayed in the window. Cumulative.
    pub rooms_released: InteriorRelease,
    /// The body's land's rooms held when [`Self::register`] last looked.
    rooms_registered: Option<u64>,
}

impl BlockResidency {
    #[must_use]
    pub fn new(region: Region) -> Self {
        let table = dereth_terrain::land::mesh::height_table(&region);
        Self {
            region,
            table,
            cells: dereth_world_data::env_cells::EnvCellLoader::new(),
            pending: BTreeMap::new(),
            blocks: BTreeMap::new(),
            rooms_released: InteriorRelease::default(),
            rooms_registered: None,
        }
    }

    #[must_use]
    pub fn region(&self) -> &Region {
        &self.region
    }

    /// The resident blocks, ascending.
    pub fn resident(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.blocks.keys().copied()
    }

    /// The resident blocks built with their objects, ascending.
    pub fn with_objects(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.blocks
            .iter()
            .filter(|(_, b)| b.with_objects)
            .map(|(k, _)| *k)
    }

    /// Whether any block is still waiting to be built.
    #[must_use]
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Every resident block's simulation content, in block order.
    pub fn statics_mut(&mut self) -> impl Iterator<Item = &mut BlockStatics> {
        self.blocks.values_mut().map(|b| &mut b.statics)
    }

    fn wants_objects(ws: &WorldState, cfg: &SceneConfig, xi: u32, yi: u32) -> bool {
        ws.streamer
            .wants_objects(xi, yi, cfg.land_radius, cfg.scenery_radius)
    }

    fn want(&mut self, ws: &WorldState, xi: u32, yi: u32, work: BlockWork) {
        let Some(slot) = ws.streamer.window.slot(xi, yi) else {
            return;
        };
        self.pending
            .entry((slot.block_x, slot.block_y))
            .and_modify(|w| {
                if work == BlockWork::Full {
                    *w = BlockWork::Full;
                }
            })
            .or_insert(work);
    }

    /// Take the window's actions from a scroll (or the first fill): queue the builds they ask
    /// for, and release every block the scroll pushed off the edge.
    pub fn queue(
        &mut self,
        ws: &mut WorldState,
        cfg: &SceneConfig,
        actions: &[dereth_landscape::SlotAction],
    ) -> InteriorRelease {
        use dereth_landscape::SlotAction;
        let w = ws.streamer.window.mid_width();
        let mut live = std::collections::BTreeSet::new();
        for (index, action) in actions.iter().enumerate() {
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            let (xi, yi) = (index / w, index % w);
            let Some(slot) = ws.streamer.window.slot(xi, yi) else {
                continue;
            };
            let block = (slot.block_x, slot.block_y);
            live.insert(block);
            match action {
                SlotAction::Fetched { .. } => self.want(ws, xi, yi, BlockWork::Full),
                SlotAction::Resized { .. } | SlotAction::Restitched { .. } => {
                    self.want(ws, xi, yi, BlockWork::Mesh);
                }
                SlotAction::Unchanged | SlotAction::Released => {}
            }
            // A block that scrolled into the scenery radius grows its objects now, and one that
            // scrolled out of it releases them.
            if let Some(b) = self.blocks.get(&block) {
                if b.with_objects != Self::wants_objects(ws, cfg, xi, yi) {
                    self.want(ws, xi, yi, BlockWork::Full);
                }
            }
        }
        let departed: Vec<(i32, i32)> = self
            .blocks
            .keys()
            .copied()
            .filter(|k| !live.contains(k))
            .collect();
        for k in &departed {
            self.blocks.remove(k);
        }
        release_block_interiors(ws, cfg, &departed)
    }

    /// The window slot currently holding `block`, if it is still in the window.
    fn slot_of_block(ws: &WorldState, (bx, by): (i32, i32)) -> Option<(u32, u32)> {
        let (vx, vy) = ws.streamer.window.viewer_block()?;
        let r = i32::try_from(ws.streamer.window.mid_radius()).ok()?;
        let (xi, yi) = (
            u32::try_from(bx - vx + r).ok()?,
            u32::try_from(by - vy + r).ok()?,
        );
        let slot = ws.streamer.window.slot(xi, yi)?;
        ((slot.block_x, slot.block_y) == (bx, by)).then_some((xi, yi))
    }

    /// Whether a block the player can reach (inside the scenery radius, or in a dungeon the
    /// player's own block alone: [`WorldState::holds_the_tunnel`]) is still waiting to be built.
    #[must_use]
    pub fn loading_near_viewer(&self, ws: &WorldState, cfg: &SceneConfig) -> bool {
        self.pending
            .keys()
            .filter_map(|&b| Self::slot_of_block(ws, b))
            .any(|(xi, yi)| ws.holds_the_tunnel(xi, yi, cfg.land_radius, cfg.scenery_radius))
    }

    /// The landscape half of a teleport: every resident block released regardless of how near
    /// the destination is (a re-centre would keep the blocks the two windows share, so it cannot
    /// stand in for this), the queue dropped, and a window of the same radius scrolled onto the
    /// destination and queued in full.
    pub fn release_for_teleport(
        &mut self,
        ws: &mut WorldState,
        cfg: &SceneConfig,
        destination: dereth_primitives::LandblockId,
    ) -> InteriorRelease {
        let departed: Vec<(i32, i32)> = self.blocks.keys().copied().collect();
        self.pending.clear();
        self.blocks.clear();
        let released = release_block_interiors(ws, cfg, &departed);
        let radius = ws.streamer.window.mid_radius();
        let was = ws.streamer.window.viewer_block();
        ws.streamer.window =
            dereth_landscape::LandblockWindow::with_spec(radius, ws.streamer.window.spec());
        let viewer = (i32::from(destination.x()), i32::from(destination.y()));
        if let Some(was) = was {
            crate::world_step::rebase_render_space_particles(
                ws,
                (viewer.0 - was.0, viewer.1 - was.1),
            );
        }
        let actions = ws.streamer.window.update_block(viewer);
        self.queue(ws, cfg, &actions);
        released
    }

    /// Build every queued block (mesh, then objects when the block wants them), load the built
    /// blocks' cells into the body's land source, and register their statics and restrictions.
    pub fn stream(&mut self, ws: &mut WorldState, store: &RetailDatStore, cfg: &SceneConfig) {
        self.stream_where(ws, store, cfg, |_| true);
    }

    /// [`Self::stream`] for the queued blocks `take` names (by block x and y) alone; the rest stay
    /// queued.
    pub fn stream_where(
        &mut self,
        ws: &mut WorldState,
        store: &RetailDatStore,
        cfg: &SceneConfig,
        mut take: impl FnMut((i32, i32)) -> bool,
    ) {
        self.rooms_released += hold_the_players_rooms(ws, cfg);
        self.register_rooms_taken_in(ws, store, cfg);
        let (order, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|(block, _)| take(*block));
        self.pending = rest.into_iter().collect();
        if order.is_empty() {
            return;
        }
        let mut touched = Vec::new();
        for (block, work) in order {
            let Some((xi, yi)) = Self::slot_of_block(ws, block) else {
                continue;
            };
            touched.push(block);
            self.build(ws, store, cfg, xi, yi, work);
        }
        for (bx, by) in touched {
            if let Some(id) = block_id(bx, by) {
                // A block beyond the scenery radius grows no statics, so the server's objects do
                // not enter it, and it holds no rooms.
                let with_objects = self.blocks.get(&(bx, by)).is_some_and(|b| b.with_objects);
                let nearest = Self::slot_of_block(ws, (bx, by))
                    .is_some_and(|(xi, yi)| Self::wants_objects(ws, cfg, xi, yi));
                self.rooms_released += hold_block(
                    ws,
                    cfg,
                    dereth_primitives::LandblockId(id),
                    with_objects,
                    nearest,
                );
            }
        }
        self.rooms_released += hold_the_players_rooms(ws, cfg);
        self.register(ws, store, cfg);
    }

    /// Register every resident block's not-yet-registered statics and restrictions: after a
    /// build, and again when a body arrives.
    pub fn register(&mut self, ws: &mut WorldState, store: &RetailDatStore, cfg: &SceneConfig) {
        init_cell_statics(ws, store, cfg, self.statics_mut());
        init_cell_restrictions(ws, self.statics_mut());
        self.register_rooms_taken_in(ws, store, cfg);
        // What stood in the world already and reaches into the blocks built.
        if let Some(c) = ws.character.as_mut() {
            c.world.register_in_cells_come_in();
        }
    }

    /// The statics and house barriers of rooms the body's land has taken in since their blocks'
    /// were registered (the player's room and the rooms it sees, a block's buildings' rooms held
    /// again), registered now; a room registered already is left as it is.
    fn register_rooms_taken_in(
        &mut self,
        ws: &mut WorldState,
        store: &RetailDatStore,
        cfg: &SceneConfig,
    ) {
        let Some(serial) = ws.character.as_ref().map(|c| c.land().held_serial()) else {
            return;
        };
        let waiting = ws
            .character
            .as_ref()
            .is_some_and(|c| !c.land().rooms_ahead().is_empty());
        if self.rooms_registered == Some(serial) && !waiting {
            return;
        }
        self.rooms_registered = Some(serial);
        let WorldState {
            character,
            cell_static_objects,
            ..
        } = ws;
        let Some(c) = character.as_mut() else {
            return;
        };
        for b in self.blocks.values().map(|b| &b.statics) {
            if cfg.cell_statics && b.statics_registered {
                cell_static_objects.init(store, &mut c.world, &b.cell_statics);
            }
            if b.restrictions_registered {
                for &(cell, obj) in &b.cell_restrictions {
                    c.world.set_cell_restriction(cell, Some(obj));
                }
            }
        }
        // What stood in the world already and reaches into the rooms taken in.
        c.world.register_in_cells_come_in();
        // The rooms waiting for their statics have them now, where their block's are made.
        let land = std::sync::Arc::clone(c.land());
        let made: Vec<CellId> = land
            .rooms_ahead()
            .into_iter()
            .filter(|r| {
                let block = r.landblock().0;
                let key = (i32::from(block >> 8), i32::from(block & 0xFF));
                self.blocks
                    .get(&key)
                    .is_none_or(|b| b.statics.statics_registered || !cfg.cell_statics)
            })
            .collect();
        land.statics_made_for(&made);
    }

    fn build(
        &mut self,
        ws: &mut WorldState,
        store: &RetailDatStore,
        cfg: &SceneConfig,
        xi: u32,
        yi: u32,
        work: BlockWork,
    ) {
        let Some(slot) = ws.streamer.window.slot(xi, yi) else {
            return;
        };
        let (bx, by, lod_div, dir) = (slot.block_x, slot.block_y, slot.lod_div, slot.trans_dir);
        let Some(lb) = read_landblock_on(store, &self.region.land_defs.land_grid(), bx, by) else {
            // The world edge: nothing is there and nothing is an error.
            self.blocks.remove(&(bx, by));
            return;
        };
        let mesh = dereth_terrain::land::mesh::generate_landblock_with_table(
            &lb,
            &self.region,
            &self.table,
            bx,
            by,
            lod_div,
            dir,
        );
        let wants_objects = Self::wants_objects(ws, cfg, xi, yi);
        let previous = self.blocks.remove(&(bx, by));
        // A re-mesh keeps the block's objects only at an unchanged detail level: objects of every
        // kind need full detail, so a demotion drops them and a promotion places them.
        let reuse = work == BlockWork::Mesh
            && wants_objects
            && previous
                .as_ref()
                .is_some_and(|b| b.with_objects && b.side_cell_count == mesh.side_cell_count);
        let block = match previous {
            Some(b) if reuse => b,
            _ if wants_objects => {
                let land = land_content(
                    store,
                    &self.region,
                    &lb,
                    &mesh,
                    bx,
                    by,
                    cfg.lod_object_guard,
                );
                let decoded = block_id(bx, by)
                    .map(|id| self.cells.load_block(store, id))
                    .unwrap_or_default();
                let (interior_restrictions, per_cell) =
                    interior_content(&decoded, cfg.cell_statics);
                let mut cell_restrictions = land.cell_restrictions;
                cell_restrictions.extend(interior_restrictions);
                ResidentBlock {
                    statics: BlockStatics {
                        cell_statics: per_cell.into_iter().flatten().collect(),
                        land_statics: land.land_statics,
                        cell_restrictions,
                        statics_registered: false,
                        restrictions_registered: false,
                    },
                    with_objects: true,
                    side_cell_count: mesh.side_cell_count,
                }
            }
            _ => ResidentBlock::default(),
        };
        ws.streamer
            .window
            .set_mesh(xi, yi, crate::world_stream::SlotMesh::new(mesh));
        self.blocks.insert((bx, by), block);
    }
}

/// Build a scene's world with no device: the starting state, the window scrolled onto the
/// configured landblock and built, and the camera placed over it. With `cfg.character`, a body
/// is attached too, exactly as a drawing presentation attaches one.
///
/// # Errors
/// The region will not load, the configured landblock is not in the cell file, or the body will
/// not build.
pub fn load(
    store: &std::sync::Arc<RetailDatStore>,
    cfg: &SceneConfig,
) -> Result<(WorldState, BlockResidency), dereth_world_data::landblock::WorldError> {
    let region = dereth_world_data::landblock::load_region(store)?;
    let mut ws = WorldState::new(&region, cfg);
    let mut residency = BlockResidency::new(region);
    // Every slot comes back `Fetched` because the window did not exist: the full-reload path.
    let actions = ws
        .streamer
        .window
        .update_block(dereth_world_data::landblock::block_xy(cfg.landblock));
    residency.queue(&mut ws, cfg, &actions);
    residency.stream(&mut ws, store, cfg);
    if residency.blocks.is_empty() {
        return Err(dereth_world_data::landblock::WorldError::NoSuchLandblock(
            cfg.landblock,
        ));
    }
    place_load_camera(&mut ws, cfg)?;
    ws.update_viewer_cell();
    if cfg.character {
        attach_body(&mut ws, &mut residency, store, cfg)?;
    }
    Ok((ws, residency))
}

/// Attach a body to a world with no device, in a drawing presentation's order with the drawing
/// left out: the body, its sound table, its place in the world, the resident blocks' statics and
/// restrictions, the start cell, and the camera following it.
///
/// # Errors
/// The body will not build.
pub fn attach_body(
    ws: &mut WorldState,
    residency: &mut BlockResidency,
    store: &std::sync::Arc<RetailDatStore>,
    cfg: &SceneConfig,
) -> Result<(), dereth_world_data::landblock::WorldError> {
    let character = body_for(store, &residency.region, cfg)
        .map_err(|e| dereth_world_data::landblock::WorldError::Render(e.to_string()))?;
    ws.character_sound_table = body_sound_table(&character);
    // This world builds every block it holds in one call, statics and all where it grows them.
    let resident: Vec<((i32, i32), bool)> = residency
        .blocks
        .iter()
        .map(|(&b, r)| (b, r.with_objects))
        .collect();
    place_body(ws, cfg, character, resident);
    residency.register(ws, store, cfg);
    stand_at_start_cell(ws, store, cfg);
    ws.follow_character();
    Ok(())
}

#[cfg(test)]
#[path = "world_build_rooms_tests.rs"]
mod rooms_tests;

#[cfg(test)]
#[path = "world_build_draw_tests.rs"]
mod draw_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_id_is_only_inside_the_world() {
        assert_eq!(block_id(0xA9, 0xB4), Some(0xA9B4));
        assert_eq!(block_id(0xFE, 0), Some(0xFE00));
        assert_eq!(block_id(0xFF, 0), None);
        assert_eq!(block_id(-1, 3), None);
    }

    fn retail_store() -> std::sync::Arc<RetailDatStore> {
        std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
            panic!(
                "the retail dats are this test's oracle and they are not under {}",
                dereth_dat::testing::dat_dir().display()
            )
        }))
    }

    /// With no body there is no physics world to register into: nothing is marked registered,
    /// so the blocks are registered when a body arrives.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn statics_and_restrictions_wait_for_a_body() {
        let store = retail_store();
        let region = dereth_world_data::landblock::load_region(&store).expect("the region");
        let cfg = SceneConfig::default();
        let mut ws = WorldState::new(&region, &cfg);
        let mut block = BlockStatics {
            land_statics: vec![CellStatic {
                cell: CellId(0xA9B4_0001),
                id: DataId(0x0100_0001),
                frame: dereth_primitives::Frame::default(),
                scale: 1.0,
            }],
            cell_restrictions: vec![(CellId(0xA9B4_0001), ObjectId(1))],
            ..BlockStatics::default()
        };
        assert!(init_cell_statics(&mut ws, &store, &cfg, [&mut block]).is_empty());
        init_cell_restrictions(&mut ws, [&mut block]);
        assert!(!block.statics_registered);
        assert!(!block.restrictions_registered);
        assert_eq!(ws.restricted_cells, 0);
    }

    /// Holtburg's land, `(bx, by)`'s record and its mesh at full detail.
    fn full_detail(
        store: &RetailDatStore,
        region: &Region,
        bx: i32,
        by: i32,
    ) -> (CellLandblock, LandblockMesh) {
        let lb = read_landblock(store, bx, by).expect("the landblock");
        let table = dereth_terrain::land::mesh::height_table(region);
        let mesh = dereth_terrain::land::mesh::generate_landblock_with_table(
            &lb,
            region,
            &table,
            bx,
            by,
            1,
            dereth_landscape::Direction::InViewerBlock,
        );
        (lb, mesh)
    }

    /// A world with no scenery layer, as every retail world is, grows each block by its region's
    /// scenes: the same objects at the same places as the region's generator itself, and no
    /// frills.
    ///
    /// Behaviour: none (the choice between a world's scenery layer and its region's scenes; the region's scenes are held by the scenery tests)
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_world_without_a_scenery_layer_grows_its_regions_scenes_unchanged() {
        let store = retail_store();
        assert!(scenery_layer(&store).is_none());
        let region = dereth_world_data::landblock::load_region(&store).expect("the region");
        let mut grown = 0;
        for (bx, by) in [(0xA8, 0xB3), (0xA9, 0xB3), (0xAA, 0xB5), (0x7D, 0x64)] {
            let (lb, mesh) = full_detail(&store, &region, bx, by);
            let c = land_content(&store, &region, &lb, &mesh, bx, by, true);
            let env = SceneryEnv {
                scenes: &|id| read_scene(&store, id),
                has_building: &|cell| {
                    c.lbi.as_ref().is_some_and(|i| {
                        i.buildings
                            .iter()
                            .any(|b| outside_cell_index(b.frame.origin.x, b.frame.origin.y) == cell)
                    })
                },
                shape: &|id| crate::models::within_block_shape(&store, id),
            };
            assert_eq!(
                c.placed,
                generate_scenery(&lb, &mesh, &region, bx, by, &env)
            );
            assert_eq!(c.frills_from, c.placed.len());
            grown += c.placed.len();
        }
        assert!(grown > 0, "the blocks grow scenery");
    }

    /// A world whose portal holds a scenery layer grows its blocks by the layer instead of its
    /// region's scenes: the layer's objects alone, its frills after the rest, and only the rest
    /// have collision records. The world laid over a later write grows its tiles as written then.
    ///
    /// Behaviour: none (the choice between a world's scenery layer and its region's scenes; the layer's growth is held by its own tests)
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_world_with_a_scenery_layer_grows_the_layer_and_its_frills_have_no_collision() {
        use dereth_dat::overlay::{OverlayDir, OverlayWriter};
        use dereth_scenery::layer::{tile_record, Head, HEAD};
        use dereth_scenery::{Group, Member, Scene, SceneLevel, SceneryKind, Tile, WeightedScene};
        const SOLID: u32 = 0x0200_0001;
        const FRILL: u32 = 0x0200_0002;
        let group = |at: (f32, f32), object: u32| Group {
            min_location: Vec3::new(at.0, at.1, 0.0),
            max_location: Vec3::new(at.0, at.1, 0.0),
            frequency: 1.0,
            min_scale: Vec3::new(1.0, 1.0, 1.0),
            max_scale: Vec3::new(1.0, 1.0, 1.0),
            min_slope: 1.0,
            max_slope: 0.0,
            above_dry_land_type: 3,
            members: vec![Member::Object(object)],
            ..Group::default()
        };
        // One tile over the west of block 0xA8B4 (the open land west of Holtburg), every point
        // of its one kind: an object two meters east of the point, a frill five east.
        let (bx, by) = (0xA8, 0xB4);
        #[allow(clippy::cast_precision_loss)]
        let origin = [bx as f32 * 192.0, by as f32 * 192.0];
        let head = Head {
            spacing: 10.0,
            origin,
            squares: 16,
            kinds: vec![(
                "Lawn".to_owned(),
                SceneryKind {
                    scenes: vec![WeightedScene {
                        scene: 5,
                        frequency: 1.0,
                    }],
                },
            )],
            scenes: vec![(
                5,
                Scene {
                    levels: vec![SceneLevel {
                        min_distance: 1.0,
                        ideal_distance: 1.0,
                        max_distance: 1.0,
                        members: vec![Member::Group(Box::new(group((2.0, 0.0), SOLID)))],
                    }],
                    decoration: Some(group((5.0, 0.0), FRILL)),
                },
            )],
            variants: Vec::new(),
            clearances: Vec::new(),
        };
        let tile = Tile {
            water: None,
            kinds: vec![1; 256],
        };
        let store = retail_store();
        let scratch = dereth_dat::testing::ScratchDir::new("scenery-layer").expect("scratch");
        // The world, its overlay written into folder `name` with `tile`.
        let laid = |name: &str, tile: &Tile| {
            let dir = OverlayDir::new(&scratch.path().join(name)).expect("an overlay folder");
            let base = store.portal().base();
            let mut w = OverlayWriter::open_or_create(
                &dir.container(dereth_dat::ModernDat::Portal),
                &base,
                "portal.dat",
                "a world",
                1,
            )
            .expect("the overlay");
            w.save(&base, DataId(HEAD), &head.encode(), 1, 1_000_000, 1)
                .expect("the head");
            let tile_id = tile_record(0, 0).expect("a tile");
            w.save(&base, DataId(tile_id), &tile.encode(), 1, 1_000_000, 1)
                .expect("the tile");
            w.flush(1).expect("flushed");
            drop(w);
            std::sync::Arc::new(
                (*store)
                    .clone()
                    .with_overlay(&dir, Some("a world"))
                    .expect("the overlay opens over the portal"),
            )
        };
        let world = laid("world", &tile);
        assert!(scenery_layer(&world).is_some());
        let region = dereth_world_data::landblock::load_region(&world).expect("the region");
        let (lb, mesh) = full_detail(&world, &region, bx, by);
        let c = land_content(&world, &region, &lb, &mesh, bx, by, true);
        let solid = c.frills_from;
        assert!(
            solid > 0 && c.placed.len() > solid,
            "both grow: {solid} of {}",
            c.placed.len()
        );
        assert!(c.placed[..solid].iter().all(|p| p.gfxobj == DataId(SOLID)));
        assert!(c.placed[solid..].iter().all(|p| p.gfxobj == DataId(FRILL)));
        assert!(
            c.placed.iter().all(|p| p.frame.origin.x < 160.0),
            "only the tile grows"
        );
        for (i, p) in c.placed[..solid].iter().enumerate() {
            assert_eq!(c.land_statics[i].id, p.gfxobj);
        }
        assert!(
            c.land_statics.iter().all(|s| s.id != DataId(FRILL)),
            "no frill collides"
        );
        assert_eq!(
            c.land_statics.len(),
            solid + c.object_slots.iter().flatten().count()
        );
        // The same files without the layer grow the region's own scenes there.
        let plain = land_content(&store, &region, &lb, &mesh, bx, by, true);
        assert!(plain.placed.iter().all(|p| p.gfxobj != DataId(SOLID)));
        // The world laid over a later write of its tile, as an editor lays it after each edit,
        // grows the tile as written then, whatever was grown before.
        drop(world);
        let bare = Tile {
            water: None,
            kinds: vec![0; 256],
        };
        let later = laid("later", &bare);
        let c = land_content(&later, &region, &lb, &mesh, bx, by, true);
        assert!(
            c.placed
                .iter()
                .all(|p| p.gfxobj != DataId(SOLID) && p.gfxobj != DataId(FRILL)),
            "a tile of no kinds grows nothing"
        );
    }

    /// The nine blocks around Holtburg at full detail: every scenery placement has its collision
    /// record at its own index, every resolved static's recorded index names a record for that
    /// static, the scenery comes first, and the neighbourhood grows scenery (the town's own block,
    /// all road and buildings, grows none).
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn holtburgs_statics_pair_each_placement_with_its_record() {
        let store = retail_store();
        let region = dereth_world_data::landblock::load_region(&store).expect("the region");
        let table = dereth_terrain::land::mesh::height_table(&region);
        let mut scenery = 0;
        for bx in 0xA8..=0xAA {
            for by in 0xB3..=0xB5 {
                let lb = read_landblock(&store, bx, by).expect("the landblock");
                let mesh = dereth_terrain::land::mesh::generate_landblock_with_table(
                    &lb,
                    &region,
                    &table,
                    bx,
                    by,
                    1,
                    dereth_landscape::Direction::InViewerBlock,
                );
                let c = land_content(&store, &region, &lb, &mesh, bx, by, true);
                assert!(c.full_detail);
                scenery += c.placed.len();
                for (i, p) in c.placed.iter().enumerate() {
                    assert_eq!(c.land_statics[i].id, p.gfxobj);
                    assert_eq!(c.land_statics[i].cell, p.cell);
                }
                let objects = c.lbi.as_ref().map_or(0, |info| info.objects.len());
                assert_eq!(c.object_slots.len(), objects);
                if let Some(info) = &c.lbi {
                    for (o, slot) in info.objects.iter().zip(&c.object_slots) {
                        if let Some((cell, i)) = slot {
                            assert_eq!(c.land_statics[*i].id, o.id);
                            assert_eq!(c.land_statics[*i].cell, *cell);
                            assert!(*i >= c.placed.len());
                        }
                    }
                }
                assert_eq!(
                    c.land_statics.len(),
                    c.placed.len() + c.object_slots.iter().flatten().count()
                );
            }
        }
        assert!(scenery > 0, "the neighbourhood grows scenery");
    }

    /// Holtburg with no device: a body stands in it, every block of the window is resident, the
    /// neighbourhood's statics are solid and the camera follows the body.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn holtburg_loads_with_a_body_and_solid_statics_and_no_device() {
        let store = retail_store();
        let cfg = SceneConfig {
            landblock: 0xA9B4,
            character: true,
            ..SceneConfig::default()
        };
        let (ws, residency) = load(&store, &cfg).expect("the world loads");
        let c = ws.character.as_ref().expect("a body");
        assert_eq!(c.position().cell.0 >> 16, 0xA9B4);
        let w = ws.streamer.window.mid_width() as usize;
        assert_eq!(residency.resident().count(), w * w);
        assert!(!residency.has_pending());
        assert!(
            !ws.cell_static_objects.is_empty(),
            "the statics have bodies"
        );
        assert!(ws.character_sound_table.is_some());
    }

    /// At a scenery radius of 2 the client's window meshes the 5x5 blocks round Holtburg at full
    /// detail and the second ring grows its objects; with retail's rings that ring is coarse and
    /// the guard leaves it bare.
    ///
    /// Behaviour: none (a scenery radius past retail's is a setting of this client)
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_scenery_radius_of_two_grows_the_second_ring_at_full_detail() {
        let store = retail_store();
        let second_ring = |full_detail_scenery: bool| -> Vec<(bool, u8, usize)> {
            let cfg = SceneConfig {
                landblock: 0xA9B4,
                character: false,
                land_radius: 3,
                scenery_radius: 2,
                full_detail_scenery,
                ..SceneConfig::default()
            };
            let (_, residency) = load(&store, &cfg).expect("the world loads");
            residency
                .blocks
                .iter()
                .filter(|((bx, by), _)| (bx - 0xA9).abs().max((by - 0xB4).abs()) == 2)
                .map(|(_, b)| {
                    (
                        b.with_objects,
                        b.side_cell_count,
                        b.statics.land_statics.len(),
                    )
                })
                .collect()
        };
        let full = second_ring(true);
        assert_eq!(full.len(), 16, "the second ring is sixteen blocks");
        assert!(
            full.iter().all(|&(objects, side, _)| objects && side == 8),
            "every block of the second ring is full detail and grows its objects: {full:?}"
        );
        assert!(
            full.iter().map(|b| b.2).sum::<usize>() > 100,
            "the second ring stands its scenery and statics: {full:?}"
        );
        let retail = second_ring(false);
        assert!(
            retail
                .iter()
                .all(|&(_, side, statics)| side == 4 && statics == 0),
            "retail's second ring is coarse and bare: {retail:?}"
        );
    }

    /// `Item_CreateObject` (`0xF745`) for a portal at `pos`, as the server describes one: its own
    /// setup, ethereal, falling, lit.
    pub(super) fn portal_created_at(
        id: ObjectId,
        pos: dereth_primitives::Position,
    ) -> dereth_client_net::client_session::SessionEvent {
        use dereth_protocol::Message as _;
        let payload = dereth_protocol::objects::ObjectCreatePayload {
            id,
            objdesc: Default::default(),
            physicsdesc: dereth_protocol::types::PhysicsDesc {
                bitfield: dereth_protocol::types::physicsdesc::flags::POSITION
                    | dereth_protocol::types::physicsdesc::flags::SETUP,
                setup_id: Some(0x0200_01B3),
                position: Some(dereth_protocol::types::PositionWire {
                    objcell_id: pos.cell.raw(),
                    frame: dereth_protocol::types::Frame {
                        origin: pos.frame.origin.into(),
                        orientation: pos.frame.rotation.into(),
                    },
                }),
                state: 0x0C0C,
                ..Default::default()
            },
            wdesc: dereth_protocol::types::PublicWeenieDesc {
                name: "Portal".into(),
                obj_type: 0x0001_0000,
                ..Default::default()
            },
        };
        dereth_client_net::client_session::SessionEvent::WorldObject {
            opcode: dereth_protocol::objects::ItemCreateObject::OPCODE,
            body: dereth_protocol::write_body(&dereth_protocol::objects::ItemCreateObject(payload))
                .expect("the create encodes"),
        }
    }

    /// A portal the server sends onto the dais of the Holtburg Redoubt's hall in the frames after
    /// the player has been teleported into the dungeon, before the window has built the block and
    /// given the dais its body, waits outside the world, and once the block is whole it is put down
    /// on the dais, 0.92 m above the floor, and stays there. Put down at once, it lands on the
    /// floor under the missing dais and stays sunk in it. Once built, the block keeps the dais's
    /// body while the window holds it without drawing it, so a second portal sent then stands on
    /// the dais at once.
    ///
    /// Behaviour: world.landblock-arrival.an-object-sent-before-the-block-is-whole-waits-and-stands-on-its-statics
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn an_object_sent_into_the_arrival_block_before_it_is_built_stands_on_its_statics() {
        use dereth_physics::LandSource as _;
        use dereth_primitives::{Frame, LandblockId, LocalTime, Position, Quat};

        const PORTAL: ObjectId = ObjectId(0x7000_0001);
        const REDOUBT: LandblockId = LandblockId(0x0163);
        let at = |cell: u32, x: f32, y: f32, z: f32| {
            Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
        };
        // The dais's top, and the floor beside it where the player arrives.
        let dais = at(0x0163_0137, 47.0, -25.75, -11.08);
        let floor = at(0x0163_0136, 48.75, -23.0, -12.0);
        let create = |id: ObjectId| portal_created_at(id, dais);

        let store = retail_store();
        let cfg = SceneConfig {
            landblock: 0xA9B4,
            character: true,
            ..SceneConfig::default()
        };
        let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
        let mut stream = crate::objects::ObjectStream::new();
        let mut counters = crate::world_objects::ObjectCounters::default();
        let now = std::cell::Cell::new(2.0);
        // One frame: the objects synchronised and placed, then a physics step.
        let mut frame = |ws: &mut WorldState, stream: &mut crate::objects::ObjectStream| {
            now.set(now.get() + 1.0 / 20.0);
            crate::world_objects::sync_objects(
                ws,
                &store,
                &cfg,
                stream,
                &mut counters,
                &mut crate::world_objects::NoAppearance,
            )
            .expect("the objects synchronise");
            let c = ws.character.as_mut().expect("a body");
            stream.sync_physics_at(&store, &mut c.world, LocalTime(now.get()));
            c.update(LocalTime(now.get()));
        };
        let portal = |ws: &WorldState, id: ObjectId| {
            let c = ws.character.as_ref().expect("a body");
            let o = c.world.get(c.world.by_object_id(id)?)?;
            o.cell.map(|_| o.position.frame.origin)
        };

        // The teleport the server sent, then the window scrolled onto the dungeon, as the client
        // takes them: the body stands in the dungeon's cells before the window has built it.
        {
            let c = ws.character.as_mut().expect("a body");
            crate::app::complete_player_teleport_at(
                floor,
                c,
                &mut crate::character::MovementCommands::default(),
                &mut crate::character::CharacterInput::default(),
                |_| {},
            );
            assert!(
                c.land().landblock_resident(REDOUBT) && c.land().cells_loaded_ahead(REDOUBT),
                "the arrival loads the dungeon's cells ahead of the window"
            );
        }
        let _ = residency.release_for_teleport(&mut ws, &cfg, REDOUBT);
        stream.apply_event(&create(PORTAL), LocalTime(now.get()));
        for _ in 0..40 {
            frame(&mut ws, &mut stream);
        }
        let waited = portal(&ws, PORTAL);
        assert_eq!(waited, None, "the portal entered a block with no statics");

        // The window builds the block; the portal goes in, onto the dais.
        residency.stream(&mut ws, &store, &cfg);
        assert!(!ws
            .character
            .as_ref()
            .expect("a body")
            .land()
            .cells_loaded_ahead(REDOUBT));
        for _ in 0..80 {
            frame(&mut ws, &mut stream);
        }
        let stood =
            portal(&ws, PORTAL).expect("the portal is in the world once the block is whole");
        assert!(
            (stood.z - dais.frame.origin.z).abs() < 0.1
                && (stood.x - dais.frame.origin.x).abs() < 0.01
                && (stood.y - dais.frame.origin.y).abs() < 0.01,
            "the portal stands at {stood:?}, not on the dais at {:?} (the floor is {:.2} m lower)",
            dais.frame.origin,
            dais.frame.origin.z - floor.frame.origin.z
        );

        // The window can later hold the block while its objects are made again; the bodies it
        // gave them stay meanwhile, so the block stays whole, and a second portal sent then stands
        // on the dais.
        const SECOND: ObjectId = ObjectId(0x7000_0002);
        let land = std::sync::Arc::clone(ws.character.as_ref().expect("a body").land());
        land.hold_block_without_rooms(REDOUBT);
        assert!(
            !land.cells_loaded_ahead(REDOUBT),
            "the block lost its whole state"
        );
        stream.apply_event(&create(SECOND), LocalTime(now.get()));
        for _ in 0..20 {
            frame(&mut ws, &mut stream);
        }
        assert!(
            portal(&ws, SECOND).is_some_and(|at| (at.z - stood.z).abs() < 0.01),
            "the second portal stands on the dais: {:?}",
            portal(&ws, SECOND)
        );
    }

    /// A portal standing on the dais of the Holtburg Redoubt's hall, left behind by a portal trip
    /// to a block two away (still in the window, but beyond the scenery it grows), stays out of
    /// the world while the player is there, and once the player is back it stands on the dais
    /// again. Put down in the block while the window holds it without its statics, it lands on
    /// the floor under the missing dais, that becomes where it stands, and back home it is pushed
    /// off the dais onto the floor beside it.
    ///
    /// Behaviour: world.landblock-arrival.an-object-sent-before-the-block-is-whole-waits-and-stands-on-its-statics
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_portal_left_behind_on_a_trip_inside_the_window_stands_on_its_statics_when_the_player_returns(
    ) {
        use dereth_primitives::{Frame, LandblockId, LocalTime, Position, Quat};

        const PORTAL: ObjectId = ObjectId(0x7000_0001);
        const REDOUBT: LandblockId = LandblockId(0x0163);
        // Two blocks east of the Redoubt: inside a window of radius 3 round either, outside the
        // scenery radius of 1 round the other.
        const AWAY: LandblockId = LandblockId(0x0363);
        let at = |cell: u32, x: f32, y: f32, z: f32| {
            Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
        };
        let dais = at(0x0163_0137, 47.0, -25.75, -11.08);
        let floor = at(0x0163_0136, 48.75, -23.0, -12.0);

        let store = retail_store();
        let cfg = SceneConfig {
            landblock: 0xA9B4,
            character: true,
            land_radius: 3,
            scenery_radius: 1,
            ..SceneConfig::default()
        };
        let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
        let mut stream = crate::objects::ObjectStream::new();
        let mut counters = crate::world_objects::ObjectCounters::default();
        let now = std::cell::Cell::new(2.0);
        let mut frames = |ws: &mut WorldState, stream: &mut crate::objects::ObjectStream, n| {
            for _ in 0..n {
                now.set(now.get() + 1.0 / 20.0);
                crate::world_objects::sync_objects(
                    ws,
                    &store,
                    &cfg,
                    stream,
                    &mut counters,
                    &mut crate::world_objects::NoAppearance,
                )
                .expect("the objects synchronise");
                let c = ws.character.as_mut().expect("a body");
                stream.sync_physics_at(&store, &mut c.world, LocalTime(now.get()));
                c.update(LocalTime(now.get()));
            }
        };
        // The server's teleport, then the window rebuilt round its destination, as the client
        // takes them.
        let teleport = |ws: &mut WorldState, residency: &mut BlockResidency, to: Position| {
            let c = ws.character.as_mut().expect("a body");
            crate::app::complete_player_teleport_at(
                to,
                c,
                &mut crate::character::MovementCommands::default(),
                &mut crate::character::CharacterInput::default(),
                |_| {},
            );
            let _ = residency.release_for_teleport(ws, &cfg, to.cell.landblock());
            residency.stream(ws, &store, &cfg);
        };
        let portal = |ws: &WorldState| {
            let c = ws.character.as_ref().expect("a body");
            let o = c.world.get(c.world.by_object_id(PORTAL)?)?;
            o.cell.map(|_| o.position.frame.origin)
        };
        let on_the_dais = |at: Vec3| {
            (at.z - dais.frame.origin.z).abs() < 0.1
                && (at.x - dais.frame.origin.x).abs() < 0.01
                && (at.y - dais.frame.origin.y).abs() < 0.01
        };

        // In the Redoubt, the portal stands on its dais.
        teleport(&mut ws, &mut residency, floor);
        stream.apply_event(&portal_created_at(PORTAL, dais), LocalTime(now.get()));
        frames(&mut ws, &mut stream, 20);
        let home = portal(&ws).expect("the portal stands in the Redoubt");
        assert!(on_the_dais(home), "the portal stands at {home:?}");

        // A portal trip two blocks east. The Redoubt is still in the window, and resident, but
        // its statics are not: it lies beyond the scenery radius.
        let land = std::sync::Arc::clone(ws.character.as_ref().expect("a body").land());
        let ground = land.ground_height(AWAY, 96.0, 96.0).expect("the ground") + 0.5;
        teleport(&mut ws, &mut residency, at(0x0363_0021, 96.0, 96.0, ground));
        assert!(
            dereth_physics::LandSource::landblock_resident(land.as_ref(), REDOUBT),
            "the window holds the Redoubt"
        );
        frames(&mut ws, &mut stream, 40);
        assert_eq!(
            portal(&ws),
            None,
            "the portal entered the Redoubt while it has no dais"
        );

        // Back in the Redoubt: the portal is on its dais, not beside it.
        teleport(&mut ws, &mut residency, floor);
        frames(&mut ws, &mut stream, 40);
        let back = portal(&ws).expect("the portal stands in the Redoubt again");
        assert!(
            on_the_dais(back),
            "back in the Redoubt the portal stands at {back:?}, not on the dais at {:?}",
            dais.frame.origin
        );
    }

    /// A portal standing on the dais of the Holtburg Redoubt's hall leaves the world while the
    /// player walks two blocks away, and stands on the dais again when the player comes back
    /// within the client's 25 s. Two blocks away the Redoubt is no longer one of the nearest
    /// blocks: as the game does when a block leaves full detail, the window lets its rooms go, the
    /// dais's body and the objects standing in them with them, and the portal waits out of the
    /// world where it stood, never put down on the floor under the missing dais. Back in the
    /// Redoubt, the block is built with its objects again and the portal comes back to its spot.
    ///
    /// Behaviour: world.landblock-detail.a-block-that-leaves-the-nearest-blocks-lets-its-rooms-go-with-what-stands-in-them
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_portal_on_a_dais_leaves_the_world_with_its_room_when_the_player_walks_away_and_stands_on_it_again_on_return(
    ) {
        use dereth_physics::LandSource as _;
        use dereth_primitives::{Frame, LandblockId, LocalTime, Position, Quat};

        const PORTAL: ObjectId = ObjectId(0x7000_0001);
        const REDOUBT: LandblockId = LandblockId(0x0163);
        let at = |cell: u32, x: f32, y: f32, z: f32| {
            Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
        };
        let dais = at(0x0163_0137, 47.0, -25.75, -11.08);
        let floor = at(0x0163_0136, 48.75, -23.0, -12.0);

        let store = retail_store();
        let cfg = SceneConfig {
            landblock: 0xA9B4,
            character: true,
            land_radius: 3,
            scenery_radius: 1,
            ..SceneConfig::default()
        };
        let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
        let mut stream = crate::objects::ObjectStream::new();
        let mut counters = crate::world_objects::ObjectCounters::default();
        let now = std::cell::Cell::new(2.0);
        let mut frames = |ws: &mut WorldState, stream: &mut crate::objects::ObjectStream, n| {
            for _ in 0..n {
                now.set(now.get() + 1.0 / 20.0);
                crate::world_objects::sync_objects(
                    ws,
                    &store,
                    &cfg,
                    stream,
                    &mut counters,
                    &mut crate::world_objects::NoAppearance,
                )
                .expect("the objects synchronise");
                let c = ws.character.as_mut().expect("a body");
                stream.sync_physics_at(&store, &mut c.world, LocalTime(now.get()));
                c.update(LocalTime(now.get()));
                stream.publish_physics_cells(&mut c.world);
            }
        };
        // A walk: the body moves on, and the window follows it.
        let walk = |ws: &mut WorldState, residency: &mut BlockResidency, to: Position| {
            ws.character
                .as_mut()
                .expect("a body")
                .set_position_simple(to);
            if let (_, Some(actions)) = crate::world_step::recenter(ws, &cfg) {
                let _ = residency.queue(ws, &cfg, &actions);
            }
            residency.stream(ws, &store, &cfg);
        };
        let portal = |ws: &WorldState| {
            let c = ws.character.as_ref().expect("a body");
            let o = c.world.get(c.world.by_object_id(PORTAL)?)?;
            o.cell.map(|_| o.position.frame.origin)
        };

        {
            let c = ws.character.as_mut().expect("a body");
            crate::app::complete_player_teleport_at(
                floor,
                c,
                &mut crate::character::MovementCommands::default(),
                &mut crate::character::CharacterInput::default(),
                |_| {},
            );
        }
        let _ = residency.release_for_teleport(&mut ws, &cfg, REDOUBT);
        residency.stream(&mut ws, &store, &cfg);
        stream.apply_event(&portal_created_at(PORTAL, dais), LocalTime(now.get()));
        frames(&mut ws, &mut stream, 20);
        let stood = portal(&ws).expect("the portal stands on the dais");
        assert!((stood.z - dais.frame.origin.z).abs() < 0.1, "{stood:?}");

        // Two blocks east, on foot: the Redoubt drops out of the scenery radius.
        let land = std::sync::Arc::clone(ws.character.as_ref().expect("a body").land());
        let ground = land
            .ground_height(LandblockId(0x0363), 96.0, 96.0)
            .expect("the ground");
        walk(
            &mut ws,
            &mut residency,
            at(0x0363_0021, 96.0, 96.0, ground + 0.5),
        );
        assert_eq!(
            ws.viewer_block(),
            Some((3, 0x63)),
            "the window followed the walk"
        );
        assert!(
            residency
                .blocks
                .get(&(1, 0x63))
                .is_some_and(|b| !b.with_objects),
            "the Redoubt is held without its objects"
        );
        assert!(
            land.env_cell(dais.cell).is_none() && land.env_cell(floor.cell).is_none(),
            "the Redoubt's rooms are let go"
        );
        assert!(
            ws.cell_static_objects.handles(dais.cell).is_empty(),
            "the dais's body went with its room"
        );
        assert!(
            land.cells_loaded_ahead(REDOUBT),
            "the Redoubt waits for its static objects again"
        );
        frames(&mut ws, &mut stream, 100);
        assert_eq!(
            portal(&ws),
            None,
            "the portal still stands in a room that is let go"
        );
        assert!(
            stream.presence(PORTAL).is_some(),
            "the portal was forgotten before its 25 s were up"
        );

        // And back.
        walk(&mut ws, &mut residency, floor);
        frames(&mut ws, &mut stream, 40);
        assert_eq!(
            portal(&ws),
            Some(stood),
            "the portal did not come back to the dais"
        );
    }

    /// A server object that moves out of a block the window holds whole into one it holds beyond
    /// the scenery radius, without its static objects, leaves the world there and waits, as one
    /// the server sends into such a block does: it is not put down on whatever lies under the
    /// missing statics.
    ///
    /// Behaviour: world.landblock-arrival.an-object-sent-before-the-block-is-whole-waits-and-stands-on-its-statics
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn an_object_that_moves_into_a_block_held_without_its_statics_leaves_the_world() {
        use dereth_physics::LandSource as _;
        use dereth_primitives::{Frame, LandblockId, LocalTime, Position, Quat};

        const PORTAL: ObjectId = ObjectId(0x7000_0003);
        let store = retail_store();
        let cfg = SceneConfig {
            landblock: 0xA9B4,
            character: true,
            land_radius: 3,
            scenery_radius: 1,
            ..SceneConfig::default()
        };
        let (mut ws, mut residency) = load(&store, &cfg).expect("the world loads");
        let land = std::sync::Arc::clone(ws.character.as_ref().expect("a body").land());
        let (whole, bare) = (LandblockId(0xA9B3), LandblockId(0xA9B2));
        assert!(
            !land.cells_loaded_ahead(whole),
            "the next block south is whole"
        );
        assert!(
            land.cells_loaded_ahead(bare),
            "the one beyond it is held without its statics"
        );
        let at = |block: LandblockId, cell: u32, x: f32, y: f32| {
            let z = land.ground_height(block, x, y).expect("the ground");
            Position::new(
                CellId((u32::from(block.0) << 16) | cell),
                Frame::new(Vec3::new(x, y, z), Quat::IDENTITY),
            )
        };
        let mut stream = crate::objects::ObjectStream::new();
        let mut counters = crate::world_objects::ObjectCounters::default();
        let now = std::cell::Cell::new(2.0);
        let mut frames = |ws: &mut WorldState, stream: &mut crate::objects::ObjectStream| {
            for _ in 0..20 {
                now.set(now.get() + 1.0 / 20.0);
                crate::world_objects::sync_objects(
                    ws,
                    &store,
                    &cfg,
                    stream,
                    &mut counters,
                    &mut crate::world_objects::NoAppearance,
                )
                .expect("the objects synchronise");
                let c = ws.character.as_mut().expect("a body");
                stream.sync_physics_at(&store, &mut c.world, LocalTime(now.get()));
                c.update(LocalTime(now.get()));
                stream.publish_physics_cells(&mut c.world);
            }
        };
        let cell = |ws: &WorldState| {
            let c = ws.character.as_ref().expect("a body");
            c.world.get(c.world.by_object_id(PORTAL)?)?.cell
        };

        // At the south edge of the whole block.
        stream.apply_event(
            &portal_created_at(PORTAL, at(whole, 0x21, 100.0, 1.0)),
            LocalTime(now.get()),
        );
        frames(&mut ws, &mut stream);
        assert_eq!(cell(&ws).map(|c| c.landblock()), Some(whole));
        // Its body is carried just over the edge, as a step of its movement carries it.
        let over = at(bare, 0x28, 100.0, 191.0);
        {
            let c = ws.character.as_mut().expect("a body");
            let h = c.world.by_object_id(PORTAL).expect("its body");
            c.world.leave_cell(h);
            c.world.enter_cell(h, over.cell);
            if let Some(body) = c.world.get_mut(h) {
                body.position = over;
            }
            assert_eq!(c.world.get(h).and_then(|b| b.cell), Some(over.cell));
            stream.publish_physics_cells(&mut c.world);
        }
        assert_eq!(cell(&ws), None, "it stands where the statics are missing");
        // It waits there, out of the world, where it walked to: not back where the server last
        // put it, in the whole block.
        frames(&mut ws, &mut stream);
        assert_eq!(cell(&ws), None, "it waits for the block's statics");
        assert_eq!(
            stream.presence(PORTAL).and_then(|p| p.position),
            Some(over),
            "it waits where it walked to"
        );
        // The character goes south, the block comes within the scenery radius and gets its
        // statics, and the object enters the world where it waited.
        {
            let c = ws.character.as_mut().expect("a body");
            crate::app::complete_player_teleport_at(
                at(whole, 0x21, 100.0, 96.0),
                c,
                &mut crate::character::MovementCommands::default(),
                &mut crate::character::CharacterInput::default(),
                |_| {},
            );
        }
        let _ = residency.release_for_teleport(&mut ws, &cfg, whole);
        residency.stream(&mut ws, &store, &cfg);
        assert!(
            !land.cells_loaded_ahead(bare),
            "premise: the block is whole"
        );
        frames(&mut ws, &mut stream);
        assert_eq!(cell(&ws), Some(over.cell), "it enters where it waited");
    }
}
