//! A [`dereth_physics::LandSource`] over the retail cell dat.
//!
//! **This module wires; it does not implement.** `dereth-physics` declares the shapes it needs and
//! a source trait. The application connects `dereth-assets` through free functions, avoiding an
//! orphan-rule problem by keeping conversion outside either library. This
//! file is that wiring, and nothing more: `LandblockCollision::build` does all the geometry and
//! its own gate covers all 65,025 retail landblocks.
//!
//! Two behaviours are deliberate rather than incidental:
//!
//! * **A block loads on demand and is cached until that block is released.**
//!   A land-block lookup returns NULL for a block that is not resident, so physics silently stops
//!   at that edge rather than stalling on disk I/O. Loading it here on first touch is the closest
//!   a synchronous implementation gets to the client's asynchronous cache fetch.
//!
//!   **Releasing matters as much as loading; keeping blocks for ever leaves a session-long
//!   floating portal.** Retail's array is *finite and emptied* —
//!   the cell manager releases every landscape block on teleport, while a window update
//!   releases each departing landblock edge —
//!   so the landblock lookup answers **NULL** for a block the client has left, and every caller
//!   above it takes the "there is no such cell" arm. The same departed-block release drops this
//!   map's exact collision entry too; a retained `Arc` reader remains valid and a revisit
//!   rebuilds from the
//!   DAT. `LandSource::landblock_resident` is the separated residency question, kept
//!   in `DatLandSource::prefetched` — set by `DatLandSource::load_block_cells`
//!   (cell prefetch) or `DatLandSource::hold_block_without_rooms`, cleared by
//!   `DatLandSource::release_visible_cells` — and `ObjectPhysics::place` is its one consumer.
//! * **`LandSource::env_cell` never loads.** It performs a visible-cell lookup and
//!   reports only what is resident, which is why physics stops at
//!   the edge of the loaded window instead of stalling on I/O. The table it reads is filled
//!   from `DatLandSource::load_block_cells`, which the landblock loading path calls — the
//!   equivalent of the cell-prefetch pass — for the nearest blocks only, those the window grows
//!   objects for, and with the player's own room and the rooms it sees
//!   (`DatLandSource::hold_the_players_rooms`). The rooms a body or the camera can be in are the
//!   rooms that are drawn, as in the game, which holds a block's rooms only at full detail, and
//!   then only those its buildings' doorways name; in a room that does not see outside it holds
//!   the player's room and the rooms it sees alone. A room let go is kept a while (`KeptRooms`),
//!   and taken back rather than read again when it is held again.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dereth_assets::world::CellLandblock;
use dereth_assets::{Decode, Region};
use dereth_dat::{DbType, RetailDatStore};
use dereth_physics::globals::LAND_HEIGHT_TABLE_LEN;
use dereth_physics::land::LandblockCollision;
use dereth_physics::source::{BuildingGeometry, EnvCellGeometry, LandSource, PhysicsPart};
use dereth_physics::PlaneExt;
use dereth_primitives::land_grid::LandGrid;
use dereth_primitives::{CellId, LandblockId, Position};

use crate::env_cells::{
    gfxobj_physics_bsp, physics_geometry, CellLoadStats, DecodedCell, EnvCellLoader,
};

/// What the building half of `DatLandSource::load_block_cells` did. Counted, and **asserted on**
/// by the tests.
///
/// Every field but `blocks` and `registered` records a building whose shell is *missing* from the
/// world — the exact failure that is invisible from inside the client, because you walk through the
/// wall and the interior cell catches you. Such failures must be measured and asserted on, which is why
/// each one is a counter rather than a silent `continue`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuildingLoadStats {
    /// Blocks whose landblock information carried at least one `BuildInfo`.
    pub blocks: u64,
    /// `BuildInfo` entries seen.
    pub buildings: u64,
    /// Shells accepted by their owning sorted land cell.
    pub registered: u64,
    /// A second building whose origin falls in a land cell that already has one.
    /// `add_building` keeps the **first** and drops this on the floor.
    pub second_in_a_cell: u64,
    /// `BuildInfo::id` was not a `0x01000000` `GfxObj` id. See `DatLandSource::load_block_cells`:
    /// refused rather than placed at a frame that would be wrong.
    pub not_a_gfxobj: u64,
    /// The `GfxObj` record is missing or would not decode.
    pub undecodable: u64,
    /// The `GfxObj` decoded and carries no physics BSP, so its shell is intangible. The building
    /// is registered anyway, exactly as the client registers it; the counter is what makes the
    /// hole visible, and object-collision discovery counts the other half in
    /// `CollisionCounters::building_parts_without_bsp`.
    pub without_bsp: u64,
    /// Outdoor-coordinate adjustment refused the origin, so there is no land cell to
    /// add the building to.
    pub outside_the_block: u64,
    /// Shells handed back with their block by
    /// `DatLandSource::release_visible_cells`. Every other field here is cumulative, so this one
    /// is too: [`DatLandSource::resident_buildings`] is `registered - released`, and the tests
    /// assert that identity rather than reading either number alone.
    pub released: u64,
}

/// Anything that stops the land source from coming up.
#[derive(Debug, thiserror::Error)]
pub enum LandSourceError {
    /// Height-table installation rejects a table with a negative entry or one above
    /// 800. The retail region passes; a corrupt one is fatal, exactly as it is in the client.
    #[error("the region's land height table is not valid")]
    BadHeightTable,
}

/// What a land source hands what it is done with to ([`DatLandSource::let_go_with`]).
pub type LetGo = Box<dyn Fn(Box<dyn Send>) + Send + Sync>;

/// The resident landblock set, read from `client_cell_1.dat` on demand.
pub struct DatLandSource {
    store: Arc<RetailDatStore>,
    table: Box<[f32; LAND_HEIGHT_TABLE_LEN]>,
    /// The world's land grid, from its region record.
    grid: LandGrid,
    /// `None` is cached too: the world edge is asked about on every step near it.
    blocks: Mutex<BTreeMap<u16, Option<Arc<LandblockCollision>>>>,
    /// The interior cells of every block that has been prefetched,
    /// keyed by the full cell id.
    cells: Mutex<BTreeMap<u32, Arc<EnvCellGeometry>>>,
    /// Which land cell of a block owns which building's interior cells: from the land cell's
    /// building entry to each portal's other-cell id.
    building_cells: Mutex<BTreeMap<u32, Vec<CellId>>>,
    /// The building **shell** standing in a land cell, keyed by that cell.
    /// At most one per cell.
    buildings: Mutex<BTreeMap<u32, Arc<BuildingGeometry>>>,
    /// The building half's counters, behind their own lock.
    building_stats: Mutex<BuildingLoadStats>,
    /// The decoder and its counters. Behind the same lock as the tables it fills.
    loader: Mutex<EnvCellLoader>,
    /// The blocks the window holds: what [`LandSource::landblock_resident`] answers. A block can be
    /// held with its rooms ([`Self::rooms`]) or without them.
    prefetched: Mutex<std::collections::BTreeSet<u16>>,
    /// The blocks whose rooms, building shells and wiring are in, so a second load of the same
    /// block is free. Only the nearest blocks, those the window grows objects for, hold their
    /// rooms; the rest are held without them, as the game holds its coarse blocks.
    rooms: Mutex<std::collections::BTreeSet<u16>>,
    /// Rooms held for the player alone: the room the player stands in and every room it sees, in
    /// a block that does not hold its rooms ([`Self::hold_the_players_rooms`]).
    players_rooms: Mutex<std::collections::BTreeSet<u32>>,
    /// Rooms handed back while their block stayed in the window ([`Self::let_rooms_go`]), and
    /// rooms held for the player alone and handed back. Cumulative; for the tests.
    rooms_let_go: std::sync::atomic::AtomicU64,
    /// Of the resident blocks, those the window has built with their static objects
    /// ([`Self::load_built_block_cells`]). A block leaves the set when it is released, or when the
    /// window lets its rooms go ([`Self::let_rooms_go`]) as it moves out of the nearest blocks.
    built: Mutex<std::collections::BTreeSet<u16>>,
    /// The resident blocks whose static objects are still to come: pulled for the local body's
    /// arrival before the window built them ([`Self::load_block_cells_ahead`]), or held by the
    /// window without them, while they are made or where it grows none
    /// ([`Self::hold_block_without_rooms`]). Each leaves the set when the window builds it
    /// with its statics, or releases it.
    ahead: Mutex<std::collections::BTreeSet<u16>>,
    /// **The run-time cache miss.** Cell-dat records this source asked for and the
    /// store did not have, as `(DbType, DataID)`.
    ///
    /// Native asynchronous-cache lookup tries memory first, then -- when disk loads are allowed
    /// and the record is on disk -- the worker read, and only when *neither* answers does it
    /// ask other sources, when network requests are allowed, which is the client's
    /// one `0xF7E3` producer. This queue is the "neither" arm; `dereth_client_runtime::ddd::drain_cache_misses`
    /// is the other-sources half and owns the coalescing rule.
    missing: Mutex<std::collections::BTreeSet<(u32, u32)>>,
    /// The store a DDD patch reopened, once one has. [`Self::resupply`] installs it.
    ///
    /// The field it shadows is an `Arc` this source took at world entry; `RetailDatStore` caches
    /// each file's whole directory at open, so after a patch that `Arc` is not merely missing the
    /// new record -- its entries can name chains that are now on the free list. Replacing the
    /// handle is the only fix, and `App::invalidate_after_ddd` is where the replacement is built.
    patched: Mutex<Option<Arc<RetailDatStore>>>,
    /// How many times [`Self::resupply`] has given this source new files: cells prepared before
    /// the last one are not taken ([`Self::take_block_cells`]).
    resupplied: std::sync::atomic::AtomicU64,
    /// How many blocks' cells were taken in made ready ([`Self::take_block_cells`]).
    taken: std::sync::atomic::AtomicU64,
    /// Where the cells this source is done with go ([`Self::let_go_with`]); dropped in place
    /// until one is given.
    let_go: std::sync::OnceLock<LetGo>,
    /// The world's converted Asheron's Call 2 dungeon blocks, read from its dungeon light record
    /// when first asked; none in a world without the record, as every retail world is. A patch
    /// has them read again.
    converted: Mutex<Option<Arc<std::collections::BTreeSet<u16>>>>,
    /// The body's land source this one reads beside ([`Self::beside`]): what it holds is taken
    /// from it rather than read again.
    aside: Option<Arc<DatLandSource>>,
    /// The bound on the collision blocks kept, in counted bytes ([`Self::bound_blocks`]); 0 keeps
    /// every block until it is released.
    block_bound: std::sync::atomic::AtomicUsize,
    /// What the bound counts: each kept block's bytes and last use.
    block_use: Mutex<BlockUse>,
    /// Whether blocks past the bound are let go only at [`Self::trim`] (a land read beside
    /// another, by a reader that reads blocks a plan at a time), rather than as each is read.
    blocks_at_trim: bool,
    /// The bound on the interior cells and building shells kept, in counted bytes
    /// ([`Self::bound_cells`]); 0 keeps them until their block is released.
    cell_bound: std::sync::atomic::AtomicUsize,
    /// What it counts: each block's cells' and shells' bytes, and the block's last load.
    cell_use: Mutex<BlockUse>,
    /// Whether a block holds only the rooms its buildings' doorways name, as the game holds them,
    /// rather than every room it has ([`Self::set_rooms_by_sight`]).
    by_sight: std::sync::atomic::AtomicBool,
    /// Whether the land allows it ([`Self::land_holds_rooms_by_sight`]), once read.
    land_rule: Mutex<Option<bool>>,
    /// Whether the player stands in a room that does not see outside, where the game lets the
    /// whole landscape go and holds only the player's room and the rooms it sees
    /// ([`Self::set_in_a_dungeon`]).
    in_a_dungeon: std::sync::atomic::AtomicBool,
    /// Each block's rooms its buildings' doorways name, read once.
    building_rooms: Mutex<BTreeMap<u16, Arc<std::collections::BTreeSet<u32>>>>,
    /// The blocks whose building rooms were let go because the player stands in a room that does
    /// not see outside; they are held again when the player leaves it
    /// ([`Self::hold_building_rooms_again`]).
    out_for_a_dungeon: Mutex<std::collections::BTreeSet<u16>>,
    /// Rooms let go and kept, as the game keeps a released room's record a while before freeing it
    /// ([`KeptRooms`]): one held again is taken from here rather than read again. Never what a
    /// lookup finds.
    kept: Mutex<KeptRooms>,
    /// Rooms taken in one at a time: read from the files, and taken back from [`Self::kept`].
    /// Cumulative; for the tests.
    rooms_read: std::sync::atomic::AtomicU64,
    rooms_taken_back: std::sync::atomic::AtomicU64,
    /// A new number each time the rooms held change, for a drawing that follows them.
    held_serial: std::sync::atomic::AtomicU64,
    /// Rooms taken in one at a time whose static objects are still to be made: their block is
    /// loaded ahead of them ([`LandSource::cells_loaded_ahead`]) until they are
    /// ([`Self::statics_made_for`]), as the game makes a room's static objects before anything
    /// enters it.
    rooms_ahead: Mutex<std::collections::BTreeSet<u32>>,
    /// Whether the world makes rooms' static objects, so a room taken in waits for them.
    statics_made: std::sync::atomic::AtomicBool,
    /// Rooms read ahead of the step that takes them in ([`Self::offer_rooms_ahead`]), oldest
    /// first: never what a lookup finds, only where [`Self::room`] takes one from rather than read
    /// it on the frame.
    ahead_read: Mutex<(RoomsRead, u64)>,
    rooms_taken_ahead: std::sync::atomic::AtomicU64,
}

/// Rooms with their geometry, each with the number it was put in under.
type RoomsRead = BTreeMap<u32, (u64, Arc<EnvCellGeometry>)>;

/// Rooms taken out with their geometry, by id.
type RoomsOut = Vec<(u32, Arc<EnvCellGeometry>)>;

/// The most rooms read ahead and not yet taken in that are kept: past this many, the one read
/// longest ago goes.
pub const ROOMS_READ_AHEAD_MOST: usize = 512;

/// The portal overlay's record that says what converted land it is: its format, its converter's
/// revision, its recipe (`docs/formats/52-converted-land.md`).
pub const LAND_RECORD: u32 = 0x1800_0001;

/// The converter revision from which a converted land's dungeon rooms list every room in their
/// sight, so its rooms may be held as the game holds them.
pub const ROOMS_BY_SIGHT_REVISION: u32 = 5;

/// The converter revision a land record holds: its third word, after the `LAND` mark and the
/// record's version 1. `None` for bytes that are not such a record.
#[must_use]
pub fn land_record_revision(bytes: &[u8]) -> Option<u32> {
    let word = |i: usize| -> Option<u32> {
        Some(u32::from_le_bytes(
            bytes.get(i * 4..i * 4 + 4)?.try_into().ok()?,
        ))
    };
    (word(0)? == u32::from_le_bytes(*b"LAND") && word(1)? == 1).then_some(())?;
    word(3)
}

/// The most rooms kept after they are let go: once more are let go, the one let go longest ago is
/// freed.
pub const KEPT_ROOMS_MOST: usize = 144;
/// How many kept rooms stay however long they have been kept: past this many, the one let go
/// longest ago is freed once it has been kept [`KEPT_ROOMS_SECONDS`], one at a time.
pub const KEPT_ROOMS_SETTLED: usize = 20;
/// How long a kept room past [`KEPT_ROOMS_SETTLED`] stays, seconds.
pub const KEPT_ROOMS_SECONDS: f64 = 30.0;

/// Rooms let go and kept, in the order they were let go: at most [`KEPT_ROOMS_MOST`], and past
/// [`KEPT_ROOMS_SETTLED`] each is freed once it has been kept [`KEPT_ROOMS_SECONDS`], as the game
/// frees the records of released rooms it keeps.
#[derive(Debug, Default)]
pub struct KeptRooms {
    rooms: BTreeMap<u32, (u64, f64, Arc<EnvCellGeometry>)>,
    order: BTreeMap<u64, u32>,
    next: u64,
    /// The latest time it was told of.
    clock: f64,
}

impl KeptRooms {
    /// Keep `g`, let go at `now`; the one let go longest ago is freed past [`KEPT_ROOMS_MOST`].
    pub fn keep(&mut self, id: u32, g: Arc<EnvCellGeometry>, now: f64) {
        if let Some((seq, ..)) = self.rooms.remove(&id) {
            self.order.remove(&seq);
        }
        self.next += 1;
        self.clock = self.clock.max(now);
        self.rooms.insert(id, (self.next, now, g));
        self.order.insert(self.next, id);
        while self.rooms.len() > KEPT_ROOMS_MOST {
            if let Some((_, oldest)) = self.order.pop_first() {
                self.rooms.remove(&oldest);
            }
        }
    }

    /// The kept room `id`, no longer kept.
    pub fn take(&mut self, id: u32) -> Option<Arc<EnvCellGeometry>> {
        let (seq, _, g) = self.rooms.remove(&id)?;
        self.order.remove(&seq);
        Some(g)
    }

    /// Free the room let go longest ago if more than [`KEPT_ROOMS_SETTLED`] are kept and it has
    /// been kept [`KEPT_ROOMS_SECONDS`] by `now`: one at a time, as the game frees them.
    pub fn use_time(&mut self, now: f64) {
        self.clock = self.clock.max(now);
        if self.rooms.len() <= KEPT_ROOMS_SETTLED {
            return;
        }
        let Some((&seq, &id)) = self.order.first_key_value() else {
            return;
        };
        if self
            .rooms
            .get(&id)
            .is_some_and(|(_, at, _)| at + KEPT_ROOMS_SECONDS < now)
        {
            self.order.remove(&seq);
            self.rooms.remove(&id);
        }
    }

    /// How many rooms are kept.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rooms.len()
    }

    /// Whether none is.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rooms.is_empty()
    }

    /// Whether room `id` is kept.
    #[must_use]
    pub fn holds(&self, id: u32) -> bool {
        self.rooms.contains_key(&id)
    }
}

/// What keeping a collision block costs besides its geometry: its entry in the cache, the
/// bound's own entry for it and its shared handle.
pub const BLOCK_ENTRY_COST: usize = 64;

/// The bytes a collision block holds, as the bound counts them: its geometry, every polygon's
/// own corners among it, and [`BLOCK_ENTRY_COST`]. About 12 KB for a block of the retail grid.
#[must_use]
pub fn block_bytes(block: &LandblockCollision) -> usize {
    use std::mem::size_of;
    BLOCK_ENTRY_COST
        + size_of::<LandblockCollision>()
        + block.height.len()
        + block.terrain.len() * size_of::<u16>()
        + block.vertices.len() * size_of::<dereth_primitives::Vec3>()
        + block.split.len() * size_of::<bool>()
        + block.cell_water.len() * size_of::<dereth_physics::land::WaterType>()
        + block
            .polygons
            .iter()
            .map(|p| {
                size_of::<dereth_physics::geom::polygon::Polygon>()
                    + p.vertices.len() * size_of::<dereth_primitives::Vec3>()
            })
            .sum::<usize>()
}

/// The bytes a tree holds, as the cells' bound counts them, once for each tree however many hold
/// it (`seen`).
fn tree_bytes(
    tree: &Arc<dereth_physics::BspTree>,
    seen: &mut std::collections::HashSet<usize>,
) -> usize {
    use std::mem::size_of;
    if !seen.insert(Arc::as_ptr(tree) as usize) {
        return 0;
    }
    size_of::<dereth_physics::BspTree>()
        + tree.nodes.capacity() * size_of::<dereth_physics::geom::BspNode>()
        + tree
            .nodes
            .iter()
            .map(|n| n.in_polys.capacity() * size_of::<u32>())
            .sum::<usize>()
        + polygons_bytes(&tree.polygons, seen)
}

/// The bytes a list of polygons holds, once however many hold it.
fn polygons_bytes(
    polygons: &Arc<[dereth_physics::Polygon]>,
    seen: &mut std::collections::HashSet<usize>,
) -> usize {
    use std::mem::size_of;
    if !seen.insert(Arc::as_ptr(polygons).cast::<u8>() as usize) {
        return 0;
    }
    polygons
        .iter()
        .map(|p| {
            size_of::<dereth_physics::Polygon>()
                + p.vertices.capacity() * size_of::<dereth_primitives::Vec3>()
        })
        .sum()
}

/// The bytes an interior cell holds, as the cells' bound counts them: its geometry, its portals'
/// outlines and its trees, a tree or polygon list it shares counted once (`seen`), and
/// [`BLOCK_ENTRY_COST`].
#[must_use]
pub fn cell_bytes(cell: &EnvCellGeometry, seen: &mut std::collections::HashSet<usize>) -> usize {
    use std::mem::size_of;
    BLOCK_ENTRY_COST
        + size_of::<EnvCellGeometry>()
        + cell.portals.capacity() * size_of::<dereth_physics::source::CellPortal>()
        + cell
            .portals
            .iter()
            .map(|p| p.portal.vertices.capacity() * size_of::<dereth_primitives::Vec3>())
            .sum::<usize>()
        + polygons_bytes(&cell.physics_polygons, seen)
        + cell.physics_bsp.as_ref().map_or(0, |t| tree_bytes(t, seen))
        + cell.cell_bsp.as_ref().map_or(0, |t| tree_bytes(t, seen))
        + cell.stab_list.capacity() * size_of::<CellId>()
        + cell.static_objects.capacity()
            * size_of::<(dereth_primitives::DataId, dereth_primitives::Frame)>()
}

/// The bytes a building's shell holds, as the cells' bound counts them, as [`cell_bytes`].
#[must_use]
pub fn building_bytes(
    building: &BuildingGeometry,
    seen: &mut std::collections::HashSet<usize>,
) -> usize {
    use std::mem::size_of;
    BLOCK_ENTRY_COST
        + size_of::<BuildingGeometry>()
        + building.parts.capacity() * size_of::<PhysicsPart>()
        + building
            .parts
            .iter()
            .filter_map(|p| p.physics_bsp.as_ref())
            .map(|t| tree_bytes(t, seen))
            .sum::<usize>()
}

/// The kept blocks' counted bytes and last uses, under a bound.
#[derive(Debug, Default)]
struct BlockUse {
    /// Uses so far: what orders the blocks.
    uses: u64,
    /// The bytes counted.
    bytes: usize,
    /// Each block counted: its last use and its bytes.
    kept: std::collections::HashMap<u16, (u64, usize)>,
    /// The blocks by last use, oldest first.
    order: BTreeMap<u64, u16>,
}

/// A block's interior cells and the wiring of its buildings to them, made ready on any thread
/// ([`DatLandSource::prepare_block_cells`], or from cells decoded elsewhere:
/// [`DatLandSource::prepare_decoded_cells`]) and taken in at once
/// ([`DatLandSource::take_block_cells`]). The decode and the geometry, which are most of a block's
/// load, are then done off the thread that takes them.
#[derive(Debug)]
pub struct PreparedCells {
    block: LandblockId,
    /// [`DatLandSource`]'s count of resupplies when these were prepared.
    resupplied: u64,
    /// What the decode counted, added to the source's own counts when these are taken.
    counted: CellLoadStats,
    cells: Vec<(u32, Arc<EnvCellGeometry>)>,
    /// `None` where the block has no landblock information to wire buildings from.
    buildings: Option<PreparedBuildings>,
}

/// The building half of [`PreparedCells`].
#[derive(Debug)]
struct PreparedBuildings {
    /// Each land cell's building portals' interior cells, in the order the buildings name them.
    owners: Vec<(u32, Vec<CellId>)>,
    /// The shells, by the land cell each stands in, in building order.
    shells: Vec<(CellId, BuildingGeometry)>,
    stats: BuildingLoadStats,
}

impl PreparedCells {
    /// The block these are the cells of.
    #[must_use]
    pub fn block(&self) -> LandblockId {
        self.block
    }
}

impl std::fmt::Debug for DatLandSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatLandSource")
            .field("resident", &self.resident())
            .finish_non_exhaustive()
    }
}

impl DatLandSource {
    /// # Errors
    /// [`LandSourceError::BadHeightTable`] when the region's table fails `set_height_table`'s
    /// validation.
    pub fn new(store: Arc<RetailDatStore>, region: &Region) -> Result<Self, LandSourceError> {
        let table =
            dereth_physics::landdefs::validate_height_table(&region.land_defs.land_height_table)
                .ok_or(LandSourceError::BadHeightTable)?;
        Ok(Self {
            store,
            table: Box::new(table),
            grid: region.land_defs.land_grid(),
            blocks: Mutex::new(BTreeMap::new()),
            cells: Mutex::new(BTreeMap::new()),
            building_cells: Mutex::new(BTreeMap::new()),
            buildings: Mutex::new(BTreeMap::new()),
            building_stats: Mutex::new(BuildingLoadStats::default()),
            loader: Mutex::new(EnvCellLoader::new()),
            prefetched: Mutex::new(std::collections::BTreeSet::new()),
            rooms: Mutex::new(std::collections::BTreeSet::new()),
            players_rooms: Mutex::new(std::collections::BTreeSet::new()),
            rooms_let_go: std::sync::atomic::AtomicU64::new(0),
            built: Mutex::new(std::collections::BTreeSet::new()),
            ahead: Mutex::new(std::collections::BTreeSet::new()),
            missing: Mutex::new(std::collections::BTreeSet::new()),
            resupplied: std::sync::atomic::AtomicU64::new(0),
            taken: std::sync::atomic::AtomicU64::new(0),
            let_go: std::sync::OnceLock::new(),
            patched: Mutex::new(None),
            converted: Mutex::new(None),
            by_sight: std::sync::atomic::AtomicBool::new(false),
            land_rule: Mutex::new(None),
            in_a_dungeon: std::sync::atomic::AtomicBool::new(false),
            building_rooms: Mutex::new(BTreeMap::new()),
            out_for_a_dungeon: Mutex::new(std::collections::BTreeSet::new()),
            kept: Mutex::new(KeptRooms::default()),
            rooms_read: std::sync::atomic::AtomicU64::new(0),
            rooms_taken_back: std::sync::atomic::AtomicU64::new(0),
            held_serial: std::sync::atomic::AtomicU64::new(0),
            rooms_ahead: Mutex::new(std::collections::BTreeSet::new()),
            statics_made: std::sync::atomic::AtomicBool::new(false),
            ahead_read: Mutex::new((BTreeMap::new(), 0)),
            rooms_taken_ahead: std::sync::atomic::AtomicU64::new(0),
            aside: None,
            block_bound: std::sync::atomic::AtomicUsize::new(0),
            block_use: Mutex::new(BlockUse::default()),
            blocks_at_trim: false,
            cell_bound: std::sync::atomic::AtomicUsize::new(0),
            cell_use: Mutex::new(BlockUse::default()),
        })
    }

    /// A land source of its own for a reader of the land that is not the body (the travel
    /// planner), over the same files as `body`: the blocks it loads go into its own tables, never
    /// into the rooms the body can stand in. What `body` already holds is taken from it, shared
    /// rather than read again. It keeps its cells and its collision blocks within `body`'s bounds
    /// on them, where `body` has them ([`Self::bound_cells`], [`Self::bound_blocks`]), letting
    /// both go only at [`Self::trim`], so a reader never loses one part of the way through.
    #[must_use]
    pub fn beside(body: &Arc<DatLandSource>) -> Self {
        Self {
            store: body.store(),
            table: body.table.clone(),
            grid: body.grid,
            blocks: Mutex::new(BTreeMap::new()),
            cells: Mutex::new(BTreeMap::new()),
            building_cells: Mutex::new(BTreeMap::new()),
            buildings: Mutex::new(BTreeMap::new()),
            building_stats: Mutex::new(BuildingLoadStats::default()),
            loader: Mutex::new(EnvCellLoader::new()),
            prefetched: Mutex::new(std::collections::BTreeSet::new()),
            rooms: Mutex::new(std::collections::BTreeSet::new()),
            players_rooms: Mutex::new(std::collections::BTreeSet::new()),
            rooms_let_go: std::sync::atomic::AtomicU64::new(0),
            built: Mutex::new(std::collections::BTreeSet::new()),
            ahead: Mutex::new(std::collections::BTreeSet::new()),
            missing: Mutex::new(std::collections::BTreeSet::new()),
            resupplied: std::sync::atomic::AtomicU64::new(0),
            taken: std::sync::atomic::AtomicU64::new(0),
            let_go: std::sync::OnceLock::new(),
            patched: Mutex::new(None),
            converted: Mutex::new(None),
            by_sight: std::sync::atomic::AtomicBool::new(false),
            land_rule: Mutex::new(None),
            in_a_dungeon: std::sync::atomic::AtomicBool::new(false),
            building_rooms: Mutex::new(BTreeMap::new()),
            out_for_a_dungeon: Mutex::new(std::collections::BTreeSet::new()),
            kept: Mutex::new(KeptRooms::default()),
            rooms_read: std::sync::atomic::AtomicU64::new(0),
            rooms_taken_back: std::sync::atomic::AtomicU64::new(0),
            held_serial: std::sync::atomic::AtomicU64::new(0),
            rooms_ahead: Mutex::new(std::collections::BTreeSet::new()),
            statics_made: std::sync::atomic::AtomicBool::new(false),
            ahead_read: Mutex::new((BTreeMap::new(), 0)),
            rooms_taken_ahead: std::sync::atomic::AtomicU64::new(0),
            aside: Some(Arc::clone(body)),
            block_bound: std::sync::atomic::AtomicUsize::new(
                body.block_bound.load(std::sync::atomic::Ordering::Relaxed),
            ),
            block_use: Mutex::new(BlockUse::default()),
            blocks_at_trim: true,
            cell_bound: std::sync::atomic::AtomicUsize::new(
                body.cell_bound.load(std::sync::atomic::Ordering::Relaxed),
            ),
            cell_use: Mutex::new(BlockUse::default()),
        }
    }

    /// Take `block`'s rooms, building shells and wiring from the source this one reads beside,
    /// where that one holds them all: `true` when it did. One that holds rooms as the game holds
    /// them has a block's buildings' rooms and those in the player's sight, and no more of a
    /// dungeon that goes on under a building; such a block is read whole instead.
    fn take_from_aside(&self, block: LandblockId) -> bool {
        let Some(body) = self.aside.as_ref() else {
            return false;
        };
        if !body.holds_rooms_of(block) {
            return false;
        }
        let base = u32::from(block.0) << 16;
        let mine = |k: &u32| k & 0xFFFF_0000 == base;
        let cells: Vec<(u32, Arc<EnvCellGeometry>)> = body
            .cells
            .lock()
            .map(|c| {
                c.iter()
                    .filter(|(k, _)| mine(k))
                    .map(|(k, g)| (*k, Arc::clone(g)))
                    .collect()
            })
            .unwrap_or_default();
        let wiring: Vec<(u32, Vec<CellId>)> = body
            .building_cells
            .lock()
            .map(|c| {
                c.iter()
                    .filter(|(k, _)| mine(k))
                    .map(|(k, v)| (*k, v.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let shells: Vec<(u32, Arc<BuildingGeometry>)> = body
            .buildings
            .lock()
            .map(|c| {
                c.iter()
                    .filter(|(k, _)| mine(k))
                    .map(|(k, g)| (*k, Arc::clone(g)))
                    .collect()
            })
            .unwrap_or_default();
        if body.rooms_by_sight() && cells.len() < self.rooms_in(block) {
            return false;
        }
        if let Ok(mut c) = self.cells.lock() {
            c.extend(cells);
        }
        if let Ok(mut c) = self.building_cells.lock() {
            c.extend(wiring);
        }
        if let Ok(mut c) = self.buildings.lock() {
            c.extend(shells);
        }
        true
    }

    /// How many rooms the files give `block`.
    fn rooms_in(&self, block: LandblockId) -> usize {
        let lbi_id = crate::landblock::lbi_did(block.0);
        let store = self.store();
        store
            .read_typed(DbType::Lbi, lbi_id)
            .ok()
            .and_then(|bytes| {
                dereth_assets::world::LandblockInfo::decode_payload_in(
                    store.era_of(lbi_id),
                    lbi_id,
                    &bytes,
                )
                .ok()
            })
            .and_then(|lbi| usize::try_from(lbi.num_cells).ok())
            .unwrap_or(0)
    }

    /// The world's converted Asheron's Call 2 dungeon blocks.
    fn converted(&self) -> Arc<std::collections::BTreeSet<u16>> {
        use dereth_assets::ac2_content::dungeon_light::{DungeonLight, DUNGEON_LIGHT};
        if let Ok(c) = self.converted.lock() {
            if let Some(blocks) = c.as_ref() {
                return Arc::clone(blocks);
            }
        }
        let blocks = Arc::new(
            self.store()
                .read_portal(DUNGEON_LIGHT)
                .ok()
                .and_then(|bytes| DungeonLight::decode(&bytes).ok())
                .map(|light| light.blocks())
                .unwrap_or_default(),
        );
        if let Ok(mut c) = self.converted.lock() {
            *c = Some(Arc::clone(&blocks));
        }
        blocks
    }

    /// The store to read through: the one a DDD patch installed, if one has, else the one this
    /// source was built with.
    fn store(&self) -> Arc<RetailDatStore> {
        match self.patched.lock() {
            Ok(p) => p
                .as_ref()
                .map_or_else(|| Arc::clone(&self.store), Arc::clone),
            Err(_) => Arc::clone(&self.store),
        }
    }

    /// Note that a cell-dat record this source needed is not in the store.
    ///
    /// A `BTreeSet` rather than a queue: the same block is asked about on every step near it, and
    /// the client's pending-get table also coalesces by `QualifiedDataID`.
    fn note_missing(&self, kind: DbType, id: dereth_primitives::DataId) {
        if let Ok(mut m) = self.missing.lock() {
            m.insert((kind as u32, id.raw()));
        }
    }

    /// Take the cell-dat records this source has found missing since the last drain, as
    /// `(DbType, DataID)`.
    #[must_use]
    pub fn take_missing(&self) -> Vec<(u32, dereth_primitives::DataId)> {
        let Ok(mut m) = self.missing.lock() else {
            return Vec::new();
        };
        std::mem::take(&mut *m)
            .into_iter()
            .map(|(t, i)| (t, dereth_primitives::DataId(i)))
            .collect()
    }

    /// A DDD patch landed: read through `store` from now on, and forget the negative cache entry
    /// for every landblock the patch named.
    ///
    /// [`LandSource::landblock`] caches `None` -- the world edge is asked about on every step near
    /// it, so it has to -- and without this the block the server has just sent would go on
    /// answering `None` for the life of the session.
    pub fn resupply(&self, store: Arc<RetailDatStore>, ids: &[dereth_primitives::DataId]) {
        if let Ok(mut p) = self.patched.lock() {
            *p = Some(store);
        }
        self.resupplied
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut c) = self.converted.lock() {
            *c = None;
        }
        if let Ok(mut r) = self.land_rule.lock() {
            *r = None;
        }
        self.forget_blocks(ids);
    }

    /// Drop the cached answer -- including a cached `None` -- for every landblock these ids name.
    ///
    /// Two callers, and they are the two halves of one rule. [`Self::resupply`] uses it when a
    /// record arrives, because otherwise the block the server has just sent would go on answering
    /// `None` for the life of the session. `App` uses it on a `0xF7E4`, because
    /// asynchronous-get failure taking the request out of the pending-gets list
    /// only permits a new get -- something still has to *ask*, and here the asker is a cache that
    /// remembers the miss.
    pub fn forget_blocks(&self, ids: &[dereth_primitives::DataId]) {
        if let Ok(mut blocks) = self.blocks.lock() {
            for id in ids {
                #[allow(clippy::cast_possible_truncation)]
                let block = (id.raw() >> 16) as u16;
                blocks.remove(&block);
                self.block_gone(block);
            }
        }
    }

    /// How many collision blocks this source currently owns, for the startup line and the tests.
    #[must_use]
    pub fn resident(&self) -> usize {
        self.blocks
            .lock()
            .map_or(0, |b| b.values().filter(|v| v.is_some()).count())
    }

    /// [`Self::load_block_cells`] for the local body arriving in `block`. The body stands in the
    /// cells at once; a block the window has not built yet has none of its static objects, so
    /// until the window builds it ([`Self::load_built_block_cells`]) or releases it, its cells are
    /// loaded ahead of them ([`LandSource::cells_loaded_ahead`]), whatever else pulled them first.
    pub fn load_block_cells_ahead(&self, block: LandblockId) {
        if !self.built.lock().is_ok_and(|b| b.contains(&block.0)) {
            if let Ok(mut ahead) = self.ahead.lock() {
                ahead.insert(block.0);
            }
        }
        self.load_block_cells(block);
    }

    /// Hold `block` in the window without its rooms: a block the window grows no objects for
    /// (beyond the nearest blocks), or one whose objects are still being made. It is resident
    /// ([`LandSource::landblock_resident`]) and nothing is read for it. Until the window builds it
    /// with its static objects ([`Self::load_built_block_cells`]) or releases it, a block not yet
    /// built that way is waiting for them ([`LandSource::cells_loaded_ahead`]), and the server's
    /// objects wait to enter it; one already built (its objects being made again) keeps its
    /// rooms and its static objects' bodies, so it stays whole.
    ///
    /// Rooms it already holds stay: the window lets them go itself ([`Self::let_rooms_go`]).
    pub fn hold_block_without_rooms(&self, block: LandblockId) {
        if !self.built.lock().is_ok_and(|b| b.contains(&block.0)) {
            if let Ok(mut ahead) = self.ahead.lock() {
                ahead.insert(block.0);
            }
        }
        if let Ok(mut held) = self.prefetched.lock() {
            held.insert(block.0);
        }
    }

    /// Let go of `block`'s rooms, building shells and their wiring while the block stays in the
    /// window: the game holds a block's rooms only while it is one of the nearest blocks, and lets
    /// them go when it moves out of them. The block is then waiting for its static objects again
    /// ([`LandSource::cells_loaded_ahead`]) once it is held without its rooms, until the window
    /// builds it with them. The rooms in `keep` stay, held for the player alone: the
    /// room the player stands in and the rooms it sees ([`Self::hold_the_players_rooms`]).
    ///
    /// Returns the rooms let go, for their static objects, their house restrictions and the
    /// objects standing in them to go too.
    pub fn let_rooms_go(&self, block: LandblockId, keep: &[CellId], now: f64) -> Vec<CellId> {
        if let Ok(mut out) = self.out_for_a_dungeon.lock() {
            out.remove(&block.0);
        }
        let held = self.rooms.lock().is_ok_and(|mut r| r.remove(&block.0));
        if !held {
            return Vec::new();
        }
        // Its rooms' static objects go with them, so the block is no longer whole: until the
        // window builds it with them again, it is waiting for them, as a block never built is.
        if let Ok(mut built) = self.built.lock() {
            built.remove(&block.0);
        }
        let base = u32::from(block.0) << 16;
        let mine = |k: &u32| k & 0xFFFF_0000 == base;
        let (gone, kept, shells) = self.take_block_rooms_out(block, keep);
        if let Ok(mut players) = self.players_rooms.lock() {
            players.extend(keep.iter().map(|c| c.0).filter(|k| mine(k)));
        }
        let n = gone.len() as u64;
        if let Ok(mut l) = self.loader.lock() {
            l.stats.released += n;
        }
        if let Ok(mut s) = self.building_stats.lock() {
            s.released += shells;
        }
        self.rooms_let_go
            .fetch_add(n, std::sync::atomic::Ordering::SeqCst);
        self.keep_let_go(kept, now);
        self.held_changed();
        gone
    }

    /// Hold the rooms the player needs that their blocks do not: the room `cell` names and every
    /// room on its list of the rooms it sees, when its block does not hold its rooms; none when
    /// `cell` is outdoors, absent, or a room of a block that holds them. Whatever was held for the
    /// player before and is not wanted now is let go.
    ///
    /// The game takes the player's room and what it sees into the rooms it holds on every change of
    /// the player's cell, whichever block they belong to, and lets go of the last cell's on the same
    /// change. Returns the rooms let go, as [`Self::let_rooms_go`] does.
    pub fn hold_the_players_rooms(&self, cell: Option<CellId>, now: f64) -> Vec<CellId> {
        if self.rooms_by_sight() {
            return self.hold_the_players_rooms_by_sight(cell, now);
        }
        let wanted = cell
            .filter(|c| c.0 & 0xFFFF >= 0x100)
            .filter(|c| {
                !self
                    .rooms
                    .lock()
                    .is_ok_and(|r| r.contains(&c.landblock().0))
            })
            .map(|c| self.players_room_set(c))
            .unwrap_or_default();
        let had: Vec<u32> = self
            .players_rooms
            .lock()
            .map(|p| p.iter().copied().collect())
            .unwrap_or_default();
        let blocks_held: std::collections::BTreeSet<u16> =
            self.rooms.lock().map(|r| r.clone()).unwrap_or_default();
        let mut gone = Vec::new();
        if let Ok(mut cells) = self.cells.lock() {
            for k in had.iter().filter(|k| !wanted.iter().any(|(w, _)| w == *k)) {
                if !blocks_held.contains(&CellId(*k).landblock().0) {
                    cells.remove(k);
                    gone.push(CellId(*k));
                }
            }
            for (k, g) in &wanted {
                cells.entry(*k).or_insert_with(|| Arc::clone(g));
            }
        }
        if let Ok(mut p) = self.players_rooms.lock() {
            *p = wanted.iter().map(|(k, _)| *k).collect();
        }
        if !gone.is_empty() {
            let n = gone.len() as u64;
            if let Ok(mut l) = self.loader.lock() {
                l.stats.released += n;
            }
            self.rooms_let_go
                .fetch_add(n, std::sync::atomic::Ordering::SeqCst);
        }
        gone
    }

    /// The room `cell` and the rooms on its list of the rooms it sees, with their geometry: from
    /// what is held already, or read from the block when the room is not.
    fn players_room_set(&self, cell: CellId) -> Vec<(u32, Arc<EnvCellGeometry>)> {
        let held = |k: u32| self.cells.lock().ok().and_then(|c| c.get(&k).cloned());
        if let Some(own) = held(cell.0) {
            let mut out = vec![(cell.0, Arc::clone(&own))];
            let mut missing = false;
            for s in &own.stab_list {
                match held(s.0) {
                    Some(g) => out.push((s.0, g)),
                    None => missing = true,
                }
            }
            if !missing {
                return out;
            }
        }
        let Ok(mut loader) = self.loader.lock().map(|mut l| std::mem::take(&mut *l)) else {
            return Vec::new();
        };
        let decoded = loader.load_block(&self.store(), cell.landblock().0);
        if let Ok(mut l) = self.loader.lock() {
            let meanwhile = std::mem::replace(&mut *l, loader);
            l.absorb(meanwhile);
        }
        let mut out = Vec::new();
        if let Some(own) = decoded.iter().find(|d| d.id == cell) {
            let base = cell.0 & 0xFFFF_0000;
            let mut wanted: Vec<u32> = vec![cell.0];
            wanted.extend(own.cell.visible_cells.iter().map(|&c| base | u32::from(c)));
            for d in decoded.iter().filter(|d| wanted.contains(&d.id.0)) {
                out.push((d.id.0, Arc::new(physics_geometry(d))));
            }
        }
        self.let_go(Box::new(decoded));
        out
    }

    /// Hold a block's rooms as the game does (`true`): a block at full detail holds only the rooms
    /// its buildings' doorways name, and the player's room and the rooms it sees are held
    /// wherever they are; or (`false`) every room of a block that holds its rooms. Set for the
    /// body's land before it holds anything; a land source made beside it holds whole blocks.
    ///
    /// Rooms held before it was set that it would not hold are let go and kept, so a room the player
    /// is put in finds them.
    pub fn set_rooms_by_sight(&self, by_sight: bool) {
        let was = self.rooms_by_sight();
        self.by_sight
            .store(by_sight, std::sync::atomic::Ordering::SeqCst);
        if was || !self.rooms_by_sight() {
            return;
        }
        let blocks = self.blocks_holding_rooms();
        let mut kept = Vec::new();
        for block in blocks {
            let keep = self.rooms_to_hold(block).unwrap_or_default();
            let base = u32::from(block.0) << 16;
            if let Ok(mut cells) = self.cells.lock() {
                let dead: Vec<u32> = cells
                    .range(base..=base | 0xFFFF)
                    .map(|(k, _)| *k)
                    .filter(|k| !keep.contains(k))
                    .collect();
                for k in dead {
                    if let Some(g) = cells.remove(&k) {
                        kept.push((k, g));
                    }
                }
            }
        }
        if let Ok(mut l) = self.loader.lock() {
            l.stats.released += kept.len() as u64;
        }
        self.keep_let_go(kept, self.kept_clock());
        self.held_changed();
    }

    /// Whether rooms are held as the game holds them ([`Self::set_rooms_by_sight`]), which the
    /// land must allow ([`Self::land_holds_rooms_by_sight`]).
    #[must_use]
    pub fn rooms_by_sight(&self) -> bool {
        self.aside.is_none()
            && self.by_sight.load(std::sync::atomic::Ordering::SeqCst)
            && self.land_holds_rooms_by_sight()
    }

    /// Whether the land played allows its rooms held as the game holds them: the game's own files
    /// always do; a converted land does from [`ROOMS_BY_SIGHT_REVISION`] of its converter on, whose
    /// dungeon rooms list every room in their sight. A converted land older than that, or one
    /// whose land record does not say, keeps every room of a block that holds its rooms, so a room
    /// its lists leave out is not missing. Read once, and again after a patch.
    #[must_use]
    pub fn land_holds_rooms_by_sight(&self) -> bool {
        if let Some(yes) = self.land_rule.lock().ok().and_then(|r| *r) {
            return yes;
        }
        let yes = match self
            .store()
            .read_portal(dereth_primitives::DataId(LAND_RECORD))
            .ok()
        {
            Some(bytes) => {
                land_record_revision(&bytes).is_some_and(|r| r >= ROOMS_BY_SIGHT_REVISION)
            }
            // No land record: the game's own world, unless it holds converted dungeons.
            None => self.converted().is_empty(),
        };
        if let Ok(mut r) = self.land_rule.lock() {
            *r = Some(yes);
        }
        yes
    }

    /// Whether the player stands in a room that does not see outside: the game then lets the
    /// landscape go, and no block holds its buildings' rooms while it does.
    pub fn set_in_a_dungeon(&self, yes: bool) {
        self.in_a_dungeon
            .store(yes, std::sync::atomic::Ordering::SeqCst);
    }

    /// [`Self::set_in_a_dungeon`]'s answer.
    #[must_use]
    pub fn in_a_dungeon(&self) -> bool {
        self.in_a_dungeon.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// A new number each time the rooms held change.
    #[must_use]
    pub fn held_serial(&self) -> u64 {
        self.held_serial.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn held_changed(&self) {
        self.held_serial
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        // A room let go is no longer waiting for its static objects.
        let held: Vec<u32> = match self.cells.lock() {
            Ok(c) => self
                .rooms_ahead
                .lock()
                .map(|a| a.iter().copied().filter(|k| c.contains_key(k)).collect())
                .unwrap_or_default(),
            Err(_) => return,
        };
        if let Ok(mut a) = self.rooms_ahead.lock() {
            *a = held.into_iter().collect();
        }
    }

    /// Whether a room taken in on its own waits for its static objects: whether the world makes
    /// any ([`Self::wait_for_statics`]).
    pub fn set_rooms_wait_for_statics(&self, yes: bool) {
        self.statics_made
            .store(yes, std::sync::atomic::Ordering::SeqCst);
    }

    /// Rooms taken in one at a time, waiting for their static objects.
    fn wait_for_statics(&self, rooms: impl IntoIterator<Item = u32>) {
        if !self.statics_made.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        if let Ok(mut a) = self.rooms_ahead.lock() {
            a.extend(rooms);
        }
    }

    /// The rooms taken in one at a time still waiting for their static objects, ascending.
    #[must_use]
    pub fn rooms_ahead(&self) -> Vec<CellId> {
        self.rooms_ahead
            .lock()
            .map(|a| a.iter().map(|k| CellId(*k)).collect())
            .unwrap_or_default()
    }

    /// `rooms` have their static objects: what is sent into them, or lost there, may enter.
    pub fn statics_made_for(&self, rooms: &[CellId]) {
        if let Ok(mut a) = self.rooms_ahead.lock() {
            for r in rooms {
                a.remove(&r.0);
            }
        }
    }

    /// The rooms of `block` its buildings' doorways name: each doorway's own room and every room
    /// on its list, as full cell ids. None for a block with no buildings, as a dungeon's.
    #[must_use]
    pub fn building_rooms_of(&self, block: LandblockId) -> Arc<std::collections::BTreeSet<u32>> {
        if let Some(r) = self
            .building_rooms
            .lock()
            .ok()
            .and_then(|m| m.get(&block.0).cloned())
        {
            return r;
        }
        let base = u32::from(block.0) << 16;
        let lbi_id = crate::landblock::lbi_did(block.0);
        let rooms: std::collections::BTreeSet<u32> = self
            .store()
            .read_typed(DbType::Lbi, lbi_id)
            .ok()
            .and_then(|bytes| {
                dereth_assets::world::LandblockInfo::decode_payload_in(
                    self.store().era_of(lbi_id),
                    lbi_id,
                    &bytes,
                )
                .ok()
            })
            .map(|lbi| {
                lbi.buildings
                    .iter()
                    .flat_map(|b| &b.portals)
                    .flat_map(|p| {
                        std::iter::once(p.other_cell_id).chain(p.stab_list.iter().copied())
                    })
                    .filter(|low| *low >= 0x100)
                    .map(|low| base | u32::from(low))
                    .collect()
            })
            .unwrap_or_default();
        let rooms = Arc::new(rooms);
        if let Ok(mut m) = self.building_rooms.lock() {
            m.insert(block.0, Arc::clone(&rooms));
        }
        rooms
    }

    /// The rooms of `block` held while it holds its rooms: `None`, every room, unless rooms are
    /// held as the game holds them ([`Self::set_rooms_by_sight`]); then its buildings' rooms
    /// (none while the player is in a dungeon) and the player's rooms in it.
    #[must_use]
    pub fn rooms_to_hold(&self, block: LandblockId) -> Option<std::collections::BTreeSet<u32>> {
        if !self.rooms_by_sight() {
            return None;
        }
        let mut out = if self.in_a_dungeon() {
            std::collections::BTreeSet::new()
        } else {
            (*self.building_rooms_of(block)).clone()
        };
        let base = u32::from(block.0) << 16;
        if let Ok(p) = self.players_rooms.lock() {
            out.extend(p.iter().copied().filter(|k| k & 0xFFFF_0000 == base));
        }
        Some(out)
    }

    /// Room `id`'s geometry: held already (`false`), or taken back from the rooms kept or read
    /// from the files (`true`, not yet held). `None` for a room the files do not hold.
    fn room(&self, id: u32) -> Option<(Arc<EnvCellGeometry>, bool)> {
        if let Some(g) = self.cells.lock().ok().and_then(|c| c.get(&id).cloned()) {
            return Some((g, false));
        }
        if let Some(g) = self
            .ahead_read
            .lock()
            .ok()
            .and_then(|mut a| a.0.remove(&id))
            .map(|(_, g)| g)
        {
            self.rooms_taken_ahead
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Ok(mut l) = self.loader.lock() {
                l.stats.loaded += 1;
            }
            return Some((g, true));
        }
        if let Some(g) = self.kept.lock().ok().and_then(|mut k| k.take(id)) {
            self.rooms_taken_back
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Ok(mut l) = self.loader.lock() {
                l.stats.loaded += 1;
            }
            return Some((g, true));
        }
        let store = self.store();
        let d = {
            let mut l = self.loader.lock().ok()?;
            let d = l.load_cell(&store, CellId(id))?;
            l.stats.loaded += 1;
            d
        };
        self.rooms_read
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let g = Arc::new(physics_geometry(&d));
        self.let_go(Box::new(d));
        Some((g, true))
    }

    /// Keep rooms let go at `now` ([`KeptRooms`]), while rooms are held as the game holds them.
    fn keep_let_go(&self, rooms: Vec<(u32, Arc<EnvCellGeometry>)>, now: f64) {
        if !self.rooms_by_sight() || rooms.is_empty() {
            return;
        }
        if let Ok(mut k) = self.kept.lock() {
            for (id, g) in rooms {
                k.keep(id, g, now);
            }
        }
    }

    /// Free a kept room that has been kept long enough, as the game does a frame at a time
    /// ([`KeptRooms::use_time`]).
    pub fn use_time(&self, now: f64) {
        if let Ok(mut k) = self.kept.lock() {
            k.use_time(now);
        }
    }

    /// The latest time the rooms kept were told of: when a block leaving the window lets its
    /// rooms go.
    fn kept_clock(&self) -> f64 {
        self.kept.lock().map_or(0.0, |k| k.clock)
    }

    /// Rooms read ahead of the step that takes them in, off the frame: one taken in is taken from
    /// here rather than read on its frame. A room held or kept already is not.
    pub fn offer_rooms_ahead(&self, rooms: Vec<(u32, Arc<EnvCellGeometry>)>) {
        let held: Vec<u32> = self
            .cells
            .lock()
            .map(|c| {
                rooms
                    .iter()
                    .map(|(k, _)| *k)
                    .filter(|k| c.contains_key(k))
                    .collect()
            })
            .unwrap_or_default();
        let Ok(mut a) = self.ahead_read.lock() else {
            return;
        };
        for (k, g) in rooms {
            if held.contains(&k) || self.kept.lock().is_ok_and(|kept| kept.holds(k)) {
                continue;
            }
            a.1 += 1;
            let seq = a.1;
            a.0.insert(k, (seq, g));
        }
        while a.0.len() > ROOMS_READ_AHEAD_MOST {
            let Some(oldest) = a.0.iter().min_by_key(|(_, (seq, _))| *seq).map(|(k, _)| *k) else {
                break;
            };
            a.0.remove(&oldest);
        }
    }

    /// How many rooms were taken in read ahead. Cumulative; for the tests.
    #[must_use]
    pub fn rooms_taken_ahead(&self) -> u64 {
        self.rooms_taken_ahead
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// How many rooms let go are kept.
    #[must_use]
    pub fn kept_rooms(&self) -> usize {
        self.kept.lock().map_or(0, |k| k.len())
    }

    /// Whether room `id` is among those kept.
    #[must_use]
    pub fn keeps(&self, id: CellId) -> bool {
        self.kept.lock().is_ok_and(|k| k.holds(id.0))
    }

    /// How many rooms were taken in one at a time read from the files, and taken back from the
    /// rooms kept. Cumulative; for the tests.
    #[must_use]
    pub fn rooms_read_and_taken_back(&self) -> (u64, u64) {
        (
            self.rooms_read.load(std::sync::atomic::Ordering::SeqCst),
            self.rooms_taken_back
                .load(std::sync::atomic::Ordering::SeqCst),
        )
    }

    /// Every room held, ascending.
    #[must_use]
    pub fn held_rooms(&self) -> Vec<CellId> {
        self.cells
            .lock()
            .map(|c| c.keys().map(|k| CellId(*k)).collect())
            .unwrap_or_default()
    }

    /// The rooms of `block` held, ascending.
    #[must_use]
    pub fn held_rooms_in(&self, block: LandblockId) -> Vec<CellId> {
        let base = u32::from(block.0) << 16;
        self.cells
            .lock()
            .map(|c| {
                c.range(base..=base | 0xFFFF)
                    .map(|(k, _)| CellId(*k))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The player's room `cell` and the rooms it sees, held as the game holds them on each change
    /// of the player's cell: each one held already stays, one not held is taken back from the
    /// rooms kept or read; those held for the player before that it no longer needs are let go
    /// and kept, unless they are rooms their block holds for its buildings.
    fn hold_the_players_rooms_by_sight(&self, cell: Option<CellId>, now: f64) -> Vec<CellId> {
        let mut wanted: Vec<(u32, Arc<EnvCellGeometry>, bool)> = Vec::new();
        if let Some(cell) = cell.filter(|c| c.0 & 0xFFFF >= 0x100) {
            if let Some((own, fresh)) = self.room(cell.0) {
                let list: Vec<u32> = own.stab_list.iter().map(|c| c.0).collect();
                wanted.push((cell.0, own, fresh));
                for id in list {
                    if wanted.iter().any(|(w, ..)| *w == id) {
                        continue;
                    }
                    if let Some((g, fresh)) = self.room(id) {
                        wanted.push((id, g, fresh));
                    }
                }
            }
        }
        let had: Vec<u32> = self
            .players_rooms
            .lock()
            .map(|p| p.iter().copied().collect())
            .unwrap_or_default();
        let blocks_held: std::collections::BTreeSet<u16> =
            self.rooms.lock().map(|r| r.clone()).unwrap_or_default();
        let dungeon = self.in_a_dungeon();
        let theirs = |k: u32| {
            let block = CellId(k).landblock();
            !dungeon && blocks_held.contains(&block.0) && self.building_rooms_of(block).contains(&k)
        };
        let mut gone = Vec::new();
        let mut kept = Vec::new();
        let mut changed = false;
        if let Ok(mut cells) = self.cells.lock() {
            for k in had.iter().copied() {
                if wanted.iter().any(|(w, ..)| *w == k) || theirs(k) {
                    continue;
                }
                if let Some(g) = cells.remove(&k) {
                    kept.push((k, g));
                    gone.push(CellId(k));
                }
            }
            for (k, g, fresh) in &wanted {
                if *fresh {
                    cells.insert(*k, Arc::clone(g));
                    changed = true;
                }
            }
        }
        self.wait_for_statics(wanted.iter().filter(|(.., f)| *f).map(|(k, ..)| *k));
        if let Ok(mut p) = self.players_rooms.lock() {
            *p = wanted.iter().map(|(k, ..)| *k).collect();
        }
        if !gone.is_empty() {
            let n = gone.len() as u64;
            if let Ok(mut l) = self.loader.lock() {
                l.stats.released += n;
            }
            self.rooms_let_go
                .fetch_add(n, std::sync::atomic::Ordering::SeqCst);
            changed = true;
        }
        self.keep_let_go(kept, now);
        if changed {
            self.held_changed();
        }
        gone
    }

    /// Hold the room `cell` and the rooms it sees for the player now, ahead of the next change of
    /// the player's cell, letting nothing go: a body put straight into a room (a teleport, a
    /// blip, a body made there) finds it held, as the game takes the cell it moves the player to
    /// at once. Nothing unless rooms are held as the game holds them.
    pub fn hold_rooms_for(&self, cell: CellId) {
        if !self.rooms_by_sight() || cell.0 & 0xFFFF < 0x100 {
            return;
        }
        let Some((own, fresh)) = self.room(cell.0) else {
            return;
        };
        let mut wanted = vec![(cell.0, own.clone(), fresh)];
        for s in &own.stab_list {
            if let Some((g, fresh)) = self.room(s.0) {
                wanted.push((s.0, g, fresh));
            }
        }
        if let Ok(mut cells) = self.cells.lock() {
            for (k, g, fresh) in &wanted {
                if *fresh {
                    cells.insert(*k, Arc::clone(g));
                }
            }
        }
        if let Ok(mut p) = self.players_rooms.lock() {
            p.extend(wanted.iter().map(|(k, ..)| *k));
        }
        self.held_changed();
        self.wait_for_statics(wanted.iter().filter(|(.., f)| *f).map(|(k, ..)| *k));
    }

    /// Let go of `block`'s buildings' rooms, their shells and wiring because the player stands in
    /// a room that does not see outside, where the game lets the landscape go: all but the rooms
    /// in `keep` (the player's). The block stays built; its buildings' rooms are held again when
    /// the player leaves ([`Self::hold_building_rooms_again`]). Returns the rooms let go.
    pub fn let_building_rooms_go(
        &self,
        block: LandblockId,
        keep: &[CellId],
        now: f64,
    ) -> Vec<CellId> {
        let held = self.rooms.lock().is_ok_and(|mut r| r.remove(&block.0));
        if !held {
            return Vec::new();
        }
        if let Ok(mut out) = self.out_for_a_dungeon.lock() {
            out.insert(block.0);
        }
        let (gone, kept, shells) = self.take_block_rooms_out(block, keep);
        let n = gone.len() as u64;
        if let Ok(mut l) = self.loader.lock() {
            l.stats.released += n;
        }
        if let Ok(mut s) = self.building_stats.lock() {
            s.released += shells;
        }
        self.rooms_let_go
            .fetch_add(n, std::sync::atomic::Ordering::SeqCst);
        self.keep_let_go(kept, now);
        self.held_changed();
        gone
    }

    /// The blocks whose rooms are held, ascending.
    #[must_use]
    pub fn blocks_holding_rooms(&self) -> Vec<LandblockId> {
        self.rooms
            .lock()
            .map(|r| r.iter().map(|b| LandblockId(*b)).collect())
            .unwrap_or_default()
    }

    /// Hold again the buildings' rooms of every block still in the window that let them go for a
    /// dungeon ([`Self::let_building_rooms_go`]), as the game takes the landscape back when the
    /// player leaves one. Returns the rooms taken in.
    pub fn hold_building_rooms_again(&self) -> Vec<CellId> {
        let blocks: Vec<u16> = self
            .out_for_a_dungeon
            .lock()
            .map(|mut o| std::mem::take(&mut *o).into_iter().collect())
            .unwrap_or_default();
        let mut taken = Vec::new();
        for b in blocks {
            let block = LandblockId(b);
            if !self.prefetched.lock().is_ok_and(|p| p.contains(&b)) {
                continue;
            }
            if !self.rooms.lock().is_ok_and(|mut r| r.insert(b)) {
                continue;
            }
            taken.extend(self.load_rooms_by_sight(block));
        }
        self.wait_for_statics(taken.iter().map(|c| c.0));
        taken
    }

    /// Take `block`'s rooms, but those in `keep` and the player's, out of the tables with its
    /// building wiring and shells: the rooms gone, their geometry, and how many shells went.
    fn take_block_rooms_out(
        &self,
        block: LandblockId,
        keep: &[CellId],
    ) -> (Vec<CellId>, RoomsOut, u64) {
        let base = u32::from(block.0) << 16;
        let mine = |k: &u32| k & 0xFFFF_0000 == base;
        let players: std::collections::BTreeSet<u32> = self
            .players_rooms
            .lock()
            .map(|p| p.clone())
            .unwrap_or_default();
        let mut gone = Vec::new();
        let mut kept = Vec::new();
        if let Ok(mut cells) = self.cells.lock() {
            let dead: Vec<u32> = cells
                .keys()
                .copied()
                .filter(|k| mine(k) && !keep.contains(&CellId(*k)) && !players.contains(k))
                .collect();
            for k in dead {
                if let Some(g) = cells.remove(&k) {
                    kept.push((k, g));
                }
                gone.push(CellId(k));
            }
        }
        if let Ok(mut owners) = self.building_cells.lock() {
            owners.retain(|k, _| !mine(k));
        }
        let mut shells = 0u64;
        if let Ok(mut buildings) = self.buildings.lock() {
            let dead: Vec<u32> = buildings.keys().copied().filter(mine).collect();
            for k in dead {
                buildings.remove(&k);
                shells += 1;
            }
        }
        (gone, kept, shells)
    }

    /// `block`'s rooms to hold ([`Self::rooms_to_hold`]) taken in one at a time, held, kept or
    /// read, with its buildings' shells and wiring. Returns the rooms taken in.
    fn load_rooms_by_sight(&self, block: LandblockId) -> Vec<CellId> {
        let ids = self.rooms_to_hold(block).unwrap_or_default();
        let mut cells = Vec::new();
        for id in ids {
            if let Some((g, true)) = self.room(id) {
                cells.push((id, g));
            }
        }
        let taken: Vec<CellId> = cells.iter().map(|(k, _)| CellId(*k)).collect();
        let mut prepared = self.prepare_decoded_cells(block, &[], CellLoadStats::default());
        prepared.cells = cells;
        self.insert_cells(prepared);
        taken
    }

    /// Whether the land has settled which of `block`'s rooms it holds: it holds them, or let its
    /// buildings' rooms go for a dungeon. A block built with its rooms whose rooms are still being
    /// taken in is not.
    #[must_use]
    pub fn rooms_settled(&self, block: LandblockId) -> bool {
        self.holds_rooms_of(block)
            || self
                .out_for_a_dungeon
                .lock()
                .is_ok_and(|o| o.contains(&block.0))
    }

    /// Whether `block`'s rooms are held ([`Self::let_rooms_go`]).
    #[must_use]
    pub fn holds_rooms_of(&self, block: LandblockId) -> bool {
        self.rooms.lock().is_ok_and(|r| r.contains(&block.0))
    }

    /// The rooms held for the player alone ([`Self::hold_the_players_rooms`]), ascending.
    #[must_use]
    pub fn players_rooms(&self) -> Vec<CellId> {
        self.players_rooms
            .lock()
            .map(|p| p.iter().map(|k| CellId(*k)).collect())
            .unwrap_or_default()
    }

    /// How many rooms have been let go while their blocks stayed in the window, and held for the
    /// player and let go. Cumulative; for the tests.
    #[must_use]
    pub fn rooms_let_go(&self) -> u64 {
        self.rooms_let_go.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// [`Self::load_block_cells`] for the window building `block` with its static objects: they
    /// get their bodies next, before any other object is placed, so its cells are no longer loaded
    /// ahead of them.
    pub fn load_built_block_cells(&self, block: LandblockId) {
        self.load_block_cells(block);
        if let Ok(mut built) = self.built.lock() {
            built.insert(block.0);
        }
        if let Ok(mut ahead) = self.ahead.lock() {
            ahead.remove(&block.0);
        }
    }

    /// Prefetch the block's cells and wire its buildings to those cells.
    ///
    /// **This is the only thing that reads an env cell off disk**, and it is called from the
    /// landblock loading path, never from `LandSource::env_cell` — see the module comment. It is
    /// idempotent: a block already pulled costs a set lookup.
    ///
    /// Building initialization also decides which *land* cell owns each building, because a
    /// building is added to exactly one sorted land cell — the one outdoor-coordinate adjustment
    /// puts its frame origin in. That is what lets an object standing outdoors find its way in
    /// through the
    /// doorway (transit-cell discovery).
    pub fn load_block_cells(&self, block: LandblockId) {
        self.load_block_cells_now(block);
        let bound = self.cell_bound.load(std::sync::atomic::Ordering::Relaxed);
        if bound > 0 {
            self.cells_used(block.0);
        }
    }

    /// [`Self::load_block_cells`]'s loading.
    fn load_block_cells_now(&self, block: LandblockId) {
        if let Ok(mut held) = self.prefetched.lock() {
            held.insert(block.0);
        }
        // Held as the game holds them: its buildings' rooms alone, each read on its own; none while
        // the player is in a dungeon, until the player leaves it.
        if self.rooms_by_sight() {
            if self.in_a_dungeon() {
                if !self.rooms.lock().is_ok_and(|r| r.contains(&block.0)) {
                    if let Ok(mut out) = self.out_for_a_dungeon.lock() {
                        out.insert(block.0);
                    }
                }
                return;
            }
            if self.rooms.lock().is_ok_and(|mut r| r.insert(block.0)) {
                self.load_rooms_by_sight(block);
            }
            return;
        }
        if let Ok(mut done) = self.rooms.lock() {
            if !done.insert(block.0) {
                return;
            }
        }
        if self.take_from_aside(block) {
            return;
        }
        // Decoded with the loader taken out of its lock, so that another thread taking cells in or
        // loading a block meanwhile never waits on this decode: it finds a loader of its own there,
        // and the two are put back together after.
        let Ok(mut loader) = self.loader.lock().map(|mut l| std::mem::take(&mut *l)) else {
            return;
        };
        let decoded = loader.load_block(&self.store(), block.0);
        if let Ok(mut l) = self.loader.lock() {
            let meanwhile = std::mem::replace(&mut *l, loader);
            l.absorb(meanwhile);
        }
        // Counted by this source's own loader as it decoded.
        self.insert_cells(self.prepare_decoded_cells(block, &decoded, CellLoadStats::default()));
        self.let_go(Box::new(decoded));
    }

    /// From here on, hand what this source is done with (the cells it decoded to load a block,
    /// and cells made ready that it did not need) to `let_go`, rather than letting go of them in
    /// place: a dungeon block's cells are many small pieces, and the caller may free them where it
    /// likes. The first one given stands.
    pub fn let_go_with(&self, let_go: LetGo) {
        let _ = self.let_go.set(let_go);
    }

    /// Whether [`Self::let_go_with`] has been given somewhere to hand them.
    #[must_use]
    pub fn lets_go_elsewhere(&self) -> bool {
        self.let_go.get().is_some()
    }

    /// Let go of `what`, through [`Self::let_go_with`]'s hook where one was given.
    fn let_go(&self, what: Box<dyn Send>) {
        match self.let_go.get() {
            Some(f) => f(what),
            None => drop(what),
        }
    }

    /// [`Self::load_block_cells`]'s work on `block`'s cells short of taking them in: decoded from
    /// this source's files by a decoder of its own, so it is done on any thread, and
    /// [`Self::take_block_cells`] takes the result.
    #[must_use]
    pub fn prepare_block_cells(&self, block: LandblockId) -> PreparedCells {
        let mut loader = EnvCellLoader::new();
        let decoded = loader.load_block(&self.store(), block.0);
        self.prepare_decoded_cells(block, &decoded, loader.stats)
    }

    /// [`Self::load_block_cells`]'s work on `block`'s cells as `decoded` decoded them, with
    /// `counted` what that decode counted, short of taking them in: their geometry, and the
    /// building wiring from the block's landblock information. Touches none of this source's
    /// tables, so it is done on any thread, and [`Self::take_block_cells`] takes the result.
    #[must_use]
    pub fn prepare_decoded_cells(
        &self,
        block: LandblockId,
        decoded: &[DecodedCell],
        counted: CellLoadStats,
    ) -> PreparedCells {
        let mut prepared = PreparedCells {
            block,
            resupplied: self.resupplied.load(std::sync::atomic::Ordering::SeqCst),
            counted,
            cells: decoded
                .iter()
                .map(|d| (d.id.0, Arc::new(physics_geometry(d))))
                .collect(),
            buildings: None,
        };
        // Each building portal's other-cell id is the interior cell behind the
        // building's own portal polygon; building initialization puts the building in the land
        // cell its origin falls in, so that is where the transit test has to find it.
        let lbi_id = crate::landblock::lbi_did(block.0);
        let Ok(bytes) = self.store().read_typed(DbType::Lbi, lbi_id) else {
            return prepared;
        };
        let Ok(lbi) = dereth_assets::world::LandblockInfo::decode_payload_in(
            self.store().era_of(lbi_id),
            lbi_id,
            &bytes,
        ) else {
            return prepared;
        };
        let mut stats = BuildingLoadStats::default();
        if !lbi.buildings.is_empty() {
            stats.blocks = 1;
        }
        let mut owners: Vec<(u32, Vec<CellId>)> = Vec::new();
        let mut shells: Vec<(CellId, BuildingGeometry)> = Vec::new();
        for b in &lbi.buildings {
            stats.buildings += 1;
            let mut cell = block.cell(1);
            let mut origin = b.frame.origin;
            let inside = dereth_physics::landdefs::adjust_to_outside(&mut cell, &mut origin);
            let at = match owners.iter().position(|(c, _)| *c == cell.0) {
                Some(at) => at,
                None => {
                    owners.push((cell.0, Vec::new()));
                    owners.len() - 1
                }
            };
            let entry = &mut owners[at].1;
            for p in &b.portals {
                // A building portal's `other_cell_id` is the low 16 bits, like every other cell
                // reference in the cell dat.
                let id = CellId((u32::from(block.0) << 16) | u32::from(p.other_cell_id));
                if !entry.contains(&id) {
                    entry.push(id);
                }
            }
            if !inside {
                stats.outside_the_block += 1;
                continue;
            }
            if let Some(g) = self.shell(block, b, cell, &mut stats) {
                shells.push((cell, g));
            }
        }
        prepared.buildings = Some(PreparedBuildings {
            owners,
            shells,
            stats,
        });
        prepared
    }

    /// Take in cells made ready ([`PreparedCells`]), as [`Self::load_block_cells`] would have
    /// loaded them: nothing where the block's cells are in already, and the cells are let go of
    /// ([`Self::let_go_with`]). `false`, and nothing taken,
    /// where they were prepared from files this source has since been given new ones for
    /// ([`Self::resupply`]); [`Self::load_block_cells`] then loads them from the new ones.
    pub fn take_block_cells(&self, prepared: PreparedCells) -> bool {
        if prepared.resupplied != self.resupplied.load(std::sync::atomic::Ordering::SeqCst) {
            self.let_go(Box::new(prepared));
            return false;
        }
        if let Ok(mut held) = self.prefetched.lock() {
            held.insert(prepared.block.0);
        }
        // In a dungeon the block holds the player's rooms alone, made ready with the rest; its
        // buildings' rooms wait for the player to leave.
        let mut prepared = prepared;
        if self.rooms_by_sight() && self.in_a_dungeon() {
            if !self
                .rooms
                .lock()
                .is_ok_and(|r| r.contains(&prepared.block.0))
            {
                if let Ok(mut out) = self.out_for_a_dungeon.lock() {
                    out.insert(prepared.block.0);
                }
            }
            prepared.buildings = None;
            let held: Vec<u32> = self
                .cells
                .lock()
                .map(|c| {
                    prepared
                        .cells
                        .iter()
                        .map(|(k, _)| *k)
                        .filter(|k| c.contains_key(k))
                        .collect()
                })
                .unwrap_or_default();
            prepared.cells.retain(|(k, _)| !held.contains(k));
            self.insert_cells(prepared);
            self.taken.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return true;
        }
        if let Ok(mut done) = self.rooms.lock() {
            if !done.insert(prepared.block.0) {
                drop(done);
                self.let_go(Box::new(prepared));
                return true;
            }
        }
        if let Ok(mut l) = self.loader.lock() {
            let (s, c) = (&mut l.stats, prepared.counted);
            s.blocks += c.blocks;
            s.loaded += c.loaded;
            s.missing += c.missing;
            s.undecodable += c.undecodable;
            s.no_environment += c.no_environment;
        }
        self.insert_cells(prepared);
        self.taken.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        true
    }

    /// How many blocks' cells were taken in made ready rather than loaded here, for the tests.
    #[must_use]
    pub fn blocks_taken(&self) -> u64 {
        self.taken.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Put prepared cells and building wiring into this source's tables.
    fn insert_cells(&self, mut prepared: PreparedCells) {
        // Held as the game holds them, a block holds its buildings' rooms and the player's alone.
        if let Some(keep) = self.rooms_to_hold(prepared.block) {
            prepared.cells.retain(|(id, _)| keep.contains(id));
        }
        if let Ok(mut cells) = self.cells.lock() {
            for (id, g) in prepared.cells {
                cells.insert(id, g);
            }
        }
        self.held_changed();
        let Some(PreparedBuildings {
            owners: wiring,
            shells,
            mut stats,
        }) = prepared.buildings
        else {
            return;
        };
        // The wiring and the shells under their own locks, one at a time.
        {
            let Ok(mut owners) = self.building_cells.lock() else {
                return;
            };
            for (cell, ids) in wiring {
                let entry = owners.entry(cell).or_default();
                for id in ids {
                    if !entry.contains(&id) {
                        entry.push(id);
                    }
                }
            }
        }
        if let Ok(mut buildings) = self.buildings.lock() {
            for (cell, g) in shells {
                // **the first one wins**. A land cell holds
                // one building object and a second offer is dropped, not stacked.
                match buildings.entry(cell.0) {
                    std::collections::btree_map::Entry::Vacant(v) => {
                        v.insert(Arc::new(g));
                        stats.registered += 1;
                    }
                    std::collections::btree_map::Entry::Occupied(_) => stats.second_in_a_cell += 1,
                }
            }
        }
        if let Ok(mut s) = self.building_stats.lock() {
            s.blocks += stats.blocks;
            s.buildings += stats.buildings;
            s.registered += stats.registered;
            s.second_in_a_cell += stats.second_in_a_cell;
            s.not_a_gfxobj += stats.not_a_gfxobj;
            s.undecodable += stats.undecodable;
            s.without_bsp += stats.without_bsp;
            s.outside_the_block += stats.outside_the_block;
        }
    }

    /// Release one collision block, every interior cell
    /// it made visible, and the building wiring `load_block_cells` put in beside them.
    ///
    /// The client releases a block's cells from exactly one place, whose three
    /// steps release the objects, release the visible-cell stab list, and release the
    /// block itself. Window scrolling calls that release for each block pushed off an edge
    /// (four sites, one per edge). The **stab list** is the block's own cell ids, which is what
    /// makes this a prefix scan here: a cell id is `blockId << 16 | index`.
    ///
    /// **Two things the client does that this deliberately does not, and the reason for each.**
    ///
    /// * Releasing a visible cell moves it into a flush table rather than freeing
    ///   it. The cell flush at the end of the cell manager's position change frees it.
    ///   The deferral lasts exactly one position change: adding a visible cell looks in the
    ///   flush table before performing a database lookup, so a cell released by the window scroll and re-grabbed
    ///   by the new viewer cell in the same position change survives untouched. **That window is
    ///   not reachable from this seam**: the block window is centred on the viewer, so a block the
    ///   scroll released is by construction not the block the viewer just entered, and a flush
    ///   table here would be an empty table with a name. It is described rather than transcribed
    ///   for that reason, and this is the note that says so.
    /// * It does **not** clear the decode memos. `EnvCellLoader::environments` belongs to the
    ///   database cache rather than a visible cell; see [`crate::env_cells::CellStaticObjects::release_block`].
    ///
    /// Returns `(cells, buildings)` handed back.
    pub fn release_visible_cells(&self, block: LandblockId) -> (u64, u64) {
        let base = u32::from(block.0) << 16;
        let mine = |k: &u32| k & 0xFFFF_0000 == base;
        // Taken one lock at a time, in the same discipline `load_block_cells` states: no two of
        // this type's locks are ever held at once.
        if let Ok(mut done) = self.prefetched.lock() {
            done.remove(&block.0);
        }
        if let Ok(mut done) = self.rooms.lock() {
            done.remove(&block.0);
        }
        if let Ok(mut players) = self.players_rooms.lock() {
            players.retain(|k| !mine(k));
        }
        if let Ok(mut built) = self.built.lock() {
            built.remove(&block.0);
        }
        if let Ok(mut ahead) = self.ahead.lock() {
            ahead.remove(&block.0);
        }
        if let Ok(mut out) = self.out_for_a_dungeon.lock() {
            out.remove(&block.0);
        }
        let mut cells_released = 0u64;
        let mut kept = Vec::new();
        if let Ok(mut cells) = self.cells.lock() {
            let dead: Vec<u32> = cells.keys().copied().filter(mine).collect();
            for k in dead {
                if let Some(g) = cells.remove(&k) {
                    kept.push((k, g));
                }
                cells_released += 1;
            }
        }
        self.keep_let_go(kept, self.kept_clock());
        self.held_changed();
        if let Ok(mut owners) = self.building_cells.lock() {
            owners.retain(|k, _| !mine(k));
        }
        let mut buildings_released = 0u64;
        if let Ok(mut buildings) = self.buildings.lock() {
            let dead: Vec<u32> = buildings.keys().copied().filter(mine).collect();
            for k in dead {
                buildings.remove(&k);
                buildings_released += 1;
            }
        }
        if let Ok(mut l) = self.loader.lock() {
            l.stats.released += cells_released;
            l.stats.blocks_released += 1;
        }
        if let Ok(mut s) = self.building_stats.lock() {
            s.released += buildings_released;
        }
        // Landblock teardown releases the block's own DB object after its cells. The original
        // client's database cache may retain freed storage in a bounded free list, but it does
        // not keep one live owner per block visited. Rust removes only this key:
        // an outstanding physics reader keeps its Arc valid, while the next visit rebuilds from DAT.
        if let Ok(mut blocks) = self.blocks.lock() {
            blocks.remove(&block.0);
        }
        self.block_gone(block.0);
        self.cells_gone(block.0);
        (cells_released, buildings_released)
    }

    /// One `BuildInfo` as landblock building initialization creates it: the building
    /// `GfxObj` record's physics BSP, hung on part 0 of a one-part setup.
    ///
    /// Three details are the whole of the placement, and each is the client's:
    ///
    /// * **`pos` is the `BuildInfo`'s own frame, un-adjusted and block-local.**
    ///   Outdoor coordinate adjustment runs above only to pick the owning sorted land cell; it
    ///   moves the origin into cell-local space, which is *not* the part-placement coordinate space.
    /// * **`gfxobj_scale` is 1.** Simple-setup creation leaves `default_scale` NULL,
    ///   so part initialization never overwrites the physics part's default value.
    /// * **Part 0's placement frame is the identity**, which is the only reason `pos` can be the
    ///   building's own frame with no placement transform. That holds because every retail
    ///   `BuildInfo::id` is a `0x01000000` `GfxObj` id. A `0x02000000` `Setup` id would go through
    ///   the setup path instead, where part 0 carries the frame
    ///   the resting placement installs — `placement_frames[0x65]`, or `[0]` when
    ///   the setup has no `0x65` entry — and the composition is real — so such an id is **refused
    ///   and counted** rather than placed at a frame that would silently be wrong.
    fn shell(
        &self,
        block: LandblockId,
        b: &dereth_assets::world::BuildInfo,
        cell: CellId,
        stats: &mut BuildingLoadStats,
    ) -> Option<BuildingGeometry> {
        if b.id.0 >> 24 != 0x01 {
            stats.not_a_gfxobj += 1;
            tracing::warn!(
                "landblock {:04X} building {:#010X} is not a GfxObj id, so its \
                 part 0 frame is not the identity; the shell is NOT registered \
                 while combining frames",
                block.0,
                b.id.0
            );
            return None;
        }
        let Ok(bytes) = self.store().read_typed(DbType::GfxObj, b.id) else {
            stats.undecodable += 1;
            return None;
        };
        let Ok(g) =
            dereth_assets::GfxObj::decode_payload_in(self.store().era_of(b.id), b.id, &bytes)
        else {
            stats.undecodable += 1;
            return None;
        };
        let physics_bsp = gfxobj_physics_bsp(&g).map(Arc::new);
        if physics_bsp.is_none() {
            // Registered anyway: the client's building shell exists whether or not its `GfxObj`
            // carries a tree, and collision discovery answers `OK_TS` for it.
            stats.without_bsp += 1;
        }
        Some(BuildingGeometry {
            parts: vec![PhysicsPart {
                pos: Position::new(cell, b.frame),
                gfxobj_scale: 1.0,
                physics_bsp,
                // A building shell is never an argument to bounding-box cell collection --
                // it is the *cell's* geometry, not an object
                // registered in one -- so nothing reads these two, and they are filled from the
                // same decode anyway rather than left as a lie about the GfxObj.
                bound_box: Some(crate::setup::gfx_bound_box(&g)),
                drawing_sphere: crate::setup::drawing_sphere(&g),
                // The always-2D property is read only while discovering
                // outside land cells over the parts of an object registered in a cell.
                // A building shell is the cell's own geometry and is never
                // handed to that, so this is unread here; it is filled from the same decode as
                // the two fields above rather than left as a lie about the `GfxObj`.
                first_degrade_mode: crate::setup::first_degrade_mode(&self.store(), &g),
            }],
        })
    }

    /// What the building half of [`Self::load_block_cells`] did. Asserted on by the tests.
    #[must_use]
    pub fn building_stats(&self) -> BuildingLoadStats {
        self.building_stats.lock().map(|s| *s).unwrap_or_default()
    }

    /// How many land cells hold a building shell, for the log line and the tests.
    #[must_use]
    pub fn resident_buildings(&self) -> usize {
        self.buildings.lock().map_or(0, |b| b.len())
    }

    /// How many interior cells are resident, and what the decode did. Asserted on by the tests.
    #[must_use]
    pub fn cell_stats(&self) -> CellLoadStats {
        self.loader.lock().map(|l| l.stats).unwrap_or_default()
    }

    /// How many interior cells are loaded, for the log line and the tests.
    #[must_use]
    pub fn resident_cells(&self) -> usize {
        self.cells.lock().map_or(0, |c| c.len())
    }

    /// Every row of the collision-block cache, **cached negatives included**. Instrumentation.
    ///
    /// [`Self::resident`] filters to `Some`, which is the right number for "how much collision
    /// geometry is held" and the wrong one for "is this map growing": a `None` row is a world-edge
    /// or never-authored block and costs a key for ever if nothing removes it.
    /// [`Self::release_visible_cells`] removes the departed key, present or negative; this is the
    /// gauge that says so over many departures rather than one.
    #[must_use]
    pub fn cached_block_count(&self) -> usize {
        self.blocks.lock().map_or(0, |b| b.len())
    }

    /// Keep the collision blocks within `bytes` from now on, as [`block_bytes`] counts them: past
    /// it, the block longest unused is let go (the one just read is kept whatever its size), and
    /// read again when next asked for. A source with no bound, as made, keeps every block until
    /// it is released. For a reader of the land that is not a body, whose blocks no window
    /// releases.
    pub fn bound_blocks(&self, bytes: usize) {
        self.block_bound
            .store(bytes.max(1), std::sync::atomic::Ordering::Relaxed);
    }

    /// The bytes of the collision blocks kept, as the bound counts them; 0 with no bound.
    #[must_use]
    pub fn block_bytes_kept(&self) -> usize {
        self.block_use.lock().map_or(0, |u| u.bytes)
    }

    /// Block `id` was used, `block` its geometry (none at the world's edge): counted, and the
    /// longest unused let go while the bound is passed.
    fn block_used(&self, id: u16, block: Option<&Arc<LandblockCollision>>, bound: usize) {
        let Ok(mut u) = self.block_use.lock() else {
            return;
        };
        u.uses += 1;
        let now = u.uses;
        let bytes = match u.kept.get(&id) {
            Some(&(used, bytes)) => {
                u.order.remove(&used);
                bytes
            }
            None => {
                let bytes = block.map_or(BLOCK_ENTRY_COST, |b| block_bytes(b));
                u.bytes += bytes;
                bytes
            }
        };
        u.kept.insert(id, (now, bytes));
        u.order.insert(now, id);
        if !self.blocks_at_trim {
            self.blocks_over(&mut u, bound, id);
        }
    }

    /// Let go of the blocks used longest ago, but `keep`, until those counted in `u` are within
    /// `bound`.
    fn blocks_over(&self, u: &mut BlockUse, bound: usize, keep: u16) {
        while u.bytes > bound {
            let Some((&used, &old)) = u.order.iter().find(|&(_, &b)| b != keep) else {
                break;
            };
            u.order.remove(&used);
            if let Some((_, gone)) = u.kept.remove(&old) {
                u.bytes -= gone;
            }
            if let Ok(mut c) = self.blocks.lock() {
                c.remove(&old);
            }
        }
    }

    /// Keep the interior cells and building shells within `bytes` from now on, as [`cell_bytes`]
    /// and [`building_bytes`] count them, a block's together: at [`Self::trim_cells`], the blocks
    /// whose cells were loaded longest ago are released ([`Self::release_visible_cells`]) until
    /// they fit, but the one loaded last, and are read again when next loaded. A source with no
    /// bound, as made, keeps them until their block is released. For a reader of the land that is
    /// not a body, whose blocks no window releases.
    pub fn bound_cells(&self, bytes: usize) {
        self.cell_bound
            .store(bytes.max(1), std::sync::atomic::Ordering::Relaxed);
    }

    /// The bytes of the interior cells and building shells kept, as the bound counts them; 0
    /// with no bound.
    #[must_use]
    pub fn cell_bytes_kept(&self) -> usize {
        self.cell_use.lock().map_or(0, |u| u.bytes)
    }

    /// Release the blocks whose cells were loaded longest ago until the cells kept are within
    /// their bound, but the one loaded last ([`Self::bound_cells`]); and, for a land that lets its
    /// collision blocks go only here, let go of those used longest ago until they are within
    /// theirs, but the one used last ([`Self::bound_blocks`]). Nothing with no bound. Called where
    /// no reader is part of the way through the land (between plans), as what goes is gone for
    /// it.
    pub fn trim(&self) {
        self.trim_cells();
        let bound = self.block_bound.load(std::sync::atomic::Ordering::Relaxed);
        if bound == 0 {
            return;
        }
        if let Ok(mut u) = self.block_use.lock() {
            let newest = u.order.values().next_back().copied().unwrap_or_default();
            self.blocks_over(&mut u, bound, newest);
        }
    }

    /// Release the blocks whose cells were loaded longest ago until the cells kept are within
    /// the bound, as [`Self::trim`] does with the collision blocks besides.
    pub fn trim_cells(&self) {
        let bound = self.cell_bound.load(std::sync::atomic::Ordering::Relaxed);
        if bound == 0 {
            return;
        }
        loop {
            let oldest = {
                let Ok(u) = self.cell_use.lock() else {
                    return;
                };
                if u.bytes <= bound || u.order.len() <= 1 {
                    return;
                }
                u.order.values().next().copied()
            };
            let Some(old) = oldest else {
                return;
            };
            self.release_visible_cells(LandblockId(old));
        }
    }

    /// Block `id`'s cells were loaded now: counted anew, as last loaded.
    fn cells_used(&self, id: u16) {
        let base = u32::from(id) << 16;
        let range = base..=(base | 0xFFFF);
        let mut seen = std::collections::HashSet::new();
        let cells: usize = self.cells.lock().map_or(0, |c| {
            c.range(range.clone())
                .map(|(_, cell)| cell_bytes(cell, &mut seen))
                .sum()
        });
        let shells: usize = self.buildings.lock().map_or(0, |b| {
            b.range(range)
                .map(|(_, shell)| building_bytes(shell, &mut seen))
                .sum()
        });
        let Ok(mut u) = self.cell_use.lock() else {
            return;
        };
        u.uses += 1;
        let now = u.uses;
        if let Some((used, bytes)) = u.kept.remove(&id) {
            u.order.remove(&used);
            u.bytes -= bytes;
        }
        u.bytes += cells + shells;
        u.kept.insert(id, (now, cells + shells));
        u.order.insert(now, id);
    }

    /// Block `id`'s cells were released: no longer counted.
    fn cells_gone(&self, id: u16) {
        if let Ok(mut u) = self.cell_use.lock() {
            if let Some((used, bytes)) = u.kept.remove(&id) {
                u.order.remove(&used);
                u.bytes -= bytes;
            }
        }
    }

    /// Block `id` left the cache otherwise: no longer counted.
    fn block_gone(&self, id: u16) {
        if let Ok(mut u) = self.block_use.lock() {
            if let Some((used, bytes)) = u.kept.remove(&id) {
                u.order.remove(&used);
                u.bytes -= bytes;
            }
        }
    }

    /// Land cells that own at least one building's interior cells — `building_cells`, the other
    /// half of what [`Self::release_visible_cells`] hands back. Instrumentation.
    #[must_use]
    pub fn building_cell_count(&self) -> usize {
        self.building_cells.lock().map_or(0, |b| b.len())
    }

    /// The terrain height under a block-local `(x, y)`, from the collision polygon the point falls
    /// in.
    ///
    /// This is the same surface used by terrain collision to stand an object on:
    /// `LandblockCollision::find_terrain_poly` picks the cell's triangle by the split flag and
    /// the plane-height calculation solves for z. It is used to *place* the character,
    /// never to move it — moving belongs to the physics object's update and nothing here second-guesses
    /// it.
    #[must_use]
    pub fn ground_height(&self, id: LandblockId, x: f32, y: f32) -> Option<f32> {
        let block = self.landblock(id)?;
        let mut cell = id.cell(1);
        let mut local = dereth_primitives::Vec3::new(x, y, 0.0);
        dereth_physics::landdefs::adjust_to_outside(&mut cell, &mut local);
        let poly = block.find_terrain_poly(cell.index(), local)?;
        let mut p = dereth_primitives::Vec3::new(x, y, 0.0);
        poly.plane.set_height(&mut p).then_some(p.z)
    }

    /// Read and build one block. `None` for a block outside the 255x255 world, one the cell dat
    /// does not carry, or one `LandblockCollision::build` refuses as degenerate.
    ///
    /// **This is the run-time cache miss.** The native cache-miss path reaches the
    /// server request producer -- the client's one `0xF7E3`
    /// producer -- only when the object is neither in memory nor on disk, and this read is the
    /// on-disk half for a `LandBlock` record. `DatError::NotFound` is exactly "the disk controller
    /// does not have it"; every other error means the record *is* there and is bad, which the
    /// server cannot fix by sending it again, so only `NotFound` is reported.
    ///
    /// Not kept: a reader of every landblock (the land's regions) reads each once and lets it go.
    pub fn build_uncached(&self, id: LandblockId) -> Option<Arc<LandblockCollision>> {
        let did = crate::landblock::landblock_did(id.0);
        let bytes = match self.store().read_typed(DbType::LandBlock, did) {
            Ok(bytes) => bytes,
            Err(dereth_dat::DatError::NotFound(_)) => {
                self.note_missing(DbType::LandBlock, did);
                return None;
            }
            Err(_) => return None,
        };
        let lb = CellLandblock::decode_payload_in(self.store().era_of(did), did, &bytes).ok()?;
        land_collision(&self.grid, id, &lb, &self.table).map(Arc::new)
    }
}

/// One landblock record's collision geometry in a world laid on `grid`: `None` for a record not on
/// the world's grid ([`crate::landblock::on_world_grid`]).
#[must_use]
pub fn land_collision(
    grid: &LandGrid,
    id: LandblockId,
    lb: &CellLandblock,
    table: &[f32; LAND_HEIGHT_TABLE_LEN],
) -> Option<LandblockCollision> {
    if !crate::landblock::on_world_grid(lb, grid) {
        return None;
    }
    // Every physics landblock is at full detail: the LOD rings are a *rendering* reduction.
    LandblockCollision::build_in(
        grid,
        id,
        lb.grid_height().into(),
        lb.grid_fine(),
        lb.grid_terrain().into(),
        |i, j| lb.cut(i, j),
        lb.lbi_exists != 0,
        table,
    )
    .ok()
}

impl LandSource for DatLandSource {
    fn in_converted_dungeon(&self, cell: CellId) -> bool {
        cell.0 & 0xFFFF >= 0x100
            && u16::try_from(cell.0 >> 16).is_ok_and(|block| self.converted().contains(&block))
    }

    fn landblock(&self, id: LandblockId) -> Option<Arc<LandblockCollision>> {
        let bound = self.block_bound.load(std::sync::atomic::Ordering::Relaxed);
        let hit = self.blocks.lock().ok().and_then(|c| c.get(&id.0).cloned());
        if let Some(hit) = hit {
            if bound > 0 {
                self.block_used(id.0, hit.as_ref(), bound);
            }
            return hit;
        }
        let shared = self
            .aside
            .as_ref()
            .and_then(|b| b.blocks.lock().ok().and_then(|c| c.get(&id.0).cloned()));
        let built = match shared {
            Some(hit) => hit,
            None => self.build_uncached(id),
        };
        if let Ok(mut c) = self.blocks.lock() {
            c.insert(id.0, built.clone());
        }
        if bound > 0 {
            self.block_used(id.0, built.as_ref(), bound);
        }
        built
    }

    /// Check whether a landblock is resident.
    ///
    /// Residency is a different answer, not just a hitch: after a teleport the original client
    /// has freed the departed blocks, so landblock lookup returns NULL. When cell visibility
    /// returns NULL, object-position adjustment leaves `cell == NULL`, and the placement-failure
    /// path queues the object for destruction 25 s later. A block that answered for ever would
    /// let an object that arrived for a landblock the window had already left **place
    /// successfully**, keeping its cell, its draw and its table entry for the rest of the session.
    ///
    /// [`Self::prefetched`] is the load state: [`Self::load_block_cells`] and
    /// [`Self::hold_block_without_rooms`] set it and [`Self::release_visible_cells`]
    /// (the second step of land-block release-all) clears
    /// it, matching the original loaded-state test.
    fn landblock_resident(&self, id: LandblockId) -> bool {
        self.prefetched.lock().is_ok_and(|p| p.contains(&id.0))
    }

    fn cells_loaded_ahead(&self, id: LandblockId) -> bool {
        self.ahead.lock().is_ok_and(|a| a.contains(&id.0))
    }

    fn cell_loaded_ahead(&self, cell: CellId) -> bool {
        self.cells_loaded_ahead(cell.landblock())
            || self.rooms_ahead.lock().is_ok_and(|a| a.contains(&cell.0))
    }

    fn height_table(&self) -> &[f32; LAND_HEIGHT_TABLE_LEN] {
        &self.table
    }

    fn env_cell(&self, cell: CellId) -> Option<Arc<EnvCellGeometry>> {
        // This lookup never loads: it looks in the visible-cell table and
        // returns NULL for anything not there. `load_block_cells` is what fills it.
        self.cells.lock().ok()?.get(&cell.0).cloned()
    }

    fn building_cells(&self, cell: CellId) -> Vec<CellId> {
        self.building_cells
            .lock()
            .ok()
            .and_then(|m| m.get(&cell.0).cloned())
            .unwrap_or_default()
    }

    fn building(&self, cell: CellId) -> Option<Arc<BuildingGeometry>> {
        // Sort-cell collision discovery checks this field for null. Like `env_cell`
        // it never loads: `load_block_cells` is what fills the table.
        self.buildings.lock().ok()?.get(&cell.0).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The retail land source, or **fail**.
    ///
    /// In a checkout with no retail dats a skipping helper would let both landblock tests report
    /// `... ok` having loaded no block.
    fn source() -> DatLandSource {
        let store = Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
            panic!(
                "the retail dats are these tests' oracle and they are not under {} -- \
                 set DERETH_TEST_DAT_DIR",
                dereth_dat::testing::dat_dir().display()
            )
        }));
        let region = crate::landblock::load_region(&store).expect("the region decodes");
        DatLandSource::new(store, &region).expect("the retail height table is valid")
    }

    /// Behaviour: none (a world's files at fault: a record on another land grid than its world's)
    #[test]
    fn a_record_not_on_its_worlds_grid_has_no_collision() {
        let table = [0.0f32; LAND_HEIGHT_TABLE_LEN];
        let two = LandGrid::with_steps(2, 4.0);
        let id = LandblockId::new(0x5B, 0x79);
        let n = 17 * 17;
        let dense = CellLandblock::from_dense(
            dereth_primitives::DataId(0x5B79_FFFF),
            0,
            dereth_assets::DenseLand {
                steps: 2,
                terrain: vec![0; n].into(),
                height: vec![0; n].into(),
                split: vec![0; 32].into(),
                fine: dereth_assets::DenseLand::no_fine(2),
            },
        );
        let retail = CellLandblock {
            dense: None,
            ..dense.clone()
        };
        use crate::landblock::on_world_grid;
        assert!(on_world_grid(&dense, &two) && on_world_grid(&retail, &LandGrid::DEFAULT));
        assert!(!on_world_grid(&dense, &LandGrid::DEFAULT) && !on_world_grid(&retail, &two));
        assert!(land_collision(&two, id, &dense, &table).is_some());
        assert!(land_collision(&LandGrid::DEFAULT, id, &retail, &table).is_some());
        assert!(land_collision(&LandGrid::DEFAULT, id, &dense, &table).is_none());
        assert!(land_collision(&two, id, &retail, &table).is_none());
    }

    /// Behaviour: none (the land both Empyrean and the client stand bodies on, from a finer grid's
    /// record: each square's water, and the cell and block summaries of them)
    #[test]
    fn a_finer_records_land_is_wet_by_its_squares_and_its_cells_sum_them_up() {
        use dereth_physics::globals::{
            WATER_DEPTH_ENTIRELY, WATER_DEPTH_NONE, WATER_DEPTH_PARTIAL_SOLID_VERTEX,
        };
        use dereth_physics::WaterType;
        let table = [0.0f32; LAND_HEIGHT_TABLE_LEN];
        let three = LandGrid::with_steps(3, 4.0);
        let id = LandblockId::new(0x5B, 0x79);
        // Deep sea over vertices 0..=4 each way, inside land cell (1, 1)'s south-west square, and
        // dry land beyond: cell (0, 0) all water, cells (0, 1), (1, 0) and (1, 1) a shore.
        let n = 25 * 25;
        let mut terrain = vec![1u16 << 2; n];
        for x in 0..=4 {
            for y in 0..=4 {
                terrain[x * 25 + y] = 20 << 2;
            }
        }
        let record = CellLandblock::from_dense(
            dereth_primitives::DataId(0x5B79_FFFF),
            0,
            dereth_assets::DenseLand {
                steps: 3,
                terrain: terrain.into(),
                height: vec![0; n].into(),
                split: vec![0; dereth_assets::DenseLand::split_bytes(3)].into(),
                fine: dereth_assets::DenseLand::no_fine(3),
            },
        );
        let b = land_collision(&three, id, &record, &table).expect("the record's land");
        let cell = |x: u16, y: u16| x * 8 + y + 1;
        assert_eq!(
            b.cell_water_type(cell(0, 0)),
            Some(WaterType::EntirelyWater)
        );
        for c in [cell(0, 1), cell(1, 0), cell(1, 1)] {
            assert_eq!(b.cell_water_type(c), Some(WaterType::PartiallyWater));
        }
        assert_eq!(b.cell_water_type(cell(2, 2)), Some(WaterType::NotWater));
        assert_eq!(b.water_type, WaterType::PartiallyWater);
        // In cell (1, 1): its south-west square, from vertex (3, 3) to (4, 4), all water and deep;
        // the square east of it a shore; its north-east square dry.
        let at = |x: f32, y: f32| dereth_primitives::Vec3::new(x, y, 0.0);
        let c = id.cell(cell(1, 1));
        assert_eq!(b.get_water_depth(c, at(28.0, 28.0)), WATER_DEPTH_ENTIRELY);
        assert_eq!(
            b.get_water_depth(c, at(39.0, 25.0)),
            WATER_DEPTH_PARTIAL_SOLID_VERTEX
        );
        assert_eq!(b.get_water_depth(c, at(44.0, 44.0)), WATER_DEPTH_NONE);
    }

    // Oracle: the retail cell dat, through `LandblockCollision::build`, whose own tests cover
    // all 65,025 landblocks. What this adds is that the *wiring* addresses the right record
    // -- `blockId | 0xFFFF`, with (x, y) in cell-id order. A
    // transposed index still produces a self-consistent world, so the check is that the seams
    // agree with the neighbours the id arithmetic picks out.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn holtburg_and_its_neighbours_load_and_the_world_edge_does_not() {
        let s = source();
        let holtburg = LandblockId::new(0xA9, 0xB4);
        let b = s.landblock(holtburg).expect("Holtburg is in the cell dat");
        assert_eq!(b.id, holtburg);
        assert_eq!(
            b.side_cell_count, 8,
            "every physics landblock is full detail"
        );
        assert_eq!(b.vertices.len(), 81);
        assert_eq!(b.polygons.len(), 128, "two triangles per cell");
        // The height table is the region's, so the vertices carry real heights, not indices.
        assert!(b.vertices.iter().all(|v| v.z >= 0.0 && v.z <= 800.0));
        // Cached: the same allocation comes back.
        assert!(Arc::ptr_eq(&b, &s.landblock(holtburg).expect("cached")));

        // The row and column at index 8 are the same physical vertices as index 0 of the
        // neighbour, and the dat is authored so they agree.
        let east = s
            .landblock(LandblockId::new(0xAA, 0xB4))
            .expect("the block to the east");
        for j in 0..9 {
            assert_eq!(
                b.vertices[8 * 9 + j].z,
                east.vertices[j].z,
                "east seam at j={j}"
            );
        }
        let north = s
            .landblock(LandblockId::new(0xA9, 0xB5))
            .expect("the block to the north");
        for i in 0..9 {
            assert_eq!(
                b.vertices[i * 9 + 8].z,
                north.vertices[i * 9].z,
                "north seam at i={i}"
            );
        }

        // 0xFF is outside the 255x255 world: returns NULL and so does this.
        assert!(s.landblock(LandblockId::new(0xFF, 0xFF)).is_none());
        // `GetVisible` never loads, so an interior cell nobody prefetched is not there.
        assert!(
            s.env_cell(CellId(0xA9B4_0100)).is_none(),
            "env_cell loaded from disk; it is GetVisible, not "
        );
    }

    /// A source given a bound keeps its collision blocks within it, the block longest unused let
    /// go first and read again when asked for; one used all along stays, and a block released is
    /// no longer counted.
    /// Behaviour: none (a reader of the land that is not a body, whose blocks no window releases)
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_bounded_source_keeps_its_blocks_within_the_bound_the_longest_unused_going_first() {
        let home = LandblockId(0xA9B4);
        let one = block_bytes(&source().landblock(home).expect("Holtburg"));
        assert!(one > 10_000 && one < 40_000, "{one}");
        let s = source();
        s.bound_blocks(10 * one);
        let line = |x: u16| LandblockId(((0x80 + x) << 8) | 0x80);
        for x in 0..40 {
            assert!(s.landblock(line(x)).is_some(), "{:04X}", line(x).0);
            assert!(s.landblock(home).is_some());
            assert!(s.block_bytes_kept() <= 10 * one, "{}", s.block_bytes_kept());
        }
        assert_eq!(s.cached_block_count(), 10);
        assert_eq!(s.block_bytes_kept(), 10 * one);
        {
            let cache = s.blocks.lock().expect("block cache");
            assert!(cache.contains_key(&home.0), "the one used all along stays");
            assert!(cache.contains_key(&line(39).0), "the newest stays");
            assert!(!cache.contains_key(&line(0).0), "the longest unused went");
        }
        let again = s.landblock(line(0)).expect("read again");
        assert_eq!(again.id, line(0));
        assert_eq!(s.cached_block_count(), 10);
        s.release_visible_cells(home);
        assert_eq!(
            s.block_bytes_kept(),
            9 * one,
            "a released block is not counted"
        );
        // A source with no bound keeps every block.
        let open = source();
        for x in 0..40 {
            open.landblock(line(x));
        }
        assert_eq!(open.cached_block_count(), 40);
        assert_eq!(open.block_bytes_kept(), 0);
    }

    /// **A departed block gives up the land source's collision-cache ownership.**
    ///
    /// Releasing a landblock releases its database object after its
    /// objects and visible cells. Retail's database release may retain the allocation in the cache's
    /// bounded free list; that is not permission for this unbounded per-world map to retain one
    /// strong reference for every block visited. Existing users may still own the collision object,
    /// exactly as an `Arc` permits, while the next visit rebuilds identical geometry from the DAT.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn released_landblock_drops_cache_ownership_while_readers_survive_and_reload_matches() {
        let s = source();
        let home = LandblockId(0xA9B4);
        let neighbour = LandblockId(0xAAB4);
        let missing = LandblockId(0xFFFF);

        let held = s.landblock(home).expect("Holtburg collision geometry");
        let adjacent = s
            .landblock(neighbour)
            .expect("east-neighbour collision geometry");
        assert!(
            s.landblock(missing).is_none(),
            "the world edge is a cached negative entry"
        );
        let initial_entries = s.blocks.lock().expect("block cache").len();
        assert_eq!(
            initial_entries, 3,
            "the fixture owns two blocks and one negative entry"
        );
        assert_eq!(
            Arc::strong_count(&held),
            2,
            "the caller and cache are the only owners"
        );

        s.release_visible_cells(home);
        {
            let cache = s.blocks.lock().expect("block cache");
            assert!(
                !cache.contains_key(&home.0),
                "the departed collision block remained cached"
            );
            assert!(
                cache
                    .get(&neighbour.0)
                    .and_then(Option::as_ref)
                    .is_some_and(|b| Arc::ptr_eq(b, &adjacent)),
                "an exact release disturbed the neighbouring block"
            );
            assert!(
                matches!(cache.get(&missing.0), Some(None)),
                "an unrelated negative changed"
            );
        }

        assert_eq!(
            Arc::strong_count(&held),
            1,
            "the cache retained a strong departed owner"
        );
        assert_eq!(
            held.id, home,
            "a retained reader stopped being usable after cache release"
        );
        assert_eq!(held.vertices.len(), 81);
        let reloaded = s.landblock(home).expect("a revisited block reloads");
        assert!(
            !Arc::ptr_eq(&held, &reloaded),
            "the released cache owner returned the old Arc"
        );
        assert_eq!(reloaded.id, held.id);
        assert_eq!(reloaded.side_vertex_count, held.side_vertex_count);
        assert_eq!(reloaded.side_cell_count, held.side_cell_count);
        assert_eq!(reloaded.side_polygon_count, held.side_polygon_count);
        assert_eq!(
            reloaded.height, held.height,
            "reload changed the authored height indices"
        );
        assert_eq!(
            reloaded.terrain, held.terrain,
            "reload changed the authored terrain words"
        );
        assert_eq!(reloaded.has_info, held.has_info);
        assert_eq!(
            reloaded.vertices, held.vertices,
            "reload changed collision vertices"
        );
        assert_eq!(
            reloaded.split, held.split,
            "reload changed authored triangle splits"
        );
        assert_eq!(
            reloaded.polygons, held.polygons,
            "reload changed collision triangles"
        );
        assert_eq!(reloaded.cell_water, held.cell_water);
        assert_eq!(reloaded.water_type, held.water_type);
        assert_eq!(reloaded.max_zval, held.max_zval);
        assert_eq!(reloaded.min_zval, held.min_zval);
        assert_eq!(
            s.blocks.lock().expect("block cache").len(),
            initial_entries,
            "a release/revisit cycle grew the exact cache instead of recycling its entry"
        );
    }

    // Oracle: `client_cell_1.dat` and its cell-id encoding — a cell id is
    // `blockId << 16 | index`, so a block owns exactly the ids sharing its **top 16 bits**.
    //
    // This is the literal pin for that shift, and it is load-bearing: the release scan
    // is a prefix test, and a mask of `0xFF00_0000` (the *data-id space* mask, which is the
    // plausible typo, and which this file's `environment()` genuinely uses) would take three
    // neighbouring blocks with every release while every count in the differential still balanced.
    // The ids below are written out in full rather than composed from `LandblockId`, because a
    // composition that agreed with the code under test would prove nothing.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn releasing_one_block_takes_its_own_cells_and_none_of_its_neighbours() {
        let s = source();
        let resident = |base: u32| {
            (0..64u32)
                .filter(|i| s.env_cell(CellId(base | (0x0100 + i))).is_some())
                .count()
        };
        // Holtburg, plus the nearest block with an interior that differs from it in the **high**
        // byte alone and the nearest that differs in the **low** byte alone. Both are needed and
        // neither on its own would do: a `0xFF00_0000` mask keeps the high byte and would take the
        // second, a `0x00FF_0000` mask would take the first. Holtburg's immediate neighbours are
        // fields, so the two are searched for rather than guessed, and the search asserts it found
        // them.
        s.load_block_cells(LandblockId(0xA9B4));
        let home = resident(0xA9B4_0000);
        assert!(home > 0, "Holtburg has buildings, so it has interior cells");
        let find = |ids: Vec<u16>| -> Option<(u16, usize)> {
            ids.into_iter().find_map(|id| {
                s.load_block_cells(LandblockId(id));
                let n = resident(u32::from(id) << 16);
                (n > 0).then_some((id, n))
            })
        };
        // Same low byte (0xB4), walking the high byte outwards; then the same the other way.
        let across: Vec<u16> = (1..=8u16)
            .flat_map(|d| [0xA9B4 + (d << 8), 0xA9B4 - (d << 8)])
            .collect();
        let along: Vec<u16> = (1..=8u16).flat_map(|d| [0xA9B4 + d, 0xA9B4 - d]).collect();
        let (hi_id, east) = find(across).expect("a block with an interior at Holtburg's latitude");
        let (lo_id, north) = find(along).expect("a block with an interior at Holtburg's longitude");
        assert_eq!(
            hi_id & 0x00FF,
            0x00B4,
            "the high-byte neighbour changed the low byte too"
        );
        assert_eq!(
            lo_id & 0xFF00,
            0xA900,
            "the low-byte neighbour changed the high byte too"
        );
        let (hi_base, lo_base) = (u32::from(hi_id) << 16, u32::from(lo_id) << 16);
        let before = s.resident_cells();
        assert_eq!(s.cell_stats().released, 0, "nothing has been released yet");

        let (cells, _shells) = s.release_visible_cells(LandblockId(0xA9B4));
        assert!(cells > 0, "releasing Holtburg released no cell");
        assert_eq!(
            resident(0xA9B4_0000),
            0,
            "Holtburg kept {} cells",
            resident(0xA9B4_0000)
        );
        assert_eq!(
            resident(hi_base),
            east,
            "block {hi_id:#06X} lost cells with Holtburg"
        );
        assert_eq!(
            resident(lo_base),
            north,
            "block {lo_id:#06X} lost cells with Holtburg"
        );
        assert_eq!(
            s.resident_cells(),
            before - usize::try_from(cells).expect("small"),
            "the residency does not match what the release said it took"
        );
        assert_eq!(s.cell_stats().released, cells);
        assert_eq!(s.cell_stats().blocks_released, 1);
        assert_eq!(
            s.resident_cells() as u64,
            s.cell_stats().loaded - s.cell_stats().released,
            "resident is not loaded minus released"
        );

        // Adding a visible cell can put it back: the prefetch mark went with the
        // release, so the second `load_block_cells` is a load and not the free set-lookup the
        // first one's idempotence gives.
        s.load_block_cells(LandblockId(0xA9B4));
        assert_eq!(
            resident(0xA9B4_0000),
            home,
            "the released block did not come back whole"
        );
        assert_eq!(
            s.resident_cells(),
            before,
            "the residency did not come back"
        );
    }
}

#[cfg(test)]
mod kept_tests {
    use super::*;

    fn room() -> Arc<EnvCellGeometry> {
        Arc::new(EnvCellGeometry::default())
    }

    /// Behaviour: world.landblock-detail.rooms-let-go-are-kept-and-freed-as-the-game-frees-them
    #[test]
    fn rooms_let_go_are_kept_up_to_the_most_the_one_let_go_longest_ago_going_first() {
        let mut kept = KeptRooms::default();
        for id in 0..u32::try_from(KEPT_ROOMS_MOST).unwrap() + 3 {
            kept.keep(id, room(), 0.0);
        }
        assert_eq!(kept.len(), KEPT_ROOMS_MOST);
        assert!(
            !kept.holds(0) && !kept.holds(2),
            "the first let go went first"
        );
        assert!(kept.holds(3) && kept.holds(u32::try_from(KEPT_ROOMS_MOST).unwrap() + 2));
        // One taken back is no longer kept.
        assert!(kept.take(3).is_some());
        assert!(!kept.holds(3));
        assert!(kept.take(3).is_none());
    }

    /// Behaviour: world.landblock-detail.rooms-let-go-are-kept-and-freed-as-the-game-frees-them
    #[test]
    fn past_the_settled_few_a_kept_room_is_freed_once_kept_thirty_seconds_one_at_a_time() {
        let mut kept = KeptRooms::default();
        let n = u32::try_from(KEPT_ROOMS_SETTLED).unwrap() + 3;
        for id in 0..n {
            kept.keep(id, room(), f64::from(id));
        }
        // Not yet thirty seconds for any: all stay.
        kept.use_time(KEPT_ROOMS_SECONDS);
        assert_eq!(kept.len(), KEPT_ROOMS_SETTLED + 3);
        // Thirty seconds past the first: it alone goes, one a frame.
        kept.use_time(KEPT_ROOMS_SECONDS + 0.5);
        assert_eq!(kept.len(), KEPT_ROOMS_SETTLED + 2);
        assert!(!kept.holds(0));
        // Long after: one more each frame, down to the settled few, and no further.
        for _ in 0..10 {
            kept.use_time(1000.0);
        }
        assert_eq!(kept.len(), KEPT_ROOMS_SETTLED);
        assert!(kept.holds(n - 1), "the last let go stays");
    }

    /// Behaviour: none (the reading of a converted land's record, this client's own format)
    #[test]
    fn a_land_records_revision_is_its_third_word() {
        let mut record = Vec::new();
        for v in [u32::from_le_bytes(*b"LAND"), 1, 1, 5] {
            record.extend_from_slice(&v.to_le_bytes());
        }
        record.extend_from_slice(&[9; 12]);
        assert_eq!(land_record_revision(&record), Some(5));
        assert_eq!(land_record_revision(&record[..12]), None, "cut short");
        let mut other = record.clone();
        other[0] = b'X';
        assert_eq!(land_record_revision(&other), None, "not a land record");
        let mut later = record;
        later[4] = 2;
        assert_eq!(
            land_record_revision(&later),
            None,
            "a later version of the record"
        );
    }
}
