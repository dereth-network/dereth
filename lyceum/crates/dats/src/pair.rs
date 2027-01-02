//! The base pairs at hand: the portal and cell files that some month's own were, whole, over which
//! the other months' are made; and with those from Throne of Destiny on their language file.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use dereth_dat::overlay::{fingerprint, is_reserved, record_hash, OverlayDir};
use dereth_dat::{pairs_in, DatFile, ModernDat, PairIterations, RetailDatStore};
use dereth_primitives::asset::ContainerEra;
use dereth_primitives::DataId;
use rayon::prelude::*;

use crate::packed;
use crate::store::Hash;

/// The folder of the hashes of the pairs' records, a file for each of their files, by its print.
const PAIRS: &str = "pairs";

/// One of a month's files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum File {
    /// Models, pictures, sounds and tables.
    Portal,
    /// The land and its rooms.
    Cell,
    /// The words and the layouts of the interface: there is none before Throne of Destiny.
    Local,
}

impl File {
    pub const ALL: [Self; 3] = [Self::Portal, Self::Cell, Self::Local];

    /// What a recipe calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Portal => "portal",
            Self::Cell => "cell",
            Self::Local => "local",
        }
    }

    /// The one a recipe calls `name`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == name)
    }
}

/// A pair's files, by [`File`]: nothing for one it has none of.
pub(crate) type Files = [Option<Arc<DatFile>>; 3];

/// A base pair in a folder, opened when it is first read.
pub(crate) struct Pair {
    folder: PathBuf,
    /// The folder of a world's own land that is laid over it.
    land: Option<PathBuf>,
    pub era: ContainerEra,
    pub iterations: PairIterations,
    files: OnceLock<Result<Files, String>>,
}

impl std::fmt::Debug for Pair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pair")
            .field("folder", &self.folder)
            .field("iterations", &self.iterations)
            .finish_non_exhaustive()
    }
}

impl Pair {
    /// The pairs in `folder`: one of each layout it holds.
    pub fn all_in(folder: &Path) -> Vec<Self> {
        let pairs = pairs_in(folder).into_iter();
        let pair = |(era, iterations)| Self {
            folder: folder.to_owned(),
            land: None,
            era,
            iterations,
            files: OnceLock::new(),
        };
        pairs.map(pair).collect()
    }

    /// It with the land in the folder `land` laid over it.
    pub fn under(&self, land: &Path) -> Self {
        Self {
            folder: self.folder.clone(),
            land: Some(land.to_owned()),
            era: self.era,
            iterations: self.iterations,
            files: OnceLock::new(),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The folder of the land that is laid over it, when that is a world's own.
    pub fn land(&self) -> Option<&Path> {
        self.land.as_deref()
    }

    /// Its files.
    ///
    /// # Errors
    /// Files that don't open, in words.
    pub fn files(&self) -> Result<&Files, String> {
        let open = || {
            let words = |e| format!("{}: {e}", self.folder.display());
            let store = match self.era {
                ContainerEra::Modern => RetailDatStore::open_dir(&self.folder),
                ContainerEra::Classic => RetailDatStore::open_classic_dir(&self.folder),
            };
            let mut store = store.map_err(words)?;
            if let Some(land) = &self.land {
                let words = |e| format!("{}: {e}", land.display());
                let over = OverlayDir::new(land).map_err(words)?;
                store = store.with_overlay(&over, None).map_err(words)?;
            }
            let local = match self.era {
                ContainerEra::Modern => {
                    let file = DatFile::open(&ModernDat::Local.in_dir(&self.folder));
                    Some(Arc::new(file.map_err(words)?))
                }
                ContainerEra::Classic => None,
            };
            let [portal, cell] = [store.portal_file(), store.cell_file()].map(Arc::clone);
            Ok([Some(portal), Some(cell), local])
        };
        let files = self.files.get_or_init(open);
        files.as_ref().map_err(Clone::clone)
    }

    /// Its file `file`.
    ///
    /// # Errors
    /// Files that don't open, and a pair that has none, in words.
    pub fn file(&self, file: File) -> Result<&Arc<DatFile>, String> {
        let none = || format!("{} has no {} file", self.folder.display(), file.name());
        self.files()?[file as usize].as_ref().ok_or_else(none)
    }
}

/// The hash of every record of one of a pair's files, to tell which records of a capture are just
/// the pair's.
pub(crate) struct Known {
    pub file: Arc<DatFile>,
    ids: Vec<u32>,
    hashes: Vec<Hash>,
}

impl Known {
    /// Those of `file`, as they are kept in `store`; the first time all of it is read for them, on
    /// every core of the pool this is called on.
    ///
    /// # Errors
    /// A record that doesn't read, and a disk that takes no more, in words.
    pub fn new(file: &Arc<DatFile>, store: &Path) -> Result<Self, String> {
        let ids = file.base_entries().map(|(id, _)| id);
        let ids: Vec<DataId> = ids.filter(|id| !is_reserved(*id)).collect();
        let print: String = fingerprint(file)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let path = store.join(PAIRS).join(print);
        let kept = std::fs::read(&path).ok();
        let kept = kept.filter(|k| k.len() == ids.len() * size_of::<Hash>());
        let hashes = if let Some(kept) = kept {
            kept.as_chunks().0.to_vec()
        } else {
            let base = file.base();
            let some = ids.par_chunks(1024).map(|ids| {
                let hash = |id: &DataId| base.read(*id).map(|bytes| record_hash(&bytes));
                ids.iter().map(hash).collect::<Result<Vec<_>, _>>()
            });
            let some = some.collect::<Result<Vec<_>, _>>();
            let all = some.map_err(|e| format!("{}: {e}", file.path().display()))?;
            let all: Vec<Hash> = all.concat();
            std::fs::create_dir_all(store.join(PAIRS))
                .and_then(|()| packed::put(&path, all.as_flattened()))
                .map_err(|e| e.to_string())?;
            all
        };
        Ok(Self {
            file: Arc::clone(file),
            ids: ids.into_iter().map(DataId::raw).collect(),
            hashes,
        })
    }

    /// The hash of the pair's own record `id`.
    pub fn hash(&self, id: DataId) -> Option<Hash> {
        let i = self.ids.binary_search(&id.raw()).ok()?;
        Some(self.hashes[i])
    }
}
