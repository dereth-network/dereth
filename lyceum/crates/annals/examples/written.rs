//! A piece of work put in a world's files and read back: whether every month then says of every
//! thing just what the editor showed before the files were written.
//!
//! It writes into the world it is given: give it a copy.
//!
//! `cargo run --release -p lyceum-annals --example written -- <world.toml> <schema.json> <cache folder> <snapshots folder> <work.toml>`

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Instant;

use dereth_pack::lineage::LayerDef;
use lyceum_annals::{Annals, ItemId, Lacks, Read, Schema, Timeline, Work};
use rayon::prelude::*;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [world, schema, cache, snapshots, work] = &args[..] else {
        return Err("written <world.toml> <schema.json> <cache> <snapshots> <work>".into());
    };
    let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
    let schema = Schema::of_text(&read(schema)?)?;
    let known = |l: &LayerDef| {
        let p = Path::new(snapshots).join(&l.id);
        p.is_dir()
            .then_some(p)
            .ok_or_else(|| Lacks::missing("its rows aren't at hand"))
    };
    let open = || {
        let t = Instant::now();
        let lineage = lyceum_annals::repository::lineage(Path::new(world))?;
        let a = Annals::open(&lineage, schema.clone(), Some(Path::new(cache)), &known)?;
        println!(
            "{:>9.1} ms  opened: {} layers, {} read afresh, {} problems",
            ms(t),
            a.layers.len(),
            a.opening.compiled,
            a.problems.len()
        );
        Ok::<_, String>(a)
    };
    let was = open()?;
    let t = Instant::now();
    let (work, moved) = Work::read(&was, &read(work)?)?;
    println!("{:>9.1} ms  the work's {} acts", ms(t), work.acts().len());
    for m in &moved {
        println!("              moved: {m:?}");
    }
    for n in 0..work.acts().len() {
        if let Some(why) = work.refused(n) {
            println!("              act {} refused: {why}", n + 1);
        }
    }
    let view = work.over(&was);
    let t = Instant::now();
    let files = view.files()?;
    println!("{:>9.1} ms  {} files made", ms(t), files.len());
    let t = Instant::now();
    lyceum_annals::save::write(&files)?;
    println!("{:>9.1} ms  written", ms(t));

    let now = open()?;
    let last = was.layers.len() - 1;
    let names = |r: &dyn Fn() -> Vec<String>| r().into_iter().collect::<BTreeSet<_>>();
    let all = |a: &Annals| -> Vec<ItemId> {
        (0..u8::try_from(a.schema.kinds.len()).unwrap_or(0))
            .flat_map(|k| a.of_kind(k).to_vec())
            .collect()
    };
    let changed: BTreeSet<ItemId> = work.draft().items().into_iter().collect();
    let shown: BTreeSet<String> = names(&|| {
        let made = work.draft().items();
        let mut all: Vec<ItemId> = all(&was);
        all.extend(made);
        all.iter().map(|i| view.item_name(*i).to_owned()).collect()
    });
    let filed: BTreeSet<String> = names(&|| {
        all(&now)
            .iter()
            .map(|i| now.item_name(*i).to_owned())
            .collect()
    });
    let t = Instant::now();
    let both: Vec<&String> = shown.union(&filed).collect();
    let other: Vec<String> = both
        .par_iter()
        .filter_map(|name| {
            let a = view.item(name).map(|i| life(&view, i, last));
            let b = now.item(name).map(|i| life(&now, i, last));
            let empty = |l: &Option<Vec<String>>| l.as_ref().is_none_or(Vec::is_empty);
            if a == b || (empty(&a) && empty(&b)) {
                return None;
            }
            let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
            let at = a.iter().zip(&b).position(|(x, y)| x != y);
            let at = at.unwrap_or(a.len().min(b.len()));
            let none = String::new();
            Some(format!(
                "{name}{}\n    shown: {}\n    filed: {}",
                if view.item(name).is_some_and(|i| changed.contains(&i)) {
                    " (changed)"
                } else {
                    ""
                },
                a.get(at).unwrap_or(&none),
                b.get(at).unwrap_or(&none)
            ))
        })
        .collect();
    println!(
        "{:>9.1} ms  {} things set beside each other at all {} months, {} of them changed: {} differ",
        ms(t),
        both.len(),
        last + 1,
        changed.len(),
        other.len()
    );
    for o in other.iter().take(20) {
        println!("  {o}");
    }
    if other.is_empty() {
        Ok(())
    } else {
        Err("the files don't say what was shown".into())
    }
}

/// All a world ever says of `item`: each month in which it, or a field of it, changes, in words.
fn life(read: &impl Read, item: ItemId, last: usize) -> Vec<String> {
    let line = Timeline::of(read, item, last);
    let mut out = Vec::new();
    let mut there = false;
    for at in 0..=last {
        let is = line.present_at(at);
        if is != there {
            out.push(format!("{at}: {}", if is { "there" } else { "gone" }));
            there = is;
        }
        let mut fields: Vec<String> = line
            .changed(at)
            .into_iter()
            .filter(|(n, ..)| read.name(*n) != "last_modified")
            .map(|(n, _, now)| {
                let v = now.map_or_else(|| "-".to_owned(), |v| read.value(v).to_toml().to_string());
                format!("{at}: {} = {v}", read.name(n))
            })
            .collect();
        fields.sort();
        out.extend(fields);
    }
    out
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}
