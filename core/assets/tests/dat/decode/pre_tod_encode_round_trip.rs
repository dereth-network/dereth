//! Behaviour: none (checks formats, geometry, numeric contracts or repository tools)
//! Every record of the February 2005 files (before Throne of Destiny) of each kind a world builder
//! writes reads in that era's layout and encodes back to its own bytes in that layout, and a
//! record of the later layout is refused or written in the older one as the older files hold it.
//! Fixture: the February 2005 portal and cell files (`DERETH_TEST_PRETOD_DAT_DIR`); the end-of-retail
//! files and the held captures (`DERETH_TEST_DAT_CAPTURES_DIR`) for animations and motion tables.

use dereth_assets::audio::{SoundTable, Wave};
use dereth_assets::effect_numbering::EffectNumbering;
use dereth_assets::motion::{GfxObjDegradeInfo, PhysicsScript, PhysicsScriptTable};
use dereth_assets::world::ParticleEmitterInfo;
use dereth_assets::{
    Animation, CellLandblock, ClothingTable, Decode, EnvCell, Environment, GfxObj, HookData,
    LandblockInfo, MotionTable, RenderSurface, Setup, Surface,
};
use dereth_dat::{ContainerEra, DatFile, DbType, RetailDatStore};
use dereth_primitives::{DataId, EraId};

const ERA: EraId = EraId::Infiltration;

fn store() -> RetailDatStore {
    dereth_dat::testing::open_classic_store_or_fail()
}

/// The ids of one cell-file kind.
fn cell_ids(s: &RetailDatStore, kind: DbType) -> Vec<DataId> {
    s.cell()
        .iter_ids()
        .filter(|id| dereth_dat::classify_cell_id(*id) == Some(kind))
        .collect()
}

/// Every record in `ids` reads in the era's layout and encodes back byte for byte; answers how
/// many there were.
fn round_trip(
    ids: &[DataId],
    read: impl Fn(DataId) -> Vec<u8>,
    encode: impl Fn(DataId, &[u8]) -> Vec<u8>,
) -> usize {
    let mut differ = Vec::new();
    for id in ids {
        let bytes = read(*id);
        if encode(*id, &bytes) != bytes {
            differ.push(*id);
        }
    }
    assert!(
        differ.is_empty(),
        "{} of {} records encode to other bytes, the first {:?}",
        differ.len(),
        ids.len(),
        &differ[..differ.len().min(8)]
    );
    ids.len()
}

fn portal(s: &RetailDatStore, kind: DbType) -> (Vec<DataId>, impl Fn(DataId) -> Vec<u8> + '_) {
    (s.ids_of(kind), move |id| s.read_typed(kind, id).unwrap())
}

fn motion_table_again(from: EraId, to: EraId, id: DataId, b: &[u8]) -> Vec<u8> {
    let order = MotionTable::order(b).unwrap();
    let table = MotionTable::decode_payload_for(from, id, b).unwrap();
    table.encode_for(to, &order).unwrap()
}

fn animation_again(from: EraId, to: EraId, id: DataId, b: &[u8]) -> Vec<u8> {
    let animation = Animation::decode_payload_for(from, id, b).unwrap();
    animation.encode_for(to).unwrap()
}

#[test]
fn every_february_2005_animation_encodes_back_to_its_own_bytes() {
    let s = store();
    let (ids, read) = portal(&s, DbType::Anim);
    let n = round_trip(&ids, read, |id, b| animation_again(ERA, ERA, id, b));
    assert_eq!(n, 1_272);
}

#[test]
fn every_february_2005_motion_table_encodes_back_to_its_own_bytes() {
    let s = store();
    let (ids, read) = portal(&s, DbType::MTable);
    let n = round_trip(&ids, read, |id, b| motion_table_again(ERA, ERA, id, b));
    assert_eq!(n, 289);
}

/// The two kinds are laid out alike before and after Throne of Destiny: a record of either set,
/// read in its own layout and written in the other, is the same bytes, which the other's reader
/// reads the same.
#[test]
fn an_animation_or_a_motion_table_of_either_set_is_the_same_record_in_the_other() {
    let sets = [
        (store(), ERA, EraId::Eor, (1_272, 289)),
        (
            dereth_dat::testing::open_store_or_fail(),
            EraId::Eor,
            ERA,
            (2_066, 436),
        ),
    ];
    for (s, from, to, counts) in sets {
        let (ids, read) = portal(&s, DbType::Anim);
        let animations = round_trip(&ids, read, |id, b| {
            let out = animation_again(from, to, id, b);
            assert_eq!(
                Animation::decode_payload_for(to, id, &out).unwrap(),
                Animation::decode_payload_for(from, id, b).unwrap()
            );
            out
        });
        let (ids, read) = portal(&s, DbType::MTable);
        let tables = round_trip(&ids, read, |id, b| {
            let out = motion_table_again(from, to, id, b);
            assert_eq!(
                MotionTable::decode_payload_for(to, id, &out).unwrap(),
                MotionTable::decode_payload_for(from, id, b).unwrap()
            );
            out
        });
        assert_eq!((animations, tables), counts);
    }
}

/// The numbers of some sounds moved in July 2012 (`EffectNumbering`), so a record that names one of
/// those means another sound among the files of another day. No animation does: each means the same
/// in either set.
#[test]
fn no_animation_names_a_sound_whose_number_moved() {
    let (earlier, later) = (EffectNumbering::EARLIER, EffectNumbering::LATER);
    let moved = |n: u32| earlier.sound_in_files(n) != later.sound_in_files(n);
    let lowest = (0..0x100).find(|n| moved(*n)).unwrap();
    for (s, named) in [
        (store(), 1_722),
        (dereth_dat::testing::open_store_or_fail(), 3_228),
    ] {
        let mut sounds = Vec::new();
        for id in s.ids_of(DbType::Anim) {
            let b = s.read_typed(DbType::Anim, id).unwrap();
            let animation = Animation::decode_payload(id, &b).unwrap();
            let hooks = animation.part_frames.iter().flat_map(|f| &f.hooks);
            sounds.extend(hooks.filter_map(|h| match h.data {
                HookData::SoundTable { sound_type } => Some(sound_type),
                _ => None,
            }));
        }
        assert_eq!(sounds.len(), named);
        let highest = sounds.into_iter().max().unwrap();
        assert!(highest < lowest, "{highest:#X} is not below {lowest:#X}");
    }
}

/// Every older or newer portal file that is held writes back too, each in the era its container is
/// of; the October 1999 ones are Launch's.
#[test]
fn every_held_captures_animations_and_motion_tables_encode_back_to_their_own_bytes() {
    let mut launch = 0;
    for (capture, name, path) in dereth_dat::testing::dat_captures_or_fail() {
        if name != "portal.dat" && name != "client_portal.dat" {
            continue;
        }
        let file = DatFile::open(&path).unwrap();
        let era = match file.era() {
            ContainerEra::Classic if capture.starts_with("1999") => EraId::Launch,
            ContainerEra::Classic => ERA,
            ContainerEra::Modern => EraId::Eor,
        };
        let of = |first: u32| -> Vec<DataId> {
            file.iter_ids()
                .filter(|id| id.raw() >> 24 == first)
                .collect()
        };
        let read = |id| file.read(id).unwrap();
        let animations = round_trip(&of(0x03), read, |id, b| animation_again(era, era, id, b));
        let tables = round_trip(&of(0x09), read, |id, b| motion_table_again(era, era, id, b));
        assert!(animations > 0 && tables > 0, "{capture}");
        println!("{capture}: {animations} animations, {tables} motion tables");
        launch += usize::from(era == EraId::Launch);
    }
    assert!(launch > 0, "an October 1999 file is held");
}

/// Sounds and effects have had one layout in every month. A script table lists its effects in no
/// order that means anything, so it writes back to the same rows and not to the same bytes.
#[test]
fn every_held_captures_sounds_and_effects_encode_back_to_their_own_bytes() {
    fn of<T: Decode>(era: ContainerEra, id: DataId, b: &[u8]) -> T {
        T::decode_payload_in(era, id, b).unwrap()
    }
    let mut files = 0;
    for (capture, name, path) in dereth_dat::testing::dat_captures_or_fail() {
        if name != "portal.dat" && name != "client_portal.dat" {
            continue;
        }
        let file = DatFile::open(&path).unwrap();
        let era = file.era();
        let ids = |first: u32| -> Vec<DataId> {
            let all = file.iter_ids();
            all.filter(|id| id.raw() >> 24 == first).collect()
        };
        let read = |id| file.read(id).unwrap();
        let counts = [
            round_trip(&ids(0x0A), read, |id, b| {
                let wave: Wave = of(era, id, b);
                wave.encode(wave.payload(b).unwrap())
            }),
            round_trip(&ids(0x20), read, |id, b| {
                of::<SoundTable>(era, id, b).encode()
            }),
            round_trip(&ids(0x32), read, |id, b| {
                of::<ParticleEmitterInfo>(era, id, b).encode()
            }),
            round_trip(&ids(0x33), read, |id, b| {
                of::<PhysicsScript>(era, id, b).encode()
            }),
        ];
        let tables = ids(0x34);
        for id in &tables {
            let bytes = read(*id);
            let table: PhysicsScriptTable = of(era, *id, &bytes);
            let again = table.encode();
            assert_eq!(again.len(), bytes.len(), "{capture} {id:?}");
            assert_eq!(
                of::<PhysicsScriptTable>(era, *id, &again),
                table,
                "{capture} {id:?}"
            );
        }
        assert!(
            counts.iter().all(|n| *n > 0) && !tables.is_empty(),
            "{capture}"
        );
        println!("{capture}: {counts:?}, {} script tables", tables.len());
        files += 1;
    }
    assert!(files > 0);
}

#[test]
fn every_february_2005_landblock_encodes_back_to_its_own_bytes() {
    let s = store();
    let ids = cell_ids(&s, DbType::LandBlock);
    let n = round_trip(
        &ids,
        |id| s.read_cell(id).unwrap(),
        |id, b| {
            CellLandblock::decode_payload_for(ERA, id, b)
                .unwrap()
                .encode_for(ERA)
                .unwrap()
        },
    );
    assert_eq!(n, 65_025, "every landblock of the world");
}

#[test]
fn every_february_2005_landblock_info_encodes_back_to_its_own_bytes() {
    let s = store();
    let ids = cell_ids(&s, DbType::Lbi);
    let n = round_trip(
        &ids,
        |id| s.read_cell(id).unwrap(),
        |id, b| {
            LandblockInfo::decode_payload_for(ERA, id, b)
                .unwrap()
                .encode_for(ERA)
                .unwrap()
        },
    );
    assert_eq!(n, 4_288, "every landblock that has statics or buildings");
}

#[test]
fn every_february_2005_indoor_cell_encodes_back_to_its_own_bytes() {
    let s = store();
    let ids = cell_ids(&s, DbType::Cell);
    let n = round_trip(
        &ids,
        |id| s.read_cell(id).unwrap(),
        |id, b| {
            EnvCell::decode_payload_for(ERA, id, b)
                .unwrap()
                .encode_for(ERA)
                .unwrap()
        },
    );
    assert_eq!(n, 455_641, "every cell of every building and dungeon");
}

#[test]
fn every_february_2005_surface_encodes_back_to_its_own_bytes() {
    let s = store();
    let (ids, read) = portal(&s, DbType::Surface);
    let n = round_trip(&ids, read, |id, b| {
        Surface::decode_payload_for(ERA, id, b)
            .unwrap()
            .encode_for(ERA, id)
            .unwrap()
    });
    assert_eq!(n, 4_334);
}

/// An image texture of these files holds its own pixels: it reads as the picture it is and is
/// written back from that picture.
#[test]
fn every_february_2005_image_texture_encodes_back_to_its_own_bytes() {
    let s = store();
    let (ids, read) = portal(&s, DbType::SurfaceTexture);
    let n = round_trip(&ids, read, |id, b| {
        let rs = RenderSurface::from_classic_texture(id, b).unwrap();
        rs.encode_texture_for(ERA, rs.payload(b).unwrap()).unwrap()
    });
    assert_eq!(n, 5_118);
}

#[test]
fn every_february_2005_image_encodes_back_to_its_own_bytes() {
    let s = store();
    let (ids, read) = portal(&s, DbType::RenderSurface);
    let n = round_trip(&ids, read, |id, b| {
        let rs = RenderSurface::decode_payload_for(ERA, id, b).unwrap();
        rs.encode_for(ERA, rs.payload(b).unwrap()).unwrap()
    });
    assert_eq!(n, 9_930);
}

#[test]
fn every_february_2005_model_encodes_back_to_its_own_bytes() {
    let s = store();
    let (ids, read) = portal(&s, DbType::GfxObj);
    let n = round_trip(&ids, read, |id, b| {
        GfxObj::decode_payload_for(ERA, id, b)
            .unwrap()
            .encode_for(ERA)
            .unwrap()
    });
    assert_eq!(n, 10_065, "every model");
}

#[test]
fn every_february_2005_setup_encodes_back_to_its_own_bytes() {
    let s = store();
    let (ids, read) = portal(&s, DbType::Setup);
    let n = round_trip(&ids, read, |id, b| {
        Setup::decode_payload_for(ERA, id, b)
            .unwrap()
            .encode_for(ERA)
            .unwrap()
    });
    assert_eq!(n, 3_622, "every setup");
}

#[test]
fn every_february_2005_environment_encodes_back_to_its_own_bytes() {
    let s = store();
    let (ids, read) = portal(&s, DbType::Environment);
    let n = round_trip(&ids, read, |id, b| {
        Environment::decode_payload_for(ERA, id, b)
            .unwrap()
            .encode_for(ERA)
            .unwrap()
    });
    assert_eq!(n, 686, "every environment");
}

#[test]
fn every_february_2005_detail_record_encodes_back_to_its_own_bytes() {
    let s = store();
    let (ids, read) = portal(&s, DbType::DegradeInfo);
    let n = round_trip(&ids, read, |id, b| {
        GfxObjDegradeInfo::decode_payload_for(ERA, id, b)
            .unwrap()
            .encode_for(ERA)
            .unwrap()
    });
    assert_eq!(n, 3_134, "every detail record");
}

/// A model, a cell and an environment of the later files written for the older ones read back in
/// the older layout as the same values; a surface carries its id there, and a later image texture
/// (which names its images) and a picture in a later format are refused rather than written as
/// something else.
#[test]
fn later_records_written_for_february_2005_read_back_in_its_layout() {
    let later = dereth_dat::testing::open_store_or_fail();
    let read = |kind, id: u32| later.read_typed(kind, DataId(id)).unwrap();
    let eor = EraId::Eor;

    let id = DataId(0x0100_0A2B);
    let g = GfxObj::decode_payload_for(eor, id, &read(DbType::GfxObj, id.raw())).unwrap();
    let mut older = g.clone();
    older.did_degrade = None;
    let back = GfxObj::decode_payload_for(ERA, id, &older.encode_for(ERA).unwrap()).unwrap();
    assert_eq!(back.polygons, g.polygons);
    assert_eq!(back.vertex_array, g.vertex_array);
    assert_eq!(back.drawing_bsp, g.drawing_bsp);
    assert_eq!(
        back.did_degrade,
        Some(DataId(0x1100_0A2B)),
        "found by its id"
    );
    let mut elsewhere = g;
    elsewhere.did_degrade = Some(DataId(0x1100_0001));
    assert!(
        elsewhere.encode_for(ERA).is_err(),
        "a detail record the older files cannot reach"
    );

    let cell = DataId(0xA9B4_0100);
    let c = EnvCell::decode_payload_for(eor, cell, &later.read_cell(cell).unwrap()).unwrap();
    let bytes = c.encode_for(ERA).unwrap();
    assert_eq!(&bytes[..4], &c.flags.to_le_bytes(), "the flags come first");
    assert_eq!(EnvCell::decode_payload_for(ERA, cell, &bytes).unwrap(), c);

    let env = DataId(0x0D00_0170);
    let e =
        Environment::decode_payload_for(eor, env, &read(DbType::Environment, env.raw())).unwrap();
    let bytes = e.encode_for(ERA).unwrap();
    assert!(bytes.len() > e.encode().len(), "the older layout pads");
    assert_eq!(
        Environment::decode_payload_for(ERA, env, &bytes).unwrap(),
        e
    );

    let surface = DataId(0x0800_0001);
    let s =
        Surface::decode_payload_for(eor, surface, &read(DbType::Surface, surface.raw())).unwrap();
    let bytes = s.encode_for(ERA, surface).unwrap();
    assert_eq!(&bytes[..4], &surface.raw().to_le_bytes());
    assert_eq!(
        Surface::decode_payload_for(ERA, surface, &bytes).unwrap(),
        s
    );

    let texture = later.ids_of(DbType::SurfaceTexture)[0];
    let t = dereth_assets::SurfaceTexture::decode_payload_for(
        eor,
        texture,
        &read(DbType::SurfaceTexture, texture.raw()),
    )
    .unwrap();
    assert!(t.encode_for(ERA).is_err(), "it names images");
    let picture = later.ids_of(DbType::RenderSurface)[0];
    let bytes = read(DbType::RenderSurface, picture.raw());
    let rs = RenderSurface::decode_payload_for(eor, picture, &bytes).unwrap();
    assert!(rs.encode_for(ERA, rs.payload(&bytes).unwrap()).is_err());
}

/// One portal-file record of the February 2005 files, read in their layout and encoded back in it.
fn portal_record_round_trips(id: u32, encode: impl Fn(DataId, &[u8]) -> Vec<u8>) {
    let s = store();
    let id = DataId(id);
    let bytes = s.read_portal(id).unwrap();
    let got = encode(id, &bytes);
    let first = got.iter().zip(&bytes).position(|(a, b)| a != b);
    assert!(
        got == bytes,
        "{id:?} encodes to other bytes: {} against {}, first difference at {first:?}",
        got.len(),
        bytes.len(),
    );
}

#[test]
fn the_february_2005_skill_table_encodes_back_to_its_own_bytes() {
    portal_record_round_trips(0x0E00_0004, |id, b| {
        dereth_assets::tables::SkillTable::decode_payload_for(ERA, id, b)
            .unwrap()
            .encode_for(ERA)
            .unwrap()
    });
}

#[test]
fn the_february_2005_experience_table_encodes_back_to_its_own_bytes() {
    portal_record_round_trips(0x0E00_0018, |id, b| {
        dereth_assets::tables::XpTable::decode_payload_for(ERA, id, b)
            .unwrap()
            .encode_for(ERA)
            .unwrap()
    });
}

#[test]
fn the_february_2005_spell_table_encodes_back_to_its_own_bytes() {
    portal_record_round_trips(0x0E00_000E, |id, b| {
        dereth_assets::tables::SpellTable::decode_payload_for(ERA, id, b)
            .unwrap()
            .encode_for(ERA)
            .unwrap()
    });
}

/// A range counts the colors of a palette of 256 here, and reads as a range of one of 2,048.
#[test]
fn every_february_2005_clothing_table_encodes_back_to_the_same_table() {
    let s = store();
    let (ids, read) = portal(&s, DbType::Clothing);
    assert!(!ids.is_empty());
    for id in ids {
        let bytes = read(id);
        let table = ClothingTable::decode_payload_for(ERA, id, &bytes).unwrap();
        let out = table.encode_for(ERA).unwrap();
        assert_eq!(out.len(), bytes.len(), "{id:?}");
        let again = ClothingTable::decode_payload_for(ERA, id, &out).unwrap();
        assert_eq!(again, table);
    }
}
