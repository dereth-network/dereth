//! Divergence: V570, V596
//! A world whose host lays its own layer over its data overlay (its creation table listing the
//! world's starting areas, the contract table its own contract rows make, and the AC1 dungeons it
//! places things in that its land took off) has it laid again when a world builder reads the
//! overlay again, as start lays it.
//! Fixture: synthetic base files holding an AC1 dungeon, a creation table and a contract table,
//! two lands over them that take the dungeon off, and a world with a starting area of its own, a
//! placement in the dungeon and contract rows of its own in two layers.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use dereth_assets::contract_rows::new_contract;
use dereth_assets::tables::{ContractTable, EnumMapper};
use dereth_assets::world::LandblockInfo;
use dereth_dat::container::{CELL_DATFILE, LOCAL_DATFILE, PORTAL_DATFILE};
use dereth_dat::locate::ModernDat;
use dereth_dat::overlay::{OverlayDir, OverlayWriter};
use dereth_dat::write::DatWriter;
use dereth_dat::{DatFile, ITERATION_LIST};
use dereth_primitives::DataId;
use empyrean_common::clock::ClockSnapshot;
use empyrean_common::dotnet::datetime::DotNetDateTime;
use empyrean_content::models::world::{LandblockInstance, PointsOfInterest, Weenie};
use empyrean_content::world_tables::TableRows;
use empyrean_content::MemContent;
use empyrean_dat::{DatDatabaseType, DatManager, RealDats};
use empyrean_entity::enums::{PositionType, WeenieType};
use empyrean_world::managers::dat_overlay;
use empyrean_world::managers::world_starts::{
    served_creation, served_overlay, ServedLayer, CREATION_TABLE,
};
use empyrean_world::World;

const WORLD_KEY: &str = "a world over a land";
const DUNGEON: u16 = 0x018F;
/// The world's starting area, a point of interest of its own.
const START: &str = "Start: Hollow Keep";
const START_WEENIE: u32 = 2_000_001;
/// What the world places in the dungeon.
const PLACED: u32 = 2_000_002;

/// The contract table's record.
const CONTRACTS: DataId = DataId(0x0E00_001D);
/// The skill table's record.
const SKILLS: DataId = DataId(0x0E00_0004);
/// The experience table's record.
const XP: DataId = DataId(0x0E00_0018);
/// The spell table's record.
const SPELLS: DataId = DataId(0x0E00_000E);
/// The creature types' names' record.
const CREATURE_TYPES: DataId = DataId(0x2200_000E);

/// The files' creature types: 1, the Olthoi, and 2, the Banderlings.
fn creature_types() -> EnumMapper {
    EnumMapper {
        id: CREATURE_TYPES,
        base_emp_did: DataId(0),
        bucket_index: 0,
        id_to_string: vec![(1, "Olthoi".into()), (2, "Banderling".into())],
    }
}

/// The files' contract table: contract 7, the Rat Hunt.
fn contract_table() -> Vec<u8> {
    let mut rats = new_contract(7);
    rats.strings[0] = "Rat Hunt".into();
    rats.strings[1] = "Kill rats.".into();
    ContractTable {
        id: CONTRACTS,
        buckets: 32,
        contracts: [(7, rats)].into_iter().collect(),
    }
    .encode()
}

fn room(n: u32) -> DataId {
    DataId((u32::from(DUNGEON) << 16) | (0x0100 + n))
}

fn info(landblock: u16, cells: u32) -> Vec<u8> {
    LandblockInfo {
        id: DataId((u32::from(landblock) << 16) | 0xFFFE),
        num_cells: cells,
        objects: Vec::new(),
        pack_mask: 0,
        buildings: Vec::new(),
        restrictions: None,
    }
    .encode()
}

/// The base files: a creation table, and an AC1 dungeon of three rooms under 0x018F.
fn base_files(dir: &Path) -> PathBuf {
    let base = dir.join("base");
    std::fs::create_dir_all(&base).expect("a folder");
    let make = |name: &str, block: u32, set: u32, subset: u32, records: &[(DataId, Vec<u8>)]| {
        let mut w = DatWriter::create(&base.join(name), block, set, subset, 0x400 + block * 64)
            .expect("a file");
        let all: Vec<u32> = (1..=10).collect();
        w.save(
            ITERATION_LIST,
            &dereth_dat::iteration::encode(&all),
            1,
            0,
            1,
        )
        .expect("its iterations");
        for (id, bytes) in records {
            w.save(*id, bytes, 1, 5, 1).expect("a record");
        }
    };
    make(
        ModernDat::Portal.file_name(),
        0x400,
        PORTAL_DATFILE,
        0,
        &[
            (
                CREATION_TABLE,
                empyrean_dat::fake::sample::char_gen().encode(),
            ),
            (CONTRACTS, contract_table()),
            (SKILLS, empyrean_dat::fake::sample::skill_table().encode()),
            (XP, empyrean_dat::fake::sample::xp_table().encode()),
            (SPELLS, empyrean_dat::fake::sample::spell_table().encode()),
            (CREATURE_TYPES, creature_types().encode()),
        ],
    );
    make(
        ModernDat::Cell.file_name(),
        0x100,
        CELL_DATFILE,
        1,
        &[
            (DataId(0x018F_FFFE), info(DUNGEON, 3)),
            (room(0), b"room zero".to_vec()),
            (room(1), b"room one".to_vec()),
            (room(2), b"room two".to_vec()),
        ],
    );
    make(ModernDat::Local.file_name(), 0x400, LOCAL_DATFILE, 1, &[]);
    base
}

/// A land over the base files that takes the dungeon off, with a record of its own (`mark`), as a
/// world builder writes it again after each edit.
fn land(base: &Path, overlay: &Path, mark: &[u8]) {
    let cell = DatFile::open(&base.join(ModernDat::Cell.file_name())).expect("the cell file");
    let od = OverlayDir::new(overlay).expect("an overlay folder");
    let rev = dereth_dat::decompose::revision_over(&cell);
    let mut w = OverlayWriter::open_or_create(
        &od.container(ModernDat::Cell),
        &cell,
        ModernDat::Cell.file_name(),
        WORLD_KEY,
        0,
    )
    .expect("the cell overlay");
    for n in 0..3 {
        w.tombstone(room(n), 0, rev).expect("a room taken off");
    }
    w.put(DataId(0x018F_FFFE), &info(DUNGEON, 0), 1, rev, 0)
        .expect("the block emptied");
    w.put(DataId(0xA9B4_0100), mark, 1, rev, 0)
        .expect("the land's own room");
    w.add_iteration(rev, 0).expect("its revision");
    w.flush(0).expect("written");
}

/// The world: its starting area, a placement in the dungeon's room one, and contract rows of its
/// own in two layers: the first adds contract 2701 and gives the Rat Hunt a giver, the second
/// changes 2701's description.
fn content() -> MemContent {
    content_with("Touch the three obelisks.")
}

/// [`content`] with the second layer giving contract 2701 the description `description`.
fn content_with(description: &str) -> MemContent {
    MemContent::new()
        .table_rows(TableRows {
            layer: "2026-12-emergence".into(),
            file: "patches/2026-12-emergence/packs/emergence/records/contracts.toml".into(),
            rows: r#"
                [[contract]]
                id = 2701
                name = "The Arwic Obelisks"
                description = "Find the three obelisks."
                npc_start = "Selwen the Explorer"
                npc_start_at = { cell = 0x629A0031, at = [158.94, 3.725, 96.716] }
                started = "QuestObeliskSearchArwic"
                finished = "QuestObeliskSearchArwicDone"

                [[contract]]
                id = 7
                npc_start = "Rat Catcher"
            "#
            .into(),
        })
        .table_rows(TableRows {
            layer: "2026-12-emergence".into(),
            file: "patches/2026-12-emergence/packs/emergence/records/skills.toml".into(),
            rows: r#"
                [[skill]]
                skill = "Melee Defense"
                trained_cost = 4
                specialized_cost = 8

                [[skill]]
                id = 1
                like = "Melee Defense"
                name = "Axe"
            "#
            .into(),
        })
        .table_rows(TableRows {
            layer: "2027-01-new-dereth-tier".into(),
            file: "patches/2027-01-new-dereth-tier/packs/tier/records/heritages.toml".into(),
            rows: "[[heritage]]\nheritage = \"Aluvian\"\nskill_credits = 60\n\n\
                   [[heritage-skill]]\nheritage = \"aluvian\"\nskill = \"Axe\"\n\
                   trained_cost = 3\nspecialized_cost = 9\n"
                .into(),
        })
        .table_rows(TableRows {
            layer: "2027-01-new-dereth-tier".into(),
            file: "patches/2027-01-new-dereth-tier/packs/tier/records/creatures.toml".into(),
            rows: "[[creature-type]]\nid = 103\nname = \"Fire Elemental\"\n\n\
                   [[creature-type]]\ncreature-type = \"banderling\"\nremove = true\n"
                .into(),
        })
        .table_rows(TableRows {
            layer: "2027-01-new-dereth-tier".into(),
            file: "patches/2027-01-new-dereth-tier/packs/tier/records/spells.toml".into(),
            rows: "[[spell]]\nid = 1\nmana = 12\nduration = 3600\n".into(),
        })
        .table_rows(TableRows {
            layer: "2027-01-new-dereth-tier".into(),
            file: "patches/2027-01-new-dereth-tier/packs/tier/records/levels.toml".into(),
            rows:
                "[[experience]]\nmax_level = 4\n\n[[level]]\nlevel = 4\nxp = 5000\ncredits = 2\n\n\
                   [[level]]\nlevel = 2\ncredits = 3\n"
                    .into(),
        })
        .table_rows(TableRows {
            layer: "2027-01-new-dereth-tier".into(),
            file: "patches/2027-01-new-dereth-tier/packs/tier/records/contracts.toml".into(),
            rows: format!("[[contract]]\nid = 2701\ndescription = \"{description}\"\n"),
        })
        .weenie(
            Weenie::new(START_WEENIE, "hollowkeepstart", WeenieType::Portal).with_position(
                PositionType::Destination,
                room(1).raw(),
                [10.0, 20.0, 0.005],
                [1.0, 0.0, 0.0, 0.0],
            ),
        )
        .weenie(Weenie::new(PLACED, "hollowkeepchest", WeenieType::Generic))
        .point_of_interest(PointsOfInterest {
            id: 1,
            name: START.into(),
            weenie_class_id: START_WEENIE,
            last_modified: DotNetDateTime::new(2026, 12, 1),
        })
        .landblock_instance(LandblockInstance {
            guid: 0x7018_F000,
            landblock: None,
            weenie_class_id: PLACED,
            obj_cell_id: room(1).raw(),
            origin_x: 10.0,
            origin_y: 20.0,
            origin_z: 0.005,
            angles_w: 1.0,
            ..LandblockInstance::default()
        })
}

fn read_room(dats: &DatManager, n: u32) -> Option<Vec<u8>> {
    dats.cell_dat()
        .source()
        .read(DatDatabaseType::Cell, room(n).raw())
}

fn starter_areas(dats: &DatManager) -> Vec<String> {
    dats.portal_dat()
        .try_char_gen()
        .map(|t| t.starter_areas.iter().map(|a| a.name.clone()).collect())
        .unwrap_or_default()
}

/// The world started as the server starts it: its layer laid over the first land into the host's
/// folder, and the world's files read over that.
fn started(dir: &Path, base: &Path, land_a: &Path) -> World {
    let content = content();
    let served = dir.join("served-overlay");
    let bases = RealDats::open_era(base, dereth_primitives::ContainerEra::Modern)
        .expect("the base files")
        .base_files();
    let over = DatManager::initialize(Arc::new(
        RealDats::open_era(base, dereth_primitives::ContainerEra::Modern)
            .expect("the base files")
            .with_overlay(land_a)
            .expect("the land"),
    ))
    .expect("the files over the land");
    let (laid, blocks) = served_overlay(
        over.portal_dat().try_char_gen().map(|t| &**t),
        over.portal_dat().try_contract_table().map(|t| &**t),
        &content,
        || Ok(bases),
        land_a,
        &served,
    )
    .expect("the layer lays")
    .expect("the world serves a layer");
    assert_eq!(blocks, [DUNGEON]);
    let dats = DatManager::initialize(Arc::new(
        RealDats::open_era(base, dereth_primitives::ContainerEra::Modern)
            .expect("the base files")
            .with_overlay(&laid)
            .expect("the layer"),
    ))
    .expect("the served files");
    let mut w = World::new(
        ClockSnapshot {
            portal_year_ticks: 0.0,
            unix_time: 0.0,
            utc: DotNetDateTime::new(2026, 12, 1),
            monotonic: Duration::ZERO,
        },
        dats,
    );
    w.content = Arc::new(content);
    w.served_layer = Some(ServedLayer::new(served, land_a.to_path_buf()));
    w
}

/// A world builder's reload of the overlay (its next land, written after an edit) keeps the AC1
/// dungeon the world places things in and the world's own starting area in its creation table,
/// both laid again over the land read now, and the land's edit reads too; a reload naming no folder
/// lays them again over the land it read last.
#[test]
fn a_reload_of_the_overlay_keeps_the_dungeon_the_world_uses_and_its_start_list() {
    let scratch = dereth_dat::testing::ScratchDir::new("served-reload").expect("a scratch folder");
    let dir = scratch.path();
    let base = base_files(dir);
    let (land_a, land_b) = (dir.join("overlay-0"), dir.join("overlay-1"));
    land(&base, &land_a, b"the land as built");
    land(&base, &land_b, b"the land as edited");
    let mut w = started(dir, &base, &land_a);
    assert_eq!(read_room(&w.dats, 1).as_deref(), Some(&b"room one"[..]));
    assert!(starter_areas(&w.dats).iter().any(|a| a == "Hollow Keep"));

    dat_overlay::reopen(&mut w, Some(&land_b)).expect("the overlay read again");
    assert_eq!(
        read_room(&w.dats, 1).as_deref(),
        Some(&b"room one"[..]),
        "the dungeon the world places things in is served again"
    );
    assert_eq!(read_room(&w.dats, 0).as_deref(), Some(&b"room zero"[..]));
    assert_eq!(
        starter_areas(&w.dats),
        ["Hollow Keep"],
        "the world's own start list"
    );
    let edit = w
        .dats
        .cell_dat()
        .source()
        .read(DatDatabaseType::Cell, 0xA9B4_0100);
    assert_eq!(edit.as_deref(), Some(&b"the land as edited"[..]));
    assert_eq!(
        w.served_layer.as_ref().map(|s| s.overlay.clone()),
        Some(land_b.clone())
    );

    // Read again with no folder named: the land under the layer now, laid over again.
    dat_overlay::reopen(&mut w, None).expect("read again");
    assert_eq!(read_room(&w.dats, 1).as_deref(), Some(&b"room one"[..]));
    assert_eq!(starter_areas(&w.dats), ["Hollow Keep"]);
    let edit = w
        .dats
        .cell_dat()
        .source()
        .read(DatDatabaseType::Cell, 0xA9B4_0100);
    assert_eq!(edit.as_deref(), Some(&b"the land as edited"[..]));
}

/// The contract `id` of the world's files, as they are read.
fn contract(dats: &DatManager, id: u32) -> Option<dereth_assets::tables::Contract> {
    dats.portal_dat()
        .try_contract_table()
        .and_then(|t| t.contracts.get(&id).cloned())
}

/// A world whose packs add contracts serves a contract table with them over its land's: each of
/// its rows applied in the order its layers write them, the later layer's field standing, the
/// land's own contracts kept; a reload of the overlay lays it again.
/// Divergence: V596
#[test]
fn a_worlds_own_contracts_are_served_over_its_lands_table_in_layer_order() {
    let scratch =
        dereth_dat::testing::ScratchDir::new("served-contracts").expect("a scratch folder");
    let dir = scratch.path();
    let base = base_files(dir);
    let (land_a, land_b) = (dir.join("overlay-0"), dir.join("overlay-1"));
    land(&base, &land_a, b"the land as built");
    land(&base, &land_b, b"the land as edited");
    let mut w = started(dir, &base, &land_a);

    let check = |dats: &DatManager| {
        let added = contract(dats, 2701).expect("the world's own contract is served");
        assert_eq!(added.contract_id, 2701);
        assert_eq!(added.strings[0], "The Arwic Obelisks");
        assert_eq!(
            added.strings[1], "Touch the three obelisks.",
            "the later layer's description"
        );
        assert_eq!(added.strings[3], "Selwen the Explorer");
        assert_eq!(added.strings[6], "QuestObeliskSearchArwic");
        assert_eq!(added.location_npc_start.cell.0, 0x629A_0031);
        let rats = contract(dats, 7).expect("the land's own contract is kept");
        assert_eq!(
            (
                rats.strings[0].as_str(),
                rats.strings[1].as_str(),
                rats.strings[3].as_str()
            ),
            ("Rat Hunt", "Kill rats.", "Rat Catcher")
        );
    };
    check(&w.dats);
    dat_overlay::reopen(&mut w, Some(&land_b)).expect("the overlay read again");
    check(&w.dats);
}

/// A world started again with nothing changed leaves the layer it serves as it was, writing nothing
/// in it; started with a contract row changed, it lays one revision more holding the contract
/// table alone, so a client holding the layer served before is sent that record and nothing else.
/// Divergence: V596
#[test]
fn a_world_started_again_unchanged_writes_nothing_and_a_changed_row_is_its_next_revision_alone() {
    let scratch = dereth_dat::testing::ScratchDir::new("served-again").expect("a scratch folder");
    let dir = scratch.path();
    let base = base_files(dir);
    let land_a = dir.join("overlay-0");
    land(&base, &land_a, b"the land as built");
    let served = dir.join("served-overlay");
    let bases = || {
        RealDats::open_era(&base, dereth_primitives::ContainerEra::Modern)
            .expect("the base files")
            .base_files()
    };
    let over = DatManager::initialize(Arc::new(
        RealDats::open_era(&base, dereth_primitives::ContainerEra::Modern)
            .expect("the base files")
            .with_overlay(&land_a)
            .expect("the land"),
    ))
    .expect("the files over the land");
    let lay = |content: &MemContent| {
        served_overlay(
            over.portal_dat().try_char_gen().map(|t| &**t),
            over.portal_dat().try_contract_table().map(|t| &**t),
            content,
            || Ok(bases()),
            &land_a,
            &served,
        )
        .expect("the layer lays")
        .expect("the world serves a layer");
    };
    // Each file of the served folder, by its name, with its size and when it was written.
    let files = || -> BTreeMap<String, (u64, std::time::SystemTime)> {
        std::fs::read_dir(&served)
            .expect("the served folder")
            .map(|e| {
                let e = e.expect("an entry");
                let m = e.metadata().expect("its metadata");
                (
                    e.file_name().to_string_lossy().into_owned(),
                    (m.len(), m.modified().expect("its time")),
                )
            })
            .collect()
    };
    let portal_base = bases()
        .into_iter()
        .find(|(t, _)| *t == ModernDat::Portal)
        .expect("the portal file")
        .1;
    let portal_layer = || {
        OverlayDir::new(&served)
            .expect("the served folder")
            .layer_over(ModernDat::Portal, &portal_base, None)
            .expect("reads")
            .expect("a portal layer")
    };

    lay(&content());
    let before = files();
    lay(&content());
    assert_eq!(files(), before, "started again unchanged: nothing written");

    let held: BTreeSet<u32> = portal_layer().iterations().iter().copied().collect();
    lay(&content_with("Visit the three obelisks."));
    let sent: Vec<DataId> = portal_layer()
        .records()
        .filter(|(_, e)| !held.contains(&e.iteration))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(sent, [CONTRACTS], "the contract table alone");
    let dats = DatManager::initialize(Arc::new(
        RealDats::open_era(&base, dereth_primitives::ContainerEra::Modern)
            .expect("the base files")
            .with_overlay(&served)
            .expect("the layer"),
    ))
    .expect("the served files");
    let changed = contract(&dats, 2701).expect("the world's own contract");
    assert_eq!(changed.strings[1], "Visit the three obelisks.");
}

/// A world whose packs change the skill table serves its own over its land's: a skill's costs
/// changed, a new skill made from another; a reload of the overlay lays it again. The server reads
/// the table it serves.
/// Divergence: V596
#[test]
fn a_worlds_own_skills_are_served_over_its_lands_skill_table() {
    let scratch = dereth_dat::testing::ScratchDir::new("served-skills").expect("a scratch folder");
    let dir = scratch.path();
    let base = base_files(dir);
    let (land_a, land_b) = (dir.join("overlay-0"), dir.join("overlay-1"));
    land(&base, &land_a, b"the land as built");
    land(&base, &land_b, b"the land as edited");
    let mut w = started(dir, &base, &land_a);

    let check = |dats: &DatManager| {
        let t = dats.portal_dat().skill_table();
        let melee = &t.skills[&6];
        assert_eq!((melee.trained_cost, melee.specialized_cost), (4, 8));
        let axe = t.skills.get(&1).expect("the world's own skill is served");
        assert_eq!(axe.name, "Axe");
        assert_eq!(
            (axe.formula.attr1, axe.formula.z, axe.trained_cost),
            (4, 3, 10),
            "made from Melee Defense as the land has it"
        );
    };
    check(&w.dats);
    dat_overlay::reopen(&mut w, Some(&land_b)).expect("the overlay read again");
    check(&w.dats);
}

/// A world whose packs change the experience table serves its own over its land's: the curve grown
/// a level, a level's credits changed; the server plays by it (its highest level is the world's)
/// and a reload of the overlay lays it again.
/// Divergence: V596
#[test]
fn a_worlds_own_experience_table_is_served_and_played_by() {
    let scratch = dereth_dat::testing::ScratchDir::new("served-xp").expect("a scratch folder");
    let dir = scratch.path();
    let base = base_files(dir);
    let (land_a, land_b) = (dir.join("overlay-0"), dir.join("overlay-1"));
    land(&base, &land_a, b"the land as built");
    land(&base, &land_b, b"the land as edited");
    let mut w = started(dir, &base, &land_a);

    let check = |w: &World| {
        let t = w.dats.portal_dat().xp_table();
        assert_eq!(t.level_xp, [0, 0, 1_000, 2_500, 5_000]);
        assert_eq!(t.level_credits, [0, 0, 3, 1, 2]);
        assert_eq!(
            empyrean_world::world_objects::player_xp::get_max_level(w),
            4,
            "the world's highest level"
        );
    };
    check(&w);
    dat_overlay::reopen(&mut w, Some(&land_b)).expect("the overlay read again");
    check(&w);
}

/// A world whose packs change the spell table serves its own over its land's: a spell's mana and
/// how long it runs; the server reads it, and a reload of the overlay lays it again.
/// Divergence: V596
#[test]
fn a_worlds_own_spells_are_served_over_its_lands_spell_table() {
    let scratch = dereth_dat::testing::ScratchDir::new("served-spells").expect("a scratch folder");
    let dir = scratch.path();
    let base = base_files(dir);
    let (land_a, land_b) = (dir.join("overlay-0"), dir.join("overlay-1"));
    land(&base, &land_a, b"the land as built");
    land(&base, &land_b, b"the land as edited");
    let mut w = started(dir, &base, &land_a);

    let check = |dats: &DatManager| {
        let spell = &dats.portal_dat().spell_table().spells[&1];
        assert_eq!(spell.base_mana, 12);
        assert_eq!(spell.duration.map(|d| d.0), Some(3600.0));
        assert_eq!(
            spell.comps,
            empyrean_dat::fake::sample::SPELL_FORMULA,
            "its components as the land has them"
        );
    };
    check(&w.dats);
    dat_overlay::reopen(&mut w, Some(&land_b)).expect("the overlay read again");
    check(&w.dats);
}

/// A world whose packs change the creature types' names serves its own over its land's: a type
/// added, one taken out; a reload of the overlay lays them again.
/// Divergence: V596
#[test]
fn a_worlds_own_creature_types_are_served_over_its_lands_names() {
    let scratch =
        dereth_dat::testing::ScratchDir::new("served-creature-types").expect("a scratch folder");
    let dir = scratch.path();
    let base = base_files(dir);
    let (land_a, land_b) = (dir.join("overlay-0"), dir.join("overlay-1"));
    land(&base, &land_a, b"the land as built");
    land(&base, &land_b, b"the land as edited");
    let mut w = started(dir, &base, &land_a);

    let check = |dats: &DatManager| {
        let raw = dats
            .portal_dat()
            .get_reader_for_file(CREATURE_TYPES.0)
            .expect("the names' bytes");
        let names = <EnumMapper as dereth_assets::Decode>::decode_payload(CREATURE_TYPES, &raw)
            .expect("they read");
        assert_eq!(
            names.id_to_string,
            [(1, "Olthoi".to_owned()), (103, "Fire_Elemental".to_owned())]
        );
    };
    check(&w.dats);
    dat_overlay::reopen(&mut w, Some(&land_b)).expect("the overlay read again");
    check(&w.dats);
}

/// A world whose packs change character creation serves its own creation table over its land's: a
/// heritage's credits, and a skill it starts with that is one of the world's own skills; its own
/// starting areas are laid over that; the server makes characters by it, and a reload of the
/// overlay lays it again.
/// Divergence: V570, V596
#[test]
fn a_worlds_own_character_creation_is_served_under_its_starting_areas() {
    let scratch =
        dereth_dat::testing::ScratchDir::new("served-creation").expect("a scratch folder");
    let dir = scratch.path();
    let base = base_files(dir);
    let (land_a, land_b) = (dir.join("overlay-0"), dir.join("overlay-1"));
    land(&base, &land_a, b"the land as built");
    land(&base, &land_b, b"the land as edited");
    let mut w = started(dir, &base, &land_a);

    let check = |dats: &DatManager| {
        let cg = dats.portal_dat().char_gen();
        let aluvian = &cg.heritage_groups[&1];
        assert_eq!(aluvian.skill_credits, 60);
        assert_eq!(
            aluvian.skills,
            [(6, 10, 20), (1, 3, 9)],
            "the world's own Axe, skill 1"
        );
        assert_eq!(
            starter_areas(dats),
            ["Hollow Keep"],
            "the world's own starting area"
        );
    };
    check(&w.dats);
    dat_overlay::reopen(&mut w, Some(&land_b)).expect("the overlay read again");
    check(&w.dats);
}

/// Divergence: V-second-heritage-skills
/// The server alone reads a heritage's second set, so a client is served the table it would be
/// without it, and a world whose second set is wrong doesn't start.
#[test]
fn a_heritages_second_set_is_no_part_of_the_creation_table_served() {
    use empyrean_dat::fake::sample;
    let (table, skills) = (sample::char_gen(), sample::skill_table());
    let made = |rows: &str| {
        served_creation(
            &table,
            &[TableRows {
                layer: "2010-09-plans-within-plans".into(),
                file: "heritages.toml".into(),
                rows: rows.into(),
            }],
            Some(&skills),
            &|_, _, _| None,
            &[],
        )
    };
    let second = "[[heritage-skill]]\nheritage = \"Aluvian\"\nskill = \"Mace\"\ntrained_cost = 0\n\
                  specialized_cost = 6\nsecond = true\n";
    assert_eq!(made(second), Ok(None), "the land's own table is served");
    let credits = "[[heritage]]\nheritage = \"Aluvian\"\nskill_credits = 60\n";
    let served = made(credits).expect("applies");
    assert!(served.is_some());
    assert_eq!(made(&format!("{credits}\n{second}")), Ok(served));
    let e = made(&second.replace("Mace", "Juggling")).expect_err("no such skill");
    assert!(
        e.contains("heritages.toml") && e.contains("\"Juggling\""),
        "{e}"
    );
    let e = made(&second.replace("specialized_cost = 6\n", "")).expect_err("a cost is missing");
    assert!(
        e.contains("heritages.toml") && e.contains("both costs"),
        "{e}"
    );
}
