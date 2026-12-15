//! Divergence: V-layer-migrations
//! A world's pack carries each layer's migrations that says any, in lineage order, and a world
//! without them declares no table of them; a record that doesn't read is refused.
//! Fixture: migrations built in memory.

use empyrean_content::pack::{Pack, TableId};
use empyrean_content::world_migrations::{Held, LayerMigrations, Migration};
use empyrean_content::{MemContent, WorldContent};

fn layer(id: &str, migrations: Vec<Migration>) -> LayerMigrations {
    LayerMigrations {
        layer: id.into(),
        migrations,
    }
}

fn becomes(item: Held, to: Option<Held>, refund_pyreals: u64) -> Migration {
    Migration {
        item,
        to,
        refund_pyreals,
        reason: "a reason".into(),
    }
}

#[test]
fn a_worlds_migrations_ride_in_its_pack_in_lineage_order() {
    let layers = vec![
        layer(
            "2000-01-first",
            vec![becomes(Held::Weenie(4001), Some(Held::Weenie(4005)), 0)],
        ),
        layer(
            "2001-06-later",
            vec![
                becomes(Held::Spell(1), None, 250),
                becomes(Held::Weenie(4004), None, 0),
            ],
        ),
    ];
    let mut content = MemContent::new();
    for l in &layers {
        content = content.migrations(l.clone());
    }
    assert_eq!(content.db().get_world_migrations(), layers);

    // A world without them has none, and no table of them.
    let (bytes, _) = WorldContent::default().to_pack([0; 16]).expect("a pack");
    let pack = Pack::from_bytes(bytes).expect("reads");
    assert!(pack
        .tables()
        .iter()
        .all(|t| t.table_id != TableId::MIGRATIONS.0));
    assert!(MemContent::new().db().get_world_migrations().is_empty());
}

#[test]
fn a_migration_that_doesnt_read_is_refused() {
    let refused = |layers: &[LayerMigrations]| {
        WorldContent::default()
            .to_pack_keyed([0; 16], None, None, &[], layers)
            .expect_err("refused")
            .to_string()
    };
    let one = |m: Migration| [layer("2000-01-first", vec![m])];
    let w = Held::Weenie(4001);
    for (m, why) in [
        (becomes(w, Some(w), 0), "becomes weenie 4001"),
        (becomes(w, Some(Held::Spell(4005)), 0), "becomes spell 4005"),
        (
            becomes(w, Some(Held::Weenie(4005)), 5),
            "a refund goes with a thing taken away",
        ),
        (
            Migration {
                reason: " ".into(),
                ..becomes(w, None, 0)
            },
            "says no reason",
        ),
    ] {
        let e = refused(&one(m));
        assert!(e.contains(why), "{e}");
    }
    let e = refused(&[layer(
        "2000-01-first",
        vec![becomes(w, None, 0), becomes(w, None, 1)],
    )]);
    assert!(e.contains("weenie 4001: migrated twice"), "{e}");
    let e = refused(&[
        layer("2000-01-first", Vec::new()),
        layer("2000-01-first", Vec::new()),
    ]);
    assert!(e.contains("2000-01-first: migrations twice"), "{e}");
    let e = refused(&[layer(" ", Vec::new())]);
    assert!(e.contains("name their layer"), "{e}");
}

#[test]
fn a_held_thing_reads_from_the_form_a_worlds_files_name_it_in() {
    assert_eq!(Held::parse("weenie 4001"), Some(Held::Weenie(4001)));
    assert_eq!(Held::parse(" spell  12 "), Some(Held::Spell(12)));
    assert_eq!(Held::parse("spawn 0x7A9B4001"), None);
    assert_eq!(Held::parse("weenie"), None);
    assert_eq!(Held::Weenie(4001).to_string(), "weenie 4001");
}
