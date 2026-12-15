//! An AC1 month's restore: the records the month's data files held that a base pair doesn't, put
//! together from the captures that witness the month, written as an overlay over the base.
//!
//! **Depends on** `dereth-dat`, whose files it reads and whose overlay writer
//! ([`dereth_dat::decompose`]) it writes with, `dereth-assets` for the landblock infos it looks
//! into, `dereth-primitives`, and `serde_json` for a recipe as a release carries it
//! ([`recipe`]). **Used by** `empyrean-import`, whose `restore` runs the steps from a command line
//! and whose world check builds each layer's recipe, and the launcher, which builds the recipe of
//! a world it hosts.
//!
//! **Must never** fetch or name a capture itself: the files arrive opened, and which ones make a
//! month is the caller's recipe. It reads files and writes the overlay; it touches no network and
//! keeps no clock.
//!
//! A month's data files are put together from the files that witness it, step by step, over one
//! base file (the portal or the cell file of a base pair). Each step is one of four:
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
//!
//! Records a step doesn't decide stay as the steps before it left them, and a record no step
//! decides is the base's. The month's files then read as an overlay over the base: what differs
//! from the base, and the base's records the month doesn't have as tombstones, written as
//! [`dereth_dat::decompose`] writes any world over its base, in one revision of its own. The same
//! base and steps write the same bytes on every machine.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use dereth_assets::{Decode as _, LandblockInfo};
use dereth_dat::decompose::{self, Diff, Iterations, WorldRecords};
use dereth_dat::overlay::{self, record_hash, OverlayError};
use dereth_dat::{BtEntry, DatError, DatFile, ITERATION_LIST};
use dereth_primitives::DataId;

/// Why a month could not be put together or written.
#[derive(Debug, thiserror::Error)]
pub enum RestoreError {
    #[error(transparent)]
    Dat(#[from] DatError),
    #[error(transparent)]
    Overlay(#[from] OverlayError),
    /// A landblock info an adds step had to look into will not decode.
    #[error("landblock info {id}: {why}")]
    Info { id: DataId, why: String },
    /// A record a records step names that its capture doesn't hold.
    #[error("{id}: not in the capture")]
    Lacks { id: DataId },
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

/// What a record is in the month, as the steps decided it.
#[derive(Debug, Clone)]
enum Held {
    /// The version file `file` (an index into the composer's files) holds.
    From { file: usize, hash: [u8; 32] },
    /// Bytes made here: a land record with its flag for an info set.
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
    files: Vec<&'a DatFile>,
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

    fn add_file(&mut self, file: &'a DatFile) -> usize {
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
    pub fn whole(&mut self, file: &'a DatFile, removes: bool) -> Result<Step, DatError> {
        let at = self.add_file(file);
        let mut step = Step::default();
        let mut in_file = BTreeSet::new();
        for (id, _) in file.base_entries() {
            if bookkeeping(id) {
                continue;
            }
            let hash = record_hash(&file.read(id)?);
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
    pub fn partial(&mut self, file: &'a DatFile) -> Result<Step, DatError> {
        let at = self.add_file(file);
        let mut step = Step::default();
        for (id, _) in file.base_entries() {
            if bookkeeping(id) {
                continue;
            }
            let hash = record_hash(&file.read(id)?);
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
    pub fn adds(&mut self, file: &'a DatFile) -> Result<Step, RestoreError> {
        let at = self.add_file(file);
        let mut step = Step::default();
        let added: Vec<DataId> = file
            .base_entries()
            .map(|(id, _)| id)
            .filter(|id| !bookkeeping(*id) && !self.holds(id.raw()))
            .collect();
        for id in added {
            let bytes = file.read(id)?;
            if self.cell && is_info(id.raw()) {
                let info =
                    LandblockInfo::decode_payload_in(file.era(), id, &bytes).map_err(|e| {
                        RestoreError::Info {
                            id,
                            why: e.to_string(),
                        }
                    })?;
                if !info.objects.is_empty() || !info.buildings.is_empty() {
                    step.withheld += 1;
                    continue;
                }
            }
            let hash = record_hash(&bytes);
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
    pub fn records(&mut self, file: &'a DatFile, ids: &[u32]) -> Result<Step, RestoreError> {
        let at = self.add_file(file);
        let mut step = Step::default();
        for &raw in ids {
            let id = DataId(raw);
            if file.base_entry(id).is_none() {
                return Err(RestoreError::Lacks { id });
            }
            let hash = record_hash(&file.read(id)?);
            self.note_version(raw, hash);
            self.held.insert(raw, Held::From { file: at, hash });
            step.taken += 1;
            if self.cell && is_info(raw) && self.flag_land(land_of(raw))? {
                step.flagged += 1;
            }
        }
        Ok(step)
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
    /// with no version that early is gone. It decides every record any of them holds.
    ///
    /// # Errors
    /// A record that will not read.
    pub fn up_to(&mut self, files: &[&'a DatFile], iteration: u32) -> Result<Step, DatError> {
        let first = self.files.len();
        for f in files {
            self.add_file(f);
        }
        let mut step = Step::default();
        let ids: BTreeSet<u32> = self
            .base
            .base_entries()
            .map(|(id, _)| id.raw())
            .chain(
                files
                    .iter()
                    .flat_map(|f| f.base_entries().map(|(id, _)| id.raw())),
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
                if let Some(e) = f
                    .base_entry(DataId(id))
                    .filter(|e| e.iteration <= iteration)
                {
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
                    let hash = record_hash(&self.files[at].read(DataId(id))?);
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
        Ok(step)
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
            Some(Held::From { file, .. }) => self.files[*file].base_entry(id).copied(),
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

pub mod recipe;

#[cfg(test)]
mod tests;
