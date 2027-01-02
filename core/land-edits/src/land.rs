//! The packs' edits of the land made into records: the terrain, the statics, the buildings and the
//! rooms of every landblock they touch, over the files they lie over.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use dereth_assets::world::{CellLandblock, LandblockInfo, ObjectEntry};
use dereth_assets::{AssetError, Decode, Region};
use dereth_pack::conflict::{self, Claim, Item, Override, Settled};
use dereth_pack::error::{Error, Loc};
use dereth_pack::{Dialect, Lock};
use dereth_primitives::land_grid::LandGrid;
use dereth_primitives::{DataId, EraId, Frame, Quat, Vec3};

use crate::drops;
use crate::era::files_of;
use crate::grid::{self, ground, quat_of};
use crate::named::{Located, RecordRef};
use crate::rows::{
    AddBuilding, AddDungeon, CellRef, Height, LandblockEdits, MoveBuilding, MoveStatic, Place,
    RemoveCell, ReplaceCell, Rotation, SceneryEdits, Which,
};
use crate::symbol::{instance_landblock, Kind};
use crate::vertices::{check_vertices, copies, gather_vertices};
use crate::{cells, scenery};

/// The version a new record is stamped with, as a patched record is marked.
pub const NEW_RECORD_VERSION: u16 = 3;

/// The region record, whose height table turns a vertex's index into meters.
pub const REGION: DataId = DataId(0x1300_0000);

/// The files the land is laid over, as a world has them under its packs.
pub trait Below {
    /// Whose layout the records have.
    fn era(&self) -> EraId;
    /// Record `id` of the cell file, with its version.
    fn cell(&self, id: u32) -> Option<(Vec<u8>, u16)>;
    /// Record `id` of the portal file, with its version.
    fn portal(&self, id: u32) -> Option<(Vec<u8>, u16)>;
    /// The environment `id` as the world has it, one the packs bring among them.
    fn piece(&self, id: u32) -> Option<Vec<u8>> {
        self.portal(id).map(|(bytes, _)| bytes)
    }
    /// Record `id` of the player's own cell file, with nothing over it: what a building is copied
    /// from when its row says `from = "files"`.
    fn players_cell(&self, id: u32) -> Option<Vec<u8>> {
        self.cell(id).map(|(bytes, _)| bytes)
    }
    /// The region of the player's own files, with nothing over it.
    fn players_region(&self) -> Option<Region> {
        let (bytes, _) = self.portal(REGION.raw())?;
        decode(self, REGION, &bytes).ok()
    }
    /// Whether the cell file has the record `id`.
    fn has_cell(&self, id: u32) -> bool {
        self.cell(id).is_some()
    }
}

/// The record `id`, whose bytes are `bytes`, in the layout of the files below.
fn decode<T: Decode>(
    below: &(impl Below + ?Sized),
    id: DataId,
    bytes: &[u8],
) -> Result<T, AssetError> {
    T::decode_payload_for(below.era(), id, bytes)
}

/// What one pack changes of the land.
#[derive(Clone, Copy, Debug)]
pub struct PackEdits<'a> {
    pub name: &'a str,
    /// One for each landblock it has a file of.
    pub landblocks: &'a [LandblockEdits],
    /// One for each tile of the scenery layer it has a file of.
    pub scenery: &'a [SceneryEdits],
}

/// The land as the packs make it: the records, where each thing in them is from, and the ids the
/// new cells and spawns have.
#[derive(Clone, Debug)]
pub struct Land<D: Dialect> {
    /// The records of the cell file, by id.
    pub cell: BTreeMap<u32, Staged>,
    /// The records of the portal file, by id: the tiles of the scenery layer.
    pub portal: BTreeMap<u32, Staged>,
    /// For each landblock whose statics the packs change, where each static of its record came
    /// from, in the record's order.
    pub statics: BTreeMap<u16, Vec<StaticOrigin>>,
    /// For each landblock with new cells, the cell each new cell's symbol was given.
    pub cells: BTreeMap<u16, BTreeMap<String, u16>>,
    /// For each landblock with dropped buildings, the cell each of their rooms was given, by the
    /// room's name ([`drops::room_name`]).
    pub rooms: BTreeMap<u16, BTreeMap<String, u16>>,
    /// For each landblock with dropped buildings, each one's name and its place in the statics
    /// record's building list (a set's buildings each).
    pub dropped: BTreeMap<u16, Vec<(String, usize)>>,
    /// For each landblock whose drops are houses, the id its cells and its restriction table
    /// were given for each house's spawn, by the spawn's symbol.
    pub houses: BTreeMap<u16, BTreeMap<String, u32>>,
    /// The ids of the world's symbols.
    pub lock: Lock<D>,
    /// Whether the lockfile says all there is to say: a row that needs an id it doesn't have is
    /// refused, where otherwise it gets one.
    pub given: bool,
    /// The symbols numbered, in the order they were.
    pub numbered: Vec<(Kind, String, u32)>,
    /// One line for each landblock edited.
    pub summary: Vec<String>,
    /// Nonblocking changes that need review.
    pub warnings: BTreeMap<u16, Vec<String>>,
    /// For each indoor cell whose statics the packs move, remove or add, where each static of
    /// its record came from: its place among the cell's statics before those edits, or for one a
    /// pack adds, [`ADDED`] and its place among the cell's added statics.
    pub cell_statics: BTreeMap<u32, Vec<usize>>,
    /// For each such cell, the statics the packs add to it, in order: each by its pack and its
    /// place among its file's `add-cell-static` rows.
    pub cell_static_adds: BTreeMap<u32, Vec<(usize, usize)>>,
    /// Which pack wins where two disagree, as the world says.
    pub overrides: Vec<Override>,
    /// The conflicts found and the overrides taken, by the part of the world they are in.
    pub settled: BTreeMap<Part, Settled>,
    /// The world's land grid.
    pub grid: LandGrid,
}

impl<D: Dialect<Kind = Kind>> Land<D> {
    /// The land no pack has changed yet, with the ids `lock` has.
    #[must_use]
    pub fn new(lock: Lock<D>, overrides: Vec<Override>) -> Self {
        Self {
            cell: BTreeMap::new(),
            portal: BTreeMap::new(),
            statics: BTreeMap::new(),
            cells: BTreeMap::new(),
            rooms: BTreeMap::new(),
            dropped: BTreeMap::new(),
            houses: BTreeMap::new(),
            lock,
            given: false,
            numbered: Vec::new(),
            summary: Vec::new(),
            warnings: BTreeMap::new(),
            cell_statics: BTreeMap::new(),
            cell_static_adds: BTreeMap::new(),
            overrides,
            settled: BTreeMap::new(),
            grid: LandGrid::default(),
        }
    }

    /// Give each cell and spawn of `wanted` the lockfile doesn't hold its id, in their order.
    ///
    /// # Errors
    /// A landblock with no id left.
    fn number(
        &mut self,
        wanted: &BTreeSet<(Kind, String)>,
        below: &dyn Below,
    ) -> Result<(), Error> {
        // Nothing stays numbered when one can't be.
        let mut lock = self.lock.clone();
        let mut numbered = Vec::new();
        for (kind, symbol) in wanted {
            if lock.get(*kind, symbol).is_some() {
                continue;
            }
            let id = match kind {
                Kind::Cell => cell_number(&lock, symbol, &|id| below.has_cell(id))?,
                Kind::Guid => spawn_number(&lock, symbol)?,
                _ => return Err(Error::Refused(format!("{symbol} is no cell and no spawn"))),
            };
            lock.insert(*kind, symbol, id);
            numbered.push((*kind, symbol.clone(), id));
        }
        self.lock = lock;
        self.numbered.extend(numbered);
        Ok(())
    }

    /// That the lockfile has an id for each of `wanted`, which the row at `at` needs, when it is to
    /// have them all.
    fn has_ids(
        &self,
        at: &Loc,
        wanted: impl IntoIterator<Item = (Kind, String)>,
    ) -> Result<(), Error> {
        let mut wanted = wanted.into_iter().filter(|_| self.given);
        match wanted.find(|(kind, symbol)| self.lock.get(*kind, symbol).is_none()) {
            None => Ok(()),
            Some((kind, symbol)) => Err(Error::source(
                at,
                format!("{kind} {symbol} has no id in world.lock"),
            )),
        }
    }
}

/// The id of a new cell called `symbol`: `0xXXYYnnnn` in its landblock, the next after the cells
/// the files hold there (`has`) and every cell number the lockfile holds there: a number is never
/// handed to another cell.
///
/// # Errors
/// A symbol that names no landblock, and a landblock with no number left.
pub fn cell_number<D: Dialect<Kind = Kind>>(
    lock: &Lock<D>,
    symbol: &str,
    has: &dyn Fn(u32) -> bool,
) -> Result<u32, Error> {
    let lb = landblock_of_symbol(symbol)?;
    let first = u32::from(lb) << 16;
    // After the cells the files hold there, which can be more than the statics record counts.
    let mut after_base = u32::from(cells::FIRST_CELL);
    while after_base < 0xFFFE && has(first | after_base) {
        after_base += 1;
    }
    let after_held = lock
        .of(Kind::Cell)
        .filter(|(_, id)| id >> 16 == u32::from(lb))
        .map(|(_, id)| (id & 0xFFFF) + 1)
        .max()
        .unwrap_or(0);
    let n = after_base.max(after_held);
    if n >= 0xFFFE {
        return Err(Error::Refused(format!(
            "no cell number is left in landblock {lb:04X}"
        )));
    }
    Ok(first | n)
}

/// The id of a new spawn called `symbol`: `0x7XXYYnnn` in its landblock, from `nnn = 0xFFF` down,
/// that the lockfile does not hold.
///
/// # Errors
/// A symbol that names no landblock, and a landblock with no id left.
pub fn spawn_number<D: Dialect<Kind = Kind>>(lock: &Lock<D>, symbol: &str) -> Result<u32, Error> {
    let lb = landblock_of_symbol(symbol)?;
    let prefix = 0x7000_0000 | (u32::from(lb) << 12);
    let held: BTreeSet<u32> = lock.of(Kind::Guid).map(|(_, id)| id).collect();
    let mut low = 0xFFFu32;
    while held.contains(&(prefix | low)) {
        low = low.checked_sub(1).ok_or_else(|| {
            Error::Refused(format!("no instance id is left in landblock {lb:04X}"))
        })?;
    }
    Ok(prefix | low)
}

fn landblock_of_symbol(symbol: &str) -> Result<u16, Error> {
    (instance_landblock(symbol).ok().flatten())
        .ok_or_else(|| Error::Refused(format!("{symbol} names no landblock")))
}

/// Make the land of `packs`, in the order they load, over `below`, into `land`. A record that comes
/// out as it is there is left to the files below. What packs set differently and the world doesn't
/// settle is in [`Land::settled`], the last of them standing.
///
/// # Errors
/// A row that can't be done: of a landblock, a static, a building or a cell that isn't there, in a
/// place it can't be, or without an id ([`Land::given`]).
pub fn compile<D: Dialect<Kind = Kind>>(
    packs: &[PackEdits<'_>],
    below: &dyn Below,
    land: &mut Land<D>,
) -> Result<(), Error> {
    if let Some((bytes, _)) = below.portal(REGION.raw()) {
        let region: Region = decode(below, REGION, &bytes)
            .map_err(|e| Error::Dat(format!("the region record: {e}")))?;
        land.grid = region.land_defs.land_grid();
    }
    check_vertices(packs, &land.grid)?;
    for e in packs.iter().flat_map(|p| p.landblocks) {
        for c in &e.cells {
            let cell = cell_symbol(&c.item.name, e.landblock);
            land.has_ids(&c.at, [(Kind::Cell, cell)])?;
        }
    }
    land.number(&cell_symbols(packs, None), below)?;
    edit_landblocks(packs, below, land, None)?;
    scenery::edit_scenery(packs, below, land, None)?;
    let same = |held: Option<(Vec<u8>, u16)>, s: &Staged| held.is_some_and(|(b, _)| b == *s.bytes);
    land.cell.retain(|id, s| !same(below.cell(*id), s));
    land.portal.retain(|id, s| !same(below.portal(*id), s));
    flag_statics(land, below, None)
}

/// One record of the overlay: its bytes and its version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    pub bytes: Arc<[u8]>,
    pub version: u16,
}

/// Where one static of a compiled statics record came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StaticOrigin {
    /// The base's own, by its place in the base record (moved or not).
    Base(usize),
    /// A pack's `[[static]]`: the pack, by its place in the world's list, its symbol when it has
    /// one, and its place among the landblock file's statics.
    Pack {
        pack: usize,
        name: Option<String>,
        entry: usize,
    },
}

/// The mark of a cell's static a pack adds, in [`Land::cell_statics`].
pub const ADDED: usize = 1 << 30;

/// A part of a world a compile settles conflicts in, so that compiling a part again replaces
/// its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// The new and replaced records.
    Records,
    /// The terrain vertices, over the whole world.
    Vertices,
    /// One landblock's statics, buildings and reshaped cells.
    Statics(u16),
    /// The statics standing in one landblock's indoor cells.
    CellStatics(u16),
    /// The server SQL.
    Sql,
    /// The game's tables the packs change field by field.
    Tables,
    /// The points of the world's scenery layer.
    Scenery,
}

/// What a pack does to one of a landblock's own cells: reshapes it, or takes it away.
#[derive(Clone, Copy, Debug)]
enum CellChange<'a> {
    Reshape(&'a Located<ReplaceCell>),
    Take(&'a Located<RemoveCell>),
}

fn frame_at(place: Place, rotation: Quat, ground_z: &dyn Fn(f32, f32) -> f32) -> Frame {
    let z = match place.z {
        Height::At(z) => z,
        Height::Ground => ground_z(place.x, place.y),
    };
    Frame::new(Vec3::new(place.x, place.y, z), rotation)
}

/// One landblock's static edits from every pack, in load order, with each pack's place.
struct BlockEdits<'a> {
    files: Vec<(usize, &'a LandblockEdits)>,
}

/// One pack static placed in a landblock: its symbol, where it is written, its pack and place
/// among the file's statics, and what it places.
struct Added {
    name: Option<String>,
    pack: usize,
    entry: usize,
    object: ObjectEntry,
}

/// The statics standing in landblock `lb`'s indoor cells, as `edits` move and remove them: each
/// by its place among its cell's statics as the cell's source holds them. A later file's move of
/// one stands over an earlier's.
fn cell_statics<D: Dialect<Kind = Kind>>(
    packs: &[PackEdits<'_>],
    lb: u16,
    edits: &BlockEdits<'_>,
    below: &dyn Below,
    c: &mut Land<D>,
) -> Result<(), Error> {
    type Moves = BTreeMap<usize, (Loc, Option<[f32; 3]>, Option<Rotation>)>;
    type Removes = BTreeMap<usize, (Loc, Option<DataId>)>;
    // Each static's sources, by its cell and place: a move or a removal.
    type Change = (
        Claim,
        Loc,
        Option<(Option<[f32; 3]>, Option<Rotation>)>,
        Option<DataId>,
    );
    let number = |r: &CellRef, at: &Loc| -> Result<u16, Error> {
        match r {
            CellRef::Number(n) => Ok(*n),
            CellRef::Symbol(s) => c
                .lock
                .get(Kind::Cell, &cell_symbol(s, lb))
                .and_then(|id| u16::try_from(id & 0xFFFF).ok())
                .ok_or_else(|| {
                    Error::source(at, format!("no pack places cell {s} in landblock {lb:04X}"))
                }),
        }
    };
    let mut changes: BTreeMap<(u16, usize), Vec<Change>> = BTreeMap::new();
    for (pi, e) in &edits.files {
        let pack = packs[*pi].name;
        for m in &e.cell_moves {
            let n = number(&m.item.cell, &m.at)?;
            let mut says = Vec::new();
            if let Some(a) = m.item.at {
                says.push(format!("moves it to ({}, {}, {})", a[0], a[1], a[2]));
            }
            if let Some(r) = m.item.rotation {
                says.push(format!("turns it {}", turn_text(r)));
            }
            changes.entry((n, m.item.index)).or_default().push((
                Claim::new(
                    pack,
                    &m.at,
                    says.join(" and "),
                    format!("{:?} {:?}", m.item.at, m.item.rotation),
                ),
                m.at.clone(),
                Some((m.item.at, m.item.rotation)),
                None,
            ));
        }
        for r in &e.cell_removes {
            let n = number(&r.item.cell, &r.at)?;
            changes.entry((n, r.item.index)).or_default().push((
                Claim::new(pack, &r.at, "removes it", "removed"),
                r.at.clone(),
                None,
                r.item.model,
            ));
        }
    }
    // The statics the packs add to cells not their own, in pack and file order.
    type Adds = Vec<(Loc, usize, usize, ObjectEntry)>;
    let mut adds: BTreeMap<u16, Adds> = BTreeMap::new();
    for (pi, e) in &edits.files {
        for (row, a) in e.cell_adds.iter().enumerate() {
            let n = number(&a.item.cell, &a.at)?;
            adds.entry(n).or_default().push((
                a.at.clone(),
                *pi,
                row,
                ObjectEntry {
                    id: a.item.model,
                    frame: Frame::new(
                        Vec3::new(a.item.at[0], a.item.at[1], a.item.at[2]),
                        quat_of(a.item.rotation),
                    ),
                },
            ));
        }
    }
    let mut settled = Settled::default();
    let mut by_cell: BTreeMap<u16, (Moves, Removes)> = BTreeMap::new();
    for ((n, i), list) in changes {
        let claims: Vec<Claim> = list.iter().map(|x| x.0.clone()).collect();
        let item = Item::new(format!("cell-static {lb:04X} {n:04X} {i}")).in_landblock(lb);
        let w = conflict::settle(&c.overrides, &item, &claims, &mut settled);
        let (_, at, moved, model) = list[w].clone();
        let entry = by_cell.entry(n).or_default();
        match moved {
            Some((to, turn)) => {
                entry.0.insert(i, (at, to, turn));
            }
            None => {
                entry.1.insert(i, (at, model));
            }
        }
    }
    if settled != Settled::default() {
        c.settled.insert(Part::CellStatics(lb), settled);
    }
    let changed: BTreeSet<u16> = by_cell.keys().chain(adds.keys()).copied().collect();
    for n in changed {
        let (moves, removes) = by_cell.remove(&n).unwrap_or_default();
        let added = adds.remove(&n).unwrap_or_default();
        let id = (u32::from(lb) << 16) | u32::from(n);
        let first = moves
            .values()
            .map(|m| m.0.clone())
            .chain(removes.values().map(|r| r.0.clone()))
            .chain(added.iter().map(|a| a.0.clone()))
            .next()
            .unwrap_or_else(|| Loc::new(Path::new(""), 0));
        let held = c
            .cell
            .get(&id)
            .map(|s| (s.bytes.to_vec(), s.version))
            .or_else(|| below.cell(id));
        let Some((bytes, version)) = held else {
            return Err(Error::source(
                &first,
                format!("landblock {lb:04X} has no cell {n:04X}"),
            ));
        };
        let mut cell = decode::<dereth_assets::world::EnvCell>(below, DataId(id), &bytes)
            .map_err(|e| Error::Dat(format!("{id:#010X}: {e}")))?;
        let len = cell.static_objects.len();
        let no_static = |at: &Loc, i: usize| {
            Error::source(
                at,
                format!("cell {n:04X} of landblock {lb:04X} has {len} statics; there is no {i}"),
            )
        };
        for (i, (at, ..)) in &moves {
            if *i >= len {
                return Err(no_static(at, *i));
            }
        }
        for (i, (at, model)) in &removes {
            let Some(o) = cell.static_objects.get(*i) else {
                return Err(no_static(at, *i));
            };
            if let Some(m) = model {
                if *m != o.id {
                    return Err(Error::source(
                        at,
                        format!(
                            "static {i} of cell {n:04X} of landblock {lb:04X} is {:#010X}, not {:#010X}",
                            o.id.raw(),
                            m.raw()
                        ),
                    ));
                }
            }
        }
        let mut objects = Vec::with_capacity(len);
        let mut origins = Vec::with_capacity(len);
        for (i, o) in cell.static_objects.iter().enumerate() {
            if removes.contains_key(&i) {
                continue;
            }
            let mut o = *o;
            if let Some((_, at, rotation)) = moves.get(&i) {
                let origin = at.map_or(o.frame.origin, |p| Vec3::new(p[0], p[1], p[2]));
                let turn = rotation.map_or(o.frame.rotation, quat_of);
                o.frame = Frame::new(origin, turn);
            }
            objects.push(o);
            origins.push(i);
        }
        let mut placed = Vec::with_capacity(added.len());
        for (k, (_, pack, row, o)) in added.into_iter().enumerate() {
            objects.push(o);
            origins.push(ADDED | k);
            placed.push((pack, row));
        }
        if !placed.is_empty() {
            c.cell_static_adds.insert(id, placed);
        }
        cell.static_objects = objects;
        if cell.static_objects.is_empty() {
            cell.flags &= !2;
        } else {
            cell.flags |= 2;
        }
        c.cell.insert(
            id,
            Staged {
                bytes: written(id, below, cell.encode_for(below.era()))?.into(),
                version,
            },
        );
        c.cell_statics.insert(id, origins);
        c.summary.push(format!(
            "{lb:04X}: cell {n:04X}: {} static(s) moved, {} removed",
            moves.len(),
            removes.len()
        ));
    }
    Ok(())
}

/// A static's frame after `m` moves or turns it from `from`.
fn moved(from: Frame, m: &MoveStatic, ground_z: &dyn Fn(f32, f32) -> f32) -> Frame {
    let place = m.at.unwrap_or(Place {
        x: from.origin.x,
        y: from.origin.y,
        z: Height::At(from.origin.z),
    });
    let rot = m.rotation.map_or(from.rotation, quat_of);
    frame_at(place, rot, ground_z)
}

/// A place as the report says it.
fn place_text(p: Place) -> String {
    match p.z {
        Height::At(z) => format!("({}, {}, {z})", p.x, p.y),
        Height::Ground => format!("({}, {}, on the ground)", p.x, p.y),
    }
}

/// A turn as the report says it.
fn turn_text(r: Rotation) -> String {
    match r {
        Rotation::Heading(h) => format!("to heading {h}"),
        Rotation::Quat(q) => format!("to rotation {q:?}"),
    }
}

/// What a static's move sets, as the report says it.
fn move_says(m: &MoveStatic) -> String {
    match (m.at, m.rotation) {
        (Some(p), Some(r)) => format!(
            "moves it to {} and turns it {}",
            place_text(p),
            turn_text(r)
        ),
        (Some(p), None) => format!("moves it to {}", place_text(p)),
        (None, Some(r)) => format!("turns it {}", turn_text(r)),
        (None, None) => "leaves it where it is".into(),
    }
}

/// What a building's move sets, as the report says it.
fn building_says(m: &MoveBuilding) -> String {
    let to =
        m.at.map(|a| format!("moves it to ({}, {}, {})", a[0], a[1], a[2]));
    let turn = m.rotation.map(|r| format!("turns it {}", turn_text(r)));
    match (to, turn) {
        (Some(a), Some(b)) => format!("{a} and {b}"),
        (Some(a), None) | (None, Some(a)) => a,
        (None, None) => "leaves it where it is".into(),
    }
}

/// The buildings landblock `lb`'s files drop and the dungeons they copy, copied from their
/// templates (read under the packs, or from the player's own files for a row that says so) with
/// their rooms numbered: a room's number is the
/// lockfile's, given here the first time, and so is a house's spawn's when no SQL names it.
fn drop_buildings<D: Dialect<Kind = Kind>>(
    edits: &BlockEdits<'_>,
    lb: u16,
    below: &dyn Below,
    c: &mut Land<D>,
    region: Option<&Region>,
    ground_z: &dyn Fn(f32, f32) -> f32,
) -> Result<Vec<drops::Dropped>, Error> {
    let rows: Vec<&Located<AddBuilding>> = edits
        .files
        .iter()
        .flat_map(|(_, e)| e.drops.iter())
        .collect();
    let dungeons: Vec<&Located<AddDungeon>> = edits
        .files
        .iter()
        .flat_map(|(_, e)| e.dungeon_copies.iter())
        .collect();
    if rows.is_empty() && dungeons.is_empty() {
        return Ok(Vec::new());
    }
    let (prepared, copied) = {
        let read = |id: u32| below.cell(id).map(|(b, _)| b);
        // A row whose templates are the player's own files' reads them there, under no import,
        // their ground made with their own region.
        let files = |id: u32| below.players_cell(id);
        let own = rows
            .iter()
            .any(|r| r.item.from_files)
            .then(|| below.players_region())
            .flatten();
        (
            rows.iter()
                .map(|r| {
                    let (from, region): (&dyn Fn(u32) -> Option<Vec<u8>>, _) = if r.item.from_files
                    {
                        (&files, own.as_ref())
                    } else {
                        (&read, region)
                    };
                    drops::prepare(r, from, region, below.era())
                })
                .collect::<Result<Vec<_>, _>>()?,
            dungeons
                .iter()
                .map(|r| {
                    let from: &dyn Fn(u32) -> Option<Vec<u8>> =
                        if r.item.from_files { &files } else { &read };
                    drops::prepare_dungeon(r, from, below.era())
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
    };
    for (row, p) in rows.iter().zip(&prepared) {
        c.has_ids(&row.at, p.symbols(lb))?;
    }
    for (row, d) in dungeons.iter().zip(&copied) {
        c.has_ids(&row.at, d.symbols(lb))?;
    }
    let wanted: BTreeSet<(Kind, String)> = prepared
        .iter()
        .flat_map(|p| p.symbols(lb))
        .chain(copied.iter().flat_map(|d| d.symbols(lb)))
        .collect();
    c.number(&wanted, below)?;
    let out: Vec<drops::Dropped> = prepared
        .iter()
        .map(|p| p.copy(lb, &c.lock, ground_z))
        .chain(copied.iter().map(|d| d.copy(lb, &c.lock)))
        .collect::<Result<_, _>>()?;
    let houses: BTreeMap<String, u32> = out.iter().flat_map(|d| d.houses.clone()).collect();
    if !houses.is_empty() {
        c.houses.insert(lb, houses);
    }
    Ok(out)
}

/// Apply every pack's operations to the landblocks they touch (all of them, or those in `only`),
/// over the files below, and put the records that come out into `c`.
#[allow(clippy::too_many_lines)]
pub fn edit_landblocks<D: Dialect<Kind = Kind>>(
    packs: &[PackEdits<'_>],
    below: &dyn Below,
    c: &mut Land<D>,
    only: Option<&BTreeSet<u16>>,
) -> Result<(), Error> {
    let wanted = |lb: u16| only.is_none_or(|o| o.contains(&lb));
    let grid = c.grid;
    let (vertices, settled) = gather_vertices(packs, &c.overrides, &grid);
    c.settled.insert(Part::Vertices, settled);
    let mut blocks: BTreeMap<u16, BlockEdits<'_>> = BTreeMap::new();
    for (pi, p) in packs.iter().enumerate() {
        for e in p.landblocks {
            if !wanted(e.landblock) {
                continue;
            }
            blocks
                .entry(e.landblock)
                .or_insert_with(|| BlockEdits { files: Vec::new() })
                .files
                .push((pi, e));
        }
    }
    // The vertices first: every landblock holding a copy of an edited vertex.
    let mut terrain: BTreeMap<u16, (CellLandblock, u16)> = BTreeMap::new();
    let landblock_of = |lb: u16| -> Result<(CellLandblock, u16), Error> {
        let id = (u32::from(lb) << 16) | 0xFFFF;
        let (bytes, version) = below
            .cell(id)
            .ok_or_else(|| Error::Dat(format!("the files have no landblock {lb:04X}")))?;
        let decoded = decode::<CellLandblock>(below, DataId(id), &bytes)
            .map_err(|e| Error::Dat(format!("landblock {lb:04X}: {e}")))?;
        Ok((decoded, version))
    };
    for ((gx, gy, field), (value, _)) in &vertices {
        for (lb, x, y) in copies(&grid, *gx, *gy) {
            if !wanted(lb) {
                continue;
            }
            let (t, _) = match terrain.entry(lb) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => e.insert(landblock_of(lb)?),
            };
            grid::set(t, x, y, *field, *value);
        }
    }
    let region = {
        below
            .portal(REGION.raw())
            .and_then(|(b, _)| decode::<Region>(below, REGION, &b).ok())
    };
    for (lb, edits) in &blocks {
        c.cells.remove(lb);
        c.rooms.remove(lb);
        c.dropped.remove(lb);
        c.houses.remove(lb);
        let has_statics = edits.files.iter().any(|(_, e)| e.touches_statics());
        if !has_statics {
            continue;
        }
        if !terrain.contains_key(lb) {
            terrain.insert(*lb, landblock_of(*lb)?);
        }
        let lbi_id = (u32::from(*lb) << 16) | 0xFFFE;
        let existing = { below.cell(lbi_id) };
        let made = existing.is_none();
        let (mut info, version) = match existing {
            Some((bytes, v)) => (
                decode::<LandblockInfo>(below, DataId(lbi_id), &bytes)
                    .map_err(|e| Error::Dat(format!("{lbi_id:#010X}: {e}")))?,
                v,
            ),
            None => (
                LandblockInfo {
                    id: DataId(lbi_id),
                    num_cells: 0,
                    objects: Vec::new(),
                    pack_mask: 0,
                    buildings: Vec::new(),
                    restrictions: None,
                },
                NEW_RECORD_VERSION,
            ),
        };
        let (t, _) = &terrain[lb];
        let t = t.clone();
        let ground_z =
            |x: f32, y: f32| -> f32 { region.as_ref().map_or(0.0, |r| ground(&t, r, *lb, x, y)) };
        let base_len = info.objects.len();
        let overrides = c.overrides.clone();
        let mut settled = Settled::default();
        let name_of = |pi: usize| packs[pi].name;
        let no_static = |at: &Loc, i: usize| {
            Error::source(
                at,
                format!("landblock {lb:04X} has {base_len} statics; there is no {i}"),
            )
        };
        // Base statics: each source's removal or move of one, by its index, checked against what
        // the base holds.
        let mut changes: BTreeMap<usize, Vec<(Claim, Option<Frame>)>> = BTreeMap::new();
        for (pi, e) in &edits.files {
            for r in &e.removes {
                let Which::Index(i) = r.item.which else {
                    continue;
                };
                let Some(o) = info.objects.get(i) else {
                    return Err(no_static(&r.at, i));
                };
                if let Some(m) = r.item.model {
                    if m != o.id {
                        return Err(Error::source(
                            &r.at,
                            format!(
                                "static {i} of landblock {lb:04X} is {:#010X}, not {:#010X}",
                                o.id.raw(),
                                m.raw()
                            ),
                        ));
                    }
                }
                changes.entry(i).or_default().push((
                    Claim::new(name_of(*pi), &r.at, "removes it", "removed"),
                    None,
                ));
            }
            for m in &e.moves {
                let Which::Index(i) = m.item.which else {
                    continue;
                };
                let Some(o) = info.objects.get(i) else {
                    return Err(no_static(&m.at, i));
                };
                let frame = moved(o.frame, &m.item, &ground_z);
                changes.entry(i).or_default().push((
                    Claim::new(
                        name_of(*pi),
                        &m.at,
                        move_says(&m.item),
                        format!("{frame:?}"),
                    ),
                    Some(frame),
                ));
            }
        }
        let mut removed: BTreeSet<usize> = BTreeSet::new();
        let mut moved_to: BTreeMap<usize, Frame> = BTreeMap::new();
        for (i, list) in &changes {
            let claims: Vec<Claim> = list.iter().map(|(c, _)| c.clone()).collect();
            let o = info.objects[*i].frame.origin;
            let item = Item::new(format!("static {lb:04X} {i}")).at(*lb, o.x, o.y);
            match list[conflict::settle(&overrides, &item, &claims, &mut settled)].1 {
                None => {
                    removed.insert(*i);
                }
                Some(f) => {
                    moved_to.insert(*i, f);
                }
            }
        }
        // The packs' statics, placed in load order; a named one is one item, whoever places it.
        let mut added: Vec<Added> = Vec::new();
        let mut placed_by: BTreeMap<String, Vec<(Claim, usize)>> = BTreeMap::new();
        for (pi, e) in &edits.files {
            for (entry, s) in e.statics.iter().enumerate() {
                let model = match &s.item.model {
                    RecordRef::Id(id) => *id,
                    RecordRef::Symbol(sym) => {
                        DataId(c.lock.get(Kind::Setup, sym).ok_or_else(|| {
                            Error::source(&s.at, format!("no setup {sym} was numbered"))
                        })?)
                    }
                };
                let frame = frame_at(s.item.at, quat_of(s.item.rotation), &ground_z);
                if let Some(name) = &s.item.name {
                    placed_by.entry(name.clone()).or_default().push((
                        Claim::new(
                            name_of(*pi),
                            &s.at,
                            format!("places {:#010X} at {}", model.raw(), place_text(s.item.at)),
                            format!("{:?} {frame:?}", s.item.model),
                        ),
                        added.len(),
                    ));
                }
                added.push(Added {
                    name: s.item.name.clone(),
                    pack: *pi,
                    entry,
                    object: ObjectEntry { id: model, frame },
                });
            }
        }
        let mut dropped: BTreeSet<usize> = BTreeSet::new();
        for (name, list) in &placed_by {
            if list.len() < 2 {
                continue;
            }
            let claims: Vec<Claim> = list.iter().map(|(c, _)| c.clone()).collect();
            let o = added[list[0].1].object.frame.origin;
            let item = Item::new(format!("static {lb:04X} {name}")).at(*lb, o.x, o.y);
            let w = conflict::settle(&overrides, &item, &claims, &mut settled);
            dropped.extend(
                list.iter()
                    .enumerate()
                    .filter(|(j, _)| *j != w)
                    .map(|(_, (_, k))| *k),
            );
        }
        let mut k = 0;
        added.retain(|_| {
            k += 1;
            !dropped.contains(&(k - 1))
        });
        // The packs' statics moved or removed, by symbol.
        let mut named: BTreeMap<&String, Vec<(Claim, Option<Frame>)>> = BTreeMap::new();
        for (pi, e) in &edits.files {
            for r in &e.removes {
                if let Which::Symbol(sym) = &r.item.which {
                    named.entry(sym).or_default().push((
                        Claim::new(name_of(*pi), &r.at, "removes it", "removed"),
                        None,
                    ));
                }
            }
            for m in &e.moves {
                if let Which::Symbol(sym) = &m.item.which {
                    let Some(a) = added.iter().find(|a| a.name.as_ref() == Some(sym)) else {
                        return Err(Error::source(
                            &m.at,
                            format!("no pack places a static {sym} in landblock {lb:04X}"),
                        ));
                    };
                    let frame = moved(a.object.frame, &m.item, &ground_z);
                    named.entry(sym).or_default().push((
                        Claim::new(
                            name_of(*pi),
                            &m.at,
                            move_says(&m.item),
                            format!("{frame:?}"),
                        ),
                        Some(frame),
                    ));
                }
            }
        }
        for (sym, list) in &named {
            let Some(a) = added.iter().position(|a| a.name.as_ref() == Some(*sym)) else {
                return Err(Error::source(
                    &list[0].0.at,
                    format!("no pack places a static {sym} in landblock {lb:04X}"),
                ));
            };
            let claims: Vec<Claim> = list.iter().map(|(c, _)| c.clone()).collect();
            let o = added[a].object.frame.origin;
            let item = Item::new(format!("static {lb:04X} {sym}")).at(*lb, o.x, o.y);
            match list[conflict::settle(&overrides, &item, &claims, &mut settled)].1 {
                None => {
                    added.remove(a);
                }
                Some(f) => added[a].object.frame = f,
            }
        }
        let mut objects = Vec::with_capacity(base_len + added.len());
        let mut origins = Vec::with_capacity(base_len + added.len());
        for (i, o) in info.objects.iter().enumerate() {
            if removed.contains(&i) {
                continue;
            }
            let mut o = *o;
            if let Some(f) = moved_to.get(&i) {
                o.frame = *f;
            }
            objects.push(o);
            origins.push(StaticOrigin::Base(i));
        }
        for a in &added {
            objects.push(a.object);
            origins.push(StaticOrigin::Pack {
                pack: a.pack,
                name: a.name.clone(),
                entry: a.entry,
            });
        }
        let (n_removed, n_moved, n_added) = (removed.len(), moved_to.len(), added.len());
        info.objects = objects;
        // The cells: new ones placed, buildings moved with theirs.
        let adds: Vec<_> = edits
            .files
            .iter()
            .flat_map(|(_, e)| e.cells.iter())
            .collect();
        // A building moved by two sources is one item.
        let mut building_claims: BTreeMap<usize, Vec<(Claim, &Located<MoveBuilding>)>> =
            BTreeMap::new();
        for (pi, e) in &edits.files {
            for m in &e.buildings {
                building_claims.entry(m.item.index).or_default().push((
                    Claim::new(
                        name_of(*pi),
                        &m.at,
                        building_says(&m.item),
                        format!("{:?} {:?}", m.item.at, m.item.rotation),
                    ),
                    m,
                ));
            }
        }
        let mut building_moves: Vec<&Located<MoveBuilding>> = Vec::new();
        for (i, list) in &building_claims {
            let claims: Vec<Claim> = list.iter().map(|(c, _)| c.clone()).collect();
            let item = Item::new(format!("building {lb:04X} {i}"));
            let item = match info.buildings.get(*i) {
                Some(b) => item.at(*lb, b.frame.origin.x, b.frame.origin.y),
                None => item,
            };
            building_moves.push(list[conflict::settle(&overrides, &item, &claims, &mut settled)].1);
        }
        // A cell of the landblock's own reshaped or taken away by two sources is one item.
        let mut replace_claims: BTreeMap<u16, Vec<(Claim, CellChange<'_>)>> = BTreeMap::new();
        for (pi, e) in &edits.files {
            for r in &e.replaces {
                let item = &r.item;
                replace_claims.entry(item.cell).or_default().push((
                    Claim::new(
                        name_of(*pi),
                        &r.at,
                        format!(
                            "reshapes it as {:04X}/{} at ({}, {}, {})",
                            item.environment.raw() & 0xFFFF,
                            item.piece,
                            item.at[0],
                            item.at[1],
                            item.at[2]
                        ),
                        format!("{item:?}"),
                    ),
                    CellChange::Reshape(r),
                ));
            }
            for t in &e.taken {
                replace_claims.entry(t.item.cell).or_default().push((
                    Claim::new(name_of(*pi), &t.at, "takes it away", "taken away"),
                    CellChange::Take(t),
                ));
            }
        }
        let mut replaces: Vec<&Located<ReplaceCell>> = Vec::new();
        let mut taken: Vec<&Located<RemoveCell>> = Vec::new();
        for (n, list) in &replace_claims {
            let claims: Vec<Claim> = list.iter().map(|(c, _)| c.clone()).collect();
            let item = Item::new(format!("cell {lb:04X} {n:04X}"));
            let item = match list[0].1 {
                CellChange::Reshape(r) => item.at(*lb, r.item.at[0], r.item.at[1]),
                CellChange::Take(_) => item,
            };
            match list[conflict::settle(&overrides, &item, &claims, &mut settled)].1 {
                CellChange::Reshape(r) => replaces.push(r),
                CellChange::Take(t) => taken.push(t),
            }
        }
        if settled != Settled::default() {
            c.settled.insert(Part::Statics(*lb), settled);
        }
        let dropped = drop_buildings(edits, *lb, below, c, region.as_ref(), &ground_z)?;
        if !adds.is_empty()
            || !building_moves.is_empty()
            || !replaces.is_empty()
            || !taken.is_empty()
            || !dropped.is_empty()
        {
            let mut base_cells = BTreeMap::new();
            let mut versions = BTreeMap::new();
            let mut n = cells::FIRST_CELL;
            while let Some((bytes, v)) = below.cell((u32::from(*lb) << 16) | u32::from(n)) {
                let id = DataId((u32::from(*lb) << 16) | u32::from(n));
                let cell = decode::<dereth_assets::world::EnvCell>(below, id, &bytes)
                    .map_err(|e| Error::Dat(format!("{:#010X}: {e}", id.raw())))?;
                base_cells.insert(n, cell);
                versions.insert(n, v);
                n += 1;
            }
            let env = |id: DataId| {
                below
                    .piece(id.raw())
                    .and_then(|b| decode::<dereth_assets::Environment>(below, id, &b).ok())
            };
            let numbers = adds
                .iter()
                .map(|a| {
                    c.lock
                        .get(Kind::Cell, &cell_symbol(&a.item.name, *lb))
                        .and_then(|id| u16::try_from(id & 0xFFFF).ok())
                        .ok_or_else(|| {
                            Error::source(&a.at, format!("cell {} was not numbered", a.item.name))
                        })
                })
                .collect::<Result<Vec<u16>, Error>>()?;
            let placed = cells::place(
                *lb,
                &mut info,
                &base_cells,
                &cells::Changes {
                    adds: &adds,
                    numbers: &numbers,
                    moves: &building_moves,
                    replaces: &replaces,
                    taken: &taken,
                    drops: &dropped,
                },
                &env,
            )?;
            c.summary.extend(placed.summary);
            if !placed.warnings.is_empty() {
                c.warnings.insert(*lb, placed.warnings);
            }
            if !placed.names.is_empty() {
                c.cells.insert(*lb, placed.names.clone());
            }
            if !placed.rooms.is_empty() {
                c.rooms.insert(*lb, placed.rooms.clone());
            }
            if !placed.dropped.is_empty() {
                c.dropped.insert(*lb, placed.dropped.clone());
            }
            for (n, cell) in placed.cells {
                let id = (u32::from(*lb) << 16) | u32::from(n);
                let version = versions.get(&n).copied().unwrap_or(NEW_RECORD_VERSION);
                c.cell.insert(
                    id,
                    Staged {
                        bytes: written(id, below, cell.encode_for(below.era()))?.into(),
                        version,
                    },
                );
            }
        }
        c.statics.insert(*lb, origins);
        if made {
            if let Some((t, _)) = terrain.get_mut(lb) {
                t.lbi_exists = 1;
            }
        }
        c.summary.push(format!(
            "{lb:04X}: {n_added} static(s) placed, {n_moved} moved, {n_removed} removed{}",
            if made {
                ", its statics record made"
            } else {
                ""
            }
        ));
        let bytes = written(lbi_id, below, info.encode_for(below.era()))?;
        c.cell.insert(
            lbi_id,
            Staged {
                bytes: bytes.into(),
                version,
            },
        );
    }
    // The statics standing in indoor cells, moved and removed.
    for (lb, edits) in &blocks {
        if edits.files.iter().any(|(_, e)| e.touches_cell_statics()) {
            cell_statics(packs, *lb, edits, below, c)?;
        }
    }
    let vertex_blocks: BTreeSet<u16> = vertices
        .keys()
        .flat_map(|(gx, gy, _)| copies(&grid, *gx, *gy).into_iter().map(|(lb, _, _)| lb))
        .filter(|lb| wanted(*lb))
        .collect();
    for lb in &vertex_blocks {
        c.summary.push(format!("{lb:04X}: terrain edited"));
    }
    for (lb, (t, version)) in terrain {
        let id = (u32::from(lb) << 16) | 0xFFFF;
        c.cell.insert(
            id,
            Staged {
                bytes: written(id, below, t.encode_for(below.era()))?.into(),
                version,
            },
        );
    }
    c.summary.sort();
    Ok(())
}

/// The symbol of every new cell the packs place (in the landblocks in `only`, or everywhere):
/// its name and its landblock, as the lockfile keeps it.
pub fn cell_symbols(
    packs: &[PackEdits<'_>],
    only: Option<&BTreeSet<u16>>,
) -> BTreeSet<(Kind, String)> {
    packs
        .iter()
        .flat_map(|p| p.landblocks)
        .filter(|e| only.is_none_or(|o| o.contains(&e.landblock)))
        .flat_map(|e| {
            e.cells
                .iter()
                .map(move |c| (Kind::Cell, cell_symbol(&c.item.name, e.landblock)))
        })
        .collect()
}

/// The instance symbols the packs' dropped buildings and copied dungeons number: their houses'
/// and other spawns'.
pub fn drop_spawn_symbols(packs: &[PackEdits<'_>]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for e in packs.iter().flat_map(|p| p.landblocks) {
        let lb = e.landblock;
        for d in &e.drops {
            for h in d.item.house.iter().chain(&d.item.spawns) {
                out.insert(drops::instance_symbol(h, lb));
            }
        }
        for d in &e.dungeon_copies {
            for h in d.item.house.iter().chain(&d.item.spawns) {
                out.insert(drops::instance_symbol(h, lb));
            }
        }
    }
    out
}

/// A new cell's symbol: its name (in full) and its landblock.
#[must_use]
pub fn cell_symbol(name: &str, landblock: u16) -> String {
    format!("{name}@{landblock:04X}")
}

/// Make the terrain of every landblock whose statics record the world writes (of the landblocks
/// in `only`, or every one) say it has one: the client loads a landblock's statics only when its
/// terrain says so. Every terrain of the end of retail's files with a statics record says so
/// already; a few of the February 2005 files' do not, and their statics are not drawn until a
/// world changes them.
pub fn flag_statics<D: Dialect<Kind = Kind>>(
    c: &mut Land<D>,
    below: &dyn Below,
    only: Option<&BTreeSet<u16>>,
) -> Result<(), Error> {
    #[allow(clippy::cast_possible_truncation)] // a cell id's top half is its landblock
    let lbis: Vec<u32> = c
        .cell
        .keys()
        .copied()
        .filter(|id| id & 0xFFFF == 0xFFFE && only.is_none_or(|o| o.contains(&((id >> 16) as u16))))
        .collect();
    for lbi in lbis {
        let id = lbi | 0xFFFF;
        let held = c
            .cell
            .get(&id)
            .map(|s| (s.bytes.to_vec(), s.version))
            .or_else(|| below.cell(id));
        let Some((bytes, version)) = held else {
            continue;
        };
        let mut t = decode::<CellLandblock>(below, DataId(id), &bytes)
            .map_err(|e| Error::Dat(format!("{id:#010X}: {e}")))?;
        if t.lbi_exists != 0 {
            continue;
        }
        t.lbi_exists = 1;
        let bytes = written(id, below, t.encode_for(below.era()))?;
        c.cell.insert(
            id,
            Staged {
                bytes: bytes.into(),
                version,
            },
        );
    }
    Ok(())
}

/// A record's bytes in the layout of the era's files, or why its files cannot hold it.
pub fn written(
    id: u32,
    below: &dyn Below,
    r: Result<Vec<u8>, dereth_assets::AssetError>,
) -> Result<Vec<u8>, Error> {
    r.map_err(|e| {
        Error::Dat(format!(
            "{id:#010X} cannot be written in {}: {e}",
            files_of(below.era())
        ))
    })
}
