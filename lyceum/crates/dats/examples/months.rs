//! Makes the data files of a world's months from what is on this computer, and says what it took:
//!
//! ```text
//! months <world.toml> --store <dir> [--dats <dir>]… [--captures <dir>]… [--index <file>]
//!     [--proof <dir>] [--overlay] [<month>]…
//! ```
//!
//! A month is named by how its layer begins, such as `2001-10`; without any, all are made. Nothing
//! is got from the network. With `--index` what each month changed is written into that file, which
//! a world can bring with it as its `restore.index`. With `--proof` each month is built a second time, by the recipes' own
//! builder in that folder, and every record of the two is compared. With `--overlay` the overlay that
//! makes its pair each month is written, and every record read through it is compared.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use dereth_dat::overlay::{is_reserved, OverlayDir};
use dereth_dat::{ClassicDat, ContainerEra, DatFile, ModernDat, ITERATION_LIST};
use dereth_datfetch::files::image_held;
use dereth_restore::recipe::{build, Recipe};
use lyceum_dats::{File, Laid, Month, Months, Places, State};

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let world = PathBuf::from(args.next().ok_or("which world?")?);
    let mut places = Places {
        base: world.clone(),
        ..Places::default()
    };
    let mut named = Vec::new();
    let mut proof = None;
    let mut overlay = false;
    while let Some(arg) = args.next() {
        let mut folder = || args.next().map(PathBuf::from).ok_or("which folder?");
        match arg.to_str() {
            Some("--store") => places.store = folder()?,
            Some("--dats") => places.pairs.push(folder()?),
            Some("--captures") => places.captures.push(folder()?),
            Some("--index") => {
                let file = args.next().map(PathBuf::from);
                places.learned = Some(file.ok_or("which file?")?);
            }
            Some("--proof") => proof = Some(folder()?),
            Some("--overlay") => overlay = true,
            Some(month) => named.push(month.to_owned()),
            None => return Err("a month's name is plain text".to_owned()),
        }
    }
    let layers = layers(&world)?;
    let have = places.clone();
    let start = Instant::now();
    let dirs: Vec<PathBuf> = layers.iter().map(|l| l.1.clone()).collect();
    let months = Months::new(&dirs, places, || {});
    println!("{} months looked at in {:?}", layers.len(), start.elapsed());
    let all = (0..layers.len())
        .filter(|&m| named.is_empty() || named.iter().any(|n| layers[m].0.starts_with(n.as_str())));
    for at in all {
        let name = &layers[at].0;
        let before = months.state(at);
        let start = Instant::now();
        months.want(&[at]);
        months.wait();
        let took = start.elapsed();
        let after = months.state(at);
        if after != State::Own {
            println!("{name}: {before:?}, then {after:?} after {took:?}");
            continue;
        }
        let start = Instant::now();
        let month = months.own(at)?.ok_or("it is gone")?;
        let opened = start.elapsed();
        let lacks: Vec<String> = (0..=u16::MAX)
            .filter_map(|block| match month.rooms(block) {
                (_, 0) => None,
                (says, lacks) => Some(format!("{block:04X} {lacks} of {says}")),
            })
            .collect();
        let did = months.index();
        let did = did.month(at).map_or_else(String::new, |did| {
            let words = File::ALL.map(|f| {
                let d = did.of(f);
                format!(
                    "{} new {} changed {} gone",
                    d.new.len(),
                    d.changed.len(),
                    d.gone.len()
                )
            });
            let [portal, cell, local] = words;
            format!("; portal {portal}, cell {cell}, local {local}")
        });
        println!("{name}: made in {took:?} from {before:?}, opened in {opened:?}{did}");
        if !lacks.is_empty() {
            println!("    lacks rooms of {}", lacks.join(", "));
        }
        if overlay {
            let start = Instant::now();
            let laid = months.overlay(at).map_err(|e| format!("{e:?}"))?;
            let took = start.elapsed();
            let said = through(&month, &laid).unwrap_or_else(|e| format!("NOT READ: {e}"));
            println!("    overlay {:?} in {took:?}: {said}", laid.overlay);
        }
        if let Some(dir) = &proof {
            println!(
                "    {}",
                prove(&month, &layers[at].1, &have, dir)
                    .unwrap_or_else(|e| format!("NOT BUILT: {e}"))
            );
        }
    }
    println!("{} months known", months.index().known());
    Ok(())
}

/// Reads every record of `month` through the files on the disk that `laid` names, and says how many
/// are the same, or which is the first that isn't.
fn through(month: &Month, laid: &Laid) -> Result<String, String> {
    let mut same = Vec::new();
    for (file, target, older) in [
        (File::Portal, ModernDat::Portal, Some(ClassicDat::Portal)),
        (File::Cell, ModernDat::Cell, Some(ClassicDat::Cell)),
        (File::Local, ModernDat::Local, None),
    ] {
        let path = match (laid.era, older) {
            (ContainerEra::Modern, _) => target.in_dir(&laid.pair),
            (ContainerEra::Classic, Some(older)) => older.in_dir(&laid.pair),
            (ContainerEra::Classic, None) => continue,
        };
        let mut read = DatFile::open(&path).map_err(|e| e.to_string())?;
        if let Some(overlay) = &laid.overlay {
            let overlay = OverlayDir::new(overlay).map_err(|e| e.to_string())?;
            let layer = overlay.layer_over(target, &read, None);
            if let Some(layer) = layer.map_err(|e| e.to_string())? {
                read = read.layered(Arc::new(layer));
            }
        }
        let ids: Vec<_> = read.iter_ids().filter(|id| !is_reserved(*id)).collect();
        if !month.all(file).eq(ids.iter().copied()) {
            return Ok(format!("NOT THE SAME: {file:?} has other records"));
        }
        for id in &ids {
            if month.read(file, *id) != read.read(*id).ok() {
                return Ok(format!("NOT THE SAME: {file:?} {id}"));
            }
        }
        same.push(format!("{} of {file:?}", ids.len()));
    }
    Ok(format!("the same: {}", same.join(", ")))
}

/// Builds the month of the layer in `layer` by its recipe, in a folder in `dir`, and compares it
/// with `month`: says how many records are the same, or which is the first that isn't.
fn prove(month: &Month, layer: &Path, have: &Places, dir: &Path) -> Result<String, String> {
    let Ok(text) = std::fs::read_to_string(layer.join("restore.toml")) else {
        return Ok("it is its pair as it is".to_owned());
    };
    let recipe = Recipe::from_json(&toml::from_str(&text).map_err(|e| e.to_string())?)?;
    let base = |name: &str, iteration: u32| {
        let of = |folder: &PathBuf| match name {
            "portal" => [
                ModernDat::Portal.in_dir(folder),
                ClassicDat::Portal.in_dir(folder),
            ],
            "cell" => [
                ModernDat::Cell.in_dir(folder),
                ClassicDat::Cell.in_dir(folder),
            ],
            _ => [
                ModernDat::Local.in_dir(folder),
                ModernDat::Local.in_dir(folder),
            ],
        };
        let is = |p: &PathBuf| DatFile::read_iterations(p).is_ok_and(|i| i.highest == iteration);
        have.pairs.iter().flat_map(of).find(is)
    };
    let capture = |id: &str| {
        let image = have.captures.iter().find_map(|c| image_held(c, id));
        if image.is_some() {
            return image;
        }
        let folders = have
            .captures
            .iter()
            .filter_map(|c| c.join(id).read_dir().ok());
        let mut files = folders.flatten().flatten().map(|f| f.path());
        files.find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dat")))
    };
    let dir = dir.join("proof");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    build(&recipe, &base, &capture, &dir, "proof").map_err(|e| e.to_string())?;
    let overlay = OverlayDir::new(&dir).map_err(|e| e.to_string())?;
    let mut same = 0;
    for (file, name, target) in [
        (File::Portal, "portal", ModernDat::Portal),
        (File::Cell, "cell", ModernDat::Cell),
        (File::Local, "local", ModernDat::Local),
    ] {
        let Some(made) = recipe.files.get(name) else {
            continue;
        };
        let path = base(name, made.base).ok_or("no pair")?;
        let pair = DatFile::open(&path).map_err(|e| e.to_string())?;
        let laid = overlay.layer_over(target, &pair, None);
        let laid = laid.map_err(|e| e.to_string())?.ok_or("no overlay")?;
        let built = pair.layered(Arc::new(laid));
        let ids: Vec<_> = built
            .iter_ids()
            .filter(|id| *id != ITERATION_LIST)
            .collect();
        if !month.all(file).eq(ids.iter().copied()) {
            return Ok(format!(
                "NOT THE SAME: the {name} file's records are others"
            ));
        }
        for id in ids {
            if month.read(file, id) != built.read(id).ok() {
                return Ok(format!("NOT THE SAME: {name} {id}"));
            }
            same += 1;
        }
    }
    std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(format!("the same as built: {same} records"))
}

/// The layers of the world whose file is `world`: their names, and their folders.
fn layers(world: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let text = std::fs::read_to_string(world).map_err(|e| e.to_string())?;
    let said: toml::Table = toml::from_str(&text).map_err(|e| e.to_string())?;
    let home = world.parent().unwrap_or(Path::new("."));
    let patches = said.get("lineage").and_then(toml::Value::as_array);
    let patches = patches.into_iter().flatten().filter_map(|p| p.as_str());
    let patches = patches.map(|p| (p.to_owned(), home.join("patches").join(p)));
    Ok(std::iter::once(("base".to_owned(), home.to_owned()))
        .chain(patches)
        .collect())
}
