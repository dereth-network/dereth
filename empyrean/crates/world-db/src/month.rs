//! One month's world given as its rows: what a program that folds a world's layers itself (the
//! world editor) hands over to be served, with whatever a person changed in it. Every row is an
//! item as the month has it, each item once, so no layer is folded and the files are read side by
//! side.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use empyrean_common::dotnet::DotNetDateTime;
use empyrean_common::era::EraId;
use empyrean_content::WorldContent;
use toml::{Table, Value};

use crate::files::META;
use crate::layers::{row_into, Ac1Rows};
use crate::value::R;
use dereth_pack::records::RowKinds as _;

/// A month's world, and the id of the rows it was read from.
#[derive(Debug, Clone)]
pub struct Month {
    /// Its ids aren't numbered yet ([`crate::number`]).
    pub content: WorldContent,
    pub dataset: [u8; 16],
}

/// The world whose rows are the `*.toml` files of `dir` and of the folders in it, in `era`; a row
/// that names no time was changed at `stamp`.
///
/// # Errors
/// A folder without rows, a file that doesn't read, and a row that isn't one of its kind.
pub fn read(dir: &Path, era: EraId, stamp: DotNetDateTime) -> R<Month> {
    let io = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let within = |dir: &Path| -> R<Vec<PathBuf>> {
        let all = std::fs::read_dir(dir).map_err(|e| io(dir, e))?;
        let all: std::io::Result<Vec<_>> = all.map(|f| Ok(f?.path())).collect();
        all.map_err(|e| io(dir, e))
    };
    let (folders, mut files): (Vec<_>, Vec<_>) = within(dir)?.into_iter().partition(|f| f.is_dir());
    for folder in folders {
        files.extend(within(&folder)?);
    }
    // What a world folder says of itself is no row.
    let rows = |f: &PathBuf| {
        f.extension().is_some_and(|x| x == "toml") && f.file_name().is_some_and(|n| n != META)
    };
    files.retain(rows);
    if files.is_empty() {
        return Err(format!("{}: there are no rows in it", dir.display()));
    }
    files.sort();

    let mut content = WorldContent {
        era,
        ..WorldContent::default()
    };
    let mut hash = blake3::Hasher::new();
    let one = |f: &Path| -> R<([u8; 32], WorldContent)> {
        let text = std::fs::read_to_string(f).map_err(|e| io(f, e))?;
        let read = read_text(&text, era, stamp).map_err(|e| format!("{}: {e}", f.display()))?;
        Ok((*blake3::hash(text.as_bytes()).as_bytes(), read))
    };
    for part in side_by_side(&files, |f| one(f)) {
        let (of, part) = part?;
        hash.update(&of);
        join(&mut content, part);
    }
    let mut dataset = [0; 16];
    dataset.copy_from_slice(&hash.finalize().as_bytes()[..16]);
    Ok(Month { content, dataset })
}

/// The rows of one file.
fn read_text(text: &str, era: EraId, stamp: DotNetDateTime) -> R<WorldContent> {
    let all: Table = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut out = WorldContent {
        era,
        ..WorldContent::default()
    };
    for (kind, rows) in &all {
        let rows = rows.as_array().map(Vec::as_slice);
        for row in rows.ok_or_else(|| format!("{kind} isn't a list of rows"))? {
            let row = Value::as_table(row).ok_or_else(|| format!("a {kind} isn't a table"))?;
            let item = Ac1Rows.item(kind, row)?;
            row_into(&mut out, &item.name, kind, row, stamp)?;
        }
    }
    Ok(out)
}

/// What `work` makes of each of `all`, in their order, on every processor.
pub(crate) fn side_by_side<A: Sync, T: Send>(all: &[A], work: impl Fn(&A) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, T)> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..threads.min(all.len()))
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    while let Some((n, one)) = {
                        let n = next.fetch_add(1, Ordering::Relaxed);
                        all.get(n).map(|one| (n, one))
                    } {
                        out.push((n, work(one)));
                    }
                    out
                })
            })
            .collect();
        let panics = |t: std::thread::ScopedJoinHandle<'_, _>| match t.join() {
            Ok(out) => out,
            Err(why) => std::panic::resume_unwind(why),
        };
        threads.into_iter().flat_map(panics).collect()
    });
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// `more` put after what `all` has.
pub(crate) fn join(all: &mut WorldContent, more: WorldContent) {
    // Taken apart, so that a table that is new to a world can't be left behind.
    let WorldContent {
        weenies,
        landblock_instances,
        encounters,
        cook_books,
        recipes,
        recipe_vital_requirements,
        events,
        house_portals,
        points_of_interest,
        quests,
        spells,
        treasure_death,
        grouped_treasure,
        loot_policies,
        treasure_gem_count,
        treasure_material_base,
        treasure_material_color,
        treasure_material_groups,
        treasure_wielded,
        versions,
        loot_pools,
        loot_mixes,
        loot_spells,
        loot_cantrips,
        loot_mutations,
        loot_heritages,
        rules,
        marks,
        era: _,
    } = more;
    all.weenies.extend(weenies);
    all.landblock_instances.extend(landblock_instances);
    all.encounters.extend(encounters);
    all.cook_books.extend(cook_books);
    all.recipes.extend(recipes);
    all.recipe_vital_requirements
        .extend(recipe_vital_requirements);
    all.events.extend(events);
    all.house_portals.extend(house_portals);
    all.points_of_interest.extend(points_of_interest);
    all.quests.extend(quests);
    all.spells.extend(spells);
    all.treasure_death.extend(treasure_death);
    all.grouped_treasure.extend(grouped_treasure);
    all.loot_policies.extend(loot_policies);
    all.treasure_gem_count.extend(treasure_gem_count);
    all.treasure_material_base.extend(treasure_material_base);
    all.treasure_material_color.extend(treasure_material_color);
    all.treasure_material_groups
        .extend(treasure_material_groups);
    all.treasure_wielded.extend(treasure_wielded);
    all.versions.extend(versions);
    all.loot_pools.extend(loot_pools);
    all.loot_mixes.extend(loot_mixes);
    all.loot_spells.extend(loot_spells);
    all.loot_cantrips.extend(loot_cantrips);
    all.loot_mutations.extend(loot_mutations);
    all.loot_heritages.extend(loot_heritages);
    all.marks.extend(marks);
    all.rules = rules.or(all.rules.take());
}
