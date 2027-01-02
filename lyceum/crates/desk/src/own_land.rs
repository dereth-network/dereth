//! The land that an update of the world's own changes. Nobody publishes its files: what they have
//! otherwise is found by laying them beside those of the month before, and before both are here by
//! what the update says it changes.

use std::collections::{BTreeMap, BTreeSet};

use lyceum_annals::Annals;
use lyceum_dats::{Changes, File, LandDid, Months};

use crate::files::both_of;
use crate::map::changed::Changed;

/// Whether the month at `at` is an update over another world's month, so that its land is its own.
pub(crate) fn is_own(annals: &Annals, at: usize) -> bool {
    annals.begun.is_some() && annals.layers.get(at).is_some_and(|l| !l.others)
}

/// The land the update at `at` changes, and whether the files say what was done to it: nothing is
/// known but that the update has a file for it, where those aren't here or can't have it. No question
/// for a frame.
pub(crate) fn changed(annals: &Annals, months: &Months, at: usize) -> (Changed, BTreeSet<u16>) {
    let did = both_of(months, at).map(|(before, now)| {
        let did = Changes::between(Some(&before), &now);
        Changed::of(did.of(File::Cell), Some((&before, &now)))
    });
    let mut all: BTreeMap<u16, LandDid> = did.iter().flat_map(Changed::all).collect();
    let known = all.keys().copied().collect();
    for l in annals.landblocks(at) {
        all.entry(l.block).or_insert_with(|| {
            let mut did = LandDid::default();
            match l.dungeon {
                Some(_) => did.rooms.new = 1,
                None => did.ground = true,
            }
            did
        });
    }
    (Changed::made(all.into_iter().collect()), known)
}
