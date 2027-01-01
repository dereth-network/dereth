//! Behaviour: none (tooling: a world of layers checked layer by layer, built at a layer into its pack and ACE's world SQL, and released with a manifest of every layer, each layer known by the digest of its files and numbered by the version rule, and a layer's pack fetched from those releases)
//! A world folded at each layer is checked for what its fold finds and what it names but doesn't
//! have; built at a layer, it is the pack its rows make, and its world SQL builds that pack back.
//! Its loot is held to the swap from the source's to ACE's being whole, its records to the data
//! files of its layer, where they are given, and the points it names in rooms to the rooms' walls
//! where the files change them.
//! Fixture: small worlds and data files written to a temporary folder (whole cell files with the
//! land of every landblock, partial ones without), the content crate's synthetic source loot
//! policy; with `launch-content`, the operator's Launch pack named by
//! `EMPYREAN_TEST_LAUNCH_FIXTURE`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use empyrean_content::import::{self, patch};
use empyrean_content::models::world::{
    CookBook, LandblockInstance, PointsOfInterest, Quest, Recipe, Spell, TreasureGemCount,
    TreasureWielded, Version, Weenie, WeeniePropertiesCreateList, WeeniePropertiesInt,
    WeeniePropertiesPosition, WeeniePropertiesSpellBook, WeeniePropertiesString,
};
use empyrean_content::pack::{Pack, TableId};
use empyrean_content::WorldContent;
use empyrean_entity::enums::PositionType;
use empyrean_world_db::compare::differences;
use empyrean_world_db::files::{default_stamp, set_source};

use super::{check_lines, content, pack_of, run_check};

/// A folder of its own under the temporary folder, removed when dropped.
pub(super) struct Scratch(pub(super) PathBuf);

impl Scratch {
    pub(super) fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("empyrean-world-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        Self(p)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn weenie(class: u32, name: &str) -> Weenie {
    let stamp = default_stamp();
    Weenie {
        class_id: class,
        class_name: name.into(),
        r#type: 1,
        last_modified: stamp,
        weenie_properties_int: vec![WeeniePropertiesInt {
            r#type: 1,
            value: 128,
            ..Default::default()
        }],
        weenie_properties_string: vec![WeeniePropertiesString {
            r#type: 1,
            value: format!("A {name}"),
            ..Default::default()
        }],
        ..Weenie::default()
    }
}

/// A small world with a row of most tables.
fn sample() -> WorldContent {
    let stamp = default_stamp();
    let mut chest = weenie(10, "chest");
    chest.weenie_properties_create_list = vec![WeeniePropertiesCreateList {
        destination_type: 2,
        weenie_class_id: 11,
        stack_size: 1,
        ..Default::default()
    }];
    chest.weenie_properties_spell_book = vec![WeeniePropertiesSpellBook {
        spell: 1,
        probability: 2.0,
        ..Default::default()
    }];
    // The named place below is where its class leads.
    chest.weenie_properties_position = vec![WeeniePropertiesPosition {
        position_type: PositionType::Destination.0,
        obj_cell_id: 0xA9B4_0021,
        origin_x: 12.5,
        origin_y: 33.25,
        origin_z: 94.0,
        angles_w: 1.0,
        ..Default::default()
    }];
    let mut c = WorldContent {
        weenies: vec![chest, weenie(11, "apple"), weenie(12, "pie")],
        landblock_instances: vec![LandblockInstance {
            guid: 0x7A9B_4001,
            weenie_class_id: 10,
            obj_cell_id: 0xA9B4_0021,
            origin_x: 12.5,
            origin_y: 33.25,
            origin_z: 94.0,
            angles_w: 1.0,
            last_modified: stamp,
            ..Default::default()
        }],
        recipes: vec![Recipe {
            id: 7,
            success_wcid: 12,
            success_amount: 1,
            success_message: Some("You bake a pie.".into()),
            last_modified: stamp,
            ..Default::default()
        }],
        cook_books: vec![CookBook {
            recipe_id: 7,
            source_wcid: 11,
            target_wcid: 11,
            last_modified: stamp,
            ..Default::default()
        }],
        spells: vec![Spell {
            id: 1,
            name: "Strength Self I".into(),
            last_modified: stamp,
            ..Default::default()
        }],
        quests: vec![Quest {
            name: "ApplePicked".into(),
            min_delta: 60,
            max_solves: -1,
            message: Some("It's a fine apple.".into()),
            last_modified: stamp,
            ..Default::default()
        }],
        treasure_wielded: vec![TreasureWielded {
            treasure_type: 3,
            weenie_class_id: 11,
            probability: 0.5,
            set_start: true,
            last_modified: stamp,
            ..Default::default()
        }],
        points_of_interest: vec![PointsOfInterest {
            name: "Orchard".into(),
            weenie_class_id: 10,
            last_modified: stamp,
            ..Default::default()
        }],
        treasure_gem_count: vec![TreasureGemCount {
            gem_code: 1,
            tier: 2,
            count: 3,
            chance: 0.25,
            ..Default::default()
        }],
        versions: vec![Version {
            base_version: Some("test".into()),
            last_modified: stamp,
            ..Default::default()
        }],
        era: empyrean_common::era::EraId::Launch,
        ..WorldContent::default()
    };
    empyrean_world_db::number(&mut c);
    c
}

/// `c` as a world's base in `dir`, with a patch of each of `patches` (its id, and its one pack's
/// rows, or none), and the world's own classes from 1,000,000.
pub(super) fn world(dir: &Path, c: &WorldContent, patches: &[(&str, Option<&str>)]) -> PathBuf {
    let mut files = empyrean_world_db::write(c, default_stamp()).expect("written");
    set_source(&mut files, "test-world", "r1").expect("a source");
    empyrean_world_db::write_dir(&dir.join("base"), &files).expect("base");
    let mut lineage = Vec::new();
    for (n, (id, rows)) in patches.iter().enumerate() {
        let pdir = dir.join("patches").join(id);
        std::fs::create_dir_all(&pdir).expect("patch folder");
        let after = if n == 0 {
            String::new()
        } else {
            patches[n - 1].0.to_owned()
        };
        let packs = if rows.is_some() { "[\"fixes\"]" } else { "[]" };
        let date = format!("{}-01", &id[..7]);
        std::fs::write(
            pdir.join("patch.toml"),
            format!("id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{date}\"\nafter = \"{after}\"\npacks = {packs}\n"),
        )
        .expect("patch.toml");
        if let Some(rows) = rows {
            let pack = pdir.join("packs").join("fixes");
            std::fs::create_dir_all(&pack).expect("pack folder");
            std::fs::write(
                pack.join("pack.toml"),
                "name = \"fixes\"\nversion = \"1\"\n",
            )
            .expect("pack.toml");
            std::fs::write(pack.join("rows.toml"), rows).expect("rows");
        }
        lineage.push(format!("\"{id}\""));
    }
    let path = dir.join("world.toml");
    std::fs::write(
        &path,
        format!(
            "format_version = 1\ngame = \"ac1\"\npacks = [\"base\"]\nlineage = [{}]\n[ids]\nclasses = [1000000, 1999999]\n",
            lineage.join(", ")
        ),
    )
    .expect("world.toml");
    path
}

/// The pack `world.sql` and `empyrean.sql` build, as the importer builds content over an empty
/// database.
fn pack_from_sql(c: &WorldContent) -> Pack {
    let sql = crate::world_sql::write(c).expect("the SQL");
    let source = |name: &str, text: String| {
        Ok(patch::Source {
            kind: patch::InputKind::Sql,
            path: PathBuf::from(name),
            bytes: text.into_bytes(),
        })
    };
    let (bytes, imported) = import::build_from_for(
        &b""[..],
        [
            source("world.sql", sql.world),
            source("empyrean.sql", sql.empyrean),
        ],
        import::default_now(),
        c.era,
    )
    .expect("the SQL imports");
    imported
        .verify(import::Allow::default())
        .expect("nothing unread");
    assert!(imported.orphans.is_empty(), "{:?}", imported.orphans);
    Pack::from_bytes(bytes).expect("a pack")
}

#[test]
fn every_layer_is_checked_and_a_layer_that_changes_nothing_has_the_world_below_it() {
    let dir = Scratch::new("check");
    let path = world(
        &dir.0,
        &sample(),
        &[
            ("1999-12-sudden-season", Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n")),
            ("2000-01-dark-thaw", None),
            (
                "2000-02-shadows",
                Some("[[placement]]\nguid = 0x7A9B4002\nclass = 4000\ncell = 0xA9B40021\nat = [1.0, 2.0, 3.0]\nrotation = [1.0, 0.0, 0.0, 0.0]\n\n[[weenie]]\nclass = 11\nint = { Value = 5 }\n\n[[remove]]\nitem = \"quest nothing\"\n"),
            ),
            ("2000-03-darkness", None),
            ("2000-04-thorns", Some("[[weenie]]\nclass = 12\nint = { Value = 9 }\n")),
        ],
    );
    let f = empyrean_world_db::world::open(&path, None).expect("opened");
    assert!(
        f.changes(1) && !f.changes(2) && !f.changes(4) && f.changes(5),
        "only a layer with rows changes the world"
    );
    let checks = f.clone().check();
    assert_eq!(checks.len(), 6);
    assert!(
        checks[..3].iter().all(|l| l.errors().is_empty()),
        "{:?}",
        checks[1].errors()
    );
    // The third patch names a class nobody has, removes what nothing sets, and sets a value
    // already there; the one above it changes nothing and has its world.
    let third = checks[3].errors();
    assert!(
        third
            .iter()
            .any(|e| e == "spawn 0x7A9B4002: class 4000 is in no weenie"),
        "{third:?}"
    );
    assert!(
        third
            .iter()
            .any(|e| e.contains("nothing below or in this layer sets quest nothing")),
        "{third:?}"
    );
    assert!(checks[3].findings.iter().any(|x| x
        .to_string()
        .contains("weenie 11 int.Value: changes nothing below")));
    // Above it, what it broke stays broken, and is said where it broke.
    assert!(
        checks[4].problems.is_empty() && checks[5].problems.is_empty(),
        "{:?}",
        checks[5].problems
    );
    // Said for an editor, each thing is its layer's, of its item, and where it is written when
    // that is known; as JSON, the same.
    let (said, layers, quiet, errors) = super::check_said(f.clone());
    assert_eq!((layers, quiet, errors), (6, 5, 2));
    let no_op = said
        .iter()
        .find(|s| {
            s.text
                .contains("weenie 11 int.Value: changes nothing below")
        })
        .expect("the no-op");
    assert_eq!(
        (no_op.layer.as_str(), no_op.severity, no_op.item.as_deref()),
        ("2000-02-shadows", "warning", Some("weenie 11"))
    );
    assert!(no_op.at.is_some(), "{no_op:?}");
    let broken = said
        .iter()
        .find(|s| s.text == "spawn 0x7A9B4002: class 4000 is in no weenie")
        .expect("the broken spawn");
    assert_eq!(
        (broken.severity, broken.item.as_deref()),
        ("error", Some("spawn 0x7A9B4002"))
    );
    let json: serde_json::Value = serde_json::from_str(&no_op.json()).expect("JSON");
    assert_eq!(json["item"], "weenie 11");
    assert_eq!(json["severity"], "warning");
    assert!(json["file"].as_str().is_some_and(|f| f.ends_with(".toml")));
    assert!(json["line"].as_u64().is_some());
    let (lines, errors) = check_lines(f);
    assert_eq!(errors, 2, "{lines:?}");
    assert_eq!(
        lines.last().map(String::as_str),
        Some("6 layers, 5 with nothing to say; 2 errors")
    );
    // A patch row's own key is no change.
    assert!(
        !lines.iter().any(|l| l.contains("weenie 11 class")),
        "{lines:?}"
    );
    // The world up to the second patch builds; the third, which breaks a reference, doesn't, and
    // nor does any above it.
    content(&path, Some("2000-01-dark-thaw"), None, &[], None).expect("builds");
    let e = content(&path, None, None, &[], None).expect_err("refused");
    assert!(
        e.contains("nothing below or in this layer sets quest nothing"),
        "{e}"
    );
}

/// A world on disk whose patches list the era systems they turn on and off (`features.toml`): each
/// layer has its era's systems, switched by every patch up to it, in order, so a 2008 layer has
/// 2008's, not those of the era it last checkpointed in; Throne of Destiny's file starts the end of
/// retail's era, and with it the later data files. A layer's pack carries the systems its era's
/// table doesn't have as its rules' systems, which the server lays over the era's table under the
/// operator's `[era]` keys; a layer whose systems are its era's (the base) carries none, as a pack
/// from before dated systems carries none, and serves its era's table.
#[test]
fn each_layer_has_the_systems_its_patches_dates_give_it() {
    use dereth_primitives::ContainerEra;
    use empyrean_common::era::{EraConfiguration, EraExt as _, EraId};
    use empyrean_common::world_rules::WorldRules;
    use empyrean_content::pack::TableId;
    let dir = Scratch::new("dated-systems");
    let ids = [
        "2000-09-twilights-gleaming",
        "2005-07-throne-of-destiny",
        "2008-05-introductions",
        "2010-11-from-darkness-light",
    ];
    let path = world(&dir.0, &sample(), &ids.map(|id| (id, None)));
    let features = |id: &str, text: &str| {
        std::fs::write(dir.0.join("patches").join(id).join("features.toml"), text)
            .expect("written");
    };
    features(ids[0], "features_on = [\"trade\"]\n");
    features(
        ids[1],
        "features_on = [\"heritage_viamontian\"]\nfeatures_off = [\"swear_xp_cost\"]\nera = \"eor\"\n",
    );
    features(ids[3], "features_on = [\"luminance\", \"aetheria\"]\n");
    let f = empyrean_world_db::world::open(&path, None).expect("read");
    assert_eq!(
        f.eras(),
        [
            EraId::Launch,
            EraId::Launch,
            EraId::Eor,
            EraId::Eor,
            EraId::Eor
        ]
    );
    let on = |n: usize, name: &str| f.features(n).get(name).expect("a system");
    // Before a system's patch the world lacks it; from its patch on it has it.
    assert!(!on(0, "trade") && on(1, "trade") && on(3, "trade"));
    assert!(!on(1, "heritage_viamontian") && on(2, "heritage_viamontian"));
    assert!(on(1, "swear_xp_cost") && !on(3, "swear_xp_cost"));
    // The 2008 layer: in the end of retail's era, on the later data files, but without what came
    // later than it.
    assert_eq!(EraId::Eor.container_era(), ContainerEra::Modern);
    assert!(!on(3, "luminance") && !on(3, "aetheria"));
    assert!(on(4, "luminance") && on(4, "aetheria"));
    // A system no patch names is its era's.
    assert_eq!(on(3, "ratings"), EraId::Eor.features().ratings);

    let pack = |layer: &str| {
        let c = content(&path, Some(layer), None, &[], None).expect("builds");
        let p = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
        let rules = p.get::<WorldRules>(TableId::RULES, 1).expect("reads");
        (c.era, p.era(), rules)
    };
    let (era, pack_era, rules) = pack(ids[2]);
    assert_eq!((era, pack_era), (EraId::Eor, EraId::Eor));
    let rules = rules.expect("the systems its era's table doesn't have");
    assert_eq!(rules.features.get("luminance"), Some(&false));
    assert_eq!(rules.features.get("trade"), None, "the era's own");
    let config = EraConfiguration {
        profile: EraId::Eor,
        ..EraConfiguration::default()
    };
    let served = config.rules_over(Some(&rules)).expect("known systems");
    assert_eq!(served.features, f.features(3));
    // The operator's `[era]` keys still win.
    let mut operator = config.clone();
    operator.features.set("luminance", true);
    assert!(
        operator
            .rules_over(Some(&rules))
            .expect("known")
            .features
            .luminance
    );

    // The base's systems are its era's: no rules, and the era's table served.
    let (era, _, rules) = pack("base");
    assert_eq!((era, rules.as_ref()), (EraId::Launch, None));
    let launch = EraConfiguration {
        profile: EraId::Launch,
        ..EraConfiguration::default()
    };
    assert_eq!(
        launch.rules_over(rules.as_ref()).expect("known").features,
        EraId::Launch.rules().features
    );
}

/// `c`'s rows in the new folder `dir`, as a program that folds the layers itself hands them over:
/// the systems a month has by its date aren't among them.
pub(super) fn rows_in(dir: &Path, c: &WorldContent) {
    let mut c = c.clone();
    if let Some(rules) = &mut c.rules {
        rules.features.clear();
    }
    c.rules = c.rules.filter(|r| *r != Default::default());
    let files = empyrean_world_db::write(&c, default_stamp()).expect("written");
    empyrean_world_db::write_dir(dir, &files).expect("rows");
}

/// A month given as its rows makes the pack its layers make, to the last byte, with the systems
/// the months have switched by then; rows that aren't any, or are none, are refused.
#[test]
fn a_month_given_as_its_rows_is_the_month_its_layers_make() {
    let dir = Scratch::new("given-rows");
    let apple = "[[weenie]]\nclass = 11\nint = { Value = 9 }\n";
    let ids = [
        "2000-09-twilights-gleaming",
        "2005-07-throne-of-destiny",
        "2008-05-introductions",
    ];
    let world = world(
        &dir.0,
        &drawn(),
        &[
            (ids[0], Some(apple)),
            (ids[1], None),
            (ids[2], Some("[rules]\nformulas = { vitae = \"none\" }\n")),
        ],
    );
    let switched = |id: &str, text: &str| {
        let file = dir.0.join("patches").join(id).join("features.toml");
        std::fs::write(file, text).expect("written");
    };
    switched(ids[0], "features_on = [\"trade\"]\n");
    switched(ids[1], "era = \"eor\"\n");
    let given = |layer: &str, rows: &Path| {
        let f = empyrean_world_db::world::open_bare(&world, layer).expect("read");
        f.given(rows).map(|mut m| {
            empyrean_world_db::number(&mut m.content);
            m
        })
    };
    for layer in ["base", ids[0], ids[1]] {
        let folded = content(&world, Some(layer), None, &[], None).expect("builds");
        let rows = dir.0.join("rows").join(layer);
        rows_in(&rows, &folded);
        let given = given(layer, &rows).expect("read").content;
        let (given, folded) = (pack_of(&given).unwrap(), pack_of(&folded).unwrap());
        if given != folded {
            let read = |bytes| Pack::from_bytes(bytes).expect("reads");
            panic!("{layer}: {:?}", differences(&read(given), &read(folded)));
        }
    }
    let rows = dir.0.join("none");
    std::fs::create_dir_all(rows.join("weenie")).expect("a folder");
    let why = given("base", &rows).unwrap_err();
    assert!(why.contains("no rows"), "{why}");
    std::fs::write(rows.join("weenie/one.toml"), "[[wienie]]\nclass = 1\n").expect("written");
    let why = given("base", &rows).unwrap_err();
    assert!(why.contains("one.toml") && why.contains("wienie"), "{why}");
}

/// Has the first weenie of `c` sell `wares`, under a name of its own.
pub(super) fn sells(c: &mut WorldContent, wares: &[u32]) {
    use empyrean_content::models::world::{WeeniePropertiesCreateList, WeeniePropertiesString};
    let shop = &mut c.weenies[0];
    shop.weenie_properties_string = vec![WeeniePropertiesString {
        r#type: empyrean_entity::enums::PropertyString::Name.0,
        value: "Shopkeeper".into(),
        ..Default::default()
    }];
    let list = wares.iter().map(|&ware| WeeniePropertiesCreateList {
        weenie_class_id: ware,
        ..Default::default()
    });
    shop.weenie_properties_create_list = list.collect();
}

/// Rows that name what the month doesn't have are built and listed beside the pack; with the rows
/// as they were before a change, what the change added refuses the build, by the shop's name, and
/// what was missing already is counted. Rows without any make the pack they always did.
#[test]
fn rows_that_name_what_isnt_there_are_listed_and_refused_when_a_change_brought_it() {
    use super::{names, pack_at, run_build};
    let dir = Scratch::new("missing-names");
    let world = world(&dir.0, &drawn(), &[]);
    let whole = content(&world, Some("base"), None, &[], None).expect("builds");
    assert!(empyrean_world_db::refs::dangling(&whole).is_empty());
    let rows = |name: &str, wares: &[u32]| {
        let mut c = whole.clone();
        if !wares.is_empty() {
            sells(&mut c, wares);
        }
        let to = dir.0.join(name);
        rows_in(&to, &c);
        to
    };
    let (none, one, two) = (
        rows("none", &[]),
        rows("one", &[4001]),
        rows("two", &[4002, 4001]),
    );
    let pack = dir.0.join("world.pack");
    let list = dir.0.join("world.missing-names.txt");
    let build = |rows: &Path, unchanged: Option<&Path>| {
        let mut args = vec!["--world", world.to_str().unwrap(), "--layer", "base"];
        args.extend(["--rows", rows.to_str().unwrap()]);
        args.extend(["--out", pack.to_str().unwrap()]);
        if let Some(unchanged) = unchanged {
            args.extend(["--unchanged", unchanged.to_str().unwrap()]);
        }
        run_build(&args.into_iter().map(str::to_owned).collect::<Vec<_>>())
    };

    assert_eq!(build(&two, None), Ok(true));
    let listed = std::fs::read_to_string(&list).expect("a list");
    assert_eq!(listed.lines().count(), 2, "{listed}");
    assert!(listed.contains("(Shopkeeper) create_list[0]: class 4002 is in no weenie"));

    assert_eq!(build(&none, None), Ok(true));
    assert!(!list.exists(), "nothing is missing any more");
    let layers = pack_at(&world, "base", &whole, None).unwrap();
    assert_eq!(std::fs::read(&pack).unwrap(), layers.bytes());

    std::fs::remove_file(&pack).unwrap();
    assert_eq!(build(&two, Some(&one)), Ok(false));
    assert!(!pack.exists() && !list.exists());
    // What was there before and only moved down the shop's list isn't new.
    let read = |rows: &Path| names::month(&world, "base", rows);
    let missing = |rows: &Path| names::Missing::of(&read(rows).unwrap(), Some(|| read(&one)));
    let Err(names::Stop::NewNames(said)) = missing(&two) else {
        panic!("not refused");
    };
    assert_eq!(said.matches("is in no weenie").count(), 1, "{said}");
    assert!(
        said.contains("(Shopkeeper) create_list[0]: class 4002"),
        "{said}"
    );
    assert!(said.contains("1 more was missing before"), "{said}");
    assert_eq!(build(&one, Some(&one)), Ok(true));
    let c = read(&one).unwrap();
    let said = missing(&one).ok().unwrap().said(&c, &list);
    assert!(said.contains("as they did before"), "{said}");
    assert!(build(&one, Some(&dir.0.join("nowhere"))).is_err());
}

/// A patch's `features.toml` names only era systems, and switches each to what it isn't: a name
/// that is no system's and a system turned on that is on already are refused, naming the patch. A
/// world with no `features.toml` keeps every layer at its era's table.
#[test]
fn a_patch_switches_only_era_systems_and_only_to_what_they_are_not() {
    use empyrean_common::era::EraId;
    let dir = Scratch::new("dated-systems-refused");
    let ids = ["2000-09-twilights-gleaming", "2001-04-a-reign-of-stone"];
    let path = world(&dir.0, &sample(), &ids.map(|id| (id, None)));
    let f = empyrean_world_db::world::open(&path, None).expect("read");
    for n in 0..3 {
        assert_eq!(f.features(n), EraId::Launch.features(), "layer {n}");
    }
    let refused = |id: &str, text: &str| {
        let file = dir.0.join("patches").join(id).join("features.toml");
        std::fs::write(&file, text).expect("written");
        let e = empyrean_world_db::world::open(&path, None).expect_err("refused");
        std::fs::remove_file(&file).expect("removed");
        e
    };
    let e = refused(ids[0], "features_on = [\"fishing\"]\n");
    assert!(
        e.contains("2000-09-twilights-gleaming") && e.contains("fishing is no era system"),
        "{e}"
    );
    std::fs::write(
        dir.0.join("patches").join(ids[0]).join("features.toml"),
        "features_on = [\"trade\"]\n",
    )
    .expect("written");
    let e = refused(ids[1], "features_on = [\"trade\"]\n");
    assert!(
        e.contains("2001-04-a-reign-of-stone") && e.contains("trade is on already"),
        "{e}"
    );
    let e = refused(ids[1], "features_off = [\"housing\"]\n");
    assert!(e.contains("housing is off already"), "{e}");
}

#[test]
fn a_build_refuses_a_layer_that_breaks_a_reference_and_every_layer_above_it() {
    let dir = Scratch::new("refuse");
    let path = world(
        &dir.0,
        &sample(),
        &[
            (
                "1999-12-sudden-season",
                Some(
                    "[[placement]]
guid = 0x7A9B4002
class = 4000
cell = 0xA9B40021
at = [1.0, 2.0, 3.0]
rotation = [1.0, 0.0, 0.0, 0.0]
",
                ),
            ),
            ("2000-01-dark-thaw", None),
        ],
    );
    content(&path, Some("base"), None, &[], None).expect("the base builds");
    for layer in [Some("1999-12-sudden-season"), None] {
        let e = content(&path, layer, None, &[], None).expect_err("refused");
        assert_eq!(
            e,
            "1999-12-sudden-season: spawn 0x7A9B4002: class 4000 is in no weenie"
        );
    }
}

#[test]
fn a_world_built_at_a_layer_is_its_rows_pack_and_its_world_sql_builds_the_same_pack() {
    let dir = Scratch::new("build");
    let path = world(
        &dir.0,
        &sample(),
        &[(
            "1999-12-sudden-season",
            Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n"),
        )],
    );
    let base = content(&path, Some("base"), None, &[], None).expect("the base");
    let mut want = sample();
    empyrean_world_db::number(&mut want);
    let built = Pack::from_bytes(pack_of(&base).expect("a pack")).expect("reads");
    let original = Pack::from_bytes(pack_of(&want).expect("a pack")).expect("reads");
    assert_eq!(built.header().content_hash, original.header().content_hash);
    // The last layer's SQL builds its pack back, every record equal, ids aside.
    let last = content(&path, None, None, &[], None).expect("the last layer");
    assert!(last.weenies[1]
        .weenie_properties_int
        .iter()
        .any(|p| p.r#type == 19 && p.value == 5));
    let rebuilt = Pack::from_bytes(pack_of(&last).expect("a pack")).expect("reads");
    let found = differences(&rebuilt, &pack_from_sql(&last)).expect("compared");
    assert!(found.is_empty(), "{found:?}");
    let sql = crate::world_sql::write(&last).expect("the SQL");
    assert!(sql.world.starts_with(
        "-- A world folded from its rows, in ACE's schema (WorldBase.sql at 47edade3"
    ));
    assert!(sql.world.contains("INSERT INTO `weenie` (`class_Id`, `class_Name`, `type`, `last_Modified`)\nVALUES (10, 'chest', 1, '2005-02-09 10:00:00')"), "{}", sql.world);
}

#[test]
fn a_world_with_vital_recipes_writes_them_where_stock_ace_cant_read_them() {
    use empyrean_content::models::world::RecipeVitalRequirement;
    let mut c = sample();
    c.recipe_vital_requirements = vec![RecipeVitalRequirement {
        id: 7,
        health: 5,
        stamina: 0,
        mana: 0,
    }];
    empyrean_world_db::number(&mut c);
    let sql = crate::world_sql::write(&c).expect("the SQL");
    assert!(
        !sql.world.contains("INSERT INTO `recipe`"),
        "a vital recipe stays out of ACE's SQL"
    );
    assert!(sql.empyrean.contains("INSERT INTO `recipe` ("));
    assert!(sql
        .empyrean
        .contains("INSERT INTO `recipe_requirements_vital` VALUES (7,5,0,0);"));
    let original = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
    let found = differences(&original, &pack_from_sql(&c)).expect("compared");
    assert!(found.is_empty(), "{found:?}");
}

/// Divergence: V-server-quests, V-remembered-events
#[test]
fn a_world_that_counts_a_quest_for_the_server_says_so_where_ace_does_not_look() {
    use empyrean_content::server_marks::{RememberedEvent, ServerQuest};
    let mut c = sample();
    let marks = &mut c.marks;
    (marks.quests).insert("firstblade".to_owned(), ServerQuest::First);
    (marks.events).insert("thegate".to_owned(), RememberedEvent::ForGood);
    let sql = crate::world_sql::write(&c).expect("the SQL");
    assert!(!sql.world.contains("empyrean_server_marks"));
    assert!(sql
        .empyrean
        .contains("INSERT INTO `empyrean_server_marks` (`id`,`profile`) VALUES (1,"));
    let original = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
    let found = differences(&original, &pack_from_sql(&c)).expect("compared");
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(pack_from_sql(&c).count(TableId::SERVER_MARKS), 1);
}

#[test]
fn a_motion_past_a_signed_int_is_held_by_world_sqls_unsigned_column_and_builds_back() {
    use empyrean_content::models::world::{WeeniePropertiesEmote, WeeniePropertiesEmoteAction};
    let mut c = sample();
    c.weenies[0].weenie_properties_emote = vec![WeeniePropertiesEmote {
        category: 7,
        probability: 1.0,
        weenie_properties_emote_action: vec![
            WeeniePropertiesEmoteAction {
                r#type: 5,
                motion: Some(0x8000_003C),
                ..Default::default()
            },
            WeeniePropertiesEmoteAction {
                r#type: 5,
                order: 1,
                motion: Some(0x1300_0085),
                ..Default::default()
            },
        ],
        ..Default::default()
    }];
    empyrean_world_db::number(&mut c);
    let sql = crate::world_sql::write(&c).expect("the SQL");
    assert!(sql.world.contains("0x8000003C"));
    assert!(sql.world.contains("`motion` int unsigned DEFAULT NULL"));
    let original = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
    let found = differences(&original, &pack_from_sql(&c)).expect("compared");
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_placements_links_go_in_their_childrens_order_as_aces_writer_writes_them() {
    use empyrean_content::models::world::LandblockInstanceLink;
    let mut c = sample();
    let mut child = c.landblock_instances[0].clone();
    for guid in [0x7A9B_4003, 0x7A9B_4002] {
        child.guid = guid;
        c.landblock_instances.push(child.clone());
    }
    c.landblock_instances[0].landblock_instance_link = [0x7A9B_4003, 0x7A9B_4002]
        .map(|g| LandblockInstanceLink {
            child_guid: g,
            last_modified: default_stamp(),
            ..Default::default()
        })
        .to_vec();
    empyrean_world_db::number(&mut c);
    let links: Vec<u32> = c.landblock_instances[0]
        .landblock_instance_link
        .iter()
        .map(|l| l.child_guid)
        .collect();
    assert_eq!(links, [0x7A9B_4002, 0x7A9B_4003]);
    let original = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
    let found = differences(&original, &pack_from_sql(&c)).expect("compared");
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_checkpoints_own_references_to_nothing_are_its_sources_and_a_patchs_are_errors() {
    use empyrean_world_db::layers::{snapshot_of, CheckpointLayer, Folding, Layers, PatchLayer};
    let rows = |c: &WorldContent| {
        let mut files = empyrean_world_db::write(c, default_stamp()).expect("written");
        set_source(&mut files, "test-world", "r1").expect("a source");
        files
    };
    let base = sample();
    let mut later = sample();
    later.landblock_instances[0].weenie_class_id = 4000;
    let (snapshot, kinds) = snapshot_of(&rows(&later)).expect("a snapshot");
    let patch = BTreeMap::from([(
        "rows.toml".to_owned(),
        "[[placement]]\nguid = 0x7A9B4002\nclass = 4001\ncell = 0xA9B40021\nat = [1.0, 2.0, 3.0]\nrotation = [1.0, 0.0, 0.0, 0.0]\n".to_owned(),
    )]);
    let layers = Layers {
        base: rows(&base),
        patches: vec![
            PatchLayer {
                id: "2005-02-infiltration".into(),
                era: None,
                checkpoint: Some(Box::new(CheckpointLayer {
                    snapshot,
                    kinds,
                    drift: Vec::new(),
                })),
                ..Default::default()
            },
            PatchLayer {
                id: "2005-03-later".into(),
                era: None,
                packs: vec![("fixes".into(), patch)],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let folding = Folding::new(layers, base.era, default_stamp()).expect("read");
    let checks = folding.clone().check();
    assert!(
        checks.iter().all(|l| l
            .findings
            .iter()
            .all(|f| f.severity() != empyrean_world_db::layers::Severity::Error)),
        "{checks:?}"
    );
    let class = |n: u32| format!("spawn 0x7A9B4001: class {n} is in no weenie");
    assert_eq!(checks[1].inherited, [class(4000)]);
    assert!(checks[1].problems.is_empty(), "{:?}", checks[1].problems);
    assert_eq!(
        checks[2].problems,
        ["spawn 0x7A9B4002: class 4001 is in no weenie"]
    );
    // The checkpoint builds, what it brings no error; the patch that breaks a reference doesn't.
    let at = folding
        .clone()
        .checked_content_at(1)
        .expect("the checkpoint builds");
    assert!(at
        .landblock_instances
        .iter()
        .any(|i| i.weenie_class_id == 4000));
    let e = folding.checked_content_at(2).expect_err("refused");
    assert_eq!(
        e,
        "2005-03-later: spawn 0x7A9B4002: class 4001 is in no weenie"
    );
}

/// A named place whose class the world lacks, or whose class leads nowhere, is an error of the
/// layer that names it, once.
#[test]
fn a_named_place_that_leads_nowhere_is_said_once_where_it_is_named() {
    let dir = Scratch::new("named-places");
    let place = |name: &str, class: u32| {
        format!("[[poi]]\nname = \"{name}\"\nweenie_class_id = {class}\n\n")
    };
    let wrong = place("Night Club", 4000) + &place("Pantry", 12) + &place("Cellar", 10);
    let path = world(
        &dir.0,
        &sample(),
        &[
            ("1999-12-sudden-season", Some(&wrong)),
            (
                "2000-01-dark-thaw",
                Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n"),
            ),
        ],
    );
    let f = empyrean_world_db::world::open(&path, None).expect("opened");
    let (said, ..) = super::check_said(f);
    let errors: Vec<_> = said
        .iter()
        .filter(|s| s.severity == "error")
        .map(|s| (s.layer.as_str(), s.item.as_deref(), s.text.as_str()))
        .collect();
    let first = "1999-12-sudden-season";
    assert_eq!(
        errors,
        [
            (
                first,
                Some("poi night club"),
                "poi night club: class 4000 is in no weenie"
            ),
            (
                first,
                Some("poi pantry"),
                "poi pantry: class 12 has no Destination"
            ),
        ]
    );
}

/// `text` added to the end of the file at `path`.
pub(super) fn append(path: &Path, text: &str) {
    let mut s = std::fs::read_to_string(path).expect("read");
    s.push_str(text);
    std::fs::write(path, s).expect("written");
}

/// The synthetic source loot policy the content crate's tests use.
fn source_policy() -> empyrean_content::loot::SourceLootPolicy {
    empyrean_content::loot::SourceLootPolicy::from_json(include_bytes!(
        "../../../fixtures/source-loot/synthetic.json"
    ))
    .expect("the policy")
}

/// `sample()` under the source's loot: its policy, grouped treasure of type 99, and a drudge
/// whose death treasure is that type.
fn source_loot() -> WorldContent {
    use empyrean_content::loot::{GroupedTreasureDeath, SlotGroup};
    use empyrean_content::models::world::WeeniePropertiesDID;
    use empyrean_entity::enums::PropertyDataId;
    let mut c = sample();
    c.loot_policies = vec![source_policy()];
    c.grouped_treasure = vec![GroupedTreasureDeath {
        id: 1,
        treasure_type: 99,
        tier: 1,
        quality: 0.5,
        groups: [SlotGroup {
            chance: 50,
            min: 1,
            max: 2,
        }; 6],
    }];
    let mut drudge = weenie(13, "drudge");
    drudge.weenie_properties_did = vec![WeeniePropertiesDID {
        r#type: PropertyDataId::DeathTreasureType.0,
        value: 99,
        ..Default::default()
    }];
    c.weenies.push(drudge);
    empyrean_world_db::number(&mut c);
    c
}

/// ACE's death treasure of type `ty`, as a file of rows.
fn death_row(ty: u32) -> String {
    use empyrean_content::models::world::TreasureDeath;
    let c = WorldContent {
        treasure_death: vec![TreasureDeath {
            treasure_type: ty,
            tier: 1,
            item_chance: 100,
            item_min_amount: 1,
            item_max_amount: 2,
            last_modified: default_stamp(),
            ..Default::default()
        }],
        ..WorldContent::default()
    };
    let files = empyrean_world_db::write(&c, default_stamp()).expect("written");
    files[&format!("treasure_death/{ty}.toml")].clone()
}

/// The checks of a world under the source's loot with one patch of `rows` on it.
fn swapped(name: &str, rows: &str) -> Vec<empyrean_world_db::layers::LayerCheck> {
    let dir = Scratch::new(name);
    let path = world(
        &dir.0,
        &source_loot(),
        &[("1999-12-sudden-season", Some(rows))],
    );
    empyrean_world_db::world::open(&path, None)
        .expect("opened")
        .check()
}

#[test]
fn a_layer_that_swaps_loot_to_aces_does_all_three_parts_at_once_and_each_part_alone_is_an_error() {
    let policy = "[[remove]]\nitems = [\"loot-policy\"]\n";
    let grouped = "[[remove]]\nitems = [\"grouped-treasure 99\"]\n";
    let both = "[[remove]]\nitems = [\"loot-policy\", \"grouped-treasure 99\"]\n";
    let death = death_row(99);
    // All three at once: the swap, reported, and no error.
    let checks = swapped("swap", &format!("{both}\n{death}"));
    assert!(checks[0].errors().is_empty(), "{:?}", checks[0].errors());
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    assert_eq!(
        checks[1].reports,
        ["the loot becomes ACE's: the source's loot-policy goes, 1 grouped-treasure go and 1 death-treasure come"]
    );
    let errors = |rows: &str, name: &str| swapped(name, rows)[1].errors();
    // The policy alone leaves grouped treasure with none.
    let e = errors(policy, "policy");
    assert!(
        e.iter().any(|x| x.starts_with(
            "loot-policy: the world has none, so its loot is ACE's, and still has 1 grouped-treasure"
        )),
        "{e:?}"
    );
    // The removals alone, under the source's loot: and the drudge's treasure is now nothing.
    let e = errors(grouped, "grouped");
    assert!(
        e.iter()
            .any(|x| x.starts_with("grouped-treasure 99: removed while the loot is the source's")),
        "{e:?}"
    );
    assert!(
        e.contains(&"weenie 13 did.DeathTreasureType: treasure type 99 is in no death-treasure or grouped-treasure".to_owned()),
        "{e:?}"
    );
    // The new rows alone: a type both ACE's death treasure and the source's grouped treasure.
    let e = errors(&death, "death");
    assert_eq!(
        e,
        ["death-treasure 99 and grouped-treasure 99: a treasure type is ACE's death treasure or the source's grouped treasure, not both"]
    );
    // The removals and the new rows, the policy kept.
    let e = errors(&format!("{grouped}\n{death}"), "kept");
    assert!(
        e.iter()
            .any(|x| x.starts_with("grouped-treasure 99: removed while the loot is the source's")),
        "{e:?}"
    );
    // The policy and the removals, no new rows.
    let e = errors(both, "norows");
    assert!(
        e.iter()
            .any(|x| x.starts_with("loot-policy: the swap to ACE's loot adds no death-treasure")),
        "{e:?}"
    );
    // A build of a half-made swap is refused; of the whole swap, it is ACE's loot.
    let dir = Scratch::new("swap-build");
    let path = world(
        &dir.0,
        &source_loot(),
        &[("1999-12-sudden-season", Some(policy))],
    );
    let e = content(&path, None, None, &[], None).expect_err("refused");
    assert!(e.contains("loot-policy: the world has none"), "{e}");
    let dir = Scratch::new("swap-built");
    let path = world(
        &dir.0,
        &source_loot(),
        &[("1999-12-sudden-season", Some(&format!("{both}\n{death}")))],
    );
    let c = content(&path, None, None, &[], None).expect("the swap builds");
    assert!(c.loot_policies.is_empty() && c.grouped_treasure.is_empty());
    assert_eq!(c.treasure_death.len(), 1);
    pack_of(&c).expect("a pack");
}

#[test]
fn a_checkpoint_whose_source_loot_is_aces_is_the_swap_and_is_reported_not_an_error() {
    use empyrean_world_db::layers::{snapshot_of, CheckpointLayer, Folding, Layers, PatchLayer};
    let rows = |c: &WorldContent| {
        let mut files = empyrean_world_db::write(c, default_stamp()).expect("written");
        set_source(&mut files, "test-world", "r1").expect("a source");
        files
    };
    let base = source_loot();
    // The checkpoint's source: ACE's loot, its drudge's treasure ACE's type 5.
    let mut later = source_loot();
    later.loot_policies.clear();
    later.grouped_treasure.clear();
    later.treasure_death = vec![empyrean_content::models::world::TreasureDeath {
        treasure_type: 5,
        tier: 1,
        last_modified: default_stamp(),
        ..Default::default()
    }];
    later.weenies[3].weenie_properties_did[0].value = 5;
    let (snapshot, kinds) = snapshot_of(&rows(&later)).expect("a snapshot");
    let layers = Layers {
        base: rows(&base),
        patches: vec![PatchLayer {
            id: "2005-02-infiltration".into(),
            era: None,
            checkpoint: Some(Box::new(CheckpointLayer {
                snapshot,
                kinds,
                drift: Vec::new(),
            })),
            ..Default::default()
        }],
        ..Default::default()
    };
    let checks = Folding::new(layers, base.era, default_stamp())
        .expect("read")
        .check();
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    assert!(checks[1].inherited.is_empty(), "{:?}", checks[1].inherited);
    assert_eq!(
        checks[1].reports,
        ["the loot becomes ACE's: the source's loot-policy goes, 1 grouped-treasure go and 1 death-treasure come"]
    );
}

/// Weenie `class` of type `ty`, a generator row for each of `generators` (its id and where it
/// creates), and its treasure properties of `did` (each a property and its type).
fn treasure_weenie(class: u32, ty: u32, generators: &[(u32, u32)], did: &[(u16, u32)]) -> Weenie {
    use empyrean_content::models::world::{WeeniePropertiesDID, WeeniePropertiesGenerator};
    let mut w = weenie(class, "holder");
    w.r#type = i32::try_from(ty).expect("a weenie type");
    w.weenie_properties_generator = generators
        .iter()
        .map(|&(id, where_create)| WeeniePropertiesGenerator {
            weenie_class_id: id,
            where_create,
            probability: -1.0,
            init_create: 1,
            max_create: 1,
            when_create: 2,
            ..Default::default()
        })
        .collect();
    w.weenie_properties_did = did
        .iter()
        .map(|&(r#type, value)| WeeniePropertiesDID {
            r#type,
            value,
            ..Default::default()
        })
        .collect();
    w
}

/// The rows of `c` written to `file`, for a patch.
fn rows_of(c: &WorldContent, file: &str) -> String {
    empyrean_world_db::write(c, default_stamp()).expect("written")[file].clone()
}

/// The generator flag of a treasure generator that fills its own container (`ContainTreasure`).
const CONTAIN_TREASURE: u32 = 72;

/// `base` as a world in `dir` with a patch of each of `patches`, and its checks.
fn checked(
    dir: &Scratch,
    base: &WorldContent,
    patches: &[(&str, Option<&str>)],
) -> (PathBuf, Vec<empyrean_world_db::layers::LayerCheck>) {
    let path = world(&dir.0, base, patches);
    let checks = empyrean_world_db::world::open(&path, None)
        .expect("opened")
        .check();
    (path, checks)
}

#[test]
fn a_swap_that_drops_the_type_a_chests_treasure_generator_names_fails_and_bringing_it_passes() {
    use empyrean_entity::enums::WeenieType;
    let mut base = source_loot();
    let mut chest_type = base.grouped_treasure[0].clone();
    chest_type.treasure_type = 98;
    base.grouped_treasure.push(chest_type);
    base.weenies.push(treasure_weenie(
        14,
        WeenieType::Chest.0,
        &[(98, CONTAIN_TREASURE)],
        &[],
    ));
    // A class of the same number: a treasure generator's id is a treasure type all the same.
    base.weenies.push(weenie(98, "lantern"));
    empyrean_world_db::number(&mut base);
    let swap =
        "[[remove]]\nitems = [\"loot-policy\", \"grouped-treasure 98\", \"grouped-treasure 99\"]\n";
    // The swap brings the drudge's type and not the chest's: the chest names nothing.
    let dir = Scratch::new("chest-swap");
    let rows = format!("{swap}\n{}", death_row(99));
    let (path, checks) = checked(&dir, &base, &[("1999-12-sudden-season", Some(&rows))]);
    assert!(checks[0].errors().is_empty(), "{:?}", checks[0].errors());
    let broken = "weenie 14 generator[0]: treasure type 98 is in no death-treasure, grouped-treasure or wielded-treasure";
    assert_eq!(checks[1].errors(), [broken]);
    let e = content(&path, None, None, &[], None).expect_err("refused");
    assert_eq!(e, format!("1999-12-sudden-season: {broken}"));
    // The swap that brings the chest's type too passes, and builds.
    let dir = Scratch::new("chest-swap-whole");
    let rows = format!("{swap}\n{}\n{}", death_row(99), death_row(98));
    let (path, checks) = checked(&dir, &base, &[("1999-12-sudden-season", Some(&rows))]);
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    content(&path, None, None, &[], None).expect("builds");
}

#[test]
fn a_treasure_generator_naming_a_treasure_type_that_is_no_class_passes() {
    use empyrean_entity::enums::WeenieType;
    // The chest's rows name the grouped type 99 and the wielded type 3, neither a class; a row
    // that makes no treasure still names a class.
    let mut chest = WorldContent {
        weenies: vec![treasure_weenie(
            1_000_000,
            WeenieType::Chest.0,
            &[(99, CONTAIN_TREASURE), (3, CONTAIN_TREASURE), (4000, 1)],
            &[],
        )],
        ..WorldContent::default()
    };
    empyrean_world_db::number(&mut chest);
    let rows = rows_of(&chest, "weenie/1000000.toml");
    let dir = Scratch::new("chest-types");
    let (_, checks) = checked(
        &dir,
        &source_loot(),
        &[("1999-12-sudden-season", Some(&rows))],
    );
    assert_eq!(
        checks[1].errors(),
        ["weenie 1000000 generator[2]: class 4000 is in no weenie"]
    );
    chest.weenies[0].weenie_properties_generator.pop();
    let rows = rows_of(&chest, "weenie/1000000.toml");
    let dir = Scratch::new("chest-types-built");
    let (path, checks) = checked(
        &dir,
        &source_loot(),
        &[("1999-12-sudden-season", Some(&rows))],
    );
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    content(&path, None, None, &[], None).expect("builds");
}

#[test]
fn a_layer_that_drops_the_type_a_weenies_death_or_wielded_treasure_names_fails_and_bringing_it_back_passes(
) {
    use empyrean_entity::enums::{PropertyDataId, WeenieType};
    let mut base = source_loot();
    base.weenies.push(treasure_weenie(
        15,
        WeenieType::Creature.0,
        &[],
        &[(PropertyDataId::WieldedTreasureType.0, 3)],
    ));
    empyrean_world_db::number(&mut base);
    // A swap that brings a type, but not the drudge's.
    let swap = "[[remove]]\nitems = [\"loot-policy\", \"grouped-treasure 99\"]\n";
    let dir = Scratch::new("death-swap");
    let rows = format!("{swap}\n{}", death_row(97));
    let (_, checks) = checked(&dir, &base, &[("1999-12-sudden-season", Some(&rows))]);
    assert_eq!(
        checks[1].errors(),
        ["weenie 13 did.DeathTreasureType: treasure type 99 is in no death-treasure or grouped-treasure"]
    );
    let dir = Scratch::new("death-swap-whole");
    let rows = format!("{swap}\n{}", death_row(99));
    let (_, checks) = checked(&dir, &base, &[("1999-12-sudden-season", Some(&rows))]);
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    // The wielded type goes, and comes back a layer later.
    let wielded = rows_of(&sample(), "treasure_wielded/00003.toml");
    let dir = Scratch::new("wielded-back");
    let (_, checks) = checked(
        &dir,
        &base,
        &[
            (
                "1999-12-sudden-season",
                Some("[[remove]]\nitems = [\"wielded-treasure 3\"]\n"),
            ),
            ("2000-01-dark-thaw", Some(&wielded)),
        ],
    );
    assert_eq!(
        checks[1].errors(),
        ["weenie 15 did.WieldedTreasureType: treasure type 3 is in no wielded-treasure"]
    );
    assert!(checks[2].errors().is_empty(), "{:?}", checks[2].errors());
}

#[test]
fn under_the_infiltration_loot_rules_a_chest_needs_the_profile_it_rolls_and_a_creature_the_one_it_names(
) {
    use empyrean_content::models::world::TreasureDeath;
    use empyrean_entity::enums::{PropertyDataId, WeenieType};
    // Under the Infiltration era's loot rules a chest's 4 rolls as 6; a creature's 4 is its own.
    let mut base = sample();
    base.treasure_death = [4, 6]
        .into_iter()
        .map(|ty| TreasureDeath {
            treasure_type: ty,
            tier: 1,
            last_modified: default_stamp(),
            ..Default::default()
        })
        .collect();
    base.weenies.push(treasure_weenie(
        14,
        WeenieType::Chest.0,
        &[(4, CONTAIN_TREASURE)],
        &[],
    ));
    base.weenies.push(treasure_weenie(
        15,
        WeenieType::Creature.0,
        &[],
        &[(PropertyDataId::DeathTreasureType.0, 4)],
    ));
    empyrean_world_db::number(&mut base);
    let rules = "[[rules]]\nloot_rules = \"infiltration\"\n";
    let errors = |name: &str, rows: &str| {
        let dir = Scratch::new(name);
        let (_, checks) = checked(&dir, &base, &[("1999-12-sudden-season", Some(rows))]);
        checks[1].errors()
    };
    let chest = "weenie 14 generator[0]: treasure type 4 is in no death-treasure, grouped-treasure or wielded-treasure";
    let creature = "weenie 15 did.DeathTreasureType: treasure type 4 is in no death-treasure or grouped-treasure";
    assert_eq!(
        errors("rolls-6", &format!("{rules}\n[[remove]]\nitems = [\"death-treasure 6\"]\n")),
        ["weenie 14 generator[0]: treasure type 4 (rolled as 6 under the era's loot rules) is in no death-treasure, grouped-treasure or wielded-treasure"]
    );
    assert_eq!(
        errors(
            "rolls-4",
            &format!("{rules}\n[[remove]]\nitems = [\"death-treasure 4\"]\n")
        ),
        [creature]
    );
    // Under the era's own rules nothing moves, and both name 4.
    assert_eq!(
        errors("launch-4", "[[remove]]\nitems = [\"death-treasure 4\"]\n"),
        [chest, creature]
    );
}

/// A data file of `data_set` in `dir`, named `name`, at `iteration`, holding the records `ids`.
fn dat(dir: &Path, name: &str, data_set: u32, iteration: u32, ids: &[u32]) {
    let records: Vec<(u32, Vec<u8>)> = ids.iter().map(|&id| (id, b"a record".to_vec())).collect();
    dat_of(dir, name, data_set, iteration, &records);
}

/// A data file of `data_set` in `dir`, named `name`, at `iteration`, holding `records`.
pub(super) fn dat_of(
    dir: &Path,
    name: &str,
    data_set: u32,
    iteration: u32,
    records: &[(u32, Vec<u8>)],
) {
    use dereth_dat::{DatWriter, MemoryFile, ITERATION_LIST};
    use dereth_primitives::DataId;
    std::fs::create_dir_all(dir).expect("a folder");
    // Built in memory and written once, in small blocks: a whole cell file holds the land of
    // every landblock.
    let path = dir.join(name);
    let bytes = MemoryFile::default();
    let mut w = DatWriter::create_in(
        path.clone(),
        Box::new(bytes.clone()),
        0x40,
        data_set,
        0,
        0x400 + 0x40 * 1024,
    )
    .expect("created");
    for (id, record) in records {
        w.save(DataId(*id), record, 1, iteration, 1).expect("saved");
    }
    let list: Vec<u32> = (1..=iteration).collect();
    w.save(
        ITERATION_LIST,
        &dereth_dat::iteration::encode(&list),
        1,
        0,
        1,
    )
    .expect("its iterations");
    drop(w);
    std::fs::write(&path, bytes.bytes()).expect("written");
}

/// `sample()` with its chest drawn by a setup and an icon.
pub(super) fn drawn() -> WorldContent {
    use empyrean_content::models::world::WeeniePropertiesDID;
    use empyrean_entity::enums::PropertyDataId;
    let mut c = sample();
    c.weenies[0].weenie_properties_did = [
        (PropertyDataId::Setup, 0x0200_0001),
        (PropertyDataId::Icon, 0x0600_0001),
    ]
    .map(|(t, value)| WeeniePropertiesDID {
        r#type: t.0,
        value,
        ..Default::default()
    })
    .to_vec();
    empyrean_world_db::number(&mut c);
    c
}

#[test]
fn a_layer_naming_a_record_its_data_files_lack_fails_and_a_layer_whose_files_are_unknown_says_so() {
    use dereth_dat::container::{CELL_DATFILE, PORTAL_DATFILE};
    let dir = Scratch::new("closure");
    let path = world(
        &dir.0,
        &drawn(),
        &[
            // Names an icon no file of its iteration has.
            (
                "1999-12-sudden-season",
                Some("[[weenie]]\nclass = 12\ndid = { Icon = 0x06000009 }\n"),
            ),
            // Its portal is a later one, without the chest's icon.
            ("2000-01-dark-thaw", None),
            // Its portal isn't among the files given.
            ("2000-02-shadows", None),
            // Names no iteration.
            (
                "2000-03-darkness",
                Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n"),
            ),
        ],
    );
    append(
        &path,
        "\n[land]\nportal_iteration = 1\ncell_iteration = 1\n",
    );
    let patch = |id: &str| dir.0.join("patches").join(id).join("patch.toml");
    append(
        &patch("1999-12-sudden-season"),
        "status = \"written\"\nportal_iteration = 1\ncell_iteration = 1\n",
    );
    append(
        &patch("2000-01-dark-thaw"),
        "status = \"written\"\nportal_iteration = 2\n",
    );
    append(&patch("2000-02-shadows"), "portal_iteration = 3\n");
    let dats = dir.0.join("dats");
    dat(
        &dats.join("first"),
        "client_portal.dat",
        PORTAL_DATFILE,
        1,
        &[0x0200_0001, 0x0600_0001],
    );
    dat(
        &dats.join("first"),
        "client_cell_1.dat",
        CELL_DATFILE,
        1,
        &[0xA9B4_FFFF],
    );
    dat(
        &dats.join("later"),
        "client_portal.dat",
        PORTAL_DATFILE,
        2,
        &[0x0200_0001, 0x0600_0009],
    );
    let given = [dats.clone()];
    let checks = super::open(&path, None, &given).expect("opened").check();
    assert!(
        checks[0].errors().is_empty() && checks[0].inherited.is_empty(),
        "{checks:?}"
    );
    assert_eq!(
        checks[1].errors(),
        ["portal 0x06000009: in no portal file of iteration 1 (named by weenie 12 did.Icon)"]
    );
    // What the files below held and the layer's lack is the layer's; what they lacked was said.
    assert_eq!(
        checks[2].errors(),
        ["portal 0x06000001: in no portal file of iteration 2 (named by weenie 10 did.Icon)"]
    );
    assert_eq!(
        checks[2].reports,
        ["closure of cell records not checked: the layer names no cell iteration"]
    );
    assert!(checks[3].errors().is_empty(), "{:?}", checks[3].errors());
    assert_eq!(
        checks[3].reports,
        [
            "closure of portal records not checked: no portal file of iteration 3 among the data files given",
            "closure of cell records not checked: the layer names no cell iteration",
        ]
    );
    assert_eq!(
        checks[4].reports,
        ["closure not checked: the layer names none of its data files' iterations"]
    );
    let (lines, errors) = check_lines(super::open(&path, None, &given).expect("opened"));
    assert_eq!(errors, 2, "{lines:?}");
    // Without data files, closure isn't checked; a build with them is refused.
    let (lines, errors) = check_lines(super::open(&path, None, &[]).expect("opened"));
    assert_eq!(errors, 0, "{lines:?}");
    content(&path, None, None, &[], None).expect("builds");
    let e = content(&path, None, None, &given, None).expect_err("refused");
    assert!(e.contains("2000-01-dark-thaw: portal 0x06000001"), "{e}");
}

/// A portal file's spell table of `spells` and the sets `sets`, each set of the first spell.
fn spell_table(spells: &[u32], sets: &[u32]) -> Vec<u8> {
    let count = |n: usize| u32::try_from(n).expect("few");
    let mut words = vec![0x0E00_000E, 0x0020_0000 | count(spells.len())];
    for &id in spells {
        words.extend([id, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 8, id]);
        words.extend([0; 17]);
    }
    words.push(0x0300_0000 | count(sets.len()));
    for &set in sets {
        words.extend([set, 1, 2, 1, spells[0]]);
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// A portal file's skill table of `skills`, none of them with a name.
fn skill_table(skills: &[u32]) -> Vec<u8> {
    let count = u32::try_from(skills.len()).expect("few");
    let mut words = vec![0x0E00_0004, 0x0020_0000 | count];
    for &id in skills {
        words.push(id);
        words.extend([0; 20]);
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// A month's spell and skill tables have the spells its things cast, the sets its armor is of and
/// the skills its weapons use: one they lack is said once, in the month that first names it.
#[test]
fn a_layer_naming_a_spell_a_set_or_a_skill_its_months_tables_lack_says_who_names_it() {
    use dereth_dat::container::PORTAL_DATFILE;
    let dir = Scratch::new("closure-spells");
    let path = world(
        &dir.0,
        &drawn(),
        &[
            (
                "1999-12-sudden-season",
                Some(
                    "[[spell]]\nid = 8\nname = \"Bolt\"\n\n\
                     [[weenie]]\nclass = 12\ndid = { Spell = 7, ItemSkillLimit = 45 }\n\
                     int = { WeaponSkill = 44, EquipmentSetId = 5, WieldRequirements = 2, \
                     WieldSkillType = 46 }\nspell_book = { 8 = 2.0 }\n\n\
                     [[weenie]]\nclass = 1000013\nname = \"sword\"\ntype = \"MeleeWeapon\"\ndid = { Spell = 1 }\n\
                     int = { WeaponSkill = 34, EquipmentSetId = 4, WieldRequirements = 7, \
                     WieldSkillType = 1 }\n",
                ),
            ),
            ("2000-01-dark-thaw", None),
        ],
    );
    append(&path, "\n[land]\nportal_iteration = 1\n");
    for id in ["1999-12-sudden-season", "2000-01-dark-thaw"] {
        append(
            &dir.0.join("patches").join(id).join("patch.toml"),
            "status = \"written\"\nportal_iteration = 1\n",
        );
    }
    let dats = dir.0.join("dats");
    let portal = |records: &[(u32, Vec<u8>)]| {
        let drawn = [0x0200_0001, 0x0600_0001].map(|id| (id, b"a record".to_vec()));
        let all = [&drawn[..], records].concat();
        dat_of(&dats, "client_portal.dat", PORTAL_DATFILE, 1, &all);
        super::open(&path, None, std::slice::from_ref(&dats))
            .expect("opened")
            .check()
    };
    let checks = portal(&[
        (0x0E00_0004, skill_table(&[34])),
        (0x0E00_000E, spell_table(&[1, 2], &[4])),
    ]);
    let lacks = |what: &str, by: &str| {
        format!("{what}: not in the portal file of iteration 1 (named by weenie 12 {by})")
    };
    assert_eq!(
        checks[1].errors(),
        [
            lacks("spell 7", "did.Spell"),
            lacks("spell 8", "spell_book and 1 more"),
            lacks("spell set 5", "int.EquipmentSetId"),
            lacks("skill 44", "int.WeaponSkill"),
            lacks("skill 45", "did.ItemSkillLimit"),
            lacks("skill 46", "int.WieldSkillType"),
        ]
    );
    assert!(checks[2].errors().is_empty(), "{:?}", checks[2].errors());
    // With all it names, or without the tables, there is nothing to say.
    let whole = portal(&[
        (0x0E00_0004, skill_table(&[34, 44, 45, 46])),
        (0x0E00_000E, spell_table(&[1, 7, 8], &[4, 5])),
    ]);
    assert!(whole[1].errors().is_empty(), "{:?}", whole[1].errors());
    let none = portal(&[]);
    assert!(none[1].errors().is_empty(), "{:?}", none[1].errors());
}

/// A world served on a land names no iterations: given the land's overlay, every layer is checked
/// against the AC1 files it was made over with the overlay over them, the land's own records held
/// and a record in neither named as missing from the land; without it, closure isn't checked.
#[test]
fn a_world_on_a_land_is_checked_against_the_files_under_it_with_the_land_over_them() {
    use dereth_dat::container::{CELL_DATFILE, PORTAL_DATFILE};
    use dereth_dat::overlay::{OverlayDir, OverlayWriter};
    use dereth_dat::{DatFile, ModernDat};
    use dereth_primitives::DataId;
    let dir = Scratch::new("closure-land");
    let path = world(
        &dir.0,
        &drawn(),
        &[(
            "1999-12-sudden-season",
            Some(
                "[[weenie]]\nclass = 12\ndid = { Icon = 0x06000009 }\n\n\
                 [[weenie]]\nclass = 11\ndid = { Icon = 0x06000007 }\n",
            ),
        )],
    );
    append(
        &dir.0.join("patches/1999-12-sudden-season/patch.toml"),
        "status = \"written\"\n",
    );
    let dats = dir.0.join("dats");
    dat(
        &dats,
        "client_portal.dat",
        PORTAL_DATFILE,
        1,
        &[0x0200_0001, 0x0600_0001],
    );
    dat(&dats, "client_cell_1.dat", CELL_DATFILE, 1, &[0xA9B4_FFFF]);
    // The land: an overlay over that portal holding the icon the patch names.
    let land = dir.0.join("land");
    std::fs::create_dir_all(&land).expect("a folder");
    let base = DatFile::open(&dats.join(ModernDat::Portal.file_name())).expect("the portal");
    let folder = OverlayDir::new(&land).expect("an overlay folder");
    let mut w = OverlayWriter::open_or_create(
        &folder.container(ModernDat::Portal),
        &base,
        "client_portal.dat",
        "a land",
        1,
    )
    .expect("the overlay");
    w.save(&base, DataId(0x0600_0009), b"a record", 1, 2, 1)
        .expect("the icon");
    w.flush(1).expect("flushed");
    drop(w);
    let given = [dats.clone()];
    let checks = empyrean_world_db::world::open(&path, None)
        .expect("opened")
        .with_dats(
            empyrean_world_db::closure::Dats::scan(&given)
                .expect("scanned")
                .with_land(&land),
        )
        .check();
    assert!(checks[0].errors().is_empty(), "{checks:?}");
    assert!(checks[0].reports.is_empty(), "{:?}", checks[0].reports);
    assert_eq!(
        checks[1].errors(),
        ["portal 0x06000007: in no portal file of the land (named by weenie 11 did.Icon)"]
    );
    // The same world without its land names files it can't check.
    let checks = super::open(&path, None, &given).expect("opened").check();
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    assert_eq!(
        checks[1].reports,
        ["closure not checked: the layer names none of its data files' iterations"]
    );
}

/// The landblock [`flat_world`] makes, and its land's height.
const FLAT: u16 = 0xA9B4;
const GROUND: f32 = 20.0;

/// A pillar: a sphere 2 m across resting on the ground.
const PILLAR: u32 = 0x0200_0002;

/// The server's world on `FakeDats`, landblock [`FLAT`] flat land at [`GROUND`], with a person's
/// body (a sphere 1 m across on its base) and a pillar ([`PILLAR`]) standing at `pillar`.
fn flat_world(pillar: [f32; 2]) -> empyrean_world::World {
    use dereth_physics::geom::Sphere;
    use dereth_physics::SetupGeometry;
    use dereth_primitives::{CellId, Frame, LandblockId, Position, Quat, Vec3};
    use empyrean_world::physics::phys_ext;
    let mut w = super::standing::world_of(
        empyrean_dat::FakeDats::new()
            .build()
            .expect("the fake files"),
    );
    phys_ext::use_land_source(
        &mut w,
        std::sync::Arc::new(empyrean_dat::physics::flat_land_source(
            &[LandblockId(FLAT)],
            10,
        )),
    );
    phys_ext::load_landblock(&mut w, FLAT);
    let sphere = |r: f32| SetupGeometry {
        spheres: vec![Sphere::new(Vec3::new(0.0, 0.0, r), r)],
        sorting_sphere: Sphere::new(Vec3::new(0.0, 0.0, r), 2.0 * r),
        step_up_height: 0.3,
        step_down_height: 0.3,
        radius: r,
        height: 2.0 * r,
        ..SetupGeometry::default()
    };
    phys_ext::register_setup(&mut w, super::standing::BODY, sphere(0.5));
    phys_ext::register_setup(&mut w, PILLAR, sphere(1.0));
    let h = phys_ext::make_object(&mut w, PILLAR, 0x7000_0001, false);
    let at = Position::new(
        CellId(u32::from(FLAT) << 16 | land_cell(pillar)),
        Frame::new(Vec3::new(pillar[0], pillar[1], GROUND), Quat::IDENTITY),
    );
    assert!(phys_ext::enter_world(&mut w, h, &at), "the pillar stands");
    w
}

/// The land cell of a landblock a point is in.
fn land_cell(at: [f32; 2]) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (x, y) = ((at[0] / 24.0) as u32, (at[1] / 24.0) as u32);
    x * 8 + y + 1
}

/// The point `at` of landblock [`FLAT`]: its land cell and the point.
fn on_flat(at: [f32; 3]) -> (u32, [f32; 3]) {
    (u32::from(FLAT) << 16 | land_cell([at[0], at[1]]), at)
}

/// `world check --report` lists every place the world sends a player as tried on its land, those
/// where a person stands too, in one JSON document: each with its verdict, the nearest place a
/// person stands where it isn't one, and every row that sends a player there with where it is
/// written; a row a patch changes is the patch's, its pack's and its file's, at its line.
#[test]
fn the_report_lists_every_destination_tried_with_its_verdict_and_the_rows_that_send_a_player_there()
{
    use empyrean_content::models::world::{WeeniePropertiesEmote, WeeniePropertiesEmoteAction};
    use empyrean_entity::enums::EmoteType;
    let dir = Scratch::new("standing-report");
    let stood = on_flat([100.0, 100.0, GROUND]);
    let under = on_flat([110.0, 100.0, GROUND - 1.0]);
    let high = on_flat([100.0, 110.0, GROUND + 6.0]);
    let pillar = [90.0, 100.0];
    let in_pillar = on_flat([90.3, 100.0, GROUND]);
    // The base: portal 20 (placed) sending its user somewhere the patch moves, and portal 21
    // (placed by nothing) sending them where a person stands.
    let mut base = sample();
    base.weenies
        .push(portal_to(20, 0xA9B4_0021, [12.0, 12.0, GROUND]));
    base.weenies.push(portal_to(21, stood.0, stood.1));
    base.landblock_instances
        .push(placed(0x7A9B_4002, 20, 0xA9B4_0021, [20.0, 20.0, GROUND]));
    empyrean_world_db::number(&mut base);
    // The patch: portal 20 to where a person stands; a portal under the ground and one in the
    // air; a weenie whose emote teleports a player into the pillar.
    let mut own = WorldContent::default();
    own.weenies.push(portal_to(1_000_002, under.0, under.1));
    own.weenies.push(portal_to(1_000_003, high.0, high.1));
    let mut guide = weenie(1_000_004, "guide");
    guide.weenie_properties_emote = vec![WeeniePropertiesEmote {
        category: 7,
        probability: 1.0,
        weenie_properties_emote_action: vec![WeeniePropertiesEmoteAction {
            r#type: u32::try_from(EmoteType::TeleportTarget.0).expect("a type"),
            obj_cell_id: Some(in_pillar.0),
            origin_x: Some(in_pillar.1[0]),
            origin_y: Some(in_pillar.1[1]),
            origin_z: Some(in_pillar.1[2]),
            angles_w: Some(1.0),
            ..Default::default()
        }],
        ..Default::default()
    }];
    own.weenies.push(guide);
    empyrean_world_db::number(&mut own);
    let moved = format!(
        "[[weenie]]\nclass = 20\n\n[weenie.position]\nDestination = {{ cell = {:#010X}, at = [{:.1}, {:.1}, {:.1}], rotation = [1.0, 0.0, 0.0, 0.0] }}\n",
        stood.0, stood.1[0], stood.1[1], stood.1[2]
    );
    let rows = [
        moved,
        rows_of(&own, "weenie/1000002.toml"),
        rows_of(&own, "weenie/1000003.toml"),
        rows_of(&own, "weenie/1000004.toml"),
    ]
    .join("\n");
    // A later patch renames portal 20 and the guide: where they send a player is still the first
    // patch's word.
    let renamed = "[[weenie]]\nclass = 20\n\n[weenie.string]\nName = \"Field Portal\"\n\n\
                   [[weenie]]\nclass = 1000004\n\n[weenie.string]\nName = \"Field Guide\"\n";
    let path = world(
        &dir.0,
        &base,
        &[
            ("1999-12-sudden-season", Some(&rows)),
            ("2000-01-dark-thaw", Some(renamed)),
        ],
    );
    // The line each row of the patch begins at.
    let line_of = |class: u32| {
        let lines: Vec<&str> = rows.lines().collect();
        let at = lines
            .iter()
            .position(|l| *l == format!("class = {class}"))
            .expect("the row");
        (0..at)
            .rev()
            .find(|&n| lines[n] == "[[weenie]]")
            .expect("its header")
            + 1
    };

    let c = content(&path, None, None, &[], None).expect("the world");
    let mut w = flat_world(pillar);
    let said = super::standing::check_in(&mut w, &c);
    let file = dir.0.join("report.json");
    super::write_report(&file, &path, None, &said).expect("written");
    let text = std::fs::read_to_string(&file).expect("the report");
    let r: serde_json::Value = serde_json::from_str(&text).expect("one JSON document");

    // Portals 20 and 21 send a player to one place: four places, each tried once.
    let all = r["destinations"].as_array().expect("destinations");
    assert_eq!(all.len(), 4, "{text}");
    assert_eq!(
        ["tried", "stands", "errors", "warnings"].map(|k| r[k].as_u64()),
        [Some(4), Some(1), Some(1), Some(2)],
        "{text}"
    );
    let near =
        |v: &serde_json::Value, want: f64| v.as_f64().is_some_and(|got| (got - want).abs() < 0.01);
    // A point as the report writes it: each number its shortest decimal, as a row writes it.
    let point =
        |p: [f32; 3]| serde_json::json!(p.map(|x| x.to_string().parse::<f64>().expect("a number")));
    let at = |cell: u32, p: [f32; 3]| {
        all.iter()
            .find(|d| d["cell"] == format!("{cell:#010X}") && d["at"] == point(p))
            .unwrap_or_else(|| panic!("{cell:#010X} {p:?} in {text}"))
    };
    assert_eq!(
        at(in_pillar.0, in_pillar.1)["at"],
        serde_json::json!([90.3, 100.0, 20.0])
    );
    let first = at(stood.0, stood.1);
    assert_eq!(first["verdict"], "stood");
    assert!(first.get("severity").is_none() && first.get("stands_at").is_none());
    assert_eq!(
        first["rows"],
        serde_json::json!([
            {
                "kind": "portal", "class": 20, "name": "Field Portal", "placed": true,
                "layer": "1999-12-sudden-season", "pack": "fixes", "file": "rows.toml",
                "line": line_of(20),
            },
            { "kind": "portal", "class": 21, "name": "A portal-21", "placed": false, "layer": "base" },
        ])
    );
    // On the ground over each: where a person stands.
    let ground = |p: [f32; 3]| {
        serde_json::json!({
            "cell": format!("{:#010X}", on_flat(p).0),
            "at": point([p[0], p[1], GROUND]),
        })
    };
    let lifted = at(under.0, under.1);
    assert_eq!(lifted["verdict"], "lifted");
    assert!(near(&lifted["by"], 1.0), "{lifted}");
    assert_eq!(
        lifted["severity"], "warning",
        "nothing places portal 1000002"
    );
    assert!(lifted["text"]
        .as_str()
        .is_some_and(|t| t.ends_with("; nothing places what sends a player there")));
    assert_eq!(lifted["stands_at"], ground(under.1));
    assert_eq!(lifted["rows"][0]["line"], line_of(1_000_002));
    let air = at(high.0, high.1);
    assert_eq!(air["verdict"], "in the air");
    assert!(near(&air["by"], 6.0), "{air}");
    assert_eq!(air["severity"], "warning");
    assert_eq!(air["stands_at"], ground(high.1));
    let slid = at(in_pillar.0, in_pillar.1);
    assert_eq!(slid["verdict"], "slid");
    assert!(near(&slid["by"], 1.5), "out of the pillar's side: {slid}");
    assert_eq!(slid["to"], slid["stands_at"]["at"], "{slid}");
    assert!(near(&slid["over"]["at"][2], 21.77), "on its top: {slid}");
    assert_eq!(slid["severity"], "error", "a teleport is placed");
    assert_eq!(
        slid["rows"],
        serde_json::json!([{
            "kind": "teleport", "class": 1_000_004, "name": "Field Guide", "placed": true,
            "layer": "1999-12-sudden-season", "pack": "fixes", "file": "rows.toml",
            "line": line_of(1_000_004),
        }])
    );
    // What the check says is the report's text, word for word.
    let texts: Vec<&str> = all.iter().filter_map(|d| d["text"].as_str()).collect();
    let said_lines: Vec<&str> = said
        .errors
        .iter()
        .chain(&said.warnings)
        .map(String::as_str)
        .collect();
    assert_eq!(texts.len(), said_lines.len());
    assert!(texts.iter().all(|t| said_lines.contains(t)), "{texts:?}");
}

/// `--report` lists the places tried on the world's land: without `--land` and `--dats` both, it
/// is refused.
#[test]
fn a_report_without_the_land_and_its_files_is_refused() {
    let dir = Scratch::new("standing-report-no-land");
    let path = world(&dir.0, &sample(), &[]);
    let report = dir.0.join("report.json");
    for given in [&[][..], &["--dats", "dats"][..], &["--land", "land"][..]] {
        let mut args = vec![
            "--world".to_owned(),
            path.display().to_string(),
            "--report".to_owned(),
            report.display().to_string(),
        ];
        args.extend(given.iter().map(|a| (*a).to_owned()));
        let e = run_check(&args).expect_err("refused");
        assert!(e.contains("needs --land and --dats"), "{given:?}: {e}");
    }
    assert!(!report.exists());
}

#[test]
fn a_record_the_world_below_named_where_no_files_were_checked_is_a_warning_not_the_layers_error() {
    use dereth_dat::container::PORTAL_DATFILE;
    let dir = Scratch::new("closure-below");
    let path = world(&dir.0, &drawn(), &[("1999-12-sudden-season", None)]);
    append(
        &dir.0
            .join("patches")
            .join("1999-12-sudden-season")
            .join("patch.toml"),
        "portal_iteration = 1\n",
    );
    let dats = dir.0.join("dats");
    dat(
        &dats,
        "client_portal.dat",
        PORTAL_DATFILE,
        1,
        &[0x0200_0001],
    );
    let checks = super::open(&path, None, &[dats]).expect("opened").check();
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    assert_eq!(
        checks[1].warnings,
        ["portal 0x06000001: in no portal file of iteration 1 (named by weenie 10 did.Icon); named below, where no files were checked for it"]
    );
    assert_eq!(
        checks[0].reports,
        ["closure not checked: the layer names none of its data files' iterations"]
    );
}

/// A host of one month builds that month's files alone. A record the months below name, and the
/// month's files lack, is a gap from below there too, and no error of a written month's own.
#[test]
fn a_gap_of_a_restored_month_that_wasnt_built_is_no_error_of_the_month_above() {
    use dereth_dat::container::PORTAL_DATFILE;
    let dir = Scratch::new("closure-below-unbuilt");
    let path = world(&dir.0, &drawn(), &[("1999-12-sudden-season", None)]);
    append(&path, "\n[land]\nportal_iteration = 102\n");
    std::fs::write(
        dir.0.join("restore.toml"),
        "[portal]\nbase = 5\nsteps = [{ whole = \"portal-1999-10-09\", removes = true }]\n",
    )
    .expect("restore.toml");
    append(
        &dir.0
            .join("patches")
            .join("1999-12-sudden-season")
            .join("patch.toml"),
        "status = \"written\"\nportal_iteration = 1\n",
    );
    let dats = dir.0.join("dats");
    dat(
        &dats,
        "client_portal.dat",
        PORTAL_DATFILE,
        1,
        &[0x0200_0001],
    );
    let checks = super::open(&path, None, &[dats]).expect("opened").check();
    assert!(
        checks[0]
            .reports
            .iter()
            .any(|r| r.starts_with("closure not checked: the layer's month is restored")),
        "{:?}",
        checks[0].reports
    );
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    assert_eq!(
        checks[1].warnings,
        ["portal 0x06000001: in no portal file of iteration 1 (named by weenie 10 did.Icon); named below, where no files were checked for it"]
    );
}

/// A cell file in `dir` at `iteration` holding `records`; whole, with the land of every landblock
/// besides, or partial.
fn cell_file(dir: &Path, iteration: u32, whole: bool, mut records: Vec<(u32, Vec<u8>)>) {
    use dereth_dat::container::CELL_DATFILE;
    if whole {
        for x in 0..255u32 {
            for y in 0..255u32 {
                let land = (x << 24) | (y << 16) | 0xFFFF;
                if !records.iter().any(|(id, _)| *id == land) {
                    records.push((land, b"land".to_vec()));
                }
            }
        }
    }
    dat_of(dir, "client_cell_1.dat", CELL_DATFILE, iteration, &records);
}

/// The landblock info `0xLLLLFFFE` claiming `rooms` rooms.
fn info(landblock: u32, rooms: u32) -> (u32, Vec<u8>) {
    use dereth_assets::LandblockInfo;
    use dereth_primitives::DataId;
    let id = (landblock << 16) | 0xFFFE;
    let i = LandblockInfo {
        id: DataId(id),
        num_cells: rooms,
        objects: Vec::new(),
        pack_mask: 0,
        buildings: Vec::new(),
        restrictions: None,
    };
    (id, i.encode())
}

/// The room `id`, cell 0 of the environment `0x0D000001`, standing at `origin`.
fn room(id: u32, origin: [f32; 3]) -> (u32, Vec<u8>) {
    use dereth_assets::EnvCell;
    use dereth_primitives::{DataId, Frame, Quat, Vec3};
    let c = EnvCell {
        id: DataId(id),
        flags: 0,
        cell_id_repeat: id,
        surfaces: Vec::new(),
        environment: DataId(0x0D00_0001),
        cell_struct: 0,
        frame: Frame::new(Vec3::new(origin[0], origin[1], origin[2]), Quat::IDENTITY),
        portals: Vec::new(),
        visible_cells: Vec::new(),
        static_objects: Vec::new(),
        restriction_obj: None,
    };
    (id, c.encode())
}

/// The environment `0x0D000001`: one cell, a box from the origin to `size` on each axis, its walls
/// facing in.
fn environment(size: [f32; 3]) -> (u32, Vec<u8>) {
    use dereth_assets::geometry::CellStruct;
    use dereth_assets::{BspNode, BspTree, Environment, Plane, VertexArray};
    use dereth_primitives::{DataId, Vec3};
    let walls = [
        (Vec3::new(1.0, 0.0, 0.0), 0.0),
        (Vec3::new(-1.0, 0.0, 0.0), size[0]),
        (Vec3::new(0.0, 1.0, 0.0), 0.0),
        (Vec3::new(0.0, -1.0, 0.0), size[1]),
        (Vec3::new(0.0, 0.0, 1.0), 0.0),
        (Vec3::new(0.0, 0.0, -1.0), size[2]),
    ];
    let last = walls.len() - 1;
    let nodes = walls
        .iter()
        .enumerate()
        .map(|(i, (normal, d))| BspNode {
            // A chain of front-only nodes, the last childless.
            tag: if i == last { 0x4250_464C } else { 0x4250_6E6E },
            plane: Some(Plane {
                normal: *normal,
                d: *d,
            }),
            pos_child: (i != last).then(|| u32::try_from(i + 1).expect("small")),
            ..BspNode::default()
        })
        .collect();
    let e = Environment {
        id: DataId(0x0D00_0001),
        cells: vec![CellStruct {
            cellstruct_id: 0,
            vertex_array: VertexArray {
                vertex_type: 1,
                vertices: Vec::new(),
            },
            polygons: Vec::new(),
            portals: Vec::new(),
            cell_bsp: BspTree { nodes },
            physics_polygons: Vec::new(),
            physics_bsp: BspTree {
                nodes: vec![BspNode {
                    tag: 0x4C45_4146,
                    leaf_index: Some(0),
                    solid: Some(0),
                    sphere: Some(dereth_assets::Sphere::default()),
                    ..BspNode::default()
                }],
            },
            drawing_bsp: None,
        }],
    };
    (0x0D00_0001, e.encode())
}

/// A placement of `class` in `cell` at `at`.
fn placed(guid: u32, class: u32, cell: u32, at: [f32; 3]) -> LandblockInstance {
    LandblockInstance {
        guid,
        weenie_class_id: class,
        obj_cell_id: cell,
        origin_x: at[0],
        origin_y: at[1],
        origin_z: at[2],
        angles_w: 1.0,
        last_modified: default_stamp(),
        ..Default::default()
    }
}

/// A portal of `class` sending its user to `cell` at `at`.
fn portal_to(class: u32, cell: u32, at: [f32; 3]) -> Weenie {
    use empyrean_content::models::world::WeeniePropertiesPosition;
    let mut w = weenie(class, &format!("portal-{class}"));
    w.r#type = 7;
    w.weenie_properties_position = vec![WeeniePropertiesPosition {
        position_type: 2,
        obj_cell_id: cell,
        origin_x: at[0],
        origin_y: at[1],
        origin_z: at[2],
        angles_w: 1.0,
        ..Default::default()
    }];
    w
}

#[test]
fn a_room_is_there_by_its_landblocks_claimed_count_and_a_partial_files_whole_records_date_a_change()
{
    let dir = Scratch::new("rooms-claimed");
    let mut c = sample();
    c.landblock_instances
        .push(placed(0x7A9B_4002, 11, 0xA9B4_0101, [5.0, 5.0, 1.0]));
    empyrean_world_db::number(&mut c);
    let path = world(
        &dir.0,
        &c,
        &[
            ("1999-12-sudden-season", None),
            ("2000-01-dark-thaw", None),
            ("2000-02-shadows", None),
        ],
    );
    append(&path, "\n[land]\ncell_iteration = 1\n");
    let patch = |id: &str| dir.0.join("patches").join(id).join("patch.toml");
    for (id, n) in [
        ("1999-12-sudden-season", 2),
        ("2000-01-dark-thaw", 3),
        ("2000-02-shadows", 4),
    ] {
        append(
            &patch(id),
            &format!("status = \"written\"\ncell_iteration = {n}\n"),
        );
    }
    let dats = dir.0.join("dats");
    // Whole: the landblock claims two rooms, and the file holds the second.
    let second = || room(0xA9B4_0101, [0.0; 3]);
    cell_file(&dats.join("1"), 1, true, vec![info(0xA9B4, 2), second()]);
    // Partial, and nothing of the landblock in it: it can't say.
    cell_file(
        &dats.join("2"),
        2,
        false,
        vec![(0x0101_FFFF, b"land".to_vec())],
    );
    // Partial, but its landblock info is whole: one room now.
    cell_file(
        &dats.join("3"),
        3,
        false,
        vec![info(0xA9B4, 1), (0xA9B4_FFFF, b"land".to_vec())],
    );
    // Whole, and the room still gone; a partial file of the same iteration, found first, holds
    // fewer records and doesn't serve.
    cell_file(
        &dats.join("0"),
        4,
        false,
        vec![(0xA9B4_FFFF, b"land".to_vec())],
    );
    cell_file(&dats.join("4"), 4, true, vec![info(0xA9B4, 1)]);
    let checks = super::open(&path, None, std::slice::from_ref(&dats))
        .expect("opened")
        .check();
    assert!(
        checks[0].errors().is_empty() && checks[0].inherited.is_empty(),
        "{:?}",
        checks[0]
    );
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    assert_eq!(
        checks[1].reports,
        ["2 cell records the partial cell file of iteration 2 can't say of: what the files below said of them stands"]
    );
    assert_eq!(
        checks[2].errors(),
        ["cell 0xA9B40101: not among the 1 rooms landblock A9B4's info claims in the cell file of iteration 3 (named by spawn 0x7A9B4002)"]
    );
    // Said where it happened, not again.
    assert!(checks[3].errors().is_empty(), "{:?}", checks[3].errors());
    assert!(checks[3].reports.is_empty(), "{:?}", checks[3].reports);

    // Until the layer is written, what its files find is a warning.
    let p = patch("2000-01-dark-thaw");
    let text = std::fs::read_to_string(&p).expect("read");
    std::fs::write(&p, text.replace("status = \"written\"\n", "")).expect("written");
    let checks = super::open(&path, None, std::slice::from_ref(&dats))
        .expect("opened")
        .check();
    assert!(checks[2].errors().is_empty(), "{:?}", checks[2].errors());
    assert_eq!(
        checks[2].warnings,
        ["cell 0xA9B40101: not among the 1 rooms landblock A9B4's info claims in the cell file of iteration 3 (named by spawn 0x7A9B4002); not an error until the layer is written"]
    );
    content(&path, None, None, &[dats], None).expect("builds");
}

/// A room its landblock's info claims and a whole file doesn't hold is a gap in the file, an error
/// where the world names the room.
#[test]
fn a_room_claimed_by_its_landblock_and_missing_from_a_whole_file_is_the_layers_error() {
    let dir = Scratch::new("rooms-gap");
    let mut c = sample();
    c.landblock_instances
        .push(placed(0x7A9B_4002, 11, 0xA9B4_0101, [5.0, 5.0, 1.0]));
    empyrean_world_db::number(&mut c);
    let path = world(&dir.0, &c, &[("1999-12-sudden-season", None)]);
    append(&path, "\n[land]\ncell_iteration = 1\n");
    let patch = dir.0.join("patches").join("1999-12-sudden-season");
    append(
        &patch.join("patch.toml"),
        "status = \"written\"\ncell_iteration = 2\n",
    );
    let dats = dir.0.join("dats");
    let rooms = |n: u32| room(0xA9B4_0100 + n, [0.0; 3]);
    cell_file(
        &dats.join("1"),
        1,
        true,
        vec![info(0xA9B4, 2), rooms(0), rooms(1)],
    );
    cell_file(&dats.join("2"), 2, true, vec![info(0xA9B4, 2), rooms(0)]);
    let checks = super::open(&path, None, std::slice::from_ref(&dats))
        .expect("opened")
        .check();
    assert!(checks[0].errors().is_empty() && checks[0].inherited.is_empty());
    assert_eq!(
        checks[1].errors(),
        ["cell 0xA9B40101: landblock A9B4's info claims it, and its room is missing from the cell file of iteration 2 (named by spawn 0x7A9B4002)"]
    );
}

/// A world checked on its land is checked on the land as the server serves it: an AC1 dungeon the
/// land took off and the world places something in is brought back, as the server brings it back,
/// and the room is there.
#[test]
fn a_world_on_a_land_is_checked_with_the_dungeons_the_served_land_brings_back() {
    use dereth_dat::container::{LOCAL_DATFILE, PORTAL_DATFILE};
    use dereth_dat::overlay::{OverlayDir, OverlayWriter};
    use dereth_dat::{DatFile, ModernDat};
    use dereth_primitives::DataId;
    let dir = Scratch::new("served-dungeon");
    // A patch places a chest in the dungeon's room.
    let mut own = WorldContent::default();
    own.landblock_instances
        .push(placed(0x718F_0001, 11, 0x018F_0100, [5.0, 5.0, 1.0]));
    let rows = empyrean_world_db::write(&own, default_stamp())
        .expect("written")
        .into_values()
        .collect::<String>();
    let path = world(
        &dir.0,
        &sample(),
        &[("1999-12-sudden-season", Some(rows.as_str()))],
    );
    append(
        &dir.0.join("patches/1999-12-sudden-season/patch.toml"),
        "status = \"written\"\n",
    );
    let text = std::fs::read_to_string(&path)
        .expect("world.toml")
        .replace("format_version = 1", "format_version = 2")
        + "[land]\nland_format = 1\nrecipes = \"land/recipes.tsv\"\n";
    std::fs::write(&path, text).expect("world.toml");
    // The AC1 files: a dungeon of one room under 0x018F.
    let dats = dir.0.join("dats");
    cell_file(
        &dats,
        1,
        true,
        vec![
            info(0x018F, 1),
            room(0x018F_0100, [0.0, 0.0, 0.0]),
            info(0xA9B4, 0),
        ],
    );
    dat(
        &dats,
        "client_portal.dat",
        PORTAL_DATFILE,
        1,
        &[0x0600_0001],
    );
    dat(&dats, "client_local_English.dat", LOCAL_DATFILE, 1, &[]);
    // The land takes the dungeon off.
    let land = dir.0.join("land");
    let cell = DatFile::open(&dats.join(ModernDat::Cell.file_name())).expect("the cell file");
    let rev = dereth_dat::decompose::revision_over(&cell);
    let mut w = OverlayWriter::open_or_create(
        &OverlayDir::new(&land)
            .expect("an overlay folder")
            .container(ModernDat::Cell),
        &cell,
        ModernDat::Cell.file_name(),
        "a land",
        0,
    )
    .expect("the cell overlay");
    w.tombstone(DataId(0x018F_0100), 0, rev)
        .expect("the room taken off");
    let (id, empty) = info(0x018F, 0);
    w.put(DataId(id), &empty, 1, rev, 0)
        .expect("the block emptied");
    w.add_iteration(rev, 0).expect("its revision");
    w.flush(0).expect("written");
    drop(w);
    let asked = dereth_pack::land::read(&path)
        .expect("reads")
        .expect("a land");
    let built = dereth_pack::land::BuiltLand {
        format: 1,
        revision: 3,
        recipe: asked.recipe_hex(),
        recipe_generation: 1,
        land: 3001,
        world: "test-world land 3001".into(),
        content: "aa".into(),
    };
    std::fs::write(land.join(dereth_pack::land::BUILT), built.text()).expect("land.toml");
    let args = [
        "--world".to_owned(),
        path.display().to_string(),
        "--dats".to_owned(),
        dats.display().to_string(),
        "--land".to_owned(),
        land.display().to_string(),
    ];
    assert_eq!(run_check(&args), Ok(true));
    // The land as it is, without the world's layer over it, has no room there.
    let checks = super::open(&path, None, std::slice::from_ref(&dats))
        .expect("opened")
        .with_dats(
            empyrean_world_db::closure::Dats::scan(std::slice::from_ref(&dats))
                .expect("scanned")
                .with_land(&land),
        )
        .check();
    let errors = checks.iter().flat_map(|c| c.errors()).collect::<Vec<_>>();
    assert!(
        errors.iter().any(|e| e.starts_with("cell 0x018F0100: ")),
        "{errors:?}"
    );
}

#[test]
fn a_placed_portals_destination_outside_its_room_after_the_room_changes_is_the_layers_error() {
    use dereth_dat::container::PORTAL_DATFILE;
    let dir = Scratch::new("rooms-changed");
    let mut c = sample();
    // A portal placed outdoors, one nothing places, and an apple, all at one point in room 0100;
    // and two portals nothing places sending their users to room 0101.
    c.weenies.push(portal_to(20, 0xA9B4_0100, [5.0, 5.0, 1.0]));
    c.weenies.push(portal_to(21, 0xA9B4_0100, [5.0, 5.0, 1.0]));
    c.weenies.push(portal_to(22, 0xA9B4_0101, [5.0, 5.0, 1.0]));
    c.weenies.push(portal_to(23, 0xA9B4_0101, [5.0, 5.0, 1.0]));
    c.landblock_instances
        .push(placed(0x7A9B_4002, 20, 0xA9B4_0021, [20.0, 20.0, 94.0]));
    c.landblock_instances
        .push(placed(0x7A9B_4003, 11, 0xA9B4_0100, [5.0, 5.0, 1.0]));
    empyrean_world_db::number(&mut c);
    let path = world(
        &dir.0,
        &c,
        &[("1999-12-sudden-season", None), ("2000-01-dark-thaw", None)],
    );
    append(
        &path,
        "\n[land]\nportal_iteration = 1\ncell_iteration = 1\n",
    );
    let patch = |id: &str| dir.0.join("patches").join(id).join("patch.toml");
    append(
        &patch("1999-12-sudden-season"),
        "status = \"written\"\ncell_iteration = 2\n",
    );
    append(
        &patch("2000-01-dark-thaw"),
        "status = \"written\"\nportal_iteration = 2\n",
    );
    let dats = dir.0.join("dats");
    let portal = |n: u32, size: [f32; 3]| {
        let mut records = vec![environment(size)];
        records.extend([0x0200_0001, 0x0600_0001].map(|id| (id, b"a record".to_vec())));
        dat_of(
            &dats.join(format!("p{n}")),
            "client_portal.dat",
            PORTAL_DATFILE,
            n,
            &records,
        );
    };
    portal(1, [10.0, 10.0, 10.0]);
    // The environment grows a hundred meters along x.
    portal(2, [200.0, 10.0, 10.0]);
    cell_file(
        &dats.join("c1"),
        1,
        true,
        vec![
            info(0xA9B4, 2),
            room(0xA9B4_0100, [0.0, 0.0, 0.0]),
            room(0xA9B4_0101, [0.0, 0.0, 0.0]),
        ],
    );
    // The room moves a hundred meters along x, and the second room is gone.
    cell_file(
        &dats.join("c2"),
        2,
        true,
        vec![info(0xA9B4, 1), room(0xA9B4_0100, [-100.0, 0.0, 0.0])],
    );
    let checks = super::open(&path, None, std::slice::from_ref(&dats))
        .expect("opened")
        .check();
    assert!(
        checks[0].errors().is_empty() && checks[0].inherited.is_empty(),
        "{:?}",
        checks[0]
    );
    let between = "between cell 1 with portal 1 and cell 2 with portal 1";
    assert_eq!(
        checks[1].errors(),
        [format!("room 0xA9B40100 changed {between} (it moved 100.00 m): weenie 20 position.Destination, a placed portal's destination, is outside it now; it was in it before")]
    );
    assert_eq!(
        checks[1].warnings,
        [
            "cell 0xA9B40101: not among the 1 rooms landblock A9B4's info claims in the cell file of iteration 2 (named by weenie 22 position.Destination and 1 more); named only by the destination of a portal nothing places".to_owned(),
            format!("room 0xA9B40100 changed {between} (it moved 100.00 m): weenie 21 position.Destination, the destination of a portal nothing places, is outside it now; it was in it before"),
        ]
    );
    assert!(
        checks[1].reports.contains(&format!(
            "landblock A9B4: 1 of the rooms the world names changed {between} (1 moved); 3 points in them, 3 of them outside their room now"
        )),
        "{:?}",
        checks[1].reports
    );
    // The room's environment grows to hold the points again: it changed, and they're in it.
    assert!(checks[2].errors().is_empty(), "{:?}", checks[2].errors());
    assert_eq!(
        checks[2].reports,
        [
            "closure of cell records not checked: the layer names no cell iteration",
            "landblock A9B4: 1 of the rooms the world names changed between cell 2 with portal 1 and cell 2 with portal 2 (1 changed shape); 3 points in them, 0 of them outside their room now",
        ]
    );
    let e = content(&path, None, None, &[dats], None).expect_err("refused");
    assert!(e.contains("1999-12-sudden-season: room 0xA9B40100"), "{e}");
}

#[cfg(feature = "launch-content")]
mod launch {
    //! The operator's Launch pack as a world's base, under empty patches as Dereth's are.
    use super::*;

    fn pack() -> Pack {
        let path = std::env::var_os("EMPYREAN_TEST_LAUNCH_FIXTURE")
            .expect("set EMPYREAN_TEST_LAUNCH_FIXTURE to the hash-pinned fixture manifest");
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).expect("manifest")).expect("json");
        Pack::open(Path::new(
            manifest["world_pack"].as_str().expect("world_pack"),
        ))
        .expect("the Launch pack")
    }

    #[test]
    fn the_launch_base_checks_builds_at_every_layer_and_its_world_sql_builds_the_converters_records(
    ) {
        let original = pack();
        let mut base = empyrean_world_db::from_pack(&original).expect("read");
        empyrean_world_db::number(&mut base);
        let dir = Scratch::new("launch");
        let path = world(
            &dir.0,
            &base,
            &[
                ("1999-12-sudden-season", None),
                ("2000-01-dark-thaw", None),
                ("2000-02-shadows", None),
            ],
        );
        let f = empyrean_world_db::world::open(&path, None).expect("opened");
        let ids = f.ids.clone();
        let (lines, errors) = check_lines(f);
        assert_eq!(errors, 0, "{lines:?}");
        let mut hashes = BTreeMap::new();
        for id in &ids {
            let c = content(&path, Some(id), None, &[], None).expect("builds");
            let p = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
            hashes.insert(id.clone(), p.header().content_hash);
        }
        assert_eq!(
            hashes
                .values()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            1,
            "empty layers change nothing"
        );
        let c = content(&path, Some("base"), None, &[], None).expect("the base");
        let found = differences(&original, &pack_from_sql(&c)).expect("compared");
        assert!(
            found.is_empty(),
            "{} differences, first {:?}",
            found.len(),
            found.first()
        );
    }
}

/// A world's key set, as the world repositories' files set it.
fn keyed(path: &Path) {
    let text = std::fs::read_to_string(path).expect("world.toml");
    std::fs::write(
        path,
        text.replacen(
            "format_version = 1\n",
            "format_version = 1\nkey = \"test-world\"\n",
            1,
        ),
    )
    .expect("written");
}

/// The world at `path` with one more patch, `id`, on top, with no packs and unwritten.
fn add_patch(path: &Path, id: &str) {
    let text = std::fs::read_to_string(path).expect("world.toml");
    let (head, rest) = text.split_once("lineage = [").expect("a lineage");
    let (list, tail) = rest.split_once(']').expect("a lineage");
    let after = list
        .rsplit(',')
        .next()
        .map(|s| s.trim().trim_matches('"').to_owned())
        .unwrap_or_default();
    let list = if list.trim().is_empty() {
        format!("\"{id}\"")
    } else {
        format!("{list}, \"{id}\"")
    };
    std::fs::write(path, format!("{head}lineage = [{list}]{tail}")).expect("written");
    let pdir = path.parent().expect("a folder").join("patches").join(id);
    std::fs::create_dir_all(&pdir).expect("patch folder");
    std::fs::write(
        pdir.join("patch.toml"),
        format!(
            "id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-01\"\nafter = \"{after}\"\npacks = []\n",
            &id[..7]
        ),
    )
    .expect("patch.toml");
}

/// A release of the world at `path` as `release`, after `previous`, into `out`.
fn released(
    path: &Path,
    release: &str,
    previous: Option<&super::release::Manifest>,
    out: &Path,
) -> Result<super::release::Manifest, String> {
    let open = || super::open(path, None, &[]);
    let keys_at = |layer: &str| Ok(super::cutover::keys_at(path, layer)?.and_then(|(_, k)| k));
    let inputs = super::digest::inputs_of(path)?;
    super::release::release(
        &open,
        &keys_at,
        &|_| Ok(None),
        &|l: &str| super::table_rows_of(path, Some(l)),
        &|l: &str| empyrean_world_db::world::migrations_at(path, l),
        &release_of(&inputs, release, previous),
        out,
    )
}

/// Release `release` of `test-world`, whose files are `inputs`, after `previous`.
fn release_of<'a>(
    inputs: &'a super::digest::Inputs,
    release: &'a str,
    previous: Option<&'a super::release::Manifest>,
) -> super::release::ReleaseOf<'a> {
    super::release::ReleaseOf {
        key: "test-world",
        release,
        builder: None,
        inputs,
        previous,
        recipe: None,
    }
}

fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("the folder")
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

/// A release packs each written layer whose world isn't packed already, and its manifest names
/// every layer with its world's dataset id and the pack holding that world: a layer that changes
/// nothing names the pack of the world below it, a world no written layer has names none, and the
/// next release names the earlier release's packs and packs only what is new. Each pack is the
/// one `world build` makes at its layer.
#[test]
fn a_release_packs_the_written_layers_once_and_its_manifest_names_every_layers_world() {
    use super::release::Manifest;
    let dir = Scratch::new("release");
    let path = world(
        &dir.0,
        &sample(),
        &[
            (
                "1999-12-sudden-season",
                Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n"),
            ),
            ("2000-01-dark-thaw", None),
            (
                "2000-02-shadows",
                Some("[[weenie]]\nclass = 12\nint = { Value = 9 }\n"),
            ),
            ("2000-03-darkness", None),
        ],
    );
    keyed(&path);
    let patch = |id: &str| dir.0.join("patches").join(id).join("patch.toml");
    append(&patch("2000-02-shadows"), "status = \"written\"\n");
    let first = dir.0.join("v0.1.0");
    let m = released(&path, "v0.1.0", None, &first).expect("released");
    assert_eq!(m.world, "test-world");
    assert_eq!(
        m.layers.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
        [
            "base",
            "1999-12-sudden-season",
            "2000-01-dark-thaw",
            "2000-02-shadows",
            "2000-03-darkness"
        ]
    );
    let asset = |n: usize| {
        m.layers[n]
            .pack
            .as_ref()
            .map(|p| (p.release.as_str(), p.asset.as_str()))
    };
    assert_eq!(asset(0), Some(("v0.1.0", "base.pack")));
    assert_eq!(asset(1), None, "a world no written layer has");
    assert_eq!(asset(2), None);
    assert_eq!(
        m.layers[2].dataset_id, m.layers[1].dataset_id,
        "nothing changed"
    );
    assert_eq!(asset(3), Some(("v0.1.0", "2000-02-shadows.pack")));
    assert_eq!(
        asset(4),
        asset(3),
        "a layer that changes nothing has the world below it"
    );
    assert_ne!(m.layers[1].dataset_id, m.layers[0].dataset_id);
    assert_eq!(
        file_names(&first),
        [
            "2000-02-shadows.empyrean.sql",
            "2000-02-shadows.pack",
            "2000-02-shadows.world.sql",
            "2000-02-shadows.world.sql.zip",
            "SHA256SUMS",
            "base.empyrean.sql",
            "base.pack",
            "base.world.sql",
            "base.world.sql.zip",
            "manifest.json",
        ]
    );
    let text = std::fs::read_to_string(first.join("manifest.json")).expect("the manifest");
    assert_eq!(Manifest::parse(&text).expect("reads"), m);
    // A host reads it with the shared reader alike, each pack naming the Empyrean that made it.
    let host = dereth_world_release::Manifest::parse(&text).expect("a host reads it");
    assert_eq!(host.release, m.release);
    assert_eq!(host.layers.len(), m.layers.len());
    for (l, h) in m.layers.iter().zip(&host.layers) {
        assert_eq!(
            (&h.id, &h.dataset_id, &h.digest, &h.version),
            (&l.id, &l.dataset_id, &l.digest, &l.version)
        );
        assert_eq!(
            h.pack
                .as_ref()
                .map(|p| (&p.release, &p.asset, &p.sha256, p.size)),
            l.pack
                .as_ref()
                .map(|p| (&p.release, &p.asset, &p.sha256, p.size))
        );
        if let Some(p) = &h.pack {
            assert_eq!(p.min_empyrean.as_deref(), Some(super::release::EMPYREAN));
        }
    }
    // Each pack is what `world build` makes at its layer: its bytes, its hash and its dataset id.
    for (n, layer) in [(0, "base"), (3, "2000-02-shadows")] {
        let bytes = std::fs::read(first.join(format!("{layer}.pack"))).expect("the pack");
        let c = content(&path, Some(layer), None, &[], None).expect("builds");
        let layers = empyrean_world_db::world::migrations_at(&path, layer).expect("reads");
        let built = super::pack_keyed(&c, None, None, &[], &layers).expect("packs");
        assert!(
            bytes == built,
            "{layer}: the pack is what world build makes"
        );
        let p = m.layers[n].pack.as_ref().expect("a pack");
        assert_eq!(
            p.sha256,
            super::release::hex(&<sha2::Sha256 as sha2::Digest>::digest(&bytes))
        );
        let header = Pack::from_bytes(bytes).expect("a pack").header().dataset_id;
        assert_eq!(super::release::hex(&header), m.layers[n].dataset_id);
    }
    let sums = std::fs::read_to_string(first.join("SHA256SUMS")).expect("sums");
    assert_eq!(sums.lines().count(), 9, "{sums}");
    // The next release: the last patch is written with rows of its own. Only its world is new.
    std::fs::write(
        patch("2000-03-darkness"),
        std::fs::read_to_string(patch("2000-03-darkness"))
            .expect("patch.toml")
            .replace("packs = []", "packs = [\"fixes\"]")
            + "status = \"written\"\n",
    )
    .expect("written");
    let fixes = dir
        .0
        .join("patches")
        .join("2000-03-darkness")
        .join("packs")
        .join("fixes");
    std::fs::create_dir_all(&fixes).expect("pack folder");
    std::fs::write(
        fixes.join("pack.toml"),
        "name = \"fixes\"\nversion = \"1\"\n",
    )
    .expect("pack.toml");
    std::fs::write(
        fixes.join("rows.toml"),
        "[[weenie]]\nclass = 12\nint = { Value = 10 }\n",
    )
    .expect("rows");
    let second = dir.0.join("v0.2.0");
    let m2 = released(&path, "v0.2.0", Some(&m), &second).expect("released");
    assert_eq!(
        m2.layers[..4],
        m.layers[..4],
        "the earlier layers name the earlier packs"
    );
    let last = m2.layers[4].pack.as_ref().expect("a pack");
    assert_eq!(
        (last.release.as_str(), last.asset.as_str()),
        ("v0.2.0", "2000-03-darkness.pack")
    );
    assert_eq!(
        file_names(&second),
        [
            "2000-03-darkness.empyrean.sql",
            "2000-03-darkness.pack",
            "2000-03-darkness.world.sql",
            "2000-03-darkness.world.sql.zip",
            "SHA256SUMS",
            "manifest.json",
        ]
    );
    // A previous manifest of another world, or of this release itself, is refused.
    let mut other = m.clone();
    other.world = "another".into();
    let e = released(&path, "v0.2.1", Some(&other), &dir.0.join("x")).expect_err("refused");
    assert!(e.contains("is of another"), "{e}");
    let e = released(&path, "v0.1.0", Some(&m), &dir.0.join("y")).expect_err("refused");
    assert!(e.contains("v0.1.0 itself"), "{e}");
}

/// A world with an error is not released, and nothing is packed.
#[test]
fn a_world_with_an_error_is_not_released() {
    let dir = Scratch::new("release-refused");
    let path = world(
        &dir.0,
        &sample(),
        &[(
            "1999-12-sudden-season",
            Some("[[remove]]\nitem = \"quest nothing\"\n"),
        )],
    );
    keyed(&path);
    let out = dir.0.join("out");
    let e = released(&path, "v0.1.0", None, &out).expect_err("refused");
    assert!(e.contains("nothing released"), "{e}");
    assert!(!out.join("manifest.json").exists());
    assert!(
        !out.join("base.pack").exists(),
        "packs are made after the check"
    );
}

/// Releases kept in a folder, `<tag>/<asset>`, served as GitHub serves a repository's: an asset at
/// its download address, and the releases API's answer for a tag, the newest or the list of those
/// published (`newest` and the releases before it), with each manifest's published digest. It
/// counts the downloads.
struct Releases {
    root: PathBuf,
    newest: String,
    downloads: std::cell::RefCell<Vec<String>>,
}

impl Releases {
    fn answer(&self, url: &str, tag: &str) -> Result<serde_json::Value, String> {
        let manifest = std::fs::read(self.root.join(tag).join("manifest.json"))
            .map_err(|_| format!("{url} was not found (HTTP 404)"))?;
        Ok(serde_json::json!({
            "tag_name": tag,
            "assets": [{
                "name": "manifest.json",
                "browser_download_url": format!("https://github.com/x/test-world/releases/download/{tag}/manifest.json"),
                "digest": format!("sha256:{}", crate::fetch::sha256_of(&manifest)),
            }],
        }))
    }
}

impl crate::fetch_repo::Get for Releases {
    fn json(&self, url: &str) -> Result<String, String> {
        if url.contains("/releases?") {
            let number = |t: &str| -> Vec<u64> {
                t.trim_start_matches('v')
                    .split('.')
                    .map(|n| n.parse().unwrap_or(0))
                    .collect()
            };
            let mut list = Vec::new();
            for e in std::fs::read_dir(&self.root).map_err(|e| e.to_string())? {
                let tag = e.map_err(|e| e.to_string())?.file_name();
                let tag = tag.to_string_lossy();
                if number(&tag) <= number(&self.newest) {
                    list.push(self.answer(url, &tag)?);
                }
            }
            return Ok(serde_json::Value::Array(list).to_string());
        }
        let tag = url
            .rsplit_once("/tags/")
            .map_or(self.newest.clone(), |(_, t)| t.to_owned());
        Ok(self.answer(url, &tag)?.to_string())
    }

    fn bytes(&self, url: &str, _limit: u64) -> Result<Vec<u8>, String> {
        let rest = url
            .strip_prefix("https://github.com/x/test-world/releases/download/")
            .ok_or_else(|| format!("{url} is not this repository's"))?;
        self.downloads.borrow_mut().push(rest.to_owned());
        std::fs::read(self.root.join(rest)).map_err(|_| format!("{url} was not found (HTTP 404)"))
    }
}

/// A line of the repository `x/test-world`, serving `layer`.
fn line(layer: &str) -> &'static empyrean_common::world_release::WorldRepo {
    Box::leak(Box::new(empyrean_common::world_release::WorldRepo {
        id: "test-world-line",
        repository: "x/test-world",
        layer: Box::leak(layer.to_owned().into_boxed_str()),
    }))
}

/// A test's pin of a release, `tag` with its manifest's `sha256`.
fn pin(tag: &str, sha256: &str) -> empyrean_common::test_paths::TestedRelease {
    let leak = |s: &str| -> &'static str { Box::leak(s.to_owned().into_boxed_str()) };
    empyrean_common::test_paths::TestedRelease {
        tag: leak(tag),
        manifest_sha256: leak(sha256),
    }
}

/// A layer's pack fetched from a world repository's releases: the manifest of a release named or
/// the newest's, by the digest GitHub publishes, the one pack the layer names, in whichever
/// release holds it, checked against the manifest's SHA-256, dataset id and era, and cached by its
/// dataset id, so a layer of the same world in another release is fetched from the cache while it
/// is the pack that release hashes, and fetched again and replaced when it isn't. A layer whose
/// world no release packs is refused with how to build it; a pack or a manifest that isn't the one
/// it must be is refused, and nothing is cached.
#[test]
fn a_layers_pack_is_fetched_from_the_release_its_manifest_names_and_cached_by_its_dataset_id() {
    use crate::fetch::Version;
    use crate::fetch_repo::{fetch, RepoOptions};
    let dir = Scratch::new("fetch-repo");
    let path = world(
        &dir.0,
        &sample(),
        &[
            (
                "1999-12-sudden-season",
                Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n"),
            ),
            ("2000-01-dark-thaw", None),
            (
                "2000-02-shadows",
                Some("[[weenie]]\nclass = 12\nint = { Value = 9 }\n"),
            ),
        ],
    );
    keyed(&path);
    let patch = |id: &str| dir.0.join("patches").join(id).join("patch.toml");
    append(&patch("2000-02-shadows"), "status = \"written\"\n");
    let root = dir.0.join("releases");
    let m1 = released(&path, "v0.1.0", None, &root.join("v0.1.0")).expect("released");
    // The next release adds a layer that changes nothing: every world is one v0.1.0 packed.
    add_patch(&path, "2000-03-darkness");
    let m2 = released(&path, "v0.2.0", Some(&m1), &root.join("v0.2.0")).expect("released");
    assert!(
        m2.layers.iter().all(|l| l.era == "launch"),
        "{:?}",
        m2.layers
    );
    let sha = |tag: &str| {
        crate::fetch::sha256_of(&std::fs::read(root.join(tag).join("manifest.json")).expect("read"))
    };
    let net = Releases {
        root: root.clone(),
        newest: "v0.2.0".into(),
        downloads: std::cell::RefCell::new(Vec::new()),
    };
    let cache = dir.0.join("cache");
    let opts =
        |line: &'static empyrean_common::world_release::WorldRepo, layer: &str| RepoOptions {
            line,
            layer: layer.into(),
            version: Version::Pinned,
            dir: Some(cache.clone()),
            out: None,
        };
    // v0.2.0, whose base names v0.1.0's pack: the pack comes from v0.1.0.
    let base = fetch(
        &RepoOptions {
            version: Version::Tag("v0.2.0".into()),
            ..opts(line("base"), "base")
        },
        &net,
    )
    .expect("fetched");
    assert_eq!(
        base,
        cache.join(format!("test-world-{}.pack", m2.layers[0].dataset_id))
    );
    assert_eq!(
        std::fs::read(&base).expect("cached"),
        std::fs::read(root.join("v0.1.0").join("base.pack")).expect("released")
    );
    assert_eq!(
        *net.downloads.borrow(),
        ["v0.2.0/manifest.json", "v0.1.0/base.pack"]
    );
    // The newest release, none named; its written patch's world, cached once.
    let newest = line("base");
    let shadows = fetch(&opts(newest, "2000-02-shadows"), &net).expect("fetched");
    assert!(net.downloads.borrow().ends_with(&[
        "v0.2.0/manifest.json".to_owned(),
        "v0.1.0/2000-02-shadows.pack".to_owned()
    ]));
    // The same world at v0.1.0's manifest: the cache serves it, nothing but the manifest is fetched.
    net.downloads.borrow_mut().clear();
    let again = fetch(
        &RepoOptions {
            version: Version::Tag("v0.1.0".into()),
            ..opts(newest, "2000-02-shadows")
        },
        &net,
    )
    .expect("fetched");
    assert_eq!(again, shadows);
    assert_eq!(*net.downloads.borrow(), ["v0.1.0/manifest.json"]);
    // A cached file under the layer's dataset id that isn't the pack the manifest hashes (another
    // release's pack of the same world, its table rows changed, say) is fetched again and replaced.
    let wrong = dir.0.join("wrong");
    std::fs::create_dir_all(&wrong).expect("folder");
    let stale = wrong.join(format!("test-world-{}.pack", m2.layers[0].dataset_id));
    std::fs::copy(&shadows, &stale).expect("copied");
    net.downloads.borrow_mut().clear();
    let mended = fetch(
        &RepoOptions {
            dir: Some(wrong),
            ..opts(newest, "base")
        },
        &net,
    )
    .expect("fetched again");
    assert_eq!(mended, stale);
    assert_eq!(
        std::fs::read(&mended).expect("cached"),
        std::fs::read(root.join("v0.1.0").join("base.pack")).expect("released"),
        "the stale pack is replaced"
    );
    assert!(net
        .downloads
        .borrow()
        .contains(&"v0.1.0/base.pack".to_owned()));
    // A layer whose world no release packs, and a layer the world doesn't have.
    let e = fetch(&opts(newest, "1999-12-sudden-season"), &net).expect_err("refused");
    assert!(
        e.contains("has no pack in any release") && e.contains("world build"),
        "{e}"
    );
    let e = fetch(&opts(newest, "2099-01-none"), &net).expect_err("refused");
    assert!(e.contains("has no layer") && e.contains("base"), "{e}");
    // A manifest of another world, and a pack that isn't the one the manifest hashes: refused,
    // and nothing is cached.
    assert!(sha("v0.2.0").len() == 64);
    let mut other = m2.clone();
    other.world = "another-world".into();
    std::fs::create_dir_all(root.join("v0.3.0")).expect("folder");
    std::fs::write(root.join("v0.3.0").join("manifest.json"), other.to_json()).expect("written");
    let e = fetch(
        &RepoOptions {
            version: Version::Tag("v0.3.0".into()),
            ..opts(newest, "base")
        },
        &net,
    )
    .expect_err("refused");
    assert!(e.contains("is of another-world"), "{e}");
    let fresh = dir.0.join("fresh");
    let mut tampered = std::fs::read(root.join("v0.1.0").join("base.pack")).expect("read");
    let last = tampered.len() - 1;
    tampered[last] ^= 1;
    std::fs::write(root.join("v0.1.0").join("base.pack"), &tampered).expect("written");
    let e = fetch(
        &RepoOptions {
            dir: Some(fresh.clone()),
            ..opts(newest, "base")
        },
        &net,
    )
    .expect_err("refused");
    assert!(
        e.contains("does not match the SHA-256 manifest.json gives"),
        "{e}"
    );
    assert!(
        !fresh.exists() || std::fs::read_dir(&fresh).expect("read").next().is_none(),
        "nothing cached"
    );
}

/// A folder of releases (`DERETH_WORLD_RELEASES`) answers as GitHub's releases do: the newest
/// release or a tagged one, its manifest checked by the digest worked out from the file, and the
/// one pack the layer names, in whichever release holds it. The manifest is kept in the cache
/// beside the pack, which is how the tests find a pinned release's packs there; and a test reads a
/// layer's pack from the folder itself, from its pinned release, or its newest without a pin.
#[test]
fn a_folder_of_releases_is_read_as_githubs_and_the_tests_find_a_layers_pack_in_it() {
    use crate::fetch::Version;
    use crate::fetch_repo::{fetch, Folder, Get as _, RepoOptions};
    use empyrean_common::test_paths::world_repo_pack_in;
    use sha2::Digest as _;
    let dir = Scratch::new("fetch-folder");
    let path = world(
        &dir.0,
        &sample(),
        &[(
            "1999-12-sudden-season",
            Some(
                "[[weenie]]
class = 11
int = { Value = 5 }
",
            ),
        )],
    );
    keyed(&path);
    let root = dir.0.join("releases");
    let m1 = released(&path, "v0.1.0", None, &root.join("v0.1.0")).expect("released");
    let patch = dir.0.join("patches/1999-12-sudden-season/patch.toml");
    append(
        &patch,
        "status = \"written\"
",
    );
    let m2 = released(&path, "v0.2.0", Some(&m1), &root.join("v0.2.0")).expect("released");
    // A folder that isn't a release, and a file beside them, are passed over.
    std::fs::create_dir_all(root.join("v9.9.9")).expect("folder");
    std::fs::write(root.join("notes.txt"), "x").expect("file");
    let folder = Folder(root.clone());
    // What a fetch says it gets is the file in the folder, not the address it stands for.
    assert_eq!(
        folder.getting("https://github.com/x/test-world/releases/download/v0.1.0/base.pack"),
        format!(
            "reading {}",
            root.join("v0.1.0").join("base.pack").display()
        )
    );
    let answer = folder
        .json("https://api.github.com/repos/x/test-world/releases/latest")
        .expect("answers");
    assert!(answer.contains("\"tag_name\":\"v0.2.0\""), "{answer}");
    assert!(folder
        .json("https://api.github.com/repos/x/test-world/releases/tags/v0.3.0")
        .expect_err("refused")
        .contains("HTTP 404"));
    assert!(folder
        .bytes(
            "https://github.com/x/test-world/releases/download/v0.1.0/../v0.2.0/manifest.json",
            1 << 20
        )
        .is_err());
    let cache = dir.0.join("cache");
    let opts = |line, layer: &str| RepoOptions {
        line,
        layer: layer.into(),
        version: Version::Pinned,
        dir: Some(cache.clone()),
        out: None,
    };
    let newest = line("base");
    let base = fetch(&opts(newest, "base"), &folder).expect("fetched");
    assert_eq!(
        std::fs::read(&base).expect("cached"),
        std::fs::read(root.join("v0.1.0/base.pack")).expect("released")
    );
    let kept = cache.join("test-world-v0.2.0.manifest.json");
    assert_eq!(
        std::fs::read(&kept).expect("kept"),
        std::fs::read(root.join("v0.2.0/manifest.json")).expect("released")
    );
    // A release the folder doesn't hold is refused.
    let e = fetch(
        &RepoOptions {
            version: Version::Tag("v0.4.0".into()),
            ..opts(newest, "base")
        },
        &folder,
    )
    .expect_err("refused");
    assert!(e.contains("HTTP 404"), "{e}");
    // The tests: the newest release of a folder without a pin, its pinned one with a pin, and the
    // pinned release fetched into the cache.
    let written = line("1999-12-sudden-season");
    assert_eq!(
        world_repo_pack_in(written, None, Some(root.clone()), None).expect("found"),
        root.join("v0.2.0/1999-12-sudden-season.pack")
    );
    // A pin names its release's manifest by its SHA-256.
    let v1 = super::release::hex(&sha2::Sha256::digest(
        std::fs::read(root.join("v0.1.0/manifest.json")).expect("released"),
    ));
    let v1 = pin("v0.1.0", &v1);
    assert_eq!(
        world_repo_pack_in(newest, Some(&v1), Some(root.clone()), None).expect("found"),
        root.join("v0.1.0/base.pack")
    );
    // At v0.1.0 the patch was unwritten, so no release packed its world.
    assert!(world_repo_pack_in(
        line("1999-12-sudden-season"),
        Some(&v1),
        Some(root.clone()),
        None
    )
    .expect_err("refused")
    .contains("no pack"));
    let v2 = super::release::hex(&sha2::Sha256::digest(
        std::fs::read(root.join("v0.2.0/manifest.json")).expect("released"),
    ));
    assert_eq!(
        world_repo_pack_in(newest, Some(&pin("v0.2.0", &v2)), None, Some(cache.clone()))
            .expect("found"),
        base
    );
    assert!(world_repo_pack_in(newest, None, None, Some(cache.clone()))
        .expect_err("refused")
        .contains("DERETH_WORLD_RELEASES"));
    assert_eq!(m2.layers.len(), 2);

    // A newer release whose pack needs a newer Empyrean waits for it: with no release named, the
    // newest this Empyrean serves is fetched; named, it is fetched as asked.
    let mut v3 = m2.clone();
    v3.release = "v0.3.0".into();
    for l in &mut v3.layers {
        if let Some(p) = &mut l.pack {
            p.min_empyrean = Some("99.0.0".into());
        }
    }
    std::fs::create_dir_all(root.join("v0.3.0")).expect("folder");
    std::fs::write(root.join("v0.3.0/manifest.json"), v3.to_json()).expect("written");
    let fresh = dir.0.join("fresh");
    let served = fetch(
        &RepoOptions {
            dir: Some(fresh.clone()),
            ..opts(newest, "base")
        },
        &folder,
    )
    .expect("the newest served");
    assert!(fresh.join("test-world-v0.2.0.manifest.json").is_file());
    assert!(!fresh.join("test-world-v0.3.0.manifest.json").exists());
    assert_eq!(
        std::fs::read(&served).expect("cached"),
        std::fs::read(&base).expect("cached")
    );
    fetch(
        &RepoOptions {
            dir: Some(fresh.clone()),
            version: Version::Tag("v0.3.0".into()),
            ..opts(newest, "base")
        },
        &folder,
    )
    .expect("fetched as asked");
    assert!(fresh.join("test-world-v0.3.0.manifest.json").is_file());
    // With every release needing a newer Empyrean, nothing is fetched, and each says what it needs.
    let only_new = dir.0.join("only-new");
    std::fs::create_dir_all(only_new.join("v0.3.0")).expect("folder");
    std::fs::copy(
        root.join("v0.3.0/manifest.json"),
        only_new.join("v0.3.0/manifest.json"),
    )
    .expect("copied");
    let e = fetch(&opts(newest, "base"), &Folder(only_new)).expect_err("refused");
    assert!(
        e.contains("is served by Empyrean") && e.contains("v0.3.0 needs Empyrean 99.0.0"),
        "{e}"
    );
}

/// A line that names no layer serves the newest written layer of its release: a written patch over
/// the base rather than the base, and not an unwritten patch above it; `--layer` still serves any
/// other. With no patch written, it is the base.
#[test]
fn a_line_naming_no_layer_serves_the_newest_written_layer_of_its_release() {
    use crate::fetch::Version;
    use crate::fetch_repo::{fetch, RepoOptions};
    let dir = Scratch::new("fetch-newest");
    let path = world(
        &dir.0,
        &sample(),
        &[
            (
                "1999-12-sudden-season",
                Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n"),
            ),
            (
                "2000-01-dark-thaw",
                Some("[[weenie]]\nclass = 12\nint = { Value = 9 }\n"),
            ),
        ],
    );
    keyed(&path);
    let root = dir.0.join("releases");
    // Nothing written over the base yet.
    let m1 = released(&path, "v0.1.0", None, &root.join("v0.1.0")).expect("released");
    let patch = |id: &str| dir.0.join("patches").join(id).join("patch.toml");
    append(&patch("1999-12-sudden-season"), "status = \"written\"\n");
    let m2 = released(&path, "v0.2.0", Some(&m1), &root.join("v0.2.0")).expect("released");
    let net = Releases {
        root: root.clone(),
        newest: "v0.2.0".into(),
        downloads: std::cell::RefCell::new(Vec::new()),
    };
    let cache = dir.0.join("cache");
    let opts = |layer: &str, version: Version| RepoOptions {
        line: line(""),
        layer: layer.into(),
        version,
        dir: Some(cache.clone()),
        out: None,
    };
    let pack = |m: &crate::world::release::Manifest, id: &str| {
        let l = m.layers.iter().find(|l| l.id == id).expect("a layer");
        cache.join(format!("test-world-{}.pack", l.dataset_id))
    };
    let newest = fetch(&opts("", Version::Pinned), &net).expect("fetched");
    assert_eq!(newest, pack(&m2, "1999-12-sudden-season"));
    assert_ne!(
        newest,
        pack(&m2, "base"),
        "the written patch changes the world"
    );
    assert_eq!(
        net.downloads.borrow().last().map(String::as_str),
        Some("v0.2.0/1999-12-sudden-season.pack")
    );
    let base = fetch(&opts("base", Version::Pinned), &net).expect("fetched");
    assert_eq!(base, pack(&m2, "base"));
    let first = fetch(&opts("", Version::Tag("v0.1.0".into())), &net).expect("fetched");
    assert_eq!(first, pack(&m1, "base"), "v0.1.0 has only its base written");
}

/// A checkpoint that names an era changes the world's from there on: each layer folds and builds
/// in its own era, its pack records it, and the release's manifest says it, a layer that names
/// none keeping the era of the one below.
#[test]
fn each_layer_builds_in_the_era_its_last_checkpoint_names() {
    use empyrean_common::era::EraId;
    use empyrean_world_db::layers::{snapshot_of, CheckpointLayer, Folding, Layers, PatchLayer};
    let rows = |c: &WorldContent| {
        let mut files = empyrean_world_db::write(c, default_stamp()).expect("written");
        set_source(&mut files, "test-world", "r1").expect("a source");
        files
    };
    // A checkpoint's world: the sample moved along x, and with the apple's value the patch below
    // the second sets (`valued`), so it takes nothing back.
    let checkpoint = |id: &str, era: EraId, x: f32, valued: bool| {
        let mut c = sample();
        c.landblock_instances[0].origin_x = x;
        if valued {
            let apple = c
                .weenies
                .iter_mut()
                .find(|w| w.class_id == 11)
                .expect("the apple");
            apple.weenie_properties_int.push(WeeniePropertiesInt {
                r#type: 19,
                value: 5,
                ..Default::default()
            });
        }
        let (snapshot, kinds) = snapshot_of(&rows(&c)).expect("a snapshot");
        PatchLayer {
            id: id.into(),
            era: Some(era),
            checkpoint: Some(Box::new(CheckpointLayer {
                snapshot,
                kinds,
                drift: Vec::new(),
            })),
            ..Default::default()
        }
    };
    let layers = Layers {
        base: rows(&sample()),
        patches: vec![
            checkpoint("2005-02-infiltration", EraId::Infiltration, 11.0, false),
            PatchLayer {
                id: "2005-03-later".into(),
                era: None,
                packs: vec![(
                    "fixes".into(),
                    BTreeMap::from([(
                        "rows.toml".to_owned(),
                        "[[weenie]]\nclass = 11\nint = { Value = 5 }\n".to_owned(),
                    )]),
                )],
                ..Default::default()
            },
            checkpoint("2014-05-may-patch", EraId::Eor, 12.0, true),
        ],
        ..Default::default()
    };
    let folding = Folding::new(layers, EraId::Launch, default_stamp()).expect("read");
    let want = [
        EraId::Launch,
        EraId::Infiltration,
        EraId::Infiltration,
        EraId::Eor,
    ];
    assert_eq!(folding.eras(), want);
    for (n, era) in want.iter().enumerate() {
        let c = folding.clone().content_at(n).expect("builds");
        assert_eq!(c.era, *era, "layer {n}");
    }
    let dir = Scratch::new("eras");
    let open = || Ok(folding.clone());
    // A fold made in memory has no files: each layer's digest stands in for them.
    let inputs = super::digest::Inputs {
        format_version: 1,
        layers: folding
            .ids
            .iter()
            .zip(folding.written())
            .map(|(id, &written)| super::digest::LayerInputs {
                id: id.clone(),
                month: None,
                written,
                packed: written,
                digest: format!("digest of {id}"),
                table_rows: None,
                restore: None,
            })
            .collect(),
        land: None,
    };
    let m = super::release::release(
        &open,
        &|_| Ok(None),
        &|_| Ok(None),
        &|_| Ok(Vec::new()),
        &|_| Ok(Vec::new()),
        &release_of(&inputs, "v0.1.0", None),
        &dir.0,
    )
    .expect("released");
    assert_eq!(
        m.layers.iter().map(|l| l.era.as_str()).collect::<Vec<_>>(),
        ["launch", "infiltration", "infiltration", "eor"]
    );
    for (asset, era) in [
        ("base.pack", EraId::Launch),
        ("2005-02-infiltration.pack", EraId::Infiltration),
        ("2014-05-may-patch.pack", EraId::Eor),
    ] {
        let p = Pack::open(&dir.0.join(asset)).expect("a pack");
        assert_eq!(p.era(), era, "{asset}");
    }
}

/// A world on disk whose checkpoint's `checkpoint.toml` names an era: the checkpoint and the patch
/// above it are in that era, the base in its own; one naming none keeps the era below, and one
/// naming no era there is doesn't read. (The world is read before a checkpoint's dump is: each layer
/// builds in its era as `each_layer_builds_in_the_era_its_last_checkpoint_names` shows.)
#[test]
fn a_checkpoint_that_names_an_era_changes_the_worlds_from_there_on() {
    use empyrean_common::era::EraId;
    use empyrean_common::world_release::SIXTEEN_PY;
    let dir = Scratch::new("checkpoint-era");
    let path = world(
        &dir.0,
        &sample(),
        &[
            ("2005-02-infiltration", None),
            (
                "2005-03-later",
                Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n"),
            ),
        ],
    );
    let dumps = dir.0.join("dumps");
    std::fs::create_dir_all(&dumps).expect("folder");
    std::fs::write(dumps.join("ACE-World-16PY-db-v0.8.7.sql"), "").expect("written");
    let checkpoint = dir
        .0
        .join("patches")
        .join("2005-02-infiltration")
        .join("checkpoint.toml");
    let pin = |era: &str| {
        std::fs::write(
            &checkpoint,
            format!(
                "world = \"16py\"\nsource = \"ACE-World-16PY\"\nrevision = \"v0.8.7\"\nurl = \"{}\"\nsha256 = \"{}\"\ndataset_id = \"{}\"\n{era}",
                SIXTEEN_PY.download_url("v0.8.7"),
                "0".repeat(64),
                "0".repeat(32),
            ),
        )
        .expect("written");
        empyrean_world_db::world::open(&path, Some(&dumps))
    };
    let f = pin("era = \"infiltration\"\n").expect("read");
    let base = f.eras()[0];
    assert_ne!(base, EraId::Infiltration);
    assert_eq!(f.eras(), [base, EraId::Infiltration, EraId::Infiltration]);
    assert_eq!(pin("").expect("read").eras(), [base, base, base]);
    let e = pin("era = \"medieval\"\n").expect_err("refused");
    assert!(
        e.contains("2005-02-infiltration") && e.contains("is not an era"),
        "{e}"
    );
}

/// A checkpoint layer gives its pin, the pinned dump in the folder named, and its `keys.toml`'s
/// keys; a layer that is no checkpoint gives none, and a layer the world hasn't is an error.
#[test]
fn a_checkpoint_layer_gives_its_dump_and_keys_for_a_parity_check() {
    use empyrean_common::world_release::SIXTEEN_PY;
    let dir = Scratch::new("checkpoint-of");
    let path = world(&dir.0, &sample(), &[("2005-02-infiltration", None)]);
    let dumps = dir.0.join("dumps");
    std::fs::create_dir_all(&dumps).expect("folder");
    std::fs::write(dumps.join("ACE-World-16PY-db-v0.8.7.sql"), "").expect("written");
    let layer = dir.0.join("patches").join("2005-02-infiltration");
    std::fs::write(
        layer.join("checkpoint.toml"),
        format!(
            "world = \"16py\"\nsource = \"ACE-World-16PY\"\nrevision = \"v0.8.7\"\nurl = \"{}\"\nsha256 = \"{}\"\ndataset_id = \"{}\"\n",
            SIXTEEN_PY.download_url("v0.8.7"),
            "0".repeat(64),
            "0".repeat(32),
        ),
    )
    .expect("written");
    let of = |l: &str| empyrean_world_db::world::checkpoint_of(&path, l, Some(&dumps));
    let (pin, dump, keys) = of("2005-02-infiltration")
        .expect("reads")
        .expect("a checkpoint");
    assert_eq!(
        (pin.tag.as_str(), dump),
        ("v0.8.7", dumps.join("ACE-World-16PY-db-v0.8.7.sql"))
    );
    assert!(keys.is_none());
    std::fs::write(
        layer.join("keys.toml"),
        "format = 1\nmatched = { same = 0, near = 0, new_kept = 0, new_renumbered = 1 }\nkeys = [\n  [0x70001000, 0x70001FFF],\n]\n",
    )
    .expect("written");
    let (_, _, keys) = of("2005-02-infiltration")
        .expect("reads")
        .expect("a checkpoint");
    assert_eq!(
        keys.expect("keys").map.into_iter().collect::<Vec<_>>(),
        [(0x7000_1000, 0x7000_1FFF)]
    );
    assert!(of("base").expect("reads").is_none());
    assert!(of("2006-01-nowhere")
        .expect_err("no layer")
        .contains("no layer"));
}

/// A world whose `2005-02-infiltration` checkpoint's keys move placement 0x70009001 to
/// 0x70009005, with a later patch above it, in `dir`.
fn keyed_world(dir: &Path) -> PathBuf {
    use empyrean_common::world_release::SIXTEEN_PY;
    let path = world(
        dir,
        &sample(),
        &[("2005-02-infiltration", None), ("2005-03-later", None)],
    );
    let layer = dir.join("patches").join("2005-02-infiltration");
    std::fs::write(
        layer.join("checkpoint.toml"),
        format!(
            "world = \"16py\"\nsource = \"ACE-World-16PY\"\nrevision = \"v0.8.7\"\nurl = \"{}\"\nsha256 = \"{}\"\ndataset_id = \"{}\"\n",
            SIXTEEN_PY.download_url("v0.8.7"),
            "0".repeat(64),
            // An empty dump's.
            "af1349b9f5f9a1a6a0404dea36dcc949",
        ),
    )
    .expect("written");
    std::fs::write(
        layer.join("keys.toml"),
        "format = 1\nmatched = { same = 0, near = 1, new_kept = 0, new_renumbered = 0 }\nkeys = [\n  [0x70009001, 0x70009005],\n]\n",
    )
    .expect("written");
    // The empty dump has none of what characters may hold of the base, so the checkpoint says what
    // becomes of it.
    let gone: String = ["spell 1", "weenie 10", "weenie 11", "weenie 12"]
        .iter()
        .map(|item| format!("[[migrate]]\nitem = \"{item}\"\nremove = true\nreason = \"gone\"\n\n"))
        .collect();
    std::fs::write(layer.join("migrations.toml"), gone).expect("written");
    path
}

/// A shard moves onto a world's layer unless a saved static or a house permission is under a guid
/// the newest checkpoint up to the layer re-keys: one its keys move (a house) or give to another
/// placement (a hook's), each listed; one they keep (a slumlord's) is fine. A layer with no
/// checkpoint below it keeps its source's guids.
#[test]
fn a_cutover_is_refused_when_a_saved_house_is_under_a_guid_the_checkpoint_re_keys() {
    let dir = Scratch::new("cutover");
    let path = keyed_world(&dir.0);
    let shard = dir.0.join("shard.sqlite");
    let rows = |sql: &str| {
        empyrean_store::SqliteShard::open(&shard)
            .expect("opens")
            .connection()
            .execute_batch(sql)
            .expect("rows");
    };
    rows("INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009002, 9625, 55);");
    let check = |l: &str| super::cutover::check(&path, l, &shard).expect("checks");
    let (checkpoint, _, found) = check("2005-03-later");
    assert_eq!(
        (checkpoint.as_deref(), found.len()),
        (Some("2005-02-infiltration"), 0)
    );
    rows(
        "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009001, 9621, 53), (0x70009005, 9686, 56);
         INSERT INTO house_permission (house_Id, player_Guid, storage) VALUES (0x70009001, 0x50000001, 1);",
    );
    let (_, saved, found) = check("2005-03-later");
    assert_eq!((saved.statics.len(), saved.house_permissions.len()), (3, 1));
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found[0].starts_with("saved static 0x70009001 (weenie 9621, House)")
            && found[0].contains("moves its placement to 0x70009005"),
        "{found:?}"
    );
    assert!(
        found[1].starts_with("saved static 0x70009005 (weenie 9686, Hook)")
            && found[1].contains("gives its guid to the placement that was 0x70009001"),
        "{found:?}"
    );
    assert!(
        found[2].starts_with("house permission of house 0x70009001"),
        "{found:?}"
    );
    let (checkpoint, _, found) = check("base");
    assert_eq!((checkpoint, found.len()), (None, 0));
}

/// A release packs one world once for every layer that has it, so it refuses, writing no pack,
/// when two layers of one world carry different world keys (a layer that changes nothing below a
/// checkpoint's would); with the same keys, the one pack carries them.
#[test]
fn a_release_refuses_one_pack_for_layers_of_one_world_whose_keys_differ() {
    use empyrean_common::world_keys::WorldKeys;
    use empyrean_content::pack::TableId;
    let dir = Scratch::new("release-keys");
    let path = world(
        &dir.0,
        &sample(),
        &[
            (
                "2000-02-shadows",
                Some("[[weenie]]\nclass = 12\nint = { Value = 9 }\n"),
            ),
            ("2000-03-darkness", None),
        ],
    );
    keyed(&path);
    append(
        &dir.0
            .join("patches")
            .join("2000-02-shadows")
            .join("patch.toml"),
        "status = \"written\"\n",
    );
    let keys = WorldKeys::of("2000-02-shadows", [(0x7000_9001, 0x7000_9005)]);
    let open = || super::open(&path, None, &[]);
    let out = dir.0.join("refused");
    let only_darkness = |l: &str| Ok(keys.clone().filter(|_| l == "2000-03-darkness"));
    let inputs = super::digest::inputs_of(&path).expect("digests");
    let e = super::release::release(
        &open,
        &only_darkness,
        &|_| Ok(None),
        &|_| Ok(Vec::new()),
        &|_| Ok(Vec::new()),
        &release_of(&inputs, "v0.1.0", None),
        &out,
    )
    .expect_err("refused");
    assert!(
        e.starts_with("2000-02-shadows and 2000-03-darkness have one world")
            && e.contains("(none against 2000-02-shadows's)"),
        "{e}"
    );
    assert!(!file_names(&out).iter().any(|f| f.ends_with(".pack")));
    let out = dir.0.join("released");
    let from_shadows = |l: &str| Ok(keys.clone().filter(|_| l != "base"));
    let m = super::release::release(
        &open,
        &from_shadows,
        &|_| Ok(None),
        &|_| Ok(Vec::new()),
        &|_| Ok(Vec::new()),
        &release_of(&inputs, "v0.1.0", None),
        &out,
    )
    .expect("released");
    let pack = m.layers[1].pack.as_ref().expect("a pack");
    assert_eq!(m.layers[2].pack.as_ref(), Some(pack));
    let p = Pack::open(&out.join(&pack.asset)).expect("reads");
    assert_eq!(
        p.get::<WorldKeys>(TableId::WORLD_KEYS, 1).expect("reads"),
        keys
    );
}

/// A world's pack built at a layer above a checkpoint that re-keys placements carries the
/// checkpoint's keys, those it moves; one below any checkpoint carries none, and neither changes
/// the world's dataset id. A shard a server has marked numbered by the world's keys moves onto it
/// even with a house under a guid the keys gave.
#[test]
fn a_pack_above_a_re_keying_checkpoint_carries_its_keys_and_a_numbered_shard_moves_onto_it() {
    use empyrean_common::world_keys::WorldKeys;
    use empyrean_content::pack::TableId;
    let dir = Scratch::new("keyed-pack");
    let path = keyed_world(&dir.0);
    // The checkpoint's pinned dump, empty: the keys are what is checked.
    let dumps = dir.0.join("dumps");
    std::fs::create_dir_all(&dumps).expect("folder");
    std::fs::write(dumps.join("ACE-World-16PY-db-v0.8.7.sql"), "").expect("written");
    let built = |layer: &str| {
        let out = dir.0.join(format!("{layer}.pack"));
        let args: Vec<String> = [
            "--world",
            path.to_str().expect("utf-8"),
            "--layer",
            layer,
            "--dumps",
            dumps.to_str().expect("utf-8"),
            "--out",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .chain(std::iter::once(out.to_string_lossy().into_owned()))
        .collect();
        assert!(super::run_build(&args).expect("builds"));
        Pack::open(&out).expect("reads")
    };
    let later = built("2005-03-later");
    assert_eq!(
        later
            .get::<WorldKeys>(TableId::WORLD_KEYS, 1)
            .expect("reads"),
        Some(WorldKeys {
            checkpoint: "2005-02-infiltration".into(),
            moved: vec![(0x7000_9001, 0x7000_9005)],
        })
    );
    let base = built("base");
    assert_eq!(base.count(TableId::WORLD_KEYS), 0);
    let unkeyed = Pack::from_bytes(
        pack_of(&content(&path, Some("2005-03-later"), Some(&dumps), &[], None).expect("builds"))
            .expect("packs"),
    )
    .expect("reads");
    assert_eq!(unkeyed.header().dataset_id, later.header().dataset_id);
    let shard = dir.0.join("shard.sqlite");
    let db = empyrean_store::SqliteShard::open(&shard).expect("opens");
    let keys = later
        .get::<WorldKeys>(TableId::WORLD_KEYS, 1)
        .expect("reads")
        .expect("keys");
    assert!(
        empyrean_store::saved_placements::take_world_keys(db.connection(), &keys)
            .expect("checks")
            .is_empty()
    );
    db.connection()
        .execute_batch(
            "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009005, 9621, 53);",
        )
        .expect("rows");
    drop(db);
    let (checkpoint, saved, found) =
        super::cutover::check(&path, "2005-03-later", &shard).expect("checks");
    assert_eq!(
        (
            checkpoint.as_deref(),
            saved.numbered_by.as_deref(),
            found.len()
        ),
        (
            Some("2005-02-infiltration"),
            Some("2005-02-infiltration"),
            0
        )
    );
}

/// A cutover checked against built packs, as a server starting on each checks it, changing nothing:
/// a shard saved on the checkpoint's dump, with a house under a guid the keys move, is refused for
/// the pack that carries them and moves onto the base, which keeps its source's guids; a shard a
/// server numbered by the world's keys moves onto the keyed pack, and is refused back on the base,
/// which doesn't place its house.
#[test]
fn a_cutover_against_a_pack_checks_its_keys_and_a_numbered_shard_against_a_pack_without_them() {
    let dir = Scratch::new("cutover-pack");
    let path = keyed_world(&dir.0);
    let dumps = dir.0.join("dumps");
    std::fs::create_dir_all(&dumps).expect("folder");
    std::fs::write(dumps.join("ACE-World-16PY-db-v0.8.7.sql"), "").expect("written");
    let built = |layer: &str| {
        let out = dir.0.join(format!("{layer}.pack"));
        let args: Vec<String> = [
            "--world",
            path.to_str().expect("utf-8"),
            "--layer",
            layer,
            "--dumps",
            dumps.to_str().expect("utf-8"),
            "--out",
            out.to_str().expect("utf-8"),
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert!(super::run_build(&args).expect("builds"));
        out
    };
    let (later, base) = (built("2005-03-later"), built("base"));
    let shard = dir.0.join("shard.sqlite");
    let rows = |sql: &str| {
        empyrean_store::SqliteShard::open(&shard)
            .expect("opens")
            .connection()
            .execute_batch(sql)
            .expect("rows");
    };
    rows("INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009001, 9621, 53);");
    let before = std::fs::read(&shard).expect("read");
    let (checkpoint, _, found) = super::cutover::check_pack(&later, &shard).expect("checks");
    assert_eq!(checkpoint.as_deref(), Some("2005-02-infiltration"));
    assert_eq!(
        found,
        ["saved static 0x70009001 (weenie 9621, House): 2005-02-infiltration's keys.toml moves its placement to 0x70009005"]
    );
    let (checkpoint, _, found) = super::cutover::check_pack(&base, &shard).expect("checks");
    assert_eq!((checkpoint, found.len()), (None, 0));
    let args = |pack: &Path| -> Vec<String> {
        vec![
            "--pack".into(),
            pack.to_string_lossy().into_owned(),
            "--shard".into(),
            shard.to_string_lossy().into_owned(),
        ]
    };
    assert!(!super::cutover::run(&args(&later)).expect("runs"));
    assert!(super::cutover::run(&args(&base)).expect("runs"));
    assert_eq!(std::fs::read(&shard).expect("read"), before, "only read");
    // Numbered by the world's keys (a server started it on the keyed world), its house since saved
    // under the guid the keys give it.
    rows("DELETE FROM biota;");
    {
        let db = empyrean_store::SqliteShard::open(&shard).expect("opens");
        let keys = empyrean_common::world_keys::WorldKeys::of(
            "2005-02-infiltration",
            [(0x7000_9001, 0x7000_9005)],
        )
        .expect("keys");
        assert!(
            empyrean_store::saved_placements::take_world_keys(db.connection(), &keys)
                .expect("checks")
                .is_empty()
        );
    }
    rows("INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009005, 9621, 53);");
    assert!(super::cutover::run(&args(&later)).expect("runs"));
    let (checkpoint, _, found) = super::cutover::check_pack(&base, &shard).expect("checks");
    assert_eq!(checkpoint.as_deref(), Some("2005-02-infiltration"));
    assert_eq!(
        found,
        ["saved static 0x70009005 (weenie 9621, House), saved under 2005-02-infiltration's keys: this world has no placement 0x70009005"]
    );
    assert!(!super::cutover::run(&args(&base)).expect("runs"));
    // Once the house is somebody's, the keyed world is refused too: it doesn't have the house.
    let owned = "INSERT INTO biota_properties_i_i_d (object_Id, type, value) VALUES (0x70009005, 32, 0x50000001);
        INSERT INTO biota_properties_d_i_d (object_Id, type, value) VALUES (0x70009005, 42, 11);";
    rows(owned);
    let gone = [
        "saved static 0x70009005 (weenie 9621, House) of 0x50000001: this world doesn't have it",
    ];
    let (_, _, found) = super::cutover::check_pack(&later, &shard).expect("checks");
    assert_eq!(found, gone);
    assert!(!super::cutover::run(&args(&later)).expect("runs"));
    // So is a world without keys, for a shard that was never numbered by any.
    rows("DELETE FROM world_numbering;");
    let (checkpoint, _, found) = super::cutover::check_pack(&base, &shard).expect("checks");
    assert_eq!(checkpoint, None);
    assert_eq!(found, gone);
    assert!(!super::cutover::run(&args(&base)).expect("runs"));
    // Neither a pack nor a world and layer, or both: the usage.
    assert!(super::cutover::run(&["--shard".into(), "x".into()]).is_err());
    let mut both = args(&base);
    both.extend([
        "--world".into(),
        "w.toml".into(),
        "--layer".into(),
        "base".into(),
    ]);
    assert!(super::cutover::run(&both).is_err());
}

/// A world with rules of its own builds a pack that carries them, and its `world.sql` and
/// `empyrean.sql` build the same pack, rules and all; a pack that changes a rule differs from it
/// there. A world without rules builds a pack with no rules table at all.
#[test]
fn a_worlds_rules_are_carried_in_its_pack_and_through_its_sql() {
    use empyrean_common::world_rules::{Allowed, Start, WorldRules};
    use empyrean_content::pack::TableId;
    let mut c = sample();
    empyrean_world_db::number(&mut c);
    let plain = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
    assert_eq!(plain.count(TableId::RULES), 0);
    assert!(!crate::world_sql::write(&c)
        .expect("the SQL")
        .empyrean
        .contains("empyrean_rules"));
    c.rules = Some(WorldRules {
        max_level: Some(50),
        start: Some(Start::CharGen),
        heritages: Some(Allowed::Only(vec![1, 2])),
        ..WorldRules::default()
    });
    let original = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
    assert_eq!(
        original
            .get::<WorldRules>(TableId::RULES, 1)
            .expect("reads"),
        c.rules
    );
    let found = differences(&original, &pack_from_sql(&c)).expect("compared");
    assert!(found.is_empty(), "{found:?}");
    let mut other = c.clone();
    other.rules.as_mut().unwrap().max_level = Some(60);
    let changed = Pack::from_bytes(pack_of(&other).expect("a pack")).expect("reads");
    let found = differences(&original, &changed).expect("compared");
    assert!(
        found.len() == 1 && found[0].contains("max_level"),
        "{found:?}"
    );
}

/// A world's own loot pools and kind mixes are carried in its pack and through its SQL, which
/// builds the same pack back; a pack whose pool weighs a class otherwise differs from it there. A
/// world without them has neither table nor SQL for them. A layer whose pool names a class the
/// world has no weenie of fails its check.
#[test]
fn a_worlds_loot_pools_are_carried_in_its_pack_and_sql_and_a_pool_naming_no_class_fails_its_check()
{
    use empyrean_content::loot_pools::{LootMix, LootPool, MixEntry, PoolEntry};
    use empyrean_content::pack::TableId;
    let mut c = sample();
    empyrean_world_db::number(&mut c);
    let plain = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
    assert_eq!(
        (
            plain.count(TableId::LOOT_POOL),
            plain.count(TableId::LOOT_MIX)
        ),
        (0, 0)
    );
    assert!(!crate::world_sql::write(&c)
        .expect("the SQL")
        .empyrean
        .contains("empyrean_loot"));
    let class = |class: u32, weight: u32, heritage: Option<&str>| PoolEntry {
        spell_code: None,
        script: None,
        class,
        weight,
        heritage: heritage.map(str::to_owned),
        weapon_type: None,
        armor_type: None,
    };
    c.loot_pools = vec![LootPool {
        kind: "Jewelry".into(),
        tier: 2,
        entries: vec![class(11, 2, None), class(12, 1, Some("Sho"))],
    }];
    c.loot_mixes = vec![LootMix {
        group: "MagicItem".into(),
        selection: 2601,
        entries: vec![MixEntry {
            kind: "Jewelry".into(),
            weight: 1,
            tier: None,
        }],
    }];
    let original = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
    let pools: Vec<LootPool> = original
        .all(TableId::LOOT_POOL)
        .expect("reads")
        .into_iter()
        .map(|(_, p)| p)
        .collect();
    assert_eq!(pools, c.loot_pools);
    assert_eq!(original.count(TableId::LOOT_MIX), 1);
    let found = differences(&original, &pack_from_sql(&c)).expect("compared");
    assert!(found.is_empty(), "{found:?}");
    let mut other = c.clone();
    other.loot_pools[0].entries[0].weight = 5;
    let changed = Pack::from_bytes(pack_of(&other).expect("a pack")).expect("reads");
    let found = differences(&original, &changed).expect("compared");
    assert!(found.len() == 1 && found[0].contains("weight"), "{found:?}");

    let dir = Scratch::new("loot-pools");
    let path = world(
        &dir.0,
        &sample(),
        &[(
            "2027-01-own-loot",
            Some(
                "[[loot_pool]]
kind = \"Gem\"
tier = 1
[[loot_pool.entry]]
class = 11
[[loot_pool.entry]]
class = 4000
",
            ),
        )],
    );
    let checks = empyrean_world_db::world::open(&path, None)
        .expect("opened")
        .check();
    let errors = checks[1].errors();
    assert!(
        errors
            .iter()
            .any(|e| e == "loot-pool 1 gem entry[1]: class 4000 is in no weenie"),
        "{errors:?}"
    );
    assert!(checks[0].errors().is_empty(), "{:?}", checks[0].errors());
}

/// A New Dereth world's pack carries when its calendar starts, as its world file says: its
/// `[calendar] starts_at`, else the first moment of the month its base opens; neither changes the
/// world's dataset id. A world of an era on ACE's calendar carries none, and a start that is not a
/// moment in UTC refuses the build.
#[test]
fn a_new_dereth_worlds_pack_carries_when_its_calendar_starts() {
    use empyrean_common::calendar::WorldCalendar;
    use empyrean_common::era::EraId;
    use empyrean_content::pack::TableId;
    let dir = Scratch::new("calendar-pack");
    let built = |name: &str, era: EraId, calendar: &str| {
        let world_dir = dir.0.join(name);
        let mut c = sample();
        c.era = era;
        let path = world(&world_dir, &c, &[]);
        let mut text = std::fs::read_to_string(&path).expect("world.toml");
        text.push_str(calendar);
        std::fs::write(&path, text).expect("world.toml");
        let out = world_dir.join("world.pack");
        let args: Vec<String> = ["--world", path.to_str().expect("utf-8"), "--out"]
            .iter()
            .map(|s| (*s).to_owned())
            .chain(std::iter::once(out.to_string_lossy().into_owned()))
            .collect();
        super::run_build(&args).map(|_| Pack::open(&out).expect("reads"))
    };
    let start = |p: &Pack| {
        p.get::<WorldCalendar>(TableId::CALENDAR, 1)
            .expect("reads")
            .map(|c| c.starts_at)
    };
    let launched = built(
        "launched",
        EraId::NewDereth,
        "[base]\nmonth = \"2026-12\"\n[calendar]\nstarts_at = \"2026-12-05T18:00:00Z\"\n",
    )
    .expect("builds");
    assert_eq!(start(&launched).as_deref(), Some("2026-12-05T18:00:00Z"));
    let opening = built(
        "opening",
        EraId::NewDereth,
        "[base]\nmonth = \"2026-12\"\n[calendar]\nstarts_at = \"\"\n",
    )
    .expect("builds");
    assert_eq!(start(&opening).as_deref(), Some("2026-12-01T00:00:00Z"));
    assert_eq!(launched.header().dataset_id, opening.header().dataset_id);
    let none = built("none", EraId::NewDereth, "").expect("builds");
    assert_eq!(none.count(TableId::CALENDAR), 0);
    assert_eq!(launched.header().dataset_id, none.header().dataset_id);
    // ACE's calendar takes no start, whatever the world file says.
    let eor = built(
        "eor",
        EraId::Eor,
        "[calendar]\nstarts_at = \"2026-12-05T18:00:00Z\"\n",
    )
    .expect("builds");
    assert_eq!(eor.count(TableId::CALENDAR), 0);
    let refused = built(
        "refused",
        EraId::NewDereth,
        "[calendar]\nstarts_at = \"soon\"\n",
    )
    .unwrap_err();
    assert!(refused.contains("is not a moment in UTC"), "{refused}");
}

/// The small world the digests are pinned on: a base of one pack (one file with Windows line
/// endings, one in the world builder's `records/`), patches with a pack and a note each, and a
/// land built by a converter from a file it names and its ledger. Its world file's `lineage` is
/// `lineage`.
fn golden_world(dir: &Path, lineage: &[&str]) -> PathBuf {
    let put = |rel: &str, text: &str| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().expect("a folder")).expect("folder");
        std::fs::write(p, text).expect("written");
    };
    let list = lineage
        .iter()
        .map(|id| format!("\"{id}\""))
        .collect::<Vec<_>>()
        .join(", ");
    put(
        "world.toml",
        &format!(
            "# A world.\nformat_version = 1\nkey = \"golden\"\ngame = \"ac1\"\ntitle = \"Golden \\\"one\\\"\"\npacks = [\"base\"]\nlineage = [{list}]\n\n[land]\nconverter = \"dereth-art newdereth-world\"\nconverter_args = [\"--vaults\", \"land/vaults.txt\", \"--table\", \"fitted\"]\nledger = \"land/generations.tsv\"\ncell_iteration = 7\ncontent_sha256 = \"ab\"\ngeneration = 2\n"
        ),
    );
    put("base/pack.toml", "name = \"base\"\n");
    put("base/rows/weenie.toml", "[[weenie]]\r\nclass = 1\r\n");
    put("base/records/kept.toml", "not = \"read\"\n");
    put("land/vaults.txt", "a vault\n");
    put("land/generations.tsv", "1\tab\n");
    for (n, id) in lineage.iter().enumerate() {
        let after = if n == 0 { "" } else { lineage[n - 1] };
        put(
            &format!("patches/{id}/patch.toml"),
            &format!(
                "id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-01\"\nafter = \"{after}\"\npacks = [\"fix\"]\n",
                &id[..7]
            ),
        );
        put(&format!("patches/{id}/README.md"), "notes\n");
        put(
            &format!("patches/{id}/packs/fix/pack.toml"),
            "name = \"fix\"\n",
        );
    }
    dir.join("world.toml")
}

fn sha_hex(text: &str) -> String {
    super::release::hex(&<sha2::Sha256 as sha2::Digest>::digest(text.as_bytes()))
}

/// A layer's digest is the definition's text hashed, whatever builds it: the base's of the world
/// file as canonical JSON (no lineage, the land cut to its iterations) and its pack's files as
/// their parsed values in canonical JSON, the world builder's `records/` among them; a patch's of
/// the digest below, its own `.toml` files and its packs', but not its notes. The land's is of
/// `[land]` whole and the files it names, one that isn't TOML by its bytes. These values are
/// pinned: the release script's own reading of the definition must reach the same ones.
#[test]
fn a_layers_digest_is_its_definitions_text_hashed_and_pinned() {
    let dir = Scratch::new("digest-golden");
    let path = golden_world(&dir.0, &["2000-01-first"]);
    let i = super::digest::inputs_of(&path).expect("digests");
    let f = |text: &str| sha_hex(text);
    let base = format!(
        "dereth-world-layer 1\nlayer base\nworld {}\nfile base/pack.toml {}\nfile base/records/kept.toml {}\nfile base/rows/weenie.toml {}\n",
        r#"{"format_version":1,"game":"ac1","key":"golden","land":{"cell_iteration":7},"packs":["base"],"title":"Golden \"one\""}"#,
        f(r#"{"name":"base"}"#),
        f(r#"{"not":"read"}"#),
        f(r#"{"weenie":[{"class":1}]}"#),
    );
    let first = format!(
        "dereth-world-layer 1\nlayer 2000-01-first\nbelow {}\nfile patches/2000-01-first/patch.toml {}\nfile patches/2000-01-first/packs/fix/pack.toml {}\n",
        f(&base),
        f(r#"{"after":"","date":"2000-01-01","id":"2000-01-first","packs":["fix"],"title":"2000-01-first"}"#),
        f(r#"{"name":"fix"}"#),
    );
    let land = format!(
        "dereth-world-land 1\nland {}\nfile land/generations.tsv {}\nfile land/vaults.txt {}\n",
        r#"{"cell_iteration":7,"content_sha256":"ab","converter":"dereth-art newdereth-world","converter_args":["--vaults","land/vaults.txt","--table","fitted"],"generation":2,"ledger":"land/generations.tsv"}"#,
        f("1\tab\n"),
        f("a vault\n"),
    );
    assert_eq!(i.format_version, 1);
    assert_eq!(
        i.layers
            .iter()
            .map(|l| (l.id.as_str(), l.written, l.digest.clone()))
            .collect::<Vec<_>>(),
        [
            ("base", true, f(&base)),
            ("2000-01-first", false, f(&first))
        ]
    );
    let l = i.land.as_ref().expect("a land");
    assert_eq!(
        (l.digest.clone(), l.content_sha256.as_deref(), l.generation),
        (f(&land), Some("ab"), Some(2))
    );
    // Pinned, so the definition can't move unseen.
    assert_eq!(
        (
            i.layers[0].digest.as_str(),
            i.layers[1].digest.as_str(),
            l.digest.as_str()
        ),
        (GOLDEN_BASE, GOLDEN_FIRST, GOLDEN_LAND)
    );
}

/// What lies beside a world's folder is no part of it.
#[test]
fn a_lands_digest_takes_no_file_from_outside_the_world() {
    let dir = Scratch::new("digest-outside");
    let world = dir.0.join("world");
    let path = golden_world(&world, &["2000-01-first"]);
    let text = std::fs::read_to_string(&path).unwrap();
    let asks = text.replace("\"land/vaults.txt\"", "\"../vaults.txt\"");
    assert_ne!(asks, text);
    std::fs::write(&path, asks).unwrap();
    let digest = || {
        super::digest::inputs_of(&path)
            .unwrap()
            .land
            .unwrap()
            .digest
    };
    let without = digest();
    std::fs::write(dir.0.join("vaults.txt"), "someone's own").unwrap();
    assert_eq!(digest(), without);
}

const GOLDEN_BASE: &str = "0ee25f9ef53a441d6f7342dc4575ca7cb40b4600103b29ad3d29566c4e9191fe";
const GOLDEN_FIRST: &str = "a87304a0d8e5aa7b1ff019910e8bdfe63e62d07dfb2f9757a79742dba56c2ad6";
const GOLDEN_LAND: &str = "4789176a21eb0fe39873fefb0034f30ebd9c36b8c78d5dd3fe9d55f5ded3313b";

/// A layer's digest moves when a value in its files changes, its own or a layer's below, and
/// only then: not for line endings, a note, a comment in the world builder's `records/` or in the
/// world file, a layer added above it, or the land's recipe; a value in `records/` moves its layer
/// and those above; a data file's iteration in `[land]` is the base's, so it moves them all. The
/// land's digest moves with the files its recipe names.
#[test]
fn a_layers_digest_moves_with_a_value_in_its_files_and_nothing_else() {
    let dir = Scratch::new("digest-moves");
    let path = golden_world(&dir.0, &["2000-01-first", "2000-02-second"]);
    let digests = || {
        let i = super::digest::inputs_of(&path).expect("digests");
        (
            i.layers
                .iter()
                .map(|l| l.digest.clone())
                .collect::<Vec<_>>(),
            i.land.map(|l| l.digest),
        )
    };
    let (start, land) = digests();
    let edit = |rel: &str, f: &dyn Fn(String) -> String| {
        let p = dir.0.join(rel);
        let text = std::fs::read_to_string(&p).expect("read");
        std::fs::write(&p, f(text)).expect("written");
    };
    // No value changes.
    edit("base/pack.toml", &|t| t.replace('\n', "\r\n"));
    edit("patches/2000-01-first/README.md", &|t| t + "more\n");
    edit("base/records/kept.toml", &|t| format!("# kept\n{t}"));
    edit("world.toml", &|t| {
        t.replace("# A world.", "# A world, said again.")
    });
    assert_eq!(digests(), (start.clone(), land.clone()));
    // A third layer: the two below keep theirs.
    let three = Scratch::new("digest-three");
    let more = golden_world(
        &three.0,
        &["2000-01-first", "2000-02-second", "2000-03-third"],
    );
    let i = super::digest::inputs_of(&more).expect("digests");
    assert_eq!(
        i.layers[..2]
            .iter()
            .map(|l| l.digest.clone())
            .collect::<Vec<_>>(),
        start[..2],
        "a layer added above changes none below"
    );
    // The base's records: every layer moves.
    edit("base/records/kept.toml", &|t| t + "more = 1\n");
    let (records, l) = digests();
    assert!(records.iter().zip(&start).all(|(a, b)| a != b));
    assert_eq!(l, land, "records aren't the land's");
    // The first patch's rows: it and the layer above move, the base doesn't.
    edit("patches/2000-01-first/packs/fix/pack.toml", &|t| {
        t + "version = \"2\"\n"
    });
    let (now, l) = digests();
    assert_eq!(now[0], records[0]);
    assert!(now[1] != records[1] && now[2] != records[2]);
    assert_eq!(l, land, "rows aren't the land's");
    // The land's file: the land moves, no layer does.
    edit("land/vaults.txt", &|t| t + "another\n");
    let (after, l) = digests();
    assert_eq!(after, now);
    assert_ne!(l, land);
    // A data file's iteration is the base's, and so every layer's.
    edit("world.toml", &|t| {
        t.replace("cell_iteration = 7", "cell_iteration = 8")
    });
    let (last, _) = digests();
    assert!(last.iter().zip(&after).all(|(a, b)| a != b));
}

/// A pack's world builder folders count as the definition says: every `.toml` file under its
/// `records/` and `edits/`, by its values, and every file under its `art/` (a note there too), by
/// its bytes with each `\r\n` read as `\n`; not a note in `records/` or `edits/`, its server's
/// SQL, or a folder named `art` deeper in the pack. A value in `edits/`, a picture's bytes and a
/// picture taken away move its layer and those above, not the base; a picture's line endings
/// don't. The digest is pinned: the release script's own reading must reach the same.
#[test]
fn a_packs_records_edits_and_art_count_toward_its_layers_digest() {
    let dir = Scratch::new("digest-builder");
    let path = golden_world(&dir.0, &["2000-01-first", "2000-02-second"]);
    let put = |rel: &str, bytes: &[u8]| {
        let p = dir.0.join("patches/2000-01-first/packs/fix").join(rel);
        std::fs::create_dir_all(p.parent().expect("a folder")).expect("folder");
        std::fs::write(p, bytes).expect("written");
    };
    let glb: &[u8] = b"glTF\x02\x00\r\n\x00\xff";
    put(
        "records/contracts.toml",
        b"[[contract]]\nid = 1\nname = \"A\"\n",
    );
    put("records/README.md", b"notes\n");
    put(
        "edits/landblocks/A9B4.toml",
        b"[[object]]\nat = [1.0, 2.0, 3.0]\n",
    );
    put("edits/landblocks/notes.txt", b"notes\n");
    put("art/stripes.svg", b"<svg/>\n");
    put("art/models/arch.glb", glb);
    put("art/README.md", b"where the pictures are from\n");
    put("server/sql/extra.sql", b"-- rows\n");
    put("docs/art/picture.png", b"not art\n");
    let digests = || {
        super::digest::inputs_of(&path)
            .expect("digests")
            .layers
            .iter()
            .map(|l| l.digest.clone())
            .collect::<Vec<_>>()
    };
    let start = digests();
    let f = |text: &str| sha_hex(text);
    let b = |bytes: &[u8]| super::release::hex(&<sha2::Sha256 as sha2::Digest>::digest(bytes));
    let fix = "patches/2000-01-first/packs/fix";
    let first = format!(
        "dereth-world-layer 1\nlayer 2000-01-first\nbelow {GOLDEN_BASE}\nfile patches/2000-01-first/patch.toml {}\nfile {fix}/art/README.md {}\nfile {fix}/art/models/arch.glb {}\nfile {fix}/art/stripes.svg {}\nfile {fix}/edits/landblocks/A9B4.toml {}\nfile {fix}/pack.toml {}\nfile {fix}/records/contracts.toml {}\n",
        f(r#"{"after":"","date":"2000-01-01","id":"2000-01-first","packs":["fix"],"title":"2000-01-first"}"#),
        f("where the pictures are from\n"),
        b(b"glTF\x02\x00\n\x00\xff"),
        f("<svg/>\n"),
        f(r#"{"object":[{"at":[{"float":"3ff0000000000000"},{"float":"4000000000000000"},{"float":"4008000000000000"}]}]}"#),
        f(r#"{"name":"fix"}"#),
        f(r#"{"contract":[{"id":1,"name":"A"}]}"#),
    );
    assert_eq!(start[0], GOLDEN_BASE);
    assert_eq!(start[1], f(&first));
    assert_eq!(start[1], GOLDEN_FIRST_BUILDER_FOLDERS);
    // Notes outside `art/`, the server's SQL, a deeper `art`, a picture's line endings: nothing.
    put("records/README.md", b"more notes\n");
    put("edits/landblocks/notes.txt", b"more notes\n");
    put("server/sql/extra.sql", b"-- more rows\n");
    put("docs/art/picture.png", b"still not art\n");
    put("art/stripes.svg", b"<svg/>\r\n");
    assert_eq!(digests(), start);
    // A value in `edits/`, a picture's bytes, a note in `art/`, a picture taken away: the layer and
    // the one above move, the base doesn't.
    let mut was = start;
    let moves: [(&str, &dyn Fn()); 4] = [
        ("an edit", &|| {
            put(
                "edits/landblocks/A9B4.toml",
                b"[[object]]\nat = [1.0, 2.0, 4.0]\n",
            )
        }),
        ("a picture", &|| put("art/stripes.svg", b"<svg></svg>\n")),
        ("a note in art", &|| put("art/README.md", b"drawn anew\n")),
        ("a picture taken away", &|| {
            std::fs::remove_file(dir.0.join(fix).join("art/models/arch.glb")).expect("removed");
        }),
    ];
    for (what, change) in moves {
        change();
        let now = digests();
        assert_eq!(now[0], was[0], "{what}");
        assert!(now[1] != was[1] && now[2] != was[2], "{what}");
        was = now;
    }
}

/// The first patch of the world [`a_packs_records_edits_and_art_count_toward_its_layers_digest`]
/// writes, with its pack's `records/`, `edits/` and `art/`.
const GOLDEN_FIRST_BUILDER_FOLDERS: &str =
    "2c41589de9b20a64215a7303df640268b223ad224e9fb80bdc6ec4e33928149b";

/// Canonical JSON orders a table's keys by their bytes, has no spaces, and escapes only quotes,
/// backslashes and control characters; a date or time is written from its parts, a zero offset
/// as `Z` and the fraction to the microsecond without trailing zeros.
#[test]
fn canonical_json_orders_keys_and_escapes_only_what_it_must() {
    let v: toml::Value = toml::from_str(
        "b = [1, true, \"t\\u0001\\\"\\\\\\n/\u{e9}\"]\na = { z = 1.5, y = 1979-05-27T07:32:00Z }\n",
    )
    .expect("toml");
    assert_eq!(
        super::digest::canonical(&v),
        "{\"a\":{\"y\":{\"datetime\":\"1979-05-27T07:32:00Z\"},\"z\":{\"float\":\"3ff8000000000000\"}},\"b\":[1,true,\"t\\u0001\\\"\\\\\\n/\u{e9}\"]}"
    );
    let times: toml::Value = toml::from_str(
        "a = 1979-05-27 07:32:00+00:00\nb = 1979-05-27T07:32:00.500000000-07:30\nc = 07:32:00.000001\nd = 1979-05-27\n",
    )
    .expect("toml");
    assert_eq!(
        super::digest::canonical(&times),
        "{\"a\":{\"datetime\":\"1979-05-27T07:32:00Z\"},\"b\":{\"datetime\":\"1979-05-27T07:32:00.5-07:30\"},\"c\":{\"datetime\":\"07:32:00.000001\"},\"d\":{\"datetime\":\"1979-05-27\"}}"
    );
}

/// A layer's digest is of what its TOML files say, not how: a comment, blank lines, spacing, the
/// order of keys and another way to write the same value change no digest, while a changed value
/// moves its layer's and every layer's above.
#[test]
fn a_comment_changes_no_digest_and_a_value_moves_it() {
    let dir = Scratch::new("digest-comments");
    let path = golden_world(&dir.0, &["2000-01-first", "2000-02-second"]);
    let digests = || {
        super::digest::inputs_of(&path)
            .expect("digests")
            .layers
            .iter()
            .map(|l| l.digest.clone())
            .collect::<Vec<_>>()
    };
    let start = digests();
    let write = |rel: &str, text: &str| std::fs::write(dir.0.join(rel), text).expect("written");
    write(
        "base/rows/weenie.toml",
        "# the weenies\n\n[[weenie]]   # one\nclass = 0x1   # in hex\n",
    );
    write(
        "patches/2000-01-first/patch.toml",
        "# the first patch\npacks = [ \"fix\", ]\nafter = ''\ndate = \"2000-01-01\"\ntitle = \"2000-01-first\"\nid = \"2000-01-first\"\n",
    );
    write(
        "patches/2000-02-second/packs/fix/pack.toml",
        "name = \"fix\" # a note\n",
    );
    assert_eq!(digests(), start, "comments and layout change nothing");
    write(
        "patches/2000-01-first/packs/fix/pack.toml",
        "name = \"fix\"\nversion = \"2\"\n",
    );
    let after = digests();
    assert_eq!(after[0], start[0]);
    assert!(
        after[1] != start[1] && after[2] != start[2],
        "a value moves it"
    );
}

/// The shape of a world the version rule reads.
fn shape(format: u64, layers: &[(&str, bool, &str)], land: Option<&str>) -> super::release::Shape {
    super::release::Shape {
        format_version: format,
        layers: layers
            .iter()
            .map(|(id, w, d)| ((*id).to_owned(), *w, Some((*d).to_owned())))
            .collect(),
        land: land.map(str::to_owned),
        sql_zipped: true,
    }
}

/// The version moves by one rule: the first release is 0.1.0; a grown format moves the major
/// number, or before 1.0 the minor; a layer added, taken away, moved, or newly written or unwritten moves the minor; any
/// other change of a layer's digest or the land's, or the packs' world SQL newly zipped, moves the
/// patch; nothing changed is nothing to release; a format that went back is refused.
#[test]
fn the_version_moves_by_one_rule() {
    use super::release::{change, next_version, Change};
    let was = shape(1, &[("base", true, "a"), ("2000-01-x", false, "b")], None);
    let m = |release: &str| super::release::Manifest {
        world: "w".into(),
        release: release.into(),
        layers: Vec::new(),
        previous: None,
        format_version: Some(1),
        builder: None,
        land: None,
    };
    let next = |now: &super::release::Shape| -> Option<String> {
        change(Some(&was), now)
            .expect("a change")
            .map(|c| next_version(Some(&m("v1.4.2")), &c).expect("numbered"))
    };
    assert_eq!(change(None, &was).expect("first"), Some(Change::First));
    assert_eq!(next_version(None, &Change::First).expect("first"), "0.1.0");
    assert_eq!(next(&was), None, "nothing changed");
    assert_eq!(
        next(&shape(
            2,
            &[("base", true, "a"), ("2000-01-x", false, "b")],
            None
        ))
        .as_deref(),
        Some("2.0.0")
    );
    let grown = change(
        Some(&was),
        &shape(2, &[("base", true, "a"), ("2000-01-x", false, "b")], None),
    )
    .expect("a change")
    .expect("a grown format");
    for (before, after) in [
        ("v0.1.2", "0.2.0"),
        ("v0.9.1", "0.10.0"),
        ("v1.0.0", "2.0.0"),
    ] {
        assert_eq!(
            next_version(Some(&m(before)), &grown).expect("numbered"),
            after,
            "a grown format after {before}"
        );
    }
    for (layers, why) in [
        (
            vec![
                ("base", true, "a"),
                ("2000-01-x", false, "b"),
                ("2000-02-y", false, "c"),
            ],
            "a layer added",
        ),
        (vec![("base", true, "a")], "a layer taken away"),
        (
            vec![("base", true, "a"), ("2000-01-x", true, "b")],
            "newly written",
        ),
        (
            vec![("2000-01-x", false, "b"), ("base", true, "a")],
            "moved",
        ),
    ] {
        assert_eq!(
            next(&shape(1, &layers, None)).as_deref(),
            Some("1.5.0"),
            "{why}"
        );
    }
    assert_eq!(
        next(&shape(
            1,
            &[("base", true, "a"), ("2000-01-x", false, "B")],
            None
        ))
        .as_deref(),
        Some("1.4.3")
    );
    assert_eq!(
        next(&shape(
            1,
            &[("base", true, "a"), ("2000-01-x", false, "b")],
            Some("l")
        ))
        .as_deref(),
        Some("1.4.3"),
        "the land's recipe"
    );
    // A release before the packs' world SQL was zipped, and the same world zipped now.
    let unzipped = super::release::Shape {
        sql_zipped: false,
        ..was.clone()
    };
    let zipped = change(Some(&unzipped), &was).expect("a change");
    assert_eq!(
        zipped
            .as_ref()
            .map(|c| next_version(Some(&m("v1.4.2")), c).expect("numbered"))
            .as_deref(),
        Some("1.4.3")
    );
    assert!(zipped.expect("a change").to_string().contains("zipped"));
    assert_eq!(change(Some(&was), &unzipped).expect("no change"), None);
    let e = change(Some(&shape(2, &[], None)), &shape(1, &[], None)).expect_err("refused");
    assert!(e.contains("went back"), "{e}");
}

/// Each pack's world SQL is zipped beside it, and the manifest names the zip with the SHA-256 and
/// size of the SQL it holds. A release made before releases zipped it is followed by one that zips
/// the packs it names and packs nothing: a patch that moves no layer's version, its packs staying
/// in the release that made them.
#[test]
fn each_packs_world_sql_is_zipped_and_a_release_before_zips_is_followed_by_one_zipping_them() {
    use sha2::Digest as _;
    use std::io::Read as _;
    let dir = Scratch::new("release-zips");
    let path = world(
        &dir.0,
        &sample(),
        &[(
            "1999-12-sudden-season",
            Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n"),
        )],
    );
    keyed(&path);
    let root = dir.0.join("releases");
    let m1 = released(&path, "v0.1.0", None, &root.join("v0.1.0")).expect("released");
    let pack = m1.layers[0].pack.clone().expect("the base is packed");
    let z = pack.world_sql.clone().expect("its world SQL zipped");
    assert_eq!(
        (z.release.as_str(), z.asset.as_str()),
        ("v0.1.0", "base.world.sql.zip")
    );
    let sql = std::fs::read(root.join("v0.1.0/base.world.sql")).expect("written");
    let unzipped = |release: &str| {
        let file = std::fs::File::open(root.join(release).join("base.world.sql.zip")).expect("zip");
        let mut zip = zip::ZipArchive::new(file).expect("a zip");
        let mut out = Vec::new();
        zip.by_name("base.world.sql")
            .expect("its one file")
            .read_to_end(&mut out)
            .expect("read");
        out
    };
    assert_eq!(unzipped("v0.1.0"), sql);
    assert_eq!(z.sha256, super::release::hex(&sha2::Sha256::digest(&sql)));
    assert_eq!(z.size, sql.len() as u64);
    let e = released(&path, "v0.1.1", Some(&m1), &dir.0.join("none")).expect_err("refused");
    assert!(e.contains("nothing changed"), "{e}");

    // The same release as a builder that didn't zip made it.
    let mut before = m1.clone();
    for l in &mut before.layers {
        if let Some(p) = &mut l.pack {
            p.world_sql = None;
        }
    }
    let m2 = released(&path, "v0.1.1", Some(&before), &root.join("v0.1.1")).expect("zipped");
    let base = &m2.layers[0];
    let p2 = base.pack.as_ref().expect("packed");
    assert_eq!((p2.release.as_str(), &p2.sha256), ("v0.1.0", &pack.sha256));
    let z2 = p2.world_sql.as_ref().expect("zipped now");
    assert_eq!((z2.release.as_str(), &z2.sha256), ("v0.1.1", &z.sha256));
    assert_eq!(unzipped("v0.1.1"), sql);
    for (was, now) in m1.layers.iter().zip(&m2.layers) {
        assert_eq!(m1.layer_version(was), m2.layer_version(now), "{}", now.id);
    }
    assert!(super::release::version_faults(Some(&before), &m2).is_empty());
    let mut files: Vec<String> = std::fs::read_dir(root.join("v0.1.1"))
        .expect("read")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(files, ["SHA256SUMS", "base.world.sql.zip", "manifest.json"]);
}

/// The release follows the rule: a version that isn't the rule's, and a release with nothing
/// changed, are refused before anything is folded or written; a layer keeps the version it had
/// while its files and pack stand, and takes the release's when either moves. A manifest from
/// before layers had digests reads, and every layer after it takes the new version.
#[test]
fn a_release_is_numbered_by_the_rule_and_each_layer_by_its_last_change() {
    use super::release::{version_faults, Manifest};
    let dir = Scratch::new("release-versions");
    let path = world(
        &dir.0,
        &sample(),
        &[
            (
                "1999-12-sudden-season",
                Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n"),
            ),
            ("2000-01-dark-thaw", None),
        ],
    );
    keyed(&path);
    let e = released(&path, "v0.2.0", None, &dir.0.join("x")).expect_err("refused");
    assert!(e.contains("the rule gives v0.1.0"), "{e}");
    assert!(!dir.0.join("x").exists(), "nothing written");
    let m1 = released(&path, "v0.1.0", None, &dir.0.join("v0.1.0")).expect("released");
    assert_eq!(m1.previous, None);
    assert_eq!(m1.format_version, Some(1));
    assert!(m1
        .layers
        .iter()
        .all(|l| l.version.as_deref() == Some("0.1.0") && l.digest.is_some()));
    let e = released(&path, "v0.1.1", Some(&m1), &dir.0.join("y")).expect_err("refused");
    assert!(e.contains("nothing to release"), "{e}");
    // A comment is nothing to release; the top patch's title is: a patch release, and only that
    // layer moves.
    let top = dir
        .0
        .join("patches")
        .join("2000-01-dark-thaw")
        .join("patch.toml");
    append(&top, "# reviewed\n");
    let e = released(&path, "v0.1.1", Some(&m1), &dir.0.join("y")).expect_err("refused");
    assert!(e.contains("nothing to release"), "{e}");
    let text = std::fs::read_to_string(&top).expect("patch.toml");
    std::fs::write(
        &top,
        text.replace("title = \"2000-01-dark-thaw\"", "title = \"Dark Thaw\""),
    )
    .expect("written");
    let e = released(&path, "v0.2.0", Some(&m1), &dir.0.join("z")).expect_err("refused");
    assert!(e.contains("the rule gives v0.1.1"), "{e}");
    let m2 = released(&path, "v0.1.1", Some(&m1), &dir.0.join("v0.1.1")).expect("released");
    assert_eq!(m2.previous.as_deref(), Some("v0.1.0"));
    assert_eq!(
        m2.layers
            .iter()
            .map(|l| l.version.as_deref().unwrap_or(""))
            .collect::<Vec<_>>(),
        ["0.1.0", "0.1.0", "0.1.1"]
    );
    let text = std::fs::read_to_string(dir.0.join("v0.1.1").join("manifest.json")).expect("read");
    assert_eq!(Manifest::parse(&text).expect("reads"), m2);
    assert!(version_faults(Some(&m1), &m2).is_empty());
    // A pack that changed under a version that didn't move is refused, as is a wrong number.
    let mut stale = m2.clone();
    stale.layers[0].pack.as_mut().expect("a pack").sha256 = "0".repeat(64);
    let faults = version_faults(Some(&m1), &stale);
    assert!(
        faults
            .iter()
            .any(|f| f.starts_with("base: its pack changed since v0.1.0")),
        "{faults:?}"
    );
    let mut wrong = m2.clone();
    wrong.release = "v0.2.0".into();
    let faults = version_faults(Some(&m1), &wrong);
    assert!(
        faults.iter().any(|f| f.contains("should be v0.1.1")),
        "{faults:?}"
    );
    // A manifest of the format before digests: it reads, and every layer moves after it.
    let mut old: serde_json::Value = serde_json::from_str(&m1.to_json()).expect("json");
    for k in ["version", "previous", "format_version", "builder", "land"] {
        old.as_object_mut().expect("an object").remove(k);
    }
    for l in old["layers"].as_array_mut().expect("layers") {
        l.as_object_mut().expect("a layer").remove("digest");
        l.as_object_mut().expect("a layer").remove("version");
    }
    let old = Manifest::parse(&old.to_string()).expect("reads");
    assert_eq!(
        (old.layers[0].digest.as_ref(), old.format_version),
        (None, None)
    );
    let m3 = released(&path, "v0.1.1", Some(&old), &dir.0.join("after-old")).expect("released");
    assert!(m3
        .layers
        .iter()
        .all(|l| l.version.as_deref() == Some("0.1.1")));
}

/// A world of source format 2 is checked against the land it is served on (`--land`): a land of
/// the format it names made from its recipe serves it, whatever converter made it; a land of
/// another format fails the check.
#[test]
fn a_format_2_world_checks_the_land_it_is_served_on_by_format_and_recipe() {
    let scratch = Scratch::new("land-format");
    let path = world(&scratch.0, &sample(), &[]);
    let text = std::fs::read_to_string(&path)
        .expect("world.toml")
        .replace("format_version = 1", "format_version = 2")
        + "[land]\nland_format = 1\nrecipes = \"land/recipes.tsv\"\nconverter_args = [\"--sky\", \"ac2\"]\n";
    std::fs::write(&path, text).expect("world.toml");
    let asked = dereth_pack::land::read(&path)
        .expect("reads")
        .expect("a land");
    let land = |format: u32| {
        let dir = scratch.0.join(format!("land-{format}"));
        std::fs::create_dir_all(&dir).expect("folder");
        let built = dereth_pack::land::BuiltLand {
            format,
            revision: 3,
            recipe: asked.recipe_hex(),
            recipe_generation: 1,
            land: 3001,
            world: "test-world land 3001".into(),
            content: "aa".into(),
        };
        std::fs::write(dir.join(dereth_pack::land::BUILT), built.text()).expect("land.toml");
        dir
    };
    let check = |dir: &Path| {
        run_check(&[
            "--world".to_owned(),
            path.display().to_string(),
            "--land".to_owned(),
            dir.display().to_string(),
        ])
    };
    assert_eq!(check(&land(1)), Ok(true));
    assert_eq!(check(&land(2)), Ok(false));
}

/// A release of a world of source format 2 carries its land's recipe as a file of its own, named
/// with its SHA-256 under the manifest's `land`, so a land is built from the release without the
/// world's repository; a recipe that isn't the one the land's digest names is refused.
#[test]
fn a_format_2_worlds_release_carries_the_lands_recipe() {
    use sha2::Digest as _;
    let dir = Scratch::new("release-recipe");
    let path = world(&dir.0, &sample(), &[("1999-12-sudden-season", None)]);
    std::fs::create_dir_all(dir.0.join("land")).expect("land folder");
    std::fs::write(dir.0.join("land/vaults.txt"), "a vault\n").expect("vaults");
    let text = std::fs::read_to_string(&path)
        .expect("world.toml")
        .replace("format_version = 1", "format_version = 2")
        + "[land]\nconverter = \"dereth-art newdereth-world\"\nland_format = 1\nrecipes = \"land/recipes.tsv\"\nconverter_args = [\"--vaults\", \"land/vaults.txt\"]\n";
    std::fs::write(&path, &text).expect("world.toml");
    let recipe = dereth_pack::land::Recipe::of_world(&path).expect("a recipe");
    let inputs = super::digest::inputs_of(&path).expect("digests");
    let open = || super::open(&path, None, &[]);
    let keys_at = |layer: &str| Ok(super::cutover::keys_at(&path, layer)?.and_then(|(_, k)| k));
    let release_with = |recipe: &dereth_pack::land::Recipe, out: &Path| {
        super::release::release(
            &open,
            &keys_at,
            &|_| Ok(None),
            &|_| Ok(Vec::new()),
            &|_| Ok(Vec::new()),
            &super::release::ReleaseOf {
                recipe: Some(recipe),
                ..release_of(&inputs, "v0.1.0", None)
            },
            out,
        )
    };
    let out = dir.0.join("out");
    let m = release_with(&recipe, &out).expect("released");
    let land = m.land.as_ref().expect("a land");
    let file = std::fs::read(out.join(dereth_pack::land::RECIPE)).expect("the recipe file");
    assert_eq!(
        land.recipe,
        Some(super::digest::RecipeAsset {
            asset: dereth_pack::land::RECIPE.into(),
            sha256: super::release::hex(&sha2::Sha256::digest(&file)),
        })
    );
    let carried =
        dereth_pack::land::Recipe::parse(std::str::from_utf8(&file).expect("text")).expect("reads");
    assert_eq!(carried, recipe);
    assert_eq!(
        carried.release_digest().expect("a digest"),
        Some(land.digest.clone())
    );
    assert!(std::fs::read_to_string(out.join("SHA256SUMS"))
        .expect("sums")
        .contains(dereth_pack::land::RECIPE));
    // Read back as the next release reads its previous one.
    let again = super::release::Manifest::parse(&m.to_json()).expect("parses");
    assert_eq!(again.land, m.land);
    // Another recipe than the land's: refused, nothing written.
    let mut other = recipe.clone();
    other
        .files
        .insert("land/vaults.txt".into(), "another vault\n".into());
    let refused = dir.0.join("refused");
    assert_eq!(
        release_with(&other, &refused).map(|_| ()),
        Err("the land's recipe is not the one its digest names".into())
    );
    assert!(!refused.join("manifest.json").exists());
}

/// A world of source format 2's land digest is of its land format and recipe alone
/// (`dereth_pack::land::land_digest`): a file its arguments name moves it, and what
/// `[land.authored]` records of the land it was written on does not.
#[test]
fn a_format_2_worlds_land_digest_is_its_format_and_recipe() {
    let dir = Scratch::new("land-digest-2");
    let path = golden_world(&dir.0, &["2000-01-first"]);
    let text = std::fs::read_to_string(&path).expect("world.toml");
    let start = text.find("[land]").expect("a land");
    let text = text[..start].replace("format_version = 1", "format_version = 2")
        + "[land]\nconverter = \"dereth-art newdereth-world\"\nland_format = 1\nrecipes = \"land/recipes.tsv\"\nconverter_args = [\"--vaults\", \"land/vaults.txt\"]\n\n[land.authored]\ncontent_sha256 = \"aa\"\nland = 1001\n";
    std::fs::write(&path, &text).expect("world.toml");
    let land = |path: &Path| {
        super::digest::inputs_of(path)
            .expect("digests")
            .land
            .expect("a land")
    };
    let first = land(&path);
    let recipe = dereth_pack::land::recipe_digest(
        &["--vaults".to_owned(), "land/vaults.txt".to_owned()],
        &|_| Ok(b"a vault\n".to_vec()),
    )
    .expect("a recipe");
    assert_eq!(
        first.digest,
        dereth_pack::land::land_digest(1, &super::release::hex(&recipe))
    );
    assert_eq!(
        (first.content_sha256.as_deref(), first.generation),
        (Some("aa"), Some(1001))
    );
    std::fs::write(
        &path,
        text.replace("content_sha256 = \"aa\"", "content_sha256 = \"bb\""),
    )
    .expect("world.toml");
    assert_eq!(land(&path).digest, first.digest, "provenance moves nothing");
    std::fs::write(dir.0.join("land/vaults.txt"), "two vaults\n").expect("vaults");
    assert_ne!(land(&path).digest, first.digest, "a recipe file moves it");
}

/// A world's own spell selections, cantrips, mutation scripts and heritages are carried in its pack and through
/// its SQL, which builds the same pack back; a world without them has no table nor SQL for them.
#[test]
fn a_worlds_spell_selections_and_cantrips_are_carried_in_its_pack_and_sql() {
    use empyrean_content::loot_pools::{LootCantrips, LootSpells, SpellFamily};
    use empyrean_content::pack::TableId;
    let mut c = sample();
    empyrean_world_db::number(&mut c);
    let plain = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
    assert_eq!(
        (
            plain.count(TableId::LOOT_SPELLS),
            plain.count(TableId::LOOT_CANTRIPS),
            plain.count(TableId::LOOT_HERITAGE)
        ),
        (0, 0, 0)
    );
    assert!(!crate::world_sql::write(&c)
        .expect("the SQL")
        .empyrean
        .contains("empyrean_loot_spells"));
    let family = |first: u32, n: u32| SpellFamily {
        levels: (first..first + n).collect(),
        weight: 3,
    };
    c.loot_spells = vec![LootSpells {
        code: 6,
        entries: vec![family(100, 8), family(300, 8)],
    }];
    c.loot_cantrips = vec![LootCantrips {
        kind: "Jewelry".into(),
        entries: vec![family(200, 4)],
    }];
    c.loot_mutations = vec![empyrean_content::loot_pools::LootMutation {
        script: "Casters.caster.txt".into(),
        text: "Caster Mutation #1:\nTier chances: 1, 0, 0, 0, 0, 0, 0, 0\n".into(),
    }];
    c.loot_heritages = vec![empyrean_content::loot_pools::LootHeritage {
        kind: "Weapon".into(),
        chance: 33,
        draws: vec![
            empyrean_content::loot_pools::HeritageDraw {
                heritage: "Aluvian".into(),
                weight: 1,
            },
            empyrean_content::loot_pools::HeritageDraw {
                heritage: "Sho".into(),
                weight: 2,
            },
        ],
    }];
    let original = Pack::from_bytes(pack_of(&c).expect("a pack")).expect("reads");
    let spells: Vec<LootSpells> = original
        .all(TableId::LOOT_SPELLS)
        .expect("reads")
        .into_iter()
        .map(|(_, s)| s)
        .collect();
    assert_eq!(spells, c.loot_spells);
    assert_eq!(original.count(TableId::LOOT_CANTRIPS), 1);
    assert_eq!(original.count(TableId::LOOT_MUTATION), 1);
    assert_eq!(original.count(TableId::LOOT_HERITAGE), 1);
    let found = differences(&original, &pack_from_sql(&c)).expect("compared");
    assert!(found.is_empty(), "{found:?}");
}

/// A world whose two written patches each add contract rows in their pack's `records/`: the first
/// adds contract 2701, the second changes its description.
fn world_with_contracts(dir: &Path) -> PathBuf {
    let path = world(
        dir,
        &sample(),
        &[
            (
                "2000-01-first",
                Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n"),
            ),
            (
                "2000-02-second",
                Some("[[weenie]]\nclass = 12\nint = { Value = 9 }\n"),
            ),
        ],
    );
    let records = |id: &str, text: &str| {
        let p = dir.join("patches").join(id).join("packs/fixes/records");
        std::fs::create_dir_all(&p).expect("records folder");
        std::fs::write(p.join("contracts.toml"), text).expect("contracts");
        append(
            &dir.join("patches").join(id).join("patch.toml"),
            "status = \"written\"\n",
        );
    };
    records(
        "2000-01-first",
        "[[contract]]\nid = 2701\nname = \"The Arwic Obelisks\"\nstarted = \"QuestObeliskSearchArwic\"\nprov = { from = \"authored\", by = \"an-author\" }\n\n[[skill]]\nskill = \"Axe\"\n",
    );
    records(
        "2000-02-second",
        "[[contract]]\nid = 2701\ndescription = \"Touch the three obelisks.\"\n",
    );
    path
}

/// A world's contract rows (`[[contract]]` in its packs' `records/`) ride in the pack built at a
/// layer: each records file that writes any, its contract rows alone, in the order of the layers up
/// to it. Rows that don't read, and two files of one layer setting a contract's field otherwise,
/// are refused, naming the files.
#[test]
fn a_worlds_table_rows_ride_in_its_pack_in_layer_order() {
    use dereth_assets::contract_rows::ContractRow;
    use empyrean_content::pack::TableId;
    use empyrean_content::world_tables::TableRows;
    let dir = Scratch::new("contract-rows");
    let path = world_with_contracts(&dir.0);
    let layers = |rows: &[TableRows]| {
        rows.iter()
            .map(|r| (r.layer.clone(), r.file.clone()))
            .collect::<Vec<_>>()
    };
    let first = super::table_rows_of(&path, Some("2000-01-first")).expect("the rows");
    assert_eq!(
        layers(&first),
        [(
            "2000-01-first".to_owned(),
            "patches/2000-01-first/packs/fixes/records/contracts.toml".to_owned()
        )]
    );
    let read = ContractRow::read_file(&first[0].rows).expect("the rows read back");
    assert_eq!(read.len(), 1, "the skill row is another table's");
    assert_eq!(read[0].strings[0].as_deref(), Some("The Arwic Obelisks"));
    let all = super::table_rows_of(&path, None).expect("the rows");
    assert_eq!(
        all.iter().map(|r| r.layer.as_str()).collect::<Vec<_>>(),
        ["2000-01-first", "2000-02-second"]
    );

    let c = content(&path, None, None, &[], None).expect("the world");
    let bytes = super::pack_keyed(&c, None, None, &all, &[]).expect("the pack");
    let p = Pack::from_bytes(bytes).expect("it reads");
    let carried: Vec<TableRows> = p
        .all::<TableRows>(TableId::TABLE_ROWS)
        .expect("the rows")
        .into_iter()
        .map(|(_, r)| r)
        .collect();
    assert_eq!(carried, all);
    let plain = Pack::from_bytes(super::pack_keyed(&c, None, None, &[], &[]).expect("the pack"))
        .expect("it reads");
    assert_eq!(plain.count(TableId::TABLE_ROWS), 0, "none without rows");

    // A second file of the second layer naming the description otherwise, then a row that
    // doesn't read: refused.
    let second = dir.0.join("patches/2000-02-second/packs/fixes/records");
    std::fs::write(
        second.join("more.toml"),
        "[[contract]]\nid = 2701\ndescription = \"Another.\"\n",
    )
    .expect("written");
    let e = super::table_rows_of(&path, None).expect_err("refused");
    assert!(
        e.contains("2000-02-second")
            && e.contains("records/contracts.toml")
            && e.contains("records/more.toml")
            && e.contains("contract 2701 description"),
        "{e}"
    );
    std::fs::write(
        second.join("more.toml"),
        "[[contract]]\nid = 2701\nnam = \"x\"\n",
    )
    .expect("written");
    let e = super::table_rows_of(&path, None).expect_err("refused");
    assert!(
        e.contains("records/more.toml") && e.contains("\"nam\""),
        "{e}"
    );
    assert!(!super::run_check(&["--world".into(), path.display().to_string()]).expect("checked"));
}

/// A release's packs carry the world's contract rows and its manifest names them by digest; a
/// release after one whose packs didn't carry the rows its files already had (an import that
/// didn't read them) is the next patch, its written layers packed again with the rows; one after
/// that, with nothing changed, has nothing to release.
#[test]
fn a_pack_that_comes_to_carry_its_table_rows_is_released_again() {
    let dir = Scratch::new("release-contracts");
    let path = world_with_contracts(&dir.0);
    let inputs = super::digest::inputs_of(&path).expect("digests");
    let open = || super::open(&path, None, &[]);
    // Released by an import that didn't carry the rows.
    let old = super::release::release(
        &open,
        &|_| Ok(None),
        &|_| Ok(None),
        &|_| Ok(Vec::new()),
        &|l| empyrean_world_db::world::migrations_at(&path, l),
        &release_of(&inputs, "v0.1.0", None),
        &dir.0.join("v0.1.0"),
    )
    .expect("released");
    assert!(old
        .layers
        .iter()
        .all(|l| l.pack.as_ref().is_none_or(|p| p.table_rows.is_none())));

    let m = released(&path, "v0.1.1", Some(&old), &dir.0.join("v0.1.1")).expect("released");
    let pack = |n: usize| m.layers[n].pack.clone().expect("a pack");
    assert_eq!(
        pack(0).release,
        "v0.1.0",
        "the base carries no rows: its pack stands"
    );
    assert_eq!(pack(0).table_rows, None);
    for n in [1, 2] {
        let rows = super::table_rows_of(&path, Some(&m.layers[n].id)).expect("rows");
        assert_eq!(pack(n).release, "v0.1.1", "{}", m.layers[n].id);
        assert_eq!(pack(n).table_rows, super::table_rows_digest(&rows));
        assert_eq!(m.layers[n].version.as_deref(), Some("0.1.1"));
        let p = Pack::open(&dir.0.join("v0.1.1").join(&pack(n).asset)).expect("the pack");
        assert_eq!(
            p.count(empyrean_content::pack::TableId::TABLE_ROWS),
            u32::try_from(n).expect("small"),
            "the rows of the layers up to it"
        );
    }
    assert_ne!(pack(1).table_rows, pack(2).table_rows);
    let text = std::fs::read_to_string(dir.0.join("v0.1.1/manifest.json")).expect("manifest");
    assert_eq!(super::release::Manifest::parse(&text).expect("reads"), m);
    let host = dereth_world_release::Manifest::parse(&text).expect("a host reads it");
    assert_eq!(host.layers.len(), m.layers.len());

    let e = released(&path, "v0.1.2", Some(&m), &dir.0.join("v0.1.2")).expect_err("refused");
    assert!(e.contains("nothing changed"), "{e}");
}

/// A world with checkpoints has packs for its base and its checkpoints; its other written patches
/// are not packed. A world without checkpoints packs every written patch.
#[test]
fn a_world_with_checkpoints_packs_them_and_its_base_and_no_month_between() {
    let dir = Scratch::new("packed-layers");
    let path = world(
        &dir.0,
        &sample(),
        &[
            ("2005-01-before", None),
            ("2005-02-infiltration", None),
            ("2005-03-after", None),
            ("2005-04-unwritten", None),
        ],
    );
    let patch = |id: &str| dir.0.join("patches").join(id);
    for id in ["2005-01-before", "2005-03-after"] {
        append(&patch(id).join("patch.toml"), "status = \"written\"\n");
    }
    let layers = || {
        super::digest::inputs_of(&path)
            .expect("digests")
            .layers
            .iter()
            .map(|l| (l.written, l.packed))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        layers(),
        [
            (true, true),
            (true, true),
            (false, false),
            (true, true),
            (false, false)
        ]
    );
    std::fs::write(
        patch("2005-02-infiltration").join("checkpoint.toml"),
        format!(
            "world = \"16py\"\nsource = \"ACE-World-16PY\"\nrevision = \"v0.8.7\"\nurl = \"{}\"\nsha256 = \"{}\"\ndataset_id = \"{}\"\n",
            empyrean_common::world_release::SIXTEEN_PY.download_url("v0.8.7"),
            "0".repeat(64),
            "0".repeat(32),
        ),
    )
    .expect("written");
    assert_eq!(
        layers(),
        [
            (true, true),
            (true, false),
            (true, true),
            (true, false),
            (false, false)
        ]
    );
}

/// A written month a release doesn't pack is named in the manifest as written, with its dataset id
/// and no pack, and no file of it is made; a host that names no layer serves the newest written
/// one with a pack; and with nothing changed since, there is nothing to release.
#[test]
fn a_written_month_a_release_does_not_pack_is_named_without_a_pack() {
    let dir = Scratch::new("release-unpacked");
    let path = world_with_contracts(&dir.0);
    let mut inputs = super::digest::inputs_of(&path).expect("digests");
    assert!(inputs.layers.iter().all(|l| l.written && l.packed));
    let last = inputs.layers.len() - 1;
    inputs.layers[last].packed = false;
    let open = || super::open(&path, None, &[]);
    let release = |tag: &str, previous: Option<&super::release::Manifest>| {
        super::release::release(
            &open,
            &|_| Ok(None),
            &|_| Ok(None),
            &|l| super::table_rows_of(&path, Some(l)),
            &|l| empyrean_world_db::world::migrations_at(&path, l),
            &release_of(&inputs, tag, previous),
            &dir.0.join(tag),
        )
    };
    let m = release("v0.1.0", None).expect("released");
    let month = &m.layers[last];
    assert!(month.written);
    assert_eq!(month.pack, None);
    assert_ne!(month.dataset_id, m.layers[last - 1].dataset_id);
    assert!(m.layers[..last].iter().all(|l| l.pack.is_some()));
    assert!(!file_names(&dir.0.join("v0.1.0"))
        .iter()
        .any(|f| f.starts_with(&month.id)));
    assert_eq!(
        crate::fetch_repo::newest_written(&m).expect("a layer").id,
        m.layers[last - 1].id
    );
    let text = std::fs::read_to_string(dir.0.join("v0.1.0/manifest.json")).expect("manifest");
    let host = dereth_world_release::Manifest::parse(&text).expect("a host reads it");
    assert_eq!(host.layer("").expect("a layer").id, m.layers[last - 1].id);
    assert!(host.layer(&month.id).expect("named").pack.is_none());
    let e = release("v0.1.1", Some(&m)).expect_err("refused");
    assert!(e.contains("nothing changed"), "{e}");
}

/// A world's `[[skill]]` rows ride in its pack beside its contracts, each records file's rows of
/// the kinds a server lays; two files of one layer setting one field of a skill otherwise are
/// refused, as for a contract.
#[test]
fn a_worlds_skill_rows_ride_in_its_pack_with_its_contracts() {
    use dereth_assets::skill_rows::SkillRow;
    let dir = Scratch::new("skill-rows");
    let path = world_with_contracts(&dir.0);
    let records = dir.0.join("patches/2000-02-second/packs/fixes/records");
    std::fs::write(
        records.join("skills.toml"),
        "[[skill]]\nskill = \"Melee Defense\"\ntrained_cost = 4\n\n[[render-surface]]\nname = \"kept out\"\n",
    )
    .expect("written");
    let rows = super::table_rows_of(&path, None).expect("the rows");
    let files: Vec<&str> = rows.iter().map(|r| r.file.as_str()).collect();
    assert_eq!(
        files,
        [
            "patches/2000-01-first/packs/fixes/records/contracts.toml",
            "patches/2000-02-second/packs/fixes/records/contracts.toml",
            "patches/2000-02-second/packs/fixes/records/skills.toml",
        ]
    );
    let skills = SkillRow::read_file(&rows[2].rows).expect("they read back");
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].trained_cost, Some(4));
    assert!(
        !rows[2].rows.contains("render-surface"),
        "only the tables' rows"
    );
    assert!(
        rows[0].rows.contains("[[skill]]"),
        "the first file's skill row rides too"
    );

    std::fs::write(
        records.join("more.toml"),
        "[[skill]]\nskill = \"melee defense\"\ntrained_cost = 5\n",
    )
    .expect("written");
    let e = super::table_rows_of(&path, None).expect_err("refused");
    assert!(
        e.contains("more.toml")
            && e.contains("skills.toml")
            && e.contains("skill meleedefense trained_cost"),
        "{e}"
    );
}

/// A world's `[[experience]]` and `[[level]]` rows ride in its pack; two files of one layer giving
/// one level otherwise are refused.
#[test]
fn a_worlds_experience_rows_ride_in_its_pack() {
    use dereth_assets::xp_rows::XpRow;
    let dir = Scratch::new("xp-rows");
    let path = world_with_contracts(&dir.0);
    let records = dir.0.join("patches/2000-02-second/packs/fixes/records");
    std::fs::write(
        records.join("levels.toml"),
        "[[experience]]\nmax_level = 4\n\n[[level]]\nlevel = 4\nxp = 5000\n",
    )
    .expect("written");
    let rows = super::table_rows_of(&path, None).expect("the rows");
    let levels = rows
        .iter()
        .find(|r| r.file.ends_with("levels.toml"))
        .expect("the file's rows ride");
    assert_eq!(
        XpRow::read_file(&levels.rows)
            .expect("they read back")
            .len(),
        2
    );

    std::fs::write(
        records.join("more.toml"),
        "[[level]]\nlevel = 4\nxp = 6000\n",
    )
    .expect("written");
    let e = super::table_rows_of(&path, None).expect_err("refused");
    assert!(e.contains("set level 4 xp otherwise"), "{e}");
}

/// A world's `[[spell]]` rows ride in its pack; two files of one layer setting one field of a
/// spell otherwise are refused.
#[test]
fn a_worlds_spell_rows_ride_in_its_pack() {
    use dereth_assets::spell_rows::SpellRow;
    let dir = Scratch::new("spell-rows");
    let path = world_with_contracts(&dir.0);
    let records = dir.0.join("patches/2000-02-second/packs/fixes/records");
    std::fs::write(
        records.join("spells.toml"),
        "[[spell]]\nid = 6\nmana = 10\n",
    )
    .expect("written");
    let rows = super::table_rows_of(&path, None).expect("the rows");
    let spells = rows
        .iter()
        .find(|r| r.file.ends_with("spells.toml"))
        .expect("the file's rows ride");
    assert_eq!(
        SpellRow::read_file(&spells.rows).expect("they read back")[0].mana,
        Some(10)
    );

    std::fs::write(records.join("more.toml"), "[[spell]]\nid = 6\nmana = 12\n").expect("written");
    let e = super::table_rows_of(&path, None).expect_err("refused");
    assert!(e.contains("set spell 6 mana otherwise"), "{e}");
}

/// A world's `[[creature-type]]` rows ride in its pack; two files of one layer naming one type
/// otherwise are refused.
#[test]
fn a_worlds_creature_type_rows_ride_in_its_pack() {
    use dereth_assets::creature_type_rows::CreatureTypeRow;
    let dir = Scratch::new("creature-type-rows");
    let path = world_with_contracts(&dir.0);
    let records = dir.0.join("patches/2000-02-second/packs/fixes/records");
    std::fs::write(
        records.join("creatures.toml"),
        "[[creature-type]]\nid = 103\nname = \"Fire Elemental\"\n",
    )
    .expect("written");
    let rows = super::table_rows_of(&path, None).expect("the rows");
    let types = rows
        .iter()
        .find(|r| r.file.ends_with("creatures.toml"))
        .expect("the file's rows ride");
    assert_eq!(
        CreatureTypeRow::read_file(&types.rows).expect("they read back")[0]
            .name
            .as_deref(),
        Some("Fire Elemental")
    );

    std::fs::write(
        records.join("more.toml"),
        "[[creature-type]]\nid = 103\nname = \"Ice Elemental\"\n",
    )
    .expect("written");
    let e = super::table_rows_of(&path, None).expect_err("refused");
    assert!(e.contains("set creature-type 103 name otherwise"), "{e}");
}

/// A world's character-creation rows ride in its pack; two files of one layer giving one heritage
/// skill's cost otherwise are refused, and two skills of one heritage are not one item.
#[test]
fn a_worlds_creation_rows_ride_in_its_pack() {
    use dereth_assets::creation_rows::CreationRow;
    let dir = Scratch::new("creation-rows");
    let path = world_with_contracts(&dir.0);
    let records = dir.0.join("patches/2000-02-second/packs/fixes/records");
    std::fs::write(
        records.join("heritages.toml"),
        "[[heritage]]\nheritage = \"Aluvian\"\nskill_credits = 60\n\n\
         [[heritage-skill]]\nheritage = \"Aluvian\"\nskill = \"Axe\"\ntrained_cost = 3\n",
    )
    .expect("written");
    std::fs::write(
        records.join("more.toml"),
        "[[heritage-skill]]\nheritage = \"Aluvian\"\nskill = \"Dagger\"\ntrained_cost = 4\n",
    )
    .expect("written");
    let rows = super::table_rows_of(&path, None).expect("two skills are two items");
    let heritages = rows
        .iter()
        .find(|r| r.file.ends_with("heritages.toml"))
        .expect("the file's rows ride");
    assert_eq!(
        CreationRow::read_file(&heritages.rows)
            .expect("they read back")
            .len(),
        2
    );

    std::fs::write(
        records.join("more.toml"),
        "[[heritage-skill]]\nheritage = \"Aluvian\"\nskill = \"Axe\"\ntrained_cost = 4\n",
    )
    .expect("written");
    let e = super::table_rows_of(&path, None).expect_err("refused");
    assert!(
        e.contains("set heritage-skill aluvian axe trained_cost otherwise"),
        "{e}"
    );
}

/// A release's pack carries what becomes of characters' things up to its layer, so a layer that
/// only migrates them has a pack of its own while its world is the one below; that pack is the one
/// `world build` makes at the layer, and a pack below it carries none of its lines. Each layer's
/// record in a pack, and its entry in the manifest, say what its month is called and when it began:
/// a patch's own title and date, and the base's era's name with `[base] date`.
#[test]
fn a_layer_that_only_migrates_characters_things_has_a_pack_of_its_own() {
    use super::release::Manifest;
    use empyrean_content::pack::TableId;
    use empyrean_content::world_migrations::{Held, LayerMigrations, Migration, Month};
    let dir = Scratch::new("migrations-release");
    let path = world(
        &dir.0,
        &sample(),
        &[("1999-12-sudden-season", None), ("2000-01-dark-thaw", None)],
    );
    let patches = dir.0.join("patches");
    for id in ["1999-12-sudden-season", "2000-01-dark-thaw"] {
        append(
            &patches.join(id).join("patch.toml"),
            "status = \"written\"\n",
        );
    }
    let text = std::fs::read_to_string(&path).expect("world.toml");
    let text = format!("era = \"launch\"\n{text}\n[base]\ndate = \"1999-11-23\"\n");
    std::fs::write(&path, text).expect("world.toml");
    std::fs::write(
        patches.join("2000-01-dark-thaw").join("migrations.toml"),
        "[[migrate]]\nitem = \"weenie 11\"\nto = \"weenie 12\"\nreason = \"Apples are pies now\"\n",
    )
    .expect("migrations.toml");
    let out = dir.0.join("v0.1.0");
    let m = released(&path, "v0.1.0", None, &out).expect("released");
    let pack = |n: usize| m.layers[n].pack.clone().expect("a pack");
    assert_eq!(m.layers[1].dataset_id, m.layers[2].dataset_id);
    assert_eq!(pack(1), pack(0));
    assert_ne!(pack(2).asset, pack(0).asset);
    assert_ne!(pack(2).migrations, pack(0).migrations);
    let carried = |asset: &str| {
        Pack::open(&out.join(asset))
            .expect("reads")
            .all::<LayerMigrations>(TableId::MIGRATIONS)
            .expect("reads")
            .into_iter()
            .map(|(_, m)| m)
            .collect::<Vec<_>>()
    };
    let month = |title: &str, date: &str| {
        Some(Month {
            title: title.into(),
            date: date.into(),
        })
    };
    let base = LayerMigrations {
        layer: "base".into(),
        month: month("Launch", "1999-11-23"),
        migrations: Vec::new(),
        forget: Vec::new(),
    };
    assert_eq!(carried(&pack(0).asset), std::slice::from_ref(&base));
    assert_eq!(
        carried(&pack(2).asset),
        [
            base,
            LayerMigrations {
                layer: "2000-01-dark-thaw".into(),
                month: month("2000-01-dark-thaw", "2000-01-01"),
                migrations: vec![Migration {
                    item: Held::Weenie(11),
                    to: Some(Held::Weenie(12)),
                    refund_pyreals: 0,
                    reason: "Apples are pies now".into(),
                }],
                forget: Vec::new(),
            }
        ]
    );
    // The manifest names them as a host reads it; one from before it did reads with none.
    let text = std::fs::read_to_string(out.join("manifest.json")).expect("the manifest");
    assert_eq!(Manifest::parse(&text).expect("reads"), m);
    let named = |text: &str| {
        let host = dereth_world_release::Manifest::parse(text).expect("a host reads it");
        let layers = host.layers.into_iter();
        layers.map(|l| l.title.zip(l.date)).collect::<Vec<_>>()
    };
    let said = |title: &str, date: &str| Some((title.to_owned(), date.to_owned()));
    assert_eq!(
        named(&text),
        [
            said("Launch", "1999-11-23"),
            said("1999-12-sudden-season", "1999-12-01"),
            said("2000-01-dark-thaw", "2000-01-01"),
        ]
    );
    let mut old: serde_json::Value = serde_json::from_str(&text).expect("json");
    for l in old["layers"].as_array_mut().expect("layers") {
        let l = l.as_object_mut().expect("a layer");
        assert!(l.remove("title").is_some() && l.remove("date").is_some());
    }
    assert_eq!(named(&old.to_string()), [None, None, None]);
    let old = Manifest::parse(&old.to_string()).expect("reads");
    assert!(old.layers.iter().all(|l| l.month.is_none()));
    let built = dir.0.join("built.pack");
    let args: Vec<String> = [
        "--world",
        path.to_str().expect("utf-8"),
        "--layer",
        "2000-01-dark-thaw",
        "--out",
        built.to_str().expect("utf-8"),
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    assert!(super::run_build(&args).expect("builds"));
    assert_eq!(
        std::fs::read(&built).expect("built"),
        std::fs::read(out.join(&pack(2).asset)).expect("released")
    );
}

/// A build ends at the requested month. Neither the next month's packs nor its restore
/// contribute to the bytes of this one. A full check still reads the later month.
#[test]
fn building_a_month_does_not_read_later_packs_or_prepare_later_restores() {
    let dir = Scratch::new("build-through");
    let first = "1999-12-sudden-season";
    let next = "2000-01-dark-thaw";
    let patch = "[[weenie]]\nclass = 11\nint = { Value = 5 }\n";
    let path = world(
        &dir.0,
        &drawn(),
        &[(first, Some(patch)), (next, Some(patch))],
    );
    let last = dir.0.join("patches").join(next);
    std::fs::write(
        last.join("restore.toml"),
        "[portal]\nbase = 5\nsteps = [{ whole = \"portal-1999-10-09\" }]\n",
    )
    .unwrap();
    let fold = super::open(&path, None, &[]).unwrap();
    assert_eq!(fold.restores().len(), 1);
    let early = empyrean_world_db::world::open_through(&path, None, Some(first)).unwrap();
    assert!(early.restores().is_empty());
    assert_eq!(early.ids, ["base", first]);
    let mut expected = fold.checked_content_at(1).unwrap();
    empyrean_world_db::number(&mut expected);
    let expected = super::pack_of(&expected).unwrap();
    let build = || {
        let c = super::content(&path, Some(first), None, &[], None).unwrap();
        super::pack_of(&c).unwrap()
    };
    assert_eq!(build(), expected);
    std::fs::write(last.join("packs/fixes/rows.toml"), "[[broken").unwrap();
    assert_eq!(build(), expected);
    assert!(super::open(&path, None, &[]).is_err());
    assert!(super::content(&path, Some(next), None, &[], None).is_err());
    assert!(super::content(&path, Some("imaginary"), None, &[], None).is_err());
}

/// A world whose patch's month is restored: the base names portal iteration 1, and the patch
/// restores the portal from the base pair's file of iteration 5 by the capture `capture` (an id
/// the archive's list offers, or not).
fn restored_world(dir: &Path, capture: &str) -> PathBuf {
    restored_world_with(dir, capture, None)
}

/// [`restored_world`], its patch with `rows` of its own.
fn restored_world_with(dir: &Path, capture: &str, rows: Option<&str>) -> PathBuf {
    let path = world(dir, &drawn(), &[("1999-12-sudden-season", rows)]);
    append(&path, "\n[land]\nportal_iteration = 1\n");
    let patch = dir.join("patches").join("1999-12-sudden-season");
    append(&patch.join("patch.toml"), "status = \"written\"\n");
    std::fs::write(
        patch.join("restore.toml"),
        format!("[portal]\nbase = 5\nsteps = [{{ whole = \"{capture}\" }}]\n"),
    )
    .expect("restore.toml");
    path
}

/// A staging build publishes a single month's pack and restored files together.
/// The next build revises those files for returning players. A bad recipe or an
/// incompatible previous world must leave no pair for the operator to mistake for a build.
#[test]
fn staging_a_month_checks_and_writes_its_pack_and_the_overlay_it_was_checked_on() {
    use dereth_dat::container::PORTAL_DATFILE;
    use dereth_dat::overlay::OverlayDir;
    use dereth_dat::{DatFile, ModernDat};
    use dereth_primitives::DataId;
    use std::fs;

    let dir = Scratch::new("stage-month");
    let root = &dir.0;
    let path = restored_world_with(
        root,
        "portal-1999-10-09",
        Some("[[weenie]]\nclass = 11\nint = { Value = 9 }\n"),
    );
    let dats = root.join("dats");
    let captures = root.join("captures");
    let setup = 0x0200_0001;
    let icon = 0x0600_0001;
    let other = icon + 1;
    dat(
        &dats.join("own"),
        "portal.dat",
        PORTAL_DATFILE,
        1,
        &[setup, icon],
    );
    dat(
        &dats.join("base"),
        "portal.dat",
        PORTAL_DATFILE,
        5,
        &[setup],
    );
    let capture = |ids: &[u32]| {
        dat(
            &captures.join("portal-1999-10-09"),
            "portal.dat",
            PORTAL_DATFILE,
            3,
            ids,
        )
    };
    let to = |p: &Path| p.display().to_string();
    let common = [
        "--world".to_owned(),
        to(&path),
        "--layer".to_owned(),
        "1999-12-sudden-season".to_owned(),
        "--dats".to_owned(),
        to(&dats),
        "--captures".to_owned(),
        to(&captures),
    ];
    let build = |folder: &str, key: &str, previous: Option<&str>| {
        let mut args = common.to_vec();
        args.extend([
            "--stage".into(),
            to(&root.join(folder)),
            "--world-key".into(),
            key.into(),
        ]);
        if let Some(last) = previous {
            args.extend(["--previous".into(), to(&root.join(last).join("overlay"))]);
        }
        super::run_build(&args)
    };
    capture(&[setup, icon]);
    assert!(build("first", "snow", None).expect("first month"));
    let mut args = common.to_vec();
    args.extend(["--out".into(), to(&root.join("plain.pack"))]);
    assert!(super::run_build(&args).unwrap());
    let original = fs::read(root.join("first/world.pack")).unwrap();
    assert_eq!(original, fs::read(root.join("plain.pack")).unwrap());
    capture(&[setup, icon, other]);
    assert!(build("second", "snow", Some("first")).expect("next month"));
    let base = DatFile::open(&dats.join("base/portal.dat")).unwrap();
    let portal = |name: &str| {
        OverlayDir::new(&root.join(name).join("overlay"))
            .unwrap()
            .layer_over(ModernDat::Portal, &base, Some("snow"))
            .unwrap()
            .unwrap()
    };
    let first = portal("first");
    assert!(first.read(DataId(icon)).is_ok());
    assert!(first.read(DataId(other)).is_err());
    let second = portal("second");
    assert!(second.read(DataId(other)).is_ok());
    assert_eq!(
        second.own_iterations().len(),
        first.own_iterations().len() + 1
    );
    assert!(build("second", "snow", None).is_err());
    assert!(build("wrong", "other", Some("first")).is_err());
    assert!(!root.join("wrong").exists());
    capture(&[setup]);
    assert!(build("broken", "snow", None).is_err());
    assert!(!root.join("broken").exists());
    assert_eq!(fs::read(root.join("first/world.pack")).unwrap(), original);
}

/// A world can finish on the unmodified pair. A player returning from a month that
/// changed or added records must get the originals and the deletions in a new revision.
#[test]
fn staging_the_plain_pair_undoes_the_preceding_month_for_returning_players() {
    use dereth_dat::container::{CELL_DATFILE, PORTAL_DATFILE};
    use dereth_dat::overlay::OverlayDir;
    use dereth_dat::{DatFile, ModernDat};
    use dereth_primitives::DataId;
    use std::fs;

    let dir = Scratch::new("stage-return");
    let root = &dir.0;
    let path = world(root, &drawn(), &[("2000-01-dark-thaw", None)]);
    let patch = root.join("patches/2000-01-dark-thaw/patch.toml");
    append(&patch, "portal_iteration = 5\nstatus = \"written\"\n");
    let dats = root.join("dats");
    let captures = root.join("captures");
    let setup = 0x0200_0001;
    let icon = 0x0600_0001;
    let added = icon + 1;
    let room = 0x0138_0100;
    dat(&dats, "portal.dat", PORTAL_DATFILE, 5, &[setup, icon]);
    dat(&dats, "cell.dat", CELL_DATFILE, 4, &[room]);
    dat_of(
        &captures.join("portal-1999-10-09"),
        "portal.dat",
        PORTAL_DATFILE,
        3,
        &[
            (setup, b"first".to_vec()),
            (icon, b"second".to_vec()),
            (added, b"winter".to_vec()),
        ],
    );
    dat_of(
        &captures.join("cell-1999-10-09"),
        "cell.dat",
        CELL_DATFILE,
        3,
        &[(room, b"winter".to_vec())],
    );
    fs::write(
        root.join("restore.toml"),
        "[portal]\nbase = 5\nsteps = [{ whole = \"portal-1999-10-09\" }]\n\
         [cell]\nbase = 4\nsteps = [{ whole = \"cell-1999-10-09\" }]\n",
    )
    .unwrap();

    let build = |target: &str, layer: &str, previous: bool| {
        let mut args = vec![
            "--world".into(),
            path.display().to_string(),
            "--layer".into(),
            layer.into(),
            "--stage".into(),
            root.join(target).display().to_string(),
            "--world-key".into(),
            "winter".into(),
            "--dats".into(),
            dats.display().to_string(),
            "--captures".into(),
            captures.display().to_string(),
        ];
        if previous {
            args.extend([
                "--previous".into(),
                root.join("start/overlay").display().to_string(),
            ]);
        }
        super::run_build(&args)
    };
    assert!(build("start", "base", false).unwrap());
    let last = "2000-01-dark-thaw";
    assert!(build("partial", last, true).is_err());
    assert!(!root.join("partial").exists());
    append(&patch, "cell_iteration = 4\n");
    assert!(build("end", last, true).expect("staging the plain pair"));
    let end = OverlayDir::new(&root.join("end/overlay")).unwrap();
    for (kind, name, id, history) in [
        (ModernDat::Portal, "portal.dat", icon, [6, 7]),
        (ModernDat::Cell, "cell.dat", room, [5, 6]),
    ] {
        let base = DatFile::open(&dats.join(name)).unwrap();
        let over = end
            .layer_over(kind, &base, Some("winter"))
            .unwrap()
            .unwrap();
        assert_eq!(over.own_iterations(), history);
        assert_eq!(over.read(DataId(id)).unwrap(), b"a record");
        assert_eq!(over.record(DataId(id)).unwrap().iteration, history[1]);
        if kind == ModernDat::Portal {
            assert!(over.hides(DataId(added)));
        }
    }
}

#[test]
fn staging_refuses_a_pack_that_would_orphan_a_house_and_leaves_the_backup_alone() {
    let dir = Scratch::new("stage-refusal");
    std::fs::create_dir_all(&dir.0).unwrap();
    let shard = dir.0.join("backup.db");
    let keys = empyrean_common::world_keys::WorldKeys::of(
        "2005-02-infiltration",
        [(0x7000_9001, 0x7000_9005)],
    )
    .unwrap();
    {
        let db = empyrean_store::SqliteShard::open(&shard).unwrap();
        assert!(
            empyrean_store::saved_placements::take_world_keys(db.connection(), &keys)
                .unwrap()
                .is_empty()
        );
        db.connection().execute_batch(
            "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009005, 9621, 53);",
        ).unwrap();
    }
    let before = std::fs::read(&shard).unwrap();
    let target = dir.0.join("staged");
    let stage = super::stage::Stage::new(
        target.clone(),
        "realm".into(),
        None,
        Some(shard.clone()),
        dereth_artwork::own::Own::default(),
    )
    .unwrap();
    let why = stage
        .publish(&pack_of(&drawn()).unwrap())
        .expect_err("refused");
    assert!(why.contains("no placement 0x70009005"), "{why}");
    assert!(!target.exists());
    assert_eq!(std::fs::read(&shard).unwrap(), before);
}

#[test]
fn building_each_layer_matches_single_builds_even_when_only_the_migrations_change() {
    let dir = Scratch::new("each-pack");
    let path = world(
        &dir.0,
        &sample(),
        &[
            (
                "1999-12-sudden-season",
                Some("[[weenie]]\nclass = 11\nint = { Value = 5 }\n"),
            ),
            ("2000-01-dark-thaw", None),
            ("2000-02-shadows", None),
            (
                "2000-03-darkness",
                Some("[[weenie]]\nclass = 12\nint = { Value = 17 }\n"),
            ),
            ("2000-04-thorns", None),
        ],
    );
    std::fs::write(
        dir.0.join("patches/2000-01-dark-thaw/migrations.toml"),
        "[[migrate]]\nitem = \"weenie 11\"\nto = \"weenie 12\"\nreason = \"Apples are pies now\"\n",
    )
    .unwrap();
    let together = dir.0.join("together");
    let args = ["--world".into(), path.display().to_string()];
    let mut each = args.to_vec();
    each.extend(["--each".into(), together.display().to_string()]);
    assert!(super::run_build(&each).expect("all packs"));
    let ids = [
        "base",
        "1999-12-sudden-season",
        "2000-01-dark-thaw",
        "2000-02-shadows",
        "2000-03-darkness",
        "2000-04-thorns",
    ];
    let one = dir.0.join("one.pack");
    let mut packs = Vec::new();
    for id in ids {
        let mut single = args.to_vec();
        single.extend([
            "--layer".into(),
            id.into(),
            "--out".into(),
            one.display().to_string(),
        ]);
        assert!(super::run_build(&single).expect("individual pack"));
        let bytes = std::fs::read(together.join(id).join("world.pack")).unwrap();
        assert!(bytes == std::fs::read(&one).unwrap(), "{id}");
        packs.push(bytes);
    }
    for (pair, different) in packs.windows(2).zip([true, true, false, true, false]) {
        assert_eq!(pair[0] != pair[1], different);
    }
    assert!(super::run_build(&each).unwrap_err().contains("new folder"));
    assert_eq!(std::fs::read_dir(&together).unwrap().count(), ids.len());
}

#[test]
fn building_each_layer_stops_at_the_requested_month_and_publishes_nothing_on_error() {
    let dir = Scratch::new("each-refused");
    let path = world(
        &dir.0,
        &sample(),
        &[
            ("1999-12-sudden-season", None),
            ("2000-01-dark-thaw", Some("[[placement]]\nguid = 0x7A9B4002\nclass = 4000\ncell = 0xA9B40021\nat = [1.0, 2.0, 3.0]\nrotation = [1.0, 0.0, 0.0, 0.0]\n")),
        ],
    );
    let dest = dir.0.join("packs");
    let mut args = vec![
        "--world".into(),
        path.display().to_string(),
        "--each".into(),
        dest.display().to_string(),
    ];
    let error = super::run_build(&args).expect_err("missing placement class");
    assert!(
        error.contains("2000-01-dark-thaw") && error.contains("4000"),
        "{error}"
    );
    assert!(!dest.exists());
    for option in [
        "--out",
        "--sql",
        "--stage",
        "--previous",
        "--world-key",
        "--shard",
    ] {
        let mut bad = args.clone();
        bad.extend([option.into(), "unused".into()]);
        assert!(super::run_build(&bad).unwrap_err().contains("--each"));
        assert!(!dest.exists());
    }
    args.extend(["--layer".into(), "1999-12-sudden-season".into()]);
    assert!(super::run_build(&args).expect("two layers"));
    assert!(dest.join("base/world.pack").is_file());
    assert!(dest.join("1999-12-sudden-season/world.pack").is_file());
    assert_eq!(std::fs::read_dir(dest).unwrap().count(), 2);
}

#[test]
fn a_staged_build_needs_one_restored_layer_and_an_unambiguous_destination() {
    let dir = Scratch::new("stage-options");
    let world = restored_world(&dir.0, "portal-1999-10-09");
    let run = |extra: &[&str]| {
        let mut args = vec!["--world".to_owned(), world.display().to_string()];
        args.extend(extra.iter().map(|s| (*s).to_owned()));
        super::run_build(&args).expect_err("incomplete or conflicting options")
    };
    let target = dir.0.join("staged");
    let name = target.to_str().unwrap();
    assert!(run(&["--stage", name]).contains("--layer"));
    for option in ["--previous", "--world-key", "--shard"] {
        assert!(run(&["--out", name, option, name]).contains("--stage"));
    }
    let full = [
        "--layer",
        "base",
        "--stage",
        name,
        "--world-key",
        "realm",
        "--dats",
        name,
        "--captures",
        name,
    ];
    for option in ["--out", "--sql"] {
        let mut args = full.to_vec();
        args.extend([option, name]);
        assert!(run(&args).contains(option));
    }
    assert!(run(&full).contains("base has no restore.toml"));
    assert!(!target.exists());
}

/// A restored layer's closure is checked on its month's files: the base pair's with its restore
/// over them, built from the captures given. Without the captures it says why it isn't checked;
/// a capture the archive doesn't offer, or of another file, is the layer's error.
#[test]
fn a_restored_layer_is_checked_on_its_base_with_its_restore_over_it() {
    use dereth_dat::container::PORTAL_DATFILE;
    let dir = Scratch::new("restored");
    let path = restored_world(&dir.0, "portal-1999-10-09");
    let dats = dir.0.join("dats");
    // The base layer's own portal, and the later base pair's, which lacks the chest's icon.
    dat(
        &dats.join("own"),
        "portal.dat",
        PORTAL_DATFILE,
        1,
        &[0x0200_0001, 0x0600_0001],
    );
    dat(
        &dats.join("base"),
        "portal.dat",
        PORTAL_DATFILE,
        5,
        &[0x0200_0001],
    );
    let captures = dir.0.join("captures");
    let capture = |ids: &[u32]| {
        dat(
            &captures.join("portal-1999-10-09"),
            "portal.dat",
            PORTAL_DATFILE,
            3,
            ids,
        );
    };
    let check = |captures: Option<&Path>| {
        super::open_with(&path, None, std::slice::from_ref(&dats), captures)
            .expect("opened")
            .check()
    };
    // The month's capture holds the icon: the restore brings it.
    capture(&[0x0200_0001, 0x0600_0001]);
    let checks = check(Some(&captures));
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    // A capture without it: the month lacks it, said of its files with the restore.
    capture(&[0x0200_0001]);
    let checks = check(Some(&captures));
    assert_eq!(
        checks[1].errors(),
        ["portal 0x06000001: in no portal file of iteration 5 with its month's restore (named by weenie 10 did.Icon)"]
    );
    // No captures given: not checked, and said why.
    let checks = check(None);
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    assert!(
        checks[1]
            .reports
            .iter()
            .any(|r| r.contains("its restore needs the data files and the captures it names")),
        "{:?}",
        checks[1].reports
    );
    // A capture the archive doesn't offer, or one of another file, is wrong whatever is given,
    // and whether or not the layer changes the world too.
    let rows = "[[weenie]]\nclass = 11\nint = { Value = 5 }\n";
    for (id, why, rows) in [
        ("portal-1900-01-01", "doesn't offer", None),
        ("cell-1999-10-09", "a capture of cell.dat", None),
        ("portal-1900-01-01", "doesn't offer", Some(rows)),
    ] {
        let other = Scratch::new(&format!("restored-{id}-{}", rows.is_some()));
        let path = restored_world_with(&other.0, id, rows);
        let checks = super::open(&path, None, &[]).expect("opened").check();
        assert!(
            checks[1].errors().iter().any(|e| e.contains(why)),
            "{id}: {:?}",
            checks[1].errors()
        );
    }
}

/// A restored month whose files claim a room and drop it: the check says the file the build filled
/// it from, and where none of the restore's files holds it, that is the layer's error.
#[test]
fn a_restored_layer_says_the_rooms_its_build_filled_and_errs_on_one_no_file_holds() {
    use dereth_dat::container::CELL_DATFILE;
    let dir = Scratch::new("restored-rooms");
    let path = world(&dir.0, &sample(), &[("1999-12-sudden-season", None)]);
    append(&path, "\n[land]\ncell_iteration = 1\n");
    let patch = dir.0.join("patches").join("1999-12-sudden-season");
    append(&patch.join("patch.toml"), "status = \"written\"\n");
    std::fs::write(
        patch.join("restore.toml"),
        "[cell]\nbase = 5\nsteps = [{ up_to = 5, held = [\"cell-2010-06-09\"] }]\n",
    )
    .expect("restore.toml");
    // The block's land, its flag for an info set.
    let mut land = vec![0u8; 252];
    land[0..4].copy_from_slice(&0xA9B4_FFFFu32.to_le_bytes());
    land[4..8].copy_from_slice(&1u32.to_le_bytes());
    let block = || vec![info(0xA9B4, 1), (0xA9B4_FFFF, land.clone())];
    let dats = dir.0.join("dats");
    cell_file(&dats.join("1"), 1, true, block());
    cell_file(&dats.join("5"), 5, true, block());
    let captures = dir.0.join("captures");
    let check = |held: (u32, Vec<u8>)| {
        // A later file: `up_to` drops its records.
        dat_of(
            &captures.join("cell-2010-06-09"),
            "client_cell_1.dat",
            CELL_DATFILE,
            7,
            &[info(0xA9B4, 1), held],
        );
        super::open_with(&path, None, std::slice::from_ref(&dats), Some(&captures))
            .expect("opened")
            .check()
    };
    let checks = check(room(0xA9B4_0100, [0.0; 3]));
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    assert_eq!(
        checks[1].reports,
        ["cell: 1 missing room filled from cell-2010-06-09: A9B4"]
    );
    let checks = check(room(0xA9B5_0100, [0.0; 3]));
    assert_eq!(
        checks[1].errors(),
        ["cell: 1 missing room in none of the restore's files: A9B4"]
    );
}

/// Months restored side by side each keep their own files: of more months than are built at once,
/// every other one's capture holds the icon, and only the rest lack it.
#[test]
fn months_restored_side_by_side_each_keep_their_own_files() {
    use dereth_dat::container::PORTAL_DATFILE;
    use dereth_dat::overlay::OverlayDir;
    use dereth_dat::{DatFile, ModernDat};
    use dereth_datfetch::Catalogue;
    use dereth_primitives::DataId;
    use empyrean_world_db::closure::Dats;
    use empyrean_world_db::layers::Restored;

    let dir = Scratch::new("side-by-side");
    let with_icon = "portal-1999-10-09";
    let without = "portal-1999-10-31";
    let restore = |capture: &str| {
        let world = restored_world(&dir.0.join(capture), capture);
        let opened = super::open(&world, None, &[]).expect("opened");
        opened.restores().remove(0).1
    };
    let dats = dir.0.join("dats");
    let captures = dir.0.join("captures");
    let icon = 0x0600_0001;
    dat(&dats, "portal.dat", PORTAL_DATFILE, 5, &[0x0200_0001]);
    for (id, ids) in [
        (with_icon, &[0x0200_0001, icon][..]),
        (without, &[0x0200_0001][..]),
    ] {
        dat(&captures.join(id), "portal.dat", PORTAL_DATFILE, 3, ids);
    }
    let (a, b) = (restore(with_icon), restore(without));
    let months: Vec<_> = (0..20)
        .map(|n| {
            (
                format!("month-{n:02}"),
                if n % 2 == 0 { a.clone() } else { b.clone() },
            )
        })
        .collect();
    let out = dir.0.join("out");
    let base = DatFile::open(&dats.join("portal.dat")).expect("base");
    let built = super::restores::build(
        &months,
        &Catalogue::built_in(),
        Some(&Dats::scan(std::slice::from_ref(&dats)).expect("dats")),
        Some(&captures),
        &out,
        &dereth_artwork::own::Own::default(),
    );
    assert_eq!(built.len(), months.len());
    for (n, (layer, _)) in months.iter().enumerate() {
        let Restored::Built { dir: folder, .. } = &built[layer] else {
            panic!("{layer}: not built");
        };
        assert_eq!(folder, &out.join(layer));
        let month = OverlayDir::new(folder)
            .expect("an overlay folder")
            .layer_over(ModernDat::Portal, &base, Some(&format!("restore {layer}")))
            .expect("readable")
            .expect("a portal overlay");
        let has_icon = month.record(DataId(icon)).is_some();
        assert_eq!(has_icon, n % 2 == 0, "{layer}");
    }
}

/// A release carries each restored layer's recipe and its digest, read back as written; a recipe
/// that changes changes its digest.
#[test]
fn a_release_carries_a_layers_restore_recipe_and_its_digest() {
    let dir = Scratch::new("restore-recipe");
    let path = restored_world(&dir.0, "portal-1999-10-09");
    let inputs = super::digest::inputs_of(&path).expect("inputs");
    assert!(inputs.layers[0].restore.is_none());
    let r = inputs.layers[1].restore.clone().expect("its restore");
    assert_eq!(
        r.recipe,
        serde_json::json!({ "portal": { "base": 5, "steps": [{ "whole": "portal-1999-10-09", "removes": false }] } })
    );
    let layer = super::release::Layer {
        id: "1999-12-sudden-season".into(),
        month: None,
        dataset_id: "d".into(),
        era: "launch".into(),
        written: true,
        pack: None,
        digest: Some("x".into()),
        version: Some("0.1.0".into()),
        restore: Some(r.clone()),
    };
    let m = super::release::Manifest {
        world: "w".into(),
        release: "v0.1.0".into(),
        layers: vec![layer],
        previous: None,
        format_version: Some(1),
        builder: None,
        land: None,
    };
    assert_eq!(
        super::release::Manifest::parse(&m.to_json()).expect("reads"),
        m
    );
    let other = Scratch::new("restore-recipe-2");
    let changed = restored_world(&other.0, "portal-2000-02-29");
    let r2 = super::digest::inputs_of(&changed).expect("inputs").layers[1]
        .restore
        .clone()
        .expect("its restore");
    assert_ne!(r2.digest, r.digest);
    assert_ne!(
        super::digest::inputs_of(&changed).expect("inputs").layers[1].digest,
        inputs.layers[1].digest,
        "the layer's digest moves with its restore"
    );
}

/// A world whose base's month is restored (its `restore.toml` beside the world file): the base is
/// checked on its month's files, carries its recipe in a release, and its digest moves with it.
#[test]
fn a_restored_base_is_checked_on_its_month_and_named_in_its_digest() {
    use dereth_dat::container::PORTAL_DATFILE;
    let dir = Scratch::new("restored-base");
    let path = world(&dir.0, &drawn(), &[]);
    append(&path, "\n[land]\nportal_iteration = 102\n");
    let before = super::digest::inputs_of(&path).expect("inputs").layers[0]
        .digest
        .clone();
    std::fs::write(
        dir.0.join("restore.toml"),
        "[portal]\nbase = 5\nsteps = [{ whole = \"portal-1999-10-09\", removes = true }]\n",
    )
    .expect("restore.toml");
    let inputs = super::digest::inputs_of(&path).expect("inputs");
    assert_ne!(
        inputs.layers[0].digest, before,
        "the base's digest names its restore"
    );
    assert_eq!(
        inputs.layers[0]
            .restore
            .as_ref()
            .map(|r| r.recipe["portal"]["base"].clone()),
        Some(serde_json::json!(5))
    );
    // The February pair's portal lacks the chest's icon; the month's capture has it.
    let dats = dir.0.join("dats");
    dat(
        &dats.join("base"),
        "portal.dat",
        PORTAL_DATFILE,
        5,
        &[0x0200_0001],
    );
    let captures = dir.0.join("captures");
    dat(
        &captures.join("portal-1999-10-09"),
        "portal.dat",
        PORTAL_DATFILE,
        102,
        &[0x0200_0001, 0x0600_0001],
    );
    let checks = super::open_with(&path, None, std::slice::from_ref(&dats), Some(&captures))
        .expect("opened")
        .check();
    assert!(checks[0].errors().is_empty(), "{:?}", checks[0].errors());
    assert!(
        !checks[0].reports.iter().any(|r| r.contains("restore")),
        "{:?}",
        checks[0].reports
    );
}

/// The host receives the checked block numbers and must use a cell capture.
#[test]
fn a_release_keeps_the_landblocks_and_checks_the_capture_kind() {
    let dir = Scratch::new("restore-landblocks");
    let path = restored_world(&dir.0, "portal-1999-10-09");
    let file = dir.0.join("patches/1999-12-sudden-season/restore.toml");
    for (capture, valid) in [("cell-2003-08-15", true), ("portal-2003-08-15", false)] {
        std::fs::write(
            &file,
            format!(
                "[cell]\nbase = 5\nsteps = [{{ landblocks = [0x7200,0x7300], from = \"{capture}\" }}]\n"
            ),
        )
        .unwrap();
        let inputs = super::digest::inputs_of(&path).expect("inputs");
        let r = inputs.layers[1].restore.as_ref().expect("restore");
        assert_eq!(
            r.recipe["cell"]["steps"][0],
            serde_json::json!({"landblocks":[0x7200,0x7300], "from":capture})
        );
        let checked = super::open(&path, None, &[]).expect("opened").check();
        let errors = checked[1].errors();
        assert_eq!(errors.is_empty(), valid, "{errors:?}");
        if !valid {
            assert!(errors.iter().any(|e| e.contains(capture)), "{errors:?}");
        }
    }
}

/// A host builds the same step the world checked, using the named portal capture.
#[test]
fn a_release_keeps_the_ids_a_step_names_and_checks_the_capture_kind() {
    let dir = Scratch::new("restore-spells");
    let path = restored_world(&dir.0, "portal-1999-10-09");
    let file = dir.0.join("patches/1999-12-sudden-season/restore.toml");
    let ids = serde_json::json!([7, 9]);
    for (step, value, capture, valid) in [
        ("add_spells", &ids, "portal-2010-02-22", true),
        ("add_spells", &ids, "cell-2010-02-22", false),
        ("take_spells", &ids, "portal-2010-02-22", true),
        ("take_sets", &ids, "portal-2010-02-22", true),
        ("take_templates", &true.into(), "portal-2002-01-03", true),
        ("take_templates", &true.into(), "cell-2002-01-15", false),
        ("terrain_textures", &ids, "portal-2002-01-03", true),
    ] {
        std::fs::write(
            &file,
            format!("[portal]\nbase = 5\nsteps = [{{ {step} = {value}, from = \"{capture}\" }}]\n"),
        )
        .unwrap();
        let inputs = super::digest::inputs_of(&path).expect("inputs");
        let r = inputs.layers[1].restore.as_ref().expect("restore");
        assert_eq!(
            r.recipe["portal"]["steps"][0],
            serde_json::json!({step: value, "from": capture})
        );
        let checked = super::open(&path, None, &[]).expect("opened").check();
        let errors = checked[1].errors();
        assert_eq!(errors.is_empty(), valid, "{errors:?}");
        if !valid {
            assert!(errors.iter().any(|e| e.contains(capture)), "{errors:?}");
        }
    }
}

/// A month's own pictures go into the release's recipe as the layer has them.
#[test]
fn a_release_keeps_the_pictures_a_months_layouts_show() {
    let dir = Scratch::new("restore-layouts");
    let path = restored_world(&dir.0, "portal-1999-10-09");
    let file = dir.0.join("patches/1999-12-sudden-season/restore.toml");
    let step = "{ layout = 0x21000001, picture = 0x06006EBC, becomes = 0x0600610E }";
    std::fs::write(&file, format!("[local]\nbase = 994\nsteps = [{step}]\n")).unwrap();
    let inputs = super::digest::inputs_of(&path).expect("inputs");
    assert_eq!(
        inputs.layers[1].restore.as_ref().expect("restore").recipe,
        serde_json::json!({"local": {"base": 994, "steps": [
            {"layout": 0x2100_0001, "picture": 0x0600_6EBC, "becomes": 0x0600_610E}
        ]}})
    );
    let checked = super::open(&path, None, &[]).expect("opened").check();
    assert!(checked[1].errors().is_empty(), "{:?}", checked[1].errors());
}

/// A host makes the blocks no capture holds as the world's recipe says.
#[test]
fn a_release_keeps_the_models_its_blocks_swap() {
    let dir = Scratch::new("restore-swaps");
    let path = restored_world(&dir.0, "portal-1999-10-09");
    let file = dir.0.join("patches/1999-12-sudden-season/restore.toml");
    let step = "{ swaps = [[0x01002866, 0x01001777]], blocks = [0x905C, 0x8C58] }";
    std::fs::write(&file, format!("[cell]\nbase = 5\nsteps = [{step}]\n")).unwrap();
    let inputs = super::digest::inputs_of(&path).expect("inputs");
    assert_eq!(
        inputs.layers[1].restore.as_ref().expect("restore").recipe,
        serde_json::json!({"cell": {"base": 5, "steps": [
            {"swaps": [[0x0100_2866, 0x0100_1777]], "blocks": [0x905C, 0x8C58]}
        ]}})
    );
    let checked = super::open(&path, None, &[]).expect("opened").check();
    assert!(checked[1].errors().is_empty(), "{:?}", checked[1].errors());
}

/// A host gives the regions the sceneries and ground no capture has there, as the world's recipe says.
#[test]
fn a_release_keeps_what_a_months_regions_swap() {
    let dir = Scratch::new("restore-region-swaps");
    let path = restored_world(&dir.0, "portal-1999-10-09");
    let file = dir.0.join("patches/1999-12-sudden-season/restore.toml");
    let step = "{ swaps = [[0x120000A5, 0x12000223]] }";
    std::fs::write(&file, format!("[portal]\nbase = 5\nsteps = [{step}]\n")).unwrap();
    let inputs = super::digest::inputs_of(&path).expect("inputs");
    assert_eq!(
        inputs.layers[1].restore.as_ref().expect("restore").recipe,
        serde_json::json!({"portal": {"base": 5, "steps": [
            {"swaps": [[0x1200_00A5, 0x1200_0223]]}
        ]}})
    );
    let checked = super::open(&path, None, &[]).expect("opened").check();
    assert!(checked[1].errors().is_empty(), "{:?}", checked[1].errors());
}

/// A picture's image file that isn't given holds no check up, and is said; the picture shown
/// instead must be one the month holds, whether or not the file is there.
#[test]
fn a_picture_without_its_file_is_reported_and_one_with_nothing_to_show_instead_is_an_error() {
    use dereth_dat::container::PORTAL_DATFILE;
    let dir = Scratch::new("restore-image");
    let path = restored_world(&dir.0, "portal-1999-10-09");
    let (dats, captures) = (dir.0.join("dats"), dir.0.join("captures"));
    let ids = [0x0200_0001, 0x0600_0001];
    dat(&dats.join("own"), "portal.dat", PORTAL_DATFILE, 1, &ids);
    dat(&dats.join("base"), "portal.dat", PORTAL_DATFILE, 5, &ids);
    let capture = captures.join("portal-1999-10-09");
    dat(&capture, "portal.dat", PORTAL_DATFILE, 3, &ids);
    let file = dir.0.join("patches/1999-12-sudden-season/restore.toml");
    let check = |or: &str| {
        let sha256 = "0".repeat(64);
        let step = format!(
            "{{ image = 0x06000002, url = \"https://a.example/a.jpg\", sha256 = \"{sha256}\", or = {or} }}"
        );
        let whole = "{ whole = \"portal-1999-10-09\" }";
        std::fs::write(
            &file,
            format!("[portal]\nbase = 5\nsteps = [{whole}, {step}]\n"),
        )
        .unwrap();
        let mut checks =
            super::open_with(&path, None, std::slice::from_ref(&dats), Some(&captures))
                .expect("opened")
                .check();
        checks.remove(1)
    };
    let held = check("0x06000001");
    assert!(held.errors().is_empty(), "{:?}", held.errors());
    let said = |r: &String| r.contains("isn't to hand") && r.contains("https://a.example/a.jpg");
    assert_eq!(
        held.reports.iter().filter(|r| said(r)).count(),
        1,
        "{:?}",
        held.reports
    );
    let lacked = check("0x06000099");
    assert!(
        lacked.errors().iter().any(|e| e.contains("06000099")),
        "{:?}",
        lacked.errors()
    );
}

/// A records step goes into the release's recipe as written, and its capture is checked against
/// the archive's list like any other.
#[test]
fn a_records_step_is_carried_in_the_recipe_and_its_capture_checked() {
    let dir = Scratch::new("restore-records");
    let path = restored_world(&dir.0, "portal-1999-10-09");
    let restore = dir
        .0
        .join("patches")
        .join("1999-12-sudden-season")
        .join("restore.toml");
    std::fs::write(
        &restore,
        "[portal]\nbase = 5\nsteps = [\n  { whole = \"portal-1999-10-09\" },\n  { records = [0x13000000], from = \"portal-2002-01-03\" },\n]\n",
    )
    .expect("restore.toml");
    let inputs = super::digest::inputs_of(&path).expect("inputs");
    let r = inputs.layers[1].restore.clone().expect("its restore");
    assert_eq!(
        r.recipe["portal"]["steps"][1],
        serde_json::json!({ "records": [0x1300_0000], "from": "portal-2002-01-03" })
    );
    let checks = super::open(&path, None, &[]).expect("opened").check();
    assert!(checks[1].errors().is_empty(), "{:?}", checks[1].errors());
    std::fs::write(
        &restore,
        "[portal]\nbase = 5\nsteps = [{ records = [0x13000000], from = \"cell-2002-01-03\" }]\n",
    )
    .expect("restore.toml");
    let checks = super::open(&path, None, &[]).expect("opened").check();
    assert!(
        checks[1]
            .errors()
            .iter()
            .any(|e| e.contains("cell-2002-01-03")),
        "{:?}",
        checks[1].errors()
    );
}

/// `world diff` names each layer whose own files change, new or removed, with what its folded
/// world adds, removes and changes against the base's, by kind, then the newest layer, which
/// every change below it reaches; a layer whose world doesn't fold says so with its error; two
/// copies of one world change nothing.
#[test]
fn a_changes_diff_names_its_layers_and_what_their_worlds_change() {
    use super::diff::{diff, markdown, Counts, Own};
    let dir = Scratch::new("diff");
    let rows = |value: u32| format!("[[weenie]]\nclass = 11\nint = {{ Value = {value} }}\n");
    let (five, six) = (rows(5), rows(6));
    let base = world(
        &dir.0.join("base"),
        &sample(),
        &[
            ("1999-12-sudden-season", Some(five.as_str())),
            ("2000-01-dark-thaw", None),
        ],
    );
    let same = diff(&base, &base, None).expect("diffs");
    assert!(same.layers.is_empty() && same.newest.is_none(), "{same:?}");
    assert!(markdown(&same).contains("No layer's files change."));

    let head = world(
        &dir.0.join("head"),
        &sample(),
        &[
            ("1999-12-sudden-season", Some(six.as_str())),
            ("2000-01-dark-thaw", None),
            (
                "2000-02-shadows",
                Some("[[weenie]]\nclass = 12\nint = { Value = 9 }\n"),
            ),
        ],
    );
    let d = diff(&head, &base, None).expect("diffs");
    type Named<'a> = (&'a str, Own, Vec<(&'a str, Counts)>);
    let got: Vec<Named> = d
        .layers
        .iter()
        .map(|l| {
            (
                l.id.as_str(),
                l.own,
                l.world.iter().map(|(k, c)| (k.as_str(), *c)).collect(),
            )
        })
        .collect();
    let changed = |n| Counts {
        changed: n,
        ..Counts::default()
    };
    assert_eq!(
        got,
        [
            (
                "1999-12-sudden-season",
                Own::Changed,
                vec![("weenie", changed(1))]
            ),
            ("2000-02-shadows", Own::Added, vec![("weenie", changed(2))]),
        ]
    );
    // The newest layer is named already.
    assert!(d.newest.is_none());
    let text = markdown(&d);
    assert!(text.contains("2 of 4 layers' own files change."), "{text}");
    assert!(
        text.contains("| `1999-12-sudden-season` | changed | weenie: 1 changed |"),
        "{text}"
    );

    // Back the other way the new layer is the base's alone, and the newest layer reaches it.
    let back = diff(&base, &head, None).expect("diffs");
    assert_eq!(back.layers[1].own, Own::Removed);
    let newest = back.newest.expect("the newest layer");
    assert_eq!(
        (newest.id.as_str(), newest.own),
        ("2000-01-dark-thaw", Own::Same)
    );
    assert_eq!(newest.world.get("weenie"), Some(&changed(1)));

    // A row the fold refuses: the layer doesn't fold, and says why.
    let broken = world(
        &dir.0.join("broken"),
        &sample(),
        &[
            (
                "1999-12-sudden-season",
                Some("[[rules]]\nformulas = { teleporting_cows = true }\n"),
            ),
            ("2000-01-dark-thaw", None),
        ],
    );
    let d = diff(&broken, &base, None).expect("diffs");
    assert!(
        d.layers[0]
            .errors
            .iter()
            .any(|e| e.contains("teleporting_cows")),
        "{d:?}"
    );
    assert!(markdown(&d).contains("doesn't fold: "), "{}", markdown(&d));
}
