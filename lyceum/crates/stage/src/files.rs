//! The data files a view reads.
//!
//! Every month of a world has its own, so which files to read is the host's to say, and may
//! change while the view stands ([`crate::Stage::read`]). The view asks for a record by its
//! number and decodes it itself, in the layout of the record's own era.

use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use dereth_assets::Decode;
use dereth_dat::{ContainerEra, RetailDatStore};
use dereth_primitives::{DataId, Vec3};

/// The data files of a month, or anything that answers as they do: a draft's own records laid
/// over them in memory, say. Read from many threads at once.
pub trait Files: Send + Sync {
    /// A record of the portal file: a model, a surface, the region.
    fn portal(&self, id: DataId) -> Option<Vec<u8>>;
    /// A record of the cell file: a landblock's land, what stands on it, a room.
    fn cell(&self, id: DataId) -> Option<Vec<u8>>;
    /// Which layout the portal record `id` is in.
    fn era(&self, id: DataId) -> ContainerEra;
    /// Which layout the cell file's records are in.
    fn cell_era(&self) -> ContainerEra;
}

/// The records some data files have otherwise than others: with other bytes, or only one of them
/// has them. Each list is in the order of the numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    pub portal: Vec<DataId>,
    pub cell: Vec<DataId>,
}

impl Changed {
    /// Whether the portal record `id` is among them.
    pub(crate) fn portal(&self, id: DataId) -> bool {
        self.portal.binary_search(&id).is_ok()
    }

    /// These, and those of `other`.
    pub(crate) fn with(&self, other: &Self) -> Self {
        let both = |a: &[DataId], b: &[DataId]| {
            let mut all = [a, b].concat();
            all.sort_unstable();
            all.dedup();
            all
        };
        Self {
            portal: both(&self.portal, &other.portal),
            cell: both(&self.cell, &other.cell),
        }
    }
}

/// Files that remember which portal records were asked of them, there or not.
pub(crate) struct Noted<'a> {
    files: &'a dyn Files,
    asked: &'a Mutex<HashSet<DataId>>,
}

impl<'a> Noted<'a> {
    pub fn new(files: &'a dyn Files, asked: &'a Mutex<HashSet<DataId>>) -> Self {
        Self { files, asked }
    }
}

impl Files for Noted<'_> {
    fn portal(&self, id: DataId) -> Option<Vec<u8>> {
        held(self.asked).insert(id);
        self.files.portal(id)
    }

    fn cell(&self, id: DataId) -> Option<Vec<u8>> {
        self.files.cell(id)
    }

    fn era(&self, id: DataId) -> ContainerEra {
        self.files.era(id)
    }

    fn cell_era(&self) -> ContainerEra {
        self.files.cell_era()
    }
}

/// What `m` keeps, whatever became of the thread that had it last.
pub(crate) fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Files for RetailDatStore {
    fn portal(&self, id: DataId) -> Option<Vec<u8>> {
        self.read_portal(id).ok()
    }

    fn cell(&self, id: DataId) -> Option<Vec<u8>> {
        self.read_cell(id).ok()
    }

    fn era(&self, id: DataId) -> ContainerEra {
        self.era_of(id)
    }

    fn cell_era(&self) -> ContainerEra {
        Self::era(self)
    }
}

/// The portal record `id`, decoded; nothing when it isn't there or doesn't read.
pub fn portal<T: Decode>(files: &dyn Files, id: DataId) -> Option<T> {
    T::decode_payload_in(files.era(id), id, &files.portal(id)?).ok()
}

/// The cell record `id`, decoded; nothing when it isn't there or doesn't read.
pub fn cell<T: Decode>(files: &dyn Files, id: DataId) -> Option<T> {
    T::decode_payload_in(files.cell_era(), id, &files.cell(id)?).ok()
}

/// A vector of the data files as the view's arithmetic takes it.
pub const fn v3(v: Vec3) -> glam::Vec3 {
    glam::Vec3::new(v.x, v.y, v.z)
}
