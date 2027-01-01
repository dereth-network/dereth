//! Pictures that dyes color, in a world that is a list of updates: an update brings the model, and
//! that one or a later one the clothing that wears it.

use dereth_assets::material::{PFID_INDEX16, PFID_P8};
use dereth_assets::motion::{PaletteEffect, PaletteRange, PaletteTemplate};
use dereth_assets::{ClothingTable, GfxObj, RenderSurface, SurfaceTexture};
use dereth_dat::ContainerEra;

use super::*;

const ERAS: [EraId; 2] = [EraId::Infiltration, EraId::Eor];
/// The palette characters are drawn with.
const SKIN: DataId = DataId(0x0400_007E);
const BLUE: DataId = DataId(0x0400_0102);
const SCARLET: DataId = DataId(0x0400_0101);
/// A table whose dyes, 4 (red) and 9 (blue), color entries 320 to 511, and one whose color 1280 to
/// 1343.
const CHESTS: DataId = DataId(0x1000_0020);
const BOOTS: DataId = DataId(0x1000_0021);
const SETUP: DataId = DataId(0x0200_0001);

/// How far entry `i` is from dark to light in the stretch of dyes it is in, 0 to 255.
fn ramp(i: u32) -> u32 {
    let stretches = [(320, 512), (1280, 1344)];
    let at = stretches.iter().find(|(a, b)| (*a..*b).contains(&i));
    at.map_or(0, |(a, b)| (i - a) * 255 / (b - a))
}

/// The month's files with a few dyes, in the layout of `era`.
pub fn files(era: EraId, id: DataId) -> Option<(Vec<u8>, u16)> {
    let each = match era.container_era() {
        ContainerEra::Classic => 8,
        ContainerEra::Modern => 1,
    };
    let palette = |color: &dyn Fn(u32) -> u32| {
        let colors = (0..2048 / each).map(|i| 0xFF00_0000 | color(i * each));
        let colors_argb = colors.collect();
        Palette { id, colors_argb }.encode()
    };
    let set = |palette: DataId| {
        let palette_ids = vec![palette];
        PaletteSet { id, palette_ids }.encode()
    };
    let set_of = |palette: DataId| DataId(palette.raw() & 0xFFFF | 0x0F00_0000);
    let table = |(offset, length): (u32, u32)| {
        let scheme = |palette| PaletteTemplate {
            icon: DataId(0),
            subpalette_effects: vec![PaletteEffect {
                ranges: vec![PaletteRange { offset, length }],
                palette_set: set_of(palette),
            }],
        };
        let table = ClothingTable {
            id,
            clothing_base_buckets: 8,
            clothing_bases: BTreeMap::new(),
            palette_template_buckets: 32,
            palette_templates: BTreeMap::from([(4, scheme(SCARLET)), (9, scheme(BLUE))]),
        };
        table.encode_for(era).unwrap()
    };
    let bytes = match id {
        SKIN => palette(&|i| i / 8 * 0x01_01_01),
        SCARLET => palette(&|i| ramp(i) << 16),
        BLUE => palette(&|i| ramp(i)),
        CHESTS => table((320, 192)),
        BOOTS => table((1280, 64)),
        // A body is there, and what it is doesn't matter.
        SETUP => Vec::new(),
        id if id == set_of(SCARLET) => set(SCARLET),
        id if id == set_of(BLUE) => set(BLUE),
        _ => return None,
    };
    Some((bytes, 1))
}

/// Cloth from dark to light, beside gold and green.
const CLOTH: [[u8; 3]; 4] = [[20, 20, 60], [40, 40, 120], [60, 60, 180], [80, 80, 240]];
const GOLD: [u8; 3] = [190, 150, 60];
const GREEN: [u8; 3] = [20, 90, 30];
const SEEN: [[u8; 3]; 8] = [
    CLOTH[0], CLOTH[1], GOLD, GREEN, CLOTH[2], CLOTH[3], GREEN, GOLD,
];
/// The pixels of the cloth.
const DYED: [usize; 4] = [0, 1, 4, 5];

fn png(pixels: &[[u8; 3]], (w, h): (u32, u32)) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    let mut of = e.write_header().unwrap();
    of.write_image_data(pixels.as_flattened()).unwrap();
    of.finish().unwrap();
    out
}

/// The dye picture that is white at the pixels `dyed`.
fn dye(dyed: &[usize]) -> Vec<u8> {
    let light = |i| if dyed.contains(&i) { [255; 3] } else { [0; 3] };
    png(&(0..8).map(light).collect::<Vec<_>>(), (4, 2))
}

/// The pack with the rows `rows`, and the art of a model of one node, named `node`, whose picture
/// the dye picture `dye` goes with.
fn suit(rows: &str, node: &str, dye: Vec<u8>) -> PackFiles {
    let places = [[0.0f32, 0.0], [2.0, 0.0], [0.0, 2.0]];
    let mut bin = corners();
    bin.extend(places.as_flattened().iter().flat_map(|v| v.to_le_bytes()));
    let scene = scene("suit.bin")
        .replace("\"post\"", &format!("\"{node}\""))
        .replace(
            r#""attributes":{"POSITION":0}"#,
            r#""attributes":{"POSITION":0,"TEXCOORD_0":1},"material":0"#,
        )
        .replace(
            "\"byteLength\":36}],\n        \"bufferViews\"",
            "\"byteLength\":60}],\n        \"bufferViews\"",
        )
        .replace(
            r#""byteOffset":0,"byteLength":36}]"#,
            r#""byteOffset":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":24}]"#,
        )
        .replace(
            r#""max":[1,1,0]}]"#,
            r#""max":[1,1,0]},{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}],
            "images":[{"uri":"cloth.png"}],"textures":[{"source":0}],
            "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}]"#,
        );
    let art = [
        ("art/suit.gltf", scene.into_bytes()),
        ("art/suit.bin", bin),
        ("art/cloth.png", png(&SEEN, (4, 2))),
        ("art/dye.png", dye),
    ];
    pack(rows, &art)
}

const MODEL: &str = "[[model]]\nname = \"suit\"\nfile = \"art/suit.gltf\"\ndye = \"art/dye.png\"\n\
                     collision = \"none\"\n";

/// Clothing with the color schemes of `like` that puts the model on part `part`.
fn piece(name: &str, like: DataId, part: u32) -> String {
    format!(
        "[[clothing]]\nname = \"{name}\"\ndyes_like = {:#x}\n[[clothing.body]]\n\
         setup = 0x02000001\nparts = [{{ part = {part}, model = \"looks:suit-part-0-lod-0\" }}]\n",
        like.raw()
    )
}

/// What a month has: the records the world made over its files.
struct Month {
    era: EraId,
    made: BTreeMap<u32, Made>,
    lock: WorldLock,
}

fn month(own: &Own, update: &str, era: EraId) -> Result<Month, Error> {
    let all = own.make(update, era, &|id| files(era, id), &nowhere)?;
    Ok(Month {
        era,
        made: all.into_iter().map(|m| (m.id.raw(), m)).collect(),
        lock: own.lock.clone(),
    })
}

impl Month {
    fn bytes(&self, id: DataId) -> Vec<u8> {
        let made = self.made.get(&id.raw()).map(|m| m.bytes.clone());
        made.or_else(|| Some(files(self.era, id)?.0)).unwrap()
    }

    fn read<T: Decode>(&self, id: DataId) -> T {
        T::decode_payload_for(self.era, id, &self.bytes(id)).unwrap()
    }

    fn id(&self, kind: Kind, name: &str) -> DataId {
        DataId(
            self.lock
                .get(kind, name)
                .unwrap_or_else(|| panic!("no {name}")),
        )
    }

    fn palette(&self, id: DataId) -> Vec<u32> {
        let colors = self.read::<Palette>(id).colors_argb;
        let each = 2048 / colors.len();
        colors.iter().flat_map(|c| vec![*c; each]).collect()
    }

    /// The model's picture: the entry of the palette each pixel is, and the palette it names.
    fn picture(&self) -> (Vec<usize>, DataId) {
        let texture = self.id(Kind::SurfaceTexture, "looks:suit-material-0");
        if self.era.container_era() == ContainerEra::Classic {
            let bytes = self.bytes(texture);
            let p = RenderSurface::from_classic_texture(texture, &bytes).unwrap();
            assert_eq!(p.format, PFID_P8);
            let entries = p.payload(&bytes).unwrap().iter();
            let entries = entries.map(|e| usize::from(*e) * 8).collect();
            return (entries, p.default_palette_id.unwrap());
        }
        let first = self.read::<SurfaceTexture>(texture).source_levels[0];
        let bytes = self.bytes(first);
        let p = RenderSurface::decode_payload(first, &bytes).unwrap();
        assert_eq!(p.format, PFID_INDEX16);
        let entries = p.payload(&bytes).unwrap().as_chunks::<2>().0.iter();
        let entries = entries.map(|e| usize::from(u16::from_le_bytes(*e)));
        (entries.collect(), p.default_palette_id.unwrap())
    }

    fn drawn(&self, palette: &[u32]) -> Vec<[u8; 3]> {
        let color = |e: &usize| {
            let [_, r, g, b] = palette[*e].to_be_bytes();
            [r, g, b]
        };
        self.picture().0.iter().map(color).collect()
    }

    /// The picture as it is where nothing colors it.
    fn unworn(&self) -> Vec<[u8; 3]> {
        self.drawn(&self.palette(self.picture().1))
    }

    fn table(&self, piece: &str) -> ClothingTable {
        self.read(self.id(Kind::Clothing, piece))
    }

    /// The picture worn by way of the table `piece` in its color scheme `scheme`.
    fn worn(&self, piece: &str, scheme: u32) -> Vec<[u8; 3]> {
        let mut palette = self.palette(SKIN);
        for e in &self.table(piece).palette_templates[&scheme].subpalette_effects {
            let set: PaletteSet = self.read(e.palette_set);
            let from = self.palette(set.palette_ids[0]);
            for r in &e.ranges {
                let at = r.offset as usize..(r.offset + r.length) as usize;
                palette[at.clone()].copy_from_slice(&from[at]);
            }
        }
        self.drawn(&palette)
    }

    /// In dye 4 the cloth is red and in dye 9 blue, and the rest is as it was; without a dye all is.
    fn takes_its_dyes(&self, piece: &str) {
        let (red, blue) = (self.worn(piece, 4), self.worn(piece, 9));
        for (i, own) in SEEN.iter().enumerate() {
            if DYED.contains(&i) {
                assert_eq!((red[i][1], red[i][2]), (0, 0), "pixel {i}: {:?}", red[i]);
                assert_eq!(blue[i], [0, 0, red[i][0]], "pixel {i}");
            } else {
                assert_eq!((red[i], blue[i]), (*own, *own), "pixel {i}");
            }
        }
        assert!(DYED.is_sorted_by(|a, b| red[*a][0] < red[*b][0]), "{red:?}");
        assert_eq!(self.worn(piece, 0), SEEN);
        assert_eq!(self.unworn(), SEEN);
    }
}

/// The pack `wear` with the rows `rows`, in a folder of its own.
fn wear(rows: &str) -> PackFiles {
    let file = ("records/wear.toml".to_owned(), Arc::from(rows.as_bytes()));
    PackFiles::new(Path::new("wear"), BTreeMap::from([file]))
}

/// A world whose June brings `june` and whose July brings the rows `july`, its ids given.
fn brings(june: PackFiles, july: &str) -> Own {
    let mut own = world();
    own.put("june", "looks", june).unwrap();
    own.put("july", "wear", wear(july)).unwrap();
    own.number_plain().unwrap();
    own.check("july").unwrap();
    own
}

#[test]
fn what_a_later_update_dresses_in_an_earlier_one_s_model_takes_its_dyes() {
    for era in ERAS {
        let own = brings(suit(MODEL, "chest", dye(&DYED)), &piece("chest", CHESTS, 9));
        let june = month(&own, "june", era).unwrap();
        assert_eq!(june.unworn(), SEEN, "nothing wears it yet");
        let july = month(&own, "july", era).unwrap();
        july.takes_its_dyes("wear:chest");
        let (entries, _) = july.picture();
        assert!(DYED.iter().all(|i| (320..512).contains(&entries[*i])));
        for (update, was) in [("june", june), ("july", july)] {
            assert_eq!(month(&own, update, era).unwrap().made, was.made, "{update}");
        }
    }
}

/// The ids of the palette and of its set are given without the files, as those of the rows are.
#[test]
fn a_picture_that_dyes_color_has_ids_for_its_palette_too() {
    let mut own = world();
    let files = suit(MODEL, "chest", dye(&DYED));
    own.put("june", "looks", files).unwrap();
    let said = why(own.check("june").unwrap_err());
    assert!(said.contains("has no id"), "{said}");
    own.number_plain().unwrap();
    own.check("june").unwrap();
    for kind in [Kind::Palette, Kind::PaletteSet] {
        let id = own.lock.get(kind, "looks:suit-material-0.own").unwrap();
        assert_eq!(own.numbered().get(&id), Some(&0), "{kind}");
    }
}

#[test]
fn a_changed_dye_picture_is_another_state_of_the_world_and_another_picture() {
    let with = |dyed: &[usize]| {
        let mut own = world();
        let rows = MODEL.to_owned() + &piece("chest", CHESTS, 9);
        own.put("june", "looks", suit(&rows, "chest", dye(&DYED)))
            .unwrap();
        own.number_plain().unwrap();
        // The rows and the scene are as they were.
        own.put("june", "looks", suit(&rows, "chest", dye(dyed)))
            .unwrap();
        let all = month(&own, "june", EraId::Eor).unwrap();
        (own.digest("june").unwrap(), all.worn("looks:chest", 4))
    };
    let (was, all) = with(&DYED);
    assert_eq!(with(&DYED).0, was);
    let (now, less) = with(&DYED[1..]);
    assert_ne!(now, was);
    assert_ne!(all[0], SEEN[0]);
    assert_eq!(less[0], SEEN[0], "this pixel is no longer dyed");
    assert_eq!(less[1][1..], [0, 0], "and this one is");
}

#[test]
fn a_dye_that_can_not_be_had_leaves_out_its_own_row_alone() {
    for era in ERAS {
        let feet = piece("feet", BOOTS, 3);
        let june = MODEL.to_owned() + &piece("chest", CHESTS, 9);
        let own = brings(suit(&june, "chest", dye(&DYED)), &feet);
        let (all, wrong, _) = own.what_makes("july", era, &|id| files(era, id), &nowhere);
        let said: Vec<String> = wrong.iter().map(why).collect();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("wear:feet scheme 4 and 1 more: (1280, 64)"));
        assert!(said[0].contains("wear.toml:1"), "{said:?}");
        let june = month(&own, "june", era).unwrap();
        let made: Vec<&Made> = june.made.values().collect();
        assert!(all.iter().eq(made), "the rest is as without it");
    }
}

/// A dye picture of another size takes its model with it, and what wears that.
#[test]
fn a_dye_picture_that_does_not_fit_leaves_the_rest_of_the_world() {
    let era = EraId::Infiltration;
    let small = png(&[[255; 3]; 4], (2, 2));
    let june = format!("{MODEL}{AZURE}");
    let own = brings(suit(&june, "chest", small), &piece("chest", CHESTS, 9));
    let of = |id: DataId| files(era, id).or_else(|| below(id));
    let (all, wrong, _) = own.what_makes("july", era, &of, &nowhere);
    let said: Vec<String> = wrong.iter().map(why).collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("2 x 2, and the picture it is for 4 x 2"));
    let azure = own.lock.get(Kind::Palette, "looks:azure").unwrap();
    assert_eq!(all.iter().map(|m| m.id.raw()).collect::<Vec<_>>(), [azure]);
}

#[test]
fn a_model_made_for_a_body_takes_dyes_in_the_space_of_its_part() {
    let body = worn::body();
    let era = EraId::Infiltration;
    let below = |id: DataId| match id {
        worn::BODY => Some((body.clone(), 1)),
        id => files(era, id),
    };
    let wears = "[[clothing]]\nname = \"chest\"\ndyes_like = 0x10000020\n[[clothing.body]]\n\
                 setup = 0x02000009\nparts = [{ part = 1, model = \"suit\", node = \"part_01\" }]\n";
    let made = |model: &str, wears: &str| {
        let mut own = world();
        let rows = format!("{model}body = 0x02000009\n{wears}");
        own.put("june", "looks", suit(&rows, "part_01", dye(&DYED)))
            .unwrap();
        own.number_plain().unwrap();
        let all = own.make("june", era, &below, &nowhere).unwrap();
        Month {
            era,
            made: all.into_iter().map(|m| (m.id.raw(), m)).collect(),
            lock: own.lock,
        }
    };
    let dyed = made(MODEL, wears);
    dyed.takes_its_dyes("looks:chest");
    let mesh = |m: &Month| m.read::<GfxObj>(m.id(Kind::GfxObj, "looks:suit-part-01-lod-0"));
    let (plain, mesh) = (
        mesh(&made(&MODEL.replace("dye = \"art/dye.png\"\n", ""), "")),
        mesh(&dyed),
    );
    // The first surface is the one that lets a dye reach the part, and the triangle has the second.
    let surface = |name: &str| dyed.id(Kind::Surface, name);
    let first = ["looks:suit-material-palette", "looks:suit-material-0"].map(surface);
    assert_eq!(mesh.surfaces[..2], first);
    assert!(mesh.polygons.iter().all(|p| p.pos_surface == 1));
    // It lies where the same model without a dye does.
    assert_eq!(mesh.vertex_array, plain.vertex_array);
    let flat = month(&brings(suit(MODEL, "part_01", dye(&DYED)), ""), "june", era).unwrap();
    let flat: GfxObj = flat.read(flat.id(Kind::GfxObj, "looks:suit-part-0-lod-0"));
    assert_ne!(mesh.vertex_array, flat.vertex_array, "in the part's space");
}

/// A change of a table of the world's own keeps what its dyes and its own colors are.
#[test]
fn a_table_that_a_later_update_changes_is_dyed_as_it_is_then() {
    for era in ERAS {
        let june = MODEL.to_owned() + &piece("chest", CHESTS, 9);
        let mut own = world();
        own.put("june", "looks", suit(&june, "chest", dye(&DYED)))
            .unwrap();
        own.number_plain().unwrap();
        let id = own.lock.get(Kind::Clothing, "looks:chest").unwrap();
        let change = format!(
            "[[clothing]]\nreplace = {id:#x}\n[[clothing.scheme]]\nscheme = 7\nlike = 9\n\n\
             [[clothing]]\nname = \"other\"\nlike = {id:#x}\n"
        );
        own.put("july", "wear", wear(&change)).unwrap();
        own.number_plain().unwrap();
        let july = month(&own, "july", era).unwrap();
        for (piece, has) in [
            ("looks:chest", &[0, 4, 7, 9][..]),
            ("wear:other", &[0, 4, 9]),
        ] {
            july.takes_its_dyes(piece);
            let schemes: Vec<u32> = july.table(piece).palette_templates.into_keys().collect();
            assert_eq!(schemes, has, "{piece}");
        }
        assert_eq!(july.worn("looks:chest", 7), july.worn("looks:chest", 9));
        let june = month(&own, "june", era).unwrap();
        let schemes: Vec<u32> = (june.table("looks:chest").palette_templates)
            .into_keys()
            .collect();
        assert_eq!(schemes, [0, 4, 9]);
    }
}
