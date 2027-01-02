//! The records a world brings of its own (its packs' `records/` and `art/`) and the land it changes
//! (their `edits/`), laid over a month's data files.
//!
//! Each of the world's own updates may bring some, for its month and every later one
//! ([`dereth_artwork::own`]). They go into the overlay of the month's restore; a month played on its
//! base pair as it is gets an overlay that holds them alone. Their ids are those of the world's
//! `world.lock`: nothing here gives one but `world number`, and nothing else writes in the world's
//! folder.
//!
//! A world on a land of its own is another matter: what it brings is in the overlay the world
//! builder made of the land.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_artwork::borrow::summary;
use dereth_artwork::make::Made;
use dereth_artwork::own::{self, Own, Without, LOCK};
use dereth_dat::overlay::OverlayDir;
use dereth_dat::{decompose, ContainerEra, DatFile, ModernDat};
use dereth_land_edits::land::Below;
use dereth_pack::error::{Error, Loc};
use dereth_pack::lineage::{Lineage, Restore};
use dereth_pack::store::DiskStore;
use dereth_primitives::{DataId, EraId};
use empyrean_world_db::closure::Dats;
use empyrean_world_db::layers::Folding;
use empyrean_world_db::world::Ac1World;

use super::borrow::{self, AtHand};
use super::restores::{self, Scratch};

/// What the updates written in the world `world` bring, with what isn't saved yet, in the folder
/// `unsaved`, in place of what is.
///
/// # Errors
/// A world that doesn't read, and a row, a scene or a lockfile that doesn't; not one that something
/// in `unsaved` takes the place of.
pub(super) fn of(world: &Path, unsaved: Option<&Path>) -> Result<Own, String> {
    let lineage =
        Lineage::read_world_file::<Ac1World>(&DiskStore, world).map_err(|e| e.to_string())?;
    let (mut own, wrong) = Own::of_world(&lineage, world);
    let counts = |e: &&Error| match (e, unsaved) {
        (
            Error::Source {
                at: Loc { file, .. },
                ..
            }
            | Error::Io { path: file, .. },
            Some(unsaved),
        ) => !is_replaced(&lineage, world, unsaved, file),
        _ => true,
    };
    if let Some(e) = wrong.iter().find(counts) {
        return Err(e.to_string());
    }
    if let Some(unsaved) = unsaved {
        own.put_folder(unsaved).map_err(|e| e.to_string())?;
        // The saved one isn't read where no saved pack is, and what isn't saved may go by it.
        if !unsaved.join(LOCK).is_file() && own.last().is_some() {
            let saved = folder_of(world).join(LOCK);
            own.lock = own::WorldLock::read(&saved).map_err(|e| e.to_string())?;
        }
    }
    Ok(own)
}

/// Whether something in the folder `unsaved` takes the place of the saved `file` of the world
/// `world`: a pack does of all that the pack of its name in that update has, and a lockfile of the
/// world's.
fn is_replaced(lineage: &Lineage, world: &Path, unsaved: &Path, file: &Path) -> bool {
    let has = |update: &str, pack: &Path| {
        let name = pack.file_name();
        name.is_some_and(|n| unsaved.join(update).join(n).is_dir())
    };
    if file == folder_of(world).join(LOCK) {
        return unsaved.join(LOCK).is_file();
    }
    lineage.layers.iter().any(|l| {
        let mut packs = l.packs.iter();
        packs.any(|p| file.starts_with(p) && has(&l.id, p))
    })
}

/// Whether the world `world` is on a land of its own.
fn on_a_land(world: &Path) -> Result<bool, String> {
    let lineage =
        Lineage::read_world_file::<Ac1World>(&DiskStore, world).map_err(|e| e.to_string())?;
    Ok(lineage.begun.is_none() && dereth_pack::land::is_own(&lineage.base_file))
}

/// [`of`] for what is made of a world's months: nothing of a world on a land of its own.
///
/// # Errors
/// As [`of`].
pub(super) fn over_months(world: &Path, unsaved: Option<&Path>) -> Result<Own, String> {
    if on_a_land(world)? {
        return Ok(Own::default());
    }
    of(world, unsaved)
}

fn folder_of(world: &Path) -> PathBuf {
    match world.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// Have every layer of `f` that `own` brings something to restore its portal file, and its cell file
/// where that is land, if only to what it is, so that the records are laid over it.
pub(super) fn restore_files(f: &mut Folding, own: &Own) {
    for id in f.ids.clone() {
        if !own.is_empty(&id) {
            f.restore_unchanged(&id, "portal");
        }
        if own.has_land(&id) {
            f.restore_unchanged(&id, "cell");
        }
    }
}

/// A data file of a month as its restore made it, and how records are laid over it.
struct Laying {
    which: ModernDat,
    /// The file of the base pair.
    base: DatFile,
    month: DatFile,
    revision: u32,
    /// What the overlay says the base file is called.
    name: String,
}

impl Laying {
    /// The file `table` of the month of `layer`, which `restore` was built for into the overlay
    /// `dir` from `dats`, for the world `key`.
    fn open(
        (which, table): (ModernDat, &str),
        (layer, restore): (&str, &Restore),
        dats: &Dats,
        dir: &OverlayDir,
        key: &str,
    ) -> Result<Self, String> {
        let base = restore
            .files
            .get(table)
            .and_then(|f| dats.path(table, f.base))
            .ok_or_else(|| format!("{layer}: the month's {table} file is missing"))?;
        let file = DatFile::open(base).map_err(|e| format!("{}: {e}", base.display()))?;
        let over = dir
            .layer_over(which, &file, Some(key))
            .map_err(|e| e.to_string())?;
        let revision = (over.as_ref())
            .and_then(|l| l.iterations().last().copied())
            .unwrap_or_else(|| decompose::revision_over(&file));
        let name = over.as_ref().map_or_else(
            || {
                let name = base.file_name().unwrap_or_default();
                name.to_string_lossy().into_owned()
            },
            |l| l.manifest().base_name.clone(),
        );
        let month = match over {
            Some(l) => file.layered(std::sync::Arc::new(l)),
            None => file.base(),
        };
        Ok(Self {
            which,
            base: file,
            month,
            revision,
            name,
        })
    }

    /// Write `records` over it in the overlay `dir` of the world `key`.
    fn write<'r>(
        self,
        records: impl Iterator<Item = (DataId, &'r [u8], u16)>,
        dir: &OverlayDir,
        key: &str,
    ) -> Result<(), String> {
        let (which, name, revision, base) = (self.which, self.name, self.revision, self.base);
        // What is written isn't read at once.
        drop(self.month);
        let mut w = dir
            .writer(which, &base, &name, key, 0)
            .map_err(|e| e.to_string())?;
        for (id, bytes, version) in records {
            w.put(id, bytes, version, revision, 0)
                .map_err(|e| e.to_string())?;
        }
        w.add_iteration(revision, 0).map_err(|e| e.to_string())?;
        w.flush(0).map_err(|e| e.to_string())
    }
}

/// Lay what `own` brings to the month of `layer` into `overlay`, which `restore` was built into
/// from `dats` for the world `key`; `hand` has the files of what it borrows. What the month can't
/// have of that is answered in words.
///
/// # Errors
/// What [`Own::make`] refuses, and files that don't read or write.
pub(super) fn lay(
    own: &Own,
    layer: &str,
    restore: &Restore,
    (dats, hand): (&Dats, &AtHand<'_>),
    overlay: &Path,
    key: &str,
) -> Result<Vec<String>, String> {
    if own.is_empty(layer) {
        return Ok(Vec::new());
    }
    let dir = OverlayDir::new(overlay).map_err(|e| e.to_string())?;
    let open = |file| Laying::open(file, (layer, restore), dats, &dir, key);
    let portal = open((ModernDat::Portal, "portal"))?;
    let (made, without) = make(own, layer, &portal.month, hand)?;
    let mut cell = None;
    let mut land = Vec::new();
    if own.has_land(layer) {
        let file = open((ModernDat::Cell, "cell"))?;
        let (laid, wrong) =
            own.what_lands(layer, &LandFiles::new(&portal.month, &file.month, &made));
        if let Some(e) = wrong.first() {
            return Err(e.to_string());
        }
        cell = Some(file);
        land = laid;
    }
    let of = |which: ModernDat| {
        let all = land.iter().filter(move |l| l.file == which);
        all.map(|l| (l.id, &*l.bytes, l.version))
    };
    let records = made.iter().map(|m| (m.id, &*m.bytes, m.version));
    let written = portal
        .write(records.chain(of(ModernDat::Portal)), &dir, key)
        .and_then(|()| cell.map_or(Ok(()), |c| c.write(of(ModernDat::Cell), &dir, key)));
    written.map_err(|e| format!("{}: {e}", overlay.display()))?;
    Ok(summary(&without))
}

/// A month's files as its land is made from them: what the world brings to the portal file is over
/// it already.
struct LandFiles<'a> {
    portal: &'a DatFile,
    cell: &'a DatFile,
    made: BTreeMap<u32, &'a Made>,
}

impl<'a> LandFiles<'a> {
    fn new(portal: &'a DatFile, cell: &'a DatFile, made: &'a [Made]) -> Self {
        let made = made.iter().map(|m| (m.id.raw(), m)).collect();
        Self { portal, cell, made }
    }
}

impl Below for LandFiles<'_> {
    fn era(&self) -> EraId {
        era_of(self.portal)
    }

    fn cell(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        record(self.cell, DataId(id))
    }

    fn portal(&self, id: u32) -> Option<(Vec<u8>, u16)> {
        match self.made.get(&id) {
            Some(m) => Some((m.bytes.clone(), m.version)),
            None => record(self.portal, DataId(id)),
        }
    }

    fn players_cell(&self, id: u32) -> Option<Vec<u8>> {
        self.cell.base().read(DataId(id)).ok()
    }

    fn has_cell(&self, id: u32) -> bool {
        self.cell.contains(DataId(id))
    }
}

/// The era whose layout the records of `month` have: how they are written follows from the files,
/// whatever rules the month is played by.
fn era_of(month: &DatFile) -> EraId {
    match month.era() {
        ContainerEra::Classic => EraId::Infiltration,
        ContainerEra::Modern => EraId::Eor,
    }
}

fn make(
    own: &Own,
    layer: &str,
    month: &DatFile,
    hand: &AtHand<'_>,
) -> Result<(Vec<Made>, Vec<Without>), String> {
    let below = |id| record(month, id);
    let (made, wrong, without) = own.what_makes(layer, era_of(month), &below, &|file, id| {
        hand.read(file, id)
    });
    match wrong.first() {
        Some(e) => Err(e.to_string()),
        None => Ok((made, without)),
    }
}

fn record(month: &DatFile, id: DataId) -> Option<(Vec<u8>, u16)> {
    // Some records of the game's files have none, which no file is written with.
    let version = month.entry(id)?.version().max(1);
    Some((month.read(id).ok()?, version))
}

const USAGE: &str = "usage: empyrean-import world number --world <world.toml> [--dats <folder>]... [--captures <folder>]";

/// `world number`: give every record the world brings that has no id one, in its `world.lock`, and
/// have that say which files what it borrows is in.
pub(super) fn run_number(args: &[String]) -> Result<bool, String> {
    let (mut world, mut dats, mut captures) = (None, Vec::new(), None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let v = it.next().ok_or_else(|| format!("{a} needs a value"))?;
        match a.as_str() {
            "--world" => world = Some(PathBuf::from(v)),
            "--dats" => dats.push(PathBuf::from(v)),
            "--captures" => captures = Some(PathBuf::from(v)),
            _ => return Err(USAGE.into()),
        }
    }
    let world = world.ok_or(USAGE)?;
    println!("{}", number(&world, &dats, captures.as_deref())?);
    Ok(true)
}

/// Number the records the world `world` brings; what was done, for the person.
fn number(world: &Path, dats: &[PathBuf], captures: Option<&Path>) -> Result<String, String> {
    if on_a_land(world)? {
        return Err("a world on a land of its own is numbered when Lyceum builds it".into());
    }
    let held = dereth_pack::turns::hold(&folder_of(world))?;
    let _alone = held.ok_or("another program is writing in this world; try again in a moment")?;
    let mut own = of(world, None)?;
    let before = own.lock.clone();
    let count = |lock: &own::WorldLock| -> usize {
        let kinds = dereth_artwork::symbol::Kind::ALL.into_iter();
        kinds.map(|k| lock.of(k).count()).sum()
    };
    let last = own.last().map(str::to_owned);
    let looked_up = match &last {
        Some(last) => borrow::pin(&mut own, world, last, dats, captures)?,
        None => 0,
    };
    let lands = last.as_ref().filter(|last| own.land_needs_ids(last));
    match &last {
        Some(last) if own.needs_files(last) || lands.is_some() => {
            if dats.is_empty() {
                let why = if lands.is_some() {
                    "the rooms of a building, a dungeon and a room of its own are numbered after those the landblock has"
                } else {
                    "a palette set in another color makes as many palettes as the set it is like has"
                };
                return Err(format!(
                    "{why}, so this needs the data files (--dats, --captures)"
                ));
            }
            let (_scratch, [month, cell]) = month(world, last, &own, dats, captures)?;
            let month = month.ok_or_else(|| format!("{last}: it has no portal file"))?;
            let files = Dats::scan(dats)?;
            let capture = |id: &str| restores::capture_file(&captures?.join(id));
            let hand = AtHand::new(&files, &capture);
            let others = |file: &_, id| hand.read(file, id);
            own.number(last, era_of(&month), &|id| record(&month, id), &others)
                .map_err(|e| e.to_string())?;
            if lands.is_some() {
                let cell = cell.ok_or_else(|| format!("{last}: it has no cell file"))?;
                let (made, _) = make(&own, last, &month, &hand)?;
                own.number_land(last, &LandFiles::new(&month, &cell, &made))
                    .map_err(|e| e.to_string())?;
            }
        }
        _ => own.number_plain().map_err(|e| e.to_string())?,
    }
    let path = folder_of(world).join(LOCK);
    let new = count(&own.lock) - count(&before);
    if new == 0 && looked_up == 0 {
        return Ok(format!("Every record has its id in {}.", path.display()));
    }
    own.lock
        .save(&DiskStore, &path)
        .map_err(|e| e.to_string())?;
    let ids = if new == 1 { "id" } else { "ids" };
    let borrowed = match looked_up {
        0 => String::new(),
        1 => ", and the files of one borrowed thing".to_owned(),
        n => format!(", and the files of {n} borrowed things"),
    };
    let mut said = format!("{new} new {ids}{borrowed} in {}.", path.display());
    if let Some(last) = last.filter(|_| looked_up > 0) {
        let without = without(world, &last, &own, dats, captures);
        let lines = without.unwrap_or_else(|e| vec![format!("What these lack isn't known: {e}")]);
        for line in lines {
            said.push('\n');
            said.push_str(&line);
        }
    }
    Ok(said)
}

/// What the month of `layer` can't have of what the world borrows, for the person.
fn without(
    world: &Path,
    layer: &str,
    own: &Own,
    dats: &[PathBuf],
    captures: Option<&Path>,
) -> Result<Vec<String>, String> {
    let (_scratch, [month, _]) = month(world, layer, own, dats, captures)?;
    let month = month.ok_or_else(|| format!("{layer}: it has no portal file"))?;
    let files = Dats::scan(dats)?;
    let capture = |id: &str| restores::capture_file(&captures?.join(id));
    let (_, without) = make(own, layer, &month, &AtHand::new(&files, &capture))?;
    Ok(summary(&without))
}

/// The portal file of the month of `layer`, and its cell file where the world changes its land,
/// without what the world brings, and the folder they are built in.
fn month(
    world: &Path,
    layer: &str,
    own: &Own,
    dats: &[PathBuf],
    captures: Option<&Path>,
) -> Result<(Scratch, [Option<DatFile>; 2]), String> {
    let dats = Dats::scan(dats)?;
    let mut f = empyrean_world_db::world::open_bare(world, layer)?;
    restore_files(&mut f, own);
    let restores: Vec<_> = f.restores().into_iter().filter(|r| r.0 == layer).collect();
    let (_, restore) = restores
        .first()
        .ok_or_else(|| format!("{layer}: its data files can't be built"))?;
    let scratch = Scratch::fresh();
    let files = restores::files(
        layer,
        restore,
        &dats,
        captures,
        &scratch,
        own.has_land(layer),
    )?;
    Ok((scratch, files))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: numbering what a world brings)
    use super::*;

    /// A world that only says which data files its first month is played on is on the game's land.
    #[test]
    fn a_world_that_names_its_first_data_files_is_on_no_land_of_its_own() {
        let dir = std::env::temp_dir().join(format!("empyrean-land-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let world = dir.join("world.toml");
        let land = |says: &str| {
            let text = format!("format_version = 2\nkey = \"w\"\npacks = []\n[land]\n{says}\n");
            std::fs::write(&world, text).unwrap();
            on_a_land(&world)
        };
        assert_eq!(
            land("portal_iteration = 2112\ncell_iteration = 1593"),
            Ok(false)
        );
        assert_eq!(land("land_format = 1"), Ok(true));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_world_another_program_writes_in_isnt_numbered() {
        let dir = std::env::temp_dir().join(format!("empyrean-number-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let world = dir.join("world.toml");
        std::fs::write(&world, "key = \"w\"\npacks = []\nlineage = []\n").unwrap();
        let held = dereth_pack::turns::hold(&dir).unwrap();
        let no = number(&world, &[], None).unwrap_err();
        assert!(no.contains("another program"), "{no}");
        drop(held);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
