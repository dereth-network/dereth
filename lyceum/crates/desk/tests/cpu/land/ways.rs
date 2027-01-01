//! A dungeon is found by its name or its number, says what leads into it and out of it; and
//! whatever says where something is in the world is a press away from the map.

use dereth_primitives::DataId;
use egui::{Key, Modifiers};
use lyceum_annals::Read;

use crate::land::files::of;
use crate::land::map::{gates, map, press, says, stands};
use crate::small::{asks, at, open_on, rest, Scratch, Window};
use crate::toy::Toy;

/// Two of the same name; a way into the vault that stands by the axes, and one out of it to the
/// camp, which guards the smith in the village. Charms to a well that nothing else names, to the
/// vault, and one that is of no sort which takes anyone anywhere.
const MORE: &str = r#"
[[thing]]
class = 30
string.Name = "A Ruin"
way.Out = { cell = 0x30300100, at = [10.0, 10.0, 0.0] }
[[thing]]
class = 31
string.Name = "A Ruin"
way.Out = { cell = 0x50500100, at = [10.0, 10.0, 0.0] }
[[spot]]
guid = 0x71010010
cell = 0x10100032
class = 24
at = [155.0, 45.0, 20.0]
[[spot]]
guid = 0x71010011
cell = 0x10100102
class = 23
at = [40.0, 50.0, -30.0]
guards = 0x71010001
[[charm]]
id = 1
name = "To the Dry Well"
cell = 0x60600100
at = [10.0, 10.0, 0.0]
[[charm]]
id = 2
name = "To the Dry Well"
cell = 0x60600101
at = [20.0, 10.0, 0.0]
[[charm]]
id = 3
name = "Trap Door"
cell = 0x10100100
at = [10.0, 10.0, 0.0]
[[charm]]
id = 4
name = "Blessing"
cell = 0x10100100
at = [10.0, 10.0, 0.0]
"#;

/// The files' table of charms, each a number and its sort.
fn charms(all: &[(u32, u32)]) -> Vec<u8> {
    let count = u32::try_from(all.len()).expect("a few");
    let mut out = [SPELLS.0, count].map(u32::to_le_bytes).concat();
    for (id, sort) in all {
        // Nothing is said of one but its sort, thirteen numbers after its number.
        let mut one = [0; 33];
        (one[0], one[14]) = (*id, *sort);
        out.extend(one.iter().flat_map(|n: &u32| n.to_le_bytes()));
    }
    // There are no sets of them.
    out.extend([0; 4]);
    out
}

/// Where the files have it.
const SPELLS: DataId = DataId(0x0E00_000E);

fn world() -> (Scratch, Window) {
    let s = Scratch::new();
    stands(&s);
    gates(&s);
    s.put("small/base/more.toml", MORE);
    let mut toy = Toy::village();
    toy.put_dungeon(0x7171);
    toy.put_portal(SPELLS, charms(&[(1, 8), (2, 8), (3, 8), (4, 9)]));
    let w = open_on(&s, Some(of(&s, &toy)));
    (s, w)
}

/// Shows `item` at the right, beside a list.
fn chosen(w: &mut Window, item: &str) {
    at(w, 0, &lyceum_desk::Page::list("kind:thing"));
    let room = w.app_mut().room_mut().expect("the world is open");
    let of = room.picture().view().item(item);
    room.choose(of.unwrap_or_else(|| panic!("there is no {item}")));
    rest(w);
}

/// What is at the right.
fn thing(w: &Window) -> String {
    let room = w.app().room().expect("the world is open");
    let item = room.thing().expect("something is chosen");
    room.picture().view().item_name(item).to_owned()
}

/// Types `text` in the box over the page in the place of what is there.
fn types(w: &mut Window, text: &str) {
    w.key_with(Modifiers::COMMAND, Key::F);
    w.key_with(Modifiers::COMMAND, Key::A);
    w.type_text(text);
    rest(w);
}

#[test]
fn a_dungeon_is_found_by_its_name_or_by_its_number() {
    let (_s, mut w) = world();
    at(&mut w, 0, &map(""));
    // Of several that have the name all but one are told by their landblocks.
    types(&mut w, "ruin");
    let all = ["A Ruin", "Dungeon 3030", "A Ruin (5050)"];
    assert!(all.iter().all(|n| w.has(n)), "{:?}", w.names());
    w.click("A Ruin (5050)");
    rest(&mut w);
    assert!(
        says(&w, "A Ruin (5050)") && w.has("Exit Dungeon"),
        "{:?}",
        w.names()
    );
    // One that has the name alone is asked for by it.
    types(&mut w, "vau");
    w.click("The Vault");
    rest(&mut w);
    assert!(says(&w, "The Vault (1010)") && w.has("Map: in The Vault"));
    // By its number it is offered with its name, and one that has none as well.
    types(&mut w, "5050");
    assert!(w.has("A Ruin (5050)"), "{:?}", w.names());
    types(&mut w, "7070");
    w.click("Landblock 7070");
    rest(&mut w);
    assert!(
        w.has("Map: in 7070") && !w.has("Exit Dungeon"),
        "{:?}",
        w.names()
    );
    // The files say that one in which nothing stands is a dungeon.
    asks(&mut w, "in:7171");
    assert!(
        says(&w, "Dungeon 7171") && w.has("Exit Dungeon"),
        "{:?}",
        w.names()
    );
    assert!(w.has("No known entrances"));
}

#[test]
fn what_says_where_it_is_is_a_press_away_from_the_map() {
    let (_s, mut w) = world();
    // Where a gate leads, on the land.
    chosen(&mut w, "thing 20");
    assert!(says(&w, "Ash Vale, "), "{:?}", w.names());
    w.click("Show on Map");
    rest(&mut w);
    assert_eq!(thing(&w), "thing 20", "the gate is still at the right");
    assert_eq!(press(&mut w, (0.0, 0.0)), "spot 0x71010001");
    // And beneath it.
    chosen(&mut w, "thing 24");
    w.click("Show on Map");
    rest(&mut w);
    assert!(says(&w, "The Vault (1010)") && w.has("Exit Dungeon"));
    assert_eq!(press(&mut w, (0.0, 10.0)), "spot 0x71010007");
    // What stands somewhere is chosen where it stands, by its own cell and by what names it.
    chosen(&mut w, "spot 0x71010002");
    w.click("Show on Map");
    rest(&mut w);
    assert_eq!(press(&mut w, (0.0, 0.0)), "spot 0x71010002");
}

#[test]
fn a_command_shows_where_a_thing_leads() {
    let (_s, mut w) = world();
    let leads = |w: &mut Window| {
        w.key_with(Modifiers::COMMAND, Key::K);
        w.type_text("show destination").key(Key::Enter);
        rest(w);
    };
    chosen(&mut w, "thing 24");
    leads(&mut w);
    assert!(says(&w, "The Vault (1010)") && w.has("Exit Dungeon"));
    // A sword leads nowhere, and what only stands somewhere doesn't either.
    for item in ["thing 2", "spot 0x71010002"] {
        chosen(&mut w, item);
        leads(&mut w);
        assert!(!w.has("World map"), "{item}: {:?}", w.names());
        w.key(Key::Escape);
    }
}

#[test]
fn a_name_of_what_stands_somewhere_leads_to_it() {
    let (_s, mut w) = world();
    chosen(&mut w, "spot 0x71010011");
    // Its own cell is in the vault, and whom it guards stands in the village.
    let links = w.all("Show on Map");
    assert_eq!(links.len(), 2, "{:?}", w.names());
    let below = links
        .iter()
        .map(|r| r.center())
        .max_by(|a, b| a.y.total_cmp(&b.y));
    w.click(below.expect("there are two"));
    rest(&mut w);
    assert_eq!(thing(&w), "spot 0x71010001");
    assert!(!w.has("Exit Dungeon"));
}

#[test]
fn a_dungeon_says_what_leads_into_it_and_where_one_gets_from_it() {
    let (_s, mut w) = world();
    at(&mut w, 0, &map(""));
    asks(&mut w, "the vault");
    assert!(w.has("Entrances:") && w.has("Exits:"), "{:?}", w.names());
    // The camp is what one gets to by the gate within.
    let way = |w: &Window, name: &str| -> String {
        let all = w.names();
        let one = all.iter().find(|n| n.starts_with(name));
        one.unwrap_or_else(|| panic!("no {name} in {all:?}"))
            .to_owned()
    };
    let out = way(&w, "Far Camp, ");
    w.click(out.as_str());
    rest(&mut w);
    assert!(!w.has("Exit Dungeon"), "{:?}", w.names());
    // And the way in stands beside the axes, where the mill is nearer than the village.
    asks(&mut w, "the vault");
    let into = way(&w, "Mill, ");
    w.click(into.as_str());
    rest(&mut w);
    assert_eq!(thing(&w), "spot 0x71010010");
    assert!(!w.has("Exit Dungeon"));
    // What nothing stands as is shown for what it is; and where nothing leads, that is said.
    asks(&mut w, "lost hole");
    w.click("Lost Hole (not placed)");
    rest(&mut w);
    assert_eq!(thing(&w), "thing 25");
    assert!(!w.has("Exits:"));
}

#[test]
fn a_dungeon_that_only_a_spell_names_is_found_and_says_which_it_is() {
    let (_s, mut w) = world();
    at(&mut w, 0, &map(""));
    types(&mut w, "well");
    w.click("Dry Well (6060)");
    rest(&mut w);
    assert!(
        says(&w, "Dry Well (6060)") && w.has("Exit Dungeon"),
        "{:?}",
        w.names()
    );
    // Two are called the same: both are listed.
    w.click("To the Dry Well (2 charms)");
    rest(&mut w);
    assert!(
        w.has("2 results") && w.has("ID, row 2") && says(&w, "Charm 1"),
        "{:?}",
        w.names()
    );
    // One is shown for what it is, beside the ways that stand somewhere.
    at(&mut w, 0, &map(""));
    asks(&mut w, "the vault");
    assert!(!says(&w, "Blessing"), "{:?}", w.names());
    w.click("Trap Door (charm)");
    rest(&mut w);
    assert_eq!(thing(&w), "charm 3");
    assert!(w.has("Exit Dungeon"), "the map is still there");
}
