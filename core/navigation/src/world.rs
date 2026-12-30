//! The planner: regions built on first use and kept, the objects that come and go, and the plan.

// ORDER-OK: the import; each table below says why its order cannot reach an answer.
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::Arc;

use dereth_physics::globals::FLOOR_Z;
use dereth_physics::source::SetupGeometry;
use dereth_primitives::num::floor_to_i32;
use dereth_primitives::{CellId, LandblockId, ObjectId, Position, Quat, Vec3};

use crate::mesh::SearchWork;
use crate::path::{global, global_distance, NavPath, NoPath, Waypoint, WaypointAction};
use crate::region::{block_xy, tile_blocks, Region, LAND_CELL};
use crate::search::{Gate, Gates, Steps};
use crate::solids::{object_shapes, Shape};
use crate::source::{NavConfig, NavSource};
use crate::task::{Task, Want};
use crate::vmath::{dist, sub};
use crate::walk::{CheckReport, SegmentCheck};

use crate::region::block_id;
use crate::tile::TileStore;

/// A landblock tile's name in the store.
fn tile_key(landblock: u16) -> String {
    format!("tile-{landblock:04x}")
}

/// The name in the store of the regions of the dungeon `cell` is in: its landblock's.
fn dungeon_key(cell: CellId) -> String {
    format!("dungeon-{:04x}", cell.0 >> 16)
}

/// The parts of a dungeon kept under one name: each region's bytes.
fn dungeon_parts(bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let take = |b: &[u8], at: usize| -> Option<u32> {
        let w = b.get(at..at + 4)?;
        Some(u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
    };
    let n = take(bytes, 0)? as usize;
    let mut at = 4;
    let mut out = Vec::with_capacity(n.min(64));
    for _ in 0..n {
        let len = take(bytes, at)? as usize;
        at += 4;
        out.push(bytes.get(at..at.checked_add(len)?)?);
        at += len;
    }
    (at == bytes.len()).then_some(out)
}

/// A portal to the outdoors.
const OUTDOORS: u32 = 0xFFFF_FFFF;

/// What an approach pays for each metre its end stands short of the destination, in metres of
/// walking: the route goes to the destination itself whenever it can, unless only by a long way
/// round, and otherwise ends as near it as the body gets.
pub(crate) const SHORT_COST: f32 = 20.0;

/// How far above or below the destination an approach may end: about a body's height.
pub(crate) const NEAR_RISE: f32 = 2.0;

/// What an interior cell's portals join it to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Joined {
    /// The land, somewhere: the cell is inside a building.
    Outdoors,
    /// Only interior cells: one part of a dungeon, named by its lowest cell.
    Part(u32),
}

/// Where a door stands, as far as the world model knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorState {
    /// Open: the route walks through.
    Open,
    /// Closed: the route opens it on the way, at a cost.
    Closed,
    /// Locked: the route goes another way or not at all.
    Locked,
    /// Not known: planned as closed.
    Unknown,
}

/// What an object in the way is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObstacleKind {
    /// Something the route goes around.
    Solid,
    /// A door.
    Door(DoorState),
    /// A creature standing or ambling about: the route goes round it where it can, and through
    /// where it cannot, since the creature will move.
    Creature,
    /// A portal the walk is not taking: never passed, and kept [`PORTAL_CLEARANCE`] metres further
    /// off than a solid object, since touching it takes the body away.
    Portal,
}

/// How far from a way's middle a door stands in it, metres.
const DOOR_IN_WAY: f32 = 2.0;

/// How much further than a solid object's a portal the walk is not taking is kept off, metres:
/// room for the body's steering to swing without touching it.
pub const PORTAL_CLEARANCE: f32 = 1.0;

/// How far a portal whose body has no collision shapes is kept off, metres from its place.
const PORTAL_BODY: f32 = 1.0;

/// An object that is not baked into the world: a door, a chest, a creature, anything the server
/// places.
#[derive(Debug, Clone)]
pub struct Obstacle {
    /// The object.
    pub id: ObjectId,
    /// Where it stands.
    pub position: Position,
    /// Its collision half.
    pub setup: Arc<SetupGeometry>,
    /// Its scale.
    pub scale: f32,
    /// What it is.
    pub kind: ObstacleKind,
}

impl Obstacle {
    /// Whether the object stands within `clear` metres of the way through `way` (places walked
    /// in order) at a body's height over it: by its own shapes, a wall's, a statue's, wherever
    /// they reach, not only by where it stands, so a large object whose middle is well off the
    /// way is in it where its shapes cross it. One with no shapes is in it within `clear` of
    /// where it stands.
    #[must_use]
    pub fn near_way(&self, way: &[Position], clear: f32) -> bool {
        /// How far apart the way is looked at, metres.
        const STEP: f32 = 0.5;
        let mut frame = self.position.frame;
        frame.origin = global(&self.position);
        let shapes = object_shapes(&self.setup, &frame, self.scale, FLOOR_Z, |_| {});
        let agent = crate::source::Agent::human();
        let heights = agent.test_heights(agent.step_up);
        // Where its shapes reach, `clear` further out: only the way's places there are looked at.
        let (lo, hi) = shapes.iter().map(Shape::bounds).fold(
            (frame.origin, frame.origin),
            |(lo, hi), (a, b)| {
                (
                    Vec3::new(lo.x.min(a.x), lo.y.min(a.y), lo.z.min(a.z)),
                    Vec3::new(hi.x.max(b.x), hi.y.max(b.y), hi.z.max(b.z)),
                )
            },
        );
        let near = |p: Vec3| {
            if p.x < lo.x - clear || p.x > hi.x + clear || p.y < lo.y - clear || p.y > hi.y + clear
            {
                return false;
            }
            if shapes.is_empty() {
                let (dx, dy) = (p.x - frame.origin.x, p.y - frame.origin.y);
                return dx * dx + dy * dy < clear * clear && (p.z - frame.origin.z).abs() < 3.0;
            }
            heights.iter().any(|h| {
                let at = Vec3::new(p.x, p.y, p.z + h);
                shapes.iter().any(|s| s.dist_sq(at) < clear * clear)
            })
        };
        let points: Vec<Vec3> = way.iter().map(global).collect();
        if let [only] = points.as_slice() {
            return near(*only);
        }
        points.windows(2).any(|w| {
            let d = sub(w[1], w[0]);
            let length = dist(w[0], w[1]);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            // LINT-OK: a count of half-metre steps along one stretch of a walk.
            let steps = (length / STEP).ceil().max(1.0) as u32;
            (0..=steps).any(|i| {
                #[allow(clippy::cast_precision_loss)]
                let f = i as f32 / steps as f32;
                near(Vec3::new(
                    w[0].x + d.x * f,
                    w[0].y + d.y * f,
                    w[0].z + d.z * f,
                ))
            })
        })
    }
}

/// Whether the way through `way` (places walked in order) comes within `clear` metres of the
/// fenced cell `cell`: into its square, `clear` further out, for a land cell; through it, for an
/// interior cell.
#[must_use]
pub fn fence_near_way(cell: CellId, way: &[Position], clear: f32) -> bool {
    /// How far apart the way is looked at, metres.
    const STEP: f32 = 0.5;
    let index = cell.0 & 0xFFFF;
    if index >= 0x0100 {
        return way.iter().any(|p| p.cell == cell);
    }
    if !(1..=0x40).contains(&index) {
        return false;
    }
    let (cx, cy) = ((index - 1) / 8, (index - 1) % 8);
    #[allow(clippy::cast_precision_loss)]
    let lo = global(&Position::new(
        cell,
        dereth_primitives::Frame::new(
            Vec3::new(cx as f32 * LAND_CELL, cy as f32 * LAND_CELL, 0.0),
            Quat::IDENTITY,
        ),
    ));
    let inside = |p: Vec3| {
        p.x > lo.x - clear
            && p.x < lo.x + LAND_CELL + clear
            && p.y > lo.y - clear
            && p.y < lo.y + LAND_CELL + clear
    };
    let points: Vec<Vec3> = way
        .iter()
        .filter(|p| p.cell.0 & 0xFFFF < 0x0100)
        .map(global)
        .collect();
    if let [only] = points.as_slice() {
        return inside(*only);
    }
    points.windows(2).any(|w| {
        let d = sub(w[1], w[0]);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        // LINT-OK: a count of half-metre steps along one stretch of a walk.
        let steps = (dist(w[0], w[1]) / STEP).ceil().max(1.0) as u32;
        (0..=steps).any(|i| {
            #[allow(clippy::cast_precision_loss)]
            let f = i as f32 / steps as f32;
            inside(Vec3::new(w[0].x + d.x * f, w[0].y + d.y * f, 0.0))
        })
    })
}

/// Whether the barrier round land cell `cell` reaches the land of the landblock `(dx, dy)` from
/// its own: its own landblock's always, the one beside it only across the edge the cell lies on.
/// The room a route keeps is far less than a land cell.
fn reaches(cell: u32, (dx, dy): (i32, i32)) -> bool {
    let index = cell & 0xFFFF;
    #[allow(clippy::cast_possible_wrap)]
    let (cx, cy) = (((index - 1) / 8) as i32, ((index - 1) % 8) as i32);
    let along = |d: i32, c: i32| match d {
        0 => true,
        -1 => c == 0,
        1 => c == 7,
        _ => false,
    };
    along(dx, cx) && along(dy, cy)
}

/// The planner over one source.
#[derive(Debug)]
pub struct NavWorld<S> {
    pub(crate) source: S,
    pub(crate) config: NavConfig,
    pub(crate) regions: Vec<Region>,
    obstacles: BTreeMap<u32, Obstacle>,
    /// The cells a house's barrier keeps the body out of: land cells and interior cells.
    fenced: BTreeSet<u32>,
    /// What the last route's search did.
    pub(crate) last_search: SearchWork,
    /// The serial number the last region built was given.
    pub(crate) serial: u64,
    /// The stretches of floor of each dungeon region asked about, by its serial: a label per
    /// clear place ([`Region::components`]).
    // ORDER-OK: looked up by region serial; each region's labels are looked up by place.
    sets: std::cell::RefCell<HashMap<u64, Arc<HashMap<u32, u32>>>>,
    /// The landblocks built as tiles of their own, by block coordinates, that outdoor windows
    /// are put together from: `None` for one with no terrain. Past [`MAX_TILES`] the one used
    /// longest ago goes first.
    // ORDER-OK: looked up by landblock; `tile_order` keeps the order they are let go in.
    pub(crate) tiles: HashMap<(i32, i32), Option<Arc<Region>>>,
    /// The tiles held, the one used longest ago first.
    tile_order: VecDeque<(i32, i32)>,
    /// Where tiles are kept between sessions, when the caller keeps them.
    tile_store: Option<Box<dyn TileStore>>,
    /// Make a landblock's buildings resident before reading them for a new tile.
    load_cells: Option<fn(&S, LandblockId) -> bool>,
    /// How many tiles have been built rather than read back.
    tiles_built: usize,
    /// The bound on the dungeon regions kept, in the bytes [`Region::memory_bytes`] counts
    /// ([`Self::bound_regions`]); 0 keeps every one.
    region_bound: usize,
    /// Each region's last use, by serial, and the uses so far: what orders the dungeon regions
    /// for letting go.
    region_used: std::cell::RefCell<BTreeMap<u64, u64>>,
    region_uses: std::cell::Cell<u64>,
}

/// What a window of landblocks wants next.
pub(crate) enum NextTile {
    /// This landblock's tile built.
    Build((i32, i32)),
    /// Nothing: every tile is held.
    Ready,
    /// The slice ran out while reading tiles or their buildings.
    Pending,
}

/// Charge a tile read or a landblock's cells decoded as one large read.
const READ_UNITS: u64 = 8192;

/// The most landblock tiles kept at once: more than the most an outdoor region holds.
pub const MAX_TILES: usize = 40;

impl<S: NavSource> NavWorld<S> {
    /// A planner over `source`, with nothing built yet.
    pub fn new(source: S, config: NavConfig) -> Self {
        Self {
            source,
            config,
            regions: Vec::new(),
            obstacles: BTreeMap::new(),
            fenced: BTreeSet::new(),
            last_search: SearchWork::default(),
            serial: 0,
            // ORDER-OK: see the fields.
            sets: std::cell::RefCell::new(HashMap::new()),
            tiles: HashMap::new(),
            tile_order: VecDeque::new(),
            tile_store: None,
            load_cells: None,
            tiles_built: 0,
            region_bound: 0,
            region_used: std::cell::RefCell::new(BTreeMap::new()),
            region_uses: std::cell::Cell::new(0),
        }
    }

    /// Keep the dungeon regions within `bytes` from now on, as [`Region::memory_bytes`] counts
    /// them: as a dungeon's region is built, those used longest ago are let go until it fits (the
    /// new one is kept whatever its size), and each is built again when next needed, the same as
    /// before. A planner with no bound, as made, keeps every one. The outdoor window is one at a
    /// time already, and its tiles are bounded by [`MAX_TILES`].
    pub fn bound_regions(&mut self, bytes: usize) {
        self.region_bound = bytes.max(1);
    }

    /// The dungeon regions kept: how many, and their bytes as [`Region::memory_bytes`] counts them.
    #[must_use]
    pub fn dungeon_regions(&self) -> (usize, usize) {
        self.regions
            .iter()
            .filter(|r| r.window().is_none())
            .fold((0, 0), |(n, b), r| (n + 1, b + r.memory_bytes()))
    }

    /// Region `serial` was used now.
    pub(crate) fn region_touched(&self, serial: u64) {
        let now = self.region_uses.get() + 1;
        self.region_uses.set(now);
        self.region_used.borrow_mut().insert(serial, now);
    }

    /// Let go of the dungeon regions used longest ago until `incoming` more bytes of dungeon fit
    /// within the bound; none where there is no bound.
    pub(crate) fn make_room_for(&mut self, incoming: usize) {
        if self.region_bound == 0 {
            return;
        }
        loop {
            let (_, held) = self.dungeon_regions();
            if held + incoming <= self.region_bound {
                return;
            }
            let used = self.region_used.borrow();
            let Some(oldest) = self
                .regions
                .iter()
                .filter(|r| r.window().is_none())
                .min_by_key(|r| used.get(&r.serial).copied().unwrap_or(0))
                .map(|r| r.serial)
            else {
                return;
            };
            drop(used);
            self.regions.retain(|r| r.serial != oldest);
            self.region_used.borrow_mut().remove(&oldest);
        }
    }

    /// The same planner keeping the landblock tiles it builds in `store` between sessions, and
    /// reading them back from there rather than building them again.
    #[must_use]
    pub fn with_tile_store(mut self, store: Box<dyn TileStore>) -> Self {
        self.tile_store = Some(store);
        self
    }

    /// Keep the landblock tiles built from now on in `store` between sessions, and read them back
    /// from there rather than building them again.
    pub fn set_tile_store(&mut self, store: Box<dyn TileStore>) {
        self.tile_store = Some(store);
    }

    /// What the search of the last route planned did, to its end.
    #[must_use]
    pub const fn last_search_work(&self) -> SearchWork {
        self.last_search
    }

    /// How many landblock tiles this planner has built, rather than found kept or read back.
    #[must_use]
    pub const fn tiles_built(&self) -> usize {
        self.tiles_built
    }

    /// Before building an outdoor tile, make its landblock's cells and those of its neighbors
    /// resident. The loader returns true only for a fresh load, so a sliced plan can yield after
    /// each one. Tiles already built or read back need no cells.
    #[must_use]
    pub fn with_tile_loader(mut self, load: fn(&S, LandblockId) -> bool) -> Self {
        self.load_cells = Some(load);
        self
    }

    /// The first landblock of `window` with no tile yet, after reading back from the store any
    /// it keeps.
    pub(crate) fn tile_missing(&mut self, blocks: &BTreeSet<(i32, i32)>) -> Option<(i32, i32)> {
        loop {
            let mut all = u64::MAX;
            match self.next_tile(blocks, &mut all) {
                NextTile::Build(b) => return Some(b),
                NextTile::Ready => return None,
                NextTile::Pending => {}
            }
        }
    }

    /// Read the tiles the store has, then prepare the first one still to build.
    pub(crate) fn next_tile(
        &mut self,
        blocks: &BTreeSet<(i32, i32)>,
        budget: &mut u64,
    ) -> NextTile {
        for &(bx, by) in blocks {
            if self.tiles.contains_key(&(bx, by)) {
                // Wanted again: the last to go.
                self.touch_tile((bx, by));
                continue;
            }
            // A tile a house's barrier reaches is built with it, never read back.
            let fenced = !self.fences_for((bx, by)).is_empty();
            let kept = block_id(bx, by).filter(|_| !fenced).and_then(|id| {
                let store = self.tile_store.as_ref()?;
                let key = tile_key(id.0);
                let bytes = store.load(&key)?;
                let source = &self.source;
                let read = Region::from_tile_bytes(&bytes, &self.config, &|(lx, ly)| {
                    source.landblock(block_id(lx, ly)?)
                });
                if read.is_none() {
                    // Kept by another version, cut short or garbled: built again.
                    store.forget(&key);
                }
                read
            });
            match kept {
                Some(region) => {
                    self.remember_tile((bx, by), Some(Arc::new(region)));
                    *budget = budget.saturating_sub(READ_UNITS);
                    if *budget == 0 {
                        return NextTile::Pending;
                    }
                }
                None => {
                    if let Some(load) = self.load_cells {
                        for (_, id) in tile_blocks((bx, by)) {
                            if load(&self.source, id) {
                                *budget = budget.saturating_sub(READ_UNITS);
                                if *budget == 0 {
                                    return NextTile::Pending;
                                }
                            }
                        }
                    }
                    return NextTile::Build((bx, by));
                }
            }
        }
        NextTile::Ready
    }

    /// The dungeon region kept in the store that holds `cell`: the store keeps each dungeon's
    /// regions by its landblock, every part of it built so far.
    pub(crate) fn kept_dungeon(&self, cell: CellId) -> Option<Region> {
        let store = self.tile_store.as_ref()?;
        let key = dungeon_key(cell);
        let bytes = store.load(&key)?;
        let Some(parts) = dungeon_parts(&bytes) else {
            store.forget(&key);
            return None;
        };
        let mut bad = false;
        let found = parts.into_iter().find_map(|p| {
            let r = Region::from_tile_bytes(p, &self.config, &|_| None);
            bad |= r.is_none();
            r.filter(|r| r.contains(cell))
        });
        if bad && found.is_none() {
            store.forget(&key);
        }
        found
    }

    /// Keep dungeon region `region`, built from `cell`, with the parts of its dungeon kept before.
    pub(crate) fn keep_dungeon(&self, cell: CellId, region: &Region) {
        let Some(store) = self.tile_store.as_ref() else {
            return;
        };
        let key = dungeon_key(cell);
        let mut parts: Vec<Vec<u8>> = store
            .load(&key)
            .as_deref()
            .and_then(dungeon_parts)
            .map(|p| p.into_iter().map(<[u8]>::to_vec).collect())
            .unwrap_or_default();
        parts.push(region.tile_bytes(&self.config));
        let mut out = Vec::new();
        out.extend_from_slice(&u32::try_from(parts.len()).unwrap_or(0).to_le_bytes());
        for p in &parts {
            out.extend_from_slice(&u32::try_from(p.len()).unwrap_or(0).to_le_bytes());
            out.extend_from_slice(p);
        }
        store.save(&key, &out);
    }

    /// Keep tile `block` (`None` for a landblock with no terrain), and in the store when it was
    /// built here and no house's barrier reaches it. A tile built with barriers that have changed
    /// since is let go of, to be built again.
    pub(crate) fn keep_tile(&mut self, block: (i32, i32), region: Option<Region>) {
        self.tiles_built += 1;
        if let Some(r) = region.as_ref() {
            if r.fences != self.fences_for(block) {
                return;
            }
        }
        if let (Some(r), Some(store), Some(id)) = (
            region.as_ref().filter(|r| r.fences.is_empty()),
            self.tile_store.as_ref(),
            block_id(block.0, block.1),
        ) {
            store.save(&tile_key(id.0), &r.tile_bytes(&self.config));
        }
        self.remember_tile(block, region.map(Arc::new));
    }

    /// Start building tile `block`, with the barriers that reach it.
    pub(crate) fn start_tile(&self, block: (i32, i32)) -> Option<crate::region::Finishing> {
        Region::start_tile(&self.source, block, &self.config, &self.fences_for(block))
    }

    /// The fenced land cells whose barriers reach landblock `block`'s land, in order: its own,
    /// and those of the landblocks round it along the edge they share with it.
    pub(crate) fn fences_for(&self, (bx, by): (i32, i32)) -> Vec<u32> {
        let mut out = Vec::new();
        if self.fenced.is_empty() {
            return out;
        }
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(id) = block_id(bx + dx, by + dy) else {
                    continue;
                };
                let lo = u32::from(id.0) << 16;
                for &cell in self.fenced.range(lo | 1..=lo | 0x40) {
                    if reaches(cell, (-dx, -dy)) {
                        out.push(cell);
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Let go of tile `block` and the windows that hold it.
    fn forget_tile(&mut self, block: (i32, i32)) {
        self.tiles.remove(&block);
        self.tile_order.retain(|&b| b != block);
        self.regions
            .retain(|r| r.blocks.as_ref().is_none_or(|b| !b.contains(&block)));
    }

    fn touch_tile(&mut self, block: (i32, i32)) {
        if self.tile_order.back() != Some(&block) {
            self.tile_order.retain(|&b| b != block);
            self.tile_order.push_back(block);
        }
    }

    fn remember_tile(&mut self, block: (i32, i32), region: Option<Arc<Region>>) {
        self.tiles.insert(block, region);
        self.touch_tile(block);
        while self.tile_order.len() > MAX_TILES {
            if let Some(old) = self.tile_order.pop_front() {
                self.tiles.remove(&old);
            }
        }
    }

    /// The outdoor region over landblocks `blocks`, put together from their tiles, every one of
    /// which is built.
    pub(crate) fn assemble_window(&self, blocks: &BTreeSet<(i32, i32)>) -> Region {
        let mut have: Vec<((i32, i32), &Region)> = Vec::new();
        for b in blocks {
            if let Some(Some(t)) = self.tiles.get(b) {
                have.push((*b, t.as_ref()));
            }
        }
        Region::assemble(blocks, &have, &self.config)
    }

    /// The configuration.
    pub const fn config(&self) -> &NavConfig {
        &self.config
    }

    /// The source.
    pub const fn source(&self) -> &S {
        &self.source
    }

    /// The region a route starting in `cell` is planned in, built now if it has not been: the
    /// dungeon holding an interior cell, or the outdoors (the cell's landblock and its margin) for
    /// a land cell or a building's interior.
    ///
    /// # Errors
    /// [`NoPath::NoCell`] for a cell the source cannot supply.
    pub fn region(&mut self, cell: CellId) -> Result<&Region, NoPath> {
        let p = Position::new(cell, dereth_primitives::Frame::default());
        let i = self.region_index(&p, &p)?;
        Ok(&self.regions[i])
    }

    /// The region a route from `from` to `to` is planned in, built now if it has not been.
    ///
    /// # Errors
    /// [`NoPath`] says why there is none.
    pub fn region_between(&mut self, from: &Position, to: &Position) -> Result<&Region, NoPath> {
        let i = self.region_index(from, to)?;
        Ok(&self.regions[i])
    }

    /// What an interior cell's portals join it to, inside its landblock: the land somewhere (a
    /// building's inside), or only other interior cells (one part of a dungeon). `None` for a cell
    /// the source cannot supply.
    fn joined(&self, cell: CellId) -> Option<Joined> {
        let mut seen = std::collections::BTreeSet::from([cell.0]);
        let mut queue = VecDeque::from([cell.0]);
        while let Some(id) = queue.pop_front() {
            let g = self.source.env_cell(CellId(id))?;
            for p in &g.portals {
                if p.other_cell_id == OUTDOORS {
                    return Some(Joined::Outdoors);
                }
                if p.other_cell_id & 0xFFFF_0000 == id & 0xFFFF_0000 && seen.insert(p.other_cell_id)
                {
                    queue.push_back(p.other_cell_id);
                }
            }
        }
        Some(Joined::Part(seen.first().copied().unwrap_or(cell.0)))
    }

    /// Whether an interior cell is reached from the outdoors: its cells open onto the land
    /// somewhere, so it is a building's inside rather than a dungeon.
    pub(crate) fn opens_outdoors(&self, cell: CellId) -> Option<bool> {
        self.joined(cell).map(|j| j == Joined::Outdoors)
    }

    /// Where the building or the dungeon that interior cell `cell` is in opens onto the land: its
    /// doorway the fewest rooms away. `None` where its rooms open only onto each other, or for a
    /// cell the source cannot supply.
    #[must_use]
    pub fn way_out(&self, cell: CellId) -> Option<Position> {
        let mut seen = BTreeSet::from([cell.0]);
        let mut queue = VecDeque::from([cell.0]);
        while let Some(id) = queue.pop_front() {
            let g = self.source.env_cell(CellId(id))?;
            if let Some(at) = crate::rooms::land_doorway(&g) {
                let frame = dereth_primitives::Frame::new(at, dereth_primitives::Quat::IDENTITY);
                return Some(Position::new(CellId(id), frame));
            }
            for p in &g.portals {
                if p.other_cell_id & 0xFFFF_0000 == id & 0xFFFF_0000 && seen.insert(p.other_cell_id)
                {
                    queue.push_back(p.other_cell_id);
                }
            }
        }
        None
    }

    /// Where a body standing at `p` can walk: the outdoors (land and the buildings it opens onto),
    /// or the part of a dungeon its cells join, which is not always the whole dungeon. `None` for
    /// a cell the source cannot supply.
    pub fn realm(&self, p: &Position) -> Option<crate::journey::Realm> {
        if p.cell.0 & 0xFFFF < 0x0100 {
            return Some(crate::journey::Realm::Outdoors);
        }
        Some(match self.joined(p.cell)? {
            Joined::Outdoors => crate::journey::Realm::Outdoors,
            Joined::Part(lowest) => crate::journey::Realm::Part(CellId(lowest)),
        })
    }

    /// The rooms of the dungeon or building `p` is in, and the ways between them ([`crate::rooms`]),
    /// its region built where it has not been; the land's (none) for a place outdoors. `None` for
    /// a cell the source cannot supply.
    pub fn rooms(&mut self, p: &Position) -> Option<crate::rooms::Rooms> {
        use crate::rooms::{measure_portal, Room, Rooms, RoomsKind, Way, MAX_ROOM_CELLS};
        if p.cell.0 & 0xFFFF < 0x0100 {
            return Some(Rooms::outdoors());
        }
        let kind = if self.opens_outdoors(p.cell)? {
            RoomsKind::Building
        } else {
            RoomsKind::Dungeon
        };
        // The cells its portals join inside the landblock, and each portal: its two cells (the
        // second `None` for the land), its middle and its width.
        let block = p.cell.0 & 0xFFFF_0000;
        let mut cells = vec![p.cell.0];
        let mut seen = BTreeSet::from([p.cell.0]);
        let mut portals: BTreeMap<(u32, Option<u32>), (Vec3, f32)> = BTreeMap::new();
        let mut i = 0;
        while i < cells.len() {
            let id = cells[i];
            i += 1;
            let Some(g) = self.source.env_cell(CellId(id)) else {
                continue;
            };
            for portal in &g.portals {
                let (at, width) = measure_portal(&portal.portal, &g.frame);
                let key = if portal.other_cell_id == OUTDOORS {
                    (id, None)
                } else if portal.other_cell_id & 0xFFFF_0000 == block {
                    let other = portal.other_cell_id;
                    if seen.len() < MAX_ROOM_CELLS && seen.insert(other) {
                        cells.push(other);
                    }
                    (id.min(other), Some(id.max(other)))
                } else {
                    continue;
                };
                let e = portals.entry(key).or_insert((at, width));
                if width > e.1 {
                    *e = (at, width);
                }
            }
        }
        cells.sort_unstable();
        let room_of: BTreeMap<u32, u32> = cells.iter().zip(1..).map(|(c, r)| (*c, r)).collect();
        // What a body finds at each: from the places of the region, where it is built.
        let mut middles: BTreeMap<u32, Position> = BTreeMap::new();
        let mut sizes: BTreeMap<u32, f32> = BTreeMap::new();
        let mut walks: BTreeSet<(u32, u32)> = BTreeSet::new();
        let mut drops: BTreeMap<(u32, u32), f32> = BTreeMap::new();
        let built = self.region(p.cell).ok().map(|region| {
            let spacing = region.spacing();
            let mut held: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
            for id in region.places() {
                let place = region.place(id);
                if place.clear && room_of.contains_key(&place.cell.0) {
                    held.entry(place.cell.0).or_default().push(id);
                }
            }
            for (cell, ids) in &held {
                #[allow(clippy::cast_precision_loss)] // a count of places
                let n = ids.len() as f32;
                let points: Vec<Vec3> = ids.iter().map(|i| region.node_point(*i)).collect();
                let mid = Vec3::new(
                    points.iter().map(|q| q.x).sum::<f32>() / n,
                    points.iter().map(|q| q.y).sum::<f32>() / n,
                    points.iter().map(|q| q.z).sum::<f32>() / n,
                );
                let nearest = ids
                    .iter()
                    .zip(&points)
                    .min_by(|a, b| dist(*a.1, mid).total_cmp(&dist(*b.1, mid)))
                    .map(|(i, _)| *i);
                if let Some(i) = nearest {
                    let mut at = region.position(i);
                    at.cell = CellId(*cell);
                    middles.insert(*cell, at);
                }
                sizes.insert(*cell, n * spacing * spacing);
                for i in ids {
                    for j in region.neighbours(*i) {
                        let other = region.place(j).cell.0;
                        if other != *cell && room_of.contains_key(&other) {
                            walks.insert((*cell.min(&other), *cell.max(&other)));
                        }
                    }
                }
            }
            for (stand, lands) in region.drops_by_place() {
                let from = region.place(stand).cell.0;
                for land in lands {
                    let to = region.place(land).cell.0;
                    if from == to || !room_of.contains_key(&from) || !room_of.contains_key(&to) {
                        continue;
                    }
                    let height = region.node_point(stand).z - region.node_point(land).z;
                    let e = drops.entry((from, to)).or_insert(height);
                    *e = e.min(height);
                }
            }
        });
        let rooms = cells
            .iter()
            .map(|c| Room {
                id: room_of[c],
                cells: vec![CellId(*c)],
                middle: middles.get(c).copied(),
                size: sizes.get(c).copied().unwrap_or(0.0),
            })
            .collect();
        let mut ways = Vec::new();
        for ((a, b), (at, width)) in portals {
            let place = Position::new(CellId(a), dereth_primitives::Frame::new(at, Quat::IDENTITY));
            let door = self
                .obstacles
                .values()
                .filter(|o| matches!(o.kind, ObstacleKind::Door(_)))
                .find(|o| global_distance(&o.position, &place) <= DOOR_IN_WAY)
                .map(|o| o.id);
            let mut way = Way {
                a: room_of[&a],
                b: b.map(|b| room_of[&b]),
                at: place,
                width,
                door,
                drop: None,
                one_way: false,
                blocked: false,
            };
            if let (Some(b), Some(())) = (b, built) {
                if !walks.contains(&(a, b)) {
                    // Down from one into the other, the room above first; neither, nothing goes
                    // through.
                    match (drops.get(&(a, b)), drops.get(&(b, a))) {
                        (Some(h), _) => {
                            way.drop = Some(*h);
                            way.one_way = true;
                        }
                        (None, Some(h)) => {
                            way.a = room_of[&b];
                            way.b = Some(room_of[&a]);
                            way.drop = Some(*h);
                            way.one_way = true;
                        }
                        (None, None) => way.blocked = true,
                    }
                }
            }
            ways.push(way);
        }
        Some(Rooms { kind, rooms, ways })
    }

    /// The dungeon region built round `p`, if one is.
    fn dungeon_at(&self, p: &Position) -> Option<&Region> {
        let found = self
            .regions
            .iter()
            .find(|r| r.window.is_none() && r.covers(p));
        if let Some(r) = found {
            self.region_touched(r.serial);
        }
        found
    }

    /// The labels of the stretches of floor of a dungeon region, worked out once.
    // ORDER-OK: looked up by place.
    fn sets_of(&self, region: &Region) -> Arc<HashMap<u32, u32>> {
        let mut sets = self.sets.borrow_mut();
        // A region built again is a new serial; the old ones' labels go with them.
        sets.retain(|serial, _| self.regions.iter().any(|r| r.serial == *serial));
        Arc::clone(
            sets.entry(region.serial)
                .or_insert_with(|| Arc::new(region.components().0)),
        )
    }

    /// Where a body standing at `p` can walk to, finer than [`Self::realm`] where the dungeon's
    /// places are built: the stretch of floor of its part that a walk joins. `None` outdoors, or
    /// where no dungeon region is built round `p`.
    #[must_use]
    pub fn walk_set(&self, p: &Position) -> Option<crate::journey::Realm> {
        let crate::journey::Realm::Part(part) = self.realm(p)? else {
            return None;
        };
        let region = self.dungeon_at(p)?;
        let place = region.nearest_place(p, 2.0)?;
        let set = *self.sets_of(region).get(&place)?;
        Some(crate::journey::Realm::Set { part, set })
    }

    /// The drops off the ledges of the dungeon region built round `p`, falls of at most
    /// `highest` metres: for each two stretches of floor one leads down between, the lowest.
    #[must_use]
    pub fn drops(&self, p: &Position, highest: f32) -> Vec<crate::journey::DropLink> {
        let Some(region) = self.dungeon_at(p) else {
            return Vec::new();
        };
        let sets = self.sets_of(region);
        let mut lowest: BTreeMap<(u32, u32), (f32, u32, u32)> = BTreeMap::new();
        for (stand, lands) in region.drops_by_place() {
            let Some(&from) = sets.get(&stand) else {
                continue;
            };
            for land in lands {
                let Some(&to) = sets.get(&land) else { continue };
                let height = region.node_point(stand).z - region.node_point(land).z;
                if from == to || height > highest {
                    continue;
                }
                let e = lowest.entry((from, to)).or_insert((f32::MAX, stand, land));
                if height < e.0 {
                    *e = (height, stand, land);
                }
            }
        }
        let mut out: Vec<crate::journey::DropLink> = lowest
            .into_values()
            .map(|(height, stand, land)| crate::journey::DropLink {
                stand: region.position(stand),
                land: region.position(land),
                height,
            })
            .collect();
        out.sort_by(|a, b| a.height.total_cmp(&b.height));
        out
    }

    /// The landblocks a walk from landblock `from` to landblock `to` crosses, both included: the
    /// cheapest chain over the land, round landblocks that are all water and dearer through
    /// steep ones. `None` when the land does not join them.
    #[must_use]
    pub fn corridor(&self, from: (i32, i32), to: (i32, i32)) -> Option<Vec<(i32, i32)>> {
        use std::collections::BinaryHeap;
        let passable = |b: (i32, i32)| -> Option<f32> {
            let id = dereth_primitives::LandblockId(
                u16::try_from((b.0 << 8) | b.1)
                    .ok()
                    .filter(|_| (0..=0xFE).contains(&b.0) && (0..=0xFE).contains(&b.1))?,
            );
            let land = self.source.landblock(id)?;
            if land.water_type == dereth_physics::land::WaterType::EntirelyWater {
                return None;
            }
            #[allow(clippy::cast_precision_loss)]
            let steep = land
                .polygons
                .iter()
                .filter(|p| p.plane.normal.z < FLOOR_Z)
                .count() as f32
                / land.polygons.len().max(1) as f32;
            Some(1.0 + 4.0 * steep)
        };
        #[derive(PartialEq)]
        struct Open(f32, (i32, i32));
        impl Eq for Open {}
        impl PartialOrd for Open {
            fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(o))
            }
        }
        impl Ord for Open {
            fn cmp(&self, o: &Self) -> std::cmp::Ordering {
                o.0.total_cmp(&self.0)
            }
        }
        let h = |b: (i32, i32)| {
            #[allow(clippy::cast_precision_loss)]
            let (dx, dy) = ((b.0 - to.0) as f32, (b.1 - to.1) as f32);
            (dx * dx + dy * dy).sqrt()
        };
        // ORDER-OK: the search's bookkeeping, looked up by landblock; never walked.
        let mut cost: HashMap<(i32, i32), f32> = HashMap::from([(from, 0.0)]);
        // ORDER-OK: see `cost`.
        let mut came: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
        let mut open = BinaryHeap::from([Open(h(from), from)]);
        // ORDER-OK: see `cost`.
        let mut seen = std::collections::HashSet::new();
        while let Some(Open(_, b)) = open.pop() {
            if !seen.insert(b) {
                continue;
            }
            if b == to {
                let mut chain = vec![to];
                let mut at = to;
                while let Some(&p) = came.get(&at) {
                    chain.push(p);
                    at = p;
                }
                chain.reverse();
                return Some(chain);
            }
            for (dx, dy) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (1, -1),
                (-1, 1),
                (-1, -1),
            ] {
                let n = (b.0 + dx, b.1 + dy);
                let Some(c) = passable(n) else { continue };
                let step = if dx != 0 && dy != 0 { 1.414 * c } else { c };
                let g = cost[&b] + step;
                if cost.get(&n).is_none_or(|&old| g < old) {
                    cost.insert(n, g);
                    came.insert(n, b);
                    open.push(Open(g + h(n), n));
                }
            }
        }
        None
    }

    /// Plan as far toward `to` as one region reaches: the whole way when both ends fit one window,
    /// else along the corridor of landblocks to the farthest place a window round `from` holds.
    /// The `bool` says whether the route ends at the goal; walk it and plan again from where it
    /// ends.
    ///
    /// # Errors
    /// [`NoPath`] says why there is none.
    pub fn plan_toward(
        &mut self,
        from: &Position,
        to: &Position,
    ) -> Result<(NavPath, bool), NoPath> {
        self.toward(from, to, None)
    }

    /// [`Self::plan_toward`] for something to be reached rather than stood on: the last window's
    /// route ends as [`Self::plan_near`] ends it, within `reach` of `to`.
    ///
    /// # Errors
    /// [`NoPath`] says why there is none.
    pub fn approach(
        &mut self,
        from: &Position,
        to: &Position,
        reach: f32,
    ) -> Result<(NavPath, bool), NoPath> {
        self.toward(from, to, Some(reach))
    }

    fn toward(
        &mut self,
        from: &Position,
        to: &Position,
        reach: Option<f32>,
    ) -> Result<(NavPath, bool), NoPath> {
        self.run_route(match reach {
            Some(r) => Task::approach(*from, *to, r, None),
            None => Task::route(*from, *to, None),
        })
    }

    /// Forget every region in a landblock: its cells were released or changed.
    pub fn forget_landblock(&mut self, landblock: u16) {
        let (x, y) = block_xy(u32::from(landblock));
        self.tiles.remove(&(x, y));
        self.tile_order.retain(|&b| b != (x, y));
        self.regions.retain(|r| {
            if let Some(b) = r.blocks.as_ref() {
                return !b.contains(&(x, y));
            }
            let inside = r.window().map_or(r.origin == (x, y), |(x0, y0, x1, y1)| {
                (x0..=x1).contains(&x) && (y0..=y1).contains(&y)
            });
            !inside
        });
    }

    /// Take out the places just ahead of a body that stopped at `at` on its way to `toward`, as
    /// far round as the body is wide: walking through there failed, whatever the floor and the
    /// walls said. Routes planned from then on go another way. Answers how many places went out.
    pub fn block_ahead(&mut self, at: &Position, toward: &Position) -> usize {
        let Ok(ri) = self.region_index(at, at) else {
            return 0;
        };
        let radius = self.config.agent.radius;
        let stop = forward_of(at, toward, 0.4);
        let region = &mut self.regions[ri];
        let p = region.to_region(&stop);
        region.repair_around(p, radius)
    }

    /// Put back every place [`Self::block_ahead`] took out: with them out, no route remains.
    pub fn unblock(&mut self) -> usize {
        self.regions.iter_mut().map(Region::restore_repaired).sum()
    }

    /// Add or replace an object in the way.
    pub fn set_obstacle(&mut self, o: Obstacle) {
        self.obstacles.insert(o.id.0, o);
    }

    /// Take an object away.
    pub fn remove_obstacle(&mut self, id: ObjectId) {
        self.obstacles.remove(&id.0);
    }

    /// The cells a house's barrier keeps the body out of, replacing the last set: the route keeps
    /// the body's width and the margin clear of a fenced land cell's edges, and ends in no fenced
    /// cell, land or interior (a house's rooms open only onto its own land cell).
    ///
    /// The landblocks whose land a barrier that came or went reaches are built again when next
    /// wanted, with the barriers in them.
    pub fn set_fenced_cells(&mut self, cells: impl IntoIterator<Item = CellId>) {
        let fenced: BTreeSet<u32> = cells.into_iter().map(|c| c.0).collect();
        let changed: Vec<u32> = fenced
            .symmetric_difference(&self.fenced)
            .copied()
            .filter(|c| (1..=0x40).contains(&(c & 0xFFFF)))
            .collect();
        self.fenced = fenced;
        let mut blocks = BTreeSet::new();
        for cell in changed {
            let (bx, by) = block_xy(cell >> 16);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if reaches(cell, (dx, dy)) {
                        blocks.insert((bx + dx, by + dy));
                    }
                }
            }
        }
        for b in blocks {
            self.forget_tile(b);
        }
    }

    /// Record a door's state, if the door is known.
    pub fn set_door_state(&mut self, id: ObjectId, state: DoorState) {
        if let Some(o) = self.obstacles.get_mut(&id.0) {
            o.kind = ObstacleKind::Door(state);
        }
    }

    pub(crate) fn steps(&self) -> Steps {
        Steps {
            max_rise: self.config.max_rise,
            max_drop: self.config.max_drop,
        }
    }

    /// The places each object stands on, with what passing it costs.
    // ORDER-OK: looked up by place; walked only into a set.
    pub(crate) fn gates(&self, region: &Region) -> (HashMap<u32, Gate>, Vec<ObjectId>) {
        // ORDER-OK: obstacles come in id order, so of two on one place the same one wins.
        let mut gates = HashMap::new();
        let mut ids = Vec::new();
        let agent = &self.config.agent;
        let clear = agent.radius + self.config.margin;
        let heights = agent.test_heights(self.config.step_allowance);
        let s = region.spacing;
        for o in self.obstacles.values() {
            if !region.covers(&o.position) {
                continue;
            }
            let gate = match o.kind {
                ObstacleKind::Door(DoorState::Open) => continue,
                ObstacleKind::Solid
                | ObstacleKind::Door(DoorState::Locked)
                | ObstacleKind::Portal => Gate::Blocked,
                ObstacleKind::Creature => Gate::Penalty(self.config.creature_cost),
                ObstacleKind::Door(DoorState::Closed | DoorState::Unknown) => {
                    let idx = u16::try_from(ids.len()).unwrap_or(u16::MAX);
                    ids.push(o.id);
                    Gate::Door(idx, self.config.door_cost)
                }
            };
            let mut frame = o.position.frame;
            frame.origin = region.to_region(&o.position);
            let mut shapes: Vec<Shape> = object_shapes(&o.setup, &frame, o.scale, FLOOR_Z, |_| {});
            let clear = if o.kind == ObstacleKind::Portal {
                if shapes.is_empty() {
                    shapes.push(Shape::Sphere {
                        center: Vec3::new(
                            frame.origin.x,
                            frame.origin.y,
                            frame.origin.z + PORTAL_BODY,
                        ),
                        radius: PORTAL_BODY,
                    });
                }
                clear + PORTAL_CLEARANCE
            } else {
                clear
            };
            for shape in &shapes {
                let (min, max) = shape.bounds();
                let x0 = floor_to_i32((min.x - clear) / s);
                let x1 = floor_to_i32((max.x + clear) / s) + 1;
                let y0 = floor_to_i32((min.y - clear) / s);
                let y1 = floor_to_i32((max.y + clear) / s) + 1;
                for ix in x0..=x1 {
                    for iy in y0..=y1 {
                        for i in region.column(ix, iy) {
                            let p = region.node_point(i);
                            let hits = heights.iter().any(|h| {
                                shape.dist_sq(Vec3::new(p.x, p.y, p.z + h)) < clear * clear
                            });
                            if hits && gates.get(&i).is_none_or(|g| *g != Gate::Blocked) {
                                gates.insert(i, gate);
                            }
                        }
                    }
                }
            }
        }
        (gates, ids)
    }

    /// Whether place `i` of `region` stands in a fenced cell: no route ends there.
    pub(crate) fn fenced_place(&self, region: &Region, i: u32) -> bool {
        !self.fenced.is_empty() && self.fenced.contains(&region.position(i).cell.0)
    }

    /// Plan a route from `from` to `to`: inside one dungeon, or outdoors across a window of
    /// landblocks and into and out of the buildings in it.
    ///
    /// # Errors
    /// [`NoPath`] says why there is none.
    pub fn plan(&mut self, from: &Position, to: &Position) -> Result<NavPath, NoPath> {
        self.run_route(Task::exact(*from, *to, Want::Route))
            .map(|(p, _)| p)
    }

    /// Plan a route from `from` to `to`, or, where the body cannot stand at `to` or walk there
    /// (a shopkeeper behind a counter, someone in a booth with a window to the street), to the
    /// place nearest it that the body can walk to, within `reach` across and a body's height up
    /// or down. The route's [`NavPath::goal_offset`] says how far short it ends.
    ///
    /// # Errors
    /// [`NoPath`] says why there is none: [`NoPath::NoStandingPlace`] for the goal when no place
    /// within `reach` is clear, [`NoPath::Unreachable`] when none of them is walked to.
    pub fn plan_near(
        &mut self,
        from: &Position,
        to: &Position,
        reach: f32,
    ) -> Result<NavPath, NoPath> {
        self.run_route(Task::exact(*from, *to, Want::Approach(reach)))
            .map(|(p, _)| p)
    }

    /// Plan a route and walk it with `check`, the body's own movement. A leg the body cannot
    /// walk straight is walked through the places the search went through instead; where even
    /// that fails, the places around where the body stopped are taken out and the route is
    /// planned again, up to `attempts` times.
    ///
    /// # Errors
    /// [`NoPath`] when no route remains; the report says what was tried.
    pub fn plan_checked(
        &mut self,
        from: &Position,
        to: &Position,
        check: &mut dyn SegmentCheck,
        attempts: usize,
    ) -> (Result<NavPath, NoPath>, CheckReport) {
        let mut report = CheckReport::default();
        for _ in 0..attempts.max(1) {
            report.plans += 1;
            let mut path = match self.plan(from, to) {
                Ok(p) => p,
                Err(e) => return (Err(e), report),
            };
            match walk_path(&mut path, check, &mut report) {
                Ok(()) => {
                    report.walked = true;
                    return (Ok(path), report);
                }
                Err(stopped) => {
                    let Ok(ri) = self.region_index(from, to) else {
                        return (Err(NoPath::Unreachable), report);
                    };
                    let radius = self.config.agent.radius;
                    let region = &mut self.regions[ri];
                    let at = region.to_region(&stopped);
                    report.repaired_places += region.repair_around(at, radius);
                }
            }
        }
        (Err(NoPath::Unreachable), report)
    }
}

/// Walk every leg; a failed leg is walked again through its places. `Err` carries the place
/// past which the body could not go.
fn walk_path(
    path: &mut NavPath,
    check: &mut dyn SegmentCheck,
    report: &mut CheckReport,
) -> Result<(), Position> {
    let Some(first) = path.waypoints.first().map(|w| w.position) else {
        return Ok(());
    };
    if !check.place(&first) {
        return Err(first);
    }
    let mut i = 0;
    while i + 1 < path.waypoints.len() {
        let target = path.waypoints[i + 1].position;
        let out = check.walk(&target);
        report.legs += 1;
        report.distance += out.distance;
        report.seconds += out.seconds;
        if out.reached {
            i += 1;
            continue;
        }
        report.failed_legs += 1;
        if path.legs[i].len() < 2 {
            // Already one place apart: there is nothing finer to walk.
            return Err(toward(&out.at, &target, 0.4));
        }
        // Walk the leg again through its places, from where it started.
        report.refined_legs += 1;
        if !check.place(&path.waypoints[i].position) {
            return Err(path.waypoints[i].position);
        }
        path.densify_leg(i);
    }
    Ok(())
}

/// The position `d` across from `a` toward `b`, at `a`'s height, in `a`'s cell.
fn forward_of(a: &Position, b: &Position, d: f32) -> Position {
    let (ga, gb) = (global(a), global(b));
    let (dx, dy) = (gb.x - ga.x, gb.y - ga.y);
    let l = (dx * dx + dy * dy).sqrt();
    let mut out = *a;
    if l > 1e-4 {
        out.frame.origin.x += dx * d / l;
        out.frame.origin.y += dy * d / l;
    }
    out
}

/// The position `d` along the line from `a` to `b` (in `a`'s cell), or `b` if it is nearer.
fn toward(a: &Position, b: &Position, d: f32) -> Position {
    let (ga, gb) = (global(a), global(b));
    let l = dist(ga, gb);
    if l <= d || l <= 0.0 {
        return *b;
    }
    let v = sub(gb, ga);
    let mut out = *a;
    out.frame.origin = Vec3::new(
        a.frame.origin.x + v.x * d / l,
        a.frame.origin.y + v.y * d / l,
        a.frame.origin.z + v.z * d / l,
    );
    out
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_path(
    region: &Region,
    from: &Position,
    to: &Position,
    chain: &[u32],
    kept: &[u32],
    gates: &Gates,
    door_ids: &[ObjectId],
    steps: Steps,
) -> NavPath {
    let gate = |p: u32| gates.of(p);
    let mut waypoints = Vec::with_capacity(kept.len() + 1);
    let mut legs: Vec<Vec<Position>> = Vec::with_capacity(kept.len());
    let start = region.position(kept[0]);
    let mut from_body = *from;
    from_body.frame.rotation = Quat::IDENTITY;
    let start_apart = global_distance(from, &start) > region.spacing;
    waypoints.push(Waypoint {
        position: if start_apart { from_body } else { start },
        action: None,
    });
    if start_apart {
        waypoints.push(Waypoint {
            position: start,
            action: None,
        });
        legs.push(vec![start]);
    }
    let mut c = 0;
    for &k in &kept[1..] {
        let mut leg = Vec::new();
        while c + 1 < chain.len() {
            c += 1;
            leg.push(region.position(chain[c]));
            if chain[c] == k {
                break;
            }
        }
        // A waypoint followed by a door place: open the door here.
        if let (Gate::Free, Gate::Door(d, _)) = (gate(*chain_before(chain, c, &leg)), gate(k)) {
            if let Some(last) = waypoints.last_mut() {
                last.action = door_ids
                    .get(usize::from(d))
                    .map(|id| WaypointAction::OpenDoor(*id));
            }
        }
        waypoints.push(Waypoint {
            position: region.position(k),
            action: None,
        });
        legs.push(leg);
    }
    let goal_offset = waypoints
        .last()
        .map_or(0.0, |w| global_distance(&w.position, to));
    // How far each corner may be cut across: none at a door, nor through one.
    let points: Vec<Vec3> = waypoints
        .iter()
        .map(|w| region.to_region(&w.position))
        .collect();
    let mut cuts = vec![0.0; waypoints.len()];
    for i in 1..waypoints.len().saturating_sub(1) {
        if waypoints[i].action.is_none() {
            cuts[i] = region.corner_cut(points[i - 1], points[i], points[i + 1], steps, gates);
        }
    }
    NavPath {
        waypoints,
        legs,
        goal_offset,
        cuts,
    }
}

/// The place the chain stood on just before the leg that ends at index `c`.
fn chain_before<'a>(chain: &'a [u32], c: usize, leg: &[Position]) -> &'a u32 {
    let back = leg.len();
    &chain[c.saturating_sub(back)]
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (checks the approach and a dungeon's parts over made-up dungeon rooms).
    use super::*;
    use crate::journey::{plan_journey, JourneyConfig, Leg, Realm};
    use crate::path::End;
    use crate::portals::{EdgeSource, PortalEdge};
    use dereth_physics::source::{CellPortal, EnvCellGeometry};
    use dereth_physics::Polygon;
    use dereth_primitives::{DataId, Frame};

    /// Rooms, their floors and walls.
    struct Rooms(Vec<Arc<EnvCellGeometry>>);

    impl NavSource for Rooms {
        fn env_cell(&self, cell: CellId) -> Option<Arc<EnvCellGeometry>> {
            self.0.iter().find(|c| c.id == cell).cloned()
        }
        fn setup(&self, _id: DataId) -> Option<Arc<SetupGeometry>> {
            None
        }
    }

    const CELL: CellId = CellId(0x0001_0100);

    /// A floor from `(x0, y0)` to `(x1, y1)`.
    fn floor(x0: f32, y0: f32, x1: f32, y1: f32) -> Polygon {
        Polygon::new(vec![
            Vec3::new(x0, y0, 0.0),
            Vec3::new(x1, y0, 0.0),
            Vec3::new(x1, y1, 0.0),
            Vec3::new(x0, y1, 0.0),
        ])
    }

    /// A wall from `(x0, y0)` to `(x1, y1)`, 2.5 m high.
    fn wall(x0: f32, y0: f32, x1: f32, y1: f32) -> Polygon {
        Polygon::new(vec![
            Vec3::new(x0, y0, 0.0),
            Vec3::new(x1, y1, 0.0),
            Vec3::new(x1, y1, 2.5),
            Vec3::new(x0, y0, 2.5),
        ])
    }

    /// A room 12 m by 6 m with a booth in its corner, `x` 8 to 12 and `y` 0 to 3, walled on its two
    /// inner sides; the wall along `y` 3 runs from `x` 8 to `gap`, open from there to the room's
    /// edge.
    fn room_with_booth(gap: f32) -> NavWorld<Rooms> {
        let cell = EnvCellGeometry {
            id: CELL,
            frame: Frame::default(),
            physics_polygons: vec![
                floor(0.0, 0.0, 12.0, 6.0),
                wall(8.0, 0.0, 8.0, 3.0),
                wall(8.0, 3.0, gap, 3.0),
            ]
            .into(),
            ..EnvCellGeometry::default()
        };
        NavWorld::new(Rooms(vec![Arc::new(cell)]), NavConfig::default())
    }

    fn at(x: f32, y: f32) -> Position {
        in_cell(CELL, x, y)
    }

    fn in_cell(cell: CellId, x: f32, y: f32) -> Position {
        Position::new(cell, Frame::new(Vec3::new(x, y, 0.0), Quat::IDENTITY))
    }

    fn end(p: &NavPath) -> Vec3 {
        p.waypoints
            .last()
            .expect("a route has an end")
            .position
            .frame
            .origin
    }

    #[test]
    fn an_approach_to_a_walled_in_place_ends_at_the_nearest_place_walked_to_within_reach() {
        let mut nav = room_with_booth(12.0);
        let (from, inside) = (at(2.0, 2.0), at(10.0, 1.5));
        assert_eq!(
            nav.plan(&from, &inside),
            Err(NoPath::Unreachable),
            "premise: the booth is walled in"
        );
        let route = nav.plan_near(&from, &inside, 2.5).expect("a route near it");
        let e = end(&route);
        assert!(e.y > 3.0, "the route ends outside the booth's wall: {e:?}");
        assert!(
            (e.x - 10.0).abs() < 0.3,
            "right across the wall from it: {e:?}"
        );
        assert!(
            route.goal_offset > 2.0 && route.goal_offset <= 2.5,
            "{}",
            route.goal_offset
        );
        // With nothing outside the booth within reach, there is no route.
        assert_eq!(nav.plan_near(&from, &inside, 1.0), Err(NoPath::Unreachable));
    }

    #[test]
    fn an_approach_goes_to_the_place_itself_through_a_way_in_even_round_the_far_side() {
        // The booth opens at its far corner: the place inside is reached round the wall, a longer
        // walk than to the wall's near side.
        let mut nav = room_with_booth(10.5);
        let (from, inside) = (at(2.0, 2.0), at(9.0, 1.5));
        let route = nav.plan_near(&from, &inside, 2.5).expect("a route in");
        let e = end(&route);
        assert!(
            e.y < 3.0 && e.x > 8.0,
            "the route ends inside the booth: {e:?}"
        );
        assert!(route.goal_offset < 0.3, "{}", route.goal_offset);
        assert!(
            route
                .waypoints
                .iter()
                .any(|w| w.position.frame.origin.x > 10.5),
            "through the opening"
        );
    }

    #[test]
    fn an_approach_with_no_clear_place_within_reach_has_no_standing_place() {
        let mut nav = room_with_booth(12.0);
        let off_the_floor =
            Position::new(CELL, Frame::new(Vec3::new(30.0, 30.0, 0.0), Quat::IDENTITY));
        assert_eq!(
            nav.plan_near(&at(2.0, 2.0), &off_the_floor, 2.5),
            Err(NoPath::NoStandingPlace(End::Goal))
        );
    }

    /// A dungeon of three rooms: the first and second joined by a doorway, the third apart from
    /// both, though only a wall's width from the first.
    fn dungeon_of_two_parts() -> NavWorld<Rooms> {
        let (a, b, c) = (CELL, CellId(0x0001_0101), CellId(0x0001_0102));
        let doorway = |to: CellId| CellPortal {
            other_cell_id: to.0,
            portal: wall(12.0, 0.0, 12.0, 6.0),
            portal_side: true,
            other_portal_id: 0,
            exact_match: false,
        };
        let room = |id: CellId, floor: Polygon, portals: Vec<CellPortal>| {
            Arc::new(EnvCellGeometry {
                id,
                frame: Frame::default(),
                physics_polygons: vec![floor].into(),
                portals,
                ..EnvCellGeometry::default()
            })
        };
        NavWorld::new(
            Rooms(vec![
                room(a, floor(0.0, 0.0, 12.0, 6.0), vec![doorway(b)]),
                room(b, floor(12.0, 0.0, 24.0, 6.0), vec![doorway(a)]),
                room(c, floor(0.0, 7.0, 12.0, 13.0), Vec::new()),
            ]),
            NavConfig::default(),
        )
    }

    #[test]
    fn a_dungeon_is_as_many_realms_as_parts_its_cells_join_and_a_journey_between_them_takes_its_portal(
    ) {
        let nav = dungeon_of_two_parts();
        let (a, b, c) = (CELL, CellId(0x0001_0101), CellId(0x0001_0102));
        let realm = |p: &Position| nav.realm(p);
        assert_eq!(realm(&in_cell(a, 2.0, 2.0)), Some(Realm::Part(a)));
        assert_eq!(
            realm(&in_cell(b, 20.0, 2.0)),
            Some(Realm::Part(a)),
            "joined"
        );
        assert_eq!(realm(&in_cell(c, 2.0, 10.0)), Some(Realm::Part(c)), "apart");
        // A portal in the first room sends to the third: the journey there walks to it and takes
        // it, though the third room is only a few metres from the start as the crow flies.
        let portal = PortalEdge {
            source: EdgeSource::Learned,
            wcid: Some(1),
            name: String::from("Portal"),
            from: in_cell(b, 22.0, 3.0),
            to: Some(in_cell(c, 10.0, 10.0)),
            verified: 0,
            uses: 0,
            failures: 0,
            levels: (None, None),
            retired: None,
            requires: Vec::new(),
            shape: None,
        };
        let j = plan_journey(
            &in_cell(a, 2.0, 5.0),
            &in_cell(c, 2.0, 8.0),
            &[&portal],
            &[],
            &realm,
            &JourneyConfig::default(),
        )
        .expect("a journey");
        assert!(
            matches!(
                j.legs.as_slice(),
                [Leg::Walk { .. }, Leg::Portal { .. }, Leg::Walk { .. }]
            ),
            "{:?}",
            j.legs
        );
    }

    /// A floor from `(x0, y0)` to `(x1, y1)`, rising from `z0` along `x0` to `z1` along `x1`.
    fn slope(x0: f32, y0: f32, x1: f32, y1: f32, z0: f32, z1: f32) -> Polygon {
        Polygon::new(vec![
            Vec3::new(x0, y0, z0),
            Vec3::new(x1, y0, z1),
            Vec3::new(x1, y1, z1),
            Vec3::new(x0, y1, z0),
        ])
    }

    /// A low floor 12 m by 10 m and beside it a high one a metre up, 8 m by 6 m; with `ramp`, a
    /// ramp beside the high floor rising from the low floor's level to the high floor's.
    fn ledge(ramp: bool) -> NavWorld<Rooms> {
        let mut floors = vec![
            slope(0.0, 0.0, 12.0, 10.0, 0.0, 0.0),
            slope(12.0, 0.0, 20.0, 6.0, 1.0, 1.0),
        ];
        if ramp {
            floors.push(slope(12.0, 6.0, 20.0, 10.0, 0.0, 1.0));
        }
        let cell = EnvCellGeometry {
            id: CELL,
            frame: Frame::default(),
            physics_polygons: floors.into(),
            ..EnvCellGeometry::default()
        };
        NavWorld::new(Rooms(vec![Arc::new(cell)]), NavConfig::default())
    }

    #[test]
    fn a_ledge_higher_than_a_step_parts_the_polygons_and_the_route_climbs_the_ramp_beside_it() {
        let low = at(2.0, 5.0);
        let high = Position::new(CELL, Frame::new(Vec3::new(18.0, 3.0, 1.0), Quat::IDENTITY));
        let mut nav = ledge(false);
        assert_eq!(
            nav.plan(&low, &high),
            Err(NoPath::Unreachable),
            "no way up the ledge"
        );
        let mut nav = ledge(true);
        let route = nav.plan(&low, &high).expect("a route up the ramp");
        assert!(
            route.legs.iter().flatten().any(|p| p.frame.origin.y > 6.0),
            "by the ramp: {:?}",
            route.waypoints
        );
        let region = nav.region(CELL).expect("built");
        let steps = nav_steps();
        let (mut places, mut held) = (0, 0);
        for i in region.places().filter(|&i| region.is_clear(i)) {
            places += 1;
            let Some(p) = region.patch_of(i) else {
                continue;
            };
            held += 1;
            let (ix, iy, z) = region.column_and_z(i);
            assert_eq!(region.patch_place(p, ix, iy), Some(i));
            assert!(
                region.polys[p as usize].holds(ix, iy),
                "a polygon holds its places"
            );
            // Its neighbors in the polygon are a step from it, up or down.
            for (dx, dy) in [(1, 0), (0, 1)] {
                if let Some(j) = region.patch_place(p, ix + dx, iy + dy) {
                    let dz = region.column_and_z(j).2 - z;
                    assert!(dz.abs() <= steps, "{dz} between neighbors of a polygon");
                }
            }
        }
        assert!(
            held * 10 >= places * 9,
            "{held} of {places} places in polygons"
        );
        assert!(
            region.polys.len() * 200 <= places,
            "{} polygons for {places} places",
            region.polys.len()
        );
    }

    #[test]
    fn the_drop_between_two_floors_is_the_same_ledge_place_every_time_it_is_asked() {
        // Every place along the high floor's edge drops the same metre onto the low floor, so the
        // one drop kept between the two is a choice among equals. Each ask reads the drops into
        // tables of their own; one that walked a table in its own order would choose differently
        // from ask to ask.
        let mut nav = ledge(false);
        nav.region(CELL).expect("built");
        let low = at(2.0, 5.0);
        let first = nav.drops(&low, 5.0);
        assert_eq!(first.len(), 1, "one drop, the high floor to the low");
        for _ in 0..64 {
            assert_eq!(nav.drops(&low, 5.0), first);
        }
    }

    #[test]
    fn a_tile_wanted_again_is_kept_past_the_tiles_used_since() {
        let mut nav = ledge(true);
        for i in 0..i32::try_from(MAX_TILES).expect("small") {
            nav.remember_tile((i, 0), None);
        }
        // The first is wanted again by a window...
        assert_eq!(nav.tile_missing(&BTreeSet::from([(0, 0)])), None);
        // ...so a new tile pushes out the second instead.
        nav.remember_tile((100, 0), None);
        assert!(nav.tiles.contains_key(&(0, 0)), "the tile used again stays");
        assert!(
            !nav.tiles.contains_key(&(1, 0)),
            "the one used longest ago goes"
        );
        assert_eq!(nav.tiles.len(), MAX_TILES);
    }

    #[test]
    fn a_barrier_reaches_its_own_landblock_and_those_across_the_edges_its_cell_lies_on() {
        let mut nav = ledge(true);
        let around: Vec<(i32, i32)> = (0x0F..=0x11)
            .flat_map(|x| (0x0F..=0x11).map(move |y| (x, y)))
            .collect();
        for &b in &around {
            nav.remember_tile(b, None);
        }
        // A cell inside landblock 0x1010, and the one in its far corner.
        let (inner, corner) = (0x1010_001B, 0x1010_0040);
        nav.set_fenced_cells([CellId(inner)]);
        let held = around.iter().filter(|b| nav.tiles.contains_key(b)).count();
        assert_eq!(held, 8, "only the cell's own landblock let go of");
        assert!(!nav.tiles.contains_key(&(0x10, 0x10)));
        assert_eq!(nav.fences_for((0x10, 0x10)), vec![inner]);
        assert!(nav.fences_for((0x11, 0x10)).is_empty());

        for &b in &around {
            nav.remember_tile(b, None);
        }
        nav.set_fenced_cells([CellId(inner), CellId(corner)]);
        let gone: BTreeSet<(i32, i32)> = around
            .iter()
            .copied()
            .filter(|b| !nav.tiles.contains_key(b))
            .collect();
        assert_eq!(
            gone,
            BTreeSet::from([(0x10, 0x10), (0x11, 0x10), (0x10, 0x11), (0x11, 0x11)]),
            "the corner cell's landblock and the three across its corner"
        );
        assert_eq!(nav.fences_for((0x11, 0x11)), vec![corner]);
        assert_eq!(nav.fences_for((0x10, 0x10)), vec![inner, corner]);
        assert!(nav.fences_for((0x0F, 0x0F)).is_empty());

        // The same barriers again let go of nothing.
        for &b in &around {
            nav.remember_tile(b, None);
        }
        nav.set_fenced_cells([CellId(corner), CellId(inner)]);
        assert!(around.iter().all(|b| nav.tiles.contains_key(b)));
    }

    #[test]
    fn a_kept_region_whose_numbers_name_nothing_it_holds_reads_back_as_none() {
        let mut nav = ledge(true);
        let low = at(2.0, 5.0);
        let high = Position::new(CELL, Frame::new(Vec3::new(18.0, 3.0, 1.0), Quat::IDENTITY));
        nav.plan(&low, &high).expect("a route up the ramp");
        let config = nav.config().clone();
        let region = nav.regions.first_mut().expect("built");
        let whole = region.tile_bytes(&config);
        assert!(
            Region::from_tile_bytes(&whole, &config, &|_| None).is_some(),
            "a kept region reads back"
        );
        // One byte changed: the checksum says so.
        let mut cut = whole.clone();
        let mid = cut.len() / 2;
        cut[mid] ^= 0x5A;
        assert!(Region::from_tile_bytes(&cut, &config, &|_| None).is_none());
        // Whole and checked, but a place's polygon past the last.
        let held = region
            .nodes
            .iter()
            .position(|n| n.patch != crate::region::NO_PATCH)
            .expect("a place held");
        region.nodes[held].patch += 100_000;
        let wrong = region.tile_bytes(&config);
        assert!(
            Region::from_tile_bytes(&wrong, &config, &|_| None).is_none(),
            "a polygon number past the last reads back as none"
        );
    }

    /// The step a polygon's neighboring places may differ by.
    fn nav_steps() -> f32 {
        let c = NavConfig::default();
        c.max_rise.min(c.max_drop)
    }
}
