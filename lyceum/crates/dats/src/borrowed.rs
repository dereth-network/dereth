//! The files that what a world borrows from another month is read from: a capture that is at hand
//! or whose records the store keeps, or the portal file of a base pair.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use dereth_artwork::borrow::{self, Borrow, Found, Opened};
use dereth_artwork::own::Own;
use dereth_pack::borrowed::{Borrowed, PinnedFile, Source};
use dereth_primitives::asset::ContainerEra;
use dereth_primitives::DataId;

use crate::capture::Had;
use crate::month::Month;
use crate::pair::{File, Pair};
use crate::store::Records;

/// Where one of them is on this computer.
#[derive(Clone)]
pub(crate) enum Spot {
    /// A file.
    File(PathBuf),
    /// In the store, read over the portal file of this pair.
    Kept(Arc<Pair>),
    /// The portal file of this pair.
    Pair(Arc<Pair>),
}

/// The files that `own` borrows from up to `update`.
pub(crate) fn sources(own: &Own, update: &str) -> BTreeSet<Source> {
    let all = own.borrows(update).filter_map(|(_, at)| at);
    all.flat_map(|at| &at.files)
        .map(|f| f.source.clone())
        .collect()
}

/// Reads borrowed records from where their files are.
pub struct Lender {
    store: PathBuf,
    spots: BTreeMap<Source, Spot>,
    opened: Opened,
    /// What the store keeps of the captures that were read so far.
    kept: Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    records: Option<Records>,
    had: BTreeMap<String, Had>,
}

impl std::fmt::Debug for Lender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lender")
            .field("files", &self.spots.keys())
            .finish_non_exhaustive()
    }
}

impl Lender {
    pub(crate) fn new(store: PathBuf, spots: BTreeMap<Source, Spot>) -> Self {
        Self {
            store,
            spots,
            opened: Opened::default(),
            kept: Mutex::default(),
        }
    }

    /// The record `id` of `file`, for [`Own::what_makes`].
    ///
    /// # Errors
    /// A file that isn't here or doesn't read, and a record it hasn't.
    pub fn read(&self, file: &PinnedFile, id: DataId) -> Result<(ContainerEra, Vec<u8>), String> {
        let name = file.source.id();
        match self.spots.get(&file.source) {
            None => self.opened.read(file, None, id),
            Some(Spot::File(path)) => self.opened.read(file, Some(path), id),
            Some(Spot::Pair(pair)) => {
                let dat = pair.file(File::Portal)?;
                let bytes = dat.base().read(id).map_err(|e| format!("{name}: {e}"))?;
                Ok((dat.era(), bytes))
            }
            Some(Spot::Kept(pair)) => self.kept(name, pair, id),
        }
    }

    fn kept(&self, name: &str, pair: &Pair, id: DataId) -> Result<(ContainerEra, Vec<u8>), String> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = &mut *kept;
        let records = match &mut kept.records {
            Some(records) => records,
            none => {
                let open = Records::open(&self.store);
                none.insert(open.map_err(|e| e.to_string())?)
            }
        };
        if !kept.had.contains_key(name) {
            let had = Had::kept(&self.store, name, pair.iterations.portal, records);
            let had = had.ok_or_else(|| format!("what was kept of {name} is damaged"))?;
            kept.had.insert(name.to_owned(), had);
        }
        let had = &kept.had[name];
        let bytes = had.read_one(id, pair.file(File::Portal)?, records);
        Ok((had.era, bytes.map_err(|e| format!("{name}: {e}"))?))
    }
}

/// Where `b` is in `month`, whose portal file is made from the captures `from` over its pair, which
/// is the set of files `set`: what the world's lockfile says of it. The captures are read from the
/// folder `store`.
///
/// # Errors
/// As [`borrow::pin`], a capture that isn't kept, and a record that is in none of them.
pub(crate) fn find(
    store: &Path,
    month: &Month,
    (from, set): (&[&str], Option<&str>),
    b: &Borrow,
) -> Result<Borrowed, String> {
    let words = |e: std::io::Error| e.to_string();
    let pair = month.pair();
    let base = pair.file(File::Portal)?;
    let records = match from {
        [] => None,
        _ => Some(Records::open(store).map_err(words)?),
    };
    let mut captures = Vec::new();
    for id in from {
        let kept = records.as_ref();
        let had = kept.and_then(|r| Had::kept(store, id, pair.iterations.portal, r));
        let had = had.ok_or_else(|| format!("what was kept of {id} is damaged"))?;
        captures.push((*id, had));
    }
    let found = |id: DataId| {
        let Some(bytes) = month.read(File::Portal, id) else {
            return Ok(None);
        };
        let is = |read: Option<Vec<u8>>| read.as_ref() == Some(&bytes);
        let has = |had: &Had| is(had.read_one(id, base, records.as_ref()?).ok()).then_some(had.era);
        let held = captures.iter();
        let mut held =
            held.filter_map(|(name, had)| Some((has(had)?, Source::Capture((*name).into()))));
        let whole = || {
            let has = is(base.base().read(id).ok());
            Some((base.era(), Source::Set(set.filter(|_| has)?.to_owned())))
        };
        let (era, source) = held.next().or_else(whole).ok_or_else(|| {
            let id = id.raw();
            format!("{id:#010X} of that month is in none of the files it is put together from")
        })?;
        Ok(Some(Found { bytes, era, source }))
    };
    borrow::pin(b, &found)
}
