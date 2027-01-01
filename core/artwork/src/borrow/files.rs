//! The data files that borrowed records are read from, for whoever looks them up and whoever makes
//! them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use dereth_dat::{ContainerEra, DatFile};
use dereth_pack::borrowed::{PinnedFile, Source};
use dereth_primitives::DataId;
use sha2::{Digest, Sha256};

use super::Found;

/// The portal files a month is put together from, in the order its recipe names them, its base
/// last.
#[derive(Debug, Default)]
pub struct Sources(Vec<(Source, Arc<DatFile>)>);

impl Sources {
    /// Adds the next of them.
    pub fn add(&mut self, source: Source, file: Arc<DatFile>) {
        self.0.push((source, file));
    }

    /// Where the month's record `id`, which is `bytes` there, is from: the first file that has it
    /// so.
    ///
    /// # Errors
    /// That none has, as with a record that was made for the month.
    pub fn found(&self, id: DataId, bytes: Vec<u8>) -> Result<Found, String> {
        let mut all = self.0.iter();
        let has = |f: &DatFile| f.read(id).is_ok_and(|b| b == bytes);
        let (source, file) = all.find(|(_, f)| has(f)).ok_or_else(|| {
            let id = id.raw();
            format!("{id:#010X} of that month is in none of the files it is put together from")
        })?;
        Ok(Found {
            bytes,
            era: file.era(),
            source: source.clone(),
        })
    }
}

/// Data files that stay open once one of their records was read.
#[derive(Debug, Default)]
pub struct Opened(Mutex<BTreeMap<PathBuf, Arc<DatFile>>>);

impl Opened {
    /// The record `id` of the file `path`, which is the one `file` says.
    ///
    /// # Errors
    /// A file that isn't at hand or doesn't open, and a record it hasn't.
    pub fn read(
        &self,
        file: &PinnedFile,
        path: Option<&Path>,
        id: DataId,
    ) -> Result<(ContainerEra, Vec<u8>), String> {
        let name = file.source.id();
        let path = path.ok_or_else(|| format!("{name} isn't at hand"))?;
        let mut open = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let dat = if let Some(dat) = open.get(path) {
            Arc::clone(dat)
        } else {
            let dat = DatFile::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let dat = Arc::new(dat);
            open.insert(path.to_path_buf(), Arc::clone(&dat));
            dat
        };
        drop(open);
        let bytes = dat.read(id).map_err(|e| format!("{name}: {e}"))?;
        Ok((dat.era(), bytes))
    }
}

/// The sum of the records `all`, by their numbers in order.
pub(super) fn sum<'a>(all: impl IntoIterator<Item = (u32, &'a [u8])>) -> String {
    let mut hash = Sha256::new();
    for (id, bytes) in all {
        hash.update(id.to_le_bytes());
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    let hex = |b: &u8| format!("{b:02x}");
    hash.finalize().iter().map(hex).collect()
}
