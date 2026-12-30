//! `world known`: the known worlds a world's checkpoints pin, written as rows for a program that
//! folds the layers itself (the world editor).
//!
//! ```text
//! empyrean-import world known --world <world.toml> --out <folder> [--layer <id>] [--dumps <folder>]
//! ```
//!
//! Each checkpoint (or the one `--layer` names) gets a folder of its own in `--out`: its header
//! (`pack.toml`), and its rows, the ones a fold of the layers takes the checkpoint to be, a few
//! megabytes to a file. `made-from.txt` beside them says what they were made from: the pinned dump,
//! the keys its placements are given, and this program. A folder whose `made-from.txt` still says
//! the same is left as it is, so asking again costs nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_pack::lineage::Lineage;
use dereth_pack::store::DiskStore;
use empyrean_world_db::world::Ac1World;
use sha2::{Digest as _, Sha256};

const USAGE: &str = "usage: empyrean-import world known --world <world.toml> --out <folder> [--layer <id>] [--dumps <folder>]";

/// What the folder says of itself.
const SAID: &str = "made-from.txt";

/// A file of rows ends at the first row past this many bytes.
const FILE: usize = 2 << 20;

/// What checkpoint `layer`'s rows are made from, as `made-from.txt` says it.
fn said(world: &Path, layer: &str, dumps: Option<&Path>) -> Result<Option<String>, String> {
    let Some((pin, _, _)) = empyrean_world_db::world::checkpoint_of(world, layer, dumps)? else {
        return Ok(None);
    };
    let dir = world.parent().unwrap_or(Path::new("."));
    let keys = std::fs::read(dir.join("patches").join(layer).join("keys.toml"))
        .map_err(|e| format!("{layer}: keys.toml: {e}"))?;
    let keys: String = Sha256::digest(&keys)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(Some(format!(
        "# What these rows were made from: written again when any of it changes.\nlayer = {layer:?}\nsource = {:?}\nrevision = {:?}\ndataset_id = {:?}\nkeys = {keys:?}\nmade_by = {:?}\n",
        pin.source,
        pin.tag,
        pin.dataset_id,
        env!("CARGO_PKG_VERSION"),
    )))
}

/// Rows files of one kind put together, a few megabytes to a file: `placement-003.toml`.
fn gathered(files: BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut open: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for (path, text) in files {
        let Some((kind, _)) = path.split_once('/') else {
            // The header, and a kind that is one file.
            out.insert(path, text);
            continue;
        };
        let (n, whole) = open.entry(kind.to_owned()).or_default();
        whole.push_str(&text);
        whole.push('\n');
        if whole.len() > FILE {
            out.insert(format!("{kind}-{n:03}.toml"), std::mem::take(whole));
            *n += 1;
        }
    }
    for (kind, (n, whole)) in open {
        if !whole.is_empty() {
            out.insert(format!("{kind}-{n:03}.toml"), whole);
        }
    }
    out
}

/// Checkpoint `layer`'s known world written to `dir`; whether there was anything to write.
///
/// # Errors
/// A world, pin or dump that doesn't read, and a folder that can't be written.
pub fn write(world: &Path, layer: &str, dumps: Option<&Path>, dir: &Path) -> Result<bool, String> {
    let said = said(world, layer, dumps)?.ok_or_else(|| format!("{layer} is no checkpoint"))?;
    if stands(dir, &said) {
        return Ok(false);
    }
    // Only a folder this wrote is written over.
    let holds = |d: &Path| std::fs::read_dir(d).is_ok_and(|mut d| d.next().is_some());
    if holds(dir) && !dir.join(SAID).is_file() {
        return Err(format!(
            "{}: it holds something else than a known world; name another folder",
            dir.display()
        ));
    }
    let files = empyrean_world_db::world::known_files(world, layer, dumps)?
        .ok_or_else(|| format!("{layer} is no checkpoint"))?;
    placed(dir, &gathered(files), &said)?;
    Ok(true)
}

/// Whether the known world in `dir` is the one `said` describes.
fn stands(dir: &Path, said: &str) -> bool {
    std::fs::read_to_string(dir.join(SAID)).is_ok_and(|t| t == said)
}

/// Writes `files` beside `dir`, then moves them into place, so `dir` never holds half a world.
/// Several programs may make the same world at once: each writes a folder of its own, and the
/// first to finish is kept.
fn placed(dir: &Path, files: &BTreeMap<String, String>, said: &str) -> Result<(), String> {
    let part = dir.with_extension(format!("part-{}", std::process::id()));
    let io = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    if part.exists() {
        std::fs::remove_dir_all(&part).map_err(|e| io(&part, e))?;
    }
    std::fs::create_dir_all(&part).map_err(|e| io(&part, e))?;
    for (name, text) in files {
        let path = part.join(name);
        std::fs::write(&path, text).map_err(|e| io(&path, e))?;
    }
    std::fs::write(part.join(SAID), said).map_err(|e| io(&part, e))?;
    if dir.exists() && !stands(dir, said) {
        std::fs::remove_dir_all(dir).map_err(|e| io(dir, e))?;
    }
    if !stands(dir, said) {
        match std::fs::rename(&part, dir) {
            Ok(()) => return Ok(()),
            Err(_) if stands(dir, said) => {}
            Err(e) => return Err(io(dir, e)),
        }
    }
    std::fs::remove_dir_all(&part).map_err(|e| io(&part, e))
}

/// `empyrean-import world known`.
///
/// # Errors
/// As [`write()`], and arguments that don't read.
pub fn run(args: &[String]) -> Result<bool, String> {
    let (mut world, mut out, mut layer, mut dumps) = (None, None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| USAGE.to_owned());
        match a.as_str() {
            "--world" => world = Some(PathBuf::from(value()?)),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--layer" => layer = Some(value()?),
            "--dumps" => dumps = Some(PathBuf::from(value()?)),
            _ => return Err(USAGE.into()),
        }
    }
    let (Some(world), Some(out)) = (world, out) else {
        return Err(USAGE.into());
    };
    let layers = match layer {
        Some(l) => vec![l],
        None => Lineage::read_world_file::<Ac1World>(&DiskStore, &world)
            .map_err(|e| e.to_string())?
            .layers
            .into_iter()
            .filter(dereth_pack::lineage::LayerDef::is_checkpoint)
            .map(|l| l.id)
            .collect(),
    };
    // Each checkpoint reads a dump of its own: side by side.
    let done: Vec<Result<bool, String>> = std::thread::scope(|s| {
        let threads: Vec<_> = layers
            .iter()
            .map(|l| {
                let (world, dumps, dir) = (&world, dumps.as_deref(), out.join(l));
                s.spawn(move || write(world, l, dumps, &dir))
            })
            .collect();
        threads
            .into_iter()
            .map(|t| t.join().unwrap_or_else(|_| Err("it stopped short".into())))
            .collect()
    });
    for (l, r) in layers.iter().zip(done) {
        let wrote = r?;
        println!(
            "{}{}",
            out.join(l).display(),
            if wrote { "" } else { ": as it was" }
        );
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another program's half-written copy isn't built on, and a copy that is already there and
    /// whole is kept.
    #[test]
    fn two_programs_that_make_one_known_world_leave_a_whole_one() {
        let root = std::env::temp_dir().join(format!("known-worlds-{}", std::process::id()));
        let dir = root.join("2005-02-first");
        let other = root.join("2005-02-first.part");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("quest-000.toml"), "half").unwrap();
        let files = |text: &str| BTreeMap::from([("weenie-000.toml".to_owned(), text.to_owned())]);
        let names = |d: &Path| -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(d)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };

        placed(&dir, &files("old"), "old").unwrap();
        placed(&dir, &files("new"), "new").unwrap();
        placed(&dir, &files("late"), "new").unwrap();

        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(read("weenie-000.toml"), "new");
        assert_eq!(read(SAID), "new");
        assert_eq!(names(&dir).len(), 2);
        assert_eq!(names(&other), ["quest-000.toml"]);
        assert_eq!(names(&root), ["2005-02-first", "2005-02-first.part"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rows_files_of_a_kind_are_put_together_a_few_megabytes_to_a_file() {
        let row = |n: usize| {
            format!(
                "[[weenie]]\nclass = {n}\ntext = \"{}\"\n",
                "x".repeat(FILE / 2)
            )
        };
        let files = BTreeMap::from([
            ("pack.toml".to_owned(), "name = \"known\"\n".to_owned()),
            (
                "quest/one.toml".to_owned(),
                "[[quest]]\nname = \"one\"\n".to_owned(),
            ),
            ("weenie/00001.toml".to_owned(), row(1)),
            ("weenie/00002.toml".to_owned(), row(2)),
            ("weenie/00003.toml".to_owned(), row(3)),
        ]);
        let out = gathered(files);
        let names: Vec<&str> = out.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "pack.toml",
                "quest-000.toml",
                "weenie-000.toml",
                "weenie-001.toml"
            ]
        );
        let classes = |name: &str| -> Vec<i64> {
            let t: toml::Table = out[name].parse().unwrap();
            t["weenie"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["class"].as_integer().unwrap())
                .collect()
        };
        assert_eq!(classes("weenie-000.toml"), [1, 2]);
        assert_eq!(classes("weenie-001.toml"), [3]);
    }
}
