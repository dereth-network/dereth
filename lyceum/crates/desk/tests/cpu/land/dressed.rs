//! A small world whose things have a model with clothes on it, in colors and shades.

// Each test binary uses its own part of it.
#![allow(dead_code)]

use std::collections::BTreeMap;

use dereth_assets::material::{Palette, PaletteSet, Surface};
use dereth_assets::motion::{
    ClothingTable, ObjectEffect, PaletteEffect, PaletteRange, PaletteTemplate,
};
use dereth_assets::{Decode as _, RenderSurface, Setup, SurfaceTexture};
use dereth_primitives::DataId;
use lyceum_desk::{Page, Places};
use lyceum_window::Gpu;

use super::files::of;
use crate::small::{at, opened, opening_dressed, rest, window_on, write, Scratch, Window, FORGED};
use crate::toy::{Toy, BOX, TOWER};

/// Two boxes, one on the other, which everything here has that has a model; and the same again,
/// which nothing has and no clothes fit.
pub const DUMMY: DataId = DataId(0x0200_0006);
pub const SPARE: DataId = DataId(0x0200_0007);
/// Clothes that leave the dummy in the color of its picture, clothes that dye it, and some that fit
/// another model.
pub const COAT: DataId = DataId(0x1000_0001);
pub const CLOAK: DataId = DataId(0x1000_0002);
pub const HAT: DataId = DataId(0x1000_0003);

/// The colors: as the picture is by itself, and what each dye gives, from the first shade on.
pub const PLAIN: [u8; 3] = [200, 40, 40];
pub const GOLD: [[u8; 3]; 2] = [[120, 100, 0], [240, 200, 0]];
pub const SEA: [[u8; 3]; 2] = [[0, 20, 100], [0, 60, 240]];

/// How many colors a palette has.
const COLORS: u32 = 2048;
/// The number a picture's record gives points that are places in a palette.
const INDEX16: u32 = 101;

fn palette(toy: &mut Toy, id: u32, [r, g, b]: [u8; 3]) -> DataId {
    let id = DataId(0x0400_0000 | id);
    let color = u32::from_be_bytes([255, r, g, b]);
    let colors_argb = vec![color; COLORS as usize];
    toy.put_portal(id, Palette { id, colors_argb }.encode());
    id
}

/// The boxes' sides are of a picture whose points are colors of a palette, and clothes dye it.
pub fn toy() -> Toy {
    let mut toy = Toy::village();
    let plain = palette(&mut toy, 0x7E, PLAIN);
    let [texture, pixels] = [DataId(0x0500_0011), DataId(0x0600_0011)];
    let side = 16;
    let picture = RenderSurface {
        id: pixels,
        data_category: 4,
        width: side,
        height: side,
        format: INDEX16,
        image_size: side * side * 2,
        data_offset: 0x18,
        default_palette_id: Some(plain),
    };
    let points = [16, 0].repeat((side * side) as usize);
    toy.put_portal(pixels, picture.encode(&points));
    let levels = SurfaceTexture {
        id: texture,
        data_category: 0,
        unknown_byte: 2,
        source_levels: vec![pixels],
    };
    toy.put_portal(texture, levels.encode());
    let surface = Surface {
        surface_type: 2,
        orig_texture_id: Some(texture),
        orig_palette_id: Some(plain),
        color_value: None,
        translucency: 0.0,
        luminosity: 0.0,
        diffuse: 1.0,
    };
    let sides = toy.paint_boxes(0);
    toy.put_portal(sides, surface.encode());
    let mut dye = |key: u32, shades: [[u8; 3]; 2]| {
        let set = DataId(0x0F00_0000 | key);
        let ids = [0, 1].map(|i| palette(&mut toy, key * 16 + i, shades[i as usize]));
        let palette_ids = ids.to_vec();
        toy.put_portal(
            set,
            PaletteSet {
                id: set,
                palette_ids,
            }
            .encode(),
        );
        let range = PaletteRange {
            offset: 0,
            length: 1024,
        };
        let effect = PaletteEffect {
            ranges: vec![range],
            palette_set: set,
        };
        let template = PaletteTemplate {
            icon: DataId(0),
            subpalette_effects: vec![effect],
        };
        (key, template)
    };
    let dyes = BTreeMap::from([dye(1, GOLD), dye(2, SEA)]);
    let other = DataId(0x0200_0099);
    for (id, fits, dyes) in [
        (COAT, DUMMY, BTreeMap::new()),
        (CLOAK, DUMMY, dyes),
        (HAT, other, BTreeMap::new()),
    ] {
        let part = |part_num| ObjectEffect {
            part_num,
            object_id: BOX,
            texture_effects: Vec::new(),
        };
        let table = ClothingTable {
            id,
            clothing_base_buckets: 11,
            clothing_bases: BTreeMap::from([(fits, vec![part(0), part(1)])]),
            palette_template_buckets: 11,
            palette_templates: dyes,
        };
        toy.put_portal(id, table.encode().expect("a small table"));
    }
    // They stand as the tower rests.
    let mut dummy = Setup::decode_payload(TOWER, &toy.records()[0][&TOWER.0]).expect("a setup");
    let rests = dummy.placement_frames.remove(&0x65).expect("it rests");
    dummy.placement_frames.insert(0, rests);
    for id in [DUMMY, SPARE] {
        dummy.id = id;
        toy.put_portal(id, dummy.encode());
    }
    toy
}

/// The axe is a dummy in a golden cloak, the sword one in a coat, the smith has no model; and a
/// person, who is a dummy too, wears a cloak that is dyed for them. A hat has clothes that don't fit
/// what it is.
pub fn world(s: &Scratch) -> Places {
    write(s);
    let base = "small/base/rows.toml";
    let mut rows = std::fs::read_to_string(s.path().join(base)).expect("the rows");
    let (dummy, coat, cloak, hat) = (DUMMY.0, COAT.0, CLOAK.0, HAT.0);
    // The palette its colors are laid over: the one characters are drawn with.
    let under = 0x0400_007E;
    for (name, fields) in [
        (
            "Short Axe",
            format!(
                "did.Setup = {dummy}\ndid.ClothingBase = {cloak}\ndid.PaletteBase = {under}\n\
                 int.PaletteTemplate = 1\nfloat.Shade = 0.1"
            ),
        ),
        (
            "Long Sword",
            format!("did.Setup = {dummy}\ndid.ClothingBase = {coat}"),
        ),
    ] {
        let name = format!("string.Name = \"{name}\"\n");
        rows = rows.replace(&name, &format!("{name}{fields}\n"));
    }
    rows += &format!(
        r#"
[[thing]]
class = 5
type = "Person"
string.Name = "Bo"
did.Setup = {dummy}
did.PaletteBase = {under}
create_list = [{{ destination_type = 2, weenie_class_id = 6, palette = 2, shade = 1.0 }}]
[[thing]]
class = 6
type = "Coat"
string.Name = "Cloak"
did.Setup = {dummy}
did.PaletteBase = {under}
did.ClothingBase = {cloak}
int.ItemType = 4
int.PaletteTemplate = 1
int.ClothingPriority = 8
int.ValidLocations = 512
[[thing]]
class = 10
type = "Coat"
string.Name = "Hat"
did.Setup = {dummy}
did.ClothingBase = {hat}
"#
    );
    s.put(base, &rows);
    of(s, &toy())
}

/// The same with two drudges, which have a model and no look.
pub fn with_drudges(s: &Scratch) -> Places {
    let places = world(s);
    let base = "small/base/rows.toml";
    let mut rows = std::fs::read_to_string(s.path().join(base)).expect("the rows");
    for (class, name) in [(11, "Drudge"), (12, "Drudge Chief")] {
        let model = SPARE.0;
        rows += &format!(
            "[[thing]]\nclass = {class}\ntype = \"Person\"\nstring.Name = \"{name}\"\n\
             did.Setup = {model}\n"
        );
    }
    s.put(base, &rows);
    places
}

/// That world, open on the graphics device `gpu` with the files of its months.
pub fn open(gpu: &Gpu, s: &Scratch, places: Option<Places>) -> Window {
    let mut opening = opening_dressed(s);
    opening.files = places;
    opened(window_on(gpu, opening))
}

/// Shows the form of `item` in the month of the forge.
pub fn choose(w: &mut Window, item: &str) {
    at(w, FORGED, &Page::list("kind:thing"));
    let room = w.app_mut().room_mut().expect("the world is open");
    let item = room.picture().view().item(item).expect("it was read");
    room.choose(item);
    rest(w);
}
