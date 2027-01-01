//! What a world borrows from another month, over a few records made up here in both layouts.

mod effects;

use dereth_artwork::borrow::{self, Found, LeftOut, What};
use dereth_assets::motion::{
    ObjectEffect, PaletteEffect, PaletteRange, PaletteTemplate, TextureEffect,
};
use dereth_assets::{ClothingTable, RenderSurface, Setup, SurfaceTexture};
use dereth_pack::borrowed::{PinnedFile, Source};
use dereth_render_cpu::palette::ExpandedPalette;

use super::*;

const COAT: DataId = DataId(0x1000_0005);
const BODY: DataId = DataId(0x0200_0009);
const CLOTH: DataId = DataId(0x0500_0011);
const DYES: DataId = DataId(0x0F00_0002);
const DYE: DataId = DataId(0x0400_0009);
const ICON: DataId = DataId(0x0600_0010);

/// Some files of one layout.
struct Files {
    era: EraId,
    held: BTreeMap<DataId, Vec<u8>>,
}

impl Files {
    fn read(&self, id: DataId) -> Option<Vec<u8>> {
        self.held.get(&id).cloned()
    }

    fn see<T: Decode>(&self, id: DataId) -> T {
        T::decode_payload_for(self.era, id, &self.held[&id]).unwrap()
    }

    /// The colors the texture `id` shows when `laid` is laid over its palette, each pixel's.
    fn shown(&self, id: DataId, laid: Option<(&[PaletteRange], DataId)>) -> Vec<u32> {
        let (head, px) = if self.era == EraId::Eor {
            let levels = self.see::<SurfaceTexture>(id).source_levels;
            let picture = *levels.iter().find(|l| self.held.contains_key(l)).unwrap();
            (
                self.see::<RenderSurface>(picture),
                self.read(picture).unwrap(),
            )
        } else {
            let bytes = self.read(id).unwrap();
            (
                RenderSurface::from_classic_texture(id, &bytes).unwrap(),
                bytes,
            )
        };
        let px = head.payload(&px).unwrap();
        let all = |id| {
            let p = self.see::<Palette>(id).colors_argb;
            ExpandedPalette::from_dat(&p).unwrap().0
        };
        let mut colors = all(head.default_palette_id.unwrap());
        if let Some((ranges, dye)) = laid {
            let dye = all(dye);
            for r in ranges {
                let r = r.offset as usize..(r.offset + r.length) as usize;
                colors[r.clone()].copy_from_slice(&dye[r]);
            }
        }
        if self.era == EraId::Eor {
            let wide = px.as_chunks::<2>().0.iter().map(|n| u16::from_le_bytes(*n));
            wide.map(|n| colors[usize::from(n)]).collect()
        } else {
            px.iter().map(|n| colors[usize::from(*n) * 8]).collect()
        }
    }
}

fn head(id: DataId, format: u32, side: (u32, u32), palette: Option<DataId>) -> RenderSurface {
    RenderSurface {
        id,
        data_category: 0,
        width: side.0,
        height: side.1,
        format,
        image_size: 0,
        data_offset: 0,
        default_palette_id: palette,
    }
}

/// A body of one part that no file has.
fn body(era: EraId, part: u32) -> Vec<u8> {
    body_of(era, BODY, part)
}

fn body_of(era: EraId, id: DataId, part: u32) -> Vec<u8> {
    let sphere = || dereth_assets::Sphere {
        center: dereth_primitives::Vec3::ZERO,
        radius: 1.0,
    };
    let setup = Setup {
        id,
        flags: 0,
        parts: vec![DataId(part)],
        parent_index: None,
        default_scale: None,
        allow_free_heading: false,
        has_physics_bsp: false,
        holding_locations: BTreeMap::new(),
        connection_points: BTreeMap::new(),
        placement_frames: BTreeMap::new(),
        cylspheres: Vec::new(),
        spheres: Vec::new(),
        height: 2.0,
        radius: 1.0,
        step_up_height: 0.0,
        step_down_height: 0.0,
        sorting_sphere: sphere(),
        selection_sphere: sphere(),
        lights: BTreeMap::new(),
        default_anim_id: DataId(0),
        default_script_id: DataId(0),
        default_mtable_id: DataId(0),
        default_stable_id: DataId(0),
        default_phstable_id: DataId(0),
        written_order: Default::default(),
    };
    setup.encode_for(era).unwrap()
}

/// A palette whose colors are all others than `seed`'s.
fn palette(era: EraId, id: DataId, seed: u32) -> Vec<u8> {
    let n = if era == EraId::Eor { 2048 } else { 256 };
    let colors_argb = (0..n)
        .map(|i| 0xFF00_0000 | ((i * 8 + seed) * 64))
        .collect();
    Palette { id, colors_argb }.encode()
}

/// A month with a coat for [`BODY`] that one range of a dye's colors is laid over, its cloth of the
/// pixels `numbers` of the palette [`GRAY`]. A second part is for a body of more parts.
fn coat(era: EraId, numbers: &[u16]) -> Files {
    let mut held = BTreeMap::new();
    let side = (u32::try_from(numbers.len()).unwrap(), 1);
    if era == EraId::Eor {
        let picture = DataId(0x0600_0011);
        let px: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
        held.insert(picture, head(picture, 101, side, Some(GRAY)).encode(&px));
        let texture = SurfaceTexture {
            id: CLOTH,
            data_category: 0,
            unknown_byte: 2,
            source_levels: vec![DataId(0x0600_0999), picture],
        };
        held.insert(CLOTH, texture.encode());
        let px = [9, 8, 7, 255].repeat(1024);
        held.insert(ICON, head(ICON, 21, (32, 32), None).encode(&px));
    } else {
        let px: Vec<u8> = numbers.iter().map(|n| u8::try_from(*n).unwrap()).collect();
        let cloth = head(CLOTH, 41, side, Some(GRAY));
        held.insert(CLOTH, cloth.encode_texture_for(era, &px).unwrap());
        let px = [7, 8, 9].repeat(1024);
        let icon = head(ICON, 242, (32, 32), None);
        held.insert(ICON, icon.encode_for(era, &px).unwrap());
    }
    held.insert(GRAY, palette(era, GRAY, 1));
    held.insert(DYE, palette(era, DYE, 100_000));
    let palette_ids = vec![DYE];
    held.insert(
        DYES,
        PaletteSet {
            id: DYES,
            palette_ids,
        }
        .encode(),
    );
    held.insert(BODY, body(era, 0x0100_0001));
    let of_part = |part_num| ObjectEffect {
        part_num,
        object_id: DataId(0x0100_0001),
        texture_effects: vec![TextureEffect {
            old_texture: DataId(0x0500_0999),
            new_texture: CLOTH,
        }],
    };
    let ranges = vec![PaletteRange {
        offset: 16,
        length: 8,
    }];
    let table = ClothingTable {
        id: COAT,
        clothing_base_buckets: 1,
        clothing_bases: BTreeMap::from([(BODY, vec![of_part(0), of_part(5)])]),
        palette_template_buckets: 1,
        palette_templates: BTreeMap::from([(
            1,
            PaletteTemplate {
                icon: ICON,
                subpalette_effects: vec![PaletteEffect {
                    ranges,
                    palette_set: DYES,
                }],
            },
        )]),
    };
    held.insert(COAT, table.encode_for(era).unwrap());
    Files { era, held }
}

/// A month with [`BODY`] and nothing else.
fn bare(era: EraId) -> Files {
    Files {
        era,
        held: BTreeMap::from([(BODY, body(era, 0x0100_0001))]),
    }
}

const ROW: &str =
    "[[borrowed]]\nname = \"coat\"\nfrom = \"another\"\nrecords = [0x10000005, 0x04000001]\n";

/// A world with `rows` that borrows from `from`, the lockfile said where.
fn pinned(rows: &str, from: &Files) -> Own {
    let mut own = world();
    own.put("june", "looks", pack(rows, &[])).unwrap();
    let wanted: Vec<_> = own.borrows("june").map(|(b, _)| b.item.clone()).collect();
    for b in wanted {
        let month = |id| {
            Ok(from.read(id).map(|bytes| Found {
                bytes,
                era: from.era.container_era(),
                source: Source::Capture("portal-another".into()),
            }))
        };
        own.lock
            .borrow_from(&b.symbol, borrow::pin(&b, &month).unwrap());
    }
    own.number_plain().unwrap();
    own
}

/// The month `to` with what `own` brings it from `from`; and what was left out.
fn brought(own: &Own, from: &Files, mut to: Files) -> (Files, Vec<LeftOut>) {
    let others = |_: &PinnedFile, id| match from.read(id) {
        Some(bytes) => Ok((from.era.container_era(), bytes)),
        None => Err("gone".to_owned()),
    };
    let (made, wrong, without) = {
        let below = |id| Some((to.read(id)?, 1));
        own.what_makes("june", to.era, &below, &others)
    };
    assert!(wrong.is_empty(), "{wrong:?}");
    to.held.extend(made.into_iter().map(|m| (m.id, m.bytes)));
    (to, without.into_iter().map(|w| w.left_out).collect())
}

fn id(own: &Own, kind: Kind, name: &str) -> DataId {
    DataId(
        own.lock
            .get(kind, name)
            .unwrap_or_else(|| panic!("{kind} {name}")),
    )
}

/// The coat in `to`, and its cloth plain and dyed.
fn looks(own: &Own, to: &Files) -> (ClothingTable, Vec<u32>, Vec<u32>) {
    let table = to.see::<ClothingTable>(id(own, Kind::Clothing, "looks:coat"));
    let cloth = table.clothing_bases[&BODY][0].texture_effects[0].new_texture;
    let e = &table.palette_templates[&1].subpalette_effects[0];
    let dye = to.see::<PaletteSet>(e.palette_set).palette_ids[0];
    let (plain, dyed) = (
        to.shown(cloth, None),
        to.shown(cloth, Some((&e.ranges, dye))),
    );
    (table, plain, dyed)
}

/// The color `n` of [`palette`].
fn color(n: u32, seed: u32) -> u32 {
    0xFF00_0000 | ((n + seed) * 64)
}

#[test]
fn a_dye_lies_over_the_same_pixels_in_an_older_month() {
    // The second and the third are in the dye's range, and the last is the color after it.
    let from = coat(EraId::Eor, &[0, 16, 16, 24]);
    let own = pinned(ROW, &from);
    let (to, left) = brought(&own, &from, bare(EraId::Infiltration));
    let (table, plain, dyed) = looks(&own, &to);
    let range = PaletteRange {
        offset: 16,
        length: 8,
    };
    assert_eq!(
        table.palette_templates[&1].subpalette_effects[0].ranges,
        [range]
    );
    let eor = from.shown(CLOTH, None);
    assert_eq!(plain, eor, "a color the pictures use alone is kept");
    assert_eq!((dyed[0], dyed[3]), (plain[0], plain[3]));
    // No picture says how often its colors are used but the one that is dyed, so they are its.
    let dye = from.shown(CLOTH, Some((&[range], DYE)));
    assert_eq!(dyed, dye);
    let part = What::Part {
        body: BODY,
        part: 5,
    };
    let what: Vec<What> = left.iter().map(|l| l.what).collect();
    assert_eq!(what, [What::LargerPicture(DataId(0x0600_0999)), part]);
}

#[test]
fn a_dye_lies_over_the_same_pixels_in_a_later_month() {
    let from = coat(EraId::Infiltration, &[0, 2, 2, 3]);
    let own = pinned(ROW, &from);
    let (to, _) = brought(&own, &from, bare(EraId::Eor));
    let (_, plain, dyed) = looks(&own, &to);
    assert_eq!(plain, [0, 16, 16, 24].map(|n| color(n, 1)));
    assert_eq!(dyed[1..3], [color(16, 100_000); 2]);
    assert_eq!((dyed[0], dyed[3]), (plain[0], plain[3]));
}

#[test]
fn a_picture_nothing_is_laid_over_keeps_colors_that_lie_side_by_side() {
    let from = coat(EraId::Eor, &[16, 17, 18, 19]);
    // The palette isn't named, and no body of the month is in it.
    let own = pinned(&ROW.replace(", 0x04000001", ""), &from);
    let (to, left) = brought(&own, &from, bare(EraId::Infiltration));
    let (_, plain, _) = looks(&own, &to);
    assert_eq!(plain, from.shown(CLOTH, None));
    assert!(left.iter().all(|l| l.what != What::Colors));
}

#[test]
fn a_picture_that_may_be_recolored_loses_colors_and_that_is_said() {
    let from = coat(EraId::Eor, &[16, 17, 17, 17]);
    let own = pinned(ROW, &from);
    let (to, left) = brought(&own, &from, bare(EraId::Infiltration));
    let (_, plain, _) = looks(&own, &to);
    assert!(plain.iter().all(|c| *c == plain[0]), "one color of eight");
    let colors = left.iter().filter(|l| l.what == What::Colors);
    assert_eq!(colors.count(), 1);
}

#[test]
fn what_the_month_has_the_same_is_used_and_not_written() {
    let from = coat(EraId::Eor, &[0, 16]);
    let own = pinned(ROW, &from);
    // A month with all of it: the coat and its palette are written, and the cloth that names that.
    let (to, _) = brought(&own, &from, coat(EraId::Eor, &[0, 16]));
    let table = to.see::<ClothingTable>(id(&own, Kind::Clothing, "looks:coat"));
    assert_eq!(table.palette_templates[&1].icon, ICON);
    assert_eq!(to.held.len(), from.held.len() + 4);

    // In one whose dye is another under that number, the dye is brought.
    let mut other = coat(EraId::Eor, &[0, 16]);
    other.held.insert(DYE, palette(EraId::Eor, DYE, 5));
    let (to, _) = brought(&own, &from, other);
    let set =
        to.see::<ClothingTable>(table.id).palette_templates[&1].subpalette_effects[0].palette_set;
    assert_ne!(set, DYES);
    assert_eq!(set, id(&own, Kind::PaletteSet, "looks:coat-0f000002"));
}

#[test]
fn the_ids_are_the_same_whatever_month_it_comes_to() {
    let from = coat(EraId::Eor, &[0, 16]);
    let (own, again) = (pinned(ROW, &from), pinned(ROW, &from));
    assert_eq!(own.lock.render(), again.lock.render());
    let coats = [EraId::Infiltration, EraId::Eor].map(|era| {
        let (to, _) = brought(&own, &from, bare(era));
        to.held
            .keys()
            .copied()
            .filter(|id| id.raw() >> 24 == 0x10)
            .collect::<Vec<_>>()
    });
    assert_eq!(coats[0], coats[1]);
}

#[test]
fn clothing_isn_t_put_on_another_body_of_the_same_number() {
    let from = coat(EraId::Eor, &[0, 16]);
    let own = pinned(ROW, &from);
    let mut month = bare(EraId::Eor);
    month.held.insert(BODY, body(EraId::Eor, 0x0100_0002));
    let (to, left) = brought(&own, &from, month);
    let table = to.see::<ClothingTable>(id(&own, Kind::Clothing, "looks:coat"));
    assert!(table.clothing_bases.is_empty());
    assert!(left.iter().any(|l| l.what == What::Bodies(1)));
}

/// The bodies of a man, and of one that only the later month has.
const PEOPLE: DataId = DataId(0x0200_0001);
const TALL: DataId = DataId(0x0200_0031);

/// The month of [`coat`], whose coat is for the bodies `worn` too.
fn coat_for(worn: &[DataId]) -> Files {
    let era = EraId::Eor;
    let mut from = coat(era, &[0, 16]);
    let mut table = from.see::<ClothingTable>(COAT);
    for body in worn {
        from.held.insert(*body, body_of(era, *body, 0x0100_0001));
        let of_part = table.clothing_bases[&BODY][..1].to_vec();
        table.clothing_bases.insert(*body, of_part);
    }
    from.held.insert(COAT, table.encode_for(era).unwrap());
    from
}

#[test]
fn a_garment_borrowed_with_its_own_model_is_still_worn_by_the_month_s_people() {
    let era = EraId::Infiltration;
    let row = ROW.replace("0x04000001", "0x02000009");
    let month = || Files {
        era,
        held: BTreeMap::from([(PEOPLE, body_of(era, PEOPLE, 0x0100_0001))]),
    };
    let bodies = |from: &Files| {
        let own = pinned(&row, from);
        let (to, left) = brought(&own, from, month());
        let table = to.see::<ClothingTable>(id(&own, Kind::Clothing, "looks:coat"));
        let lacks = left.iter().filter(|l| matches!(l.what, What::Bodies(_)));
        let lacks: Vec<What> = lacks.map(|l| l.what).collect();
        let its = id(&own, Kind::Setup, "looks:coat");
        let all: Vec<DataId> = table.clothing_bases.into_keys().collect();
        (all, its, lacks)
    };
    let (all, its, lacks) = bodies(&coat_for(&[PEOPLE, TALL]));
    assert_eq!(all, [PEOPLE, its]);
    assert_eq!(
        lacks,
        [What::Bodies(1)],
        "one body isn't there, and it is said"
    );

    // What no person wears is a creature's, and for the body it has alone.
    let (all, its, lacks) = bodies(&coat_for(&[TALL]));
    assert_eq!(all, [its]);
    assert_eq!(lacks, []);
}

#[test]
fn a_row_the_lockfile_says_nothing_of_is_refused_with_its_place() {
    let mut own = world();
    own.put("june", "looks", pack(ROW, &[])).unwrap();
    let e = why(own.check("june").unwrap_err());
    assert!(
        e.contains("looks.toml:1") && e.contains("world.lock doesn't say"),
        "{e}"
    );

    // So is one that names another record than it did.
    let from = coat(EraId::Eor, &[0, 16]);
    let mut own = pinned(ROW, &from);
    own.check("june").unwrap();
    let other = ROW.replace("0x10000005", "0x10000006");
    own.put("june", "looks", pack(&other, &[])).unwrap();
    assert!(own.check("june").is_err());
}

#[test]
fn what_can_t_be_read_is_left_out_and_the_rest_is_made() {
    let from = coat(EraId::Eor, &[0, 16]);
    let own = pinned(&format!("{ROW}{AZURE}"), &from);
    let (made, wrong, _) = own.what_makes("june", EraId::Infiltration, &below, &borrow::nowhere);
    assert_eq!(made.len(), 1);
    let [e] = &wrong[..] else { panic!("{wrong:?}") };
    assert!(why(e).contains("portal-another isn't at hand"), "{e}");
}

#[test]
fn a_row_names_one_record_of_each_kind_a_weenie_names() {
    for (records, says) in [
        ("[]", "names no records"),
        ("[0x01000001]", "is no setup"),
        ("[0x02000001, 0x02000002]", "two records of the kind setup"),
    ] {
        let row = format!("[[borrowed]]\nname = \"coat\"\nfrom = \"june\"\nrecords = {records}\n");
        let e = why(world().put("june", "looks", pack(&row, &[])).unwrap_err());
        assert!(e.contains(says), "{e}");
    }
    let row = ROW.replace("another", "June 2003");
    let e = why(world().put("june", "looks", pack(&row, &[])).unwrap_err());
    assert!(e.contains("is no month"), "{e}");
}

#[test]
fn another_file_of_the_same_name_is_refused() {
    let from = coat(EraId::Eor, &[0, 16]);
    let own = pinned(ROW, &from);
    let others = |_: &PinnedFile, id: DataId| {
        let other = coat(EraId::Eor, &[0, 24]);
        Ok((other.era.container_era(), other.read(id).unwrap()))
    };
    let e = why(own.make("june", EraId::Eor, &below, &others).unwrap_err());
    assert!(e.contains("portal-another has other records"), "{e}");
}
