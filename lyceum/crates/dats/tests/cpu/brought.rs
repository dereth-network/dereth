use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use dereth_artwork::borrow::{self, Found};
use dereth_artwork::own::{Own, PackFiles, UpdateAt};
use dereth_artwork::symbol::Kind;
use dereth_pack::borrowed::Source;
use dereth_primitives::asset::ContainerEra;
use dereth_primitives::DataId;
use lyceum_dats::{File, Places, State, Whose};

use crate::toy::{gray, World, GRAY};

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

const GRAY_AT: DataId = DataId(0x0400_3210);

/// A world whose third month borrows the palette [`GRAY`], which is in the capture `from`.
fn borrows(from: &str) -> Own {
    let row = "[[borrowed]]\nname = \"gray\"\nfrom = \"elsewhere\"\nrecords = [0x04000010]\n";
    let mut own = brings(row);
    let open: Vec<_> = own.borrows("c").map(|(b, _)| b.item.clone()).collect();
    let found = |id: DataId| {
        let found = (id.raw() == GRAY).then(|| Found {
            bytes: gray(),
            era: ContainerEra::Classic,
            source: Source::Capture(from.to_owned()),
        });
        Ok(found)
    };
    for b in &open {
        let at = borrow::pin(b, &found).unwrap();
        own.lock.borrow_from(&b.symbol, at);
    }
    own.lock.insert(Kind::Palette, "looks:gray", GRAY_AT.raw());
    own
}

#[test]
fn what_a_month_borrows_is_read_from_the_capture_it_is_in() {
    let world = World::new("dats-borrowed");
    let months = world.months(world.places());
    months.want(&[1, 2]);
    months.wait();
    months.bring(borrows("portal-lent"));
    let has = |at: usize| months.own(at).unwrap().unwrap().has(File::Portal, GRAY_AT);
    assert_eq!((has(1), has(2)), (false, true));
    assert_eq!(months.borrowed(2), None);
    assert!(months.brought(2).unwrap().unwrap().wrong.is_empty());
}

#[test]
fn what_is_tried_over_a_month_has_what_it_borrows_too() {
    let world = World::new("dats-borrowed-tried");
    let months = world.months(world.places());
    months.want(&[2]);
    months.wait();
    let own = borrows("portal-lent");
    let month = months.own(2).unwrap().unwrap();
    assert!(!month.has(File::Portal, GRAY_AT));
    let (tried, wrong) = month.bringing(&own, "c", &months.lender(&own, "c"));
    assert!(wrong.is_empty(), "{wrong:?}");
    assert!(tried.has(File::Portal, GRAY_AT));
}

#[test]
fn a_capture_that_is_only_borrowed_from_is_got_when_it_is_asked_for() {
    let world = World::new("dats-borrowed-got");
    let months = world.months(world.places());
    months.want(&[1, 2]);
    months.wait();
    drop(months);
    // The months are kept, and the captures are gone.
    world.lose_captures();
    let host = world.host();
    let months = world.months(Places {
        captures: Vec::new(),
        net: Some(Arc::clone(&host) as _),
        ..world.places()
    });
    months.bring(borrows("portal-lent"));
    let bytes = world.packed("portal-lent");
    assert_eq!(months.state(2), State::Own, "its own files are here");
    assert_eq!(months.borrowed(2), Some(State::Needs { bytes }));
    assert_eq!(months.borrowed(1), None, "it borrows nothing yet");
    let brought = months.brought(2).unwrap().unwrap();
    assert!(brought.is_empty());
    assert!(
        brought.wrong[0].to_string().contains("portal-lent"),
        "{}",
        brought.wrong[0]
    );
    let made = months.made();
    assert_eq!(host.asked(), 0, "nobody asked for it");

    months.get(2);
    months.wait();
    assert_eq!(months.borrowed(2), None);
    assert_ne!(months.made(), made, "who shows the month looks again");
    let month = months.own(2).unwrap().unwrap();
    let read = month.read(File::Portal, GRAY_AT).unwrap();
    assert_eq!(read[8..], gray()[8..]);
    drop((month, months));
    // It is there for the next start.
    let again = world.months(Places {
        captures: Vec::new(),
        ..world.places()
    });
    again.bring(borrows("portal-lent"));
    assert_eq!(again.borrowed(2), None);
}

#[test]
fn a_capture_that_was_read_for_a_month_is_borrowed_from_in_the_store() {
    let world = World::new("dats-borrowed-kept");
    let host = world.host();
    let months = world.months(Places {
        captures: Vec::new(),
        net: Some(Arc::clone(&host) as _),
        ..world.places()
    });
    months.get(2);
    months.wait();
    let asked = host.asked();
    months.bring(borrows("portal-new"));
    assert_eq!(months.borrowed(2), None);
    assert!(months.own(2).unwrap().unwrap().has(File::Portal, GRAY_AT));
    assert_eq!(host.asked(), asked, "it isn't got again");
}

#[test]
fn what_is_borrowed_after_a_month_was_got_waits_until_a_person_asks_for_it() {
    let world = World::new("dats-borrowed-later");
    let host = world.host();
    let months = world.months(Places {
        captures: Vec::new(),
        net: Some(Arc::clone(&host) as _),
        ..world.places()
    });
    months.get(2);
    months.wait();
    assert_eq!(months.state(2), State::Own);
    let asked = host.asked();
    months.bring(borrows("portal-lent"));
    let bytes = world.packed("portal-lent");
    assert_eq!(months.borrowed(2), Some(State::Needs { bytes }));
    // Something else is asked for, and only that is got.
    months.want(&[0, 1, 2]);
    months.wait();
    assert_eq!(months.borrowed(2), Some(State::Needs { bytes }));
    assert_eq!(host.asked(), asked);
    months.get(2);
    months.wait();
    assert_eq!(months.borrowed(2), None);
}

#[test]
fn a_month_that_is_here_says_in_which_capture_a_thing_of_it_is() {
    let world = World::new("dats-borrowed-found");
    let months = world.months(world.places());
    months.want(&[0, 2]);
    months.wait();
    let own = borrows("portal-new");
    let (row, _) = own.borrows("c").next().unwrap();
    let expected = own.lock.borrowed("looks:gray").unwrap();
    assert_eq!(months.find(2, &row.item).as_ref(), Ok(expected));
    let none = months.find(0, &row.item).unwrap_err();
    assert!(none.contains("0x04000010"), "{none}");
    let none = months.find(3, &row.item).unwrap_err();
    assert_eq!(none, "its DAT files aren't on this computer");
}
