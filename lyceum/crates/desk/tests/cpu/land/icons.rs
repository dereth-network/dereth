//! The pictures of the files are seen where a world's values name them, and chosen from there.

use egui::{Key, Modifiers};
use lyceum_desk::{Page, Places};
use toml::Value;

use crate::land::files::{before, of, picture};
use crate::small::{acts, at, open, open_on, press, reads, rest, write, Scratch, Window, FORGED};
use crate::toy::Toy;

/// Both axes have the first, the sword the second with the star over it, the smith the third. The
/// spare is nobody's, and the wall is no icon by its size.
const AXE: u32 = 0x0600_1111;
const SWORD: u32 = 0x0600_2222;
const SMITH: u32 = 0x0600_3333;
const SPARE: u32 = 0x0600_4444;
const STAR: u32 = 0x0600_5555;
const WALL: u32 = 0x0600_6666;

/// The world's things have icons, which every month's files have.
fn world(s: &Scratch) -> Places {
    write(s);
    let has = |file: &str, name: &str, fields: &str| {
        let rows = std::fs::read_to_string(s.path().join(file)).expect("the rows");
        let name = format!("string.Name = \"{name}\"\n");
        s.put(file, &rows.replace(&name, &format!("{name}{fields}\n")));
    };
    let base = "small/base/rows.toml";
    has(base, "Short Axe", &format!("did.Icon = {AXE}"));
    let two = format!("did.Icon = {SWORD}\ndid.IconOverlay = {STAR}");
    has(base, "Long Sword", &two);
    has(base, "Ada the Smith", &format!("did.Icon = {SMITH}"));
    let forge = "small/patches/2001-01-forge/packs/own/rows.toml";
    has(forge, "Broad Axe", &format!("did.Icon = {AXE}"));
    let mut toy = Toy::village();
    for (id, side) in [
        (AXE, 32),
        (SWORD, 32),
        (SMITH, 32),
        (SPARE, 32),
        (STAR, 32),
        (WALL, 64),
    ] {
        let id = dereth_primitives::DataId(id);
        toy.put_portal(id, picture(id, side, [200, 60, 60]));
    }
    of(s, &toy)
}

/// The thing `item` in the month of the forge, and its form.
fn choose(w: &mut Window, item: &str) {
    at(w, FORGED, &Page::list("kind:thing"));
    let room = w.app_mut().room_mut().expect("the world is open");
    let item = room.picture().view().item(item).expect("it was read");
    room.choose(item);
    rest(w);
}

/// Which picture is the icon of `item` in that month.
fn icon(w: &Window, item: &str) -> Option<i64> {
    reads(w, item, "did.Icon", FORGED).and_then(|v| Value::as_integer(&v))
}

const CHOOSE: &str = "Change icon";

#[test]
fn an_icon_is_chosen_by_its_look_in_one_change_that_one_undo_takes_back() {
    let s = Scratch::new();
    let mut w = open_on(&s, Some(world(&s)));
    choose(&mut w, "thing 1");
    press(&mut w, CHOOSE);
    // Those of blades first, and of them the one that most have; the wall is none to choose.
    let all = [
        "Short Axe and 1 more",
        "Long Sword",
        "Ada the Smith",
        "Unused",
    ];
    for name in all {
        assert!(w.has(name), "{name}: {:?}", w.names());
    }
    let place = |name: &str| w.find(name).expect("it was seen");
    assert!(place(all[0]).min.x < place("Long Sword").min.x);
    assert!(place("Long Sword").max.y < place("Ada the Smith").min.y);
    assert!(w.has("0x06001111") && w.has("0x06004444") && !w.has("0x06006666"));
    // It begins at the one there is; the next is the sword's.
    w.key(Key::ArrowRight).key(Key::Enter);
    rest(&mut w);
    assert_eq!(icon(&w, "thing 1"), Some(SWORD.into()));
    assert_eq!(acts(&w), 1);
    assert!(!w.has("Unused"), "the sheet is closed");
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!((icon(&w, "thing 1"), acts(&w)), (Some(AXE.into()), 0));
    // Without the mouse there is a command for it.
    w.key_with(Modifiers::COMMAND, Key::K);
    w.type_text("change icon").key(Key::Enter);
    rest(&mut w);
    assert!(w.has("Unused"), "{:?}", w.names());
}

#[test]
fn a_few_letters_or_digits_find_a_picture() {
    let s = Scratch::new();
    let mut w = open_on(&s, Some(world(&s)));
    choose(&mut w, "thing 1");
    // Enter doesn't take what was there before the letters were looked for.
    press(&mut w, CHOOSE);
    w.busy(|w| {
        w.type_text("ada").key(Key::Enter);
    });
    rest(&mut w);
    assert_eq!(icon(&w, "thing 1"), Some(SMITH.into()));
    press(&mut w, CHOOSE);
    w.type_text("4444");
    rest(&mut w);
    assert!(w.has("Unused") && !w.has("Short Axe and 1 more"));
    w.key(Key::Enter);
    rest(&mut w);
    assert_eq!(icon(&w, "thing 1"), Some(SPARE.into()));
    // Escape lets go of what is typed, and then of the sheet, and nothing is changed.
    press(&mut w, CHOOSE);
    w.type_text("ada").key(Key::Escape);
    rest(&mut w);
    assert!(w.has("0x06005555"), "all of them are there again");
    w.key(Key::Escape);
    rest(&mut w);
    assert!(!w.has("0x06005555"));
    assert_eq!((icon(&w, "thing 1"), acts(&w)), (Some(SPARE.into()), 1));
}

#[test]
fn what_is_over_an_icon_is_chosen_from_its_own_line() {
    let s = Scratch::new();
    let mut w = open_on(&s, Some(world(&s)));
    choose(&mut w, "thing 2");
    let names = w.names();
    let line = names
        .iter()
        .find(|n| n.starts_with("Change") && n.contains("Overlay"));
    let line = line.expect("the overlay is seen in its line").clone();
    press(&mut w, &line);
    // The star is over the sword; no other thing has anything there.
    assert!(w.has("Long Sword") && !w.has("Short Axe and 1 more"));
    w.type_text("1111");
    rest(&mut w);
    w.key(Key::Enter);
    rest(&mut w);
    let over = reads(&w, "thing 2", "did.IconOverlay", FORGED);
    assert_eq!(over, Some(Value::Integer(AXE.into())));
    assert_eq!(icon(&w, "thing 2"), Some(SWORD.into()));
}

#[test]
fn without_files_there_is_the_number_and_no_picture_to_press() {
    let s = Scratch::new();
    world(&s);
    let mut w = open(&s);
    choose(&mut w, "thing 1");
    assert!(w.has("0x06001111"), "{:?}", w.names());
    assert!(!w.names().iter().any(|n| n.starts_with("Change Icon")));
}

#[test]
fn nobody_reads_the_files_for_a_list_without_pictures() {
    let s = Scratch::new();
    let mut places = world(&s);
    before(&s, &mut places, &Toy::village());
    let mut w = open_on(&s, Some(places));
    at(&mut w, FORGED, &Page::list("kind:saying"));
    assert!(!s.path().join("store").exists());
    at(&mut w, FORGED, &Page::list("kind:thing"));
    assert!(s.path().join("store").exists());
}
