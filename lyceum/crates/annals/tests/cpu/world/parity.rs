//! Worlds made by chance, folded by `dereth_pack::fold` and by the annals.

use std::collections::BTreeMap;

use dereth_pack::fold::{self, Input, Origin, Snapshot};
use dereth_pack::lineage::{LayerDef, Lineage};
use dereth_pack::provenance::Provenance;
use dereth_pack::records::{self, Kinds};
use lyceum_annals::{Annals, Read, Schema, State};

use crate::scratch::Scratch;
use crate::toy;

/// An item's fields by name: each its value, the layer that set it, and where the row is written
/// (`None`: in a known world).
type Fields = BTreeMap<String, (String, usize, Option<String>)>;

/// The world after each layer, and what each layer's fold found, as text.
type Said = (Vec<BTreeMap<String, Fields>>, Vec<(usize, String)>);

/// A folder's rows, read as the pack format reads them.
fn read(schema: &Schema, dir: &std::path::Path, pack: &str) -> records::PackFile {
    let path = dir.join("rows.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let (file, problems) =
        records::read_pack_file_from(schema, pack, &path, &text, &Provenance::AUTHORED);
    assert!(problems.is_empty(), "{problems:?}");
    file
}

/// A folder's rows as a known world.
fn known(schema: &Schema, dir: &std::path::Path) -> Snapshot<toml::Value> {
    let path = dir.join("rows.toml");
    let table: toml::Table = std::fs::read_to_string(&path).unwrap().parse().unwrap();
    let (mut snapshot, mut kinds) = (Snapshot::new(), Kinds::new());
    for (kind, rows) in &table {
        for row in rows.as_array().unwrap() {
            records::snapshot_row(
                schema,
                kind,
                row.as_table().unwrap(),
                &dereth_pack::Loc::new(&path, 0),
                &Provenance::AUTHORED,
                &mut snapshot,
                &mut kinds,
            )
            .unwrap();
        }
    }
    snapshot
}

/// The world folded whole, the base's first pack the known world it starts from, as the server
/// folds a repository.
fn whole(schema: &Schema, s: &Scratch, lineage: &Lineage) -> Said {
    let inputs = lineage.layers.iter().enumerate().map(|(n, l)| {
        let (mut rows, mut removals) = (Vec::new(), Vec::new());
        for dir in l.packs.iter().skip(usize::from(n == 0)) {
            let f = read(schema, dir, dir.file_name().unwrap().to_str().unwrap());
            rows.extend(f.rows);
            removals.extend(f.removals);
        }
        let merge = fold::merge_layer(&rows, &removals, &l.overrides);
        if n == 0 {
            return Input::checkpoint(&l.id, known(schema, &l.packs[0]), Vec::new(), merge);
        }
        if !l.is_checkpoint() {
            return Input::delta(&l.id, merge);
        }
        let snapshot = known(schema, &s.path().join("known").join(&l.id));
        Input::checkpoint(&l.id, snapshot, l.drift.clone(), merge)
    });
    let mut worlds = Vec::new();
    let folded = fold::fold_each(inputs, |_, w| {
        worlds.push(
            w.iter()
                .map(|e| {
                    let fields = e
                        .fields
                        .iter()
                        .map(|(n, f)| {
                            let at = match &f.origin {
                                Origin::Pack(r) => Some(r.at.to_string()),
                                Origin::Snapshot => None,
                            };
                            (n.to_string(), (f.value.to_string(), f.layer, at))
                        })
                        .collect();
                    (e.item.name.clone(), fields)
                })
                .collect(),
        );
    });
    let mut found: Vec<(usize, String)> = folded
        .layers
        .iter()
        .enumerate()
        .flat_map(|(n, l)| l.findings.iter().map(move |f| (n, f.to_string())))
        .collect();
    found.sort();
    (worlds, found)
}

/// The world as the annals have it.
fn one_by_one(a: &Annals) -> Said {
    let mut state = State::default();
    let items: Vec<_> = (0..a.schema.kinds.len())
        .flat_map(|k| a.of_kind(u8::try_from(k).unwrap()).to_vec())
        .collect();
    let worlds = (0..a.layers.len())
        .map(|n| {
            let mut world = BTreeMap::new();
            for i in &items {
                a.fold_item(*i, n, &mut state, &mut |_| {});
                if !state.present {
                    assert!(state.fields.is_empty());
                    continue;
                }
                let fields = state
                    .fields
                    .iter()
                    .map(|f| {
                        (
                            a.name(f.name).to_owned(),
                            (
                                a.value(f.value).to_toml().to_string(),
                                usize::from(f.layer),
                                (!a.is_known(f.row)).then(|| a.place_of(f.row).to_string()),
                            ),
                        )
                    })
                    .collect();
                world.insert(a.item_name(*i).to_owned(), fields);
            }
            world
        })
        .collect();
    let mut found: Vec<(usize, String)> = a
        .check(a.layers.len() - 1)
        .into_iter()
        .map(|(n, f)| (usize::from(n), f.to_string()))
        .collect();
    found.sort();
    (worlds, found)
}

/// The world of `seed` folded both ways, alike; what the folds found.
fn alike(seed: u64) -> Vec<(usize, String)> {
    let s = Scratch::new("parity");
    toy::world(seed, 9, &s);
    let schema = Schema::of_text(toy::SCHEMA).unwrap();
    let lineage = lyceum_annals::repository::lineage(&s.path().join("world.toml")).unwrap();
    let known = |l: &LayerDef| Ok(s.path().join("known").join(&l.id));
    let a = Annals::open(&lineage, schema.clone(), None, &known).unwrap();
    assert!(a.problems.is_empty(), "seed {seed}: {:?}", a.problems);
    let (want, wanted) = whole(&schema, &s, &lineage);
    let (got, found) = one_by_one(&a);
    for (n, (w, g)) in want.iter().zip(&got).enumerate() {
        assert_eq!(w, g, "seed {seed}, layer {n}");
    }
    assert_eq!(wanted, found, "seed {seed}");
    found
}

/// Behaviour: edit-content.months.a-month-reads-as-the-world-is-built
#[test]
fn the_annals_say_of_any_world_what_its_fold_says() {
    const THREADS: u64 = 8;
    let found: Vec<(usize, String)> = std::thread::scope(|s| {
        let runs: Vec<_> = (0..THREADS)
            .map(|t| {
                s.spawn(move || {
                    (0..40)
                        .flat_map(|n| alike(1 + t + n * THREADS))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    // Every kind of finding came up often, so the worlds do try them all.
    for (sort, said) in [
        ("a conflict", "; pack-"),
        ("an item set twice", "twice"),
        ("a stale removal", "remove: "),
        ("drift", "drift: "),
        ("a stale acknowledgement", "does not drift"),
        ("a change of nothing", "changes nothing"),
        ("a shadowed edit", "is changed again"),
    ] {
        let n = found.iter().filter(|(_, f)| f.contains(said)).count();
        assert!(n > 50, "{sort} came up only {n} times");
    }
}
