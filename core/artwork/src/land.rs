//! A world's own land as its updates bring it: what the packs' `edits/` say of landblocks, and the
//! records that makes of a month's files ([`dereth_land_edits`]).
//!
//! What an update changes holds for its month and every later one, as its records do. All of them up
//! to a month are made into land at once: a row names a static or a building by its place in the
//! month's own files, whatever an earlier update did to the others, and where two set one thing the
//! later one stands. So it is as the world builder shows it.
//!
//! Only a world that begins at a month of another has such land: the months it begins in stay as
//! they are. A world on a land of its own has its packs' edits in the land that is built for it.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_dat::ModernDat;
use dereth_land_edits::drops::{instance_symbol, room_name};
use dereth_land_edits::lacks;
use dereth_land_edits::land::{self, cell_symbol, Below, Land, PackEdits};
use dereth_land_edits::rows::{parse_edits, parse_scenery, LandblockEdits, SceneryEdits};
use dereth_pack::conflict::Override;
use dereth_pack::error::{Error, Loc};
use dereth_pack::lineage::Lineage;
use dereth_primitives::DataId;

use crate::own::{WorldLock, LOCK};
use crate::symbol::Kind;

/// So many rows are left out of a month's land, each of which has the rest made anew, before none
/// of it is made.
const MOST_LEFT_OUT: usize = 200;

const STAYS: &str =
    "the land of this month stays as it is: only a world that begins at a month can \
                     change land, in its own updates";

/// Where a pack has its edits of the land.
pub(crate) const EDITS: &str = "edits";

/// A record of a month's files, made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Laid {
    /// The file it is for.
    pub file: ModernDat,
    pub id: DataId,
    pub bytes: Vec<u8>,
    pub version: u16,
}

/// What one pack changes of the land.
#[derive(Clone, Debug)]
struct PackLand {
    name: String,
    /// The files it was read from, by their path in the pack.
    files: BTreeMap<String, Arc<[u8]>>,
    landblocks: Vec<LandblockEdits>,
    scenery: Vec<SceneryEdits>,
}

/// What one update changes of it, with what the world says of its packs.
#[derive(Clone, Debug)]
struct UpdateLand {
    id: String,
    /// Whether it is an update of the world itself, which began at a month of another: what the
    /// months it begins in have stays as it is.
    own: bool,
    packs: Vec<Arc<PackLand>>,
    overrides: Vec<Override>,
}

/// All a world changes of the land of its months. A copy of it costs nothing.
#[derive(Clone, Debug, Default)]
pub struct OwnLand(Arc<Vec<UpdateLand>>);

/// The files in the folder `dir` of a pack whose names end in `.toml`, by their path in the pack,
/// where `dir` is `within`.
fn gather(dir: &Path, within: &str, files: &mut BTreeMap<String, Arc<[u8]>>) -> Result<(), Error> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Error::io(dir, e)),
    };
    for e in entries {
        let path = e.map_err(|e| Error::io(dir, e))?.path();
        let toml = (path.extension()).is_some_and(|x| x.eq_ignore_ascii_case("toml"));
        let name = path.file_name().and_then(|n| n.to_str());
        let Some(name) = name.filter(|_| toml && path.is_file()) else {
            continue;
        };
        let bytes = std::fs::read(&path).map_err(|e| Error::io(&path, e))?;
        files.insert(format!("{within}/{name}"), bytes.into());
    }
    Ok(())
}

/// The first file of the pack in `dir` that is SQL for a server.
fn sql_in(dir: &Path) -> Option<PathBuf> {
    let mut todo = vec![dir.join("server").join("sql")];
    while let Some(dir) = todo.pop() {
        for path in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = path.path();
            if path.is_dir() {
                todo.push(path);
            } else if (path.extension()).is_some_and(|x| x.eq_ignore_ascii_case("sql")) {
                return Some(path);
            }
        }
    }
    None
}

impl PackLand {
    /// What the pack called `name`, in the folder `dir`, changes: nothing where it has no edits. A
    /// file that doesn't read is left out and said.
    fn read(dir: &Path, name: &str, wrong: &mut Vec<Error>) -> Option<Self> {
        let mut files = BTreeMap::new();
        for folder in ["landblocks", "scenery"] {
            let within = format!("{EDITS}/{folder}");
            if let Err(e) = gather(&dir.join(EDITS).join(folder), &within, &mut files) {
                wrong.push(e);
            }
        }
        if files.is_empty() {
            return None;
        }
        let mut out = Self {
            name: name.to_owned(),
            files,
            landblocks: Vec::new(),
            scenery: Vec::new(),
        };
        for (file, bytes) in &out.files {
            let path = dir.join(file);
            let text = match std::str::from_utf8(bytes) {
                Ok(text) => text,
                Err(e) => {
                    wrong.push(Error::io(&path, e));
                    continue;
                }
            };
            if file.starts_with("edits/scenery/") {
                match parse_scenery(&path, text) {
                    Ok(tile) => out.scenery.push(tile),
                    Err(e) => wrong.push(e),
                }
                continue;
            }
            match parse_edits(name, &path, text) {
                Ok(new) => {
                    let mut all = out.landblocks.iter();
                    match all.find(|e| e.landblock == new.landblock) {
                        None => out.landblocks.push(new),
                        Some(first) => wrong.push(Error::source(
                            &Loc::new(&path, 0),
                            format!(
                                "landblock {:04X} has a second file, {}",
                                new.landblock,
                                first.file.display()
                            ),
                        )),
                    }
                }
                Err(e) => wrong.push(e),
            }
        }
        out.landblocks.sort_by_key(|e| e.landblock);
        out.scenery.sort_by_key(|e| e.tile);
        Some(out)
    }
}

/// What a month is made of: each pack's name among the others, and its rows, without those that
/// can't be done.
struct Rows {
    packs: Vec<(String, Vec<LandblockEdits>, Vec<SceneryEdits>)>,
    overrides: Vec<Override>,
}

impl Rows {
    fn land(&self, lock: &WorldLock, below: &dyn Below, given: bool) -> Result<Made, Error> {
        let packs: Vec<PackEdits<'_>> = (self.packs.iter())
            .map(|(name, landblocks, scenery)| PackEdits {
                name,
                landblocks,
                scenery,
            })
            .collect();
        let mut made = Land::new(lock.clone(), self.overrides.clone());
        made.given = given;
        land::compile(&packs, below, &mut made)?;
        Ok(made)
    }

    fn landblocks(&self) -> impl Iterator<Item = &LandblockEdits> {
        self.packs.iter().flat_map(|(_, all, _)| all)
    }

    /// Leaves the row at `at` out; whether there is one.
    fn leave_out(&mut self, at: &Loc) -> bool {
        let mut packs = self.packs.iter_mut();
        packs.any(|(_, landblocks, scenery)| {
            landblocks.iter_mut().any(|e| e.leave_out(at))
                || scenery.iter_mut().any(|e| e.leave_out(at))
        })
    }

    /// The first row that puts something in the month that its files don't have.
    fn stranger(&self, lock: &WorldLock, below: &dyn Below) -> Option<Error> {
        let known = RefCell::new(BTreeSet::new());
        let has = |id: DataId| {
            let seen = known.borrow().contains(&id);
            seen || (below.portal(id.raw()).is_some() && known.borrow_mut().insert(id))
        };
        let number = |symbol: &str| lock.get(Kind::Setup, symbol).map(DataId);
        let mut all = self
            .landblocks()
            .flat_map(|e| lacks::rows(e, &has, &number));
        all.next().map(|(at, why)| Error::source(at, why))
    }

    /// The first building or dungeon copied from the player's own files with something in it that
    /// the month's files don't have: those may be of a later month.
    fn strange_copy(&self, made: &Made, below: &dyn Below) -> Option<Error> {
        let has = |id: DataId| below.portal(id.raw()).is_some();
        let cell = |id: u32| made.cell.get(&id).map(|s| &*s.bytes);
        let mut all = self.landblocks().flat_map(|e| {
            let rooms = made.rooms.get(&e.landblock);
            rooms.map_or_else(Vec::new, |rooms| {
                lacks::copies(e, below.era(), rooms, &cell, &has)
            })
        });
        all.next().map(|(at, why)| Error::source(at, why))
    }
}

type Made = Land<crate::own::Months>;

/// The records of `made`.
fn records(made: Made) -> Vec<Laid> {
    let of = |file, all: BTreeMap<u32, land::Staged>| {
        all.into_iter().map(move |(id, s)| Laid {
            file,
            id: DataId(id),
            bytes: s.bytes.to_vec(),
            version: s.version,
        })
    };
    let cell = of(ModernDat::Cell, made.cell);
    cell.chain(of(ModernDat::Portal, made.portal)).collect()
}

impl OwnLand {
    /// What the updates of the world whose file is `world`, and whose layers are `lineage`, change
    /// of the land; the last are the files that don't read, and those an update can't have.
    #[must_use]
    pub fn of_world(lineage: &Lineage, world: &Path) -> (Self, Vec<Error>) {
        let mut wrong = Vec::new();
        // The edits of a world on a land of its own are in that land.
        let begun = lineage.begun.is_some();
        if !begun && dereth_pack::land::is_own(&lineage.base_file) {
            return (Self::default(), wrong);
        }
        let same = crate::own::is_of(world);
        let mut updates = Vec::new();
        for l in &lineage.layers {
            let own = same(&l.world);
            let mut packs = Vec::new();
            for dir in l.packs.iter().filter(|_| own) {
                let name = dir.file_name().unwrap_or_default().to_string_lossy();
                let Some(pack) = PackLand::read(dir, &name, &mut wrong) else {
                    continue;
                };
                if begun {
                    packs.push(Arc::new(pack));
                } else {
                    let file = pack.files.keys().next().map(|f| dir.join(f));
                    let at = Loc::new(&file.unwrap_or_default(), 0);
                    wrong.push(Error::source(&at, STAYS));
                }
            }
            let sql = l.packs.iter().filter(|_| begun && own);
            wrong.extend(sql.filter_map(|dir| sql_in(dir)).map(|file| {
                Error::source(
                    &Loc::new(&file, 0),
                    "an update can't bring SQL: what lives and stands in the world is added in \
                     Edit Content",
                )
            }));
            updates.push(UpdateLand {
                id: l.id.clone(),
                own: begun && own,
                packs,
                overrides: if own { l.overrides.clone() } else { Vec::new() },
            });
        }
        (Self(Arc::new(updates)), wrong)
    }

    /// Have what the folder `dir` of the pack `pack` says in place of what that pack of the update
    /// `update` did, or last in it when it had none.
    pub(crate) fn put(&mut self, update: &str, pack: &str, dir: &Path) -> Result<(), Error> {
        let mut wrong = Vec::new();
        let new = PackLand::read(dir, pack, &mut wrong);
        if let Some(e) = wrong.into_iter().next() {
            return Err(e);
        }
        let updates = Arc::make_mut(&mut self.0);
        let at = updates.iter().position(|u| u.id == update && u.own);
        let at = at.ok_or_else(|| Error::Refused(format!("{update}: {STAYS}")))?;
        let packs = &mut updates[at].packs;
        match (packs.iter().position(|p| p.name == pack), new) {
            (Some(i), Some(new)) => packs[i] = Arc::new(new),
            (None, Some(new)) => packs.push(Arc::new(new)),
            (Some(i), None) => drop(packs.remove(i)),
            (None, None) => {}
        }
        Ok(())
    }

    /// The updates up to `update`, itself among them: all of them where the world has no such one.
    fn through(&self, update: &str) -> &[UpdateLand] {
        let at = self.0.iter().position(|u| u.id == update);
        &self.0[..at.map_or(self.0.len(), |at| at + 1)]
    }

    /// Whether the month of `update` has the land its files have.
    #[must_use]
    pub fn is_empty(&self, update: &str) -> bool {
        self.through(update).iter().all(|u| u.packs.is_empty())
    }

    /// The last update that changes land.
    #[must_use]
    pub fn last(&self) -> Option<&str> {
        let mut with = self.0.iter().filter(|u| !u.packs.is_empty());
        with.next_back().map(|u| u.id.as_str())
    }

    /// What `update` itself says of each landblock, by its packs in their order.
    pub fn lands(&self, update: &str) -> impl Iterator<Item = (u16, &LandblockEdits)> {
        let of = self.0.iter().find(|u| u.id == update).into_iter();
        let all = of.flat_map(|u| &u.packs).flat_map(|p| &p.landblocks);
        all.map(|e| (e.landblock, e))
    }

    /// What of it changes what the month of `update` is, for a digest: each pack's update and name,
    /// and a file of it with its bytes.
    pub(crate) fn files(&self, update: &str) -> impl Iterator<Item = ([&str; 3], &[u8])> {
        let packs = self.through(update).iter();
        let packs = packs.flat_map(|u| u.packs.iter().map(|p| (u.id.as_str(), p)));
        packs.flat_map(|(u, p)| (p.files.iter()).map(move |(f, b)| ([u, &*p.name, &**f], &**b)))
    }

    /// The rows of the month of `update`, and which pack wins where two set one thing: a later one
    /// over each before it, but where the world says otherwise.
    fn rows(&self, update: &str) -> Rows {
        let mut out = Rows {
            packs: Vec::new(),
            overrides: Vec::new(),
        };
        for u in self.through(update) {
            out.overrides.extend(u.overrides.iter().cloned());
            for p in &u.packs {
                // Two packs of one name are told apart by their updates.
                let twice = out.packs.iter().any(|(name, ..)| *name == p.name);
                let name = match twice {
                    false => p.name.clone(),
                    true => format!("{}/{}", u.id, p.name),
                };
                let over = out.packs.iter().map(|(over, ..)| Override {
                    pack: name.clone(),
                    over: over.clone(),
                    items: None,
                    at: Loc::new(Path::new("world.toml"), 1),
                });
                out.overrides.extend(over);
                let (landblocks, scenery) = (p.landblocks.clone(), p.scenery.clone());
                out.packs.push((name, landblocks, scenery));
            }
        }
        out
    }

    /// Each row with something that needs an id, with the symbols known without the month's files.
    fn symbols(&self, update: &str) -> impl Iterator<Item = (&Loc, Vec<(Kind, String)>)> {
        let packs = self.through(update).iter().flat_map(|u| &u.packs);
        packs.flat_map(|p| &p.landblocks).flat_map(|e| {
            let lb = e.landblock;
            let spawns = move |house: &[String], spawns: &[String]| {
                let all = house.iter().chain(spawns);
                all.map(|s| (Kind::Guid, instance_symbol(s, lb))).collect()
            };
            let cells = e.cells.iter().map(move |c| {
                let cell = (Kind::Cell, cell_symbol(&c.item.name, lb));
                (&c.at, vec![cell])
            });
            let first = move |name: &str| (Kind::Cell, cell_symbol(&room_name(name, 0), lb));
            let drops = e.drops.iter().map(move |d| {
                let mut all: Vec<_> = spawns(d.item.house.as_slice(), &d.item.spawns);
                all.push(first(&d.item.name));
                (&d.at, all)
            });
            let dungeons = e.dungeon_copies.iter().map(move |d| {
                let mut all: Vec<_> = spawns(d.item.house.as_slice(), &d.item.spawns);
                all.push(first(&d.item.name));
                (&d.at, all)
            });
            cells.chain(drops).chain(dungeons)
        })
    }

    /// That every cell and spawn up to `update` has an id, as far as that is known without the
    /// month's files: how many rooms a building has isn't.
    ///
    /// # Errors
    /// The first that has none.
    pub(crate) fn check(&self, update: &str, lock: &WorldLock) -> Result<(), Error> {
        for (at, all) in self.symbols(update) {
            let mut all = all.into_iter();
            if let Some((kind, sym)) = all.find(|(kind, sym)| lock.get(*kind, sym).is_none()) {
                let why = format!("{kind} {sym} has no id in {LOCK}");
                return Err(Error::source(at, why));
            }
        }
        Ok(())
    }

    /// The records of the month of `update`, over its files, without the rows nothing can be made
    /// of, each of which is said.
    pub(crate) fn what_makes(
        &self,
        update: &str,
        lock: &WorldLock,
        below: &dyn Below,
    ) -> (Vec<Laid>, Vec<Error>) {
        let mut wrong = Vec::new();
        if self.is_empty(update) {
            return (Vec::new(), wrong);
        }
        let mut rows = self.rows(update);
        loop {
            let made = match rows.stranger(lock, below) {
                Some(e) => Err(e),
                None => rows.land(lock, below, true),
            };
            let made = made.and_then(|m| rows.strange_copy(&m, below).map_or(Ok(m), Err));
            let e = match made {
                Ok(made) => {
                    let conflicts: Vec<_> = (made.settled.values())
                        .flat_map(|s| s.conflicts.iter().cloned())
                        .collect();
                    if !conflicts.is_empty() {
                        wrong.push(Error::Conflicts(conflicts));
                    }
                    return (records(made), wrong);
                }
                Err(e) => e,
            };
            let left_out = match &e {
                Error::Source { at, .. } if wrong.len() < MOST_LEFT_OUT => rows.leave_out(at),
                _ => false,
            };
            wrong.push(e);
            if !left_out {
                return (Vec::new(), wrong);
            }
        }
    }

    /// Whether something up to `update` has no id: a cell, a spawn, or a building whose first room
    /// has none.
    pub(crate) fn needs_ids(&self, update: &str, lock: &WorldLock) -> bool {
        self.symbols(update)
            .flat_map(|(_, all)| all)
            .any(|(kind, sym)| lock.get(kind, &sym).is_none())
    }

    /// Give every cell and spawn up to `update` that has no id one, over the month's files.
    ///
    /// # Errors
    /// A row nothing can be made of.
    pub(crate) fn number(
        &self,
        update: &str,
        lock: &mut WorldLock,
        below: &dyn Below,
    ) -> Result<(), Error> {
        if !self.is_empty(update) {
            *lock = self.rows(update).land(lock, below, false)?.lock;
        }
        Ok(())
    }
}
