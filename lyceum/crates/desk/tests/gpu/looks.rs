//! A thing as it looks, at the top of its form.

use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::Duration;

use dereth_assets::motion::ObjectEffect;
use dereth_dat::testing::{dat_dir, require_dats};
use dereth_dat::RetailDatStore;
use dereth_primitives::DataId;
use dereth_rules::appearance::LookFiles as _;
use egui::{vec2, Key, Modifiers, Rect};
use lyceum_desk::Places;
use lyceum_foundry::looks::DatFiles;
use lyceum_looks::artist::GROUND;
use lyceum_looks::{start, Artist, Ask, Body, MotionCommand, ObjDesc, PaletteRange, Small, View};
use lyceum_window::{Gpu, Needs};

use crate::dressed::{choose, open, world, GOLD, PLAIN, SEA};
use crate::small::{press, rest, Scratch, Window, FILES};

pub fn card() -> Gpu {
    Gpu::alone(&Needs::default()).expect("this test needs a graphics card")
}

/// Where the thing called `name` is seen.
fn place(w: &Window, name: &str) -> Rect {
    let picture = w.find(&format!("Picture of {name}"));
    picture.expect("it is seen at the top of its form")
}

/// The points of the window in `rect`, but for its edge.
fn points(w: &Window, rect: Rect) -> Vec<[u8; 4]> {
    points_of(w, rect.shrink(8.0))
}

pub fn points_of(w: &Window, rect: Rect) -> Vec<[u8; 4]> {
    let picture = w.picture().expect("the card gives it back");
    // LINT-OK: points in the picture.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let [x0, y0, x1, y1] = [rect.min.x, rect.min.y, rect.max.x, rect.max.y].map(|v| v as u32);
    let all = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y)));
    all.map(|(x, y)| picture.at(x, y)).collect()
}

/// How many of `points` are of the hue of `color`, however bright.
pub fn of_hue(points: &[[u8; 4]], color: [u8; 3]) -> usize {
    let hue = |c: [u8; 3]| {
        let most = f32::from(c.into_iter().max().unwrap_or(0));
        (most > 24.0).then(|| c.map(|v| f32::from(v) / most))
    };
    let is = hue(color).expect("a color");
    let near = |p: &&[u8; 4]| {
        let of = hue([p[0], p[1], p[2]]);
        of.is_some_and(|h| h.iter().zip(is).all(|(a, b)| (a - b).abs() < 0.12))
    };
    points.iter().filter(near).count()
}

fn seen(w: &Window, name: &str) -> Vec<[u8; 4]> {
    points(w, place(w, name))
}

/// Behaviour: edit-content.looks.a-thing-is-drawn-in-its-clothing-and-color-as-changed
#[test]
fn a_thing_is_seen_in_its_clothes_in_their_color_and_follows_what_is_changed() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 2");
    let coat = seen(&w, "Long Sword");
    assert!(of_hue(&coat, PLAIN) > 500);
    // What is around it is no black that something dark is lost in.
    assert_eq!(coat[0][..3], GROUND);
    choose(&mut w, "thing 1");
    let gold = seen(&w, "Short Axe");
    assert!(of_hue(&gold, GOLD[0]) > 500 && of_hue(&gold, PLAIN) == 0);
    press(&mut w, "Change Int: Palette Template");
    w.key(Key::ArrowRight).key(Key::Enter);
    rest(&mut w);
    let sea = seen(&w, "Short Axe");
    // Its line has the color too.
    let line = w.find("Change Int: Palette Template").expect("its line");
    let line = points_of(&w, line.shrink(4.0));
    assert!(of_hue(&line, SEA[0]) > 20 && of_hue(&line, GOLD[0]) == 0);
    assert!(of_hue(&sea, SEA[0]) > 500 && of_hue(&sea, GOLD[0]) == 0);
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(seen(&w, "Short Axe"), gold);
}

#[test]
fn nothing_is_seen_in_the_lines_of_a_thing_whose_model_is_taken_away() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 2");
    let line = |w: &Window| {
        let line = w.find("Change Did: Clothing Base").expect("its line");
        of_hue(&points_of(w, line.shrink(4.0)), PLAIN)
    };
    assert!(line(&w) > 20);
    press(&mut w, "Did: Setup");
    w.key_with(Modifiers::COMMAND, Key::A);
    w.key(Key::Delete).key(Key::Enter);
    rest(&mut w);
    assert!(w.has("This thing has no model"), "{:?}", w.names());
    assert_eq!(line(&w), 0);
}

#[test]
fn a_person_is_seen_in_what_they_always_wear_as_it_is_dyed_for_them() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&card(), &s, Some(places));
    // The cloak by itself is golden.
    choose(&mut w, "thing 6");
    assert!(of_hue(&seen(&w, "Cloak"), GOLD[0]) > 500);
    choose(&mut w, "thing 5");
    let bo = seen(&w, "Bo");
    assert!(of_hue(&bo, SEA[1]) > 500 && of_hue(&bo, GOLD[0]) == 0);
}

#[test]
fn the_pointer_turns_it_and_the_wheel_brings_it_nearer_until_a_double_click() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 1");
    let first = seen(&w, "Short Axe");
    let at = place(&w, "Short Axe").center();
    w.drag(at, at + vec2(30.0, 0.0));
    rest(&mut w);
    let turned = seen(&w, "Short Axe");
    assert_ne!(turned, first);
    w.move_to(at).wheel(vec2(0.0, 2.0)).wait(1.0);
    rest(&mut w);
    let near = seen(&w, "Short Axe");
    assert!(of_hue(&near, GOLD[0]) > of_hue(&turned, GOLD[0]) * 5 / 4);
    w.double_click(at);
    rest(&mut w);
    assert_eq!(seen(&w, "Short Axe"), first);
}

#[test]
fn nothing_is_drawn_of_it_while_nothing_changes() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 1");
    let was = w.counts();
    for _ in 0..20 {
        w.wake();
        w.settle();
    }
    // The frames that others ask for bring no other picture of it.
    assert_eq!((w.counts() - was).pictures, 0);
    let was = w.counts();
    w.wait(5.0);
    let came = w.counts() - was;
    assert_eq!((came.pictures, came.painted), (0, 0), "{came:?}");
}

#[test]
fn a_picture_to_choose_from_shows_the_thing_with_the_choice() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Change Int: Palette Template");
    let one = |name: &str| {
        let all = w.all(name);
        let large = all.iter().find(|r| r.width() > 60.0 && r.height() > 60.0);
        points(&w, *large.expect("a large picture"))
    };
    let (gold, sea) = (one("Gold"), one("Deep Sea"));
    assert!(of_hue(&gold, GOLD[0]) > 100 && of_hue(&gold, SEA[0]) == 0);
    assert!(of_hue(&sea, SEA[0]) > 100 && of_hue(&sea, GOLD[0]) == 0);
}

/// Things of the retail files: one that moves, one of nothing but its mist, and a candelabra whose
/// lowest candle is at one end.
const CREATURES: &str = r#"
[[thing]]
class = 7
type = "Person"
string.Name = "Drudge"
did.Setup = 0x020007DD
did.MotionTable = 0x09000008

[[thing]]
class = 8
type = "Person"
string.Name = "Mist"
did.Setup = 0x020008A2

[[thing]]
class = 9
type = "Person"
string.Name = "Candles"
did.Setup = 0x02000B8D
"#;

/// The files the retail client had last, by their iterations.
const LAST: &str = "portal_iteration = 2072\ncell_iteration = 982\n";

/// A window on a world with the creatures, which has the retail files.
fn creatures(s: &Scratch) -> Window {
    require_dats();
    let _ = world(s);
    s.put("small/base/creatures.toml", CREATURES);
    for month in ["", "/patches/2001-01-forge"] {
        let file = format!("small{month}/patch.toml");
        let text = std::fs::read_to_string(s.path().join(&file)).expect("a month");
        s.put(&file, &text.replace(FILES, LAST));
    }
    let places = Places {
        store: s.path().join("store"),
        pairs: vec![dat_dir()],
        ..Places::default()
    };
    open(&card(), s, Some(places))
}

/// How many of `points` show something.
fn lit(points: &[[u8; 4]]) -> usize {
    let is = |p: &&[u8; 4]| p.iter().zip(GROUND).any(|(a, b)| a.abs_diff(b) > 12);
    points.iter().filter(is).count()
}

/// Runs frames until `done`, with whatever the thread that draws has brought in each.
fn goes_on(w: &mut Window, done: impl Fn(&Window) -> bool) {
    // As many as only one that hangs would need.
    for _ in 0..200_000 {
        if done(w) {
            return;
        }
        std::thread::yield_now();
        w.once();
    }
    panic!("it goes on and on");
}

#[test]
fn a_creature_of_nothing_but_mist_is_seen_and_so_it_is_among_the_models() {
    let s = Scratch::new();
    let mut w = creatures(&s);
    choose(&mut w, "thing 8");
    assert!(lit(&seen(&w, "Mist")) > 500);
    let at = place(&w, "Mist").center();
    w.drag(at, at + vec2(60.0, 0.0));
    rest(&mut w);
    assert!(lit(&seen(&w, "Mist")) > 500, "turned");
    press(&mut w, "Change Did: Setup");
    let all = w.all("Mist");
    let large = all.iter().find(|r| r.width() > 60.0 && r.height() > 60.0);
    let mist = points(&w, *large.expect("a large picture"));
    assert!(lit(&mist) > 100);
}

#[test]
fn the_flames_go_with_the_candles_as_they_are_turned() {
    let s = Scratch::new();
    let mut w = creatures(&s);
    choose(&mut w, "thing 9");
    // How far the lowest flame is from the middle of the picture.
    let flame = |w: &Window| {
        let rect = place(w, "Candles").shrink(8.0);
        let is = |p: &[u8; 4]| p[0] > 200 && (90..200).contains(&p[1]) && p[2] < 80;
        let at = points_of(w, rect).iter().rposition(is).expect("a flame");
        // LINT-OK: a point in the picture.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let wide = rect.max.x as usize - rect.min.x as usize;
        (at % wide).cast_signed() - (wide / 2).cast_signed()
    };
    let first = flame(&w);
    assert!(first > 10, "{first}");
    let at = place(&w, "Candles").center();
    // The near end goes where the pointer does.
    w.drag(at, at - vec2(110.0, 0.0));
    rest(&mut w);
    let turned = flame(&w);
    assert!(turned < -10, "{turned}");
}

#[test]
fn a_creature_does_what_is_asked_once_and_then_stands_still_again() {
    let s = Scratch::new();
    let mut w = creatures(&s);
    choose(&mut w, "thing 7");
    let first = seen(&w, "Drudge");
    assert!(lit(&first) > 500, "{}", lit(&first));
    assert!(!w.has("Stop"));
    press(&mut w, "Play Motion…");
    // The first is one that is done once.
    w.key(Key::Enter);
    w.settle();
    assert!(w.has("Stop"), "{:?}", w.names());
    let still = |w: &Window| seen(w, "Drudge") == first;
    goes_on(&mut w, |w| !still(w));
    goes_on(&mut w, |w| !w.has("Stop"));
    // What was asked for while it moved comes in.
    rest(&mut w);
    let was = w.counts();
    w.wait(5.0);
    assert_eq!((w.counts() - was).pictures, 0, "it stands still");
    // A stance goes on until it is stopped.
    press(&mut w, "Change Stance…");
    w.key(Key::ArrowDown).key(Key::Enter);
    w.settle();
    let was = w.counts();
    goes_on(&mut w, |w| (w.counts() - was).pictures > 30);
    assert!(w.has("Stop"));
    press(&mut w, "Stop");
    assert!(!w.has("Stop"));
    assert_eq!(seen(&w, "Drudge"), first);
}

#[test]
fn a_creature_that_stops_stands_as_at_first_however_long_ago_it_was_last_drawn() {
    require_dats();
    let store = RetailDatStore::open_dir(&dat_dir()).expect("the retail files");
    let files = (1, Arc::new(store));
    let (rings, bell) = channel();
    let mut artist = Artist::new(Arc::new(move || {
        let _ = rings.send(());
    }));
    // The drudge, `clock` seconds after it was seen first.
    let mut drawn = |clock: f64, ask: (u64, Ask)| {
        let view = View {
            body: Body {
                setup: DataId(0x0200_07DD),
                objdesc: ObjDesc::default(),
                scale: 1.0,
                motions: Some(DataId(0x0900_0008)),
            },
            heading: 180.0,
            pitch: -24.0,
            nearer: 1.0,
            size: [160, 160],
            clock,
            ask,
        };
        artist.look_at(&files, Some(view.clone()));
        loop {
            // Only one that hangs takes this long.
            bell.recv_timeout(Duration::from_secs(120)).expect("drawn");
            if let Some(seen) = artist.take().0.filter(|s| s.view == view) {
                return seen;
            }
        }
    };
    let first = drawn(0.0, (0, Ask::Rest));
    let lasting = &first.choices.lasting;
    let rests = first.stands.expect("it has a motion table").motion;
    let goes: MotionCommand = *lasting.iter().find(|m| **m != rests).expect("another");
    let walks = drawn(0.0, (1, Ask::Do(vec![goes])));
    assert_ne!(walks.stands, first.stands);
    // It is stopped a while after the last picture of it.
    let stopped = drawn(0.2, (2, Ask::Rest));
    assert_eq!(stopped.stands, first.stands);
    assert!(stopped.picture == first.picture, "it stands as at first");
}

#[test]
fn a_body_that_is_dressed_has_the_skin_hair_and_eyes_of_a_character() {
    require_dats();
    let store = RetailDatStore::open_dir(&dat_dir()).expect("the retail files");
    let files = DatFiles::new(Arc::new(store));
    let table = files.char_gen().expect("character creation");
    let sexes = table
        .heritage_groups
        .values()
        .flat_map(|h| h.sexes.values());
    // A leather coat, which says nothing of the head, the hands and the legs.
    let coat = 0x1000_0008;
    let mut seen = 0;
    for body in sexes.map(|s| s.setup.0) {
        let dressed = start::on(&files, body, coat, None, Some(0.5), None).objdesc;
        // The colors of skin, hair and eyes are the first of the palette.
        for place in [0, 24, 32] {
            let mut own = dressed.subpalettes.iter();
            let own = own.find(|p| p.offset == place).expect("its color");
            assert_ne!(own.palette_set.0, 0, "0x{body:08X} at {place}");
        }
        seen += 1;
    }
    assert!(seen > 8, "{seen}");
}

#[test]
fn a_part_has_colors_from_other_clothes_when_neither_its_look_nor_the_body_sets_them() {
    require_dats();
    let store = RetailDatStore::open_dir(&dat_dir()).expect("the retail files");
    // What a person wears around the hips from the first, and the skin of a thigh.
    let (hips, thigh) = (0x0500_0BB0, 0x0500_03D8);
    let range = |offset, length| PaletteRange {
        palette_set: DataId(0x0400_02B8),
        offset,
        length,
    };
    let looks = |subpalettes| ObjDesc {
        subpalettes,
        ..ObjDesc::default()
    };
    let bare = looks(vec![range(0, 24)]);
    assert!(start::borrows(&store, &bare, &[thigh, hips]));
    assert!(!start::borrows(&store, &bare, &[thigh]));
    let dyed = looks(vec![range(0, 24), range(64, 8)]);
    assert!(!start::borrows(&store, &dyed, &[thigh, hips]));
}

#[test]
fn a_texture_goes_with_the_one_of_the_same_side_on_another_body() {
    require_dats();
    let store = RetailDatStore::open_dir(&dat_dir()).expect("the retail files");
    let files = DatFiles::new(Arc::new(store));
    let shirt = files.clothing(0x1000_0001).expect("a shirt");
    let chest = |body: u32| {
        let on = &shirt.clothing_bases[&DataId(body)];
        on.iter()
            .find(|e| e.part_num == 9)
            .expect("a chest")
            .clone()
    };
    let (man, woman) = (chest(0x0200_0001), chest(0x0200_004E));
    let store = RetailDatStore::open_dir(&dat_dir()).expect("the retail files");
    let all = |put| start::textures(&store, put);
    // What is first on him is last on her.
    let (his, hers) = (all(man.object_id.0), all(woman.object_id.0));
    assert_eq!((his.len(), hers.len()), (2, 2));
    for (i, other) in [(0, 1), (1, 0)] {
        let found = start::goes_with(&store, &man, his[i], &woman);
        assert_eq!(found, Some(hers[other]), "{i}");
        // That needs no texture that is laid on both.
        let plain = |put: &ObjectEffect| ObjectEffect {
            texture_effects: Vec::new(),
            ..put.clone()
        };
        let found = start::goes_with(&store, &plain(&man), his[i], &plain(&woman));
        assert_eq!(found, Some(hers[other]), "{i}");
    }
}

/// A wing of a creature is modeled far from its own origin.
#[test]
fn a_part_by_itself_is_whole_and_in_the_middle_of_its_picture() {
    require_dats();
    let store = RetailDatStore::open_dir(&dat_dir()).expect("the retail files");
    let (rings, bell) = channel();
    let mut artist = Artist::new(Arc::new(move || {
        let _ = rings.send(());
    }));
    let of = || {
        Some(Body {
            setup: DataId(0x0100_0344),
            objdesc: ObjDesc::default(),
            scale: 1.0,
            motions: None,
        })
    };
    let small = Small {
        key: 1,
        side: 64,
        of: Arc::new(of),
        files: None,
    };
    artist.pictures(&(1, Arc::new(store)), vec![small]);
    let drawn = loop {
        // Only one that hangs takes this long.
        bell.recv_timeout(Duration::from_secs(120)).expect("drawn");
        if let Some(drawn) = artist.take().1.pop() {
            break drawn;
        }
    };
    let picture = drawn.picture.expect("the files have it");
    let points = picture.rgba.as_chunks::<4>().0.iter().enumerate();
    let on = points.filter(|(_, p)| p[..3] != GROUND);
    let across: Vec<usize> = on.map(|(i, _)| i % 64).collect();
    let (low, high) = (across.iter().min(), across.iter().max());
    let (low, high) = (low.expect("it is seen"), high.expect("it is seen"));
    assert!((low + high).abs_diff(64) < 12, "from {low} to {high}");
}

#[test]
fn a_cuirass_by_itself_fills_its_picture_as_it_cannot_on_a_whole_person() {
    require_dats();
    let store = Arc::new(RetailDatStore::open_dir(&dat_dir()).expect("the retail files"));
    let files = DatFiles::new(Arc::clone(&store));
    let (cuirass, silver) = (0x1000_00A0, Some(20));
    let worn = start::worn_in(&files, cuirass, silver, Some(0.5)).expect("it dresses people");
    let piece = start::piece(&files, cuirass, silver, Some(0.5)).expect("it dresses people");
    let (rings, bell) = channel();
    let mut artist = Artist::new(Arc::new(move || {
        let _ = rings.send(());
    }));
    let small = [(1, worn), (2, piece)].map(|(key, body)| Small {
        key,
        side: 64,
        of: Arc::new(move || Some(body.clone())),
        files: None,
    });
    artist.pictures(&(1, store), small.to_vec());
    let mut drawn = Vec::new();
    while drawn.len() < 2 {
        // Only one that hangs takes this long.
        bell.recv_timeout(Duration::from_secs(120)).expect("drawn");
        drawn.extend(artist.take().1);
    }
    drawn.sort_by_key(|d| d.key);
    // From the highest point of each that is seen to the lowest.
    let size = drawn.iter().map(|d| {
        let picture = d.picture.as_ref().expect("the files have it");
        let points = picture.rgba.as_chunks::<4>().0.iter().enumerate();
        let on: Vec<usize> = points
            .filter(|(_, p)| p[..3] != GROUND)
            .map(|p| p.0)
            .collect();
        (on.len(), on.last().expect("it is seen") / 64 - on[0] / 64)
    });
    let size: Vec<_> = size.collect();
    assert!(
        size.iter().all(|s| s.1 > 32),
        "both are as high as they can be: {size:?}"
    );
    // Framed as the person is, it would have a part of their points.
    assert!(size[1].0 > size[0].0, "{size:?}");
}
