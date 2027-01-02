//! What a world brings of its own ([`dereth_artwork::own`]), made for the files of one month, to lie
//! over them in memory. None of it goes into the store or the index file: those are of the game's
//! months, and the same for every world.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use dereth_artwork::own::{Own, Without};
use dereth_dat::ModernDat;
use dereth_land_edits::land::Below;
use dereth_pack::borrowed::Source;
use dereth_pack::error::Error;
use dereth_primitives::asset::ContainerEra;
use dereth_primitives::{DataId, EraId};

use crate::borrowed::Lender;
use crate::month::Month;
use crate::pair::File;

/// The records a world brings to a month, and which of them can't be made.
#[derive(Debug, Default)]
pub struct Brought {
    /// The portal file's, by their numbers.
    pub(crate) records: BTreeMap<u32, Arc<[u8]>>,
    /// The cell file's: the land it changes.
    pub(crate) cell: BTreeMap<u32, Arc<[u8]>>,
    /// What nothing can be made of, each with its file, its line and why.
    pub wrong: Vec<Error>,
    /// What the month can't have of what the world borrows from another.
    pub without: Vec<Without>,
    /// The files it borrows from that weren't here.
    pub(crate) lacks: BTreeSet<Source>,
}

/// How a record is written follows from the files.
fn era_of(month: &Month) -> EraId {
    match month.era() {
        ContainerEra::Classic => EraId::Infiltration,
        ContainerEra::Modern => EraId::Eor,
    }
}

/// A month's files as its land is made from them, with what the world brings to its portal file.
struct Under<'a> {
    month: &'a Month,
    over: &'a Brought,
}

impl Below for Under<'_> {
    fn era(&self) -> EraId {
        era_of(self.month)
    }

    fn cell(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        Some((self.month.read(File::Cell, DataId(id))?, 1))
    }

    fn portal(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        let own = self.over.records.get(&id).map(|b| b.to_vec());
        let bytes = own.or_else(|| self.month.read(File::Portal, DataId(id)))?;
        Some((bytes, 1))
    }

    fn players_cell(&self, id: u32) -> Option<Vec<u8>> {
        self.month.of_the_pair(File::Cell, DataId(id))
    }

    fn has_cell(&self, id: u32) -> bool {
        self.month.has(File::Cell, DataId(id))
    }
}

impl Brought {
    /// What `own` brings to the month of `update`, over its files `month`; `lender` reads what it
    /// borrows from others, of whose files it hasn't got `lacks`.
    pub(crate) fn of(
        own: &Own,
        update: &str,
        month: &Month,
        (lender, lacks): (&Lender, BTreeSet<Source>),
    ) -> Self {
        let era = era_of(month);
        let below = |id| Some((month.read(File::Portal, id)?, 1));
        let others = |file: &_, id| lender.read(file, id);
        let (made, wrong, without) = own.what_makes(update, era, &below, &others);
        let records = made.into_iter().map(|m| (m.id.raw(), m.bytes.into()));
        let mut out = Self {
            records: records.collect(),
            cell: BTreeMap::new(),
            wrong,
            without,
            lacks,
        };
        if own.has_land(update) {
            let (laid, wrong) = own.what_lands(update, &Under { month, over: &out });
            out.wrong.extend(wrong);
            for l in laid {
                let of = match l.file {
                    ModernDat::Cell => &mut out.cell,
                    _ => &mut out.records,
                };
                of.insert(l.id.raw(), l.bytes.into());
            }
        }
        out
    }

    /// Its records for `file`.
    pub(crate) fn of_file(&self, file: File) -> Option<&BTreeMap<u32, Arc<[u8]>>> {
        match file {
            File::Portal => Some(&self.records),
            File::Cell => Some(&self.cell),
            File::Local => None,
        }
    }

    /// Those records of its portal file whose numbers are in `ids`.
    pub(crate) fn of_these(&self, ids: &BTreeSet<u32>) -> BTreeMap<u32, Arc<[u8]>> {
        let its = self.records.iter().filter(|(id, _)| ids.contains(id));
        its.map(|(id, bytes)| (*id, Arc::clone(bytes))).collect()
    }

    /// How many records there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len() + self.cell.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty() && self.cell.is_empty()
    }
}
