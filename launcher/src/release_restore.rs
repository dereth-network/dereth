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
//!   digest, with [`MARKER`] naming the digest and the base pair's folder once it is whole. A recipe
//!   built once is never built again.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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
}

/// The folder the restore named `digest` is kept in, in the library folder `library`.
#[must_use]
pub fn folder(library: &Path, digest: &str) -> PathBuf {
    library.join(FOLDER).join(digest)
}

/// The restore built in `folder`, when it is one, whole.
#[must_use]
pub fn read_built(folder: &Path) -> Option<Built> {
    let text = std::fs::read_to_string(folder.join(MARKER)).ok()?;
    serde_json::from_str(&text).ok()
}

/// The data file of `name` (`portal`, `cell`) of `iteration` in one of `sets`, and that set's
/// folder: the first set holding it.
fn base_file(sets: &[PathBuf], name: &str, iteration: u32) -> Option<(PathBuf, PathBuf)> {
    use dereth_dat::container::{CELL_DATFILE, PORTAL_DATFILE};
    let want = if name == "portal" {
        PORTAL_DATFILE
    } else {
        CELL_DATFILE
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

/// Build the restore `restore` in the library folder `library`, over a base pair among the
/// Library's data set folders `sets`, with each capture its recipe names got by `capture` (its
/// file, by id). A restore built before is taken as it is.
///
/// # Errors
/// A recipe that doesn't read, no base pair of its iterations in the Library, a capture that can't
/// be got, or a build that fails; in words for the host.
pub fn build(
    library: &Path,
    sets: &[PathBuf],
    restore: &dereth_world_release::Restore,
    capture: &dyn Fn(&str) -> Result<PathBuf, String>,
) -> Result<Built, String> {
    let dir = folder(library, &restore.digest);
    if let Some(built) = read_built(&dir).filter(|b| b.digest == restore.digest) {
        return Ok(built);
    }
    let recipe = dereth_restore::recipe::Recipe::from_json(&restore.recipe)
        .map_err(|e| format!("The release's restore doesn't read: {e}"))?;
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
    let mut captures = Vec::new();
    for id in recipe.captures() {
        captures.push((id.to_owned(), capture(id)?));
    }
    let _ = std::fs::remove_dir_all(&dir);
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
    dereth_restore::recipe::build(
        &recipe,
        &base,
        &find,
        &dir,
        &format!("restore {}", restore.digest),
    )
    .map_err(|e| format!("This world's month could not be built: {e}"))?;
    let built = Built {
        digest: restore.digest.clone(),
        folder: dir.clone(),
        dats,
    };
    let text = serde_json::to_string_pretty(&built).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(MARKER), text).map_err(|e| format!("{}: {e}", dir.display()))?;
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
        let built = build(&library, &sets, &restore, &capture).expect("built");
        assert_eq!(built.dats, infiltration);
        assert_eq!(built.folder, library.join("restores").join("abc"));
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
        assert_eq!(build(&library, &sets, &restore, &capture), Ok(built));
        assert_eq!(got.get(), 1);
        // No base pair of its iteration: said plainly.
        let other = dereth_world_release::Restore {
            digest: "def".into(),
            recipe: serde_json::json!({ "cell": { "base": 9, "steps": [{ "adds": "cell-1999-10-09" }] } }),
        };
        let e = build(&library, &sets, &other, &capture).unwrap_err();
        assert!(e.contains("iteration 9"), "{e}");
    }
}
