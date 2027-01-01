//! A month made again from a piece of work, and set beside the month as its files have it: what the
//! work's acts do, how long it all takes, and how much of the month it makes.
//!
//! `cargo run --release -p lyceum-annals --example redo -- <world.toml> <schema.json> <cache folder> <snapshots folder> <layer> <work.toml>`

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use dereth_pack::lineage::{LayerDef, Lineage};
use lyceum_annals::{Annals, Change, ItemId, Lacks, Read, Schema, Work};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [world, schema, cache, snapshots, layer, work] = &args[..] else {
        return Err("redo <world.toml> <schema.json> <cache> <snapshots> <layer> <work>".into());
    };
    let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
    let schema = Schema::of_text(&read(schema)?)?;
    let lineage = lyceum_annals::repository::lineage(Path::new(world))?;
    let known = |l: &LayerDef| {
        let p = Path::new(snapshots).join(&l.id);
        p.is_dir()
            .then_some(p)
            .ok_or_else(|| Lacks::missing("its rows aren't at hand"))
    };
    let open = |l: &Lineage, cache| Annals::open(l, schema.clone(), cache, &known);
    let files = open(&lineage, Some(Path::new(cache)))?;
    let at = files.layer(layer).ok_or("no layer is called that")?;
    // The same world, its month's packs all one empty one.
    let mut before = lineage.clone();
    let empty = std::env::temp_dir().join(format!("lyceum-redo-{}", std::process::id()));
    let pack = empty.join("redo");
    std::fs::create_dir_all(&pack).map_err(|e| e.to_string())?;
    before.layers[at].packs = vec![pack];
    before.layers[at].id = format!("{layer}-redone");
    let blank = open(&before, Some(Path::new(cache)));
    let _ = std::fs::remove_dir_all(&empty);
    let blank = blank?;

    let own = format!("\"{}\"", files.layers[at].id);
    let text = read(work)?.replace(&own, &format!("\"{}\"", before.layers[at].id));
    let change = Change::read(text.as_bytes())?;
    let t = Instant::now();
    let (done, _) = Work::of(&blank, &change.work)?;
    println!("{:.1} ms for all of the work", ms(t));
    for (n, act) in done.acts().enumerate() {
        let refused = done.refused(n).map(|e| format!("  REFUSED: {e}"));
        println!(
            "  {:>5} things  {}{}",
            done.items_of(n).len(),
            act.title,
            refused.unwrap_or_default()
        );
    }
    beside(&files, &blank, &done, at);
    Ok(())
}

/// The fields of `item` at layer `at`, when it is there; but for when a row was written, and when
/// a skill was last used, which is no part of what a thing is.
fn shown(read: &impl Read, item: Option<ItemId>, at: usize) -> Option<BTreeMap<String, String>> {
    let s = read.state(item?, at);
    s.present.then(|| {
        s.fields
            .iter()
            .map(|f| (read.name(f.name), f.value))
            .filter(|(n, _)| *n != "last_modified")
            .map(|(n, v)| {
                let mut v = read.value(v).to_toml();
                if let Some(t) = v.as_table_mut() {
                    t.remove("last_used_time");
                }
                (n.to_owned(), v.to_string())
            })
            .collect()
    })
}

/// The month the work makes of the world before it (`blank`), beside the one its files hold.
fn beside(files: &Annals, blank: &Annals, done: &Work, at: usize) {
    let view = done.over(blank);
    let theirs: BTreeSet<&str> = (0..u8::try_from(files.schema.kinds.len()).unwrap_or(0))
        .flat_map(|k| files.of_kind(k))
        .filter(|i| {
            let mut rows = files.rows_of(**i).iter();
            rows.any(|r| usize::from(r.layer) == at)
        })
        .map(|i| files.item_name(*i))
        .collect();
    let mine: Vec<String> = done
        .draft()
        .items()
        .iter()
        .map(|i| view.item_name(*i).to_owned())
        .collect();
    let names: BTreeSet<&str> = theirs
        .iter()
        .copied()
        .chain(mine.iter().map(String::as_str))
        .collect();
    let [mut whole, mut part, mut none, mut extra] = [0_usize; 4];
    // How often each difference is there, and one of them.
    let mut count: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut say = |what: String, one: String| {
        count.entry(what).or_insert((0, one)).0 += 1;
    };
    for name in &names {
        let kind = name.split(' ').next().unwrap_or_default();
        let was = shown(blank, blank.item(name), at);
        let want = shown(files, files.item(name), at);
        let made = shown(&view, view.item(name), at);
        if want == made {
            whole += usize::from(want != was);
        } else if want == was {
            extra += 1;
            say(
                format!("{kind}: only the work changes it"),
                (*name).to_owned(),
            );
        } else if made == was {
            none += 1;
            say(
                format!("{kind}: only the files change it"),
                (*name).to_owned(),
            );
        } else if let (Some(want), Some(made)) = (want, made) {
            part += 1;
            let all: BTreeSet<&String> = want.keys().chain(made.keys()).collect();
            for f in all.into_iter().filter(|f| want.get(*f) != made.get(*f)) {
                let short = |v: Option<&String>| {
                    let v = v.map_or("nothing", String::as_str);
                    v.chars().take(70).collect::<String>()
                };
                let (w, m) = (short(want.get(f)), short(made.get(f)));
                say(
                    format!("{kind}: another {f}"),
                    format!("{name}: {w}, not {m}"),
                );
            }
        } else {
            part += 1;
            say(format!("{kind}: there in one only"), (*name).to_owned());
        }
    }
    println!(
        "the files say something of {} things: {whole} come out the same, {part} in part, {none} not at all; the work alone changes {extra} more",
        theirs.len()
    );
    let mut all: Vec<_> = count.into_iter().collect();
    all.sort_by_key(|(_, n)| std::cmp::Reverse(n.0));
    for (what, (n, one)) in all.into_iter().take(40) {
        println!("  {n:>5}  {what:40}  {one}");
    }
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}
