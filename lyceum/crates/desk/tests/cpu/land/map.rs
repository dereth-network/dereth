//! The map: what stands where in a month is found on it, asked for, chosen, and moved by hand.

use std::sync::Arc;

use egui::{pos2, vec2, Key, Modifiers, PointerButton, Pos2};
use lyceum_annals::{Read, What};
use lyceum_desk::{Asked, Opening, Page, Places, Room};
use lyceum_window::At;
use toml::Value;

use crate::common::plays;
use crate::land::files::{capture, village, Closed, Records};
use crate::played::Stage;
use crate::small::{
    asks, at, explain, open, open_as, open_on, opening, press as click, put, reads, rest, write,
    Scratch, Window, FORGED, HARVESTED,
};
use crate::toy::{self, Toy};

/// What stands in the village: a smith, an axe and a sword in a row on level land, a guard beside
/// the house, a post at the foot of the hill to the east, something that is never seen and spawns
/// axes, and another smith in the vault beneath.
const SMITH: &str = "spot 0x71010001";
const AXE: &str = "spot 0x71010002";
const SWORD: &str = "spot 0x71010003";
const GUARD: &str = "spot 0x71010004";
const POST: &str = "spot 0x71010005";
const NEST: &str = "spot 0x71010006";
const DEEP: &str = "spot 0x71010007";
const STANDS: &str = r#"
[[thing]]
class = 5
type = "Smith"
string.Name = "Nest"
bool.Visibility = true
generator = [{ class = 1, many = 2 }]
[[spot]]
guid = 0x71010001
cell = 0x1010002A
class = 3
at = [140.0, 40.0, 20.0]
[[spot]]
guid = 0x71010002
cell = 0x10100032
class = 1
at = [150.0, 40.0, 20.0]
rotation = [1.0, 0.0, 0.0, 0.0]
[[spot]]
guid = 0x71010003
cell = 0x10100032
class = 2
at = [160.0, 40.0, 20.0]
[[spot]]
guid = 0x71010004
cell = 0x10100024
class = 3
at = [110.0, 90.0, 20.0]
[[spot]]
guid = 0x71010005
cell = 0x1010003A
class = 2
at = [185.0, 40.0, 20.0]
[[spot]]
guid = 0x71010006
cell = 0x1010002B
class = 5
at = [140.0, 50.0, 20.0]
[[spot]]
guid = 0x71010007
cell = 0x10100102
class = 3
at = [50.0, 50.0, -30.0]
"#;

/// The month brings another axe and moves the first.
const BROAD: &str = "spot 0x71010008";
const FORGE: &str = r#"
[[spot]]
guid = 0x71010008
cell = 0x10100032
class = 4
at = [150.0, 30.0, 20.0]
[[spot]]
guid = 0x71010002
cell = 0x10100033
at = [150.0, 50.0, 20.0]
"#;

/// The month takes the sword and the new axe out.
const HARVEST: &str = r#"
[[remove]]
items = ["spot 0x71010003", "spot 0x71010008"]
"#;

pub fn stands(s: &Scratch) {
    write(s);
    s.put("small/base/stands.toml", STANDS);
    let own = |id: &str| format!("small/patches/{id}/packs/own/stands.toml");
    s.put(&own("2001-01-forge"), FORGE);
    s.put(&own("2001-02-harvest"), HARVEST);
}

pub fn map(text: &str) -> Page {
    Page::Map(Asked {
        text: text.to_owned(),
        among: None,
    })
}

fn room(w: &Window) -> &Room {
    w.app().room().expect("the world is open")
}

/// Shows `item` on the map in the month at `month`. It is in the middle then, and the picture is
/// as high as forty meters.
pub fn show(w: &mut Window, item: &str, month: usize) {
    let room = w.app_mut().room_mut().expect("the world is open");
    room.go_to(month);
    let item = room.picture().view().item(item).expect("it was read");
    room.choose(item);
    w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::M);
    rest(w);
}

/// The point of the window so many meters to the east and the north of the map's middle.
fn by(w: &Window, east: f32, north: f32) -> Pos2 {
    let rect = w.find("World map").expect("a map is shown");
    rect.center() + vec2(east, -north) * rect.height() / 40.0
}

/// What is at the right when the map was pressed there.
pub fn press(w: &mut Window, (east, north): (f32, f32)) -> String {
    let on = by(w, east, north);
    w.click(on);
    rest(w);
    let room = room(w);
    let view = room.picture().view();
    room.thing()
        .map_or_else(String::new, |i| view.item_name(i).to_owned())
}

/// Draws a box around everything in the picture's middle.
fn around(w: &mut Window) {
    w.hold(Modifiers::SHIFT);
    let (from, to) = (by(w, -18.0, 18.0), by(w, 18.0, -18.0));
    w.drag(from, to).hold(Modifiers::NONE);
    rest(w);
}

fn drag(w: &mut Window, east: f32, north: f32) {
    let (from, to) = (by(w, 0.0, 0.0), by(w, east, north));
    w.drag(from, to);
    rest(w);
}

pub fn says(w: &Window, words: &str) -> bool {
    w.names().iter().any(|n| n.starts_with(words))
}

fn numbers(w: &Window, item: &str, field: &str, month: usize) -> Option<Vec<f64>> {
    let list = reads(w, item, field, month)?;
    list.as_array()?.iter().map(Value::as_float).collect()
}

/// Whether `item` stands at `to` in the month at `month`, as near as a hand can put it.
pub fn is_at(w: &Window, item: &str, month: usize, to: [f64; 3]) -> bool {
    let at = numbers(w, item, "at", month).unwrap_or_default();
    let near = at.len() == 3 && at.iter().zip(to).all(|(a, b)| (a - b).abs() < 0.15);
    assert!(near, "{item} is at {at:?}, not at {to:?}");
    near
}

fn cell(w: &Window, item: &str, month: usize) -> Option<i64> {
    reads(w, item, "cell", month)?.as_integer()
}

fn acts(w: &Window) -> usize {
    room(w).picture().work.acts().len()
}

#[test]
fn what_stands_in_the_month_is_pressed_where_it_stands() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, SMITH, 0);
    assert_eq!(press(&mut w, (10.0, 0.0)), AXE);
    assert_eq!(press(&mut w, (20.0, 0.0)), SWORD);
    // Nothing is there yet, and what was chosen stays.
    assert_eq!(press(&mut w, (10.0, -10.0)), SWORD);
    // In the next month the axe is elsewhere and there is another, seen from the same place.
    at(&mut w, FORGED, &map(""));
    assert_eq!(press(&mut w, (10.0, 10.0)), AXE);
    assert_eq!(press(&mut w, (10.0, -10.0)), BROAD);
    assert_eq!(press(&mut w, (0.0, 0.0)), SMITH);
    // The month after shows what it took out, until that is turned off.
    at(&mut w, HARVESTED, &map(""));
    assert_eq!(press(&mut w, (20.0, 0.0)), SWORD);
    assert_eq!(press(&mut w, (0.0, 0.0)), SMITH);
    let chips = w.all("Removed");
    let chip = chips.iter().max_by(|a, b| a.min.x.total_cmp(&b.min.x));
    w.click(chip.expect("a button for it").center());
    assert_eq!(press(&mut w, (20.0, 0.0)), SMITH);
}

#[test]
fn the_pointer_is_told_what_it_is_on() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, SMITH, FORGED);
    let on = by(&w, 10.0, 10.0);
    w.move_to(on);
    assert!(w.has("Short Axe in 1010. Changed in January 2001"));
    // The pointer stays where it is, and what is there comes and goes with the months.
    at(&mut w, 0, &map(""));
    assert!(!says(&w, "Short Axe in 1010."));
    at(&mut w, FORGED, &map(""));
    assert!(says(&w, "Short Axe in 1010."));
    at(&mut w, 0, &map(""));
    let on = by(&w, 10.0, 0.0);
    w.move_to(on);
    assert!(w.has("Short Axe in 1010. Since Launch"));
    w.move_to(by(&w, -15.0, 0.0));
    assert!(!says(&w, "Short Axe in 1010."));
}

#[test]
fn a_box_takes_what_the_question_finds_and_no_more() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    at(&mut w, FORGED, &map("axe"));
    // Both axes, and the nest that spawns one of them: not the smith and the sword between them.
    around(&mut w);
    assert!(says(&w, "Drag: move all 3 selected placements"));
    w.key(Key::Delete);
    rest(&mut w);
    let there = |w: &Window, item: &str| cell(w, item, FORGED).is_some();
    let all = [AXE, BROAD, NEST, SMITH, SWORD].map(|i| there(&w, i));
    assert_eq!(all, [false, false, false, true, true]);
    assert_eq!(acts(&w), 1);
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert!([AXE, BROAD, NEST].iter().all(|i| there(&w, i)));
}

#[test]
fn a_drag_is_one_change_from_the_month_on() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, AXE, FORGED);
    let (from, half, to) = (by(&w, 0.0, 0.0), by(&w, 3.0, 1.0), by(&w, 5.0, 3.0));
    w.move_to(from).press(PointerButton::Primary);
    w.move_to(half).move_to(to);
    // While it is held it is nobody's change.
    assert_eq!(acts(&w), 0);
    w.release(PointerButton::Primary);
    rest(&mut w);
    assert_eq!(acts(&w), 1);
    assert!(is_at(&w, AXE, 0, [150.0, 40.0, 20.0]));
    assert!(is_at(&w, AXE, FORGED, [155.0, 53.0, 20.0]));
    assert!(is_at(&w, AXE, HARVESTED, [155.0, 53.0, 20.0]));
    // It is chosen where it is now, and undone it is where it was.
    assert_eq!(press(&mut w, (-10.0, -10.0)), SMITH);
    assert_eq!(press(&mut w, (5.0, 3.0)), AXE);
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert!(is_at(&w, AXE, FORGED, [150.0, 50.0, 20.0]));
    assert_eq!(press(&mut w, (-10.0, -10.0)), SMITH);
    assert_eq!(press(&mut w, (0.0, 0.0)), AXE);
}

#[test]
fn escape_lets_go_of_what_is_dragged_and_it_stays() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, AXE, 0);
    let (from, to) = (by(&w, 0.0, 0.0), by(&w, 5.0, 3.0));
    w.move_to(from).press(PointerButton::Primary).move_to(to);
    w.key(Key::Escape).release(PointerButton::Primary);
    rest(&mut w);
    assert_eq!(acts(&w), 0);
    assert_eq!(press(&mut w, (-10.0, 0.0)), SMITH);
    assert_eq!(press(&mut w, (0.0, 0.0)), AXE);
}

#[test]
fn what_is_dragged_stands_on_what_is_under_it() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    // Up the hill, which is another landblock.
    show(&mut w, POST, 0);
    drag(&mut w, 20.0, 0.0);
    assert_eq!(cell(&w, POST, 0), Some(0x1110_0002));
    assert!(is_at(&w, POST, 0, [13.0, 40.0, 20.0 + 2.0 * 13.0 / 24.0]));
    // It said nothing of how it is turned, and wasn't.
    assert_eq!(reads(&w, POST, "rotation", 0), None);
    // Into the house, through its roof.
    show(&mut w, GUARD, 0);
    drag(&mut w, -10.0, 10.0);
    assert_eq!(cell(&w, GUARD, 0), Some(0x1010_0100));
    assert!(is_at(&w, GUARD, 0, [100.0, 100.0, 20.0]));
    assert_eq!(acts(&w), 2);
}

#[test]
fn several_things_move_together_as_one_change() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, AXE, 0);
    w.hold(Modifiers::COMMAND);
    assert_eq!(press(&mut w, (10.0, 0.0)), SWORD);
    w.hold(Modifiers::NONE);
    assert!(says(&w, "Drag: move all 2 selected placements"));
    drag(&mut w, 0.0, -5.0);
    assert_eq!(acts(&w), 1);
    let act = room(&w).picture().work.act(0).cloned();
    assert!(act.is_some_and(|a| matches!(&a.what, What::Several(all) if all.len() == 2)));
    assert!(is_at(&w, AXE, 0, [150.0, 35.0, 20.0]));
    assert!(is_at(&w, SWORD, 0, [160.0, 35.0, 20.0]));
    assert!(is_at(&w, SMITH, 0, [140.0, 40.0, 20.0]));
}

#[test]
fn the_arrows_move_raise_and_turn_what_is_chosen() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, AXE, 0);
    w.key(Key::ArrowRight);
    rest(&mut w);
    w.key_with(Modifiers::SHIFT, Key::ArrowUp);
    rest(&mut w);
    w.key_with(Modifiers::COMMAND, Key::ArrowUp);
    rest(&mut w);
    w.key_with(Modifiers::COMMAND, Key::ArrowRight);
    rest(&mut w);
    let at = Some(vec![150.1, 41.0, 20.1]);
    assert_eq!(numbers(&w, AXE, "at", 0), at);
    // Fifteen degrees clockwise.
    let turn = numbers(&w, AXE, "rotation", 0);
    assert_eq!(turn, Some(vec![0.991_445, 0.0, 0.0, -0.130_526]));
    // Together they are one change, and each is undone by itself.
    assert_eq!(acts(&w), 1);
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    let turn = numbers(&w, AXE, "rotation", 0);
    assert_eq!(turn, Some(vec![1.0, 0.0, 0.0, 0.0]));
    assert_eq!(numbers(&w, AXE, "at", 0), at);
    // The handles are the pointer's alone: Tab passes by them.
    assert!(w.has("Rotate"), "{:?}", w.names());
    for _ in 0..16 {
        w.key(Key::Tab);
        assert!(!matches!(w.focused(), Some("Rotate" | "Raise or lower")));
    }
}

#[test]
fn another_is_made_beside_it_with_a_number_nothing_ever_had() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, AXE, 0);
    w.key_with(Modifiers::COMMAND, Key::D);
    rest(&mut w);
    // The first of the numbers its landblock has for what is added.
    let new = "spot 0x71010800";
    assert!(is_at(&w, new, 0, [151.0, 40.0, 20.0]));
    assert_eq!(reads(&w, new, "class", 0), Some(Value::Integer(1)));
    // It is chosen, and made again it isn't in the place of the first.
    w.key_with(Modifiers::COMMAND, Key::D);
    rest(&mut w);
    assert!(is_at(&w, "spot 0x71010801", 0, [152.0, 40.0, 20.0]));
    assert!(is_at(&w, new, 0, [151.0, 40.0, 20.0]));
    for _ in 0..2 {
        w.key_with(Modifiers::COMMAND, Key::Z);
        rest(&mut w);
    }
    assert_eq!(cell(&w, new, 0), None);
    assert_eq!(press(&mut w, (0.0, 0.0)), AXE);
}

#[test]
fn the_month_is_played_from_where_the_pointer_is() {
    let s = Scratch::new();
    stands(&s);
    let stage = Arc::new(Stage::default());
    let mut w = open_as(Opening {
        files: Some(village(&s)),
        play: plays(&s, &stage),
        ..opening(&s)
    });
    show(&mut w, SMITH, FORGED);
    let on = by(&w, 3.0, -4.0);
    w.right_click(on).click("Play from Here");
    w.wait_for("the game", |d| {
        let played = d.room().and_then(Room::played);
        played.is_some_and(|p| p.stage == lyceum_play::Stage::Playing)
    });
    // On the ground there, a step from the smith, in the cell that is.
    let last = stage.take().pop().expect("something was done");
    let put: Vec<&str> = last.split(' ').collect();
    assert_eq!(put[..3], ["put", "+Builder", "0x1010002A"]);
    let near = |n: usize, to: f32| (put[n].parse::<f32>().unwrap() - to).abs() < 0.15;
    assert!(near(3, 143.0) && near(4, 36.0) && near(5, 20.0), "{last}");
    // Where there is no land nobody knows how high they would stand.
    let mut w = open_as(Opening {
        play: plays(&s, &stage),
        ..opening(&s)
    });
    show(&mut w, SMITH, FORGED);
    let on = by(&w, 3.0, -4.0);
    w.right_click(on);
    assert!(w.has("Place Ada the Smith") && !w.has("Play from Here"));
}

#[test]
fn a_class_is_put_down_where_the_pointer_says() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, SMITH, FORGED);
    at(&mut w, FORGED, &Page::list("kind:thing long sword"));
    w.right_click("Name, row 1").click("Place on Map");
    rest(&mut w);
    // With Shift it goes on with another.
    w.hold(Modifiers::SHIFT);
    let on = by(&w, -10.0, 5.0);
    w.click(on);
    rest(&mut w);
    w.hold(Modifiers::NONE);
    let on = by(&w, -10.0, 0.0);
    w.click(on);
    rest(&mut w);
    for (new, north) in [("spot 0x71010800", 45.0), ("spot 0x71010801", 40.0)] {
        assert!(is_at(&w, new, FORGED, [130.0, north, 20.0]));
        assert_eq!(reads(&w, new, "class", FORGED), Some(Value::Integer(2)));
        assert_eq!(cell(&w, new, 0), None);
    }
    // The hand is free again.
    assert_eq!(press(&mut w, (0.0, 0.0)), SMITH);
    assert_eq!(acts(&w), 2);
}

#[test]
fn a_class_is_carried_with_the_arrows_and_put_down_with_enter() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, SMITH, FORGED);
    at(&mut w, FORGED, &Page::list("kind:thing long sword"));
    w.key_with(Modifiers::COMMAND, Key::G);
    rest(&mut w);
    // It is in the picture's middle, wherever the pointer lies.
    let step = 40.0 / w.find("World map").expect("a map is shown").height();
    w.key_with(Modifiers::SHIFT, Key::ArrowRight)
        .key(Key::ArrowUp);
    w.key_with(Modifiers::SHIFT, Key::Enter);
    rest(&mut w);
    // Another is where that was left.
    w.key(Key::ArrowDown).key(Key::Enter);
    rest(&mut w);
    let (east, north) = (f64::from(64.0 * step), f64::from(8.0 * step));
    for (new, up) in [("spot 0x71010800", north), ("spot 0x71010801", 0.0)] {
        assert!(is_at(&w, new, FORGED, [140.0 + east, 40.0 + up, 20.0]));
        assert_eq!(reads(&w, new, "class", FORGED), Some(Value::Integer(2)));
    }
    assert_eq!(acts(&w), 2);
    // The hand is free again: what the arrows do now is the map's.
    w.key(Key::Enter);
    rest(&mut w);
    assert_eq!(acts(&w), 2);
}

#[test]
fn a_place_that_is_typed_is_where_what_is_carried_goes() {
    let s = Scratch::new();
    stands(&s);
    gates(&s);
    let mut w = open_on(&s, Some(village(&s)));
    at(&mut w, FORGED, &Page::list("kind:thing long sword"));
    w.key_with(Modifiers::COMMAND, Key::G);
    rest(&mut w);
    asks(&mut w, "ash vale");
    w.key(Key::Enter);
    rest(&mut w);
    assert_eq!(acts(&w), 1);
    assert_eq!(
        cell(&w, "spot 0x71010800", FORGED).map(|c| c >> 16),
        Some(0x1010)
    );
}

#[test]
fn the_keys_open_the_menu_of_what_is_chosen_on_the_map() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, SMITH, FORGED);
    w.key_with(Modifiers::SHIFT, Key::F10);
    rest(&mut w);
    assert!(w.has("Show in List") && w.has("Place Another"));
    w.key(Key::End).key(Key::Enter);
    rest(&mut w);
    let page = room(&w).page();
    assert!(matches!(page, Page::List(_)), "{page:?}");
}

#[test]
fn plus_and_minus_come_nearer_and_go_back() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, SMITH, 0);
    assert_eq!(press(&mut w, (10.0, 0.0)), AXE);
    // A key is as much as a notch of the wheel: what was so far from the middle is farther.
    w.key(Key::Plus);
    rest(&mut w);
    assert_eq!(press(&mut w, (12.8, 0.0)), AXE);
    w.key(Key::Minus);
    rest(&mut w);
    assert_eq!(press(&mut w, (10.0, 0.0)), AXE);
}

#[test]
fn a_dungeon_is_shown_alone_and_left_again() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, SMITH, 0);
    assert!(w.has("7"));
    show(&mut w, DEEP, 0);
    // The rooms of the house above are a floor of it too, and nothing else than this stands in
    // any of them.
    assert!(w.has("Dungeon 1010") && w.has("All 2 floors"));
    assert!(w.has("1") && !w.has("7"));
    assert_eq!(press(&mut w, (0.0, 0.0)), DEEP);
    // Back where the land was looked at.
    w.click("Exit Dungeon");
    rest(&mut w);
    assert!(!w.has("Dungeon 1010"));
    assert_eq!(press(&mut w, (10.0, 0.0)), AXE);
}

#[test]
fn a_key_changes_nothing_that_isnt_in_the_picture() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, DEEP, 0);
    // Something else is chosen in the window, which stands on the land.
    let axe = room(&w).picture().view().item(AXE).expect("it was read");
    w.app_mut()
        .room_mut()
        .expect("the world is open")
        .choose(axe);
    rest(&mut w);
    assert!(says(&w, "Selection isn't visible"));
    w.key(Key::Delete).key(Key::ArrowRight);
    w.key_with(Modifiers::COMMAND, Key::D);
    rest(&mut w);
    assert_eq!(acts(&w), 0);
    // It is gone to, and then it can be.
    w.key(Key::F);
    rest(&mut w);
    assert!(!w.has("Dungeon 1010") && says(&w, "Drag: move it"));
    w.key(Key::Delete);
    rest(&mut w);
    assert_eq!((acts(&w), cell(&w, AXE, 0)), (1, None));
}

#[test]
fn what_is_typed_at_the_right_moves_it_on_the_map() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, AXE, 0);
    w.click("At").key_with(Modifiers::COMMAND, Key::A);
    w.type_text("155, 45, 20").key(Key::Enter);
    rest(&mut w);
    assert!(is_at(&w, AXE, 0, [155.0, 45.0, 20.0]));
    assert_eq!(press(&mut w, (-10.0, 0.0)), SMITH);
    assert_eq!(press(&mut w, (0.0, 0.0)), SMITH);
    assert_eq!(press(&mut w, (5.0, 5.0)), AXE);
}

#[test]
fn a_list_and_the_map_show_the_same_question() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    at(&mut w, FORGED, &Page::list("broad axe"));
    w.key_with(Modifiers::COMMAND, Key::M);
    rest(&mut w);
    // Its place is in the middle.
    assert!(w.has("broad axe") && !w.has("Name, row 1"));
    assert_eq!(press(&mut w, (0.0, 0.0)), BROAD);
    w.key_with(Modifiers::COMMAND, Key::M);
    rest(&mut w);
    assert!(w.has("Name, row 1") && !w.has("World map"));
}

#[test]
fn only_what_stands_in_the_place_is_asked_for_by_its_words() {
    let s = Scratch::new();
    stands(&s);
    let far = "[[spot]]\nguid = 0x72020001\ncell = 0x20200001\nclass = 3\nat = [9.0, 9.0, 0.0]\n";
    s.put("small/base/far.toml", far);
    let mut w = open_on(&s, Some(village(&s)));
    at(&mut w, 0, &map(""));
    // By what it is called, by the type it is of, and by what spawns it: the nest is there, and
    // is a smith itself.
    for (text, n) in [
        ("ada", "4"),
        ("in:1010 ada", "3"),
        ("not in:1010 ada", "1"),
        ("in:1010 smith", "4"),
        ("in:1010 short axe", "2"),
        ("in:1010 kind:spot ada", "3"),
    ] {
        asks(&mut w, text);
        assert_eq!(
            w.reads(At::nth("Added", 1)),
            Some(n),
            "{text}: {:?}",
            w.names()
        );
    }
}

#[test]
fn a_map_of_nothing_says_why_and_leads_on() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    at(&mut w, 0, &map(""));
    asks(&mut w, "sword smith");
    let why = "1 result for “sword”, but none match “smith”";
    assert!(w.has(why), "{:?}", w.names());
    // The keys are with what helps.
    w.key(Key::ArrowDown).key(Key::Enter);
    rest(&mut w);
    assert!(w.has("Map: smith") && !w.has(why), "{:?}", w.names());
    asks(&mut w, "in:0001 sword");
    let why = "1 result for “in:0001”, but none match “sword”";
    assert!(w.has(why), "{:?}", w.names());
}

/// The forge's own files are made of a capture that is here, and those of the harvest of one that
/// isn't. The quiet month's are made over files this computer hasn't.
fn own_land(s: &Scratch) -> Places {
    stands(s);
    let mut places = village(s);
    let mut toy = Toy::village();
    toy.put_land(toy::NORTH, |_, _| (12, 0));
    let mut cells: Records = toy.records()[1].clone();
    // The dungeon says it has one room more than any file does.
    let says = cells
        .get_mut(&(toy::CHAMBER & 0xFFFF_0000 | 0xFFFE))
        .expect("its info");
    says[4] += 1;
    capture(s, &mut places, "cell-forge", &cells, true);
    capture(s, &mut places, "cell-harvest", &cells, false);
    let from = |id: &str, steps: &str, cell: u32| {
        let text = format!(
            "[portal]\nbase = 40\nsteps = [{{ up_to = 40, held = [] }}]\n[cell]\nbase = {cell}\nsteps = [{steps}]\n"
        );
        s.put(&format!("small/patches/{id}/restore.toml"), &text);
    };
    let whole = r#"{ whole = "cell-forge", removes = true }"#;
    from("2001-01-forge", whole, 30);
    from("2001-02-harvest", r#"{ partial = "cell-harvest" }"#, 30);
    from("2001-03-quiet", "{ up_to = 29, held = [] }", 29);
    places
}

#[test]
fn a_month_is_on_its_own_land_and_says_what_it_did_to_it() {
    let s = Scratch::new();
    let places = own_land(&s);
    let mut w = open_on(&s, Some(places));
    at(&mut w, 0, &map(""));
    // The first month is where the files begin: nothing in them is a change.
    assert!(!says(&w, "Showing the terrain") && !says(&w, "No terrain") && !w.has("Terrain"));
    at(&mut w, FORGED, &map(""));
    assert!(!says(&w, "Showing the terrain") && !says(&w, "No terrain"));
    // The land to the north is higher.
    assert!(w.has("Terrain"));
}

#[test]
fn one_goes_from_place_to_place_where_the_month_changed_the_land() {
    let s = Scratch::new();
    let places = own_land(&s);
    let mut w = open_on(&s, Some(places));
    at(&mut w, FORGED, &map(""));
    let north = "Landblock 1011 at 88.0S, 88.8W: terrain height and terrain type changed";
    assert!(!w.has("Next") && !w.has(north), "it isn't asked for");
    click(&mut w, "Terrain");
    // The dungeon says it has another room, and none came: nothing of it is another.
    assert!(w.has(north), "{:?}", w.names());
    click(&mut w, "Next");
    assert!(w.has("1 of 1") && w.has(north), "{:?}", w.names());
    // The land is in the middle of the picture, and says itself what was done to it.
    let over = by(&w, 0.0, 0.0);
    w.move_to(over);
    rest(&mut w);
    click(&mut w, "Terrain");
    assert!(!w.has("Next") && !w.has(north));
    // The key shows it first, and then leads on.
    press(&mut w, (0.0, 0.0));
    w.key(Key::N);
    rest(&mut w);
    assert!(w.has(north) && !w.has("1 of 1"), "{:?}", w.names());
    w.key(Key::N);
    rest(&mut w);
    assert!(w.has("1 of 1"), "{:?}", w.names());
    // In another month it is that one's land.
    at(&mut w, 0, &map(""));
    assert!(!w.has("Next") && !w.has("1 of 1"), "{:?}", w.names());
}

#[test]
fn what_a_month_lacks_is_said_and_got_only_when_that_is_pressed() {
    let s = Scratch::new();
    let mut places = own_land(&s);
    places.net = Closed::way();
    let mut w = open_on(&s, Some(places));
    at(&mut w, HARVESTED, &map(""));
    let near = "Showing the terrain of January 2001. Building February 2001";
    assert!(
        w.has(&format!("{near}'s DAT files needs a 3 MB download")),
        "{:?}",
        w.names()
    );
    w.click("Download");
    rest(&mut w);
    let failed = "Showing the terrain of January 2001. Couldn't build February 2001's DAT files: ";
    assert!(says(&w, failed), "{:?}", w.names());
    assert!(w.has("Try Again") && !w.has("Download"));
    at(&mut w, 3, &map(""));
    let words =
        "Showing the terrain of January 2001. Building March 2001's DAT files needs DAT files \
                 that aren't on this computer: portal 40 and cell 29";
    assert!(w.has(words), "{:?}", w.names());
}

#[test]
fn a_month_that_a_later_version_makes_is_told_of_and_the_world_opens() {
    let s = Scratch::new();
    let places = own_land(&s);
    let recipe = "small/patches/2001-02-harvest/restore.toml";
    let text = std::fs::read_to_string(s.path().join(recipe)).expect("the harvest's recipe");
    s.put(recipe, &text.replace("partial =", "paints ="));
    let mut w = open_on(&s, Some(places));
    at(&mut w, FORGED, &map(""));
    assert!(!says(&w, "Showing the terrain") && !says(&w, "No terrain"));
    at(&mut w, HARVESTED, &map(""));
    let why = "restore.toml: this version doesn't know step 1 of the cell file (paints)";
    let words = format!(
        "Showing the terrain of January 2001. February 2001's DAT files can't be \
                         built: {why}"
    );
    assert!(w.has(&words), "{:?}", w.names());
}

#[test]
fn a_dungeon_says_what_rooms_its_months_files_lack() {
    let s = Scratch::new();
    let places = own_land(&s);
    let mut w = open_on(&s, Some(places));
    show(&mut w, DEEP, 0);
    assert!(w.has("Dungeon 1010") && !says(&w, "of its 4 rooms"));
    show(&mut w, DEEP, FORGED);
    assert!(w.has("1 of its 4 rooms is missing from the DAT files"));
}

#[test]
fn the_land_is_seen_as_the_month_before_had_it_while_a_key_is_held() {
    let s = Scratch::new();
    let places = own_land(&s);
    let mut w = open_on(&s, Some(places));
    show(&mut w, AXE, FORGED);
    let hold = |w: &mut Window, down: bool| {
        w.hold_key(Key::L, down);
        rest(w);
    };
    let over = by(&w, 0.0, 0.0);
    w.key_with(Modifiers::COMMAND, Key::F).move_to(over);
    hold(&mut w, true);
    assert!(!says(&w, "Terrain as of"), "a letter is typed");
    hold(&mut w, false);
    // With the pointer over the picture, and once that has the keyboard.
    w.key(Key::Escape).key(Key::Escape);
    for _ in 0..2 {
        assert!(!says(&w, "Terrain as of"));
        hold(&mut w, true);
        assert!(w.has("Terrain as of Launch"), "{:?}", w.names());
        hold(&mut w, false);
        press(&mut w, (0.0, 0.0));
        w.leave();
    }
}

#[test]
fn without_a_land_things_stand_and_move_all_the_same() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open(&s);
    show(&mut w, AXE, 0);
    assert!(says(&w, "No terrain available"));
    drag(&mut w, -5.0, 5.0);
    assert!(is_at(&w, AXE, 0, [145.0, 45.0, 20.0]));
    assert_eq!(cell(&w, AXE, 0), Some(0x1010_0032));
}

#[test]
fn the_map_is_where_it_was_left() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, SWORD, 0);
    w.close();
    drop(w);
    let mut w = open_on(&s, Some(village(&s)));
    rest(&mut w);
    assert_eq!(press(&mut w, (-10.0, 0.0)), AXE);
}

#[test]
fn what_was_moved_is_there_when_the_world_is_read_again() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, AXE, FORGED);
    drag(&mut w, 5.0, 3.0);
    at(&mut w, FORGED, &Page::Send);
    put(&mut w, "Name", "Tidy");
    explain(&mut w, "Room");
    put(&mut w, "Credit", "Ada");
    click(&mut w, "Merge into World…");
    click(&mut w, "Merge");
    assert_eq!(acts(&w), 0);
    assert!(is_at(&w, AXE, FORGED, [155.0, 53.0, 20.0]));
    // It is looked at from where it was.
    at(&mut w, FORGED, &map(""));
    assert_eq!(press(&mut w, (5.0, 3.0)), AXE);
}

#[test]
fn nothing_is_drawn_when_nothing_changed() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    show(&mut w, AXE, 0);
    w.move_to(pos2(2.0, 2.0));
    w.wait(2.0);
    let was = w.counts();
    w.wake();
    let done = w.counts() - was;
    assert_eq!((done.run, done.painted), (1, 0));
}

/// Gates that say what the village is called, a mill beside it, a camp far away, and the vault.
pub fn gates(s: &Scratch) {
    let gate = |class: u32, name: &str, cell: u32, x: f32| {
        format!(
            "[[thing]]\nclass = {class}\nstring.Name = \"{name}\"\n\
             way.Out = {{ cell = {cell:#010X}, at = [{x:.1}, 40.0, 20.0] }}\n"
        )
    };
    let rows = [
        gate(20, "Ash Vale Gate", 0x1010_002A, 140.0),
        gate(21, "Exit to Ash Vale", 0x1010_002A, 140.0),
        gate(22, "Mill Gate", 0x1010_0032, 160.0),
        gate(23, "Far Camp", 0x8080_0001, 10.0),
        gate(24, "The Vault", 0x1010_0102, 50.0),
        gate(25, "Lost Hole", 0x2020_0101, 50.0),
    ];
    s.put("small/base/gates.toml", &rows.concat());
}

/// Those of `all` that are written over the map.
fn named<'a>(w: &Window, all: &[&'a str]) -> Vec<&'a str> {
    let names = w.names();
    let is = |a: &&&str| names.iter().any(|n| n == **a);
    all.iter().filter(is).copied().collect()
}

const NAMES: [&str; 5] = [
    "Ash Vale",
    "Mill",
    "Far Camp",
    "The Vault",
    "Exit to Ash Vale",
];

#[test]
fn the_places_of_the_land_are_named_more_of_them_the_nearer_one_comes() {
    let s = Scratch::new();
    stands(&s);
    gates(&s);
    let mut w = open_on(&s, Some(village(&s)));
    at(&mut w, 0, &map(""));
    // From afar there is no room for the mill beside the village, where smiths trade; and what is
    // beneath the land isn't on it.
    assert_eq!(named(&w, &NAMES), ["Ash Vale", "Far Camp"]);
    show(&mut w, AXE, 0);
    assert_eq!(named(&w, &NAMES), ["Ash Vale", "Mill"]);
    // Another name is another as soon as it is given.
    at(&mut w, FORGED, &map(""));
    let room = w.app_mut().room_mut().expect("the world is open");
    let gate = room.picture().view().item("thing 20");
    room.choose(gate.expect("it was read"));
    rest(&mut w);
    put(&mut w, "String: Name", "New Vale Gate");
    assert_eq!(named(&w, &["Ash Vale", "New Vale"]), ["New Vale"]);
    at(&mut w, 0, &map(""));
    assert_eq!(named(&w, &["Ash Vale", "New Vale"]), ["Ash Vale"]);
}

#[test]
fn a_place_typed_over_the_map_leads_there() {
    let s = Scratch::new();
    stands(&s);
    gates(&s);
    let mut w = open_on(&s, Some(village(&s)));
    at(&mut w, 0, &map(""));
    asks(&mut w, "ash vale");
    // What stands there is what is asked for from now on.
    assert!(w.has("Map: in Ash Vale"), "{:?}", w.names());
    assert_eq!(named(&w, &NAMES), ["Ash Vale", "Mill"]);
    // Nothing stands in the camp: it is a place all the same.
    asks(&mut w, "in:\"Far Camp\"");
    assert_eq!(named(&w, &NAMES), ["Far Camp"]);
    // The vault is beneath the village, and is called by its name.
    asks(&mut w, "the vault");
    assert!(says(&w, "The Vault (1010)"), "{:?}", w.names());
    // What is said to have rooms may have none.
    asks(&mut w, "lost hole");
    assert!(
        says(&w, "Lost Hole (2020)") && says(&w, "The DAT files have no rooms for this dungeon")
    );
    asks(&mut w, "in:nowhere");
    assert!(
        says(&w, "There's no location called nowhere"),
        "{:?}",
        w.names()
    );
    // Words in quotes are looked for as words.
    asks(&mut w, "\"mill\"");
    assert!(w.has("Map: mill"), "{:?}", w.names());
}
