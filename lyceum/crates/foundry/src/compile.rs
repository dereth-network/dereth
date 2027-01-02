//! The compiler: a world's packs, over the data files on this machine, into the world's one
//! overlay and its server SQL.
//!
//! [`compile`] works in memory and writes nothing; [`build`] runs it, writes the overlay into a
//! fresh folder, checks the result ([`crate::validate`]) and only then puts the overlay, the SQL
//! and the lockfile in place. In order:
//!
//! 1. The imported overlays are laid down first, in order, as if they were part of the base.
//! 2. Every symbol a pack defines or its SQL names is numbered ([`number`]), keeping the lockfile's.
//! 3. New records are encoded; a picture is read from its PNG.
//! 4. The vertex edits of every pack are gathered over the whole world first, because a vertex on
//!    a landblock's edge is one vertex with a copy in each neighbor: every copy is written.
//! 5. Each landblock's statics: the base's removed and moved, the packs' appended in load order.
//!    A static placed on the ground stands on the edited terrain. A landblock that had no record
//!    of its statics gets one, and its terrain record says so.
//! 6. A record whose bytes come out as the base's is left to the base.
//!
//! **Conflicts** ([`crate::conflict`]): where sources set one thing differently (a record two
//! packs replace, one field of one vertex, a static or building, a weenie class, a spawn, a
//! quest), the source the world's overrides name stands. With none, the conflict is kept in
//! [`Compiled::settled`] and the last source stands, so an editor can still show the world; a
//! build refuses it, with every conflict in one report.
//!
//! **The same bytes every time:** every record goes in in id order into fresh containers, every
//! date is 0, a replaced record keeps its base version and a new one is version 3 (as a patched
//! record is marked), and every record and the overlay's iteration list carry one revision, the
//! base file's count plus one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dereth_artwork::dyes::Dyes;
use dereth_artwork::make;
use dereth_artwork::records::NewRecord;
use dereth_assets::world::CellLandblock;
use dereth_assets::Region;
use dereth_dat::overlay::{container_name, OverlayDir, OverlayWriter};
use dereth_dat::{decompose, ModernDat};
use dereth_primitives::land_grid::LandGrid;
use dereth_primitives::{DataId, EraId};

use crate::conflict::{self, Claim, Item, Override, Settled, SqlKey, SqlSet};
use crate::dats::DatSet;
use crate::error::{Error, Loc};
use crate::lock::Lock;
use crate::source::{self, land_of, Pack, Target};
use crate::sql::{self, Token};
use crate::symbol::Kind;
use crate::world::World;

pub use dereth_artwork::make::NEW_RECORD_VERSION;
pub use dereth_land_edits::grid::{ground, heading_quat, quat_of};
use dereth_land_edits::land::{self, Land};
pub use dereth_land_edits::land::{cell_symbol, Part, Staged, StaticOrigin, ADDED, REGION};
use dereth_land_edits::scenery;
pub use dereth_land_edits::scenery::{point_place, PointSets};
use dereth_land_edits::vertices::{self, check_vertices};
pub use dereth_land_edits::vertices::{copies, field_name, Field, VertexSets};

/// The region of the player's own files `base`, under no import: the ground a template of theirs
/// stands on is made with it (a converted land's region lays its land on another grid).
#[must_use]
pub fn files_region(base: &DatSet) -> Option<Region> {
    let bytes = base.file(ModernDat::Portal)?.read(REGION).ok()?;
    base.decode::<Region>(REGION, &bytes).ok()
}

/// The records of each file, by id.
pub type Records = BTreeMap<ModernDat, BTreeMap<u32, Staged>>;

/// Each file's deletions, `(id, mask)`: an id alone when the mask is 0, else every id whose bits
/// under the mask are the id's.
pub type Deletions = BTreeMap<ModernDat, BTreeSet<(u32, u32)>>;

/// Whether one of file `t`'s deletions in `gone` covers an id, its ids and families gathered once.
pub(crate) fn covered(gone: &Deletions, t: ModernDat) -> impl Fn(u32) -> bool {
    let mut single = std::collections::HashSet::new();
    let mut families: BTreeMap<u32, std::collections::HashSet<u32>> = BTreeMap::new();
    for &(id, mask) in gone.get(&t).into_iter().flatten() {
        if mask == 0 {
            single.insert(id);
        } else {
            families.entry(mask).or_default().insert(id & mask);
        }
    }
    move |id| {
        single.contains(&id)
            || families
                .iter()
                .any(|(mask, ids)| ids.contains(&(id & mask)))
    }
}

/// A world compiled in memory.
#[derive(Clone, Debug, Default)]
pub struct Compiled {
    /// The records of each file, by id.
    pub records: Records,
    /// The records the imports hold, by file and id: the layer the packs are compiled over, and
    /// part of [`Self::records`] where no pack changes them.
    pub imported: Records,
    /// For each landblock whose statics the packs change, where each static of its compiled
    /// statics record came from, in the record's order.
    pub statics: BTreeMap<u16, Vec<StaticOrigin>>,
    /// Each file's deletions, `(id, mask)`, from the imports.
    pub tombstones: Deletions,
    /// The SQL files, by their path under the output's `sql` folder, with the ids filled in.
    pub sql: BTreeMap<PathBuf, String>,
    /// For each landblock with new cells, the cell each new cell's symbol was given.
    pub cells: BTreeMap<u16, BTreeMap<String, u16>>,
    /// For each landblock with dropped buildings, the cell each of their rooms was given, by the
    /// room's name ([`crate::drops::room_name`]).
    pub rooms: BTreeMap<u16, BTreeMap<String, u16>>,
    /// For each landblock with dropped buildings, each one's name and its place in the compiled
    /// statics record's building list (a set's buildings each).
    pub dropped: BTreeMap<u16, Vec<(String, usize)>>,
    /// For each landblock whose drops are houses, the id its cells and its restriction table
    /// were given for each house's spawn, by the spawn's symbol.
    pub houses: BTreeMap<u16, BTreeMap<String, u32>>,
    /// The lockfile, with every new symbol numbered.
    pub lock: Lock,
    /// The symbols numbered in this build, in the order they were numbered.
    pub numbered: Vec<(Kind, String, u32)>,
    /// One line for each landblock edited.
    pub summary: Vec<String>,
    /// Nonblocking changes that need review.
    pub warnings: BTreeMap<u16, Vec<String>>,
    /// For each indoor cell whose statics the packs move, remove or add, where each static of
    /// its compiled record came from: its place among the cell's statics before those edits, or
    /// for one a pack adds, [`ADDED`] and its place among the cell's added statics.
    pub cell_statics: BTreeMap<u32, Vec<usize>>,
    /// For each such cell, the statics the packs add to it, in order: each by its pack and its
    /// place among its file's `add-cell-static` rows.
    pub cell_static_adds: BTreeMap<u32, Vec<(usize, usize)>>,
    /// Which pack wins where two disagree, as the world says.
    pub overrides: Vec<Override>,
    /// The conflicts found and the overrides taken, by the part of the world they are in.
    pub settled: BTreeMap<Part, Settled>,
    /// The world's land grid: its files', or the finer one the world sets ([`crate::land`]).
    pub grid: LandGrid,
    /// Each portal record of the game's tables the packs' rows wrote, as it was before them
    /// (`None`: none was compiled), and the lines they said: what the tables are compiled over
    /// again when their rows change ([`recompile_tables`]).
    pub tables_below: BTreeMap<u32, Option<Staged>>,
    pub tables_said: Vec<String>,
    /// What the packs' clothing ([`crate::clothing`]) was written over, by id: `None` for a record
    /// that wasn't there.
    pub clothing_below: BTreeMap<u32, Option<Staged>>,
    /// The pieces of the AC2 dungeon kits the packs ask for: the land's own, or made from the
    /// player's install.
    pub ac2_pieces: Vec<crate::ac2_kit::Ac2Piece>,
    /// Those kits' lights, made from the same install.
    pub ac2_lights: Vec<crate::ac2_kit::Ac2Light>,
    /// Whether the world's land holds AC2's kit pieces, a land converted from AC2: the kits' pieces
    /// are then its own ([`crate::ac2_kit::from_land`]), each in the one look the land drew it in.
    pub ac2_from_land: bool,
}

impl Compiled {
    /// Every conflict nothing settles, in the order of the parts.
    #[must_use]
    pub fn conflicts(&self) -> Vec<&conflict::Conflict> {
        self.settled.values().flat_map(|s| &s.conflicts).collect()
    }

    /// Every conflict the world's overrides settled.
    #[must_use]
    pub fn overridden(&self) -> Vec<&conflict::Overridden> {
        self.settled.values().flat_map(|s| &s.overridden).collect()
    }

    /// Whether the overlay holds nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.values().all(BTreeMap::is_empty)
            && self.tombstones.values().all(BTreeSet::is_empty)
    }

    /// The ids each file's overlay holds or deletes.
    #[must_use]
    pub fn touched(&self) -> BTreeMap<ModernDat, BTreeSet<u32>> {
        let mut out: BTreeMap<ModernDat, BTreeSet<u32>> = BTreeMap::new();
        for (t, r) in &self.records {
            out.entry(*t).or_default().extend(r.keys().copied());
        }
        for (t, d) in &self.tombstones {
            out.entry(*t)
                .or_default()
                .extend(d.iter().map(|(id, _)| *id));
        }
        out.retain(|_, ids| !ids.is_empty());
        out
    }
}

/// The world under the packs: the imports' records and deletions, then the base.
struct View<'a> {
    base: &'a DatSet,
    c: &'a Compiled,
}

impl View<'_> {
    fn deleted(&self, t: ModernDat, id: u32) -> bool {
        self.c.tombstones.get(&t).is_some_and(|d| {
            d.iter().any(|(x, mask)| {
                if *mask == 0 {
                    *x == id
                } else {
                    id & mask == x & mask
                }
            })
        })
    }

    /// The record `id` of the file `t` under the packs, with its version.
    fn get(&self, t: ModernDat, id: u32) -> Option<(Vec<u8>, u16)> {
        if let Some(s) = self.c.imported.get(&t).and_then(|r| r.get(&id)) {
            return Some((s.bytes.to_vec(), s.version));
        }
        if self.deleted(t, id) {
            return None;
        }
        let f = self.base.file(t)?;
        let e = f.base_entry(DataId(id))?;
        let version = u16::try_from(e.bits >> 16).unwrap_or(1).max(1);
        Some((f.read(DataId(id)).ok()?, version))
    }

    /// A portal-file record from either of the portal's two files.
    fn get_portal(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        self.get(ModernDat::Portal, id)
            .or_else(|| self.get(ModernDat::HighRes, id))
    }
}

impl land::Below for View<'_> {
    fn era(&self) -> EraId {
        self.base.era
    }

    fn cell(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        self.get(ModernDat::Cell, id)
    }

    fn portal(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        self.get_portal(id)
    }

    fn piece(&self, id: u32) -> Option<Vec<u8>> {
        read_compiled(self.c, self.base, ModernDat::Portal, id)
    }

    fn players_cell(&self, id: u32) -> Option<Vec<u8>> {
        self.base.file(ModernDat::Cell)?.read(DataId(id)).ok()
    }

    fn players_region(&self) -> Option<Region> {
        files_region(self.base)
    }

    fn has_cell(&self, id: u32) -> bool {
        let imported = self.c.imported.get(&ModernDat::Cell);
        imported.is_some_and(|r| r.contains_key(&id))
            || (!self.deleted(ModernDat::Cell, id)
                && (self.base.file(ModernDat::Cell))
                    .is_some_and(|f| f.base_entry(DataId(id)).is_some()))
    }
}

/// What `f` does to the land of `c`, over what is under the packs: the land is `c`'s own again
/// after, whether that worked or not.
fn in_land<T>(
    base: &DatSet,
    c: &mut Compiled,
    f: impl FnOnce(&View<'_>, &mut Land<crate::dialect::Ac1>) -> Result<T, Error>,
) -> Result<T, Error> {
    use std::mem::take;
    let mut l = Land::new(take(&mut c.lock), take(&mut c.overrides));
    l.cell = c.records.remove(&ModernDat::Cell).unwrap_or_default();
    l.statics = take(&mut c.statics);
    l.cells = take(&mut c.cells);
    l.rooms = take(&mut c.rooms);
    l.dropped = take(&mut c.dropped);
    l.houses = take(&mut c.houses);
    l.numbered = take(&mut c.numbered);
    l.summary = take(&mut c.summary);
    l.warnings = take(&mut c.warnings);
    l.cell_statics = take(&mut c.cell_statics);
    l.cell_static_adds = take(&mut c.cell_static_adds);
    l.settled = take(&mut c.settled);
    l.grid = c.grid;
    let out = f(&View { base, c }, &mut l);
    c.lock = l.lock;
    c.overrides = l.overrides;
    if !l.cell.is_empty() {
        c.records.insert(ModernDat::Cell, l.cell);
    }
    if !l.portal.is_empty() {
        let portal = c.records.entry(ModernDat::Portal).or_default();
        portal.extend(l.portal);
    }
    c.statics = l.statics;
    c.cells = l.cells;
    c.rooms = l.rooms;
    c.dropped = l.dropped;
    c.houses = l.houses;
    c.numbered = l.numbered;
    c.summary = l.summary;
    c.warnings = l.warnings;
    c.cell_statics = l.cell_statics;
    c.cell_static_adds = l.cell_static_adds;
    c.settled = l.settled;
    out
}

impl crate::tables::Below for View<'_> {
    /// A record the packs compiled, else the one under them.
    fn portal(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        for t in [ModernDat::Portal, ModernDat::HighRes] {
            if let Some(s) = self.c.records.get(&t).and_then(|r| r.get(&id)) {
                return Some((s.bytes.to_vec(), s.version));
            }
        }
        self.get_portal(id)
    }

    /// The ground of the terrain as the packs edited it, else as the files below hold it.
    fn ground(&self, cell: u32, x: f32, y: f32) -> Option<f32> {
        if cell & 0xFFFF >= 0x0100 {
            return None;
        }
        let id = (cell & 0xFFFF_0000) | 0xFFFF;
        let bytes = match self
            .c
            .records
            .get(&ModernDat::Cell)
            .and_then(|r| r.get(&id))
        {
            Some(s) => s.bytes.to_vec(),
            None => self.get(ModernDat::Cell, id)?.0,
        };
        let land: CellLandblock = self.base.decode(DataId(id), &bytes).ok()?;
        let (region, _) = self.get_portal(0x1300_0000)?;
        let region: Region = self.base.decode(DataId(0x1300_0000), &region).ok()?;
        Some(ground(
            &land,
            &region,
            u16::try_from(cell >> 16).ok()?,
            x,
            y,
        ))
    }
}

fn read_imports(world: &World, base: &DatSet, c: &mut Compiled) -> Result<(), Error> {
    for dir in &world.imports {
        let od = OverlayDir::new(dir)?;
        for (t, file) in base.files() {
            let Some(layer) = od.layer_over(t, file, None)? else {
                continue;
            };
            let records = c.records.entry(t).or_default();
            let gone = c.tombstones.entry(t).or_default();
            // A later import's deletions take an earlier one's records with them.
            for x in layer.tombstones() {
                records.retain(|id, _| {
                    if x.mask == 0 {
                        *id != x.id
                    } else {
                        id & x.mask != x.id & x.mask
                    }
                });
                gone.insert((x.id, x.mask));
            }
            for (id, e) in layer.records() {
                let bytes = layer.read(id)?;
                let version = u16::try_from(e.bits >> 16).unwrap_or(1).max(1);
                records.insert(
                    id.raw(),
                    Staged {
                        bytes: bytes.into(),
                        version,
                    },
                );
            }
            c.imported.insert(t, records.clone());
        }
    }
    Ok(())
}

/// New records' ids from the lockfile, for what a maker names them: each kind's new record by its
/// name as a symbol of pack `pack`, numbered as [`number`] numbers it the first time it is met.
struct LockIds<'a> {
    lock: &'a mut Lock,
    base: &'a DatSet,
    staged: &'a Records,
    pack: &'a str,
    numbered: Vec<(Kind, String, u32)>,
    failed: Option<Error>,
}

impl dereth_ac2_convert::records::NewIds for LockIds<'_> {
    fn next_for(&mut self, kind: u32, name: &str) -> DataId {
        let kind = match kind {
            0x0D => Kind::Environment,
            0x08 => Kind::Surface,
            0x05 => Kind::SurfaceTexture,
            0x06 => Kind::RenderSurface,
            0x01 => Kind::GfxObj,
            0x02 => Kind::Setup,
            _ => {
                self.failed
                    .get_or_insert_with(|| Error::Refused(format!("no record kind {kind:#04X}")));
                return DataId(0);
            }
        };
        let symbol = format!("{}:{}", self.pack, crate::ac2_kit::symbol(name));
        if let Some(id) = self.lock.get(kind, &symbol) {
            return DataId(id);
        }
        let wanted = BTreeSet::from([(kind, symbol)]);
        match number(
            self.lock,
            &wanted,
            self.base,
            self.staged,
            &Deletions::new(),
            0,
        ) {
            Ok(mut n) => match n.pop() {
                Some(row) => {
                    let id = row.2;
                    self.numbered.push(row);
                    DataId(id)
                }
                None => DataId(0),
            },
            Err(e) => {
                self.failed.get_or_insert(e);
                DataId(0)
            }
        }
    }
}

/// The AC2 dungeon kits the packs ask for, into `c`: on a land converted from AC2 (an import with
/// [`crate::ac2_kit::LAND_TABLE`]), its own environments, no record made for them; else made from
/// `ac2`, their records numbered in the lockfile under the first pack that asks for one. Their
/// lights are made from `ac2` either way, when it is given.
pub(crate) fn ac2_kits(
    packs: &[Pack],
    imports: &[PathBuf],
    base: &DatSet,
    ac2: Option<&dereth_ac2_convert::source::Ac2>,
    c: &mut Compiled,
) -> Result<(), Error> {
    let kits: BTreeSet<crate::ac2_kit::Kit> = packs
        .iter()
        .flat_map(|p| p.ac2_kits.iter().map(|k| k.item))
        .collect();
    let land = crate::ac2_kit::LandEnvironments::of_imports(imports).map_err(Error::Refused)?;
    c.ac2_from_land = land.is_some();
    let Some(first) = packs.iter().find(|p| !p.ac2_kits.is_empty()) else {
        return Ok(());
    };
    let land_pieces = land.as_ref().map(|l| crate::ac2_kit::from_land(l, &kits));
    if land_pieces.is_none() && ac2.is_none() {
        return Err(Error::source(
            &first.ac2_kits[0].at,
            "this world uses AC2's dungeon kit: give the folder of your Asheron's Call 2 install \
             (--ac2-dats)",
        ));
    }
    let mut lock = c.lock.clone();
    let mut out = dereth_ac2_convert::records::Records::default();
    let (pieces, lights, numbered) = {
        let mut ids = LockIds {
            lock: &mut lock,
            base,
            staged: &c.imported,
            pack: &first.name,
            numbered: Vec::new(),
            failed: None,
        };
        let pieces = match (land_pieces, ac2) {
            (Some((pieces, _)), _) => pieces,
            (None, Some(ac2)) => {
                crate::ac2_kit::make(ac2, &kits, &mut ids, &mut out).map_err(Error::Refused)?
            }
            (None, None) => Vec::new(),
        };
        let lights = match ac2 {
            Some(ac2) => crate::ac2_kit::make_lights(ac2, &kits, &mut ids, &mut out)
                .map_err(Error::Refused)?,
            None => Vec::new(),
        };
        if let Some(e) = ids.failed.take() {
            return Err(e);
        }
        (pieces, lights, ids.numbered)
    };
    c.ac2_lights = lights;
    c.lock = lock;
    c.numbered.extend(numbered);
    let records = c.records.entry(ModernDat::Portal).or_default();
    for (id, bytes) in out.0 {
        records.insert(
            id.raw(),
            Staged {
                bytes: bytes.into(),
                version: NEW_RECORD_VERSION,
            },
        );
    }
    c.ac2_pieces = pieces;
    Ok(())
}

/// The world's land grid, from the region record under the packs; and, for a world that sets a
/// finer land than its files', the refined land laid down as the first layer over the imports
/// ([`crate::land`]): the region record saying the grid, and every landblock on it.
///
/// # Errors
/// A world whose files have no region record, or whose files already cut their land into steps the
/// world's spacing disagrees with.
fn land_layer(world: &World, base: &DatSet, c: &mut Compiled) -> Result<(), Error> {
    let (bytes, version, holder) = {
        let view = View { base, c };
        let held = view
            .get(ModernDat::Portal, REGION.raw())
            .map(|(b, v)| (b, v, ModernDat::Portal))
            .or_else(|| {
                view.get(ModernDat::HighRes, REGION.raw())
                    .map(|(b, v)| (b, v, ModernDat::HighRes))
            });
        match held {
            Some(h) => h,
            None if world.land_steps.is_none() => return Ok(()),
            None => return Err(Error::Dat("the files have no region record".to_owned())),
        }
    };
    let region = base
        .decode::<Region>(REGION, &bytes)
        .map_err(|e| Error::Dat(format!("the region record: {e}")))?;
    let files = region.land_defs.land_grid();
    c.grid = files;
    let Some(steps) = world.land_steps.filter(|s| *s != files.vertices_per_cell) else {
        return Ok(());
    };
    if !files.is_default() {
        return Err(Error::source(
            &Loc::new(&world.path, 0),
            format!(
                "the world's files lay their land {} meters apart; its land spacing is theirs",
                files.vertex_spacing()
            ),
        ));
    }
    let fine = crate::land::grid_of_steps(steps);
    let region_bytes = crate::land::refined_region(&bytes, steps)
        .filter(|b| {
            base.decode::<Region>(REGION, b)
                .is_ok_and(|r| r.land_defs.land_grid() == fine)
        })
        .ok_or_else(|| Error::Dat("the region record cannot say a finer land".to_owned()))?;
    let region_staged = Staged {
        bytes: region_bytes.into(),
        version,
    };
    for layer in [&mut c.records, &mut c.imported] {
        layer
            .entry(holder)
            .or_default()
            .insert(REGION.raw(), region_staged.clone());
    }
    let table = dereth_terrain::land::mesh::height_table(&region);
    let mut ids: BTreeSet<u32> = c
        .records
        .get(&ModernDat::Cell)
        .into_iter()
        .flat_map(BTreeMap::keys)
        .copied()
        .filter(|id| id & 0xFFFF == 0xFFFF)
        .collect();
    if let Some(f) = base.file(ModernDat::Cell) {
        ids.extend(
            f.base_entries()
                .map(|(id, _)| id.raw())
                .filter(|id| id & 0xFFFF == 0xFFFF),
        );
    }
    let mut refined = BTreeMap::new();
    for id in ids {
        let Some((bytes, version)) = (View { base, c }).get(ModernDat::Cell, id) else {
            continue;
        };
        let lb = base
            .decode::<CellLandblock>(DataId(id), &bytes)
            .map_err(|e| Error::Dat(format!("{id:#010X}: {e}")))?;
        #[allow(clippy::cast_possible_truncation)] // a cell id's top half is its landblock
        let land = crate::land::refine(&lb, &table, (id >> 16) as u16, steps);
        let bytes = land::written(id, &View { base, c }, land.encode_for(base.era))?;
        refined.insert(
            id,
            Staged {
                bytes: bytes.into(),
                version,
            },
        );
    }
    for layer in [&mut c.records, &mut c.imported] {
        layer
            .entry(ModernDat::Cell)
            .or_default()
            .extend(refined.iter().map(|(k, v)| (*k, v.clone())));
    }
    c.grid = fine;
    Ok(())
}

/// Whether an import of `world` says its world places its own things (`own_placements` in its
/// `world.toml`), so a server running the world places nothing of the world database's.
pub(crate) fn imports_own_placements(world: &World) -> bool {
    world.imports.iter().any(|i| {
        std::fs::read_to_string(i.join("world.toml"))
            .ok()
            .and_then(|t| t.parse::<toml::Table>().ok())
            .and_then(|t| t.get("own_placements").and_then(toml::Value::as_bool))
            .unwrap_or(false)
    })
}

/// The world's own placements file in overlay folder `dir`, with the packs' spawns (`sql`, the
/// build's filled SQL) written into it when an import's world places its own things: a server
/// running such a world places nothing of the world database's, so the packs' spawns are among
/// the world's own. An instance the import places too is the pack's as written, and one a pack
/// takes away is gone. Answers whether it wrote the file.
///
/// # Errors
/// A placements file that will not read or write.
pub fn write_own_spawns(
    world: &World,
    sql: &BTreeMap<PathBuf, String>,
    dir: &Path,
) -> Result<bool, Error> {
    use crate::sql_ids;
    if !imports_own_placements(world) {
        return Ok(false);
    }
    // Each spawn's line by its guid, a later file's over an earlier's.
    let mut lines: BTreeMap<u32, (sql_ids::Instance, Vec<u32>)> = BTreeMap::new();
    let mut links: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut gone: BTreeSet<u32> = BTreeSet::new();
    for (rel, text) in sql {
        // A world repository's layer, mirrored in the pack being edited, is never the world's.
        if rel
            .components()
            .any(|c| c.as_os_str() == crate::mirror::MIRROR)
        {
            continue;
        }
        for g in sql_ids::deleted_instances(text) {
            if let Some(g) = sql_ids::number(&g) {
                gone.insert(g);
                lines.remove(&g);
            }
        }
        for i in sql_ids::instances(text) {
            if let Some(g) = sql_ids::number(&i.guid) {
                gone.remove(&g);
                lines.insert(g, (i, Vec::new()));
            }
        }
        sql_ids::rows(text, |row| {
            if row.table == "landblock_instance_link" {
                let n = |c: &str| row.get(c).and_then(sql_ids::number);
                if let (Some(p), Some(c)) = (n("parent_GUID"), n("child_GUID")) {
                    links.entry(p).or_default().push(c);
                }
            }
        });
    }
    if lines.is_empty() && gone.is_empty() {
        return Ok(false);
    }
    for (p, kids) in links {
        if let Some((_, l)) = lines.get_mut(&p) {
            l.extend(kids);
        }
    }
    let path = dir.join(WORLD_FILES[2]);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(Error::io(&path, e)),
    };
    let mut out = String::new();
    for line in text.lines() {
        let guid = (!line.starts_with('#'))
            .then(|| line.split('\t').next().and_then(sql_ids::number))
            .flatten();
        if guid.is_some_and(|g| gone.contains(&g) || lines.contains_key(&g)) {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if out.trim().is_empty() {
        out = "guid\twcid\tcell\tx\ty\tz\tqw\tqx\tqy\tqz\tlinks\n".to_owned();
    }
    for (g, (i, kids)) in &lines {
        let Some(w) = sql_ids::number(&i.weenie) else {
            continue;
        };
        let kids: Vec<String> = kids.iter().map(|c| format!("0x{c:08X}")).collect();
        let [x, y, z] = i.origin;
        let [qw, qx, qy, qz] = i.angles;
        out.push_str(&format!(
            "0x{g:08X}\t{w}\t0x{:08X}\t{x}\t{y}\t{z}\t{qw}\t{qx}\t{qy}\t{qz}\t{}\n",
            i.cell,
            kids.join(",")
        ));
    }
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    std::fs::write(&path, out).map_err(|e| Error::io(&path, e))?;
    Ok(true)
}

/// The world's own files beside overlay folder `dir`, as a build writes them: those an import of
/// `world` holds ([`carry_world_files`]), with the packs' spawns (`sql`, the filled SQL) among the
/// things it places itself when its world places its own ([`write_own_spawns`]).
///
/// # Errors
/// A file that will not copy, read or write.
pub fn write_world_files(
    world: &World,
    sql: &BTreeMap<PathBuf, String>,
    dir: &Path,
) -> Result<(), Error> {
    carry_world_files(world, dir)?;
    write_own_spawns(world, sql, dir)?;
    Ok(())
}

/// The files beside an overlay that a server reads as the world's own: its rules, the places it
/// names and the things it places itself.
pub const WORLD_FILES: [&str; 3] = ["world.toml", "places.tsv", "placements.tsv"];

/// Copy each of [`WORLD_FILES`] an import of `world` holds into overlay folder `dir`, the last
/// import holding it winning: a world built on an imported world keeps that world's rules, place
/// names and placements. Answers the files copied.
///
/// # Errors
/// A file that will not copy.
pub fn carry_world_files(world: &World, dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut out = Vec::new();
    for name in WORLD_FILES {
        let Some(from) = world
            .imports
            .iter()
            .rev()
            .map(|i| i.join(name))
            .find(|p| p.is_file())
        else {
            continue;
        };
        let to = dir.join(name);
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        std::fs::copy(&from, &to).map_err(|e| Error::io(&from, e))?;
        out.push(to);
    }
    Ok(out)
}

/// The highest id the files hold in `[lo, hi]`, or `lo - 1` when they hold none.
fn highest_in(base: &DatSet, lo: u32, hi: u32) -> u32 {
    [Some(&base.portal), base.highres.as_ref()]
        .into_iter()
        .flatten()
        .flat_map(|f| f.base_entries().map(|(id, _)| id.raw()))
        .filter(|id| (lo..=hi).contains(id))
        .max()
        .unwrap_or(lo.saturating_sub(1))
}

/// Number every symbol in `wanted` the lockfile does not hold yet, in sorted order (kind, then
/// symbol), and answer the ones numbered.
///
/// - A record's id is the lowest above the highest the base files hold in the kind's span that
///   neither the files, the overlay so far nor the lockfile holds.
/// - A weenie class id is the lowest from `wcid_start` the lockfile does not hold.
/// - A loot table's id is the lowest from [`crate::loot::NEW_ID`] the lockfile does not hold.
/// - An instance's id is `0x7XXYYnnn` in its landblock, from `nnn = 0xFFF` down, that the lockfile
///   does not hold.
/// - A new cell's id is `0xXXYYnnnn` in its landblock, the next after the base's cells there (but
///   those an import deletes, `gone`) and every cell number the lockfile holds there: a number is
///   never handed to another cell.
///
/// # Errors
/// A span with no id left.
pub fn number(
    lock: &mut Lock,
    wanted: &BTreeSet<(Kind, String)>,
    base: &DatSet,
    staged: &Records,
    gone: &Deletions,
    wcid_start: u32,
) -> Result<Vec<(Kind, String, u32)>, Error> {
    let mut out = Vec::new();
    let deleted = covered(gone, ModernDat::Cell);
    for (kind, symbol) in wanted {
        if lock.get(*kind, symbol).is_some() {
            continue;
        }
        let id = match kind {
            Kind::GfxObj
            | Kind::Setup
            | Kind::Environment
            | Kind::Degrade
            | Kind::RenderSurface
            | Kind::SurfaceTexture
            | Kind::Surface
            | Kind::Palette
            | Kind::PaletteSet
            | Kind::Clothing
            | Kind::Animation
            | Kind::MotionTable
            | Kind::CombatTable
            | Kind::Wave
            | Kind::SoundTable
            | Kind::Emitter
            | Kind::Script
            | Kind::ScriptTable => {
                let (lo, hi) = kind.span().unwrap_or((0, 0));
                // The portal files' records only: a cell file's (a landblock's land, `0xXXYYFFFF`)
                // shares these spans' numbers, and a finer or imported land stages one for every
                // landblock.
                let staged_in_span = staged
                    .iter()
                    .filter(|(t, _)| matches!(t, ModernDat::Portal | ModernDat::HighRes))
                    .flat_map(|(_, r)| r.keys())
                    .copied()
                    .filter(|id| (lo..=hi).contains(id))
                    .max();
                let above = highest_in(base, lo, hi).max(staged_in_span.unwrap_or(0));
                make::number(lock, *kind, symbol, base.layout(), above, &|id| {
                    base.has_portal(DataId(id))
                })?
            }
            Kind::Wcid => {
                let held: BTreeSet<u32> = lock.of(Kind::Wcid).map(|(_, id)| id).collect();
                let mut id = wcid_start;
                while held.contains(&id) {
                    id = id
                        .checked_add(1)
                        .ok_or_else(|| Error::Refused("no weenie class id is left".into()))?;
                }
                id
            }
            Kind::Treasure => {
                let held: BTreeSet<u32> = lock.of(Kind::Treasure).map(|(_, id)| id).collect();
                let mut id = crate::loot::NEW_ID;
                while held.contains(&id) {
                    id = id
                        .checked_add(1)
                        .ok_or_else(|| Error::Refused("no loot table id is left".into()))?;
                }
                id
            }
            Kind::Guid => land::spawn_number(lock, symbol)?,
            Kind::Cell => land::cell_number(lock, symbol, &|id| {
                staged
                    .get(&ModernDat::Cell)
                    .is_some_and(|r| r.contains_key(&id))
                    || (base
                        .file(ModernDat::Cell)
                        .is_some_and(|f| f.base_entry(DataId(id)).is_some())
                        && !deleted(id))
            })?,
        };
        lock.insert(*kind, symbol, id);
        out.push((*kind, symbol.clone(), id));
    }
    Ok(out)
}

/// Every record a pack defines, by kind and symbol, with where.
type Defined = BTreeMap<(Kind, String), Loc>;

/// The packs' records: those defined, the sources a conflict's winner stands over (by where they
/// are), and what was settled.
struct Defs {
    defined: Defined,
    skip: BTreeSet<Loc>,
    settled: Settled,
}

/// A record's source, with the kind and symbol it defines when it is new.
type RecordClaim = (Claim, Option<(Kind, String)>);

/// # Errors
/// Something borrowed that the lockfile doesn't say the files of.
fn defined_records(packs: &[Pack], overrides: &[Override], lock: &Lock) -> Result<Defs, Error> {
    // Each record's sources, by item: a new record's kind and symbol, a replaced record's id.
    let mut items: BTreeMap<String, Vec<RecordClaim>> = BTreeMap::new();
    for p in packs {
        for r in &p.records {
            let kind = r.item.kind();
            let value = format!("{:?}", r.item);
            let (item, claim, new) = match r.item.target() {
                Target::New(sym) => (
                    format!("{kind} {sym}"),
                    Claim::new(&p.name, &r.at, "defines it", value),
                    Some((kind, sym.clone())),
                ),
                Target::Replace(id) => (
                    conflict::record_item(id.raw()),
                    Claim::new(&p.name, &r.at, format!("replaces it with a {kind}"), value),
                    None,
                ),
            };
            items.entry(item).or_default().push((claim, new));
        }
    }
    let mut out = Defs {
        defined: Defined::new(),
        skip: BTreeSet::new(),
        settled: Settled::default(),
    };
    for (name, list) in items {
        let claims: Vec<Claim> = list.iter().map(|(c, _)| c.clone()).collect();
        let w = conflict::settle(overrides, &Item::new(name), &claims, &mut out.settled);
        for (i, (c, new)) in list.into_iter().enumerate() {
            if i == w {
                if let Some(key) = new {
                    out.defined.insert(key, c.at);
                }
            } else {
                out.skip.insert(c.at);
            }
        }
    }
    // What is borrowed is in the files below already, under the ids the lockfile has for it.
    for b in packs.iter().flat_map(|p| &p.borrows) {
        dereth_artwork::own::pinned(lock, b)?;
        for (kind, sym) in b.item.names() {
            out.defined.insert((kind, sym.to_owned()), b.at.clone());
        }
    }
    Ok(out)
}

/// The palettes the packs' dyed sets and pictures make with them, added to what `defs` defines.
fn dyed_palettes(
    packs: &[Pack],
    base: &DatSet,
    c: &Compiled,
    defs: &mut Defs,
) -> Result<(), Error> {
    let rows = (packs.iter().flat_map(|p| &p.records)).filter(|r| !defs.skip.contains(&r.at));
    let view = View { base, c };
    let dyed = make::dyed(rows.clone(), base.era, &|id| view.get_portal(id.raw()))?;
    for (sym, at) in dyed {
        defs.defined.insert((Kind::Palette, sym), at);
    }
    for r in rows {
        for (kind, sym) in r.item.brings() {
            let key = (kind, sym.to_owned());
            defs.defined.entry(key).or_insert_with(|| r.at.clone());
        }
    }
    Ok(())
}

fn build_records(
    packs: &[Pack],
    defs: &Defs,
    view_base: &DatSet,
    c: &mut Compiled,
    clothing_only: bool,
) -> Result<(), Error> {
    let rows = packs.iter().flat_map(|p| &p.records);
    let rows = rows.filter(|r| !defs.skip.contains(&r.at));
    let made = {
        let view = View { base: view_base, c };
        let over = make::Over {
            era: view_base.era,
            record: &|id| view.get_portal(id.raw()),
            files: &make::DiskResources,
            defined: &|kind, sym| defs.defined.contains_key(&(kind, sym.to_owned())),
            id: &|kind, sym| c.lock.get(kind, sym),
        };
        // The clothing decides how the pictures it wears are made, so those are made again with it.
        let again = |r: &NewRecord| r.is_clothing() || matches!(r, NewRecord::Dyed(_));
        let mut dyes = Dyes::default();
        let now = rows.clone().filter(|r| !clothing_only || again(&r.item));
        let mut made = make::make(now, &over, &mut dyes)?;
        let colored = {
            let by_id: BTreeMap<u32, &make::Made> = made.iter().map(|m| (m.id.raw(), m)).collect();
            let over = make::Over {
                record: &|id| match by_id.get(&id.raw()) {
                    Some(m) => Some((m.bytes.clone(), m.version)),
                    None => (over.record)(id),
                },
                ..over
            };
            dyes.finish(rows, &over)?
        };
        let again: BTreeSet<DataId> = colored.iter().map(|m| m.id).collect();
        made.retain(|m| !again.contains(&m.id));
        made.extend(colored);
        made
    };
    if made.is_empty() {
        return Ok(());
    }
    let portal = c.records.entry(ModernDat::Portal).or_default();
    for m in made {
        let staged = Staged {
            bytes: m.bytes.into(),
            version: m.version,
        };
        let was = portal.insert(m.id.raw(), staged);
        if m.clothing {
            c.clothing_below.entry(m.id.raw()).or_insert(was);
        }
    }
    Ok(())
}

/// Portal-file record `id` as `c` compiles it over `base`: the packs' own, else the one under
/// them.
#[must_use]
pub fn portal_record(base: &DatSet, c: &Compiled, id: u32) -> Option<Vec<u8>> {
    crate::tables::Below::portal(&View { base, c }, id).map(|(b, _)| b)
}

/// Every vertex edit of every pack over the whole world, as [`vertices::gather_vertices`] gathers
/// them.
#[must_use]
pub fn gather_vertices(
    packs: &[Pack],
    overrides: &[Override],
    grid: &LandGrid,
) -> (VertexSets, Settled) {
    vertices::gather_vertices(&land_of(packs), overrides, grid)
}

/// The points of `c`'s world's scenery layer the packs set, over the layer `c` compiles: its
/// conflicts placed where they stand.
#[must_use]
pub fn gather_world_points(packs: &[Pack], base: &DatSet, c: &Compiled) -> (PointSets, Settled) {
    scenery::gather_world_points(&land_of(packs), &View { base, c }, &c.overrides, c.grid)
}

/// Compile again the scenery tiles in `touched`, after their points changed: each tile's record
/// is made again from the imports and the base. Every other record of `c` stands. The result is
/// what [`compile`] makes of the same packs, as long as `touched` holds every tile whose points
/// changed.
///
/// # Errors
/// As [`compile`].
pub fn recompile_scenery(
    packs: &[Pack],
    base: &DatSet,
    c: &mut Compiled,
    touched: &BTreeSet<(u16, u16)>,
) -> Result<(), Error> {
    if touched.is_empty() {
        return Ok(());
    }
    let none = BTreeMap::new();
    let imported = c.imported.get(&ModernDat::Portal).unwrap_or(&none).clone();
    let portal = c.records.entry(ModernDat::Portal).or_default();
    for tile in touched {
        let Some(id) = dereth_scenery::layer::tile_record(u32::from(tile.0), u32::from(tile.1))
        else {
            continue;
        };
        match imported.get(&id) {
            Some(s) => {
                portal.insert(id, s.clone());
            }
            None => {
                portal.remove(&id);
            }
        }
    }
    let said: BTreeSet<String> = touched.iter().map(|t| scenery::scenery_said(*t)).collect();
    c.summary.retain(|l| !said.contains(l));
    in_land(base, c, |below, l| {
        scenery::edit_scenery(&land_of(packs), below, l, Some(touched))
    })?;
    // A tile painted as the base holds it is left to the base, as a build leaves it.
    if let (Some(f), Some(portal)) = (
        base.file(ModernDat::Portal),
        c.records.get_mut(&ModernDat::Portal),
    ) {
        for tile in touched {
            let Some(id) = dereth_scenery::layer::tile_record(u32::from(tile.0), u32::from(tile.1))
            else {
                continue;
            };
            if portal.get(&id).is_some_and(|s| {
                f.base_entry(DataId(id)).is_some()
                    && f.read(DataId(id)).ok().as_deref() == Some(&*s.bytes)
            }) {
                portal.remove(&id);
            }
        }
    }
    c.records.retain(|_, r| !r.is_empty());
    Ok(())
}

fn fill_sql(
    packs: &[Pack],
    defined: &Defined,
    tokens: &BTreeMap<(usize, usize), Vec<Token>>,
    c: &mut Compiled,
) -> Result<(), Error> {
    let mut cells = land::cell_symbols(&land_of(packs), None);
    for (lb, rooms) in &c.rooms {
        cells.extend(rooms.keys().map(|r| (Kind::Cell, cell_symbol(r, *lb))));
    }
    // Each file filled: its pack, its place in the pack, its path under the output's folder.
    let mut filled: Vec<(usize, usize, PathBuf, String)> = Vec::new();
    for (pi, p) in packs.iter().enumerate() {
        for (fi, f) in p.sql.iter().enumerate() {
            let toks = &tokens[&(pi, fi)];
            for t in toks {
                if t.kind == Kind::Cell && !cells.contains(&(t.kind, t.symbol.clone())) {
                    return Err(Error::source(
                        &t.at,
                        format!(
                            "no pack places cell {}, which a spawn here stands in",
                            t.symbol
                        ),
                    ));
                }
                if t.kind.is_record() && !defined.contains_key(&(t.kind, t.symbol.clone())) {
                    return Err(Error::source(
                        &t.at,
                        format!("no pack defines {} {}", t.kind, t.symbol),
                    ));
                }
            }
            let lock = &c.lock;
            let text = sql::fill(&f.text, toks, |t| lock.get(t.kind, &t.symbol).unwrap_or(0));
            filled.push((pi, fi, Path::new(&p.name).join(&f.rel), text));
        }
    }
    // Every weenie class, spawn and quest two files set, settled; the statements of a source
    // that does not stand are left out of its file.
    let mut items: BTreeMap<SqlKey, Vec<(usize, SqlSet)>> = BTreeMap::new();
    for (k, (_, _, _, text)) in filled.iter().enumerate() {
        for set in conflict::sql_sets(text) {
            items.entry(set.key.clone()).or_default().push((k, set));
        }
    }
    let mut settled = Settled::default();
    let mut lost: BTreeMap<usize, BTreeSet<SqlKey>> = BTreeMap::new();
    for (key, sets) in &items {
        if sets.len() < 2 {
            continue;
        }
        let named: Vec<(String, Loc, &SqlSet)> = sets
            .iter()
            .map(|(k, set)| {
                let (pi, fi, _, _) = &filled[*k];
                (
                    packs[*pi].name.clone(),
                    Loc::new(&packs[*pi].sql[*fi].path, set.line),
                    set,
                )
            })
            .collect();
        let claims = conflict::sql_claims(&named);
        let item = Item {
            name: key.name(),
            landblocks: sets
                .iter()
                .flat_map(|(_, s)| s.landblocks.iter().copied())
                .collect(),
            place: sets.iter().find_map(|(_, s)| s.place),
        };
        let w = conflict::settle(&c.overrides, &item, &claims, &mut settled);
        for (j, (k, _)) in sets.iter().enumerate() {
            if claims[j].value() != claims[w].value() {
                lost.entry(*k).or_default().insert(key.clone());
            }
        }
    }
    for (k, (_, _, rel, text)) in filled.into_iter().enumerate() {
        let text = match lost.get(&k) {
            None => Some(text),
            Some(keys) => conflict::without(&text, keys),
        };
        if let Some(text) = text {
            c.sql.insert(rel, text);
        }
    }
    c.settled.insert(Part::Sql, settled);
    Ok(())
}

/// Every token of the packs' SQL, by pack and file, and every symbol a build numbers: the records
/// the packs define and the weenies and instances their SQL names.
type SqlSymbols = (
    BTreeMap<(usize, usize), Vec<Token>>,
    BTreeSet<(Kind, String)>,
);

fn sql_symbols(packs: &[Pack], defined: &Defined) -> Result<SqlSymbols, Error> {
    let mut tokens: BTreeMap<(usize, usize), Vec<Token>> = BTreeMap::new();
    let mut wanted: BTreeSet<(Kind, String)> = defined.keys().cloned().collect();
    for (pi, p) in packs.iter().enumerate() {
        for (fi, f) in p.sql.iter().enumerate() {
            let toks = sql::tokens(&f.path, &p.name, &f.text)?;
            // A cell is numbered where it is placed: a pack's cell with the others, a dropped
            // building's room with its building's, in their order.
            for t in &toks {
                if !t.kind.is_record() && t.kind != Kind::Cell {
                    wanted.insert((t.kind, t.symbol.clone()));
                }
            }
            tokens.insert((pi, fi), toks);
        }
    }
    Ok((tokens, wanted))
}

/// Leave to the base every record (of the landblocks in `only`, or every record) that came out
/// as the base holds it, but one an import deletes: the base's copy is hidden, so the world holds
/// it only as its own.
fn leave_to_base(c: &mut Compiled, base: &DatSet, only: Option<&BTreeSet<u16>>) {
    for (t, records) in &mut c.records {
        let Some(f) = base.file(*t) else { continue };
        let deleted = covered(&c.tombstones, *t);
        #[allow(clippy::cast_possible_truncation)] // a cell id's top half is its landblock
        records.retain(|id, s| {
            if only.is_some_and(|o| *t != ModernDat::Cell || !o.contains(&((id >> 16) as u16))) {
                return true;
            }
            f.base_entry(DataId(*id)).is_none()
                || deleted(*id)
                || f.read(DataId(*id)).ok().as_deref() != Some(&*s.bytes)
        });
    }
    c.records.retain(|_, r| !r.is_empty());
}

/// Compile `packs` (the world's, in load order) over `base`, keeping the ids `lock` holds.
///
/// # Errors
/// A source that does not hold together (an unknown symbol, a static that is not there, an
/// override that names no pack of the world), and the data files' errors. Conflicts are no
/// error here: they are kept in [`Compiled::settled`].
pub fn compile(
    world: &World,
    packs: &[Pack],
    base: &DatSet,
    lock: &Lock,
) -> Result<Compiled, Error> {
    compile_with(world, packs, base, lock, None)
}

/// [`compile`], with the player's Asheron's Call 2 install `ac2` the AC2 dungeon kits the packs
/// ask for are made from ([`crate::ac2_kit`]).
///
/// # Errors
/// As [`compile`], and a pack that asks for an AC2 kit when there is no install to make it from.
pub fn compile_with(
    world: &World,
    packs: &[Pack],
    base: &DatSet,
    lock: &Lock,
    ac2: Option<&dereth_ac2_convert::source::Ac2>,
) -> Result<Compiled, Error> {
    for o in &world.overrides {
        for name in [&o.pack, &o.over] {
            if !packs.iter().any(|p| p.name == *name) {
                return Err(Error::source(
                    &o.at,
                    format!("the world has no pack named {name}"),
                ));
            }
        }
    }
    let mut c = Compiled {
        lock: lock.clone(),
        overrides: world.overrides.clone(),
        ..Compiled::default()
    };
    read_imports(world, base, &mut c)?;
    land_layer(world, base, &mut c)?;
    let edits = land_of(packs);
    check_vertices(&edits, &c.grid)?;
    let mut defs = defined_records(packs, &c.overrides, &c.lock)?;
    dyed_palettes(packs, base, &c, &mut defs)?;
    // Every symbol the SQL names, and every new cell, read before anything is numbered.
    let (tokens, mut wanted) = sql_symbols(packs, &defs.defined)?;
    wanted.extend(land::cell_symbols(&edits, None));
    let mut lock = c.lock.clone();
    c.numbered = number(
        &mut lock,
        &wanted,
        base,
        &c.imported,
        &c.tombstones,
        world.id_start(Kind::Wcid),
    )?;
    c.lock = lock;
    build_records(packs, &defs, base, &mut c, false)?;
    c.settled.insert(Part::Records, defs.settled.clone());
    ac2_kits(packs, &world.imports, base, ac2, &mut c)?;
    in_land(base, &mut c, |below, l| {
        land::edit_landblocks(&edits, below, l, None)?;
        scenery::edit_scenery(&edits, below, l, None)
    })?;
    game_tables(packs, base, &mut c)?;
    fill_sql(packs, &defs.defined, &tokens, &mut c)?;
    // A record that came out as the base holds it is left to the base.
    leave_to_base(&mut c, base, None);
    in_land(base, &mut c, |below, l| land::flag_statics(l, below, None))?;
    Ok(c)
}

/// The game's tables the packs change, over those below, on the terrain as edited.
fn game_tables(packs: &[Pack], base: &DatSet, c: &mut Compiled) -> Result<(), Error> {
    let mut settled = Settled::default();
    let written = {
        let view = View { base, c };
        crate::tables::compile(packs, &c.overrides, base.era, &view, &mut settled)?
    };
    for w in written {
        let was = c.records.entry(ModernDat::Portal).or_default().insert(
            w.id,
            Staged {
                bytes: w.bytes.into(),
                version: w.version,
            },
        );
        c.tables_below.entry(w.id).or_insert(was);
        c.tables_said.push(w.summary.clone());
        c.summary.push(w.summary);
    }
    c.settled.insert(Part::Tables, settled);
    Ok(())
}

/// Compile the game's tables again, after the packs' rows of them changed: each table record
/// they wrote is put back as it was below them, then the tables are compiled over it as
/// [`compile`] compiles them. A table that comes out as the base holds it is left to the base.
///
/// # Errors
/// As [`compile`]: a row that doesn't apply, or a conflict.
pub fn recompile_tables(packs: &[Pack], base: &DatSet, c: &mut Compiled) -> Result<(), Error> {
    let portal = c.records.entry(ModernDat::Portal).or_default();
    for (id, was) in std::mem::take(&mut c.tables_below) {
        match was {
            Some(s) => {
                portal.insert(id, s);
            }
            None => {
                portal.remove(&id);
            }
        }
    }
    let said = std::mem::take(&mut c.tables_said);
    c.summary.retain(|l| !said.contains(l));
    game_tables(packs, base, c)?;
    if let (Some(f), Some(portal)) = (
        base.file(ModernDat::Portal),
        c.records.get_mut(&ModernDat::Portal),
    ) {
        let ids: Vec<u32> = c.tables_below.keys().copied().collect();
        for id in ids {
            if portal.get(&id).is_some_and(|s| {
                f.base_entry(DataId(id)).is_some()
                    && f.read(DataId(id)).ok().as_deref() == Some(&*s.bytes)
            }) {
                portal.remove(&id);
            }
        }
    }
    c.records.retain(|_, r| !r.is_empty());
    Ok(())
}

/// Make the packs' palettes, palette sets and clothing tables again, after their rows changed: what
/// they were written over is put back, new ones are numbered after those the lockfile holds, and
/// they are made as [`compile`] makes them. Every other record stands.
///
/// # Errors
/// As [`compile`].
pub fn recompile_clothing(packs: &[Pack], base: &DatSet, c: &mut Compiled) -> Result<(), Error> {
    let portal = c.records.entry(ModernDat::Portal).or_default();
    for (id, was) in std::mem::take(&mut c.clothing_below) {
        match was {
            Some(s) => {
                portal.insert(id, s);
            }
            None => {
                portal.remove(&id);
            }
        }
    }
    let mut defs = defined_records(packs, &c.overrides, &c.lock)?;
    dyed_palettes(packs, base, c, &mut defs)?;
    let wanted: BTreeSet<(Kind, String)> = defs.defined.keys().cloned().collect();
    let mut lock = c.lock.clone();
    let numbered = number(&mut lock, &wanted, base, &c.imported, &c.tombstones, 0)?;
    c.lock = lock;
    c.numbered.extend(numbered);
    build_records(packs, &defs, base, c, true)?;
    c.settled.insert(Part::Records, defs.settled);
    c.records.retain(|_, r| !r.is_empty());
    Ok(())
}

/// Compile again the landblocks in `touched`, after their operations changed: their terrain and
/// statics records are made again from the imports and the base, and replace what `c` held for
/// them. Every other record of `c` stands. The result is what [`compile`] makes of the same
/// packs, as long as `touched` holds every landblock the change reaches: those whose files
/// changed, and every landblock that holds a copy of a vertex whose value changed.
///
/// # Errors
/// As [`compile`].
pub fn recompile_landblocks(
    packs: &[Pack],
    base: &DatSet,
    c: &mut Compiled,
    touched: &BTreeSet<u16>,
) -> Result<(), Error> {
    let none = BTreeMap::new();
    let imported = c.imported.get(&ModernDat::Cell).unwrap_or(&none);
    let cells = c.records.entry(ModernDat::Cell).or_default();
    for lb in touched {
        // The landblock's terrain, statics and indoor cells, as the imports left them.
        let ids: Vec<u32> = cells
            .range((u32::from(*lb) << 16)..=((u32::from(*lb) << 16) | 0xFFFF))
            .map(|(id, _)| *id)
            .filter(|id| matches!(id & 0xFFFF, 0xFFFE | 0xFFFF) || id & 0xFFFF >= 0x0100)
            .collect();
        for id in ids {
            cells.remove(&id);
        }
        for low in [0xFFFF, 0xFFFE] {
            let id = (u32::from(*lb) << 16) | low;
            if let Some(s) = imported.get(&id) {
                cells.insert(id, s.clone());
            }
        }
        for (id, s) in
            imported.range((u32::from(*lb) << 16) | 0x0100..((u32::from(*lb) << 16) | 0xFFFE))
        {
            cells.insert(*id, s.clone());
        }
        c.statics.remove(lb);
        c.warnings.remove(lb);
        c.cells.remove(lb);
        c.rooms.remove(lb);
        c.dropped.remove(lb);
        c.houses.remove(lb);
        let first = u32::from(*lb) << 16;
        c.cell_statics
            .retain(|id, _| !(first..=first | 0xFFFF).contains(id));
        c.cell_static_adds
            .retain(|id, _| !(first..=first | 0xFFFF).contains(id));
        c.settled.remove(&Part::Statics(*lb));
        c.settled.remove(&Part::CellStatics(*lb));
    }
    let names: BTreeSet<String> = touched.iter().map(|lb| format!("{lb:04X}:")).collect();
    c.summary
        .retain(|l| !names.iter().any(|n| l.starts_with(n.as_str())));
    // A new cell is numbered as a build numbers it, and keeps its number after.
    let edits = land_of(packs);
    let mut lock = c.lock.clone();
    let numbered = number(
        &mut lock,
        &land::cell_symbols(&edits, Some(touched)),
        base,
        &c.imported,
        &c.tombstones,
        0,
    )?;
    c.lock = lock;
    c.numbered.extend(numbered);
    in_land(base, c, |below, l| {
        land::edit_landblocks(&edits, below, l, Some(touched))
    })?;
    leave_to_base(c, base, Some(touched));
    in_land(base, c, |below, l| {
        land::flag_statics(l, below, Some(touched))
    })
}

/// Number the symbols and fill the SQL again, after the packs' SQL changed: every symbol is
/// numbered from `lock`, the lockfile the world was opened with, as [`compile`] numbers them, and
/// every file is filled anew. The records stand.
///
/// # Errors
/// A token that does not read, a record symbol no pack defines, a span with no id left.
pub fn refresh_sql(
    world: &World,
    packs: &[Pack],
    base: &DatSet,
    lock: &Lock,
    c: &mut Compiled,
) -> Result<(), Error> {
    let mut defs = defined_records(packs, &c.overrides, &c.lock)?;
    dyed_palettes(packs, base, c, &mut defs)?;
    let defined = defs.defined;
    let (tokens, mut wanted) = sql_symbols(packs, &defined)?;
    wanted.extend(land::cell_symbols(&land_of(packs), None));
    let mut lock = lock.clone();
    // The cells and the clothing keep the numbers their records were made with, and the loot tables
    // the numbers they were first given, which the editor knows them by; so do the spawns a dropped
    // building's or copied dungeon's row names, which a world repository's placements carry.
    for kind in [
        Kind::Cell,
        Kind::Treasure,
        Kind::Palette,
        Kind::PaletteSet,
        Kind::Clothing,
    ] {
        for (symbol, id) in c.lock.of(kind) {
            if lock.get(kind, symbol).is_none() {
                lock.insert(kind, symbol, id);
            }
        }
    }
    let dropped = land::drop_spawn_symbols(&land_of(packs));
    for (symbol, id) in c.lock.of(Kind::Guid) {
        if dropped.contains(symbol) && lock.get(Kind::Guid, symbol).is_none() {
            lock.insert(Kind::Guid, symbol, id);
        }
    }
    c.numbered = number(
        &mut lock,
        &wanted,
        base,
        &c.imported,
        &c.tombstones,
        world.id_start(Kind::Wcid),
    )?;
    c.lock = lock;
    c.sql.clear();
    fill_sql(packs, &defined, &tokens, c)
}

/// Write `c` as an overlay folder at `dir` (made fresh) over `base`, for the world `key`.
///
/// # Errors
/// The writer's errors.
pub fn write_overlay(c: &Compiled, base: &DatSet, key: &str, dir: &Path) -> Result<(), Error> {
    write_records(&c.records, &c.tombstones, base, key, dir)
}

/// [`write_overlay`] for `world`, numbered by its content in the world's ledger as
/// [`build_numbered`] numbers it (following `last`), the ledger's new line written with it.
/// Answers its generation.
///
/// # Errors
/// The writer's errors, and a ledger that doesn't read or write.
pub fn write_overlay_numbered(
    c: &Compiled,
    base: &DatSet,
    world: &World,
    dir: &Path,
    last: Option<&Path>,
) -> Result<u32, Error> {
    let n = crate::publish::Numbered::of(&world.path, &c.records, &c.tombstones)?;
    write_records_after(
        &c.records,
        &c.tombstones,
        base,
        &world.key,
        dir,
        n.generation,
        last,
    )?;
    n.record()?;
    Ok(n.generation)
}

/// Write `records` and the deletions `tombstones` as an overlay folder at `dir` (made fresh)
/// over `base`, for the world `key`, as [`write_overlay`] writes a compiled world.
///
/// # Errors
/// The writer's errors.
pub fn write_records(
    records: &Records,
    tombstones: &BTreeMap<ModernDat, BTreeSet<(u32, u32)>>,
    base: &DatSet,
    key: &str,
    dir: &Path,
) -> Result<(), Error> {
    write_records_at(records, tombstones, base, key, dir, 1)
}

/// [`write_records`] at generation `generation` of the overlay's content
/// ([`dereth_dat::generations`]): its iterations run on from the files' own, `generation` of them,
/// its records in the last. Generation 1 is [`write_records`]'s one revision.
///
/// # Errors
/// The writer's errors.
pub fn write_records_at(
    records: &Records,
    tombstones: &BTreeMap<ModernDat, BTreeSet<(u32, u32)>>,
    base: &DatSet,
    key: &str,
    dir: &Path,
    generation: u32,
) -> Result<(), Error> {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    for t in ModernDat::ALL {
        let records = records.get(&t);
        let gone = tombstones.get(&t);
        if records.is_none_or(BTreeMap::is_empty) && gone.is_none_or(BTreeSet::is_empty) {
            continue;
        }
        let Some(file) = base.file(t) else {
            return Err(Error::Dat(format!(
                "the overlay changes {}, which the files do not have",
                base.base_name(t)
            )));
        };
        let iterations =
            dereth_dat::generations::iterations(decompose::revision_over(file), generation);
        let revision = *iterations.last().expect("one iteration at least");
        let path = dir.join(container_name(t));
        let mut w = OverlayWriter::open_or_create(&path, file, base.base_name(t), key, 0)?;
        for (id, mask) in gone.into_iter().flatten() {
            w.tombstone(DataId(*id), *mask, revision)?;
        }
        for (id, s) in records.into_iter().flatten() {
            w.put(DataId(*id), &s.bytes, s.version, revision, 0)?;
        }
        for i in iterations {
            w.add_iteration(i, 0)?;
        }
        w.flush(0)?;
    }
    Ok(())
}

/// What [`write_records_after`] did: how many records it kept in the iterations they had, how many
/// went into the new generation's (changed or new) and how many it deleted there; and why the
/// last overlay was not followed, when it was not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Followed {
    /// Whether a last overlay was followed.
    pub followed: bool,
    pub kept: usize,
    pub changed: usize,
    pub deleted: usize,
    pub restarted: Option<String>,
}

/// [`write_records_at`], following `last`, the overlay the world was last served with (it may be
/// `dir` itself): a record that reads as it did there keeps its iteration, and only what changed
/// goes into the generation's last ([`dereth_dat::revise::revise_folder_at`]), so a client is sent
/// what changed alone. Without a last overlay, or with one this world's can't follow (another
/// world's, over other files, or numbered past `generation`), everything is the generation's, as
/// [`write_records_at`] writes it, and why is answered. `dir` is replaced once the whole overlay is
/// written.
///
/// # Errors
/// The writer's errors, and a last overlay that won't read.
pub fn write_records_after(
    records: &Records,
    tombstones: &BTreeMap<ModernDat, BTreeSet<(u32, u32)>>,
    base: &DatSet,
    key: &str,
    dir: &Path,
    generation: u32,
    last: Option<&Path>,
) -> Result<Followed, Error> {
    let everything = || Followed {
        changed: records.values().map(BTreeMap::len).sum(),
        deleted: tombstones.values().map(BTreeSet::len).sum(),
        ..Followed::default()
    };
    let Some(last) = last.filter(|l| l.is_dir()) else {
        write_records_at(records, tombstones, base, key, dir, generation)?;
        return Ok(everything());
    };
    let name = dir
        .file_name()
        .map_or_else(|| "overlay".into(), |n| n.to_string_lossy().into_owned());
    let fresh = dir.with_file_name(format!(".{name}-fresh"));
    let next = dir.with_file_name(format!(".{name}-next"));
    let result = (|| -> Result<Followed, Error> {
        write_records_at(records, tombstones, base, key, &fresh, generation)?;
        if next.exists() {
            std::fs::remove_dir_all(&next).map_err(|e| Error::io(&next, e))?;
        }
        std::fs::create_dir_all(&next).map_err(|e| Error::io(&next, e))?;
        let bases: Vec<(ModernDat, dereth_dat::DatFile)> =
            base.files().map(|(t, f)| (t, f.clone())).collect();
        let followed = dereth_dat::revise::revise_folder_at(
            &bases,
            Some(&OverlayDir::new(last)?),
            &OverlayDir::new(&fresh)?,
            &OverlayDir::new(&next)?,
            key,
            Some(generation),
        );
        let (from, done) = match followed {
            Ok(files) => (
                &next,
                Followed {
                    followed: true,
                    kept: files.iter().map(|(_, r)| r.kept).sum(),
                    changed: files.iter().map(|(_, r)| r.changed).sum(),
                    deleted: files.iter().map(|(_, r)| r.deleted).sum(),
                    restarted: None,
                },
            ),
            Err(
                e @ (dereth_dat::revise::ReviseError::Numbering { .. }
                | dereth_dat::revise::ReviseError::OwnIterations(_)
                | dereth_dat::revise::ReviseError::Overlay(
                    dereth_dat::overlay::OverlayError::OtherWorld { .. }
                    | dereth_dat::overlay::OverlayError::BaseMismatch { .. },
                )),
            ) => (
                &fresh,
                Followed {
                    restarted: Some(e.to_string()),
                    ..everything()
                },
            ),
            Err(e) => return Err(Error::Dat(e.to_string())),
        };
        if dir.exists() {
            std::fs::remove_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        std::fs::rename(from, dir).map_err(|e| Error::io(dir, e))?;
        Ok(done)
    })();
    for d in [&fresh, &next] {
        let _ = std::fs::remove_dir_all(d);
    }
    result
}

/// What [`build`] did.
#[derive(Clone, Debug)]
pub struct Built {
    /// The output folder.
    pub out: PathBuf,
    /// Each overlay container written, with how many records it holds and deletes.
    pub containers: Vec<(PathBuf, usize, usize)>,
    /// How many SQL files were written.
    pub sql_files: usize,
    /// The symbols numbered in this build.
    pub numbered: Vec<(Kind, String, u32)>,
    /// One line for each landblock edited.
    pub summary: Vec<String>,
    /// What the checks warn of, which stops nothing.
    pub warnings: Vec<String>,
    /// Whether the build matched what was already there (with `check`, nothing is written).
    pub current: bool,
    /// Where two packs disagreed and the world's overrides said which wins.
    pub overridden: Vec<conflict::Overridden>,
    /// The overlay's generation ([`build_numbered`]); 1 when not numbered.
    pub generation: u32,
}

/// Every data id the compiled SQL names, placed at its pack's source file and line (filling a
/// token in never moves a line).
#[must_use]
pub fn sql_named(packs: &[Pack], c: &Compiled) -> Vec<crate::sql_ids::Named> {
    let mut out = Vec::new();
    for p in packs {
        for f in &p.sql {
            if let Some(text) = c.sql.get(&Path::new(&p.name).join(&f.rel)) {
                out.extend(crate::sql_ids::named_ids(&f.path, text));
            }
        }
    }
    out
}

fn read_tree(dir: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>, Error> {
    let mut out = BTreeMap::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| Error::io(&d, e))? {
            let p = e.map_err(|e| Error::io(&d, e))?.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(dir).unwrap_or(&p).to_path_buf();
                out.insert(rel, std::fs::read(&p).map_err(|e| Error::io(&p, e))?);
            }
        }
    }
    Ok(out)
}

fn write_sql(c: &Compiled, dir: &Path) -> Result<(), Error> {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    for (rel, text) in &c.sql {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        std::fs::write(&path, text).map_err(|e| Error::io(&path, e))?;
    }
    Ok(())
}

fn replace_dir(from: &Path, to: &Path) -> Result<(), Error> {
    if to.exists() {
        std::fs::remove_dir_all(to).map_err(|e| Error::io(to, e))?;
    }
    if from.exists() {
        std::fs::rename(from, to).map_err(|e| Error::io(to, e))?;
    }
    Ok(())
}

/// Build the world at `world_path` over the files in `dats`, into `out` (the world's own output
/// folder when `None`): the overlay in `out/overlay`, the SQL in `out/sql`, and the lockfile beside
/// the world file. With `check`, build into a scratch folder instead, compare, and write nothing.
///
/// # Errors
/// As [`compile`]; every conflict the world's overrides do not settle ([`Error::Conflicts`]),
/// records that fail the checks ([`Error::Invalid`]), and the writer's errors.
pub fn build(
    world_path: &Path,
    dats: &Path,
    out: Option<&Path>,
    check: bool,
) -> Result<Built, Error> {
    build_with(world_path, dats, out, check, None)
}

/// [`build`], with the player's Asheron's Call 2 install `ac2` the AC2 dungeon kits the packs ask
/// for are made from ([`crate::ac2_kit`]).
///
/// # Errors
/// As [`build`], and a pack that asks for an AC2 kit with no install given.
pub fn build_with(
    world_path: &Path,
    dats: &Path,
    out: Option<&Path>,
    check: bool,
    ac2: Option<&dereth_ac2_convert::source::Ac2>,
) -> Result<Built, Error> {
    build_inner(world_path, dats, out, check, ac2, None)
}

/// [`build`], its overlay numbered by its content in the world's ledger
/// ([`crate::publish::Numbered`]), as an export serves it: a changed overlay gets the next
/// generation, so a client that holds the last one patches again, and an unchanged one keeps its
/// own. The ledger's new line is written with the build. Following `last`, the overlay the world
/// was last served with, only what changed takes the new generation ([`write_records_after`]).
///
/// # Errors
/// As [`build`], and a ledger that doesn't read or write.
pub fn build_numbered(
    world_path: &Path,
    dats: &Path,
    out: Option<&Path>,
    last: Option<&Path>,
) -> Result<Built, Error> {
    build_inner(world_path, dats, out, false, None, Some(last))
}

fn build_inner(
    world_path: &Path,
    dats: &Path,
    out: Option<&Path>,
    check: bool,
    ac2: Option<&dereth_ac2_convert::source::Ac2>,
    numbered: Option<Option<&Path>>,
) -> Result<Built, Error> {
    let world = World::read(world_path)?;
    let packs = world
        .packs
        .iter()
        .map(|p| source::read_pack(p))
        .collect::<Result<Vec<_>, _>>()?;
    let mut names = BTreeSet::new();
    for p in &packs {
        if !names.insert(p.name.clone()) {
            return Err(Error::source(
                &Loc::new(&world.path, 0),
                format!("two packs are named {}", p.name),
            ));
        }
    }
    let base = DatSet::for_world(dats, world.era)?;
    let lock_path = world.lock_path();
    let lock = Lock::read(&lock_path)?;
    let c = compile_with(&world, &packs, &base, &lock, ac2)?;
    let conflicts = c.conflicts();
    if !conflicts.is_empty() {
        return Err(Error::Conflicts(conflicts.into_iter().cloned().collect()));
    }
    let out = out.map_or_else(|| world.out.clone(), Path::to_path_buf);
    std::fs::create_dir_all(&out).map_err(|e| Error::io(&out, e))?;
    let staging = out.join(".building");
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(|e| Error::io(&staging, e))?;
    }
    let result = (|| {
        let numbered = if let Some(last) = numbered {
            let n = crate::publish::Numbered::of(&world.path, &c.records, &c.tombstones)?;
            write_records_after(
                &c.records,
                &c.tombstones,
                &base,
                &world.key,
                &staging.join("overlay"),
                n.generation,
                last,
            )?;
            Some(n)
        } else {
            write_overlay(&c, &base, &world.key, &staging.join("overlay"))?;
            None
        };
        write_world_files(&world, &c.sql, &staging.join("overlay"))?;
        write_sql(&c, &staging.join("sql"))?;
        // The checks, over the overlay as it was written; its files are closed again before it
        // is moved into place.
        let report = {
            let layered = base.with_overlay(&staging.join("overlay"), Some(&world.key))?;
            let mut report = crate::validate::validate_over(
                &layered,
                &crate::validate::Scope::of(&c),
                Some(&c.imported),
            );
            report
                .warnings
                .extend(c.warnings.values().flatten().cloned());
            report
                .problems
                .extend(crate::sql_ids::check(&layered, &sql_named(&packs, &c)));
            let looks = crate::ac2_kit::check_packs(&packs, &c.ac2_pieces);
            for x in crate::content_check::check_packs(
                &packs,
                &c,
                &base,
                &crate::content_check::Known::default(),
            )
            .into_iter()
            .chain(looks)
            {
                let line = format!("{}: {}", x.at, x.text);
                if x.warning {
                    report.warnings.push(line);
                } else {
                    report.problems.push(line);
                }
            }
            // The packs' spawns in rooms, each on its room's floor: warnings here, as a build
            // knows no weenie but the packs' own and so can't tell what hangs on a wall (a house's
            // hook) from what stands; the editor, which knows the server's world, finds them
            // faults.
            report.warnings.extend({
                let (classes, symbols) = crate::floor::pack_kinds(&packs);
                crate::floor::check_packs(&packs, &c.lock, &layered, &|p, w| {
                    crate::sql_ids::number(w)
                        .and_then(|n| classes.get(&n))
                        .or_else(|| symbols.get(&crate::edit::token_symbol(&p.name, w)?))
                        .copied()
                })
            });
            report
        };
        if !report.problems.is_empty() {
            return Err(Error::Invalid(report.problems));
        }
        let mut containers = Vec::new();
        for t in ModernDat::ALL {
            let path = staging.join("overlay").join(container_name(t));
            if path.is_file() {
                containers.push((
                    out.join("overlay").join(container_name(t)),
                    c.records.get(&t).map_or(0, BTreeMap::len),
                    c.tombstones.get(&t).map_or(0, BTreeSet::len),
                ));
            }
        }
        let lock_text = c.lock.render();
        let current = read_tree(&staging.join("overlay"))? == read_tree(&out.join("overlay"))?
            && read_tree(&staging.join("sql"))? == read_tree(&out.join("sql"))?
            && std::fs::read_to_string(&lock_path).ok().as_deref() == Some(lock_text.as_str());
        if !check {
            replace_dir(&staging.join("overlay"), &out.join("overlay"))?;
            replace_dir(&staging.join("sql"), &out.join("sql"))?;
            if std::fs::read_to_string(&lock_path).ok().as_deref() != Some(lock_text.as_str()) {
                std::fs::write(&lock_path, &lock_text).map_err(|e| Error::io(&lock_path, e))?;
            }
            if let Some(n) = &numbered {
                n.record()?;
            }
        }
        Ok(Built {
            out: out.clone(),
            containers,
            sql_files: c.sql.len(),
            numbered: c.numbered.clone(),
            summary: c.summary.clone(),
            warnings: report.warnings,
            current,
            overridden: c.overridden().into_iter().cloned().collect(),
            generation: numbered.map_or(1, |n| n.generation),
        })
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// The record `id` of the file `t` under the packs: the imports', else the base's unless an
/// import deletes it.
#[must_use]
pub fn read_under(c: &Compiled, base: &DatSet, t: ModernDat, id: u32) -> Option<Vec<u8>> {
    View { base, c }.get(t, id).map(|(b, _)| b)
}

/// The record `id` of the file `t` as the compiled world reads it: the overlay's, else the
/// base's unless the overlay deletes it.
#[must_use]
pub fn read_compiled(c: &Compiled, base: &DatSet, t: ModernDat, id: u32) -> Option<Vec<u8>> {
    if let Some(s) = c.records.get(&t).and_then(|r| r.get(&id)) {
        return Some(s.bytes.to_vec());
    }
    let view = View { base, c };
    if view.deleted(t, id) {
        return None;
    }
    let f = match t {
        ModernDat::Portal | ModernDat::HighRes => base.file(base.portal_holder(DataId(id))?)?,
        other => base.file(other)?,
    };
    f.read(DataId(id)).ok()
}
