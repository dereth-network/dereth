//! What the edits of a landblock put there that the files below don't have: a month's files have no
//! model or surface of a later one, and nobody would see it there.

use std::collections::{BTreeMap, BTreeSet};

use dereth_assets::world::EnvCell;
use dereth_assets::Decode;
use dereth_pack::error::Loc;
use dereth_primitives::{DataId, EraId};

use crate::named::RecordRef;
use crate::rows::LandblockEdits;

/// That the month has no `what` of the number `id`.
#[must_use]
pub fn no(what: &str, id: DataId) -> String {
    format!("this month has no {what} {:#010X}", id.raw())
}

/// Each row of `e` that puts something there that the files don't have, and what that is. `has` is
/// whether the portal file has a record, and `number` that of a model of the packs' own, by its
/// symbol.
pub fn rows<'a>(
    e: &'a LandblockEdits,
    has: &dyn Fn(DataId) -> bool,
    number: &dyn Fn(&str) -> Option<DataId>,
) -> Vec<(&'a Loc, String)> {
    let mut out = Vec::new();
    let mut check = |at: &'a Loc, what: &str, id: DataId| {
        if !has(id) {
            out.push((at, no(what, id)));
        }
    };
    let mut unnamed = Vec::new();
    for s in &e.statics {
        match &s.item.model {
            RecordRef::Id(id) => check(&s.at, "model", *id),
            RecordRef::Symbol(sym) if !number(sym).is_some_and(has) => {
                unnamed.push((&s.at, format!("this month has no model called {sym}")));
            }
            RecordRef::Symbol(_) => {}
        }
    }
    for d in &e.drops {
        for id in &d.item.models {
            check(&d.at, "model", *id);
        }
    }
    for s in &e.cell_adds {
        check(&s.at, "model", s.item.model);
    }
    for c in &e.cells {
        for s in &c.item.statics {
            check(&c.at, "model", s.model);
        }
        for id in &c.item.surfaces {
            check(&c.at, "surface", *id);
        }
    }
    for c in &e.replaces {
        for id in &c.item.surfaces {
            check(&c.at, "surface", *id);
        }
    }
    unnamed.extend(out);
    unnamed
}

/// Each building and dungeon that `e` copies from the player's own files with something in it that
/// the files below don't have, and the first such thing: those may be of a later month. `rooms` are
/// the cells its rooms were given, by their names, and `cell` the record of one.
pub fn copies<'a>(
    e: &'a LandblockEdits,
    era: EraId,
    rooms: &BTreeMap<String, u16>,
    cell: &dyn Fn(u32) -> Option<&'a [u8]>,
    has: &dyn Fn(DataId) -> bool,
) -> Vec<(&'a Loc, String)> {
    let lacks = |name: &str| {
        let prefix = format!("{name}-room-");
        let mut ids = BTreeSet::new();
        for (_, n) in rooms.iter().filter(|(room, _)| room.starts_with(&prefix)) {
            let id = DataId((u32::from(e.landblock) << 16) | u32::from(*n));
            let room = cell(id.raw()).and_then(|b| EnvCell::decode_payload_for(era, id, b).ok());
            let Some(room) = room else { continue };
            ids.insert(room.environment);
            ids.extend(room.surfaces.iter().copied());
            ids.extend(room.static_objects.iter().map(|s| s.id));
        }
        ids.into_iter().find(|id| !has(*id))
    };
    let drops = e.drops.iter().filter(|d| d.item.from_files);
    let drops = drops.map(|d| (&d.at, &d.item.name));
    let dungeons = e.dungeon_copies.iter().filter(|d| d.item.from_files);
    let dungeons = dungeons.map(|d| (&d.at, &d.item.name));
    (drops.chain(dungeons))
        .filter_map(|(at, name)| {
            let id = lacks(name)?;
            let why = format!("this month has no {:#010X}, which is part of it", id.raw());
            Some((at, why))
        })
        .collect()
}
