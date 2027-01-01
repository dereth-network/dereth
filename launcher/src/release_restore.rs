//! A hosted world's month built from its release's restore: the base pair's data files in the
//! Library with records of the captures its recipe names laid over them, which the world's server
//! reads and serves as its data overlay.
//!
//! - **The recipe** is the layer's restore in the release's manifest
//!   ([`dereth_world_release::Restore`]), built by `dereth-restore` ([`dereth_restore::recipe`]).
//! - **The base pair** is a data set in the Library whose files carry the iterations the recipe
//!   builds over; the world plays that set's folder.
//! - **The captures** are got into the library's captures folder as the Library gets a download
//!   ([`crate::downloads`]), each once.
//! - **Kept** in [`FOLDER`], in the launcher's library folder, one folder a recipe, named by its
//!   digest and the build that made it ([`dereth_restore::recipe::BUILD`]), with [`MARKER`] naming
//!   the digest and the base pair's folder once it is whole. A recipe is built again only by a
//!   launcher whose build makes other files of it, into a folder and under a world key of its own.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use dereth_datfetch::{Catalogue, Progress};
use dereth_restore::image::Image;
use serde::{Deserialize, Serialize};

use crate::downloads;

/// The folder of the library the built restores are kept in.
pub const FOLDER: &str = "restores";

/// The file naming what a built restore is, written last.
pub const MARKER: &str = "restore.json";

/// A restore built: its overlay folder, and the folder of the base pair it lies over.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Built {
    pub digest: String,
    pub folder: PathBuf,
    pub dats: PathBuf,
    /// Whether a picture its recipe names couldn't be got. Only such a month is built again, the
    /// next time its world is set up, once the picture can be.
    #[serde(default)]
    pub without: bool,
}

/// What this launcher's build of the restore named `digest` goes by.
fn kept_as(digest: &str) -> String {
    format!("{digest}-{}", dereth_restore::recipe::BUILD)
}

/// The folder the restore named `digest` is kept in, in the library folder `library`.
#[must_use]
pub fn folder(library: &Path, digest: &str) -> PathBuf {
    library.join(FOLDER).join(kept_as(digest))
}

/// The restore built in `folder`, when it is one, whole.
#[must_use]
pub fn read_built(folder: &Path) -> Option<Built> {
    let text = std::fs::read_to_string(folder.join(MARKER)).ok()?;
    serde_json::from_str(&text).ok()
}

/// The data file of `name` (`portal`, `cell`, `local`) of `iteration` in one of `sets`, and that set's
/// folder: the first set holding it.
fn base_file(sets: &[PathBuf], name: &str, iteration: u32) -> Option<(PathBuf, PathBuf)> {
    use dereth_dat::container::{CELL_DATFILE, LOCAL_DATFILE, PORTAL_DATFILE};
    let want = match name {
        "portal" => PORTAL_DATFILE,
        "local" => LOCAL_DATFILE,
        _ => CELL_DATFILE,
    };
    for set in sets {
        let Ok(read) = std::fs::read_dir(set) else {
            continue;
        };
        let mut files: Vec<PathBuf> = read.flatten().map(|e| e.path()).collect();
        files.sort();
        for p in files {
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dat")) {
                continue;
            }
            let Ok(it) = dereth_dat::DatFile::read_iterations(&p) else {
                continue;
            };
            if it.data_set == want && it.data_subset == 0 && it.highest == iteration {
                return Some((p, set.clone()));
            }
        }
    }
    None
}

/// Has the folder `dir` of a built restore to this launcher alone until what it gives is dropped, once
/// no other builds it; the wait ends when `cancel` is set.
fn alone(dir: &Path, cancel: &AtomicBool) -> Result<std::fs::File, String> {
    let path = dir.with_extension("lock");
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(above) = path.parent() {
        std::fs::create_dir_all(above).map_err(failed)?;
    }
    let mut options = std::fs::OpenOptions::new();
    let options = options.create(true).truncate(false).write(true);
    let lock = options.open(&path).map_err(failed)?;
    while let Err(std::fs::TryLockError::WouldBlock) = lock.try_lock() {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("stopped".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Ok(lock)
}

/// [`build`] with the captures and pictures the recipe names got from the archive, each capture's
/// download told to `report` by its id as it goes, until `cancel` is set.
///
/// # Errors
/// As [`build`]; and a download that is stopped. One that another launcher is building is waited for.
pub fn get(
    library: &Path,
    sets: &[PathBuf],
    restore: &dereth_world_release::Restore,
    cancel: &AtomicBool,
    report: &(dyn Fn(&str, Progress) + Sync),
) -> Result<Built, String> {
    let _alone = alone(&folder(library, &restore.digest), cancel)?;
    let catalogue = Catalogue::built_in();
    let net = downloads::Https::new();
    let captures = library.join(dereth_datfetch::files::CAPTURES);
    build(
        library,
        sets,
        restore,
        &|id| {
            let report = |p| report(id, p);
            downloads::get_capture(library, &catalogue, id, &net, cancel, &report)
        },
        &|image| dereth_datfetch::files::image(&captures, &image.url, &image.sha256, &net),
    )
}

/// Build the restore `restore` in the library folder `library`, over a base pair among the
/// Library's data set folders `sets`, with each capture its recipe names got by `capture` (its
/// file, by id) and each image file by `image`. An image that can't be got holds nothing up: the
/// month shows the picture its recipe names for that. A restore built before is taken as it is,
/// unless it is without an image that can be got now.
///
/// # Errors
/// A recipe that doesn't read, no base pair of its iterations in the Library, a capture that can't
/// be got, or a build that fails; in words for the host.
pub fn build(
    library: &Path,
    sets: &[PathBuf],
    restore: &dereth_world_release::Restore,
    capture: &dyn Fn(&str) -> Result<PathBuf, String>,
    image: &dyn Fn(&Image) -> Result<PathBuf, String>,
) -> Result<Built, String> {
    let dir = folder(library, &restore.digest);
    let before = read_built(&dir).filter(|b| b.digest == restore.digest);
    if let Some(built) = before.as_ref().filter(|b| !b.without) {
        return Ok(built.clone());
    }
    let recipe = dereth_restore::recipe::Recipe::from_json(&restore.recipe)
        .map_err(|e| format!("The release's restore doesn't read: {e}"))?;
    let mut images = Vec::new();
    let mut without = false;
    for i in recipe.images() {
        match image(i) {
            Ok(path) => images.push((i.sha256.clone(), path)),
            Err(why) => {
                eprintln!("dereth-launcher: {}: {why}", i.url);
                without = true;
            }
        }
    }
    if let Some(built) = before.as_ref().filter(|_| without) {
        return Ok(built.clone());
    }
    // The base pair: one Library set holding every file the recipe builds over.
    let mut dats: Option<PathBuf> = None;
    let mut bases = Vec::new();
    for (name, f) in &recipe.files {
        let (path, set) = base_file(sets, name, f.base).ok_or_else(|| {
            format!(
                "No data set in the Library has the {name} file of iteration {} that this \
                 world's month is built over.",
                f.base
            )
        })?;
        if dats.as_ref().is_some_and(|d| *d != set) {
            return Err(
                "The files this world's month is built over are in different data sets \
                        in the Library."
                    .into(),
            );
        }
        dats = Some(set);
        bases.push((name.clone(), f.base, path));
    }
    let dats = dats.ok_or("The release's restore restores no data file.")?;
    let mut captures = images;
    for id in recipe.captures() {
        captures.push((id.to_owned(), capture(id)?));
    }
    // Built beside the one before it, which a world may be playing. It is another build of the
    // month, so it has a world key of its own: a player who has the other is sent this one.
    let part = dir.with_extension("part");
    let _ = std::fs::remove_dir_all(&part);
    let key = if without { " without a picture" } else { "" };
    let base = |name: &str, it: u32| {
        bases
            .iter()
            .find(|(n, i, _)| n == name && *i == it)
            .map(|(_, _, p)| p.clone())
    };
    let find = |id: &str| {
        captures
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, p)| p.clone())
    };
    let fills = dereth_restore::recipe::build(
        &recipe,
        &base,
        &find,
        &part,
        &format!("restore {}{key}", kept_as(&restore.digest)),
    )
    .map_err(|e| format!("This world's month could not be built: {e}"))?;
    for line in fills.values().flat_map(|f| &f.without) {
        eprintln!("dereth-launcher: {line}");
    }
    let built = Built {
        digest: restore.digest.clone(),
        folder: dir.clone(),
        dats,
        without,
    };
    let text = serde_json::to_string_pretty(&built).map_err(|e| e.to_string())?;
    std::fs::write(part.join(MARKER), text).map_err(|e| format!("{}: {e}", part.display()))?;
    let old = dir.with_extension("old");
    let _ = std::fs::remove_dir_all(&old);
    if let Some(before) = before {
        // A folder in use can't be moved everywhere: the month then stays as it was.
        if std::fs::rename(&dir, &old).is_err() {
            let _ = std::fs::remove_dir_all(&part);
            return Ok(before);
        }
    } else {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::rename(&part, &dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let _ = std::fs::remove_dir_all(&old);
    Ok(built)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the launcher building a hosted world's month from its release's restore,
    //! over files the test writes).

    use super::*;

    fn cell(path: &Path, iteration: u32, records: &[(u32, &[u8])]) {
        let records: Vec<(u32, Vec<u8>)> =
            records.iter().map(|(id, b)| (*id, b.to_vec())).collect();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            dereth_dat::testing::classic_container(0x100, iteration, &records),
        )
        .unwrap();
    }

    /// A month another launcher is building is waited for, until the host stops that.
    #[test]
    fn a_month_another_launcher_builds_is_left_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let month = dir.path().join("restores/r1");
        let go = AtomicBool::new(false);
        let other = alone(&month, &go).unwrap();
        let stopped = alone(&month, &AtomicBool::new(true));
        assert_eq!(stopped.unwrap_err(), "stopped");
        std::thread::scope(|s| {
            let waits = s.spawn(|| alone(&month, &go).map(drop));
            drop(other);
            waits.join().unwrap().unwrap();
        });
    }

    /// A month is built over the Library's set holding its base file, with its capture got once;
    /// built, it is kept and named, and built again it is taken as it is.
    #[test]
    fn a_month_is_built_over_the_librarys_base_pair_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("library");
        let (launch, infiltration) = (library.join("launch"), library.join("infiltration"));
        cell(&launch.join("cell.dat"), 67, &[(1, b"old")]);
        cell(
            &infiltration.join("cell.dat"),
            1593,
            &[(1, b"base"), (2, b"later")],
        );
        let month = dir.path().join("got").join("cell.dat");
        cell(&month, 67, &[(1, b"month")]);
        let restore = dereth_world_release::Restore {
            digest: "abc".into(),
            recipe: serde_json::json!({ "cell": { "base": 1593, "steps": [{ "whole": "cell-1999-10-09", "removes": true }] } }),
        };
        let got = std::cell::Cell::new(0);
        let capture = |id: &str| {
            got.set(got.get() + 1);
            assert_eq!(id, "cell-1999-10-09");
            Ok(month.clone())
        };
        let sets = [launch.clone(), infiltration.clone()];
        let image = |_: &Image| -> Result<PathBuf, String> { panic!("it names no image") };
        let built = build(&library, &sets, &restore, &capture, &image).expect("built");
        assert_eq!(built.dats, infiltration);
        // By the build that made it, so another build's month is never taken for it.
        let kept = format!("abc-{}", dereth_restore::recipe::BUILD);
        assert_eq!(built.folder, library.join("restores").join(kept));
        assert!(built.folder.join("overlay_cell.dat").is_file());
        assert_eq!(read_built(&built.folder), Some(built.clone()));
        // Read through the overlay, the month is its capture's.
        let base = dereth_dat::DatFile::open(&infiltration.join("cell.dat")).unwrap();
        let o = dereth_dat::overlay::OverlayDir::new(&built.folder).unwrap();
        let layer = o
            .layer_over(dereth_dat::ModernDat::Cell, &base, None)
            .unwrap()
            .unwrap();
        let laid = base.layered(std::sync::Arc::new(layer));
        assert_eq!(laid.read(dereth_primitives::DataId(1)).unwrap(), b"month");
        assert!(laid.read(dereth_primitives::DataId(2)).is_err());
        // Built again: the one kept, nothing got.
        assert_eq!(
            build(&library, &sets, &restore, &capture, &image),
            Ok(built)
        );
        assert_eq!(got.get(), 1);
        // The month's own picture, which its file is got for: without the file the month is built
        // all the same, and built again once the file can be got, then never asked about again.
        let picture = |id: u32| [id.to_le_bytes(), 6u32.to_le_bytes()].concat();
        let (own, logo) = (0x0600_0002, 0x0600_0001);
        let portal = infiltration.join("portal.dat");
        let set = dereth_dat::container::PORTAL_DATFILE;
        let mut w = dereth_dat::DatWriter::create(&portal, 0x100, set, 0, 0x4000).unwrap();
        for id in [logo, own] {
            let id = dereth_primitives::DataId(id);
            w.save(id, &picture(id.raw()), 1, 5, 1).unwrap();
        }
        let list = dereth_dat::iteration::encode(&[1, 2, 3, 4, 5]);
        w.save(dereth_dat::ITERATION_LIST, &list, 1, 0, 1).unwrap();
        drop(w);
        let shown = dereth_world_release::Restore {
            digest: "pic".into(),
            recipe: serde_json::json!({ "portal": { "base": 5, "steps": [{
                "image": own, "url": "https://a.example/a.jpg", "sha256": "0".repeat(64), "or": logo
            }] } }),
        };
        let asked = std::cell::Cell::new(0);
        let gone = |_: &Image| {
            asked.set(asked.get() + 1);
            Err("HTTP 404".to_owned())
        };
        let first = build(&library, &sets, &shown, &capture, &gone).expect("built without it");
        assert!(first.without && first.folder.join("overlay_portal.dat").is_file());
        let overlay = std::fs::read(first.folder.join("overlay_portal.dat")).unwrap();
        assert_eq!(build(&library, &sets, &shown, &capture, &gone), Ok(first));
        assert_eq!(asked.get(), 2, "asked again when the world is set up again");
        let here = |_: &Image| {
            asked.set(asked.get() + 1);
            Ok(month.clone())
        };
        let whole = build(&library, &sets, &shown, &capture, &here).expect("built with it");
        assert!(!whole.without);
        let again = std::fs::read(whole.folder.join("overlay_portal.dat")).unwrap();
        assert_ne!(
            again, overlay,
            "another build, under a world key of its own"
        );
        assert_eq!(build(&library, &sets, &shown, &capture, &here), Ok(whole));
        assert_eq!(asked.get(), 3, "a month with its picture is never touched");
        // No base pair of its iteration: said plainly.
        let other = dereth_world_release::Restore {
            digest: "def".into(),
            recipe: serde_json::json!({ "cell": { "base": 9, "steps": [{ "adds": "cell-1999-10-09" }] } }),
        };
        let e = build(&library, &sets, &other, &capture, &image).unwrap_err();
        assert!(e.contains("iteration 9"), "{e}");
    }
}
