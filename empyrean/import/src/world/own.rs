//! The records a world brings of its own (its packs' `records/` and `art/`), laid over a month's
//! data files.
//!
//! Each of the world's own updates may bring some, for its month and every later one
//! ([`dereth_artwork::own`]). They go into the overlay of the month's restore; a month played on its
//! base pair as it is gets an overlay that holds them alone. Their ids are those of the world's
//! `world.lock`: nothing here gives one but `world number`, and nothing else writes in the world's
//! folder.
//!
//! A world on a land of its own is another matter: what it brings is in the overlay the world
//! builder made of the land.

use std::path::{Path, PathBuf};

use dereth_artwork::own::{self, Own, LOCK};
use dereth_dat::overlay::OverlayDir;
use dereth_dat::{decompose, ContainerEra, DatFile, ModernDat};
use dereth_pack::error::{Error, Loc};
use dereth_pack::lineage::{Lineage, Restore};
use dereth_pack::store::DiskStore;
use dereth_primitives::{DataId, EraId};
use empyrean_world_db::closure::Dats;
use empyrean_world_db::layers::Folding;
use empyrean_world_db::world::Ac1World;

use super::restores::{self, Restored, Scratch};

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

/// Have every layer of `f` that `own` brings records to restore its portal file, if only to what it
/// is, so that they are laid over it.
pub(super) fn restore_portals(f: &mut Folding, own: &Own) {
    for id in f.ids.clone() {
        if !own.is_empty(&id) {
            f.restore_unchanged_portal(&id);
        }
    }
}

/// Lay what `own` brings to the month of `layer` into `overlay`, which `restore` was built into
/// from `dats` for the world `key`.
///
/// # Errors
/// What [`Own::make`] refuses, and files that don't read or write.
pub(super) fn lay(
    own: &Own,
    layer: &str,
    restore: &Restore,
    dats: &Dats,
    overlay: &Path,
    key: &str,
) -> Result<(), String> {
    if own.is_empty(layer) {
        return Ok(());
    }
    let base = restore
        .files
        .get("portal")
        .and_then(|f| dats.path("portal", f.base))
        .ok_or_else(|| format!("{layer}: the month's portal file is missing"))?;
    let file = DatFile::open(base).map_err(|e| format!("{}: {e}", base.display()))?;
    let dir = OverlayDir::new(overlay).map_err(|e| e.to_string())?;
    let layer_over = dir
        .layer_over(ModernDat::Portal, &file, Some(key))
        .map_err(|e| e.to_string())?;
    let revision = layer_over
        .as_ref()
        .and_then(|l| l.iterations().last().copied())
        .unwrap_or_else(|| decompose::revision_over(&file));
    let name = layer_over.as_ref().map_or_else(
        || {
            base.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        },
        |l| l.manifest().base_name.clone(),
    );
    let made = {
        let month = match layer_over {
            Some(l) => file.layered(std::sync::Arc::new(l)),
            None => file.base(),
        };
        make(own, layer, &month)?
    };
    let written = (|| {
        let mut w = dir
            .writer(ModernDat::Portal, &file, &name, key, 0)
            .map_err(|e| e.to_string())?;
        for m in &made {
            w.put(m.id, &m.bytes, m.version, revision, 0)
                .map_err(|e| e.to_string())?;
        }
        w.add_iteration(revision, 0).map_err(|e| e.to_string())?;
        w.flush(0).map_err(|e| e.to_string())
    })();
    written.map_err(|e: String| format!("{}: {e}", overlay.display()))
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
) -> Result<Vec<dereth_artwork::make::Made>, String> {
    own.make(layer, era_of(month), &|id| record(month, id))
        .map_err(|e| e.to_string())
}

fn record(month: &DatFile, id: DataId) -> Option<(Vec<u8>, u16)> {
    let version = month.entry(id)?.version();
    Some((month.read(id).ok()?, version))
}

const USAGE: &str = "usage: empyrean-import world number --world <world.toml> [--dats <folder>]... [--captures <folder>]";

/// `world number`: give every record the world brings that has no id one, in its `world.lock`.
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
    match last {
        Some(last) if own.needs_files(&last) => {
            if dats.is_empty() {
                return Err(
                    "a palette set in another color makes as many palettes as the set it is like has, so this needs the data files (--dats, --captures)"
                        .into(),
                );
            }
            let (_scratch, month) = month(world, &last, &own, dats, captures)?;
            own.number(&last, era_of(&month), &|id| record(&month, id))
                .map_err(|e| e.to_string())?;
        }
        _ => own.number_plain().map_err(|e| e.to_string())?,
    }
    let path = folder_of(world).join(LOCK);
    let new = count(&own.lock) - count(&before);
    if new == 0 {
        return Ok(format!("Every record has its id in {}.", path.display()));
    }
    own.lock
        .save(&DiskStore, &path)
        .map_err(|e| e.to_string())?;
    let ids = if new == 1 { "id" } else { "ids" };
    Ok(format!("{new} new {ids} in {}.", path.display()))
}

/// The portal file of the month of `layer`, without what the world brings, and the folder it is
/// built in.
fn month(
    world: &Path,
    layer: &str,
    own: &Own,
    dats: &[PathBuf],
    captures: Option<&Path>,
) -> Result<(Scratch, DatFile), String> {
    let dats = Dats::scan(dats)?;
    let mut f = empyrean_world_db::world::open_bare(world, layer)?;
    restore_portals(&mut f, own);
    let restores: Vec<_> = f.restores().into_iter().filter(|r| r.0 == layer).collect();
    let base = restores
        .first()
        .and_then(|(_, r)| r.files.get("portal"))
        .and_then(|p| dats.path("portal", p.base))
        .ok_or_else(|| format!("{layer}: its portal file isn't among the data files given"))?;
    let scratch = Scratch::fresh();
    let built = restores::build(
        &restores,
        &dereth_datfetch::Catalogue::built_in(),
        Some(&dats),
        Some(captures.unwrap_or(Path::new(""))),
        &scratch.0,
        &Own::default(),
    );
    let dir = match built.into_values().next() {
        Some(Restored::Built { dir, .. }) => dir,
        Some(Restored::NotChecked(why) | Restored::Wrong(why)) => {
            return Err(format!("{layer}: {why}"))
        }
        None => return Err(format!("{layer}: its data files can't be built")),
    };
    let file = DatFile::open(base).map_err(|e| format!("{}: {e}", base.display()))?;
    let over = OverlayDir::new(&dir)
        .map_err(|e| e.to_string())?
        .layer_over(ModernDat::Portal, &file, None)
        .map_err(|e| e.to_string())?;
    let file = match over {
        Some(l) => file.layered(std::sync::Arc::new(l)),
        None => file,
    };
    Ok((scratch, file))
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
