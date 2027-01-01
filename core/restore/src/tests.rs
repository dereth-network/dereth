//! Behaviour: none (checks formats, geometry, numeric contracts or repository tools)
//! A month put together from small files the tests write: whole and partial captures over a base
//! in the layout before Throne of Destiny, a later capture's added records, and later files dated
//! by their entries' iterations; then written as an overlay and read back through it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_dat::container::CELL_DATFILE;
use dereth_dat::overlay::Layer;
use dereth_dat::testing::{classic_container, ScratchDir};
use dereth_dat::write::DatWriter;
use dereth_dat::{DatError, DatFile};
use dereth_primitives::DataId;

use super::{Capture, Composer, Step};

/// A cell file in the layout before Throne of Destiny holding `records`, at `name` in `dir`.
fn classic(dir: &Path, name: &str, records: &[(u32, &[u8])]) -> DatFile {
    let records: Vec<(u32, Vec<u8>)> = records.iter().map(|(id, b)| (*id, b.to_vec())).collect();
    let path = dir.join(name);
    std::fs::write(&path, classic_container(0x100, 1, &records)).expect("written");
    DatFile::open(&path).expect("it opens")
}

/// A later cell file holding `records`, each `(id, bytes, entry iteration)`, at `name` in `dir`.
fn later(dir: &Path, name: &str, records: &[(u32, &[u8], u32)]) -> DatFile {
    let path = dir.join(name);
    let mut w = DatWriter::create(&path, 0x100, CELL_DATFILE, 0, 0x400 + 0x100 * 64).expect("made");
    for (id, bytes, iteration) in records {
        w.save(DataId(*id), bytes, 1, *iteration, 1).expect("saved");
    }
    drop(w);
    DatFile::open(&path).expect("it opens")
}

/// The month written as an overlay over `base`, laid over it.
fn laid(month: &Composer<'_>, base: &DatFile, dir: &Path) -> DatFile {
    let path = dir.join("overlay_cell.dat");
    month
        .write(&path, "cell.dat", "a month")
        .expect("the overlay is written");
    let layer = Layer::over(
        base,
        DatFile::open(&path).expect("it opens"),
        Some("a month"),
    )
    .expect("it lies over its base");
    base.layered(Arc::new(layer))
}

fn read(file: &DatFile, id: u32) -> Option<Vec<u8>> {
    match file.read(DataId(id)) {
        Ok(b) => Some(b),
        Err(DatError::NotFound(_)) => None,
        Err(e) => panic!("{id:08X}: {e}"),
    }
}

/// A land record (`LLLLFFFF`): its id, its flag for an info, and the rest of its 252 bytes.
fn land(id: u32, info: bool) -> Vec<u8> {
    let mut b = vec![0u8; 252];
    b[0..4].copy_from_slice(&id.to_le_bytes());
    b[4..8].copy_from_slice(&u32::from(info).to_le_bytes());
    b
}

/// A landblock info (`LLLLFFFE`) with `objects` statics at the origin and no buildings.
fn info(id: u32, objects: u32) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&id.to_le_bytes());
    b.extend_from_slice(&2u32.to_le_bytes());
    b.extend_from_slice(&objects.to_le_bytes());
    for k in 0..objects {
        b.extend_from_slice(&(0x0100_0000 + k).to_le_bytes());
        b.extend_from_slice(&[0u8; 12]);
        b.extend_from_slice(&1f32.to_le_bytes());
        b.extend_from_slice(&[0u8; 12]);
    }
    b.extend_from_slice(&0u32.to_le_bytes());
    b
}

#[test]
fn a_whole_capture_then_partials_make_the_month_and_a_stale_copy_is_skipped() {
    let scratch = ScratchDir::new("restore-whole").expect("scratch");
    let d = scratch.path();
    let base = classic(d, "base", &[(1, b"a-base"), (2, b"b-base"), (3, b"c-base")]);
    let whole = classic(d, "whole", &[(1, b"a-one"), (2, b"b-base")]);
    let newer = classic(d, "newer", &[(1, b"a-two")]);
    // A partial holding the version the month already moved past: a stale copy.
    let stale = classic(d, "stale", &[(1, b"a-one"), (4, b"d-new")]);
    let mut month = Composer::new(&base, true);
    assert_eq!(
        month.whole(&whole, true).expect("whole"),
        Step {
            taken: 2,
            removed: 1,
            ..Step::default()
        }
    );
    assert_eq!(month.partial(&newer).expect("partial").taken, 1);
    assert_eq!(
        month.partial(&stale).expect("partial"),
        Step {
            taken: 1,
            stale: 1,
            ..Step::default()
        }
    );
    let diff = month.diff().expect("the diff");
    assert_eq!(
        (diff.added, diff.changed, diff.removed),
        (vec![4], vec![1], vec![3])
    );
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, 1).as_deref(), Some(&b"a-two"[..]));
    assert_eq!(read(&files, 2).as_deref(), Some(&b"b-base"[..]));
    assert_eq!(read(&files, 3), None, "gone that month");
    assert_eq!(read(&files, 4).as_deref(), Some(&b"d-new"[..]));
}

#[test]
fn a_whole_capture_that_keeps_what_it_lacks_leaves_it_as_it_was() {
    let scratch = ScratchDir::new("restore-keeps").expect("scratch");
    let d = scratch.path();
    let base = classic(d, "base", &[(1, b"a-base"), (2, b"b-base")]);
    let whole = classic(d, "whole", &[(1, b"a-one")]);
    let mut month = Composer::new(&base, false);
    assert_eq!(month.whole(&whole, false).expect("whole").removed, 0);
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, 1).as_deref(), Some(&b"a-one"[..]));
    assert_eq!(read(&files, 2).as_deref(), Some(&b"b-base"[..]));
}

#[test]
fn a_later_captures_added_records_come_but_an_info_with_statics_waits() {
    let scratch = ScratchDir::new("restore-adds").expect("scratch");
    let d = scratch.path();
    let (a, b) = (0x0101_0000, 0x0202_0000);
    // The base is later still: it holds both blocks' infos and the dungeon's room.
    let base = classic(
        d,
        "base",
        &[
            (a | 0xFFFF, &land(a | 0xFFFF, true)),
            (a | 0xFFFE, &info(a | 0xFFFE, 0)),
            (a | 0x0100, b"room-base"),
            (b | 0xFFFF, &land(b | 0xFFFF, true)),
            (b | 0xFFFE, &info(b | 0xFFFE, 2)),
        ],
    );
    // The month's own capture: two blocks of bare land.
    let earlier = classic(
        d,
        "earlier",
        &[
            (a | 0xFFFF, &land(a | 0xFFFF, false)),
            (b | 0xFFFF, &land(b | 0xFFFF, false)),
        ],
    );
    // The next capture: a dungeon under block a, and statics on block b.
    let next = classic(
        d,
        "next",
        &[
            (a | 0xFFFF, &land(a | 0xFFFF, true)),
            (a | 0xFFFE, &info(a | 0xFFFE, 0)),
            (a | 0x0100, b"room-next"),
            (b | 0xFFFF, &land(b | 0xFFFF, true)),
            (b | 0xFFFE, &info(b | 0xFFFE, 2)),
        ],
    );
    let mut month = Composer::new(&base, true);
    month.whole(&earlier, true).expect("whole");
    assert_eq!(
        month.adds(&next).expect("adds"),
        Step {
            taken: 2,
            withheld: 1,
            flagged: 1,
            ..Step::default()
        }
    );
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, a | 0x0100).as_deref(), Some(&b"room-next"[..]));
    assert_eq!(read(&files, a | 0xFFFE), Some(info(a | 0xFFFE, 0)));
    // Block a's land now says it has an info, so its dungeon is read; block b's statics wait, and
    // its land says it has none.
    assert_eq!(read(&files, a | 0xFFFF), Some(land(a | 0xFFFF, true)));
    assert_eq!(read(&files, b | 0xFFFE), None);
    assert_eq!(read(&files, b | 0xFFFF), Some(land(b | 0xFFFF, false)));
}

#[test]
fn up_to_an_iteration_takes_each_records_newest_version_no_later_and_drops_later_ones() {
    let scratch = ScratchDir::new("restore-upto").expect("scratch");
    let d = scratch.path();
    let base = later(
        d,
        "base",
        &[(1, b"a-ten", 10), (2, b"b-two", 2), (3, b"c-nine", 9)],
    );
    let x = later(d, "x", &[(1, b"a-five", 5), (4, b"d-three", 3)]);
    // Another copy of iteration 5, later in the list: it wins the tie.
    let y = later(d, "y", &[(1, b"a-five-y", 5), (4, b"d-seven", 7)]);
    let mut month = Composer::new(&base, true);
    let step = month.up_to(&[&x as &dyn Capture, &y], 6).expect("up to");
    assert_eq!((step.taken, step.removed), (2, 1));
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, 1).as_deref(), Some(&b"a-five-y"[..]));
    assert_eq!(read(&files, 2).as_deref(), Some(&b"b-two"[..]));
    assert_eq!(read(&files, 3), None, "no version that early");
    assert_eq!(read(&files, 4).as_deref(), Some(&b"d-three"[..]));
}

#[test]
fn base_records_come_as_the_base_has_them_after_an_iteration_dropped_them() {
    use super::recipe::{build, Recipe};

    const ELSEWHERE: u32 = 0x7300_0100;
    let scratch = ScratchDir::new("restore-base-records").expect("scratch");
    let d = scratch.path();
    let (flagged, own) = (land(LAND, true), info(INFO, 1));
    let base = later(
        d,
        "base",
        &[
            (LAND, &flagged, 4),
            (INFO, &own, 9),
            (ELSEWHERE, b"late", 9),
        ],
    );
    // An older version of the info in a capture gives way to the base's too.
    let _ = later(d, "older", &[(INFO, &info(INFO, 0), 3)]);
    let make = |ids: &[u32], folder: &str| {
        let recipe = Recipe::from_json(&serde_json::json!({
            "cell": {"base": 9, "steps": [
                {"up_to": 5, "held": ["older"]},
                {"base_records": ids}
            ]}
        }))
        .expect("recipe");
        assert_eq!(recipe.captures().into_iter().collect::<Vec<_>>(), ["older"]);
        build(
            &recipe,
            &|_, _| Some(d.join("base")),
            &|k| Some(d.join(k)),
            &d.join(folder),
            "month",
        )
    };
    make(&[INFO], "ok").expect("restored");
    let file = DatFile::open(&d.join("ok/overlay_cell.dat")).expect("overlay");
    let layer = Layer::over(&base, file, Some("month")).expect("layer");
    let month = base.layered(Arc::new(layer));
    assert_eq!(read(&month, INFO), Some(own));
    assert_eq!(read(&month, LAND), Some(flagged));
    assert_eq!(
        read(&month, ELSEWHERE),
        None,
        "only the named record comes back"
    );

    let lacks = make(&[INFO, ELSEWHERE + 1], "lacks")
        .unwrap_err()
        .to_string();
    assert!(
        lacks.contains("not in the file it is taken from"),
        "{lacks}"
    );
    for step in [
        serde_json::json!({"base_records": []}),
        serde_json::json!({"base_records": 1}),
        serde_json::json!({"base_records": [1], "from": "older"}),
    ] {
        let json = serde_json::json!({"cell": {"base": 9, "steps": [step]}});
        assert!(Recipe::from_json(&json).is_err(), "{json}");
    }
}

#[test]
fn a_landblock_replaces_terrain_info_and_rooms_as_a_unit() {
    use super::recipe::Recipe;

    let scratch = ScratchDir::new("restore-blocks").unwrap();
    let d = scratch.path();
    let terrain = 0x7200_FFFF;
    let header = terrain - 1;
    let room = 0x7200_0100;
    let neighbor = 0x7300_0100;
    let base = classic(
        d,
        "base",
        &[(room, b"old"), (room + 2, b"stale"), (neighbor, b"keep")],
    );
    let mut bytes = info(header, 0);
    bytes[4..8].copy_from_slice(&1u32.to_le_bytes());
    let cell: Vec<_> = [0, room, 0, 1, 0, 0, 0, 0x3F80_0000, 0, 0, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let capture = classic(
        d,
        "capture",
        &[
            (room, &cell),
            (header, &bytes),
            (terrain, &land(terrain, true)),
            (neighbor, b"changed"),
        ],
    );
    let mut month = Composer::new(&base, true);
    let extra = classic(d, "more", &[(room + 1, b"extra")]);
    month.records(&extra, &[room + 1]).unwrap();
    // An incomplete second block must not leave the first one half restored.
    assert!(month.landblocks(&capture, &[0x7200, 0x7300]).is_err());
    assert_eq!(month.current(room).unwrap().unwrap(), b"old");
    let step = month.landblocks(&capture, &[0x7200]).unwrap();
    assert_eq!((step.taken, step.removed), (3, 2));
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, room), Some(cell));
    assert_eq!(read(&files, room + 1), None);
    assert_eq!(read(&files, room + 2), None);
    assert_eq!(read(&files, neighbor).unwrap(), b"keep");
    assert_eq!(read(&files, terrain), Some(land(terrain, true)));
    assert_eq!(read(&files, header), Some(bytes));
    let json = serde_json::json!({"cell":{"base":6,"steps":[{"landblocks":[0x7200],"from":"c"}]}});
    assert_eq!(Recipe::from_json(&json).unwrap().captures(), ["c"].into());
}

/// A land with a building, two objects and one room, which has walls and the same two objects, as a
/// file from before Throne of Destiny has them: its info's and its room's bytes. The first object
/// has the building's model.
fn furnished(block: u32, [building, wall, shape]: [u32; 3]) -> [(u32, Vec<u8>); 2] {
    use dereth_assets::world::BuildInfo;
    use dereth_assets::{Decode as _, EnvCell, LandblockInfo};
    let (header, room) = (block << 16 | 0xFFFE, block << 16 | 0x100);
    let mut bytes = info(header, 1);
    bytes[4..8].copy_from_slice(&1u32.to_le_bytes());
    let era = dereth_primitives::ContainerEra::Classic;
    let mut land = LandblockInfo::decode_payload_in(era, DataId(header), &bytes).unwrap();
    let mut other = land.objects[0];
    land.objects[0].id = DataId(building);
    other.id = DataId(0x0200_0BD9);
    land.objects.push(other);
    land.buildings = vec![BuildInfo {
        id: DataId(building),
        frame: land.objects[0].frame,
        num_leaves: 3,
        portals: Vec::new(),
    }];
    let bare: Vec<u8> = [0, room, 0, 1, 0, 0, 0, 0x3F80_0000, 0, 0, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let mut cell = EnvCell::decode_payload_in(era, DataId(room), &bare).unwrap();
    cell.surfaces = vec![DataId(wall), DataId(0x0800_0001), DataId(wall)];
    cell.environment = DataId(shape);
    cell.flags |= 2;
    cell.static_objects = land.objects.clone();
    let old = dereth_primitives::EraId::Infiltration;
    [
        (header, land.encode_for(old).unwrap()),
        (room, cell.encode_for(old).unwrap()),
    ]
}

/// Blocks no capture holds in a state another block's capture shows: their buildings, objects and
/// rooms take the other models, surfaces and shapes, and nothing else of them or of a neighbor changes.
#[test]
fn a_swap_shows_other_models_and_surfaces_in_the_blocks_it_names() {
    let scratch = ScratchDir::new("restore-swaps").unwrap();
    let d = scratch.path();
    let charred = [0x0100_2866, 0x0800_047E, 0x0D00_050C];
    let whole = [0x0100_1777, 0x0800_0623, 0x0D00_0424];
    let [a, b] = [0x905C, 0x8C58].map(|block| furnished(block, charred));
    let records: Vec<(u32, &[u8])> = a.iter().chain(&b).map(|(id, r)| (*id, &r[..])).collect();
    let base = classic(d, "base", &records);
    let mut month = Composer::new(&base, true);
    let swaps: Vec<_> = charred
        .into_iter()
        .zip(whole)
        .map(|(a, b)| [a, b])
        .collect();
    let step = month.swaps(&swaps, &[0x905C]).unwrap();
    assert_eq!(step.taken, 2);
    let files = laid(&month, &base, d);
    for (id, bytes) in furnished(0x905C, whole) {
        assert_eq!(read(&files, id), Some(bytes), "{id:08X}");
    }
    for (id, bytes) in b {
        assert_eq!(read(&files, id), Some(bytes), "{id:08X}");
    }
}

/// A swap that finds nothing to do is a mistake in the recipe, and leaves the month as it was.
#[test]
fn a_swap_that_changes_nothing_fails_and_changes_nothing() {
    let scratch = ScratchDir::new("restore-idle-swaps").unwrap();
    let (charred, whole) = (0x0100_2866, 0x0100_1777);
    let a = furnished(0x905C, [charred, 0x0800_047E, 0x0D00_050C]);
    let b = furnished(0x8C58, [0x0100_0001, 0x0800_047E, 0x0D00_050C]);
    let records: Vec<(u32, &[u8])> = a.iter().chain(&b).map(|(id, r)| (*id, &r[..])).collect();
    let base = classic(scratch.path(), "base", &records);
    let mut month = Composer::new(&base, true);
    for (swaps, blocks) in [
        // The second block has no such building.
        (&[[charred, whole]][..], &[0x905C, 0x8C58][..]),
        // Nothing has the second surface.
        (&[[charred, whole], [0x0800_0002, 0x0800_0003]], &[0x905C]),
        // A block the month lacks.
        (&[[charred, whole]], &[0x905C, 0x1234]),
    ] {
        assert!(month.swaps(swaps, blocks).is_err(), "{blocks:04X?}");
        assert_eq!(month.current(a[0].0).unwrap().unwrap(), a[0].1);
    }
}

#[test]
fn a_recipes_swaps_are_pairs_of_a_kind_and_name_their_blocks() {
    use super::recipe::{Recipe, Step};
    let recipe = |file: &str, step: &serde_json::Value| {
        Recipe::from_json(&serde_json::json!({file: {"base": 6, "steps": [step]}}))
    };
    let good = serde_json::json!({"swaps": [[0x0100_2866, 0x0100_1777]], "blocks": [0x905C]});
    let read = recipe("cell", &good).unwrap();
    assert!(read.captures().is_empty());
    assert_eq!(
        read.files["cell"].steps,
        [Step::Swaps {
            swaps: vec![[0x0100_2866, 0x0100_1777]],
            blocks: vec![0x905C],
        }]
    );
    assert!(recipe("portal", &good).is_err());
    for step in [
        serde_json::json!({"swaps": [], "blocks": [1]}),
        serde_json::json!({"swaps": [[0x0100_0001, 0x0100_0002]], "blocks": []}),
        serde_json::json!({"swaps": [[0x0100_0001, 0x0100_0002]], "blocks": [1, 1]}),
        serde_json::json!({"swaps": [[0x0100_0001, 0x0100_0002]]}),
        serde_json::json!({"swaps": [[0x0100_0001]], "blocks": [1]}),
        serde_json::json!({"swaps": [[0x0100_0001, 0x0100_0001]], "blocks": [1]}),
        serde_json::json!({"swaps": [[0x0100_0001, 0x0800_0002]], "blocks": [1]}),
        serde_json::json!({"swaps": [[0x0100_0001, 0x0100_0002], [0x0100_0001, 0x0100_0003]], "blocks": [1]}),
        serde_json::json!({"swaps": [[0x0100_0001, 0x0100_0002]], "blocks": [1], "from": "a"}),
    ] {
        assert!(recipe("cell", &step).is_err(), "{step}");
    }
}

#[test]
fn a_landblock_requires_every_room_and_an_unambiguous_cell_recipe() {
    use super::recipe::Recipe;
    let scratch = ScratchDir::new("restore-missing-blocks").unwrap();
    let terrain = 0x7200_FFFF;
    let header = terrain - 1;
    let file = classic(
        scratch.path(),
        "base",
        &[(header, &info(header, 0)), (terrain, &land(terrain, true))],
    );
    let mut month = Composer::new(&file, true);
    assert!(matches!(
        month.landblocks(&file, &[0x7200]),
        Err(super::RestoreError::Lacks {
            id: DataId(0x7200_0100)
        })
    ));
    for step in [
        serde_json::json!({"landblocks": [], "from":"a"}),
        serde_json::json!({"landblocks": [1,1], "from":"a"}),
        serde_json::json!({"landblocks": [65536], "from":"a"}),
        serde_json::json!({"landblocks": [1]}),
        serde_json::json!({"landblocks": [1], "from":"a", "records":[1]}),
    ] {
        let json = serde_json::json!({"cell":{"base":6,"steps":[step]}});
        assert!(Recipe::from_json(&json).is_err(), "{json}");
    }
    let portal = serde_json::json!({"portal":{"base":6,"steps":[{"landblocks":[1],"from":"a"}]}});
    assert!(Recipe::from_json(&portal).is_err());
}

/// A records step takes the named records as its capture holds them, whatever their version, and
/// leaves the rest; a record the capture lacks is an error.
#[test]
fn named_records_come_as_their_capture_holds_them_whatever_their_version() {
    let scratch = ScratchDir::new("restore-records").expect("scratch");
    let d = scratch.path();
    let base = later(d, "base", &[(1, b"a-ten", 10), (2, b"b-ten", 10)]);
    // An older capture, a season the month's own files don't hold.
    let winter = later(d, "winter", &[(1, b"a-winter", 4), (2, b"b-winter", 4)]);
    let mut month = Composer::new(&base, true);
    let step = month.records(&winter, &[1]).expect("records");
    assert_eq!(step.taken, 1);
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, 1).as_deref(), Some(&b"a-winter"[..]));
    assert_eq!(read(&files, 2).as_deref(), Some(&b"b-ten"[..]));
    let mut month = Composer::new(&base, true);
    assert!(matches!(
        month.records(&winter, &[3]),
        Err(super::RestoreError::Lacks { .. })
    ));
}

#[test]
fn the_same_base_and_steps_write_the_same_bytes() {
    let scratch = ScratchDir::new("restore-same").expect("scratch");
    let d = scratch.path();
    let base = classic(
        d,
        "base",
        &[(1, b"a-base"), (2, b"b-base"), (0x0101_0005, b"e")],
    );
    let whole = classic(d, "whole", &[(1, b"a-one"), (3, b"c-new")]);
    let write = |at: PathBuf| {
        let mut month = Composer::new(&base, true);
        month.whole(&whole, true).expect("whole");
        month.write(&at, "cell.dat", "a month").expect("written");
        std::fs::read(at).expect("read back")
    };
    let first = write(d.join("one.dat"));
    let second = write(d.join("two.dat"));
    assert_eq!(first, second);
}

/// A classic region with a scene, two textures and two palettes per texture. The first
/// terrain and the road share a color in summer. Only the first should change.
fn region(scene: u32, first: u32, second: u32, road: u32) -> Vec<u8> {
    let mut words = vec![0x1300_0000, 1, 1, 0];
    words.extend([0; 8 + 256]); // land dimensions and height table
    words.extend([0; 9]); // empty calendar
    words.extend([2, 1, 0, 1, scene, 0]); // scene list and no terrain names
    words.extend([1, 2]); // two palette-shift textures
    for (texture, palette) in [(0x0500_0001, first), (0x0500_0002, second)] {
        words.extend([texture, 0, 0, 2, 0, palette, 26, road]);
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// The region for 3D hardware beside [`region`]: three terrain types, each a texture and what
/// goes with it.
fn hardware_region(scene: u32, textures: [(u32, u32); 3]) -> Vec<u8> {
    let mut words = vec![0x130F_0000, 1, 1, 0];
    words.extend([0; 8 + 256]);
    words.extend([0; 9]);
    words.extend([2, 1, 0, 1, scene, 0]);
    words.extend([0, 512, 0, 0, 0, 3]); // texture merging, with no corner, side or road maps
    for (terrain, texture) in textures {
        words.extend([
            terrain,
            texture,
            1,
            100,
            90,
            90,
            70,
            150,
            90,
            scene,
            0x0500_0009,
        ]);
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// A modern spell table with empty names and descriptions and a single spell set.
/// The rows are (spell id, icon). Distinct set keys tell the two captures apart.
fn spells(rows: &[(u32, u32)], set: u32) -> Vec<u8> {
    let mut words = vec![
        0x0E00_000E,
        0x0020_0000 | u32::try_from(rows.len()).unwrap(),
    ];
    for &(id, icon) in rows {
        words.extend([id, 0, 0, 3, icon, 0, 0, 0, 0, 0, 0, 0, 1, 0, 8, id]);
        words.extend([0; 17]);
    }
    words.extend([0x0300_0001, set, 1, 2, 1, rows[0].0]);
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

#[test]
fn an_earlier_month_can_restore_a_missing_spell_alone_from_a_later_table() {
    use super::recipe::{build, Recipe};

    let scratch = ScratchDir::new("restore-spells").unwrap();
    let d = scratch.path();
    let table = 0x0E00_000E;
    let icon = 0x0600_0030;
    let base = later(d, "base", &[(table, &spells(&[(1, 0)], 40), 6)]);
    let _first = later(
        d,
        "start",
        &[
            (table, &spells(&[(2, 0), (6, 0)], 50), 3),
            (icon, b"icon", 2),
        ],
    );
    let _next = later(
        d,
        "next",
        &[
            (
                table,
                &spells(&[(2, icon), (3, icon + 1), (4, icon), (5, 0)], 60),
                4,
            ),
            (icon + 1, b"future", 4),
        ],
    );
    let make = |ids: &[u32], folder: &str| {
        let recipe = Recipe::from_json(&serde_json::json!({
            "portal": {"base": 6, "steps": [
                {"whole": "start", "removes": true},
                {"add_spells": ids, "from": "next"}
            ]}
        }))
        .expect("spell step");
        assert_eq!(
            recipe.captures().into_iter().collect::<Vec<_>>(),
            ["next", "start"]
        );
        build(
            &recipe,
            &|_, _| Some(d.join("base")),
            &|k| Some(d.join(k)),
            &d.join(folder),
            "month",
        )
    };
    make(&[4], "ok").expect("restored");
    let file = DatFile::open(&d.join("ok/overlay_portal.dat")).unwrap();
    let layer = Layer::over(&base, file, Some("month")).unwrap();
    let month = base.layered(Arc::new(layer));
    assert_eq!(
        read(&month, table),
        Some(spells(&[(2, 0), (4, icon), (6, 0)], 50))
    );
    assert_eq!(read(&month, icon + 1), None);
    assert!(make(&[2], "existing").is_err());
    assert!(make(&[3], "future-icon").is_err());
    assert!(make(&[4, 70], "unknown").is_err());
}

/// A JPEG of 24 by 16 pixels, in three upright bars of eight: red, green and blue.
const BARS: &str =
    "ffd8ffe000104a46494600010100000100010000ffdb0043000d090a0b0a080d0b0a0b0e0e0d0f132015\
    13121213271c1e17202e2931302e292d2c333a4a3e333646372c2d405741464c4e525352323e5a615a50\
    604a51524fffdb0043010e0e0e131113261515264f352d354f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f\
    4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4fffc000110800100018\
    03011100021101031101ffc4001500010100000000000000000000000000000506ffc400141001000000\
    00000000000000000000000000ffc40017010003010000000000000000000000000004060705ffc40014\
    110100000000000000000000000000000000ffda000c03010002110311003f001801b8e804ad20a637c9\
    108ea74025690531beffd9";

fn bars() -> Vec<u8> {
    (0..BARS.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&BARS[i..i + 2], 16).expect("hex"))
        .collect()
}

/// A recipe's image step, made by a file that is whole, cut, missing, another or no picture.
#[test]
fn a_picture_comes_from_its_own_file_or_the_month_shows_the_one_named_instead() {
    use super::recipe::{build, Recipe};
    use std::fmt::Write as _;

    let scratch = ScratchDir::new("restore-image").expect("scratch");
    let d = scratch.path();
    let (own, logo) = (0x0600_0020_u32, 0x0600_0010_u32);
    let words = |w: &[u32]| -> Vec<u8> { w.iter().flat_map(|w| w.to_le_bytes()).collect() };
    let mut held = words(&[logo, 6, 1, 1, 20, 3]);
    held.extend(*b"rgb");
    let base = later(
        d,
        "portal",
        &[(own, b"another month's", 1), (logo, &held, 1)],
    );
    let _month = later(d, "month", &[(logo, &held, 1)]);
    let sha256 = |bytes: &[u8]| {
        dereth_dat::overlay::record_hash(bytes)
            .iter()
            .fold(String::new(), |mut s, b| {
                let _ = write!(s, "{b:02x}");
                s
            })
    };
    let make = |file: Option<&[u8]>, named: &str, cut: Option<[u32; 4]>, or: u32, at: &str| {
        let mut step = serde_json::json!({
            "image": own, "url": "https://a.example/bars.jpg", "sha256": named, "or": or
        });
        if let Some(cut) = cut {
            step["cut"] = serde_json::json!(cut);
        }
        let recipe = Recipe::from_json(&serde_json::json!({
            "portal": {"base": 1, "steps": [{"partial": "month"}, step]}
        }))
        .expect("image step");
        assert_eq!(recipe.images().count(), 1);
        assert_eq!(recipe.captures().into_iter().collect::<Vec<_>>(), ["month"]);
        let path = d.join(format!("{at}.jpg"));
        if let Some(bytes) = file {
            std::fs::write(&path, bytes).expect("written");
        }
        let find = |id: &str| match id {
            "month" => Some(d.join("month")),
            _ => path.is_file().then(|| path.clone()),
        };
        let fills = build(&recipe, &|n, _| Some(d.join(n)), &find, &d.join(at), "m")
            .map_err(|e| e.to_string())?;
        let overlay = DatFile::open(&d.join(at).join("overlay_portal.dat")).expect("overlay");
        let layer = Layer::over(&base, overlay, Some("m")).expect("lies over its base");
        let picture = read(&base.layered(Arc::new(layer)), own).expect("a picture");
        Ok::<_, String>((picture, fills["portal"].lines("portal")))
    };
    let file = bars();
    let named = sha256(&file);

    // The whole file is the picture as it is, its size its own to say.
    let (picture, said) = make(Some(&file), &named, None, logo, "whole").expect("built");
    let size = u32::try_from(file.len()).expect("small");
    assert_eq!(picture[..24], words(&[own, 6, 0, 0, 0x1F4, size]));
    assert_eq!(picture[24..], file);
    assert!(said.is_empty(), "{said:?}");

    // A part of it is plain pixels, blue first: here the green bar and the blue.
    let cut = Some([8, 4, 16, 8]);
    let (picture, _) = make(Some(&file), &named, cut, logo, "cut").expect("built");
    assert_eq!(picture[..24], words(&[own, 6, 16, 8, 20, 16 * 8 * 3]));
    assert_eq!(picture.len(), 24 + 16 * 8 * 3);
    for row in picture[24..].chunks(16 * 3) {
        let [b, g, r] = [row[4 * 3], row[4 * 3 + 1], row[4 * 3 + 2]];
        assert!(g > 150 && b < 90 && r < 90, "green: {b} {g} {r}");
        let [b, g, r] = [row[12 * 3], row[12 * 3 + 1], row[12 * 3 + 2]];
        assert!(b > 150 && g < 90 && r < 90, "blue: {b} {g} {r}");
    }

    // Anything else is the picture named instead, under this one's id, and a line says why.
    let mut instead = held.clone();
    instead[..4].copy_from_slice(&own.to_le_bytes());
    let text = b"<html>no picture here</html>".to_vec();
    let mut huge = file.clone();
    // The header's height and width.
    huge[163..167].copy_from_slice(&[0x3F, 0xFF, 0x3F, 0xFF]);
    let past = Some([16, 0, 16, 8]);
    for (bytes, named, cut, at, why) in [
        (None, named.clone(), None, "missing", "isn't to hand"),
        // Its SHA-256 is looked at first: this one would not read as a picture either.
        (
            Some(&text),
            named.clone(),
            None,
            "another",
            "another SHA-256",
        ),
        (Some(&text), sha256(&text), None, "text", "no picture"),
        (Some(&huge), sha256(&huge), None, "huge", "no picture"),
        (
            Some(&file),
            named.clone(),
            past,
            "past",
            "without the part named",
        ),
    ] {
        let bytes = bytes.map(Vec::as_slice);
        let (picture, said) = make(bytes, &named, cut, logo, at).expect(at);
        assert_eq!(picture, instead, "{at}");
        assert_eq!(said.len(), 1, "{at}: {said:?}");
        assert!(
            said[0].contains(why) && said[0].contains("https://a.example"),
            "{said:?}"
        );
    }
    // The one named instead is always looked for, so a wrong recipe is found with the file too.
    let e = make(Some(&file), &named, None, 0x0600_0099, "nothing").expect_err("no such picture");
    assert!(e.contains("06000099"), "{e}");
    for (key, value) in [
        ("url", serde_json::json!("http://a.example/bars.jpg")),
        ("sha256", serde_json::json!("../../elsewhere")),
        ("cut", serde_json::json!([1, 2, 3])),
        ("from", serde_json::json!("month")),
    ] {
        let mut step = serde_json::json!({
            "image": own, "url": "https://a.example/bars.jpg", "sha256": named, "or": logo
        });
        step[key] = value;
        let recipe = serde_json::json!({"portal": {"base": 1, "steps": [step]}});
        assert!(Recipe::from_json(&recipe).is_err(), "{key}");
    }
}

#[test]
fn a_months_layout_shows_the_picture_its_recipe_names_and_the_portal_holds() {
    use super::recipe::{build, Recipe};

    let scratch = ScratchDir::new("restore-layout").expect("scratch");
    let d = scratch.path();
    let (layout, twice) = (0x2100_0001, 0x2100_0004);
    let (old, own, gone) = (0x0600_0010_u32, 0x0600_0020_u32, 0x0600_0030_u32);
    // The picture's id begins at an odd byte, as a layout's fields may.
    let naming = |ids: &[u32]| {
        let mut out = vec![7];
        for id in ids {
            out.extend(id.to_le_bytes());
            out.push(9);
        }
        out
    };
    let records = [
        (layout, &naming(&[old, gone])[..], 1),
        (twice, &naming(&[old, old]), 1),
    ];
    let base = later(d, "local", &records);
    let _portal = later(d, "portal", &[(own, b"picture", 1), (old, b"old", 1)]);
    let _month = later(d, "month", &[(own, b"month's", 1)]);
    let make = |layout: u32, picture: u32, becomes: u32, folder: &str| {
        let recipe = Recipe::from_json(&serde_json::json!({
            "local": {"base": 1, "steps": [
                {"layout": layout, "picture": picture, "becomes": becomes}
            ]},
            "portal": {"base": 1, "steps": [{"whole": "month", "removes": true}]}
        }))
        .expect("layout step");
        assert_eq!(recipe.captures().into_iter().collect::<Vec<_>>(), ["month"]);
        let out = d.join(folder);
        build(
            &recipe,
            &|name, _| Some(d.join(name)),
            &|id| Some(d.join(id)),
            &out,
            "pictures",
        )
        .map_err(|e| e.to_string())
    };
    make(layout, old, own, "ok").expect("built");
    let file = DatFile::open(&d.join("ok/overlay_local.dat")).expect("overlay");
    let layer = Layer::over(&base, file, Some("pictures")).expect("lies over its base");
    let month = base.layered(Arc::new(layer));
    assert_eq!(read(&month, layout), Some(naming(&[own, gone])));
    assert_eq!(read(&month, twice), Some(naming(&[old, old])));

    for (layout, picture, becomes, folder, why) in [
        (twice, old, own, "twice", "2 times, not once"),
        (layout, own, old, "none", "0 times, not once"),
        (
            layout,
            old,
            gone,
            "lacked",
            "which the month's portal lacks",
        ),
        (0x2100_0002, old, own, "absent", "0x21000002"),
    ] {
        let e = make(layout, picture, becomes, folder).expect_err(folder);
        assert!(e.contains(why), "{folder}: {e}");
    }
    let step = serde_json::json!({"layout": layout, "picture": old, "becomes": own});
    let elsewhere = serde_json::json!({"portal": {"base": 1, "steps": [step]}});
    assert!(Recipe::from_json(&elsewhere).is_err(), "only in local");
}

#[test]
fn a_month_takes_named_spells_and_sets_new_and_changed_from_a_later_modern_table() {
    use super::recipe::{build, Recipe};
    use dereth_assets::{tables::SpellTable, Decode as _};

    let scratch = ScratchDir::new("restore-take-sets").unwrap();
    let d = scratch.path();
    let (table, icon) = (0x0E00_000E, 0x0600_0030);
    let base = later(d, "base", &[(table, &spells(&[(1, 0)], 40), 6)]);
    let month = spells(&[(2, 0), (6, 0)], 50);
    let _first = later(d, "start", &[(table, &month, 3), (icon, b"icon", 2)]);
    let rows = [(4, icon), (2, icon), (3, icon + 1), (6, icon)];
    let _next = later(d, "next", &[(table, &spells(&rows, 60), 4)]);
    let _same = later(d, "same", &[(table, &spells(&rows, 50), 4)]);
    let make = |steps: &[serde_json::Value], folder: &str| {
        let mut all = vec![serde_json::json!({"whole": "start", "removes": true})];
        all.extend_from_slice(steps);
        let recipe = Recipe::from_json(&serde_json::json!({"portal": {"base": 6, "steps": all}}))
            .expect("spell steps");
        build(
            &recipe,
            &|_, _| Some(d.join("base")),
            &|k| Some(d.join(k)),
            &d.join(folder),
            "month",
        )?;
        let file = DatFile::open(&d.join(folder).join("overlay_portal.dat")).unwrap();
        let layer = Layer::over(&base, file, Some("month")).unwrap();
        let bytes = read(&base.layered(Arc::new(layer)), table).expect("a spell table");
        let id = DataId(table);
        let made = SpellTable::decode_payload_in(dereth_dat::ContainerEra::Modern, id, &bytes);
        Ok::<_, super::recipe::BuildError>(made.expect("reads"))
    };
    let spell = |ids: &[u32]| serde_json::json!({"take_spells": ids, "from": "next"});
    let set = |id: u32, from: &str| serde_json::json!({"take_sets": [id], "from": from});

    // Spell 6 is not named, so it stays, as the month's own set does.
    let made = make(&[spell(&[2, 4])], "spells").expect("restored");
    let icons = |t: &SpellTable| {
        let mut icons = t.spells.iter().map(|(k, s)| (*k, s.icon));
        [icons.next(), icons.next(), icons.next(), icons.next()]
    };
    let taken = [Some((2, icon)), Some((4, icon)), Some((6, 0)), None];
    assert_eq!(icons(&made), taken);
    assert_eq!(made.spellsets.keys().collect::<Vec<_>>(), [&50]);
    // A new set comes beside the month's, and one it has is replaced.
    let made = make(&[spell(&[2, 4]), set(60, "next")], "new-set").expect("restored");
    assert_eq!(icons(&made), taken);
    assert_eq!(made.spellsets.keys().collect::<Vec<_>>(), [&50, &60]);
    let made = make(&[spell(&[4]), set(50, "same")], "changed-set").expect("restored");
    let named: Vec<_> = made.spellsets[&50].tiers.values().flatten().collect();
    assert_eq!(named, [&4]);

    // The first modern tables end after their spells. One stays so until it has a set.
    let bare = |rows: &[(u32, u32)]| {
        let whole = spells(rows, 0);
        whole[..whole.len() - 24].to_vec()
    };
    let old = [(2, 0), (6, 0)];
    let _bare = later(d, "bare", &[(table, &bare(&old), 3), (icon, b"icon", 2)]);
    let on_bare = |steps: &[serde_json::Value], folder: &str| {
        let mut all = vec![serde_json::json!({"whole": "bare", "removes": true})];
        all.extend_from_slice(steps);
        let recipe = Recipe::from_json(&serde_json::json!({"portal": {"base": 6, "steps": all}}))
            .expect("spell steps");
        let base = |_: &str, _: u32| Some(d.join("base"));
        build(
            &recipe,
            &base,
            &|k| Some(d.join(k)),
            &d.join(folder),
            "month",
        )
        .expect("built");
        let file = DatFile::open(&d.join(folder).join("overlay_portal.dat")).unwrap();
        let base = DatFile::open(&d.join("base")).unwrap();
        let layer = Layer::over(&base, file, Some("month")).unwrap();
        read(&base.layered(Arc::new(layer)), table).expect("a spell table")
    };
    let taken = [(2, 0), (4, icon), (6, 0)];
    assert_eq!(on_bare(&[spell(&[4])], "bare-spell"), bare(&taken));
    let mut with_set = bare(&taken);
    with_set.extend([0x0300_0001, 60, 1, 2, 1, 4].map(u32::to_le_bytes).concat());
    let steps = [spell(&[4]), set(60, "next")];
    assert_eq!(on_bare(&steps, "bare-set"), with_set);

    assert!(make(&[spell(&[3])], "no-icon").is_err());
    assert!(make(&[spell(&[70])], "no-spell").is_err());
    assert!(make(&[set(70, "next")], "no-set").is_err());
    assert!(make(&[set(60, "next")], "no-spell-of-set").is_err());
}

/// A creation table from before Throne of Destiny: `area` as its one starter area's name, and each
/// heritage of `heritages` by its name, with a man and a woman who have `templates`, each a name, an
/// icon, a description and a strength.
fn classic_creation(
    area: &str,
    heritages: &[&str],
    templates: &[(&str, u32, u32, u32)],
) -> Vec<u8> {
    fn words(out: &mut Vec<u8>, words: &[u32]) {
        out.extend(words.iter().flat_map(|w| w.to_le_bytes()));
    }
    fn string(out: &mut Vec<u8>, s: &str) {
        words(out, &[u32::try_from(s.len()).unwrap()]);
        out.extend(s.as_bytes());
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let count = |n: usize| u32::try_from(n).unwrap();
    let mut out = Vec::new();
    words(&mut out, &[0x0E00_0002, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    string(&mut out, area);
    words(&mut out, &[0, count(heritages.len())]);
    for heritage in heritages {
        string(&mut out, heritage);
        // Its icon and records, no starting areas, and two sexes.
        words(&mut out, &[0, 0, 0, 0, 0, 0, 2]);
        for sex in ["Male", "Female"] {
            string(&mut out, sex);
            // Its records, an empty look, two words and two empty lists; then 330 attribute
            // credits, 50 skill credits, an empty list and one skill's costs.
            words(&mut out, &[0, 0, 0, 0, 0x11, 0, 0, 0, 0]);
            words(&mut out, &[330, 0, 50, 0, 1, 6, 10, 20]);
            words(&mut out, &[count(templates.len())]);
            for (name, icon, description, strength) in templates {
                string(&mut out, name);
                words(&mut out, &[*icon, *description, 1]);
                words(&mut out, &[*strength, 10, 10, 10, 10, 10, 1, 6, 0, 0]);
            }
            // The rest of its looks: twelve empty lists and two palettes, and no clothing colors.
            words(&mut out, &[0; 15]);
        }
    }
    out
}

#[test]
fn a_month_takes_the_templates_alone_from_another_classic_creation_table() {
    use super::recipe::{build, Recipe};

    let scratch = ScratchDir::new("restore-templates").expect("scratch");
    let d = scratch.path();
    let table = 0x0E00_0002;
    let (icon, text) = (0x0600_0030, 0x3100_0005);
    let file = |name: &str, entries: &[(u32, Vec<u8>)]| {
        std::fs::write(d.join(name), classic_container(0x400, 1, entries)).expect("written");
    };
    let people = ["Aluvian", "Sho"];
    let old = [("Bow Hunter", icon, text, 60), ("Soldier", icon, 0, 100)];
    // Another number of templates, with names of other lengths.
    let new = [
        ("Archer", icon, text, 40),
        ("Soldier", 0, text, 100),
        ("Wayfarer", icon, 0, 50),
    ];
    let month = classic_creation("Sawato", &people, &old);
    file(
        "portal.dat",
        &[(table, classic_creation("Base", &people, &[]))],
    );
    file("month", &[(table, month), (icon, vec![1]), (text, vec![2])]);
    let other = |name: &str, people: &[&str], templates: &[(&str, u32, u32, u32)]| {
        file(
            name,
            &[(table, classic_creation("Holtburg", people, templates))],
        );
    };
    other("next", &people, &new);
    other("same", &people, &old);
    other("others", &["Aluvian", "Viamontian"], &new);
    other("fewer", &["Aluvian"], &new);
    other("no-icon", &people, &[("Archer", icon + 1, text, 40)]);
    other("no-text", &people, &[("Archer", icon, text + 1, 40)]);
    let make = |from: &str| {
        let recipe = Recipe::from_json(&serde_json::json!({
            "portal": {"base": 1, "steps": [
                {"whole": "month", "removes": true},
                {"take_templates": true, "from": from}
            ]}
        }))
        .expect("template step");
        assert!(recipe.captures().contains(&from));
        let out = d.join(format!("made-{from}"));
        build(
            &recipe,
            &|_, _| Some(d.join("portal.dat")),
            &|name| Some(d.join(name)),
            &out,
            "month",
        )?;
        let base = DatFile::open(&d.join("portal.dat")).unwrap();
        let overlay = DatFile::open(&out.join("overlay_portal.dat")).unwrap();
        let layer = Layer::over(&base, overlay, Some("month")).unwrap();
        Ok::<_, super::recipe::BuildError>(read(&base.layered(Arc::new(layer)), table))
    };
    // The month's starter area, credits and costs stay: only the templates are the capture's.
    assert_eq!(
        make("next").expect("built"),
        Some(classic_creation("Sawato", &people, &new))
    );
    let refused = |from: &str, why: &str| {
        let said = format!("{:?}", make(from).expect_err(from));
        assert!(said.contains(why), "{from}: {said}");
    };
    refused("same", "the month has the capture's templates");
    refused("others", "other heritages");
    refused("fewer", "other heritages");
    refused("no-icon", "0x06000031");
    refused("no-text", "0x31000006");
}

#[test]
fn a_template_step_is_true_and_names_only_a_portal_capture() {
    use super::recipe::Recipe;
    let recipe = |file: &str, step: serde_json::Value| {
        Recipe::from_json(&serde_json::json!({file: {"base": 6, "steps": [step]}}))
    };
    let step = serde_json::json!({"take_templates": true, "from": "a"});
    assert!(recipe("portal", step.clone()).is_ok());
    assert!(recipe("cell", step).is_err());
    for step in [
        serde_json::json!({"take_templates": true}),
        serde_json::json!({"take_templates": false, "from": "a"}),
        serde_json::json!({"take_templates": [1], "from": "a"}),
        serde_json::json!({"take_templates": true, "from": "a", "adds": "b"}),
    ] {
        assert!(recipe("portal", step.clone()).is_err(), "{step}");
    }
}

#[test]
fn what_a_recipe_says_that_this_version_has_no_word_for_is_told() {
    use super::recipe::Recipe;
    let read = |json: serde_json::Value| Recipe::from_json(&json).expect_err("it is unknown");
    let steps = serde_json::json!([{ "adds": "a" }, { "paints": [4], "from": "a" }]);
    assert_eq!(
        read(serde_json::json!({ "portal": { "base": 6, "steps": steps } })),
        "this version doesn't know step 2 of the portal file (from, paints)"
    );
    let more = serde_json::json!([{ "whole": "a", "removes": true, "but": [4] }]);
    assert_eq!(
        read(serde_json::json!({ "cell": { "base": 6, "steps": more } })),
        "this version doesn't know step 1 of the cell file (but)"
    );
    assert_eq!(
        read(serde_json::json!({ "music": { "base": 6, "steps": [{ "adds": "a" }] } })),
        "this version doesn't know the data file music, only portal, cell, local"
    );
}

#[test]
fn a_spell_step_takes_only_distinct_nonzero_ids_and_a_portal_capture() {
    use super::recipe::Recipe;
    for step in [
        serde_json::json!({"add_spells": [], "from":"a"}),
        serde_json::json!({"add_spells": [0], "from":"a"}),
        serde_json::json!({"add_spells": [5,5], "from":"a"}),
        serde_json::json!({"add_spells": [4]}),
        serde_json::json!({"add_spells": [4], "from":"a", "adds":"b"}),
        serde_json::json!({"take_spells": [], "from":"a"}),
        serde_json::json!({"take_spells": [4], "add_spells": [5], "from":"a"}),
        serde_json::json!({"take_sets": [0], "from":"a"}),
        serde_json::json!({"take_sets": [4], "take_spells": [5], "from":"a"}),
    ] {
        let json = serde_json::json!({"portal":{"base":6,"steps":[step]}});
        assert!(Recipe::from_json(&json).is_err(), "{json}");
    }
    let cell = serde_json::json!({"cell":{"base":6,"steps":[{"add_spells":[1],"from":"a"}]}});
    assert!(Recipe::from_json(&cell).is_err());
}

#[test]
fn a_snow_recipe_changes_only_the_named_terrain_on_each_texture_of_the_months_region() {
    use super::recipe::{build, Recipe};

    let scratch = ScratchDir::new("restore-snow").expect("scratch");
    let d = scratch.path();
    let portal = |name: &str, entries: &[(u32, Vec<u8>)]| {
        std::fs::write(d.join(name), classic_container(0x400, 1, entries)).expect("written");
    };
    let id = 0x1300_0000;
    let (grass, snow, ice) = (0x0400_0001, 0x0400_0002, 0x0400_0003);
    let original = 0x1200_0001;
    let later = 0x1200_0002;
    portal("portal.dat", &[(id, region(later, ice, ice, ice))]);
    portal(
        "first",
        &[
            (grass, vec![1]),
            (id, region(original, grass, grass, grass)),
        ],
    );
    portal(
        "winter",
        &[
            (snow, vec![2]),
            (ice, vec![3]),
            (id, region(later, snow, ice, snow)),
        ],
    );
    let make = |middle: &[u32], types: &[u32], folder: &str| {
        let json = serde_json::json!({
            "portal": {"base": 1, "steps": [
                {"whole": "first", "removes": true},
                {"records": middle, "from": "winter"},
                {"terrain_palettes": types, "from": "winter"}
            ]}
        });
        let recipe = Recipe::from_json(&json).expect("palette step");
        let base = |_: &str, _: u32| Some(d.join("portal.dat"));
        build(
            &recipe,
            &base,
            &|name| Some(d.join(name)),
            &d.join(folder),
            "snow",
        )
    };
    make(&[snow, ice], &[0], "ok").expect("built");
    let base = DatFile::open(&d.join("portal.dat")).expect("base");
    let overlay = DatFile::open(&d.join("ok/overlay_portal.dat")).expect("overlay");
    let layer = Layer::over(&base, overlay, Some("snow")).expect("lies over its base");
    let month = base.layered(Arc::new(layer));
    assert_eq!(read(&month, id), Some(region(original, snow, ice, grass)));
    assert_eq!(read(&month, snow), Some(vec![2]));
    assert!(make(&[snow], &[0], "absent").is_err(), "missing palette");
    assert!(
        make(&[snow, ice], &[7], "unknown").is_err(),
        "no such terrain"
    );
}

#[test]
fn a_snow_recipe_changes_the_named_terrains_textures_in_the_region_for_3d_hardware() {
    use super::recipe::{build, Recipe};

    let scratch = ScratchDir::new("restore-snow-3d").expect("scratch");
    let d = scratch.path();
    let portal = |name: &str, entries: &[(u32, Vec<u8>)]| {
        std::fs::write(d.join(name), classic_container(0x400, 1, entries)).expect("written");
    };
    let (id, software) = (0x130F_0000, 0x1300_0000);
    let (grass, dirt, snow, road) = (0x0500_0001, 0x0500_0002, 0x0500_0003, 0x0500_0004);
    let flat = region(1, 7, 7, 7);
    let autumn = hardware_region(1, [(0, grass), (3, dirt), (26, grass)]);
    let winter = hardware_region(2, [(26, road), (3, dirt), (0, snow)]);
    portal(
        "portal.dat",
        &[(software, flat.clone()), (id, winter.clone())],
    );
    portal(
        "first",
        &[
            (grass, vec![1]),
            (dirt, vec![2]),
            (software, flat.clone()),
            (id, autumn),
        ],
    );
    portal("winter", &[(snow, vec![3]), (id, winter)]);
    let make = |records: &[u32], types: &[u32], folder: &str| {
        let recipe = Recipe::from_json(&serde_json::json!({
            "portal": {"base": 1, "steps": [
                {"whole": "first", "removes": true},
                {"records": records, "from": "winter"},
                {"terrain_textures": types, "from": "winter"}
            ]}
        }))
        .expect("texture step");
        assert!(recipe.captures().contains(&"winter"));
        build(
            &recipe,
            &|_, _| Some(d.join("portal.dat")),
            &|name| Some(d.join(name)),
            &d.join(folder),
            "snow",
        )
    };
    make(&[snow], &[0, 3], "ok").expect("built");
    let base = DatFile::open(&d.join("portal.dat")).expect("base");
    let overlay = DatFile::open(&d.join("ok/overlay_portal.dat")).expect("overlay");
    let layer = Layer::over(&base, overlay, Some("snow")).expect("lies over its base");
    let month = base.layered(Arc::new(layer));
    assert_eq!(
        read(&month, id),
        Some(hardware_region(1, [(0, snow), (3, dirt), (26, grass)])),
        "the other terrain and the month's own scenery stay"
    );
    assert_eq!(read(&month, software), Some(flat));
    assert!(make(&[snow], &[26], "absent").is_err(), "missing texture");
    assert!(make(&[snow], &[7], "unknown").is_err(), "no such terrain");
}

/// December 1999's snow: no capture has its regions, but later ones still hold its sceneries.
#[test]
fn a_portal_recipes_swaps_put_other_sceneries_and_other_ground_in_its_regions() {
    use super::recipe::{build, Recipe};

    let scratch = ScratchDir::new("restore-region-swaps").expect("scratch");
    let d = scratch.path();
    let (hardware, software) = (0x130F_0000, 0x1300_0000);
    let (wood, snowy) = (0x1200_0001_u32, 0x1200_0002);
    let (grass, dirt, snow) = (0x0500_0001, 0x0500_0002, 0x0500_0003);
    let (green, white) = (0x0400_0001, 0x0400_0002);
    let textures = |first| [(0, first), (3, dirt), (26, first)];
    // Each terrain type has a number that only looks like the scenery's id, and keeps it.
    let whole = |scene: u32, first: u32| {
        let mut bytes = hardware_region(scene, textures(first));
        let types = bytes.len() - 3 * 44;
        for row in bytes[types..].chunks_mut(44) {
            row[36..40].copy_from_slice(&wood.to_le_bytes());
        }
        bytes
    };
    let file = |name: &str, entries: &[(u32, Vec<u8>)]| {
        std::fs::write(d.join(name), classic_container(0x400, 1, entries)).expect("written");
    };
    file(
        "portal.dat",
        &[
            (snow, vec![3]),
            (snowy, vec![4]),
            (white, vec![5]),
            (software, region(wood, green, 8, green)),
            (hardware, whole(wood, grass)),
        ],
    );
    let make = |swaps: serde_json::Value, folder: &str| {
        let recipe = Recipe::from_json(&serde_json::json!({
            "portal": {"base": 1, "steps": [{"swaps": swaps}]}
        }))
        .expect("a region's swaps");
        assert!(recipe.captures().is_empty());
        build(
            &recipe,
            &|_, _| Some(d.join("portal.dat")),
            &|_| None,
            &d.join(folder),
            "snow",
        )
    };
    let pairs = serde_json::json!([[wood, snowy], [grass, snow], [green, white]]);
    make(pairs, "ok").expect("built");
    let base = DatFile::open(&d.join("portal.dat")).expect("base");
    let overlay = DatFile::open(&d.join("ok/overlay_portal.dat")).expect("overlay");
    let layer = Layer::over(&base, overlay, Some("snow")).expect("lies over its base");
    let month = base.layered(Arc::new(layer));
    assert_eq!(read(&month, software), Some(region(snowy, white, 8, white)));
    assert_eq!(
        read(&month, hardware),
        Some(whole(snowy, snow)),
        "both types that had the first texture, and nothing that only looks like an id"
    );
    for (swaps, why) in [
        (serde_json::json!([[wood, 0x1200_0009]]), "absent"),
        (serde_json::json!([[0x1200_0009, snowy]]), "no region names"),
        (
            serde_json::json!([[wood, snowy], [0x0500_0009, snow]]),
            "no region names",
        ),
    ] {
        let error = make(swaps, "refused").expect_err(why).to_string();
        assert!(error.contains(why), "{error}");
    }
}

/// [`spells`] as a file from before Throne of Destiny has them: no spell sets, and each spell
/// `short` words shorter, as the earlier ones are.
fn classic_spells(rows: &[(u32, u32)], short: usize) -> Vec<u8> {
    let modern = spells(rows, 0);
    let mut table = modern[..8].to_vec();
    for spell in modern[8..modern.len() - 24].chunks(33 * 4) {
        table.extend(&spell[..(33 - short) * 4]);
    }
    table
}

#[test]
fn a_month_takes_named_spells_new_and_changed_from_a_later_classic_table() {
    use super::recipe::{build, Recipe};

    let scratch = ScratchDir::new("restore-take-spells").unwrap();
    let d = scratch.path();
    let (table, icon) = (0x0E00_000E, 0x0600_0030);
    let file = |name: &str, entries: &[(u32, Vec<u8>)]| {
        std::fs::write(d.join(name), classic_container(0x400, 1, entries)).expect("written");
    };
    let month = classic_spells(&[(2, 0), (6, 0)], 0);
    file("portal.dat", &[(table, classic_spells(&[(1, 0)], 0))]);
    file("first", &[(table, month), (icon, vec![1])]);
    let later = [(2, icon), (3, icon + 1), (4, icon), (6, icon)];
    file("next", &[(table, classic_spells(&later, 0))]);
    file("older", &[(table, classic_spells(&later, 1))]);
    let early = classic_spells(&[(2, 0), (6, 0)], 1);
    file("early", &[(table, early), (icon, vec![1])]);
    let make = |ids: &[u32], first: &str, from: &str, folder: &str| {
        let recipe = Recipe::from_json(&serde_json::json!({
            "portal": {"base": 1, "steps": [
                {"whole": first, "removes": true},
                {"take_spells": ids, "from": from}
            ]}
        }))
        .expect("spell step");
        assert!(recipe.captures().contains(&from));
        build(
            &recipe,
            &|_, _| Some(d.join("portal.dat")),
            &|name| Some(d.join(name)),
            &d.join(folder),
            "month",
        )
    };
    // Spell 6 is not named, so it stays. An earlier table keeps its own, shorter spells.
    for (first, short) in [("first", 0), ("early", 1)] {
        let out = format!("ok-{first}");
        make(&[4, 2], first, "next", &out).expect("built");
        let base = DatFile::open(&d.join("portal.dat")).unwrap();
        let overlay = DatFile::open(&d.join(out).join("overlay_portal.dat")).unwrap();
        let layer = Layer::over(&base, overlay, Some("month")).unwrap();
        assert_eq!(
            read(&base.layered(Arc::new(layer)), table),
            Some(classic_spells(&[(2, icon), (4, icon), (6, 0)], short))
        );
    }
    // The first tables name no formula versions, which means the first: beside a spell that names
    // one, every spell does.
    let table_of = |out: &str| {
        let base = DatFile::open(&d.join("portal.dat")).unwrap();
        let overlay = DatFile::open(&d.join(out).join("overlay_portal.dat")).unwrap();
        let layer = Layer::over(&base, overlay, Some("month")).unwrap();
        read(&base.layered(Arc::new(layer)), table)
    };
    let unnamed = |rows: &[(u32, u32)]| {
        let mut bytes = classic_spells(rows, 0);
        for spell in bytes[8..].chunks_mut(33 * 4) {
            spell[12 * 4] = 0;
        }
        bytes
    };
    let month = unnamed(&[(2, 0), (6, 0)]);
    file("unnamed", &[(table, month), (icon, vec![1])]);
    make(&[4], "unnamed", "next", "named").expect("built");
    let all = classic_spells(&[(2, 0), (4, icon), (6, 0)], 0);
    assert_eq!(table_of("named"), Some(all));
    let fails = |ids: &[u32], from: &str| make(ids, "first", from, "bad").is_err();
    assert!(fails(&[3], "next"), "an icon to come");
    assert!(fails(&[4, 70], "next"), "no such spell");
    assert!(
        fails(&[4], "older"),
        "a spell without the table's last field"
    );
}

#[test]
fn a_recipe_read_from_its_json_builds_the_month_from_the_files_it_names() {
    use super::recipe::{build, BuildError, Recipe, Step};
    let scratch = ScratchDir::new("restore-recipe").expect("scratch");
    let d = scratch.path();
    let base = classic(d, "base", &[(1, b"a-base"), (2, b"b-base")]);
    let _month = classic(d, "month", &[(1, b"a-one")]);
    let json = serde_json::json!({
        "cell": { "base": 1593, "steps": [{ "whole": "cell-1999-10-09", "removes": true }] }
    });
    let recipe = Recipe::from_json(&json).expect("a recipe");
    assert_eq!(
        recipe.files["cell"].steps,
        [Step::Whole {
            capture: "cell-1999-10-09".into(),
            removes: true
        }]
    );
    assert_eq!(
        recipe.captures().into_iter().collect::<Vec<_>>(),
        ["cell-1999-10-09"]
    );
    let base_of = |name: &str, it: u32| (name == "cell" && it == 1593).then(|| d.join("base"));
    let capture = |id: &str| (id == "cell-1999-10-09").then(|| d.join("month"));
    let out = d.join("restore");
    build(&recipe, &base_of, &capture, &out, "a month").expect("built");
    let layer = Layer::over(
        &base,
        DatFile::open(&out.join("overlay_cell.dat")).expect("it opens"),
        Some("a month"),
    )
    .expect("over its base");
    let files = base.layered(Arc::new(layer));
    assert_eq!(read(&files, 1).as_deref(), Some(&b"a-one"[..]));
    assert_eq!(read(&files, 2), None);
    // A capture not to hand is said as missing; a recipe of another shape is refused.
    let nothing = |_: &str| None;
    assert!(matches!(
        build(&recipe, &base_of, &nothing, &d.join("other"), "a month"),
        Err(BuildError::Missing(_))
    ));
    assert!(
        Recipe::from_json(&serde_json::json!({ "highres": { "base": 1, "steps": [] } })).is_err()
    );
    // A records step reads back with its ids and its capture, and names that capture.
    let records = Recipe::from_json(&serde_json::json!({
        "portal": { "base": 2112, "steps": [{ "records": [318_767_104], "from": "portal-2002-01-03" }] }
    }))
    .expect("a recipe");
    assert_eq!(
        records.files["portal"].steps,
        [Step::Records {
            ids: vec![0x1300_0000],
            from: "portal-2002-01-03".into()
        }]
    );
    assert_eq!(
        records.captures().into_iter().collect::<Vec<_>>(),
        ["portal-2002-01-03"]
    );
    assert!(Recipe::from_json(&serde_json::json!({
        "portal": { "base": 1, "steps": [{ "records": [], "from": "x" }] }
    }))
    .is_err());
}

/// A cell file from before Throne of Destiny of iteration `iteration`, as [`classic`].
fn classic_of(dir: &Path, name: &str, iteration: u32, records: &[(u32, Vec<u8>)]) -> DatFile {
    let path = dir.join(name);
    std::fs::write(&path, classic_container(0x100, iteration, records)).expect("written");
    DatFile::open(&path).expect("it opens")
}

/// The room `id`, in the environment `environment` with the setup `stands` standing in it.
fn room(id: u32, environment: u32, stands: u32) -> Vec<u8> {
    use dereth_assets::{world::ObjectEntry, EnvCell};
    use dereth_primitives::{Frame, Quat, Vec3};
    let frame = Frame::new(Vec3::new(0.0, 0.0, 0.0), Quat::IDENTITY);
    EnvCell {
        id: DataId(id),
        flags: 2,
        cell_id_repeat: id,
        surfaces: Vec::new(),
        environment: DataId(environment),
        cell_struct: 0,
        frame,
        portals: Vec::new(),
        visible_cells: Vec::new(),
        static_objects: vec![ObjectEntry {
            id: DataId(stands),
            frame,
        }],
        restriction_obj: None,
    }
    .encode()
}

const LAND: u32 = 0x7200_FFFF;
const INFO: u32 = 0x7200_FFFE;
const ROOM: u32 = 0x7200_0100;

#[test]
fn a_claimed_room_the_month_lacks_comes_from_the_earliest_file_with_the_months_own_info() {
    let scratch = ScratchDir::new("restore-fill").expect("scratch");
    let d = scratch.path();
    let (flagged, own, another) = (land(LAND, true), info(INFO, 0), info(INFO, 1));
    let base = later(
        d,
        "base",
        &[(LAND, &flagged, 1), (INFO, &own, 1), (ROOM, b"latest", 9)],
    );
    // Earlier than any, but its rooms are laid out under another info. It alone holds the second.
    let other = later(
        d,
        "other",
        &[
            (INFO, &another, 5),
            (ROOM, b"other", 5),
            (ROOM + 1, b"second", 5),
        ],
    );
    let late = later(d, "late", &[(INFO, &own, 1), (ROOM, b"late", 8)]);
    // The third room is claimed by no info of the month's.
    let first = later(
        d,
        "first",
        &[(INFO, &own, 1), (ROOM, b"first", 7), (ROOM + 2, b"no", 7)],
    );
    let mut month = Composer::new(&base, true);
    month.up_to(&[&other, &late, &first], 4).expect("up to");
    assert!(!month.holds(ROOM), "every version is later than the month");
    let files: [(&str, &dyn Capture); 3] = [("other", &other), ("late", &late), ("first", &first)];
    let fill = month.fill(&files, &[]).expect("filled");
    let came: Vec<_> = fill
        .filled
        .iter()
        .map(|f| (f.id.raw(), f.from.as_deref(), f.other_info))
        .collect();
    assert_eq!(
        came,
        [
            (ROOM, Some("first"), false),
            (ROOM + 1, Some("other"), true)
        ]
    );
    assert_eq!(
        fill.lines("cell"),
        [
            "cell: 1 missing room filled from first: 7200",
            "cell: 1 missing room filled from other: 7200; 1 under another landblock info"
        ]
    );
    let read_back = laid(&month, &base, d);
    assert_eq!(read(&read_back, ROOM).as_deref(), Some(&b"first"[..]));
    assert_eq!(read(&read_back, ROOM + 1).as_deref(), Some(&b"second"[..]));
    assert_eq!(read(&read_back, ROOM + 2), None);
    assert_eq!(read(&read_back, INFO), Some(own));
    // Filled, it lacks nothing.
    let again = month.fill(&files, &[]).expect("filled");
    assert_eq!((again.filled, again.lacking), (vec![], vec![]));
}

#[test]
fn before_throne_of_destiny_the_earliest_file_is_the_one_of_the_lowest_iteration() {
    let scratch = ScratchDir::new("restore-fill-classic").expect("scratch");
    let d = scratch.path();
    let block = vec![(INFO, info(INFO, 0)), (LAND, land(LAND, true))];
    let with = |rooms: &[(u32, &[u8])]| {
        let mut all = block.clone();
        all.extend(rooms.iter().map(|(id, b)| (*id, b.to_vec())));
        all.sort_by_key(|(id, _)| *id);
        all
    };
    let base = classic_of(
        d,
        "base",
        30,
        &with(&[(ROOM, b"base"), (ROOM + 1, b"base")]),
    );
    let visit = classic_of(d, "visit", 10, &with(&[]));
    let late = classic_of(d, "late", 20, &with(&[(ROOM, b"late")]));
    let first = classic_of(d, "first", 15, &with(&[(ROOM, b"first")]));
    let mut month = Composer::new(&base, true);
    month.whole(&visit, true).expect("whole");
    let fill = month
        .fill(
            &[("visit", &visit), ("late", &late), ("first", &first)],
            &[],
        )
        .expect("filled");
    assert_eq!(fill.filled.len(), 2);
    let files = laid(&month, &base, d);
    assert_eq!(read(&files, ROOM).as_deref(), Some(&b"first"[..]));
    // The base holds the other alone, and gives it back.
    assert_eq!(read(&files, ROOM + 1).as_deref(), Some(&b"base"[..]));
    assert_eq!(fill.filled[1].from, None);
}

#[test]
fn an_info_its_land_no_longer_flags_claims_no_rooms_and_a_room_held_nowhere_is_said() {
    let scratch = ScratchDir::new("restore-fill-flag").expect("scratch");
    let d = scratch.path();
    let own = info(INFO, 0);
    let rooms: [(u32, &[u8]); 2] = [(INFO, &own), (ROOM, b"room")];
    let capture = classic(d, "capture", &rooms);
    let flags =
        |name: &str, flag: bool| classic(d, name, &[(INFO, &own), (LAND, &land(LAND, flag))]);
    let (taken_out, there) = (flags("out", false), flags("there", true));
    let mut month = Composer::new(&taken_out, true);
    let fill = month.fill(&[("capture", &capture)], &[]).expect("filled");
    assert_eq!(fill, super::fill::Fill::default());
    let mut month = Composer::new(&there, true);
    let fill = month.fill(&[("capture", &capture)], &[]).expect("filled");
    assert_eq!(fill.filled.len(), 1);
    assert_eq!(fill.lacking, [(DataId(ROOM + 1), DataId(INFO))]);
    assert_eq!(
        fill.lacks("cell").as_deref(),
        Some("cell: 1 missing room in none of the restore's files: 7200")
    );
}

/// A setup of the models `parts`, and nothing else.
fn setup(id: u32, parts: &[u32]) -> Vec<u8> {
    use dereth_assets::{Setup, SetupOrder, Sphere};
    use std::collections::BTreeMap;
    let none = DataId(0);
    Setup {
        id: DataId(id),
        flags: 0,
        parts: parts.iter().map(|p| DataId(*p)).collect(),
        parent_index: None,
        default_scale: None,
        allow_free_heading: false,
        has_physics_bsp: false,
        holding_locations: BTreeMap::new(),
        connection_points: BTreeMap::new(),
        placement_frames: BTreeMap::new(),
        cylspheres: Vec::new(),
        spheres: Vec::new(),
        height: 0.0,
        radius: 0.0,
        step_up_height: 0.0,
        step_down_height: 0.0,
        sorting_sphere: Sphere::default(),
        selection_sphere: Sphere::default(),
        lights: BTreeMap::new(),
        default_anim_id: none,
        default_script_id: none,
        default_mtable_id: none,
        default_stable_id: none,
        default_phstable_id: none,
        written_order: SetupOrder::default(),
    }
    .encode()
}

/// A texture whose pictures are `levels`.
fn texture(id: u32, levels: &[u32]) -> Vec<u8> {
    use dereth_assets::SurfaceTexture;
    SurfaceTexture {
        id: DataId(id),
        data_category: 0,
        unknown_byte: 2,
        source_levels: levels.iter().map(|p| DataId(*p)).collect(),
    }
    .encode()
}

#[test]
fn a_month_gets_the_models_its_setups_lack_and_a_picture_for_a_texture_with_none() {
    let scratch = ScratchDir::new("restore-fill-portal").expect("scratch");
    let d = scratch.path();
    let (model, small, large) = (0x0100_0001, 0x0600_0001, 0x0600_0002);
    let base = later(
        d,
        "base",
        &[
            (0x0200_0001, &setup(0x0200_0001, &[model, model + 1]), 1),
            // One picture held: the other is the high-resolution file's.
            (0x0500_0001, &texture(0x0500_0001, &[large, small]), 1),
            (0x0500_0002, &texture(0x0500_0002, &[small + 8]), 1),
            (small, b"small", 1),
        ],
    );
    let capture = later(
        d,
        "capture",
        &[
            (model, b"model", 5),
            (large, b"large", 5),
            (small + 8, b"picture", 5),
        ],
    );
    let mut month = Composer::new(&base, false);
    let fill = month.fill(&[("capture", &capture)], &[]).expect("filled");
    let ids: Vec<u32> = fill.filled.iter().map(|f| f.id.raw()).collect();
    assert_eq!(ids, [model, small + 8]);
    assert_eq!(fill.lacking, [(DataId(model + 1), DataId(0x0200_0001))]);
}

#[test]
fn a_filled_rooms_setup_and_its_models_come_with_it() {
    use super::recipe::{build, Recipe};
    let scratch = ScratchDir::new("restore-fill-both").expect("scratch");
    let d = scratch.path();
    let (environment, stands, model) = (0x0D00_0001, 0x0200_0001, 0x0100_0001);
    let rooms = |id| room(id, environment, stands);
    let _cell = later(
        d,
        "cell-base",
        &[
            (LAND, &land(LAND, true), 1),
            (INFO, &info(INFO, 0), 1),
            (ROOM, &rooms(ROOM), 5),
            (ROOM + 1, &rooms(ROOM + 1), 5),
        ],
    );
    let portal = later(d, "portal-base", &[(environment, b"environment", 1)]);
    let _next = later(
        d,
        "portal-next",
        &[
            (stands, &setup(stands, &[model]), 5),
            (model, b"model", 5),
            // Nothing the month holds names it.
            (stands + 1, &setup(stands + 1, &[]), 5),
        ],
    );
    let recipe = Recipe::from_json(&serde_json::json!({
        "cell": { "base": 1, "steps": [{ "up_to": 3 }] },
        "portal": { "base": 1, "steps": [{ "up_to": 3, "held": ["portal-next"] }] },
    }))
    .expect("a recipe");
    let base = |name: &str, _: u32| Some(d.join(format!("{name}-base")));
    let capture = |id: &str| Some(d.join(id));
    let out = d.join("month");
    let fills = build(&recipe, &base, &capture, &out, "a month").expect("built");
    assert_eq!(
        fills["cell"].lines("cell"),
        ["cell: 2 missing rooms filled from the base pair: 7200 (2)"]
    );
    assert_eq!(
        fills["portal"].lines("portal"),
        ["portal: 2 missing records filled from portal-next: 01000001, 02000001"]
    );
    let layer = Layer::over(
        &portal,
        DatFile::open(&out.join("overlay_portal.dat")).expect("it opens"),
        Some("a month"),
    )
    .expect("over its base");
    let files = portal.layered(Arc::new(layer));
    assert_eq!(read(&files, model).as_deref(), Some(&b"model"[..]));
    assert_eq!(read(&files, stands + 1), None);
}

#[test]
fn a_months_spells_name_their_effects_in_the_numbers_of_its_own_script_tables() {
    use super::recipe::{build, Recipe};
    use dereth_assets::{tables::SpellTable, Decode as _};
    use dereth_dat::ContainerEra;

    let scratch = ScratchDir::new("restore-effects").unwrap();
    let d = scratch.path();
    let (table, scripts) = (0x0E00_000E, 0x3400_0004);
    // The human script table's hide and unhide rows, which tell the numbers of a set of files.
    let rows = |ids: [u32; 2]| {
        [scripts, 2, ids[0], 0, ids[1], 0]
            .map(u32::to_le_bytes)
            .concat()
    };
    let (older, newer) = (rows([0x74, 0x75]), rows([0x75, 0x76]));
    // Each spell with this caster effect.
    let with = |ids: &[u32], effect: u32| {
        let icons: Vec<_> = ids.iter().map(|&id| (id, 0)).collect();
        let bytes = spells(&icons, 50);
        let mut made = SpellTable::decode_payload_in(ContainerEra::Modern, DataId(table), &bytes)
            .expect("spells");
        for s in made.spells.values_mut() {
            s.caster_effect = effect;
        }
        made.encode()
    };
    let base = later(
        d,
        "base",
        &[(table, &with(&[1], 0x73), 9), (scripts, &newer, 9)],
    );
    let _old = later(
        d,
        "old",
        &[(table, &with(&[2], 0x72), 1), (scripts, &older, 1)],
    );
    let _new = later(
        d,
        "new",
        &[(table, &with(&[2, 4], 0x73), 7), (scripts, &newer, 5)],
    );
    let effects = |up_to: u32| {
        let folder = format!("month-{up_to}");
        let recipe = Recipe::from_json(&serde_json::json!({"portal": {"base": 9, "steps": [
            {"up_to": up_to, "held": ["old", "new"]}, {"take_spells": [4], "from": "new"},
        ]}}))
        .expect("steps");
        build(
            &recipe,
            &|_, _| Some(d.join("base")),
            &|k| Some(d.join(k)),
            &d.join(&folder),
            "month",
        )
        .expect("built");
        let file = DatFile::open(&d.join(&folder).join("overlay_portal.dat")).unwrap();
        let layer = Layer::over(&base, file, Some("month")).unwrap();
        let bytes = read(&base.layered(Arc::new(layer)), table).expect("a spell table");
        SpellTable::decode_payload_in(ContainerEra::Modern, DataId(table), &bytes)
            .expect("reads")
            .spells
            .iter()
            .map(|(id, s)| (*id, s.caster_effect))
            .collect::<Vec<_>>()
    };
    // Older script tables: the spell from the newer capture is put in their numbers.
    assert_eq!(effects(4), [(2, 0x72), (4, 0x72)]);
    // Newer script tables beside an older spell table: the whole table is put in theirs.
    assert_eq!(effects(6), [(2, 0x73), (4, 0x73)]);
    // Both newer: nothing to do.
    assert_eq!(effects(8), [(2, 0x73), (4, 0x73)]);
}
