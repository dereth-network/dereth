//! Behaviour: none (tooling: the building footprint warning and the SQL's data ids, on the retail files; the blanks a new weenie starts from, and every wielded treasure read as the server draws it and written back the same, in both eras' world databases)

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dereth_assets::world::LandblockInfo;
use dereth_assets::Decode;
use dereth_primitives::DataId;
use dereth_rules::appearance::CREATURE_TYPES;
use lyceum_foundry::content::{self, PropertyKind, SqlDoc, BLANKS};
use lyceum_foundry::content_check::{self, Known};
use lyceum_foundry::dats::DatSet;
use lyceum_foundry::export::{database_cache, newest_database_for, Era};
use lyceum_foundry::footprint::{statics_inside, Environments, Footprints};
use lyceum_foundry::sql_ids::{
    self, number, SETS_BY_HEALTH, SETS_BY_ITEM, SETS_BY_NAME, SETS_BY_TRADE, STUCK_TYPES,
};
use lyceum_foundry::validate::{validate, Scope};
use lyceum_foundry::wielded;
use lyceum_foundry::{compile, Error};

/// Retail stands statics inside its own buildings on purpose (lights, furniture, a ring of stones
/// in a courtyard), so the warning is for what a pack places, and the files alone warn of nothing.
/// The count pins the footprint's geometry: its margin behind the walls, its reach below the
/// floor and the cells a building is walked through.
#[test]
fn retail_stands_1658_of_its_own_statics_inside_its_buildings_and_warns_of_none() {
    let set = DatSet::open(&dereth_dat::testing::dat_dir()).unwrap();
    let mut environments = Environments::default();
    let (mut inside, mut landblocks) = (0, 0);
    let ids: Vec<u32> = set
        .cell
        .iter_ids()
        .map(DataId::raw)
        .filter(|id| id & 0xFFFF == 0xFFFE)
        .collect();
    for id in ids {
        let info =
            LandblockInfo::decode_payload(DataId(id), &set.cell.read(DataId(id)).unwrap()).unwrap();
        #[allow(clippy::cast_possible_truncation)]
        let fp = Footprints::of(&set, (id >> 16) as u16, &info, &mut environments);
        let n = statics_inside(&info, &fp).len();
        inside += n;
        landblocks += usize::from(n > 0);
    }
    assert_eq!((inside, landblocks), (1658, 358));
    let report = validate(&set, &Scope::All);
    assert!(
        report.warnings.is_empty(),
        "{:?}",
        &report.warnings[..5.min(report.warnings.len())]
    );
}

/// The fault the first sample stones made: a stone placed on the ground at the middle of a
/// Holtburg house.
#[test]
fn a_static_a_pack_places_inside_a_holtburg_house_is_warned_of() {
    let (dir, world) = super::sample::sample("pack-footprint");
    let dats = dereth_dat::testing::dat_dir();
    let built = compile::build(&world, &dats, None, false).unwrap();
    assert!(built.warnings.is_empty(), "{:?}", built.warnings);
    let edits = dir.path().join("holtburg/edits/landblocks/A9B4.toml");
    let mut text = std::fs::read_to_string(&edits).unwrap();
    text.push_str("\n[[static]]\nmodel = 0x0200040B\nat = [79.5, 37.5, \"ground\"]\n");
    std::fs::write(&edits, text).unwrap();
    let built = compile::build(&world, &dats, None, false).unwrap();
    assert_eq!(built.warnings.len(), 1, "{:?}", built.warnings);
    assert!(
        built.warnings[0].starts_with("0xA9B4FFFE: static 117 (0x0200040B at 79.5, 37.5")
            && built.warnings[0].ends_with("stands inside building 8 (0x01000BC3)"),
        "{:?}",
        built.warnings
    );

    // That world's overlay as the land another world is built over: the stone is the land's own,
    // not the world's, and is not warned of; a stone the world places there itself is.
    let land = dir.path().join("land");
    std::fs::create_dir_all(&land).unwrap();
    for e in std::fs::read_dir(built.out.join("overlay")).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, land.join(p.file_name().unwrap())).unwrap();
        }
    }
    let (dir2, world2) = super::sample::sample("pack-footprint-over");
    let text = std::fs::read_to_string(&world2).unwrap();
    let imports = format!(
        "imports = [{:?}]\npacks",
        land.display().to_string().replace('\\', "/")
    );
    std::fs::write(&world2, text.replacen("packs", &imports, 1)).unwrap();
    let over = compile::build(&world2, &dats, None, false).unwrap();
    assert!(
        !over
            .warnings
            .iter()
            .any(|w| w.contains("stands inside building")),
        "{:?}",
        over.warnings
    );
    let edits = dir2.path().join("holtburg/edits/landblocks/A9B4.toml");
    let mut text = std::fs::read_to_string(&edits).unwrap();
    text.push_str("\n[[static]]\nmodel = 0x0200040B\nat = [80.5, 38.5, \"ground\"]\n");
    std::fs::write(&edits, text).unwrap();
    let over = compile::build(&world2, &dats, None, false).unwrap();
    let inside: Vec<&String> = over
        .warnings
        .iter()
        .filter(|w| w.contains("stands inside building"))
        .collect();
    assert_eq!(inside.len(), 1, "{:?}", over.warnings);
    assert!(
        inside[0].contains("(0x0200040B at 80.5, 38.5"),
        "{inside:?}"
    );
}

/// A static whose model draws nothing (a collision alone, as a converted land stands at its
/// entrances' shells) is not warned of inside a building; a drawn one at the same place is. No
/// retail model draws nothing, so the exemption never hides a retail model placed there.
#[test]
fn a_static_that_draws_nothing_inside_a_holtburg_house_is_not_warned_of() {
    use dereth_assets::{GfxObj, Setup};
    use dereth_dat::ModernDat;
    use dereth_primitives::EraId;
    use lyceum_foundry::compile::{Records, Staged};

    let dats = dereth_dat::testing::dat_dir();
    let set = DatSet::open(&dats).unwrap();
    let draws_nothing = |set: &DatSet, g: DataId| {
        set.read_portal(g)
            .and_then(|b| set.decode::<GfxObj>(g, &b).ok())
            .is_some_and(|o| o.polygons.is_empty())
    };
    let gfx: Vec<DataId> = set
        .portal
        .iter_ids()
        .filter(|i| i.raw() >> 24 == 0x01)
        .collect();
    assert!(!gfx.iter().any(|g| draws_nothing(&set, *g)));

    // The stone of the warning above, and a copy of it whose part draws nothing, both at the
    // middle of the house.
    let stone = DataId(0x0200_040B);
    let mut setup = set
        .decode::<Setup>(stone, &set.read_portal(stone).unwrap())
        .unwrap();
    let part = setup.parts[0];
    let mut model = set
        .decode::<GfxObj>(part, &set.read_portal(part).unwrap())
        .unwrap();
    let free = |top: u32| {
        (0x0000_FF00..0x00FF_FFFF)
            .rev()
            .map(|low| DataId(top | low))
            .find(|id| !set.has_portal(*id))
            .unwrap()
    };
    let (part_id, setup_id) = (free(0x0100_0000), free(0x0200_0000));
    model.id = part_id;
    model.flags &= !2;
    model.polygons.clear();
    model.drawing_bsp = None;
    setup.id = setup_id;
    setup.parts = vec![part_id; setup.parts.len()];
    let statics = DataId(0xA9B4_FFFE);
    let mut info =
        LandblockInfo::decode_payload(statics, &set.cell.read(statics).unwrap()).unwrap();
    let mut at = info.objects[0];
    at.frame.origin = dereth_primitives::Vec3::new(79.5, 37.5, 0.0);
    let fp = Footprints::of(&set, 0xA9B4, &info, &mut Environments::default());
    at.frame.origin.z = (0..200)
        .map(|k| f32::from(u8::try_from(k).unwrap()) * 0.5)
        .find(|z| {
            let mut p = at.frame.origin;
            p.z = *z;
            fp.building_at(p) == Some(8)
        })
        .expect("a height inside the house");
    let mut hidden = at;
    hidden.id = setup_id;
    let mut drawn = at;
    drawn.id = stone;
    info.objects.push(hidden);
    info.objects.push(drawn);

    let staged = |bytes: Vec<u8>| Staged {
        bytes: bytes.into(),
        version: 1,
    };
    let mut records = Records::new();
    let portal = records.entry(ModernDat::Portal).or_default();
    portal.insert(part_id.raw(), staged(model.encode_for(EraId::Eor).unwrap()));
    portal.insert(
        setup_id.raw(),
        staged(setup.encode_for(EraId::Eor).unwrap()),
    );
    records
        .entry(ModernDat::Cell)
        .or_default()
        .insert(statics.raw(), staged(info.encode_for(EraId::Eor).unwrap()));
    let dir = dereth_dat::testing::ScratchDir::new("checks-draws-nothing").unwrap();
    let overlay = dir.path().join("overlay");
    compile::write_records(
        &records,
        &std::collections::BTreeMap::new(),
        &set,
        "draws-nothing",
        &overlay,
    )
    .unwrap();
    let layered = set.with_overlay(&overlay, None).unwrap();
    let report = validate(
        &layered,
        &Scope::Only([(ModernDat::Cell, BTreeSet::from([statics.raw()]))].into()),
    );
    let n = info.objects.len();
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
    assert!(
        report.warnings[0].contains(&format!("static {} (0x0200040B", n - 1))
            && report.warnings[0].ends_with("stands inside building 8 (0x01000BC3)"),
        "{:?}",
        report.warnings
    );
}

/// The sample's NPC as first written: two of its parts transcribed one digit wrong, which drew
/// him as nothing in both clients.
#[test]
fn the_sample_npc_names_records_the_files_hold_and_a_mistyped_part_stops_the_build() {
    let (dir, world) = super::sample::sample("pack-sql-retail");
    let dats = dereth_dat::testing::dat_dir();
    compile::build(&world, &dats, None, false).unwrap();
    let weenie = dir.path().join("holtburg/server/sql/weenies/guide.sql");
    let text = std::fs::read_to_string(&weenie)
        .unwrap()
        .replace("0x01001B82", "0x01001A82");
    std::fs::write(&weenie, text).unwrap();
    let e = compile::build(&world, &dats, None, false).unwrap_err();
    let Error::Invalid(faults) = e else {
        panic!("{e}")
    };
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(
        faults[0].contains("weenie_properties_anim_part animation_Id names GfxObj 0x01001A82, which the files do not hold"),
        "{faults:?}"
    );
}

// The blanks a new weenie starts from: each a class of its kind, drawn with a model, in both eras'
// world databases (`EMPYREAN_WORLD_SQL` and `EMPYREAN_INFILTRATION_SQL`, else the newest of each
// in the importer's cache), and each blank passing the checks a pack's content passes.

/// Era `era`'s world database: the one `var` names, else the newest of the era in the importer's
/// cache.
fn world_sql(var: &str, era: Era) -> PathBuf {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| database_cache().and_then(|d| newest_database_for(&d, era)))
        .unwrap_or_else(|| {
            panic!(
                "the {} world database: set {var}, or fetch it (empyrean-import fetch)",
                era.word()
            )
        })
}

#[test]
fn every_blank_is_a_class_of_its_kind_drawn_with_a_model_in_both_eras_world_databases() {
    // The two databases read side by side.
    std::thread::scope(|s| {
        for (var, era) in [
            ("EMPYREAN_WORLD_SQL", Era::Eor),
            ("EMPYREAN_INFILTRATION_SQL", Era::Infiltration),
        ] {
            s.spawn(move || blanks_in(&world_sql(var, era)));
        }
    });
}

#[test]
fn the_lists_of_creatures_stuck_things_and_what_calls_a_set_are_the_world_databases_own() {
    let path = world_sql("EMPYREAN_WORLD_SQL", Era::Eor);
    let world = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
    let weenies = sql_ids::weenie_facts(&world);
    let mut living = BTreeSet::new();
    // By category: its sets, and of them those with each of the columns that say what calls one.
    let columns = ["quest", "weenie_Class_Id", "vendor_Type", "min_Health"];
    let mut sets: BTreeMap<u32, (u32, [u32; 4])> = BTreeMap::new();
    sql_ids::rows(&world, |row| {
        let of = |c| row.get(c).and_then(number);
        match row.table {
            "weenie_properties_attribute" => {
                living.insert(of("object_Id").expect("its weenie").to_string());
            }
            "weenie_properties_emote" => {
                let s = sets
                    .entry(of("category").expect("its category"))
                    .or_default();
                s.0 += 1;
                for (n, c) in columns.into_iter().enumerate() {
                    let v = row.get(c).map(content::unquote);
                    s.1[n] += u32::from(v.is_some_and(|v| v != "NULL" && !v.is_empty()));
                }
            }
            _ => {}
        }
    });

    let creatures = living.iter().filter_map(|w| weenies.get(w)?.kind);
    let creatures: BTreeSet<u32> = creatures.collect();
    assert_eq!(creatures, BTreeSet::from(CREATURE_TYPES));
    let mut stand: BTreeSet<u32> = weenies.values().filter_map(|w| w.kind).collect();
    for w in weenies.values().filter(|w| w.stuck != Some(true)) {
        w.kind.map(|k| stand.remove(&k));
    }
    let stand: Vec<u32> = stand.difference(&creatures).copied().collect();
    assert_eq!(stand, STUCK_TYPES);

    let mostly = |column: usize| -> Vec<u32> {
        let most = sets
            .iter()
            .filter(|(_, (all, with))| with[column] * 2 > *all);
        most.map(|(c, _)| *c).collect()
    };
    let used: Vec<u32> = SETS_BY_NAME
        .into_iter()
        .filter(|c| sets.contains_key(c))
        .collect();
    assert_eq!(mostly(0), used);
    assert_eq!(mostly(1), SETS_BY_ITEM);
    assert_eq!(mostly(2), [SETS_BY_TRADE]);
    assert_eq!(mostly(3), [SETS_BY_HEALTH]);
}

/// Every blank checked in the world database at `path`.
fn blanks_in(path: &Path) {
    let world = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
    let known = Known {
        world_classes: Some(content::classes(&world).into_keys().collect()),
        ..Known::default()
    };
    for b in BLANKS {
        let at = format!("{} {} in {}", b.kind, b.class, path.display());
        let text = content::template(&world, b.class, "blank", true)
            .unwrap_or_else(|| panic!("no class: {at}"));
        let doc = SqlDoc::parse(&text);
        let ty = doc
            .rows("weenie")
            .first()
            .and_then(|r| doc.cell(*r, "type"))
            .and_then(|v| number(&v));
        assert_eq!(ty, Some(b.weenie_type), "its weenie type: {at}");
        if let Some(item) = b.item_type {
            let kind = doc
                .property(PropertyKind::Int, 1)
                .and_then(|v| number(&content::bare(&v)));
            assert_eq!(kind, Some(item), "its item type: {at}");
        }
        assert!(
            doc.property(PropertyKind::DataId, 1).is_some(),
            "a model: {at}"
        );
        assert!(
            doc.property(PropertyKind::String, 1).is_some(),
            "a name: {at}"
        );
        for t in [
            "weenie_properties_emote",
            "weenie_properties_create_list",
            "weenie_properties_generator",
            "weenie_properties_book",
        ] {
            assert!(doc.rows(t).is_empty(), "{t} left out: {at}");
        }
        let mut findings = Vec::new();
        content_check::check(
            Path::new("blank.sql"),
            "pack",
            &text,
            &known,
            &mut BTreeSet::new(),
            &mut findings,
        );
        assert!(findings.is_empty(), "{at}: {findings:#?}");
    }
}

/// What each entry of `w` is and how likely it is made at all, in order.
fn odds(w: &wielded::Wielded) -> Vec<(String, usize, f64)> {
    w.entries()
        .into_iter()
        .zip(w.odds())
        .map(|((at, e), p)| (e.item.weenie.clone(), at.len(), p))
        .collect()
}

#[test]
fn every_wielded_treasure_of_both_eras_is_written_back_so_it_draws_the_same() {
    std::thread::scope(|s| {
        for (var, era) in [
            ("EMPYREAN_WORLD_SQL", Era::Eor),
            ("EMPYREAN_INFILTRATION_SQL", Era::Infiltration),
        ] {
            s.spawn(move || {
                let path = world_sql(var, era);
                let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
                let content = sql_ids::server_content(&text);
                assert!(
                    content.wielded.len() > 200 && content.treasure.len() > 200,
                    "{}: {} wielded, {} death",
                    path.display(),
                    content.wielded.len(),
                    content.treasure.len()
                );
                let (mut deep, mut cut) = (0, 0);
                for (id, rows) in &content.wielded {
                    let w = wielded::read(rows);
                    let back = wielded::write(&w);
                    let again = wielded::read(&back);
                    let (a, b) = (odds(&w), odds(&again));
                    assert_eq!(a.len(), b.len(), "{id} in {}", path.display());
                    for (x, y) in a.iter().zip(&b) {
                        assert!(
                            x.0 == y.0 && x.1 == y.1 && (x.2 - y.2).abs() < 1e-6,
                            "{id}: {x:?} against {y:?}"
                        );
                    }
                    assert!(again.unread.is_empty(), "{id}: all of it read");
                    deep += usize::from(a.iter().any(|(_, d, _)| *d > 1));
                    cut += usize::from(!w.unread.is_empty());
                }
                // Some have sub-sets, and a few end before their last rows.
                assert!(deep > 0 && cut > 0, "{deep} deep, {cut} cut");
            });
        }
    });
}

mod repo_inputs {
    //! Behaviour: none (tooling: a world repository's AC1 files known by their records, on the retail files)

    use dereth_dat::ModernDat;
    use lyceum_foundry::repo::Repo;
    use lyceum_foundry::repo_world::check_inputs;

    /// A repository of one pack whose `[land]` pins the English strings file by `pins`.
    fn repository(root: &std::path::Path, pins: &str) -> Repo {
        std::fs::create_dir_all(root.join("base/emergence")).unwrap();
        std::fs::write(
            root.join("base/emergence/pack.toml"),
            "name = \"emergence\"\nversion = \"1\"\n",
        )
        .unwrap();
        let world = root.join("world.toml");
        std::fs::write(
            &world,
            format!(
                "format_version = 1\ngame = \"ac1\"\nkey = \"test-repo\"\nera = \"newdereth\"\npacks = [\"base/emergence\"]\nlineage = []\n[base]\nmonth = \"2026-12\"\n[land]\n{pins}"
            ),
        )
        .unwrap();
        Repo::open(&world).unwrap()
    }

    /// A copy of an AC1 file laid out otherwise holds the same records: `[land]` names those records
    /// (`ac1_*_records`), and a file whose SHA-256 is none of the pinned copies' but whose records are
    /// those is the land's file. One holding other records is refused, naming both what it pins.
    #[test]
    fn an_ac1_file_laid_out_otherwise_is_known_by_its_records() {
        let dats = dereth_dat::testing::dat_dir();
        let scratch = dereth_dat::testing::ScratchDir::new("repo-inputs").unwrap();
        let file = dereth_dat::DatFile::open(&ModernDat::Local.in_dir(&dats)).unwrap();
        let records =
            dereth_dat::overlay::hex(&dereth_dat::overlay::records_digest(&file).unwrap());
        let other = "0".repeat(64);
        let same = repository(
            &scratch.path().join("same"),
            &format!("ac1_local_sha256 = \"{other}\"\nac1_local_records = \"{records}\"\n"),
        );
        check_inputs(&same, &dats).unwrap();
        let wrong = repository(
            &scratch.path().join("wrong"),
            &format!("ac1_local_sha256 = \"{other}\"\nac1_local_records = \"{other}\"\n"),
        );
        let why = check_inputs(&wrong, &dats).unwrap_err();
        assert!(
            why.contains("client_local_English.dat: expected") && why.contains("(or the records"),
            "{why}"
        );
    }
}
