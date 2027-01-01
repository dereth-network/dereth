//! How long the annals of a world take to open, to look at and to ask.
//!
//! `cargo run --release -p lyceum-annals --example speeds -- <world.toml> <schema.json> <cache folder> [<snapshots folder> [<layer> <question>]...]`

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use dereth_pack::lineage::LayerDef;
use lyceum_annals::{Annals, Ask, Atlas, Draft, Lacks, Read, Schema, State, Val, View, When};

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1).map(PathBuf::from);
    let usage = "speeds <world.toml> <schema.json> <cache folder> [<snapshots folder> [<layer> <question>]...]";
    let world = args.next().ok_or(usage)?;
    let schema = args.next().ok_or(usage)?;
    let cache = args.next().ok_or(usage)?;
    let snapshots = args.next();
    let t = Instant::now();
    let schema = Schema::of_text(&std::fs::read_to_string(schema).map_err(|e| e.to_string())?)?;
    let lineage = lyceum_annals::repository::lineage(&world)?;
    println!("lineage   {:>8.1} ms", ms(t));
    let snapshot = |l: &LayerDef| {
        snapshots
            .as_ref()
            .map(|s| s.join(&l.id))
            .filter(|p| p.is_dir())
            .ok_or_else(|| Lacks::missing("its rows aren't at hand"))
    };
    let t = Instant::now();
    let a = Annals::open(&lineage, schema, Some(&cache), &snapshot)?;
    let [rows, fields, values, bytes] = a.sizes();
    println!(
        "open      {:>8.1} ms  read {} ms ({} layers afresh), link {} ms",
        ms(t),
        a.opening.read_ms,
        a.opening.compiled,
        a.opening.link_ms
    );
    println!(
        "          {} layers, {} items, {rows} rows, {fields} fields, {values} values, {} MB; {} problems; stopped {:?}",
        a.layers.len(),
        a.len(),
        bytes / 1_048_576,
        a.problems.len(),
        a.stopped
    );
    for p in a.problems.iter().take(5) {
        println!("          {p}");
    }
    let kinds: Vec<u8> = (0..u8::try_from(a.schema.kinds.len()).unwrap_or(0)).collect();
    let last = a.layers.len() - 1;
    for at in [0, last / 3, last] {
        let t = Instant::now();
        let n: usize = kinds
            .iter()
            .map(|k| a.at(a.of_kind(*k), at, |_, s| Some(s.fields.len())).len())
            .sum();
        println!(
            "world at  {:>8.1} ms  {}: {n} items",
            ms(t),
            a.layers[at].id
        );
    }
    let draft = Draft::default();
    let view = View {
        annals: &a,
        draft: &draft,
    };
    for at in [0, last / 3, last] {
        let t = Instant::now();
        let atlas = Atlas::of(&view, at, &BTreeMap::new());
        let names = atlas.sites().iter().take(12).map(|s| s.name.as_str());
        println!(
            "places at {:>8.1} ms  {}: {}: {}",
            ms(t),
            a.layers[at].id,
            atlas.sites().len(),
            names.collect::<Vec<_>>().join(", ")
        );
    }
    let (Some(weenie), Some(name)) = (a.schema.kind("weenie"), a.name_id("string.Name")) else {
        return Ok(());
    };
    for at in [0, last] {
        let t = Instant::now();
        let mut list = a.at(a.of_kind(weenie), at, |i, s| {
            Some((i, s.get(name).map(|f| f.value)))
        });
        let folded = ms(t);
        let t = Instant::now();
        list.sort_by(|x, y| {
            let text =
                |v: &Option<lyceum_annals::ValueId>| v.map_or(Val::Bool(false), |v| a.value(v));
            text(&x.1).order(text(&y.1))
        });
        println!(
            "names at  {folded:>8.1} ms  {}: {} weenies; sorted in {:.1} ms",
            a.layers[at].id,
            list.len(),
            ms(t)
        );
    }
    let mut state = State::default();
    for item in ["weenie 509", "weenie 1", "weenie 273"] {
        let Some(i) = a.item(item) else { continue };
        let mut events = 0;
        let t = Instant::now();
        for _ in 0..1000 {
            events = 0;
            a.fold_item(i, last, &mut state, &mut |_| events += 1);
        }
        println!(
            "one item  {:>8.2} us  {item}: {} rows, {events} events, {} fields",
            ms(t),
            a.rows_of(i).len(),
            state.fields.len()
        );
    }
    let text = |p: PathBuf| p.to_string_lossy().into_owned();
    while let (Some(layer), Some(question)) = (args.next().map(text), args.next().map(text)) {
        asked(&a, &layer, &question)?;
    }
    Ok(())
}

/// What the world answers `question` at `layer`, and how long it takes to.
fn asked(a: &Annals, layer: &str, question: &str) -> Result<(), String> {
    let at = a
        .layer(layer)
        .ok_or_else(|| format!("no layer is called {layer}"))?;
    let draft = Draft::default();
    let view = View {
        annals: a,
        draft: &draft,
    };
    let ask = Ask::read(question, &a.schema)?;
    let t = Instant::now();
    let found = ask.find(&view, at);
    println!(
        "asked     {:>8.1} ms  {layer}: {question}: {}",
        ms(t),
        found.len()
    );
    let t = Instant::now();
    let all = ask.look(&view, at);
    let mut when: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, seen) in &all {
        *when
            .entry(When::of(*seen).map_or("never", When::word))
            .or_default() += 1;
    }
    println!("          {:>8.1} ms  {when:?}", ms(t));
    for i in found.iter().take(3) {
        let name = a.words().title(a, *i, at);
        println!("          {}: {name}", a.item_name(*i));
    }
    Ok(())
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}
