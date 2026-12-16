//! A world's layers' restores (`restore.toml`), checked against the archive's list of captures and
//! built from the data files and captures a check is given, for the check to look each restored
//! layer's records up in its month's files ([`empyrean_world_db::layers::Restored`]).
//!
//! A restore is wrong, an error of its layer, when it names a capture the archive's list doesn't
//! offer, or one of another data file than the table naming it (a portal capture in `[cell]`). It
//! is built when the base pair's file of each of its iterations is among the data files given
//! (`--dats`) and each capture it names is in the folder `--captures` names, in a folder of the
//! capture's id as the launcher keeps it (`<captures>/<id>/<file>.dat`); otherwise its layer's
//! closure isn't checked, and the check says why. The built restores are kept in a folder of their
//! own, removed once the check that reads them is done ([`Scratch`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_datfetch::Catalogue;
use dereth_pack::lineage::{Restore, RestoreStep};
use dereth_restore::recipe::{self, BuildError, Recipe};
use empyrean_world_db::closure::Dats;
use empyrean_world_db::layers::Restored;

/// The data files a capture named in a restore's table may be of, by the table's name.
fn files_for(table: &str) -> &'static [&'static str] {
    match table {
        "portal" => &["portal.dat", "client_portal.dat"],
        "cell" => &["cell.dat", "client_cell_1.dat"],
        _ => &[],
    }
}

/// What is wrong with `restore` as it is written: each capture it names that `catalogue` doesn't
/// offer, or that is of another data file than its table.
#[must_use]
pub fn wrong(restore: &Restore, catalogue: &Catalogue) -> Vec<String> {
    let mut out = Vec::new();
    for (table, f) in &restore.files {
        for step in &f.steps {
            let named: Vec<&String> = match step {
                RestoreStep::Whole { capture, .. }
                | RestoreStep::Partial(capture)
                | RestoreStep::Adds(capture) => vec![capture],
                RestoreStep::UpTo { held, .. } => held.iter().collect(),
                RestoreStep::Records { from, .. } => vec![from],
            };
            for id in named {
                match catalogue.capture(id) {
                    None => out.push(format!(
                        "restore.toml: [{table}] names {id}, which the archive's list of captures doesn't offer"
                    )),
                    Some(c) if !files_for(table).contains(&c.file.as_str()) => out.push(format!(
                        "restore.toml: [{table}] names {id}, a capture of {}",
                        c.file
                    )),
                    Some(_) => {}
                }
            }
        }
    }
    out
}

/// The data file in a capture's folder `dir`: its one `*.dat`.
pub(crate) fn capture_file(dir: &Path) -> Option<PathBuf> {
    let mut dats: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dat")))
        .collect();
    (dats.len() == 1).then(|| dats.remove(0))
}

/// A folder of its own that restores are built in, for as long as what checks them keeps it:
/// removed when it is dropped. Each is another folder, so checks side by side never share one.
#[derive(Debug)]
pub struct Scratch(pub PathBuf);

impl Scratch {
    /// A fresh folder, this process's and no other scratch's.
    #[must_use]
    pub fn fresh() -> Self {
        static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "empyrean-import-restores-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a check makes of each layer's restore in `restores` (by layer id): wrong as written, built
/// from `dats` and the captures in `captures` into a folder of the layer's under `out`, or not
/// built and why.
#[must_use]
pub fn build(
    restores: &[(String, Restore)],
    catalogue: &Catalogue,
    dats: Option<&Dats>,
    captures: Option<&Path>,
    out: &Path,
) -> BTreeMap<String, Restored> {
    let mut made = BTreeMap::new();
    for (layer, restore) in restores {
        let wrong = wrong(restore, catalogue);
        let state = if !wrong.is_empty() {
            Restored::Wrong(wrong.join("; "))
        } else {
            match (dats, captures) {
                (Some(d), Some(c)) => build_one(layer, restore, d, c, &out.join(layer)),
                _ => Restored::NotChecked(
                    "closure not checked: the layer's month is restored, and its restore needs the data files and the captures it names (--dats, --captures)"
                        .into(),
                ),
            }
        };
        made.insert(layer.clone(), state);
    }
    made
}

/// Build layer `layer`'s `restore` into the overlay folder `dir`.
fn build_one(layer: &str, restore: &Restore, dats: &Dats, captures: &Path, dir: &Path) -> Restored {
    let recipe = match Recipe::from_json(&super::digest::restore_of(restore).recipe) {
        Ok(r) => r,
        Err(e) => return Restored::Wrong(format!("restore.toml: {e}")),
    };
    let base = |name: &str, iteration: u32| dats.path(name, iteration).map(Path::to_path_buf);
    let capture = |id: &str| capture_file(&captures.join(id));
    match recipe::build(&recipe, &base, &capture, dir, &format!("restore {layer}")) {
        Ok(()) => Restored::Built(dir.to_path_buf()),
        Err(BuildError::Missing(why)) => Restored::NotChecked(format!(
            "closure not checked: its restore can't be built: {why}"
        )),
        Err(BuildError::Failed(why)) => Restored::Wrong(format!("restore.toml: {why}")),
    }
}
