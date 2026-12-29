//! Divergence: V-layer-migrations
//! A world's pack carries each layer's migrations that says any, in lineage order, and a world
//! without them declares no table of them; a record that doesn't read is refused.
//! Fixture: migrations built in memory.

use empyrean_content::pack::{Codec, Cursor, Pack, TableId};
use empyrean_content::world_migrations::{Held, LayerMigrations, Migration, Month};
use empyrean_content::{MemContent, WorldContent};

fn layer(id: &str, migrations: Vec<Migration>) -> LayerMigrations {
    LayerMigrations {
        layer: id.into(),
        month: None,
        migrations,
        forget: Vec::new(),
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
    let mut layers = vec![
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
    layers[1].month = Some(Month {
        title: "Later".into(),
        date: "2001-06-05".into(),
    });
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

/// A pack made before its layers' records said their month reads with none, and one whose records
/// say more than this server knows reads for the rest, as an older server reads the month.
#[test]
fn a_layers_record_reads_with_and_without_what_later_ones_say() {
    let read = |json: &str| {
        let mut bytes = u32::try_from(json.len()).unwrap().to_le_bytes().to_vec();
        bytes.extend_from_slice(json.as_bytes());
        <LayerMigrations as Codec>::get(&mut Cursor::new(&bytes)).expect("reads")
    };
    let old = r#"{"layer":"2002-11-the-iron-coast","migrations":[]}"#;
    let plain = layer("2002-11-the-iron-coast", Vec::new());
    assert_eq!(read(old), plain);
    assert_eq!(
        serde_json::to_string(&plain).unwrap(),
        old,
        "written the same"
    );
    let later = r#"{"layer":"2002-11-the-iron-coast","later":{"title":"x"},"migrations":[]}"#;
    assert_eq!(read(later), plain);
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
fn a_world_can_consolidate_training_once_and_never_undo_or_sell_it() {
    let old = Held::parse("skills individual").expect("original weapons");
    let new = Held::parse("skills consolidated").expect("combined weapons");
    assert_eq!(old.to_string(), "skills individual");
    assert_eq!(new.to_string(), "skills consolidated");
    let change = becomes(old, Some(new), 0);
    let first = layer("2012-02-change", vec![change.clone()]);
    assert_eq!(
        MemContent::new()
            .migrations(first.clone())
            .db()
            .get_world_migrations(),
        std::slice::from_ref(&first)
    );
    for bad in [
        becomes(old, None, 0),
        becomes(new, None, 0),
        becomes(new, Some(old), 0),
        becomes(old, Some(new), 5),
        becomes(Held::Spell(1), Some(old), 0),
    ] {
        assert!(layer("2012-02-change", vec![bad]).check().is_err());
    }
    assert!(WorldContent::default()
        .to_pack_keyed(
            [0; 16],
            None,
            None,
            &[],
            &[first, layer("2012-03-again", vec![change])]
        )
        .is_err());
}

#[test]
fn earlier_training_changes_have_one_direction_and_can_each_occur_once() {
    let mut layers = Vec::new();
    for (old, new) in [
        ("skills appraisal", "skills tinkering"),
        ("skills specialization-xp", "skills specialization-ranks"),
        ("skills without-salvaging", "skills salvaging"),
        ("skills individual", "skills consolidated"),
    ] {
        let item = Held::parse(old).expect(old);
        let target = Held::parse(new).expect(new);
        assert_eq!(item.to_string(), old);
        assert_eq!(target.to_string(), new);
        assert!(item.check_target(None).is_err());
        assert!(target.check_target(None).is_err());
        assert!(target.check_target(Some(item)).is_err());
        assert!(item.check_target(Some(Held::Spell(1))).is_err());
        let change = becomes(item, Some(target), 0);
        let entry = layer(old, vec![change.clone()]);
        entry.check().expect("supported conversion");
        layers.push(entry);
        LayerMigrations::check_sequence(&layers).expect("distinct changes");
        let duplicate = layer("repeated", vec![change]);
        assert!(LayerMigrations::check_sequence(layers.iter().chain([&duplicate])).is_err());
    }
    let mixed = becomes(layers[0].migrations[0].item, layers[1].migrations[0].to, 0);
    assert!(layer("mixed", vec![mixed]).check().is_err());
}

#[test]
fn only_unambiguous_room_ranges_with_matching_destinations_can_move() {
    let swap = |from: &str, to: &str| {
        becomes(
            Held::parse(from).expect(from),
            Some(Held::parse(to).expect(to)),
            0,
        )
    };
    let from = "rooms 00070100-000701FF";
    let to = "rooms 89040100-890401FF shift 0 -20 0";
    let keep = swap(from, to);
    assert_eq!(keep.item.to_string(), from);
    assert_eq!(keep.to.unwrap().to_string(), to);
    let adjacent = swap("rooms 00070200-00070203", "rooms 000701AA at 70 -60 0");
    let good = layer("move", vec![keep.clone(), adjacent]);
    good.check().unwrap();
    let w = MemContent::new().migrations(good.clone());
    assert_eq!(w.db().get_world_migrations(), [good]);
    let bad = swap("rooms 000701FF-00070205", "rooms 000702FF-00070305");
    assert!(layer("two", vec![bad, keep.clone()])
        .check()
        .unwrap_err()
        .contains("overlap"));
    for bad in [
        "rooms 00070001",
        "rooms 0007FFFE",
        "rooms 0007FFFF",
        "rooms 00070200-000701FE",
        "rooms 000701FE-00080232",
        "rooms 00070100 shift 4 2",
        "rooms 00070100 at 0 12 32768",
        "rooms 00070100 shift 1.4 0 0",
        "rooms nope",
        "rooms 70100",
    ] {
        assert!(Held::parse(bad).is_none(), "{bad}");
    }
    for target in [
        "rooms 00070200",
        "rooms 00070200-000702FF at 0 0 0",
        "spell 1",
        from,
    ] {
        assert!(
            keep.item.check_target(Held::parse(target)).is_err(),
            "{target}"
        );
    }
    assert!(keep.item.check_target(None).is_err());
    assert!(keep.to.unwrap().check_target(Some(keep.item)).is_err());
}

#[test]
fn a_held_thing_reads_from_the_form_a_worlds_files_name_it_in() {
    assert_eq!(Held::parse("weenie 4001"), Some(Held::Weenie(4001)));
    assert_eq!(Held::parse(" spell  12 "), Some(Held::Spell(12)));
    assert_eq!(Held::parse("spawn 0x7A9B4001"), None);
    assert_eq!(Held::parse("weenie"), None);
    assert_eq!(Held::Weenie(4001).to_string(), "weenie 4001");
}
