//! `empyrean-import restore`: an AC1 month's restore, its data file put together over a base file
//! from the captures that witness the month, written as the overlay a host lays over the base.
//!
//! ```text
//! empyrean-import restore --base <file> --out <dir> --world-key <name> STEP... [--held <file>...]
//!     [--verify <file>]
//!     STEP: --whole <file> | --whole-removing <file> | --partial <file> | --adds <file>
//!         | --up-to <iteration>
//! empyrean-import restore --recipe <restore.toml> --dats <folder>... --captures <folder>
//!     --out <dir> --world-key <name> [--previous <last overlay>]
//! ```
//!
//! With `--recipe`, the month is a world's `restore.toml`: both its files built over the base pair
//! it names, found among the data files in the `--dats` folders, with the captures it names, each
//! in a folder of its id under `--captures` (`<captures>/<id>/<file>.dat`), into `--out`, as a host
//! builds a release's restore. To update an existing world, keep the world key and pass the
//! overlay it last served as `--previous`. The output must be a new folder. Each file keeps
//! the revisions a returning player holds and puts only changes in a new revision. It prints the
//! rooms, models and pictures the month's records named and lacked, and the file each came from
//! ([`dereth_restore::fill`]).
//!
//! `--base` is one file of the base pair (the portal or the cell file, either layout); its name
//! says which overlay container is written in `--out`. The steps run in the order given
//! ([`dereth_restore`]):
//! - `--whole`: a capture of the whole file, whose records are the month's; a record it lacks keeps
//!   the version it had. `--whole-removing`: the same, and a record it lacks is gone that month.
//! - `--partial`: a capture holding only what one player was sent; a stale copy of a version the
//!   month already moved past is skipped.
//! - `--adds`: a later capture's added records, but no landblock info carrying statics or
//!   buildings; a block gaining an info has its land's flag for one set.
//! - `--up-to`: every record at its newest version among the base's and those of the files given
//!   with `--held`, no later than the iteration, for files from Throne of Destiny on.
//!
//! Each step prints what it did, and the overlay what it holds. `--world-key` is the world the
//! overlay names. `--verify` then lays the overlay over the base and compares what reads through it
//! with the file given (a capture of the whole file for the month): every record of either, but
//! the files' own iteration lists, read the same, or the first differences are listed. Exit status
//! 0 when the overlay is written (and verified), 1 when it doesn't read as the file to verify
//! against, 2 for a usage or input error.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dereth_dat::overlay::OverlayDir;
use dereth_dat::{ClassicDat, DatFile, ModernDat};
use dereth_restore::Composer;

/// What a build filled in each data file, by its name.
type Fills = std::collections::BTreeMap<String, dereth_restore::fill::Fill>;

fn usage() -> ExitCode {
    eprintln!(
        "usage: empyrean-import restore --base <file> --out <dir> --world-key <name> \
         (--whole <file> | --whole-removing <file> | --partial <file> | --adds <file> | \
         --up-to <iteration>)... [--held <file>...] [--verify <file>]\n       \
         empyrean-import restore --recipe <restore.toml> --dats <folder>... --captures <folder> \
         --out <dir> --world-key <name> [--previous <last overlay>]"
    );
    ExitCode::from(2)
}

/// One step, as the command line gives it.
enum Arg {
    Whole(PathBuf, bool),
    Partial(PathBuf),
    Adds(PathBuf),
    UpTo(u32),
}

/// The overlay target the base file `name` lies under.
fn target(name: &str) -> Option<ModernDat> {
    ModernDat::ALL
        .iter()
        .copied()
        .find(|t| name.eq_ignore_ascii_case(t.file_name()))
        .or_else(|| {
            [
                (ClassicDat::Portal, ModernDat::Portal),
                (ClassicDat::Cell, ModernDat::Cell),
            ]
            .into_iter()
            .find(|(c, _)| name.eq_ignore_ascii_case(c.file_name()))
            .map(|(_, t)| t)
        })
}

fn fail(what: impl std::fmt::Display) -> ExitCode {
    eprintln!("empyrean-import restore: {what}");
    ExitCode::from(2)
}

/// Puts more into an overlay just built, the folder it is given.
pub(crate) type Lay<'a> = &'a dyn Fn(&Path) -> Result<(), String>;

/// Revise even a file the new month leaves out. Its old edits must turn back into the base
/// records for a player who already has them. Follow only the same world over the same bases.
fn after(
    recipe: &dereth_restore::recipe::Recipe,
    dats: &empyrean_world_db::closure::Dats,
    capture: &dyn Fn(&str) -> Option<PathBuf>,
    lay: Lay<'_>,
    previous: &Path,
    out: &Path,
    key: &str,
) -> Result<Fills, String> {
    use crate::world::restores::Scratch;
    use std::fs;

    if out.try_exists().map_err(|e| e.to_string())? {
        return Err(format!("--out must be a new folder: {}", out.display()));
    }
    let last = OverlayDir::new(previous)
        .map_err(|e| e.to_string())?
        .opened_once();
    if last.world_key().as_deref() != Some(key) {
        return Err(format!(
            "{} has no previous overlay for world {key:?}",
            previous.display()
        ));
    }
    let mut bases = Vec::new();
    for (name, target) in [
        ("portal", ModernDat::Portal),
        ("cell", ModernDat::Cell),
        ("local", ModernDat::Local),
    ] {
        let file = if let Some(f) = recipe.files.get(name) {
            let path = dats
                .path(name, f.base)
                .ok_or_else(|| format!("missing {name} base of iteration {}", f.base))?;
            DatFile::open(path).map_err(|e| e.to_string())?
        } else if last.holds(target) {
            dats.paths_for(name)
                .filter_map(|p| DatFile::open(p).ok())
                .find(|f| last.made_against(target, f) == Some(true))
                .ok_or_else(|| format!("missing the previous overlay's {name} base"))?
        } else {
            continue;
        };
        bases.push((target, file));
    }
    if last.containers().len() != bases.iter().filter(|(t, _)| last.holds(*t)).count() {
        return Err(
            "the previous restore must contain only portal, cell and local overlays".into(),
        );
    }
    // Stage beside the destination. A failed build leaves both the served folder and the
    // requested destination untouched, even if the last file is incompatible.
    let parent = out.parent().ok_or("missing output folder name")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let dir = parent.join(format!(".empyrean-restore-{}", std::process::id()));
    fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let stage = Scratch(dir);
    let fresh = OverlayDir::new(&stage.0.join("month")).map_err(|e| e.to_string())?;
    let next = OverlayDir::new(&stage.0.join("next")).map_err(|e| e.to_string())?;
    let base = |name: &str, it| dats.path(name, it).map(Path::to_path_buf);
    let fills = dereth_restore::recipe::build(recipe, &base, capture, fresh.path(), key)
        .map_err(|e| e.to_string())?;
    lay(fresh.path())?;
    fs::create_dir(next.path()).map_err(|e| e.to_string())?;
    let files = dereth_dat::revise::revise_folder(&bases, Some(&last), &fresh, &next, key)
        .map_err(|e| e.to_string())?;
    fs::rename(next.path(), out).map_err(|e| format!("{}: {e}", out.display()))?;
    for (file, r) in files {
        println!(
            "{}: revisions {:?}, {} changed, {} deleted, {} kept",
            file.file_name(),
            r.revisions,
            r.changed,
            r.deleted,
            r.kept
        );
    }
    Ok(fills)
}

/// Build the requested month directly, or revise it against the last served files. `capture` finds
/// the file of a capture by its id, and `lay` puts what goes over the month into its overlay as it
/// was built. Answers what was filled in each data file.
pub(crate) fn build_month(
    recipe: &dereth_restore::recipe::Recipe,
    dats: &empyrean_world_db::closure::Dats,
    capture: &dyn Fn(&str) -> Option<PathBuf>,
    lay: Lay<'_>,
    previous: Option<&Path>,
    out: &Path,
    key: &str,
) -> Result<Fills, String> {
    if let Some(last) = previous {
        after(recipe, dats, capture, lay, last, out, key)
    } else {
        let base = |name: &str, iteration: u32| dats.path(name, iteration).map(Path::to_path_buf);
        let fills = dereth_restore::recipe::build(recipe, &base, capture, out, key)
            .map_err(|e| e.to_string())?;
        lay(out)?;
        Ok(fills)
    }
}

/// Build a month's overlay from its recipe.
fn run_recipe(args: &[String]) -> ExitCode {
    let (mut recipe, mut captures, mut out, mut key) = (None, None, None, None);
    let mut previous = None;
    let mut dats = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let Some(v) = it.next().cloned() else {
            return usage();
        };
        match a.as_str() {
            "--recipe" => recipe = Some(PathBuf::from(v)),
            "--previous" => previous = Some(PathBuf::from(v)),
            "--dats" => dats.push(PathBuf::from(v)),
            "--captures" => captures = Some(PathBuf::from(v)),
            "--out" => out = Some(PathBuf::from(v)),
            "--world-key" => key = Some(v),
            _ => return usage(),
        }
    }
    let (Some(recipe), Some(captures), Some(out), Some(key)) = (recipe, captures, out, key) else {
        return usage();
    };
    if dats.is_empty() {
        return usage();
    }
    let parsed = match crate::restore_check::recipe_of(&recipe) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let dats = match empyrean_world_db::closure::Dats::scan(&dats) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    let capture = |id: &str| crate::world::restores::capture_file(&captures.join(id));
    let built = build_month(
        &parsed,
        &dats,
        &capture,
        &|_| Ok(()),
        previous.as_deref(),
        &out,
        &key,
    );
    match built {
        Ok(fills) => {
            for (name, f) in &fills {
                for line in f.lines(name).into_iter().chain(f.lacks(name)) {
                    println!("{line}");
                }
            }
            println!("{}'s month written in {}", recipe.display(), out.display());
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

/// Run the subcommand over its arguments.
pub fn run(args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--recipe") {
        return run_recipe(args);
    }
    let (mut base, mut out, mut key, mut verify) = (None, None, None, None);
    let mut steps = Vec::new();
    let mut held = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let Some(v) = it.next().cloned() else {
            return usage();
        };
        match a.as_str() {
            "--base" => base = Some(PathBuf::from(v)),
            "--out" => out = Some(PathBuf::from(v)),
            "--world-key" => key = Some(v),
            "--whole" => steps.push(Arg::Whole(v.into(), false)),
            "--whole-removing" => steps.push(Arg::Whole(v.into(), true)),
            "--partial" => steps.push(Arg::Partial(v.into())),
            "--adds" => steps.push(Arg::Adds(v.into())),
            "--held" => held.push(PathBuf::from(v)),
            "--verify" => verify = Some(PathBuf::from(v)),
            "--up-to" => match v.parse() {
                Ok(i) => steps.push(Arg::UpTo(i)),
                Err(_) => return usage(),
            },
            _ => return usage(),
        }
    }
    let (Some(base), Some(out), Some(key)) = (base, out, key) else {
        return usage();
    };
    if steps.is_empty() {
        return usage();
    }
    let name = base
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let Some(target) = target(&name) else {
        return fail(format!("{name} is not a portal or cell file"));
    };
    let dir = match OverlayDir::new(&out) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    // Every file is opened before the first step, so a missing one stops the run before any work.
    let open = |p: &PathBuf| DatFile::open(p).map_err(|e| format!("{}: {e}", p.display()));
    let base_file = match open(&base) {
        Ok(f) => f,
        Err(e) => return fail(e),
    };
    let mut files = Vec::new();
    for s in &steps {
        if let Arg::Whole(p, _) | Arg::Partial(p) | Arg::Adds(p) = s {
            match open(p) {
                Ok(f) => files.push(f),
                Err(e) => return fail(e),
            }
        }
    }
    let mut held_files = Vec::new();
    for p in &held {
        match open(p) {
            Ok(f) => held_files.push(f),
            Err(e) => return fail(e),
        }
    }
    let cell = target == ModernDat::Cell;
    let mut month = Composer::new(&base_file, cell);
    let mut next = files.iter();
    for s in &steps {
        let (what, done) = match s {
            Arg::Whole(p, removes) => (
                format!(
                    "{} {}",
                    if *removes { "whole, removing" } else { "whole" },
                    p.display()
                ),
                month
                    .whole(next.next().expect("opened"), *removes)
                    .map_err(|e| e.to_string()),
            ),
            Arg::Partial(p) => (
                format!("partial {}", p.display()),
                month
                    .partial(next.next().expect("opened"))
                    .map_err(|e| e.to_string()),
            ),
            Arg::Adds(p) => (
                format!("adds {}", p.display()),
                month
                    .adds(next.next().expect("opened"))
                    .map_err(|e| e.to_string()),
            ),
            Arg::UpTo(i) => (
                format!("up to iteration {i} over {} file(s)", held_files.len()),
                month
                    .up_to(&held_files.iter().map(|f| f as _).collect::<Vec<_>>(), *i)
                    .map_err(|e| e.to_string()),
            ),
        };
        match done {
            Ok(step) => println!(
                "{what}: {} taken, {} removed, {} stale skipped, {} infos withheld, {} land flags set",
                step.taken, step.removed, step.stale, step.withheld, step.flagged
            ),
            Err(e) => return fail(format!("{what}: {e}")),
        }
    }
    let path = dir.container(target);
    match month.write(&path, &name, &key) {
        Ok(d) => {
            println!(
                "{} -> {}: {} added, {} changed, {} removed; {} bytes",
                name,
                path.display(),
                d.added.len(),
                d.changed.len(),
                d.removed.len(),
                d.bytes
            );
        }
        Err(e) => return fail(format!("{name}: {e}")),
    }
    let Some(against) = verify else {
        return ExitCode::SUCCESS;
    };
    match differences(&base_file, &path, &key, &against) {
        Ok((same, differ)) if differ.is_empty() => {
            println!("verified: {same} record(s) read as {}'s", against.display());
            ExitCode::SUCCESS
        }
        Ok((same, differ)) => {
            println!(
                "NOT as {}: {same} record(s) read the same, {} do not; the first:",
                against.display(),
                differ.len()
            );
            for d in differ.iter().take(20) {
                println!("  {d}");
            }
            ExitCode::from(1)
        }
        Err(e) => fail(format!("verify: {e}")),
    }
}

/// Lay the overlay at `path` over `base` and compare every record with the file `against`: how
/// many read the same, and each that doesn't, said in words. The files' iteration lists and an
/// overlay's own records are not compared.
fn differences(
    base: &DatFile,
    path: &Path,
    key: &str,
    against: &Path,
) -> Result<(usize, Vec<String>), String> {
    let layer = dereth_dat::overlay::Layer::over(
        base,
        DatFile::open(path).map_err(|e| e.to_string())?,
        Some(key),
    )
    .map_err(|e| e.to_string())?;
    let laid = base.layered(std::sync::Arc::new(layer));
    let want = DatFile::open(against).map_err(|e| format!("{}: {e}", against.display()))?;
    let own = |id: dereth_primitives::DataId| {
        id == dereth_dat::ITERATION_LIST || dereth_dat::overlay::is_reserved(id)
    };
    let ids: std::collections::BTreeSet<u32> = laid
        .iter_ids()
        .chain(want.iter_ids())
        .filter(|id| !own(*id))
        .map(|id| id.raw())
        .collect();
    let (mut same, mut differ) = (0, Vec::new());
    for id in ids {
        let id = dereth_primitives::DataId(id);
        match (laid.read(id).ok(), want.read(id).ok()) {
            (Some(a), Some(b)) if a == b => same += 1,
            (Some(_), Some(_)) => differ.push(format!("{:08X}: another version", id.raw())),
            (Some(_), None) => differ.push(format!(
                "{:08X}: the restore has it, the file not",
                id.raw()
            )),
            (None, Some(_)) => differ.push(format!(
                "{:08X}: the file has it, the restore not",
                id.raw()
            )),
            (None, None) => {}
        }
    }
    Ok((same, differ))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (checks formats, geometry, numeric contracts or repository tools)

    use std::process::ExitCode;

    use dereth_dat::testing::{classic_container, ScratchDir};

    fn cell(dir: &std::path::Path, folder: &str, records: &[(u32, &[u8])]) -> String {
        let records: Vec<(u32, Vec<u8>)> =
            records.iter().map(|(id, b)| (*id, b.to_vec())).collect();
        std::fs::create_dir_all(dir.join(folder)).expect("a folder");
        let path = dir.join(folder).join("cell.dat");
        std::fs::write(&path, classic_container(0x100, 1, &records)).expect("written");
        path.display().to_string()
    }

    #[test]
    fn a_month_from_its_whole_capture_reads_as_the_capture_and_not_as_another_file() {
        let scratch = ScratchDir::new("restore-command").expect("scratch");
        let d = scratch.path();
        let base = cell(d, "base", &[(1, b"a-base"), (2, b"b-base"), (3, b"c-base")]);
        let month = cell(
            d,
            "month",
            &[(1, b"a-month"), (2, b"b-base"), (4, b"d-month")],
        );
        let out = d.join("restore").display().to_string();
        let run = |verify: &str| {
            let args: Vec<String> = [
                "--base",
                &base,
                "--out",
                &out,
                "--world-key",
                "a month",
                "--whole-removing",
                &month,
                "--verify",
                verify,
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
            super::run(&args)
        };
        assert_eq!(run(&month), ExitCode::SUCCESS);
        assert_eq!(run(&base), ExitCode::from(1));
        assert!(d.join("restore").join("overlay_cell.dat").is_file());
        assert_eq!(
            super::run(&["--base".to_owned(), base.clone()]),
            ExitCode::from(2),
            "no step, no output"
        );
    }

    /// A world's `restore.toml` builds both its files into one folder, which laid over the base
    /// pair reads as the month: the witness's records, and none of the base's own that it lacks.
    #[test]
    fn a_recipe_builds_both_files_of_its_month_into_one_folder() {
        use dereth_dat::{DatFile, ModernDat};
        let scratch = ScratchDir::new("restore-recipe").expect("scratch");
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
        put(
            "captures/portal-1999-10-09/portal.dat",
            classic_container(0x400, 102, &[rec(0x0100_0001, b"1999")]),
        );
        put(
            "captures/cell-1999-10-09/cell.dat",
            classic_container(0x100, 67, &[rec(0x0101_FFFF, b"land, 1999")]),
        );
        std::fs::write(
            root.join("restore.toml"),
            "[portal]\nbase = 2112\nsteps = [{ whole = \"portal-1999-10-09\", removes = true }]\n\n\
             [cell]\nbase = 1593\nsteps = [{ whole = \"cell-1999-10-09\", removes = true }]\n",
        )
        .expect("written");
        let arg = |p: &str| root.join(p).to_string_lossy().into_owned();
        let args: Vec<String> = [
            "--recipe".to_owned(),
            arg("restore.toml"),
            "--dats".to_owned(),
            arg("dats"),
            "--captures".to_owned(),
            arg("captures"),
            "--out".to_owned(),
            arg("month"),
            "--world-key".to_owned(),
            "launch".to_owned(),
        ]
        .to_vec();
        assert_eq!(super::run(&args), ExitCode::SUCCESS);
        let month = dereth_dat::overlay::OverlayDir::new(&root.join("month")).expect("the folder");
        let laid = |base: &str, target: ModernDat| {
            let base = DatFile::open(&root.join("dats").join(base)).expect("the base");
            let layer = dereth_dat::overlay::Layer::over(
                &base,
                DatFile::open(&month.container(target)).expect("its overlay"),
                Some("launch"),
            )
            .expect("laid over its base");
            base.layered(std::sync::Arc::new(layer))
        };
        let portal = laid("portal.dat", ModernDat::Portal);
        let id = dereth_primitives::DataId;
        assert_eq!(
            portal.read(id(0x0100_0001)).ok().as_deref(),
            Some(&b"1999"[..])
        );
        assert!(portal.read(id(0x0100_0002)).is_err(), "removed");
        let cell = laid("cell.dat", ModernDat::Cell);
        assert_eq!(
            cell.read(id(0x0101_FFFF)).ok().as_deref(),
            Some(&b"land, 1999"[..])
        );
        // The new month has no cell steps. A returning player still needs to get the
        // base's land back. Changing that base under the same key must be refused.
        put(
            "restore.toml",
            b"[portal]\nbase = 2112\nsteps = [{ whole = \"portal-1999-10-09\", removes = true }]\n"
                .to_vec(),
        );
        let mut update = args;
        update[7] = arg("new");
        update.extend(["--previous".to_owned(), arg("month")]);
        assert_eq!(super::run(&update), ExitCode::SUCCESS);
        let current = dereth_dat::overlay::OverlayDir::new(&root.join("new")).unwrap();
        let back = current
            .layer_over(ModernDat::Cell, &cell.base(), Some("launch"))
            .unwrap()
            .unwrap();
        assert_eq!(back.own_iterations().len(), 2);
        assert_eq!(back.read(id(0x0101_FFFF)).unwrap(), b"land, later");
        // A separate folder avoids writing into any open file.
        put(
            "other/portal.dat",
            classic_container(0x400, 2112, &[rec(0x0100_0001, b"different base")]),
        );
        put(
            "other/cell.dat",
            classic_container(0x100, 1593, &[rec(0x0101_FFFF, b"land, later")]),
        );
        update[3] = arg("other");
        update[7] = arg("refused");
        assert_ne!(super::run(&update), ExitCode::SUCCESS);
        assert!(!root.join("refused").exists());
    }

    /// A player who already has the last month's revision needs the changed records and
    /// deletions. Rebuilding the same month must leave the revision numbers alone.
    #[test]
    fn a_month_after_another_keeps_unchanged_records_and_revises_the_rest() {
        use dereth_dat::overlay::OverlayDir;
        use dereth_dat::{DatFile, ModernDat};
        use dereth_primitives::DataId;

        let tmp = ScratchDir::new("restore-previous").expect("scratch");
        let d = tmp.path();
        let a = 0x0101_0100;
        let b = a + 1;
        let c = a + 2;
        let x = a + 3;
        let base = cell(d, "dats", &[(a, b"base"), (c, b"returned")]);
        cell(
            d,
            "captures/first",
            &[(a, b"same"), (b, b"gone"), (x, b"first")],
        );
        cell(
            d,
            "captures/second",
            &[(a, b"same"), (c, b"returned"), (x, b"second")],
        );
        let build = |capture: &str, out: &str, last: Option<&str>, key: &str| {
            let path = |p: &str| d.join(p).display().to_string();
            std::fs::write(
                d.join("restore.toml"),
                format!(
                    "[cell]\nbase = 1\nsteps = [{{ whole = \"{capture}\", removes = true }}]\n"
                ),
            )
            .unwrap();
            let mut args = vec![
                "--recipe".into(),
                path("restore.toml"),
                "--dats".into(),
                path("dats"),
                "--captures".into(),
                path("captures"),
                "--world-key".into(),
                key.into(),
                "--out".into(),
                path(out),
            ];
            if let Some(last) = last {
                args.extend(["--previous".into(), path(last)]);
            }
            super::run(&args)
        };
        let key = "winter";
        let ok = ExitCode::SUCCESS;
        assert_eq!(build("first", "one", None, key), ok);
        assert_eq!(build("second", "two", Some("one"), key), ok);
        assert_eq!(build("second", "same", Some("two"), key), ok);
        assert_eq!(build("first", "three", Some("same"), key), ok);
        for (last, out, world) in [
            ("missing", "no", key),
            ("one", "other", "different"),
            ("one", "one", key),
            ("one", "two", key),
        ] {
            assert_ne!(build("second", out, Some(last), world), ok);
        }
        assert!(!d.join("no").exists() && !d.join("other").exists());
        let base = DatFile::open(std::path::Path::new(&base)).unwrap();
        let layer = |folder: &str| {
            OverlayDir::new(&d.join(folder))
                .unwrap()
                .layer_over(ModernDat::Cell, &base, Some(key))
                .unwrap()
                .unwrap()
        };
        let first = layer("one");
        let rev = first.own_iterations()[0];
        assert!(first.hides(DataId(c)));
        assert_eq!(first.read(DataId(x)).unwrap(), b"first");
        for folder in ["two", "same"] {
            let next = layer(folder);
            assert_eq!(next.own_iterations(), [rev, rev + 1]);
            assert_eq!(next.record(DataId(a)).unwrap().iteration, rev);
            assert_eq!(next.record(DataId(x)).unwrap().iteration, rev + 1);
            assert_eq!(next.read(DataId(x)).unwrap(), b"second");
            assert_eq!(next.record(DataId(c)).unwrap().iteration, rev + 1);
            // A previous family deletion may still cover the base. The revised record wins.
            let view = base.clone().layered(std::sync::Arc::new(next));
            assert!(view.read(DataId(b)).is_err());
            assert_eq!(view.read(DataId(c)).unwrap(), b"returned");
        }
        let last = layer("three");
        assert_eq!(last.own_iterations(), [rev, rev + 1, rev + 2]);
        assert_eq!(last.read(DataId(b)).unwrap(), b"gone");
        assert!(base
            .layered(std::sync::Arc::new(last))
            .read(DataId(c))
            .is_err());
    }
}
