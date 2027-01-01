//! The captures: single data files, whole or in part, that somebody's client had on a day, from
//! which the months' files are put together.
//!
//! One is read once: which records it has, of which iteration, and which version of each, whose
//! bytes the store keeps. The file itself isn't needed any more then, for this month or another.
//! It is data from a stranger, so it is read only when it is, byte for byte, the file the list of
//! captures names, and nothing of it is ever run or trusted to be well formed.

use std::fmt;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use dereth_dat::container::{CELL_DATFILE, LOCAL_DATFILE, PORTAL_DATFILE};
use dereth_dat::decompose::WorldRecords;
use dereth_dat::overlay::record_hash;
use dereth_dat::{BtEntry, DatError, DatFile};
use dereth_datfetch::sources::FileSource;
use dereth_primitives::asset::ContainerEra;
use dereth_primitives::DataId;
use dereth_restore::Capture;
use rayon::prelude::*;
use sha2::{Digest as _, Sha256};

use crate::packed::{self, Reader};
use crate::pair::{File, Known};
use crate::store::{Hash, Records, Spot, Writer, CAPTURES};

const MAGIC: [u8; 8] = *b"ly-capt2";
/// Where a version is that is just the pair's.
const PAIRS: u32 = u32::MAX;
/// How many records are read before what they brought is kept.
const TOGETHER: usize = 1 << 14;

/// A record of a capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    id: u32,
    iteration: u32,
    /// Where its bytes are kept; nothing when they are the pair's own.
    spot: Option<Spot>,
}

/// What a capture has.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Had {
    pub era: ContainerEra,
    pub file: File,
    /// The newest iteration it says it is of.
    iteration: u32,
    rows: Vec<Row>,
}

/// Which of a month's files the data file at `path` is, by what it says itself.
///
/// # Errors
/// What isn't one, in words.
pub(crate) fn which(path: &Path) -> Result<File, String> {
    let said = DatFile::read_iterations(path).map_err(|e| e.to_string())?;
    match said.data_set {
        PORTAL_DATFILE => Ok(File::Portal),
        CELL_DATFILE => Ok(File::Cell),
        LOCAL_DATFILE => Ok(File::Local),
        _ => Err("it isn't a portal, cell or language file".to_owned()),
    }
}

/// Whether the file at `path` is, byte for byte, the one `named`.
///
/// # Errors
/// A file that doesn't read, in words; and that `stops` said to stop.
pub(crate) fn is_the_one(
    path: &Path,
    named: &FileSource,
    stops: &dyn Fn() -> bool,
) -> Result<bool, String> {
    let words = |e: std::io::Error| e.to_string();
    let mut file = std::fs::File::open(path).map_err(words)?;
    if file.metadata().map_err(words)?.len() != named.size {
        return Ok(false);
    }
    let mut hash = Sha256::new();
    let mut part = vec![0; 1 << 22];
    loop {
        if stops() {
            return Err("it was canceled".to_owned());
        }
        let n = file.read(&mut part).map_err(words)?;
        if n == 0 {
            break;
        }
        hash.update(&part[..n]);
    }
    let said: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let named = named.sha256.as_deref();
    Ok(named.is_some_and(|n| said.eq_ignore_ascii_case(n)))
}

impl Had {
    /// Reads the capture at `path`, whose months are made over `pair`, and keeps every version of
    /// it that isn't the pair's, on every core of the pool it is called on.
    ///
    /// # Errors
    /// A record that doesn't read, a disk that takes no more, and that `stops` said to stop.
    pub fn read(
        path: &Path,
        pair: &Known,
        file: File,
        kept: &mut Writer,
        stops: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        let from = DatFile::open(path).map_err(|e| e.to_string())?;
        if from.era() != pair.file.era() {
            return Err("its format doesn't match the base DAT files".to_owned());
        }
        let ids: Vec<(DataId, u32)> = from
            .base_entries()
            .map(|(id, e)| (id, e.iteration))
            .collect();
        let mut rows = Vec::with_capacity(ids.len());
        for some in ids.chunks(TOGETHER) {
            if stops() {
                return Err("it was canceled".to_owned());
            }
            let read = |(id, iteration): &(DataId, u32)| {
                let bytes = from.read(*id)?;
                let hash = record_hash(&bytes);
                let new = pair.hash(*id) != Some(hash);
                Ok::<_, DatError>((id.raw(), *iteration, new.then_some((hash, bytes))))
            };
            let read: Result<Vec<_>, _> = some.par_iter().map(read).collect();
            for (id, iteration, new) in read.map_err(|e| e.to_string())? {
                let spot = new.map(|(hash, bytes)| kept.keep(hash, &bytes));
                rows.push(Row {
                    id,
                    iteration,
                    spot: spot.transpose().map_err(|e| e.to_string())?,
                });
            }
        }
        kept.finish().map_err(|e| e.to_string())?;
        Ok(Self {
            era: from.era(),
            file,
            iteration: from.iteration(),
            rows,
        })
    }

    /// The record `id` of it, whose pair's own file is `pair`.
    ///
    /// # Errors
    /// One it hasn't, or that doesn't read.
    pub fn read_one(
        &self,
        id: DataId,
        pair: &DatFile,
        kept: &Records,
    ) -> Result<Vec<u8>, DatError> {
        match self.row(id).ok_or(DatError::NotFound(id))?.spot {
            Some(spot) => Ok(kept.read(spot)?),
            None => pair.base().read(id),
        }
    }

    fn row(&self, id: DataId) -> Option<&Row> {
        let i = self.rows.binary_search_by_key(&id.raw(), |r| r.id).ok()?;
        Some(&self.rows[i])
    }

    /// Keeps what the capture `id` has, for months over a pair whose file is of iteration `base`.
    ///
    /// # Errors
    /// A disk that takes no more.
    pub fn keep(&self, store: &Path, id: &str, base: u32) -> std::io::Result<()> {
        let mut w = packed::Writer::new();
        w.number(u32::from(self.era == ContainerEra::Modern));
        w.number(self.file as u32);
        w.number(self.iteration);
        let column = |of: fn(&Row) -> u32| self.rows.iter().map(of);
        w.column(column(|r| r.id));
        w.column(column(|r| r.iteration));
        w.column(column(|r| r.spot.map_or(PAIRS, |s| s.at)));
        w.column(column(|r| r.spot.map_or(0, |s| s.size)));
        let path = Self::path(store, id, base);
        std::fs::create_dir_all(store.join(CAPTURES))?;
        packed::put(&path, &w.finish(MAGIC)?)
    }

    /// Where what the capture `id` has is kept, in the store's folder.
    pub fn path(store: &Path, id: &str, base: u32) -> PathBuf {
        store.join(CAPTURES).join(format!("{id}.{base}"))
    }

    /// What was kept of the capture `id`; nothing when that wasn't read, or not over that pair.
    pub fn kept(store: &Path, id: &str, base: u32, records: &Records) -> Option<Self> {
        let mut r = Reader::open(&Self::path(store, id, base), MAGIC)?;
        let era = match r.number()? {
            0 => ContainerEra::Classic,
            _ => ContainerEra::Modern,
        };
        let file = *File::ALL.get(r.number()? as usize)?;
        let iteration = r.number()?;
        let [ids, iterations, ats, sizes] = [r.column()?, r.column()?, r.column()?, r.column()?];
        let rows = ids.iter().zip(iterations).zip(ats.iter().zip(sizes));
        let rows: Vec<Row> = rows
            .map(|((&id, iteration), (&at, size))| Row {
                id,
                iteration,
                spot: (at != PAIRS).then_some(Spot { at, size }),
            })
            .collect();
        let whole = ats.len() == ids.len() && rows.len() == ids.len();
        let sound = rows.is_sorted_by(|a, b| a.id < b.id)
            && rows.iter().all(|r| r.spot.is_none_or(|s| records.has(s)));
        (whole && sound).then_some(Self {
            era,
            file,
            iteration,
            rows,
        })
    }
}

/// A capture that was read, as the steps of a recipe take it.
pub(crate) struct Kept<'a> {
    pub had: Had,
    pub pair: &'a Known,
    pub writer: &'a Writer,
    pub records: &'a Records,
}

impl fmt::Debug for Kept<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Kept")
            .field("records", &self.had.rows.len())
            .finish_non_exhaustive()
    }
}

impl Kept<'_> {
    fn entry_of(&self, row: &Row) -> BtEntry {
        let size = match row.spot {
            Some(spot) => spot.size,
            None => (self.pair.file.base_entry(DataId(row.id))).map_or(0, |e| e.size),
        };
        BtEntry {
            bits: 0,
            id: row.id,
            offset: 0,
            size,
            date: 0,
            iteration: row.iteration,
        }
    }
}

impl WorldRecords for Kept<'_> {
    fn entries(&self) -> Vec<(DataId, BtEntry)> {
        let rows = self.had.rows.iter();
        rows.map(|r| (DataId(r.id), self.entry_of(r))).collect()
    }

    fn entry(&self, id: DataId) -> Option<BtEntry> {
        self.had.row(id).map(|r| self.entry_of(r))
    }

    fn read(&self, id: DataId) -> Result<Vec<u8>, DatError> {
        self.had.read_one(id, &self.pair.file, self.records)
    }

    /// None: a month's come from its pair.
    fn iterations(&self) -> Vec<u32> {
        Vec::new()
    }
}

impl Capture for Kept<'_> {
    fn era(&self) -> ContainerEra {
        self.had.era
    }

    fn iteration(&self) -> u32 {
        self.had.iteration
    }

    fn hash(&self, id: DataId) -> Result<Hash, DatError> {
        let row = self.had.row(id).ok_or(DatError::NotFound(id))?;
        let known = match row.spot {
            Some(spot) => self.writer.hash(spot),
            None => self.pair.hash(id),
        };
        known.ok_or(DatError::NotFound(id))
    }
}
