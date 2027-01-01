//! How long it takes to name a world's things, to find what names one, and to look for what a
//! change makes wrong; and what is wrong with the world as it is.
//!
//! `cargo run --release -p lyceum-annals --example names -- <world.toml> <schema.json> <cache folder> <snapshots folder> <layer> [<item>|<enum>=<value>]...`

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use dereth_pack::lineage::LayerDef;
use lyceum_annals::typing::reads_alike;
use lyceum_annals::value::encode;
use lyceum_annals::words::Spot;
use lyceum_annals::{
    Annals, Checked, Draft, Fault, Hand, ItemId, Read, Refs, Schema, State, Val, View, Words, Wrong,
};
use rayon::prelude::*;

const USAGE: &str =
    "names <world.toml> <schema.json> <cache> <snapshots> <layer> [<item>|<enum>=<value>]...";

/// How many things a large change of the example's touches.
const MANY: usize = 5000;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut next = || args.next().ok_or(USAGE);
    let (world, schema) = (PathBuf::from(next()?), next()?);
    let (cache, snapshots) = (PathBuf::from(next()?), PathBuf::from(next()?));
    let layer = next()?;
    let schema = Schema::of_text(&std::fs::read_to_string(schema).map_err(|e| e.to_string())?)?;
    let lineage = lyceum_annals::repository::lineage(&world)?;
    let known = |l: &LayerDef| Ok(snapshots.join(&l.id));
    let t = Instant::now();
    let a = Annals::open(&lineage, schema, Some(&cache), &known)?;
    println!("open      {:>8.1} ms", ms(t));
    let at = a
        .layer(&layer)
        .ok_or_else(|| format!("no layer is called {layer}"))?;
    let t = Instant::now();
    let words = Words::of(&a);
    println!(
        "words     {:>8.1} ms  {} MB",
        ms(t),
        words.size() / 1_048_576
    );
    let t = Instant::now();
    let refs = Refs::of(&a);
    let [names, posts, bytes] = refs.sizes();
    println!(
        "refs      {:>8.1} ms  {names} names said {posts} times, {} MB",
        ms(t),
        bytes / 1_048_576
    );
    for (kind, k) in (0_u8..).zip(&a.schema.kinds) {
        let items = a.of_kind(kind);
        if items.len() < MANY {
            continue;
        }
        let t = Instant::now();
        let titles = words.titles(&a, items, at);
        println!(
            "titles    {:>8.1} ms  {} of {}",
            ms(t),
            titles.len(),
            k.name
        );
    }
    for item in args {
        match item.split_once('=') {
            Some((of, value)) => said_by(&a, &refs, at, of, value)?,
            None => asked(&a, &refs, &words, at, &item),
        }
    }
    typed(&a, &words, at);
    changed(&a, &refs, &words, at)?;
    survey(&a, &refs, &words, at);
    Ok(())
}

/// How long it takes to read every value of the world at layer `at` as a person does, and whether
/// each, typed as a person would, is itself again.
fn typed(a: &Annals, words: &Words, at: usize) {
    let every = |each: &(dyn Fn(ItemId, &State, u8, &str, Val<'_>) + Sync)| {
        for kind in (0..a.schema.kinds.len()).filter_map(|k| u8::try_from(k).ok()) {
            a.of_kind(kind).par_iter().for_each(|item| {
                let state = a.state(*item, at);
                for f in state.fields.iter().filter(|_| state.present) {
                    each(*item, &state, kind, a.name(f.name), a.value(f.value));
                }
            });
        }
    };
    let of = |state: &State, f: &str| Some(a.value(state.get(a.name_id(f)?)?.value));
    let (count, letters) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let t = Instant::now();
    every(&|_, state, kind, name, v| {
        let w = words.shown(a, Spot::whole(kind, name), v, &|f| of(state, f), at);
        count.fetch_add(1, Relaxed);
        letters.fetch_add(w.text.len(), Relaxed);
    });
    println!(
        "shown     {:>8.1} ms  {} values, {} letters",
        ms(t),
        count.load(Relaxed),
        letters.load(Relaxed)
    );
    let odd: Mutex<BTreeMap<String, (usize, String)>> = Mutex::new(BTreeMap::new());
    let t = Instant::now();
    every(&|item, state, kind, name, v| {
        let (spot, row) = (Spot::whole(kind, name), |f: &str| of(state, f));
        let text = words.plain(a, spot, v, &row);
        let again = words.typed(a, spot, &text, &row, at);
        let same = |again: &toml::Value| {
            let mut b = Vec::new();
            encode(again, &mut b);
            reads_alike(v, Val::read(&b))
        };
        if !matches!(&again, Ok(Some(b)) if same(b)) {
            let mut odd = odd.lock().unwrap_or_else(PoisonError::into_inner);
            let e = odd.entry(name.to_owned()).or_default();
            e.0 += 1;
            if e.0 == 1 {
                let text: String = text.chars().take(80).collect();
                e.1 = format!("{}: {text}: {again:?}", a.item_name(item));
            }
        }
    });
    let odd = odd.into_inner().unwrap_or_else(PoisonError::into_inner);
    let n: usize = odd.values().map(|o| o.0).sum();
    println!("typed     {:>8.1} ms  {n} aren't themselves again", ms(t));
    for (name, (n, one)) in &odd {
        println!("          {name} {n} times, as {one}");
    }
}

/// What names `item` at layer `at`, and what it names.
fn asked(a: &Annals, refs: &Refs, words: &Words, at: usize, item: &str) {
    let t = Instant::now();
    let uses = refs.uses_of(a, item, at);
    println!("uses      {:>8.3} ms  {item}: {}", ms(t), uses.len());
    for u in uses.iter().take(3) {
        println!(
            "          {} ({}) {:?}{}",
            a.item_name(u.item),
            words.title(a, u.item, at),
            refs.ways(a, u, item, at),
            if u.gives { ", gives it" } else { "" }
        );
    }
    let Some(i) = a.item(item) else { return };
    let t = Instant::now();
    let names = refs.names(a, words, i, at);
    println!("names     {:>8.3} ms  {}", ms(t), names.len());
    for n in names.iter().take(6) {
        let there = if n.there || !n.needed {
            ""
        } else {
            ", which isn't there"
        };
        println!("          {} {} ({}){there}", n.path, n.name, n.title);
    }
}

/// What says the value a person calls `value` of the enum `of` at layer `at`, by field.
fn said_by(a: &Annals, refs: &Refs, at: usize, of: &str, value: &str) -> Result<(), String> {
    let e = a.schema.meaning.named(of);
    let v = e.and_then(|e| e.value(value));
    let v = v.ok_or_else(|| format!("no {of} is called {value}"))?;
    let t = Instant::now();
    let uses = refs.saying(a, of, v, at);
    println!("saying    {:>8.3} ms  {of} {value}: {}", ms(t), uses.len());
    let mut by: BTreeMap<&str, usize> = BTreeMap::new();
    for u in &uses {
        *by.entry(a.name(u.field)).or_default() += 1;
    }
    println!("          {by:?}");
    Ok(())
}

/// How long it takes to look for what a change makes wrong: of the class that is named most, and
/// of many.
fn changed(a: &Annals, refs: &Refs, words: &Words, at: usize) -> Result<(), String> {
    let kind = a.schema.kind("weenie").ok_or("no weenies")?;
    let there = |i: &&ItemId| refs.there(**i).has(at);
    let all: Vec<ItemId> = a.of_kind(kind).iter().filter(there).copied().collect();
    let many = &all[..all.len().min(MANY)];
    let one = many.iter().max_by_key(|i| refs.uses(a, **i, at).len());
    let one = one.map_or(&[][..], std::slice::from_ref);
    let edits: [(&str, Option<(&str, toml::Value)>); 3] = [
        ("skill", Some(("int.WeaponSkill", 1.into()))),
        (
            "things",
            Some(("create_list", toml::Value::Array(Vec::new()))),
        ),
        ("gone", None),
    ];
    for (items, (what, edit)) in [one, many]
        .iter()
        .flat_map(|i| edits.iter().map(move |e| (i, e)))
    {
        let mut draft = Draft::default();
        for i in *items {
            match edit {
                Some((f, v)) => {
                    let set = [(*f, Some(v.clone()))];
                    draft.set(a, *i, at, &set, Hand::default())?;
                }
                None => draft.remove(a, *i, at, Hand::default())?,
            }
        }
        let view = View {
            annals: a,
            draft: &draft,
        };
        let touched = draft.items();
        let t = Instant::now();
        let (refs, words) = (refs.with(&view), words.with(&view));
        let with = ms(t);
        let t = Instant::now();
        let Checked { new, mended } = refs.check(&view, &words, &touched);
        println!(
            "check     {:>8.3} ms  {what} of {}: {} wrong, {} mended; read again in {with:.3} ms",
            ms(t),
            touched.len(),
            new.len(),
            mended.len()
        );
        for f in new.iter().take(2) {
            println!("          {}", said(&view, &refs, &words, f));
        }
    }
    Ok(())
}

fn said<R: Read>(read: &R, refs: &Refs, words: &Words, f: &Fault) -> String {
    let id = |at: u16| {
        let l = read.annals().layers.get(usize::from(at));
        l.map_or("", |l| l.id.as_str())
    };
    let runs = f.months.runs();
    let runs: Vec<String> = runs.map(|r| format!("{}..{}", id(r.0), id(r.1))).collect();
    let at = f.months.first().unwrap_or(0);
    format!(
        "{} ({}): {} [{}]",
        read.item_name(f.item),
        words.title(read, f.item, usize::from(at)),
        f.say(read, refs, words),
        runs.join(" ")
    )
}

/// What is wrong with the world as it is, by what it is, at the months a known world stands at and
/// those about `at`.
fn survey(a: &Annals, refs: &Refs, words: &Words, at: usize) {
    let kinds = (0..a.schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
    let all: Vec<ItemId> = kinds.flat_map(|k| a.of_kind(k)).copied().collect();
    let t = Instant::now();
    let faults: Vec<Fault> = all
        .par_iter()
        .with_min_len(64)
        .flat_map_iter(|i| refs.faults(a, words, *i))
        .collect();
    println!(
        "faults    {:>8.1} ms  of {} things: {}",
        ms(t),
        all.len(),
        faults.len()
    );
    let mut by: BTreeMap<String, Vec<&Fault>> = BTreeMap::new();
    for f in &faults {
        let what = match &f.wrong {
            Wrong::NotThere { name, .. } => {
                format!("no such {}", name.split(' ').next().unwrap_or(""))
            }
            Wrong::NotInGame { of, value } => {
                let word = a.schema.meaning.named(of).map(|e| e.word(*value));
                format!("{of} {} not in the game", word.unwrap_or_default())
            }
            Wrong::Apart { .. } => "apart".to_owned(),
            Wrong::Misnamed { .. } => "misnamed".to_owned(),
            Wrong::Twice { .. } => "twice".to_owned(),
            Wrong::NotInFiles { .. } => "not in the files".to_owned(),
            Wrong::Ungiven => "ungiven".to_owned(),
            Wrong::NoModel => "no model".to_owned(),
            Wrong::Unfinished { need } => format!("lacks {need}"),
        };
        let kind = &a.schema.kinds[usize::from(a.kind_of(f.item))].name;
        let field = f.field.map_or("", |n| a.name(n));
        by.entry(format!("{kind} {field}: {what}"))
            .or_default()
            .push(f);
    }
    let last = a.layers.len() - 1;
    let known = (0..=last).filter(|l| a.layers[*l].checkpoint);
    let mut shown: Vec<usize> = known.chain([0, at.saturating_sub(1), at, last]).collect();
    shown.sort_unstable();
    shown.dedup();
    let head: Vec<&str> = shown
        .iter()
        .map(|l| a.layers[*l].id.get(..7).unwrap_or(&a.layers[*l].id))
        .collect();
    println!("{:>72}  ever  {}", "", head.join("  "));
    for (what, all) in by {
        let of = |l: &usize| all.iter().filter(|f| f.months.has(*l)).count();
        let of: Vec<String> = shown.iter().map(|l| format!("{:>7}", of(l))).collect();
        println!("{what:>72} {:>5}  {}", all.len(), of.join("  "));
    }
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}
