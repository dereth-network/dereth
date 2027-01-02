//! Behaviour: none (tooling: the world editor's edit session and picks over the sample world on the retail files)

use dereth_dat::ModernDat;
use dereth_primitives::{DataId, Vec3};
use lyceum_foundry::compile;
use lyceum_foundry::edit::Session;
use lyceum_foundry::pick::{self, Hit, Mask, Models, Ray, BLOCK};
use lyceum_foundry::world::World;

const EDITS: &str = r#"
[[edit]]
do = "place-static"
landblock = "A9B4"
model = 0x0200040B
at = [30.0, 60.0, "ground"]
heading = 45.0

[[edit]]
do = "move-static"
landblock = "A9B4"
static = "stone-west"
at = [20.0, 26.0, "ground"]

[[edit]]
do = "move-static"
landblock = "A9B4"
index = 0
heading = 15.0

[[edit]]
do = "brush"
brush = "raise"
amount = 3
landblock = "A9B4"
at = [0.0, 72.0]
radius = 30.0

[[edit]]
do = "brush"
brush = "terrain"
value = 4
landblock = "A9B4"
at = [12.0, 96.0]
radius = 20.0

[[edit]]
do = "spawn"
weenie = "guide"
landblock = "A8B4"
at = [170.0, 36.0, "ground"]
heading = 270.0

[[edit]]
do = "remove-static"
landblock = "A8B4"
static = "house-stone-2"
"#;

fn session(tag: &str) -> (dereth_dat::testing::ScratchDir, Session) {
    let (dir, world) = super::sample::sample(tag);
    let mut s = Session::open(&world, &dereth_dat::testing::dat_dir(), None).unwrap();
    s.set_today("2026-10-18 00:00:00");
    (dir, s)
}

fn full(s: &Session) -> compile::Compiled {
    let world = World::read(&s.world().path).unwrap();
    let lock = lyceum_foundry::lock::Lock::read(&world.lock_path()).unwrap();
    compile::compile(&world, s.packs(), s.base(), &lock).unwrap()
}

#[test]
fn an_edit_session_over_the_sample_world_compiles_the_bytes_a_build_does() {
    let (dir, mut s) = session("edit-sample");
    let actions = lyceum_foundry::script::actions(EDITS, "holtburg").unwrap();
    assert_eq!(actions.len(), 7);
    for (i, a) in actions.iter().enumerate() {
        let done = s.act(a).unwrap();
        assert!(!done.touched.landblocks.is_empty(), "edit {}", i + 1);
        let f = full(&s);
        assert_eq!(s.compiled().records, f.records, "edit {}", i + 1);
        assert_eq!(s.compiled().sql, f.sql, "edit {}", i + 1);
    }
    // The raise on the A9B4/A8B4 edge reached both landblocks' copies of x = 0 / x = 8.
    let (east, west) = (s.terrain(0xA9B4).unwrap(), s.terrain(0xA8B4).unwrap());
    for y in 2..=4 {
        assert_eq!(east.height[y], west.height[8 * 9 + y], "row {y}");
    }
    s.save().unwrap();
    compile::build(&s.world().path, s.base().dir.as_path(), None, false).unwrap();
    let mine = dir.path().join("mine");
    compile::write_overlay(s.compiled(), s.base(), "sample-world", &mine).unwrap();
    for t in [ModernDat::Portal, ModernDat::Cell] {
        let name = dereth_dat::overlay::container_name(t);
        assert_eq!(
            std::fs::read(mine.join(name)).unwrap(),
            std::fs::read(dir.path().join("build/overlay").join(name)).unwrap(),
            "{name}"
        );
    }
    // Undo all seven: the sources and the records are the sample's again.
    for _ in 0..7 {
        s.undo().unwrap();
    }
    let (_, fresh) = session("edit-sample-fresh");
    assert_eq!(s.compiled().records, fresh.compiled().records);
}

fn down(lb: u16, x: f32, y: f32) -> Ray {
    let o = pick::block_origin(lb);
    Ray {
        origin: Vec3::new(o.x + x, o.y + y, 300.0),
        dir: Vec3::new(0.0, 0.0, -1.0),
    }
}

#[test]
fn a_pick_names_the_static_the_building_and_the_ground_vertex_under_it() {
    let (_dir, s) = session("edit-pick");
    let mut models = Models::default();
    let near = [0xA9B4, 0xA8B4];
    // The sample's west stone, placed at (24, 24) on the ground: the first static after
    // Holtburg's own 114.
    let hit = pick::pick(&s, &mut models, &down(0xA9B4, 24.0, 24.0), &near, Mask::ALL).unwrap();
    assert_eq!(
        hit.hit,
        Hit::Static {
            landblock: 0xA9B4,
            index: 114,
            model: DataId(0x0200_040B)
        }
    );
    // The house at (79.5, 37.5).
    let buildings = Mask {
        statics: false,
        spawns: false,
        ground: false,
        buildings: true,
        cell_statics: false,
        cells: false,
    };
    let hit = pick::pick(&s, &mut models, &down(0xA9B4, 79.5, 37.5), &near, buildings).unwrap();
    assert_eq!(
        hit.hit,
        Hit::Building {
            landblock: 0xA9B4,
            index: 8,
            model: DataId(0x0100_0BC3)
        }
    );
    // The ground just off a vertex names it, and the point is on the compiled terrain.
    let ground = Mask::GROUND;
    let hit = pick::pick(&s, &mut models, &down(0xA8B4, 100.0, 50.0), &near, ground).unwrap();
    let Hit::Ground { point, vertex } = hit.hit else {
        panic!("{hit:?}")
    };
    assert_eq!(vertex, (0xA8 * 8 + 4, 0xB4 * 8 + 2));
    let z = s.ground(0xA8B4, 100.0, 50.0).unwrap();
    assert!((point.z - z).abs() < 0.01, "{point:?} {z}");
    assert!((point.x - (f32::from(0xA8u8) * BLOCK + 100.0)).abs() < 0.01);
}

/// A static a world's import places with a model the import adds (as a converted land places its
/// buildings and statics): the session picks it, and the files with the import over them list its
/// model where the world places it.
#[test]
fn a_static_an_import_places_with_its_own_model_is_picked_and_listed() {
    use dereth_assets::world::{LandblockInfo, ObjectEntry};
    use dereth_primitives::{Frame, Quat};
    use lyceum_foundry::compile::{Records, Staged};
    use lyceum_foundry::dats::{files_key, DatSet};
    use lyceum_foundry::models::{Category, ModelNames, Placements};

    let (dir, world) = super::sample::sample("edit-import-static");
    let base = DatSet::open(&dereth_dat::testing::dat_dir()).unwrap();
    // The sample's stone, under an id the files don't hold.
    let (stone, new) = (DataId(0x0200_040B), DataId(0x02FF_F001));
    assert!(!base.has_portal(new));
    let mut setup = base.read_portal(stone).unwrap();
    setup[..4].copy_from_slice(&new.raw().to_le_bytes());
    // Placed over the open sea, where the files place nothing.
    let lb = 0x0101u16;
    let lid = DataId(0x0101_FFFE);
    let info = LandblockInfo {
        id: lid,
        num_cells: 0,
        objects: vec![ObjectEntry {
            id: new,
            frame: Frame::new(Vec3::new(100.0, 100.0, 20.0), Quat::IDENTITY),
        }],
        pack_mask: 0,
        buildings: Vec::new(),
        restrictions: None,
    };
    let mut records = Records::new();
    records.entry(ModernDat::Portal).or_default().insert(
        new.raw(),
        Staged {
            bytes: setup.into(),
            version: 3,
        },
    );
    records.entry(ModernDat::Cell).or_default().insert(
        lid.raw(),
        Staged {
            bytes: info.encode().into(),
            version: 3,
        },
    );
    let overlay = dir.path().join("import");
    compile::write_records(
        &records,
        &std::collections::BTreeMap::new(),
        &base,
        "an-import",
        &overlay,
    )
    .unwrap();
    let text = std::fs::read_to_string(&world).unwrap();
    let imports = format!(
        "imports = [{:?}]\npacks",
        overlay.display().to_string().replace('\\', "/")
    );
    std::fs::write(&world, text.replacen("packs", &imports, 1)).unwrap();

    let s = Session::open(&world, &dereth_dat::testing::dat_dir(), None).unwrap();
    let statics = Mask {
        statics: true,
        buildings: false,
        spawns: false,
        ground: false,
        cell_statics: false,
        cells: false,
    };
    let hit = pick::pick(
        &s,
        &mut Models::default(),
        &down(lb, 100.0, 100.0),
        &[lb],
        statics,
    )
    .expect("the import's static is met");
    assert_eq!(
        hit.hit,
        Hit::Static {
            landblock: lb,
            index: 0,
            model: new
        }
    );

    let under = base.with_imports(&s.world().imports).unwrap();
    assert!(under.has_portal(new));
    assert_ne!(files_key(&under.portal), files_key(&base.portal));
    assert_eq!(
        files_key(&base.portal),
        dereth_dat::overlay::fingerprint(&base.portal)
    );
    let names = ModelNames::new(
        &Placements::read(&under, None, &|_| None),
        &std::collections::BTreeMap::new(),
    );
    assert_eq!(names.get(new).map(|u| u.outdoors), Some(1));
    assert_eq!(names.category(new), Category::BuildingPiece);
    // Two imports are more than the files can hold.
    assert!(base.with_imports(&[overlay.clone(), overlay]).is_err());
}

/// A world on a finer land than its files', built and edited over the retail files.
mod land {
    use std::path::PathBuf;

    use dereth_assets::world::CellLandblock;
    use dereth_assets::Region;
    use dereth_dat::testing::ScratchDir;
    use dereth_dat::ModernDat;
    use dereth_primitives::land_grid::{on_road, LandGrid};
    use dereth_primitives::{DataId, EraId};
    use lyceum_foundry::compile;
    use lyceum_foundry::edit::Session;
    use lyceum_foundry::world::World;

    /// A world made from the sample, on a land `spacing` meters apart.
    fn world(tag: &str, spacing: u32, empty: bool) -> (ScratchDir, PathBuf) {
        dereth_dat::testing::require_dats();
        let dir = ScratchDir::new(tag).unwrap();
        let w = lyceum_foundry::sample::make(&dir.path().join("w"), empty, EraId::Eor, spacing)
            .unwrap();
        (dir, w)
    }

    fn open(world: &std::path::Path) -> Session {
        let mut s = Session::open(world, &dereth_dat::testing::dat_dir(), None).unwrap();
        s.set_today("2026-11-21 00:00:00");
        s
    }

    fn full(s: &Session) -> compile::Compiled {
        let world = World::read(&s.world().path).unwrap();
        let lock = lyceum_foundry::lock::Lock::read(&world.lock_path()).unwrap();
        compile::compile(&world, s.packs(), s.base(), &lock).unwrap()
    }

    /// The files' own landblock `lb` and region.
    fn files_block(s: &Session, lb: u16) -> (CellLandblock, Region) {
        let base = s.base();
        let id = DataId((u32::from(lb) << 16) | 0xFFFF);
        let bytes = base.file(ModernDat::Cell).unwrap().read(id).unwrap();
        let land = base.decode::<CellLandblock>(id, &bytes).unwrap();
        let region = base.read_portal(compile::REGION).unwrap();
        (
            land,
            base.decode::<Region>(compile::REGION, &region).unwrap(),
        )
    }

    /// Landblocks the sample does not edit: Holtburg's north and south neighbors, a road crossing
    /// west of Yaraq, and the open sea.
    const UNEDITED: [u16; 4] = [0xA9B5, 0xA9B3, 0x7D64, 0x0101];

    #[test]
    fn a_finer_land_lays_every_landblock_on_its_grid_with_the_files_corners_and_ground() {
        let (_dir, w) = world("land-fine", 8, false);
        let s = open(&w);
        assert_eq!(s.grid(), lyceum_foundry::land::grid_of_steps(3));
        let region = s.region().unwrap();
        assert_eq!(region.land_defs.land_grid().vertices_per_cell, 3);
        assert_eq!(region.land_defs.road_width, 4.0);
        // Its roads are drawn as wide as the files', and nothing else in the region changes.
        let tex_merge = region.land_surf.tex_merge.as_ref().unwrap();
        assert!(tex_merge.roads_across_cells);
        let mut plain = region.clone();
        let (_, files_region) = files_block(&s, 0xA9B4);
        plain.land_defs = files_region.land_defs.clone();
        plain.parts_mask = files_region.parts_mask;
        plain.land_surf = files_region.land_surf.clone();
        assert_eq!(plain, files_region);
        assert_eq!(
            tex_merge.road_maps,
            files_region.land_surf.tex_merge.unwrap().road_maps
        );
        // Every landblock of the files is in the overlay, on the grid.
        let base_blocks = s
            .base()
            .file(ModernDat::Cell)
            .unwrap()
            .base_entries()
            .filter(|(id, _)| id.raw() & 0xFFFF == 0xFFFF)
            .count();
        let cells = &s.compiled().records[&ModernDat::Cell];
        let fine_blocks = cells.keys().filter(|id| *id & 0xFFFF == 0xFFFF).count();
        assert_eq!(fine_blocks, base_blocks);
        for lb in UNEDITED {
            let (files, files_region) = files_block(&s, lb);
            let fine = s.terrain(lb).unwrap();
            assert_eq!(fine.vertex_steps(), 3, "{lb:04X}");
            assert_eq!(fine.grid_height().len(), 25 * 25, "{lb:04X}");
            // The corners are the files', heights and words alike.
            assert_eq!(
                (fine.height, fine.terrain),
                (files.height, files.terrain),
                "{lb:04X}"
            );
            // The ground keeps its shape to within half a step of the height table (one meter).
            let mut worst = 0.0f32;
            for i in 0..64 {
                for j in 0..64 {
                    #[allow(clippy::cast_precision_loss)]
                    let (x, y) = (1.5 + i as f32 * 2.97, 1.5 + j as f32 * 2.97);
                    let a = compile::ground(&files, &files_region, lb, x, y);
                    let b = s.ground(lb, x, y).unwrap();
                    worst = worst.max((a - b).abs());
                }
            }
            assert!(worst <= 1.0 + 1e-3, "{lb:04X}: the ground moved {worst} m");
            // A road is where the files' road is, to within a vertex step.
            let fine_grid = s.grid();
            let (mut both, mut either) = (0, 0);
            for i in 0..192 {
                for j in 0..192 {
                    #[allow(clippy::cast_precision_loss)]
                    let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
                    let was = on_road(&files.terrain, 9, 24.0, 5.0, x, y);
                    let is = on_road(
                        fine.grid_terrain(),
                        25,
                        fine_grid.vertex_spacing(),
                        fine_grid.road_width,
                        x,
                        y,
                    );
                    both += usize::from(was && is);
                    either += usize::from(was || is);
                }
            }
            if either > 0 {
                #[allow(clippy::cast_precision_loss)]
                let overlap = both as f32 / either as f32;
                assert!(overlap > 0.6, "{lb:04X}: the roads overlap {overlap}");
            }
        }
        // The sample's hill, three times the vertices, stands where it stood.
        let coarse_dir = ScratchDir::new("land-coarse").unwrap();
        let coarse =
            lyceum_foundry::sample::make(&coarse_dir.path().join("w"), false, EraId::Eor, 24)
                .unwrap();
        let coarse = open(&coarse);
        let (a, b) = (coarse.terrain(0xA9B4).unwrap(), s.terrain(0xA9B4).unwrap());
        assert_eq!(
            b.height, a.height,
            "the corners the sample sets are the same corners"
        );
    }

    #[test]
    fn an_edit_on_a_finer_land_sets_the_vertices_between_the_corners_and_compiles_as_a_build_does()
    {
        let (_dir, w) = world("land-fine-edit", 8, true);
        let mut s = open(&w);
        let fresh = s.compiled().records.clone();
        // Holtburg's south neighbor: (100, 100) is between corners, and the four vertices within
        // 9 m are 8 m apart: (12, 12), (12, 13), (13, 12) and (13, 13).
        let lb: u16 = 0xA9B3;
        let (bx, by) = (u32::from(lb >> 8) * 24, u32::from(lb & 0xFF) * 24);
        let before: Vec<u8> = [(12, 12), (12, 13), (13, 12), (13, 13), (14, 12)]
            .iter()
            .map(|(x, y)| s.vertex(bx + x, by + y).unwrap().height)
            .collect();
        let edits = r#"
    [[edit]]
    do = "brush"
    brush = "raise"
    amount = 3
    landblock = "A9B3"
    at = [100.0, 100.0]
    radius = 9.0

    [[edit]]
    do = "brush"
    brush = "raise"
    amount = 2
    landblock = "A9B3"
    at = [0.0, 96.0]
    radius = 1.0
    "#;
        for a in lyceum_foundry::script::actions(edits, "w").unwrap() {
            s.act(&a).unwrap();
            assert_eq!(s.compiled().records, full(&s).records);
        }
        let after: Vec<u8> = [(12, 12), (12, 13), (13, 12), (13, 13), (14, 12)]
            .iter()
            .map(|(x, y)| s.vertex(bx + x, by + y).unwrap().height)
            .collect();
        assert_eq!(
            &after[..4],
            &before[..4].iter().map(|h| h + 3).collect::<Vec<_>>()[..]
        );
        assert_eq!(after[4], before[4], "(14, 12) is 10 m away");
        // The pack says it vertex by vertex, in the block's own 0 to 24.
        s.save().unwrap();
        let file = s.packs()[0].dir.join("edits/landblocks/A9B3.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("at = [13, 12]"), "{text}");
        // On the block's west edge, both copies: x = 0 here, x = 24 in the block west of it.
        let (here, west) = (s.terrain(lb).unwrap(), s.terrain(0xA8B3).unwrap());
        let (h, _) = lyceum_foundry::land::vertex(&here, 0, 12).unwrap();
        let (w, _) = lyceum_foundry::land::vertex(&west, 24, 12).unwrap();
        assert_eq!(h, w);
        s.undo().unwrap();
        s.undo().unwrap();
        assert_eq!(s.compiled().records, fresh);
    }

    #[test]
    fn a_world_over_an_import_on_a_finer_land_takes_its_grid_from_the_import_s_region() {
        // A finer world's overlay, made the way a world builder's import is laid: under the packs.
        let (dir, fine) = world("land-import-source", 8, true);
        compile::build(&fine, &dereth_dat::testing::dat_dir(), None, false).unwrap();
        let overlay = dir.path().join("w/build/overlay");
        let (_d2, w) = world("land-import", 24, true);
        let text = std::fs::read_to_string(&w).unwrap();
        let imports = format!(
            "imports = [{:?}]\npacks",
            overlay.display().to_string().replace('\\', "/")
        );
        std::fs::write(&w, text.replacen("packs", &imports, 1)).unwrap();
        let mut s = open(&w);
        assert_eq!(
            s.grid(),
            lyceum_foundry::land::grid_of_steps(3),
            "the import's region says 3 steps"
        );
        let lb: u16 = 0xA9B3;
        let (bx, by) = (u32::from(lb >> 8) * 24, u32::from(lb & 0xFF) * 24);
        let before = s.vertex(bx + 13, by + 12).unwrap().height;
        let edit = r#"
    [[edit]]
    do = "brush"
    brush = "lower"
    amount = 1
    landblock = "A9B3"
    at = [104.0, 96.0]
    radius = 1.0
    "#;
        for a in lyceum_foundry::script::actions(edit, "w").unwrap() {
            s.act(&a).unwrap();
        }
        assert_eq!(s.vertex(bx + 13, by + 12).unwrap().height, before - 1);
        assert_eq!(s.compiled().records, full(&s).records);
        // A spacing other than the import's own is refused.
        let text = std::fs::read_to_string(&w).unwrap();
        std::fs::write(&w, format!("{text}\n[land]\nspacing = 12\n")).unwrap();
        let e = Session::open(&w, &dereth_dat::testing::dat_dir(), None)
            .unwrap_err()
            .to_string();
        assert!(e.contains("its land spacing is theirs"), "{e}");
    }

    #[test]
    fn a_world_on_its_files_land_lays_no_land_and_saying_24_meters_is_the_same() {
        let (dir, w) = world("land-files", 24, true);
        let s = open(&w);
        assert!(s.grid().is_default());
        assert!(
            s.compiled().records.is_empty(),
            "an empty world changes nothing"
        );
        let text = std::fs::read_to_string(&w).unwrap();
        std::fs::write(&w, format!("{text}\n[land]\nspacing = 24\n")).unwrap();
        let again = open(&w);
        assert_eq!(World::read(&w).unwrap().land_steps, Some(1));
        assert!(again.grid().is_default());
        assert!(again.compiled().records.is_empty());
        // A vertex past 8 is off a landblock of the files' land.
        let edits = dir.path().join("w/w/edits/landblocks/A9B3.toml");
        std::fs::create_dir_all(edits.parent().unwrap()).unwrap();
        std::fs::write(&edits, "[[vertex]]\nat = [9, 0]\nheight = 3\n").unwrap();
        let e = Session::open(&w, &dereth_dat::testing::dat_dir(), None)
            .unwrap_err()
            .to_string();
        assert!(e.contains("each 0 to 8"), "{e}");
        let _ = LandGrid::DEFAULT;
    }
}

/// A starter area written into the pack's records by the table tabs' edit is compiled into the
/// character-creation table as a full build compiles it, a second change of it too, and undone
/// the table is the sample's again; a records file holding anything but the tables' rows is
/// refused.
#[test]
fn a_starter_areas_row_written_in_the_session_compiles_as_a_build_does_and_undoes() {
    use dereth_assets::tables::CharGen;
    use dereth_assets::Decode;
    use lyceum_foundry::edit::Op;
    use lyceum_foundry::starter_areas::{self, FILE, KIND};
    use lyceum_foundry::table_edit;
    use lyceum_foundry::tables::CHARGEN;

    let (_dir, mut s) = session("edit-starter-area");
    let file = s.packs()[s.target()].dir.join("records").join(FILE);
    let areas = |s: &Session| {
        let bytes = s
            .compiled()
            .records
            .get(&ModernDat::Portal)
            .and_then(|r| r.get(&CHARGEN))
            .map(|r| r.bytes.to_vec())
            .unwrap_or_else(|| s.base().read_portal(DataId(CHARGEN)).unwrap());
        starter_areas::areas(&CharGen::decode_payload(DataId(CHARGEN), &bytes).unwrap())
    };
    let before = areas(&s);
    let key = [("name", toml::Value::String("Holtburg Gate".into()))];
    let place = starter_areas::place_row(0xA9B4_0025, 100.0, 100.0, None, 90.0);
    let text = table_edit::set_fields(
        None,
        KIND,
        &key,
        &[("at", Some(toml::Value::Array(vec![place])))],
    )
    .unwrap();
    let done = s
        .apply(&Op::WriteTables {
            file: file.clone(),
            text: text.clone(),
        })
        .unwrap();
    assert!(done.touched.tables);
    assert_eq!(s.compiled().records, full(&s).records);
    let gate = areas(&s).pop().unwrap();
    assert_eq!(
        (gate.name.as_str(), gate.places.len()),
        ("Holtburg Gate", 1)
    );
    // Named no heritages, a new area is every heritage's.
    let every = starter_areas::heritages(
        &CharGen::decode_payload(
            DataId(CHARGEN),
            &s.base().read_portal(DataId(CHARGEN)).unwrap(),
        )
        .unwrap(),
    );
    assert_eq!(gate.heritages, every);

    // Offered to one heritage only.
    let text = table_edit::set_fields(
        text.as_deref(),
        KIND,
        &key,
        &[(
            "heritages",
            Some(toml::Value::Array(vec!["Aluvian".into()])),
        )],
    )
    .unwrap();
    s.apply(&Op::WriteTables {
        file: file.clone(),
        text,
    })
    .unwrap();
    assert_eq!(s.compiled().records, full(&s).records);
    assert_eq!(areas(&s).pop().unwrap().heritages, ["Aluvian"]);

    // A records file of other rows is no table file.
    assert!(s
        .apply(&Op::WriteTables {
            file: file.clone(),
            text: Some("[[surface-texture]]\nname = \"stone\"\nlevels = [0x06000001]\n".into()),
        })
        .is_err());

    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(areas(&s), before);
    let (_, fresh) = session("edit-starter-area-fresh");
    assert_eq!(s.compiled().records, fresh.compiled().records);
}

/// After a table's rows change, the checks run again over what the change wrote find what a
/// session opened afresh on the saved world finds, and again once the change is undone.
#[test]
fn a_table_edits_check_finds_what_a_fresh_sessions_check_finds() {
    use lyceum_foundry::edit::Op;
    use lyceum_foundry::scratch::Scratch;
    use lyceum_foundry::starter_areas::{self, FILE, KIND};
    use lyceum_foundry::table_edit;

    let (dir, mut s) = session("check-table-edit");
    let found = |s: &Session, d: &std::path::Path| {
        let mut v: Vec<(String, bool)> = s
            .check(d)
            .unwrap()
            .into_iter()
            .map(|f| (f.text, f.warning))
            .collect();
        v.sort();
        v
    };
    let fresh = |s: &mut Session, n: &str| {
        s.save().unwrap();
        let mut again =
            Session::open(&s.world().path, &dereth_dat::testing::dat_dir(), None).unwrap();
        again.set_today("2026-10-18 00:00:00");
        let (scratch, _) = Scratch::create(&dir.path().join(n), &again).unwrap();
        found(&again, scratch.dir())
    };
    let (mut scratch, _) = Scratch::create(&dir.path().join("scratch"), &s).unwrap();
    let clean = found(&s, scratch.dir());
    let file = s.packs()[s.target()].dir.join("records").join(FILE);
    let place = starter_areas::place_row(0xA9B4_0025, 100.0, 100.0, None, 90.0);
    let text = table_edit::set_fields(
        None,
        KIND,
        &[("name", toml::Value::String("Holtburg Gate".into()))],
        &[("at", Some(toml::Value::Array(vec![place])))],
    )
    .unwrap();
    let applied = s.apply(&Op::WriteTables { file, text }).unwrap();
    assert!(applied.touched.tables);
    scratch.update(&s, &applied.touched.landblocks).unwrap();
    assert_eq!(found(&s, scratch.dir()), fresh(&mut s, "fresh-1"));
    let touched = s.undo().unwrap();
    scratch.update(&s, &touched.landblocks).unwrap();
    assert_eq!(found(&s, scratch.dir()), fresh(&mut s, "fresh-2"));
    assert_eq!(found(&s, scratch.dir()), clean);
}

/// The rows the Tables tab writes compile as a full build compiles them: a skill's cost and
/// formula, a heritage's credits and a skill it now offers (both its costs), and a higher level
/// cap whose added levels continue the curve's last step and never fall.
#[test]
fn the_table_tabs_rows_compile_as_a_build_does() {
    use dereth_assets::tables::{CharGen, SkillTable, XpTable};
    use dereth_assets::Decode;
    use lyceum_foundry::edit::Op;
    use lyceum_foundry::table_edit::set_fields;
    use lyceum_foundry::table_views::{self as v, EXPERIENCE_FILE, HERITAGES_FILE, SKILLS_FILE};
    use lyceum_foundry::tables::{CHARGEN, EXPERIENCE, SKILLS};
    use toml::Value as T;

    let (_dir, mut s) = session("table-tab-rows");
    let read = |s: &Session, id: u32| {
        s.compiled()
            .records
            .get(&ModernDat::Portal)
            .and_then(|r| r.get(&id))
            .map(|r| r.bytes.to_vec())
            .unwrap_or_else(|| s.base().read_portal(DataId(id)).unwrap())
    };
    let skills = SkillTable::decode_payload(DataId(SKILLS), &read(&s, SKILLS)).unwrap();
    assert_eq!(skills.skills[&6].name, "Melee Defense");
    let xp = XpTable::decode_payload(DataId(EXPERIENCE), &read(&s, EXPERIENCE)).unwrap();
    let levels: Vec<u64> = v::curve(&xp).iter().map(|(x, _)| *x).collect();
    let top = levels.len() - 1;
    let dir = s.packs()[s.target()].dir.join("records");
    let s_name = || T::String("Melee Defense".into());

    let skills_text = set_fields(
        None,
        "skill",
        &v::skill_key(None, 6, "Melee Defense"),
        &[
            ("trained_cost", Some(T::Integer(5))),
            (
                "formula",
                Some(v::formula_row(
                    &["Coordination", "Quickness"],
                    &[1, 1],
                    0,
                    3,
                )),
            ),
        ],
    )
    .unwrap();
    let mut cg = set_fields(
        None,
        "heritage",
        &[("heritage", T::String("Aluvian".into()))],
        &[("skill_credits", Some(T::Integer(52)))],
    )
    .unwrap();
    cg = set_fields(
        cg.as_deref(),
        "heritage-skill",
        &[
            ("heritage", T::String("Aluvian".into())),
            ("skill", s_name()),
        ],
        &[
            ("trained_cost", Some(T::Integer(7))),
            ("specialized_cost", Some(T::Integer(12))),
        ],
    )
    .unwrap();
    let mut xp_text = set_fields(
        None,
        "experience",
        &[],
        &[(
            "max_level",
            Some(T::Integer(i64::try_from(top + 2).unwrap())),
        )],
    )
    .unwrap();
    let added = v::raised(&levels, top + 2);
    assert_eq!(added.len(), 2);
    for (n, x) in &added {
        xp_text = set_fields(
            xp_text.as_deref(),
            "level",
            &[("level", T::Integer(i64::try_from(*n).unwrap()))],
            &[("xp", Some(T::Integer(i64::try_from(*x).unwrap())))],
        )
        .unwrap();
    }
    s.apply(&Op::Batch(vec![
        Op::WriteTables {
            file: dir.join(SKILLS_FILE),
            text: skills_text,
        },
        Op::WriteTables {
            file: dir.join(HERITAGES_FILE),
            text: cg,
        },
        Op::WriteTables {
            file: dir.join(EXPERIENCE_FILE),
            text: xp_text,
        },
    ]))
    .unwrap();
    assert_eq!(s.compiled().records, full(&s).records);

    let skills = SkillTable::decode_payload(DataId(SKILLS), &read(&s, SKILLS)).unwrap();
    let md = &skills.skills[&6];
    assert_eq!(md.trained_cost, 5);
    assert_eq!(
        v::formula_words(&md.formula),
        "(Coordination + Quickness) / 3"
    );
    let cg = CharGen::decode_payload(DataId(CHARGEN), &read(&s, CHARGEN)).unwrap();
    let aluvian = v::heritages(&cg, &skills)
        .into_iter()
        .find(|h| h.name == "Aluvian")
        .unwrap();
    assert_eq!(aluvian.skill_credits, 52);
    assert!(
        aluvian.skills.contains(&("Melee Defense".into(), 7, 12)),
        "{:?}",
        aluvian.skills
    );
    let xp = XpTable::decode_payload(DataId(EXPERIENCE), &read(&s, EXPERIENCE)).unwrap();
    let now: Vec<u64> = v::curve(&xp).iter().map(|(x, _)| *x).collect();
    assert_eq!(now.len(), top + 3);
    assert!(
        now.windows(2).skip(1).all(|w| w[1] >= w[0]),
        "the curve never falls"
    );
    assert_eq!(
        now[top + 1] - now[top],
        now[top] - now[top - 1],
        "the last step continued"
    );
}

/// The creature types the Tables tab writes compile as a full build compiles them: a type added
/// past the highest, one renamed, one taken out; taking the pack's removal away again brings the
/// type back as the files have it.
#[test]
fn the_table_tabs_creature_types_compile_as_a_build_does() {
    use dereth_assets::tables::EnumMapper;
    use dereth_assets::Decode;
    use lyceum_foundry::edit::Op;
    use lyceum_foundry::table_edit::set_fields;
    use lyceum_foundry::table_views::{self as v, CREATURE_TYPES_FILE};
    use lyceum_foundry::tables::CREATURE_TYPES;
    use toml::Value as T;

    let (_dir, mut s) = session("table-tab-creature-types");
    let read = |s: &Session| {
        let bytes = s
            .compiled()
            .records
            .get(&ModernDat::Portal)
            .and_then(|r| r.get(&CREATURE_TYPES))
            .map(|r| r.bytes.to_vec())
            .unwrap_or_else(|| s.base().read_portal(DataId(CREATURE_TYPES)).unwrap());
        EnumMapper::decode_payload(DataId(CREATURE_TYPES), &bytes).unwrap()
    };
    let was = read(&s);
    let types = v::creature_types(&was);
    let (renamed, old_name) = types[1].clone();
    let (gone, gone_name) = types[2].clone();
    let new = v::free_creature_type(&was);
    let file = s.packs()[s.target()]
        .dir
        .join("records")
        .join(CREATURE_TYPES_FILE);
    let id = |n: u32| vec![("id", T::Integer(i64::from(n)))];
    let mut text = set_fields(
        None,
        "creature-type",
        &id(new),
        &[("name", Some(T::String("Tusker Kin".into())))],
    )
    .unwrap();
    text = set_fields(
        text.as_deref(),
        "creature-type",
        &v::creature_type_key(text.as_deref(), renamed, &old_name),
        &[("name", Some(T::String("Old Ones".into())))],
    )
    .unwrap();
    text = set_fields(
        text.as_deref(),
        "creature-type",
        &id(gone),
        &[("remove", Some(T::Boolean(true)))],
    )
    .unwrap();
    s.apply(&Op::WriteTables {
        file: file.clone(),
        text: text.clone(),
    })
    .unwrap();
    assert_eq!(s.compiled().records, full(&s).records);
    let now = v::creature_types(&read(&s));
    assert!(now.contains(&(new, "Tusker Kin".into())), "{now:?}");
    assert!(now.contains(&(renamed, "Old Ones".into())));
    assert!(!now.iter().any(|(k, _)| *k == gone));
    assert_eq!(now.len(), types.len());
    assert_eq!(v::removed_creature_types(text.as_deref()), [gone]);

    let back = set_fields(
        text.as_deref(),
        "creature-type",
        &id(gone),
        &[("remove", None)],
    )
    .unwrap();
    s.apply(&Op::WriteTables { file, text: back }).unwrap();
    assert!(v::creature_types(&read(&s)).contains(&(gone, gone_name)));
}

/// A stamp put down over Holtburg's middle would bury the buildings standing there, which it does
/// not take; put down out at sea it buries none.
#[test]
fn a_stamp_names_the_buildings_its_land_would_bury() {
    use lyceum_foundry::stamp::Stamp;
    let (_dir, world) = super::sample::sample("stamp-buries");
    let s = Session::open(&world, &dereth_dat::testing::dat_dir(), None).unwrap();
    let holtburg = 0xA9B4u16;
    let standing = s.statics(holtburg).unwrap().buildings.len();
    assert!(standing > 0, "Holtburg has buildings");
    // A stamp of a whole landblock: 8 steps a side on the retail land.
    let stamp = Stamp::copy(&s, (0, 0), (8, 8), false);
    let corner = (u32::from(holtburg >> 8) * 8, u32::from(holtburg & 0xFF) * 8);
    let buried = stamp.buried(&s, corner);
    assert_eq!(
        buried.iter().filter(|(lb, _)| *lb == holtburg).count(),
        standing,
        "every building of the landblock"
    );
    // The far south-west of the world is open sea.
    assert!(stamp.buried(&s, (0, 0)).is_empty());
}

/// A brush that raises the ground under the pack's things takes them with it in the same step:
/// a static written to stand on the ground, one written at a height (kept as high above the new
/// ground) and the pack's spawn; Holtburg's own statics and buildings stay where they were.
#[test]
fn the_packs_outdoor_things_follow_the_ground_a_brush_moves_and_nothing_else_does() {
    use lyceum_foundry::brush::{dab, Brush};
    use lyceum_foundry::compile::StaticOrigin;
    use lyceum_foundry::edit::Op;
    use lyceum_foundry::source::{Height, Place, Rotation};
    let (_dir, world) = super::sample::sample("follow-ground");
    let mut s = Session::open(&world, &dereth_dat::testing::dat_dir(), None).unwrap();
    let lb = 0xA9B4u16;
    // A stone two meters up, at the sample's stones.
    let ground = s.ground(lb, 30.0, 28.0).unwrap();
    s.apply(&Op::PlaceStatic {
        landblock: lb,
        model: DataId(0x0200_040B),
        at: Place {
            x: 30.0,
            y: 28.0,
            z: Height::At(ground + 2.0),
        },
        rotation: Rotation::Heading(0.0),
        name: Some("floating".into()),
    })
    .unwrap();
    let statics = |s: &Session| {
        let info = s.statics(lb).unwrap();
        info.objects
            .iter()
            .zip(s.origins(lb))
            .map(|(o, w)| (w, o.frame.origin))
            .collect::<Vec<_>>()
    };
    let buildings = |s: &Session| {
        s.statics(lb)
            .unwrap()
            .buildings
            .iter()
            .map(|b| b.frame.origin)
            .collect::<Vec<_>>()
    };
    let guide = |s: &Session| {
        s.spawns()
            .into_iter()
            .find(|sp| sp.landblock() == lb && !sp.server)
            .expect("the sample's guide")
            .frame
            .origin
    };
    let (statics_before, buildings_before, guide_before) = (statics(&s), buildings(&s), guide(&s));
    let guide_ground = s.ground(lb, guide_before.x, guide_before.y).unwrap();
    let steps = s.history().0;
    // Raise the ground under the stones and the guide, A9B4 meters about (32, 22).
    let o = pick::block_origin(lb);
    let sets = dab(&s, Brush::Raise(6), o.x + 32.0, o.y + 22.0, 30.0);
    let (_, moved) = s.apply_following(&Op::SetVertices(sets), false).unwrap();
    assert_eq!(s.history().0, steps + 1, "one step");
    let mut followed = 0;
    for ((which, at), (_, now)) in statics_before.iter().zip(statics(&s)) {
        match which {
            StaticOrigin::Pack { .. } => {
                let up = now.z - at.z;
                if up.abs() > 0.01 {
                    followed += 1;
                }
            }
            StaticOrigin::Base(_) => assert_eq!(now, *at, "Holtburg's own static stays"),
        }
    }
    assert!(followed >= 3, "the pack's stones followed: {followed}");
    assert_eq!(
        buildings(&s),
        buildings_before,
        "the buildings stay on their pads"
    );
    let g = guide(&s);
    let up = g.z - guide_before.z;
    let rose = s.ground(lb, g.x, g.y).unwrap() - guide_ground;
    assert!(
        rose > 0.1 && (up - rose).abs() < 0.01,
        "the guide rose {up}, the ground {rose}"
    );
    // The floating stone is still two meters above the ground.
    let floating = statics(&s)
        .into_iter()
        .find(|(w, _)| matches!(w, StaticOrigin::Pack { name: Some(n), .. } if n.ends_with("floating")))
        .unwrap()
        .1;
    let under = s.ground(lb, floating.x, floating.y).unwrap();
    assert!(
        (floating.z - under - 2.0).abs() < 0.05,
        "{} above",
        floating.z - under
    );
    assert!(moved > followed, "{moved} counted");
    s.undo().unwrap();
    assert_eq!(statics(&s), statics_before);
    assert_eq!(guide(&s), guide_before);
}

/// Somebody against the wall of a building stays with it, as its door and its sign do, when the ground
/// around it rises, and follows the ground from a few meters further.
#[test]
fn a_spawn_at_a_buildings_wall_stays_there_when_the_ground_rises() {
    use lyceum_foundry::brush::{dab, Brush};
    use lyceum_foundry::edit::Op;
    let (_dir, world) = super::sample::sample("follow-door");
    let mut s = Session::open(&world, &dereth_dat::testing::dat_dir(), None).unwrap();
    let lb = 0xA9B4u16;
    let guide = |s: &Session| {
        let mut all = s.spawns().into_iter();
        all.find(|sp| sp.landblock() == lb && !sp.server)
            .expect("the sample's guide")
    };
    // The room behind the first door of a house, as far west as it goes.
    let (info, cells) = (s.statics(lb).unwrap(), s.cells(lb));
    let house = (info.buildings.iter())
        .find(|b| !b.portals.is_empty())
        .expect("a house");
    let room = &cells[&house.portals[0].other_cell_id];
    let shape = s.environment(room.environment).unwrap();
    let shape = &shape.cells[usize::from(room.cell_struct)];
    let corners = shape.vertex_array.vertices.iter();
    let corners: Vec<Vec3> = corners
        .map(|v| dereth_primitives::frame::localtoglobal(&room.frame, v.position))
        .collect();
    let west = corners.iter().map(|c| c.x).fold(f32::MAX, f32::min);
    let south = corners.iter().map(|c| c.y).fold(f32::MAX, f32::min);
    let north = corners.iter().map(|c| c.y).fold(f32::MIN, f32::max);
    let y = f32::midpoint(south, north);
    let mut rises = |away: f32| {
        let g = guide(&s);
        let x = west - away;
        let z = s.ground(lb, x, y).unwrap();
        s.apply(&Op::MoveSpawn {
            file: g.file,
            guid: g.guid,
            origin: Vec3::new(x, y, z),
            heading: 0.0,
        })
        .unwrap();
        assert!(guide(&s).cell & 0xFFFF < 0x100, "outdoors");
        let o = pick::block_origin(lb);
        let sets = dab(&s, Brush::Raise(6), o.x + x, o.y + y, 30.0);
        s.apply_following(&Op::SetVertices(sets), false).unwrap();
        let rose = guide(&s).frame.origin.z - z;
        let ground = s.ground(lb, x, y).unwrap() - z;
        s.undo().unwrap();
        (rose, ground)
    };
    let (rose, ground) = rises(0.3);
    assert!(ground > 0.1 && rose.abs() < 0.001, "{rose} {ground}");
    let (rose, ground) = rises(40.0);
    assert!(
        ground > 0.1 && (rose - ground).abs() < 0.01,
        "{rose} {ground}"
    );
}

/// Holtburg's four landblocks, A9B3 to AAB4, exported as images and imported again through an
/// edits file change nothing, the vertices their edges share included; a painted pixel on the
/// edge two landblocks share sets that vertex in both.
#[test]
fn holtburgs_heightmap_round_trips_through_an_edits_file() {
    use lyceum_foundry::heightmap::{Heightmap, Range};
    let (dir, world) = super::sample::sample("heightmap");
    let mut s = Session::open(&world, &dereth_dat::testing::dat_dir(), None).unwrap();
    let range = Range::new(0xAAB4, 0xA9B3);
    let all = |s: &Session| {
        (0xA9 * 8..=0xAB * 8)
            .flat_map(|gx| (0xB3 * 8..=0xB5 * 8).map(move |gy| (gx, gy)))
            .map(|(gx, gy)| s.vertex(gx, gy))
            .collect::<Vec<_>>()
    };
    let map = Heightmap::export(&s, range);
    assert_eq!((map.width, map.height), (17, 17));
    let (heights, terrain) = (dir.path().join("h.png"), dir.path().join("t.png"));
    std::fs::write(&heights, map.heights_png().unwrap()).unwrap();
    std::fs::write(&terrain, map.terrain_png(&[]).unwrap()).unwrap();
    let edits = format!(
        "[[edit]]\ndo = \"heightmap\"\nlandblock = \"A9B3\"\nto = \"AAB4\"\nheights = {:?}\nterrain = {:?}\n",
        heights.display().to_string(),
        terrain.display().to_string()
    );
    let before = all(&s);
    let steps = s.history().0;
    for a in lyceum_foundry::script::actions(&edits, "w").unwrap() {
        s.act(&a).unwrap();
    }
    assert_eq!(all(&s), before, "nothing changed");
    assert_eq!(s.history().0, steps);
    // Pixel (8, 4) is on the edge landblocks A9B4 and AAB4 share, four vertices up.
    let mut painted = map.clone();
    painted.heights[4 * 17 + 8] = 200;
    std::fs::write(&heights, painted.heights_png().unwrap()).unwrap();
    for a in lyceum_foundry::script::actions(&edits, "w").unwrap() {
        s.act(&a).unwrap();
    }
    assert_eq!(s.history().0, steps + 1);
    let (gx, gy) = (0xA9 * 8 + 8, 0xB3 * 8 + 12);
    assert_eq!(s.vertex(gx, gy).unwrap().height, 200);
    let edge = |lb: u16, x: usize| {
        let t = s.terrain(lb).unwrap();
        lyceum_foundry::land::vertex(&t, x, 4).unwrap().0
    };
    assert_eq!(
        (edge(0xA9B4, 8), edge(0xAAB4, 0)),
        (200, 200),
        "both copies"
    );
    assert_eq!(Heightmap::export(&s, range), painted);
}

/// A heightmap that raises the ground under the pack's stones and guide takes them with it in the
/// import's one step, as a brush does; with following off they stay where they stood.
#[test]
fn a_heightmap_import_carries_the_packs_things_with_the_ground_when_they_follow() {
    use lyceum_foundry::compile::StaticOrigin;
    use lyceum_foundry::heightmap::{Heightmap, Range};
    let (_dir, world) = super::sample::sample("heightmap-follow");
    let mut s = Session::open(&world, &dereth_dat::testing::dat_dir(), None).unwrap();
    let lb = 0xA9B4u16;
    let range = Range::new(lb, lb);
    let pack_statics = |s: &Session| {
        let info = s.statics(lb).unwrap();
        info.objects
            .iter()
            .zip(s.origins(lb))
            .filter(|(_, w)| matches!(w, StaticOrigin::Pack { .. }))
            .map(|(o, _)| o.frame.origin)
            .collect::<Vec<_>>()
    };
    let guide = |s: &Session| {
        s.spawns()
            .into_iter()
            .find(|sp| sp.landblock() == lb && !sp.server)
            .expect("the sample's guide")
            .frame
            .origin
    };
    let (stones, gribble) = (pack_statics(&s), guide(&s));
    assert!(!stones.is_empty());
    // Every vertex inside A9B4 ten height-table steps higher.
    let mut map = Heightmap::export(&s, range);
    for py in 1..8 {
        for px in 1..8 {
            let i = py * 9 + px;
            map.heights[i] = map.heights[i].saturating_add(10);
        }
    }
    let png = map.heights_png().unwrap();
    let steps = s.history().0;
    let (_, moved) = s.import_heightmap(range, &png, None, true).unwrap();
    assert_eq!(s.history().0, steps + 1, "one step");
    assert!(moved > stones.len(), "the stones and the guide: {moved}");
    for (now, was) in pack_statics(&s).iter().zip(&stones) {
        assert!(
            now.z > was.z + 1.0,
            "a stone rose from {} to {}",
            was.z,
            now.z
        );
    }
    let g = guide(&s);
    let ground = |s: &Session, at: Vec3| s.ground(lb, at.x, at.y).unwrap();
    assert!(
        g.z > gribble.z + 1.0,
        "the guide rose from {} to {}",
        gribble.z,
        g.z
    );
    s.undo().unwrap();
    let before_ground = ground(&s, gribble);
    assert_eq!((pack_statics(&s), guide(&s)), (stones.clone(), gribble));
    // Following off: the ground rises and they stay.
    let (_, moved) = s.import_heightmap(range, &png, None, false).unwrap();
    assert_eq!(moved, 0);
    assert!(ground(&s, gribble) > before_ground + 1.0);
    assert_eq!(guide(&s), gribble);
    for (now, was) in pack_statics(&s).iter().zip(&stones) {
        // A stone written to stand on the ground follows it when its landblock compiles again,
        // whatever the setting; one written at a height stays.
        assert!(now.z >= was.z);
    }
}

mod own_month {
    //! The land of a world that starts from a month of another, as the world builder draws it and as
    //! the month's data files get it: each makes it from the same saved edits by itself, and they are
    //! to be the same.

    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    use dereth_artwork::own::{Months, Own};
    use dereth_dat::testing::ScratchDir;
    use dereth_dat::ModernDat;
    use dereth_land_edits::land::Below;
    use dereth_pack::lineage::Lineage;
    use dereth_pack::store::DiskStore;
    use dereth_primitives::{DataId, EraId};
    use lyceum_foundry::compile::Field;
    use lyceum_foundry::dats::DatSet;
    use lyceum_foundry::edit::{Op, Session, VertexSet};
    use lyceum_foundry::repo_world::begun_world;

    /// A town changed in every way there is, over what February 2005 and the end have there.
    const TOWN: &str = r#"
[[static]]
name = "stone"
model = 0x0200040B
at = [24.0, 24.0, "ground"]
heading = 30.0
[[move-static]]
index = 2
at = [30.0, 40.0, "ground"]
[[remove-static]]
index = 3
[[vertex]]
at = [0, 0]
to = [3, 2]
height = 60
terrain = 3
road = 0
[[move-building]]
index = 0
heading = 45.0
[[add-cell-static]]
cell = 0x0101
model = 0x0200040B
at = [61.5, 40.2, 94.0]
heading = 90.0
[[add-building]]
name = "cottage"
model = 0x01002228
template = "3B9C/3"
at = [12.0, 12.0, "ground"]
heading = 20.0
[[remove-cell]]
cell = 0x0107
[[cell]]
name = "nook"
environment = 0x0D000105
piece = 0
surfaces = [0x080000A1, 0x080000A1, 0x080000A1, 0x080000A1]
at = [100.0, 100.0, 60.0]
portals = ["", "", ""]
"#;
    /// What the next update does to the same town: some of what the first one did, done otherwise, and
    /// another building, copied from the player's own files.
    const LATER: &str = r#"
[[static]]
name = "stone"
model = 0x0200040B
at = [150.0, 20.0, "ground"]
[[move-static]]
index = 2
at = [33.0, 44.0, "ground"]
[[vertex]]
at = [1, 1]
height = 75
[[move-building]]
index = 0
heading = 80.0
[[add-building]]
name = "copied"
model = 0x01002228
template = "3B9C/3"
from = "files"
at = [170.0, 170.0, "ground"]
"#;
    const DUNGEON: &str =
        "[dungeon]\nname = \"Hole\"\n[[add-dungeon]]\nname = \"hole\"\ntemplate = 0x0163\n";
    const DEEPER: &str = "[[add-dungeon]]\nname = \"hole\"\ntemplate = 0x0163\n[[add-cell-static]]\ncell = 0x0100\nmodel = 0x0200040B\nat = [1.0, 1.0, 0.0]\n";

    /// A world with two updates over a month of another.
    fn world(dir: &ScratchDir) -> PathBuf {
        let put = |path: &str, text: &str| {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let update = |of: &str, id: &str, after: &str, pack: &str| {
            put(
            &format!("{of}/patches/{id}/patch.toml"),
            &format!("id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-01\"\nafter = \"{after}\"\npacks = [\"{pack}\"]\n", &id[..7]),
        );
            put(
                &format!("{of}/patches/{id}/packs/{pack}/pack.toml"),
                &format!("name = \"{pack}\"\nversion = \"1\"\n"),
            );
        };
        put("other/world.toml", "key = \"other\"\ntitle = \"Other\"\ngame = \"ac1\"\npacks = []\nlineage = [\"2003-06-heart\"]\n");
        update("other", "2003-06-heart", "", "theirs");
        put("own/world.toml", "format_version = 1\nkey = \"own\"\ntitle = \"Own\"\ngame = \"ac1\"\nlineage = [\"2003-07-one\", \"2003-08-two\"]\n[from]\nworld = \"../other/world.toml\"\nkey = \"other\"\nmonth = \"2003-06-heart\"\n");
        update("own", "2003-07-one", "2003-06-heart", "first");
        update("own", "2003-08-two", "2003-07-one", "second");
        for (at, landblock, text) in [
            ("2003-07-one/packs/first", "A9B4", TOWN),
            ("2003-07-one/packs/first", "0107", DUNGEON),
            ("2003-08-two/packs/second", "A9B4", LATER),
            ("2003-08-two/packs/second", "0107", DEEPER),
        ] {
            put(
                &format!("own/patches/{at}/edits/landblocks/{landblock}.toml"),
                text,
            );
        }
        dir.path().join("own/world.toml")
    }

    /// The month's own files.
    struct Files<'a>(&'a DatSet);

    impl Below for Files<'_> {
        fn era(&self) -> EraId {
            self.0.era
        }

        fn cell(&self, id: u32) -> Option<(Vec<u8>, u16)> {
            Some((self.0.cell.read(DataId(id)).ok()?, 1))
        }

        fn portal(&self, id: u32) -> Option<(Vec<u8>, u16)> {
            Some((self.0.portal.read(DataId(id)).ok()?, 1))
        }
    }

    type All = BTreeMap<(ModernDat, u32), Vec<u8>>;

    /// The records the month's data files get.
    fn hosted(world: &Path, files: &DatSet) -> All {
        let lineage = Lineage::read_world_file::<Months>(&DiskStore, world).unwrap();
        let (own, wrong) = Own::of_world(&lineage, world);
        assert!(wrong.is_empty(), "{wrong:?}");
        let (laid, wrong) = own.what_lands("2003-08-two", &Files(files));
        assert!(wrong.is_empty(), "{wrong:?}");
        let of = |l: dereth_artwork::land::Laid| ((l.file, l.id.raw()), l.bytes.to_vec());
        laid.into_iter().map(of).collect()
    }

    /// The records the world builder draws.
    fn drawn(s: &Session) -> All {
        let of_file =
            |(file, all): (&ModernDat, &BTreeMap<u32, lyceum_foundry::compile::Staged>)| {
                let file = *file;
                let all = all
                    .iter()
                    .map(move |(id, r)| ((file, *id), r.bytes.to_vec()));
                all.collect::<Vec<_>>()
            };
        s.compiled().records.iter().flat_map(of_file).collect()
    }

    fn are_the_same(tag: &str, era: EraId, dats: &Path, files: &DatSet) {
        let dir = ScratchDir::new(tag).unwrap();
        let world = world(&dir);
        let begun = begun_world(&world, (era, None), &dir.path().join("out")).unwrap();
        let mut s = Session::open_begun(begun.unwrap(), dats, None).unwrap();
        // A hill made in the editor beside what the files say, in the middle of the town and over its
        // edge, and saved with the numbers of the new rooms.
        let hill = [(4, 4, 90), (8, 4, 70), (4, 8, 70)].map(|(x, y, value)| VertexSet {
            gx: 0xA9 * 8 + x,
            gy: 0xB4 * 8 + y,
            field: Field::Height,
            value,
        });
        s.apply(&Op::SetVertices(hill.to_vec())).unwrap();
        s.save().unwrap();

        let (hosted, drawn) = (hosted(&world, files), drawn(&s));
        let is = |all: &All| {
            all.keys()
                .map(|(f, id)| format!("{f:?} {id:08X}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(is(&hosted), is(&drawn));
        for (id, bytes) in &hosted {
            assert_eq!(bytes, &drawn[id], "{:?} {:08X}", id.0, id.1);
        }
        for id in [0xA9B4_FFFF, 0xA9B4_FFFE, 0x0107_FFFE, 0xAAB4_FFFF] {
            assert!(hosted.contains_key(&(ModernDat::Cell, id)), "{id:08X}");
        }
        let rooms = |lb: u32| {
            let of = |(f, id): &&(ModernDat, u32)| {
                *f == ModernDat::Cell && id >> 16 == lb && id & 0xFFFF < 0xFFFE
            };
            hosted.keys().filter(of).count()
        };
        // The cottage's seven, the copied one's seven, and the room; the dungeon's.
        assert!(rooms(0xA9B4) >= 15 && rooms(0x0107) >= 178);
    }

    #[test]
    fn the_editor_draws_the_land_a_month_gets_over_the_files_of_february_2005() {
        let era = crate::pretod::ERA;
        let (dats, files) = (crate::pretod::dir(), crate::pretod::files());
        are_the_same("own-month-older", era, &dats, files);
    }

    #[test]
    fn the_editor_draws_the_land_a_month_gets_over_the_files_of_the_end() {
        let dats = dereth_dat::testing::dat_dir();
        let files = DatSet::open(&dats).unwrap();
        are_the_same("own-month-later", EraId::Eor, &dats, &files);
    }
}
