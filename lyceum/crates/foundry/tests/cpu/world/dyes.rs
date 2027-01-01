//! Behaviour: none (tooling: a pack's own pictures that dyes color)
//! A picture with a dye picture beside it is written with a palette: shades where the clothing that
//! wears it swaps the palette, its own colors where that clothing doesn't. What is worn is looked
//! at as the client draws it: the characters' palette, with what the color scheme swaps.
//! Fixture: a small set of files of each layout with a few tables of dyes, built by the test.

use std::collections::{BTreeMap, BTreeSet};

use dereth_assets::material::{PFID_INDEX16, PFID_P8};
use dereth_assets::motion::{
    ClothingTable, ObjectEffect, PaletteEffect, PaletteRange, PaletteTemplate,
};
use dereth_assets::{
    Decode, GfxObj, Palette, PaletteSet, RenderSurface, Surface, SurfaceTexture, VertexArray,
};
use dereth_dat::{ContainerEra, ModernDat};
use dereth_primitives::{DataId, EraId, Vec3};
use lyceum_foundry::compile;
use lyceum_foundry::lock::Lock;
use lyceum_foundry::symbol::Kind;
use lyceum_foundry::Error;
use serde_json::json;

use crate::common::{self, Fixture, PICTURE, SETUP, SURFACE, TEXTURE};

/// The palette characters are drawn with.
const BODY: u32 = 0x0400_007E;
const RED: u32 = 0x0400_0101;
const BLUE: u32 = 0x0400_0102;
/// A table whose two dyes, 4 (red) and 9 (blue), color entries 320 to 511.
pub const DYES: u32 = 0x1000_0020;
/// One whose dyes color entries 1280 to 1343.
pub const BOOTS: u32 = 0x1000_0021;
/// One whose dye 5 colors other entries than its dye 4.
const ODD: u32 = 0x1000_0022;
/// One whose dyes color two stretches side by side, each from dark to light: 40 and 64 long.
const TWO: u32 = 0x1000_0023;
/// Ones whose dyes color the shorter of those, and the upper part of the longer.
const SHORT: u32 = 0x1000_0024;
const UPPER: u32 = 0x1000_0025;
/// One whose dyes color most of what those of [`BOOTS`] do, and a little before it.
const EARLY: u32 = 0x1000_0026;
/// A mesh drawn with the characters' palette, and one that isn't.
const MESH: u32 = 0x0100_0020;
const PLAIN: u32 = 0x0100_0021;
const PALETTED: u32 = 0x0500_0020;

/// How far entry `i` is from dark to light in the stretch of dyes it is in, 0 to 255.
fn ramp(i: u32) -> u32 {
    let stretches = [(320, 512), (576, 616), (616, 680), (1280, 1344)];
    let at = stretches.iter().find(|(a, b)| (*a..*b).contains(&i));
    at.map_or(0, |(a, b)| (i - a) * 255 / (b - a))
}

fn table(id: u32, schemes: &[(u32, u32, (u32, u32))]) -> ClothingTable {
    let scheme = |&(n, palette, (offset, length)): &(u32, u32, (u32, u32))| {
        let template = PaletteTemplate {
            icon: DataId(PICTURE),
            subpalette_effects: vec![PaletteEffect {
                ranges: vec![PaletteRange { offset, length }],
                palette_set: DataId(palette & 0xFFFF | 0x0F00_0000),
            }],
        };
        (n, template)
    };
    ClothingTable {
        id: DataId(id),
        clothing_base_buckets: 8,
        clothing_bases: BTreeMap::from([(
            DataId(SETUP),
            vec![ObjectEffect {
                part_num: 3,
                object_id: DataId(MESH),
                texture_effects: Vec::new(),
            }],
        )]),
        palette_template_buckets: 32,
        palette_templates: schemes.iter().map(scheme).collect(),
    }
}

/// The files' palettes and tables, in the layout of `era`'s files.
fn records(era: EraId) -> Vec<(u32, Vec<u8>)> {
    let each = match era.container_era() {
        ContainerEra::Classic => 8,
        ContainerEra::Modern => 1,
    };
    let palette = |id: u32, color: &dyn Fn(u32) -> u32| {
        let colors = (0..2048 / each).map(|i| 0xFF00_0000 | color(i * each));
        let palette = Palette {
            id: DataId(id),
            colors_argb: colors.collect(),
        };
        (id, palette.encode())
    };
    let set = |palette: u32| {
        let id = palette & 0xFFFF | 0x0F00_0000;
        let set = PaletteSet {
            id: DataId(id),
            palette_ids: vec![DataId(palette)],
        };
        (id, set.encode())
    };
    let table = |id: u32, schemes: &[(u32, u32, (u32, u32))]| {
        (id, table(id, schemes).encode_for(era).unwrap())
    };
    vec![
        palette(BODY, &|i| i / 8 * 0x01_01_01),
        palette(RED, &|i| ramp(i) << 16),
        palette(BLUE, &|i| ramp(i)),
        set(RED),
        set(BLUE),
        table(DYES, &[(4, RED, (320, 192)), (9, BLUE, (320, 192))]),
        table(BOOTS, &[(4, RED, (1280, 64)), (9, BLUE, (1280, 64))]),
        table(ODD, &[(4, RED, (320, 192)), (5, RED, (1280, 64))]),
        table(TWO, &[(4, RED, (576, 104)), (9, BLUE, (576, 104))]),
        table(SHORT, &[(4, RED, (576, 40)), (9, BLUE, (576, 40))]),
        table(UPPER, &[(4, RED, (640, 40)), (9, BLUE, (640, 40))]),
        table(EARLY, &[(4, RED, (1272, 56)), (9, BLUE, (1272, 56))]),
    ]
}

/// The later files, with the meshes too.
pub fn fixture(tag: &str) -> Fixture {
    let mut all = records(EraId::Eor);
    let (picture, surface) = (0x0600_0020, 0x0800_0020);
    let paletted = RenderSurface {
        id: DataId(picture),
        data_category: 4,
        width: 1,
        height: 1,
        format: PFID_INDEX16,
        image_size: 2,
        data_offset: 0x18,
        default_palette_id: Some(DataId(BODY)),
    };
    let texture = SurfaceTexture {
        id: DataId(PALETTED),
        data_category: 0,
        unknown_byte: 2,
        source_levels: vec![DataId(picture)],
    };
    let laid = Surface {
        surface_type: 2,
        orig_texture_id: Some(DataId(PALETTED)),
        orig_palette_id: Some(DataId(0)),
        color_value: None,
        translucency: 0.0,
        luminosity: 0.0,
        diffuse: 1.0,
    };
    let mesh = |id: u32, surface: u32| {
        let mesh = GfxObj {
            id: DataId(id),
            flags: 0,
            surfaces: vec![DataId(surface)],
            vertex_array: VertexArray {
                vertex_type: 1,
                vertices: Vec::new(),
            },
            physics_polygons: Vec::new(),
            physics_bsp: None,
            sort_center: Vec3::ZERO,
            polygons: Vec::new(),
            drawing_bsp: None,
            did_degrade: None,
        };
        (id, mesh.encode())
    };
    all.extend([
        (picture, paletted.encode(&[0, 0])),
        (PALETTED, texture.encode()),
        (surface, laid.encode()),
        mesh(MESH, surface),
        mesh(PLAIN, SURFACE),
    ]);
    Fixture::with_portal(tag, &all)
}

/// Four pixels of cloth, from dark to light, beside two of gold and two of green.
const CLOTH: [[u8; 3]; 4] = [[20, 20, 60], [40, 40, 120], [60, 60, 180], [80, 80, 240]];
const GOLD: [u8; 3] = [190, 150, 60];
const GREEN: [u8; 3] = [20, 90, 30];
const SEEN: [[u8; 3]; 8] = [
    CLOTH[0], CLOTH[1], GOLD, GREEN, CLOTH[2], CLOTH[3], GREEN, GOLD,
];
/// The pixels of the cloth.
const DYED: [usize; 4] = [0, 1, 4, 5];

/// The older files, and a world of theirs.
fn older(tag: &str) -> Fixture {
    let f = Fixture::classic_with(tag, &records(EraId::Infiltration));
    f.world();
    f.write(
        "world.toml",
        "key = \"test-world\"\nera = \"infiltration\"\npacks = [\"sample\"]\nout = \"build\"\n",
    );
    f
}

fn art(f: &Fixture, name: &str, (w, h): (u32, u32), pixels: &[[u8; 3]]) {
    let rgba: Vec<u8> = pixels
        .iter()
        .flat_map(|[r, g, b]| [*r, *g, *b, 255])
        .collect();
    std::fs::create_dir_all(f.path().join("sample/art")).unwrap();
    std::fs::write(
        f.path().join("sample/art").join(name),
        common::png(w, h, &rgba),
    )
    .unwrap();
}

/// The pack's pictures: `cloth.png`, and `dye.png`, near white over the cloth and nearly black
/// over the rest.
fn pictures(f: &Fixture) {
    art(f, "cloth.png", (4, 2), &SEEN);
    let dye: Vec<[u8; 3]> = (0..8)
        .map(|i| if DYED.contains(&i) { [200; 3] } else { [90; 3] })
        .collect();
    art(f, "dye.png", (4, 2), &dye);
}

/// The pack's model: one triangle in each of `materials`, laid with the picture.
fn model(f: &Fixture, materials: &serde_json::Value) {
    let corners: [f32; 15] = [
        0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0,
    ];
    let bytes: Vec<u8> = corners.into_iter().flat_map(f32::to_le_bytes).collect();
    std::fs::create_dir_all(f.path().join("sample/art")).unwrap();
    std::fs::write(f.path().join("sample/art/mesh.bin"), bytes).unwrap();
    let of =
        |material: usize| json!({"attributes":{"POSITION":0,"TEXCOORD_0":1},"material":material});
    let count = materials.as_array().unwrap().len();
    let doc = json!({
        "asset":{"version":"2.0"},
        "scene":0,
        "scenes":[{"nodes":[0]}],
        "nodes":[{"name":"chest","mesh":0}],
        "buffers":[{"uri":"mesh.bin","byteLength":60}],
        "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":24}],
        "accessors":[
            {"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[2,3,0]},
            {"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}
        ],
        "meshes":[{"primitives":(0..count).map(of).collect::<Vec<_>>()}],
        "images":[{"uri":"cloth.png"}],
        "textures":[{"source":0}],
        "materials":materials
    });
    f.write("sample/art/suit.gltf", &doc.to_string());
}

/// A material laid with the picture.
fn laid() -> serde_json::Value {
    json!({"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}})
}

pub const MODEL: &str =
    "[[model]]\nname = \"suit\"\nfile = \"art/suit.gltf\"\ndye = \"art/dye.png\"\n";

/// A piece that puts the model on part 9, with the row's own lines `rest`.
pub fn piece(name: &str, rest: &str) -> String {
    format!(
        "\n[[clothing]]\nname = \"{name}\"\n{rest}\n\n[[clothing.body]]\nsetup = 0x02000001\n\
         parts = [{{ part = 9, model = \"suit-part-0-lod-0\" }}]\n"
    )
}

/// The pack's art in place.
pub fn dressed(f: &Fixture) {
    pictures(f);
    model(f, &json!([laid()]));
}

fn build(f: &Fixture, rows: &str) -> Result<Lock, Error> {
    let world = f.path().join("world.toml");
    if !world.exists() {
        f.world();
    }
    f.write("sample/records/suit.toml", rows);
    compile::build(&world, &f.dats(), None, false)?;
    Ok(Lock::read(&f.path().join("world.lock")).unwrap())
}

/// What building `rows` over the later files is refused for.
fn refused(tag: &str, rows: &str) -> String {
    let f = fixture(tag);
    dressed(&f);
    build(&f, rows).unwrap_err().to_string()
}

/// A built world, and the layout of its files.
struct Built<'a> {
    f: &'a Fixture,
    lock: &'a Lock,
    era: EraId,
}

impl Built<'_> {
    fn bytes(&self, id: u32) -> Vec<u8> {
        common::read_through(&self.f.dats(), &self.f.out(), ModernDat::Portal, id).unwrap()
    }

    fn read<T: Decode>(&self, id: DataId) -> T {
        T::decode_payload_for(self.era, id, &self.bytes(id.raw())).unwrap()
    }

    fn id(&self, kind: Kind, name: &str) -> DataId {
        DataId(self.lock.get(kind, &format!("sample:{name}")).unwrap())
    }

    fn table(&self, name: &str) -> ClothingTable {
        self.read(self.id(Kind::Clothing, name))
    }

    /// The palette `id`, as many entries as the later files' have.
    fn palette(&self, id: DataId) -> Vec<u32> {
        let colors = self.read::<Palette>(id).colors_argb;
        let each = 2048 / colors.len();
        colors.iter().flat_map(|c| vec![*c; each]).collect()
    }

    /// The picture the texture `name` holds: the entry of the palette each pixel is, and the
    /// palette it names.
    fn picture(&self, name: &str) -> (Vec<usize>, DataId) {
        let texture = self.id(Kind::SurfaceTexture, name);
        if self.era.container_era() == ContainerEra::Classic {
            let bytes = self.bytes(texture.raw());
            let p = RenderSurface::from_classic_texture(texture, &bytes).unwrap();
            assert_eq!(p.format, PFID_P8);
            let entries = p.payload(&bytes).unwrap().iter();
            let entries = entries.map(|e| usize::from(*e) * 8).collect();
            return (entries, p.default_palette_id.unwrap());
        }
        let first = self.read::<SurfaceTexture>(texture).source_levels[0];
        let bytes = self.bytes(first.raw());
        let p = RenderSurface::decode_payload(first, &bytes).unwrap();
        assert_eq!(p.format, PFID_INDEX16);
        let entries = p.payload(&bytes).unwrap().as_chunks::<2>().0.iter();
        let entries = entries.map(|e| usize::from(u16::from_le_bytes(*e)));
        (entries.collect(), p.default_palette_id.unwrap())
    }

    /// The picture's pixels in `palette`.
    fn drawn(&self, name: &str, palette: &[u32]) -> Vec<[u8; 3]> {
        let (entries, _) = self.picture(name);
        let color = |e: &usize| {
            let [_, r, g, b] = palette[*e].to_be_bytes();
            [r, g, b]
        };
        entries.iter().map(color).collect()
    }

    /// The characters' palette, with what color scheme `scheme` of the table `piece` swaps.
    fn worn(&self, piece: &str, scheme: u32) -> Vec<u32> {
        self.outfit(&[(piece, scheme)])
    }

    /// [`Self::worn`] for several pieces, each put on over those before it.
    fn outfit(&self, pieces: &[(&str, u32)]) -> Vec<u32> {
        let mut out = self.palette(DataId(BODY));
        let schemes = pieces.iter().map(|(piece, scheme)| {
            let table = self.table(piece);
            table.palette_templates[scheme].clone()
        });
        for e in schemes.flat_map(|s| s.subpalette_effects) {
            let set: PaletteSet = self.read(e.palette_set);
            let from = self.palette(set.palette_ids[0]);
            for r in &e.ranges {
                let at = r.offset as usize..(r.offset + r.length) as usize;
                out[at.clone()].copy_from_slice(&from[at]);
            }
        }
        out
    }

    /// Worn in dye 4 the cloth is red and in dye 9 blue, from dark to light as it is, and the rest
    /// is as it was; without a dye it is all as it was.
    fn takes_its_dyes(&self, picture: &str, piece: &str) {
        let red = self.drawn(picture, &self.worn(piece, 4));
        let blue = self.drawn(picture, &self.worn(piece, 9));
        for (i, own) in SEEN.iter().enumerate() {
            if DYED.contains(&i) {
                assert_eq!((red[i][1], red[i][2]), (0, 0), "pixel {i}: {:?}", red[i]);
                assert_eq!(blue[i], [0, 0, red[i][0]], "pixel {i}");
            } else {
                assert_eq!((red[i], blue[i]), (*own, *own), "pixel {i}");
            }
        }
        let shades = DYED.map(|i| red[i][0]);
        assert!(shades.is_sorted_by(|a, b| a < b), "{shades:?}");
        assert!(shades[3] > 2 * shades[0], "{shades:?}");
        assert_eq!(self.drawn(picture, &self.worn(piece, 0)), SEEN);
        let (_, own) = self.picture(picture);
        assert_eq!(self.drawn(picture, &self.palette(own)), SEEN);
    }
}

#[test]
fn a_model_takes_dyes_where_its_dye_picture_is_white_and_nowhere_else() {
    let f = fixture("dyes-model");
    dressed(&f);
    let rows = MODEL.to_owned() + &piece("chest", "dyes_like = 0x10000020");
    let lock = build(&f, &rows).unwrap();
    let b = Built {
        f: &f,
        lock: &lock,
        era: EraId::Eor,
    };
    b.takes_its_dyes("suit-material-0", "chest");
    // The client recolors a part whose first palette is the characters'. A surface no triangle has
    // comes first for that.
    let mesh: GfxObj = b.read(b.id(Kind::GfxObj, "suit-part-0-lod-0"));
    assert_eq!(
        mesh.surfaces[..2],
        ["suit-material-palette", "suit-material-0"].map(|s| b.id(Kind::Surface, s))
    );
    assert_eq!(b.picture("suit-material-palette").1, DataId(BODY));
    let polygons = mesh.polygons.iter().chain(&mesh.physics_polygons);
    let laid: Vec<u16> = polygons.map(|p| p.pos_surface).collect();
    assert_eq!(laid, [1, 1]);
}

#[test]
fn clothing_takes_another_tables_color_schemes_and_nothing_else_of_it() {
    let f = fixture("dyes-like");
    dressed(&f);
    let rows = MODEL.to_owned() + &piece("chest", "dyes_like = 0x10000020");
    let lock = build(&f, &rows).unwrap();
    let b = Built {
        f: &f,
        lock: &lock,
        era: EraId::Eor,
    };
    let t = b.table("chest");
    let numbers: Vec<u32> = t.palette_templates.keys().copied().collect();
    assert_eq!(numbers, [0, 4, 9], "the table's, and its own colors");
    assert!(t.palette_templates.values().all(|s| s.icon.raw() == 0));
    let worn: Vec<u32> = t.clothing_bases[&DataId(SETUP)]
        .iter()
        .map(|e| e.part_num)
        .collect();
    assert_eq!(worn, [9]);
}

#[test]
fn a_texture_laid_on_a_model_of_the_files_takes_dyes_too() {
    let f = fixture("dyes-texture");
    pictures(&f);
    let rows = |mesh: u32, old: u32| {
        format!(
            "[[render-surface]]\nname = \"cloth\"\npicture = \"art/cloth.png\"\n\
             dye = \"art/dye.png\"\n\n[[surface-texture]]\nname = \"cloth\"\nlevels = [\"cloth\"]\n\n\
             [[clothing]]\nname = \"boots\"\ndyes_like = 0x10000021\n\n\
             [[clothing.body]]\nsetup = 0x02000001\n\
             parts = [{{ part = 3, model = {mesh:#x}, textures = [[{old:#x}, \"cloth\"]] }}]\n"
        )
    };
    let lock = build(&f, &rows(MESH, PALETTED)).unwrap();
    let b = Built {
        f: &f,
        lock: &lock,
        era: EraId::Eor,
    };
    // The table wears a mesh of the files too, whose dyes stay as they were.
    let t = b.table("boots");
    let numbers: Vec<u32> = t.palette_templates.keys().copied().collect();
    assert_eq!(numbers, [4, 9]);
    for n in numbers {
        let palette = b.worn("boots", n);
        let drawn = b.drawn("cloth", &palette);
        assert_eq!((drawn[2], drawn[3]), (GOLD, GREEN), "dye {n}");
        assert_eq!(drawn[0][1], 0, "dye {n}");
    }
    let (entries, _) = b.picture("cloth");
    assert!(DYED.iter().all(|i| (1280..1344).contains(&entries[*i])));

    // Over a mesh drawn with no palette nothing would be recolored.
    let why = build(&f, &rows(PLAIN, TEXTURE)).unwrap_err().to_string();
    assert!(why.contains("no dye reaches sample:cloth"), "{why}");
}

/// Two parts of one model and one picture: the first shows its upper row, the second its lower.
fn two_parts(f: &Fixture) {
    let quad = [
        [0.0f32, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
    ];
    let places = quad.iter().flat_map(|[x, y]| [*x, *y, 0.0]);
    let row = |n: f32| {
        quad.iter()
            .flat_map(move |[x, y]| [*x, f32::midpoint(n, *y)])
    };
    let bytes: Vec<u8> = (places.chain(row(0.0)).chain(row(1.0)))
        .flat_map(f32::to_le_bytes)
        .collect();
    std::fs::write(f.path().join("sample/art/parts.bin"), &bytes).unwrap();
    let mesh = |uv: usize| json!({"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":uv},"material":0}]});
    let doc = json!({
        "asset":{"version":"2.0"},
        "scene":0,
        "scenes":[{"nodes":[0,1]}],
        "nodes":[{"name":"chest","mesh":0},{"name":"foot","mesh":1}],
        "buffers":[{"uri":"parts.bin","byteLength":bytes.len()}],
        "bufferViews":[
            {"buffer":0,"byteLength":72},
            {"buffer":0,"byteOffset":72,"byteLength":48},
            {"buffer":0,"byteOffset":120,"byteLength":48}
        ],
        "accessors":[
            {"bufferView":0,"componentType":5126,"count":6,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
            {"bufferView":1,"componentType":5126,"count":6,"type":"VEC2"},
            {"bufferView":2,"componentType":5126,"count":6,"type":"VEC2"}
        ],
        "meshes":[mesh(1), mesh(2)],
        "images":[{"uri":"cloth.png"}],
        "textures":[{"source":0}],
        "materials":[laid()]
    });
    f.write("sample/art/suit.gltf", &doc.to_string());
}

/// Armor is drawn in a stretch of the palette for each part of the body, so a piece that keeps to
/// its own parts' leaves the colors of the armor beside it alone.
#[test]
fn a_piece_brings_only_the_colors_its_own_model_shows_of_a_shared_picture() {
    let f = fixture("dyes-pieces");
    pictures(&f);
    two_parts(&f);
    let foot = piece("foot", "dyes_like = 0x10000020")
        .replace("part = 9", "part = 3")
        .replace("suit-part-0", "suit-part-1");
    let rows = MODEL.to_owned() + &piece("chest", "dyes_like = 0x10000020") + &foot;
    let lock = build(&f, &rows).unwrap();
    let b = Built {
        f: &f,
        lock: &lock,
        era: EraId::Eor,
    };
    let body = b.palette(DataId(BODY));
    let changed = |piece: &str| -> Vec<usize> {
        let worn = b.worn(piece, 4);
        let own = (0..2048).filter(|i| !(320..512).contains(i));
        own.filter(|i| worn[*i] != body[*i]).collect()
    };
    let (chest, foot) = (changed("chest"), changed("foot"));
    assert!(!chest.is_empty() && !foot.is_empty());
    assert!(chest.iter().all(|i| (1392..1920).contains(i)), "{chest:?}");
    assert!(foot.iter().all(|i| (1280..1344).contains(i)), "{foot:?}");
    // Each has its own row of the picture as it is.
    for (piece, row) in [("chest", 0..4), ("foot", 4..8)] {
        let drawn = b.drawn("suit-material-0", &b.worn(piece, 0));
        assert_eq!(drawn[row.clone()], SEEN[row], "{piece}");
    }
}

/// Two rows for [`two_parts`]: its first part with the dyes of one table, its second with another's.
fn chest_and_foot(chest: u32, foot: u32) -> String {
    let [chest, foot] = [chest, foot].map(|t| format!("dyes_like = {t:#x}"));
    let foot = piece("foot", &foot)
        .replace("part = 9", "part = 3")
        .replace("suit-part-0", "suit-part-1");
    MODEL.to_owned() + &piece("chest", &chest) + &foot
}

/// A table often colors more than one stretch. A piece has its table's longest where no piece with
/// another table has any of it; else one that both tables color, or what is left.
#[test]
fn a_piece_is_dyed_in_its_own_table_s_longest_stretch_that_is_free() {
    let places = |era: EraId, chest: u32, foot: u32| {
        let tag = format!("dyes-longest-{chest:x}-{foot:x}-{era:?}");
        let f = match era {
            EraId::Eor => fixture(&tag),
            _ => older(&tag),
        };
        pictures(&f);
        two_parts(&f);
        let lock = build(&f, &chest_and_foot(chest, foot)).unwrap();
        let b = Built {
            f: &f,
            lock: &lock,
            era,
        };
        let (entries, _) = b.picture("suit-material-0");
        let swapped = |piece: &str| {
            let t = b.table(piece);
            let first = &t.palette_templates[&4].subpalette_effects[0].ranges[0];
            (first.offset, first.length)
        };
        for (piece, pixels) in [("chest", &entries[..2]), ("foot", &entries[4..6])] {
            let (from, long) = swapped(piece);
            let in_it = |e: &usize| (from as usize..(from + long) as usize).contains(e);
            assert!(pixels.iter().all(in_it), "{piece}: {pixels:?}");
        }
        [swapped("chest"), swapped("foot")]
    };
    let later = |chest, foot| places(EraId::Eor, chest, foot);
    assert_eq!(later(TWO, TWO), [(616, 64), (616, 64)]);
    assert_eq!(later(SHORT, TWO), [(576, 40), (616, 64)]);
    assert_eq!(later(UPPER, TWO), [(640, 40), (640, 40)]);
    assert_eq!(later(EARLY, BOOTS), [(1272, 56), (1328, 16)]);
    // Two shades are too few, and both tables color these six.
    let older = places(EraId::Infiltration, EARLY, BOOTS);
    assert_eq!(older, [(1280, 48), (1280, 48)]);
}

/// The chest's dye is at 320 to 511 and the foot's at 1280 to 1343, in one picture.
#[test]
fn pieces_of_one_picture_with_other_tables_dyes_are_dyed_apart() {
    for era in [EraId::Infiltration, EraId::Eor] {
        let f = match era {
            EraId::Eor => fixture("dyes-apart"),
            _ => older("dyes-apart-older"),
        };
        pictures(&f);
        two_parts(&f);
        let lock = build(&f, &chest_and_foot(DYES, BOOTS)).unwrap();
        let b = Built {
            f: &f,
            lock: &lock,
            era,
        };
        let drawn = |pieces: [(&str, u32); 2]| b.drawn("suit-material-0", &b.outfit(&pieces));
        for pieces in [
            [("chest", 4), ("foot", 9)],
            // Whichever is put on first.
            [("foot", 9), ("chest", 4)],
        ] {
            let all = drawn(pieces);
            for (i, own) in SEEN.iter().enumerate() {
                let [r, g, b] = all[i];
                match (DYED.contains(&i), i < 4) {
                    (false, _) => assert_eq!(all[i], *own, "pixel {i}"),
                    (true, true) => assert!(r > 0 && g == 0 && b == 0, "pixel {i}: {:?}", all[i]),
                    (true, false) => assert!(b > 0 && r == 0 && g == 0, "pixel {i}: {:?}", all[i]),
                }
            }
        }
        // One dyed beside one in its own colors, and neither.
        let half = drawn([("chest", 0), ("foot", 9)]);
        assert_eq!(half[..4], SEEN[..4]);
        assert_eq!(drawn([("chest", 0), ("foot", 0)]), SEEN);
        // A piece swaps nothing where the other is dyed.
        let body = b.palette(DataId(BODY));
        for (piece, others) in [("chest", 1280..1344), ("foot", 320..512)] {
            assert_eq!(b.worn(piece, 4)[others.clone()], body[others], "{piece}");
        }
    }
}

/// Neither piece has armor of its own left in the older files' palette, and each shows more colors
/// than the eight entries that are free: they have four each.
#[test]
fn the_entries_left_for_own_colors_are_shared_out_among_the_pieces() {
    let f = older("dyes-shares");
    let color = |i: u8| [i, 255 - i, i.wrapping_mul(7)];
    let all: Vec<[u8; 3]> = (0..=255).map(color).collect();
    art(&f, "cloth.png", (16, 16), &all);
    let dyed = |i: u8| {
        if i.is_multiple_of(128) {
            [255; 3]
        } else {
            [0; 3]
        }
    };
    let dye: Vec<[u8; 3]> = (0..=255).map(dyed).collect();
    art(&f, "dye.png", (16, 16), &dye);
    two_parts(&f);
    let rows = chest_and_foot(DYES, BOOTS).replace("part = 9", "part = 20");
    let lock = build(&f, &rows).unwrap();
    let b = Built {
        f: &f,
        lock: &lock,
        era: EraId::Infiltration,
    };
    let (entries, _) = b.picture("suit-material-0");
    for half in [&entries[1..128], &entries[129..]] {
        let used: BTreeSet<&usize> = half.iter().collect();
        assert_eq!(used.len(), 4, "{used:?}");
        assert!(used.iter().all(|e| (512..576).contains(*e)), "{used:?}");
    }
}

/// Models meet at their edges, and a sliver of one shows a pixel that is the other's.
#[test]
fn a_pixel_two_pieces_share_where_they_meet_is_dyed_as_the_first_one_s() {
    let f = fixture("dyes-seam");
    let side = 16u8;
    let shade = |i: u8| [20 + i / side * 10, 20, 40];
    let all: Vec<[u8; 3]> = (0..=255).map(shade).collect();
    art(&f, "cloth.png", (16, 16), &all);
    art(&f, "dye.png", (16, 16), &[[255; 3]; 256]);
    two_parts(&f);
    // The second part's first triangle becomes a speck in the first part's half.
    let parts = f.path().join("sample/art/parts.bin");
    let mut bytes = std::fs::read(&parts).unwrap();
    let speck = [3.2f32 / 16.0; 6];
    let speck: Vec<u8> = speck.into_iter().flat_map(f32::to_le_bytes).collect();
    bytes[120..144].copy_from_slice(&speck);
    std::fs::write(&parts, bytes).unwrap();
    let lock = build(&f, &chest_and_foot(DYES, BOOTS)).unwrap();
    let b = Built {
        f: &f,
        lock: &lock,
        era: EraId::Eor,
    };
    let (entries, _) = b.picture("suit-material-0");
    assert!((320..512).contains(&entries[3 * 16 + 3]));
    assert!((1280..1344).contains(&entries[15 * 16]));
}

/// The files' larger pieces keep several colors side by side, each from dark to light.
#[test]
fn a_picture_is_dyed_in_one_run_from_dark_to_light() {
    let f = fixture("dyes-runs");
    dressed(&f);
    let rows = MODEL.to_owned() + &piece("girth", "dyes_like = 0x10000023");
    let lock = build(&f, &rows).unwrap();
    let b = Built {
        f: &f,
        lock: &lock,
        era: EraId::Eor,
    };
    b.takes_its_dyes("suit-material-0", "girth");
    let (entries, _) = b.picture("suit-material-0");
    assert!(DYED.iter().all(|i| (616..680).contains(&entries[*i])));
}

/// The older files' palettes have an eighth of the colors, and their textures hold the pixels.
#[test]
fn the_older_files_take_dyes_in_their_own_layout() {
    let era = EraId::Infiltration;
    let f = older("dyes-older");
    dressed(&f);
    let rows = MODEL.to_owned() + &piece("chest", "dyes_like = 0x10000020");
    let lock = build(&f, &rows).unwrap();
    let b = Built {
        f: &f,
        lock: &lock,
        era,
    };
    b.takes_its_dyes("suit-material-0", "chest");
    assert_eq!(b.picture("suit-material-palette").1, DataId(BODY));
    let own = b.id(Kind::Palette, "suit-material-0.own");
    assert_eq!(b.read::<Palette>(own).colors_argb.len(), 256);
}

#[test]
fn pieces_dyed_in_different_places_are_refused_with_the_places() {
    let pieces =
        piece("chest", "dyes_like = 0x10000020") + &piece("feet", "dyes_like = 0x10000021");
    let why = refused("dyes-places", &(MODEL.to_owned() + &pieces));
    for part in [
        "sample:chest scheme 4 and 1 more: (320, 192)",
        "sample:feet scheme 4 and 1 more: (1280, 64)",
    ] {
        assert!(why.contains(part), "{why}");
    }
}

#[test]
fn a_scheme_that_colors_another_place_is_refused_until_it_is_taken_out() {
    let odd = piece("chest", "dyes_like = 0x10000022");
    let why = refused("dyes-odd", &(MODEL.to_owned() + &odd));
    for part in ["scheme 4: (320, 192)", "scheme 5: (1280, 64)"] {
        assert!(why.contains(part), "{why}");
    }
    let f = fixture("dyes-odd-out");
    dressed(&f);
    let out = "dyes_like = 0x10000022\n\n[[clothing.scheme]]\nscheme = 5\nremove = true";
    let lock = build(&f, &(MODEL.to_owned() + &piece("chest", out))).unwrap();
    let b = Built {
        f: &f,
        lock: &lock,
        era: EraId::Eor,
    };
    let left: Vec<u32> = b.table("chest").palette_templates.into_keys().collect();
    assert_eq!(left, [0, 4]);
}

#[test]
fn a_dye_that_could_color_nothing_is_refused() {
    let dyed = piece("chest", "dyes_like = 0x10000020");
    let picture = |rest: &str| {
        format!("[[render-surface]]\npicture = \"art/cloth.png\"\ndye = \"art/dye.png\"\n{rest}")
    };
    let cases = [
        (
            "undyed",
            MODEL.replace("dye = \"art/dye.png\"\n", "") + &dyed,
            "nothing it puts on takes a dye",
        ),
        (
            "no-schemes",
            MODEL.to_owned() + &piece("chest", ""),
            "has no color schemes",
        ),
        (
            "both",
            piece("chest", "like = 0x10000020\ndyes_like = 0x10000020"),
            "starts as nothing",
        ),
        (
            "replaced",
            picture("replace = 0x06000010\n"),
            "is a new one",
        ),
        (
            "format",
            picture("name = \"cloth\"\nformat = \"r8g8b8\"\n"),
            "has no format",
        ),
    ];
    for (tag, rows, part) in cases {
        let why = refused(&format!("dyes-refused-{tag}"), &rows);
        assert!(why.contains(part), "{tag}: {why}");
    }
}

#[test]
fn a_dye_picture_that_does_not_fit_its_model_is_refused() {
    let rows = MODEL.to_owned() + &piece("chest", "dyes_like = 0x10000020");
    let plain = json!({"pbrMetallicRoughness":{"baseColorFactor":[1.0,0.5,0.0,1.0]}});
    let cases = [
        (
            "two-materials",
            json!([laid(), plain]),
            (4, 2),
            255,
            "this one has 2",
        ),
        (
            "no-picture",
            json!([plain]),
            (4, 2),
            255,
            "has only a color",
        ),
        (
            "size",
            json!([laid()]),
            (2, 4),
            255,
            "2 x 4, and the picture it is for 4 x 2",
        ),
        ("nothing-white", json!([laid()]), (4, 2), 100, "is white"),
    ];
    for (tag, materials, size, light, part) in cases {
        let f = fixture(&format!("dyes-unfit-{tag}"));
        pictures(&f);
        model(&f, &materials);
        art(&f, "dye.png", size, &[[light; 3]; 8]);
        let why = build(&f, &rows).unwrap_err().to_string();
        assert!(why.contains(part), "{tag}: {why}");
        assert!(!f.path().join("world.lock").exists(), "{tag}");
    }
}
