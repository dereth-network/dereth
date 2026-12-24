//! `empyrean-import restore-check`: whether a month restored over a base pair reads as the pair
//! that witnesses it, record by record, for the records a world of the month reads.
//!
//! ```text
//! empyrean-import restore-check --restore <restore.toml> --dats <folder>... --captures <folder>
//!     --against <folder> [--world <world.toml> [--layer <id>]] [--out <differences.tsv>]
//! ```
//!
//! `--restore` is the month's `restore.toml`; it is built over the base pair it names, found among
//! the data files in the `--dats` folders, with the captures it names, each in a folder of its id
//! under `--captures` (`<captures>/<id>/<file>.dat`), as `world check` builds a layer's. Every
//! record of the month's files, read through the restore, is compared with the same record of the
//! pair in `--against` (its `portal.dat` and `cell.dat`), the files' own iteration lists aside.
//!
//! Each record that differs is one the restore holds and the pair doesn't, one the pair holds and
//! the restore doesn't, or one both hold in another version. It is **read** when the world reads
//! it:
//! - the world at `--layer` of `--world` (its last when none is named) names it, as `world check`'s
//!   closure finds names ([`empyrean_world_db::closure::Named`]); a landblock it names brings the
//!   landblock's info (`LLLLFFFE`) with it;
//! - or the pair holds it: the client may read any record the pair holds, by an id the game knows
//!   or through another record, so a record of the pair is read whether or not the world names it.
//!
//! Every other difference is a record only the restore holds that nothing names: listed, but no
//! world of the month reads it. The read differences are printed first, then the others, each
//! with its file, id and how it differs; `--out` writes them all as a table. Exit status 0 when no
//! record the world reads differs, 1 when one does, 2 for a usage or input error.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use dereth_dat::overlay::OverlayDir;
use dereth_dat::{DatFile, ModernDat};
use dereth_pack::lineage::Restore;
use dereth_pack::store::DiskStore;
use dereth_primitives::DataId;
use dereth_restore::recipe::{self, Recipe};
use empyrean_world_db::closure::{Dats, File, Named};
use empyrean_world_db::world::Ac1World;

fn usage() -> ExitCode {
    eprintln!(
        "usage: empyrean-import restore-check --restore <restore.toml> --dats <folder>... \
         --captures <folder> --against <folder> [--world <world.toml> [--layer <id>]] \
         [--out <differences.tsv>]"
    );
    ExitCode::from(2)
}

fn fail(what: impl std::fmt::Display) -> ExitCode {
    eprintln!("empyrean-import restore-check: {what}");
    ExitCode::from(2)
}

/// How a record differs between the restored month and the pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Both hold it, in another version.
    Version,
    /// The restore holds it and the pair doesn't.
    OnlyRestored,
    /// The pair holds it and the restore doesn't.
    OnlyPair,
}

impl How {
    fn words(self) -> &'static str {
        match self {
            Self::Version => "another version",
            Self::OnlyRestored => "the restore has it, the pair not",
            Self::OnlyPair => "the pair has it, the restore not",
        }
    }
}

/// Why a differing record is read, when it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Read {
    /// The world names it.
    Named,
    /// The pair holds it, and the client may read any record the pair holds.
    HeldByPair,
}

/// One record that differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    /// `None` when nothing reads it.
    pub read: Option<Read>,
    pub file: File,
    pub id: u32,
    pub how: How,
}

/// The order differences are listed in: the read ones first, then by file and id.
fn order(d: &Difference) -> (bool, Option<Read>, File, u32) {
    (d.read.is_none(), d.read, d.file, d.id)
}

/// Whether `file`'s record `id` is one `named` names: a name, or the info (`LLLLFFFE`) of a
/// landblock (`LLLLFFFF`) it names.
fn named_by(named: &BTreeSet<(File, u32)>, file: File, id: u32) -> bool {
    named.contains(&(file, id))
        || (file == File::Cell && id & 0xFFFF == 0xFFFE && named.contains(&(file, id | 0xFFFF)))
}

/// Every record of `restored` (the month, read through its restore) and `pair` that differs, as
/// `file`, each with whether it is read: by a name in `named`, or by being the pair's. The files'
/// own iteration lists and an overlay's own records are not compared.
#[must_use]
pub fn differences(
    file: File,
    restored: &DatFile,
    pair: &DatFile,
    named: &BTreeSet<(File, u32)>,
) -> (usize, Vec<Difference>) {
    let own = |id: DataId| id == dereth_dat::ITERATION_LIST || dereth_dat::overlay::is_reserved(id);
    let ids: BTreeSet<u32> = restored
        .iter_ids()
        .chain(pair.iter_ids())
        .filter(|id| !own(*id))
        .map(|id| id.raw())
        .collect();
    let (mut same, mut out) = (0, Vec::new());
    for id in ids {
        let (a, b) = (restored.read(DataId(id)).ok(), pair.read(DataId(id)).ok());
        let how = match (&a, &b) {
            (Some(a), Some(b)) if a == b => {
                same += 1;
                continue;
            }
            (Some(_), Some(_)) => How::Version,
            (Some(_), None) => How::OnlyRestored,
            (None, Some(_)) => How::OnlyPair,
            (None, None) => continue,
        };
        let read = if named_by(named, file, id) {
            Some(Read::Named)
        } else if b.is_some() {
            Some(Read::HeldByPair)
        } else {
            None
        };
        out.push(Difference {
            read,
            file,
            id,
            how,
        });
    }
    out.sort_by_key(order);
    (same, out)
}

/// One line of the report for `d`.
fn line(d: &Difference) -> String {
    let read = match d.read {
        Some(Read::Named) => "read: the world names it",
        Some(Read::HeldByPair) => "read: the pair holds it",
        None => "not read",
    };
    format!("{}\t{:08X}\t{}\t{read}", d.file.name(), d.id, d.how.words())
}

/// The recipe of the `restore.toml` at `path`, read and checked as a world's layer reads it.
///
/// # Errors
/// A file that isn't there, won't read, or isn't a restore.
pub(crate) fn recipe_of(path: &Path) -> Result<Recipe, String> {
    let read = match Restore::read::<Ac1World>(&DiskStore, path) {
        Ok(Some(r)) => r,
        Ok(None) => return Err(format!("{}: no such file", path.display())),
        Err(e) => return Err(e.to_string()),
    };
    Recipe::from_json(&crate::world::digest::restore_of(&read).recipe)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// The file of the pair in `dir` that `name` (`portal` or `cell`) is, in either layout.
fn pair_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let names: &[&str] = match name {
        "portal" => &["portal.dat", "client_portal.dat"],
        _ => &["cell.dat", "client_cell_1.dat"],
    };
    names.iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

/// Run the subcommand over its arguments.
pub fn run(args: &[String]) -> ExitCode {
    let (mut restore, mut captures, mut against, mut world, mut layer, mut out) =
        (None, None, None, None, None, None);
    let mut dats = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let Some(v) = it.next() else {
            return usage();
        };
        let v = PathBuf::from(v);
        match a.as_str() {
            "--restore" => restore = Some(v),
            "--dats" => dats.push(v),
            "--captures" => captures = Some(v),
            "--against" => against = Some(v),
            "--world" => world = Some(v),
            "--layer" => layer = Some(v.to_string_lossy().into_owned()),
            "--out" => out = Some(v),
            _ => return usage(),
        }
    }
    let (Some(restore), Some(captures), Some(against)) = (restore, captures, against) else {
        return usage();
    };
    if dats.is_empty() || (layer.is_some() && world.is_none()) {
        return usage();
    }
    let recipe = match recipe_of(&restore) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let dats = match Dats::scan(&dats) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    let named: BTreeSet<(File, u32)> = match &world {
        None => BTreeSet::new(),
        Some(w) => match crate::world::content(w, layer.as_deref(), None, &[], None) {
            Ok(c) => Named::of(&c).records.into_keys().collect(),
            Err(e) => return fail(e),
        },
    };

    let scratch = crate::world::restores::Scratch::fresh();
    let key = "restore-check";
    let base = |name: &str, iteration: u32| dats.path(name, iteration).map(Path::to_path_buf);
    let capture = |id: &str| crate::world::restores::capture_file(&captures.join(id));
    if let Err(e) = recipe::build(&recipe, &base, &capture, &scratch.0, key) {
        return fail(format!("the month can't be built: {e}"));
    }
    let overlay = match OverlayDir::new(&scratch.0) {
        Ok(o) => o,
        Err(e) => return fail(e),
    };

    let mut all = Vec::new();
    let mut said = String::new();
    for (name, f) in &recipe.files {
        if name == "local" {
            let _ = writeln!(
                said,
                "local: not compared, the world names none of its records"
            );
            continue;
        }
        let (file, target) = if name == "cell" {
            (File::Cell, ModernDat::Cell)
        } else {
            (File::Portal, ModernDat::Portal)
        };
        let Some(base_path) = dats.path(name, f.base) else {
            return fail(format!("no {name} file of iteration {}", f.base));
        };
        let Some(pair_path) = pair_file(&against, name) else {
            return fail(format!("{}: no {name} file", against.display()));
        };
        let opened = (|| {
            let base = DatFile::open(base_path)?;
            let layer = dereth_dat::overlay::Layer::over(
                &base,
                DatFile::open(&overlay.container(target))?,
                Some(key),
            )?;
            let restored = base.layered(Arc::new(layer));
            let pair = DatFile::open(&pair_path)?;
            Ok::<_, Box<dyn std::error::Error>>((restored, pair))
        })();
        let (restored, pair) = match opened {
            Ok(o) => o,
            Err(e) => return fail(format!("{name}: {e}")),
        };
        let (same, differ) = differences(file, &restored, &pair, &named);
        let reads = differ.iter().filter(|d| d.read.is_some()).count();
        let _ = writeln!(
            said,
            "{name}: {same} record(s) read the same; {} differ, {reads} of them read by the world",
            differ.len()
        );
        all.extend(differ);
    }
    all.sort_by_key(order);
    print!("{said}");
    for d in &all {
        println!("{}", line(d));
    }
    if let Some(out) = out {
        let table: String = std::iter::once("file\tid\thow\tread".to_owned())
            .chain(all.iter().map(line))
            .map(|l| l + "\n")
            .collect();
        if let Err(e) = std::fs::write(&out, table) {
            return fail(format!("{}: {e}", out.display()));
        }
    }
    let read = all.iter().filter(|d| d.read.is_some()).count();
    if read == 0 {
        println!("no record the world reads differs");
        ExitCode::SUCCESS
    } else {
        println!("{read} record(s) the world reads differ");
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (checks formats, geometry, numeric contracts or repository tools)

    use super::*;

    /// A record differs in another version, or held by one side only; each is read when the world
    /// names it or the pair holds it, and a landblock named brings its info.
    #[test]
    fn a_difference_is_read_when_named_or_held_by_the_pair_and_listed_otherwise() {
        let scratch = dereth_dat::testing::ScratchDir::new("restore-check").expect("scratch");
        let write = |name: &str, records: &[(u32, Vec<u8>)]| {
            let path = scratch.path().join(name);
            std::fs::write(
                &path,
                dereth_dat::testing::classic_container(0x100, 1, records),
            )
            .expect("written");
            DatFile::open(&path).expect("opens")
        };
        let restored = write(
            "restored.dat",
            &[
                (0x0101_FFFF, b"land".to_vec()),
                (0x0101_FFFE, b"info, later".to_vec()),
                (0x0102_FFFE, b"a later info".to_vec()),
                (0x0103_0100, b"a later room".to_vec()),
                (0x0104_FFFF, b"same".to_vec()),
            ],
        );
        let pair = write(
            "pair.dat",
            &[
                (0x0101_FFFF, b"land".to_vec()),
                (0x0101_FFFE, b"info".to_vec()),
                (0x0105_FFFF, b"land the restore lacks".to_vec()),
                (0x0104_FFFF, b"same".to_vec()),
            ],
        );
        let named = BTreeSet::from([(File::Cell, 0x0102_FFFF)]);
        let (same, d) = differences(File::Cell, &restored, &pair, &named);
        assert_eq!(same, 2);
        let got: Vec<_> = d.iter().map(|d| (d.id, d.how, d.read)).collect();
        assert_eq!(
            got,
            [
                (0x0102_FFFE, How::OnlyRestored, Some(Read::Named)),
                (0x0101_FFFE, How::Version, Some(Read::HeldByPair)),
                (0x0105_FFFF, How::OnlyPair, Some(Read::HeldByPair)),
                (0x0103_0100, How::OnlyRestored, None),
            ]
        );
        assert_eq!(
            line(&d[0]),
            "cell\t0102FFFE\tthe restore has it, the pair not\tread: the world names it"
        );
    }

    /// A month built from its witness over a later pair reads as the witness for every record the
    /// witness holds: what is left differing is the later pair's own records, which nothing reads.
    /// A record of the witness that reads otherwise is a difference the world reads.
    #[test]
    fn a_month_restored_from_its_witness_differs_only_in_records_nothing_reads() {
        use dereth_dat::testing::classic_container;
        let scratch = dereth_dat::testing::ScratchDir::new("restore-check-run").expect("scratch");
        let root = scratch.path();
        let put = |rel: &str, bytes: Vec<u8>| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
            std::fs::write(&path, bytes).expect("written");
        };
        let rec = |id: u32, b: &[u8]| (id, b.to_vec());
        put(
            "dats/portal.dat",
            classic_container(
                0x400,
                2112,
                &[rec(0x0100_0001, b"later"), rec(0x0100_0002, b"only later")],
            ),
        );
        put(
            "dats/cell.dat",
            classic_container(0x100, 1593, &[rec(0x0101_FFFF, b"land, later")]),
        );
        let witness_portal = classic_container(0x400, 102, &[rec(0x0100_0001, b"1999")]);
        let witness_cell = classic_container(0x100, 67, &[rec(0x0101_FFFF, b"land, 1999")]);
        put(
            "captures/portal-1999-10-09/portal.dat",
            witness_portal.clone(),
        );
        put("captures/cell-1999-10-09/cell.dat", witness_cell.clone());
        put("pair/portal.dat", witness_portal);
        put("pair/cell.dat", witness_cell);
        std::fs::write(
            root.join("restore.toml"),
            "[portal]\nbase = 2112\nsteps = [{ whole = \"portal-1999-10-09\" }]\n\n\
             [cell]\nbase = 1593\nsteps = [{ whole = \"cell-1999-10-09\" }]\n",
        )
        .expect("written");
        let args = |out: &str| -> Vec<String> {
            [
                "--restore",
                &root.join("restore.toml").to_string_lossy(),
                "--dats",
                &root.join("dats").to_string_lossy(),
                "--captures",
                &root.join("captures").to_string_lossy(),
                "--against",
                &root.join("pair").to_string_lossy(),
                "--out",
                &root.join(out).to_string_lossy(),
            ]
            .map(str::to_owned)
            .to_vec()
        };
        assert_eq!(run(&args("same.tsv")), ExitCode::SUCCESS);
        let table = std::fs::read_to_string(root.join("same.tsv")).expect("the table");
        assert_eq!(
            table,
            "file\tid\thow\tread\nportal\t01000002\tthe restore has it, the pair not\tnot read\n"
        );
        put(
            "pair/portal.dat",
            classic_container(0x400, 102, &[rec(0x0100_0001, b"1999, otherwise")]),
        );
        assert_eq!(run(&args("other.tsv")), ExitCode::FAILURE);
        let table = std::fs::read_to_string(root.join("other.tsv")).expect("the table");
        assert!(
            table.contains("portal\t01000001\tanother version\tread: the pair holds it"),
            "{table}"
        );
    }
}
