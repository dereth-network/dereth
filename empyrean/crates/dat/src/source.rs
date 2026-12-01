//! Where a [`crate::DatDatabase`] gets its files: the retail dats ([`RealDats`]) or an in-memory
//! set built by a test ([`crate::FakeDats`]).
//!
//! Nothing here is ported from ACE; it is the seam that lets the unit tier run with no dats.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_dat::{DatError, DatFile, RetailDatStore};
use dereth_primitives::ContainerEra;

use crate::database::{CachedObject, DatDatabaseType};

/// A set of dat files, by database.
pub trait DatSource: Send + Sync + fmt::Debug {
    /// Whether this source has the database at all (the high-res dat is optional).
    fn has_database(&self, db: DatDatabaseType) -> bool;

    /// Every file id in the database, ascending (ACE's `AllFiles.Keys`).
    fn file_ids(&self, db: DatDatabaseType) -> Vec<u32>;

    /// How many files the database has (ACE's `AllFiles.Count`).
    fn file_count(&self, db: DatDatabaseType) -> usize {
        self.file_ids(db).len()
    }

    /// Whether the database has `id`.
    fn contains(&self, db: DatDatabaseType, id: u32) -> bool;

    /// The raw payload of `id`, or `None` when the database has no such file.
    fn read(&self, db: DatDatabaseType, id: u32) -> Option<Vec<u8>>;

    /// The iteration that introduced `id` (the directory entry's `iter_`, ACE's
    /// `DatFile.Iteration`), or `None` when the database has no such file.
    fn file_iteration(&self, db: DatDatabaseType, id: u32) -> Option<u32>;

    /// An already-decoded object for `id`, which the cache takes in place of decoding bytes.
    /// Only a test source has these.
    fn decoded(&self, _db: DatDatabaseType, _id: u32) -> Option<CachedObject> {
        None
    }

    /// A name for log lines: the file path, or what the fake is.
    fn describe(&self, db: DatDatabaseType) -> String;

    /// Which dat set the files belong to: the later four files unless a source says otherwise.
    fn container_era(&self) -> ContainerEra {
        ContainerEra::Modern
    }

    /// The whole file's iteration from its header, which only the files from before Throne of
    /// Destiny carry; `None` otherwise (the iteration is then the `0xFFFF0001` record).
    fn header_iteration(&self, _db: DatDatabaseType) -> Option<u32> {
        None
    }

    /// Not ACE: the world's data overlay over the database, when one is laid over it.
    fn overlay(&self, _db: DatDatabaseType) -> Option<&dereth_dat::overlay::Layer> {
        None
    }

    /// Not ACE: the fingerprint of the database's base file, as an overlay names its base.
    fn base_fingerprint(&self, _db: DatDatabaseType) -> Option<[u8; 32]> {
        None
    }

    /// Not ACE: the world the data overlay belongs to, when one is laid over the files.
    fn overlay_world_key(&self) -> Option<String> {
        None
    }

    /// Not ACE: the same base files opened again with the data overlay in `overlay` over them, or
    /// the one laid over them now when `None`: what the overlay folder holds now, read afresh.
    ///
    /// # Errors
    /// The files cannot be opened again (a test's in-memory set), no overlay is named or laid
    /// over them, or the overlay is refused.
    fn reopen(&self, _overlay: Option<&Path>) -> Result<Arc<dyn DatSource>, String> {
        Err(format!(
            "{} cannot be opened again",
            self.describe(DatDatabaseType::Cell)
        ))
    }

    /// Not ACE: the portal and cell files as they are on disk, with no overlay over them, each
    /// with the file it is: what a layer laid over the world's overlay is made against. None for
    /// files that are not on disk (a test's in-memory set).
    fn base_files(&self) -> Vec<(dereth_dat::locate::ModernDat, DatFile)> {
        Vec::new()
    }
}

/// The retail dats from one directory.
///
/// The files are opened through `dereth-dat`'s process-wide table, so however many `RealDats` a
/// process makes, each file's directory is walked **once** (and a `DatManager` shared as an `Arc`
/// holds one `RealDats` anyway). Unlike `dereth-dat`'s store, there is no compiled-in directory: the
/// caller always names one.
#[derive(Debug)]
pub struct RealDats {
    dir: PathBuf,
    store: RetailDatStore,
    /// Not ACE: the world the data overlay over the files belongs to, when one is laid over them,
    /// and the folder it was read from.
    overlay_world: Option<String>,
    overlay_dir: Option<PathBuf>,
}

impl RealDats {
    /// Open the three required files under `dir`, and `client_highres.dat` when it is there
    /// (ACE opens it whenever it exists).
    ///
    /// # Errors
    ///
    /// A required file is missing or does not open.
    pub fn open(dir: &Path) -> Result<Self, DatError> {
        // Not ACE: a directory with `portal.dat` and `cell.dat` and no `client_portal.dat` is
        // the dat set from before Throne of Destiny, whose language reads the portal file answers.
        let store = if !dereth_dat::holds_modern_dats(dir) && dereth_dat::holds_classic_dats(dir) {
            RetailDatStore::open_classic_dir(dir)?
        } else {
            let store = RetailDatStore::open_dir(dir)?;
            store.grant_highres()?;
            store
        };
        Ok(Self {
            dir: dir.to_path_buf(),
            store,
            overlay_world: None,
            overlay_dir: None,
        })
    }

    /// Open the set under `dir` that a world drawn from the files of `era` reads: `portal.dat` and
    /// `cell.dat` for the files before Throne of Destiny, the later files (and `client_highres.dat`
    /// when it is there) otherwise. One folder may hold both sets; the era chooses, and a folder
    /// without the chosen set is refused rather than read as the other.
    ///
    /// # Errors
    ///
    /// A required file of that set is missing or does not open.
    pub fn open_era(dir: &Path, era: ContainerEra) -> Result<Self, DatError> {
        let store = match era {
            ContainerEra::Classic => RetailDatStore::open_classic_dir(dir)?,
            ContainerEra::Modern => {
                let store = RetailDatStore::open_dir(dir)?;
                store.grant_highres()?;
                store
            }
        };
        Ok(Self {
            dir: dir.to_path_buf(),
            store,
            overlay_world: None,
            overlay_dir: None,
        })
    }

    /// Not ACE: these files with the world's data overlay in `dir` over them, so every read is the
    /// world's: a record the overlay holds is its own, a record it deletes is not there, and its
    /// revisions are among each file's iterations. Each container must have been made against the
    /// file it lies over, and all of them for one world.
    ///
    /// # Errors
    /// The folder holds no overlay, holds base data files, or a container is refused.
    pub fn with_overlay(mut self, dir: &Path) -> Result<Self, String> {
        let folder = dereth_dat::overlay::OverlayDir::new(dir).map_err(|e| e.to_string())?;
        let key = folder
            .world_key()
            .ok_or_else(|| format!("{} holds no data overlay", dir.display()))?;
        self.store = self
            .store
            .with_overlay(&folder, Some(&key))
            .map_err(|e| e.to_string())?;
        self.overlay_world = Some(key);
        self.overlay_dir = Some(dir.to_path_buf());
        Ok(self)
    }

    /// The directory the files came from.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The portal and cell files as they are on disk, with no overlay over them: what an overlay
    /// laid over these files is made against.
    #[must_use]
    pub fn base_files(&self) -> Vec<(dereth_dat::locate::ModernDat, dereth_dat::DatFile)> {
        use dereth_dat::locate::ModernDat;
        vec![
            (ModernDat::Portal, self.store.portal().base()),
            (ModernDat::Cell, self.store.cell().base()),
        ]
    }

    fn file(&self, db: DatDatabaseType) -> Option<&DatFile> {
        match db {
            DatDatabaseType::Portal => Some(self.store.portal()),
            DatDatabaseType::Cell => Some(self.store.cell()),
            DatDatabaseType::Language => Some(self.store.local()),
            DatDatabaseType::HighRes => self.store.highres(),
        }
    }
}

impl DatSource for RealDats {
    fn has_database(&self, db: DatDatabaseType) -> bool {
        self.file(db).is_some()
    }

    fn file_ids(&self, db: DatDatabaseType) -> Vec<u32> {
        let mut ids: Vec<u32> = self
            .file(db)
            .map(|f| f.iter_ids().map(|i| i.0).collect())
            .unwrap_or_default();
        ids.sort_unstable();
        ids
    }

    fn file_count(&self, db: DatDatabaseType) -> usize {
        self.file(db).map_or(0, DatFile::len)
    }

    fn contains(&self, db: DatDatabaseType, id: u32) -> bool {
        self.file(db)
            .is_some_and(|f| f.contains(dereth_primitives::DataId(id)))
    }

    fn read(&self, db: DatDatabaseType, id: u32) -> Option<Vec<u8>> {
        let file = self.file(db)?;
        match file.read(dereth_primitives::DataId(id)) {
            Ok(bytes) => Some(bytes),
            Err(DatError::NotFound(_)) => None,
            Err(e) => {
                log::error!("{:?} dat: reading 0x{id:08X} failed: {e}", db);
                None
            }
        }
    }

    fn file_iteration(&self, db: DatDatabaseType, id: u32) -> Option<u32> {
        self.file(db)?
            .entry(dereth_primitives::DataId(id))
            .map(|e| e.iteration)
    }

    fn container_era(&self) -> ContainerEra {
        self.store.era()
    }

    fn overlay(&self, db: DatDatabaseType) -> Option<&dereth_dat::overlay::Layer> {
        self.file(db)?.layer()
    }

    fn base_fingerprint(&self, db: DatDatabaseType) -> Option<[u8; 32]> {
        Some(dereth_dat::overlay::fingerprint(self.file(db)?))
    }

    fn overlay_world_key(&self) -> Option<String> {
        self.overlay_world.clone()
    }

    fn base_files(&self) -> Vec<(dereth_dat::locate::ModernDat, DatFile)> {
        Self::base_files(self)
    }

    fn reopen(&self, overlay: Option<&Path>) -> Result<Arc<dyn DatSource>, String> {
        let dir = overlay
            .map(Path::to_path_buf)
            .or_else(|| self.overlay_dir.clone())
            .ok_or_else(|| format!("no data overlay is laid over {}", self.dir.display()))?;
        let fresh = Self::open_era(&self.dir, self.store.era())
            .map_err(|e| format!("{}: {e}", self.dir.display()))?;
        Ok(Arc::new(fresh.with_overlay(&dir).map_err(|e| {
            format!("the data overlay {}: {e}", dir.display())
        })?))
    }

    fn header_iteration(&self, db: DatDatabaseType) -> Option<u32> {
        self.file(db)?.header_iteration()
    }

    fn describe(&self, db: DatDatabaseType) -> String {
        if self.store.era() == ContainerEra::Classic {
            let file = match db {
                DatDatabaseType::Cell => dereth_dat::ClassicDat::Cell,
                _ => dereth_dat::ClassicDat::Portal,
            };
            return file.in_dir(&self.dir).display().to_string();
        }
        let file = match db {
            DatDatabaseType::Portal => dereth_dat::ModernDat::Portal,
            DatDatabaseType::Cell => dereth_dat::ModernDat::Cell,
            DatDatabaseType::Language => dereth_dat::ModernDat::Local,
            DatDatabaseType::HighRes => dereth_dat::ModernDat::HighRes,
        };
        file.in_dir(&self.dir).display().to_string()
    }
}
