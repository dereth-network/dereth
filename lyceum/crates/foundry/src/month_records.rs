//! A world that starts from a month of another has what that month's files have, and what it brings
//! itself: what of the player's own files is of a later month isn't there, and a server for the
//! month would refuse it.

use std::collections::{BTreeMap, HashSet};

use dereth_dat::ModernDat;
use dereth_land_edits::lacks;
use dereth_primitives::DataId;

use crate::compile::{covered, Compiled};
use crate::dats::DatSet;
use crate::edit::Session;
use crate::symbol::Kind;

/// The portal's two files.
const PORTAL: [ModernDat; 2] = [ModernDat::Portal, ModernDat::HighRes];

/// The records of the portal's files under the packs of `c`, by their ids.
pub(crate) fn of(c: &Compiled, base: &DatSet) -> HashSet<u32> {
    let mut all = HashSet::new();
    for t in PORTAL {
        let gone = covered(&c.tombstones, t);
        let ids = base.file(t).into_iter().flat_map(|f| f.iter_ids());
        all.extend(ids.map(DataId::raw).filter(|id| !gone(*id)));
        all.extend(c.imported.get(&t).into_iter().flat_map(BTreeMap::keys));
    }
    all
}

impl Session {
    /// Whether the world starts from a month of another.
    #[must_use]
    pub fn is_begun(&self) -> bool {
        self.month().is_some()
    }

    /// Whether the world has record `id` of the portal's files: in a world that starts from a month,
    /// the month has it or a pack brings it. Any other world is taken to have all there are.
    #[must_use]
    pub fn has_record(&self, id: DataId) -> bool {
        self.month().is_none_or(|month| {
            let records = &self.compiled().records;
            let brought = |t| (records.get(t)).is_some_and(|r| r.contains_key(&id.raw()));
            month.contains(&id.raw()) || PORTAL.iter().any(brought)
        })
    }

    /// What the packs put in the world that its month doesn't have, each with its landblock.
    pub(crate) fn strangers(&self) -> Vec<(u16, String)> {
        if !self.is_begun() {
            return Vec::new();
        }
        let c = self.compiled();
        let has = |id| self.has_record(id);
        let number = |symbol: &str| c.lock.get(Kind::Setup, symbol).map(DataId);
        let cells = c.records.get(&ModernDat::Cell);
        let cell = |id: u32| cells?.get(&id).map(|s| &*s.bytes);
        let none = BTreeMap::new();
        let mut out = Vec::new();
        for e in self.packs().iter().flat_map(|p| &p.edits) {
            let rooms = c.rooms.get(&e.landblock).unwrap_or(&none);
            let copies = lacks::copies(e, self.base().era, rooms, &cell, &has);
            let all = lacks::rows(e, &has, &number).into_iter().chain(copies);
            out.extend(all.map(|(_, why)| (e.landblock, why)));
        }
        out
    }
}
