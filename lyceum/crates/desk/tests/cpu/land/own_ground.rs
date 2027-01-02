//! The land of a world that begins at a month of another: where the window leads to change it.

use std::sync::{Arc, Mutex};

use egui::{vec2, Key, Modifiers, Pos2};
use lyceum_desk::{Desk, Land, Opening, Page, Room};

use crate::land::files::{of, village};
use crate::land::map::{is_at, show, stands};
use crate::small::{
    acts, at, open_as, opening, press, read_at, reads, rest, Scratch, Window, FORGED,
};
use crate::toy::Toy;

/// The month of the world's own, after the forge.
const MINE: usize = 2;
const SMITH: &str = "spot 0x71010001";

/// A world of its own after the small one's forge, where things stand in the village.
fn mine(s: &Scratch) -> Opening {
    stands(s);
    let small = "small/world.toml";
    let text = std::fs::read_to_string(s.path().join(small)).unwrap();
    s.put(small, &format!("key = \"small\"\n{text}"));
    s.put(
        "mine/world.toml",
        "format_version = 1\nkey = \"mine\"\nlineage = [\"2001-02-mine\"]\n[from]\n\
         world = \"../small/world.toml\"\nkey = \"small\"\ntitle = \"Small\"\n\
         month = \"2001-01-forge\"\n",
    );
    s.put(
        "mine/patches/2001-02-mine/patch.toml",
        "id = \"2001-02-mine\"\ntitle = \"Mine\"\ndate = \"2001-02-01\"\n\
         after = \"2001-01-forge\"\npacks = []\n",
    );
    let from = s.path().join("mine/world.toml");
    Opening {
        open: Arc::new(move |far| read_at(&from, far)),
        root: s.path().join("mine"),
        files: Some(village(s)),
        ..opening(s)
    }
}

/// The point of the window so many meters to the east and the north of the map's middle.
fn by(w: &Window, east: f32, north: f32) -> Pos2 {
    let rect = w.find("World map").expect("a map is shown");
    rect.center() + vec2(east, -north) * rect.height() / 40.0
}

#[test]
fn the_land_of_the_worlds_own_month_is_changed_in_the_other_window_at_the_place_pressed() {
    let s = Scratch::new();
    let asked: Arc<Mutex<Vec<Land>>> = Arc::default();
    let hears = Arc::clone(&asked);
    let mut w = open_as(Opening {
        lands: Some(Arc::new(move |land| {
            let mut asked = hears.lock().unwrap();
            asked.push(*land);
            match asked.len() {
                1 => Ok(false),
                2 => Ok(true),
                _ => Err("the disk is full".to_owned()),
            }
        })),
        ..mine(&s)
    });
    show(&mut w, SMITH, MINE);
    // On the ground beside the smith, and on the smith.
    let on = by(&w, 3.0, -4.0);
    w.right_click(on).click("Edit Land Here");
    rest(&mut w);
    assert!(w.has("Opening Edit Land & Dungeons…"), "{:?}", w.names());
    let on = by(&w, 0.0, 0.0);
    w.right_click(on).click("Edit Land Here");
    rest(&mut w);
    let near = |n: usize, to: [f64; 2]| {
        let land = asked.lock().unwrap()[n];
        let at = land.at.expect("where it was pressed");
        let off = (at[0] - to[0]).abs().max((at[1] - to[1]).abs());
        assert!(land.block == 0x1010 && off < 0.5, "{land:?}");
    };
    near(0, [143.0, 36.0]);
    near(1, [140.0, 40.0]);
    // What stops it is said.
    let on = by(&w, 3.0, -4.0);
    w.right_click(on).click("Edit Land Here");
    rest(&mut w);
    let why = "Couldn't open Edit Land & Dungeons: the disk is full";
    assert!(w.has(why), "{:?}", w.names());
    // The months before are the other world's.
    show(&mut w, SMITH, FORGED);
    let on = by(&w, 3.0, -4.0);
    w.right_click(on);
    assert!(!w.has("Edit Land Here"), "{:?}", w.names());
    let says = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(says(&w, "Not editable in this month."), "{:?}", w.names());
}

#[test]
fn a_world_that_begins_in_no_other_leads_to_no_land_editor() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_as(Opening {
        files: Some(village(&s)),
        lands: Some(Arc::new(|_| Ok(true))),
        ..opening(&s)
    });
    show(&mut w, SMITH, FORGED);
    let on = by(&w, 3.0, -4.0);
    w.right_click(on);
    assert!(!w.has("Edit Land Here"));
    let says = |what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(says("in a world of your own, with Edit Land & Dungeons."));
}

const PATCH: &str = "mine/patches/2001-02-mine/patch.toml";
const PACK: &str = "mine/patches/2001-02-mine/packs";

/// Another program saves the land of the world's own month in a pack of its own, which is new.
fn a_pack_of_land(s: &Scratch) {
    s.put(
        &format!("{PACK}/land/edits/landblocks/1010.toml"),
        "[[vertex]]\nat = [1, 1]\nheight = 9\n",
    );
    s.put(&format!("{PACK}/land/pack.toml"), "name = \"land\"\n");
    let patch = std::fs::read_to_string(s.path().join(PATCH)).unwrap();
    s.put(PATCH, &patch.replace("packs = []", "packs = [\"land\"]"));
}

/// How many packs the world was read with that are its own.
fn packs(d: &Desk) -> usize {
    let world = d.room().map(|r| &r.world().annals);
    world.map_or(0, |a| a.layers[MINE].packs.len())
}

/// Types `text` over the damage of the second of the blades, and is still at it.
fn types(w: &mut Window, text: &str) {
    at(w, MINE, &Page::list("weapon skill = axe"));
    w.click("Damage, row 2").type_text(text);
}

#[test]
fn a_pack_the_other_window_saves_first_is_read_by_itself_and_unsaved_changes_stay() {
    let s = Scratch::new();
    let mut w = open_as(mine(&s));
    types(&mut w, "7");
    w.key(Key::Enter);
    rest(&mut w);
    assert_eq!((acts(&w), packs(w.app())), (1, 0));
    // Nothing is taken from under what is being typed.
    types(&mut w, "8");
    a_pack_of_land(&s);
    w.wait_for("the other window to be heard", |d| {
        d.room().is_some_and(Room::is_outgrown)
    });
    assert!(packs(w.app()) == 0 && !w.app().is_waiting());
    w.key(Key::Enter);
    w.wait_for("the world to be read again", |d| {
        packs(d) == 1 && !d.is_waiting()
    });
    rest(&mut w);
    let damage = reads(&w, "thing 1", "int.Damage", MINE);
    assert_eq!(damage, Some(toml::Value::Integer(8)));
    // It is saved beside the land, which has changed once more.
    s.put(
        &format!("{PACK}/land/edits/landblocks/1111.toml"),
        "[[vertex]]\nat = [1, 1]\nheight = 9\n",
    );
    w.key_with(Modifiers::COMMAND, Key::S);
    w.wait_for("the world to be saved", |d| {
        let acts = d.room().map(|r| r.picture().work.acts().len());
        !d.is_waiting() && acts == Some(0)
    });
    let told = "Another program changed this world.";
    w.come_back();
    rest(&mut w);
    assert!(!w.has(told), "{:?}", w.names());
}

/// Another program saves land in the month's own pack, which is there.
fn saves(s: &Scratch, block: &str, edits: &str) {
    let path = format!("{PACK}/land/edits/landblocks/{block}.toml");
    s.put(&path, edits);
}

const HILL: &str = "[[vertex]]\nat = [1, 1]\nheight = 9\n";

#[test]
fn an_update_lists_the_land_it_changes_by_place_and_its_dungeons_and_leads_there() {
    let s = Scratch::new();
    let opening = mine(&s);
    a_pack_of_land(&s);
    saves(&s, "1011", HILL);
    saves(&s, "7070", HILL);
    saves(&s, "019E", "[dungeon]\nname = \"Deep Hall\"\n");
    let mut w = open_as(opening);
    at(&mut w, MINE, &Page::Month);
    assert!(w.has("Land changes (4 landblocks)"), "{:?}", w.names());
    assert!(w.has("Dungeon: Deep Hall (019E)"), "{:?}", w.names());
    let says = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(says(&w, "2 landblocks near"), "{:?}", w.names());
    assert!(says(&w, "Landblock 7070 at"), "{:?}", w.names());
    // What is saved while the page is shown is listed too.
    let land = w.app().room().map(Room::land);
    saves(&s, "7171", "[dungeon]\nname = \"Low Hall\"\n");
    w.wait_for("the new dungeon to be seen", |d| {
        d.room().map(Room::land) != land
    });
    rest(&mut w);
    assert!(w.has("Dungeon: Low Hall (7171)"), "{:?}", w.names());
    w.click("Dungeon: Deep Hall (019E)");
    rest(&mut w);
    assert!(w.has("World map"), "{:?}", w.names());
    assert!(says(&w, "019E"), "{:?}", w.names());
    // The months before tell what their files changed.
    at(&mut w, FORGED, &Page::Month);
    assert!(!says(&w, "Land changes"), "{:?}", w.names());
}

/// The land around the smith, at so many of the heights the files count in, which are two meters
/// each: it was at ten.
fn raised(to: u8) -> String {
    format!("[[vertex]]\nat = [5, 1]\nto = [7, 2]\nheight = {to}\n")
}

/// Saves the land around the smith so and waits until the window has it.
fn raises(s: &Scratch, w: &mut Window, to: u8) {
    let land = w.app().room().map(Room::land);
    saves(s, "1010", &raised(to));
    w.wait_for("the land to be seen", |d| d.room().map(Room::land) != land);
    rest(w);
}

/// Puts down a long sword so many meters to the east and the north of the smith.
fn puts(w: &mut Window, east: f32, north: f32) {
    at(w, MINE, &Page::list("kind:thing long sword"));
    w.right_click("Name, row 1").click("Place on Map");
    rest(w);
    let on = by(w, east, north);
    w.click(on);
    rest(w);
}

#[test]
fn the_map_stands_on_the_land_as_the_other_window_saved_it_last() {
    let s = Scratch::new();
    let opening = mine(&s);
    a_pack_of_land(&s);
    saves(&s, "1010", &raised(12));
    let mut w = open_as(opening);
    show(&mut w, SMITH, MINE);
    puts(&mut w, -10.0, 0.0);
    assert!(is_at(&w, "spot 0x71010800", MINE, [130.0, 40.0, 24.0]));
    raises(&s, &mut w, 13);
    puts(&mut w, -10.0, 5.0);
    assert!(is_at(&w, "spot 0x71010801", MINE, [130.0, 45.0, 26.0]));
    assert_eq!(acts(&w), 2);
    // The page tells what was done to it.
    at(&mut w, MINE, &Page::Month);
    let says = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(w.has("Land changes (1 landblock)"), "{:?}", w.names());
    assert!(says(&w, "Terrain height changed"), "{:?}", w.names());
}

#[test]
fn what_hangs_over_changed_ground_is_listed_and_put_on_it_all_or_some() {
    let s = Scratch::new();
    let opening = mine(&s);
    a_pack_of_land(&s);
    saves(&s, "1010", &raised(12));
    // Something else is wrong: what it sells isn't there.
    let smith = "[[thing]]\nclass = 8\ntype = \"Smith\"\nstring.Name = \"Cy\"\n\
                 wares = [{ class = 77, many = 1 }]\n";
    s.put(&format!("{PACK}/land/things.toml"), smith);
    let mut w = open_as(opening);
    let sword = "spot 0x71010003";
    let guard = "spot 0x71010004";
    let deep = "spot 0x71010007";
    at(&mut w, MINE, &Page::Month);
    let says = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    // The link on the month's page leads to these alone.
    assert!(w.has("6 placements off the ground"), "{:?}", w.names());
    w.click("6 placements off the ground");
    rest(&mut w);
    assert_eq!(w.app().room().map(Room::page), Some(Page::Wrong));
    let other = "Cy (thing 8)";
    assert!(!says(&w, other), "{:?}", w.names());
    w.click("All");
    rest(&mut w);
    assert!(says(&w, other), "{:?}", w.names());
    let words = "4.0 m below the ground, changed by this update";
    assert!(says(&w, words), "{:?}", w.names());
    // One of them alone, on the map.
    show(&mut w, sword, MINE);
    let on = by(&w, 0.0, 0.0);
    w.right_click(on).click("Put on the Ground");
    rest(&mut w);
    assert!(is_at(&w, sword, MINE, [160.0, 40.0, 24.0]));
    assert!(is_at(&w, SMITH, MINE, [140.0, 40.0, 20.0]));
    let on = by(&w, 0.0, 0.0);
    w.right_click(on);
    assert!(!w.has("Put on the Ground"), "it stands there");
    w.key(Key::Escape);
    // And all the others.
    at(&mut w, MINE, &Page::Wrong);
    press(&mut w, "Put All on the Ground");
    assert!(is_at(&w, SMITH, MINE, [140.0, 40.0, 24.0]));
    assert!(is_at(&w, guard, MINE, [110.0, 90.0, 20.0]));
    assert!(is_at(&w, deep, MINE, [50.0, 50.0, -30.0]));
    assert!(!says(&w, "the ground, changed by"), "{:?}", w.names());
    assert_eq!(acts(&w), 2);
    // The month before is as it was.
    assert!(is_at(&w, SMITH, FORGED, [140.0, 40.0, 20.0]));
    // The land moves once more, under what was put on it.
    raises(&s, &mut w, 9);
    at(&mut w, MINE, &Page::Wrong);
    w.key(Key::F5);
    rest(&mut w);
    let words = "6.0 m above the ground, changed by this update";
    assert!(says(&w, words), "{:?}", w.names());
}

#[test]
fn what_is_in_the_door_of_a_building_stays_there_when_the_ground_rises_around_it() {
    let s = Scratch::new();
    let opening = mine(&s);
    // The house is ten meters each way around (100, 100), and the guard is outside.
    let door = "[[spot]]\nguid = 0x71010020\ncell = 0x10100025\nclass = 2\n\
                at = [104.9, 100.0, 20.0]\n";
    s.put("small/patches/2001-01-forge/packs/own/door.toml", door);
    a_pack_of_land(&s);
    let hill = "[[vertex]]\nat = [3, 3]\nto = [5, 5]\nheight = 12\n";
    saves(&s, "1010", hill);
    let mut w = open_as(opening);
    at(&mut w, MINE, &Page::Month);
    press(&mut w, "2 placements off the ground");
    let says = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    // The guard, and the nest at the foot of the hill.
    for outside in ["spot 0x71010004", "spot 0x71010006"] {
        assert!(says(&w, outside), "{:?}", w.names());
    }
    assert!(!says(&w, "spot 0x71010020"), "{:?}", w.names());
}

#[test]
fn what_was_put_down_on_a_hill_that_is_then_lowered_hangs_also_once_it_is_saved() {
    let s = Scratch::new();
    let opening = mine(&s);
    a_pack_of_land(&s);
    saves(&s, "1010", &raised(13));
    let mut w = open_as(opening);
    show(&mut w, SMITH, MINE);
    puts(&mut w, -10.0, 0.0);
    w.key_with(Modifiers::COMMAND, Key::S);
    w.wait_for("the world to be saved", |d| {
        let acts = d.room().map(|r| r.picture().work.acts().len());
        !d.is_waiting() && acts == Some(0)
    });
    rest(&mut w);
    raises(&s, &mut w, 11);
    let new = "spot 0x71010800";
    show(&mut w, new, MINE);
    let on = by(&w, 0.0, 0.0);
    w.right_click(on).click("Put on the Ground");
    rest(&mut w);
    assert!(is_at(&w, new, MINE, [130.0, 40.0, 22.0]));
}

#[test]
fn what_was_put_on_a_hill_hangs_also_when_the_world_is_read_again_as_it_is_lowered() {
    let s = Scratch::new();
    let opening = mine(&s);
    a_pack_of_land(&s);
    saves(&s, "1010", &raised(13));
    let mut w = open_as(opening);
    show(&mut w, SMITH, MINE);
    puts(&mut w, -10.0, 0.0);
    puts(&mut w, -10.0, 5.0);
    // One of them is put on something that is no ground.
    w.click("At").key_with(Modifiers::COMMAND, Key::A);
    w.type_text("130, 45, 29").key(Key::Enter);
    rest(&mut w);
    // The land is lowered by someone who adds a pack to the update at once. The keyboard is still
    // with the field, whose text was entered.
    saves(&s, "1010", &raised(11));
    s.put(&format!("{PACK}/more/pack.toml"), "name = \"more\"\n");
    let patch = std::fs::read_to_string(s.path().join(PATCH)).unwrap();
    let both = patch.replace("packs = [\"land\"]", "packs = [\"land\", \"more\"]");
    s.put(PATCH, &both);
    w.wait_for("the world to be read again", |d| {
        packs(d) == 2 && !d.is_waiting()
    });
    rest(&mut w);
    at(&mut w, MINE, &Page::Wrong);
    press(&mut w, "Put All on the Ground");
    assert!(is_at(&w, "spot 0x71010800", MINE, [130.0, 40.0, 22.0]));
    assert!(is_at(&w, "spot 0x71010801", MINE, [130.0, 45.0, 29.0]));
}

/// The other window moves the guard and the sword to these places and saves that.
fn moves(s: &Scratch, guard: &str, sword: &str) {
    let row = |guid: &str, cell: &str, at: &str| {
        format!("[[spot]]\nguid = {guid}\ncell = {cell}\nat = [{at}]\n")
    };
    let rows = row("0x71010004", "0x10100024", guard) + &row("0x71010003", "0x10100032", sword);
    s.put(&format!("{PACK}/land/stands.toml"), &rows);
}

#[test]
fn what_the_other_window_moves_is_seen_and_what_is_unsaved_here_stays_on_top() {
    let s = Scratch::new();
    let read: Arc<Mutex<usize>> = Arc::default();
    let mut opening = mine(&s);
    a_pack_of_land(&s);
    let (open, count) = (Arc::clone(&opening.open), Arc::clone(&read));
    opening.open = Arc::new(move |far| {
        *count.lock().unwrap() += 1;
        open(far)
    });
    let times = || *read.lock().unwrap();
    let mut w = open_as(opening);
    let sword = "spot 0x71010003";
    let guard = "spot 0x71010004";
    show(&mut w, sword, MINE);
    w.click("At").key_with(Modifiers::COMMAND, Key::A);
    w.type_text("162, 42, 20").key(Key::Enter);
    rest(&mut w);
    assert_eq!((times(), acts(&w)), (1, 1));
    let again = |w: &mut Window, n: usize| {
        w.wait_for("the world to be read again", |d| {
            times() == n && !d.is_waiting()
        });
        rest(w);
    };
    moves(&s, "111.0, 91.0, 20.0", "165.0, 45.0, 20.0");
    again(&mut w, 2);
    assert!(is_at(&w, guard, MINE, [111.0, 91.0, 20.0]));
    assert!(is_at(&w, sword, MINE, [162.0, 42.0, 20.0]));
    assert!(is_at(&w, guard, FORGED, [110.0, 90.0, 20.0]));
    assert_eq!(acts(&w), 1);
    // Whoever saves that is asked first, as the other one's place would be lost.
    let told =
        "The world files changed 1 value that you also edited. Check Your Changes for conflicts.";
    assert!(w.has(told), "{:?}", w.names());
    w.key_with(Modifiers::COMMAND, Key::S);
    rest(&mut w);
    assert!(w.has("First fix the changes that need attention."));
    // What it was before the other's isn't to be had back with a key.
    show(&mut w, sword, MINE);
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert!(is_at(&w, sword, MINE, [162.0, 42.0, 20.0]));
}

#[test]
fn what_was_changed_here_can_be_undone_after_the_other_window_moved_something_else() {
    let s = Scratch::new();
    let read: Arc<Mutex<usize>> = Arc::default();
    let mut opening = mine(&s);
    a_pack_of_land(&s);
    let (open, count) = (Arc::clone(&opening.open), Arc::clone(&read));
    opening.open = Arc::new(move |far| {
        *count.lock().unwrap() += 1;
        open(far)
    });
    let times = || *read.lock().unwrap();
    let mut w = open_as(opening);
    let guard = "spot 0x71010004";
    let chest = "spot 0x71010006";
    for (item, to) in [(SMITH, "142, 42, 20"), (chest, "141, 51, 20")] {
        show(&mut w, item, MINE);
        w.click("At").key_with(Modifiers::COMMAND, Key::A);
        w.type_text(to).key(Key::Enter);
        rest(&mut w);
    }
    // One more is undone before, and can be done again after.
    show(&mut w, SMITH, MINE);
    w.click("At").key_with(Modifiers::COMMAND, Key::A);
    w.type_text("145, 45, 20").key(Key::Enter);
    rest(&mut w);
    show(&mut w, guard, MINE);
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    moves(&s, "111.0, 91.0, 20.0", "160.0, 40.0, 20.0");
    w.wait_for("the world to be read again", |d| {
        times() == 2 && !d.is_waiting()
    });
    rest(&mut w);
    show(&mut w, guard, MINE);
    w.key_with(Modifiers::COMMAND, Key::Y);
    rest(&mut w);
    assert!(is_at(&w, SMITH, MINE, [145.0, 45.0, 20.0]));
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    for (chest_at, smith_at) in [(140.0, 142.0), (140.0, 140.0)] {
        w.key_with(Modifiers::COMMAND, Key::Z);
        rest(&mut w);
        assert!(is_at(&w, chest, MINE, [chest_at, 50.0, 20.0]));
        assert!(is_at(&w, SMITH, MINE, [smith_at, smith_at - 100.0, 20.0]));
    }
    w.key_with(Modifiers::COMMAND, Key::Y);
    rest(&mut w);
    assert!(is_at(&w, SMITH, MINE, [142.0, 42.0, 20.0]));
    assert!(is_at(&w, guard, MINE, [111.0, 91.0, 20.0]));
    // What is saved is read once, and the next time is when the other window saves again.
    w.key_with(Modifiers::COMMAND, Key::S);
    w.wait_for("the world to be saved", |d| {
        let acts = d.room().map(|r| r.picture().work.acts().len());
        !d.is_waiting() && acts == Some(0)
    });
    rest(&mut w);
    assert!(is_at(&w, SMITH, MINE, [142.0, 42.0, 20.0]));
    raises(&s, &mut w, 12);
    assert!(times() == 3 && !w.app().room().is_some_and(Room::is_outgrown));
}

#[test]
fn a_dungeon_an_update_builds_is_entered_from_the_list_of_what_it_changes() {
    let s = Scratch::new();
    let mut opening = mine(&s);
    // The landblock is land like any other, before someone digs there.
    let mut toy = Toy::village();
    toy.put_land(0x019E, |_, _| (10, 0));
    opening.files = Some(of(&s, &toy));
    a_pack_of_land(&s);
    let room = |name: &str, x: f32| {
        format!(
            "[[cell]]\nname = \"{name}\"\nenvironment = 0x0D000001\npiece = 1\n\
             surfaces = [0x08000004]\nat = [{x:.1}, 50.0, -30.0]\nportals = []\n"
        )
    };
    let hall = "[dungeon]\nname = \"Deep Hall\"\n".to_owned();
    saves(
        &s,
        "019E",
        &(room("hall", 50.0) + &room("cell", 80.0) + &hall),
    );
    let rooms = "\"land:hall@019E\" = 0x019E0100\n\"land:cell@019E\" = 0x019E0101\n";
    s.put("mine/world.lock", &format!("[cell]\n{rooms}"));
    let mut w = open_as(opening);
    at(&mut w, MINE, &Page::Month);
    assert!(w.has("Dungeon: Deep Hall (019E)"), "{:?}", w.names());
    let says = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(says(&w, "2 rooms added"), "{:?}", w.names());
    press(&mut w, "Dungeon: Deep Hall (019E)");
    assert!(w.has("Exit Dungeon"), "{:?}", w.names());
    assert!(says(&w, "Deep Hall"), "{:?}", w.names());
}
