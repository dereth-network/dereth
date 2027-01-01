//! Behaviour: none (tooling: a pack's own clothing made on the Tables tab's Clothing page over the retail dats)
//! A weenie is given a copy of its clothing look to change: it wears the copy, drawn in the
//! page's own preview. A color scheme dyed, a part taken from another look and one left bare each
//! show there and on the weenie, and go again as they were. A spawn that wears the pack's
//! clothing is drawn again in the world view each time it is dyed.
//! Fixture: the server database of the preview's tests, whose shirt is the one copied.

use dereth_assets::motion::ClothingTable;
use dereth_assets::Decode;
use dereth_dat::ModernDat;
use dereth_primitives::{DataId, Vec3};
use lyceum_editor::app::{EditorApp, FormEdit};
use lyceum_foundry::clothing_edit::{Dye, Undyed};
use lyceum_foundry::content::PropertyKind;
use lyceum_foundry::edit::{Op, Weenie};
use lyceum_foundry::script::Action as Edit;

use super::appearance::{differing, editor_on_server, lit, open_still, pixels_in, written, SHIRT};
use crate::{capture, change_in_world, click, gpu_lock, shots, HOLTBURG};

/// A man's body, and the chest among its parts.
const MAN: u32 = 0x0200_0001;
const CHEST: u32 = 9;

/// The page's control `name`, where it was drawn last.
fn control(ed: &EditorApp, name: &str) -> egui::Rect {
    let v = &ed.tables.clothing;
    let at = v.drawn.iter().find(|(n, _)| n == name).map(|(_, r)| *r);
    at.unwrap_or_else(|| panic!("no {name} among {:?}", v.drawn))
}

fn press(ed: &mut EditorApp, name: &str) {
    let at = control(ed, name).center();
    click(ed, (at.x, at.y));
    for _ in 0..3 {
        ed.frame();
    }
    assert_eq!(ed.panels.message, "", "after {name}");
}

/// The page's preview, its pixels once it holds still.
fn look(ed: &mut EditorApp, dir: &std::path::Path, name: &str) -> Vec<[u8; 3]> {
    let p = &mut ed.tables.clothing.preview;
    (p.turning, p.heading) = (false, 0.0);
    for _ in 0..3 {
        ed.frame();
    }
    let r = ed
        .tables
        .clothing
        .preview
        .rect
        .expect("the preview is drawn");
    let (_, px) = pixels_in(ed, dir, r);
    std::fs::copy(dir.join("frame.png"), shots("clothing").join(name)).unwrap();
    px
}

/// The pack's own clothing as it is compiled now.
fn table(ed: &EditorApp) -> ClothingTable {
    let own = ed.own_clothing();
    let id = own[0].id.expect("numbered");
    let bytes = &ed.session.compiled().records[&ModernDat::Portal][&id].bytes;
    ClothingTable::decode_payload(DataId(id), bytes).unwrap()
}

#[test]
fn a_weenies_clothing_is_copied_dyed_and_given_another_looks_part_and_drawn_so() {
    let _gpu = gpu_lock();
    let (dir, mut ed) = editor_on_server("editor-clothing");
    ed.server_class_now(SHIRT).unwrap().expect("its rows");
    change_in_world(&mut ed, SHIRT);
    let shirt = Weenie::Class(SHIRT);
    open_still(&mut ed, &shirt);
    let on_weenie = |ed: &mut EditorApp, dir: &std::path::Path| {
        let r = ed.appearance.preview.rect.expect("drawn");
        pixels_in(ed, dir, r).1
    };
    let files = on_weenie(&mut ed, dir.path());

    // A copy of its own, by the link under its look.
    let link = ed.form_fields.iter().find(|(k, _)| k == "clothing own");
    let at = link.expect("the link").1.center();
    click(&mut ed, (at.x, at.y));
    for _ in 0..4 {
        ed.frame();
    }
    assert_eq!(ed.panels.message, "");
    assert_eq!(
        written(&mut ed, &shirt, PropertyKind::DataId, 7).as_deref(),
        Some("{{clothing:holtburg:shirt}}")
    );
    assert_eq!(ed.tables.clothing.open.as_deref(), Some("holtburg:shirt"));
    assert_eq!(differing(&files, &on_weenie(&mut ed, dir.path())), 0);

    capture(&mut ed, dir.path());
    std::fs::copy(
        dir.path().join("frame.png"),
        shots("clothing").join("open.png"),
    )
    .unwrap();

    // On a man, in green, dyed by the slider.
    ed.tables.clothing.body = Some(MAN);
    ed.wait_for_clothing();
    press(&mut ed, "scheme 8");
    let green = look(&mut ed, dir.path(), "green.png");
    assert!(lit(&green) > green.len() / 20, "drawn");
    let bright = control(&ed, "brightness");
    click(&mut ed, (bright.min.x + 4.0, bright.center().y));
    let dark = look(&mut ed, dir.path(), "dark.png");
    assert!(differing(&green, &dark) > green.len() / 100, "darker");
    let worn = on_weenie(&mut ed, dir.path());
    assert!(differing(&files, &worn) > 100, "on the weenie too");
    // Dyed again: neither keeps the colors it had.
    let bright = control(&ed, "brightness");
    click(&mut ed, (bright.min.x + 95.0, bright.center().y));
    let light = look(&mut ed, dir.path(), "light.png");
    assert!(differing(&dark, &light) > green.len() / 100, "lighter");
    assert!(differing(&worn, &on_weenie(&mut ed, dir.path())) > 100);
    press(&mut ed, "scheme as it was");
    let back = look(&mut ed, dir.path(), "as-it-was.png");
    assert_eq!(differing(&green, &back), 0);

    // Its chest taken from another look.
    press(&mut ed, &format!("part {CHEST}"));
    capture(&mut ed, dir.path());
    std::fs::copy(
        dir.path().join("frame.png"),
        shots("clothing").join("part.png"),
    )
    .unwrap();
    press(&mut ed, "take from");
    for _ in 0..40 {
        ed.frame();
    }
    capture(&mut ed, dir.path());
    std::fs::copy(
        dir.path().join("frame.png"),
        shots("clothing").join("take.png"),
    )
    .unwrap();
    let v = &ed.tables.clothing.drawn;
    let mut others = v.iter().filter(|(n, _)| n.starts_with("take 1"));
    let other = others.nth(3).expect("other looks").0.clone();
    press(&mut ed, &other);
    let taken = u32::from_str_radix(&other[5..], 16).unwrap();
    let chest = |t: &ClothingTable| {
        let of = &t.clothing_bases[&DataId(MAN)];
        of.iter().find(|e| e.part_num == CHEST).cloned()
    };
    let theirs = {
        let bytes = ed.session.base().read_portal(DataId(taken)).unwrap();
        ClothingTable::decode_payload(DataId(taken), &bytes).unwrap()
    };
    assert_eq!(chest(&table(&ed)), chest(&theirs));
    look(&mut ed, dir.path(), "another-chest.png");
    press(&mut ed, "bare");
    assert_eq!(chest(&table(&ed)), None);
    press(&mut ed, "part as it was");
    let like = ed.session.base().read_portal(DataId(0x1000_0001)).unwrap();
    let mut like = ClothingTable::decode_payload(DataId(0x1000_0001), &like).unwrap();
    like.id = table(&ed).id;
    assert_eq!(table(&ed), like, "the copy again");

    // Another from the list, which nothing wears: it can go.
    press(&mut ed, "back");
    ed.tables.clothing.new = ("Old Shirt".to_owned(), Some(0x1000_0001));
    ed.frame();
    capture(&mut ed, dir.path());
    std::fs::copy(
        dir.path().join("frame.png"),
        shots("clothing").join("list.png"),
    )
    .unwrap();
    press(&mut ed, "add");
    assert_eq!(
        ed.tables.clothing.open.as_deref(),
        Some("holtburg:old-shirt")
    );
    assert_eq!(ed.own_clothing().len(), 2);
    press(&mut ed, "delete");
    assert_eq!(ed.tables.clothing.open, None);
    assert_eq!(ed.own_clothing().len(), 1);
}

/// The world view's pixels around its middle.
fn middle(ed: &mut EditorApp, dir: &std::path::Path, name: &str) -> Vec<[u8; 3]> {
    for _ in 0..4 {
        ed.frame();
    }
    let view = ed.world_rect.expect("the world view");
    let r = egui::Rect::from_center_size(view.center(), egui::vec2(160.0, 160.0));
    let (_, px) = pixels_in(ed, dir, r);
    std::fs::copy(dir.join("frame.png"), shots("clothing").join(name)).unwrap();
    px
}

#[test]
fn a_spawn_wearing_the_packs_clothing_is_drawn_again_each_time_it_is_dyed() {
    let _gpu = gpu_lock();
    let (dir, mut ed) = editor_on_server("editor-clothing-world");
    ed.server_class_now(SHIRT).unwrap().expect("its rows");
    change_in_world(&mut ed, SHIRT);
    let symbol = ed.copy_clothing("Shirt", 0x1000_0001).unwrap();
    let shirt = Weenie::Class(SHIRT);
    ed.form_edit(
        &shirt,
        &FormEdit::Property {
            kind: PropertyKind::DataId,
            id: 7,
            value: Some(format!("{{{{clothing:{symbol}}}}}")),
        },
    )
    .unwrap();
    let z = ed.session.ground(HOLTBURG, 60.0, 40.0).unwrap();
    ed.edit(&Edit::Op(Op::PlaceSpawn {
        landblock: HOLTBURG,
        weenie: shirt.clone(),
        origin: Vec3::new(60.0, 40.0, z + 0.5),
        heading: 180.0,
    }))
    .unwrap();
    // Nothing over it.
    ed.selection = None;
    ed.editor.open = false;
    ed.look_at(HOLTBURG, Vec3::new(60.0, 40.0, z + 0.5), 2.0, 0.0, -30.0);
    let green = middle(&mut ed, dir.path(), "world-green.png");
    let dye = |ed: &mut EditorApp, tint: u32| {
        let file = ed.own_clothing()[0].file.clone();
        let text = ed.session.rows_text(&file);
        let like = ed.session.base().read_portal(DataId(0x1000_0001)).unwrap();
        let like = ClothingTable::decode_payload(DataId(0x1000_0001), &like).unwrap();
        let sets = like.palette_templates[&8].subpalette_effects.iter();
        let sets = sets.map(|e| {
            let ranges = e.ranges.iter().map(|r| (r.offset, r.length)).collect();
            (e.palette_set.0, ranges)
        });
        let from = Undyed {
            like: 8,
            sets: sets.collect(),
        };
        let dye = Dye {
            tint: Some(tint),
            brightness: 1.5,
        };
        let text = lyceum_foundry::clothing_edit::dye(text.as_deref(), "shirt", 8, &from, dye);
        let text = text.unwrap();
        ed.edit(&Edit::Op(Op::WriteTables { file, text })).unwrap();
    };
    dye(&mut ed, 0x00FF_0000);
    let red = middle(&mut ed, dir.path(), "world-red.png");
    dye(&mut ed, 0x0000_00FF);
    let blue = middle(&mut ed, dir.path(), "world-blue.png");
    let some = green.len() / 100;
    assert!(differing(&green, &red) > some, "red after green");
    assert!(differing(&red, &blue) > some, "blue after red");
    ed.edit(&Edit::Undo).unwrap();
    ed.edit(&Edit::Undo).unwrap();
    let back = middle(&mut ed, dir.path(), "world-back.png");
    assert!(differing(&back, &blue) > some, "undone");
    assert!(differing(&back, &green) < some, "green again");
}
