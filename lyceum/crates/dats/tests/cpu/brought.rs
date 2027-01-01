use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use dereth_artwork::own::{Own, PackFiles, UpdateAt};
use dereth_artwork::symbol::Kind;
use dereth_primitives::DataId;
use lyceum_dats::{File, Whose};

use crate::toy::World;

const PLAIN: &str = "[[surface]]\nname = \"plain\"\ntype = 1\ncolor = 0xFF804020\n";
const PLAIN_AT: DataId = DataId(0x0800_22D3);

/// A world of six months whose third brings the rows `rows`, its one surface numbered.
fn brings(rows: &str) -> Own {
    let updates = ["a", "b", "c", "d", "e", "f"].map(|id| UpdateAt { id, packs: &[] });
    let mut own = Own::read(updates, Path::new("nowhere/world.lock")).unwrap();
    let text = Arc::from(rows.as_bytes());
    let files = BTreeMap::from([("records/looks.toml".to_owned(), text)]);
    own.put("c", "looks", PackFiles::new(Path::new("looks"), files))
        .unwrap();
    own.lock
        .insert(Kind::Surface, "looks:plain", PLAIN_AT.raw());
    own
}

/// Behaviour: edit-content.artwork.what-an-update-brings-is-seen-from-its-month-on
#[test]
fn what_a_world_brings_is_in_its_month_and_the_later_ones_in_either_layout() {
    let world = World::new("dats-brought");
    let months = world.months(world.places());
    months.want(&[0, 1, 2, 3, 4, 5]);
    months.wait();
    let learned = months.index();
    months.bring(brings(PLAIN));
    let own = |at: usize| months.own(at).unwrap().unwrap();
    for at in 0..6 {
        let month = own(at);
        assert_eq!(month.has(File::Portal, PLAIN_AT), at >= 2, "{at}");
        assert_eq!(month.read(File::Portal, PLAIN_AT).is_some(), at >= 2);
        let all: Vec<DataId> = month.all(File::Portal).collect();
        assert!(all.is_sorted(), "{all:?}");
        assert_eq!(all.contains(&PLAIN_AT), at >= 2);
    }
    // Two months of one pair differ in it only where one has it.
    let portal = |a: usize, b: usize| own(a).differs(&own(b)).unwrap().portal;
    assert!(portal(1, 2).contains(&PLAIN_AT));
    assert!(!portal(2, 3).contains(&PLAIN_AT));
    // The month it comes in is known, and what the months changed is as it was learned.
    let index = months.index();
    assert_eq!(index.had(File::Portal, PLAIN_AT), Some(vec![(2, 6)]));
    assert!((0..6).all(|at| index.month(at) == learned.month(at)));
    assert_ne!(index.version(), learned.version());
    // Nothing of it is kept for the next start.
    drop(months);
    let again = world.months(world.places());
    assert_eq!(again.index().had(File::Portal, PLAIN_AT), Some(vec![]));
    assert!(!again.own(3).unwrap().unwrap().has(File::Portal, PLAIN_AT));
}

#[test]
fn a_month_shows_what_is_brought_to_it_on_the_nearest_files_too() {
    let world = World::new("dats-brought-near");
    let months = world.months(world.places());
    months.bring(brings(PLAIN));
    months.want(&[0]);
    months.wait();
    let (month, whose) = months.nearest(3).unwrap();
    assert_eq!(whose, Whose::Month(0));
    assert!(month.has(File::Portal, PLAIN_AT));
    let (first, _) = months.nearest(0).unwrap();
    assert!(!first.has(File::Portal, PLAIN_AT));
}

#[test]
fn a_month_is_made_again_only_when_what_is_brought_to_it_changed() {
    let world = World::new("dats-brought-again");
    let months = world.months(world.places());
    months.want(&[2]);
    months.wait();
    let own = || months.own(2).unwrap().unwrap();
    months.bring(brings(PLAIN));
    let first = own();
    assert!(Arc::ptr_eq(&first, &own()));
    months.bring(brings(PLAIN));
    assert!(Arc::ptr_eq(&first, &own()), "the same is brought");
    months.bring(brings(&PLAIN.replace("80", "20")));
    let second = own();
    let read = |m: &lyceum_dats::Month| m.read(File::Portal, PLAIN_AT);
    assert_ne!(read(&first), read(&second));
    months.bring(Own::default());
    assert_eq!(read(&own()), None);
}

#[test]
fn what_can_not_be_made_is_said_and_the_rest_is_shown() {
    let world = World::new("dats-brought-wrong");
    let months = world.months(world.places());
    months.want(&[2]);
    months.wait();
    let lost = "[[surface]]\nname = \"lost\"\ntype = 1\ncolor = 0xFF000000\n";
    months.bring(brings(&format!("{PLAIN}{lost}")));
    let brought = months.brought(2).unwrap().unwrap();
    assert_eq!((brought.len(), brought.wrong.len()), (1, 1));
    let said = brought.wrong[0].to_string();
    assert!(said.contains("looks:lost has no id"), "{said}");
    assert!(months.brought(1).unwrap().is_none());
}

#[test]
fn a_store_for_the_client_s_own_code_has_what_is_brought() {
    use dereth_primitives::asset::AssetSource as _;
    let world = World::new("dats-brought-store");
    let months = world.months(world.places());
    months.want(&[2]);
    months.wait();
    months.bring(brings(PLAIN));
    let month = months.own(2).unwrap().unwrap();
    let bytes = month.store().unwrap().read(PLAIN_AT).unwrap();
    assert_eq!(Some(bytes), month.read(File::Portal, PLAIN_AT));
}
