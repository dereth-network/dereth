//! An AC1 month's restore: the records the month's data files held that a base pair doesn't, put
//! together from the captures that witness the month, written as an overlay over the base.
//!
//! **Depends on** `dereth-dat`, whose files it reads and whose overlay writer
//! ([`dereth_dat::decompose`]) it writes with, `dereth-assets` for landblock infos, regions and spells,
//! `dereth-primitives`, `dereth-render-cpu` for the JPEG decoder the client reads its pictures with
//! ([`image`]), and `serde_json` for a recipe as a release carries it ([`recipe`]). **Used by**
//! `empyrean-import`, whose `restore` runs the steps from a command line and whose world check
//! builds each layer's recipe; the launcher, which builds the recipe of a world it hosts; and
//! `lyceum-dats`, which puts the same files together ([`recipe::compose`]) and keeps them its own
//! way.
//!
//! **Must never** fetch a capture or an image itself, or name one: the captures arrive opened
//! ([`Capture`]), an image as its file, and which ones make a month is the caller's recipe. It
//! reads files and writes the overlay; it touches no network and keeps no clock.
//!
//! A month's data files are put together from the files that witness it, step by step, over one
//! base file (the portal or the cell file of a base pair, or the language file beside a later one). A recipe can use these steps.
//!
//! - **Whole** ([`Composer::whole`]): a capture of the whole file. The month's records are its
//!   records; with `removes`, a record the base holds and the capture doesn't is gone that month.
//!   A record a capture lacks without being gone (a whole capture can still miss a few, as the
//!   portal file's can) is kept by leaving `removes` off.
//! - **Partial** ([`Composer::partial`]): a capture holding only what one player was sent. Each
//!   record it holds wins, as it holds it, unless it is a version the month has already moved
//!   past: a version seen before, then replaced, is a stale copy and is skipped.
//! - **Adds** ([`Composer::adds`]): a later capture's added records, those the month so far
//!   doesn't hold. Nothing names an added record until the server does, so taking it early shows
//!   nothing early, with one exception the step keeps out: a landblock info (`LLLLFFFE`) carrying
//!   statics or buildings, which the client draws from the land by itself. A block that gains an
//!   info this way has its land record's flag for an info set, so the info is read.
//! - **Up to an iteration** ([`Composer::up_to`]): every record at its newest version, among the
//!   base's and those of the files given, whose entry iteration is no later than the month's. A
//!   record no version of which is that early is gone that month. Files from Throne of Destiny on
//!   date each record's version by its entry's iteration; files before it don't, so this step is
//!   for the later files.
//! - **Records** ([`Composer::records`]) takes specific records from a capture.
//! - **Landblocks** ([`Composer::landblocks`]) takes whole blocks of a cell capture: each one's
//!   land, info and rooms, and drops the rooms the capture lacks.
//! - **Swaps** ([`Composer::swaps`]) has named blocks show other models, surfaces and room shapes in
//!   place of those the month's records have there, for a state no capture of those blocks holds.
//! - **Region swaps** ([`Composer::region_swaps`]) has a classic portal file's regions scatter other
//!   sceneries and draw other ground, by its textures and palettes, in place of those they name, for a
//!   season no capture holds.
//! - **Add spells** ([`Composer::add_spells`]) takes specific missing spells from a
//!   modern portal capture without changing the month's other spells or spell sets.
//! - **Take spells** ([`Composer::take_spells`]) takes named spells, new or changed, from a classic
//!   portal capture into the month's own table.
//! - **Take templates** ([`Composer::take_templates`]) takes the templates character creation offers
//!   from a classic portal capture into the month's own creation table.
//! - **Terrain palettes** ([`Composer::terrain_palettes`]) takes the colors for selected
//!   classic terrain types from a capture. Supply missing palette records first.
//! - **Terrain textures** ([`Composer::terrain_textures`]) takes the textures of the same types in
//!   the second region of a classic file, the one drawn with 3D hardware. Supply missing texture
//!   records first.
//! - **Layout picture** ([`Composer::layout_picture`]) has one of the language file's layouts show
//!   another picture, such as the month's own login picture.
//! - **Image** ([`Composer::image`]) makes a picture no capture holds from an image file, or shows
//!   the month's picture it names instead when the file isn't to hand.
//!
//! After the last step, a recipe's build fills the rooms, models and pictures the month's records
//! name and it lacks, from the same files ([`fill`]).
//!
//! Records a step doesn't decide stay as the steps before it left them, and a record no step
//! decides is the base's. The month's files then read as an overlay over the base: what differs
//! from the base, and the base's records the month doesn't have as tombstones, written as
//! [`dereth_dat::decompose`] writes any world over its base, in one revision of its own. The same
//! base and steps write the same bytes on every machine.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use dereth_assets::effect_numbering::EffectNumbering;
use dereth_assets::{Decode as _, LandblockInfo};
use dereth_dat::decompose::{self, Diff, Iterations, WorldRecords};
use dereth_dat::overlay::{self, record_hash, OverlayError};
use dereth_dat::{BtEntry, DatError, DatFile, ITERATION_LIST};
use dereth_primitives::{ContainerEra, DataId, EraId};

/// A capture's records as a step takes them: its file ([`DatFile`]), or whatever holds the same
/// records and knows the version of each without reading it.
pub trait Capture: WorldRecords + std::fmt::Debug {
    /// The layout its records are in.
    fn era(&self) -> ContainerEra;

    /// The newest iteration its file is of; 0 where that says none.
    fn iteration(&self) -> u32 {
        self.iterations().into_iter().max().unwrap_or(0)
    }

    /// The hash of the record `id`, as [`record_hash`] has it.
    ///
    /// # Errors
    /// The record is not there, or will not read.
    fn hash(&self, id: DataId) -> Result<[u8; 32], DatError> {
        self.read(id).map(|bytes| record_hash(&bytes))
    }
}

impl Capture for DatFile {
    fn era(&self) -> ContainerEra {
        Self::era(self)
    }
}

/// Why a month could not be put together or written.
#[derive(Debug, thiserror::Error)]
pub enum RestoreError {
    #[error(transparent)]
    Dat(#[from] DatError),
    #[error(transparent)]
    Overlay(#[from] OverlayError),
    /// A landblock info required by a restore step will not decode.
    #[error("landblock info {id}: {why}")]
    Info { id: DataId, why: String },
    /// A record a records step names that its capture, or the base, doesn't hold.
    #[error("{id}: not in the file it is taken from")]
    Lacks { id: DataId },
    /// A named landblock is incomplete or cannot be used in this file.
    #[error("landblocks: {0}")]
    Landblocks(String),
    /// Swaps that can't be made in the landblocks named, or in the regions.
    #[error("swaps: {0}")]
    Swaps(String),
    /// An incompatible region, unknown terrain type or missing palette or texture.
    #[error("terrain: {0}")]
    Terrain(String),
    /// A layout that doesn't name the picture to change exactly once.
    #[error("layout {id}: names picture {picture} {times} times, not once")]
    Layout {
        id: DataId,
        picture: DataId,
        times: usize,
    },
    /// An incompatible spell table or a spell that cannot be added.
    #[error("spell table: {0}")]
    Spells(String),
    /// An incompatible creation table, or templates that cannot be taken.
    #[error("creation table: {0}")]
    Creation(String),
}

/// What one step did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Step {
    /// Records the step set to a version of its file.
    pub taken: usize,
    /// Records the step made gone for the month.
    pub removed: usize,
    /// Stale versions a partial capture held, skipped.
    pub stale: usize,
    /// Landblock infos carrying statics or buildings that an adds step kept out.
    pub withheld: usize,
    /// Land records whose flag for an info an adds step set.
    pub flagged: usize,
}

/// A modern spell table's record. A `bare` one with no sets ends after its spells.
fn modern_table(table: &dereth_assets::tables::SpellTable, bare: bool) -> Vec<u8> {
    let mut out = table.encode();
    if bare && table.spellsets.is_empty() {
        out.truncate(out.len() - 4);
    }
    out
}

/// What a record is in the month, as the steps decided it.
#[derive(Debug, Clone)]
enum Held {
    /// The version file `file` (an index into the composer's files) holds.
    From { file: usize, hash: [u8; 32] },
    /// A record built here, such as a land record with its flag for an info set.
    Made {
        entry: BtEntry,
        bytes: Vec<u8>,
        hash: [u8; 32],
    },
    /// Not in the month's files.
    Gone,
}

/// A month's data file put together over a base file, step by step.
#[derive(Debug)]
pub struct Composer<'a> {
    base: &'a DatFile,
    cell: bool,
    files: Vec<&'a dyn Capture>,
    /// The records the steps decided; every other record is the base's.
    held: BTreeMap<u32, Held>,
    /// Every version each record has had in the steps so far, oldest first.
    seen: HashMap<u32, Vec<[u8; 32]>>,
}

/// Whether `id` is one of the files' own bookkeeping, never a record of the month's.
fn bookkeeping(id: DataId) -> bool {
    id == ITERATION_LIST || overlay::is_reserved(id)
}

/// Whether `id` is a landblock info (`LLLLFFFE`).
fn is_info(id: u32) -> bool {
    id & 0xFFFF == 0xFFFE
}

/// The land record of the block `id` is in (`LLLLFFFF`).
fn land_of(id: u32) -> u32 {
    (id & 0xFFFF_0000) | 0xFFFF
}

impl<'a> Composer<'a> {
    /// A month that is `base` (the cell file when `cell`) until a step says otherwise.
    #[must_use]
    pub fn new(base: &'a DatFile, cell: bool) -> Self {
        Self {
            base,
            cell,
            files: Vec::new(),
            held: BTreeMap::new(),
            seen: HashMap::new(),
        }
    }

    fn add_file(&mut self, file: &'a dyn Capture) -> usize {
        self.files.push(file);
        self.files.len() - 1
    }

    /// Whether the month holds `id` so far.
    fn holds(&self, id: u32) -> bool {
        match self.held.get(&id) {
            Some(Held::Gone) => false,
            Some(_) => true,
            None => self.base.base_entry(DataId(id)).is_some(),
        }
    }

    /// The month's version of `id` so far: its bytes, when it holds it.
    fn current(&self, id: u32) -> Result<Option<Vec<u8>>, DatError> {
        match self.held.get(&id) {
            Some(Held::Gone) => Ok(None),
            Some(Held::From { file, .. }) => self.files[*file].read(DataId(id)).map(Some),
            Some(Held::Made { bytes, .. }) => Ok(Some(bytes.clone())),
            None if self.base.base_entry(DataId(id)).is_some() => {
                self.base.read(DataId(id)).map(Some)
            }
            None => Ok(None),
        }
    }

    /// The hash of the month's version of `id` so far, when it holds it.
    fn current_hash(&self, id: u32) -> Result<Option<[u8; 32]>, DatError> {
        Ok(match self.held.get(&id) {
            Some(Held::From { hash, .. } | Held::Made { hash, .. }) => Some(*hash),
            _ => self.current(id)?.map(|b| record_hash(&b)),
        })
    }

    fn note_version(&mut self, id: u32, hash: [u8; 32]) {
        let v = self.seen.entry(id).or_default();
        if !v.contains(&hash) {
            v.push(hash);
        }
    }

    /// The whole capture `file`: the month's records are its records. With `removes`, a record
    /// the month held and the capture doesn't is gone; without, it keeps the version it had.
    ///
    /// # Errors
    /// A record that will not read.
    pub fn whole(&mut self, file: &'a dyn Capture, removes: bool) -> Result<Step, DatError> {
        let at = self.add_file(file);
        let mut step = Step::default();
        let mut in_file = BTreeSet::new();
        for (id, _) in file.entries() {
            if bookkeeping(id) {
                continue;
            }
            let hash = file.hash(id)?;
            self.note_version(id.raw(), hash);
            self.held.insert(id.raw(), Held::From { file: at, hash });
            in_file.insert(id.raw());
            step.taken += 1;
        }
        if removes {
            let before: Vec<u32> = self
                .base
                .base_entries()
                .map(|(id, _)| id.raw())
                .chain(self.held.keys().copied())
                .filter(|id| !bookkeeping(DataId(*id)) && !in_file.contains(id))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            for id in before {
                if self.holds(id) {
                    self.held.insert(id, Held::Gone);
                    step.removed += 1;
                }
            }
        }
        Ok(step)
    }

    /// The partial capture `file`: each record it holds wins, unless the version it holds is one
    /// the month already moved past (seen in an earlier step, then replaced).
    ///
    /// # Errors
    /// A record that will not read.
    pub fn partial(&mut self, file: &'a dyn Capture) -> Result<Step, DatError> {
        let at = self.add_file(file);
        let mut step = Step::default();
        for (id, _) in file.entries() {
            if bookkeeping(id) {
                continue;
            }
            let hash = file.hash(id)?;
            let stale = self.seen.get(&id.raw()).is_some_and(|v| v.contains(&hash))
                && self.current_hash(id.raw())? != Some(hash);
            if stale {
                step.stale += 1;
                continue;
            }
            self.note_version(id.raw(), hash);
            self.held.insert(id.raw(), Held::From { file: at, hash });
            step.taken += 1;
        }
        Ok(step)
    }

    /// The later capture `file`'s added records: those the month doesn't hold so far, except a
    /// landblock info carrying statics or buildings. A block whose land record says it has no
    /// info, and that gains one here, has the flag set.
    ///
    /// # Errors
    /// A record that will not read, or a landblock info that will not decode.
    pub fn adds(&mut self, file: &'a dyn Capture) -> Result<Step, RestoreError> {
        let at = self.add_file(file);
        let mut step = Step::default();
        let added: Vec<DataId> = file
            .entries()
            .into_iter()
            .map(|(id, _)| id)
            .filter(|id| !bookkeeping(*id) && !self.holds(id.raw()))
            .collect();
        for id in added {
            if self.cell && is_info(id.raw()) {
                let info = LandblockInfo::decode_payload_in(file.era(), id, &file.read(id)?)
                    .map_err(|e| RestoreError::Info {
                        id,
                        why: e.to_string(),
                    })?;
                if !info.objects.is_empty() || !info.buildings.is_empty() {
                    step.withheld += 1;
                    continue;
                }
            }
            let hash = file.hash(id)?;
            self.note_version(id.raw(), hash);
            self.held.insert(id.raw(), Held::From { file: at, hash });
            step.taken += 1;
            if self.cell && is_info(id.raw()) && self.flag_land(land_of(id.raw()))? {
                step.flagged += 1;
            }
        }
        Ok(step)
    }

    /// The records `ids` as `file` holds them, whatever their version: a state the month's own
    /// captures don't hold, from the nearest capture that does. A block whose land record says it
    /// has no info, and that gains one here, has the flag set.
    ///
    /// # Errors
    /// A record `file` doesn't hold, or one that will not read.
    pub fn records(&mut self, file: &'a dyn Capture, ids: &[u32]) -> Result<Step, RestoreError> {
        let at = self.add_file(file);
        let mut step = Step::default();
        for &raw in ids {
            let id = DataId(raw);
            if file.entry(id).is_none() {
                return Err(RestoreError::Lacks { id });
            }
            let hash = file.hash(id)?;
            self.note_version(raw, hash);
            self.held.insert(raw, Held::From { file: at, hash });
            step.taken += 1;
            if self.cell && is_info(raw) && self.flag_land(land_of(raw))? {
                step.flagged += 1;
            }
        }
        Ok(step)
    }

    /// The records `ids` as the base has them, however late: a later patch sent them again, and no
    /// capture holds them as they were before. A block whose land record says it has no info, and
    /// that gains one here, has the flag set.
    ///
    /// # Errors
    /// A record the base doesn't hold, or one that will not read.
    pub fn base_records(&mut self, ids: &[u32]) -> Result<Step, RestoreError> {
        let mut step = Step::default();
        for &raw in ids {
            let id = DataId(raw);
            if self.base.base_entry(id).is_none() {
                return Err(RestoreError::Lacks { id });
            }
            let hash = record_hash(&self.base.read(id)?);
            self.note_version(raw, hash);
            self.held.remove(&raw);
            step.taken += 1;
            if self.cell && is_info(raw) && self.flag_land(land_of(raw))? {
                step.flagged += 1;
            }
        }
        Ok(step)
    }

    /// Replace the terrain, info and contiguous indoor cells of each selected block.
    /// Old rooms past the new count disappear, including rooms added by earlier steps.
    ///
    /// # Errors
    /// A repeated block, incompatible file or incomplete capture. Validate the whole
    /// selection before changing the month.
    pub fn landblocks(
        &mut self,
        file: &'a dyn Capture,
        blocks: &[u16],
    ) -> Result<Step, RestoreError> {
        use dereth_assets::{CellLandblock, EnvCell};
        use RestoreError::Landblocks;

        let selected: BTreeSet<_> = blocks.iter().map(|&b| u32::from(b) << 16).collect();
        if !self.cell
            || self.base.era() != file.era()
            || blocks.is_empty()
            || selected.len() != blocks.len()
        {
            return Err(Landblocks(
                "expected distinct blocks from a matching cell file".into(),
            ));
        }
        let mut next = BTreeMap::new();
        let mut take = |raw| -> Result<_, RestoreError> {
            let id = DataId(raw);
            if bookkeeping(id) || file.entry(id).is_none() {
                return Err(RestoreError::Lacks { id });
            }
            next.insert(raw, file.hash(id)?);
            Ok(file.read(id)?)
        };
        for &start in &selected {
            let id = DataId(start | 0xFFFF);
            let terrain = CellLandblock::decode_payload_in(file.era(), id, &take(id.raw())?)
                .map_err(|e| Landblocks(format!("{id}: {e}")))?;
            if terrain.lbi_exists == 0 {
                return Err(Landblocks(format!("{id} has no info flag")));
            }
            let id = DataId(start | 0xFFFE);
            let info = LandblockInfo::decode_payload_in(file.era(), id, &take(id.raw())?).map_err(
                |e| RestoreError::Info {
                    id,
                    why: e.to_string(),
                },
            )?;
            if info.num_cells > 0xFFFE - 0x100 {
                return Err(Landblocks(format!("{id} has too many rooms")));
            }
            for index in 0..info.num_cells {
                let id = DataId(start | (0x100 + index));
                EnvCell::decode_payload_in(file.era(), id, &take(id.raw())?)
                    .map_err(|e| Landblocks(format!("{id}: {e}")))?;
            }
        }
        let stale: BTreeSet<_> = self
            .base
            .base_entries()
            .map(|(id, _)| id.raw())
            .chain(self.held.keys().copied())
            .filter(|raw| {
                (0x100..0xFFFE).contains(&(raw & 0xFFFF))
                    && selected.contains(&(raw & 0xFFFF_0000))
                    && !bookkeeping(DataId(*raw))
                    && !next.contains_key(raw)
                    && self.holds(*raw)
            })
            .collect();
        let step = Step {
            taken: next.len(),
            removed: stale.len(),
            ..Step::default()
        };
        let at = self.add_file(file);
        for (raw, hash) in next {
            self.note_version(raw, hash);
            self.held.insert(raw, Held::From { file: at, hash });
        }
        for raw in stale {
            self.held.insert(raw, Held::Gone);
        }
        Ok(step)
    }

    /// Have the landblocks `blocks` show the second of each pair of `swaps` wherever the month's
    /// records have the first there: a model of a building or an object, on the land or in a room,
    /// or a surface or the shape of a room. Everything else about them stays, so the two should be
    /// made alike.
    ///
    /// # Errors
    /// A block without an info or one of its rooms, a record written otherwise than the encoder
    /// writes it, a block no pair changes, and a pair that changes no block.
    pub fn swaps(&mut self, swaps: &[[u32; 2]], blocks: &[u16]) -> Result<Step, RestoreError> {
        use dereth_assets::EnvCell;
        use RestoreError::Swaps;

        if !self.cell {
            return Err(Swaps("expected a cell file".into()));
        }
        let container = self.base.era();
        let era = match container {
            ContainerEra::Classic => EraId::Infiltration,
            ContainerEra::Modern => EraId::Eor,
        };
        let mut used = BTreeSet::new();
        let mut swap = |id: &mut DataId| {
            if let Some([from, to]) = swaps.iter().find(|[from, _]| *from == id.raw()) {
                used.insert(*from);
                *id = DataId(*to);
            }
        };
        let unlike = |id| Swaps(format!("{id} is laid out in a way of its own"));
        let mut next = Vec::new();
        for &block in blocks {
            let start = u32::from(block) << 16;
            let before = next.len();
            let id = DataId(start | 0xFFFE);
            let bytes = self.read(id)?;
            let mut info =
                LandblockInfo::decode_payload_in(container, id, &bytes).map_err(|e| {
                    RestoreError::Info {
                        id,
                        why: e.to_string(),
                    }
                })?;
            let written = |r: Result<Vec<u8>, _>, id: DataId| {
                r.map_err(|e: dereth_assets::AssetError| Swaps(format!("{id}: {e}")))
            };
            if written(info.encode_for(era), id)? != bytes {
                return Err(unlike(id));
            }
            info.buildings.iter_mut().for_each(|b| swap(&mut b.id));
            info.objects.iter_mut().for_each(|o| swap(&mut o.id));
            next.push((id, written(info.encode_for(era), id)?, bytes));
            for index in 0..info.num_cells {
                let id = DataId(start | (0x100 + index));
                let bytes = self.read(id)?;
                let mut room = EnvCell::decode_payload_in(container, id, &bytes)
                    .map_err(|e| Swaps(format!("{id}: {e}")))?;
                if written(room.encode_for(era), id)? != bytes {
                    return Err(unlike(id));
                }
                room.surfaces.iter_mut().for_each(&mut swap);
                swap(&mut room.environment);
                room.static_objects.iter_mut().for_each(|o| swap(&mut o.id));
                next.push((id, written(room.encode_for(era), id)?, bytes));
            }
            if next[before..].iter().all(|(_, new, old)| new == old) {
                return Err(Swaps(format!("{block:#06X} has nothing they name")));
            }
        }
        if let Some([from, _]) = swaps.iter().find(|[from, _]| !used.contains(from)) {
            return Err(Swaps(format!("no block has {}", DataId(*from))));
        }
        let mut step = Step::default();
        for (id, bytes, old) in next {
            if bytes != old {
                let entry = self.entry(id).ok_or(DatError::NotFound(id))?;
                let hash = record_hash(&bytes);
                self.note_version(id.raw(), hash);
                self.held
                    .insert(id.raw(), Held::Made { entry, bytes, hash });
                step.taken += 1;
            }
        }
        Ok(step)
    }

    /// Have the regions of the month's classic portal file name the second of each pair of `swaps`
    /// wherever they name the first: a scenery in the lists both scatter over the land, a terrain
    /// type's texture in the one for 3D hardware, or its palette in the other. Everything else in
    /// them stays.
    ///
    /// # Errors
    /// A later file, a region that will not read, a pair that changes neither region, and a second
    /// the month lacks.
    pub fn region_swaps(&mut self, swaps: &[[u32; 2]]) -> Result<Step, RestoreError> {
        use dereth_assets::Region;
        use RestoreError::Swaps;

        if self.cell || self.base.era() != ContainerEra::Classic {
            return Err(Swaps("expected a classic portal file".into()));
        }
        if let Some([_, to]) = swaps.iter().find(|[_, to]| !self.holds(*to)) {
            return Err(Swaps(format!("{} absent from the month", DataId(*to))));
        }
        let mut used = BTreeSet::new();
        let mut made = Vec::new();
        for id in [DataId(0x1300_0000), DataId(0x130F_0000)] {
            let Some(old) = self.current(id.raw())? else {
                continue;
            };
            let bytes = Region::map_classic_ids(id, &old, |_, named| {
                match swaps.iter().find(|[from, _]| *from == named.raw()) {
                    Some([from, to]) => {
                        used.insert(*from);
                        DataId(*to)
                    }
                    None => named,
                }
            })
            .map_err(|e| Swaps(format!("{id}: {e}")))?;
            if bytes != old {
                made.push((id, self.entry(id).ok_or(DatError::NotFound(id))?, bytes));
            }
        }
        if let Some([from, _]) = swaps.iter().find(|[from, _]| !used.contains(from)) {
            return Err(Swaps(format!("no region names {}", DataId(*from))));
        }
        let step = Step {
            taken: made.len(),
            ..Step::default()
        };
        for (id, entry, bytes) in made {
            let hash = record_hash(&bytes);
            self.note_version(id.raw(), hash);
            self.held
                .insert(id.raw(), Held::Made { entry, bytes, hash });
        }
        Ok(step)
    }

    /// Fill gaps in a modern spell table from a capture that still has the spells.
    /// The month keeps its spells, their levels and costs, and every spell set.
    ///
    /// # Errors
    /// An incompatible table, an unknown or already present spell, or a missing icon.
    pub fn add_spells(&mut self, file: &dyn Capture, ids: &[u32]) -> Result<Step, RestoreError> {
        use RestoreError::Spells;

        let (bare, [mut table, mut source]) = self.modern_spells(file)?;
        if ids.is_empty()
            || ids.contains(&0)
            || table.spells.len().saturating_add(ids.len()) > usize::from(u16::MAX)
        {
            return Err(Spells(
                "expected nonzero spell ids that fit the table".into(),
            ));
        }
        for key in ids {
            if table.spells.contains_key(key) {
                return Err(Spells(format!("spell {key} already present")));
            }
            let spell = source
                .spells
                .remove(key)
                .ok_or_else(|| Spells(format!("spell {key} missing from capture")))?;
            if spell.icon != 0 && !self.holds(spell.icon) {
                return Err(Spells(format!(
                    "spell {key} needs icon {:#010X}",
                    spell.icon
                )));
            }
            table.spells.insert(*key, spell);
        }
        self.make_spells(modern_table(&table, bare))
    }

    /// The month's modern spell table as it stands, and a capture's; and whether the month's ends
    /// after its spells, as the first ones do, with no place for sets.
    fn modern_spells(
        &self,
        file: &dyn Capture,
    ) -> Result<(bool, [dereth_assets::tables::SpellTable; 2]), RestoreError> {
        use dereth_assets::tables::SpellTable;
        use RestoreError::Spells;

        let (id, era) = (DataId(0x0E00_000E), ContainerEra::Modern);
        if self.cell || self.base.era() != era || file.era() != era {
            return Err(Spells("requires modern portal files".into()));
        }
        let current = self.current(id.raw())?.ok_or(DatError::NotFound(id))?;
        let decode = |bytes: &[u8]| {
            SpellTable::decode_payload_in(era, id, bytes).map_err(|e| Spells(e.to_string()))
        };
        let table = decode(&current)?;
        let bare = [false, true]
            .into_iter()
            .find(|&bare| modern_table(&table, bare) == current)
            .ok_or_else(|| Spells("cannot preserve the original table layout".into()))?;
        let mut source = decode(&file.read(id)?)?;
        // Each table names its spells' effects as the script tables of its own files do.
        let theirs = EffectNumbering::read(era, |id| file.read(id).ok());
        let ours = self.effect_numbering();
        if !theirs.numbers_scripts_as(ours) {
            for spell in source.spells.values_mut() {
                theirs.renumber_spell(spell, ours);
            }
        }
        Ok((bare, [table, source]))
    }

    /// How the month's files, as they stand, number scripts and sounds.
    fn effect_numbering(&self) -> EffectNumbering {
        EffectNumbering::read(self.base.era(), |id| self.current(id.raw()).ok().flatten())
    }

    /// Put the spells' effects in the numbers of the month's own script tables, where its spell
    /// table is an older or newer file's than they are and that file numbers them otherwise.
    fn match_spell_effects(&mut self) -> Result<(), RestoreError> {
        let id = DataId(0x0E00_000E);
        let from = match self.held.get(&id.raw()) {
            Some(Held::From { file, .. }) => self.files[*file],
            None => self.base as &dyn Capture,
            Some(Held::Made { .. } | Held::Gone) => return Ok(()),
        };
        if self.cell || self.base.era() != ContainerEra::Modern || !self.holds(id.raw()) {
            return Ok(());
        }
        let theirs = EffectNumbering::read(from.era(), |id| from.read(id).ok());
        let ours = self.effect_numbering();
        if theirs.numbers_scripts_as(ours) {
            return Ok(());
        }
        let (bare, [mut table, _]) = self.modern_spells(from)?;
        for spell in table.spells.values_mut() {
            theirs.renumber_spell(spell, ours);
        }
        self.make_spells(modern_table(&table, bare)).map(|_| ())
    }

    /// Put `bytes` in the month as its spell table.
    fn make_spells(&mut self, bytes: Vec<u8>) -> Result<Step, RestoreError> {
        self.make_table(DataId(0x0E00_000E), bytes)
    }

    /// Put `bytes` in the month as its table `id`.
    fn make_table(&mut self, id: DataId, bytes: Vec<u8>) -> Result<Step, RestoreError> {
        let entry = self.entry(id).ok_or(DatError::NotFound(id))?;
        let hash = record_hash(&bytes);
        self.note_version(id.raw(), hash);
        self.held
            .insert(id.raw(), Held::Made { entry, bytes, hash });
        Ok(Step {
            taken: 1,
            ..Step::default()
        })
    }

    /// Take the named spell sets into a modern spell table as a capture has them, new or changed.
    /// The spells and every other set stay the month's.
    ///
    /// # Errors
    /// An incompatible table, a set the capture lacks, or one of a spell the month lacks.
    pub fn take_sets(&mut self, file: &dyn Capture, ids: &[u32]) -> Result<Step, RestoreError> {
        use RestoreError::Spells;

        let (bare, [mut table, mut source]) = self.modern_spells(file)?;
        if bare {
            table.spellset_bucket_index = source.spellset_bucket_index;
        }
        if table.spellsets.len().saturating_add(ids.len()) > usize::from(u16::MAX) {
            return Err(Spells("expected spell sets that fit the table".into()));
        }
        for key in ids {
            let set = source
                .spellsets
                .remove(key)
                .ok_or_else(|| Spells(format!("spell set {key} missing from capture")))?;
            let mut spells = set.tiers.values().flatten();
            if let Some(spell) = spells.find(|s| !table.spells.contains_key(s)) {
                return Err(Spells(format!("spell set {key} needs spell {spell}")));
            }
            if table.spellsets.insert(*key, set).is_none() {
                table.spellset_order.push(*key);
            }
        }
        self.make_spells(table.encode())
    }

    /// Take the named spells into the month's spell table as a capture has them: a spell the month
    /// lacks is added and one it has is replaced. Every other spell keeps its bytes, and the spell
    /// sets stay the month's.
    ///
    /// # Errors
    /// An incompatible table, a spell the capture lacks, or a missing icon.
    pub fn take_spells(&mut self, file: &dyn Capture, ids: &[u32]) -> Result<Step, RestoreError> {
        use dereth_assets::tables::SpellTable;
        use RestoreError::Spells;

        let id = DataId(0x0E00_000E);
        let era = ContainerEra::Classic;
        if file.era() == ContainerEra::Modern {
            let (bare, [mut table, mut source]) = self.modern_spells(file)?;
            for key in ids {
                let spell = source
                    .spells
                    .remove(key)
                    .ok_or_else(|| Spells(format!("spell {key} missing from capture")))?;
                if spell.icon != 0 && !self.holds(spell.icon) {
                    return Err(Spells(format!(
                        "spell {key} needs icon {:#010X}",
                        spell.icon
                    )));
                }
                table.spells.insert(*key, spell);
            }
            if table.spells.len() > usize::from(u16::MAX) {
                return Err(Spells("expected spells that fit the table".into()));
            }
            return self.make_spells(modern_table(&table, bare));
        }
        if self.cell || file.era() != era {
            return Err(Spells("requires a portal capture".into()));
        }
        let current = self.current(id.raw())?.ok_or(DatError::NotFound(id))?;
        let bytes = SpellTable::with_classic_spells(&current, &file.read(id)?, ids)
            .map_err(|e| Spells(e.to_string()))?;
        let made =
            SpellTable::decode_payload_in(era, id, &bytes).map_err(|e| Spells(e.to_string()))?;
        for key in ids {
            let icon = made.spells[key].icon;
            if icon != 0 && !self.holds(icon) {
                return Err(Spells(format!("spell {key} needs icon {icon:#010X}")));
            }
        }
        self.make_spells(bytes)
    }

    /// Take every heritage's templates into the month's creation table as a classic capture has
    /// them. The starter areas, the credits, the skills' costs and the looks stay the month's.
    ///
    /// # Errors
    /// An incompatible table, one of other heritages, templates the month already has, or a missing
    /// icon or description.
    pub fn take_templates(&mut self, file: &dyn Capture) -> Result<Step, RestoreError> {
        use dereth_assets::tables::CharGen;
        use dereth_dat::ContainerEra;
        use RestoreError::Creation;

        let id = DataId(0x0E00_0002);
        let era = ContainerEra::Classic;
        if self.cell || self.base.era() != era || file.era() != era {
            return Err(Creation("requires classic portal files".into()));
        }
        let current = self.current(id.raw())?.ok_or(DatError::NotFound(id))?;
        let bytes = CharGen::with_classic_templates(&current, &file.read(id)?)
            .map_err(|e| Creation(e.to_string()))?;
        if bytes == current {
            return Err(Creation("the month has the capture's templates".into()));
        }
        let made =
            CharGen::decode_payload_in(era, id, &bytes).map_err(|e| Creation(e.to_string()))?;
        for template in made
            .heritage_groups
            .values()
            .flat_map(|h| h.template_presentations.values().flatten())
        {
            let needs = [Some(template.icon), template.description.map(|d| d.raw())];
            if let Some(lacked) = needs
                .into_iter()
                .flatten()
                .find(|r| *r != 0 && !self.holds(*r))
            {
                return Err(Creation(format!("a template needs {lacked:#010X}")));
            }
        }
        self.make_table(id, bytes)
    }

    /// Take the named terrain types' palettes from another classic region by texture id.
    /// The sky, scenery, roads and other terrain types keep their current values.
    ///
    /// # Errors
    /// A missing or incompatible region, texture, terrain type or palette record.
    pub fn terrain_palettes(
        &mut self,
        file: &dyn Capture,
        types: &[u32],
    ) -> Result<Step, RestoreError> {
        self.terrain(file, types, DataId(0x1300_0000))
    }

    /// Take the named terrain types' textures from another classic file's region for 3D
    /// hardware, the one beside the region [`Self::terrain_palettes`] changes. Everything else
    /// in it keeps its current value.
    ///
    /// # Errors
    /// A missing or incompatible region, terrain type or texture record.
    pub fn terrain_textures(
        &mut self,
        file: &dyn Capture,
        types: &[u32],
    ) -> Result<Step, RestoreError> {
        self.terrain(file, types, DataId(0x130F_0000))
    }

    /// Take what draws the named terrain types in region `id` from `file`'s: palettes in the
    /// region for software, textures in the one for 3D hardware.
    fn terrain(
        &mut self,
        file: &dyn Capture,
        types: &[u32],
        id: DataId,
    ) -> Result<Step, RestoreError> {
        use dereth_assets::region::TerrainEntry;
        use dereth_assets::Region;
        use RestoreError::Terrain;

        if self.cell
            || self.base.era() != ContainerEra::Classic
            || file.era() != ContainerEra::Classic
        {
            return Err(Terrain("requires classic portal files".into()));
        }
        let current = self.current(id.raw())?.ok_or(DatError::NotFound(id))?;
        let entry = self.entry(id).ok_or(DatError::NotFound(id))?;
        let mut source: BTreeMap<(TerrainEntry, u32), DataId> = BTreeMap::new();
        let mut twice = None;
        Region::map_classic_terrain(id, &file.read(id)?, |what, kind, new| {
            if types.contains(&kind) && source.insert((what, kind), new).is_some() {
                twice = Some(format!("duplicate type {kind} for {what:?}"));
            }
            new
        })
        .map_err(|e| Terrain(e.to_string()))?;
        if let Some(why) = twice {
            return Err(Terrain(why));
        }
        let mut changed = BTreeSet::new();
        let mut missing = None;
        let bytes = Region::map_classic_terrain(id, &current, |what, kind, old| {
            if !types.contains(&kind) {
                return old;
            }
            if let Some(&new) = source.get(&(what, kind)) {
                if !self.holds(new.raw()) {
                    missing = Some(format!("{new} absent from the month"));
                }
                changed.insert(kind);
                new
            } else {
                missing = Some(format!("no type {kind} for {what:?} in the source"));
                old
            }
        })
        .map_err(|e| Terrain(e.to_string()))?;
        if let Some(why) = missing {
            return Err(Terrain(why));
        }
        if changed.is_empty() || changed.len() != types.len() {
            return Err(Terrain(format!("expected {types:?}, found {changed:?}")));
        }
        let hash = record_hash(&bytes);
        self.note_version(id.raw(), hash);
        self.held
            .insert(id.raw(), Held::Made { entry, bytes, hash });
        Ok(Step {
            taken: 1,
            ..Step::default()
        })
    }

    /// Layout `layout` of the language file shows the picture `becomes` where it showed `picture`.
    /// Everything else in it stays.
    ///
    /// # Errors
    /// A missing layout, or one that doesn't name `picture` exactly once.
    pub fn layout_picture(
        &mut self,
        layout: u32,
        picture: u32,
        becomes: u32,
    ) -> Result<Step, RestoreError> {
        let id = DataId(layout);
        let mut bytes = self.current(layout)?.ok_or(DatError::NotFound(id))?;
        let entry = self.entry(id).ok_or(DatError::NotFound(id))?;
        // A layout's fields have no alignment, so the id may begin at any byte.
        let named: Vec<usize> = bytes
            .windows(4)
            .enumerate()
            .filter_map(|(at, w)| (w == picture.to_le_bytes()).then_some(at))
            .collect();
        let &[at] = named.as_slice() else {
            return Err(RestoreError::Layout {
                id,
                picture: DataId(picture),
                times: named.len(),
            });
        };
        bytes[at..at + 4].copy_from_slice(&becomes.to_le_bytes());
        let hash = record_hash(&bytes);
        self.note_version(layout, hash);
        self.held.insert(layout, Held::Made { entry, bytes, hash });
        Ok(Step {
            taken: 1,
            ..Step::default()
        })
    }

    /// Make `image`'s picture record from its file at `path`, or, without the file, from the
    /// month's own picture it names for that. Answers the line that says so, when it went without.
    ///
    /// # Errors
    /// A month without the picture shown instead.
    pub fn image(
        &mut self,
        image: &image::Image,
        path: Option<&Path>,
    ) -> Result<Option<String>, RestoreError> {
        let or = DataId(image.or);
        let entry = self.entry(or).ok_or(DatError::NotFound(or))?;
        let mut instead = self.current(image.or)?.ok_or(DatError::NotFound(or))?;
        // A picture record is its id, its category, then what draws it.
        let category = instead
            .get(4..8)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_le_bytes)
            .ok_or(DatError::NotFound(or))?;
        let (bytes, said) = match image.record(path, category) {
            Ok(bytes) => (bytes, None),
            Err(why) => {
                instead[..4].copy_from_slice(&image.id.to_le_bytes());
                (instead, Some(image.without(&why)))
            }
        };
        let hash = record_hash(&bytes);
        self.note_version(image.id, hash);
        let entry = BtEntry {
            id: image.id,
            ..entry
        };
        self.held
            .insert(image.id, Held::Made { entry, bytes, hash });
        Ok(said)
    }

    /// Set the flag for an info in the land record `land`, when the month holds it without; whether
    /// it was set.
    fn flag_land(&mut self, land: u32) -> Result<bool, DatError> {
        let Some(mut bytes) = self.current(land)? else {
            return Ok(false);
        };
        if bytes.len() < 8 || bytes[4..8] != [0; 4] {
            return Ok(false);
        }
        bytes[4..8].copy_from_slice(&1u32.to_le_bytes());
        let entry = self
            .entry(DataId(land))
            .ok_or(DatError::NotFound(DataId(land)))?;
        let hash = record_hash(&bytes);
        self.note_version(land, hash);
        self.held.insert(land, Held::Made { entry, bytes, hash });
        Ok(true)
    }

    /// Every record at its newest version, among the base's and those of `files`, whose entry
    /// iteration is `iteration` or earlier; of two of one iteration, the later file's. A record
    /// with no version that early is gone. It decides every record any of them holds. The newest
    /// spell table can be older than the script tables beside it; its spells then name their
    /// effects in the numbers of those.
    ///
    /// # Errors
    /// A record that will not read.
    pub fn up_to(
        &mut self,
        files: &[&'a dyn Capture],
        iteration: u32,
    ) -> Result<Step, RestoreError> {
        let first = self.files.len();
        for f in files {
            self.add_file(*f);
        }
        let mut step = Step::default();
        let ids: BTreeSet<u32> = self
            .base
            .base_entries()
            .map(|(id, _)| id.raw())
            .chain(
                files
                    .iter()
                    .flat_map(|f| f.entries().into_iter().map(|(id, _)| id.raw())),
            )
            .filter(|id| !bookkeeping(DataId(*id)))
            .collect();
        for id in ids {
            // The base is rank 0; each file one more, in the order given.
            let mut best: Option<(u32, usize)> = None;
            let base_entry = self.base.base_entry(DataId(id));
            if let Some(e) = base_entry.filter(|e| e.iteration <= iteration) {
                best = Some((e.iteration, 0));
            }
            for (k, f) in files.iter().enumerate() {
                if let Some(e) = f.entry(DataId(id)).filter(|e| e.iteration <= iteration) {
                    if best.is_none_or(|(i, _)| e.iteration >= i) {
                        best = Some((e.iteration, k + 1));
                    }
                }
            }
            match best {
                Some((_, 0)) => {
                    self.held.remove(&id);
                }
                Some((_, rank)) => {
                    let at = first + rank - 1;
                    let hash = self.files[at].hash(DataId(id))?;
                    self.note_version(id, hash);
                    self.held.insert(id, Held::From { file: at, hash });
                    step.taken += 1;
                }
                None if base_entry.is_some() => {
                    self.held.insert(id, Held::Gone);
                    step.removed += 1;
                }
                None => {
                    self.held.remove(&id);
                }
            }
        }
        self.match_spell_effects()?;
        Ok(step)
    }

    /// The records the steps decided, ascending by id: each with the hash of the month's version of
    /// it, and with none when it is gone that month. Every other record is the base's.
    pub fn decided(&self) -> impl Iterator<Item = (DataId, Option<[u8; 32]>)> + '_ {
        self.held.iter().map(|(id, held)| {
            let hash = match held {
                Held::From { hash, .. } | Held::Made { hash, .. } => Some(*hash),
                Held::Gone => None,
            };
            (DataId(*id), hash)
        })
    }

    /// What the month's file holds that the base doesn't hold as it is.
    ///
    /// # Errors
    /// A record that will not read.
    pub fn diff(&self) -> Result<Diff, DatError> {
        decompose::diff_of(self.base, self)
    }

    /// Write the month as an overlay container at `path` over the base, which the overlay names
    /// `base_name`, for the world `world_key`: its records in one revision of its own. Answers what
    /// it holds.
    ///
    /// # Errors
    /// A record that will not read, and the writer's errors.
    pub fn write(
        &self,
        path: &Path,
        base_name: &str,
        world_key: &str,
    ) -> Result<Diff, RestoreError> {
        let diff = self.diff()?;
        decompose::write_of(
            self.base,
            self,
            &diff,
            path,
            base_name,
            world_key,
            self.cell,
            Iterations::Revision,
        )?;
        Ok(diff)
    }
}

impl WorldRecords for Composer<'_> {
    fn entries(&self) -> Vec<(DataId, BtEntry)> {
        let mut out = Vec::new();
        let mut base = self.base.base_entries().peekable();
        let mut held = self.held.iter().peekable();
        loop {
            let b = base.peek().map(|(id, _)| id.raw());
            let h = held.peek().map(|(id, _)| **id);
            match (b, h) {
                (None, None) => break,
                (Some(b), h) if h.is_none_or(|h| b < h) => {
                    let (id, e) = base.next().expect("peeked");
                    out.push((id, *e));
                    let _ = b;
                }
                _ => {
                    let (id, _) = held.next().expect("peeked");
                    if b == Some(*id) {
                        base.next();
                    }
                    if let Some(e) = self.entry(DataId(*id)) {
                        out.push((DataId(*id), e));
                    }
                }
            }
        }
        out
    }

    fn entry(&self, id: DataId) -> Option<BtEntry> {
        match self.held.get(&id.raw()) {
            Some(Held::Gone) => None,
            Some(Held::From { file, .. }) => self.files[*file].entry(id),
            Some(Held::Made { entry, bytes, .. }) => Some(BtEntry {
                size: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
                ..*entry
            }),
            None => self.base.base_entry(id).copied(),
        }
    }

    fn read(&self, id: DataId) -> Result<Vec<u8>, DatError> {
        self.current(id.raw())?.ok_or(DatError::NotFound(id))
    }

    fn iterations(&self) -> Vec<u32> {
        overlay::base_iterations(self.base)
    }

    fn is_base(&self, id: DataId) -> bool {
        !self.held.contains_key(&id.raw())
    }
}

pub mod fill;
pub mod image;
pub mod recipe;

#[cfg(test)]
mod tests;
