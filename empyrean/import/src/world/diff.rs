//! `world diff`: what a change to a world's files does to its layers, for whoever reviews it.
//!
//! The change is two copies of the world, `--against` (the base) and `--world` (the change). A
//! layer's own files are known by its own digest ([`super::digest::own_digests`]); a layer whose
//! own files changed, a layer only the change has (against the base's world at the layer below
//! it), and the newest layer (which every change below it reaches) each have their folded worlds
//! compared: the files `empyrean-world-db` writes of each,
//! one per stable key (a weenie, a landblock's placements, a spell), counted by kind as added,
//! removed and changed. A layer that changes nothing has the world below it.
//!
//! ```text
//! empyrean-import world diff --world <world.toml> --against <world.toml> [--dumps <folder>]
//! ```
//!
//! It prints Markdown, for a pull request's summary.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use empyrean_content::WorldContent;
use empyrean_world_db::files::default_stamp;
use sha2::{Digest as _, Sha256};

const USAGE: &str =
    "usage: empyrean-import world diff --world <world.toml> --against <world.toml> [--dumps <folder>]";

/// Each file of a world as written, by path: its SHA-256.
type Files = BTreeMap<String, [u8; 32]>;

/// Each wanted layer's world, as its files, and each one's errors, by layer.
type Worlds = (BTreeMap<String, Files>, BTreeMap<String, Vec<String>>);

/// How one layer's own files changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Own {
    /// The same in both copies.
    Same,
    Changed,
    /// Only the change has the layer.
    Added,
    /// Only the base has it.
    Removed,
}

/// What a kind of file did between the two worlds at a layer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
}

/// One layer the diff names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub id: String,
    pub own: Own,
    /// Its world's files against the base's at the layer, by kind; empty when they are the
    /// same, and for a layer only the base has.
    pub world: BTreeMap<String, Counts>,
    /// What the change's fold finds wrong at the layer: then its world isn't compared.
    pub errors: Vec<String>,
}

/// What the change does: the layers whose own files changed or that only one copy has, in the
/// change's order (a removed layer after them), then the newest layer when it is none of those.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub layers: Vec<Layer>,
    /// The change's newest layer, which every change below it reaches.
    pub newest: Option<Layer>,
    /// How many layers the change has.
    pub count: usize,
}

/// The kind of a written file: its folder, or its name without `.toml` at the top.
fn kind_of(path: &str) -> String {
    match path.split_once('/') {
        Some((dir, _)) => dir.to_owned(),
        None => path.trim_end_matches(".toml").to_owned(),
    }
}

/// `c`'s files as `empyrean-world-db` writes them, each by its SHA-256.
fn files_of(mut c: WorldContent) -> Result<Files, String> {
    empyrean_world_db::number(&mut c);
    let files = empyrean_world_db::write(&c, default_stamp())?;
    Ok(files
        .into_iter()
        .map(|(path, text)| (path, Sha256::digest(text.as_bytes()).into()))
        .collect())
}

/// The world at each layer of `world` in `wanted`, as its files, and each one's errors; a layer
/// that changes nothing has the world below it. One fold.
fn worlds_at(
    world: &Path,
    dumps: Option<&Path>,
    wanted: &BTreeSet<String>,
) -> Result<Worlds, String> {
    let f = super::open(world, dumps, &[])?;
    let ids = f.ids.clone();
    let want: Vec<usize> = (0..ids.len())
        .filter(|&n| wanted.contains(&ids[n]))
        .collect();
    let mut out: BTreeMap<String, Files> = BTreeMap::new();
    let mut failure: Option<String> = None;
    // The newest world the fold made, and its files once a wanted layer needed them.
    let mut last: Option<WorldContent> = None;
    let mut last_files: Option<Files> = None;
    let mut done = 0;
    let give = |upto: usize,
                last: &mut Option<WorldContent>,
                last_files: &mut Option<Files>,
                out: &mut BTreeMap<String, Files>,
                done: &mut usize|
     -> Result<(), String> {
        while *done < want.len() && want[*done] < upto {
            if last_files.is_none() {
                if let Some(c) = last.take() {
                    *last_files = Some(files_of(c)?);
                }
            }
            if let Some(files) = last_files.as_ref() {
                out.insert(ids[want[*done]].clone(), files.clone());
            }
            *done += 1;
        }
        Ok(())
    };
    let checks = f.check_each(&mut |n, c| {
        if failure.is_some() {
            return;
        }
        // The wanted layers below this one have the world below it.
        if let Err(e) = give(n, &mut last, &mut last_files, &mut out, &mut done) {
            failure = Some(e);
            return;
        }
        last = Some(c);
        last_files = None;
    });
    if let Some(e) = failure {
        return Err(e);
    }
    give(usize::MAX, &mut last, &mut last_files, &mut out, &mut done)?;
    let errors = checks
        .into_iter()
        .filter(|l| wanted.contains(&l.id))
        .map(|l| (l.id.clone(), l.errors()))
        .filter(|(_, e)| !e.is_empty())
        .collect();
    Ok((out, errors))
}

/// `head`'s files against `base`'s, by kind.
fn compare(head: &Files, base: &Files) -> BTreeMap<String, Counts> {
    let mut out: BTreeMap<String, Counts> = BTreeMap::new();
    for (path, h) in head {
        match base.get(path) {
            None => out.entry(kind_of(path)).or_default().added += 1,
            Some(b) if b != h => out.entry(kind_of(path)).or_default().changed += 1,
            Some(_) => {}
        }
    }
    for path in base.keys().filter(|p| !head.contains_key(*p)) {
        out.entry(kind_of(path)).or_default().removed += 1;
    }
    out
}

/// What the change at `world` does against `against`.
///
/// # Errors
/// A copy that doesn't read, and a world that doesn't write.
pub fn diff(world: &Path, against: &Path, dumps: Option<&Path>) -> Result<Diff, String> {
    let head = super::digest::own_digests(world)?;
    let base: BTreeMap<String, String> = super::digest::own_digests(against)?.into_iter().collect();
    let head_ids: BTreeSet<&str> = head.iter().map(|(id, _)| id.as_str()).collect();
    let mut named: Vec<(String, Own)> = head
        .iter()
        .filter_map(|(id, d)| match base.get(id) {
            None => Some((id.clone(), Own::Added)),
            Some(b) if b != d => Some((id.clone(), Own::Changed)),
            Some(_) => None,
        })
        .collect();
    named.extend(
        base.keys()
            .filter(|id| !head_ids.contains(id.as_str()))
            .map(|id| (id.clone(), Own::Removed)),
    );
    let newest = head.last().map(|(id, _)| id.clone());
    let mut wanted: BTreeSet<String> = named.iter().map(|(id, _)| id.clone()).collect();
    if named.is_empty() {
        // Nothing of any layer changed: there is no world to compare.
        return Ok(Diff {
            layers: Vec::new(),
            newest: None,
            count: head.len(),
        });
    }
    wanted.extend(newest.clone());
    // Each layer is compared with the base's world at it, or, for a new layer, at the layer below
    // it the base has.
    let mut base_at: BTreeMap<String, String> = BTreeMap::new();
    let mut below: Option<&str> = None;
    for (id, _) in &head {
        let here = if base.contains_key(id) {
            Some(id.as_str())
        } else {
            below
        };
        if let Some(b) = here {
            base_at.insert(id.clone(), b.to_owned());
            below = Some(b);
        }
    }
    let base_wanted: BTreeSet<String> = wanted
        .iter()
        .filter_map(|id| base_at.get(id).cloned())
        .collect();
    let (heads, errors) = worlds_at(world, dumps, &wanted)?;
    let (bases, _) = worlds_at(against, dumps, &base_wanted)?;
    let empty = Files::new();
    let layer = |id: &str, own: Own| {
        let errors = errors.get(id).cloned().unwrap_or_default();
        Layer {
            id: id.to_owned(),
            own,
            world: if own == Own::Removed || !errors.is_empty() {
                BTreeMap::new()
            } else {
                compare(
                    heads.get(id).unwrap_or(&empty),
                    base_at.get(id).and_then(|b| bases.get(b)).unwrap_or(&empty),
                )
            },
            errors,
        }
    };
    let layers: Vec<Layer> = named.iter().map(|(id, own)| layer(id, *own)).collect();
    let newest = newest
        .filter(|id| !named.iter().any(|(n, _)| n == id))
        .map(|id| layer(&id, Own::Same));
    Ok(Diff {
        layers,
        newest,
        count: head.len(),
    })
}

/// One layer's world change, in a few words: each kind's counts.
fn world_line(world: &BTreeMap<String, Counts>) -> String {
    if world.is_empty() {
        return "the same".to_owned();
    }
    world
        .iter()
        .map(|(kind, c)| {
            let mut parts = Vec::new();
            for (n, what) in [
                (c.changed, "changed"),
                (c.added, "added"),
                (c.removed, "removed"),
            ] {
                if n > 0 {
                    parts.push(format!("{n} {what}"));
                }
            }
            format!("{kind}: {}", parts.join(", "))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The diff as Markdown.
#[must_use]
pub fn markdown(d: &Diff) -> String {
    let mut out = String::from("## What this change does to the world's layers\n\n");
    if d.layers.is_empty() {
        out.push_str("No layer's files change.\n");
        return out;
    }
    out.push_str(&format!(
        "{} of {} layers' own files change.\n\n| Layer | Its own files | Its world against the base's |\n|---|---|---|\n",
        d.layers.iter().filter(|l| l.own != Own::Same).count(),
        d.count
    ));
    for l in d.layers.iter().chain(d.newest.as_ref()) {
        let own = match l.own {
            Own::Same => "the same (the newest layer)",
            Own::Changed => "changed",
            Own::Added => "new",
            Own::Removed => "removed",
        };
        let world = if l.own == Own::Removed {
            "-".to_owned()
        } else if let Some(first) = l.errors.first() {
            let more = match l.errors.len() - 1 {
                0 => String::new(),
                n => format!(" (and {n} more)"),
            };
            // The first error, cut to a table cell's worth.
            let first: String = first.chars().take(160).collect();
            let cut = if l.errors[0].chars().count() > 160 {
                "…"
            } else {
                ""
            };
            format!("doesn't fold: {}{cut}{more}", first.replace('|', "\\|"))
        } else {
            world_line(&l.world)
        };
        out.push_str(&format!("| `{}` | {own} | {world} |\n", l.id));
    }
    out.push_str(
        "\nEach count is of the files the world's rows write: a weenie, a landblock's placements, a spell, one each. \
         A layer not listed changes nothing of its own; it has what changed below it.\n",
    );
    out
}

/// `empyrean-import world diff ...`.
///
/// # Errors
/// Bad arguments, and what [`diff`] finds.
pub fn run(args: &[String]) -> Result<bool, String> {
    let (mut world, mut against, mut dumps): (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) =
        (None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| USAGE.to_owned());
        match a.as_str() {
            "--world" => world = Some(value()?.into()),
            "--against" => against = Some(value()?.into()),
            "--dumps" => dumps = Some(value()?.into()),
            _ => return Err(USAGE.into()),
        }
    }
    let (Some(world), Some(against)) = (world, against) else {
        return Err(USAGE.into());
    };
    let d = diff(&world, &against, dumps.as_deref())?;
    print!("{}", markdown(&d));
    Ok(true)
}
