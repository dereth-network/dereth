//! A month written whole is the month: every thing of it as the draft over the world shows it,
//! once.

use std::collections::BTreeMap;
use std::path::Path;

use dereth_pack::fold::Snapshot;
use dereth_pack::provenance::Provenance;
use dereth_pack::records::{self, Kinds};
use dereth_pack::Loc;
use lyceum_annals::{whole, Draft, Schema, View};

use super::drafts::{edit, names, open, shown, Shown};
use crate::scratch::Scratch;
use crate::toy::{self, Chance};

/// The things whose rows are in the folders of `dir`; a thing that is there twice is refused.
fn read(schema: &Schema, dir: &Path) -> BTreeMap<String, BTreeMap<String, String>> {
    let (mut all, mut kinds) = (Snapshot::new(), Kinds::new());
    let mut count = 0;
    for kind in std::fs::read_dir(dir).unwrap() {
        for file in std::fs::read_dir(kind.unwrap().path()).unwrap() {
            let path = file.unwrap().path();
            let rows: toml::Table = std::fs::read_to_string(&path).unwrap().parse().unwrap();
            for (kind, rows) in &rows {
                for row in rows.as_array().unwrap() {
                    let (row, at) = (row.as_table().unwrap(), Loc::new(&path, 0));
                    let by = Provenance::AUTHORED;
                    records::snapshot_row(schema, kind, row, &at, &by, &mut all, &mut kinds)
                        .unwrap();
                    count += 1;
                }
            }
        }
    }
    let all: BTreeMap<_, _> = all
        .iter()
        .map(|e| {
            let fields = e.fields.iter();
            let fields = fields.map(|(n, f)| (n.to_string(), f.value.to_string()));
            (e.item.name.clone(), fields.collect())
        })
        .collect();
    assert_eq!(all.len(), count, "each thing once");
    all
}

#[test]
fn a_month_written_whole_has_everything_as_it_is_then_with_what_a_person_changed() {
    let mut changed = 0;
    for seed in 1..=120 {
        let s = Scratch::new("whole");
        toy::world_of(seed, 6, &s, false);
        let a = open(&s);
        let mut c = Chance::new(seed ^ 0x5A5A);
        let (mut d, mut tried) = (Draft::default(), BTreeMap::new());
        for _ in 0..c.below(9) {
            edit(&mut c, &a, &mut d, &mut tried);
        }
        let view = View {
            annals: &a,
            draft: &d,
        };
        let at = c.below(a.layers.len());
        let there = |read: &dyn Fn(&str) -> Shown| -> BTreeMap<String, BTreeMap<String, String>> {
            let all = names()
                .into_iter()
                .filter_map(|n| Some((n.clone(), read(&n)?)));
            all.map(|(n, f)| (n, f.into_iter().map(|(n, v)| (n, v.0)).collect()))
                .collect()
        };
        let want = there(&|n| shown(&view, view.item(n), at));
        changed += usize::from(want != there(&|n| shown(&a, a.item(n), at)));

        let dir = s.path().join("whole");
        let count = whole::write(&view, at, &dir).unwrap();
        let written = read(&a.schema, &dir);
        assert_eq!(count, want.len(), "seed {seed}");
        assert_eq!(written, want, "seed {seed} at {at}");
        if count > 0 {
            // Never mixed with what is there already.
            let why = whole::write(&view, at, &dir).unwrap_err();
            assert!(why.contains("something in it"), "{why}");
        }
    }
    assert!(changed > 40, "{changed} of the worlds were changed");
}
