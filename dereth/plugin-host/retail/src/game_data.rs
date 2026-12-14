//! The game's own data for the plugins (`game.data`): a landblock's land and a dungeon or
//! building cell, answered from the installed client's data files and decoded as Dereth's own
//! client decodes them ([`dereth_client_sdk::plugins::gamedata`]).
//!
//! - **Read on a thread of its own.** A plugin's call is answered from what is already read. What
//!   is not is asked of the reader, and answers pending (`nil, "pending"`) until it is in: the
//!   client's frame never waits on the files. A call is answered only once everything it is made of is in (a landblock's land,
//!   its list of cells and the region's heights; a cell and its environment), never in part.
//! - **Read ahead.** Once a plugin has asked, the landblocks round the character and the cells of
//!   the one it stands in are read as it moves, so what a map asks of the player's surroundings is
//!   mostly in before it asks.
//! - **Kept within a bound.** What is read is kept up to [`KEPT_BYTES`], the answer longest unused
//!   let go first; the region's heights, which every landblock's answer needs, stay. At most
//!   [`WAITING`] asks wait for the reader; past that an ask is dropped, and asking again reads it.
//! - **The travel's land and tables.** The land plans are made over ([`GameData::land`]) is made
//!   by the same reader from the region it read, the first time it is asked for, and keeps its
//!   landblocks within [`LAND_BYTES`]. The landblocks the ground is read from ([`GameData::ground`],
//!   the last [`GROUND_BLOCKS`]), the spell table and the Training Academy's landblocks
//!   ([`GameData::spells`], [`GameData::academies`]) and the bodies' shapes ([`GameData::shape`])
//!   are read there too, each the first time it is asked for: the client's thread reads none.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use dereth_client_sdk::assets::tables::SpellTable;
use dereth_client_sdk::assets::world::{CellLandblock, EnvCell, LandblockInfo};
use dereth_client_sdk::assets::{decode_any_in, Decode, DecodedAsset};
use dereth_client_sdk::dat::{DbType, RetailDatStore};
use dereth_client_sdk::physics::land::LandblockCollision;
use dereth_client_sdk::physics::source::LandSource as _;
use dereth_client_sdk::physics::SetupGeometry;
use dereth_client_sdk::plugins::gamedata::{PluginGameData, Read};
use dereth_client_sdk::primitives::{DataId, LandblockId, Position};
use dereth_client_sdk::world_data::land_source::DatLandSource;

/// The bytes the answers keep at most, their records and their bookkeeping ([`RECORD_COST`],
/// [`ANSWER_COST`]); the region's record is kept besides.
pub const KEPT_BYTES: usize = 4 << 20;

/// What keeping a record costs besides its bytes: its entry, its count and its allocation's own.
pub const RECORD_COST: usize = 64;

/// What keeping an answer costs besides its records: its entry, its list of records and its place
/// in the order of use.
pub const ANSWER_COST: usize = 96;

/// The asks waiting for the reader at most; past it, the land round the character is not read
/// ahead either.
pub const WAITING: usize = 1024;

/// The bytes the travel's land keeps its landblocks within, as the land counts them
/// ([`dereth_client_sdk::world_data::land_source::block_bytes`], about 12 KB a landblock): some
/// 340 landblocks. The planner's own land, read beside this one, keeps its landblocks within the
/// same bound, let go between plans, never during one: its widest plan (a window of up to 32
/// landblocks and the ring round it) reads about 160, under half of it.
pub const LAND_BYTES: usize = 4 << 20;

/// The bytes the planner's land keeps the dungeons' and buildings' cells within, as the land
/// counts them ([`dereth_client_sdk::world_data::land_source::cell_bytes`]): a dungeon's are about
/// 2 MB, so the few round the character and the last planned in stay, and one let go is read
/// again when next planned in, the same. Kept between plans, never during one.
pub const LAND_CELL_BYTES: usize = 8 << 20;

/// The bytes the planner keeps its dungeons' regions within, as it counts them
/// ([`dereth_navigation::NavWorld::bound_regions`]): a dungeon's region is about 5 to 7 MB, so
/// the last four or five planned in stay, and one let go is built again when next planned in,
/// the same. Without a bound every dungeon ever planned in stays for the session, some 80 MB
/// after a dozen, too much beside the client in its 32-bit process.
pub const PLANNER_DUNGEON_BYTES: usize = 32 << 20;

/// The landblocks the ground is read from that are kept: the land round the character and some.
pub const GROUND_BLOCKS: usize = 16;

/// The region record, whose height table turns a landblock's height indices into metres.
const REGION: u32 = 0x1300_0000;

/// The records a plugin's answers are read from: the installed client's data files, or a test's.
pub trait Records: Send + Sync {
    /// A record of the cell file (landblocks and cells), or none.
    fn cell(&self, id: u32) -> Option<Vec<u8>>;
    /// A record of the portal file (everything else), or none.
    fn portal(&self, id: u32) -> Option<Vec<u8>>;
    /// The installed client's files themselves, which the land is read through; none for a store
    /// that is not.
    fn install(self: Arc<Self>) -> Option<Arc<RetailDatStore>> {
        None
    }
}

impl Records for RetailDatStore {
    fn install(self: Arc<Self>) -> Option<Arc<RetailDatStore>> {
        Some(self)
    }

    fn cell(&self, id: u32) -> Option<Vec<u8>> {
        self.read_cell(DataId(id)).ok()
    }

    fn portal(&self, id: u32) -> Option<Vec<u8>> {
        self.read_portal(DataId(id)).ok()
    }
}

/// The game's sounds: its wave records.
const GAME_SOUNDS: std::ops::RangeInclusive<u32> = 0x0A00_0000..=0x0AFF_FFFF;

/// Which file a record is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum File {
    Cell,
    Portal,
}

/// What the reader is asked.
#[derive(Debug, Clone, Copy)]
enum Ask {
    /// The answer for cell-file id `id`: a landblock's `0xXXYYFFFF`, or a cell.
    Answer(u32),
    /// Every cell of landblock `0xXXYY`, each an answer of its own.
    CellsOf(u16),
    /// The land, made from the region.
    Land,
    /// Landblock `0xXXYY` of the land, for the ground on it.
    Block(u16),
    /// The spell table, and the Training Academy's landblocks.
    Tables,
    /// The shape of setup (or graphics object) `0`, placed as `1`.
    Shape(u32, u32),
}

/// A record kept (none inside for one the files do not hold), with how many answers it is part
/// of.
type Record = (Option<Arc<[u8]>>, usize);

/// One answer kept whole: the records it is made of, and the use that last touched it.
#[derive(Debug)]
struct Whole {
    parts: Vec<(File, u32)>,
    used: u64,
}

/// What is read, as both threads see it.
#[derive(Debug, Default)]
struct Kept {
    /// The records read.
    records: HashMap<(File, u32), Record>,
    /// The answers whole, by the cell-file id asked.
    whole: HashMap<u32, Whole>,
    /// The answers by their last use, oldest first.
    order: BTreeMap<u64, u32>,
    /// The region record, once read (none inside where the files have none).
    region: Option<Option<Arc<[u8]>>>,
    /// The answers asked of the reader and not yet in.
    waiting: HashSet<u32>,
    /// The asks sent to the reader and not yet done.
    pending: usize,
    /// The bytes the answers keep, their bookkeeping counted.
    bytes: usize,
    /// Uses so far: what orders the answers.
    uses: u64,
    /// Whether a plugin has asked at all; nothing is read ahead before.
    asked: bool,
    /// The landblock read ahead round last.
    near: Option<u16>,
    /// The land, once made (or why there is none); whether it was asked for.
    land: Option<Result<Arc<DatLandSource>, String>>,
    land_asked: bool,
    /// The landblocks of the land read for the ground, the newest last (none inside off the
    /// land), and those asked and not yet read.
    blocks: std::collections::VecDeque<(u16, Option<Arc<LandblockCollision>>)>,
    blocks_waiting: HashSet<u16>,
    /// The spell table and the Training Academy's landblocks, once read (none inside for a table
    /// that does not read); whether they were asked for.
    spells: Option<Option<Arc<SpellTable>>>,
    academies: Option<Arc<Vec<u16>>>,
    tables_asked: bool,
    /// The bodies' shapes read, by setup and placement (none inside for one that does not read),
    /// and those asked and not yet read.
    shapes: HashMap<(u32, u32), Option<Arc<SetupGeometry>>>,
    shapes_waiting: HashSet<(u32, u32)>,
}

impl Kept {
    fn touch(&mut self, id: u32) {
        self.uses += 1;
        let now = self.uses;
        if let Some(w) = self.whole.get_mut(&id) {
            self.order.remove(&w.used);
            w.used = now;
            self.order.insert(now, id);
        }
    }

    /// Answer `id` with `parts` read: kept whole, then answers let go, longest unused first,
    /// until the bytes kept are within the bound (the new one is kept whatever its size).
    fn insert(&mut self, id: u32, parts: Vec<(File, u32, Option<Vec<u8>>)>, bound: usize) {
        self.waiting.remove(&id);
        if self.whole.contains_key(&id) {
            return;
        }
        let mut names = Vec::with_capacity(parts.len());
        for (file, rid, bytes) in parts {
            let entry = self.records.entry((file, rid)).or_insert_with(|| {
                let bytes: Option<Arc<[u8]>> = bytes.map(Arc::from);
                self.bytes += RECORD_COST + bytes.as_ref().map_or(0, |b| b.len());
                (bytes, 0)
            });
            entry.1 += 1;
            names.push((file, rid));
        }
        self.uses += 1;
        self.bytes += ANSWER_COST;
        self.order.insert(self.uses, id);
        self.whole.insert(
            id,
            Whole {
                parts: names,
                used: self.uses,
            },
        );
        while self.bytes > bound {
            let Some((&used, &old)) = self.order.iter().find(|(_, &w)| w != id) else {
                break;
            };
            self.order.remove(&used);
            let Some(gone) = self.whole.remove(&old) else {
                continue;
            };
            self.bytes -= ANSWER_COST;
            for name in gone.parts {
                if let Some(entry) = self.records.get_mut(&name) {
                    entry.1 -= 1;
                    if entry.1 == 0 {
                        let len = entry.0.as_ref().map_or(0, |b| b.len());
                        self.records.remove(&name);
                        self.bytes -= RECORD_COST + len;
                    }
                }
            }
        }
    }

    /// The record `name` as kept, if it is.
    fn record(&self, name: (File, u32)) -> Option<Option<Arc<[u8]>>> {
        self.records.get(&name).map(|(b, _)| b.clone())
    }
}

/// What the feed holds: the bytes kept, the answers and records kept, and the asks not yet done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub bytes: usize,
    pub answers: usize,
    pub records: usize,
    pub pending: usize,
}

/// The game's data for the plugin host: what is read, and the way to the reader.
#[derive(Clone)]
pub struct GameData {
    kept: Arc<Mutex<Kept>>,
    asks: Sender<Ask>,
    bound: usize,
    /// The records themselves, for the game's sounds, read at once on the asking thread.
    records: Arc<dyn Records>,
}

impl std::fmt::Debug for GameData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameData")
            .field("usage", &self.usage())
            .finish_non_exhaustive()
    }
}

fn locked(kept: &Mutex<Kept>) -> MutexGuard<'_, Kept> {
    kept.lock().unwrap_or_else(PoisonError::into_inner)
}

impl GameData {
    /// The game's data read from `records` on a thread of its own, kept up to [`KEPT_BYTES`].
    ///
    /// # Errors
    /// There was no thread to read on.
    pub fn start(records: Arc<dyn Records>) -> Result<Self, String> {
        Self::start_kept(records, KEPT_BYTES)
    }

    /// [`Self::start`], kept up to `bound` bytes.
    ///
    /// # Errors
    /// There was no thread to read on.
    pub fn start_kept(records: Arc<dyn Records>, bound: usize) -> Result<Self, String> {
        // The region's read is the reader's first work.
        let kept = Arc::new(Mutex::new(Kept {
            pending: 1,
            ..Kept::default()
        }));
        let (asks, taken) = channel();
        let theirs = Arc::clone(&kept);
        let ours = Arc::clone(&records);
        std::thread::Builder::new()
            .name("dereth-retail-game-data".to_owned())
            .spawn(move || read(&records, &theirs, &taken, bound))
            .map_err(|e| format!("no thread to read the game's data: {e}"))?;
        Ok(Self {
            kept,
            asks,
            bound,
            records: ours,
        })
    }

    /// What the feed holds now.
    #[must_use]
    pub fn usage(&self) -> Usage {
        let k = locked(&self.kept);
        Usage {
            bytes: k.bytes
                + k.region
                    .as_ref()
                    .and_then(Option::as_ref)
                    .map_or(0, |r| r.len()),
            answers: k.whole.len(),
            records: k.records.len(),
            pending: k.pending,
        }
    }

    /// The bytes kept at most.
    #[must_use]
    pub fn bound(&self) -> usize {
        self.bound
    }

    fn send(&self, k: &mut Kept, ask: Ask) {
        if self.asks.send(ask).is_ok() {
            k.pending += 1;
        }
    }

    /// Ask the reader for answer `id`, unless it is in, already asked, or too many wait.
    fn ask(&self, k: &mut Kept, id: u32) {
        if k.whole.contains_key(&id) || k.waiting.contains(&id) || k.waiting.len() >= WAITING {
            return;
        }
        k.waiting.insert(id);
        self.send(k, Ask::Answer(id));
    }

    /// The character is in cell `cell`: once a plugin has asked, the landblock it stands in and
    /// the cells in it, then the eight round it, are read ahead when it comes to a new one.
    pub fn near(&self, cell: u32) {
        let mut k = locked(&self.kept);
        let lb = u16::try_from(cell >> 16).unwrap_or_default();
        if !k.asked || k.near == Some(lb) || k.pending >= WAITING {
            return;
        }
        k.near = Some(lb);
        let land = |x: i32, y: i32| -> Option<u32> {
            let x = u32::try_from(x).ok().filter(|&x| x <= 0xFF)?;
            let y = u32::try_from(y).ok().filter(|&y| y <= 0xFF)?;
            Some((((x << 8) | y) << 16) | 0xFFFF)
        };
        let (x, y) = (i32::from(lb >> 8), i32::from(lb & 0xFF));
        if let Some(id) = land(x, y) {
            self.ask(&mut k, id);
        }
        self.send(&mut k, Ask::CellsOf(lb));
        for (dx, dy) in [
            (-1, -1),
            (-1, 0),
            (-1, 1),
            (0, -1),
            (0, 1),
            (1, -1),
            (1, 0),
            (1, 1),
        ] {
            if let Some(id) = land(x + dx, y + dy) {
                self.ask(&mut k, id);
            }
        }
    }
}

impl GameData {
    /// The land plans are made over, once the reader has made it, or why there is none; none
    /// while it is being made. The first call asks for it.
    pub fn land(&self) -> Option<Result<Arc<DatLandSource>, String>> {
        let mut k = locked(&self.kept);
        if !k.land_asked {
            k.land_asked = true;
            self.send(&mut k, Ask::Land);
        }
        k.land.clone()
    }

    /// The height of the land's own ground under `p` outdoors ([`crate::travel::ground_on`]),
    /// once the reader has read its landblock; none indoors, off the land, or before. The client's
    /// thread never reads a landblock for it: one not yet read is asked of the reader.
    pub fn ground(&self, p: &Position) -> Option<f32> {
        let id = crate::travel::ground_block(p)?;
        self.land()?.ok()?;
        let block = {
            let mut k = locked(&self.kept);
            match k.blocks.iter().find(|(b, _)| *b == id) {
                Some((_, block)) => block.clone()?,
                None => {
                    if k.blocks_waiting.len() < WAITING && k.blocks_waiting.insert(id) {
                        self.send(&mut k, Ask::Block(id));
                    }
                    return None;
                }
            }
        };
        crate::travel::ground_on(&block, p)
    }

    /// The landblocks the ground is read from, kept: at most [`GROUND_BLOCKS`].
    #[must_use]
    pub fn ground_blocks(&self) -> usize {
        locked(&self.kept).blocks.len()
    }

    /// Ask for the spell table and the Training Academy's landblocks, once.
    fn tables(&self, k: &mut Kept) {
        if !k.tables_asked {
            k.tables_asked = true;
            self.send(k, Ask::Tables);
        }
    }

    /// The spell table, once read (none inside where it does not read); none while it is being
    /// read. The first call asks for it.
    pub fn spells(&self) -> Option<Option<Arc<SpellTable>>> {
        let mut k = locked(&self.kept);
        self.tables(&mut k);
        k.spells.clone()
    }

    /// The Training Academy's landblocks, once read; none while they are being read. The first
    /// call asks for them.
    pub fn academies(&self) -> Option<Arc<Vec<u16>>> {
        let mut k = locked(&self.kept);
        self.tables(&mut k);
        k.academies.clone()
    }

    /// The shape of setup (or graphics object) `id` placed as `placement`, once read (none inside
    /// where it does not read); none while it is being read. A shape not yet read is asked of
    /// the reader.
    pub fn shape(&self, id: u32, placement: u32) -> Option<Option<Arc<SetupGeometry>>> {
        let mut k = locked(&self.kept);
        if let Some(hit) = k.shapes.get(&(id, placement)) {
            return Some(hit.clone());
        }
        if k.shapes_waiting.len() < WAITING && k.shapes_waiting.insert((id, placement)) {
            self.send(&mut k, Ask::Shape(id, placement));
        }
        None
    }

    /// The bodies' shapes read.
    #[must_use]
    pub fn shapes(&self) -> usize {
        locked(&self.kept).shapes.len()
    }
}

impl PluginGameData for GameData {
    fn read_cell(&self, id: u32) -> Option<Vec<u8>> {
        match self.cell_now(id, 0.0) {
            Read::Bytes(b) => Some(b),
            Read::Absent | Read::Pending => None,
        }
    }

    /// A record of the portal file as kept; one of the game's sounds (a wave, a megabyte at
    /// most, which the plugin host keeps once decoded) is read at once, as the client reads its
    /// own when it loads a sound.
    fn read_portal(&self, id: u32) -> Option<Vec<u8>> {
        if GAME_SOUNDS.contains(&id) {
            return self.records.portal(id);
        }
        match self.portal_now(id, 0.0) {
            Read::Bytes(b) => Some(b),
            Read::Absent | Read::Pending => None,
        }
    }

    /// The record as kept; one not read yet is asked of the reader and is pending until it is
    /// in. Absent only where the files hold no such record.
    fn cell_now(&self, id: u32, _now: f64) -> Read {
        let mut k = locked(&self.kept);
        k.asked = true;
        if k.whole.contains_key(&id) {
            k.touch(id);
        } else if !k.records.contains_key(&(File::Cell, id)) {
            self.ask(&mut k, id);
            return Read::Pending;
        }
        kept_read(k.record((File::Cell, id)))
    }

    /// The region once read, and an environment a kept cell is made of (read with the cell, never
    /// alone); pending before.
    fn portal_now(&self, id: u32, _now: f64) -> Read {
        let k = locked(&self.kept);
        if id == REGION {
            return kept_read(k.region.clone());
        }
        kept_read(k.record((File::Portal, id)))
    }
}

/// A record as kept: its bytes, absent where the files have none, pending where it is not in.
fn kept_read(kept: Option<Option<Arc<[u8]>>>) -> Read {
    match kept {
        Some(Some(b)) => Read::Bytes(b.to_vec()),
        Some(None) => Read::Absent,
        None => Read::Pending,
    }
}

/// The records answer `id` is made of, read from `records`: a landblock's land and, where it has
/// them, its objects and cells; a cell and its environment, unless `kept` holds it already.
fn parts_of(
    records: &dyn Records,
    kept: &Mutex<Kept>,
    id: u32,
) -> Vec<(File, u32, Option<Vec<u8>>)> {
    let bytes = records.cell(id);
    let mut parts = Vec::with_capacity(2);
    if let Some(b) = &bytes {
        if id & 0xFFFF == 0xFFFF {
            let land = CellLandblock::decode_payload(DataId(id), b).ok();
            if land.is_some_and(|l| l.lbi_exists != 0) {
                parts.push((File::Cell, id - 1, records.cell(id - 1)));
            }
        } else if let Ok(c) = EnvCell::decode_payload(DataId(id), b) {
            let env = c.environment.0;
            let have = locked(kept).records.contains_key(&(File::Portal, env));
            parts.push((
                File::Portal,
                env,
                if have { None } else { records.portal(env) },
            ));
        }
    }
    parts.insert(0, (File::Cell, id, bytes));
    parts
}

/// The reader: the region first, then each ask in turn, the files read without the lock held.
fn read(records: &Arc<dyn Records>, kept: &Mutex<Kept>, asks: &Receiver<Ask>, bound: usize) {
    let region = records.portal(REGION).map(Arc::from);
    {
        let mut k = locked(kept);
        k.region = Some(region);
        k.pending -= 1;
    }
    while let Ok(ask) = asks.recv() {
        // A record that fails its decoder answers nil, as one the files do not hold; the reader
        // goes on.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            answer(records, kept, ask, bound);
        }));
        let mut k = locked(kept);
        match ask {
            Ask::Answer(id) if !k.whole.contains_key(&id) => {
                k.insert(id, vec![(File::Cell, id, None)], bound);
            }
            Ask::Land if k.land.is_none() => {
                k.land = Some(Err("making the land met a fault".to_owned()));
            }
            Ask::Block(id) => {
                k.blocks_waiting.remove(&id);
            }
            Ask::Tables => {
                k.spells.get_or_insert(None);
                k.academies.get_or_insert_with(Arc::default);
            }
            Ask::Shape(id, placement) => {
                k.shapes_waiting.remove(&(id, placement));
                k.shapes.entry((id, placement)).or_insert(None);
            }
            _ => {}
        }
        k.pending -= 1;
    }
}

/// The reader's work on `ask`.
fn answer(records: &Arc<dyn Records>, kept: &Mutex<Kept>, ask: Ask, bound: usize) {
    let records_ref: &dyn Records = records.as_ref();
    match ask {
        Ask::Land => {
            let land = make_land(records, kept);
            if let Ok(land) = &land {
                land.bound_blocks(LAND_BYTES);
                // The planner reads the land beside this one, within this bound on its cells.
                land.bound_cells(LAND_CELL_BYTES);
            }
            locked(kept).land = Some(land);
        }
        Ask::Block(id) => {
            let land = locked(kept).land.clone().and_then(Result::ok);
            if let Some(land) = land {
                // Kept here, so the ground on it is read from memory whatever the land lets go.
                let block = land.landblock(LandblockId(id));
                let mut k = locked(kept);
                k.blocks.retain(|(b, _)| *b != id);
                k.blocks.push_back((id, block));
                while k.blocks.len() > GROUND_BLOCKS {
                    k.blocks.pop_front();
                }
            }
        }
        Ask::Tables => {
            let install = Arc::clone(records).install();
            let spells = install
                .as_deref()
                .and_then(dereth_client_sdk::runtime::travel::feed::spell_table);
            let academies = install
                .as_deref()
                .map(dereth_client_sdk::runtime::travel::feed::academy_blocks)
                .unwrap_or_default();
            let mut k = locked(kept);
            k.spells = Some(spells);
            k.academies = Some(Arc::new(academies));
        }
        Ask::Shape(id, placement) => {
            let shape = Arc::clone(records)
                .install()
                .and_then(|store| shape_of(&store, id, placement));
            locked(kept).shapes.insert((id, placement), shape);
        }
        Ask::Answer(id) => {
            let parts = parts_of(records_ref, kept, id);
            locked(kept).insert(id, parts, bound);
        }
        Ask::CellsOf(lb) => {
            let info_id = (u32::from(lb) << 16) | 0xFFFE;
            let info = locked(kept)
                .record((File::Cell, info_id))
                .flatten()
                .map(|b| b.to_vec())
                .or_else(|| records_ref.cell(info_id));
            let cells = info
                .and_then(|b| LandblockInfo::decode_payload(DataId(info_id), &b).ok())
                .map_or(0, |i| i.num_cells);
            for n in 0..cells {
                let id = (u32::from(lb) << 16) | (0x0100 + n);
                if locked(kept).whole.contains_key(&id) {
                    continue;
                }
                let parts = parts_of(records_ref, kept, id);
                locked(kept).insert(id, parts, bound);
            }
        }
    }
}

/// The shape of setup `id` in `placement` from `store`, with its parts, as Dereth's own client
/// builds a body; a graphics object alone is one part, with no spheres and its own tree.
fn shape_of(store: &RetailDatStore, id: u32, placement: u32) -> Option<Arc<SetupGeometry>> {
    use dereth_client_sdk::assets::Setup;
    use dereth_client_sdk::world_data::setup::{
        setup_geometry_with_parts_at, simple_setup_geometry, SetupPartStats,
    };
    let did = DataId(id);
    let mut stats = SetupPartStats::default();
    match id >> 24 {
        0x02 => store
            .read_typed(DbType::Setup, did)
            .ok()
            .and_then(|b| Setup::decode_payload_in(store.era_of(did), did, &b).ok())
            .map(|s| {
                Arc::new(setup_geometry_with_parts_at(
                    store, &s, placement, &mut stats,
                ))
            }),
        0x01 => simple_setup_geometry(store, did, &mut stats).map(Arc::new),
        _ => None,
    }
}

/// The land, made from the region the reader read and the installed client's files, as the
/// travel's own planner reads it.
fn make_land(records: &Arc<dyn Records>, kept: &Mutex<Kept>) -> Result<Arc<DatLandSource>, String> {
    let install = Arc::clone(records)
        .install()
        .ok_or("the data files are not the installed client's")?;
    let bytes = locked(kept)
        .region
        .clone()
        .flatten()
        .ok_or("the data files hold no region")?;
    let id = DataId(REGION);
    let region = match decode_any_in(install.era_of(id), DbType::Region, id, &bytes)
        .map_err(|e| format!("the region does not read: {e}"))?
    {
        DecodedAsset::Region(r) => r,
        other => return Err(format!("the region read as {other:?}")),
    };
    DatLandSource::new(install, &region)
        .map(Arc::new)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    //! The feed over a store of the test's own: its reads counted with the thread each was made
    //! on, and any record held at its read until the test lets it go.

    use std::collections::HashSet;
    use std::sync::{Arc, Condvar, Mutex};
    use std::thread::ThreadId;

    use super::{GameData, PluginGameData, Read, Records, Usage, ANSWER_COST, RECORD_COST};

    /// A landblock's land record, `id` its `0xXXYYFFFF`, saying whether it has objects and cells.
    fn land(id: u32, with_objects: bool) -> Vec<u8> {
        let mut b = Vec::with_capacity(252);
        b.extend_from_slice(&id.to_le_bytes());
        b.extend_from_slice(&u32::from(with_objects).to_le_bytes());
        b.resize(252, 0);
        b
    }

    /// A store of records for the feed: each landblock's land (with objects and cells), its objects
    /// record of `info_bytes`, and the region; every read counted, with the thread it was made on. A
    /// read of a gated record waits until the test opens the gate.
    struct Store {
        info_bytes: usize,
        reads: Mutex<Vec<(u32, ThreadId)>>,
        gated: Mutex<HashSet<u32>>,
        opened: Condvar,
    }

    impl Store {
        fn new(info_bytes: usize) -> Arc<Self> {
            Arc::new(Self {
                info_bytes,
                reads: Mutex::new(Vec::new()),
                gated: Mutex::new(HashSet::new()),
                opened: Condvar::new(),
            })
        }

        fn gate(&self, id: u32) {
            self.gated.lock().unwrap().insert(id);
        }

        fn open(&self, id: u32) {
            self.gated.lock().unwrap().remove(&id);
            self.opened.notify_all();
        }

        fn read(&self, id: u32) {
            self.reads
                .lock()
                .unwrap()
                .push((id, std::thread::current().id()));
            let mut gated = self.gated.lock().unwrap();
            while gated.contains(&id) {
                gated = self.opened.wait(gated).unwrap();
            }
        }

        fn reads_of(&self, id: u32) -> usize {
            self.reads
                .lock()
                .unwrap()
                .iter()
                .filter(|(r, _)| *r == id)
                .count()
        }
    }

    impl Records for Store {
        fn cell(&self, id: u32) -> Option<Vec<u8>> {
            self.read(id);
            match id & 0xFFFF {
                0xFFFF => Some(land(id, true)),
                0xFFFE => Some(vec![0; self.info_bytes]),
                _ => None,
            }
        }

        fn portal(&self, id: u32) -> Option<Vec<u8>> {
            self.read(id);
            None
        }

        fn install(self: Arc<Self>) -> Option<Arc<super::RetailDatStore>> {
            self.read(INSTALL);
            None
        }
    }

    /// What the reads record for the reader taking the installed client's files to make the land.
    const INSTALL: u32 = u32::MAX;

    /// Until the reader has done every ask: counted work, never time.
    fn settled(data: &GameData) -> Usage {
        loop {
            let u = data.usage();
            if u.pending == 0 {
                return u;
            }
            std::thread::yield_now();
        }
    }

    const HOLTBURG: u32 = 0xA9B4_FFFF;

    /// A plugin's call is answered from what the reader already holds: the first call of a landblock
    /// answers pending and asks the reader, whose reads are all on its own thread, never the
    /// caller's; a landblock is answered only once its objects record is in as well, never in part;
    /// once in, the call is answered at once and nothing is read again; a record the files do not
    /// hold is pending until read, then absent.
    /// Behaviour: plugins.retail.the-plugins-read-the-games-data-from-the-installed-clients-files
    #[test]
    fn a_plugins_call_is_answered_off_its_thread_and_never_in_part() {
        let fake = Store::new(64);
        let data = GameData::start(fake.clone()).expect("the reader");
        settled(&data);
        // The objects record waits at its read: the land is read, the answer is not yet whole.
        fake.gate(HOLTBURG - 1);
        assert_eq!(
            data.cell_now(HOLTBURG, 0.0),
            Read::Pending,
            "nothing is read yet"
        );
        while fake.reads_of(HOLTBURG - 1) == 0 {
            std::thread::yield_now();
        }
        assert_eq!(fake.reads_of(HOLTBURG), 1);
        assert_eq!(
            data.cell_now(HOLTBURG, 0.0),
            Read::Pending,
            "the land alone is not an answer"
        );
        assert_eq!(data.cell_now(HOLTBURG - 1, 0.0), Read::Pending);
        fake.open(HOLTBURG - 1);
        settled(&data);
        assert_eq!(
            data.cell_now(HOLTBURG, 0.0),
            Read::Bytes(land(HOLTBURG, true))
        );
        assert_eq!(data.read_cell(HOLTBURG - 1), Some(vec![0; 64]));
        // A cell the files do not hold: pending, then absent.
        assert_eq!(data.cell_now(0xA9B4_0100, 0.0), Read::Pending);
        settled(&data);
        assert_eq!(data.cell_now(0xA9B4_0100, 0.0), Read::Absent);
        // Asked again and again: read once.
        for _ in 0..10 {
            assert!(data.read_cell(HOLTBURG).is_some());
        }
        assert_eq!(fake.reads_of(HOLTBURG), 1);
        let me = std::thread::current().id();
        assert!(
            fake.reads.lock().unwrap().iter().all(|(_, t)| *t != me),
            "every read is the reader's"
        );
    }

    /// What is read is kept within the feed's bound, the answer longest unused let go first: a
    /// landblock asked again and again stays while the ones asked once go, and one let go is read
    /// again when asked.
    /// Behaviour: plugins.retail.the-plugins-read-the-games-data-from-the-installed-clients-files
    #[test]
    fn what_is_kept_stays_within_its_bound_the_longest_unused_going_first() {
        // Each landblock's answer: its land (252 bytes) and its objects (1000), with their keeping;
        // twenty fit.
        let each = 252 + 1000 + 2 * RECORD_COST + ANSWER_COST;
        let bound = 20 * each;
        let fake = Store::new(1000);
        let data = GameData::start_kept(fake.clone(), bound).expect("the reader");
        settled(&data);
        let id = |n: u32| ((n << 8) << 16) | 0xFFFF;
        for n in 0..100 {
            let _ = data.read_cell(id(n));
            settled(&data);
            // The first landblock is used each time another comes.
            let _ = data.read_cell(id(0));
            let u = data.usage();
            assert!(u.bytes <= bound, "{u:?}");
        }
        let u = settled(&data);
        assert_eq!(u.answers, 20, "{u:?}");
        assert_eq!(u.records, 40, "{u:?}");
        assert_eq!(u.bytes, 20 * each, "{u:?}");
        assert!(data.read_cell(id(0)).is_some(), "the one used stays");
        assert!(data.read_cell(id(99)).is_some(), "the newest stays");
        assert_eq!(data.read_cell(id(1)), None, "the longest unused went");
        settled(&data);
        assert!(data.read_cell(id(1)).is_some(), "and is read again");
        assert_eq!(fake.reads_of(id(1)), 2);
        assert_eq!(fake.reads_of(id(0)), 1);
    }

    /// Nothing is read ahead before a plugin asks. Once one has, the landblock the character stands
    /// in and the eight round it are read as it comes to them, each once.
    /// Behaviour: plugins.retail.the-plugins-read-the-games-data-from-the-installed-clients-files
    #[test]
    fn the_land_round_the_character_is_read_ahead_once_a_plugin_has_asked() {
        let fake = Store::new(16);
        let data = GameData::start(fake.clone()).expect("the reader");
        settled(&data);
        let before = fake.reads.lock().unwrap().len();
        data.near(0xA9B4_0019);
        let u = settled(&data);
        assert_eq!(
            fake.reads.lock().unwrap().len(),
            before,
            "nothing asked yet"
        );
        assert_eq!(u.answers, 0);
        // A plugin asks of somewhere else; the character's surroundings follow.
        let _ = data.read_cell(0x0101_FFFF);
        data.near(0xA9B4_0019);
        data.near(0xA9B4_0020);
        let u = settled(&data);
        assert_eq!(u.answers, 10, "{u:?}");
        for (x, y) in [(0xA8, 0xB3), (0xA9, 0xB4), (0xAA, 0xB5), (0xA9, 0xB3)] {
            let id = (((x << 8) | y) << 16) | 0xFFFF;
            assert!(data.read_cell(id).is_some(), "{id:08X}");
            assert_eq!(fake.reads_of(id), 1, "{id:08X}");
        }
        // A step into the next landblock reads three more.
        data.near(0xAAB4_0001);
        assert_eq!(settled(&data).answers, 13);
    }

    /// The travel's land is made on the reader, never the caller's thread: asked, it is none while
    /// it is being made, then made (or why not: a store that is not the installed client's has no
    /// land); the ground is not read from a land there is not.
    /// Behaviour: plugins.retail.a-plugins-plans-routes-and-journeys-are-carried-out-in-the-retail-client
    #[test]
    fn the_travels_land_is_made_on_the_reader_and_none_while_it_is() {
        let fake = Store::new(16);
        let data = GameData::start(fake.clone()).expect("the reader");
        settled(&data);
        fake.gate(INSTALL);
        assert!(data.land().is_none(), "being made");
        while fake.reads_of(INSTALL) == 0 {
            std::thread::yield_now();
        }
        assert!(data.land().is_none(), "still being made");
        fake.open(INSTALL);
        settled(&data);
        assert!(
            matches!(data.land(), Some(Err(e)) if e.contains("not the installed client's")),
            "{:?}",
            data.land()
        );
        assert_eq!(fake.reads_of(INSTALL), 1, "made once");
        let at = dereth_client_sdk::primitives::Position::new(
            dereth_client_sdk::primitives::CellId(0xA9B4_0019),
            dereth_client_sdk::primitives::Frame::default(),
        );
        assert_eq!(data.ground(&at), None);
        assert_eq!(
            settled(&data).pending,
            0,
            "no landblock asked of a land there is not"
        );
        let me = std::thread::current().id();
        assert!(fake.reads.lock().unwrap().iter().all(|(_, t)| *t != me));
    }
}
