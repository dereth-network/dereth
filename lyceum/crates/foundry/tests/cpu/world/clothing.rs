//! Behaviour: none (tooling: a pack's own clothing tables, palettes and palette sets)
//! A pack's clothing starts as a table of the files, or as nothing, and changes only what its rows
//! name.
//! Fixture: a small set of files with one table, built by the test.

use std::collections::BTreeMap;

use dereth_assets::motion::{
    ClothingTable, ObjectEffect, PaletteEffect, PaletteRange, PaletteTemplate, TextureEffect,
};
use dereth_assets::{Decode, Palette, PaletteSet, RenderSurface};
use dereth_dat::ModernDat;
use dereth_primitives::DataId;
use lyceum_foundry::clothing::recolored;
use lyceum_foundry::compile;
use lyceum_foundry::Error;

use crate::common::{self, Fixture, GFXOBJ, SETUP, TEXTURE};

pub const PALETTE: u32 = 0x0400_0010;
pub const SET: u32 = 0x0F00_0010;
pub const TABLE: u32 = 0x1000_0010;
/// A second body the table dresses, which the files need not hold.
const OTHER: u32 = 0x0200_0002;

/// The color of entry `i` of the files' palette.
pub fn color(i: u32) -> u32 {
    0xFF00_0000 | (i % 256) << 16 | 0x40 << 8 | 0x10
}

fn effect(part_num: u32, swaps: &[(u32, u32)]) -> ObjectEffect {
    ObjectEffect {
        part_num,
        object_id: DataId(GFXOBJ),
        texture_effects: swaps
            .iter()
            .map(|(old, new)| TextureEffect {
                old_texture: DataId(*old),
                new_texture: DataId(*new),
            })
            .collect(),
    }
}

fn scheme(set: u32, ranges: &[(u32, u32)]) -> PaletteTemplate {
    let range = |&(offset, length): &(u32, u32)| PaletteRange { offset, length };
    PaletteTemplate {
        icon: DataId(0),
        subpalette_effects: vec![PaletteEffect {
            ranges: ranges.iter().map(range).collect(),
            palette_set: DataId(set),
        }],
    }
}

/// The files' table: two parts of one body and one of another, in two color schemes.
pub fn table() -> ClothingTable {
    ClothingTable {
        id: DataId(TABLE),
        clothing_base_buckets: 8,
        clothing_bases: BTreeMap::from([
            (
                DataId(SETUP),
                vec![effect(0, &[(TEXTURE, TEXTURE)]), effect(3, &[])],
            ),
            (DataId(OTHER), vec![effect(7, &[])]),
        ]),
        palette_template_buckets: 32,
        palette_templates: BTreeMap::from([
            (4, scheme(SET, &[(0, 2048)])),
            (9, scheme(SET, &[(8, 16)])),
        ]),
    }
}

fn palette() -> Palette {
    Palette {
        id: DataId(PALETTE),
        colors_argb: (0..2048).map(color).collect(),
    }
}

pub fn fixture(tag: &str) -> Fixture {
    let set = PaletteSet {
        id: DataId(SET),
        palette_ids: vec![DataId(PALETTE)],
    };
    let extra = [
        (PALETTE, palette().encode()),
        (SET, set.encode()),
        (TABLE, table().encode().unwrap()),
    ];
    Fixture::with_portal(tag, &extra)
}

/// The world built with `rows` in its pack.
fn build(f: &Fixture, rows: &str) -> Result<compile::Built, Error> {
    let world = f.world();
    f.write("sample/records/clothes.toml", rows);
    compile::build(&world, &f.dats(), None, false)
}

fn read<T: Decode>(f: &Fixture, id: u32) -> T {
    let bytes = common::read_through(&f.dats(), &f.out(), ModernDat::Portal, id).unwrap();
    T::decode_payload(DataId(id), &bytes).unwrap()
}

/// What building with `rows` is refused for.
fn refused(rows: &str) -> String {
    let f = fixture("clothing-refused");
    build(&f, rows).unwrap_err().to_string()
}

#[test]
fn new_clothing_is_a_copy_in_a_color_of_its_own() {
    let f = fixture("clothing-new");
    let rows = "[[palette]]\nname = \"azure\"\nlike = 0x04000010\ntint = 0x3060C0\n\n\
                [[palette-set]]\nname = \"azure\"\npalettes = [\"azure\", 0x04000010]\n\n\
                [[clothing]]\nname = \"mail\"\nlike = 0x10000010\n\n\
                [[clothing.scheme]]\nscheme = 93\ncolors = [{ set = \"azure\" }]\n";
    let built = build(&f, rows).unwrap();
    let ids: Vec<(String, u32)> = built
        .numbered
        .iter()
        .map(|(kind, name, id)| (format!("{kind} {name}"), *id))
        .collect();
    // Each past what the files hold of its kind.
    let own = |kind: &str, id: u32| {
        (
            format!(
                "{kind} sample:{}",
                if id >> 24 == 0x10 { "mail" } else { "azure" }
            ),
            id,
        )
    };
    assert_eq!(
        ids,
        [
            own("palette", PALETTE + 1),
            own("palette-set", SET + 1),
            own("clothing", TABLE + 1)
        ]
    );
    let palette: Palette = read(&f, ids[0].1);
    assert_eq!(palette.colors_argb.len(), 2048);
    assert_eq!(
        palette.colors_argb[200],
        recolored(color(200), Some(0x0030_60C0), 1.0)
    );
    let set: PaletteSet = read(&f, ids[1].1);
    assert_eq!(set.palette_ids, [DataId(ids[0].1), DataId(PALETTE)]);
    // What the row doesn't name is as it was, and the table it is like is untouched.
    let mut like = table();
    assert_eq!(read::<ClothingTable>(&f, TABLE), like);
    like.id = DataId(ids[2].1);
    like.palette_templates
        .insert(93, scheme(ids[1].1, &[(0, 2048)]));
    assert_eq!(read::<ClothingTable>(&f, ids[2].1), like);
}

/// The palettes are made with the set, each once however often it is held, and named after it.
#[test]
fn a_palette_set_can_be_another_ones_in_another_color() {
    let twice = PaletteSet {
        id: DataId(SET + 1),
        palette_ids: vec![DataId(PALETTE), DataId(PALETTE)],
    };
    let f = Fixture::with_portal(
        "clothing-dyed-set-twice",
        &[(PALETTE, palette().encode()), (SET + 1, twice.encode())],
    );
    let rows = "[[palette-set]]\nname = \"dusk\"\nlike = 0x0F000011\n\
                tint = 0x3060C0\nbrightness = 0.5\n";
    let built = build(&f, rows).unwrap();
    let ids: Vec<_> = built
        .numbered
        .iter()
        .map(|(_, n, id)| (&**n, *id))
        .collect();
    assert_eq!(
        ids,
        [("sample:dusk.1", PALETTE + 1), ("sample:dusk", SET + 2)]
    );
    let set: PaletteSet = read(&f, SET + 2);
    assert_eq!(set.palette_ids, [DataId(PALETTE + 1); 2]);
    let palette: Palette = read(&f, PALETTE + 1);
    let dusk = recolored(color(200), Some(0x0030_60C0), 0.5);
    assert_eq!(palette.colors_argb[200], dusk);
}

#[test]
fn a_tables_parts_and_schemes_are_changed_one_by_one() {
    let f = fixture("clothing-parts");
    let rows = "[[clothing]]\nreplace = 0x10000010\n\n\
                [[clothing.body]]\nsetup = 0x02000001\nparts = [\n\
                  { part = 0, textures = [] },\n\
                  { part = 3, remove = true },\n\
                  { part = 5, model = 0x01000001, textures = [[0x05000010, 0x05000010]] },\n]\n\n\
                [[clothing.body]]\nsetup = 0x02000002\nremove = true\n\n\
                [[clothing.scheme]]\nscheme = 4\nremove = true\n\n\
                [[clothing.scheme]]\nscheme = 12\nlike = 4\nicon = 0x06000010\n\n\
                [[clothing.scheme]]\nscheme = 9\ncolors = [{ set = 0x0F000010, ranges = [[0, 8], [64, 8]] }]\n";
    build(&f, rows).unwrap();
    let t: ClothingTable = read(&f, TABLE);
    let bodies = [(
        DataId(SETUP),
        vec![effect(0, &[]), effect(5, &[(TEXTURE, TEXTURE)])],
    )];
    assert_eq!(t.clothing_bases, BTreeMap::from(bodies));
    let mut twelve = scheme(SET, &[(0, 2048)]);
    twelve.icon = DataId(common::PICTURE);
    let schemes = [(9, scheme(SET, &[(0, 8), (64, 8)])), (12, twelve)];
    assert_eq!(t.palette_templates, BTreeMap::from(schemes));
}

#[test]
fn a_color_scheme_has_a_picture_of_the_packs_own_as_its_icon() {
    let f = fixture("clothing-icon");
    let world = f.world();
    let art = f.path().join("sample/art");
    std::fs::create_dir_all(&art).unwrap();
    std::fs::write(art.join("mail.png"), common::png(1, 1, &[9, 8, 7, 255])).unwrap();
    let rows = "[[render-surface]]\nname = \"mail-icon\"\npicture = \"art/mail.png\"\n\n\
                [[clothing]]\nname = \"mail\"\nlike = 0x10000010\n\n\
                [[clothing.scheme]]\nscheme = 4\nicon = \"mail-icon\"\n\n\
                [[clothing.scheme]]\nscheme = 9\nicon = 0\n";
    f.write("sample/records/clothes.toml", rows);
    compile::build(&world, &f.dats(), None, false).unwrap();
    let mail: ClothingTable = read(&f, TABLE + 1);
    let icon = mail.palette_templates[&4].icon;
    let bytes = common::read_through(&f.dats(), &f.out(), ModernDat::Portal, icon.raw()).unwrap();
    let picture = RenderSurface::decode_payload(icon, &bytes).unwrap();
    assert_eq!((picture.width, picture.height), (1, 1));
    assert_eq!(bytes[picture.data_offset..][..4], [7, 8, 9, 255]);
    assert_eq!(mail.palette_templates[&9].icon, DataId(0));
}

#[test]
fn clothing_can_be_made_of_nothing_and_one_body_like_another() {
    let f = fixture("clothing-nothing");
    let rows = "[[clothing]]\nname = \"hat\"\n\n\
                [[clothing.body]]\nsetup = 0x02000001\n\
                parts = [{ part = 16, model = 0x01000001 }]\n\n\
                [[clothing]]\nname = \"both\"\nlike = 0x10000010\n\n\
                [[clothing.body]]\nsetup = 0x02000001\nlike = 0x02000002\n";
    build(&f, rows).unwrap();
    // Named in the order of their names.
    let both: ClothingTable = read(&f, TABLE + 1);
    assert_eq!(both.clothing_bases[&DataId(SETUP)], [effect(7, &[])]);
    let hat: ClothingTable = read(&f, TABLE + 2);
    assert_eq!(hat.clothing_bases[&DataId(SETUP)], [effect(16, &[])]);
    assert!(hat.palette_templates.is_empty());
}

#[test]
fn what_cannot_be_is_refused_where_it_is_written() {
    let clothing = "[[clothing]]\nname = \"mail\"\nlike = 0x10000010\n\n";
    let scheme = format!("{clothing}[[clothing.scheme]]\nscheme = ");
    let body = format!("{clothing}[[clothing.body]]\nsetup = 0x02000001\n");
    for (rows, why) in [
        (
            "[[palette]]\nname = \"a\"\n".to_owned(),
            "is like one the files hold",
        ),
        (
            "[[palette]]\nname = \"a\"\nlike = 0x04000099\n".to_owned(),
            "0x04000099 is not in the files",
        ),
        (
            "[[palette]]\nname = \"a\"\nlike = 0x0F000010\n".to_owned(),
            "is not a palette",
        ),
        (
            "[[palette-set]]\nname = \"a\"\npalettes = []\n".to_owned(),
            "at least one palette",
        ),
        (
            "[[palette-set]]\nname = \"a\"\npalettes = [\"none\"]\n".to_owned(),
            "none",
        ),
        (
            "[[palette-set]]\nname = \"a\"\npalettes = [0x04000010]\nlike = 0x0F000010\n"
                .to_owned(),
            "not both",
        ),
        (
            "[[palette-set]]\nname = \"a\"\npalettes = [0x04000010]\ntint = 0x102030\n".to_owned(),
            "go with like",
        ),
        (
            "[[palette-set]]\nname = \"a\"\nlike = 0x0F000099\n".to_owned(),
            "0x0F000099 is not in the files",
        ),
        (format!("{scheme}0\n"), "color scheme 0"),
        (
            format!("{scheme}5\nlike = 6\n"),
            "no color scheme 6 to be like",
        ),
        (
            format!("{scheme}5\nremove = true\n"),
            "no color scheme 5 anyway",
        ),
        (
            format!("{scheme}5\ncolors = [{{ set = 0x0F000010, ranges = [[4, 8]] }}]\n"),
            "multiples of 8",
        ),
        (
            format!("{scheme}5\ncolors = [{{ set = 0x0F000010, ranges = [[2040, 16]] }}]\n"),
            "up to 2048",
        ),
        (
            format!("{scheme}5\nicon = 0x06000099\n"),
            "0x06000099 is not in the files",
        ),
        (
            format!("{scheme}5\nicon = 0x05000010\n"),
            "is not a render-surface",
        ),
        (
            format!("{scheme}5\ncolors = [{{ set = 0x0F000099 }}]\n"),
            "0x0F000099 is not in the files",
        ),
        (
            format!("{body}parts = [{{ part = 8 }}]\n"),
            "part 8 needs a model",
        ),
        (
            format!("{body}parts = [{{ part = 0 }}, {{ part = 0 }}]\n"),
            "part 0 is said twice",
        ),
        (
            format!("{body}\n[[clothing.body]]\nsetup = 0x02000001\n"),
            "this body twice",
        ),
    ] {
        let said = refused(&rows);
        assert!(said.contains(why), "{rows}\n{said}");
        assert!(said.contains("clothes.toml:"), "{said}");
    }
}

#[test]
fn a_tinted_color_keeps_how_light_it_is() {
    let tint = Some(0x0030_60C0);
    // The tint's own lightness gives the tint, black and white stay, and a gray between is a
    // lighter or a darker tint.
    assert_eq!(recolored(0xFF78_7878, tint, 1.0), 0xFF30_60C0);
    assert_eq!(recolored(0x8000_0000, tint, 1.0), 0x8000_0000);
    assert_eq!(recolored(0xFFFF_FFFF, tint, 1.0), 0xFFFF_FFFF);
    assert_eq!(recolored(0xFF3C_3C3C, tint, 1.0), 0xFF18_3060);
    // Without a tint only the brightness changes, no further than white.
    assert_eq!(recolored(0xFF10_2080, None, 1.0), 0xFF10_2080);
    assert_eq!(recolored(0xFF10_2090, None, 2.0), 0xFF20_40FF);
}
