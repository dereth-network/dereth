//! A month as it is, changes and all, as one set of rows: each thing of the world then, whole and
//! once. It is what a program is given that has no use for how the month came about, such as the
//! one that makes it ready to be played.

use std::path::Path;

use rayon::prelude::*;

use crate::brought::Store;
use crate::draft::View;
use crate::rows::row_of;
use crate::run::{Read, State};
use crate::save::LOCK;
use crate::store::ItemId;

/// How many things a file has at most: small enough that whoever reads it has work for every
/// processor.
const EACH: usize = 1024;

/// Whether the draft changes artwork the world brings up to layer `at`.
#[must_use]
pub fn has_artwork(view: &View<'_>, at: usize) -> bool {
    let mut changed = view.draft.brought();
    changed.any(|(place, _)| usize::from(place.layer) <= at)
}

/// Writes the artwork the draft changes up to layer `at` into the folder `dir`, as Save would leave
/// it: each pack it changes whole, in a folder of its update, and the world's lockfile beside them.
/// Of a pack that brings nothing any more there is an empty folder. New pictures are in `store`.
///
/// # Errors
/// A file that can't be written, or a lockfile that gives a number to another.
pub fn write_artwork(
    view: &View<'_>,
    at: usize,
    dir: &Path,
    store: Option<&Store>,
) -> Result<(), String> {
    let said = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    for (layer, pack, files) in view.anew(store) {
        if usize::from(layer) > at {
            continue;
        }
        let update = &view.annals.layers[usize::from(layer)].id;
        let folder = dir.join(update).join(&view.pack(pack).name);
        std::fs::create_dir_all(&folder).map_err(|e| said(&folder, e))?;
        for (path, bytes) in files {
            let file = folder.join(path);
            let parent = file.parent().unwrap_or(&folder);
            std::fs::create_dir_all(parent).map_err(|e| said(parent, e))?;
            std::fs::write(&file, bytes).map_err(|e| said(&file, e))?;
        }
    }
    let lock = view.annals.root().join(LOCK);
    let text = match std::fs::read_to_string(&lock) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(said(&lock, e)),
    };
    let to = dir.join(LOCK);
    std::fs::write(&to, view.lockfile(text)?).map_err(|e| said(&to, e))
}

/// Writes the month at `at` of `view` into the folder `dir`, which is empty or isn't there: for
/// each kind of thing a folder of files, the things in the order of their names. How many there
/// are.
///
/// # Errors
/// A folder that has something in it, and a file that can't be written.
pub fn write(view: &View<'_>, at: usize, dir: &Path) -> Result<usize, String> {
    let said = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    std::fs::create_dir_all(dir).map_err(|e| said(dir, e))?;
    let mut there = std::fs::read_dir(dir).map_err(|e| said(dir, e))?;
    if there.next().is_some() {
        return Err(format!("{} isn't empty", dir.display()));
    }
    let made: Vec<ItemId> = view.draft.made(view.annals).collect();
    let mut count = 0;
    for (n, kind) in (0_u8..).zip(&view.annals.schema.kinds) {
        let new = made.iter().filter(|i| view.kind_of(**i) == n);
        let all = view.annals.of_kind(n).iter().chain(new);
        let mut all: Vec<ItemId> = all.copied().collect();
        all.par_sort_unstable_by_key(|i| view.item_name(*i));
        let rows = view.at(&all, at, |i, state| {
            let row = row(view, &kind.name, state);
            Some(row.map_err(|e| format!("{}: {e}", view.item_name(i))))
        });
        let rows: Vec<String> = rows.into_iter().collect::<Result<_, _>>()?;
        if rows.is_empty() {
            continue;
        }
        count += rows.len();
        let within = kind.file.split('/').next().unwrap_or(&kind.name);
        let folder = dir.join(within.trim_end_matches(".toml"));
        std::fs::create_dir_all(&folder).map_err(|e| said(&folder, e))?;
        rows.par_chunks(EACH)
            .enumerate()
            .try_for_each(|(i, rows)| {
                // Several kinds may live in one folder.
                let file = folder.join(format!("{}-{i:04}.toml", kind.name));
                std::fs::write(&file, rows.concat()).map_err(|e| said(&file, e))
            })?;
    }
    Ok(count)
}

/// All that is said of the thing `item` in the month at `at` of `view`, as text; empty when it
/// isn't there then.
#[must_use]
pub fn text(view: &View<'_>, item: ItemId, at: usize) -> String {
    let state = view.state(item, at);
    let kind = &view.annals.schema.kinds[usize::from(view.kind_of(item))].name;
    let row = state.present.then(|| row(view, kind, &state).ok());
    row.flatten().unwrap_or_default()
}

/// The row of a thing of the kind called `kind` as `state` has it.
#[must_use]
pub fn table(view: &View<'_>, kind: &str, state: &State) -> toml::Table {
    let fields = state.fields.iter();
    let fields = fields.map(|s| {
        let value = view.value(s.value).to_toml();
        (view.name(s.name).to_owned(), value)
    });
    row_of(&view.annals.schema, kind, &fields.collect())
}

/// The same, as text.
fn row(view: &View<'_>, kind: &str, state: &State) -> Result<String, toml::ser::Error> {
    let row = table(view, kind, state);
    let rows = toml::Value::Array(vec![toml::Value::Table(row)]);
    let all = toml::Table::from_iter([(kind.to_owned(), rows)]);
    toml::to_string(&all)
}
