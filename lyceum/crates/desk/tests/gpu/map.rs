//! The map of a real place.

use std::sync::Arc;

use dereth_assets::{Decode as _, LandblockInfo};
use dereth_dat::testing::{dat_dir, open_store_or_fail, require_dats};
use dereth_primitives::DataId;
use egui::{vec2, Key, Modifiers, PointerButton, Pos2};
use lyceum_annals::Read;
use lyceum_desk::{Opening, Places, Room};
use lyceum_window::{Gpu, Needs, Picture};
use toml::Value;

use crate::small::{
    open_with, opened, opening, read_at, reads, rest, window_on, write, Scratch, Window,
};

/// Two life stones on a green, eight meters apart.
const STONE: &str = "spot 0x71010001";
const OTHER: &str = "spot 0x71010002";
const STANDS: &str = r#"
[[thing]]
class = 5
type = "Smith"
string.Name = "Life Stone"
did.Setup = 0x020002EE
[[spot]]
guid = 0x71010001
cell = 0xA9B40019
class = 5
at = [84.0, 7.0, 94.0]
[[spot]]
guid = 0x71010002
cell = 0xA9B40019
class = 5
at = [76.0, 7.0, 94.0]
"#;

/// The retail files, for every month alike.
fn retail(s: &Scratch) -> Places {
    require_dats();
    Places {
        store: s.path().join("store"),
        pairs: vec![dat_dir()],
        ..Places::default()
    }
}

fn picture(w: &Window) -> Picture {
    w.picture().expect("the card gives it back")
}

/// Whether two pictures show the same thing at these places: next to all points within six of
/// each have one color. Otherwise next to none of them has.
fn is_alike(a: (&Picture, Pos2), b: (&Picture, Pos2)) -> bool {
    let patch = |(picture, at): (&Picture, Pos2)| -> Vec<[u8; 4]> {
        // LINT-OK: a point in the picture.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let near = |n: f32| n as u32 - 6..=n as u32 + 6;
        near(at.y)
            .flat_map(|y| near(at.x).map(move |x| (x, y)))
            .map(|(x, y)| picture.at(x, y))
            .collect()
    };
    let (a, b) = (patch(a), patch(b));
    let is_one = |(a, b): &(&[u8; 4], &[u8; 4])| a.iter().zip(*b).all(|(a, b)| a.abs_diff(*b) < 16);
    let same = a.iter().zip(&b).filter(is_one).count() * 100 / a.len();
    assert!(!(10..=90).contains(&same), "{same} of 100 points are alike");
    same > 90
}

fn chosen(w: &Window) -> String {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    room.thing()
        .map_or_else(String::new, |i| view.item_name(i).to_owned())
}

#[test]
fn what_is_dragged_is_in_the_next_picture() {
    let gpu = Gpu::alone(&Needs::default()).expect("this test needs a graphics card");
    let s = Scratch::new();
    write(&s);
    s.put("small/base/stands.toml", STANDS);
    let mut w = open_with(&gpu, &s, Some(retail(&s)));
    let room = w.app_mut().room_mut().expect("the world is open");
    room.go_to(0);
    let other = room.picture().view().item(OTHER).expect("it was read");
    room.choose(other);
    w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::M);
    rest(&mut w);
    // The other one is in the middle, and the picture is as high as forty meters.
    let rect = w.find("World map").expect("a map is shown");
    let meter = rect.height() / 40.0;
    let from = (rect.center() + vec2(8.0 * meter, 0.0)).round();
    let to = from + (vec2(4.0, 6.0) * meter).round();

    // What the card drew there is what a press finds.
    assert_eq!(chosen(&w), OTHER);
    w.click(from);
    rest(&mut w);
    assert_eq!(chosen(&w), STONE);

    let before = picture(&w);
    assert!(!is_alike((&before, from), (&before, to)));
    w.move_to(from).press(PointerButton::Primary);
    w.move_to(from + (to - from) / 2.0);
    let counts = w.counts();
    w.move_to(to);
    // One picture, and it is there.
    assert_eq!((w.counts() - counts).painted, 1);
    let held = picture(&w);
    assert!(is_alike((&before, from), (&held, to)));
    assert!(!is_alike((&before, from), (&held, from)));

    // It stays there when it is let go of, and that is one change.
    w.release(PointerButton::Primary);
    rest(&mut w);
    assert!(is_alike((&before, from), (&picture(&w), to)));
    let acts = |w: &Window| w.app().room().map(|r| r.picture().work.acts().len());
    assert_eq!(acts(&w), Some(1));
    let at = reads(&w, STONE, "at", 0).expect("it stands there");
    let at = at.as_array().expect("a place").iter();
    let at: Vec<f64> = at.filter_map(Value::as_float).collect();
    let near = [88.0, 1.0, 94.0]
        .iter()
        .zip(&at)
        .all(|(a, b)| (a - b).abs() < 0.1);
    assert!(near, "{at:?}");

    // Undone, it is where it was.
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(acts(&w), Some(0));
    assert!(!is_alike((&before, from), (&picture(&w), to)));
    w.move_to(from);
    assert!(is_alike((&before, from), (&picture(&w), from)));
}

/// The first building of the town the life stones are in, and where it is.
fn building() -> [f32; 3] {
    let store = open_store_or_fail();
    let info = store
        .cell_file()
        .read(DataId(0xA9B4_FFFE))
        .expect("the town");
    let info = LandblockInfo::decode_bytes(&info).expect("what stands in it");
    let at = info.buildings[0].frame.origin;
    [at.x, at.y, at.z]
}

#[test]
fn a_building_is_the_files_and_no_hand_moves_it() {
    let gpu = Gpu::alone(&Needs::default()).expect("this test needs a graphics card");
    let [x, y, z] = building();
    let s = Scratch::new();
    write(&s);
    // One stone in the building's middle on the map, the other beside it, on nothing.
    let stands = STANDS.replace(
        "[76.0, 7.0, 94.0]",
        &format!("[{:?}, {y:?}, {z:?}]", x + 14.0),
    );
    s.put("small/base/stands.toml", &stands);
    let mut w = open_with(&gpu, &s, Some(retail(&s)));
    let room = w.app_mut().room_mut().expect("the world is open");
    let other = room.picture().view().item(OTHER).expect("it was read");
    room.go_to(0);
    room.choose(other);
    w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::M);
    rest(&mut w);
    let rect = w.find("World map").expect("a map is shown");
    let says = |w: &Window| {
        w.names()
            .iter()
            .any(|n| n.starts_with("A building from the DAT files."))
    };
    let before = picture(&w);
    let on = rect.center() - vec2(14.0 * rect.height() / 40.0, 0.0);
    w.click(on);
    rest(&mut w);
    // It is said what it is and why it stays, it is outlined, and the stone stays at the right.
    assert!(says(&w), "{:?}", w.names());
    assert_eq!(chosen(&w), OTHER);
    let points = |p: &Picture| -> Vec<[u8; 4]> {
        let picture = rect.with_max_y(rect.max.y - 60.0);
        // LINT-OK: points of the picture.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let [left, right, top, low] =
            [picture.min.x, picture.max.x, picture.min.y, picture.max.y].map(|n| n as u32);
        let all = (top..low).flat_map(|y| (left..right).map(move |x| (x, y)));
        all.map(|(x, y)| p.at(x, y)).collect()
    };
    let (before, after) = (points(&before), points(&picture(&w)));
    let others = before.iter().zip(&after).filter(|(a, b)| a != b).count();
    assert!(others > 1000, "{others} points are otherwise");
    // The keys aren't for the stone while the building is what was pressed.
    w.key(Key::Delete);
    rest(&mut w);
    assert_eq!(
        w.app().room().map(|r| r.picture().work.acts().len()),
        Some(0)
    );
    w.key(Key::Escape);
    rest(&mut w);
    assert!(!says(&w) && points(&picture(&w)) == before);
}

#[test]
fn land_that_was_changed_in_the_other_window_is_in_the_next_picture_and_goes_again() {
    let gpu = Gpu::alone(&Needs::default()).expect("this test needs a graphics card");
    let s = Scratch::new();
    write(&s);
    s.put("small/base/stands.toml", STANDS);
    let small = "small/world.toml";
    let text = std::fs::read_to_string(s.path().join(small)).expect("the world");
    s.put(small, &format!("key = \"small\"\n{text}"));
    s.put(
        "mine/world.toml",
        "format_version = 1\nkey = \"mine\"\nlineage = [\"2001-02-mine\"]\n[from]\n\
         world = \"../small/world.toml\"\nkey = \"small\"\ntitle = \"Small\"\n\
         month = \"2001-01-forge\"\n",
    );
    let patch = "mine/patches/2001-02-mine";
    s.put(
        &format!("{patch}/patch.toml"),
        "id = \"2001-02-mine\"\ntitle = \"Mine\"\ndate = \"2001-02-01\"\n\
         after = \"2001-01-forge\"\npacks = [\"land\"]\n",
    );
    s.put(
        &format!("{patch}/packs/land/pack.toml"),
        "name = \"land\"\n",
    );
    let far = "[[vertex]]\nat = [7, 7]\nheight = 60\n";
    let saves = |text: &str| {
        let path = format!("{patch}/packs/land/edits/landblocks/A9B4.toml");
        s.put(&path, text);
    };
    saves(far);
    let from = s.path().join("mine/world.toml");
    let mut w = opened(window_on(
        &gpu,
        Opening {
            open: Arc::new(move |far| read_at(&from, far)),
            root: s.path().join("mine"),
            files: Some(retail(&s)),
            ..opening(&s)
        },
    ));
    let room = w.app_mut().room_mut().expect("the world is open");
    room.go_to(2);
    let other = room.picture().view().item(OTHER).expect("it was read");
    room.choose(other);
    w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::M);
    rest(&mut w);
    let rect = w.find("World map").expect("a map is shown");
    let inner = rect.shrink(60.0);
    // LINT-OK: points of the picture.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let [left, right, top, low] =
        [inner.min.x, inner.max.x, inner.min.y, inner.max.y].map(|n| n as u32);
    let points = |w: &Window| -> Vec<[u8; 4]> {
        let p = picture(w);
        let all = (top..low).flat_map(|y| (left..right).map(move |x| (x, y)));
        all.map(|(x, y)| p.at(x, y)).collect()
    };
    let before = points(&w);
    let mut now = |text: &str| {
        let land = w.app().room().map(Room::land);
        saves(text);
        w.wait_for("the land to be seen", |d| d.room().map(Room::land) != land);
        rest(&mut w);
        points(&w)
    };
    // A hill where the stones are, which also rises from the landblock to the south.
    let hill = now(&format!(
        "{far}[[vertex]]\nat = [3, 0]\nto = [4, 1]\nheight = 60\n"
    ));
    let others = before.iter().zip(&hill).filter(|(a, b)| a != b).count();
    assert!(others > before.len() / 4, "{others} of {}", before.len());
    // Without it, every point is as it was.
    assert!(now(far) == before);
}
