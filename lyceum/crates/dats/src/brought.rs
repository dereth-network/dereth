//! What a world brings of its own ([`dereth_artwork::own`]), made for the files of one month, to lie
//! over them in memory. None of it goes into the store or the index file: those are of the game's
//! months, and the same for every world.

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_artwork::own::Own;
use dereth_pack::error::Error;
use dereth_primitives::asset::ContainerEra;
use dereth_primitives::EraId;

use crate::month::Month;
use crate::pair::File;

/// The records a world brings to a month, and which of them can't be made.
#[derive(Debug, Default)]
pub struct Brought {
    /// The portal file's, by their numbers.
    pub(crate) records: BTreeMap<u32, Arc<[u8]>>,
    /// What nothing can be made of, each with its file, its line and why.
    pub wrong: Vec<Error>,
}

impl Brought {
    /// What `own` brings to the month of `update`, over its files `month`.
    pub(crate) fn of(own: &Own, update: &str, month: &Month) -> Self {
        // How a record is written follows from the files.
        let era = match month.era() {
            ContainerEra::Classic => EraId::Infiltration,
            ContainerEra::Modern => EraId::Eor,
        };
        let below = |id| Some((month.read(File::Portal, id)?, 1));
        let (made, wrong) = own.what_makes(update, era, &below);
        let records = made.into_iter().map(|m| (m.id.raw(), m.bytes.into()));
        Self {
            records: records.collect(),
            wrong,
        }
    }

    /// How many records there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}
