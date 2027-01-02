//! A world's layers' restores (`restore.toml`), checked against the archive's list of captures and
//! built from the data files and captures a check is given, for the check to look each restored
//! layer's records up in its month's files ([`empyrean_world_db::layers::Restored`]).
//!
//! A restore is wrong, an error of its layer, when it names a capture the archive's list doesn't
//! offer, or one of another data file than the table naming it (a portal capture in `[cell]`). It
//! is built when the base pair's file of each of its iterations is among the data files given
//! (`--dats`) and each capture it names is in the folder `--captures` names, in a folder of the
//! capture's id as the launcher keeps it (`<captures>/<id>/<file>.dat`; an image, in one of its
//! SHA-256, is said when it isn't there and never holds a check up); otherwise its layer's
//! closure isn't checked, and the check says why. The built restores are kept in a folder of their
//! own, removed once the check that reads them is done ([`Scratch`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use dereth_dat::overlay::OverlayDir;
use dereth_dat::{DatFile, ModernDat};
use dereth_datfetch::Catalogue;
use dereth_pack::lineage::{Restore, RestoreStep};
use dereth_restore::fill::Fill;
use dereth_restore::recipe::{self, BuildError, Recipe};
use empyrean_world_db::closure::Dats;
pub(super) use empyrean_world_db::layers::Restored;

use dereth_artwork::own::Own;

use super::borrow::AtHand;

/// How many months' restores are built at once: each holds its data files' records in memory.
const MOST_AT_ONCE: usize = 6;

/// The data files a capture named in a restore's table may be of, by the table's name.
fn files_for(table: &str) -> &'static [&'static str] {
    match table {
        "portal" => &["portal.dat", "client_portal.dat"],
        "cell" => &["cell.dat", "client_cell_1.dat"],
        "local" => &["client_local_English.dat"],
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
                RestoreStep::LayoutPicture { .. }
                | RestoreStep::Image { .. }
                | RestoreStep::Swaps { .. }
                | RestoreStep::RegionSwaps(_)
                | RestoreStep::BaseRecords(_) => Vec::new(),
                RestoreStep::Records { from, .. }
                | RestoreStep::Landblocks { from, .. }
                | RestoreStep::AddSpells { from, .. }
                | RestoreStep::TakeSpells { from, .. }
                | RestoreStep::TakeSets { from, .. }
                | RestoreStep::TakeTemplates { from }
                | RestoreStep::TerrainPalettes { from, .. }
                | RestoreStep::TerrainTextures { from, .. } => {
                    vec![from]
                }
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

/// The file in a capture's folder `dir`, or in an image's: its one `*.dat` or `*.jpg`, when no
/// download left the folder unfinished.
pub(crate) fn capture_file(dir: &Path) -> Option<PathBuf> {
    if dir.join(dereth_datfetch::INCOMPLETE).exists() {
        return None;
    }
    let mut dats: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("dat") || x.eq_ignore_ascii_case("jpg"))
        })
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
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let n = MADE.fetch_add(1, Ordering::Relaxed);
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
/// built and why. What the world brings of its own, `own`, is laid over each.
#[must_use]
pub fn build(
    restores: &[(String, Restore)],
    catalogue: &Catalogue,
    dats: Option<&Dats>,
    captures: Option<&Path>,
    out: &Path,
    own: &Own,
) -> BTreeMap<String, Restored> {
    let one = |layer: &str, restore: &Restore| {
        let wrong = wrong(restore, catalogue);
        if !wrong.is_empty() {
            return Restored::Wrong(wrong.join("; "));
        }
        if let Err(e) = own.check(layer) {
            return Restored::Wrong(e.to_string());
        }
        match (dats, captures) {
            (Some(d), Some(c)) => {
                let dir = out.join(layer);
                let key = format!("restore {layer}");
                let built = build_one(restore, d, c, &dir, &key);
                if !matches!(built, Restored::Built { .. }) {
                    return built;
                }
                let capture = |id: &str| capture_file(&c.join(id));
                let hand = AtHand::new(d, &capture);
                let lacks = hand.lacks(own, layer);
                if !lacks.is_empty() {
                    return Restored::NotChecked(format!(
                        "closure not checked: what the world borrows is in files that aren't to hand: {}",
                        lacks.join(", ")
                    ));
                }
                let laid = super::own::lay(own, layer, restore, (d, &hand), &dir, &key);
                laid.map_or_else(Restored::Wrong, |without| said(built, without))
            },
            _ => Restored::NotChecked(
                "closure not checked: the layer's month is restored, and its restore needs the data files and the captures it names (--dats, --captures)"
                    .into(),
            ),
        }
    };
    // No month's restore reads another's, so a few are built side by side.
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(MOST_AT_ONCE)
        .min(restores.len());
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut made = Vec::new();
                    while let Some((layer, restore)) =
                        restores.get(next.fetch_add(1, Ordering::Relaxed))
                    {
                        made.push((layer.clone(), one(layer, restore)));
                    }
                    made
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    })
}

/// A layer's restore built in the overlay folder `dir`, with what its build filled, by data file. A
/// room no file holds is wrong, since the game can't draw it; a model or picture no file holds is
/// only said, since the game's own files name some that were never in them.
#[must_use]
pub fn built(dir: PathBuf, fills: &BTreeMap<String, Fill>) -> Restored {
    let mut filled: Vec<String> = fills.iter().flat_map(|(n, f)| f.lines(n)).collect();
    let mut lacking = Vec::new();
    for (name, f) in fills {
        if let Some(line) = f.lacks(name) {
            if name == "cell" {
                lacking.push(line);
            } else {
                filled.push(line);
            }
        }
    }
    Restored::Built {
        dir,
        filled,
        lacking,
    }
}

/// `built` that says `more` too.
pub(super) fn said(mut built: Restored, more: Vec<String>) -> Restored {
    if let Restored::Built { filled, .. } = &mut built {
        filled.extend(more);
    }
    built
}

/// The portal file of the month of `layer`, and its cell file where `land`, as its `restore` makes
/// them from `dats` and the captures in `captures`, built in the folder `scratch`. Nothing the world
/// brings is in them.
///
/// # Errors
/// A file it is made from that isn't there, and a restore that is wrong.
pub(super) fn files(
    layer: &str,
    restore: &Restore,
    dats: &Dats,
    captures: Option<&Path>,
    scratch: &Scratch,
    land: bool,
) -> Result<[Option<DatFile>; 2], String> {
    let wanted = [
        (ModernDat::Portal, "portal", true),
        (ModernDat::Cell, "cell", land),
    ];
    // The others aren't needed for it, nor what they are made from.
    let mut restore = restore.clone();
    (restore.files).retain(|name, _| wanted.iter().any(|(_, n, get)| *get && n == name));
    let bases = restore.files.clone();
    let built = build(
        &[(layer.to_owned(), restore)],
        &Catalogue::built_in(),
        Some(dats),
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
    let dir = OverlayDir::new(&dir).map_err(|e| e.to_string())?;
    let open = |(which, name, get): (ModernDat, &str, bool)| -> Result<_, String> {
        if !get {
            return Ok(None);
        }
        let base = (bases.get(name))
            .and_then(|f| dats.path(name, f.base))
            .ok_or_else(|| format!("{layer}: its {name} file isn't among the data files given"))?;
        let file = DatFile::open(base).map_err(|e| format!("{}: {e}", base.display()))?;
        let over = dir.layer_over(which, &file, None);
        Ok(Some(match over.map_err(|e| e.to_string())? {
            Some(l) => file.layered(std::sync::Arc::new(l)),
            None => file,
        }))
    };
    let [portal, cell] = wanted.map(open);
    Ok([portal?, cell?])
}

/// Build `restore` into the overlay folder `dir`, of the world `key`.
fn build_one(restore: &Restore, dats: &Dats, captures: &Path, dir: &Path, key: &str) -> Restored {
    let recipe = match Recipe::from_json(&super::digest::restore_of(restore).recipe) {
        Ok(r) => r,
        Err(e) => return Restored::Wrong(format!("restore.toml: {e}")),
    };
    let base = |name: &str, iteration: u32| dats.path(name, iteration).map(Path::to_path_buf);
    let capture = |id: &str| capture_file(&captures.join(id));
    match recipe::build(&recipe, &base, &capture, dir, key) {
        Ok(fills) => built(dir.to_path_buf(), &fills),
        Err(BuildError::Missing(why)) => Restored::NotChecked(format!(
            "closure not checked: its restore can't be built: {why}"
        )),
        Err(BuildError::Failed(why)) => Restored::Wrong(format!("restore.toml: {why}")),
    }
}
