//! Spawners whose spots lie in another landblock.
//!
//! A spawner's row can name the cell its object appears at (`where_create` 4 and an `obj_cell_id`).
//! The server only spawns within the spawner's own landblock, so where a placement of the class
//! stands in any other, the object never appears, and nothing in the log says why. A spot without
//! a cell is an offset from the spawner, which is right wherever the spawner stands.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use empyrean_content::models::world::{LandblockInstance, Weenie};
use empyrean_content::WorldContent;
use empyrean_entity::enums::RegenLocationType;

/// Spawners ACE's own data places outside the landblock of their spots: the classes, the
/// landblocks of those placements, and what comes of it. A layer that has one is warned of it.
const KNOWN: [(RangeInclusive<u32>, &[u32], &str); 2] = [
    (
        72390..=72392,
        &[0x00D5, 0x00DB, 0x00E9],
        "ACE's own: only the first of the four copies of Claude's mind shows its history scene",
    ),
    (
        72744..=72744,
        &[0x462F],
        "ACE's own, and harmless: this one only speaks and never spawns",
    ),
];

/// The placed spawners of a world with a spot in another landblock, one line each.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Misplaced {
    pub errors: Vec<String>,
    /// ACE's own ([`KNOWN`]), each with what comes of it.
    pub known: Vec<String>,
}

/// The landblocks of the cells `w`'s spawner rows put their objects at.
fn spot_blocks(w: &Weenie) -> BTreeSet<u32> {
    w.weenie_properties_generator
        .iter()
        .filter(|g| g.where_create & RegenLocationType::Specific.0 != 0)
        .filter_map(|g| g.obj_cell_id.filter(|&cell| cell != 0))
        .map(|cell| cell >> 16)
        .collect()
}

fn known(i: &LandblockInstance) -> Option<&'static str> {
    KNOWN
        .iter()
        .find(|(classes, blocks, _)| {
            classes.contains(&i.weenie_class_id) && blocks.contains(&(i.obj_cell_id >> 16))
        })
        .map(|&(_, _, why)| why)
}

/// Every placed spawner in `c` with a spot in another landblock than its own.
#[must_use]
pub fn misplaced(c: &WorldContent) -> Misplaced {
    let spots: BTreeMap<u32, BTreeSet<u32>> = c
        .weenies
        .iter()
        .map(|w| (w.class_id, spot_blocks(w)))
        .filter(|(_, blocks)| !blocks.is_empty())
        .collect();
    let mut out = Misplaced::default();
    for i in &c.landblock_instances {
        let own = i.obj_cell_id >> 16;
        for block in spots.get(&i.weenie_class_id).into_iter().flatten() {
            if *block == own {
                continue;
            }
            let line = format!(
                "spawn {:#010X}: spawner {} stands in landblock {own:04X}, but has a spot in {block:04X}, where it can't spawn",
                i.guid, i.weenie_class_id
            );
            match known(i) {
                Some(why) => out.known.push(format!("{line} ({why})")),
                None => out.errors.push(line),
            }
        }
    }
    out
}
