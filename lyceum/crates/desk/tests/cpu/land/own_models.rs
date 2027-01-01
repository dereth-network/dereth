//! Models of a person's own, brought in for a thing and for the parts of a body that wears a look.

use std::collections::BTreeMap;

use dereth_assets::tables::{CharGen, HeritageGroup, ObjDesc, SexCg};
use dereth_assets::{Decode as _, Setup};
use dereth_primitives::DataId;
use egui::{Key, Modifiers};
use lyceum_annals::brought::{Place, Says};
use lyceum_desk::Page;
use lyceum_foundry::picture_import::Picture;
use serde_json::{json, Value};

use super::dressed::{choose, open, toy, world, DUMMY, SPARE};
use super::files::of;
use super::own_textures::{half, plain};
use crate::small::{acts, at, nothing, press, put, reads, rest, Scratch, Window, FORGED};

/// A model in a file of its own: for each of `nodes`, its name and how high it is, a block a meter
/// wide, painted with the picture `color` beside it.
pub fn blocks(s: &Scratch, name: &str, nodes: &[(&str, f32)], color: &str) -> String {
    let corner = |i: u32| [0, 1, 2].map(|axis| f32::from(u8::from(i >> axis & 1 == 1)) - 0.5);
    let corners: Vec<[f32; 3]> = (0..8).map(corner).collect();
    let sides: [[u16; 4]; 6] = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let places: Vec<u16> = sides
        .iter()
        .flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d])
        .collect();
    let mut bytes: Vec<u8> = corners
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    bytes.extend(
        corners
            .iter()
            .flat_map(|c| [c[0] + 0.5, c[1] + 0.5])
            .flat_map(f32::to_le_bytes),
    );
    bytes.extend(places.iter().flat_map(|v| v.to_le_bytes()));
    std::fs::write(s.path().join(format!("{name}.bin")), &bytes).expect("its numbers");
    let node = |(name, high): &(&str, f32)| json!({ "name": name, "mesh": 0, "translation": [0.0, high, 0.0] });
    let all: Vec<Value> = nodes.iter().map(node).collect();
    let scene = json!({
        "asset": { "version": "2.0" },
        "scenes": [{ "nodes": (0..nodes.len()).collect::<Vec<_>>() }],
        "nodes": all,
        "meshes": [{ "primitives": [{
            "attributes": { "POSITION": 0, "TEXCOORD_0": 1 }, "indices": 2, "material": 0,
        }] }],
        "materials": [{ "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } }],
        "textures": [{ "source": 0 }],
        "images": [{ "uri": color }],
        "buffers": [{ "uri": format!("{name}.bin"), "byteLength": bytes.len() }],
        "bufferViews": [
            { "buffer": 0, "byteLength": 96 },
            { "buffer": 0, "byteOffset": 96, "byteLength": 64 },
            { "buffer": 0, "byteOffset": 160, "byteLength": 72 },
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3",
              "min": [-0.5, -0.5, -0.5], "max": [0.5, 0.5, 0.5] },
            { "bufferView": 1, "componentType": 5126, "count": 8, "type": "VEC2" },
            { "bufferView": 2, "componentType": 5123, "count": 36, "type": "SCALAR" },
        ],
    });
    let file = format!("{name}.gltf");
    s.put(&file, &scene.to_string());
    s.path().join(file).display().to_string()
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

fn said(w: &Window, what: &str) -> bool {
    w.names().iter().any(|n| n.contains(what))
}

/// The number the world gives the record `name` of the kind `kind`.
fn id(w: &Window, kind: &str, name: &str) -> Option<u32> {
    let numbers = w.app().room()?.picture().view().numbers();
    let mut all = numbers.get(kind)?.iter();
    all.find(|n| n.0.ends_with(&format!(":{name}")))
        .map(|n| *n.1)
}

fn begun() -> (Scratch, Window) {
    let s = Scratch::new();
    let places = world(&s);
    plain(&s, "iron.png", (8, 8), [90, 90, 110]);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    (s, w)
}

#[test]
fn a_thing_gets_a_model_from_a_file_in_one_step() {
    let (s, mut w) = begun();
    let before = brought(&w);
    let file = blocks(&s, "war_anvil", &[("base", 0.5), ("horn", 1.5)], "iron.png");
    press(&mut w, "Import Model");
    assert!(w.has("Apply To") && w.has("Short Axe"), "{:?}", w.names());
    put(&mut w, "File", &file);
    assert!(w.has("1.00 × 1.00 × 2.00 m"), "{:?}", w.names());
    assert!(w.has("24") && w.has("Collision"), "{:?}", w.names());
    press(&mut w, "Import");
    assert_eq!(acts(&w), 1);
    let row = text(&w, "records/war-anvil.toml").expect("the model");
    assert!(
        row.contains("title = \"War anvil\"") && row.contains("collision = \"mesh\""),
        "{row}"
    );
    let setup = id(&w, "setup", "war-anvil").expect("its number");
    assert!(id(&w, "gfxobj", "war-anvil-part-1-lod-0").is_some());
    let looks = reads(&w, "thing 1", "did.Setup", FORGED);
    assert_eq!(looks, Some(toml::Value::from(i64::from(setup))));
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(brought(&w), before);
}

#[test]
fn each_mesh_goes_on_a_part_of_the_body_and_who_imports_it_says_the_ones_no_name_does() {
    let (s, mut w) = begun();
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    let file = blocks(
        &s,
        "plate",
        &[("part_01", 0.5), ("Cuirass", 1.5)],
        "iron.png",
    );
    press(&mut w, "Import Model…");
    put(&mut w, "File", &file);
    assert!(
        said(&w, "one has none") && !w.has("Import") && !said(&w, "can't be used"),
        "{:?}",
        w.names()
    );
    press(&mut w, "Cuirass");
    press(&mut w, "Part 1");
    assert!(said(&w, "both for Part 1"), "{:?}", w.names());
    press(&mut w, "Cuirass");
    press(&mut w, "Part 0");
    press(&mut w, "Import");
    assert_eq!(acts(&w), 2);
    let look = text(&w, "records/short-axe.toml").expect("the look");
    assert!(
        look.contains("part = 0, model = \"plate-cuirass-lod-0\"")
            && look.contains("part = 1, model = \"plate-part-01-lod-0\""),
        "{look}"
    );
    let row = text(&w, "records/plate.toml").expect("the model");
    assert!(
        row.contains("body = 0x02000006") && row.contains("\"Cuirass\" = 0"),
        "{row}"
    );
    assert!(!row.contains("part_01"), "its name says it: {row}");
    assert!(w.has("Choose Part…"), "back at the look: {:?}", w.names());
}

#[test]
fn a_model_for_a_look_is_brought_in_with_its_dye_areas() {
    let (s, mut w) = begun();
    plain(&s, "moss.png", (8, 8), [9, 200, 9]);
    let file = blocks(&s, "plate", &[("part_01", 0.5)], "moss.png");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    press(&mut w, "Import Model…");
    put(&mut w, "File", &file);
    put(&mut w, "Dye Areas", &half(&s, "where.png", (8, 8)));
    assert!(w.has("Import"), "{:?}", w.names());
    press(&mut w, "Import");
    let row = text(&w, "records/plate.toml").expect("the model");
    assert!(row.contains("dye = \"art/plate-dye.png\""), "{row}");
    // What the dyes need beside it is none of its textures.
    press(&mut w, "Part 1");
    assert!(w.has("Texture") && !w.has("Texture 2"), "{:?}", w.names());
    let has = |w: &Window, path: &str| brought(w).iter().any(|b| b.0.path == path);
    assert!(has(&w, "art/plate-dye.png") && has(&w, "art/plate.glb"));
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert!(!has(&w, "art/plate-dye.png"));
}

#[test]
fn only_what_dyes_can_color_is_asked_for_dye_areas() {
    let (s, mut w) = begun();
    let file = blocks(&s, "post", &[("post", 0.5)], "iron.png");
    // A thing by itself has no color schemes.
    press(&mut w, "Import Model");
    put(&mut w, "File", &file);
    assert!(w.has("Import") && !w.has("Dye Areas"), "{:?}", w.names());
    // See-through points can't be dyed on a model.
    let rgba = [9, 200, 9, 0].repeat(64);
    let (size, was) = ((8, 8), (8, 8));
    let png = Picture { rgba, size, was }.png().expect("a picture");
    std::fs::write(s.path().join("glass.png"), png).expect("its file");
    let file = blocks(&s, "pane", &[("pane", 0.5)], "glass.png");
    at(&mut w, FORGED, &Page::Model(Some(file.into()), None));
    let why = "Only for a texture without see-through areas.";
    assert!(w.has(why) && w.has("Import"), "{:?}", w.names());
}

#[test]
fn a_model_that_is_let_go_of_over_the_window_is_brought_in_and_can_be_chosen() {
    let (s, mut w) = begun();
    let file = blocks(&s, "anvil", &[("anvil", 0.5)], "iron.png");
    w.drop_file(&file);
    rest(&mut w);
    assert!(!w.has("Apply To") && w.has("Import"), "{:?}", w.names());
    put(&mut w, "Name", "Forge");
    press(&mut w, "Import");
    assert!(text(&w, "records/forge.toml").is_some());
    choose(&mut w, "thing 1");
    w.key_with(Modifiers::COMMAND, Key::K);
    w.type_text("Change Model").key(Key::Enter);
    rest(&mut w);
    w.type_text("forge");
    rest(&mut w);
    w.key(Key::Enter);
    rest(&mut w);
    assert_eq!(acts(&w), 2, "{:?}", w.names());
}

#[test]
fn a_model_the_game_cant_have_is_told_of_and_read_again_when_it_is_asked_for() {
    let (s, mut w) = begun();
    let file = blocks(
        &s,
        "anvil",
        &[("anvil", 0.5), ("horn_lod1", 0.5)],
        "iron.png",
    );
    press(&mut w, "Import Model");
    put(&mut w, "File", &file);
    assert!(
        said(&w, "horn has lower detail but no base mesh"),
        "{:?}",
        w.names()
    );
    assert!(!w.has("Import"));
    blocks(&s, "anvil", &[("anvil", 0.5)], "iron.png");
    w.key(Key::F5);
    rest(&mut w);
    assert!(w.has("Import"), "{:?}", w.names());
}

/// Character creation where a person has the body of the dummy.
fn people() -> CharGen {
    const TABLE: DataId = DataId(0x0E00_0002);
    let none = DataId(0);
    let sex = SexCg {
        naming_help: None,
        name: "Male".to_owned(),
        scale: 100,
        setup: DUMMY,
        sound_table: none,
        icon: 0,
        base_palette: DataId(0x0400_007E),
        skin_palset: none,
        physics_table: none,
        motion_table: none,
        combat_table: none,
        base_objdesc: ObjDesc {
            version: 0x11,
            palette: None,
            subpalettes: Vec::new(),
            texture_changes: Vec::new(),
            anim_part_changes: Vec::new(),
        },
        hair_colors: Vec::new(),
        hair_styles: Vec::new(),
        eye_colors: Vec::new(),
        eye_strips: Vec::new(),
        nose_strips: Vec::new(),
        mouth_strips: Vec::new(),
        headgear: Vec::new(),
        shirts: Vec::new(),
        pants: Vec::new(),
        footwear: Vec::new(),
        clothing_colors: Vec::new(),
    };
    let group = HeritageGroup {
        description: None,
        name: "Aluvian".to_owned(),
        icon: 0,
        setup: DUMMY,
        environment_setup: none,
        attribute_credits: 0,
        skill_credits: 0,
        primary_start_areas: Vec::new(),
        secondary_start_areas: Vec::new(),
        skills: Vec::new(),
        templates: Vec::new(),
        sex_order: vec![1],
        template_presentations: BTreeMap::new(),
        sex_table_marker: 1,
        sexes: BTreeMap::from([(1, sex)]),
    };
    CharGen {
        help_strings: Vec::new(),
        id: TABLE,
        second_data_id: none,
        starter_areas: Vec::new(),
        hg_table_marker: 1,
        heritage_order: vec![1],
        heritage_groups: BTreeMap::from([(1, group)]),
    }
}

/// A copy of the look of the cloak, which people wear; dropped it is a model of `parts` parts.
fn cloak(parts: usize) -> (Scratch, Window) {
    cloak_in(parts, 0x0400_007E)
}

/// The same of a cloak whose own palette is `under`.
fn cloak_in(parts: usize, under: u32) -> (Scratch, Window) {
    let s = Scratch::new();
    let _ = world(&s);
    let base = "small/base/rows.toml";
    let rows = std::fs::read_to_string(s.path().join(base)).expect("the rows");
    let was = format!("string.Name = \"Cloak\"\ndid.Setup = {}\n", DUMMY.0);
    let now = format!("string.Name = \"Cloak\"\ndid.Setup = {}\n", SPARE.0);
    let (before, its) = rows.split_once(&was).expect("the cloak");
    let palette = format!("did.PaletteBase = {}\n", 0x0400_007E_u32);
    let its = its.replacen(&palette, &format!("did.PaletteBase = {under}\n"), 1);
    s.put(base, &format!("{before}{now}{its}"));
    let mut toy = toy();
    let table = people();
    toy.put_portal(table.id, table.encode());
    let mut one = Setup::decode_payload(SPARE, &toy.records()[0][&SPARE.0]).expect("a setup");
    one.parts.truncate(parts);
    for of in one.parent_index.iter_mut() {
        of.truncate(parts);
    }
    for of in one.default_scale.iter_mut() {
        of.truncate(parts);
    }
    for at in one.placement_frames.values_mut() {
        at.frames.truncate(parts);
    }
    toy.put_portal(SPARE, one.encode());
    plain(&s, "iron.png", (8, 8), [90, 90, 110]);
    let mut w = open(&nothing(), &s, Some(of(&s, &toy)));
    choose(&mut w, "thing 6");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    (s, w)
}

/// A person is drawn in the palette of people, whatever palette the item has of its own: what is
/// imported is colored there.
#[test]
fn what_people_wear_is_colored_also_when_the_item_has_a_palette_of_its_own() {
    let (s, mut w) = cloak_in(1, 0x0400_0010);
    imports(&s, &mut w, "plate", &[("part_00", 0.5), ("part_01", 1.5)]);
    assert!(w.has("Import"), "{:?}", w.names());
    let why = "The colors of this look don't change imported artwork.";
    assert!(!w.has(why), "{:?}", w.names());
}

fn imports(s: &Scratch, w: &mut Window, name: &str, nodes: &[(&str, f32)]) {
    let file = blocks(s, name, nodes, "iron.png");
    press(w, "Import Model…");
    put(w, "File", &file);
}

#[test]
fn a_model_that_people_wear_gets_a_mesh_for_the_ground_where_the_item_lies() {
    let (s, mut w) = cloak(1);
    let before = brought(&w);
    let both = [("part_00", 0.5), ("part_01", 1.5)];
    imports(&s, &mut w, "plate", &both);
    assert!(w.has("Made from this model."), "{:?}", w.names());
    press(&mut w, "Import");
    let row = text(&w, "records/plate.toml").expect("the model");
    assert!(row.contains("ground = \"ground\""), "{row}");
    let look = text(&w, "records/cloak.toml").expect("the look");
    let look: toml::Table = look.parse().expect("a file of records");
    let bodies = look["clothing"][0]["body"].as_array().expect("bodies");
    let lies = bodies
        .iter()
        .find(|b| b["setup"].as_integer() == Some(i64::from(SPARE.0)));
    let parts = lies.expect("the item")["parts"].as_array().expect("parts");
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0]["part"].as_integer(), Some(0));
    assert_eq!(parts[0]["model"].as_str(), Some("plate-ground-lod-0"));
    assert!(id(&w, "gfxobj", "plate-ground-lod-0").is_some());
    // It is one of the bodies of the look then.
    press(&mut w, "Aluvian Male");
    assert!(w.has("On the ground"), "{:?}", w.names());
    w.key(Key::Escape);
    rest(&mut w);
    // What is only for a part of it doesn't lie there in the place of all of it.
    let whole = text(&w, "records/cloak.toml");
    imports(&s, &mut w, "belt", &both[..1]);
    let why = "Not changed. This model covers only some parts of the look.";
    assert!(w.has(why), "{:?}", w.names());
    press(&mut w, "Import");
    assert!(!text(&w, "records/belt.toml")
        .expect("it")
        .contains("ground"));
    let look = text(&w, "records/cloak.toml").expect("the look");
    assert!(look.contains("plate-ground-lod-0") && look.contains("belt-part-00-lod-0"));
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(text(&w, "records/cloak.toml"), whole);
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(brought(&w), before);
}

#[test]
fn an_item_of_more_than_one_part_gets_no_mesh_for_the_ground_and_that_is_said() {
    let (s, mut w) = cloak(2);
    imports(&s, &mut w, "plate", &[("part_00", 0.5), ("part_01", 1.5)]);
    let why = "Can't be made: the item's model isn't just one part.";
    assert!(w.has(why), "{:?}", w.names());
    press(&mut w, "Import");
    assert!(!text(&w, "records/plate.toml")
        .expect("it")
        .contains("ground"));
    let look = text(&w, "records/cloak.toml").expect("the look");
    assert!(!look.contains("0x02000007"), "{look}");
}
