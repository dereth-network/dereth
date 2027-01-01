//! Models of a person's own, brought in for a thing and for the parts of a body that wears a look.

use egui::{Key, Modifiers};
use lyceum_annals::brought::{Place, Says};
use lyceum_desk::Page;
use lyceum_foundry::picture_import::Picture;
use serde_json::{json, Value};

use super::dressed::{choose, open, world};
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
