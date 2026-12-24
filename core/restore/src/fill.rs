//! The records a month's files name and lack, filled from the files that hold them.
//!
//! A step takes records one at a time, so a month can end with one that names another it doesn't
//! hold. What one player was sent carries a block's info but only the rooms that player came near,
//! and a record whose every version is later than the month is dropped while the older one naming
//! it stays. The game can't draw or walk into a room its info claims and its file lacks.
//!
//! [`Composer::fill`] runs after a month's last step and changes nothing the steps decided:
//!
//! - **Rooms:** each room a landblock info claims (`LLLL0100` and up, as many as its count), where the
//!   block's land says it has an info. A block whose rooms were taken out can keep its old info with
//!   the land's flag for it cleared; nothing reads that info, so it claims nothing.
//! - **Models and pictures:** each model a setup is made of, and a picture for each texture none of
//!   whose pictures the month holds, with what a filled model goes on to name. A texture's
//!   larger picture can be in the high-resolution file alone, so one it lacks beside one it holds is
//!   no gap. The models, setups, pictures and environments of filled rooms count too: the portal
//!   file's fill is given them ([`Fill::named`]).
//!
//! Each comes from the earliest version among the files given and the base: by its entry's
//! iteration in files from Throne of Destiny on, else by its file's. A room comes from a file whose
//! info for the block is the month's own when one holds it, since the rooms under another info may
//! be laid out another way.

use std::collections::{BTreeMap, BTreeSet};

use dereth_assets::{Decode as _, EnvCell, GfxObj, Setup, Surface, SurfaceTexture};
use dereth_dat::overlay::{base_iterations, record_hash};
use dereth_dat::{ContainerEra, DatError, DatFile};
use dereth_primitives::DataId;

use crate::{is_info, land_of, Composer, Held};

/// The first room of a landblock, by the low half of its id.
const FIRST_ROOM: u32 = 0x100;

/// The most rooms a landblock has ids for.
const MOST_ROOMS: u32 = 0xFFFE - FIRST_ROOM;

/// A record the month named and lacked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filled {
    pub id: DataId,
    /// The record that names it: a room's landblock info, a model's setup, a picture's texture.
    pub named_by: DataId,
    /// The file it came from, by the name it was given; `None` for the base.
    pub from: Option<String>,
    /// A room from a file whose info for the block isn't the month's.
    pub other_info: bool,
}

/// What a month's file named and lacked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fill {
    /// What was filled, in the order of the ids.
    pub filled: Vec<Filled>,
    /// What none of the files holds: the record, and the one that names it.
    pub lacking: Vec<(DataId, DataId)>,
    /// What the filled rooms name in the portal file: the record, and the room.
    pub named: Vec<(DataId, DataId)>,
    /// What the build went on without, a line each: a picture whose image file isn't to hand.
    pub without: Vec<String>,
}

/// `items` in words, each once, with how many times it is there where that is more than one.
fn counted(items: impl Iterator<Item = String>) -> String {
    let mut n: BTreeMap<String, usize> = BTreeMap::new();
    for i in items {
        *n.entry(i).or_default() += 1;
    }
    let each: Vec<String> = n
        .into_iter()
        .map(|(i, n)| if n == 1 { i } else { format!("{i} ({n})") })
        .collect();
    each.join(", ")
}

/// `n` missing rooms or records.
fn missing(cell: bool, n: usize) -> String {
    let what = if cell { "room" } else { "record" };
    let s = if n == 1 { "" } else { "s" };
    format!("{n} missing {what}{s}")
}

/// How a fill's lines name `id`: a room by its landblock, any other record by its own id.
fn place(cell: bool, id: DataId) -> String {
    if cell {
        format!("{:04X}", id.raw() >> 16)
    } else {
        format!("{:08X}", id.raw())
    }
}

impl Fill {
    /// What was filled in the file `name` (`portal`, `cell`), a line for each file it came from,
    /// then what the build went on without.
    #[must_use]
    pub fn lines(&self, name: &str) -> Vec<String> {
        let cell = name == "cell";
        let mut by_file: BTreeMap<&str, Vec<&Filled>> = BTreeMap::new();
        for f in &self.filled {
            let from = f.from.as_deref().unwrap_or("the base pair");
            by_file.entry(from).or_default().push(f);
        }
        by_file
            .into_iter()
            .map(|(from, all)| {
                let other = match all.iter().filter(|f| f.other_info).count() {
                    0 => String::new(),
                    n => format!("; {n} under another landblock info"),
                };
                let which = counted(all.iter().map(|f| place(cell, f.id)));
                format!(
                    "{name}: {} filled from {from}: {which}{other}",
                    missing(cell, all.len())
                )
            })
            .chain(self.without.iter().map(|w| format!("{name}: {w}")))
            .collect()
    }

    /// What none of the files holds, in one line for the file `name`; `None` where nothing is
    /// left.
    #[must_use]
    pub fn lacks(&self, name: &str) -> Option<String> {
        let cell = name == "cell";
        (!self.lacking.is_empty()).then(|| {
            format!(
                "{name}: {} in none of the restore's files: {}",
                missing(cell, self.lacking.len()),
                counted(self.lacking.iter().map(|(id, _)| place(cell, *id)))
            )
        })
    }
}

/// The rooms the landblock info `bytes` claims: its second word.
fn claimed(bytes: &[u8]) -> u32 {
    bytes
        .get(4..8)
        .and_then(|b| b.try_into().ok())
        .map_or(0, u32::from_le_bytes)
        .min(MOST_ROOMS)
}

/// Whether the land record `bytes` says its block has an info: its second word.
fn has_info(bytes: &[u8]) -> bool {
    bytes.get(4..8).is_some_and(|b| b != [0; 4])
}

/// The records `bytes`, the record `id`, needs beside it: each a set of which one is enough. A
/// record of another type, or one that won't decode, needs none.
fn needs(era: ContainerEra, id: DataId, bytes: &[u8]) -> Vec<Vec<DataId>> {
    let each = |ids: Vec<DataId>| ids.into_iter().map(|i| vec![i]).collect();
    match id.raw() >> 24 {
        0x01 => {
            GfxObj::decode_payload_in(era, id, bytes).map_or_else(|_| vec![], |g| each(g.surfaces))
        }
        0x02 => Setup::decode_payload_in(era, id, bytes).map_or_else(|_| vec![], |s| each(s.parts)),
        0x05 if era == ContainerEra::Modern => SurfaceTexture::decode_payload_in(era, id, bytes)
            .map_or_else(|_| vec![], |t| vec![t.source_levels]),
        0x08 => Surface::decode_payload_in(era, id, bytes).map_or_else(
            |_| vec![],
            |s| {
                each(
                    s.orig_texture_id
                        .into_iter()
                        .chain(s.orig_palette_id)
                        .collect(),
                )
            },
        ),
        _ => vec![],
    }
}

/// What the room `id`, the record `bytes`, names in the portal file, each with the room: its
/// environment, its surfaces and what stands in it.
fn of_room(era: ContainerEra, id: DataId, bytes: &[u8]) -> Vec<(DataId, DataId)> {
    EnvCell::decode_payload_in(era, id, bytes).map_or_else(
        |_| vec![],
        |c| {
            [c.environment]
                .into_iter()
                .chain(c.surfaces)
                .chain(c.static_objects.into_iter().map(|s| s.id))
                .map(|n| (n, id))
                .collect()
        },
    )
}

/// The files a gap can be filled from, the base last, each with its iteration.
struct Sources<'a, 'n> {
    files: Vec<(Option<&'n str>, &'a DatFile, u32)>,
    /// The hash of each file's info for a block, read as asked for.
    infos: BTreeMap<(usize, u32), Option<[u8; 32]>>,
}

impl<'a> Sources<'a, '_> {
    /// The file holding the earliest version of `id`, one whose info `info` hashes the same first
    /// where that is given; and whether its info is another.
    fn earliest(
        &mut self,
        id: DataId,
        info: Option<(u32, [u8; 32])>,
    ) -> Result<Option<(usize, bool)>, DatError> {
        let mut best = None;
        for (at, (_, f, file_iteration)) in self.files.iter().enumerate() {
            let Some(entry) = f.base_entry(id) else {
                continue;
            };
            let other = match info {
                None => false,
                Some((block, month)) => {
                    let its = match self.infos.get(&(at, block)) {
                        Some(h) => *h,
                        None => {
                            let block_info = DataId(block);
                            let h = match f.base_entry(block_info) {
                                Some(_) => Some(record_hash(&f.read(block_info)?)),
                                None => None,
                            };
                            self.infos.insert((at, block), h);
                            h
                        }
                    };
                    its != Some(month)
                }
            };
            let rank = (other, entry.iteration, *file_iteration, at);
            if best.is_none_or(|b| rank < b) {
                best = Some(rank);
            }
        }
        Ok(best.map(|(other, _, _, at)| (at, other)))
    }
}

impl<'a> Composer<'a> {
    /// Fill what the month's records name and it lacks (this module's own words say what counts)
    /// from the base and `files`, each with the name to report it by. `named` is what the filled
    /// rooms of the month's cell file name, for its portal file ([`Fill::named`]).
    ///
    /// # Errors
    /// A record that will not read.
    pub fn fill(
        &mut self,
        files: &[(&str, &'a DatFile)],
        named: &[(DataId, DataId)],
    ) -> Result<Fill, DatError> {
        let first = self.files.len();
        for (_, f) in files {
            self.add_file(f);
        }
        let mut sources = Sources {
            files: files
                .iter()
                .map(|&(name, f)| (Some(name), f))
                .chain([(None, self.base)])
                .map(|(name, f)| (name, f, base_iterations(f).into_iter().max().unwrap_or(0)))
                .collect(),
            infos: BTreeMap::new(),
        };
        let mut out = Fill::default();
        // The records whose names are still to be looked up. A filled model or picture joins them.
        let mut left: Vec<u32> = self
            .base
            .base_entries()
            .map(|(id, _)| id.raw())
            .chain(self.held.keys().copied())
            .filter(|&id| match id >> 24 {
                _ if self.cell => is_info(id),
                kind => matches!(kind, 0x02 | 0x05),
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .rev()
            .collect();
        let mut named = named.iter();
        loop {
            let by;
            let (wanted, info) = if let Some(&(id, room)) = named.next() {
                by = room.raw();
                (vec![vec![id]], None)
            } else if let Some(next) = left.pop() {
                by = next;
                let Some(bytes) = self.current(by)? else {
                    continue;
                };
                if self.cell {
                    if !self.current(land_of(by))?.is_some_and(|l| has_info(&l)) {
                        continue;
                    }
                    let block = by & 0xFFFF_0000;
                    let rooms =
                        (0..claimed(&bytes)).map(|k| vec![DataId(block | (FIRST_ROOM + k))]);
                    (rooms.collect(), Some((by, record_hash(&bytes))))
                } else {
                    (needs(self.base.era(), DataId(by), &bytes), None)
                }
            } else {
                break;
            };
            for any in wanted {
                if any.iter().any(|id| id.raw() == 0 || self.holds(id.raw())) {
                    continue;
                }
                let mut found = None;
                for &id in &any {
                    if let Some((at, other_info)) = sources.earliest(id, info)? {
                        found = Some((id, at, other_info));
                        break;
                    }
                }
                let Some((id, at, other_info)) = found else {
                    out.lacking.extend(any.first().map(|&id| (id, DataId(by))));
                    continue;
                };
                let (name, file, _) = sources.files[at];
                let raw = id.raw();
                let bytes = file.read(id)?;
                if name.is_some() {
                    let hash = record_hash(&bytes);
                    let from = Held::From {
                        file: first + at,
                        hash,
                    };
                    self.held.insert(raw, from);
                } else {
                    self.held.remove(&raw);
                }
                out.filled.push(Filled {
                    id,
                    named_by: DataId(by),
                    from: name.map(str::to_owned),
                    other_info,
                });
                if self.cell {
                    out.named.extend(of_room(file.era(), id, &bytes));
                } else {
                    // A model goes on to name its surfaces.
                    left.push(raw);
                }
            }
        }
        out.filled.sort_by_key(|f| f.id);
        out.named.sort_unstable();
        out.named.dedup_by_key(|(id, _)| *id);
        out.lacking.sort_unstable();
        out.lacking.dedup_by_key(|(id, _)| *id);
        Ok(out)
    }
}
