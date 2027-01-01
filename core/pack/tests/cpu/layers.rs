//! Behaviour: none (tooling: the pack format's patch layers, their fold and its checks)
//! A world's lineage of patch layers read, its layers merged field by field and folded, its
//! checkpoints' change computed from their snapshots and their drift acknowledged, and rows read
//! from TOML tables, in the test's own dialect.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_pack::conflict::{Item, Override, Scope};
use dereth_pack::fold::{
    fold, merge_layer, resolve, Finding, Folded, Input, Merge, Origin, Removal, Row, Severity,
    Snapshot,
};
use dereth_pack::lineage::{Ack, Lineage, MigrateTo, Take};
use dereth_pack::pack::PackHeader;
use dereth_pack::provenance::{Provenance, Source};
use dereth_pack::records::{read_pack_file, read_pack_file_from, snapshot_row, tables, RowKinds};
use dereth_pack::store::{MemoryStore, SourceStore};
use dereth_pack::{Dialect, Error, Loc, World};

use super::{Toy, ToyEra, ToyKind};

fn at(file: &str, line: usize) -> Loc {
    Loc::new(Path::new(file), line)
}

fn class(n: u32) -> Item {
    Item::new(format!("class {n}"))
}

/// A row of `pack` setting `fields` of class `n`.
fn row(n: u32, pack: &str, line: usize, fields: &[(&str, &str)]) -> Row<String> {
    let mut r = Row::new(
        class(n),
        pack,
        &at(&format!("{pack}/rows.toml"), line),
        Provenance::AUTHORED,
    );
    for (k, v) in fields {
        r = r.set(k, (*v).to_owned());
    }
    r
}

fn removal(n: u32, pack: &str, line: usize) -> Removal {
    Removal {
        item: format!("class {n}"),
        pack: pack.to_owned(),
        at: at(&format!("{pack}/rows.toml"), line),
    }
}

fn merged(rows: &[Row<String>], removals: &[Removal]) -> Merge<String> {
    merge_layer(rows, removals, &[])
}

/// A snapshot of classes and their fields, converted from `source` at `revision`.
fn snapshot(revision: &str, items: &[(u32, &[(&str, &str)])]) -> Snapshot<String> {
    let prov: Provenance = toml::from_str::<Holder>(&format!(
        "prov = {{ from = \"source\", source = \"toy-world\", revision = \"{revision}\" }}"
    ))
    .unwrap()
    .prov;
    let mut s = Snapshot::new();
    for (n, fields) in items {
        s.push(
            class(*n),
            &prov,
            fields
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned())),
        )
        .expect("each class once");
    }
    s
}

#[derive(serde::Deserialize)]
struct Holder {
    prov: Provenance,
}

fn ack(n: u32, field: Option<&str>, take: Take) -> Ack {
    Ack {
        item: format!("class {n}"),
        field: field.map(str::to_owned),
        layer: None,
        pack: None,
        take,
        note: None,
        at: at("drift.toml", 1),
    }
}

fn value<'a>(f: &'a Folded<String>, n: u32, field: &str) -> Option<&'a str> {
    f.world
        .get(&format!("class {n}"))
        .and_then(|e| e.fields.get(field))
        .map(|f| f.value.as_str())
}

fn names(f: &Folded<String>) -> Vec<String> {
    f.world.iter().map(|e| e.item.name.clone()).collect()
}

/// The test's lineage: a base pinned to a snapshot with a correction of its own, a delta, and a
/// checkpoint whose snapshot changed some fields since the base's and agrees on others.
fn lineage(acks: Vec<Ack>) -> Vec<Input<String>> {
    let launch = snapshot(
        "r1",
        &[
            (1, &[("name", "stone"), ("use", "old"), ("radius", "2")]),
            (2, &[("name", "cow")]),
            (3, &[("name", "bowl")]),
        ],
    );
    let fixes = merged(&[row(1, "fixes", 1, &[("use", "fixed")])], &[]);
    let patch = merged(
        &[
            row(2, "herd", 1, &[("name", "bull")]),
            row(4, "herd", 5, &[("name", "arrow")]),
            row(1, "herd", 9, &[("radius", "9")]),
        ],
        &[removal(3, "herd", 12)],
    );
    let later = snapshot(
        "r2",
        &[
            (1, &[("name", "stone"), ("use", "old"), ("radius", "3")]),
            (2, &[("name", "cow")]),
            (5, &[("name", "pumpkin")]),
        ],
    );
    vec![
        Input::checkpoint("base", launch, Vec::new(), fixes),
        Input::delta("1999-12-herd", patch),
        Input::checkpoint("2005-02-later", later, acks, merged(&[], &[])),
    ]
}

#[test]
fn a_lineage_folds_each_layer_on_the_one_before_and_a_checkpoint_takes_only_what_its_source_changed(
) {
    let acks = vec![
        ack(1, Some("use"), Take::Keep),
        ack(2, Some("name"), Take::Snapshot),
        ack(4, None, Take::Keep),
    ];
    let f = fold(lineage(acks.clone()));
    assert!(f.is_clean(), "{:?}", f.errors().collect::<Vec<_>>());
    // The base's correction flows past the checkpoint, whose snapshots agree on the field.
    assert_eq!(value(&f, 1, "use"), Some("fixed"));
    // Where the checkpoint's source changed a field, its value takes it.
    assert_eq!(value(&f, 1, "radius"), Some("3"));
    // A drift given to the snapshot takes the snapshot's value.
    assert_eq!(value(&f, 2, "name"), Some("cow"));
    // An item the snapshot makes new comes after the rest; one removed below stays removed.
    assert_eq!(names(&f), ["class 1", "class 2", "class 4", "class 5"]);

    // Each field keeps where it came from.
    let one = f.world.get("class 1").unwrap();
    let radius = &one.fields["radius"];
    assert_eq!((radius.layer, &radius.origin), (2, &Origin::Snapshot));
    assert_eq!(radius.prov.source, Source::Snapshot);
    assert_eq!(radius.prov.revision.as_deref(), Some("r2"));
    let fix = &one.fields["use"];
    assert_eq!(fix.layer, 0);
    assert_eq!(fix.origin, Origin::pack("fixes", &at("fixes/rows.toml", 1)));
    assert_eq!(fix.prov.source, Source::Authored);

    // The world at the delta, folded up to it.
    let mid = resolve(lineage(acks), 1);
    assert_eq!(mid.layers.len(), 2);
    assert_eq!(value(&mid, 2, "name"), Some("bull"));
    assert_eq!(value(&mid, 1, "radius"), Some("9"));
    assert_eq!(names(&mid), ["class 1", "class 2", "class 4"]);

    // The delta's radius never reaches the checkpoint: reported in its own layer.
    let shadowed: Vec<&Finding> = f.layers[1]
        .findings
        .iter()
        .filter(|x| x.severity() == Severity::Report)
        .collect();
    // So does its bull, which the drift gave to the snapshot.
    let shadow = |n: u32, field: &str, line: usize| Finding::Shadowed {
        item: format!("class {n}"),
        field: Some(field.into()),
        at: at("herd/rows.toml", line),
        by: "2005-02-later".into(),
        by_at: None,
    };
    assert_eq!(shadowed, [&shadow(1, "radius", 9), &shadow(2, "name", 1)]);
}

/// A layer's acknowledgement gives the snapshot every drift that layer made: the field it set, the
/// item it made that the snapshot lacks, and the item it took away that the snapshot keeps; an
/// item's own acknowledgement still comes first, a drift another layer made is still a finding,
/// and a layer that made none is a stale acknowledgement. A pack's does the same for that pack's
/// own rows, and comes before its layer's.
#[test]
fn a_layers_acknowledgement_gives_the_snapshot_every_drift_that_layer_made() {
    let whole = |layer: Option<&str>, pack: Option<&str>, take: Take| Ack {
        item: match (layer, pack) {
            (Some(l), _) => format!("layer {l}"),
            (None, p) => format!("pack {}", p.unwrap_or_default()),
        },
        field: None,
        layer: layer.map(str::to_owned),
        pack: pack.map(str::to_owned),
        take,
        note: None,
        at: at("drift.toml", 3),
    };
    let layer = |id: &str| whole(Some(id), None, Take::Snapshot);
    let pack = |name: &str, take: Take| whole(None, Some(name), take);
    let lineage = |acks: Vec<Ack>| {
        let launch = snapshot(
            "r1",
            &[
                (1, &[("name", "stone"), ("use", "old")]),
                (2, &[("name", "cow")]),
                (3, &[("name", "bowl")]),
            ],
        );
        let fixes = merged(&[row(1, "fixes", 1, &[("use", "fixed")])], &[]);
        let herd = merged(
            &[
                row(2, "herd", 1, &[("name", "bull")]),
                row(4, "herd", 5, &[("name", "arrow")]),
            ],
            &[removal(3, "herd", 12)],
        );
        // The later release kept the base's cow, bowl and old use, and made no arrow.
        let later = snapshot(
            "r2",
            &[
                (1, &[("name", "stone"), ("use", "old")]),
                (2, &[("name", "cow")]),
                (3, &[("name", "bowl")]),
            ],
        );
        vec![
            Input::checkpoint("base", launch, Vec::new(), fixes),
            Input::delta("1999-12-herd", herd),
            Input::checkpoint("2005-02-later", later, acks, merged(&[], &[])),
        ]
    };
    // The layer's acknowledgement alone: the base's fix is still drift, nobody's but the base's.
    let f = fold(lineage(vec![layer("1999-12-herd")]));
    let errors: Vec<String> = f.errors().map(|(_, e)| e.to_string()).collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("class 1 use"), "{errors:?}");
    // With the item's own acknowledgement first, clean: everything the herd did is the snapshot's.
    let f = fold(lineage(vec![
        ack(1, Some("use"), Take::Keep),
        layer("1999-12-herd"),
    ]));
    assert!(f.is_clean(), "{:?}", f.errors().collect::<Vec<_>>());
    assert_eq!(value(&f, 1, "use"), Some("fixed"));
    assert_eq!(value(&f, 2, "name"), Some("cow"));
    assert_eq!(value(&f, 3, "name"), Some("bowl"));
    assert_eq!(names(&f), ["class 1", "class 2", "class 3"]);
    // A layer that made no drift: its acknowledgement is stale.
    let f = fold(lineage(vec![
        ack(1, Some("use"), Take::Keep),
        layer("1999-12-herd"),
        layer("base"),
    ]));
    let stale: Vec<&Finding> = f.layers[2]
        .findings
        .iter()
        .filter(|x| matches!(x, Finding::StaleAck { .. }))
        .collect();
    assert_eq!(stale.len(), 1, "{stale:?}");
    // One pack of a layer: its own drift alone, whatever its layer's says.
    let f = fold(lineage(vec![
        pack("fixes", Take::Keep),
        layer("base"),
        pack("herd", Take::Snapshot),
    ]));
    assert!(f.is_clean(), "{:?}", f.errors().collect::<Vec<_>>());
    assert_eq!(value(&f, 1, "use"), Some("fixed"));
    assert_eq!(value(&f, 2, "name"), Some("cow"));
    assert_eq!(names(&f), ["class 1", "class 2", "class 3"]);
    let stale: Vec<String> = f.layers[2]
        .findings
        .iter()
        .filter(|x| matches!(x, Finding::StaleAck { .. }))
        .map(ToString::to_string)
        .collect();
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert!(stale[0].contains("layer base"), "{stale:?}");
}

/// The values of a folded world, item by item and field by field.
fn values(f: &Folded<String>) -> Vec<(String, Vec<(String, String)>)> {
    f.world
        .iter()
        .map(|e| {
            let fields = e
                .fields
                .iter()
                .map(|(k, v)| (k.to_string(), v.value.clone()))
                .collect();
            (e.item.name.clone(), fields)
        })
        .collect()
}

#[test]
fn a_checkpoint_over_a_world_nothing_has_changed_folds_as_one_over_a_changed_world_does() {
    let launch = || {
        snapshot(
            "r1",
            &[
                (1, &[("name", "stone"), ("use", "old")]),
                (2, &[("name", "cow")]),
                (3, &[("name", "bowl")]),
            ],
        )
    };
    let later = || {
        snapshot(
            "r2",
            &[
                (1, &[("name", "stone"), ("radius", "3")]),
                (4, &[("name", "arrow")]),
                (2, &[("name", "cow")]),
            ],
        )
    };
    let stale = vec![ack(4, None, Take::Keep)];
    // Nothing changes the world between the two snapshots.
    let quiet = fold([
        Input::checkpoint("base", launch(), Vec::new(), merged(&[], &[])),
        Input::delta("2000-01-quiet", merged(&[], &[])),
        Input::checkpoint("2005-02-later", later(), stale.clone(), merged(&[], &[])),
    ]);
    // A patch sets a field to what it already is: the world is the same, but it has been changed.
    let touched = fold([
        Input::checkpoint("base", launch(), Vec::new(), merged(&[], &[])),
        Input::delta(
            "2000-01-quiet",
            merged(&[row(2, "same", 1, &[("name", "cow")])], &[]),
        ),
        Input::checkpoint("2005-02-later", later(), stale, merged(&[], &[])),
    ]);
    assert_eq!(values(&quiet), values(&touched));
    assert_eq!(
        values(&quiet),
        [
            (
                "class 1".to_owned(),
                vec![
                    ("name".into(), "stone".into()),
                    ("radius".into(), "3".into())
                ]
            ),
            ("class 2".to_owned(), vec![("name".into(), "cow".into())]),
            ("class 4".to_owned(), vec![("name".into(), "arrow".into())]),
        ]
    );
    // An unchanged field keeps the layer that set it; a changed one is the checkpoint's.
    for f in [&quiet, &touched] {
        let one = f.world.get("class 1").unwrap();
        assert_eq!(one.fields["name"].layer, 0);
        assert_eq!(one.fields["radius"].layer, 2);
        assert_eq!(
            f.layers[2].findings,
            [Finding::StaleAck {
                item: "class 4".into(),
                field: None,
                at: at("drift.toml", 1),
            }]
        );
    }
    // The last checkpoint's snapshot let go changes nothing folded.
    let last = fold([
        Input::checkpoint("base", launch(), Vec::new(), merged(&[], &[])),
        Input::checkpoint("2005-02-later", later(), Vec::new(), merged(&[], &[])).last_checkpoint(),
    ]);
    assert_eq!(values(&last), values(&quiet));
}

#[test]
fn every_disagreement_with_a_checkpoint_s_snapshot_is_drift_until_acknowledged() {
    let f = fold(lineage(vec![ack(5, None, Take::Keep)]));
    let mut drift: Vec<String> = f.layers[2]
        .findings
        .iter()
        .map(|x| match x {
            Finding::Drift(d) => {
                format!("{} {:?} {:?} {:?}", d.item, d.field, d.folded, d.snapshot)
            }
            Finding::StaleAck { item, .. } => format!("stale {item}"),
            other => panic!("{other}"),
        })
        .collect();
    drift.sort();
    assert_eq!(
        drift,
        [
            "class 1 Some(\"use\") Some(\"\\\"fixed\\\"\") Some(\"\\\"old\\\"\")",
            "class 2 Some(\"name\") Some(\"\\\"bull\\\"\") Some(\"\\\"cow\\\"\")",
            "class 4 None Some(\"it\") None",
            "stale class 5",
        ]
    );
    assert_eq!(f.errors().count(), 3);
    assert!(f.layers[2]
        .findings
        .iter()
        .any(|x| matches!(x, Finding::StaleAck { .. }) && x.severity() == Severity::Warning));
    // Unacknowledged, the folded world stands.
    assert_eq!(value(&f, 1, "use"), Some("fixed"));
    assert_eq!(value(&f, 2, "name"), Some("bull"));
    // A whole item given to the snapshot is taken away where the snapshot has none of it.
    let f = fold(lineage(vec![
        ack(1, None, Take::Snapshot),
        ack(2, Some("name"), Take::Keep),
        ack(4, None, Take::Snapshot),
    ]));
    assert!(f.is_clean());
    assert_eq!(value(&f, 1, "use"), Some("old"));
    assert_eq!(names(&f), ["class 1", "class 2", "class 5"]);
}

#[test]
fn a_layer_s_packs_merge_field_by_field_and_conflict_only_on_one_field_set_differently() {
    let rows = [
        row(1, "a", 1, &[("name", "x")]),
        row(1, "b", 1, &[("use", "y")]),
        row(2, "a", 4, &[("name", "p")]),
        row(2, "b", 4, &[("name", "q")]),
        row(1, "a", 8, &[("radius", "5")]),
        row(3, "a", 10, &[("name", "same")]),
        row(3, "b", 10, &[("name", "same")]),
    ];
    let m = merge_layer(&rows, &[], &[]);
    let fields: Vec<&String> = m.change.edits[0].set.keys().collect();
    assert_eq!(fields, ["name", "use"], "each pack gives its own field");
    let kinds: Vec<String> = m
        .findings
        .iter()
        .map(|f| match f {
            Finding::Conflict(c) => format!("conflict {}", c.what),
            Finding::SetTwice { item, pack, .. } => format!("twice {item} {pack}"),
            other => panic!("{other}"),
        })
        .collect();
    assert_eq!(kinds, ["twice class 1 a", "conflict class 2 name"]);
    // The layer's override settles it, naming the item.
    let over = Override {
        pack: "b".into(),
        over: "a".into(),
        items: Some(vec![Scope::parse::<Toy>("class 2").unwrap()]),
        at: at("patch.toml", 3),
    };
    let m = merge_layer(&rows[2..4], &[], std::slice::from_ref(&over));
    assert!(m.findings.is_empty());
    assert_eq!(m.overridden[0].what, "class 2 name");
    assert_eq!(m.change.edits[0].set["name"].value, "q");
    // Unsetting a field another pack sets is a conflict too.
    let m = merge_layer(
        &[
            row(1, "a", 1, &[("name", "x")]),
            row(1, "b", 2, &[]).unset("name"),
        ],
        &[],
        &[],
    );
    assert!(matches!(&m.findings[..], [Finding::Conflict(c)] if c.what == "class 1 name"));
}

#[test]
fn a_pack_said_to_win_over_the_one_that_removes_an_item_keeps_it() {
    let base = || {
        let rows = [1, 2].map(|n| row(n, "a", 1, &[("name", "x"), ("use", "old")]));
        Input::delta("base", merged(&rows, &[]))
    };
    let kept = [row(1, "c", 3, &[("use", "new")])];
    let gone = [removal(1, "b", 7), removal(2, "b", 8)];
    let over = |items: Option<Vec<Scope>>| Override {
        pack: "c".into(),
        over: "b".into(),
        items,
        at: at("w", 1),
    };
    let layer = |over: &[Override]| Input::delta("2000-01-p", merge_layer(&kept, &gone, over));
    // Without a word, the removal stands.
    assert!(names(&fold([base(), layer(&[])])).is_empty());
    for items in [None, Some(vec![Scope::Item("class 1".into())])] {
        let f = fold([base(), layer(&[over(items)])]);
        assert_eq!(names(&f), ["class 1"]);
        assert_eq!(value(&f, 1, "use"), Some("new"));
        assert_eq!(value(&f, 1, "name"), Some("x"));
        assert!(f.is_clean());
        let said: Vec<String> = f.layers[1]
            .overridden
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("class 1"), "{said:?}");
    }
    // One about another item, or the other way round, keeps nothing.
    let other = over(Some(vec![Scope::Item("class 2".into())]));
    assert!(names(&fold([base(), layer(&[other])])).is_empty());
    let turned = Override {
        pack: "b".into(),
        over: "c".into(),
        ..over(None)
    };
    assert!(names(&fold([base(), layer(&[turned])])).is_empty());
}

#[test]
fn each_removal_of_an_item_is_settled_by_its_own_pack_and_the_rest_keep_their_order() {
    let rows = [1, 2, 3].map(|n| row(n, "c", 1, &[("use", "new")]));
    let gone = [
        removal(9, "b", 1),
        removal(3, "b", 2),
        removal(1, "d", 3),
        removal(1, "b", 4),
        removal(2, "b", 5),
        removal(3, "d", 6),
    ];
    let over = Override {
        pack: "c".into(),
        over: "b".into(),
        items: None,
        at: at("w", 1),
    };
    let m = merge_layer(&rows, &gone, &[over]);
    // Pack b's go, but for the item no row sets; pack d's stand.
    assert_eq!(
        m.change.removals,
        [gone[0].clone(), gone[2].clone(), gone[5].clone()]
    );
    let kept: Vec<&str> = m.overridden.iter().map(|o| o.what.as_str()).collect();
    assert_eq!(kept, ["class 1", "class 2", "class 3"]);
}

#[test]
fn a_removal_of_what_an_earlier_layer_took_away_does_no_harm() {
    let take = |id: &str, pack: &str| Input::delta(id, merged(&[], &[removal(1, pack, 4)]));
    let f = fold([
        Input::delta("base", merged(&[row(1, "a", 1, &[("name", "x")])], &[])),
        take("2000-01-p", "b"),
        take("2000-02-q", "c"),
    ]);
    assert!(f.is_clean());
    let said: Vec<String> = f.layers[2]
        .findings
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        said,
        [format!(
            "{}: remove: 2000-01-p takes class 1 away already",
            at("c/rows.toml", 4)
        )]
    );
    assert_eq!(f.layers[2].findings[0].severity(), Severity::Report);
}

#[test]
fn removals_take_items_away_last_and_a_stale_one_or_a_change_to_nothing_is_found() {
    let base = Input::delta(
        "base",
        merged(
            &[
                row(1, "a", 1, &[("name", "x")]),
                row(2, "a", 2, &[("name", "y")]),
                row(4, "a", 3, &[("name", "w")]),
            ],
            &[],
        ),
    );
    let patch = Input::delta(
        "2000-01-p",
        merged(
            &[
                row(1, "b", 1, &[("name", "x")]),
                row(1, "b", 2, &[]).unset("use"),
                row(3, "b", 3, &[("name", "z")]),
            ],
            &[removal(2, "b", 7), removal(3, "b", 8), removal(9, "b", 9)],
        ),
    );
    let readd = Input::delta(
        "2000-02-q",
        merged(&[row(2, "c", 1, &[("name", "back")])], &[]),
    );
    let f = fold([base, patch, readd]);
    let found: Vec<String> = f.layers[1]
        .findings
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        found,
        [
            format!(
                "{}: class 1 is set twice in pack b (also {})",
                at("b/rows.toml", 2),
                at("b/rows.toml", 1)
            ),
            format!(
                "{}: class 1 name: changes nothing below",
                at("b/rows.toml", 1)
            ),
            format!(
                "{}: remove: nothing below or in this layer sets class 9",
                at("b/rows.toml", 9)
            ),
        ]
    );
    assert_eq!(
        f.errors().count(),
        2,
        "the pack's twice and the stale removal"
    );
    // An item set again after its removal comes after the rest; one set and removed in one layer
    // is gone.
    assert_eq!(names(&f), ["class 1", "class 4", "class 2"]);
    assert_eq!(value(&f, 2, "name"), Some("back"));
    // The base's edit of the removed item is reported as never reaching the end.
    assert!(f.layers[0].findings.iter().any(|x| matches!(
        x,
        Finding::Shadowed { item, field: None, by, .. } if item == "class 2" && by == "2000-01-p"
    )));
    // Unsetting a field that is not set changes nothing.
    let f = fold([
        Input::delta("base", merged(&[row(1, "a", 1, &[("name", "x")])], &[])),
        Input::delta(
            "2000-01-p",
            merged(&[row(1, "b", 2, &[]).unset("use")], &[]),
        ),
    ]);
    assert_eq!(
        f.layers[1].findings,
        [Finding::NoOp {
            item: "class 1".into(),
            field: "use".into(),
            at: at("b/rows.toml", 2),
        }]
    );
}

#[test]
fn a_row_converted_from_a_snapshot_names_its_source_and_revision() {
    let p: Provenance = toml::from_str::<Holder>(
        "prov = { from = \"source\", source = \"ACE-World-16PY\", revision = \"v0.8.8\" }",
    )
    .unwrap()
    .prov;
    assert_eq!((p.source, p.source.letter()), (Source::Snapshot, 'S'));
    assert_eq!(p.to_string(), "source: ACE-World-16PY v0.8.8");
    let e = toml::from_str::<Holder>("prov = { from = \"source\", source = \"x\" }")
        .err()
        .unwrap()
        .to_string();
    assert!(e.contains("from source names its revision"), "{e}");
}

#[test]
fn fields_that_say_the_same_provenance_share_one_copy_of_it() {
    let s = snapshot(
        "r1",
        &[
            (1, &[("name", "stone"), ("use", "old")]),
            (2, &[("name", "cow")]),
        ],
    );
    let one = s.get("class 1").unwrap();
    let two = s.get("class 2").unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &one.fields["name"].prov,
        &one.fields["use"].prov
    ));
    assert!(std::sync::Arc::ptr_eq(
        &one.fields["name"].prov,
        &two.fields["name"].prov
    ));
    // A field whose own provenance differs from its row's keeps its own.
    let mut s = Snapshot::new();
    let row: Provenance = toml::from_str::<Holder>(
        "prov = { from = \"dat\", record = 1, fields = { use = { from = \"authored\" } } }",
    )
    .unwrap()
    .prov;
    s.push(
        class(3),
        &row,
        [
            ("name".to_owned(), "a".to_owned()),
            ("use".to_owned(), "b".to_owned()),
        ],
    )
    .unwrap();
    let three = s.get("class 3").unwrap();
    assert_eq!(three.fields["name"].prov.source, Source::Dat);
    assert!(three.fields["name"].prov.fields.is_empty());
    assert_eq!(three.fields["use"].prov.source, Source::Authored);
    let m = merge_layer(
        &[
            row_with(1, "a", 1, &row, &[("name", "x")]),
            row_with(2, "a", 2, &row, &[("name", "y")]),
        ],
        &[],
        &[],
    );
    assert!(std::sync::Arc::ptr_eq(
        &m.change.edits[0].set["name"].prov,
        &m.change.edits[1].set["name"].prov
    ));
}

/// A row of `pack` from `prov` setting `fields` of class `n`.
fn row_with(
    n: u32,
    pack: &str,
    line: usize,
    prov: &Provenance,
    fields: &[(&str, &str)],
) -> Row<String> {
    let mut r = row(n, pack, line, fields);
    r.prov = prov.clone();
    r
}

/// A dialect of the test's game whose worlds have no layers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Flat;

impl Dialect for Flat {
    const GAME: &'static str = "toy";
    const PRODUCT: &'static str = "Flatbox";
    const BUILD_COMMAND: &'static str = "flatbox build";
    const ITEM_FORMS: &'static str = "class <n>";
    type Kind = ToyKind;
    type Era = ToyEra;

    fn era(name: Option<&str>) -> Result<ToyEra, String> {
        Toy::era(name)
    }

    fn item(text: &str, words: &[&str]) -> Option<String> {
        Toy::item(text, words)
    }
}

fn w(rel: &str) -> PathBuf {
    rel.split('/')
        .fold(PathBuf::from("w"), |p, part| p.join(part))
}

/// A world of two patches, the second a checkpoint, in memory.
fn store() -> MemoryStore {
    let s = MemoryStore::default();
    let put = |rel: &str, text: &str| s.write(&w(rel), text.as_bytes()).unwrap();
    put(
        "world.toml",
        "key = \"w\"\ngame = \"toy\"\npacks = [\"seed\"]\nlineage = [\"1999-12-thaw\", \"2005-02-later\"]\n",
    );
    put(
        "patches/1999-12-thaw/patch.toml",
        "id = \"1999-12-thaw\"\ntitle = \"Thaw\"\ndate = \"1999-12-20\"\nafter = \"\"\npacks = [\"fixes\", \"herd\"]\nportal_iteration = 112\ncell_iteration = 70\n\n[[override]]\npack = \"herd\"\nover = \"fixes\"\nitems = [\"class 4\"]\n",
    );
    put(
        "patches/2005-02-later/patch.toml",
        "id = \"2005-02-later\"\ntitle = \"Later\"\ndate = \"2005-02-01\"\nafter = \"1999-12-thaw\"\n",
    );
    put(
        "patches/2005-02-later/checkpoint.toml",
        "source = \"toy-world\"\nrevision = \"v0.8.8\"\nsha256 = \"ab\"\nkeys = \"keys.toml\"\n",
    );
    put(
        "patches/2005-02-later/drift.toml",
        "[[drift]]\nitem = \"class 1\"\nfield = \"use\"\ntake = \"keep\"\nnote = \"ours\"\n\n[[drift]]\nitem = \"class 4\"\ntake = \"snapshot\"\n",
    );
    s
}

fn read(s: &MemoryStore) -> Result<Lineage, Error> {
    Lineage::read_world_file::<Toy>(s, &w("world.toml"))
}

#[test]
fn a_world_lists_its_patches_in_order_each_saying_what_it_is_and_a_checkpoint_its_pin_and_drift() {
    let s = store();
    let l = read(&s).unwrap();
    let ids: Vec<&str> = l.layers.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["base", "1999-12-thaw", "2005-02-later"]);
    assert_eq!(l.layers[0].packs, [w("seed")]);
    let thaw = &l.layers[1];
    assert_eq!(
        thaw.packs,
        [
            w("patches/1999-12-thaw/packs/fixes"),
            w("patches/1999-12-thaw/packs/herd")
        ]
    );
    let p = thaw.patch.as_ref().unwrap();
    assert_eq!(
        (p.title.as_str(), p.date.as_str(), p.after.as_str()),
        ("Thaw", "1999-12-20", "")
    );
    assert_eq!(
        p.iterations,
        BTreeMap::from([("cell".into(), 70), ("portal".into(), 112)])
    );
    assert_eq!(thaw.overrides.len(), 1);
    assert!(!thaw.is_checkpoint());
    // A patch whose status says nothing isn't written; a checkpoint always is.
    assert!(!p.written);
    let later = &l.layers[2];
    assert!(later.patch.as_ref().unwrap().written);
    let pin = later.checkpoint.as_ref().unwrap();
    assert_eq!(
        (pin.source.as_str(), pin.revision.as_str()),
        ("toy-world", "v0.8.8")
    );
    assert_eq!(
        pin.rest.get("keys").and_then(|v| v.as_str()),
        Some("keys.toml")
    );
    assert_eq!(
        later
            .drift
            .iter()
            .map(|a| (a.item.as_str(), a.field.as_deref(), a.take))
            .collect::<Vec<_>>(),
        [
            ("class 1", Some("use"), Take::Keep),
            ("class 4", None, Take::Snapshot)
        ]
    );
    assert_eq!(l.position("2005-02-later"), Some(2));

    // The same through the world file as the game's world reads it.
    let world = World::<Toy>::read_from(&s, &w("world.toml")).unwrap();
    assert_eq!(world.lineage, ["1999-12-thaw", "2005-02-later"]);
    assert_eq!(Lineage::of_world_in(&s, &world).unwrap(), l);
    // A game whose worlds have no layers refuses one that lists some.
    let e = World::<Flat>::read_from(&s, &w("world.toml"))
        .unwrap_err()
        .to_string();
    assert!(e.contains("a Flatbox world lists no patch layers"), "{e}");
}

#[test]
fn a_patch_is_written_when_its_status_says_so_and_unwritten_otherwise() {
    let status = |line: &str| {
        let s = store();
        s.write(
            &w("patches/1999-12-thaw/patch.toml"),
            format!(
                "id = \"1999-12-thaw\"
title = \"T\"
date = \"1999-12-20\"
{line}"
            )
            .as_bytes(),
        )
        .unwrap();
        read(&s).map(|l| l.layers[1].patch.as_ref().unwrap().written)
    };
    assert!(!status("").unwrap());
    assert!(!status(
        "status = \"unwritten\"
"
    )
    .unwrap());
    assert!(status(
        "status = \"written\"
"
    )
    .unwrap());
    let e = status(
        "status = \"done\"
",
    )
    .unwrap_err()
    .to_string();
    assert!(e.contains("a patch is \"written\" or \"unwritten\""), "{e}");
}

#[test]
fn a_patch_is_named_by_its_month_comes_after_the_one_before_it_and_is_dated_in_its_month() {
    let bad = |rel: &str, text: &str, why: &str| {
        let s = store();
        s.write(&w(rel), text.as_bytes()).unwrap();
        let e = read(&s).unwrap_err().to_string();
        assert!(e.contains(why), "{rel}: {e}");
    };
    let thaw = "patches/1999-12-thaw/patch.toml";
    bad(
        "world.toml",
        "key = \"w\"\ngame = \"toy\"\nlineage = [\"0001-launch\"]\n",
        "is not a patch: <yyyy-mm>-<name>",
    );
    bad(
        "world.toml",
        "key = \"w\"\ngame = \"toy\"\nlineage = [\"1999-12-thaw\", \"1999-12-thaw\"]\n",
        "listed twice",
    );
    bad(
        thaw,
        "id = \"1999-12-other\"\ntitle = \"T\"\ndate = \"1999-12-20\"\n",
        "but the patch's folder is 1999-12-thaw",
    );
    bad(
        thaw,
        "id = \"1999-12-thaw\"\ntitle = \"T\"\ndate = \"1999-12-20\"\nafter = \"x\"\n",
        "the layer before it in the lineage is the base",
    );
    bad(
        thaw,
        "id = \"1999-12-thaw\"\ntitle = \"T\"\ndate = \"2000-01-02\"\n",
        "is not in 1999-12",
    );
    bad(
        thaw,
        "id = \"1999-12-thaw\"\ntitle = \"T\"\ndate = \"1999-12-20\"\nnotes = 1\n",
        "unknown field `notes`",
    );
    bad(
        thaw,
        "id = \"1999-12-thaw\"\ntitle = \"T\"\ndate = \"1999-12-20\"\nportal_iteration = \"x\"\n",
        "an iteration",
    );
    bad(
        "patches/1999-12-thaw/drift.toml",
        "",
        "drift is acknowledged only at a checkpoint",
    );
    bad(
        "patches/2005-02-later/drift.toml",
        "[[drift]]\nitem = \"class 1\"\ntake = \"keep\"\n[[drift]]\nitem = \"class 1\"\ntake = \"snapshot\"\n",
        "acknowledged already",
    );
    bad(
        "patches/2005-02-later/drift.toml",
        "[[drift]]\nitem = \"thing 1\"\ntake = \"keep\"\n",
        "is not an item",
    );
    // A layer's acknowledgement names a layer before the checkpoint, and no item or field.
    bad(
        "patches/2005-02-later/drift.toml",
        "[[drift]]\nlayer = \"2005-02-later\"\ntake = \"snapshot\"\n",
        "is no layer before this checkpoint",
    );
    bad(
        "patches/2005-02-later/drift.toml",
        "[[drift]]\nlayer = \"1999-12-thaw\"\nfield = \"use\"\ntake = \"snapshot\"\n",
        "names no field",
    );
    bad(
        "patches/2005-02-later/drift.toml",
        "[[drift]]\nitem = \"class 1\"\nlayer = \"1999-12-thaw\"\ntake = \"snapshot\"\n",
        "an item, a layer or a pack",
    );
    bad(
        "patches/2005-02-later/drift.toml",
        "[[drift]]\npack = \"nothing\"\ntake = \"snapshot\"\n",
        "is no pack of a layer before this checkpoint",
    );
    bad(
        "patches/2005-02-later/drift.toml",
        "[[drift]]\npack = \"thaw\"\nfield = \"use\"\ntake = \"snapshot\"\n",
        "a pack's drift names no field",
    );
    bad(
        "patches/2005-02-later/checkpoint.toml",
        "source = \"x\"\nrevision = \"\"\n",
        "names its snapshot's revision",
    );
    bad(
        "patches/2005-02-later/patch.toml",
        "id = \"2005-02-later\"\ntitle = \"L\"\ndate = \"2005-02-01\"\nafter = \"1999-12-thaw\"\n[[override]]\npack = \"a\"\nover = \"a\"\n",
        "cannot win over itself",
    );
}

/// The test's rows: `[[class]]` by its `id`, its `int` a map.
#[test]
fn a_patch_lists_the_systems_it_turns_on_and_off_and_the_era_it_starts() {
    let s = store();
    s.write(
        &w("patches/2005-02-later/features.toml"),
        b"features_on = [\"trade\", \"housing\"]
features_off = [\"spell_research\"]
era = \"early\"
",
    )
    .unwrap();
    let l = read(&s).unwrap();
    // The base, and a patch with no features.toml, switch nothing.
    assert_eq!(l.layers[0].features, None);
    assert_eq!(l.layers[1].features, None);
    let f = l.layers[2].features.clone().expect("its features.toml");
    assert_eq!(f.on, ["trade", "housing"]);
    assert_eq!(f.off, ["spell_research"]);
    assert_eq!(f.era.as_deref(), Some("early"));
    assert!(f.names("spell_research") && !f.names("chess"));

    // Folded over what the systems were before: each named one switched, the rest as they were.
    let mut set = BTreeMap::new();
    f.apply(&mut set, &|n| n == "spell_research").unwrap();
    assert_eq!(
        set,
        BTreeMap::from([
            ("housing".to_owned(), true),
            ("spell_research".to_owned(), false),
            ("trade".to_owned(), true),
        ])
    );
    // Switching one to what it is already is refused, naming it.
    let e = f.apply(&mut set, &|_| false).unwrap_err();
    assert!(
        e.contains("trade is on already") && e.contains("spell_research is off already"),
        "{e}"
    );

    let bad = |text: &str, why: &str| {
        let s = store();
        s.write(&w("patches/2005-02-later/features.toml"), text.as_bytes())
            .unwrap();
        let e = read(&s).unwrap_err().to_string();
        assert!(e.contains(why), "{text}: {e}");
    };
    bad(
        "features_on = [\"Trade\"]
",
        "not a system's name",
    );
    bad(
        "features_on = [\"trade\"]
features_off = [\"trade\"]
",
        "trade is named twice",
    );
    bad(
        "era = \"middle\"
",
        "era: \"middle\" is not an era",
    );
    bad(
        "features = [\"trade\"]
",
        "unknown field",
    );
}

#[test]
fn a_patch_says_what_becomes_of_the_things_it_removes_or_renames() {
    let s = store();
    s.write(
        &w("patches/2005-02-later/migrations.toml"),
        b"[[migrate]]
item = \"class 7\"
to = \"class 70\"
reason = \"Later: the old key opens the new door\"

[[migrate]]
item = \"spell 3\"
remove = true
refund = { pyreals = 250 }
reason = \"Later: the spell is gone\"

[[migrate]]
item = \"class  8\"
remove = true
reason = \"Later: taken away, nothing given\"

[[migrate]]
item = \"class 9\"
forget = true
reason = \"Later: the gate is shut again\"
",
    )
    .unwrap();
    let l = read(&s).unwrap();
    // The base, and a patch with no migrations.toml, migrate nothing.
    assert!(l.layers[0].migrations.is_empty());
    assert!(l.layers[1].migrations.is_empty());
    let m = &l.layers[2].migrations;
    assert_eq!(
        m.iter()
            .map(|m| (m.item.as_str(), m.to.clone(), m.reason.as_str(), m.at.line))
            .collect::<Vec<_>>(),
        [
            (
                "class 7",
                MigrateTo::Item("class 70".into()),
                "Later: the old key opens the new door",
                1
            ),
            (
                "spell 3",
                MigrateTo::Removed {
                    refund: BTreeMap::from([("pyreals".to_owned(), 250)])
                },
                "Later: the spell is gone",
                6
            ),
            (
                "class 8",
                MigrateTo::Removed {
                    refund: BTreeMap::new()
                },
                "Later: taken away, nothing given",
                12
            ),
            (
                "class 9",
                MigrateTo::Forgotten,
                "Later: the gate is shut again",
                17
            ),
        ]
    );

    let bad = |text: &str, why: &str| {
        let s = store();
        s.write(&w("patches/2005-02-later/migrations.toml"), text.as_bytes())
            .unwrap();
        let e = read(&s).unwrap_err().to_string();
        assert!(e.contains(why), "{text}: {e}");
    };
    let one = |rest: &str| format!("[[migrate]]\nitem = \"class 7\"\nreason = \"r\"\n{rest}");
    bad(
        &one("to = \"class 70\"\nremove = true\n"),
        "`to` or `remove`, not both",
    );
    bad(&one(""), "say what it becomes");
    bad(
        &one("to = \"class 70\"\nrefund = { pyreals = 1 }\n"),
        "a refund goes with `remove`",
    );
    for more in ["to = \"class 70\"", "remove = true"] {
        bad(&one(&format!("forget = true\n{more}\n")), "stands alone");
    }
    bad(&one("to = \"class 7\"\n"), "becomes itself");
    bad(&one("to = \"spell 7\"\n"), "another kind of item");
    bad(&one("to = \"cupboard 7\"\n"), "\"cupboard 7\" is no item");
    bad(
        "[[migrate]]\nitem = \"class 7\"\nremove = true\nreason = \" \"\n",
        "says why",
    );
    bad(
        &format!("{}{}", one("remove = true\n"), one("remove = true\n")),
        "class 7 is migrated twice",
    );
    bad(&one("remove = true\nwhen = 3\n"), "unknown field");
}

#[test]
fn a_patch_says_how_its_months_data_files_are_built_from_a_base_and_captures() {
    use dereth_pack::lineage::RestoreStep;
    let s = store();
    s.write(
        &w("patches/2005-02-later/restore.toml"),
        b"[portal]
base = 2112
steps = [
  { whole = \"portal-1999-10-09\" },
  { records = [0x13000000, 0x050025F2], from = \"portal-2002-01-03\" },
  { terrain_palettes = [0, 9], from = \"portal-2002-01-30\" },
  { terrain_textures = [1, 21], from = \"portal-2002-01-30\" },
  { add_spells = [21, 38], from = \"portal-2006-01-01\" },
  { take_spells = [47, 48], from = \"portal-2002-06-28\" },
  { take_sets = [84], from = \"portal-2012-03-01\" },
  { take_templates = true, from = \"portal-2002-01-03\" },
  { swaps = [[0x120000A5, 0x12000223], [0x0500145D, 0x05001464]] },
  { image = 0x06006EBC, url = \"https://a.example/a.jpg\", sha256 = \"8171b799cadda13d9bace0819c97d7ada35855895fd6ff609ce2d672e4074d54\", cut = [80, 60, 640, 480], or = 0x0600610F },
]

[cell]
base = 1593
steps = [
  { whole = \"cell-1999-10-09\", removes = true },
  { partial = \"cell-1999-10-31\" },
  { adds = \"cell-2000-02-29\" },
  { up_to = 52, held = [\"cell-2005-08-17\"] },
  { base_records = [0xB54AFFFE, 0xB449FFFE] },
  { landblocks = [0x7200, 0x7300], from = \"cell-2003-08-15\" },
  { swaps = [[0x01002866, 0x01001777], [0x0800047E, 0x08000623]], blocks = [0x905C, 0x8C58] },
]

[local]
base = 994
steps = [{ layout = 0x21000001, picture = 0x06006EBC, becomes = 0x0600610E }]
",
    )
    .unwrap();
    let l = read(&s).unwrap();
    // The base, and a patch with no restore.toml, are their files as they name them.
    assert!(l.layers[0].restore.is_none());
    assert!(l.layers[1].restore.is_none());
    let r = l.layers[2].restore.as_ref().expect("its restore");
    assert_eq!(r.files["portal"].base, 2112);
    assert_eq!(
        r.files["portal"].steps,
        [
            RestoreStep::Whole {
                capture: "portal-1999-10-09".into(),
                removes: false
            },
            RestoreStep::Records {
                ids: vec![0x1300_0000, 0x0500_25F2],
                from: "portal-2002-01-03".into()
            },
            RestoreStep::TerrainPalettes {
                types: vec![0, 9],
                from: "portal-2002-01-30".into()
            },
            RestoreStep::TerrainTextures {
                types: vec![1, 21],
                from: "portal-2002-01-30".into()
            },
            RestoreStep::AddSpells {
                ids: vec![21, 38],
                from: "portal-2006-01-01".into()
            },
            RestoreStep::TakeSpells {
                ids: vec![47, 48],
                from: "portal-2002-06-28".into()
            },
            RestoreStep::TakeSets {
                ids: vec![84],
                from: "portal-2012-03-01".into()
            },
            RestoreStep::TakeTemplates {
                from: "portal-2002-01-03".into()
            },
            RestoreStep::RegionSwaps(vec![[0x1200_00A5, 0x1200_0223], [0x0500_145D, 0x0500_1464]]),
            RestoreStep::Image {
                id: 0x0600_6EBC,
                url: "https://a.example/a.jpg".into(),
                sha256: "8171b799cadda13d9bace0819c97d7ada35855895fd6ff609ce2d672e4074d54".into(),
                cut: Some([80, 60, 640, 480]),
                or: 0x0600_610F,
            },
        ]
    );
    assert_eq!(
        r.files["cell"].steps,
        [
            RestoreStep::Whole {
                capture: "cell-1999-10-09".into(),
                removes: true
            },
            RestoreStep::Partial("cell-1999-10-31".into()),
            RestoreStep::Adds("cell-2000-02-29".into()),
            RestoreStep::UpTo {
                iteration: 52,
                held: vec!["cell-2005-08-17".into()]
            },
            RestoreStep::BaseRecords(vec![0xB54A_FFFE, 0xB449_FFFE]),
            RestoreStep::Landblocks {
                blocks: vec![0x7200, 0x7300],
                from: "cell-2003-08-15".into()
            },
            RestoreStep::Swaps {
                swaps: vec![[0x0100_2866, 0x0100_1777], [0x0800_047E, 0x0800_0623]],
                blocks: vec![0x905C, 0x8C58],
            },
        ]
    );
    assert_eq!(
        r.files["local"].steps,
        [RestoreStep::LayoutPicture {
            layout: 0x2100_0001,
            picture: 0x0600_6EBC,
            becomes: 0x0600_610E
        }]
    );
    assert_eq!(
        r.captures().into_iter().collect::<Vec<_>>(),
        [
            "cell-1999-10-09",
            "cell-1999-10-31",
            "cell-2000-02-29",
            "cell-2003-08-15",
            "cell-2005-08-17",
            "portal-1999-10-09",
            "portal-2002-01-03",
            "portal-2002-01-30",
            "portal-2002-06-28",
            "portal-2006-01-01",
            "portal-2012-03-01",
        ]
    );

    let bad = |text: &str, why: &str| {
        let s = store();
        s.write(&w("patches/2005-02-later/restore.toml"), text.as_bytes())
            .unwrap();
        let e = read(&s).unwrap_err().to_string();
        assert!(e.contains(why), "{text}: {e}");
    };
    bad(
        "[highres]\nbase = 1\nsteps = [{ adds = \"x\" }]\n",
        "no data file a restore builds",
    );
    bad("[cell]\nbase = 1\nsteps = []\n", "has no steps");
    bad(
        "[cell]\nbase = 1\nsteps = [{ whole = \"a\", adds = \"b\" }]\n",
        "one of whole, partial, adds, up_to",
    );
    bad(
        "[portal]\nbase = 1\nsteps = [{ records = [1] }]\n",
        "records and from go together",
    );
    bad(
        "[portal]\nbase = 1\nsteps = [{ records = [1, 1], from = \"a\" }]\n",
        "names each record once",
    );
    bad(
        "[cell]\nbase = 1\nsteps = [{ base_records = [1, 1] }]\n",
        "names each record once",
    );
    bad(
        "[cell]\nbase = 1\nsteps = [{ base_records = [1], from = \"a\" }]\n",
        "records and from go together",
    );
    bad(
        "[portal]\nbase = 1\nsteps = [{ records = [], from = \"a\" }]\n",
        "names each record once",
    );
    let named = "8171b799cadda13d9bace0819c97d7ada35855895fd6ff609ce2d672e4074d54";
    let image = |table: &str, id: u32, url: &str, sha256: &str, or: u32, more: &str, why: &str| {
        let step = format!("image = {id}, url = \"{url}\", sha256 = \"{sha256}\", or = {or}{more}");
        bad(
            &format!("[{table}]\nbase = 1\nsteps = [{{ {step} }}]\n"),
            why,
        );
    };
    let (own, logo, url) = (0x0600_6EBC, 0x0600_610F, "https://a.example/a.jpg");
    image(
        "cell",
        own,
        url,
        named,
        logo,
        "",
        "image goes only in portal",
    );
    image("portal", 0x0500_0001, url, named, logo, "", "are pictures");
    image("portal", own, url, named, 0x0500_0001, "", "are pictures");
    image(
        "portal",
        own,
        "http://a.example/a.jpg",
        named,
        logo,
        "",
        "https url",
    );
    image(
        "portal",
        own,
        url,
        &named.to_uppercase(),
        logo,
        "",
        "lowercase hex",
    );
    image("portal", own, url, "../..", logo, "", "lowercase hex");
    image("portal", own, url, named, logo, ", from = \"a\"", "no from");
    bad(
        "[portal]\nbase = 1\nsteps = [{ adds = \"a\", or = 1 }]\n",
        "url, sha256, cut and or go with image",
    );
    for (table, step, why) in [
        (
            "portal",
            "layout = 1, picture = 2, becomes = 3",
            "layout goes only in local",
        ),
        (
            "local",
            "layout = 1, picture = 2",
            "layout needs picture and becomes",
        ),
        (
            "local",
            "layout = 1, picture = 2, becomes = 3, from = \"a\"",
            "and no from",
        ),
        (
            "local",
            "adds = \"a\", picture = 2",
            "picture and becomes go with layout",
        ),
    ] {
        bad(
            &format!("[{table}]\nbase = 1\nsteps = [{{ {step} }}]\n"),
            why,
        );
    }
    for step in ["terrain_palettes", "terrain_textures"] {
        bad(
            &format!("[portal]\nbase = 1\nsteps = [{{ {step} = [1, 1], from = \"a\" }}]\n"),
            &format!("{step} needs from and each terrain type once"),
        );
        bad(
            &format!("[cell]\nbase = 1\nsteps = [{{ {step} = [0], from = \"a\" }}]\n"),
            &format!("{step} goes only in portal"),
        );
    }
    for step in ["add_spells", "take_spells", "take_sets"] {
        bad(
            &format!("[cell]\nbase = 1\nsteps = [{{ {step} = [2], from = \"a\" }}]\n"),
            &format!("{step} goes only in portal"),
        );
        bad(
            &format!("[portal]\nbase = 1\nsteps = [{{ {step} = [2, 2], from = \"a\" }}]\n"),
            &format!("{step} needs from and distinct"),
        );
    }
    for (table, step, why) in [
        (
            "cell",
            "true, from = \"a\"",
            "take_templates goes only in portal",
        ),
        ("portal", "true", "take_templates is true and needs from"),
        (
            "portal",
            "false, from = \"a\"",
            "take_templates is true and needs from",
        ),
    ] {
        bad(
            &format!("[{table}]\nbase = 1\nsteps = [{{ take_templates = {step} }}]\n"),
            why,
        );
    }
    for ids in ["", "1,1"] {
        bad(
            &format!("[cell]\nbase = 1\nsteps = [{{ landblocks = [{ids}], from = \"a\" }}]\n"),
            "distinct landblocks",
        );
    }
    for (table, step, why) in [
        ("cell", "swaps = [[0x01000001, 0x01000002]]", "go together"),
        ("cell", "adds = \"a\", blocks = [1]", "go together"),
        (
            "portal",
            "swaps = [[0x01000001, 0x01000002]], blocks = [1]",
            "only in cell",
        ),
        ("local", "swaps = [[0x12000001, 0x12000002]]", "go together"),
        ("portal", "swaps = []", "needs pairs"),
        (
            "portal",
            "swaps = [[0x01000001, 0x01000002]]",
            "two sceneries",
        ),
        (
            "portal",
            "swaps = [[0x05000001, 0x12000002]]",
            "needs pairs",
        ),
        (
            "portal",
            "swaps = [[0x12000001, 0x12000002], [0x12000001, 0x12000003]]",
            "each first id once",
        ),
        (
            "portal",
            "swaps = [[0x12000001, 0x12000002]], from = \"a\"",
            "no from",
        ),
        ("cell", "swaps = [], blocks = [1]", "needs pairs"),
        (
            "cell",
            "swaps = [[0x01000001, 0x08000002]], blocks = [1]",
            "needs pairs",
        ),
        (
            "cell",
            "swaps = [[0x01000001, 0x01000001]], blocks = [1]",
            "needs pairs",
        ),
        (
            "cell",
            "swaps = [[0x01000001, 0x01000002]], blocks = [1, 1]",
            "distinct blocks",
        ),
        (
            "cell",
            "swaps = [[0x01000001, 0x01000002]], blocks = [1], from = \"a\"",
            "no from",
        ),
    ] {
        bad(
            &format!("[{table}]\nbase = 1\nsteps = [{{ {step} }}]\n"),
            why,
        );
    }
    bad(
        "[portal]\nbase = 1\nsteps = [{ landblocks = [2], from = \"a\" }]\n",
        "only in cell",
    );
    bad(
        "[cell]\nbase = 1\nsteps = [{ landblocks = [2] }]\n",
        "needs from",
    );
    bad(
        "[cell]\nbase = 1\nsteps = [{ landblocks = [1], records = [2], from = \"a\" }]\n",
        "one of",
    );
    for ids in ["", "0", "1,1"] {
        bad(
            &format!("[portal]\nbase = 1\nsteps = [{{ add_spells = [{ids}], from = \"a\" }}]\n"),
            "distinct nonzero ids",
        );
    }
    bad(
        "[portal]\nbase = 1\nsteps = [{ add_spells = [3] }]\n",
        "needs from",
    );
    bad(
        "[cell]\nbase = 1\nsteps = [{ adds = \"b\", removes = true }]\n",
        "removes goes with whole",
    );
    bad(
        "[cell]\nbase = 1\nsteps = [{ adds = \"b\", held = [] }]\n",
        "held goes with up_to",
    );
    bad(
        "[cell]\nbase = 1\nsteps = [{ adds = \"Cell 2000\" }]\n",
        "is not a capture's id",
    );
    bad(
        "[cell]\nbase = 1\nsteps = [{ adds = \"b\", when = 3 }]\n",
        "unknown field",
    );
}

#[test]
fn the_base_says_how_its_months_data_files_are_built_beside_the_world_file() {
    use dereth_pack::lineage::RestoreStep;
    let s = store();
    s.write(
        &w("restore.toml"),
        b"[cell]\nbase = 1593\nsteps = [{ whole = \"cell-1999-10-09\", removes = true }]\n",
    )
    .unwrap();
    let l = read(&s).unwrap();
    let r = l.layers[0].restore.as_ref().expect("the base's restore");
    assert_eq!(r.files["cell"].base, 1593);
    assert_eq!(
        r.files["cell"].steps,
        [RestoreStep::Whole {
            capture: "cell-1999-10-09".into(),
            removes: true
        }]
    );
    assert!(
        l.layers[1].restore.is_none(),
        "a patch has its own, or none"
    );
}

struct Classes;

impl RowKinds for Classes {
    fn item(&self, kind: &str, row: &toml::Table) -> Result<Item, String> {
        match (kind, row.get("id").and_then(toml::Value::as_integer)) {
            ("class", Some(n)) => Ok(Item::new(format!("class {n}"))),
            _ => Err(format!("a [[{kind}]] row names no class")),
        }
    }

    fn is_map(&self, kind: &str, field: &str) -> bool {
        kind == "class" && field == "int"
    }
}

#[test]
fn rows_read_from_tables_merge_a_map_by_its_keys_and_come_back_as_tables() {
    let base_text = "[[class]]\nid = 1\nname = \"stone\"\nint = { a = 1, b = 2 }\nlist = [1, 2]\n\n[[class]]\nid = 7\nname = \"gone\"\n";
    let (base, problems) =
        read_pack_file(&Classes, "seed", Path::new("seed/classes.toml"), base_text);
    assert!(problems.is_empty(), "{problems:?}");
    let patch_text = "[[class]]\nid = 1\nint = { b = 3 }\nlist = [4]\nremove_fields = [\"int.a\"]\nprov = { from = \"dat\", record = 5 }\n\n[[remove]]\nitems = [\"class 7\"]\n";
    let (patch, problems) = read_pack_file(
        &Classes,
        "fixes",
        Path::new("fixes/classes.toml"),
        patch_text,
    );
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(patch.rows[0].at, at("fixes/classes.toml", 1));
    assert_eq!(patch.removals[0].item, "class 7");
    let mut kinds = base.kinds.clone();
    kinds.extend(patch.kinds.clone());
    let f = fold([
        Input::delta("base", merge_layer(&base.rows, &base.removals, &[])),
        Input::delta(
            "2000-01-fixes",
            merge_layer(&patch.rows, &patch.removals, &[]),
        ),
    ]);
    assert!(f.is_clean(), "{:?}", f.errors().collect::<Vec<_>>());
    let t = tables(&Classes, &f.world, &kinds);
    assert_eq!(t.keys().collect::<Vec<_>>(), ["class 1"]);
    let one = &t["class 1"];
    assert_eq!(one.kind, "class");
    let expect: toml::Table = "id = 1\nname = \"stone\"\nint = { b = 3 }\nlist = [4]\n"
        .parse()
        .unwrap();
    assert_eq!(one.table, expect);
    assert_eq!(one.prov["int.b"].source, Source::Dat);
    assert_eq!(one.prov["name"].source, Source::Authored);

    // What does not read is a problem, and its row is left out.
    let (bad, problems) = read_pack_file(
        &Classes,
        "x",
        Path::new("x/c.toml"),
        "[[class]]\nname = \"no id\"\n\n[[class]]\nid = 2\nremove_fields = \"int.a\"\n\n[[remove]]\nitems = [\"class 1\"]\nwhy = 1\n",
    );
    assert!(bad.rows.is_empty() && bad.removals.is_empty());
    let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems[0].ends_with("a [[class]] row names no class"));
    assert!(problems[1].ends_with("remove_fields: a list of names"));
    assert!(problems[2].ends_with("unknown field `why` of a [[remove]]"));
}

#[test]
fn a_row_that_says_nothing_of_its_source_comes_from_where_its_packs_header_says() {
    let header = PackHeader::parse::<Toy>(
        Path::new("base/pack.toml"),
        "name = \"base\"\nversion = \"1\"\ngame = \"toy\"\nprov = { from = \"source\", source = \"toy-world\", revision = \"r1\" }\n",
    )
    .unwrap();
    let default = header.prov.expect("the header's source");
    let text = "[[class]]\nid = 1\nname = \"stone\"\n\n[[class]]\nid = 2\nname = \"fixed\"\nprov = { from = \"authored\" }\n";
    let (file, problems) = read_pack_file_from(
        &Classes,
        "base",
        Path::new("base/classes.toml"),
        text,
        &default,
    );
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(file.rows[0].prov.source, Source::Snapshot);
    assert_eq!(file.rows[1].prov.source, Source::Authored);
    // Without the header's word, a person.
    let (file, _) = read_pack_file(&Classes, "base", Path::new("base/classes.toml"), text);
    assert_eq!(file.rows[0].prov.source, Source::Authored);
    // A snapshot's rows take it too.
    let mut snap = Snapshot::new();
    let mut kinds = BTreeMap::new();
    let row: toml::Table = "id = 1\nname = \"stone\"\n".parse().unwrap();
    snapshot_row(
        &Classes,
        "class",
        &row,
        &at("base/classes.toml", 1),
        &default,
        &mut snap,
        &mut kinds,
    )
    .unwrap();
    assert_eq!(
        snap.get("class 1").unwrap().fields["name"].prov.source,
        Source::Snapshot
    );
}

#[test]
fn a_snapshot_refuses_an_item_given_twice_and_keeps_the_first() {
    let mut snap = Snapshot::new();
    let mut kinds = BTreeMap::new();
    let first: toml::Table = "id = 1\nname = \"stone\"\n".parse().unwrap();
    let again: toml::Table = "id = 1\nname = \"other\"\n".parse().unwrap();
    let here = at("base/classes.toml", 4);
    snapshot_row(
        &Classes,
        "class",
        &first,
        &here,
        &Provenance::AUTHORED,
        &mut snap,
        &mut kinds,
    )
    .unwrap();
    let e = snapshot_row(
        &Classes,
        "class",
        &again,
        &here,
        &Provenance::AUTHORED,
        &mut snap,
        &mut kinds,
    )
    .unwrap_err()
    .to_string();
    assert!(e.ends_with("class 1 is given twice"), "{e}");
    assert_eq!(snap.len(), 1);
    assert_eq!(
        snap.get("class 1").unwrap().fields["name"].value,
        toml::Value::from("stone")
    );
}

#[test]
fn a_month_says_which_data_files_it_is_played_on_by_its_restore_its_patch_or_the_worlds_land() {
    use dereth_dat::PairIterations;
    use dereth_pack::lineage::pair_of;
    let store = MemoryStore::default();
    let put = |path: &str, text: &str| {
        store.write(Path::new(path), text.as_bytes()).unwrap();
    };
    put(
        "w/world.toml",
        "[land]\nportal_iteration = 12\ncell_iteration = 11\nportal_sha256 = \"a\"\n",
    );
    put(
        "w/built/restore.toml",
        "[portal]\nbase = 40\n[cell]\nbase = 30\n[local]\nbase = 9\n",
    );
    // Its own numbers are those it is told apart by, not those it is built over.
    put(
        "w/built/patch.toml",
        "portal_iteration = 35\ncell_iteration = 25\n",
    );
    put("w/part/restore.toml", "[portal]\nbase = 40\n");
    put(
        "w/part/patch.toml",
        "portal_iteration = 35\ncell_iteration = 30\n",
    );
    put(
        "w/plain/patch.toml",
        "portal_iteration = 40\ncell_iteration = 30\nlocal_English_iteration = 9\n",
    );
    put("w/silent/patch.toml", "title = \"Says nothing\"\n");
    let of = |files: &str| pair_of(&store, Path::new(files), Path::new("w/world.toml")).unwrap();
    let pair = |portal, cell, local| {
        Some(PairIterations {
            portal,
            cell,
            local,
        })
    };
    assert_eq!(of("w"), pair(12, 11, None));
    assert_eq!(of("w/built"), pair(40, 30, Some(9)));
    assert_eq!(of("w/part"), pair(40, 30, None));
    assert_eq!(of("w/plain"), pair(40, 30, Some(9)));
    assert_eq!(
        of("w/silent"),
        None,
        "a patch never takes the first month's"
    );
}
