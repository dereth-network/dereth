//! Pictures of a person's own, brought in as textures and laid on a part of a look.

use dereth_assets::material::Surface;
use dereth_assets::motion::{ClothingTable, ObjectEffect};
use dereth_assets::{Decode as _, GfxObj, Setup, SurfaceTexture};
use dereth_primitives::DataId;
use egui::{Key, Modifiers};
use lyceum_annals::brought::{Place, Says};
use lyceum_annals::own::MADE_FROM;
use lyceum_desk::{Page, Places};
use lyceum_foundry::picture_import::Picture;

use super::dressed::{choose, open, toy, world, CLOAK, DUMMY, SPARE};
use super::files::of;
use crate::small::{acts, at, nothing, press, put, rest, Scratch, Window, FORGED};
use crate::toy::BOX;

/// A picture of one color.
pub fn plain(s: &Scratch, name: &str, size: (u32, u32), [r, g, b]: [u8; 3]) -> String {
    let rgba = [r, g, b, 255].repeat((size.0 * size.1) as usize);
    let was = size;
    let png = Picture { rgba, size, was }.png().expect("a picture");
    let path = s.path().join(name);
    std::fs::write(&path, png).expect("its file");
    path.display().to_string()
}

/// Dye areas of that size: the right half.
pub fn half(s: &Scratch, name: &str, (w, h): (u32, u32)) -> String {
    let point = |i: u32| match i % w < w / 2 {
        true => [0, 0, 0, 255],
        false => [255; 4],
    };
    let rgba = (0..w * h).flat_map(point).collect();
    let (size, was) = ((w, h), (w, h));
    let png = Picture { rgba, size, was }.png().expect("a picture");
    let path = s.path().join(name);
    std::fs::write(&path, png).expect("its file");
    path.display().to_string()
}

fn brought(w: &Window) -> Vec<(Place, Says)> {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let all = view.places(usize::MAX).into_iter();
    all.filter_map(|p| Some((p.clone(), view.brought(&p).ok()??)))
        .collect()
}

fn text(w: &Window, path: &str) -> Option<String> {
    brought(w).into_iter().find_map(|(p, says)| match says {
        Says::Text(text) if p.path == path => Some(text),
        _ => None,
    })
}

/// On the page of a copy of the axe's look.
fn copied() -> (Scratch, Window) {
    let s = Scratch::new();
    let places = world(&s);
    copy(s, places)
}

/// The same in a world of a person's own, which has Save.
fn copied_of_ones_own() -> (Scratch, Window) {
    let s = Scratch::new();
    let places = world(&s);
    s.put(&format!("small/{MADE_FROM}"), "version = \"v0.3.0\"\n");
    copy(s, places)
}

fn copy(s: Scratch, places: Places) -> (Scratch, Window) {
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    (s, w)
}

#[test]
fn a_picture_is_brought_in_and_laid_on_a_part_in_one_step() {
    let (s, mut w) = copied();
    let before = brought(&w);
    let file = plain(&s, "war_paint.png", (12, 8), [9, 200, 9]);
    press(&mut w, "Import Texture…");
    assert!(w.has("Short Axe, Part 0"), "{:?}", w.names());
    put(&mut w, "File", &file);
    assert!(w.has("12 × 8 pixels"), "{:?}", w.names());
    let said = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(said(&w, "imported at 16 × 8"), "{:?}", w.names());
    press(&mut w, "Import");
    // Back at the look.
    assert!(w.has("Choose Texture…"), "{:?}", w.names());
    assert_eq!(acts(&w), 2);
    let look = text(&w, "records/short-axe.toml").expect("the look");
    assert!(
        look.contains("textures = [[0x05000011, \"war-paint\"]]"),
        "{look}"
    );
    assert!(
        !look.contains("part = 1"),
        "only the part that was chosen: {look}"
    );
    let rows = text(&w, "records/war-paint.toml").expect("the texture");
    assert!(rows.contains("title = \"War paint\""), "{rows}");
    let room = w.app().room().expect("a world is open");
    let numbers = room.picture().view().numbers();
    let has = |kind: &str| numbers[kind].keys().any(|n| n.ends_with(":war-paint"));
    assert!(
        has("surface-texture") && has("render-surface"),
        "{numbers:?}"
    );
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(brought(&w), before);
}

#[test]
fn a_texture_is_brought_in_with_its_dye_areas_in_one_step() {
    let (s, mut w) = copied();
    let before = brought(&w);
    press(&mut w, "Import Texture…");
    put(&mut w, "File", &plain(&s, "moss.png", (12, 8), [9, 200, 9]));
    // They get the size the texture gets: of another size it could not be made.
    put(&mut w, "Dye Areas", &half(&s, "where.png", (12, 8)));
    assert!(w.has("Import"), "{:?}", w.names());
    press(&mut w, "Import");
    assert_eq!(acts(&w), 2, "{:?}", w.names());
    let rows = text(&w, "records/moss.toml").expect("the texture");
    assert!(rows.contains("dye = \"art/moss-dye.png\""), "{rows}");
    assert!(!rows.contains("format"), "{rows}");
    let areas = |p: &(Place, Says)| p.0.path == "art/moss-dye.png";
    assert!(brought(&w).iter().any(areas), "{:?}", brought(&w));
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(brought(&w), before);
}

#[test]
fn dye_areas_with_nothing_white_are_told_of_and_can_be_taken_out_again() {
    let (s, mut w) = copied();
    press(&mut w, "Import Texture…");
    put(&mut w, "File", &plain(&s, "moss.png", (8, 8), [9, 200, 9]));
    put(&mut w, "Dye Areas", &plain(&s, "dark.png", (8, 8), [20; 3]));
    let said = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(said(&w, "nothing in it is white"), "{:?}", w.names());
    assert!(!w.has("Import"));
    w.click("Dye Areas").key_with(Modifiers::COMMAND, Key::A);
    w.key(Key::Backspace).key(Key::Tab);
    rest(&mut w);
    assert!(w.has("Import"), "{:?}", w.names());
    press(&mut w, "Import");
    let rows = text(&w, "records/moss.toml").expect("the texture");
    assert!(!rows.contains("dye"), "{rows}");
}

#[test]
fn a_texture_never_takes_the_file_another_ones_dye_areas_would_have() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    for name in ["moss-dye.png", "moss.png"] {
        plain(&s, name, (4, 4), [9, 200, 9]);
        w.drop_file(s.path().join(name));
        rest(&mut w);
        press(&mut w, "Import");
    }
    let all: Vec<String> = brought(&w).into_iter().map(|p| p.0.path).collect();
    let has = |path: &str| all.iter().any(|p| p == path);
    assert!(has("art/moss-dye.png") && has("art/moss-2.png"), "{all:?}");
}

#[test]
fn a_picture_that_is_let_go_of_over_the_window_is_brought_in_by_itself() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    let file = plain(&s, "sky.png", (4, 4), [1, 2, 3]);
    w.drop_file(&file);
    rest(&mut w);
    assert!(
        w.has("4 × 4 pixels") && !w.has("Apply To"),
        "{:?}",
        w.names()
    );
    put(&mut w, "Name", "Night Sky");
    press(&mut w, "Import");
    let rows = text(&w, "records/night-sky.toml").expect("the texture");
    assert!(rows.contains("title = \"Night Sky\""), "{rows}");
    // Once more it is another, not the same over again.
    w.drop_file(&file);
    rest(&mut w);
    put(&mut w, "Name", "Night Sky");
    press(&mut w, "Import");
    assert!(text(&w, "records/night-sky-2.toml").is_some());
}

#[test]
fn a_file_that_is_no_picture_is_told_of_and_read_again_when_it_is_asked_for() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    s.put("torn.png", "no picture");
    w.drop_file(s.path().join("torn.png"));
    rest(&mut w);
    let said = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(
        said(&w, "isn't a PNG picture") && !w.has("Import"),
        "{:?}",
        w.names()
    );
    plain(&s, "torn.png", (2, 2), [5; 3]);
    w.key(Key::F5);
    rest(&mut w);
    assert!(w.has("2 × 2 pixels") && w.has("Import"), "{:?}", w.names());
}

#[test]
fn another_texture_is_chosen_for_a_part_and_its_own_one_again() {
    let (s, mut w) = copied();
    let first = brought(&w);
    at(
        &mut w,
        FORGED,
        &Page::Texture(Some(plain(&s, "moss.png", (4, 4), [0, 90, 0]).into()), None),
    );
    press(&mut w, "Import");
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Choose Texture…");
    assert!(w.has("Moss"), "{:?}", w.names());
    w.type_text("moss");
    rest(&mut w);
    w.key(Key::Enter);
    rest(&mut w);
    let look = text(&w, "records/short-axe.toml").expect("the look");
    assert!(look.contains("[[0x05000011, \"moss\"]]"), "{look}");
    press(&mut w, "Choose Texture…");
    w.type_text("0x05000011");
    rest(&mut w);
    w.key(Key::Enter);
    rest(&mut w);
    let look = text(&w, "records/short-axe.toml").expect("the look");
    assert!(
        !look.contains("moss") && !look.contains("0x05000011"),
        "{look}"
    );
    assert!(first.len() + 2 == brought(&w).len());
}

#[test]
fn a_picture_is_chosen_in_the_systems_dialog() {
    let (s, mut w) = copied();
    press(&mut w, "Import Texture…");
    // Nothing chosen, nothing done.
    press(&mut w, "Browse…");
    assert!(!w.has("Import"), "{:?}", w.names());
    let asked = w.browsed().last().expect("a dialog");
    assert_eq!(
        (asked.ends.as_slice(), asked.many),
        (&["png".to_owned()][..], false)
    );
    let file = plain(&s, "moss.png", (4, 4), [0, 90, 0]);
    w.choose([file.into()]);
    press(&mut w, "Browse…");
    assert!(
        w.has("4 × 4 pixels") && w.has("Short Axe, Part 0"),
        "{:?}",
        w.names()
    );
    press(&mut w, "Import");
    let look = text(&w, "records/short-axe.toml").expect("the look");
    assert!(look.contains("[[0x05000011, \"moss\"]]"), "{look}");
}

/// On the page of a copy of the axe's look, which dresses two other bodies as well: on the spare one
/// its sides have another texture than on the dummy, and that of the top is first. On the third one
/// only the top has any.
fn on_three_bodies() -> (Scratch, Window) {
    let s = Scratch::new();
    let _ = world(&s);
    let mut toy = toy();
    let third = DataId(0x0200_0008);
    let [side, top] = [0x22, 0x23].map(|n| {
        let texture = SurfaceTexture {
            id: DataId(0x0500_0000 | n),
            data_category: 0,
            unknown_byte: 2,
            source_levels: vec![DataId(0x0600_0011)],
        };
        toy.put_portal(texture.id, texture.encode());
        let surface = Surface {
            surface_type: 2,
            orig_texture_id: Some(texture.id),
            orig_palette_id: Some(DataId(0x0400_0001)),
            color_value: None,
            translucency: 0.0,
            luminosity: 0.0,
            diffuse: 1.0,
        };
        toy.put_portal(DataId(0x0800_0000 | n), surface.encode());
        DataId(0x0800_0000 | n)
    });
    let first = GfxObj::decode_payload(BOX, &toy.records()[0][&BOX.0]).expect("the box");
    let plain = first.surfaces[1];
    let mut put = |id, surfaces: [DataId; 2]| {
        let mut other = first.clone();
        other.id = DataId(id);
        other.surfaces = surfaces.to_vec();
        for side in &mut other.polygons {
            side.pos_surface = 1 - side.pos_surface;
        }
        toy.put_portal(other.id, other.encode());
        other.id
    };
    let boxes = [
        put(0x0100_0021, [top, side]),
        put(0x0100_0022, [top, plain]),
    ];
    let mut body = Setup::decode_payload(SPARE, &toy.records()[0][&SPARE.0]).expect("a body");
    body.id = third;
    toy.put_portal(third, body.encode());
    let cloak = &toy.records()[0][&CLOAK.0];
    let mut cloak = ClothingTable::decode_payload(CLOAK, cloak).expect("the cloak");
    assert!(cloak.clothing_bases.contains_key(&DUMMY));
    for (body, object_id) in [SPARE, third].into_iter().zip(boxes) {
        let on = ObjectEffect {
            part_num: 0,
            object_id,
            texture_effects: Vec::new(),
        };
        cloak.clothing_bases.insert(body, vec![on]);
    }
    toy.put_portal(CLOAK, cloak.encode().expect("a small table"));
    let mut w = open(&nothing(), &s, Some(of(&s, &toy)));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    (s, w)
}

#[test]
fn a_texture_is_laid_on_the_same_side_of_every_body_and_who_lays_it_reads_where_that_cant_be() {
    let (s, mut w) = on_three_bodies();
    let file = plain(&s, "moss.png", (4, 4), [0, 90, 0]);
    let but = "Not changed on Model 0x02000008: that part is different there.";
    assert!(w.has(but), "{:?}", w.names());
    press(&mut w, "Import Texture…");
    assert!(w.has(but), "{:?}", w.names());
    put(&mut w, "File", &file);
    press(&mut w, "Import");
    let look = text(&w, "records/short-axe.toml").expect("the look");
    for old in ["0x05000011", "0x05000022"] {
        let laid = format!("textures = [[{old}, \"moss\"]]");
        assert_eq!(look.matches(&laid).count(), 1, "{old}: {look}");
    }
    assert!(!look.contains("0x05000023"), "{look}");
    // One that is there already goes in the same places.
    press(&mut w, "Choose Texture…");
    w.type_text("0x05000011");
    rest(&mut w);
    w.key(Key::Enter);
    rest(&mut w);
    let look = text(&w, "records/short-axe.toml").expect("the look");
    assert!(!look.contains("moss"), "{look}");
    // And on one body alone there is nothing to say of the others.
    press(&mut w, "Change on all bodies");
    assert!(!w.has(but), "{:?}", w.names());
}

#[test]
fn after_save_the_part_is_still_chosen_and_every_file_is_counted() {
    let (s, mut w) = copied_of_ones_own();
    press(&mut w, "Part 1");
    press(&mut w, "Import Texture…");
    put(&mut w, "File", &plain(&s, "moss.png", (4, 4), [0, 90, 0]));
    press(&mut w, "Import");
    w.key_with(Modifiers::COMMAND, Key::S);
    w.wait_for("the world to be read again", |d| {
        let room = d.room();
        !d.is_waiting() && room.is_some_and(|r| r.picture().work.acts().len() == 0)
    });
    rest(&mut w);
    let said = |what: &str| w.names().iter().any(|n| n.contains(what));
    // The thing, its look, the texture, its picture, and the numbers of them.
    assert!(said("Saved. Changed 5 files."), "{:?}", w.names());
    press(&mut w, "Import Texture…");
    assert!(w.has("Short Axe, Part 1"), "{:?}", w.names());
}
