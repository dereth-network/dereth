//! Behaviour: none (checks the world database's tooling: its reader, checks, merge, compile and release archive)

use std::collections::HashMap;
use std::path::Path;

use auberean_assets::entity::Entity;
use auberean_assets::property::{
    Property, PropertyCollection, PropertyGroup, PropertyValue, StringInfo,
};
use auberean_assets::script::Qualities;
use auberean_primitives::DataId;
use dereth_primitives::num::math;
use yalain_content::quests::{Need, Trigger, Update};
use yalain_content::talk::{How, Role, TalkUpdate, When};
use yalain_content::{FactIds, Kind, Words};
use yalain_world_db::check::{check, check_read, unrun_steps};
use yalain_world_db::compile::{compile, FailsOn, Install, InstallSale, QuestDefinition};
use yalain_world_db::merge::merge;
use yalain_world_db::release::{self, Host};
use yalain_world_db::rows::{read, Row};
use yalain_world_db::Files;

/// The test world's files, read from the server's test kit.
pub(crate) fn fixture() -> Files {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testkit/fixtures/world");
    let mut out = Files::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p
                    .strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, std::fs::read_to_string(&p).unwrap());
            }
        }
    }
    out
}

pub(crate) fn edit(files: &mut Files, path: &str, from: &str, to: &str) {
    let t = files.get_mut(path).unwrap();
    assert!(t.contains(from), "{path} has no {from:?}");
    *t = t.replacen(from, to, 1);
}

const NAME: u32 = 0x4100_0001;
const STORE_TEMPLATE: u32 = 0x4100_0002;
const LOOK: u32 = 0x4100_020B;
const CLASS: u32 = 0x4000_0002;
const STARTING_SKILL_1: u32 = 0x4100_0003;
const STARTING_SKILL_2: u32 = 0x4100_0004;
const DRAWABLE: u32 = 0x4000_0001;
const MINE_OBJECT: u32 = 0x4100_0005;
const WORN_FILE: u32 = 0x4100_0006;
const PORTAL_DESTINATION: u32 = 0x4100_0007;
/// A portal of the made-up install that names its destination.
const NAMED_PORTAL: u32 = 0x4700_0C8C;
/// A garment of the made-up install that names its own worn look.
const GARMENT: u32 = 0x4700_0C8B;
/// A node of the made-up install, giving a material when mined.
const NODE: u32 = 0x4700_0C8A;
const LEVEL: u32 = 0x4100_0008;
const MAX_HEALTH: u32 = 0x4100_0009;
/// A creature of the made-up install, of a level and health.
const HOUND: u32 = 0x4700_2226;

fn entity(kind: u32, object: u32, props: Vec<(u32, PropertyValue)>) -> Entity {
    Entity {
        kind: Some(kind),
        object: Some(object),
        properties: Some(PropertyCollection {
            groups: vec![PropertyGroup {
                group: 0,
                properties: props
                    .into_iter()
                    .map(|(id, value)| Property {
                        id,
                        value,
                        ..Property::default()
                    })
                    .collect(),
                optional: Vec::new(),
            }],
        }),
        ..Entity::default()
    }
}

fn name(string: u32, table: u32) -> PropertyValue {
    PropertyValue::StringInfo {
        info: StringInfo {
            token: string,
            table: DataId(table),
            literal: None,
            variables: Vec::new(),
        },
        token_name: String::new(),
    }
}

/// An install made up for the tests: a storekeeper template naming its store, a portal, a creature
/// and two products, the store's sales, a quest's definition and one profile name.
pub(crate) struct Fake {
    entities: HashMap<u32, Entity>,
    /// What the quest's setup says of a kill's reach.
    fellows: yalain_content::quests::Fellows,
    /// The least level the quest's setup names.
    min_level: i32,
    setup_xp: u64,
    setup_pay: yalain_content::quests::CompletionPay,
    /// What the quest's setup says fails it.
    fails: FailsOn,
    /// The templates' qualities records, by record.
    qualities: HashMap<u32, Qualities>,
    /// The rescue's phases done by subquests.
    subquests: Vec<yalain_content::quests::Subquests>,
}

impl Fake {
    pub(crate) fn new() -> Self {
        let look = (LOOK, PropertyValue::DataFile(DataId(0x4700_0001)));
        let mut entities = HashMap::new();
        entities.insert(0x4700_0001, entity(DRAWABLE, 0x1F00_0123, vec![]));
        entities.insert(
            0x4700_33D0,
            entity(
                CLASS,
                0x13A4,
                vec![
                    look.clone(),
                    (STORE_TEMPLATE, PropertyValue::DataFile(DataId(0x6F00_16F6))),
                ],
            ),
        );
        entities.insert(0x4700_115B, entity(CLASS, 0x0F00, vec![look.clone()]));
        entities.insert(
            NODE,
            entity(
                CLASS,
                0x0C00,
                vec![
                    look.clone(),
                    (MINE_OBJECT, PropertyValue::DataFile(DataId(0x4700_0B31))),
                ],
            ),
        );
        entities.insert(0x4700_2224, entity(CLASS, 0x0E00, vec![look.clone()]));
        entities.insert(
            HOUND,
            entity(
                CLASS,
                0x0E00,
                vec![
                    look.clone(),
                    (LEVEL, PropertyValue::Integer(10)),
                    (MAX_HEALTH, PropertyValue::Integer(100)),
                ],
            ),
        );
        entities.insert(
            NAMED_PORTAL,
            entity(
                CLASS,
                0x0F12,
                vec![(
                    PORTAL_DESTINATION,
                    PropertyValue::String("Lair_Landing".into()),
                )],
            ),
        );
        entities.insert(
            GARMENT,
            entity(
                CLASS,
                0x0C01,
                vec![(WORN_FILE, PropertyValue::DataFile(DataId(0x2000_0016)))],
            ),
        );
        // A pet's template, naming two skills.
        entities.insert(
            0x4700_0846,
            entity(
                CLASS,
                0x0E00,
                vec![
                    look,
                    (STARTING_SKILL_1, PropertyValue::Enum(838)),
                    (STARTING_SKILL_2, PropertyValue::Enum(840)),
                ],
            ),
        );
        entities.insert(
            0x4700_20BB,
            entity(CLASS, 0x0D00, vec![(NAME, name(0xA860_7CEC, 0x2500_0857))]),
        );
        entities.insert(
            0x4700_20B9,
            entity(CLASS, 0x0D00, vec![(NAME, name(0x026F_0DD2, 0x2500_1BBC))]),
        );
        Self {
            entities,
            fellows: yalain_content::quests::Fellows::default(),
            min_level: 0,
            setup_xp: 0,
            setup_pay: yalain_content::quests::CompletionPay::default(),
            fails: FailsOn::default(),
            qualities: HashMap::new(),
            subquests: Vec::new(),
        }
    }
}

impl Install for Fake {
    fn entity(&self, id: u32) -> Option<Entity> {
        self.entities.get(&id).cloned()
    }

    fn qualities(&self, id: u32) -> Option<Qualities> {
        self.qualities.get(&id).cloned()
    }

    fn fact_ids(&self) -> FactIds {
        FactIds {
            name: NAME,
            ..FactIds::default()
        }
    }

    fn property_name(&self, id: u32) -> Option<String> {
        match id {
            NAME => Some("Name".into()),
            STORE_TEMPLATE => Some("StoreTemplate".into()),
            STARTING_SKILL_1 => Some("NPC_StartingSkill1".into()),
            STARTING_SKILL_2 => Some("NPC_StartingSkill2".into()),
            MINE_OBJECT => Some("Mine_Object".into()),
            WORN_FILE => Some("Item_WornAppearanceFile1".into()),
            PORTAL_DESTINATION => Some("PortalDestination".into()),
            LEVEL => Some("GameplayStatistics_Level".into()),
            MAX_HEALTH => Some("GameplayStatistics_MaxHealth".into()),
            _ => None,
        }
    }

    fn profile_name(&self, value: u32) -> Option<String> {
        (value == 0x19B).then(|| "GP_TestBeetleHoard".into())
    }

    fn store_sales(&self, store: u32) -> Option<Vec<InstallSale>> {
        (store == 0x6F00_16F6).then(|| {
            vec![
                InstallSale {
                    ordinal: 0,
                    product: 0x4700_20BB,
                    cost: 10.0,
                    currency: 0x4700_0538,
                },
                InstallSale {
                    ordinal: 1,
                    product: 0x4700_20B9,
                    cost: 50.0,
                    currency: 0x4700_0538,
                },
            ]
        })
    }

    fn quest_definition(&self, state: Option<u32>, id: u32) -> Option<QuestDefinition> {
        // The rescue's quest, and a companion of it.
        ((id == 0x4000_0088 || id == 0x4000_0089) && state.is_none()).then(|| QuestDefinition {
            state: 0x6F00_0D3F,
            name: Words::Ref(0xA860_7CEC, 0x2500_17EE),
            description: (0x6C45_9364, 0x2500_17EE),
            icon: 0x4100_034B,
            play_fx: true,
            journals: vec![(0x2E5C_1E52, 0x2500_17EE), (0x2E5F_1E52, 0x2500_17EE)],
            effects: Vec::new(),
            subquests: if id == 0x4000_0088 {
                self.subquests.clone()
            } else {
                Vec::new()
            },
            once: false,
            fellows: self.fellows,
            ranges: Vec::new(),
            min_level: self.min_level,
            hero_only: false,
            monarch_only: false,
            fails: self.fails,
            xp: self.setup_xp,
            pay: self.setup_pay,
            required: None,
        })
    }

    fn label(&self, template: u32) -> String {
        format!("template {template:08X}")
    }

    fn variables(&self, string: u32, table: u32) -> Option<Vec<u32>> {
        Some(if (string, table) == COUNT_LINE {
            vec![COUNT_VARIABLE]
        } else {
            Vec::new()
        })
    }
}

/// A string of the made-up install that takes one variable, and that variable.
const COUNT_LINE: (u32, u32) = (0x0378_A89C, 0x2500_2A76);
const COUNT_VARIABLE: u32 = 0x5A17_0001;

#[test]
fn the_test_world_reads_checks_and_merges_without_problems() {
    let files = fixture();
    assert_eq!(check(&files), Vec::new());
    let db = read(&files).unwrap();
    assert_eq!(db.world.era, "eor");
    assert_eq!(db.packs.len(), 2);
    assert_eq!(db.packs[0].rows.len(), 16);
}

#[test]
fn a_database_already_read_is_checked_and_merged_as_its_files_are() {
    let files = fixture();
    let db = read(&files).unwrap();
    let (problems, merged) = check_read(&db);
    assert_eq!(problems, check(&files));
    assert_eq!(merged, Some(merge(&db).unwrap()));
    // With no word from the world, the later pack's rows conflict: no rows merged, the problem said.
    let mut bad = files.clone();
    let world = files["world.toml"].clone();
    let cut = world.find("[[override]]").unwrap();
    bad.insert("world.toml".into(), world[..cut].to_string());
    let db = read(&bad).unwrap();
    let (problems, merged) = check_read(&db);
    assert!(!problems.is_empty(), "it says what is wrong");
    assert_eq!(problems, check(&bad));
    assert_eq!(merged, None);
}

#[test]
fn a_later_pack_takes_an_item_only_where_the_world_says_it_wins() {
    let mut files = fixture();
    let merged = merge(&read(&files).unwrap()).unwrap();
    let camps: Vec<_> = merged
        .rows
        .iter()
        .filter_map(|l| match &l.row {
            Row::Camp(c) => Some((c.population, l.pack.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(camps, [(3, "town-fixes")]);
    let keys: Vec<_> = merged
        .rows
        .iter()
        .filter_map(|l| match &l.row {
            Row::Object(o) => Some(o.key.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(keys, ["keeper", "gate"], "the sign is taken away");

    // Without the override, the two packs setting the camp stop the merge, naming both rows.
    let world = files["world.toml"].clone();
    let cut = world.find("[[override]]").unwrap();
    files.insert("world.toml".into(), world[..cut].to_string());
    let problems = check(&files);
    assert_eq!(problems.len(), 1, "{problems:?}");
    let p = &problems[0];
    assert_eq!(
        (p.file.as_str(), p.line),
        ("town-fixes/server/landblocks/77B7.toml", 1)
    );
    assert!(
        p.message.contains("camp beetles@77B7")
            && p.message.contains("town/server/landblocks/77B7.toml:21"),
        "{p}"
    );
}

#[test]
fn a_row_breaking_the_schema_is_a_problem_at_its_file_and_line() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/places.toml",
        "heading = 320.5",
        "heading = 320.5\nlabel = \"the inn\"",
    );
    edit(
        &mut files,
        "town/server/loot.toml",
        "profile = 0x19B",
        "profile = \"lots\"",
    );
    edit(
        &mut files,
        "town/server/stores.toml",
        "prov = { from = \"authored\" }\n\n[[sale]]",
        "\n[[sale]]",
    );
    files.insert(
        "town/server/extra.toml".into(),
        "[[treasure]]\nclass = 1\n".into(),
    );
    let problems = check(&files);
    let at: Vec<_> = problems
        .iter()
        .map(|p| (p.file.as_str(), p.line, p.message.as_str()))
        .collect();
    assert_eq!(
        at,
        [
            ("town/server/extra.toml", 1, "treasure is not a record kind"),
            (
                "town/server/loot.toml",
                1,
                "profile: \"lots\" is not a count (a whole number from 0)"
            ),
            (
                "town/server/places.toml",
                1,
                "label is not a field of this record kind"
            ),
            ("town/server/stores.toml", 1, "prov: missing"),
        ]
    );
}

/// An outdoor camp with no generator period is derived by the outdoor rule (180 s from the body's
/// leaving), a listed rule as the median one is.
#[test]
fn a_camp_regenerated_by_the_outdoor_rule_is_a_listed_derivation() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "rule = \"camp-regen-median\"",
        "rule = \"camp-regen-outdoor\"",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert!(messages.is_empty(), "{messages:?}");
}

/// A camp made for land no recording reached is derived by its rule, the nearest recorded kin's,
/// the zone's list or the zone list's group kinds, all listed rules; a rule the list lacks is
/// refused.
#[test]
fn a_camp_made_for_unrecorded_land_is_derived_by_a_listed_rule() {
    for rule in ["camp-nearest-kin", "camp-zone-list", "camp-zone-list-group"] {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/landblocks/77B7.toml",
            "rule = \"camp-regen-median\"",
            &format!("rule = \"{rule}\""),
        );
        let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
        assert!(messages.is_empty(), "{rule}: {messages:?}");
    }
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "rule = \"camp-regen-median\"",
        "rule = \"camp-nearest-anything\"",
    );
    assert!(!check(&files).is_empty(), "an unlisted rule");
}

#[test]
fn references_and_provenance_are_checked() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "to = \"inn\"",
        "to = \"tavern\"",
    );
    edit(
        &mut files,
        "town/server/loot.toml",
        "prov = { from = \"authored\" }",
        "prov = { from = \"capture\", evidence = \"x\", ref = \"p:19b\", confidence = \"low\" }",
    );
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "rule = \"camp-regen-median\"",
        "rule = \"guessed\"",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        [
            "town/server/landblocks/77B7.toml:10: to: no place tavern in pack town",
            "town/server/landblocks/77B7.toml:21: regen: prov: derived by Some(\"guessed\"), not a listed rule",
            "town/server/loot.toml:1: prov: a measured row names its evidence handle, not Some(\"x\")",
        ]
    );
    // A provenance that does not read is a problem of reading, held alone.
    edit(
        &mut files,
        "town/server/loot.toml",
        "confidence = \"low\"",
        "confidence = \"sure\"",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        [
            "town/server/loot.toml:1: prov: unknown variant `sure`, expected one of `low`, `medium`, `high`",
        ]
    );
    // Read in the shared grammar: a measurement names its handle, its ref and its confidence.
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/loot.toml",
        "prov = { from = \"authored\" }",
        "prov = { from = \"capture\", ref = \"p:19b\", confidence = \"low\" }",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        ["town/server/loot.toml:1: prov: provenance from capture names its evidence"]
    );
}

#[test]
fn a_database_of_another_game_or_era_is_refused() {
    let mut files = fixture();
    edit(&mut files, "world.toml", "era = \"eor\"", "era = \"2005\"");
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.starts_with("world.toml: era \"2005\" is not one of [\"eor\"]")),
        "{messages:?}"
    );
    let mut files = fixture();
    edit(
        &mut files,
        "town/pack.toml",
        "game = \"ac2\"",
        "game = \"ac1\"",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        ["town/pack.toml: this pack is for \"ac1\"; Yalain reads packs for \"ac2\""]
    );
    let mut files = fixture();
    edit(&mut files, "world.toml", "game = \"ac2\"\n", "");
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        ["world.toml: this world is for \"ac1\"; Yalain reads worlds for \"ac2\""]
    );
}

#[test]
fn the_compile_takes_what_the_rows_leave_out_from_the_install() {
    let merged = merge(&read(&fixture()).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    assert_eq!(
        t.counts(),
        [
            ("content", 2),
            ("spawns", 1),
            ("loot", 1),
            ("keepers", 1),
            ("sales", 2),
            ("quests", 1),
            ("steps", 4),
            ("gives", 0),
            ("talk", 2)
        ]
    );
    // The keeper, described from its template; its cell given, its rotation from its heading.
    let keeper = &t.content.objects[0];
    assert_eq!(
        (keeper.kind, keeper.object, keeper.cell),
        (Kind::Npc, None, 0x77B7_0036)
    );
    assert_eq!(
        (keeper.description.package, keeper.description.look),
        (0x13A4, 0x1F00_0123)
    );
    assert_eq!(keeper.label, "template 470033D0");
    assert_eq!(keeper.placed, "authored by tests");
    assert_eq!(
        keeper.rotation,
        yalain_world_db::compile::heading_rotation(165.0)
    );
    let half = -165.0_f32.to_radians() / 2.0;
    assert!((keeper.rotation[0] - math::cosf(half)).abs() < 1e-6 && keeper.rotation[3] < 0.0);
    // The portal: its own id and name, its cell from its point, and where it leads.
    let gate = &t.content.objects[1];
    assert_eq!(
        (gate.kind, gate.object),
        (Kind::Static, Some(0x4077_B700_0000_0001))
    );
    assert_eq!(gate.cell, 0x77B7_0000 | (6 * 8 + 5 + 1));
    assert_eq!(gate.description.name, Some((0xF3E4_3482, 0x2500_1B41)));
    let to = gate.destination.unwrap();
    assert_eq!((to.cell, to.origin), (0x77B8_0003, [1.18, 53.42, 183.82]));
    // The camp the fixes pack moved, its cell from its point.
    let camp = &t.spawns.camps[0];
    assert_eq!(
        (camp.id.as_str(), camp.cell, camp.population, camp.regen),
        ("beetles", 0x77B7_0000 | (5 * 8 + 5 + 1), 3, 120.0)
    );
    assert_eq!(camp.confidence, "authored");
    // The loot profile, named by the install.
    assert_eq!(t.loot.profiles[0].name, "GP_TestBeetleHoard");
    // The keeper's store, from its template; the first sale wholly from the install, the second
    // with its own price, and its text left for an overlay (a warning, not a stop).
    assert_eq!(t.stores.keepers[0].store, 0x6F00_16F6);
    assert_eq!(
        t.stores.keepers[0].greeting,
        Some(Words::Ref(0x2824_938C, 0x2500_2AFC))
    );
    let s: Vec<_> = t
        .stores
        .sales
        .iter()
        .map(|s| (s.ordinal, s.product, s.cost, s.currency, s.name, s.stack))
        .collect();
    assert_eq!(
        s,
        [
            (
                0,
                0x4700_20BB,
                10.0,
                0x4700_0538,
                (0xA860_7CEC, 0x2500_0857),
                1
            ),
            (
                1,
                0x4700_20B9,
                75.0,
                0x4700_0538,
                (0x026F_0DD2, 0x2500_1BBC),
                1
            ),
        ]
    );
    assert_eq!(t.stores.sales[0].icon, [(1000, 0x4100_4552, 0xFFFF_FFFF)]);
    assert!(
        t.warnings
            .iter()
            .any(|w| w.message.starts_with("name_text")),
        "{:?}",
        t.warnings
    );
    // The quest's definition from the install, its numbers from the row.
    let q = &t.quests.quests[0];
    assert_eq!(
        (&q.name, q.icon, q.journals.len()),
        (&Words::Ref(0xA860_7CEC, 0x2500_17EE), 0x4100_034B, 2)
    );
    assert_eq!(
        (q.challenge, q.duration, q.retry, q.xp, q.cancellable),
        (-999, 72000.0, 0.0, 0, false)
    );
    let step = &t.quests.steps[0];
    assert_eq!(
        (step.trigger, step.update, step.tell.clone()),
        (
            Trigger::Use(0x4700_33D0),
            Update::Bestow,
            Some(Words::Ref(0x2824_FD4C, 0x2500_2881))
        )
    );
    // The tables read back as the server reads them.
    assert_eq!(
        yalain_content::SpawnTable::from_text(&t.spawns.to_text()).unwrap(),
        t.spawns
    );
    assert_eq!(
        yalain_content::StoreTable::from_text(&t.stores.to_text()).unwrap(),
        t.stores
    );
}

#[test]
fn a_row_naming_what_the_install_lacks_stops_the_compile_at_its_line() {
    let mut files = fixture();
    edit(
        &mut files,
        "town-fixes/server/landblocks/77B7.toml",
        "template = 0x47002224",
        "template = 0x47009999",
    );
    edit(
        &mut files,
        "town/server/loot.toml",
        "profile_name = \"GP_TestBeetleHoard\"",
        "profile_name = \"GP_SomethingElse\"",
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let problems = compile(&merged, &Fake::new()).unwrap_err();
    let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        [
            "town-fixes/server/landblocks/77B7.toml:1: spawns: template 47009999 is not in the install",
            "town/server/loot.toml:1: profile_name: the install names 0x19b GP_TestBeetleHoard, not GP_SomethingElse",
        ]
    );
}

#[test]
fn the_release_archive_is_the_same_bytes_for_the_same_files() {
    let files = fixture();
    let db = read(&files).unwrap();
    let carried = release::release_files(&files, &db.layout());
    assert!(carried.contains_key("world.toml") && carried.contains_key("town/pack.toml"));
    let manifest = release::manifest("v0.1.0", &db.layout());
    let a = release::archive(&carried, &manifest);
    let b = release::archive(&carried.clone(), &manifest.clone());
    assert_eq!(a, b);
    // The archive holds the files and the manifest, and reads back.
    let back = release::read_stored(&a).unwrap();
    assert_eq!(back.len(), carried.len() + 1);
    assert_eq!(back["manifest.json"], manifest);
    assert_eq!(
        back["town/server/loot.toml"],
        files["town/server/loot.toml"]
    );
    let m: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(m["rows"]["camp"], 2);
    assert_eq!(m["rows"]["remove"], 1);
    assert_eq!(m["provenance"]["authored"], 17);
    assert_eq!(m["rows"]["talk"], 2);
    assert_eq!(m["era"], "eor");
    // One file changed gives another archive.
    let mut changed = carried;
    changed.insert("world.lock".into(), "# changed\n".into());
    assert_ne!(release::archive(&changed, &manifest), a);
    // A damaged entry is not read back.
    let mut bad = a;
    let at = bad.len() / 3;
    bad[at] ^= 0xFF;
    assert_ne!(release::read_stored(&bad), Some(back));
}

#[test]
fn a_tag_is_three_numbers_with_or_without_the_v_and_the_pin_is_a_tag_and_a_sha256() {
    assert_eq!(release::parse_tag("0.1.0").as_deref(), Some("v0.1.0"));
    assert_eq!(release::parse_tag("v1.10.2").as_deref(), Some("v1.10.2"));
    for bad in ["", "v", "latest", "0.1", "0.1.0.1", "v0.x.0", "0.1.0/../x"] {
        assert_eq!(release::parse_tag(bad), None, "{bad:?}");
    }
    assert_eq!(
        release::parse_tag(release::PINNED_TAG).as_deref(),
        Some(release::PINNED_TAG)
    );
    assert_eq!(release::PINNED_ZIP_SHA256.len(), 64);
    assert!(release::PINNED_ZIP_SHA256
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    assert_eq!(release::zip_name("v0.1.0"), "yalain-world-v0.1.0.zip");
    assert_eq!(
        release::source_url("file:///d/yalain-world-{tag}.zip", "v0.2.0"),
        "file:///d/yalain-world-v0.2.0.zip"
    );
}

#[test]
fn the_cache_is_the_hosts_per_user_cache_folder() {
    fn env(vars: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<std::ffi::OsString> {
        let vars = vars.to_vec();
        move |n| {
            vars.iter()
                .find(|(k, _)| *k == n)
                .map(|(_, v)| std::ffi::OsString::from(v))
        }
    }
    let (win, home, xdg) = if cfg!(windows) {
        (r"C:\Users\p\AppData\Local", r"C:\Users\p", r"C:\x")
    } else {
        ("/win/local", "/home/p", "/xdg")
    };
    assert_eq!(
        release::cache_dir_for(Host::Windows, env(&[("LOCALAPPDATA", win)])),
        Some(Path::new(win).join("Yalain").join("world-database"))
    );
    assert_eq!(
        release::cache_dir_for(Host::MacOs, env(&[("HOME", home)])),
        Some(Path::new(home).join("Library/Caches/Yalain/world-database"))
    );
    assert_eq!(
        release::cache_dir_for(Host::Unix, env(&[("HOME", home)])),
        Some(
            Path::new(home)
                .join(".cache")
                .join("yalain")
                .join("world-database")
        )
    );
    assert_eq!(
        release::cache_dir_for(Host::Unix, env(&[("HOME", home), ("XDG_CACHE_HOME", xdg)])),
        Some(Path::new(xdg).join("yalain").join("world-database"))
    );
    assert_eq!(
        release::cache_dir_for(Host::Windows, env(&[("HOME", home)])),
        None
    );
}

#[test]
fn a_step_can_be_moved_by_an_item_given_to_a_person() {
    let merged = merge(&read(&fixture()).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    // The item's template and the person's.
    let s4 = &t.quests.steps[3];
    assert_eq!(
        (s4.trigger, s4.needs, s4.update),
        (Trigger::Give(0x4700_20B9, 0x4700_33D0), 2, Update::Complete)
    );
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
}

#[test]
fn an_arrival_may_name_the_one_placed_portal_it_came_through() {
    let mut files = fixture();
    let quests = "town/server/quests/40000088.toml";
    edit(
        &mut files,
        quests,
        "trigger = { arrive = 0x4700115B }",
        "trigger = { arrive = 0x4700115B, from = 0x4077B70000000001 }",
    );
    assert_eq!(check(&files), []);
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.quests.steps[2].trigger,
        Trigger::ArriveFrom(0x4700_115B, 0x4077_B700_0000_0001)
    );
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
    // The object must be placed, of the trigger's template, and lead somewhere.
    let problems = |from: &str, to: &str| {
        let mut f = files.clone();
        edit(&mut f, quests, from, to);
        check(&f)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        problems("from = 0x4077B70000000001", "from = 0x4077B700000000FF"),
        ["town/server/quests/40000088.toml:30: trigger: no placed object 0x4077B700000000FF"]
    );
    assert_eq!(
        problems("arrive = 0x4700115B, from", "arrive = 0x4700115C, from"),
        ["town/server/quests/40000088.toml:30: trigger: object 0x4077B70000000001 is not of template 0x4700115C"]
    );
    let mut f = files.clone();
    edit(
        &mut f,
        "town/server/landblocks/77B7.toml",
        "to = \"inn\"\nprov",
        "prov",
    );
    let messages: Vec<String> = check(&f).iter().map(ToString::to_string).collect();
    assert!(
        messages.contains(
            &"town/server/quests/40000088.toml:30: trigger: object 0x4077B70000000001 leads nowhere, so nobody arrives through it"
                .to_string()
        ),
        "{messages:?}"
    );
    assert!(!problems("trigger = { arrive", "to = \"inn\"\ntrigger = { arrive").is_empty());
}

/// A camp names its creatures by a string of the install, and a step moved by a kill may name the
/// one camp whose creature it wants.
#[test]
fn a_camp_may_name_its_creatures_and_a_kill_may_name_the_camp() {
    const BEETLE: u32 = 0x4700_2224;
    let mut files = fixture();
    let quests = "town/server/quests/40000088.toml";
    let fixes = "town-fixes/server/landblocks/77B7.toml";
    edit(
        &mut files,
        fixes,
        "prov = { from = \"authored\", note = \"moved up the hill\" }",
        "name = { table = 0x2500284B, string = 0xE77B18D7 }\nprov = { from = \"authored\", note = \"moved up the hill\" }",
    );
    edit(
        &mut files,
        quests,
        "trigger = { arrive = 0x4700115B }",
        "trigger = { kill = 0x47002224, camp = \"beetles\" }",
    );
    assert_eq!(check(&files), []);
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let row = t
        .spawns
        .camps
        .iter()
        .position(|c| c.id == "beetles")
        .unwrap();
    assert_eq!(t.spawns.camps[row].name, Some((0xE77B_18D7, 0x2500_284B)));
    assert_eq!(
        t.quests.steps[2].trigger,
        Trigger::KillIn(BEETLE, u32::try_from(row).unwrap())
    );
    assert_eq!(
        yalain_content::SpawnTable::from_text(&t.spawns.to_text()).unwrap(),
        t.spawns,
        "the spawn table reads back as written"
    );
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "the quest table reads back as written"
    );
    // A spawn table written before camps named their creatures still reads, naming none.
    let old: String = t
        .spawns
        .to_text()
        .lines()
        .map(|l| l.rsplit_once('\t').map_or(l, |(head, _)| head).to_string() + "\n")
        .collect();
    let read_old = yalain_content::SpawnTable::from_text(&old).unwrap();
    assert!(read_old.camps.iter().all(|c| c.name.is_none()));

    // The camp must be one the world has, and make creatures of the template.
    let problems =
        |f: &Files| -> Vec<String> { check(f).iter().map(ToString::to_string).collect() };
    let mut f = files.clone();
    edit(&mut f, quests, "camp = \"beetles\"", "camp = \"wasps\"");
    assert_eq!(
        problems(&f),
        ["town/server/quests/40000088.toml:30: trigger: no camp wasps"]
    );
    let mut f = files.clone();
    edit(&mut f, quests, "kill = 0x47002224", "kill = 0x47002225");
    assert_eq!(
        problems(&f),
        ["town/server/quests/40000088.toml:30: trigger: camp beetles makes no creature of template 0x47002225"]
    );
    // A key two landblocks share names one of them with its landblock.
    let mut f = files.clone();
    f.insert(
        "town/server/landblocks/77B8.toml".into(),
        "[[camp]]\nkey = \"beetles\"\nat = [10.0, 10.0, 140.0]\npopulation = 1\nregen = 60.0\n\
         spawns = [{ template = 0x47002224, weight = 1 }]\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(
        problems(&f),
        ["town/server/quests/40000088.toml:30: trigger: several camps are beetles: name one as beetles@XXYY"]
    );
    edit(
        &mut f,
        quests,
        "camp = \"beetles\"",
        "camp = \"beetles@77B8\"",
    );
    assert_eq!(check(&f), []);
    let t = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap();
    let row = t
        .spawns
        .camps
        .iter()
        .position(|c| c.id == "beetles@77B8")
        .unwrap();
    assert_eq!(
        t.quests.steps[2].trigger,
        Trigger::KillIn(BEETLE, u32::try_from(row).unwrap())
    );
}

/// A portal's row gives the flags of what may be recalled or summoned to it, compiled for the
/// server, a portal leading nowhere in this world included (its examination says them); a place's
/// name compiles to the place.
/// Behaviour: server.examination.portal-recall-line
#[test]
fn a_portals_recall_flags_and_a_places_name_compile_for_the_server() {
    let t = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    let gate = |t: &yalain_world_db::compile::Tables| {
        t.content
            .objects
            .iter()
            .find(|o| o.destination.is_some())
            .map(|o| o.facts.portal)
    };
    assert_eq!(
        gate(&t),
        Some(0),
        "a portal is recalled to only when its row says so"
    );
    assert!(t.places_by_name.is_empty());
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "to = \"inn\"",
        "to = \"inn\"\nrecall = true\nsummon = true",
    );
    edit(
        &mut files,
        "town/server/places.toml",
        "heading = 320.5",
        "heading = 320.5\ndestination = \"Human_Recall_Town_01\"",
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(gate(&t), Some(0x3));
    let inn = t.places_by_name.get("human_recall_town_01").expect("named");
    assert_eq!((inn.cell, inn.origin), (0x77B8_0003, [1.18, 53.42, 183.82]));
    // A portal the world gives no destination keeps its flags: its examination says them.
    let mut nowhere = fixture();
    edit(
        &mut nowhere,
        "town/server/landblocks/77B7.toml",
        "[[camp]]",
        "[[object]]\nkey = \"nowhere\"\nkind = \"static\"\nid = 0x4077B70000000009\ntemplate = 0x4700115B\n\
         at = [121.0, 111.0, 250.0]\nrecall = true\nprov = { from = \"authored\" }\n\n[[camp]]",
    );
    assert_eq!(check(&nowhere), Vec::new());
    let t = compile(&merge(&read(&nowhere).unwrap()).unwrap(), &Fake::new()).unwrap();
    let flags = t
        .content
        .objects
        .iter()
        .find(|o| o.object == Some(0x4077_B700_0000_0009))
        .map(|o| (o.destination.is_some(), o.facts.portal));
    assert_eq!(flags, Some((false, 0x1)));
}

#[test]
fn a_chests_row_compiles_with_its_level_and_band_or_is_a_problem_without_both() {
    let row = |extra: &str| {
        let mut files = fixture();
        let path = files
            .keys()
            .find(|k| k.ends_with("loot.toml"))
            .expect("loot rows")
            .clone();
        let text = files.get(&path).expect("read").replacen(
            "\nprov = ",
            &format!("\n{extra}\nprov = "),
            1,
        );
        files.insert(path, text);
        files
    };
    let files = row("level = 45\nvalue = [130, 189]");
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let chest = t.loot.profiles[0].chest.expect("a chest's");
    assert_eq!((chest.level, chest.value), (45, (130, 189)));
    assert_eq!(
        yalain_content::LootTable::from_text(&t.loot.to_text())
            .unwrap()
            .profiles[0]
            .chest,
        Some(chest),
        "it reads back as written"
    );
    for bad in [
        "level = 45",
        "value = [130, 189]",
        "level = 45\nvalue = [9, 3]",
    ] {
        assert!(
            check(&row(bad))
                .iter()
                .any(|p| p.to_string().contains("level, value: a chest's")),
            "{bad}"
        );
    }
}

#[test]
fn a_places_row_of_rooms_compiles_with_where_each_ones_creature_stands() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/places.toml",
        "heading = 320.5",
        "heading = 320.5\nrow = \"arena\"\nholds = 0x77B80010",
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.quests.rooms.len(), 1);
    let room = t.quests.rooms[0][0];
    assert_eq!(
        (room.place.cell, room.place.origin, room.holds),
        (0x77B8_0003, [1.18, 53.42, 183.82], 0x77B8_0010)
    );
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text())
            .unwrap()
            .rooms,
        t.quests.rooms,
        "it reads back as written"
    );
    let mut bad = fixture();
    edit(
        &mut bad,
        "town/server/places.toml",
        "heading = 320.5",
        "heading = 320.5\nrow = \"arena\"",
    );
    assert!(check(&bad)
        .iter()
        .any(|p| p.to_string().contains("row, holds: a room")));
}

#[test]
fn a_place_names_the_templates_whose_maps_lead_there_and_a_line_may_refuse_a_map() {
    let t = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(t.places_named.is_empty(), "no place names a template");
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/places.toml",
        "heading = 320.5",
        "heading = 320.5\nnamed_by = [0x47000C2A, 0x47000C31]",
    );
    edit(
        &mut files,
        "town/server/talk/470033D0.toml",
        "role = \"near\"",
        "role = \"refuse-map\"",
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let inn = t.places_named.get(&0x4700_0C2A).expect("named");
    assert_eq!((inn.cell, inn.origin), (0x77B8_0003, [1.18, 53.42, 183.82]));
    assert_eq!(t.places_named.get(&0x4700_0C31), Some(inn));
    assert_eq!(t.talk.lines[0].role, Some(Role::RefuseMap));
    // A template two places name is a problem.
    edit(
        &mut files,
        "town/server/places.toml",
        "prov = { from = \"authored\" }",
        "prov = { from = \"authored\" }\n\n[[place]]\nkey = \"cellar\"\ncell = 0x77B80003\nat = [2.0, 50.0, 183.8]\nnamed_by = [0x47000C31]\nprov = { from = \"authored\" }",
    );
    let p = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        p.iter()
            .any(|p| p.to_string().contains("47000C31 is named by another place")),
        "{p:?}"
    );
}

#[test]
fn a_quest_row_may_name_the_one_phase_its_duration_runs_in() {
    let t = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.quests.quests[0].timed_phase, 0, "left out: all of them");
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "duration = 72000",
        "duration = 72000\ntimed_phase = 2",
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.quests.quests[0].timed_phase, 2);
    let text = t.quests.to_text();
    let again = yalain_content::QuestTable::from_text(&text).unwrap();
    assert_eq!(again.quests[0].timed_phase, 2, "kept through its text form");
}

#[test]
fn a_quest_row_may_say_it_is_given_once_and_a_line_may_say_it_is_too_soon() {
    let t = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(!t.quests.quests[0].once, "left out: given again");
    assert_eq!(t.talk.lines[0].role, Some(Role::Near));
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "duration = 72000",
        "duration = 72000\nonce = true",
    );
    edit(
        &mut files,
        "town/server/talk/470033D0.toml",
        "role = \"near\"",
        "role = \"too-soon\"",
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(t.quests.quests[0].once);
    assert_eq!(t.talk.lines[0].role, Some(Role::TooSoon));
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
}

#[test]
fn a_quest_row_may_say_whether_a_kills_move_on_it_reaches_fellows() {
    let t = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(!t.quests.quests[0].fellows.shared, "left out: the setup's");
    // A row's word over a setup that shares, with no limit: true keeps the setup's, false stops it.
    let sharing = Fake {
        fellows: yalain_content::quests::Fellows {
            shared: true,
            ..Default::default()
        },
        ..Fake::new()
    };
    let t = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &sharing).unwrap();
    assert_eq!(
        t.quests.quests[0].fellows, sharing.fellows,
        "left out: the setup's"
    );
    for (written, shared) in [("fellows = true", true), ("fellows = false", false)] {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "duration = 72000",
            &format!("duration = 72000\n{written}"),
        );
        let t = compile(&merge(&read(&files).unwrap()).unwrap(), &sharing).unwrap();
        let f = t.quests.quests[0].fellows;
        assert_eq!((f.shared, f.near_level, f.near_by), (shared, false, false));
    }
    for (written, shared) in [("fellows = true", true), ("fellows = false", false)] {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "duration = 72000",
            &format!("duration = 72000\n{written}"),
        );
        let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
        let f = t.quests.quests[0].fellows;
        assert_eq!(f.shared, shared);
        assert_eq!(
            (f.near_level, f.near_by),
            (shared, shared),
            "a setup that says nothing"
        );
        assert_eq!(
            yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
            t.quests,
            "it reads back as written"
        );
    }
}

#[test]
fn a_step_can_take_a_held_item_used_on_an_object_require_other_quests_and_send_the_player() {
    let merged = merge(&read(&fixture()).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let s2 = &t.quests.steps[1];
    assert_eq!(s2.trigger, Trigger::UseOn(0x4700_20BB, 0x4700_115B));
    assert_eq!(s2.update, Update::Advance(2));
    assert_eq!(
        s2.requires,
        [(0x4000_0016, Need::Done), (0x4000_0017, Need::Phase(3))]
    );
    assert_eq!(s2.takes, [0x4700_20BB]);
    // Its place: the inn's cell and point, its heading 320.5 degrees as 255ths of a turn.
    let to = s2.to.unwrap();
    assert_eq!((to.cell, to.origin), (0x77B8_0003, [1.18, 53.42, 183.82]));
    assert_eq!(to.heading, 227);
    // New prose with no string of its own is said as literal text.
    assert_eq!(s2.tell, Some(Words::Literal("The way opens.".into())));
    let s3 = &t.quests.steps[2];
    assert_eq!(
        (s3.trigger, s3.update, s3.xp, s3.gives.as_slice()),
        (
            Trigger::Arrive(0x4700_115B),
            Update::Complete,
            40,
            &[0x4700_20B9][..]
        )
    );
    // The quest table reads back as written.
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests
    );
    // A step naming a template the install lacks stops the compile; a place no pack has, the
    // check.
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "on = 0x4700115B",
        "on = 0x47009998",
    );
    let problems = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert_eq!(
        problems[0].to_string(),
        "town/server/quests/40000088.toml:17: trigger: template 47009998 is not in the install"
    );
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "to = \"inn\"",
        "to = \"cellar\"",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        ["town/server/quests/40000088.toml:17: to: no place cellar in pack town"]
    );
}

#[test]
fn a_line_is_a_string_or_new_prose_and_its_token_name_must_be_its_string_s() {
    let merged = merge(&read(&fixture()).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let hello = &t.talk.lines[0];
    assert_eq!(
        (
            hello.who,
            hello.object,
            &hello.words,
            hello.role,
            hello.how,
            hello.when
        ),
        (
            0x4700_33D0,
            None,
            &Words::Ref(0x2824_938C, 0x2500_2AFC),
            Some(Role::Near),
            How::Tell,
            When::Use
        )
    );
    // The second line is one placed person's, new prose said aloud, second in its speech.
    let offer = &t.talk.lines[1];
    assert_eq!(
        offer.object,
        Some(0),
        "the keeper is the content pack's first object"
    );
    assert_eq!(offer.words, Words::Literal("Take this to the gate.".into()));
    assert_eq!(
        (
            offer.how,
            offer.quest,
            offer.update,
            offer.order,
            offer.measured
        ),
        (
            How::Say,
            Some(0x4000_0088),
            Some(TalkUpdate::Bestow),
            1,
            false
        )
    );
    assert_eq!(t.talk.of(0x4700_33D0, Some(0)).count(), 2);
    assert_eq!(t.talk.of(0x4700_33D0, Some(7)).count(), 1);
    assert_eq!(
        yalain_content::TalkTable::from_text(&t.talk.to_text()).unwrap(),
        t.talk
    );
    // A token name that is not the string's; a line with no words, of a person no pack places.
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/talk/470033D0.toml",
        "line_name = \"ID_Hello\"",
        "line_name = \"ID_Goodbye\"",
    );
    edit(
        &mut files,
        "town/server/talk/470033D0.toml",
        "object = \"keeper@77B7\"\nline_text = \"Take this to the gate.\"",
        "object = \"guard@77B7\"",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    let goodbye = auberean_assets::strings::token("ID_Goodbye");
    assert_eq!(
        messages,
        [
            format!("town/server/talk/470033D0.toml:1: line_name: ID_Goodbye is the token {goodbye:#010X}, not the line's 0x2824938C"),
            "town/server/talk/470033D0.toml:10: line: a line is a string reference or line_text".into(),
            "town/server/talk/470033D0.toml:10: object: no object guard@77B7".into(),
        ]
    );
}

#[test]
fn packs_that_set_an_item_alike_agree_and_an_override_may_name_one_item_or_a_landblock() {
    // The same loot row in both packs: no conflict, without a word from the world.
    let mut files = fixture();
    let loot = files["town/server/loot.toml"].clone();
    files.insert("town-fixes/server/loot.toml".into(), loot);
    let world = files["world.toml"].clone();
    let cut = world.find("[[override]]").unwrap();
    files.insert("world.toml".into(), world[..cut].to_string());
    // The fixes pack's camp made the town's again: alike, no conflict.
    let camp = "[[camp]]\nkey = \"beetles\"\nat = [144.8, 144.7, 133.0]\nradius = 5.0\npopulation = 2\nregen = 192.0\nspawns = [{ template = 0x47002224, weight = 2 }]\nprofile = 0x19B\nprofile_name = \"GP_TestBeetleHoard\"\nprov = { from = \"authored\" }\n\n[[remove]]\nitems = [\"object sign@77B7\"]\n";
    files.insert(
        "town-fixes/server/landblocks/77B7.toml".into(),
        camp.to_string(),
    );
    assert_eq!(check(&files), Vec::new(), "rows set alike agree");
    // Moved again, the camp conflicts, and an override naming another item does not settle it.
    files.insert(
        "town-fixes/server/landblocks/77B7.toml".into(),
        camp.replace("population = 2", "population = 4"),
    );
    let with = |files: &Files, items: &str| {
        let mut f = files.clone();
        let w = f["world.toml"].clone();
        f.insert(
            "world.toml".into(),
            format!("{w}[[override]]\npack = \"town-fixes\"\nover = \"town\"\nitems = [{items}]\n"),
        );
        check(&f)
    };
    assert_eq!(with(&files, "\"keeper 0x470033D0\"").len(), 1);
    assert_eq!(with(&files, "\"camp beetles@77b7\""), Vec::new());
    assert_eq!(with(&files, "\"landblock 77B7\""), Vec::new());
    let bad = with(&files, "\"camp beetles\"");
    assert!(
        bad[0].message.contains("is not an item") && bad[0].message.contains("talk <key>"),
        "{bad:?}"
    );
}

#[test]
fn a_removal_names_its_items_in_the_one_form_the_report_does() {
    let mut files = fixture();
    edit(
        &mut files,
        "town-fixes/server/landblocks/77B7.toml",
        "items = [\"object sign@77B7\"]",
        "item = \"object sign@77b7\"",
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    assert!(!merged
        .rows
        .iter()
        .any(|l| matches!(&l.row, Row::Object(o) if o.key == "sign")));
    edit(
        &mut files,
        "town-fixes/server/landblocks/77B7.toml",
        "item = \"object sign@77b7\"",
        "item = \"landblock 77B7\"",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        ["town-fixes/server/landblocks/77B7.toml:10: items: a [[remove]] takes out one item, not a landblock"]
    );
}

#[test]
fn a_doors_scene_is_kept_by_its_place_and_must_be_a_scene_served() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "to = \"inn\"\n",
        "to = \"inn\"\nscene = 0x4000005A\n",
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let problems = compile(&merged, &Fake::new()).unwrap_err();
    let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("scene: no scene 4000005A is served"));
    files.insert(
        "town/server/story.toml".into(),
        "[[scene]]\nid = 0x4000005A\nact = 0x4000000C\nnumber = 28\n\
         name = { table = 0x250018A7, string = 0xD2F7ECB9 }\n\
         keyframes = [{ seconds = 12.0, picture = 0x41004BD7, tracks = 0x01 }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let gate = t
        .content
        .objects
        .iter()
        .find(|o| o.object == Some(0x4077_B700_0000_0001))
        .unwrap();
    assert_eq!(
        t.story.doors.get(&(gate.cell, gate.template)),
        Some(&0x4000_005A)
    );
}

#[test]
fn a_locked_doors_key_id_is_kept_by_its_id_and_only_a_static_is_locked() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "to = \"inn\"\n",
        "to = \"inn\"\nlocked = true\nlock = 0x40000054\n",
    );
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "heading = 165.0\n",
        "heading = 165.0\nlocked = true\n",
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    assert_eq!(
        t.locks.of(0x4077_B700_0000_0001).and_then(|l| l.key),
        Some(0x4000_0054)
    );
    assert_eq!(t.locks.objects.len(), 1, "a person is never locked");
    assert!(t
        .warnings
        .iter()
        .any(|w| w.to_string().contains("locked: only a static object")));
}

#[test]
fn a_locked_static_with_no_id_of_its_own_is_kept_by_its_cell_and_template() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "id = 0x4077B70000000001\n",
        "",
    );
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "to = \"inn\"\n",
        "to = \"inn\"\nlocked = true\nlock = 0x40000090\n",
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let gate = t
        .content
        .objects
        .iter()
        .find(|o| o.object.is_none() && o.template == 0x4700_115B)
        .unwrap();
    assert!(gate.destination.is_some(), "it leads somewhere");
    assert_eq!(
        t.locks
            .of_placed(gate.cell, gate.template)
            .and_then(|l| l.key),
        Some(0x4000_0090)
    );
    assert!(t.locks.objects.is_empty());
    assert!(
        !t.warnings.iter().any(|w| w.to_string().contains("locked:")),
        "{:?}",
        t.warnings
    );
}

#[test]
fn a_weapon_row_names_the_template_of_a_creatures_weapon_and_must_name_one_installed() {
    let mut files = fixture();
    files.insert(
        "town/server/weapons.toml".into(),
        "[[weapon]]\nname = \"ClubTestBrute\"\ntemplate = 0x4700115B\n\
         prov = { from = \"authored\" }\n\n\
         [[weapon]]\nname = \"SwordTestLost\"\ntemplate = 0x47009999\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let problems = compile(&merged, &Fake::new()).unwrap_err();
    let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("template: template 47009999 is not in the install"));
    files.insert(
        "town/server/weapons.toml".into(),
        "[[weapon]]\nname = \"ClubTestBrute\"\ntemplate = 0x4700115B\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    assert_eq!(t.weapons.get("ClubTestBrute"), Some(&0x4700_115B));
    // A name is an identifier of the install, never prose.
    files.insert(
        "town/server/weapons.toml".into(),
        "[[weapon]]\nname = \"a club\"\ntemplate = 0x4700115B\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(read(&files).is_err());
}

#[test]
fn a_tool_row_gives_a_templates_unmade_yield_and_must_name_one_installed() {
    let mut files = fixture();
    files.insert(
        "town/server/crafting.toml".into(),
        "[[tool]]\ntemplate = 0x4700115B\nyield = 6\nprov = { from = \"authored\" }\n\n\
         [[tool]]\ntemplate = 0x47009999\nyield = 2\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let problems = compile(&merged, &Fake::new()).unwrap_err();
    let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("template: template 47009999 is not in the install"));
    files.insert(
        "town/server/crafting.toml".into(),
        "[[tool]]\ntemplate = 0x4700115B\nyield = 6\nprov = { from = \"authored\" }\n".into(),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    assert_eq!(t.crafting.tool_yields.get(&0x4700_115B), Some(&6));
    assert_eq!(t.crafting.tool_yields.len(), 1);
    // A yield is a count.
    files.insert(
        "town/server/crafting.toml".into(),
        "[[tool]]\ntemplate = 0x4700115B\nyield = -1\nprov = { from = \"authored\" }\n".into(),
    );
    assert!(read(&files).is_err());
}

/// An effect rule may give a detaunt a chance, from 0 to 1, of dropping all threat on its caster;
/// any other value is refused.
#[test]
fn an_effect_rule_row_gives_a_detaunt_its_chance_of_dropping_all_threat_and_refuses_a_bad_one() {
    const ROW: &str = "[[effect_rule]]\neffect = 0x700007E3\ndrops_threat = 0.3\nprov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/effects.toml".into(), ROW.into());
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.effect_rules
            .drops_threat
            .iter()
            .map(|(e, c)| (*e, *c))
            .collect::<Vec<_>>(),
        [(0x7000_07E3, 0.3)]
    );
    for no in [
        "drops_threat = 1.2",
        "drops_threat = -0.1",
        "drops_threat = \"often\"",
        "drops_threat = nan",
    ] {
        files.insert(
            "town/server/effects.toml".into(),
            ROW.replacen("drops_threat = 0.3", no, 1),
        );
        assert!(read(&files).is_err(), "{no:?}");
    }
}

#[test]
fn an_effect_rule_row_gives_a_ward_of_classes_or_effects_at_a_chance() {
    let mut files = fixture();
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F000E94\nward = { classes = [93, 94, 95], chance = 1.0 }\nprov = { from = \"authored\" }\n\n\
         [[effect_rule]]\neffect = 0x6F000E95\nward = { effects = [0x700006C6], chance = 0.15 }\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let wards = &t.effect_rules.wards;
    assert_eq!(wards.len(), 2);
    assert_eq!(wards[&0x6F00_0E94].classes, [93, 94, 95]);
    assert!(wards[&0x6F00_0E94].effects.is_empty());
    assert_eq!(wards[&0x6F00_0E94].chance, 1.0);
    assert_eq!(wards[&0x6F00_0E95].effects, [0x7000_06C6]);
    assert_eq!(wards[&0x6F00_0E95].chance, 0.15);
    // A ward keeps off something, by a chance above nothing and at most certain, and names
    // nothing else.
    for ward in [
        "{ classes = [], chance = 1.0 }",
        "{ chance = 1.0 }",
        "{ classes = [93], chance = 0.0 }",
        "{ classes = [93], chance = 1.5 }",
        "{ classes = [93] }",
        "{ classes = [93], chance = 1.0, fellows = true }",
        "{ classes = [-1], chance = 1.0 }",
    ] {
        files.insert(
            "town/server/effects.toml".into(),
            format!(
                "[[effect_rule]]\neffect = 0x6F000E94\nward = {ward}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        assert!(read(&files).is_err(), "{ward}");
    }
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F000E94\nprov = { from = \"authored\" }\n".into(),
    );
    assert!(read(&files).is_err(), "a rule says what it does");
    // One rule an effect.
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F000E94\nward = { classes = [93], chance = 1.0 }\nprov = { from = \"authored\" }\n\n\
         [[effect_rule]]\neffect = 0x6F000E94\nward = { classes = [94], chance = 1.0 }\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(merge(&read(&files).unwrap()).is_err());
}

#[test]
fn an_effect_rule_places_a_template_by_an_effects_state_or_by_a_name_with_no_state() {
    use yalain_content::effect_rules::Placing;
    let mut files = fixture();
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F000E94\nplaces = 0x47002224\nprov = { from = \"authored\" }\n\n\
         [[effect_rule]]\neffect = \"Eff_PlaceTorchFestival\"\nplaces = 0x47002224\noffset = [0.5, 2.0]\n\
         lasts = 600\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    assert_eq!(
        t.effect_rules.places.get(&0x6F00_0E94),
        Some(&Placing {
            template: 0x4700_2224,
            offset: [0.0, 0.0],
            lasts: None,
            name: None,
        })
    );
    assert_eq!(
        t.effect_rules.places_named.get("Eff_PlaceTorchFestival"),
        Some(&Placing {
            template: 0x4700_2224,
            offset: [0.5, 2.0],
            lasts: Some(600),
            name: None,
        })
    );
    // The item a named rule sets is named by the name.
    assert!(merged
        .rows
        .iter()
        .filter_map(yalain_world_db::merge::item)
        .any(|i| i.to_string() == "effect_rule Eff_PlaceTorchFestival"));
    // What it places must be the install's.
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = \"Eff_PlaceTorchFestival\"\nplaces = 0x47009999\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let problems = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new())
        .err()
        .unwrap_or_default();
    assert!(
        problems.iter().any(|p| p.message.contains("places")),
        "{problems:?}"
    );
    // A rule by name only places; an offset and a time go only with what it places.
    for bad in [
        "effect = \"Eff_PlaceTorchFestival\"\nward = { classes = [93], chance = 1.0 }",
        "effect = \"Eff_PlaceTorchFestival\"\nplaces = 0x47002224\nward = { classes = [93], chance = 1.0 }",
        "effect = 0x6F000E94\noffset = [0.0, 1.0]\nskill = 925",
        "effect = 0x6F000E94\nplaces = 0x47002224\noffset = [1.0]",
        "effect = 0x6F000E94\nplaces = 0x47002224\nlasts = 0",
        "effect = \"not a name\"\nplaces = 0x47002224",
    ] {
        files.insert(
            "town/server/effects.toml".into(),
            format!("[[effect_rule]]\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&files).is_err(), "{bad}");
    }
}

/// A mine row's fields, as the iron mine of 2017 writes them, with the template it may name.
fn mine_row(skill: &str, node: u32, tool: u32) -> String {
    format!(
        "[[mine]]\nskill = {skill}\nbehavior = 0x4100014D\ntools = [{tool:#010X}]\n\
         answer = {{ table = 0x25000CEC, string = 0x79C276DB }}\n\
         rich_answer = {{ table = 0x25000CEC, string = 0x53EE7371 }}\n\
         delving = {{ effect = \"Eff_SummonMine_Iron_Delving\", node = {node:#010X} }}\n\
         lodestones = [{{ from = 0, template = 0x4700115B }}, {{ from = 30, template = 0x47002224 }}]\n\
         find_chance = 0.05\nfinds = [{{ template = 0x47000001, share = 0.25 }}]\n\
         prov = {{ from = \"authored\" }}\n"
    )
}

#[test]
fn a_mine_row_compiles_to_its_skills_mine_and_must_name_installed_templates_and_a_node() {
    let mut files = fixture();
    files.insert(
        "town/server/mines.toml".into(),
        mine_row("0x6F00069C", NODE, 0x4700_115B),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let m = &t.gathering.mines[&0x6F00_069C];
    assert_eq!(m.behavior, 0x4100_014D);
    assert_eq!(m.tools, [0x4700_115B]);
    assert_eq!(m.answer, (0x79C2_76DB, 0x2500_0CEC));
    assert_eq!(m.rich_answer, (0x53EE_7371, 0x2500_0CEC));
    assert_eq!(
        m.delving,
        Some(("Eff_SummonMine_Iron_Delving".to_string(), NODE))
    );
    assert_eq!(m.lodestone(29), Some(0x4700_115B));
    assert_eq!(m.lodestone(30), Some(0x4700_2224));
    assert!((m.find_chance - 0.05).abs() < 1e-6);
    assert_eq!(m.finds, [(0x4700_0001, 0.25)]);
    assert_eq!(
        t.gathering.delving_node("Eff_SummonMine_Iron_Delving"),
        Some(NODE)
    );
    assert!(t.gathering.map_regions.is_empty());
    // A tool the install lacks, and a delving node that gives nothing when mined.
    for (node, tool, said) in [
        (
            NODE,
            0x4700_9999,
            "tools: template 47009999 is not in the install",
        ),
        (
            0x4700_115B,
            0x4700_115B,
            "delving: template 4700115B gives no material when mined",
        ),
    ] {
        files.insert(
            "town/server/mines.toml".into(),
            mine_row("0x6F00069C", node, tool),
        );
        let merged = merge(&read(&files).unwrap()).unwrap();
        let problems = compile(&merged, &Fake::new()).unwrap_err();
        let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
        assert_eq!(messages.len(), 1, "{messages:?}");
        assert!(messages[0].contains(said), "{messages:?}");
    }
    // Lodestones by levels rising from 0, finds by shares above 0 and at most 1 in all, a find
    // chance from 0 to 1, a delving stone's effect and node.
    let good = mine_row("0x6F00069C", NODE, 0x4700_115B);
    for (from, to) in [
        (
            "{ from = 0, template = 0x4700115B }, { from = 30",
            "{ from = 1, template = 0x4700115B }, { from = 30",
        ),
        (
            "{ from = 30, template = 0x47002224 }",
            "{ from = 0, template = 0x47002224 }",
        ),
        ("share = 0.25", "share = 0.0"),
        ("share = 0.25", "share = 1.5"),
        ("find_chance = 0.05", "find_chance = 1.5"),
        (", node = 0x47000C8A", ""),
        ("answer = {", "answers = {"),
    ] {
        assert!(good.contains(from), "{from}");
        files.insert("town/server/mines.toml".into(), good.replacen(from, to, 1));
        assert!(read(&files).is_err(), "{to}");
    }
    // One row a skill.
    files.insert(
        "town/server/mines.toml".into(),
        format!("{good}\n{}", good.replacen("0x4100014D", "0x41000149", 1)),
    );
    assert!(merge(&read(&files).unwrap()).is_err());
}

#[test]
fn a_map_region_row_compiles_to_its_nodes_by_effect_and_each_must_give_a_material() {
    let mut files = fixture();
    let row = |node: u32| {
        format!(
            "[[map_region]]\nregion = \"linvak\"\nnodes = [{{ effect = \"Eff_SummonMine_Crystal_Linvak\", node = {node:#010X} }}]\nprov = {{ from = \"authored\" }}\n"
        )
    };
    files.insert("town/server/maps.toml".into(), row(NODE));
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    assert_eq!(
        t.gathering.map_node("Eff_SummonMine_Crystal_Linvak"),
        Some(NODE)
    );
    assert_eq!(t.gathering.map_regions["linvak"].nodes.len(), 1);
    assert!(t.gathering.mines.is_empty());
    files.insert("town/server/maps.toml".into(), row(0x4700_115B));
    let merged = merge(&read(&files).unwrap()).unwrap();
    let problems = compile(&merged, &Fake::new()).unwrap_err();
    assert!(problems.iter().any(|p| p
        .to_string()
        .contains("nodes: template 4700115B gives no material when mined")));
    for bad in [
        "[[map_region]]\nregion = \"linvak\"\nnodes = []\nprov = { from = \"authored\" }\n",
        "[[map_region]]\nregion = \"Linvak\"\nnodes = [{ effect = \"Eff_SummonMine_Crystal_Linvak\", node = 0x47000C8A }]\nprov = { from = \"authored\" }\n",
        "[[map_region]]\nregion = \"linvak\"\nnodes = [{ effect = \"an effect\", node = 0x47000C8A }]\nprov = { from = \"authored\" }\n",
    ] {
        files.insert("town/server/maps.toml".into(), bad.into());
        assert!(read(&files).is_err(), "{bad}");
    }
}

#[test]
fn a_pet_row_compiles_to_a_kind_and_must_name_an_installed_template() {
    let mut files = fixture();
    files.insert(
        "town/server/pets.toml".into(),
        "[[pet]]\neffect = 0x7000092A\ntemplate = 0x4700115B\nflags = 1096\ncount = 4\nstays = true\n\
         health = [{ level = 10, health = 200 }, { level = 20, health = 400 }]\n\
         per_level_squared = 0.03\nlands = 0.5\nswing = 2\narea = 10.0\nno_corpse = true\n\
         ends_on_strike = true\nvigor_per_level = 80\nvigor_per_second = 7.5\n\
         tends = { whom = \"owners-pets\", effect = 0x70000772, every = 30.0, below = 0.75 }\n\
         hire = { class = 0x100000, seconds = 3600.0, level = 20.0 }\n\
         item_effects = [\"Eff_Test_Item_Summon\"]\n\
         prov = { from = \"authored\" }\n\n\
         [[pet_limit]]\nskill = 662\nlimits = [{ most = 2, classes = 0x800 }, { most = 1, classes = 0x4000 }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let k = t.pet_kinds.get(&0x7000_092A).expect("a kind");
    assert_eq!(k.template, 0x4700_115B);
    assert_eq!((k.flags, k.made, k.stays), (1096, 4, true));
    assert!(k.ends_on_strike);
    assert_eq!(
        (k.vigor_per_level, k.vigor_per_second),
        (Some(80), Some(7.5))
    );
    assert_eq!(k.health, vec![(10, 200), (20, 400)]);
    assert_eq!(
        (k.per_level_squared, k.lands, k.hits, k.area),
        (0.03, 0.5, 2, 10.0)
    );
    assert_eq!(k.variance, 0.35, "the server's own, left out");
    assert_eq!(k.corpse_after, None);
    assert!(k.tends.is_some() && k.hire.is_some());
    assert_eq!(k.item_effects, vec!["Eff_Test_Item_Summon".to_string()]);
    assert_eq!(t.pet_limits.get(&662), Some(&vec![(2, 0x800), (1, 0x4000)]));
    // A template the install lacks, and rows that read wrong.
    files.insert(
        "town/server/pets.toml".into(),
        "[[pet]]\neffect = 1\ntemplate = 0x47009999\nprov = { from = \"authored\" }\n".into(),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let problems = compile(&merged, &Fake::new()).unwrap_err();
    assert!(problems[0].to_string().contains("47009999"), "{problems:?}");
    for bad in [
        "[[pet]]\neffect = 1\ntemplate = 0x4700115B\ncount = 0\nprov = { from = \"authored\" }\n",
        "[[pet]]\neffect = 1\ntemplate = 0x4700115B\nlands = 2.0\nprov = { from = \"authored\" }\n",
        "[[pet]]\neffect = 1\ntemplate = 0x4700115B\nhealth = [{ level = 9, health = 1 }, { level = 2, health = 1 }]\nprov = { from = \"authored\" }\n",
        "[[pet_limit]]\nskill = 1\nlimits = []\nprov = { from = \"authored\" }\n",
    ] {
        files.insert("town/server/pets.toml".into(), bad.into());
        assert!(read(&files).is_err(), "{bad}");
    }
}

/// A pet row may list the attacks its kind uses, each by its weight; each must be one its template
/// names, once, with a weight of at least 1.
/// Behaviour: server.pets.a-kind-weighs-its-attacks
#[test]
fn a_pet_rows_attacks_are_skills_its_template_names_each_weighed() {
    let pet = |attacks: &str| {
        format!(
            "[[pet]]\neffect = 0x70000805\ntemplate = 0x47000846\nflags = 1096\n\
             attacks = {attacks}\nprov = {{ from = \"authored\" }}\n"
        )
    };
    let mut files = fixture();
    files.insert(
        "town/server/pets.toml".into(),
        pet("[{ skill = 840, weight = 3 }, { skill = 838, weight = 2 }]"),
    );
    assert_eq!(check(&files), Vec::new());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let k = t.pet_kinds.get(&0x7000_0805).expect("a kind");
    assert_eq!(k.attacks, vec![(840, 3), (838, 2)]);
    files.insert(
        "town/server/pets.toml".into(),
        pet("[{ skill = 840, weight = 3 }, { skill = 839, weight = 2 }]"),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let problems = compile(&merged, &Fake::new()).unwrap_err();
    assert!(
        problems[0]
            .to_string()
            .contains("attacks: template 47000846 names no skill 839"),
        "{problems:?}"
    );
    for bad in [
        "[{ skill = 840, weight = 0 }]",
        "[{ skill = 840, weight = 1 }, { skill = 840, weight = 2 }]",
        "[{ skill = 840 }]",
        "[840, 838]",
    ] {
        files.insert("town/server/pets.toml".into(), pet(bad));
        assert!(read(&files).is_err(), "{bad}");
    }
}

/// A pet row may name the attack its kind uses as it is killed: one its template names, else the
/// compile refuses the row.
/// Behaviour: server.pets.attacks-as-it-is-killed
#[test]
fn a_pet_rows_death_attack_is_a_skill_its_template_names() {
    let pet = |extra: &str| {
        format!(
            "[[pet]]\neffect = 0x70000805\ntemplate = 0x47000846\nflags = 1096\n\
             attacks = [{{ skill = 840, weight = 1 }}]\n{extra}prov = {{ from = \"authored\" }}\n"
        )
    };
    let mut files = fixture();
    files.insert("town/server/pets.toml".into(), pet("death_attack = 838\n"));
    assert_eq!(check(&files), Vec::new());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let k = t.pet_kinds.get(&0x7000_0805).expect("a kind");
    assert_eq!(
        (k.death_attack, k.attacks.clone()),
        (Some(838), vec![(840, 1)])
    );
    files.insert("town/server/pets.toml".into(), pet(""));
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    assert_eq!(
        t.pet_kinds.get(&0x7000_0805).expect("a kind").death_attack,
        None
    );
    files.insert("town/server/pets.toml".into(), pet("death_attack = 839\n"));
    let merged = merge(&read(&files).unwrap()).unwrap();
    let problems = compile(&merged, &Fake::new()).unwrap_err();
    assert!(
        problems[0]
            .to_string()
            .contains("death_attack: template 47000846 names no skill 839"),
        "{problems:?}"
    );
    files.insert(
        "town/server/pets.toml".into(),
        pet("death_attack = \"838\"\n"),
    );
    assert!(read(&files).is_err());
}

#[test]
fn an_area_row_sets_the_conflict_its_landblock_allows_and_peace_is_the_default() {
    use yalain_content::Conflict;
    let mut files = fixture();
    files.insert(
        "town/server/areas.toml".into(),
        "[[area]]\nlandblock = 0x77B8\nconflict = \"controlled\"\nprov = { from = \"authored\" }\n\n\
         [[area]]\nlandblock = 0x77B7\nconflict = \"free-for-all\"\nprov = { from = \"authored\" }\n\n\
         [[area]]\nlandblock = 0x77B6\nconflict = \"peace\"\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    assert_eq!(
        t.content
            .conflict
            .iter()
            .map(|(k, v)| (*k, *v))
            .collect::<Vec<_>>(),
        [
            (0x77B7, Conflict::FreeForAll),
            (0x77B8, Conflict::Controlled)
        ],
        "a peace area is no entry"
    );
    // A later pack that overrides an earlier one names a landblock's area otherwise.
    files.insert(
        "town-fixes/server/areas.toml".into(),
        "[[area]]\nlandblock = 0x77B8\nconflict = \"kingdom-vs-kingdom\"\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    assert!(
        merged
            .overridden
            .iter()
            .any(|o| o.starts_with("area 77B8:")),
        "{:?}",
        merged.overridden
    );
    let t = compile(&merged, &Fake::new()).unwrap();
    assert_eq!(
        t.content.conflict.get(&0x77B8),
        Some(&Conflict::KingdomVsKingdom)
    );
    // Its words and its landblock are the format's.
    for bad in [
        "[[area]]\nlandblock = 0x77B8\nconflict = \"war\"\nprov = { from = \"authored\" }\n",
        "[[area]]\nlandblock = 0x77B80001\nconflict = \"peace\"\nprov = { from = \"authored\" }\n",
        "[[area]]\nlandblock = 0x77B8\nprov = { from = \"authored\" }\n",
    ] {
        files.insert("town-fixes/server/areas.toml".into(), bad.into());
        assert!(read(&files).is_err(), "{bad}");
    }
}

#[test]
fn a_camp_sets_how_its_creatures_move_and_names_a_route_they_walk() {
    use yalain_content::movement::{Gait, Shape};
    let mut files = fixture();
    edit(
        &mut files,
        "town-fixes/server/landblocks/77B7.toml",
        "prov = { from = \"authored\", note = \"moved up the hill\" }\n",
        "movement = \"free-range\"\nwanders = false\nperception = 12.0\nroute = \"rounds\"\n\
         route_start = 2\nroute_direction = \"backward\"\n\
         prov = { from = \"authored\", note = \"moved up the hill\" }\n",
    );
    let route = "[[route]]\nkey = \"rounds\"\nshape = \"loop\"\ngait = \"run\"\nrest = 20.0\n\
                 forward = 0xDF\n\
                 waypoints = [{ cell = 0x77B70031, at = [60.0, 0.0, 140.0] }, \
                 { cell = 0x77B70035, at = [60.0, 80.0, 140.0], rest = 5.0 }, \
                 { cell = 0x77B70065, at = [140.0, 80.0, 140.0] }]\n\
                 prov = { from = \"authored\" }\n";
    files.insert("town-fixes/server/routes.toml".into(), route.into());
    assert_eq!(check(&files), Vec::new());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let camp = t.spawns.camps.iter().find(|c| c.id == "beetles").unwrap();
    let m = &camp.moves;
    assert_eq!(
        m.settings.kind,
        Some(yalain_content::MovementType::FreeRange)
    );
    assert_eq!(m.settings.wanders, Some(false));
    assert_eq!(m.settings.perception, Some(12.0));
    assert_eq!(
        m.settings.wander_range, None,
        "what it leaves out is the template's"
    );
    let r = m.route.as_ref().unwrap();
    assert_eq!((r.shape, r.gait), (Shape::Loop, Gait::Run));
    assert_eq!(
        r.forward,
        Some(0xDF),
        "the forward byte it is shown walked with"
    );
    let rests: Vec<f64> = r.waypoints.iter().map(|w| w.rest).collect();
    assert_eq!(
        rests,
        [20.0, 5.0, 20.0],
        "a waypoint's own rest, else the route's"
    );
    assert_eq!((m.start, m.backward), (2, true));
    assert_eq!(
        yalain_content::SpawnTable::from_text(&t.spawns.to_text()).unwrap(),
        t.spawns,
        "the spawn table's text keeps them"
    );

    // A start past the route's last waypoint, a route no pack has, a word that is no movement
    // type, a route without waypoints.
    let mut bad = files.clone();
    edit(
        &mut bad,
        "town-fixes/server/landblocks/77B7.toml",
        "route_start = 2",
        "route_start = 3",
    );
    assert!(check(&bad).iter().any(|p| p
        .to_string()
        .contains("route_start: route rounds has 3 waypoints")));
    let mut bad = files.clone();
    edit(
        &mut bad,
        "town-fixes/server/landblocks/77B7.toml",
        "route = \"rounds\"",
        "route = \"watch\"",
    );
    assert!(check(&bad)
        .iter()
        .any(|p| p.to_string().contains("route: no route watch")));
    let mut bad = files.clone();
    edit(
        &mut bad,
        "town-fixes/server/landblocks/77B7.toml",
        "\"free-range\"",
        "\"roaming\"",
    );
    assert!(read(&bad).is_err());
    // A forward byte backward of standing, past a byte, or not a whole number.
    for byte in ["0x7F", "0x100", "\"fast\"", "223.0"] {
        let mut bad = files.clone();
        edit(
            &mut bad,
            "town-fixes/server/routes.toml",
            "forward = 0xDF",
            &format!("forward = {byte}"),
        );
        assert!(read(&bad).is_err(), "forward = {byte}");
    }
    let mut bad = files;
    edit(
        &mut bad,
        "town-fixes/server/routes.toml",
        "shape = \"loop\"",
        "shape = \"circle\"",
    );
    assert!(read(&bad).is_err());
    bad.insert(
        "town-fixes/server/routes.toml".into(),
        "[[route]]\nkey = \"rounds\"\nwaypoints = []\nprov = { from = \"authored\" }\n".into(),
    );
    assert!(read(&bad).is_err());
}

#[test]
fn a_person_names_a_route_it_walks_and_only_a_person_may() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "heading = 165.0\nprov = { from = \"authored\", by = \"tests\" }",
        "heading = 165.0\nroute = \"town-fixes:rounds\"\nroute_start = 1\n\
         prov = { from = \"authored\", by = \"tests\" }",
    );
    let route = "[[route]]\nkey = \"rounds\"\nrest = 20.0\n\
                 waypoints = [{ cell = 0x77B70036, at = [129.0, 105.0, 250.0] }, \
                 { cell = 0x77B70036, at = [129.0, 115.0, 250.0], rest = 5.0 }]\n\
                 prov = { from = \"authored\" }\n";
    files.insert("town-fixes/server/routes.toml".into(), route.into());
    assert_eq!(check(&files), Vec::new());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let keeper = t
        .content
        .objects
        .iter()
        .find(|o| o.template == 0x4700_33D0)
        .unwrap();
    let walks = keeper.walks.as_ref().expect("its route");
    let r = walks.route.as_ref().unwrap();
    assert_eq!(r.waypoints.len(), 2);
    assert_eq!((walks.start, walks.backward), (1, false));
    assert_eq!(
        yalain_content::ContentPack::from_text(&t.content.to_text()).unwrap(),
        t.content,
        "the content's text keeps it"
    );
    // A start past the route's end, and a static object naming a route.
    let mut bad = files.clone();
    edit(
        &mut bad,
        "town/server/landblocks/77B7.toml",
        "route_start = 1",
        "route_start = 2",
    );
    assert!(check(&bad).iter().any(|p| p
        .to_string()
        .contains("route_start: route rounds has 2 waypoints")));
    let mut bad = files;
    edit(
        &mut bad,
        "town/server/landblocks/77B7.toml",
        "kind = \"npc\"",
        "kind = \"static\"",
    );
    assert!(check(&bad)
        .iter()
        .any(|p| p.to_string().contains("route: only a person walks a route")));
}

#[test]
fn a_clearing_is_a_landblocks_row_with_one_shape_a_pack_can_take_away() {
    let row = |body: &str| {
        format!("[[clearing]]\nkey = \"yard\"\nat = [10.0, 20.0, \"ground\"]\n{body}prov = {{ from = \"authored\" }}\n")
    };
    let with = |file: &str, text: String| {
        let mut files = fixture();
        files.insert(format!("town/server/{file}"), text);
        files
    };
    let at = "landblocks/1234.toml";
    let db = read(&with(at, row("radius = 12.0\n"))).unwrap();
    let merged = merge(&db).unwrap();
    let found: Vec<_> = merged
        .rows
        .iter()
        .filter_map(|l| match &l.row {
            Row::Clearing(c) => Some((c.key.clone(), c.radius, c.size, l.landblock)),
            _ => None,
        })
        .collect();
    assert_eq!(found, [("yard".to_owned(), Some(12.0), None, Some(0x1234))]);
    compile(&merged, &Fake::new()).expect("the server has no use for it");
    let mut taken = with(
        at,
        row("radius = 12.0
"),
    );
    taken.insert(
        "town/server/gone.toml".to_owned(),
        "[[remove]]
item = \"clearing yard@1234\"
"
        .to_owned(),
    );
    let merged = merge(&read(&taken).unwrap()).unwrap();
    assert!(!merged
        .rows
        .iter()
        .any(|l| matches!(l.row, Row::Clearing(_))));
    assert!(read(&with(at, row("size = [4.0, 5.0]\nheading = 30.0\n"))).is_ok());

    for (file, text, says) in [
        (at, row(""), "radius"),
        (at, row("radius = 1.0\nsize = [1.0, 2.0]\n"), "radius"),
        (at, row("radius = 0.0\n"), "radius"),
        (at, row("radius = 241.0\n"), "radius"),
        (at, row("size = [1.0]\n"), "size"),
        ("places.toml", row("radius = 1.0\n"), "landblock"),
        (at, row("radius = 1.0\n").replace("[10.0,", "[160.0,"), "at"),
    ] {
        let problems = read(&with(file, text.clone())).expect_err(&text);
        assert!(
            problems.iter().any(|p| p.to_string().contains(says)),
            "{text}: {problems:?}"
        );
    }
    let two = format!("{}{}", row("radius = 1.0\n"), row("radius = 2.0\n"));
    let files = with(at, two);
    assert!(
        !yalain_world_db::check::check(&files).is_empty(),
        "one key to a block"
    );
}

#[test]
fn an_objects_name_text_is_its_name_unless_it_has_a_recorded_one() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "heading = 165.0",
        "heading = 165.0\nname_text = \"Old Tom\"",
    );
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "to = \"inn\"\nprov = { from = \"authored\" }",
        "to = \"inn\"\nname_text = \"Ignored\"\nprov = { from = \"authored\" }",
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    assert_eq!(
        yalain_content::ContentPack::from_text(&t.content.to_text()).unwrap(),
        t.content,
        "the content's text keeps it"
    );
    let named = |template: u32| {
        t.content
            .objects
            .iter()
            .find(|o| o.template == template)
            .unwrap()
            .description
            .name_text
            .clone()
    };
    assert_eq!(named(0x4700_33D0).as_deref(), Some("Old Tom"));
    assert_eq!(named(0x4700_115B), None, "its recorded name stands");
}

#[test]
fn an_objects_own_scale_is_served_in_place_of_its_templates() {
    let scale_with = |row: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/landblocks/77B7.toml",
            "to = \"inn\"\nprov = { from = \"authored\" }",
            &format!("to = \"inn\"\n{row}prov = {{ from = \"authored\" }}"),
        );
        let merged = merge(&read(&files).unwrap()).unwrap();
        let t = compile(&merged, &Fake::new()).unwrap();
        assert_eq!(
            yalain_content::ContentPack::from_text(&t.content.to_text()).unwrap(),
            t.content,
            "the content's text keeps it"
        );
        let scale = t
            .content
            .objects
            .iter()
            .find(|o| o.object == Some(0x4077_B700_0000_0001))
            .unwrap()
            .description
            .scale;
        let warned = t.warnings.iter().any(|w| w.message.starts_with("scale"));
        (scale, warned)
    };
    let (own, warned) = scale_with("");
    assert!(!warned);
    assert_ne!(own, Some(2.5));
    assert_eq!(scale_with("scale = 2.5\n"), (Some(2.5), false));
    assert_eq!(scale_with("scale = 0.0\n"), (own, true), "left as it was");
}

/// A placed object's kingdom and heroes alone read and compile, the content's text keeps them, and a
/// quest gate can ask for a quest had in any way; a person can hold none of them, and a kingdom is
/// one of the three.
/// Behaviour: server.places.portal-requirement-rows
#[test]
fn a_static_objects_kingdom_heroes_and_had_quest_are_read_and_compiled() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "to = \"inn\"\nprov = { from = \"authored\" }",
        "to = \"inn\"\nhero = true\nkingdom = 2\nrequires = { quest = 0x40000088, had = true }\nprov = { from = \"authored\" }",
    );
    assert_eq!(check(&files), Vec::new());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    assert_eq!(
        yalain_content::ContentPack::from_text(&t.content.to_text()).unwrap(),
        t.content,
        "the content's text keeps them"
    );
    let o = t
        .content
        .objects
        .iter()
        .find(|o| o.object == Some(0x4077_B700_0000_0001))
        .unwrap();
    assert!(o.facts.hero);
    assert_eq!(o.facts.kingdom, Some(2));
    assert_eq!(
        o.gate,
        Some(yalain_content::QuestGate {
            quest: 0x4000_0088,
            status: yalain_content::QuestGate::HAD,
        })
    );
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "kingdom = 2",
        "kingdom = 3",
    );
    assert!(check(&files)
        .iter()
        .any(|p| p.to_string().contains("kingdom: 1 the Shadow")));
}

/// A person keeps no one out by a kingdom or heroes alone: it is talked to.
/// Behaviour: server.places.portal-requirement-rows-person
#[test]
fn a_person_holds_no_kingdom_or_heroes_alone() {
    let mut files = fixture();
    let person = files
        .iter()
        .find(|(_, v)| v.contains("kind = \"npc\""))
        .map(|(k, _)| k.clone())
        .expect("a person in the fixture");
    let text = files.get_mut(&person).unwrap();
    *text = text.replacen("kind = \"npc\"", "kind = \"npc\"\nhero = true", 1);
    assert!(check(&files)
        .iter()
        .any(|p| p.to_string().contains("hero, kingdom: a person")));
}

/// A static object whose template a quest step is triggered by using answers a use as a person
/// does, so a kingdom, heroes alone, a quest gate or a least level on it would keep no one out: the
/// check refuses each.
#[test]
fn a_static_a_step_uses_holds_no_kingdom_heroes_gate_or_least_level() {
    for (field, row) in [
        ("hero", "hero = true"),
        ("kingdom", "kingdom = 2"),
        ("requires", "requires = { quest = 0x40000088, done = true }"),
        ("min_level", "min_level = 6"),
    ] {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/landblocks/77B7.toml",
            "to = \"inn\"\nprov = { from = \"authored\" }",
            &format!("to = \"inn\"\n{row}\nprov = {{ from = \"authored\" }}"),
        );
        files
            .get_mut("town/server/quests/40000088.toml")
            .unwrap()
            .push_str(
                "\n[[step]]\nkey = \"s1-gate\"\nquest = 0x40000088\nneeds = 0\n\
                 trigger = { use = 0x4700115B }\nupdate = \"bestow\"\nprov = { from = \"authored\" }\n",
            );
        let problems = check(&files);
        assert!(
            problems.iter().any(|p| {
                let p = p.to_string();
                p.contains("77B7.toml")
                    && p.contains(&format!("{field}: a person is talked to"))
                    && p.contains("0x4700115B")
            }),
            "{field}: {problems:?}"
        );
    }
}

/// A static object no step uses keeps its kingdom, heroes alone, quest gate and least level, even
/// when a step uses another object on it or arrives through it.
#[test]
fn a_static_no_step_uses_keeps_its_kingdom_heroes_gate_and_least_level() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "to = \"inn\"\nprov = { from = \"authored\" }",
        "to = \"inn\"\nhero = true\nkingdom = 2\nrequires = { quest = 0x40000088, done = true }\n\
         min_level = 6\nprov = { from = \"authored\" }",
    );
    let quest = &files["town/server/quests/40000088.toml"];
    assert!(quest.contains("on = 0x4700115B") && quest.contains("arrive = 0x4700115B"));
    assert_eq!(check(&files), Vec::new());
}

/// A placed object's least level reads and compiles over its template's, and the content's text
/// keeps it; left out, the object has its template's.
/// Behaviour: server.places.portal-least-level-row
#[test]
fn a_static_objects_least_level_is_read_and_compiled() {
    let mut files = fixture();
    let level = |files: &Files| {
        let merged = merge(&read(files).unwrap()).unwrap();
        let t = compile(&merged, &Fake::new()).unwrap();
        assert_eq!(
            yalain_content::ContentPack::from_text(&t.content.to_text()).unwrap(),
            t.content,
            "the content's text keeps it"
        );
        t.content
            .objects
            .iter()
            .find(|o| o.object == Some(0x4077_B700_0000_0001))
            .unwrap()
            .facts
            .min_level
    };
    assert_eq!(level(&files), None);
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "to = \"inn\"\nprov = { from = \"authored\" }",
        "to = \"inn\"\nmin_level = 6\nprov = { from = \"authored\" }",
    );
    assert_eq!(check(&files), Vec::new());
    assert_eq!(level(&files), Some(6));
}

#[test]
fn a_static_objects_quest_gate_is_read_checked_and_compiled() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "to = \"inn\"\nprov = { from = \"authored\" }",
        "to = \"inn\"\nrequires = { quest = 0x40000088, phase = 2 }\nprov = { from = \"authored\" }",
    );
    assert_eq!(check(&files), Vec::new());
    let gate = |files: &Files| {
        let merged = merge(&read(files).unwrap()).unwrap();
        let t = compile(&merged, &Fake::new()).unwrap();
        assert_eq!(
            yalain_content::ContentPack::from_text(&t.content.to_text()).unwrap(),
            t.content,
            "the content's text keeps it"
        );
        let g = t
            .content
            .objects
            .iter()
            .find(|o| o.object == Some(0x4077_B700_0000_0001))
            .unwrap()
            .gate;
        (g, t.warnings)
    };
    let (g, warnings) = gate(&files);
    assert_eq!(
        g,
        Some(yalain_content::QuestGate {
            quest: 0x4000_0088,
            status: 0x1000_0002
        }),
        "under way at the second phase"
    );
    assert!(!warnings.iter().any(|w| w.message.starts_with("requires")));
    let mut any = files.clone();
    edit(
        &mut any,
        "town/server/landblocks/77B7.toml",
        "phase = 2",
        "underway = true",
    );
    assert_eq!(
        gate(&any).0.map(|g| g.status),
        Some(0x1000_0000),
        "under way"
    );
    let mut done = files.clone();
    edit(
        &mut done,
        "town/server/landblocks/77B7.toml",
        "quest = 0x40000088, phase = 2",
        "quest = 0x40000099, done = true",
    );
    let (g, warnings) = gate(&done);
    assert_eq!(
        g,
        Some(yalain_content::QuestGate {
            quest: 0x4000_0099,
            status: 0x3000_0000
        }),
        "completed"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.message.contains("requires: quest 40000099 has no row")),
        "a gate on a quest nobody holds is told: {warnings:?}"
    );
    // A phase of 0 or two statuses do not read; a person keeps no gate.
    for wrong in ["phase = 0", "phase = 2, done = true"] {
        let mut bad = files.clone();
        edit(
            &mut bad,
            "town/server/landblocks/77B7.toml",
            "phase = 2",
            wrong,
        );
        assert!(read(&bad).is_err(), "{wrong} reads");
    }
    let mut bad = files;
    edit(
        &mut bad,
        "town/server/landblocks/77B7.toml",
        "heading = 165.0\nprov",
        "heading = 165.0\nrequires = { quest = 0x40000088, done = true }\nprov",
    );
    assert!(check(&bad)
        .iter()
        .any(|p| p.to_string().contains("requires: a person is talked to")));
}

/// A quest's least level is its setup's, unless its row says another.
/// Behaviour: server.quests.least-level-from-the-setup
#[test]
fn a_quests_least_level_is_its_setups_unless_its_row_names_one() {
    let install = Fake {
        min_level: 15,
        ..Fake::new()
    };
    let t = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &install).unwrap();
    assert_eq!(t.quests.quests[0].min_level, 15);
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "duration = 72000",
        "duration = 72000\nmin_level = 3",
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &install).unwrap();
    assert_eq!(t.quests.quests[0].min_level, 3);
}

/// What fails a quest (its player's death, leaving the world, a trip through portal space) is its
/// setup's, each unless its row says; and it survives the tables' text.
/// Behaviour: server.quests.fails-as-its-setup-says
#[test]
fn what_fails_a_quest_is_its_setups_unless_its_row_says() {
    use yalain_content::quests::QuestTable;
    let install = Fake {
        fails: FailsOn {
            death: true,
            logout: true,
            teleport: true,
        },
        ..Fake::new()
    };
    let fails = |install: &Fake, extra: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "duration = 72000",
            &format!(
                "duration = 72000
{extra}"
            ),
        );
        let t = compile(&merge(&read(&files).unwrap()).unwrap(), install).unwrap();
        let back = QuestTable::from_text(&t.quests.to_text()).expect("reads");
        let q = &back.quests[0];
        (q.fails_on_death, q.fails_on_logout, q.fails_on_teleport)
    };
    assert_eq!(
        fails(&install, ""),
        (true, true, true),
        "left out: the setup's"
    );
    assert_eq!(
        fails(&install, "fails_on_teleport = false"),
        (true, true, false),
        "the row's"
    );
    assert_eq!(
        fails(
            &install,
            "fails_on_death = false
fails_on_logout = false"
        ),
        (false, false, true)
    );
    assert_eq!(
        fails(&Fake::new(), ""),
        (false, false, false),
        "a setup that says none"
    );
    assert_eq!(
        fails(&Fake::new(), "fails_on_logout = true"),
        (false, true, false)
    );
}

/// What a quest adds to a quest rating is its setup's, unless its row says, whatever else the row
/// says of its pay; and it survives the tables' text.
/// Behaviour: server.quests.completion-adds-points
#[test]
fn what_a_quest_adds_to_a_rating_is_its_setups_unless_its_row_says() {
    use yalain_content::quests::{CompletionPay, QuestTable};
    let install = Fake {
        setup_pay: CompletionPay {
            points: 400,
            ..CompletionPay::default()
        },
        ..Fake::new()
    };
    let points = |extra: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "duration = 72000",
            &format!("duration = 72000\n{extra}"),
        );
        let t = compile(&merge(&read(&files).unwrap()).unwrap(), &install).unwrap();
        (t.quests.quests[0].pay.points, t.quests)
    };
    assert_eq!(points("xp = 1").0, 400, "left out: the setup's");
    assert_eq!(points("qp = 50").0, 50, "the row's");
    assert_eq!(points("qp = 0").0, 0, "a row may say none");
    assert_eq!(
        points("qp = 50\nxp_share = 0.005").0,
        50,
        "with a share of its own"
    );
    let (_, t) = points("qp = 50");
    let back = QuestTable::from_text(&t.to_text()).expect("reads");
    assert_eq!(back.quests[0].pay.points, 50, "through the text");
}

/// A shard's row may name the quest it completes, as the story's table keeps it.
/// Behaviour: server.story.shard-completes-its-quest
#[test]
fn a_shards_row_names_the_quest_it_completes() {
    let row = |quest: &str| {
        let mut files = fixture();
        files.insert(
            "town/server/story.toml".into(),
            format!(
                "[[shard]]\nobject = 0x4002990000000059\nscene = 0x40000021\n{quest}prov = {{ from = \"authored\", by = \"t\", note = \"t\", confidence = \"low\" }}\n"
            ),
        );
        let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
        (
            t.story.shards.get(&0x4002_9900_0000_0059).copied(),
            t.story.shard_quests.get(&0x4002_9900_0000_0059).copied(),
        )
    };
    assert_eq!(row(""), (Some(0x4000_0021), None));
    assert_eq!(
        row("quest = 0x40000033\n"),
        (Some(0x4000_0021), Some(0x4000_0033))
    );
}

/// What a completion pays is the setup's, unless the row says: a row's amount is paid in place of
/// the setup's share, and a row's share in place of all the setup says, paid whole, up to the row's
/// level.
/// Behaviour: server.quests.completion-pays-a-share
#[test]
fn what_a_quest_pays_is_its_setups_unless_its_row_says() {
    use yalain_content::quests::CompletionPay;
    let setup = CompletionPay {
        share: 0.04,
        least: 7,
        most_at_level: Some((0.03, 40)),
        ..CompletionPay::default()
    };
    let install = Fake {
        setup_xp: 90,
        setup_pay: setup,
        ..Fake::new()
    };
    let pay = |extra: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "duration = 72000",
            &format!("duration = 72000\n{extra}"),
        );
        let t = compile(&merge(&read(&files).unwrap()).unwrap(), &install).unwrap();
        (t.quests.quests[0].xp, t.quests.quests[0].pay)
    };
    assert_eq!(
        pay("xp_share = 0.005\nxp_share_level = 72").1,
        CompletionPay {
            share: 0.005,
            most_at_level: Some((0.005, 72)),
            flat: true,
            ..CompletionPay::default()
        },
        "the row's share"
    );
    let t = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &install).unwrap();
    assert_eq!(
        t.quests.quests[0].pay.share, setup.share,
        "left out: the setup's"
    );
    let (xp, row) = pay("xp = 12");
    assert_eq!((xp, row.share), (12, 0.0), "a row's amount, no share");
    assert!(!row.flat, "weighed as the setup says");
    assert!(
        pay("xp = 12\nxp_whole = true").1.flat,
        "whole where the row says so"
    );
    assert_eq!(
        pay("xp_share = 0.02\nxp_least = 3\nxp_most = 9").1,
        CompletionPay {
            share: 0.02,
            least: 3,
            most: 9,
            flat: true,
            ..CompletionPay::default()
        },
        "the row's share, within its limits"
    );
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "duration = 72000",
        "duration = 72000\nxp_share = 0.005\nxp_share_level = 72",
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &install).unwrap();
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "kept in the text form"
    );
}

#[test]
fn a_step_that_fails_a_quest_must_need_it_under_way() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "needs = 2\ntrigger = { arrive = 0x4700115B }\nupdate = \"complete\"\nxp = 40\ngives = [0x470020B9]\n",
        "needs = 2\ntrigger = { arrive = 0x4700115B }\nupdate = \"fail\"\n",
    );
    assert_eq!(check(&files), Vec::new(), "from a phase, a step may");
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(t.quests.steps.iter().any(|s| s.update == Update::Fail));
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "needs = 0\ntrigger = { use = 0x470033D0 }\ntell = { table = 0x25002881, string = 0x2824FD4C }\nupdate = \"bestow\"",
        "needs = 0\ntrigger = { use = 0x470033D0 }\nupdate = \"fail\"",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.contains("only a quest under way fails")),
        "{messages:?}"
    );
}

/// Behaviour: server.gives.wants-a-count
#[test]
fn a_give_s_step_may_want_a_count_and_no_other_step_may() {
    let mut files = fixture();
    let give = yalain_content::quests::Trigger::Give(0x4700_20B9, 0x4700_33D0);
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "trigger = { give = 0x470020B9, to = 0x470033D0 }\n",
        "trigger = { give = 0x470020B9, to = 0x470033D0 }\nwants = 3\n",
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let wanted = |t: &yalain_content::QuestTable| {
        t.steps.iter().find(|s| s.trigger == give).map(|s| s.wants)
    };
    assert_eq!(wanted(&t.quests), Some(Some(3)));
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "trigger = { give = 0x470020B9, to = 0x470033D0 }\n",
        "trigger = { give = 0x470020B9, to = 0x470033D0 }\nwants = 0\n",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert!(
        messages.iter().any(|m| m.contains("a count of at least 1")),
        "{messages:?}"
    );
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "needs = 0\ntrigger = { use = 0x470033D0 }\n",
        "needs = 0\ntrigger = { use = 0x470033D0 }\nwants = 2\n",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.contains("only a give's step wants a count")),
        "{messages:?}"
    );
}

/// Behaviour: server.quests.a-step-runs-by-its-chance
#[test]
fn a_steps_chance_is_read_compiled_and_kept_above_0_and_at_most_1() {
    let use_ = yalain_content::quests::Trigger::Use(0x4700_33D0);
    let with = |chance: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "needs = 0\ntrigger = { use = 0x470033D0 }\n",
            &format!("needs = 0\ntrigger = {{ use = 0x470033D0 }}\nchance = {chance}\n"),
        );
        files
    };
    let files = with("0.67");
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let chance = t
        .quests
        .steps
        .iter()
        .find(|s| s.trigger == use_)
        .and_then(|s| s.chance);
    assert_eq!(chance, Some(0.67));
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
    let plain = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(
        plain.quests.steps.iter().all(|s| s.chance.is_none()),
        "a step naming none runs every time"
    );
    for bad in ["0.0", "1.5", "-0.2"] {
        let messages: Vec<String> = check(&with(bad)).iter().map(ToString::to_string).collect();
        assert!(
            messages
                .iter()
                .any(|m| m.contains("chance") && m.contains("above 0, at most 1")),
            "{bad}: {messages:?}"
        );
    }
}

/// Behaviour: server.quests.cancel-waits-as-rows-say
#[test]
fn a_quest_row_may_name_its_wait_after_a_cancel() {
    let t = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.quests.quests[0].cancel_wait, None, "left out: the rule's");
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "duration = 72000",
        "duration = 72000\ncancel_wait = 18000",
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.quests.quests[0].cancel_wait, Some(18_000.0));
    let again = yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap();
    assert_eq!(
        again.quests[0].cancel_wait,
        Some(18_000.0),
        "kept through its text form"
    );
    for bad in ["cancel_wait = -1", "cancel_wait = \"long\""] {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "duration = 72000",
            &format!("duration = 72000\n{bad}"),
        );
        assert!(read(&files).is_err(), "{bad}");
    }
}

/// Behaviour: server.gives.hero-transformation
#[test]
fn a_give_s_step_may_transform_its_player_and_no_other_step_may() {
    use yalain_content::quests::Transformation;
    const TRANSFORMS: &str = "transforms = { seconds = 25.59, fx = [0x410004A5, 0x410004B5], behavior = 0x41000120, text = { table = 0x25002BE3, string = 0x2EE20FE4 }, name = 0x9D066C50 }\n";
    let give = yalain_content::quests::Trigger::Give(0x4700_20B9, 0x4700_33D0);
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "trigger = { give = 0x470020B9, to = 0x470033D0 }\n",
        &format!("trigger = {{ give = 0x470020B9, to = 0x470033D0 }}\n{TRANSFORMS}"),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let transforms = |t: &yalain_content::QuestTable| {
        t.steps
            .iter()
            .find(|s| s.trigger == give)
            .and_then(|s| s.transforms.clone())
    };
    assert_eq!(
        transforms(&t.quests),
        Some(Transformation {
            seconds: 25.59,
            fx: vec![0x4100_04A5, 0x4100_04B5],
            behavior: Some(0x4100_0120),
            text: Some((0x2EE2_0FE4, 0x2500_2BE3)),
            name: 0x9D06_6C50,
        })
    );
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
    // Its time alone is enough.
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "trigger = { give = 0x470020B9, to = 0x470033D0 }\n",
        "trigger = { give = 0x470020B9, to = 0x470033D0 }\ntransforms = { seconds = 3 }\n",
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        transforms(&t.quests),
        Some(Transformation {
            seconds: 3.0,
            ..Transformation::default()
        })
    );
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
    // Its time from 0, a name only for a text, and nothing else.
    for bad in [
        "transforms = { fx = [0x410004A5] }",
        "transforms = { seconds = -1 }",
        "transforms = { seconds = 3, name = 0x9D066C50 }",
        "transforms = { seconds = 3, text = { table = 0x25002BE3 } }",
        "transforms = { seconds = 3, glow = 1 }",
        "transforms = 25.59",
    ] {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "trigger = { give = 0x470020B9, to = 0x470033D0 }\n",
            &format!("trigger = {{ give = 0x470020B9, to = 0x470033D0 }}\n{bad}\n"),
        );
        assert!(read(&files).is_err(), "{bad}");
    }
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "needs = 0\ntrigger = { use = 0x470033D0 }\n",
        &format!("needs = 0\ntrigger = {{ use = 0x470033D0 }}\n{TRANSFORMS}"),
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.contains("only a give's step transforms its player")),
        "{messages:?}"
    );
}

/// Behaviour: server.gives.vitae-tap
#[test]
fn an_effect_rule_row_may_take_a_share_of_vitae_with_or_without_a_ward() {
    let mut files = fixture();
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F001C64\nvitae_share = 0.1\nprov = { from = \"authored\" }\n\n\
         [[effect_rule]]\neffect = 0x6F000E94\nward = { classes = [93], chance = 1.0 }\nvitae_share = 0.5\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let rules = &t.effect_rules;
    assert_eq!(rules.vitae_taps.get(&0x6F00_1C64), Some(&0.1));
    assert_eq!(rules.vitae_taps.get(&0x6F00_0E94), Some(&0.5));
    assert_eq!(rules.wards.len(), 1, "the tap alone names no ward");
    assert_eq!(rules.wards[&0x6F00_0E94].classes, [93]);
    // A share above nothing and at most the whole.
    for share in ["0", "0.0", "1.5", "-0.1", "\"a tenth\""] {
        files.insert(
            "town/server/effects.toml".into(),
            format!(
                "[[effect_rule]]\neffect = 0x6F001C64\nvitae_share = {share}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        assert!(read(&files).is_err(), "{share}");
    }
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F001C64\nvitae_share = 1\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(read(&files).is_ok(), "the whole of it");
}

/// Behaviour: server.skills.an-effect-trains-a-skill-for-good
#[test]
fn an_effect_rule_row_may_name_the_skill_an_effect_trains() {
    let mut files = fixture();
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F001A98\nskill = 925\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.effect_rules.skills,
        std::collections::BTreeMap::from([(0x6F00_1A98, 925)])
    );
    for skill in ["0", "-1", "\"recall\"", "1.5"] {
        files.insert(
            "town/server/effects.toml".into(),
            format!(
                "[[effect_rule]]\neffect = 0x6F001A98\nskill = {skill}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        assert!(read(&files).is_err(), "{skill}");
    }
}

/// An `[[effect_rule]]` row may name what an effect gives, a template of the install and a count (1
/// when left out); a template the install lacks is a problem, and a count needs `gives` and is
/// above 0.
/// Behaviour: server.effects.a-rule-names-what-an-effect-gives
#[test]
fn an_effect_rule_row_may_name_the_items_an_effect_gives() {
    use yalain_content::effect_rules::Grant;
    let mut files = fixture();
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F000D90\ngives = 0x4700115B\nprov = { from = \"authored\" }\n\n\
         [[effect_rule]]\neffect = 0x6F000D98\ngives = 0x47002224\ncount = 3\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.effect_rules.grants,
        std::collections::BTreeMap::from([
            (
                0x6F00_0D90,
                Grant {
                    template: 0x4700_115B,
                    count: 1
                }
            ),
            (
                0x6F00_0D98,
                Grant {
                    template: 0x4700_2224,
                    count: 3
                }
            ),
        ])
    );
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F000D90\ngives = 0x47009999\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let problems = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems.iter().any(|p| p
            .to_string()
            .contains("gives: template 47009999 is not in the install")),
        "{problems:?}"
    );
    for bad in [
        "gives = 0x4700115B\ncount = 0",
        "gives = 0x4700115B\ncount = -1",
        "gives = [0x4700115B]",
        "gives = \"hide\"",
        "count = 2",
    ] {
        files.insert(
            "town/server/effects.toml".into(),
            format!(
                "[[effect_rule]]\neffect = 0x6F000D90\n{bad}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        assert!(read(&files).is_err(), "{bad}");
    }
}

/// A step's `requires` may name an act that must be whole: the step is served with it, an act no
/// served scene is of is a problem, and a give names none.
/// Behaviour: server.quests.a-step-waits-for-its-act-whole
#[test]
fn a_steps_requires_may_name_an_act_and_the_act_must_have_scenes() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "update = \"bestow\"\n",
        "update = \"bestow\"\nrequires = [{ act = 0x4000000C }]\n",
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let problems = compile(&merged, &Fake::new()).unwrap_err();
    let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].contains("requires: no scene of act 4000000C is served"),
        "{messages:?}"
    );
    files.insert(
        "town/server/story.toml".into(),
        "[[scene]]\nid = 0x4000005A\nact = 0x4000000C\nnumber = 28\n\
         name = { table = 0x250018A7, string = 0xD2F7ECB9 }\n\
         keyframes = [{ seconds = 12.0, picture = 0x41004BD7, tracks = 0x01 }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.story.step_acts.len(), 1);
    let (step, act) = &t.story.step_acts[0];
    assert_eq!(*act, 0x4000_000C);
    assert_eq!(step.trigger, Trigger::Use(0x4700_33D0));
    assert!(t.quests.steps.contains(step), "the step itself is served");
    assert!(step.requires.is_empty(), "no quest required");
    // An act alone in its table, by its id; a give names none.
    for bad in [
        "requires = [{ act = 0x4000000C, quest = 0x40000016 }]",
        "requires = [{ act = \"Osteth\" }]",
    ] {
        let mut f = files.clone();
        edit(
            &mut f,
            "town/server/quests/40000088.toml",
            "requires = [{ act = 0x4000000C }]",
            bad,
        );
        assert!(read(&f).is_err(), "{bad}");
    }
    let mut f = files.clone();
    f.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\nkey = \"gem\"\nto = 0x470033D0\nitem = 0x470020BB\n\
         requires = [{ act = 0x4000000C }]\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let problems = check(&f);
    assert!(
        problems.iter().any(|p| p.message.contains("requires")),
        "a give's act: {problems:?}"
    );
}

/// A step's or a give's `requires` may name a quest failed, read back as written; failed beside
/// another status, or not true, is not a requirement.
/// Behaviour: server.quests.a-step-requires-a-quest-failed
#[test]
fn a_requires_may_name_a_quest_failed() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "update = \"bestow\"\n",
        "update = \"bestow\"\nrequires = [{ quest = 0x40000016, failed = true }]\n",
    );
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\nkey = \"gem\"\nto = 0x470033D0\nitem = 0x470020BB\n\
         requires = [{ quest = 0x40000016, failed = true }]\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let step = t
        .quests
        .steps
        .iter()
        .find(|s| s.trigger == Trigger::Use(0x4700_33D0))
        .expect("the step");
    assert_eq!(step.requires, [(0x4000_0016, Need::Failed)]);
    let give = t
        .quests
        .gives
        .iter()
        .find(|g| g.to == 0x4700_33D0)
        .expect("the give");
    assert_eq!(give.requires, [(0x4000_0016, Need::Failed)]);
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
    for bad in [
        "requires = [{ quest = 0x40000016, failed = true, done = true }]",
        "requires = [{ quest = 0x40000016, failed = false }]",
        "requires = [{ quest = 0x40000016, failed = 1 }]",
    ] {
        let mut f = files.clone();
        edit(
            &mut f,
            "town/server/quests/40000088.toml",
            "requires = [{ quest = 0x40000016, failed = true }]",
            bad,
        );
        assert!(read(&f).is_err() || !check(&f).is_empty(), "{bad}");
    }
}

/// Behaviour: server.skills.an-effect-grants-a-reset
#[test]
fn an_effect_rule_row_may_name_the_reset_of_skills_an_effect_grants() {
    use yalain_content::effect_rules::Reset;
    let mut files = fixture();
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F001911\nreset = \"skills\"\nprov = { from = \"authored\" }\n\n\
         [[effect_rule]]\neffect = 0x6F001912\nreset = \"hero-skills\"\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.effect_rules.resets,
        std::collections::BTreeMap::from([
            (0x6F00_1911, Reset::Skills),
            (0x6F00_1912, Reset::HeroSkills)
        ])
    );
    for word in ["\"craft-skills\"", "\"Skills\"", "1"] {
        files.insert(
            "town/server/effects.toml".into(),
            format!(
                "[[effect_rule]]\neffect = 0x6F001911\nreset = {word}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        assert!(read(&files).is_err(), "{word}");
    }
}

/// Behaviour: server.effects.immunities-as-rows-say
#[test]
fn an_effect_rule_row_may_name_what_an_immunity_leaves_as_it_ends() {
    let mut files = fixture();
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x70000720\nthen = 0x70000721\nprov = { from = \"authored\" }\n\n\
         [[effect_rule]]\neffect = 0x70000721\nward = { classes = [55, 100], chance = 1.0 }\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let rules = &t.effect_rules;
    assert_eq!(
        rules.immunities,
        std::collections::BTreeMap::from([(0x7000_0720, 0x7000_0721)])
    );
    assert_eq!(rules.wards[&0x7000_0721].classes, [55, 100]);
    assert!(
        !rules.wards.contains_key(&0x7000_0720),
        "the short one is no ward"
    );
    assert!(rules.vitae_taps.is_empty());
    // An immunity leaves another effect, one named by its saved state.
    for then in ["0x70000720", "\"the long one\"", "-1"] {
        files.insert(
            "town/server/effects.toml".into(),
            format!(
                "[[effect_rule]]\neffect = 0x70000720\nthen = {then}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        assert!(read(&files).is_err(), "{then}");
    }
}

/// A placed object whose template's entities name nothing is examined by the name and page its
/// template's qualities record holds; an examination row fills only what neither names, and its
/// name and page are the items' of its template too.
/// Behaviour: server.examination.qualities-names
#[test]
fn a_placed_object_is_examined_by_the_name_and_page_its_qualities_record_holds() {
    let mut files = fixture();
    files.insert(
        "town/server/examinations.toml".into(),
        "[[examination]]\ntemplate = 0x4700115B\nname = { table = 0x25001AAE, string = 0xA8607CEC }\n\
         description = { table = 0x25001AAE, string = 0x6C459364 }\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let text = |token: u32, table: u32| StringInfo {
        token,
        table: DataId(table),
        ..StringInfo::default()
    };
    let mut install = Fake::new();
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &install).unwrap();
    let examined = |t: &yalain_world_db::compile::Tables| {
        t.content
            .objects
            .iter()
            .find(|o| o.object == Some(0x4077_B700_0000_0001))
            .map(|o| (o.facts.name, o.facts.description))
            .unwrap()
    };
    assert_eq!(
        examined(&t),
        (
            Some((0xA860_7CEC, 0x2500_1AAE)),
            Some((0x6C45_9364, 0x2500_1AAE))
        ),
        "the row's, the install naming nothing"
    );
    assert_eq!(
        t.items.names.get(&0x4700_115B),
        Some(&((0xA860_7CEC, 0x2500_1AAE), Some((0x6C45_9364, 0x2500_1AAE)))),
        "the items' of the template too"
    );
    // Its qualities record names it and holds its page: those stand.
    install.qualities.insert(
        yalain_content::qualities_id(0x4700_115B),
        Qualities {
            string_infos: vec![
                (0x10B, text(0xA860_7CEC, 0x2500_19D9)),
                (0x102, text(0x6C45_9364, 0x2500_19D9)),
            ],
            ..Qualities::default()
        },
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &install).unwrap();
    assert_eq!(
        examined(&t),
        (
            Some((0xA860_7CEC, 0x2500_19D9)),
            Some((0x6C45_9364, 0x2500_19D9))
        ),
        "the qualities record's"
    );
    // A page alone in the record: the row names it, the record's page stands.
    install.qualities.insert(
        yalain_content::qualities_id(0x4700_115B),
        Qualities {
            string_infos: vec![(0x102, text(0x6C45_9364, 0x2500_19D9))],
            ..Qualities::default()
        },
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &install).unwrap();
    assert_eq!(
        examined(&t),
        (
            Some((0xA860_7CEC, 0x2500_1AAE)),
            Some((0x6C45_9364, 0x2500_19D9))
        ),
        "the row's name, the record's page"
    );
}

/// An examination row of one placed object gives that object its own page (a portal's, by where it
/// leads) over its template's, and its name where it gives one; the template's other objects keep
/// theirs. A row of an object needs a name or a page and is of a template or an object, not both; an
/// object no pack places is a problem.
/// Behaviour: server.examination.object-text-rows
#[test]
fn an_examination_row_of_one_object_gives_it_its_own_page() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "[[camp]]",
        "[[object]]\nkey = \"leads\"\nkind = \"static\"\nid = 0x4077B70000000009\ntemplate = 0x4700115B\n\
         at = [121.0, 111.0, 250.0]\nprov = { from = \"authored\" }\n\n\
         [[object]]\nkey = \"other\"\nkind = \"static\"\nid = 0x4077B7000000000A\ntemplate = 0x4700115B\n\
         at = [122.0, 111.0, 250.0]\nprov = { from = \"authored\" }\n\n[[camp]]",
    );
    const ROW: &str = "[[examination]]\nobject = \"leads@77B7\"\n\
         description = { table = 0x25001B43, string = 0x27B0565A }\nprov = { from = \"authored\" }\n";
    files.insert("town/server/examinations.toml".into(), ROW.into());
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let page = |id: u64| {
        t.content
            .objects
            .iter()
            .find(|o| o.object == Some(id))
            .map(|o| o.facts.description)
            .unwrap()
    };
    assert_eq!(
        page(0x4077_B700_0000_0009),
        Some((0x27B0_565A, 0x2500_1B43)),
        "its own"
    );
    assert_ne!(
        page(0x4077_B700_0000_000A),
        Some((0x27B0_565A, 0x2500_1B43)),
        "another's"
    );
    for (from, to) in [
        (
            "object = \"leads@77B7\"",
            "object = \"leads@77B7\"\ntemplate = 0x4700115B",
        ),
        (
            "description = { table = 0x25001B43, string = 0x27B0565A }",
            "",
        ),
        ("object = \"leads@77B7\"", "object = 7"),
    ] {
        files.insert(
            "town/server/examinations.toml".into(),
            ROW.replacen(from, to, 1),
        );
        assert!(read(&files).is_err(), "{to:?}");
    }
    files.insert(
        "town/server/examinations.toml".into(),
        ROW.replacen("leads@77B7", "nowhere@77B7", 1),
    );
    assert!(
        compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).is_err(),
        "an object no pack places"
    );
}

/// An examination row gives the placed objects of its template the name and page examining them
/// shows, where the template names none; a template that names itself keeps its own. A row needs a
/// name, a string reference, and takes nothing else.
/// Behaviour: server.examination.template-text-rows
#[test]
fn an_examination_row_names_the_objects_of_a_template_that_names_none() {
    let mut files = fixture();
    files.insert(
        "town/server/examinations.toml".into(),
        "[[examination]]\ntemplate = 0x4700115B\nname = { table = 0x25001AAE, string = 0xA8607CEC }\n\
         description = { table = 0x25001AAE, string = 0x6C459364 }\nprov = { from = \"authored\" }\n\n\
         [[examination]]\ntemplate = 0x47009999\nname = { table = 0x25001AAF, string = 0xA8607CEC }\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "[[camp]]",
        "[[object]]\nkey = \"named\"\nkind = \"static\"\nid = 0x4077B70000000009\ntemplate = 0x47009999\n\
         at = [121.0, 111.0, 250.0]\nprov = { from = \"authored\" }\n\n[[camp]]",
    );
    assert_eq!(check(&files), Vec::new());
    let mut install = Fake::new();
    install.entities.insert(
        0x4700_9999,
        entity(
            CLASS,
            0x0F00,
            vec![
                (LOOK, PropertyValue::DataFile(DataId(0x4700_0001))),
                (NAME, name(0xA860_7CEC, 0x2500_0857)),
            ],
        ),
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &install).unwrap();
    let facts = |id: u64| {
        t.content
            .objects
            .iter()
            .find(|o| o.object == Some(id))
            .map(|o| (o.facts.name, o.facts.description))
            .unwrap()
    };
    assert_eq!(
        facts(0x4077_B700_0000_0001),
        (
            Some((0xA860_7CEC, 0x2500_1AAE)),
            Some((0x6C45_9364, 0x2500_1AAE))
        ),
        "the row's, its template naming none"
    );
    assert_eq!(
        facts(0x4077_B700_0000_0009),
        (Some((0xA860_7CEC, 0x2500_0857)), None),
        "its template's own"
    );
    for row in [
        "template = 0x4700115B",
        "template = 0x4700115B\nname = 0xA8607CEC",
        "template = 0x4700115B\nname = { table = 1, string = 2 }\npage = 3",
    ] {
        files.insert(
            "town/server/examinations.toml".into(),
            format!("[[examination]]\n{row}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&files).is_err(), "{row}");
    }
}

/// The reader's record kinds and their fields name the same kinds, each once, and
/// the reader knows every one: a row of each kind is never refused as no record kind.
#[test]
fn every_record_kind_has_its_fields_and_is_read() {
    use yalain_world_db::rows::{FIELDS, KINDS};
    let mut seen = std::collections::BTreeSet::new();
    assert!(KINDS.iter().all(|k| seen.insert(*k)), "each once");
    let fields: std::collections::BTreeSet<&str> = FIELDS.iter().map(|(k, _)| *k).collect();
    assert_eq!(fields.len(), FIELDS.len(), "fields named once each");
    assert_eq!(fields, seen, "the same kinds");
    for kind in KINDS {
        let mut files = fixture();
        files.insert(
            "town/server/kinds.toml".into(),
            format!("[[{kind}]]\nprov = {{ from = \"authored\" }}\n"),
        );
        if let Err(problems) = read(&files) {
            assert!(
                !format!("{problems:?}").contains("is not a record kind"),
                "{kind}: {problems:?}"
            );
        }
    }
}

/// An effect rule row may pick one of a list of effects by weight, for its player and its
/// fellows, within a reach in whole meters; a pick names at least one effect, each with a whole
/// weight above 0, a reach above 0 only with the fellows, and nothing else.
/// Behaviour: server.effects.pick-rows
#[test]
fn an_effect_rule_row_may_pick_one_of_its_effects_by_weight() {
    let mut files = fixture();
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x70001EC7\npick = { effects = [{ effect = 0x70001EC8, weight = 1 }, \
         { effect = 0x70001EC9, weight = 9 }], fellows = true, reach = 20 }\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.effect_rules.picks.get(&0x7000_1EC7),
        Some(&yalain_content::effect_rules::Pick {
            effects: vec![(0x7000_1EC8, 1), (0x7000_1EC9, 9)],
            fellows: true,
            reach: Some(20),
        })
    );
    for pick in [
        "{ effects = [] }",
        "{ effects = [{ effect = 0x70001EC8, weight = 0 }] }",
        "{ effects = [{ effect = 0x70001EC8 }] }",
        "{ effects = [{ effect = 0x70001EC8, weight = 1, chance = 1 }] }",
        "{ effects = [{ effect = 0x70001EC8, weight = 1 }], fellows = 1 }",
        "{ effects = [{ effect = 0x70001EC8, weight = 1 }], share = 1 }",
        "{ effects = [{ effect = 0x70001EC8, weight = 1 }], fellows = true, reach = 0 }",
        "{ effects = [{ effect = 0x70001EC8, weight = 1 }], fellows = true, reach = 2.5 }",
        "{ effects = [{ effect = 0x70001EC8, weight = 1 }], reach = 20 }",
        "0x70001EC8",
    ] {
        files.insert(
            "town/server/effects.toml".into(),
            format!(
                "[[effect_rule]]\neffect = 0x70001EC7\npick = {pick}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        assert!(read(&files).is_err(), "{pick}");
    }
}

/// Behaviour: server.effects.vitae-restore
#[test]
fn an_effect_rule_row_may_give_vitae_back_to_its_player_and_fellows() {
    let mut files = fixture();
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F000DCC\nvitae_restore = { points = 2.0, fellows = true }\nprov = { from = \"authored\" }\n\n\
         [[effect_rule]]\neffect = 0x6F000DCD\nvitae_restore = { points = 100 }\nprov = { from = \"authored\" }\n\n\
         [[effect_rule]]\neffect = 0x6F000DCE\nvitae_restore = { points = 1, most = 8 }\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let r = &t.effect_rules.vitae_restores;
    assert_eq!(
        r.get(&0x6F00_0DCC),
        Some(&yalain_content::effect_rules::VitaeRestore {
            points: 2.0,
            most: None,
            fellows: true
        })
    );
    assert_eq!(
        r.get(&0x6F00_0DCD),
        Some(&yalain_content::effect_rules::VitaeRestore {
            points: 100.0,
            most: None,
            fellows: false
        }),
        "the whole of it, its player alone"
    );
    assert_eq!(
        r.get(&0x6F00_0DCE),
        Some(&yalain_content::effect_rules::VitaeRestore {
            points: 1.0,
            most: Some(8.0),
            fellows: false
        }),
        "whole points drawn from 1 to 8"
    );
    assert!(t.effect_rules.vitae_taps.is_empty());
    // Points above nothing and at most full, and nothing else.
    for restore in [
        "{ points = 0 }",
        "{ points = 100.5 }",
        "{ points = -2 }",
        "{ fellows = true }",
        "{ points = 2, fellows = 1 }",
        "{ points = 2, share = 0.1 }",
        "{ points = 1.5, most = 8 }",
        "{ points = 3, most = 2 }",
        "{ points = 1, most = 8.5 }",
        "{ points = 1, most = 101 }",
        "2.0",
    ] {
        files.insert(
            "town/server/effects.toml".into(),
            format!(
                "[[effect_rule]]\neffect = 0x6F000DCC\nvitae_restore = {restore}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        assert!(read(&files).is_err(), "{restore}");
    }
}

const GIVE_ROW: &str = r#"[[give]]
key = "bucket"
item = 0x470020B9
to = 0x470033D0
wants = 50
gives = [0x470020B9]
counts = [8]
effects = [0x6F0019F0]
fx = 0x410005EB
requires = [{ quest = 0x40000088, phase = 2 }]
prov = { from = "authored", by = "a test", note = "a test" }
"#;

/// Behaviour: server.gives.row-keeps-and-gives
#[test]
fn a_give_moving_no_quest_compiles_and_reads_back_as_written() {
    let mut files = fixture();
    files.insert("town/server/gives/470033D0.toml".into(), GIVE_ROW.into());
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let g = &t.quests.gives[0];
    assert_eq!(
        (g.to, g.item, g.wants, g.fx),
        (0x4700_33D0, Some(0x4700_20B9), Some(50), Some(0x4100_05EB))
    );
    assert_eq!(
        (g.gives.as_slice(), g.counts.as_slice()),
        (&[0x4700_20B9][..], &[8][..])
    );
    assert_eq!(g.effects, vec![0x6F00_19F0]);
    assert_eq!(
        g.requires,
        vec![(0x4000_0088, yalain_content::quests::Need::Phase(2))]
    );
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
    let plain = GIVE_ROW
        .replace("item = 0x470020B9\n", "")
        .replace("wants = 50\n", "")
        .replace("counts = [8]\n", "")
        .replace("fx = 0x410005EB\n", "");
    let mut files = fixture();
    files.insert("town/server/gives/470033D0.toml".into(), plain);
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!((t.quests.gives[0].item, t.quests.gives[0].fx), (None, None));
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "any item reads back as written"
    );
}

/// A step's or a give's `effects_quiet` is read, compiled and kept through the quest table's text;
/// a world that says nothing keeps every row's effects telling their lines, and a row with no
/// effects to keep quiet is a problem.
/// Behaviour: server.effects.a-quiet-rows-effects-tell-no-line
#[test]
fn a_steps_or_a_gives_quiet_effects_are_read_compiled_and_need_effects() {
    let plain = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(
        plain.quests.steps.iter().all(|s| !s.effects_quiet),
        "a world that says nothing: no step quiet"
    );
    let use_ = yalain_content::quests::Trigger::Use(0x4700_33D0);
    let step = |extra: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "needs = 0\ntrigger = { use = 0x470033D0 }\n",
            &format!("needs = 0\ntrigger = {{ use = 0x470033D0 }}\n{extra}"),
        );
        files
    };
    let files = step("effects = [0x6F0019F0]\neffects_quiet = true\n");
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let quiet = t
        .quests
        .steps
        .iter()
        .find(|s| s.trigger == use_)
        .map(|s| s.effects_quiet);
    assert_eq!(quiet, Some(true));
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );

    let mut files = fixture();
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        GIVE_ROW.replace("fx = ", "effects_quiet = true\nfx = "),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(t.quests.gives[0].effects_quiet);
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
    let mut files = fixture();
    files.insert("town/server/gives/470033D0.toml".into(), GIVE_ROW.into());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(!t.quests.gives[0].effects_quiet, "a give that says nothing");

    let quiet_problem = |files: &Files| {
        check(files)
            .iter()
            .map(ToString::to_string)
            .any(|m| m.contains("effects_quiet") && m.contains("only a row with effects"))
    };
    assert!(quiet_problem(&step("effects_quiet = true\n")), "a step");
    let mut files = fixture();
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        GIVE_ROW.replace("effects = [0x6F0019F0]\n", "effects_quiet = true\n"),
    );
    assert!(quiet_problem(&files), "a give");
    assert!(read(&step("effects = [0x6F0019F0]\neffects_quiet = 1\n")).is_err());
}

/// A step's or a give's `effects_spellcraft` and `effects_lasts` are read, compiled and kept
/// through the quest table's text; a row that names neither puts its effects on at spellcraft 1
/// for their own durations; either on a row with no effects, or either at 0, is a problem.
/// Behaviour: server.gives.effects-at-a-spellcraft-for-a-time
#[test]
fn a_steps_or_a_gives_effects_spellcraft_and_time_are_read_compiled_and_need_effects() {
    use yalain_content::quests::EffectsCast;
    let plain = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(
        plain
            .quests
            .steps
            .iter()
            .all(|s| s.effects_cast == EffectsCast::default()),
        "a world that says nothing: spellcraft 1, the effects' own durations"
    );
    let use_ = yalain_content::quests::Trigger::Use(0x4700_33D0);
    let step = |extra: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "needs = 0\ntrigger = { use = 0x470033D0 }\n",
            &format!("needs = 0\ntrigger = {{ use = 0x470033D0 }}\n{extra}"),
        );
        files
    };
    let files = step("effects = [0x6F0019F0]\neffects_spellcraft = 3\neffects_lasts = 2570400\n");
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let cast = t
        .quests
        .steps
        .iter()
        .find(|s| s.trigger == use_)
        .map(|s| s.effects_cast);
    assert_eq!(
        cast,
        Some(EffectsCast {
            spellcraft: Some(3.0),
            lasts: Some(2_570_400.0)
        })
    );
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );

    let mut files = fixture();
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        GIVE_ROW.replace("fx = ", "effects_lasts = 90.5\nfx = "),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.quests.gives[0].effects_cast,
        EffectsCast {
            spellcraft: None,
            lasts: Some(90.5)
        }
    );
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );

    let cast_problem = |files: &Files| {
        check(files)
            .iter()
            .map(ToString::to_string)
            .any(|m| m.contains("effects_spellcraft") && m.contains("only a row with effects"))
    };
    assert!(cast_problem(&step("effects_spellcraft = 2\n")), "a step");
    let mut files = fixture();
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        GIVE_ROW.replace("effects = [0x6F0019F0]\n", "effects_lasts = 60\n"),
    );
    assert!(cast_problem(&files), "a give");
    assert!(read(&step("effects = [0x6F0019F0]\neffects_spellcraft = 0\n")).is_err());
    assert!(read(&step("effects = [0x6F0019F0]\neffects_lasts = -5\n")).is_err());
}

/// A step's `to_fellows` is read, compiled and kept through the quest table's text; a world that
/// says nothing takes no fellowship along, and a step that takes its player nowhere can't take the
/// fellows.
/// Behaviour: server.quests.a-step-takes-the-fellowship-along
#[test]
fn a_steps_fellowship_trip_is_read_compiled_and_needs_a_place() {
    let plain = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(plain.quests.steps.iter().all(|s| !s.to_fellows));
    let use_ = yalain_content::quests::Trigger::Use(0x4700_33D0);
    let step = |extra: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "needs = 0\ntrigger = { use = 0x470033D0 }\n",
            &format!("needs = 0\ntrigger = {{ use = 0x470033D0 }}\n{extra}"),
        );
        files
    };
    let files = step("to = \"inn\"\nto_fellows = true\n");
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let s = t
        .quests
        .steps
        .iter()
        .find(|s| s.trigger == use_)
        .expect("the step");
    assert!(s.to_fellows && s.to.is_some());
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
    let nowhere = check(&step("to_fellows = true\n"))
        .iter()
        .map(ToString::to_string)
        .any(|m| m.contains("to_fellows") && m.contains("takes its player somewhere"));
    assert!(nowhere, "no place, no fellows taken");
    assert!(read(&step("to = \"inn\"\nto_fellows = 1\n")).is_err());
}

/// A step's `again_after` is read and compiled to the wait of the step of its quest and key; a step
/// naming none waits on nothing, and a wait must be above 0.
/// Behaviour: server.quests.a-step-waits-between-its-runs-for-a-player
#[test]
fn a_steps_wait_between_runs_is_read_compiled_by_its_quest_and_key_and_kept_above_0() {
    let plain = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(plain.content.step_waits.is_empty(), "none named, none kept");
    let step = |extra: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "needs = 0\ntrigger = { use = 0x470033D0 }\n",
            &format!("needs = 0\ntrigger = {{ use = 0x470033D0 }}\n{extra}"),
        );
        files
    };
    let files = step("again_after = 3600\n");
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.content.step_waits.into_iter().collect::<Vec<_>>(),
        [((0x4000_0088, "s1".to_string()), 3600)]
    );
    for bad in ["0", "-5", "1.5", "\"an hour\""] {
        let messages: Vec<String> = check(&step(&format!("again_after = {bad}\n")))
            .iter()
            .map(ToString::to_string)
            .collect();
        assert!(
            messages.iter().any(|m| m.contains("again_after")),
            "{bad}: {messages:?}"
        );
    }
}

/// A step's `pause` is read and compiled to the pause of the step of its quest and key, in
/// milliseconds, and a line's to the line's; each must be above 0 and at most a minute, a step's
/// takes none where it leads somewhere, and a line pauses only as it is said with a quest update.
/// Behaviour: server.quests.a-pause-keeps-its-step-whole
#[test]
fn a_steps_and_a_lines_pause_are_read_compiled_and_kept_within_a_minute() {
    let plain = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(
        plain.content.step_pauses.is_empty(),
        "none named, none kept"
    );
    assert!(plain.talk.lines.iter().all(|l| l.pause_ms == 0));
    let with = |step: &str, line: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "needs = 0\ntrigger = { use = 0x470033D0 }\n",
            &format!("needs = 0\ntrigger = {{ use = 0x470033D0 }}\n{step}"),
        );
        edit(
            &mut files,
            "town/server/talk/470033D0.toml",
            "update = \"bestow\"\n",
            &format!("update = \"bestow\"\n{line}"),
        );
        files
    };
    let files = with("pause = 1.5\n", "pause = 2.0\n");
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.content.step_pauses.into_iter().collect::<Vec<_>>(),
        [((0x4000_0088, "s1".to_string()), 1500)]
    );
    let offer = t.talk.lines.iter().find(|l| l.quest == Some(0x4000_0088));
    assert_eq!(offer.map(|l| l.pause_ms), Some(2000));
    let problems =
        |files: &Files| -> Vec<String> { check(files).iter().map(ToString::to_string).collect() };
    for bad in ["0", "-1.0", "60.5", "\"a beat\""] {
        let m = problems(&with(&format!("pause = {bad}\n"), ""));
        assert!(
            m.iter().any(|m| m.contains("pause")),
            "a step's {bad}: {m:?}"
        );
        let m = problems(&with("", &format!("pause = {bad}\n")));
        assert!(
            m.iter().any(|m| m.contains("pause")),
            "a line's {bad}: {m:?}"
        );
    }
    let m = problems(&with("to = \"inn\"\npause = 1.0\n", ""));
    assert!(
        m.iter()
            .any(|m| m.contains("pause") && m.contains("leads somewhere")),
        "a step that leads somewhere: {m:?}"
    );
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/talk/470033D0.toml",
        "role = \"near\"\n",
        "role = \"near\"\npause = 1.0\n",
    );
    let m = problems(&files);
    assert!(
        m.iter()
            .any(|m| m.contains("pause") && m.contains("quest update")),
        "a line said with no update: {m:?}"
    );
}

/// A line's `after_update` is read and compiled to the line's, above 0 and at most a minute, only
/// on a line said with an update and never with a pause; a step of a kill takes no pause.
/// Behaviour: server.quests.a-pause-keeps-its-step-whole
#[test]
fn a_lines_time_after_its_update_is_read_and_a_kills_step_takes_no_pause() {
    let line = |extra: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/talk/470033D0.toml",
            "update = \"bestow\"\n",
            &format!("update = \"bestow\"\n{extra}"),
        );
        files
    };
    let problems =
        |files: &Files| -> Vec<String> { check(files).iter().map(ToString::to_string).collect() };
    let files = line("after_update = 1.5\n");
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let offer = t.talk.lines.iter().find(|l| l.quest == Some(0x4000_0088));
    assert_eq!(
        offer.map(|l| (l.pause_ms, l.after_update_ms)),
        Some((0, 1500))
    );
    for bad in ["0", "-1.0", "60.5"] {
        let m = problems(&line(&format!("after_update = {bad}\n")));
        assert!(
            m.iter()
                .any(|m| m.contains("after_update") && m.contains("60")),
            "{bad}: {m:?}"
        );
    }
    let m = problems(&line("after_update = 1.5\npause = 1.0\n"));
    assert!(
        m.iter().any(|m| m.contains("takes no pause")),
        "with a pause: {m:?}"
    );
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/talk/470033D0.toml",
        "role = \"near\"\n",
        "role = \"near\"\nafter_update = 1.0\n",
    );
    let m = problems(&files);
    assert!(
        m.iter()
            .any(|m| m.contains("only as it is said with a quest update")),
        "no update: {m:?}"
    );
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "needs = 0\ntrigger = { use = 0x470033D0 }\n",
        "needs = 0\ntrigger = { kill = 0x470020BB }\npause = 1.0\n",
    );
    let m = problems(&files);
    assert!(
        m.iter().any(|m| m.contains("a kill, a hurt or a take")),
        "a kill's: {m:?}"
    );
}

/// A step's `permissions` are read and compiled to what the step of its quest and key grants and
/// revokes; one with neither, a bit in both or another key is a problem.
#[test]
fn a_steps_permissions_compile_by_its_quest_and_key_and_bad_ones_are_problems() {
    use yalain_content::kingdoms::Permits;
    let step = |extra: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/quests/40000088.toml",
            "needs = 0\ntrigger = { use = 0x470033D0 }\n",
            &format!("needs = 0\ntrigger = {{ use = 0x470033D0 }}\n{extra}"),
        );
        files
    };
    let plain = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(plain.kingdoms.permits.is_empty(), "none named, none kept");
    let files = step("permissions = { grant = 0xC0000 }\n");
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.kingdoms.permits.into_iter().collect::<Vec<_>>(),
        [(
            (0x4000_0088, "s1".to_string()),
            Permits {
                grant: 0xC_0000,
                revoke: 0
            }
        )]
    );
    let files = step("permissions = { revoke = 0xC0000 }\n");
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.kingdoms.permits.values().next(),
        Some(&Permits {
            grant: 0,
            revoke: 0xC_0000
        })
    );
    for bad in [
        "{}",
        "{ grant = 0 }",
        "{ grant = 0xC0000, revoke = 0x40000 }",
        "{ grant = -1 }",
        "{ allow = 0xC0000 }",
        "0xC0000",
    ] {
        assert!(
            read(&step(&format!("permissions = {bad}\n"))).is_err(),
            "{bad}"
        );
    }
}

/// Behaviour: server.gives.row-wants-a-count
#[test]
fn a_give_moving_no_quest_is_checked_for_what_it_wants_and_names() {
    let problems = |row: String| -> Vec<String> {
        let mut files = fixture();
        files.insert("town/server/gives/470033D0.toml".into(), row);
        check(&files).iter().map(ToString::to_string).collect()
    };
    let m = problems(GIVE_ROW.replace("wants = 50", "wants = 0"));
    assert!(
        m.iter().any(|x| x.contains("a count of at least 1")),
        "{m:?}"
    );
    let m = problems(GIVE_ROW.replace("item = 0x470020B9\n", ""));
    assert!(
        m.iter()
            .any(|x| x.contains("a count of no item in particular")),
        "{m:?}"
    );
    let m = problems(GIVE_ROW.replace("counts = [8]", "counts = [8, 9]"));
    assert!(
        m.iter().any(|x| x.contains("a count for each item given")),
        "{m:?}"
    );
    let mut files = fixture();
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        GIVE_ROW.replace("to = 0x470033D0", "to = 0x47009998"),
    );
    let compiled = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new());
    assert!(compiled.is_err(), "a template the install lacks");
}

#[test]
fn a_reminder_may_name_a_phase_and_no_other_line_but_an_advance_may() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/talk/470033D0.toml",
        "role = \"near\"",
        "role = \"remind\"\nphase = 2",
    );
    assert_eq!(check(&files), Vec::new());
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/talk/470033D0.toml",
        "role = \"near\"",
        "role = \"too-soon\"\nphase = 2",
    );
    let messages: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert!(
        messages.iter().any(|m| m.contains("names a phase")),
        "{messages:?}"
    );
}

/// A step may wait on a quest being given, and reads back as written.
/// Behaviour: server.quests.step-on-a-quest-given-row
#[test]
fn a_step_on_a_quest_given_compiles_and_reads_back_as_written() {
    let mut files = fixture();
    let quest = files["town/server/quests/40000088.toml"].clone();
    files.insert(
        "town/server/quests/40000088.toml".into(),
        format!(
            "{quest}\n[[step]]\nkey = \"on-given\"\nquest = 0x40000088\nneeds = 2\ntrigger = {{ given = 0x40000089 }}\nupdate = \"complete\"\nprov = {{ from = \"authored\", by = \"a test\", note = \"a test\" }}\n"
        ),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(t
        .quests
        .steps
        .iter()
        .any(|s| s.trigger == yalain_content::quests::Trigger::Given(0x4000_0089)));
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );
}

/// A `[[combination]]` row names a recipe that works out its own product, the templates its
/// slots hold and what they make; it compiles into crafting's rows in their order, its product
/// among what crafting makes, a template the install lacks is a problem, a key is set once, and
/// a row with no templates or a count of 0 is refused.
/// Behaviour: server.craft.combination-rows
#[test]
fn combination_rows_compile_in_order_and_hold_their_templates_to_the_install() {
    use yalain_content::crafts::Combination;
    let row = |body: &str| {
        format!(
            "[[combination]]\n{body}\nprov = {{ from = \"authored\", by = \"a test\", note = \"a test\" }}\n"
        )
    };
    let good = format!(
        "{}\n{}",
        row("key = \"pair\"\nrecipe = 0x6F001ABB\nitems = [0x4700115B, 0x47002224]\nproduct = 0x47002224"),
        row("key = \"twice\"\nrecipe = 0x6F001ABB\nitems = [0x4700115B, 0x4700115B]\nproduct = 0x4700115B\ncount = 2"),
    );
    let mut files = fixture();
    files.insert("town/server/crafting.toml".into(), good.clone());
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.crafts.combinations,
        [
            Combination {
                key: "pair".into(),
                recipe: 0x6F00_1ABB,
                items: vec![0x4700_115B, 0x4700_2224],
                product: 0x4700_2224,
                count: 1,
            },
            Combination {
                key: "twice".into(),
                recipe: 0x6F00_1ABB,
                items: vec![0x4700_115B, 0x4700_115B],
                product: 0x4700_115B,
                count: 2,
            },
        ]
    );
    assert!(
        t.crafts.templates().any(|x| x == 0x4700_2224),
        "its product is made"
    );
    let c = &t.crafts;
    assert_eq!(
        c.combination(0x6F00_1ABB, &[0x4700_2224, 0x4700_115B])
            .map(|c| c.key.as_str()),
        Some("pair"),
        "in any order"
    );
    assert!(
        c.combination(0x6F00_1ABB, &[0x4700_115B]).is_none(),
        "one short"
    );
    assert!(
        c.combination(0x6F00_1ABD, &[0x4700_115B, 0x4700_2224])
            .is_none(),
        "another recipe"
    );

    // A template the install lacks is a problem, a slot's or the product's.
    for (from, to) in [
        ("0x47002224]", "0x47009999]"),
        ("product = 0x47002224", "product = 0x47009999"),
    ] {
        let mut lost = fixture();
        lost.insert("town/server/crafting.toml".into(), good.replace(from, to));
        let problems = compile(&merge(&read(&lost).unwrap()).unwrap(), &Fake::new()).unwrap_err();
        assert!(
            problems.iter().any(|p| p
                .to_string()
                .contains("template 47009999 is not in the install")),
            "{to}: {problems:?}"
        );
    }

    // One row a key.
    let mut twice = files.clone();
    twice.insert(
        "town/server/more.toml".into(),
        good.replace("count = 2", "count = 3"),
    );
    assert!(
        check(&twice)
            .iter()
            .any(|p| p.message.contains("set twice")),
        "{:?}",
        check(&twice)
    );

    // Their shapes.
    let base = "key = \"pair\"\nrecipe = 0x6F001ABB\nproduct = 0x47002224";
    for bad in [
        base.to_string(),
        format!("{base}\nitems = []"),
        format!("{base}\nitems = [0x47002224]\ncount = 0"),
    ] {
        let mut f = fixture();
        f.insert("town/server/crafting.toml".into(), row(&bad));
        assert!(!check(&f).is_empty(), "{bad}");
    }
}

/// A recipe row names its id, the install recipe it is made from, its name, its slots (each one or
/// more templates, how many, and what the slot says) and its product; it compiles into crafting's
/// rows by its id, and a step names the recipes it teaches, which read back as written.
/// Behaviour: server.craft.world-recipe-rows
#[test]
fn recipe_rows_compile_by_their_ids_and_a_step_names_the_recipes_it_teaches() {
    use yalain_content::crafts::{Recipe, RecipeIngredient};
    let row = |body: &str| {
        format!(
            "[[recipe]]\n{body}\nprov = {{ from = \"authored\", by = \"a test\", note = \"a test\" }}\n"
        )
    };
    let good = row(
        "recipe = 0x6F7E0001\nlike = 0x6F0002BE\nname = { table = 0x25002007, string = 0x00DD730E }\n\
         ingredients = [{ items = [0x4700115B, 0x47002224], count = 2, name = { table = 0x25002007, string = 0x2FF03B27 } }, { items = [0x47002224] }]\n\
         product = 0x47002224\ncount = 3\ncategory = 605",
    );
    let mut files = fixture();
    files.insert("town/server/crafting.toml".into(), good.clone());
    let quest = files["town/server/quests/40000088.toml"].clone();
    files.insert(
        "town/server/quests/40000088.toml".into(),
        format!(
            "{quest}\n[[step]]\nkey = \"teaches\"\nquest = 0x40000088\nneeds = 2\ntrigger = {{ use = 0x47002224 }}\nupdate = \"none\"\nrecipes = [0x6F7E0001, 0x6F0002BE]\nprov = {{ from = \"authored\", by = \"a test\", note = \"a test\" }}\n"
        ),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.crafts.recipes.values().collect::<Vec<_>>(),
        [&Recipe {
            recipe: 0x6F7E_0001,
            like: 0x6F00_02BE,
            name: (0x00DD_730E, 0x2500_2007),
            description: None,
            ingredients: vec![
                RecipeIngredient {
                    items: vec![0x4700_115B, 0x4700_2224],
                    count: 2,
                    name: Some((0x2FF0_3B27, 0x2500_2007)),
                },
                RecipeIngredient {
                    items: vec![0x4700_2224],
                    count: 1,
                    name: None,
                },
            ],
            product: 0x4700_2224,
            count: 3,
            skill: None,
            category: Some(605),
        }]
    );
    assert!(
        t.crafts.templates().any(|x| x == 0x4700_2224),
        "its product is made"
    );
    let step = t
        .quests
        .steps
        .iter()
        .find(|s| s.recipes == [0x6F7E_0001, 0x6F00_02BE])
        .expect("the step teaching them");
    assert_eq!(step.update, yalain_content::quests::Update::Nothing);
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "it reads back as written"
    );

    // A template the install lacks is a problem, a slot's or the product's.
    for (from, to) in [
        ("[0x47002224] }", "[0x47009999] }"),
        ("product = 0x47002224", "product = 0x47009999"),
    ] {
        let mut lost = fixture();
        lost.insert("town/server/crafting.toml".into(), good.replace(from, to));
        let problems = compile(&merge(&read(&lost).unwrap()).unwrap(), &Fake::new()).unwrap_err();
        assert!(
            problems.iter().any(|p| p
                .to_string()
                .contains("template 47009999 is not in the install")),
            "{to}: {problems:?}"
        );
    }

    // One row an id.
    let mut twice = files.clone();
    twice.insert(
        "town/server/more.toml".into(),
        good.replace("count = 3", "count = 4"),
    );
    assert!(
        check(&twice)
            .iter()
            .any(|p| p.message.contains("set twice")),
        "{:?}",
        check(&twice)
    );

    // Their shapes.
    let base = "recipe = 0x6F7E0001\nlike = 0x6F0002BE\nname = { table = 0x25002007, string = 0x00DD730E }\nproduct = 0x47002224";
    for bad in [
        base.to_string(),
        format!("{base}\ningredients = []"),
        format!("{base}\ningredients = [{{ items = [] }}]"),
        format!("{base}\ningredients = [{{ items = [0x47002224], count = 0 }}]"),
        format!("{base}\ningredients = [{{ items = [0x47002224], what = 1 }}]"),
        format!("{base}\ningredients = [{{ items = [0x47002224] }}]\ncount = 0"),
        format!("{base}\ningredients = [{{ items = [0x47002224], name = 3 }}]"),
        base.replace("like = 0x6F0002BE\n", "") + "\ningredients = [{ items = [0x47002224] }]",
        base.replace("name = { table = 0x25002007, string = 0x00DD730E }\n", "")
            + "\ningredients = [{ items = [0x47002224] }]",
    ] {
        let mut f = fixture();
        f.insert("town/server/crafting.toml".into(), row(&bad));
        assert!(read(&f).is_err(), "{bad}");
    }
}

/// A death treasure row names a template or a camp (in another pack by `pack:key@XXYY`), an item and
/// a chance above 0 and at most 1; it compiles into the loot table, which reads back as written.
/// Behaviour: server.content.death-treasure-row
#[test]
fn a_death_treasure_row_names_a_template_or_a_camp_and_compiles_into_the_loot_table() {
    use yalain_content::{DeathTreasure, Dropper, LootTable};
    let row = |key: &str, dropper: &str, item: u32, chance: f32| {
        format!(
            "[[death_treasure]]\nkey = \"{key}\"\n{dropper}\nitem = {item:#010x}\nchance = {chance}\n\
             prov = {{ from = \"authored\", note = \"a test\" }}\n"
        )
    };
    let with = |text: String| {
        let mut files = fixture();
        files.insert("town-fixes/server/death_treasures.toml".into(), text);
        files
    };
    let files = with(format!(
        "{}\n{}",
        row("by-kind", "template = 0x47002224", 0x4700_0001, 0.05),
        row("by-camp", "camp = \"town:beetles@77B7\"", 0x4700_115B, 1.0)
    ));
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let got: Vec<(Dropper, u32, f32)> = t
        .loot
        .treasures
        .iter()
        .map(|d: &DeathTreasure| (d.from.clone(), d.item, d.chance))
        .collect();
    assert_eq!(
        got,
        [
            (Dropper::Template(0x4700_2224), 0x4700_0001, 0.05),
            (Dropper::Camp("beetles".into()), 0x4700_115B, 1.0),
        ]
    );
    assert_eq!(
        LootTable::from_text(&t.loot.to_text()).unwrap(),
        t.loot,
        "it reads back as written"
    );
    // Rows that do not read, or name what is not there.
    for (bad, says) in [
        (
            row(
                "k",
                "template = 0x47002224\ncamp = \"town:beetles@77B7\"",
                0x4700_0001,
                0.5,
            ),
            "one of them",
        ),
        (row("k", "", 0x4700_0001, 0.5), "one of them"),
        (
            row("k", "template = 0x47002224", 0x4700_0001, 0.0),
            "above 0",
        ),
        (
            row("k", "template = 0x47002224", 0x4700_0001, 1.5),
            "above 0",
        ),
        (
            row("k", "camp = \"town:wasps@77B7\"", 0x4700_0001, 0.5),
            "no camp wasps@77B7",
        ),
        (
            row("k", "camp = \"town:beetles\"", 0x4700_0001, 0.5),
            "key@XXYY",
        ),
    ] {
        let problems = check(&with(bad.clone()));
        assert!(
            problems.iter().any(|p| p.to_string().contains(says)),
            "{bad}: {problems:?}"
        );
    }
    for (bad, says) in [
        (
            row("k", "template = 0x47002224", 0x4700_9999, 0.5),
            "item: template 47009999",
        ),
        (
            format!(
                "{}\n{}",
                row("by-kind", "template = 0x47002224", 0x4700_0001, 0.5),
                row("by-camp", "camp = \"town:beetles@77B7\"", 0x4700_0001, 0.5)
            ),
            "item: 47000001 is given by another row",
        ),
    ] {
        let files = with(bad.clone());
        assert_eq!(check(&files), Vec::new(), "{bad}");
        let problems = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap_err();
        assert!(
            problems.iter().any(|p| p.to_string().contains(says)),
            "{bad}: {problems:?}"
        );
    }
}

/// A chest's death treasure row may name the quest its opener must hold, and where (`requires`, as
/// an object's): it compiles into the loot table with that gate, which reads back as written; a
/// camp's may not; one whose quest has no row is warned of.
/// Behaviour: server.content.death-treasure-for-a-quest-row
#[test]
fn a_death_treasure_row_may_name_the_quest_a_chests_opener_must_hold() {
    use yalain_content::{LootTable, QuestGate};
    let row = |dropper: &str, requires: &str| {
        format!(
            "[[death_treasure]]\nkey = \"piece\"\n{dropper}\nitem = 0x47000001\nchance = 1.0\n\
             requires = {requires}\nprov = {{ from = \"authored\", note = \"a test\" }}\n"
        )
    };
    let with = |text: String| {
        let mut files = fixture();
        files.insert("town-fixes/server/death_treasures.toml".into(), text);
        files
    };
    for (requires, status) in [
        ("{ quest = 0x40000088, phase = 1 }", 0x1000_0001),
        ("{ quest = 0x40000088, underway = true }", 0x1000_0000),
        ("{ quest = 0x40000088, done = true }", 0x3000_0000),
    ] {
        let files = with(row("template = 0x47002224", requires));
        assert_eq!(check(&files), Vec::new(), "{requires}");
        let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
        assert_eq!(
            t.loot
                .treasures
                .iter()
                .map(|d| d.requires)
                .collect::<Vec<_>>(),
            [Some(QuestGate {
                quest: 0x4000_0088,
                status
            })],
            "{requires}"
        );
        assert!(
            !t.warnings
                .iter()
                .any(|w| w.to_string().contains("requires")),
            "{:?}",
            t.warnings
        );
        assert_eq!(
            LootTable::from_text(&t.loot.to_text()).unwrap(),
            t.loot,
            "it reads back as written"
        );
    }
    let problems = check(&with(row(
        "camp = \"town:beetles@77B7\"",
        "{ quest = 0x40000088, phase = 1 }",
    )));
    assert!(
        problems.iter().any(|p| p.to_string().contains("a chest's")),
        "{problems:?}"
    );
    let problems = check(&with(row(
        "template = 0x47002224",
        "{ quest = 0x40000088 }",
    )));
    assert!(
        problems.iter().any(|p| p.to_string().contains("requires")),
        "a gate with no status: {problems:?}"
    );
    let files = with(row(
        "template = 0x47002224",
        "{ quest = 0x40009999, phase = 1 }",
    ));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(
        t.warnings
            .iter()
            .any(|w| w.to_string().contains("quest 40009999 has no row")),
        "{:?}",
        t.warnings
    );
}

#[test]
fn treasure_pools_and_a_profiles_draws_compile_and_bad_ones_are_problems() {
    let with = |pools: &str, loot: &str| {
        let mut files = fixture();
        let path = files
            .keys()
            .find(|k| k.ends_with("loot.toml"))
            .expect("loot rows")
            .clone();
        let text = files.get(&path).expect("read").replacen(
            "items = [{ template = 0x47002108, weight = 3 }]\n",
            loot,
            1,
        );
        files.insert(path.clone(), format!("{text}\n{pools}"));
        files
    };
    let good_pools = "[[treasure_pool]]\nname = \"GP_A\"\npools = [{ pool = \"GP_AHuman\", weight = 2.5 }]\nprov = { from = \"authored\" }\n\n[[treasure_pool]]\nname = \"GP_AHuman\"\nrace = \"human\"\nown = 0.6\nitems = [{ template = 0x4700115B, weight = 1, least = 3, most = 9 }]\nprov = { from = \"authored\" }\n";
    let good_draws = "draws = [{ pool = \"GP_A\", weight = 1, least = 2 }]\nrare = { pool = \"GP_A\", chance = 0.01 }\n";
    let files = with(good_pools, good_draws);
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let human = &t.loot.pools.pools["GP_AHuman"];
    assert_eq!((human.race, human.own), (1, 0.6));
    assert_eq!((human.entries[0].least, human.entries[0].most), (3, 9));
    let draws = &t.loot.pools.profiles["GP_TestBeetleHoard"];
    assert_eq!(draws.draws[0].least, 2);
    assert_eq!(
        draws.draws[0].most,
        yalain_content::pools::OPEN_ABOVE,
        "open above"
    );
    assert_eq!(draws.rare, Some(("GP_A".to_string(), 0.01)));
    assert_eq!(
        yalain_content::LootTable::from_text(&t.loot.to_text()).unwrap(),
        t.loot,
        "it reads back as written"
    );
    for (pools, loot, says) in [
        (
            good_pools.replace("GP_AHuman\", weight", "GP_A\", weight"),
            good_draws.to_string(),
            "pools: GP_A leads back to itself",
        ),
        (
            good_pools.to_string(),
            good_draws.replace("pool = \"GP_A\", weight", "pool = \"GP_B\", weight"),
            "draws: no treasure pool GP_B",
        ),
        (
            good_pools.to_string(),
            format!("{good_draws}items = [{{ template = 0x47002108, weight = 3 }}]\n"),
            "not both",
        ),
        (
            good_pools.replace("race = \"human\"\n", ""),
            good_draws.to_string(),
            "own: a pool takes a share",
        ),
        (
            good_pools.replace("least = 3, most = 9", "least = 9, most = 3"),
            good_draws.to_string(),
            "a least level above its most",
        ),
        (
            good_pools.to_string(),
            good_draws.replace("chance = 0.01", "chance = 0"),
            "rare: a chance above 0",
        ),
    ] {
        assert!(
            check(&with(&pools, &loot))
                .iter()
                .any(|p| p.to_string().contains(says)),
            "{says}: {:?}",
            check(&with(&pools, &loot))
        );
    }
}

#[test]
fn an_effect_name_row_compiles_to_the_state_its_name_stands_for() {
    let mut files = fixture();
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_name]]\nname = \"Eff_Test_Unheld\"\nstate = 0x6F001234\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let db = read(&files).unwrap();
    assert!(db
        .rows()
        .any(|l| matches!(&l.row, Row::EffectName(r) if r.name == "Eff_Test_Unheld" && r.state == 0x6F00_1234)));
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.effect_names.get("Eff_Test_Unheld"), Some(&0x6F00_1234));
    // A row names its state and nothing else.
    for bad in [
        "[[effect_name]]\nname = \"Eff_Test_Unheld\"\nprov = { from = \"authored\" }\n",
        "[[effect_name]]\nname = \"Eff_Test_Unheld\"\nstate = 0x6F001234\nlasts = 3\nprov = { from = \"authored\" }\n",
        "[[effect_name]]\nname = \"not an identifier\"\nstate = 0x6F001234\nprov = { from = \"authored\" }\n",
    ] {
        files.insert("town/server/effects.toml".into(), bad.into());
        assert!(read(&files).is_err(), "{bad}");
    }
}

/// A quest row may say the quest runs out as it is given; left out, it doesn't. One that does may
/// name no duration.
#[test]
fn a_quest_row_may_say_it_runs_out_as_it_is_given() {
    const QUEST: &str = "town/server/quests/40000088.toml";
    let mut files = fixture();
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(
        !t.quests
            .quest(0x4000_0088)
            .expect("the quest")
            .ends_as_given
    );
    edit(
        &mut files,
        QUEST,
        "duration = 72000\n",
        "retry = 79200\nends_as_given = true\n",
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let q = t.quests.quest(0x4000_0088).expect("the quest");
    assert!(q.ends_as_given);
    assert!((q.retry - 79_200.0).abs() < f64::EPSILON);
    edit(
        &mut files,
        QUEST,
        "ends_as_given = true\n",
        "ends_as_given = true\nduration = 10\n",
    );
    let problems = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems.iter().any(|p| p
            .to_string()
            .contains("ends_as_given: a quest that runs out as it is given has no duration")),
        "{problems:?}"
    );
}

/// Two objects of one template at one place, each naming its own event, compile to gates of their
/// own.
#[test]
fn objects_alike_at_one_place_compile_to_their_own_event_gates() {
    let mut files = fixture();
    files.insert(
        "town/server/events.toml".into(),
        "[[event]]\nkey = \"fair\"\nwhen = [{ days = [\"sat\"], from = \"10:00\", until = \"12:00\" }]\n\
         prov = { from = \"authored\" }\n\n\
         [[event]]\nkey = \"market\"\nwhen = [{ days = [\"sun\"], from = \"10:00\", until = \"12:00\" }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    for (key, id, event) in [("booth-a", 3, "fair"), ("booth-b", 4, "market")] {
        files
            .get_mut("town/server/landblocks/77B7.toml")
            .unwrap()
            .push_str(&format!(
                "\n[[object]]\nkey = \"{key}\"\nkind = \"static\"\nid = 0x4077B7000000000{id}\n\
                 template = 0x4700115B\nat = [118.0, 114.0, 250.0]\nevent = \"{event}\"\n\
                 prov = {{ from = \"authored\" }}\n"
            ));
    }
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let at = |id: u64| {
        t.content
            .objects
            .iter()
            .position(|o| o.object == Some(id))
            .unwrap()
    };
    let (fair, market) = (at(0x4077_B700_0000_0003), at(0x4077_B700_0000_0004));
    let (a, b) = (&t.content.objects[fair], &t.content.objects[market]);
    assert_eq!(
        (a.template, a.cell, a.origin),
        (b.template, b.cell, b.origin)
    );
    let ev = &t.content.events;
    assert_eq!(ev.of_object(fair), Some("fair"));
    assert_eq!(ev.of_object(market), Some("market"));
}

#[test]
fn an_event_row_reads_its_windows_and_gates_compile_to_the_event_table() {
    use yalain_content::events::Window;
    let mut files = fixture();
    files.insert(
        "town/server/events.toml".into(),
        "[[event]]\nkey = \"fair\"\ngame_event = 0x40000149\n\
         when = [{ from = \"2026-12-24T09:00Z\", until = \"2026-12-25T09:00Z\" }, \
         { days = [\"sat\", \"sun\"], from = \"22:00\", until = \"02:00\" }]\n\
         on_players = [0x70002015]\nprov = { from = \"authored\" }\n"
            .into(),
    );
    edit(
        &mut files,
        "town-fixes/server/landblocks/77B7.toml",
        "key = \"beetles\"\n",
        "key = \"beetles\"\nevent = \"fair\"\n",
    );
    edit(
        &mut files,
        "town/server/landblocks/77B7.toml",
        "key = \"gate\"\n",
        "key = \"gate\"\nevent = \"fair\"\n",
    );
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "requires = [{ quest = 0x40000016, done = true }",
        "requires = [{ event = \"fair\" }, { quest = 0x40000016, done = true }",
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let db = read(&files).unwrap();
    let event = db
        .rows()
        .find_map(|l| match &l.row {
            Row::Event(e) => Some(e.clone()),
            _ => None,
        })
        .expect("the event");
    assert_eq!(
        (
            event.game_event,
            event.on_players.clone(),
            event.when.clone()
        ),
        (
            Some(0x4000_0149),
            vec![0x7000_2015],
            vec![
                Window::Dated {
                    from: 1_798_102_800,
                    until: 1_798_189_200
                },
                Window::Weekly {
                    days: (1 << 5) | (1 << 6),
                    from: 22 * 3600,
                    until: 2 * 3600
                },
            ]
        )
    );
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    let ev = &t.content.events;
    assert_eq!(ev.events.len(), 1);
    assert_eq!(ev.of_camp("beetles"), Some("fair"));
    assert_eq!(ev.objects.len(), 1);
    let gate = t
        .content
        .objects
        .iter()
        .position(|o| o.object == Some(0x4077_B700_0000_0001))
        .unwrap();
    assert_eq!(ev.of_object(gate), Some("fair"));
    assert_eq!(ev.steps.len(), 1);
    assert_eq!(
        ev.steps[0].0.requires.len(),
        2,
        "the quests it requires are kept"
    );
    // A gate naming no event is a problem; so are bad times and unknown fields.
    let mut no_event = files.clone();
    no_event.remove("town/server/events.toml");
    let problems = check(&no_event);
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems
        .iter()
        .all(|p| p.message.contains("no [[event]] fair")));
    for bad in [
        "when = [{ from = \"2026-12-24T09:00\", until = \"2026-12-25T09:00Z\" }]",
        "when = [{ from = \"2026-12-25T09:00Z\", until = \"2026-12-24T09:00Z\" }]",
        "when = [{ days = [\"someday\"], from = \"22:00\", until = \"02:00\" }]",
        "when = [{ days = [\"sat\"], from = \"25:00\", until = \"02:00\" }]",
        "when = []",
        "when = [{ days = [\"sat\"], from = \"22:00\", until = \"02:00\" }]\nlasts = 3",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/events.toml".into(),
            format!("[[event]]\nkey = \"fair\"\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&f).is_err(), "{bad}");
    }
}

#[test]
fn a_camps_parent_is_its_master_camp_which_keeps_no_master_of_its_own() {
    const PATH: &str = "town/server/landblocks/77B8.toml";
    let mut files = fixture();
    let camp = |key: &str, parent: &str| {
        format!(
            "[[camp]]\nkey = \"{key}\"\nat = [10.0, 10.0, 140.0]\npopulation = 3\nregen = 60.0\n\
             spawns = [{{ template = 0x47002224, weight = 1 }}]\nparent = \"{parent}\"\n\
             prov = {{ from = \"authored\" }}\n"
        )
    };
    files.insert(PATH.into(), camp("guards", "beetles@77B7"));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.spawns.masters,
        [("guards".to_string(), "beetles".to_string())]
    );
    for (bad, why) in [
        (camp("guards", "wolves@77B7"), "a camp nobody wrote"),
        (camp("guards", "guards"), "itself"),
        (
            camp("guards", "beetles@77B7") + "\n" + &camp("scouts", "guards"),
            "a master that has a master",
        ),
    ] {
        files.insert(PATH.into(), bad);
        assert!(
            compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).is_err(),
            "{why}"
        );
    }
}

#[test]
fn an_event_a_quests_failure_starts_names_its_camp_and_hidden_objects_by_placement() {
    use yalain_content::events::Failure;
    let mut files = fixture();
    files.insert(
        "town/server/events.toml".into(),
        "[[event]]\nkey = \"turned\"\ngame_event = 0x40000149\n\
         failure = { quest = 0x40000088, until_killed = \"beetles@77B7\" }\n\
         hides = [\"gate@77B7\"]\nprov = { from = \"authored\" }\n\n\
         [[event]]\nkey = \"wrath\"\nfailure = { quest = 0x40000016, lasts = 600 }\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let beetles = t
        .spawns
        .camps
        .iter()
        .position(|c| c.id == "beetles")
        .unwrap();
    let ev = &t.content.events;
    let turned = ev.event("turned").unwrap();
    assert_eq!(
        turned.failure,
        Some(Failure {
            quest: 0x4000_0088,
            lasts: None,
            until_killed: Some(beetles),
        })
    );
    assert_eq!(turned.hides, vec![placed_at(&t, 0x4077_B700_0000_0001)]);
    let wrath = ev.event("wrath").unwrap();
    assert_eq!(
        wrath.failure,
        Some(Failure {
            quest: 0x4000_0016,
            lasts: Some(600),
            until_killed: None,
        })
    );
    assert!(wrath.hides.is_empty());
    assert_eq!(ev.failing(0x4000_0088).count(), 1);

    // A failure that nothing ends, a time of none, a camp or an object not served.
    for (from, to, says) in [
        (
            "failure = { quest = 0x40000016, lasts = 600 }",
            "failure = { quest = 0x40000016 }",
            "failure: { quest, lasts, until_killed }",
        ),
        (
            "lasts = 600",
            "lasts = 0",
            "failure: { quest, lasts, until_killed }",
        ),
        (
            "lasts = 600",
            "lasts = 600, after = 3",
            "failure: { quest, lasts, until_killed }",
        ),
        (
            "failure = { quest = 0x40000016, lasts = 600 }\n",
            "",
            "when: an event with no windows is on only while a tally, a quest's failure or a death starts it",
        ),
    ] {
        let mut bad = files.clone();
        edit(&mut bad, "town/server/events.toml", from, to);
        assert!(
            check(&bad).iter().any(|p| p.to_string().contains(says)),
            "{to}: {:?}",
            check(&bad)
        );
    }
    for (from, to, says) in [
        (
            "beetles@77B7",
            "nowhere@77B7",
            "failure: no camp nowhere@77B7 is served",
        ),
        (
            "hides = [\"gate@77B7\"]",
            "hides = [\"nowhere@77B7\"]",
            "hides: no placed object nowhere@77B7 is served",
        ),
    ] {
        let mut bad = files.clone();
        edit(&mut bad, "town/server/events.toml", from, to);
        assert!(check(&bad).is_empty(), "{:?}", check(&bad));
        let problems = compile(&merge(&read(&bad).unwrap()).unwrap(), &Fake::new()).unwrap_err();
        assert!(
            problems.iter().any(|p| p.to_string().contains(says)),
            "{to}: {problems:?}"
        );
    }
}

/// The test world with a tally of supplies that starts and resets on an event with no windows of
/// its own, the bestowing step waiting on it not yet full and adding to it, a give adding to it,
/// the greeting said only while it is full and a line saying its count.
fn tally_world() -> Files {
    let mut files = fixture();
    files.insert(
        "town/server/events.toml".into(),
        "[[event]]\nkey = \"festival\"\nprov = { from = \"authored\" }\n\n\
         [[tally]]\nkey = \"supplies\"\nfull = 100\n\
         starts = { event = \"festival\", after = 120, lasts = 1800 }\n\
         resets = { event = \"festival\" }\nclears = [0x470020B9]\nprov = { from = \"authored\" }\n"
            .into(),
    );
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "update = \"bestow\"\n",
        "update = \"bestow\"\nrequires = [{ tally = \"supplies\", full = false }]\n\
         adds = { tally = \"supplies\", by = 25 }\n",
    );
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\nkey = \"wood\"\nto = 0x470033D0\nitem = 0x470020BB\n\
         requires = [{ tally = \"supplies\", full = false }]\n\
         adds = { tally = \"supplies\", by = 10 }\nprov = { from = \"authored\" }\n"
            .into(),
    );
    edit(
        &mut files,
        "town/server/talk/470033D0.toml",
        "role = \"near\"\n",
        "role = \"near\"\nrequires = [{ tally = \"supplies\", full = true }]\n",
    );
    let talk = files.get_mut("town/server/talk/470033D0.toml").unwrap();
    talk.push_str(
        "\n[[talk]]\nkey = \"count\"\nwho = 0x470033D0\n\
         line = { table = 0x25002A76, string = 0x0378A89C }\nrole = \"use\"\nwhen = \"use\"\n\
         fills = \"supplies\"\nfull_line = { table = 0x25002A76, string = 0x5B21F83D }\n\
         prov = { from = \"authored\" }\n",
    );
    files
}

#[test]
fn a_tally_row_reads_and_its_gates_adds_and_counted_lines_compile_to_the_tally_table() {
    use yalain_content::tallies::{Adds, Gate, Holds, Reset, Start};
    let files = tally_world();
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let db = read(&files).unwrap();
    let tally = db
        .rows()
        .find_map(|l| match &l.row {
            Row::Tally(t) => Some(t.tally.clone()),
            _ => None,
        })
        .expect("the tally");
    assert_eq!(tally.full, 100);
    assert_eq!(
        tally.starts,
        Some(Start {
            event: "festival".into(),
            after: 120,
            lasts: 1800
        })
    );
    assert_eq!(tally.resets, Reset::Ends("festival".into()));
    assert_eq!(tally.clears, vec![0x4700_20B9]);
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    let ev = &t.content.events;
    assert!(
        ev.event("festival").is_some_and(|e| e.windows.is_empty()),
        "an event with no windows"
    );
    let x = &t.content.tallies;
    assert_eq!(x.tallies, vec![tally]);
    let not_full = Gate {
        tally: "supplies".into(),
        holds: Holds::NotFull,
    };
    assert_eq!(x.steps.len(), 1);
    assert_eq!(x.steps[0].0.update, Update::Bestow);
    assert_eq!(x.steps[0].1, not_full);
    assert_eq!(
        x.step_adds
            .iter()
            .map(|(_, a)| a.clone())
            .collect::<Vec<_>>(),
        vec![Adds {
            tally: "supplies".into(),
            by: 25
        }]
    );
    assert_eq!(x.gives.len(), 1);
    assert_eq!(x.gives[0].0.item, Some(0x4700_20BB));
    assert_eq!(x.give_adds[0].1.by, 10);
    assert_eq!(x.lines.len(), 1);
    assert_eq!(x.lines[0].0.role, Some(Role::Near));
    assert_eq!(x.lines[0].1.holds, Holds::Full);
    // A count at least and below so many is two gates; one the tally never reaches is a problem.
    let mut f = files.clone();
    edit(
        &mut f,
        "town/server/talk/470033D0.toml",
        "{ tally = \"supplies\", full = true }",
        "{ tally = \"supplies\", at_least = 20, below = 40 }",
    );
    let t = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap();
    let held: Vec<Holds> = t
        .content
        .tallies
        .lines
        .iter()
        .map(|(_, g)| g.holds)
        .collect();
    assert_eq!(held, vec![Holds::AtLeast(20), Holds::Below(40)]);
    edit(
        &mut f,
        "town/server/talk/470033D0.toml",
        "at_least = 20, below = 40",
        "at_least = 120",
    );
    assert!(
        check(&f)
            .iter()
            .any(|p| p.message.contains("never reaches 120")),
        "{:?}",
        check(&f)
    );
    let f = x
        .fill_of(&Words::Ref(COUNT_LINE.0, COUNT_LINE.1))
        .expect("the count line");
    assert_eq!(f.tally, "supplies");
    assert_eq!(f.variable, COUNT_VARIABLE, "the line's one variable");
    assert_eq!(f.full, Some(Words::Ref(0x5B21_F83D, 0x2500_2A76)));
    // A tally a row names and no row is, and an event no tally starts or a tally's start names,
    // are problems.
    for (path, from, to, problem) in [
        (
            "town/server/quests/40000088.toml",
            "tally = \"supplies\", full",
            "tally = \"stores\", full",
            "requires: no [[tally]] stores",
        ),
        (
            "town/server/quests/40000088.toml",
            "adds = { tally = \"supplies\"",
            "adds = { tally = \"stores\"",
            "adds: no [[tally]] stores",
        ),
        (
            "town/server/talk/470033D0.toml",
            "fills = \"supplies\"",
            "fills = \"stores\"",
            "fills: no [[tally]] stores",
        ),
        (
            "town/server/events.toml",
            "starts = { event = \"festival\"",
            "starts = { event = \"fair\"",
            "starts: no [[event]] fair",
        ),
    ] {
        let mut f = files.clone();
        edit(&mut f, path, from, to);
        let problems = check(&f);
        assert!(
            problems.iter().any(|p| p.message.contains(problem)),
            "{problem}: {problems:?}"
        );
    }
    let mut f = files.clone();
    edit(
        &mut f,
        "town/server/events.toml",
        "starts = { event = \"festival\", after = 120, lasts = 1800 }\n",
        "",
    );
    assert!(
        check(&f)
            .iter()
            .any(|p| p.message.contains("an event with no windows")),
        "{:?}",
        check(&f)
    );
    // The count fills one variable of the install's text: a literal, or a string of none, is a
    // problem; and a full line goes only with a count.
    for (from, to, problem) in [
        (
            "line = { table = 0x25002A76, string = 0x0378A89C }\nrole = \"use\"",
            "line_text = \"Ready: |\"\nrole = \"use\"",
            "fills: the count fills a variable",
        ),
        (
            "line = { table = 0x25002A76, string = 0x0378A89C }\nrole = \"use\"",
            "line = { table = 0x25002A76, string = 0x0378A89D }\nrole = \"use\"",
            "takes 0 variables",
        ),
        (
            "fills = \"supplies\"\n",
            "",
            "full_line: a line says another",
        ),
    ] {
        let mut f = files.clone();
        edit(&mut f, "town/server/talk/470033D0.toml", from, to);
        let problems = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new())
            .err()
            .unwrap_or_default();
        assert!(
            problems.iter().any(|p| p.message.contains(problem)),
            "{problem}: {problems:?}"
        );
    }
    // Rows that break the schema.
    for (path, from, to) in [
        ("town/server/events.toml", "full = 100", "full = 0"),
        ("town/server/events.toml", "lasts = 1800", "lasts = 0"),
        (
            "town/server/events.toml",
            "resets = { event = \"festival\" }",
            "resets = { every = 0 }",
        ),
        (
            "town/server/events.toml",
            "resets = { event = \"festival\" }",
            "resets = { event = \"festival\", every = 86400 }",
        ),
        ("town/server/quests/40000088.toml", "by = 25", "by = 0"),
        (
            "town/server/quests/40000088.toml",
            "{ tally = \"supplies\", full = false }",
            "{ tally = \"supplies\" }",
        ),
        (
            "town/server/talk/470033D0.toml",
            "{ tally = \"supplies\", full = true }",
            "{ quest = 0x40000088, done = true }",
        ),
        (
            "town/server/talk/470033D0.toml",
            "full = true",
            "at_least = 0",
        ),
        (
            "town/server/talk/470033D0.toml",
            "full = true",
            "at_least = 30, below = 30",
        ),
        (
            "town/server/talk/470033D0.toml",
            "full = true",
            "full = true, at_least = 30",
        ),
    ] {
        let mut f = files.clone();
        edit(&mut f, path, from, to);
        assert!(read(&f).is_err(), "{to}");
    }
}

/// A line's `requires` may name an event on (`{ event }`, or `on = true`) or off (`on = false`)
/// beside its tallies, and each compiles to the event table with the line; an event no row is,
/// and a gate that mixes an event with a tally's fields, are refused.
#[test]
fn a_lines_requires_may_name_an_event_on_or_off_and_compiles_to_the_event_table() {
    use yalain_content::events::LineGate;
    use yalain_content::tallies::Holds;
    let mut files = tally_world();
    edit(
        &mut files,
        "town/server/talk/470033D0.toml",
        "requires = [{ tally = \"supplies\", full = true }]\n",
        "requires = [{ tally = \"supplies\", full = true }, { event = \"festival\", on = false }]\n",
    );
    files
        .get_mut("town/server/talk/470033D0.toml")
        .unwrap()
        .push_str(
            "\n[[talk]]\nkey = \"enjoy\"\nwho = 0x470033D0\n\
             line = { table = 0x25002A76, string = 0x6ED648ED }\nrole = \"use\"\nwhen = \"use\"\n\
             requires = [{ event = \"festival\" }]\nprov = { from = \"authored\" }\n",
        );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let gates: Vec<(Option<Role>, Words, LineGate)> = t
        .content
        .events
        .lines
        .iter()
        .map(|(l, g)| (l.role, l.words.clone(), g.clone()))
        .collect();
    assert_eq!(
        gates,
        vec![
            (
                Some(Role::Near),
                Words::Ref(0x2824_938C, 0x2500_2AFC),
                LineGate {
                    event: "festival".into(),
                    on: false
                }
            ),
            (
                Some(Role::Use),
                Words::Ref(0x6ED6_48ED, 0x2500_2A76),
                LineGate {
                    event: "festival".into(),
                    on: true
                }
            ),
        ]
    );
    let tallies = &t.content.tallies.lines;
    assert_eq!(tallies.len(), 1, "the tally's gate kept beside the event's");
    assert_eq!(tallies[0].1.holds, Holds::Full);
    // `on = true` is the same as leaving it out.
    let mut f = files.clone();
    edit(
        &mut f,
        "town/server/talk/470033D0.toml",
        "[{ event = \"festival\" }]",
        "[{ event = \"festival\", on = true }]",
    );
    let t = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(t.content.events.lines[1].1.on);
    // An event no row is.
    let mut f = files.clone();
    edit(
        &mut f,
        "town/server/talk/470033D0.toml",
        "[{ event = \"festival\" }]",
        "[{ event = \"fair\" }]",
    );
    assert!(
        check(&f)
            .iter()
            .any(|p| p.message.contains("requires: no [[event]] fair")),
        "{:?}",
        check(&f)
    );
    // Rows that break the schema.
    for to in [
        "[{ event = \"festival\", on = 1 }]",
        "[{ event = \"festival\", full = true }]",
        "[{ event = \"Festival\" }]",
        "[{ event = \"festival\", on = false, at_least = 2 }]",
        "[{ tally = \"supplies\", full = true, on = false }]",
        "[{ tally = \"supplies\", at_least = 2, on = false }]",
        "[{ on = false }]",
    ] {
        let mut f = files.clone();
        edit(
            &mut f,
            "town/server/talk/470033D0.toml",
            "[{ event = \"festival\" }]",
            to,
        );
        assert!(read(&f).is_err(), "{to}");
    }
}

/// Two steps alike but for their tally gates and adds keep their own, by their keys: the bestowing
/// step waits on the supplies not full and adds 25; its twin, which waits on them full, adds
/// nothing.
#[test]
fn steps_alike_but_for_their_tallies_keep_their_own_gates_and_adds() {
    use yalain_content::tallies::{Adds, Gate, Holds};
    let mut files = tally_world();
    let quest = files.get_mut("town/server/quests/40000088.toml").unwrap();
    quest.push_str(
        "\n[[step]]\nkey = \"s1-full\"\nquest = 0x40000088\nneeds = 0\ntrigger = { use = 0x470033D0 }\n\
         tell = { table = 0x25002881, string = 0x2824FD4C }\nupdate = \"bestow\"\n\
         requires = [{ tally = \"supplies\", full = true }]\nprov = { from = \"authored\" }\n",
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let step = |key: &str| {
        t.quests
            .steps
            .iter()
            .find(|s| s.key == key)
            .unwrap_or_else(|| panic!("step {key}"))
    };
    let (short, full) = (step("s1"), step("s1-full"));
    assert_eq!(
        yalain_content::quests::Step {
            key: String::new(),
            ..short.clone()
        },
        yalain_content::quests::Step {
            key: String::new(),
            ..full.clone()
        },
        "alike but for their keys"
    );
    let x = &t.content.tallies;
    let gate = |holds| Gate {
        tally: "supplies".into(),
        holds,
    };
    assert_eq!(
        x.of_step(short).cloned().collect::<Vec<_>>(),
        [gate(Holds::NotFull)]
    );
    assert_eq!(
        x.of_step(full).cloned().collect::<Vec<_>>(),
        [gate(Holds::Full)]
    );
    assert_eq!(
        x.step_adds(short).cloned().collect::<Vec<_>>(),
        [Adds {
            tally: "supplies".into(),
            by: 25
        }]
    );
    assert_eq!(x.step_adds(full).count(), 0);
}

#[test]
fn popup_rows_compile_by_moment_and_bad_ones_are_problems() {
    use yalain_content::popups::Moment;
    let mut files = fixture();
    files.insert(
        "town/server/popups.toml".into(),
        "[[popup]]\non = \"first-entry\"\neffect = 0x6F001923\nprov = { from = \"authored\" }\n\n\
         [[popup]]\non = \"level-up\"\neffect = 0x6F001925\nprov = { from = \"authored\" }\n\n\
         [[popup]]\non = \"glyph\"\neffect = 0x6F001924\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let db = read(&files).unwrap();
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.popups.effect(Moment::FirstEntry), Some(0x6F00_1923));
    assert_eq!(t.popups.effect(Moment::LevelUp), Some(0x6F00_1925));
    assert_eq!(t.popups.effect(Moment::Glyph), Some(0x6F00_1924));
    assert_eq!(
        compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new())
            .unwrap()
            .popups
            .by_moment
            .len(),
        0,
        "a world with no rows has no tips"
    );

    // One row a moment.
    let mut twice = files.clone();
    twice.insert(
        "town/server/popups.toml".into(),
        "[[popup]]\non = \"glyph\"\neffect = 0x6F001924\nprov = { from = \"authored\" }\n\n\
         [[popup]]\non = \"glyph\"\neffect = 0x6F001925\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let problems = check(&twice);
    assert!(
        problems.iter().any(|p| p.message.contains("set twice")),
        "{problems:?}"
    );

    // A moment by its word, and an effect; nothing else.
    for bad in [
        "on = \"first_entry\"\neffect = 0x6F001923",
        "on = \"login\"\neffect = 0x6F001923",
        "on = 1\neffect = 0x6F001923",
        "effect = 0x6F001923",
        "on = \"glyph\"",
        "on = \"glyph\"\neffect = 0x6F001924\ntext = 3",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/popups.toml".into(),
            format!("[[popup]]\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&f).is_err(), "{bad}");
    }
}

#[test]
fn item_use_book_and_start_item_rows_compile_and_bad_ones_are_problems() {
    use yalain_content::item_rows::{ItemUse, Shows};
    let mut files = fixture();
    files.insert(
        "town/server/items.toml".into(),
        "[[item_use]]\ntemplate = 0x4700115B\neffects = [{ effect = 0x6F002255, spellcraft = 40 }, { effect = 0x70000A13 }]\n\
         behavior = 0x41000023\nwears = 5\nprov = { from = \"authored\" }\n\n\
         [[item_use]]\ntemplate = 0x47002224\neffects = [{ effect = 0x70000A00 }]\nprov = { from = \"authored\" }\n\n\
         [[book]]\ntemplate = 0x4700115B\npicture = 0x410091EC\nprov = { from = \"authored\" }\n\n\
         [[book]]\ntemplate = 0x47002224\ntable = 0x25002C90\nprov = { from = \"authored\" }\n\n\
         [[start_item]]\ntemplate = 0x4700115B\nprov = { from = \"authored\" }\n\n\
         [[start_item]]\ntemplate = 0x47002224\ncount = 3\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let db = read(&files).unwrap();
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.items.uses.get(&0x4700_115B),
        Some(&ItemUse {
            template: 0x4700_115B,
            effects: vec![(0x6F00_2255, 40.0), (0x7000_0A13, 1.0)],
            behavior: Some(0x4100_0023),
            wears: Some(5),
        })
    );
    assert_eq!(
        t.items.uses.get(&0x4700_2224),
        Some(&ItemUse {
            template: 0x4700_2224,
            effects: vec![(0x7000_0A00, 1.0)],
            behavior: None,
            wears: None,
        })
    );
    assert_eq!(
        t.items.books.get(&0x4700_115B),
        Some(&Shows::Picture(0x4100_91EC))
    );
    assert_eq!(
        t.items.books.get(&0x4700_2224),
        Some(&Shows::Book(0x2500_2C90))
    );
    assert_eq!(
        t.items
            .start_items
            .iter()
            .map(|(t, n)| (*t, *n))
            .collect::<Vec<_>>(),
        [(0x4700_115B, 1), (0x4700_2224, 3)],
        "one when the count is left out"
    );
    let none = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        none.items,
        yalain_content::item_rows::ItemRows::default(),
        "a world with no rows has none"
    );

    // A template the install lacks is a problem.
    let mut lost = fixture();
    lost.insert(
        "town/server/items.toml".into(),
        "[[start_item]]\ntemplate = 0x47009999\nprov = { from = \"authored\" }\n".into(),
    );
    let problems = compile(&merge(&read(&lost).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems.iter().any(|p| p
            .to_string()
            .contains("template 47009999 is not in the install")),
        "{problems:?}"
    );

    // One row a template, of each kind.
    let mut twice = files.clone();
    twice.insert(
        "town/server/more.toml".into(),
        "[[book]]\ntemplate = 0x4700115B\ntable = 0x25002C90\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(
        check(&twice)
            .iter()
            .any(|p| p.message.contains("set twice")),
        "{:?}",
        check(&twice)
    );

    // Their shapes.
    for (kind, bad) in [
        ("item_use", "template = 0x4700115B"),
        ("item_use", "template = 0x4700115B\neffects = []"),
        ("item_use", "template = 0x4700115B\neffects = [0x70000A13]"),
        (
            "item_use",
            "template = 0x4700115B\neffects = [{ state = 0x70000A13 }]",
        ),
        (
            "item_use",
            "template = 0x4700115B\neffects = [{ effect = 0x70000A13, spellcraft = -1 }]",
        ),
        (
            "item_use",
            "template = 0x4700115B\neffects = [{ effect = 0x70000A13 }]\nwears = 0",
        ),
        ("item_use", "effects = [{ effect = 0x70000A13 }]"),
        ("book", "template = 0x4700115B"),
        (
            "book",
            "template = 0x4700115B\ntable = 0x25002C90\npicture = 0x410091EC",
        ),
        ("book", "picture = 0x410091EC"),
        ("start_item", "template = 0x4700115B\ncount = 0"),
        ("start_item", "count = 2"),
        ("start_item", "template = 0x4700115B\nquantity = 2"),
    ] {
        let mut f = fixture();
        f.insert(
            "town/server/items.toml".into(),
            format!("[[{kind}]]\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&f).is_err(), "{kind}: {bad}");
    }
}

/// An item life row gives a template its lifetime in seconds: compiled by template, one row a
/// template, a template the install lacks a problem, and a lifetime of 0 or none refused.
/// Behaviour: server.content.item-life-rows
#[test]
fn item_life_rows_compile_by_template_and_bad_ones_are_problems() {
    let mut files = fixture();
    files.insert(
        "town/server/items.toml".into(),
        "[[item_life]]\ntemplate = 0x4700115B\nlasts = 14400\nprov = { from = \"authored\" }\n\n\
         [[item_life]]\ntemplate = 0x47002224\nlasts = 1\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.items
            .lives
            .iter()
            .map(|(t, n)| (*t, *n))
            .collect::<Vec<_>>(),
        [(0x4700_115B, 14_400), (0x4700_2224, 1)]
    );

    let mut lost = fixture();
    lost.insert(
        "town/server/items.toml".into(),
        "[[item_life]]\ntemplate = 0x47009999\nlasts = 60\nprov = { from = \"authored\" }\n".into(),
    );
    let problems = compile(&merge(&read(&lost).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems.iter().any(|p| p
            .to_string()
            .contains("template 47009999 is not in the install")),
        "{problems:?}"
    );

    let mut twice = files.clone();
    twice.insert(
        "town/server/more.toml".into(),
        "[[item_life]]\ntemplate = 0x4700115B\nlasts = 60\nprov = { from = \"authored\" }\n".into(),
    );
    assert!(
        check(&twice)
            .iter()
            .any(|p| p.message.contains("set twice")),
        "{:?}",
        check(&twice)
    );

    for bad in [
        "template = 0x4700115B",
        "template = 0x4700115B\nlasts = 0",
        "template = 0x4700115B\nlasts = -5",
        "lasts = 60",
        "template = 0x4700115B\nlasts = 60\nfor = 60",
    ] {
        let mut f = fixture();
        f.insert(
            "town/server/items.toml".into(),
            format!("[[item_life]]\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&f).is_err(), "{bad}");
    }
}

/// An interaction row may instead, or as well, name effects its use puts on a camp's living
/// creatures, effects the object used on holds after, and a line that object says to those near:
/// the camp resolved to its row; a camp the world doesn't serve a problem; their shapes held.
/// Behaviour: server.content.interaction-effects-rows
#[test]
fn interaction_rows_naming_a_camps_effects_and_the_objects_compile_with_the_camps_row() {
    use yalain_content::item_rows::EffectsOn;
    const ROW: &str = "[[interaction]]\nkey = \"seal\"\nitem = 0x4700115B\non = 0x47002224\n\
        effects_on = { camp = \"beetles@77B7\", effects = [0x6F002369, 0x6F0001F2] }\n\
        effects_here = [0x6F001A7C]\ntell = { table = 0x25001F0D, string = 0xBF64A8DB }\n\
        prov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/items.toml".into(), ROW.into());
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let camp = t
        .spawns
        .camps
        .iter()
        .position(|c| c.id == "beetles")
        .unwrap();
    assert_eq!(t.items.interactions.len(), 1);
    let r = &t.items.interactions[0];
    assert!(r.gives.is_empty() && r.places.is_empty(), "nothing made");
    assert_eq!(
        r.effects_on,
        Some(EffectsOn {
            camp,
            effects: vec![0x6F00_2369, 0x6F00_01F2]
        })
    );
    assert_eq!(r.effects_here, [0x6F00_1A7C]);
    assert_eq!(r.tell, Some((0xBF64_A8DB, 0x2500_1F0D)));
    let mut states: Vec<u32> = t.items.interaction_states().collect();
    states.sort_unstable();
    assert_eq!(states, [0x6F00_01F2, 0x6F00_1A7C, 0x6F00_2369]);

    // A camp the world doesn't serve: a problem.
    let mut f = fixture();
    f.insert(
        "town/server/items.toml".into(),
        ROW.replace("beetles@77B7", "wasps@77B7"),
    );
    let problems = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems
            .iter()
            .any(|p| p.to_string().contains("effects_on: no camp wasps@77B7")),
        "{problems:?}"
    );

    // Each alone does: effects on a camp, or effects held by the object.
    for keep in ["effects_on", "effects_here"] {
        let row: String = ROW
            .lines()
            .filter(|l| {
                !(l.starts_with("effects_") && !l.starts_with(keep)) && !l.starts_with("tell")
            })
            .map(|l| format!("{l}\n"))
            .collect();
        let mut f = fixture();
        f.insert("town/server/items.toml".into(), row.clone());
        assert!(check(&f).is_empty(), "{row}: {:?}", check(&f));
    }

    // Their shapes; and a line alone does nothing to make the row do.
    for (from, to) in [
        ("effects = [0x6F002369, 0x6F0001F2]", "effects = []"),
        ("effects = [0x6F002369, 0x6F0001F2]", "effects = 0x6F002369"),
        ("camp = \"beetles@77B7\", ", ""),
        ("camp = \"beetles@77B7\"", "camp = 3"),
        (" }\neffects_here", ", more = 1 }\neffects_here"),
        ("effects_here = [0x6F001A7C]", "effects_here = []"),
        ("effects_here = [0x6F001A7C]", "effects_here = 0x6F001A7C"),
        (
            "tell = { table = 0x25001F0D, string = 0xBF64A8DB }",
            "tell = 3",
        ),
    ] {
        let mut f = fixture();
        f.insert("town/server/items.toml".into(), ROW.replace(from, to));
        assert!(read(&f).is_err(), "{to}");
    }
    let alone: String = ROW
        .lines()
        .filter(|l| !l.starts_with("effects_"))
        .map(|l| format!("{l}\n"))
        .collect();
    let mut f = fixture();
    f.insert("town/server/items.toml".into(), alone);
    assert!(read(&f).is_err(), "a line alone");
}

#[test]
fn interaction_rows_compile_and_bad_ones_are_problems() {
    use yalain_content::item_rows::{Interaction, On};
    let mut files = fixture();
    files.insert(
        "town/server/items.toml".into(),
        "[[interaction]]\nkey = \"by-class\"\nitem = 0x4700115B\non_class = 4441\ngives = 0x47002224\ngated_gives = 0x4700115B\nprov = { from = \"authored\" }\n\n\
         [[interaction]]\nkey = \"by-template\"\nitem = 0x4700115B\non = 0x47002224\ngives = 0x47002224\ncount = 2\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let db = read(&files).unwrap();
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.items.interactions,
        [
            Interaction {
                item: 0x4700_115B,
                on: On::Class(4441),
                gives: vec![(0x4700_2224, 1)],
                count: 1,
                gated_gives: vec![(0x4700_115B, 1)],
                places: Vec::new(),
                effects_on: None,
                effects_here: Vec::new(),
                tell: None,
            },
            Interaction {
                item: 0x4700_115B,
                on: On::Template(0x4700_2224),
                gives: vec![(0x4700_2224, 1)],
                count: 2,
                gated_gives: Vec::new(),
                places: Vec::new(),
                effects_on: None,
                effects_here: Vec::new(),
                tell: None,
            },
        ],
        "in the rows' order, one when the count is left out"
    );
    assert_eq!(
        (
            t.items.interactions[0].gives_where(true),
            t.items.interactions[0].gives_where(false),
            t.items.interactions[1].gives_where(true),
        ),
        (
            &[(0x4700_115B, 1)][..],
            &[(0x4700_2224, 1)][..],
            &[(0x4700_2224, 1)][..]
        ),
        "a row's gated_gives where the interaction met is for some characters only"
    );
    assert!(
        t.items.given().any(|g| g == 0x4700_2224),
        "what they give is made"
    );

    // A template the install lacks is a problem, the item's, what it is used on or what it gives.
    for field in [
        "item = 0x47009999\non_class = 4441\ngives = 0x47002224",
        "item = 0x4700115B\non = 0x47009999\ngives = 0x47002224",
        "item = 0x4700115B\non_class = 4441\ngives = 0x47009999",
        "item = 0x4700115B\non_class = 4441\ngives = 0x47002224\ngated_gives = 0x47009999",
    ] {
        let mut lost = fixture();
        lost.insert(
            "town/server/items.toml".into(),
            format!("[[interaction]]\nkey = \"lost\"\n{field}\nprov = {{ from = \"authored\" }}\n"),
        );
        let problems = compile(&merge(&read(&lost).unwrap()).unwrap(), &Fake::new()).unwrap_err();
        assert!(
            problems.iter().any(|p| p
                .to_string()
                .contains("template 47009999 is not in the install")),
            "{field}: {problems:?}"
        );
    }

    // One row a key.
    let mut twice = files.clone();
    twice.insert(
        "town/server/more.toml".into(),
        "[[interaction]]\nkey = \"by-class\"\nitem = 0x4700115B\non_class = 4442\ngives = 0x47002224\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(
        check(&twice)
            .iter()
            .any(|p| p.message.contains("set twice")),
        "{:?}",
        check(&twice)
    );

    // Their shapes.
    for bad in [
        "key = \"x\"\nitem = 0x4700115B\ngives = 0x47002224",
        "key = \"x\"\nitem = 0x4700115B\non = 0x47002224\non_class = 4441\ngives = 0x47002224",
        "key = \"x\"\nitem = 0x4700115B\non_class = 4441",
        "key = \"x\"\non_class = 4441\ngives = 0x47002224",
        "item = 0x4700115B\non_class = 4441\ngives = 0x47002224",
        "key = \"x\"\nitem = 0x4700115B\non_class = 4441\ngives = 0x47002224\ncount = 0",
        "key = \"x\"\nitem = 0x4700115B\non_class = 4441\ngives = [0x47002224]",
        "key = \"x\"\nitem = 0x4700115B\non_class = 4441\ngives = 0x47002224\ngated_gives = \"no\"",
    ] {
        let mut f = fixture();
        f.insert(
            "town/server/items.toml".into(),
            format!("[[interaction]]\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&f).is_err(), "{bad}");
    }
}

#[test]
fn interaction_rows_may_name_what_they_make_at_their_object() {
    use yalain_content::effect_rules::Placing;
    let mut files = fixture();
    files.insert(
        "town/server/items.toml".into(),
        "[[interaction]]\nkey = \"cache\"\nitem = 0x4700115B\non = 0x47002224\n\
         places = [{ template = 0x470020B9, lasts = 1200 }, { template = 0x470020BB, offset = [3, -1.5] }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    let db = read(&files).unwrap();
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    let made = &t.items.interactions[0];
    assert!(made.gives.is_empty(), "nothing given with places alone");
    assert_eq!(
        made.places,
        [
            Placing {
                template: 0x4700_20B9,
                offset: [0.0, 0.0],
                lasts: Some(1200),
                name: None,
            },
            Placing {
                template: 0x4700_20BB,
                offset: [3.0, -1.5],
                lasts: None,
                name: None,
            },
        ]
    );

    // A template the install lacks is a problem.
    let mut lost = fixture();
    lost.insert(
        "town/server/items.toml".into(),
        "[[interaction]]\nkey = \"lost\"\nitem = 0x4700115B\non = 0x47002224\n\
         places = [{ template = 0x47009999 }]\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let problems = compile(&merge(&read(&lost).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems.iter().any(|p| p
            .to_string()
            .contains("template 47009999 is not in the install")),
        "{problems:?}"
    );

    // Their shapes.
    for bad in [
        "places = []",
        "places = [{ offset = [0, 1] }]",
        "places = [{ template = 0x470020B9, lasts = 0 }]",
        "places = [{ template = 0x470020B9, offset = [1] }]",
        "places = [{ template = 0x470020B9, count = 2 }]",
        "places = 0x470020B9",
    ] {
        let mut f = fixture();
        f.insert(
            "town/server/items.toml".into(),
            format!(
                "[[interaction]]\nkey = \"x\"\nitem = 0x4700115B\non = 0x47002224\n{bad}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        assert!(read(&f).is_err(), "{bad}");
    }
}

#[test]
fn rows_giving_one_of_several_items_compile_and_bad_ones_are_problems() {
    let mut files = fixture();
    files.insert(
        "town/server/items.toml".into(),
        "[[interaction]]\nkey = \"fortune\"\nitem = 0x4700115B\non_class = 4441\n\
         gives_one_of = [{ template = 0x47002224, weight = 1 }, { template = 0x470020B9, weight = 1 }]\n\
         gated_gives_one_of = [{ template = 0x4700115B, weight = 3 }, { template = 0x470020BB, weight = 1 }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "xp = 40\ngives = [0x470020B9]\n",
        "xp = 40\ngives = [0x470020B9]\ngives_one_of = [{ template = 0x47002224, weight = 2 }, { template = 0x4700115B, weight = 1 }]\n",
    );
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\nkey = \"gem\"\nto = 0x470033D0\nitem = 0x470020BB\n\
         gives_one_of = [{ template = 0x470020B9, weight = 1 }, { template = 0x4700115B, weight = 1 }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    let db = read(&files).unwrap();
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    let made = &t.items.interactions[0];
    assert_eq!(made.gives, [(0x4700_2224, 1), (0x4700_20B9, 1)]);
    assert_eq!(made.gated_gives, [(0x4700_115B, 3), (0x4700_20BB, 1)]);
    assert_eq!(t.items.step_picks.len(), 1);
    let (step, pick) = &t.items.step_picks[0];
    assert_eq!(step.key, "s3");
    assert_eq!(step.gives, [0x4700_20B9], "its own gives kept beside it");
    assert_eq!(pick, &[(0x4700_2224, 2), (0x4700_115B, 1)]);
    assert_eq!(t.items.step_pick(step), Some(&pick[..]));
    assert_eq!(t.items.give_picks.len(), 1);
    let (give, pick) = &t.items.give_picks[0];
    assert!(t.quests.gives.contains(give), "the give itself is served");
    assert_eq!(pick, &[(0x4700_20B9, 1), (0x4700_115B, 1)]);
    let given: Vec<u32> = t.items.given().collect();
    for g in [0x4700_2224, 0x4700_20B9, 0x4700_115B, 0x4700_20BB] {
        assert!(given.contains(&g), "{g:08X} is made");
    }

    // A template the install lacks is a problem.
    let mut lost = files.clone();
    lost.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\nkey = \"gem\"\nto = 0x470033D0\nitem = 0x470020BB\n\
         gives_one_of = [{ template = 0x47009999, weight = 1 }, { template = 0x4700115B, weight = 1 }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    let problems = compile(&merge(&read(&lost).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems.iter().any(|p| p
            .to_string()
            .contains("gives_one_of: template 47009999 is not in the install")),
        "{problems:?}"
    );

    // At least two, each weight above 0, each { template, weight } alone; gives or gives_one_of,
    // not both, and the gated likewise.
    let two = "[{ template = 0x47002224, weight = 1 }, { template = 0x470020B9, weight = 1 }]";
    for bad in [
        "gives_one_of = [{ template = 0x47002224, weight = 1 }]".to_string(),
        "gives_one_of = [{ template = 0x47002224, weight = 0 }, { template = 0x470020B9, weight = 1 }]".into(),
        "gives_one_of = [{ template = 0x47002224 }, { template = 0x470020B9, weight = 1 }]".into(),
        "gives_one_of = [{ template = 0x47002224, weight = 1, count = 2 }, { template = 0x470020B9, weight = 1 }]".into(),
        "gives_one_of = [0x47002224, 0x470020B9]".into(),
        format!("gives = 0x47002224\ngives_one_of = {two}"),
        format!("gives = 0x47002224\ngated_gives = 0x47002224\ngated_gives_one_of = {two}"),
    ] {
        let mut f = fixture();
        f.insert(
            "town/server/items.toml".into(),
            format!(
                "[[interaction]]\nkey = \"x\"\nitem = 0x4700115B\non_class = 4441\n{bad}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        assert!(read(&f).is_err(), "interaction: {bad}");
    }
    let mut f = fixture();
    f.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\nkey = \"gem\"\nto = 0x470033D0\nitem = 0x470020BB\n\
         gives_one_of = [{ template = 0x470020B9, weight = 1 }]\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(read(&f).is_err(), "a give's single pick");
}

#[test]
fn points_bonus_rows_and_kingdom_requirements_compile_and_bad_ones_are_problems() {
    use yalain_content::kingdoms::{kingdom, PointsBonus};
    let mut files = fixture();
    files.insert(
        "town/server/kingdoms.toml".into(),
        "[[points_bonus]]\neffect = 0x6F00188E\nadd = 200\nup_to = 1500\nprov = { from = \"authored\" }\n"
            .into(),
    );
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "update = \"bestow\"\n",
        "update = \"bestow\"\nrequires = [{ kingdom = \"order\" }]\n",
    );
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\nkey = \"gem\"\nto = 0x470033D0\nitem = 0x470020BB\neffects = [0x6F00188E]\n\
         requires = [{ quest = 0x40000016, done = true }, { kingdom = \"dominion\" }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    let db = read(&files).unwrap();
    assert!(db.rows().any(|l| matches!(&l.row, Row::PointsBonus(r)
        if r.effect == 0x6F00_188E && r.add == 200 && r.up_to == 1500)));
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.kingdoms.points.get(&0x6F00_188E),
        Some(&PointsBonus {
            add: 200,
            up_to: 1500
        })
    );
    assert_eq!(t.kingdoms.steps.len(), 1);
    assert_eq!(t.kingdoms.steps[0].1, kingdom::ORDER);
    assert_eq!(t.kingdoms.steps[0].0.trigger, Trigger::Use(0x4700_33D0));
    assert_eq!(t.kingdoms.gives.len(), 1);
    let (give, k) = &t.kingdoms.gives[0];
    assert_eq!(*k, kingdom::DOMINION);
    assert_eq!(
        give.requires,
        [(0x4000_0016, Need::Done)],
        "the quest it requires is kept beside the kingdom"
    );
    assert!(t.quests.gives.contains(give), "the give itself is served");

    // One row an effect.
    let mut twice = files.clone();
    twice.insert(
        "town/server/kingdoms.toml".into(),
        "[[points_bonus]]\neffect = 0x6F00188E\nadd = 200\nup_to = 1500\nprov = { from = \"authored\" }\n\n\
         [[points_bonus]]\neffect = 0x6F00188E\nadd = 250\nup_to = 1750\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let problems = check(&twice);
    assert!(
        problems.iter().any(|p| p.message.contains("set twice")),
        "{problems:?}"
    );

    // An amount above 0 and a cap the points can hold; nothing else.
    for bad in [
        "effect = 0x6F00188E\nadd = 0\nup_to = 1500",
        "effect = 0x6F00188E\nadd = -200\nup_to = 1500",
        "effect = 0x6F00188E\nadd = 2147483648\nup_to = 1500",
        "effect = 0x6F00188E\nadd = 200\nup_to = 2147483648",
        "effect = 0x6F00188E\nadd = 200",
        "add = 200\nup_to = 1500",
        "effect = 0x6F00188E\nadd = 200\nup_to = 1500\nlasts = 3",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/kingdoms.toml".into(),
            format!("[[points_bonus]]\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&f).is_err(), "{bad}");
    }

    // A kingdom by its word, one at most, alone in its table; a give's requires names no event.
    for bad in [
        "requires = [{ kingdom = \"elves\" }]",
        "requires = [{ kingdom = 2 }]",
        "requires = [{ kingdom = \"order\" }, { kingdom = \"shadow\" }]",
        "requires = [{ kingdom = \"order\", quest = 0x40000016 }]",
        "requires = [{ event = \"fair\" }]",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/gives/470033D0.toml".into(),
            format!(
                "[[give]]\nkey = \"gem\"\nto = 0x470033D0\nitem = 0x470020BB\n{bad}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        let problems = check(&f);
        assert!(
            problems.iter().any(|p| p.message.contains("requires")),
            "{bad}: {problems:?}"
        );
    }
    let mut f = files.clone();
    edit(
        &mut f,
        "town/server/quests/40000088.toml",
        "requires = [{ kingdom = \"order\" }]",
        "requires = [{ kingdom = \"elves\" }]",
    );
    assert!(read(&f).is_err(), "a step's unknown kingdom");
}

/// A kingdom's join row compiles to what the kingdom's shrines ask, by the kingdom; one row a
/// kingdom; a kingdom by its word, a level from 0, and costs whose levels rise from 0.
#[test]
fn kingdom_join_rows_compile_by_kingdom_and_bad_ones_are_problems() {
    use yalain_content::kingdoms::{kingdom, Join};
    let row = "[[kingdom_join]]\nkingdom = \"neutral\"\nleast_level = 10\nwait = 60\n\
               costs = [{ from = 0, gold = 0 }, { from = 21, gold = 15000 }]\n\
               prov = { from = \"authored\" }\n\n\
               [[kingdom_join]]\nkingdom = \"order\"\nsworn_refused = true\n\
               prov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/kingdoms.toml".into(), row.into());
    let db = read(&files).unwrap();
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    let neutral = Join {
        least_level: 10,
        sworn_refused: false,
        wait: 60,
        costs: vec![(0, 0), (21, 15_000)],
    };
    assert_eq!(t.kingdoms.joins.get(&kingdom::NEUTRAL), Some(&neutral));
    assert_eq!(neutral.cost(20), 0);
    assert_eq!(neutral.cost(21), 15_000);
    assert_eq!(
        t.kingdoms.joins.get(&kingdom::ORDER),
        Some(&Join {
            sworn_refused: true,
            ..Join::default()
        }),
        "what a row leaves out asks nothing"
    );
    assert_eq!(t.kingdoms.joins.len(), 2);

    // One row a kingdom.
    let mut twice = files.clone();
    twice.insert(
        "town/server/kingdoms.toml".into(),
        format!("{row}\n[[kingdom_join]]\nkingdom = \"order\"\nprov = {{ from = \"authored\" }}\n"),
    );
    let problems = check(&twice);
    assert!(
        problems.iter().any(|p| p.message.contains("set twice")),
        "{problems:?}"
    );

    for bad in [
        "kingdom = \"elves\"",
        "kingdom = 2",
        "least_level = 10",
        "kingdom = \"order\"\nleast_level = -1",
        "kingdom = \"order\"\ncosts = [{ from = 10, gold = 0 }]",
        "kingdom = \"order\"\ncosts = [{ from = 0, gold = 0 }, { from = 0, gold = 5 }]",
        "kingdom = \"order\"\ncosts = [{ from = 0, gold = -5 }]",
        "kingdom = \"order\"\ncosts = [{ from = 0, cost = 5 }]",
        "kingdom = \"order\"\nwait = -1",
        "kingdom = \"order\"\nlasts = 3",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/kingdoms.toml".into(),
            format!("[[kingdom_join]]\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&f).is_err(), "{bad}");
    }
}

/// An away regeneration row compiles to what its vital regains while its character is away, by
/// the vital; one row a vital; a vital by its word, and seconds and points above 0.
#[test]
fn away_regen_rows_compile_by_vital_and_bad_ones_are_problems() {
    use yalain_content::vitals::{AwayRegen, Vital};
    let row = "[[away_regen]]\nvital = \"focus\"\nevery = 600\npoints = 1\n\
               prov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/vitals.toml".into(), row.into());
    let db = read(&files).unwrap();
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    let focus = AwayRegen {
        every: 600,
        points: 1,
    };
    assert_eq!(t.content.away_regen.of(Vital::Focus), Some(focus));
    assert_eq!(t.content.away_regen.of(Vital::Health), None);
    assert_eq!(t.content.away_regen.by_vital.len(), 1);
    assert_eq!(
        (focus.after(599.9), focus.after(600.0), focus.after(1250.0)),
        (0, 1, 2)
    );

    // One row a vital.
    let mut twice = files.clone();
    twice.insert(
        "town/server/vitals.toml".into(),
        format!(
            "{row}\n[[away_regen]]\nvital = \"focus\"\nevery = 60\npoints = 2\n\
             prov = {{ from = \"authored\" }}\n"
        ),
    );
    let problems = check(&twice);
    assert!(
        problems.iter().any(|p| p.message.contains("set twice")),
        "{problems:?}"
    );

    for bad in [
        "vital = \"mana\"\nevery = 600\npoints = 1",
        "every = 600\npoints = 1",
        "vital = \"focus\"\npoints = 1",
        "vital = \"focus\"\nevery = 600",
        "vital = \"focus\"\nevery = 0\npoints = 1",
        "vital = \"focus\"\nevery = 600\npoints = 0",
        "vital = \"focus\"\nevery = -600\npoints = 1",
        "vital = \"focus\"\nevery = 600\npoints = 1\nlasts = 3",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/vitals.toml".into(),
            format!("[[away_regen]]\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&f).is_err(), "{bad}");
    }
}

/// An oath row compiles to the world's terms for an oath of allegiance: a least level from 1 and a
/// rank from 1 to 10, either left out asking nothing; a world with no row asks nothing; one row a
/// world.
#[test]
fn allegiance_oath_rows_compile_to_the_worlds_terms_and_bad_ones_are_problems() {
    use yalain_content::allegiance::Oath;
    let files = fixture();
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.content.allegiance_oath,
        Oath::default(),
        "no row: nothing asked"
    );
    for (fields, oath) in [
        (
            "least_level = 5\nrank_at_most = 3",
            Oath {
                least_level: Some(5),
                rank_at_most: Some(3),
            },
        ),
        (
            "rank_at_most = 10",
            Oath {
                least_level: None,
                rank_at_most: Some(10),
            },
        ),
        ("", Oath::default()),
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/allegiance.toml".into(),
            format!("[[allegiance_oath]]\n{fields}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(check(&f).is_empty(), "{fields}: {:?}", check(&f));
        let t = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap();
        assert_eq!(t.content.allegiance_oath, oath, "{fields}");
    }
    let mut twice = files.clone();
    twice.insert(
        "town/server/allegiance.toml".into(),
        "[[allegiance_oath]]\nleast_level = 5\nprov = { from = \"authored\" }\n\
         [[allegiance_oath]]\nleast_level = 6\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let problems = check(&twice);
    assert!(
        problems.iter().any(|p| p.message.contains("set twice")),
        "{problems:?}"
    );
    for bad in [
        "least_level = 0",
        "least_level = -2",
        "rank_at_most = 0",
        "rank_at_most = 11",
        "least_level = \"five\"",
        "least_rank = 3",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/allegiance.toml".into(),
            format!("[[allegiance_oath]]\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&f).is_err(), "{bad}");
    }
}

/// A consignments row compiles to how many consignments a player holds at a broker, from 0; a
/// world with no row, or the number left out, sets none; one row a world.
#[test]
fn consignments_rows_compile_to_the_number_a_player_holds_at_a_broker_and_bad_ones_are_problems() {
    use yalain_content::consignments::Consignments;
    let files = fixture();
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.content.consignments,
        Consignments::default(),
        "no row: none set"
    );
    for (fields, at_a_broker) in [
        ("at_a_broker = 3", Some(3)),
        ("at_a_broker = 0", Some(0)),
        ("", None),
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/stores.toml".into(),
            format!("[[consignments]]\n{fields}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(check(&f).is_empty(), "{fields}: {:?}", check(&f));
        let t = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap();
        assert_eq!(
            t.content.consignments,
            Consignments { at_a_broker },
            "{fields}"
        );
    }
    let mut twice = files.clone();
    twice.insert(
        "town/server/stores.toml".into(),
        "[[consignments]]\nat_a_broker = 3\nprov = { from = \"authored\" }\n\
         [[consignments]]\nat_a_broker = 4\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let problems = check(&twice);
    assert!(
        problems.iter().any(|p| p.message.contains("set twice")),
        "{problems:?}"
    );
    for bad in [
        "at_a_broker = -1",
        "at_a_broker = \"three\"",
        "per_broker = 3",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/stores.toml".into(),
            format!("[[consignments]]\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&f).is_err(), "{bad}");
    }
}

#[test]
fn craft_skill_requirements_compile_beside_their_steps_and_gives_and_bad_ones_are_problems() {
    use yalain_content::crafts::CraftGate;
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "update = \"bestow\"\n",
        "update = \"bestow\"\nrequires = [{ craft = 0x6F000695, at_least = 200 }]\n",
    );
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\nkey = \"gem\"\nto = 0x470033D0\nitem = 0x470020BB\neffects = [0x6F00188E]\n\
         requires = [{ quest = 0x40000016, done = true }, { craft = [0x6F000691, 0x6F000693], at_least = 100 }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    let db = read(&files).unwrap();
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    let gates = &t.content.craft_gates;
    assert_eq!(gates.steps.len(), 1);
    assert_eq!(gates.steps[0].0.trigger, Trigger::Use(0x4700_33D0));
    assert_eq!(
        gates.steps[0].1,
        CraftGate {
            skills: vec![0x6F00_0695],
            at_least: 200
        }
    );
    assert!(
        t.quests.steps.contains(&gates.steps[0].0),
        "the step itself is served"
    );
    assert_eq!(gates.gives.len(), 1);
    let (give, gate) = &gates.gives[0];
    assert_eq!(
        *gate,
        CraftGate {
            skills: vec![0x6F00_0691, 0x6F00_0693],
            at_least: 100
        }
    );
    assert_eq!(
        give.requires,
        [(0x4000_0016, Need::Done)],
        "the quest it requires is kept beside the craft skill"
    );
    assert!(t.quests.gives.contains(give), "the give itself is served");

    // A skill or a list of them and a level above 0, alone in their table.
    for bad in [
        "requires = [{ craft = 0x6F000695 }]",
        "requires = [{ craft = 0x6F000695, at_least = 0 }]",
        "requires = [{ craft = [], at_least = 200 }]",
        "requires = [{ craft = \"armor\", at_least = 200 }]",
        "requires = [{ craft = 0x6F000695, at_least = 200, below = 300 }]",
        "requires = [{ craft = 0x6F000695, at_least = 200, quest = 0x40000016 }]",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/gives/470033D0.toml".into(),
            format!(
                "[[give]]\nkey = \"gem\"\nto = 0x470033D0\nitem = 0x470020BB\n{bad}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        let problems = check(&f);
        assert!(
            problems.iter().any(|p| p.message.contains("requires")),
            "{bad}: {problems:?}"
        );
    }
}

#[test]
fn hero_requirements_compile_beside_their_steps_and_gives() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "update = \"bestow\"\n",
        "update = \"bestow\"\n\
         requires = [{ hero = true }]\n",
    );
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\n\
         key = \"medal\"\n\
         to = 0x470033D0\n\
         item = 0x470020BB\n\
         requires = [{ quest = 0x40000016, done = true }, { hero = true }]\n\
         prov = { from = \"authored\" }\n\
         \n\
         [[give]]\n\
         key = \"plain\"\n\
         to = 0x470033D0\n\
         item = 0x470020B9\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let gates = &t.content.hero_gates;
    assert_eq!(gates.steps.len(), 1);
    assert_eq!(gates.steps[0].trigger, Trigger::Use(0x4700_33D0));
    assert!(
        t.quests.steps.contains(&gates.steps[0]),
        "the step itself is served"
    );
    assert_eq!(gates.gives.len(), 1, "only the give for heroes");
    let give = &gates.gives[0];
    assert_eq!(give.item, Some(0x4700_20BB));
    assert_eq!(
        give.requires,
        [(0x4000_0016, Need::Done)],
        "the quest it requires is kept beside the hero"
    );
    assert!(t.quests.gives.contains(give), "the give itself is served");
    assert!(
        t.content.untraining_gates.is_empty(),
        "nothing else is gated"
    );

    // `true` alone in its table.
    for bad in [
        "requires = [{ hero = false }]",
        "requires = [{ hero = 1 }]",
        "requires = [{ hero = true, quest = 0x40000016 }]",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/gives/470033D0.toml".into(),
            format!(
                "[[give]]\n\
                 key = \"medal\"\n\
                 to = 0x470033D0\n\
                 item = 0x470020BB\n\
                 {bad}\n\
                 prov = {{ from = \"authored\" }}\n"
            ),
        );
        let problems = check(&f);
        assert!(
            problems.iter().any(|p| p.message.contains("requires")),
            "{bad}: {problems:?}"
        );
    }
}

#[test]
fn never_completed_requirements_compile_on_steps_and_gives() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "update = \"bestow\"\n",
        "update = \"bestow\"\n\
         requires = [{ quest = 0x40000016, done = false }]\n",
    );
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\n\
         key = \"medal\"\n\
         to = 0x470033D0\n\
         item = 0x470020BB\n\
         requires = [{ quest = 0x40000016, done = false }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let step = t
        .quests
        .steps
        .iter()
        .find(|s| s.quest == 0x4000_0088 && s.trigger == Trigger::Use(0x4700_33D0))
        .expect("the step");
    assert_eq!(step.requires, [(0x4000_0016, Need::NeverDone)]);
    let give = t
        .quests
        .gives
        .iter()
        .find(|g| g.item == Some(0x4700_20BB))
        .expect("the give");
    assert_eq!(give.requires, [(0x4000_0016, Need::NeverDone)]);

    // A boolean, alone beside its quest.
    for bad in [
        "requires = [{ quest = 0x40000016, done = 0 }]",
        "requires = [{ quest = 0x40000016, done = false, free = true }]",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/gives/470033D0.toml".into(),
            format!(
                "[[give]]\n\
                 key = \"medal\"\n\
                 to = 0x470033D0\n\
                 item = 0x470020BB\n\
                 {bad}\n\
                 prov = {{ from = \"authored\" }}\n"
            ),
        );
        let problems = check(&f);
        assert!(
            problems.iter().any(|p| p.message.contains("requires")),
            "{bad}: {problems:?}"
        );
    }
}

#[test]
fn fight_requirements_compile_with_their_camps_rows_beside_their_steps_and_gives() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "update = \"bestow\"\n",
        "update = \"bestow\"\n\
         requires = [{ fought = \"beetles\" }]\n",
    );
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\n\
         key = \"medal\"\n\
         to = 0x470033D0\n\
         item = 0x470020BB\n\
         requires = [{ fought = \"beetles@77B7\" }]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let row = t
        .spawns
        .camps
        .iter()
        .position(|c| c.id == "beetles")
        .map(|r| u32::try_from(r).unwrap())
        .unwrap();
    let gates = &t.content.fought_gates;
    assert_eq!(gates.steps.len(), 1);
    assert_eq!(gates.steps[0].0.trigger, Trigger::Use(0x4700_33D0));
    assert_eq!(gates.steps[0].1, [row]);
    assert!(t.quests.steps.contains(&gates.steps[0].0));
    assert_eq!(gates.gives.len(), 1);
    assert_eq!(gates.gives[0].0.item, Some(0x4700_20BB));
    assert_eq!(gates.gives[0].1, [row]);
    assert!(t.quests.gives.contains(&gates.gives[0].0));

    // A camp the world serves, named alone in its table.
    let mut f = files.clone();
    edit(
        &mut f,
        "town/server/quests/40000088.toml",
        "fought = \"beetles\"",
        "fought = \"wasps\"",
    );
    let problems: Vec<String> = check(&f).iter().map(ToString::to_string).collect();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("requires: no camp wasps")),
        "{problems:?}"
    );
    for bad in [
        "requires = [{ fought = 3 }]",
        "requires = [{ fought = \"beetles\", quest = 0x40000016 }]",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/gives/470033D0.toml".into(),
            format!(
                "[[give]]\n\
                 key = \"medal\"\n\
                 to = 0x470033D0\n\
                 item = 0x470020BB\n\
                 {bad}\n\
                 prov = {{ from = \"authored\" }}\n"
            ),
        );
        let problems = check(&f);
        assert!(
            problems.iter().any(|p| p.message.contains("requires")),
            "{bad}: {problems:?}"
        );
    }
}

#[test]
fn untraining_requirements_compile_beside_their_steps_and_gives_and_an_effect_rule_may_finish_one()
{
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "update = \"bestow\"\n",
        "update = \"bestow\"\nrequires = [{ untraining = true }]\n",
    );
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\nkey = \"token\"\nto = 0x470033D0\nitem = 0x470020BB\nwants = 1\neffects = [0x6F00248D]\n\
         requires = [{ quest = 0x40000016, done = true }, { untraining = true }]\n\
         prov = { from = \"authored\" }\n\n\
         [[give]]\nkey = \"plain\"\nto = 0x470033D0\nitem = 0x470020B9\nprov = { from = \"authored\" }\n"
            .into(),
    );
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F00248D\nuntrains = true\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let gates = &t.content.untraining_gates;
    assert_eq!(gates.steps.len(), 1);
    assert_eq!(gates.steps[0].trigger, Trigger::Use(0x4700_33D0));
    assert!(
        t.quests.steps.contains(&gates.steps[0]),
        "the step itself is served"
    );
    assert_eq!(gates.gives.len(), 1, "only the give that waits on one");
    let give = &gates.gives[0];
    assert_eq!(give.item, Some(0x4700_20BB));
    assert_eq!(
        give.requires,
        [(0x4000_0016, Need::Done)],
        "the quest it requires is kept beside the untraining"
    );
    assert!(t.quests.gives.contains(give), "the give itself is served");
    assert_eq!(
        t.effect_rules.untrains,
        std::collections::BTreeSet::from([0x6F00_248D])
    );

    // `true` alone in its table.
    for bad in [
        "requires = [{ untraining = false }]",
        "requires = [{ untraining = 1 }]",
        "requires = [{ untraining = true, quest = 0x40000016 }]",
    ] {
        let mut f = files.clone();
        f.insert(
            "town/server/gives/470033D0.toml".into(),
            format!(
                "[[give]]\nkey = \"token\"\nto = 0x470033D0\nitem = 0x470020BB\n{bad}\nprov = {{ from = \"authored\" }}\n"
            ),
        );
        let problems = check(&f);
        assert!(
            problems.iter().any(|p| p.message.contains("requires")),
            "{bad}: {problems:?}"
        );
    }
    // An effect named by its name alone can only place something.
    let mut f = files.clone();
    f.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = \"Eff_FinishIt\"\nuntrains = true\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(read(&f).is_err(), "a name with no saved state");
}

#[test]
fn treasure_values_compile_by_level_and_bad_ones_are_problems() {
    let with = |rows: &str| {
        let mut files = fixture();
        let path = files
            .keys()
            .find(|k| k.ends_with("loot.toml"))
            .expect("loot rows")
            .clone();
        let text = files.get(&path).expect("read").clone();
        files.insert(path, format!("{text}\n{rows}"));
        files
    };
    let good = "[[treasure_value]]\nlevel = 3\nvalues = [4, 4, 9]\nprov = { from = \"authored\" }\n\n[[treasure_value]]\nlevel = 7\nvalues = [20]\nprov = { from = \"authored\" }\n";
    let files = with(good);
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.loot.values.get(&3), Some(&vec![4, 4, 9]), "as given");
    assert_eq!(t.loot.values_at(3), [4, 4, 9]);
    assert_eq!(t.loot.values_at(5), [4, 4, 9], "the lower of two as near");
    assert_eq!(t.loot.values_at(6), [20], "the nearest");
    assert_eq!(t.loot.values_at(90), [20], "the nearest, above all");
    assert_eq!(
        yalain_content::LootTable::from_text(&t.loot.to_text()).unwrap(),
        t.loot,
        "it reads back as written"
    );
    for (rows, says) in [
        (good.replace("values = [20]", "values = []"), "a list of at least one value"),
        (good.replace("values = [20]", "values = [-1]"), "a list of values"),
        (good.replace("level = 7\n", ""), "level"),
        (
            format!("{good}\n[[treasure_value]]\nlevel = 7\nvalues = [21]\nprov = {{ from = \"authored\" }}\n"),
            "treasure_value 7",
        ),
    ] {
        let files = with(&rows);
        let problems: Vec<String> = check(&files)
            .iter()
            .map(ToString::to_string)
            .chain(
                read(&files)
                    .ok()
                    .and_then(|r| merge(&r).err())
                    .into_iter()
                    .flatten()
                    .map(|p| p.to_string()),
            )
            .collect();
        assert!(
            problems.iter().any(|p| p.contains(says)),
            "{says}: {problems:?}"
        );
    }
}

#[test]
fn corpse_finds_compile_with_their_gates_and_bands_and_bad_ones_are_problems() {
    let with = |rows: &str| {
        let mut files = fixture();
        let path = files
            .keys()
            .find(|k| k.ends_with("loot.toml"))
            .expect("loot rows")
            .clone();
        let text = files.get(&path).expect("read").clone();
        files.insert(path, format!("{text}\n{rows}"));
        files
    };
    let good = "[[corpse_find]]\nkey = \"stones\"\nchance = 0.25\nnever = \"NPC_NeverDropStones\"\nbelow_killer = 1\nbands = [{ from = 0, items = [0x47002224] }, { from = 25, items = [0x4700115B, 0x47002224] }]\nprov = { from = \"authored\" }\n\n[[corpse_find]]\nkey = \"tokens\"\nchance = 0.5\nleast_level = 42\nhero_cap = true\nbands = [{ from = 0, items = [0x4700115B] }]\nprov = { from = \"authored\" }\n";
    let files = with(good);
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let [stones, tokens] = &t.loot.finds[..] else {
        panic!("two finds: {:?}", t.loot.finds);
    };
    assert_eq!(
        (stones.key.as_str(), stones.chance, stones.never.as_deref()),
        ("stones", 0.25, Some("NPC_NeverDropStones"))
    );
    assert_eq!(
        (stones.below_killer, stones.least_level, stones.hero_cap),
        (Some(1), None, false)
    );
    assert_eq!(stones.band(24), [0x4700_2224], "below the second band");
    assert_eq!(stones.band(25), [0x4700_115B, 0x4700_2224], "from it");
    assert_eq!(
        (tokens.least_level, tokens.below_killer, tokens.hero_cap),
        (Some(42), None, true)
    );
    assert_eq!(
        yalain_content::LootTable::from_text(&t.loot.to_text()).unwrap(),
        t.loot,
        "it reads back as written"
    );
    let bad = |rows: &str| -> Vec<String> {
        let files = with(rows);
        check(&files)
            .iter()
            .map(ToString::to_string)
            .chain(
                read(&files)
                    .ok()
                    .and_then(|r| merge(&r).err())
                    .into_iter()
                    .flatten()
                    .map(|p| p.to_string()),
            )
            .collect()
    };
    for (rows, says) in [
        (good.replace("chance = 0.25", "chance = 0"), "a chance is a number above 0"),
        (
            good.replace("{ from = 0, items = [0x47002224] }, ", ""),
            "levels rising from 0",
        ),
        (good.replace("items = [0x4700115B] }", "items = [] }"), "bands"),
        (
            format!("{good}\n[[corpse_find]]\nkey = \"tokens\"\nchance = 0.1\nbands = [{{ from = 0, items = [0x4700115B] }}]\nprov = {{ from = \"authored\" }}\n"),
            "corpse_find tokens",
        ),
    ] {
        let problems = bad(&rows);
        assert!(
            problems.iter().any(|p| p.contains(says)),
            "{says}: {problems:?}"
        );
    }
    let unknown = with(&good.replace("0x4700115B, 0x47002224", "0x4700115B, 0x47009999"));
    let problems = compile(&merge(&read(&unknown).unwrap()).unwrap(), &Fake::new())
        .err()
        .unwrap_or_default();
    assert!(
        problems.iter().any(|p| p
            .to_string()
            .contains("template 47009999 is not in the install")),
        "{problems:?}"
    );
}

#[test]
fn treasure_units_compile_by_least_level_and_bad_ones_are_problems() {
    let with = |rows: &str| {
        let mut files = fixture();
        let path = files
            .keys()
            .find(|k| k.ends_with("loot.toml"))
            .expect("loot rows")
            .clone();
        let text = files.get(&path).expect("read").clone();
        files.insert(path, format!("{text}\n{rows}"));
        files
    };
    let good = "[[treasure_unit]]\nleast = 1\nlow = 1\nhigh = 2\nprov = { from = \"authored\" }\n\n[[treasure_unit]]\nleast = 11\nlow = 4\nhigh = 6\nprov = { from = \"authored\" }\n";
    let files = with(good);
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.loot.units.get(&11), Some(&(4, 6)), "as given");
    assert_eq!(t.loot.unit_at(10), Some((1, 2)), "below the second");
    assert_eq!(t.loot.unit_at(11), Some((4, 6)), "from it");
    assert_eq!(t.loot.unit_at(90), Some((4, 6)), "the last, above all");
    assert_eq!(t.loot.unit_at(0), Some((1, 2)), "the first, below all");
    assert_eq!(
        yalain_content::LootTable::from_text(&t.loot.to_text()).unwrap(),
        t.loot,
        "it reads back as written"
    );
    for (rows, says) in [
        (good.replace("high = 6", "high = 3"), "a unit is from a least level of 1 up"),
        (good.replace("low = 1\n", "low = 0\n"), "a unit is from a least level of 1 up"),
        (good.replace("least = 1\n", "least = 0\n"), "a unit is from a least level of 1 up"),
        (
            format!("{good}\n[[treasure_unit]]\nleast = 11\nlow = 5\nhigh = 5\nprov = {{ from = \"authored\" }}\n"),
            "treasure_unit 11",
        ),
    ] {
        let files = with(&rows);
        let problems: Vec<String> = check(&files)
            .iter()
            .map(ToString::to_string)
            .chain(
                read(&files)
                    .ok()
                    .and_then(|r| merge(&r).err())
                    .into_iter()
                    .flatten()
                    .map(|p| p.to_string()),
            )
            .collect();
        assert!(
            problems.iter().any(|p| p.contains(says)),
            "{says}: {problems:?}"
        );
    }
}

/// The treasure numbers written as `[[treasure_rules]]` and `[[treasure_sort]]` rows, each weighted
/// list in its order.
fn treasure_rows(t: &yalain_content::treasure_tables::TreasureTables) -> String {
    use std::fmt::Write as _;
    use yalain_content::treasure_tables::Sort;
    let floats = |xs: &[f32]| {
        let v: Vec<String> = xs.iter().map(|x| format!("{x:?}")).collect();
        format!("[{}]", v.join(", "))
    };
    let r = &t.rules;
    let mut out = String::new();
    let _ = write!(
        out,
        "[[treasure_rules]]\nabove_base = {}\nmost_level = {}\nlore = {{ above = {}, from = {}, to = {} }}\npotion_tiers = {:?}\npotion_spellcraft = [{:?}, {:?}]\nlook = {{ glow_most = {:?}, round_chance = {:?}, round_from = {:?}, round_tenths = {} }}\nprov = {{ from = \"authored\" }}\n",
        floats(&r.above_base),
        r.most_level,
        r.lore.above,
        r.lore.from,
        r.lore.to,
        r.potion_tiers,
        r.potion_spellcraft.0,
        r.potion_spellcraft.1,
        r.look.glow_most,
        r.look.round_chance,
        r.look.round_from,
        r.look.round_tenths,
    );
    if let Some(w) = &r.above_base_override {
        let at = out.find("most_level").expect("its rules row");
        out.insert_str(at, &format!("above_base_override = {}\n", floats(w)));
    }
    for sort in Sort::ALL {
        let s = t.sort(sort);
        let _ = write!(
            out,
            "\n[[treasure_sort]]\nsort = \"{}\"\ncounts = [",
            sort.name()
        );
        let bands: Vec<String> = s
            .counts
            .iter()
            .map(|b| format!("{{ from = {}, weights = {} }}", b.from, floats(&b.weights)))
            .collect();
        let _ = writeln!(out, "{}]", bands.join(", "));
        if let Some((lo, hi)) = s.damage_share {
            let _ = writeln!(out, "damage_share = [{lo:?}, {hi:?}]");
        }
        if !s.damage_scale.is_empty() {
            let points: Vec<String> = s
                .damage_scale
                .iter()
                .map(|(l, x)| format!("[{l}, {x:?}]"))
                .collect();
            let _ = writeln!(out, "damage_scale = [{}]", points.join(", "));
        }
        if !s.vigor.is_empty() {
            let bands: Vec<String> = s
                .vigor
                .iter()
                .map(|b| {
                    let every = b
                        .every
                        .map(|e| format!(", every = {e}"))
                        .unwrap_or_default();
                    format!(
                        "{{ from = {}, least = {}, most = {}{every} }}",
                        b.from, b.least, b.most
                    )
                })
                .collect();
            let _ = writeln!(out, "vigor = [{}]", bands.join(", "));
        }
        if let Some((lo, hi)) = s.span {
            let _ = writeln!(out, "span = [{lo:?}, {hi:?}]");
        }
        if let Some(d) = &s.delays {
            let _ = writeln!(
                out,
                "delays = {{ from = {}, weights = {} }}",
                d.from,
                floats(&d.weights)
            );
        }
        if !s.rating_share.is_empty() {
            let points: Vec<String> = s
                .rating_share
                .iter()
                .map(|(l, x)| format!("[{l}, {x:?}]"))
                .collect();
            let _ = writeln!(out, "rating_share = [{}]", points.join(", "));
            let _ = writeln!(out, "rating_spread = {:?}", s.rating_spread);
            let _ = writeln!(out, "slot_chance = {:?}", s.slot_chance);
        }
        let _ = writeln!(out, "prov = {{ from = \"authored\" }}");
    }
    out
}

/// The words, looks and potions written as `[[treasure_word]]`, `[[treasure_look]]` and
/// `[[treasure_potion]]` rows, words and potions with their order.
fn treasure_text_rows(t: &yalain_content::treasure_tables::TreasureTables) -> String {
    use std::fmt::Write as _;
    use yalain_content::treasure_tables::{Sort, POTION_KINDS};
    let floats = |xs: &[f32]| {
        let v: Vec<String> = xs.iter().map(|x| format!("{x:?}")).collect();
        format!("[{}]", v.join(", "))
    };
    let mut out = String::new();
    for sort in Sort::ALL {
        for (order, w) in t.sort(sort).words.iter().enumerate() {
            let _ = writeln!(
                out,
                "[[treasure_word]]\nsort = \"{}\"\norder = {order}\nword = {:#010x}\ndelays = [{}, {}]\nweights = {}\nprov = {{ from = \"authored\" }}\n",
                sort.name(),
                w.word,
                w.delays.0,
                w.delays.1,
                floats(&w.weights)
            );
        }
    }
    for l in &t.looks {
        let keys: Vec<String> = l
            .keys
            .iter()
            .map(|(k, m)| format!("{{ key = {k:#010x}, most = {m:?} }}"))
            .collect();
        let _ = writeln!(
            out,
            "[[treasure_look]]\ntemplate = {:#010x}\ntable = {:#010x}\nkeys = [{}]\nprov = {{ from = \"authored\" }}\n",
            l.template,
            l.table,
            keys.join(", ")
        );
    }
    for sort in Sort::ALL {
        for (order, f) in t.sort(sort).families.iter().enumerate() {
            let when = match f.when {
                yalain_content::treasure_effects::When::Permanent => "permanent",
                yalain_content::treasure_effects::When::Equipped => "equipped",
                yalain_content::treasure_effects::When::Hit => "hit",
            };
            let tiers: Vec<String> = f
                .tiers
                .iter()
                .map(|x| {
                    let mut one = format!(
                        "{{ least = {}, state = {:#010x}, chance = {:?}, glow = {:?}",
                        x.least, x.state, x.chance, x.glow
                    );
                    if x.puts_on != 0 {
                        let _ = write!(one, ", puts_on = {:#010x}", x.puts_on);
                    }
                    if let Some((_, p)) = t.pairs.iter().find(|(a, _)| *a == x.state) {
                        let _ = write!(one, ", pair = {p:#010x}");
                    }
                    if t.unnaming.contains(&x.state) {
                        one.push_str(", named = false");
                    }
                    one.push_str(" }");
                    one
                })
                .collect();
            let _ = writeln!(
                out,
                "[[treasure_family]]\nsort = \"{}\"\norder = {order}\nwhen = \"{when}\"\nweight = {:?}\nby_level = {}\ntiers = [{}]\nprov = {{ from = \"authored\" }}\n",
                sort.name(),
                f.weight,
                f.by_level,
                tiers.join(", ")
            );
        }
    }
    for (order, states) in t.potions.iter().enumerate() {
        let states: Vec<String> = states.iter().map(|s| format!("{s:#010x}")).collect();
        let _ = writeln!(
            out,
            "[[treasure_potion]]\nkind = \"{}\"\norder = {order}\nstates = [{}]\nprov = {{ from = \"authored\" }}\n",
            POTION_KINDS[order],
            states.join(", ")
        );
    }
    out
}

/// The test world with these rows in a file of its town's.
fn with_treasure(rows: &str) -> Files {
    let mut files = fixture();
    files.insert("town/server/treasure.toml".into(), rows.to_string());
    files
}

/// Every problem the check and the merge find.
fn problems_of(files: &Files) -> Vec<String> {
    check(files).iter().map(ToString::to_string).collect()
}

#[test]
fn the_2017_treasure_numbers_written_as_rows_compile_back_to_the_same_tables() {
    use yalain_content::treasure_tables::TreasureTables;
    let defaults = TreasureTables::retail_2017();
    let mut files = with_treasure(&treasure_rows(&defaults));
    files.insert(
        "town/server/treasure_words.toml".into(),
        treasure_text_rows(&defaults),
    );
    assert_eq!(problems_of(&files), Vec::<String>::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(
        !t.warnings.iter().any(|w| w.message.contains("treasure")),
        "every band has a weighted word: {:?}",
        t.warnings
    );
    let (tables, fell_back) = TreasureTables::with_rows(&t.treasure);
    assert_eq!(fell_back, Vec::<&str>::new(), "the world gives every kind");
    assert_eq!(tables, defaults, "the rows are 2017's numbers, exactly");
    // A world with none plays 2017's, and says which kinds it fell back to.
    let t = compile(&merge(&read(&fixture()).unwrap()).unwrap(), &Fake::new()).unwrap();
    let (tables, fell_back) = TreasureTables::with_rows(&t.treasure);
    assert_eq!(
        fell_back,
        [
            "treasure_rules",
            "treasure_sort",
            "treasure_word",
            "treasure_look",
            "treasure_potion",
            "treasure_family"
        ]
    );
    assert_eq!(tables, defaults);
}

#[test]
fn a_worlds_treasure_rows_replace_the_kinds_they_give_whole() {
    use yalain_content::treasure_tables::{Sort, TreasureTables};
    let defaults = TreasureTables::retail_2017();
    let mut own = defaults.clone();
    own.rules.most_level = 40;
    own.rules.above_base = vec![0.0, 1.0];
    own.rules.above_base_override = Some(vec![148.0, 183.0, 60.0]);
    own.weapon.vigor[0].most = 2;
    own.weapon.damage_scale = vec![(50, 1.0), (75, 0.81), (150, 1.07)];
    own.armor.rating_share.push((99, 1.5));
    own.shield.slot_chance = 0.25;
    own.jewelry.counts = vec![yalain_content::treasure_tables::CountBand {
        from: 0,
        weights: vec![1.0, 1.0],
    }];
    let files = with_treasure(&treasure_rows(&own));
    assert_eq!(problems_of(&files), Vec::<String>::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let (tables, _) = TreasureTables::with_rows(&t.treasure);
    assert_eq!(tables, own, "the world's numbers");
    assert_eq!(
        tables.sort(Sort::Weapon).families,
        defaults.sort(Sort::Weapon).families,
        "a sort keeps its families and words"
    );
}

#[test]
fn treasure_rows_that_break_their_rules_are_problems() {
    use yalain_content::treasure_tables::TreasureTables;
    let good = treasure_rows(&TreasureTables::retail_2017());
    assert_eq!(problems_of(&with_treasure(&good)), Vec::<String>::new());
    let shield_at = good.find("sort = \"shield\"").expect("a shield row");
    let without_shield = {
        let start = good[..shield_at]
            .rfind("[[treasure_sort]]")
            .expect("its header");
        let end = good[shield_at..]
            .find("[[treasure_sort]]")
            .map_or(good.len(), |e| shield_at + e);
        format!("{}{}", &good[..start], &good[end..])
    };
    for (rows, says) in [
        (without_shield, "no row of shield"),
        (
            good.replace("above_base = [436.0, 519.0, 220.0, 39.0]", "above_base = [0.0, 0.0]"),
            "above_base: weights",
        ),
        (
            good.replace("most_level = 50", "above_base_override = [0.0, -1.0]\nmost_level = 50"),
            "above_base_override: weights",
        ),
        (
            good.replace("most_level = 50", "above_base_override = 3\nmost_level = 50"),
            "above_base_override",
        ),
        (
            good.replace("potion_tiers = [0, 16, 30, 40, 45]", "potion_tiers = [0, 16, 30, 45, 40]"),
            "potion_tiers",
        ),
        (
            good.replace("potion_tiers = [0, 16, 30, 40, 45]", "potion_tiers = [0, 16, 30, 40]"),
            "the server's own potions have 5 states",
        ),
        (
            good.replace("lore = { above = 51, from = -6, to = -1 }", "lore = { above = 51, from = -1, to = -6 }"),
            "lore: from at most to",
        ),
        (good.replace("most_level = 50", "most_level = 0"), "most_level"),
        (
            good.replace("round_chance = 0.1", "round_chance = 1.5"),
            "look: glow_most",
        ),
        (
            good.replacen("{ from = 0, least = 1, most = 1 }", "{ from = 0, least = 1, most = 1, every = 5 }", 1),
            "vigor: bands",
        ),
        (good.replacen("{ from = 8, least = 3, most = 3 }", "{ from = 8, least = 3, most = 2 }", 1), "vigor: bands"),
        (good.replacen("{ from = 10, weights", "{ from = 9, weights", 0).replacen("counts = [{ from = 0,", "counts = [{ from = 1,", 1), "counts: bands"),
        (
            good.replacen("{ from = 50, weights = [610.0, 64.0, 36.0, 12.0] }", "", 1).replacen(", ]", "]", 1),
            "the server's own words for a weapon are weighted by 6",
        ),
        (good.replacen("damage_share = [0.84, 0.97]", "damage_share = [0.97, 0.84]", 1), "damage_share"),
        (good.replacen("sort = \"jewelry\"", "sort = \"jewelry\"\nspan = [0.25, 0.29]", 1), "span: not a field of a jewelry row"),
        (good.replacen("span = [0.25, 0.29]\n", "", 1), "span: missing: a shield row has it"),
        (good.replacen("sort = \"weapon\"", "sort = \"wand\"", 1), "sort: weapon, armor, shield or jewelry"),
        (good.replacen("rating_share = [[0, 0.75]", "rating_share = [[50, 0.75]", 1), "rating_share"),
        (good.replacen("rating_share = [[0, 0.75]", "rating_share = [[0, 2.5]", 1), "rating_share"),
        (good.replacen("span = [0.25, 0.29]", "span = [0.25, 0.29]\ndamage_scale = [[55, 1.0], [50, 0.9]]", 1), "damage_scale"),
        (good.replacen("span = [0.25, 0.29]", "span = [0.25, 0.29]\ndamage_scale = [[50, 0.0]]", 1), "damage_scale"),
        (good.replacen("sort = \"armor\"", "sort = \"armor\"\ndamage_scale = [[50, 1.0]]", 1), "damage_scale: not a field of a armor row"),
        (good.replacen("slot_chance = 0.5", "slot_chance = 2.0", 1), "slot_chance: from 0 to 1"),
        (format!("{good}\n[[treasure_rules]]\nabove_base = [1.0]\nmost_level = 9\nlore = {{ above = 51, from = -6, to = -1 }}\npotion_tiers = [0, 16, 30, 40, 45]\npotion_spellcraft = [0.0, 100.0]\nlook = {{ glow_most = 0.65, round_chance = 0.1, round_from = 0.1, round_tenths = 4 }}\nprov = {{ from = \"authored\" }}\n"), "treasure_rules"),
    ] {
        let files = with_treasure(&rows);
        let problems: Vec<String> = problems_of(&files);
        assert!(
            problems.iter().any(|p| p.contains(says)),
            "{says}: {problems:?}"
        );
    }
}

#[test]
fn treasure_words_looks_and_potions_that_break_their_rules_are_problems() {
    use yalain_content::treasure_tables::TreasureTables;
    let defaults = TreasureTables::retail_2017();
    let numbers = treasure_rows(&defaults);
    let good = treasure_text_rows(&defaults);
    let files = |numbers: &str, text: &str| {
        let mut f = with_treasure(numbers);
        f.insert("town/server/treasure_words.toml".into(), text.to_string());
        f
    };
    assert_eq!(problems_of(&files(&numbers, &good)), Vec::<String>::new());
    // Counts of three bands with the server's own words: refused; with words of three weights: fine.
    let three = numbers.replacen(
        "{ from = 0, weights = [102.0, 20.0, 0.0, 0.0] }, { from = 10, weights = [267.0, 34.0, 1.0, 1.0] }, { from = 20, weights = [462.0, 43.0, 7.0, 1.0] }, ",
        "",
        1,
    );
    assert_ne!(three, numbers);
    let three = three.replacen("counts = [{ from = 30,", "counts = [{ from = 0,", 1);
    let problems = problems_of(&with_treasure(&three));
    assert!(
        problems
            .iter()
            .any(|p| p.contains("the server's own words for a weapon are weighted by 6")),
        "{problems:?}"
    );
    let mut weapon_words = String::new();
    for (i, w) in defaults.weapon.words.iter().enumerate() {
        weapon_words.push_str(&format!(
            "[[treasure_word]]\nsort = \"weapon\"\norder = {i}\nword = {:#010x}\ndelays = [{}, {}]\nweights = [1.0, 1.0, 1.0]\nprov = {{ from = \"authored\" }}\n\n",
            w.word, w.delays.0, w.delays.1
        ));
    }
    let f = files(&three, &weapon_words);
    assert_eq!(problems_of(&f), Vec::<String>::new());
    let t = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(
        t.warnings
            .iter()
            .any(|w| w.message.contains("no armor word is weighted")),
        "a sort the world gives no words: {:?}",
        t.warnings
    );
    let first_word = format!("word = {:#010x}", defaults.weapon.words[0].word);
    for (text, says) in [
        (
            good.replacen(
                "weights = [0.0, 136.0, 149.0, 29.0, 0.0, 0.0]",
                "weights = [0.0, 136.0, 149.0, 29.0, 0.0]",
                1,
            ),
            "weights: 5, but a weapon's counts have 6 bands",
        ),
        (
            good.replacen(
                "sort = \"weapon\"\norder = 1\n",
                "sort = \"weapon\"\norder = 0\n",
                1,
            ),
            "order 0: another weapon word has it",
        ),
        (
            good.replacen("sort = \"weapon\"", "sort = \"jewelry\"", 1),
            "sort: weapon, armor or shield",
        ),
        (
            good.replacen(
                &format!("{first_word}\ndelays = [7, 18]"),
                &format!("{first_word}\ndelays = [18, 7]"),
                1,
            ),
            "delays: least at most most",
        ),
        (
            good.replacen(
                "keys = [{ key = 0x41000021, most = 1.0 }]",
                "keys = [{ key = 0x41000021, most = 1.5 }]",
                1,
            ),
            "keys: one to three keys",
        ),
        (
            good.replacen("keys = [{ key = 0x41000021, most = 1.0 }]", "keys = []", 1),
            "keys: one to three keys",
        ),
        (
            good.replacen(
                "order = 0\nstates = [0x700009f7, 0x700009f4, 0x700009f5, 0x700009f8, 0x700009f6]",
                "order = 0\nstates = [0x700009f7, 0x700009f4]",
                1,
            ),
            "states: 2, but the potions have 5 tiers",
        ),
        (
            good.replacen(
                "kind = \"damage-reflected\"\norder = 1",
                "kind = \"damage-reflected\"\norder = 0",
                1,
            ),
            "order 0: another potion has it",
        ),
    ] {
        assert_ne!(text, good, "{says}: the case changes the rows");
        let problems = problems_of(&files(&numbers, &text));
        assert!(
            problems.iter().any(|p| p.contains(says)),
            "{says}: {problems:?}"
        );
    }
}

#[test]
fn treasure_families_that_break_their_rules_are_problems_and_a_dropped_state_is_warned_of() {
    use yalain_content::treasure_tables::TreasureTables;
    let defaults = TreasureTables::retail_2017();
    let good = treasure_text_rows(&defaults);
    let files = |text: &str| {
        let mut f = fixture();
        f.insert("town/server/treasure_words.toml".into(), text.to_string());
        f
    };
    assert_eq!(problems_of(&files(&good)), Vec::<String>::new());
    let first = format!(
        "state = {:#010x}",
        defaults.weapon.families[0].tiers[0].state
    );
    let second = format!(
        "state = {:#010x}",
        defaults.weapon.families[0].tiers[1].state
    );
    for (text, says) in [
        (
            good.replacen("when = \"hit\"", "when = \"struck\"", 1),
            "is not permanent, equipped or hit",
        ),
        (
            good.replacen("order = 1\nwhen", "order = 0\nwhen", 1),
            "treasure_family weapon 0 is set twice",
        ),
        (
            good.replacen(&second, &first, 1),
            "is a tier of another family too",
        ),
        (
            good.replacen("pair = 0x6f00266e", "pair = 0x6f00ffff", 1),
            "is no tier of the world's families",
        ),
        (
            good.replacen("{ least = 16,", "{ least = -1,", 1),
            "tiers: at least one, least from 0",
        ),
        (
            good.replacen("{ least = 16,", "{ least = 99,", 1),
            "a family by level gives its tiers from the lowest",
        ),
        (
            good.replacen("chance = 0.1,", "chance = 1.5,", 1),
            "tiers: at least one",
        ),
        (
            good.replacen("when = \"hit\"", "when = \"permanent\"", 1),
            "puts_on only in a family of effects on what an item hits",
        ),
    ] {
        assert_ne!(text, good, "{says}: the case changes the rows");
        let problems = problems_of(&files(&text));
        assert!(
            problems.iter().any(|p| p.contains(says)),
            "{says}: {problems:?}"
        );
    }
    // A world whose families leave out one of the server's own states is warned of, not refused.
    let start = good.find("[[treasure_family]]").expect("a family");
    let end = good[start + 1..]
        .find("[[treasure_family]]")
        .map_or(good.len(), |e| start + 1 + e);
    let dropped = format!("{}{}", &good[..start], &good[end..]);
    let f = files(&dropped);
    assert_eq!(problems_of(&f), Vec::<String>::new(), "not refused");
    let t = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap();
    let warned: Vec<&str> = t
        .warnings
        .iter()
        .map(|w| w.message.as_str())
        .filter(|m| m.contains("enchantments are in none of the world's families"))
        .collect();
    assert_eq!(warned.len(), 1, "{:?}", t.warnings);
    assert!(
        warned[0].starts_with("[[treasure_family]]: 5 of"),
        "{}",
        warned[0]
    );
    let t = compile(&merge(&read(&files(&good)).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(
        !t.warnings.iter().any(|w| w.message.contains("treasure")),
        "every state kept: {:?}",
        t.warnings
    );
}

#[test]
fn crafting_work_rows_compile_to_map_recipes_totems_and_refinings() {
    use yalain_content::treasure_tables::Sort;
    let mut files = fixture();
    let rows = "[[map_recipes]]\nregion = \"linvak\"\ndrawn = 0x6F00170C\n\
                found = \"Eff_ResetLinvakResetTimers\"\nrecipes = [0x6F00109B, 0x6F001099]\n\
                wait = 300.0\ndeletes = 0x6F001705\nprov = { from = \"authored\" }\n\n\
                [[map_recipes]]\nregion = \"osteth\"\ndrawn = 0x6F00170E\n\
                found = \"Eff_ResetOstethResetTimers\"\nrecipes = [0x6F001091]\n\
                prov = { from = \"authored\" }\n\n\
                [[spellbinding]]\nsort = \"shield\"\ntemplate = 0x4700115B\nword = 0x3B284FFE\n\
                prov = { from = \"authored\" }\n\n\
                [[refining]]\nrecipe = \"SteelRefiningRecipe\"\nproduct = 0x47002224\nfull_at = 150\n\
                start = 34\nprov = { from = \"authored\" }\n\n\
                [[refining]]\nrecipe = \"BrickRefiningRecipe\"\nproduct = 0x47002224\n\
                prov = { from = \"authored\" }\n";
    files.insert("town/server/crafting2.toml".into(), rows.to_string());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let c = &t.crafts;
    let linvak = &c.map_recipes["linvak"];
    assert_eq!(
        (
            linvak.drawn,
            linvak.found.as_str(),
            linvak.recipes.as_slice(),
            linvak.wait
        ),
        (
            0x6F00_170C,
            "Eff_ResetLinvakResetTimers",
            [0x6F00_109B, 0x6F00_1099].as_slice(),
            Some(300.0)
        )
    );
    assert_eq!(c.map_recipes["osteth"].wait, None, "the server's rule");
    assert_eq!(linvak.deletes, Some(0x6F00_1705));
    assert_eq!(c.map_recipes["osteth"].deletes, None, "throws none away");
    assert_eq!(
        c.map_recipes_deleting(0x6F00_1705)
            .map(|m| m.region.as_str()),
        Some("linvak")
    );
    assert_eq!(
        c.map_recipes_drawn(0x6F00_170E).map(|m| m.region.as_str()),
        Some("osteth")
    );
    assert_eq!(c.totem(Sort::Shield).map(|t| t.template), Some(0x4700_115B));
    assert_eq!(c.totem_word(0x4700_115B), Some(0x3B28_4FFE));
    assert_eq!(c.refining["SteelRefiningRecipe"].full_at, Some(150));
    assert_eq!(c.refining["BrickRefiningRecipe"].full_at, None);
    assert_eq!(c.refining["SteelRefiningRecipe"].start, Some(34));
    assert_eq!(c.refining["BrickRefiningRecipe"].start, None);
    assert_eq!(c.refining["BrickRefiningRecipe"].product, 0x4700_2224);
    // Templates the install lacks.
    for (from, said) in [
        (
            "template = 0x4700115B",
            "template: template 47009999 is not in the install",
        ),
        (
            "product = 0x47002224\nfull_at",
            "product: template 47009999 is not in the install",
        ),
    ] {
        let to = from.replace(
            from.split(" = ").nth(1).and_then(|v| v.get(..10)).unwrap(),
            "0x47009999",
        );
        files.insert(
            "town/server/crafting2.toml".into(),
            rows.replacen(from, &to, 1),
        );
        let merged = merge(&read(&files).unwrap()).unwrap();
        let problems = compile(&merged, &Fake::new()).unwrap_err();
        let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
        assert_eq!(messages.len(), 1, "{messages:?}");
        assert!(messages[0].contains(said), "{messages:?}");
    }
    // A sort of weapon, armor or shield; a level from 2; a percent to 100; a wait from 0; recipes, a
    // found effect.
    for (from, to) in [
        ("sort = \"shield\"", "sort = \"jewelry\""),
        ("full_at = 150", "full_at = 1"),
        ("start = 34", "start = 101"),
        ("wait = 300.0", "wait = -1.0"),
        ("recipes = [0x6F001091]", "recipes = []"),
        ("found = \"Eff_ResetOstethResetTimers\"\n", ""),
        (
            "found = \"Eff_ResetOstethResetTimers\"",
            "found = \"not an id!\"",
        ),
        ("word = 0x3B284FFE\n", ""),
    ] {
        assert!(rows.contains(from), "{from}");
        files.insert(
            "town/server/crafting2.toml".into(),
            rows.replacen(from, to, 1),
        );
        assert!(read(&files).is_err(), "{to}");
    }
    // One row a region, a sort, a recipe.
    for twice in [
        "[[spellbinding]]\nsort = \"shield\"\ntemplate = 0x47002224\nword = 1\nprov = { from = \"authored\" }\n",
        "[[refining]]\nrecipe = \"SteelRefiningRecipe\"\nproduct = 0x4700115B\nprov = { from = \"authored\" }\n",
        "[[map_recipes]]\nregion = \"linvak\"\ndrawn = 1\nfound = \"Eff_X\"\nrecipes = [1]\nprov = { from = \"authored\" }\n",
    ] {
        files.insert(
            "town/server/crafting2.toml".into(),
            format!("{rows}\n{twice}"),
        );
        assert!(merge(&read(&files).unwrap()).is_err(), "{twice}");
    }
}

/// A world's creature rows: what a class makes of a concealing effect's holder, a behavior table's
/// healers, a friend table's first attacks and a template's shooting rhythm, each named for an
/// override by its kind and key; a row of no such shape is refused, and a rhythm's template is
/// held to the install.
#[test]
fn a_worlds_creature_rows_read_compile_and_are_held_to_their_shape() {
    use yalain_content::creature_rows::{Regard, Rhythm};
    const ROWS: &str = "[[concealing]]\neffect = 0x6F001C46\nclass = 0x17\nregard = \"spares\"\nprov = { from = \"authored\" }\n\n\
        [[concealing]]\neffect = 0x6F000D8C\nregard = \"hates\"\nprov = { from = \"authored\" }\n\n\
        [[npc_table]]\nname = \"NPCTable_Crone\"\nheals_kin = true\nprov = { from = \"authored\" }\n\n\
        [[friend_table]]\ntable = 0x0E\nattacks_first = false\nprov = { from = \"authored\" }\n\n\
        [[creature]]\ntemplate = 0x47002224\nshot_gap = 2.37\nwindup = 0.79\nprov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/creatures.toml".into(), ROWS.into());
    assert_eq!(check(&files), Vec::new());
    let db = read(&files).unwrap();
    // The keys in sorted order: whether a file's tables keep their order as read is the TOML
    // reader's to say, and nothing here depends on it.
    let mut keys: Vec<String> = db
        .rows()
        .filter(|l| l.file.ends_with("creatures.toml"))
        .filter_map(yalain_world_db::merge::item_key)
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "concealing 0x6f000d8c any",
            "concealing 0x6f001c46 0x17",
            "creature 0x47002224",
            "friend_table 0xe",
            "npc_table NPCTable_Crone",
        ]
    );
    for k in &keys {
        let words: Vec<&str> = k.split(' ').collect();
        let item = auberean_pack::Item::parse(&words).unwrap_or_else(|| panic!("{k} parses"));
        assert_eq!(&item.to_string(), k, "{k} reads back");
    }
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    let c = &t.creatures;
    assert_eq!(
        c.concealing.get(&(0x6F00_1C46, Some(0x17))),
        Some(&Regard::Spares)
    );
    assert_eq!(c.concealing.get(&(0x6F00_0D8C, None)), Some(&Regard::Hates));
    assert!(c.heals_kin(Some("NPCTable_Crone")));
    assert!(!c.may_attack_first(Some(0x0E)) && c.may_attack_first(Some(0x42)));
    assert_eq!(
        c.rhythms.get(&0x4700_2224),
        Some(&Rhythm {
            gap: 2.37,
            windup: 0.79
        })
    );
    for (from, to) in [
        ("regard = \"spares\"", "regard = \"ignores\""),
        ("regard = \"hates\"\n", ""),
        ("heals_kin = true", "heals_kin = 1"),
        ("attacks_first = false\n", ""),
        ("shot_gap = 2.37\n", ""),
        ("windup = 0.79", "windup = 0"),
        ("windup = 0.79", "windup = 0.79\nspeed = 2"),
    ] {
        let mut files = fixture();
        files.insert(
            "town/server/creatures.toml".into(),
            ROWS.replacen(from, to, 1),
        );
        assert!(read(&files).is_err(), "{to:?} for {from:?}");
    }
    let mut files = fixture();
    files.insert(
        "town/server/creatures.toml".into(),
        ROWS.replace("0x47002224", "0x47009999"),
    );
    assert!(
        compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).is_err(),
        "a template the install lacks"
    );
}

/// A creature's row may give the effect its creatures put on a player that comes within their
/// perception, with their lines for that by race (one with no race for any other), and that they take
/// on only the players they hate, with no rhythm; lines with no mark, two for one race, a race no
/// player is of and a row that gives none of these are refused.
#[test]
fn a_creatures_row_reads_its_mark_and_whom_it_takes_on() {
    use yalain_content::creature_rows::Mark;
    const ROWS: &str = "[[creature]]\ntemplate = 0x47002224\nmarks = 0x6F001F31\n\
        mark_lines = [{ race = 2, line = { table = 0x2500261D, string = 0x4DE50D1C } }, \
        { line = { table = 0x2500261D, string = 0x8BF6E13F } }]\nprov = { from = \"authored\" }\n\n\
        [[creature]]\ntemplate = 0x4700115B\nonly_hated = true\nprov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/creatures.toml".into(), ROWS.into());
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let c = &t.creatures;
    let mark = c.marks.get(&0x4700_2224).expect("a mark");
    assert_eq!(
        *mark,
        Mark {
            effect: 0x6F00_1F31,
            lines: vec![
                (Some(2), (0x4DE5_0D1C, 0x2500_261D)),
                (None, (0x8BF6_E13F, 0x2500_261D)),
            ],
        }
    );
    assert_eq!(mark.line_for(2), Some((0x4DE5_0D1C, 0x2500_261D)));
    assert_eq!(
        mark.line_for(16),
        Some((0x8BF6_E13F, 0x2500_261D)),
        "any other"
    );
    assert!(c.only_hated.contains(&0x4700_115B) && !c.only_hated.contains(&0x4700_2224));
    assert!(c.rhythms.is_empty());
    for (from, to) in [
        ("marks = 0x6F001F31\n", ""),
        ("{ line = {", "{ race = 2, line = {"),
        ("race = 2", "race = 3"),
        ("only_hated = true", "only_hated = false"),
        ("only_hated = true", "only_hated = 1"),
        ("string = 0x8BF6E13F", "string = 0x8BF6E13F, how = 1"),
    ] {
        let mut files = fixture();
        files.insert(
            "town/server/creatures.toml".into(),
            ROWS.replacen(from, to, 1),
        );
        assert!(read(&files).is_err(), "{to:?} for {from:?}");
    }
}

/// A creature's row may align its creatures for a while: the seconds are kept by the template; a
/// time not above 0 is refused, and a row giving only that is a row.
#[test]
fn a_creatures_row_reads_how_long_its_creatures_hold_their_kingdom() {
    const ROW: &str =
        "[[creature]]\ntemplate = 0x47002224\naligned_for = 900\nprov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/creatures.toml".into(), ROW.into());
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.creatures.aligned.get(&0x4700_2224), Some(&900.0));
    for no in ["aligned_for = 0", "aligned_for = -5"] {
        files.insert(
            "town/server/creatures.toml".into(),
            ROW.replacen("aligned_for = 900", no, 1),
        );
        assert!(read(&files).is_err(), "{no}");
    }
}

/// A special's row gives its weight, a chance from 0 to 1, by its skill; an AI class's row may give
/// its creatures' term on the logit scale, alone or beside its other fields, from -20 to 20.
/// Measured, either's sample may count the turns it was measured over.
/// Behaviour: server.creatures.specials-by-skill-weight-and-class-term
#[test]
fn a_specials_row_reads_its_weight_and_an_ai_class_row_its_term_and_bad_ones_are_refused() {
    const ROWS: &str = "[[special]]\nskill = 1826\nweight = 0.08\nprov = { from = \"authored\" }\n\n\
                        [[ai_class]]\nclass = 0x06\nspecial_term = -0.94\nprov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/creatures.toml".into(), ROWS.into());
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.creatures
            .special_weights
            .iter()
            .map(|(k, w)| (*k, *w))
            .collect::<Vec<_>>(),
        [(1826, 0.08)]
    );
    assert_eq!(
        t.creatures
            .special_terms
            .iter()
            .map(|(c, x)| (*c, *x))
            .collect::<Vec<_>>(),
        [(6, -0.94)]
    );
    assert!(t.creatures.idle_every.is_empty() && t.creatures.notice_idle.is_empty());
    let measured = ROWS.replacen(
        "prov = { from = \"authored\" }",
        "prov = { from = \"capture\", evidence = \"x\", ref = \"skill 1826\", \
         confidence = \"medium\", sample = { turns = 8589, sessions = 22 } }",
        1,
    );
    files.insert("town/server/creatures.toml".into(), measured);
    // A stand-in handle the check refuses as such; its sample's counts are what this asks after.
    let problems = check(&files);
    assert!(
        problems.iter().all(|p| !p.message.contains("sample")),
        "{problems:?}"
    );
    for (from, no) in [
        ("weight = 0.08", "weight = 1.5"),
        ("weight = 0.08", "weight = -0.1"),
        ("weight = 0.08", "weight = nan"),
        ("weight = 0.08", "weight = \"often\""),
        ("special_term = -0.94", "special_term = 25.0"),
        ("special_term = -0.94", "special_term = nan"),
        ("special_term = -0.94", "special_term = [0.1]"),
        ("special_term = -0.94", "specials = [0.029, 0.393, 0.3]"),
    ] {
        files.insert(
            "town/server/creatures.toml".into(),
            ROWS.replacen(from, no, 1),
        );
        assert!(read(&files).is_err(), "{no:?}");
    }
}

/// An AI class's row may give its creatures' chance of an idle as they notice a player instead of,
/// or beside, their idle gap; a chance not from 0 to 1 is refused.
#[test]
fn an_ai_class_row_reads_its_creatures_chance_of_an_idle_on_noticing_and_refuses_a_bad_one() {
    const ROW: &str =
        "[[ai_class]]\nclass = 0x06\nnotice_idle = 0.06\nprov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/creatures.toml".into(), ROW.into());
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.creatures
            .notice_idle
            .iter()
            .map(|(c, g)| (*c, *g))
            .collect::<Vec<_>>(),
        [(6, 0.06)]
    );
    assert!(t.creatures.idle_every.is_empty(), "no gap given");
    let both = ROW.replacen(
        "notice_idle = 0.06",
        "idle_every = 295\nnotice_idle = 0.06",
        1,
    );
    files.insert("town/server/creatures.toml".into(), both);
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        (t.creatures.idle_every.len(), t.creatures.notice_idle.len()),
        (1, 1)
    );
    for no in [
        "notice_idle = 1.5",
        "notice_idle = -0.1",
        "notice_idle = \"often\"",
        "notice_idle = nan",
    ] {
        files.insert(
            "town/server/creatures.toml".into(),
            ROW.replacen("notice_idle = 0.06", no, 1),
        );
        assert!(read(&files).is_err(), "{no:?}");
    }
}

/// An AI class's row gives its creatures' mean gap between idles, kept by the class; a gap not a
/// number of seconds above 0, or a row with no gap or no class, is refused.
#[test]
fn an_ai_class_row_reads_its_creatures_idle_gap_and_refuses_a_malformed_one() {
    const ROW: &str =
        "[[ai_class]]\nclass = 0x06\nidle_every = 295\nprov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/creatures.toml".into(), ROW.into());
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.creatures
            .idle_every
            .iter()
            .map(|(c, g)| (*c, *g))
            .collect::<Vec<_>>(),
        [(6, 295.0)]
    );
    for no in [
        "idle_every = 0",
        "idle_every = -5",
        "idle_every = \"often\"",
        "idle_every = nan",
        "",
    ] {
        files.insert(
            "town/server/creatures.toml".into(),
            ROW.replacen("idle_every = 295", no, 1),
        );
        assert!(read(&files).is_err(), "{no:?}");
    }
    files.insert(
        "town/server/creatures.toml".into(),
        ROW.replacen("class = 0x06\n", "", 1),
    );
    assert!(read(&files).is_err(), "no class");
}

/// One pack's idle gap and noticing for an AI class and another's term for its specials merge into
/// one class holding all three, the term with the provenance of its own row.
#[test]
fn one_packs_idles_and_anothers_special_term_for_an_ai_class_merge_into_one_class() {
    let mut files = fixture();
    let world = files["world.toml"].clone();
    files.insert(
        "world.toml".into(),
        format!("{world}items = [\"camp beetles@77B7\"]\n"),
    );
    files.insert(
        "town/server/creatures.toml".into(),
        "[[ai_class]]\nclass = 0x06\nidle_every = 295\nnotice_idle = 0.06\nprov = { from = \"authored\", by = \"the idle rates\" }\n".into(),
    );
    files.insert(
        "town-fixes/server/creatures.toml".into(),
        "[[ai_class]]\nclass = 0x06\nspecial_term = -0.75\nprov = { from = \"authored\", by = \"the special rates\" }\n".into(),
    );
    assert_eq!(check(&files), Vec::new());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let classes: Vec<&yalain_world_db::rows::AiClass> = merged
        .rows
        .iter()
        .filter_map(|l| match &l.row {
            Row::AiClass(r) => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(classes.len(), 1, "one class");
    let c = classes[0];
    assert_eq!(
        (c.idle_every, c.notice_idle, c.special_term),
        (Some(295.0), Some(0.06), Some(-0.75))
    );
    assert_eq!(c.prov.by.as_deref(), Some("the idle rates"));
    assert_eq!(
        c.prov
            .fields
            .get("special_term")
            .and_then(|p| p.by.as_deref()),
        Some("the special rates")
    );
    assert!(
        !c.prov.fields.contains_key("idle_every") && !c.prov.fields.contains_key("notice_idle")
    );
}

/// Two packs that set different fields of one AI class merge into one class holding both, each
/// field with the provenance of the row it came from; two setting one field alike agree; two
/// setting it differently conflict, the report naming the field, until the world says which wins.
#[test]
fn packs_setting_different_fields_of_one_ai_class_merge_and_one_field_set_differently_conflicts() {
    let row = |fields: &str, by: &str| {
        format!("[[ai_class]]\nclass = 0x06\n{fields}\nprov = {{ from = \"authored\", by = \"{by}\" }}\n")
    };
    let class = |files: &Files| {
        let merged = merge(&read(files).unwrap()).unwrap();
        let classes: Vec<yalain_world_db::rows::AiClass> = merged
            .rows
            .iter()
            .filter_map(|l| match &l.row {
                Row::AiClass(r) => Some(r.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(classes.len(), 1, "one class");
        classes[0].clone()
    };
    let mut files = fixture();
    // The fixes win only their camp, so nothing else of theirs is settled for them.
    let world = files["world.toml"].clone();
    files.insert(
        "world.toml".into(),
        format!("{world}items = [\"camp beetles@77B7\"]\n"),
    );
    files.insert(
        "town/server/creatures.toml".into(),
        row("idle_every = 295", "the idle gaps"),
    );
    files.insert(
        "town-fixes/server/creatures.toml".into(),
        row("notice_idle = 0.06", "the noticing"),
    );
    assert_eq!(check(&files), Vec::new(), "different fields merge");
    let c = class(&files);
    assert_eq!((c.idle_every, c.notice_idle), (Some(295.0), Some(0.06)));
    assert_eq!(c.prov.by.as_deref(), Some("the idle gaps"));
    assert_eq!(
        c.prov
            .fields
            .get("notice_idle")
            .and_then(|p| p.by.as_deref()),
        Some("the noticing")
    );
    assert!(!c.prov.fields.contains_key("idle_every"), "its own row's");
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        (
            t.creatures
                .idle_every
                .iter()
                .map(|(c, g)| (*c, *g))
                .collect::<Vec<_>>(),
            t.creatures
                .notice_idle
                .iter()
                .map(|(c, g)| (*c, *g))
                .collect::<Vec<_>>()
        ),
        (vec![(6, 295.0)], vec![(6, 0.06)])
    );
    // The same field set alike in both: they agree.
    files.insert(
        "town/server/creatures.toml".into(),
        row("idle_every = 295\nnotice_idle = 0.06", "the idle gaps"),
    );
    assert_eq!(check(&files), Vec::new(), "alike agree");
    // Set differently: a conflict naming the field.
    files.insert(
        "town/server/creatures.toml".into(),
        row("idle_every = 295\nnotice_idle = 0.1", "the idle gaps"),
    );
    let problems: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("ai_class 0x6 notice_idle is set by pack town"),
        "{problems:?}"
    );
    // The world says the fixes win the class: their noticing stands, the town's gap with it.
    let w = files["world.toml"].clone();
    files.insert(
        "world.toml".into(),
        format!(
            "{w}[[override]]\npack = \"town-fixes\"\nover = \"town\"\nitems = [\"ai_class 0x6\"]\n"
        ),
    );
    assert_eq!(check(&files), Vec::new(), "settled");
    let c = class(&files);
    assert_eq!((c.idle_every, c.notice_idle), (Some(295.0), Some(0.06)));
    assert_eq!(
        c.prov
            .fields
            .get("notice_idle")
            .and_then(|p| p.by.as_deref()),
        Some("the noticing")
    );
}

/// A behavior table's row may name the attack skills its creatures never use, alone or with
/// whether they heal their kin; one pack's healers and another's skips for one table merge into one
/// table holding both, the skips with the provenance of their own row; a row giving neither, or
/// skips that are not a list of skills, is refused.
#[test]
fn a_behavior_tables_skips_read_and_merge_with_anothers_healing() {
    let mut files = fixture();
    let world = files["world.toml"].clone();
    files.insert(
        "world.toml".into(),
        format!("{world}items = [\"camp beetles@77B7\"]\n"),
    );
    files.insert(
        "town/server/creatures.toml".into(),
        "[[npc_table]]\nname = \"NPCTable_BurunLeader\"\nheals_kin = true\nprov = { from = \"authored\", by = \"the healers\" }\n".into(),
    );
    files.insert(
        "town-fixes/server/creatures.toml".into(),
        "[[npc_table]]\nname = \"NPCTable_BurunLeader\"\nskips = [1845]\nprov = { from = \"authored\", by = \"the skips\" }\n\n\
         [[npc_table]]\nname = \"NPCTable_Vermin\"\nskips = [1840, 1845]\nprov = { from = \"authored\", by = \"the skips\" }\n".into(),
    );
    assert_eq!(check(&files), Vec::new());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let burun: Vec<&yalain_world_db::rows::NpcTable> = merged
        .rows
        .iter()
        .filter_map(|l| match &l.row {
            Row::NpcTable(r) if r.name == "NPCTable_BurunLeader" => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(burun.len(), 1, "one table");
    assert_eq!(
        (burun[0].heals_kin, burun[0].skips.clone()),
        (Some(true), Some(vec![1845]))
    );
    assert_eq!(burun[0].prov.by.as_deref(), Some("the healers"));
    assert_eq!(
        burun[0]
            .prov
            .fields
            .get("skips")
            .and_then(|p| p.by.as_deref()),
        Some("the skips")
    );
    let t = compile(&merged, &Fake::new()).unwrap();
    let c = &t.creatures;
    assert!(c.heals_kin(Some("NPCTable_BurunLeader")));
    assert_eq!(c.skips(Some("NPCTable_BurunLeader")), [1845]);
    assert_eq!(c.skips(Some("NPCTable_Vermin")), [1840, 1845]);
    assert!(!c.heals_kin(Some("NPCTable_Vermin")));
    assert!(c.skips(Some("NPCTable_Crone")).is_empty() && c.skips(None).is_empty());
    for bad in [
        "skips = []\nheals_kin = 1",
        "skips = 1845",
        "skips = [\"1845\"]",
        "skips = [-1]",
    ] {
        let mut files = fixture();
        files.insert(
            "town/server/creatures.toml".into(),
            format!("[[npc_table]]\nname = \"NPCTable_Vermin\"\n{bad}\nprov = {{ from = \"authored\" }}\n"),
        );
        assert!(read(&files).is_err(), "{bad}");
    }
    let mut files = fixture();
    files.insert(
        "town/server/creatures.toml".into(),
        "[[npc_table]]\nname = \"NPCTable_Vermin\"\nprov = { from = \"authored\" }\n".into(),
    );
    assert!(read(&files).is_err(), "neither");
}

/// A creature's row may say its creatures never play their victory: the template is kept; false, or
/// anything not true or false, is refused, and a row giving only that is a row.
#[test]
fn a_creatures_row_reads_that_its_creatures_never_play_their_victory() {
    const ROW: &str =
        "[[creature]]\ntemplate = 0x47002224\nno_victory = true\nprov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/creatures.toml".into(), ROW.into());
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.creatures.no_victory.iter().copied().collect::<Vec<_>>(),
        [0x4700_2224]
    );
    for no in ["no_victory = false", "no_victory = 1"] {
        files.insert(
            "town/server/creatures.toml".into(),
            ROW.replacen("no_victory = true", no, 1),
        );
        assert!(read(&files).is_err(), "{no}");
    }
}

/// A friend table's row may give the tables its creatures fight with or without its first attacks,
/// and a creature's row that players may not harm it, with the line their attack is told; a friend
/// table's row giving neither, tables that are no numbers and a line without the creatures kept from
/// players are refused.
#[test]
fn a_friend_tables_row_reads_whom_it_fights_and_a_creatures_row_whom_players_may_not_harm() {
    const ROWS: &str = "[[friend_table]]\ntable = 0x4B\nfights = [0x16, 0x4C]\nprov = { from = \"authored\" }\n\n\
        [[friend_table]]\ntable = 0x4C\nattacks_first = true\nfights = [0x4B]\nprov = { from = \"authored\" }\n\n\
        [[creature]]\ntemplate = 0x47002224\nplayers_kept_out = true\n\
        kept_out_line = { table = 0x250025F5, string = 0x383D0528 }\nprov = { from = \"authored\" }\n\n\
        [[creature]]\ntemplate = 0x4700115B\nplayers_kept_out = true\nprov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/creatures.toml".into(), ROWS.into());
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let c = &t.creatures;
    assert!(c.fights(Some(0x4B), Some(0x16)) && c.fights(Some(0x4B), Some(0x4C)));
    assert!(c.fights(Some(0x4C), Some(0x4B)) && !c.fights(Some(0x4C), Some(0x16)));
    assert!(!c.fights(Some(0x16), Some(0x4B)) && !c.fights_any(Some(0x16)));
    assert!(c.may_attack_first(Some(0x4C)));
    assert!(
        !c.attacks_first.contains_key(&0x4B),
        "no first attacks given"
    );
    assert_eq!(
        c.kept_out.get(&0x4700_2224),
        Some(&Some((0x383D_0528, 0x2500_25F5)))
    );
    assert_eq!(c.kept_out.get(&0x4700_115B), Some(&None));
    for (from, to) in [
        ("fights = [0x16, 0x4C]\n", ""),
        ("fights = [0x16, 0x4C]", "fights = 0x16"),
        ("fights = [0x16, 0x4C]", "fights = [\"loner\"]"),
        ("players_kept_out = true\nkept_out_line", "kept_out_line"),
        (
            "players_kept_out = true\nprov",
            "players_kept_out = 1\nprov",
        ),
        ("string = 0x383D0528 }", "string = 0x383D0528, how = 1 }"),
    ] {
        let mut files = fixture();
        files.insert(
            "town/server/creatures.toml".into(),
            ROWS.replacen(from, to, 1),
        );
        assert!(read(&files).is_err(), "{to:?} for {from:?}");
    }
}

/// A step may be moved by a death of a creature of a template within some meters; it reads back as
/// written, and no meters, 0 and a reach that is no number are refused.
#[test]
fn a_step_may_be_moved_by_a_death_within_some_meters() {
    const BEETLE: u32 = 0x4700_2224;
    let quests = "town/server/quests/40000088.toml";
    let mut files = fixture();
    edit(
        &mut files,
        quests,
        "trigger = { arrive = 0x4700115B }",
        "trigger = { kill = 0x47002224, within = 150 }",
    );
    assert_eq!(check(&files), []);
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.quests.steps[2].trigger, Trigger::KillNear(BEETLE, 150));
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "the quest table reads back as written"
    );
    for within in ["within = 0", "within = 1.5", "within = \"near\""] {
        let mut files = fixture();
        edit(
            &mut files,
            quests,
            "trigger = { arrive = 0x4700115B }",
            &format!("trigger = {{ kill = 0x47002224, {within} }}"),
        );
        assert!(read(&files).is_err(), "{within}");
    }
}

/// A step may be moved by a hurt of a creature of a template within some meters; it reads back as
/// written, and no meters, 0, a reach that is no number and a camp in place of the meters are
/// refused.
#[test]
fn a_step_may_be_moved_by_a_hurt_within_some_meters() {
    const BEETLE: u32 = 0x4700_2224;
    let quests = "town/server/quests/40000088.toml";
    let mut files = fixture();
    edit(
        &mut files,
        quests,
        "trigger = { arrive = 0x4700115B }",
        "trigger = { hurt = 0x47002224, within = 40 }",
    );
    assert_eq!(check(&files), []);
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.quests.steps[2].trigger, Trigger::HurtNear(BEETLE, 40));
    assert_eq!(
        yalain_content::QuestTable::from_text(&t.quests.to_text()).unwrap(),
        t.quests,
        "the quest table reads back as written"
    );
    for reach in [
        "",
        ", within = 0",
        ", within = 1.5",
        ", within = \"near\"",
        ", camp = \"c-1\"",
    ] {
        let mut files = fixture();
        edit(
            &mut files,
            quests,
            "trigger = { arrive = 0x4700115B }",
            &format!("trigger = {{ hurt = 0x47002224{reach} }}"),
        );
        assert!(read(&files).is_err(), "{reach:?}");
    }
}

#[test]
fn plant_rows_compile_to_species_and_crosses() {
    let mut files = fixture();
    let rows = "[[plant]]\nplant = 0x47002224\nseed = 0x4700115B\npollen = 0x47000846\n\
                name = 0x811B71D6\nharvest = 0x470020BB\nprov = { from = \"authored\" }\n\n\
                [[plant]]\nplant = 0x470020B9\nseed = 0x470033D0\nharvest = 0x47000001\n\
                prov = { from = \"authored\" }\n\n\
                [[plant_cross]]\nplant = 0x47002224\npollen = 0x47000846\nseeds = 0x470033D0\n\
                count = 2\nprov = { from = \"authored\" }\n";
    files.insert("town/server/plants.toml".into(), rows.to_string());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let p = &t.plants;
    assert_eq!(p.species.len(), 2);
    let one = p.sown_by(0x4700_115B).expect("a seed");
    assert_eq!(
        (one.plant, one.pollen, one.name, one.harvest),
        (0x4700_2224, Some(0x4700_0846), 0x811B_71D6, 0x4700_20BB)
    );
    let two = p.sown_by(0x4700_33D0).expect("a seed");
    assert_eq!((two.plant, two.pollen, two.name), (0x4700_20B9, None, 0));
    assert_eq!(p.pollen_of(0x4700_0846).map(|s| s.plant), Some(0x4700_2224));
    let x = p.cross(0x4700_2224, 0x4700_0846).expect("a cross");
    assert_eq!((x.seeds, x.count), (0x4700_33D0, 2));
    // Templates the install lacks.
    for (from, said) in [
        (
            "seed = 0x4700115B",
            "seed: template 47009999 is not in the install",
        ),
        (
            "pollen = 0x47000846\nname",
            "pollen: template 47009999 is not in the install",
        ),
        (
            "harvest = 0x470020BB",
            "harvest: template 47009999 is not in the install",
        ),
        (
            "seeds = 0x470033D0",
            "seeds: template 47009999 is not in the install",
        ),
    ] {
        let to = from.replace(
            from.split(" = ").nth(1).and_then(|v| v.get(..10)).unwrap(),
            "0x47009999",
        );
        files.insert(
            "town/server/plants.toml".into(),
            rows.replacen(from, &to, 1),
        );
        let merged = merge(&read(&files).unwrap()).unwrap();
        let problems = compile(&merged, &Fake::new()).unwrap_err();
        let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
        assert_eq!(messages.len(), 1, "{messages:?}");
        assert!(messages[0].contains(said), "{messages:?}");
    }
    // A pollen with its name or neither; a count of 1 to 3; a plant, its seed and its plant item.
    for (from, to) in [
        ("name = 0x811B71D6\n", ""),
        ("pollen = 0x47000846\n", ""),
        ("count = 2", "count = 4"),
        ("count = 2", "count = 0"),
        ("harvest = 0x47000001\n", ""),
        ("seed = 0x470033D0\n", ""),
    ] {
        assert!(rows.contains(from), "{from}");
        files.insert("town/server/plants.toml".into(), rows.replacen(from, to, 1));
        assert!(read(&files).is_err(), "{from} to {to}");
    }
    // One row a plant, a plant and pollen.
    for twice in [
        "[[plant]]\nplant = 0x47002224\nseed = 0x47000001\nharvest = 0x47000001\nprov = { from = \"authored\" }\n",
        "[[plant_cross]]\nplant = 0x47002224\npollen = 0x47000846\nseeds = 0x4700115B\ncount = 1\nprov = { from = \"authored\" }\n",
    ] {
        files.insert(
            "town/server/plants.toml".into(),
            format!("{rows}\n{twice}"),
        );
        assert!(merge(&read(&files).unwrap()).is_err(), "{twice}");
    }
}

#[test]
fn a_plant_row_reads_how_many_one_seed_plants_its_ripening_its_care_and_its_lines() {
    let mut files = fixture();
    let rows = "[[plant]]\nplant = 0x47002224\nseed = 0x4700115B\nharvest = 0x470020BB\n\
                count = 4\nripe = 300.0\ntended = false\n\
                texts = { table = 0x25002B42, maturity_in = 0xA0BEB96C, mature = 0x9D2622AC, \
                harvest = 0x39D21C3D }\nprov = { from = \"authored\" }\n\n\
                [[plant]]\nplant = 0x470020B9\nseed = 0x470033D0\nharvest = 0x47000001\n\
                prov = { from = \"authored\" }\n";
    files.insert("town/server/plants.toml".into(), rows.to_string());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let own = t.plants.sown_by(0x4700_115B).expect("a seed");
    assert_eq!((own.count, own.ripe, own.tended), (4, 300.0, false));
    assert_eq!(
        own.texts,
        Some(yalain_content::plants::Texts {
            table: 0x2500_2B42,
            maturity_in: Some(0xA0BE_B96C),
            mature: 0x9D26_22AC,
            harvest: 0x39D2_1C3D,
            not_mature: None,
            not_yours: None,
            withers: None,
            stages: None,
            conditions: None,
        })
    );
    // Left out: one a seed, the dye plants' ripening, care and lines.
    let dye = t.plants.sown_by(0x4700_33D0).expect("a seed");
    assert_eq!(
        (dye.count, dye.ripe, dye.tended, dye.texts),
        (1, yalain_content::plants::RIPE_SECONDS, true, None)
    );
    for (from, to) in [
        ("count = 4", "count = 0"),
        ("ripe = 300.0", "ripe = 0.0"),
        ("tended = false", "tended = 0"),
        ("mature = 0x9D2622AC, ", ""),
        ("harvest = 0x39D21C3D }", "harvest = 0x39D21C3D, said = 1 }"),
    ] {
        assert!(rows.contains(from), "{from}");
        files.insert("town/server/plants.toml".into(), rows.replacen(from, to, 1));
        assert!(read(&files).is_err(), "{from} to {to}");
    }
}

#[test]
fn a_plant_row_reads_its_care_items_its_garden_and_its_own_lines_of_how_it_fares() {
    let mut files = fixture();
    let rows = "[[plant]]\nplant = 0x47002224\nseed = 0x4700115B\nharvest = 0x470020BB\n\
                water = 0x47000846\nfertilizer = 0x47000001\n\
                garden = { template = 0x470033D0, \
                planted = { table = 0x25002ADA, string = 0xC84AF9AA }, \
                busy = { table = 0x25002ADA, string = 0x75BB918D } }\n\
                texts = { table = 0x25002ADF, mature = 0x979A5B8B, harvest = 0x54AC9502, \
                not_mature = 0xA544694A, not_yours = 0xA544694A, withers = 0x200C71DD, \
                stages = [0xA8AE7D4D, 0x2B64913D, 0xAFA119CC], \
                conditions = { healthy = 0xF312FCF9, dry = 0xCD52FC4E, \
                overwatered = 0x99448784, hungry = 0x28A10E7C, overfed = 0xFCA8EFAF } }\n\
                prov = { from = \"authored\" }\n";
    files.insert("town/server/plants.toml".into(), rows.to_string());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    assert!(
        t.plants.sown_by(0x4700_115B).is_none(),
        "a garden's seed plants nothing where it is used"
    );
    let sp = t
        .plants
        .sown_in(0x4700_115B, 0x4700_33D0)
        .expect("given to its garden");
    assert_eq!((sp.water, sp.fertilizer), (0x4700_0846, 0x4700_0001));
    assert_eq!(
        sp.garden,
        Some(yalain_content::plants::Garden {
            template: 0x4700_33D0,
            planted: Some((0xC84A_F9AA, 0x2500_2ADA)),
            busy: Some((0x75BB_918D, 0x2500_2ADA)),
        })
    );
    let texts = sp.texts.expect("its lines");
    assert_eq!(texts.maturity_in, None, "no countdown");
    assert_eq!(
        (texts.not_mature, texts.not_yours, texts.withers),
        (Some(0xA544_694A), Some(0xA544_694A), Some(0x200C_71DD))
    );
    assert_eq!(texts.stages, Some([0xA8AE_7D4D, 0x2B64_913D, 0xAFA1_19CC]));
    assert_eq!(
        texts.conditions,
        Some(yalain_content::plants::Conditions {
            healthy: 0xF312_FCF9,
            dry: 0xCD52_FC4E,
            overwatered: 0x9944_8784,
            hungry: 0x28A1_0E7C,
            overfed: 0xFCA8_EFAF,
        })
    );
    // Left out, a species' care is the dye plants' can and bag.
    let dye = yalain_content::plants::Species::new(1, 2, None, 3, 0);
    assert_eq!(
        (dye.water, dye.fertilizer, dye.garden),
        (
            yalain_content::plants::WATERING_CAN,
            yalain_content::plants::FERTILIZER,
            None
        )
    );
    for (from, to) in [
        ("stages = [0xA8AE7D4D, ", "stages = ["),
        ("overfed = 0xFCA8EFAF ", ""),
        (
            "busy = { table = 0x25002ADA, string = 0x75BB918D }",
            "busy = 1",
        ),
        ("garden = { template", "garden = { place"),
        (
            "harvest = 0x470020BB\n",
            "harvest = 0x470020BB\ntended = false\n",
        ),
    ] {
        assert!(rows.contains(from), "{from}");
        files.insert("town/server/plants.toml".into(), rows.replacen(from, to, 1));
        assert!(read(&files).is_err(), "{from} to {to}");
    }
    // A care item or a garden the install lacks.
    for (from, to) in [
        ("water = 0x47000846", "water = 0x47009999"),
        ("template = 0x470033D0", "template = 0x47009999"),
    ] {
        files.insert("town/server/plants.toml".into(), rows.replacen(from, to, 1));
        let merged = merge(&read(&files).unwrap()).unwrap();
        assert!(compile(&merged, &Fake::new()).is_err(), "{from} to {to}");
    }
}

#[test]
fn a_round_reads_its_stops_places_and_each_kingdoms_creature_and_wants_two_stops() {
    const PATH: &str = "town/server/creatures.toml";
    const PLACES: &str = "town/server/lairs.toml";
    let mut files = fixture();
    files.insert(
        PLACES.into(),
        "[[place]]\nkey = \"red\"\ncell = 0x77B80003\nat = [2.0, 50.0, 183.8]\nprov = { from = \"authored\" }\n\n\
         [[place]]\nkey = \"blue\"\ncell = 0x77B80003\nat = [9.0, 50.0, 183.8]\nprov = { from = \"authored\" }\n"
            .to_string(),
    );
    let row = "[[round]]\nkey = \"guardian\"\ngap = 60\nstops = [\
               { at = \"red\", template = 0x47002224, order = 0x47000C8C },\
               { at = \"blue\", template = 0x47002224 }]\nprov = { from = \"authored\" }\n";
    files.insert(PATH.into(), row.to_string());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let r = &t.content.rounds.rows[0];
    assert_eq!(
        (r.key.as_str(), r.gap, r.stops.len()),
        ("guardian", Some(60.0), 2)
    );
    assert_eq!(r.stops[0].at.origin, [2.0, 50.0, 183.8]);
    assert_eq!(
        r.stops[0].template_for(Some(2)),
        NAMED_PORTAL,
        "the Order's"
    );
    assert_eq!(
        r.stops[0].template_for(Some(1)),
        0x4700_2224,
        "its own for the Shadow's"
    );
    assert_eq!(r.stops[1].template_for(Some(2)), 0x4700_2224);
    // A place nobody wrote is a problem, and the round is left out.
    files.insert(PATH.into(), row.replacen("\"blue\"", "\"green\"", 1));
    let merged = merge(&read(&files).unwrap()).unwrap();
    assert!(compile(&merged, &Fake::new()).is_err(), "an unknown place");
    for bad in [
        row.replacen(",{ at = \"blue\", template = 0x47002224 }", "", 1),
        row.replacen("gap = 60", "gap = 0", 1),
        row.replacen("order =", "kingdom =", 1),
    ] {
        assert_ne!(bad, row, "the case changes the row");
        files.insert(PATH.into(), bad.clone());
        assert!(read(&files).is_err(), "{bad}");
    }
}

#[test]
fn a_death_spawn_row_for_killers_of_one_kingdom_is_kept_apart_from_the_row_for_any_killer() {
    const PATH: &str = "town/server/death_spawns.toml";
    let mut files = fixture();
    let rows = "[[death_spawn]]\ncreature = 0x47002224\ntemplate = 0x47002224\n\
                prov = { from = \"authored\" }\n\n\
                [[death_spawn]]\ncreature = 0x47002224\ntemplate = 0x47000C8C\nkiller_kingdom = 2\n\
                prov = { from = \"authored\" }\n";
    files.insert(PATH.into(), rows.to_string());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let key = yalain_content::DeathSpawn::of_creature(0x4700_2224);
    assert_eq!(t.death_spawns[&key].template, 0x4700_2224, "for any killer");
    let order = yalain_content::DeathSpawn::for_killers_of(&key, 2);
    assert_eq!(
        t.death_spawns[&order].template, NAMED_PORTAL,
        "for the Order's killers"
    );
    assert_eq!(t.death_spawns.len(), 2);
    for no in ["killer_kingdom = 3", "killer_kingdom = 0"] {
        files.insert(PATH.into(), rows.replacen("killer_kingdom = 2", no, 1));
        assert!(read(&files).is_err(), "{no}");
    }
    // Several rows of one creature, each named, are kept apart; a name that is no key is refused.
    let named = rows.replacen(
        "template = 0x47002224\n",
        "template = 0x47002224\nkey = \"a\"\n",
        1,
    );
    files.insert(PATH.into(), named.clone());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(t
        .death_spawns
        .contains_key(&yalain_content::DeathSpawn::named(&key, "a")));
    files.insert(
        PATH.into(),
        named.replacen("key = \"a\"", "key = \"A B\"", 1),
    );
    assert!(read(&files).is_err(), "a name that is no key");
}

#[test]
fn a_death_spawn_row_may_start_an_event_for_its_time_in_place_of_making_anything() {
    const PATH: &str = "town/server/death_spawns.toml";
    let mut files = fixture();
    files.insert(
        "town/server/events.toml".into(),
        "[[event]]\nkey = \"radiant\"\nprov = { from = \"authored\" }\n".into(),
    );
    let row = "[[death_spawn]]\ncreature = 0x47002224\nkiller_kingdom = 2\nkey = \"radiant\"\n\
               event = \"radiant\"\nlasts = 1800\nprov = { from = \"authored\" }\n";
    files.insert(PATH.into(), row.to_string());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let key = yalain_content::DeathSpawn::of_creature(0x4700_2224);
    let key = yalain_content::DeathSpawn::named(
        &yalain_content::DeathSpawn::for_killers_of(&key, 2),
        "radiant",
    );
    let r = &t.death_spawns[&key];
    assert_eq!(
        (r.event.as_deref(), r.lasts, r.template),
        (Some("radiant"), Some(1800.0), 0)
    );
    // An event nobody wrote is a problem.
    files.insert(
        PATH.into(),
        row.replacen("event = \"radiant\"", "event = \"fair\"", 1),
    );
    assert!(
        compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).is_err(),
        "an unknown event"
    );
    // It makes nothing, so it names nothing to make, and it is on for a time of its own.
    for bad in [
        row.replacen("lasts = 1800\n", "", 1),
        row.replacen("lasts = 1800\n", "lasts = 1800\ntemplate = 0x47002224\n", 1),
        row.replacen("lasts = 1800\n", "lasts = 1800\ncount = 2\n", 1),
        row.replacen(
            "lasts = 1800\n",
            "lasts = 1800\noffset = [0.0, 2.0, 0.0]\n",
            1,
        ),
        row.replacen("event = \"radiant\"", "event = \"Radiant\"", 1),
    ] {
        assert_ne!(bad, row, "the case changes the row");
        files.insert(PATH.into(), bad.clone());
        assert!(read(&files).is_err(), "{bad}");
    }
}

#[test]
fn a_death_spawn_row_making_a_portal_reads_its_kingdom_and_is_warned_where_nothing_is_its_destination(
) {
    const PATH: &str = "town/server/death_spawns.toml";
    const PLACES: &str = "town/server/lairs.toml";
    let mut files = fixture();
    let row = "[[death_spawn]]\neffect = \"Eff_OpensTheLair\"\ntemplate = 0x47000C8C\n\
               offset = [0.0, 2.0, 0.0]\nkingdom = 1\nprov = { from = \"authored\" }\n";
    files.insert(PATH.into(), row.to_string());
    let leads_nowhere = |t: &yalain_world_db::compile::Tables| -> Vec<String> {
        t.warnings
            .iter()
            .map(ToString::to_string)
            .filter(|w| w.contains("where its portal leads"))
            .collect()
    };
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let made = &t.death_spawns["Eff_OpensTheLair"];
    assert_eq!(
        (made.template, made.kingdom, made.lasts, made.offset),
        (NAMED_PORTAL, Some(1), None, [0.0, 2.0])
    );
    assert_eq!(leads_nowhere(&t).len(), 1, "no place: {:?}", t.warnings);
    // A place named for the portal, or one of its destination's name in any case.
    let place = |by: &str| {
        format!(
            "[[place]]\nkey = \"lair\"\ncell = 0x77B80003\nat = [2.0, 50.0, 183.8]\n{by}\n\
             prov = {{ from = \"authored\" }}\n"
        )
    };
    for by in ["named_by = [0x47000C8C]", "destination = \"lair_landing\""] {
        files.insert(PLACES.into(), place(by));
        let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
        assert!(leads_nowhere(&t).is_empty(), "{by}: {:?}", t.warnings);
    }
    // A kingdom on a row that makes a creature keeps nobody out.
    files.insert(PATH.into(), row.replacen("0x47000C8C", "0x47002224", 1));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(
        t.warnings
            .iter()
            .any(|w| w.to_string().contains("only a portal it makes")),
        "{:?}",
        t.warnings
    );
    for no in ["kingdom = 3", "kingdom = 0"] {
        files.insert(PATH.into(), row.replacen("kingdom = 1", no, 1));
        assert!(read(&files).is_err(), "{no}");
    }
}

#[test]
fn a_death_spawn_row_of_a_creature_reads_its_place_and_where_its_portal_leads_even_from_an_object()
{
    const PATH: &str = "town/server/death_spawns.toml";
    const PLACES: &str = "town/server/lairs.toml";
    let mut files = fixture();
    files.insert(
        PLACES.into(),
        "[[place]]\nkey = \"platform\"\ncell = 0x77B80003\nat = [2.0, 50.0, 183.8]\n\
         prov = { from = \"authored\" }\n\n\
         [[place]]\nkey = \"crypt\"\ncell = 0x77B80003\nat = [9.0, 40.0, 183.8]\n\
         prov = { from = \"authored\" }\n"
            .to_string(),
    );
    let row = "[[death_spawn]]\ncreature = 0x47002224\ntemplate = 0x47000C8C\nat = \"platform\"\n\
               to = \"crypt\"\nlasts = 300.0\nprov = { from = \"authored\" }\n";
    files.insert(PATH.into(), row.to_string());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let made = &t.death_spawns[&yalain_content::DeathSpawn::of_creature(0x4700_2224)];
    assert_eq!(made.template, NAMED_PORTAL);
    assert_eq!(made.lasts, Some(300.0));
    assert_eq!(made.at.map(|p| p.origin), Some([2.0, 50.0, 183.8]));
    assert_eq!(made.to.map(|p| p.origin), Some([9.0, 40.0, 183.8]));
    assert!(
        !t.warnings
            .iter()
            .any(|w| w.to_string().contains("where its portal leads")),
        "its own place to lead to: {:?}",
        t.warnings
    );
    // Without a place, it stands at its offset from where the creature died; none given, there.
    files.insert(PATH.into(), row.replacen("at = \"platform\"\n", "", 1));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let made = &t.death_spawns[&yalain_content::DeathSpawn::of_creature(0x4700_2224)];
    assert_eq!((made.at, made.offset), (None, [0.0, 0.0]));
    // Both an effect and a creature; a place with an offset; a place on an effect's row.
    for (from, to) in [
        (
            "creature = 0x47002224\n",
            "creature = 0x47002224\neffect = \"Eff_X\"\n",
        ),
        (
            "at = \"platform\"\n",
            "at = \"platform\"\noffset = [0.0, 2.0, 0.0]\n",
        ),
        (
            "creature = 0x47002224\n",
            "effect = \"Eff_X\"\noffset = [0.0, 2.0, 0.0]\n",
        ),
    ] {
        files.insert(PATH.into(), row.replacen(from, to, 1));
        assert!(read(&files).is_err(), "{from} to {to}");
    }
    // An object whose template names no destination leads to the row's place.
    files.insert(
        PATH.into(),
        row.replacen("template = 0x47000C8C", "template = 0x4700115B", 1),
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let made = &t.death_spawns[&yalain_content::DeathSpawn::of_creature(0x4700_2224)];
    assert_eq!(made.template, 0x4700_115B);
    assert_eq!(made.to.map(|p| p.origin), Some([9.0, 40.0, 183.8]));
    // A place the world lacks; a destination for a creature.
    for (from, to) in [
        ("to = \"crypt\"", "to = \"nowhere\""),
        ("template = 0x47000C8C", "template = 0x47002226"),
    ] {
        files.insert(PATH.into(), row.replacen(from, to, 1));
        let merged = merge(&read(&files).unwrap()).unwrap();
        assert!(compile(&merged, &Fake::new()).is_err(), "{from} to {to}");
    }
}

#[test]
fn worn_rows_compile_to_each_templates_looks_in_their_order() {
    let mut files = fixture();
    let row = |template: &str, races: &str, sexes: &str, look: &str| {
        format!(
            "[[worn]]\ntemplate = {template}\nraces = {races}\nsexes = {sexes}\n\
             appearance = {look}\nprov = {{ from = \"authored\" }}\n\n"
        )
    };
    let rows = [
        row("0x47002224", "0x1", "0x2000", "0x20000013"),
        row("0x47002224", "0x1", "0x1000", "0x20000014"),
        row("0x4700115B", "0xFFFFFFFF", "0xFFFFFFFF", "0x20000059"),
    ]
    .concat();
    files.insert("town/server/worn.toml".into(), rows.clone());
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let looks: Vec<(u32, u32, u32)> = t
        .worn
        .of(0x4700_2224)
        .iter()
        .map(|w| (w.races, w.sexes, w.appearance))
        .collect();
    assert_eq!(
        looks,
        [(1, 0x2000, 0x2000_0013), (1, 0x1000, 0x2000_0014)],
        "in the rows' order"
    );
    assert_eq!(t.worn.of(0x4700_115B).len(), 1);
    let own_looks = |t: &yalain_world_db::compile::Tables| -> Vec<String> {
        t.warnings
            .iter()
            .map(ToString::to_string)
            .filter(|w| w.contains("worn looks"))
            .collect()
    };
    assert!(own_looks(&t).is_empty(), "{:?}", own_looks(&t));
    // The props a template takes from them.
    let props = yalain_content::Props::default().with_worn_of(0x4700_2224, &t.worn);
    assert_eq!(props.word("Item_WornAppearanceFile1"), Some(0x2000_0013));
    assert_eq!(props.word("Item_WornAppearanceSex1"), Some(0x2000));
    assert_eq!(props.word("Item_WornAppearanceFile2"), Some(0x2000_0014));
    assert_eq!(props.word("Item_WornAppearanceRace2"), Some(1));
    // A template the install lacks.
    files.insert(
        "town/server/worn.toml".into(),
        row("0x47009999", "0x1", "0x1000", "0x20000014"),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let problems = compile(&merged, &Fake::new()).unwrap_err();
    let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].contains("template: template 47009999 is not in the install"),
        "{messages:?}"
    );
    // A template that names its own looks keeps them, and the build warns.
    files.insert(
        "town/server/worn.toml".into(),
        row("0x47000C8B", "0x1", "0x1000", "0x20000014"),
    );
    let merged = merge(&read(&files).unwrap()).unwrap();
    let t = compile(&merged, &Fake::new()).unwrap();
    let warned = own_looks(&t);
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(
        warned[0].contains("47000C8B names its own worn looks"),
        "{warned:?}"
    );
    // Sixteen looks a template at most.
    let many: String = (0..17u32)
        .map(|n| {
            row(
                "0x47002224",
                &format!("{:#x}", 1u32 << n),
                "0x1000",
                "0x20000014",
            )
        })
        .collect();
    files.insert("town/server/worn.toml".into(), many);
    let merged = merge(&read(&files).unwrap()).unwrap();
    let problems = compile(&merged, &Fake::new()).unwrap_err();
    let messages: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].contains("more than 16 worn looks"),
        "{messages:?}"
    );
    // A mask of none, a field left out.
    for (from, to) in [
        ("races = 0x1\n", "races = 0x0\n"),
        ("sexes = 0x2000", "sexes = 0"),
        ("appearance = 0x20000013\n", ""),
        ("races = 0x1\n", ""),
    ] {
        assert!(rows.contains(from), "{from}");
        files.insert("town/server/worn.toml".into(), rows.replacen(from, to, 1));
        assert!(read(&files).is_err(), "{from} to {to}");
    }
    // One row a template, races and sexes.
    files.insert(
        "town/server/worn.toml".into(),
        format!("{rows}{}", row("0x47002224", "0x1", "0x2000", "0x20000099")),
    );
    assert!(merge(&read(&files).unwrap()).is_err(), "set twice");
}

/// A `[[store]]` row is a shop of the world's own: its keeper sells the store template's sales,
/// and the shop window names the copy, whose id the lockfile gives it or, for a shop it gives
/// none, is the lowest of the shops' copies' saved states it does not hold, by key. The keepers'
/// table keeps the copy's id.
#[test]
fn a_shop_row_names_a_copy_of_its_store_template_its_keepers_sell_the_templates_sales() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/stores.toml",
        "[[keeper]]\ntemplate = 0x470033D0\n",
        "[[store]]\nkey = \"bobs-shop\"\nfrom = 0x6F0016F6\nname_text = \"Bob's Fine Goods\"\nprov = { from = \"authored\" }\n\n\
         [[store]]\nkey = \"another\"\nfrom = 0x6F0016F6\nname_text = \"Another\"\ndescription_text = \"A line\"\nprov = { from = \"authored\" }\n\n\
         [[keeper]]\ntemplate = 0x470033D0\nshop = \"bobs-shop\"\n",
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let shops: Vec<(&str, u32, u32, bool)> = t
        .shops
        .iter()
        .map(|s| (s.key.as_str(), s.from, s.id, s.pinned))
        .collect();
    assert_eq!(
        shops,
        [
            ("another", 0x6F00_16F6, 0x6F10_0000, false),
            ("bobs-shop", 0x6F00_16F6, 0x6F10_0001, false)
        ]
    );
    assert_eq!(t.shops[0].description_text.as_deref(), Some("A line"));
    let k = &t.stores.keepers[0];
    assert_eq!((k.store, k.shown), (0x6F00_16F6, Some(0x6F10_0001)));
    assert_eq!(
        yalain_content::StoreTable::from_text(&t.stores.to_text()).unwrap(),
        t.stores
    );
    // The lockfile keeps a shop's id; one it gives none takes the lowest free.
    files.insert(
        "world.lock".into(),
        "[store]\n\"bobs-shop\" = 0x6F100000\n".into(),
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let ids: Vec<(&str, u32, bool)> = t
        .shops
        .iter()
        .map(|s| (s.key.as_str(), s.id, s.pinned))
        .collect();
    assert_eq!(
        ids,
        [
            ("another", 0x6F10_0001, false),
            ("bobs-shop", 0x6F10_0000, true)
        ]
    );
    assert_eq!(t.stores.keepers[0].shown, Some(0x6F10_0000));
}

/// A keeper naming no shop, a shop copying what is no store template, and a lockfile giving a shop
/// an id outside the shops' copies' saved states are problems.
#[test]
fn a_shop_must_name_a_store_template_and_its_keeper_a_shop() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/stores.toml",
        "[[keeper]]\ntemplate = 0x470033D0\n",
        "[[keeper]]\ntemplate = 0x470033D0\nshop = \"nowhere\"\n",
    );
    let problems: Vec<String> = check(&files).iter().map(ToString::to_string).collect();
    assert_eq!(
        problems,
        ["town/server/stores.toml:1: shop: no [[store]] nowhere"]
    );
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/stores.toml",
        "[[keeper]]\ntemplate = 0x470033D0\n",
        "[[store]]\nkey = \"bad\"\nfrom = 0x6F009999\nname_text = \"Bad\"\nprov = { from = \"authored\" }\n\n\
         [[store]]\nkey = \"pinned\"\nfrom = 0x6F0016F6\nname_text = \"Pinned\"\nprov = { from = \"authored\" }\n\n\
         [[keeper]]\ntemplate = 0x470033D0\n",
    );
    files.insert(
        "world.lock".into(),
        "[store]\n\"pinned\" = 0x6F0016F7\n".into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let problems: Vec<String> = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new())
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        problems,
        [
            "town/server/stores.toml:1: from: 6F009999 is no store template",
            "town/server/stores.toml:7: world.lock gives store pinned 0x6F0016F7, outside the shops' copies (0x6F100000 to 0x6F7DFFFF)",
        ]
    );
}

/// A shop's copy and a world recipe each take an id of a range of their own, which share none: a
/// lockfile pins a shop from the first of the world's own saved states up to the last below the
/// recipes', and a recipe row takes one of the recipes' own. An id past an edge of either is a
/// problem, and so is one two shops or two packs' recipe rows share. A new shop never takes a
/// recipe's id, however many shops the world has.
#[test]
fn shop_copies_and_world_recipes_each_take_ids_of_a_range_of_their_own() {
    let recipe = |id: u32| {
        format!(
            "[[recipe]]\nrecipe = {id:#010X}\nlike = 0x6F0002BE\nname = {{ table = 0x25002007, string = 0x00DD730E }}\n\
             ingredients = [{{ items = [0x47002224] }}]\nproduct = 0x47002224\n\
             prov = {{ from = \"authored\", by = \"a test\", note = \"a test\" }}\n"
        )
    };
    let with = |lock: &str, recipes: &str| {
        let mut files = fixture();
        edit(
            &mut files,
            "town/server/stores.toml",
            "[[keeper]]\ntemplate = 0x470033D0\n",
            "[[store]]\nkey = \"pinned\"\nfrom = 0x6F0016F6\nname_text = \"Pinned\"\nprov = { from = \"authored\" }\n\n\
             [[store]]\nkey = \"other\"\nfrom = 0x6F0016F6\nname_text = \"Other\"\nprov = { from = \"authored\" }\n\n\
             [[keeper]]\ntemplate = 0x470033D0\nshop = \"pinned\"\n",
        );
        files.insert("world.lock".into(), lock.into());
        files.insert("town/server/crafting.toml".into(), recipes.into());
        files
    };
    let compiled = |files: &Files| {
        compile(&merge(&read(files).unwrap()).unwrap(), &Fake::new())
            .map_err(|p| p.iter().map(ToString::to_string).collect::<Vec<String>>())
    };

    // A shop pinned at either edge of its range, a recipe at either edge of its own.
    let (first, last) = auberean_pack::SHOP_COPIES;
    assert_eq!((first, last), (0x6F10_0000, 0x6F7D_FFFF));
    assert_eq!(auberean_pack::WORLD_RECIPES, (0x6F7E_0000, 0x6F7E_FFFF));
    for (shop, made) in [(first, 0x6F7E_0000), (last, 0x6F7E_FFFF)] {
        let files = with(
            &format!("[store]\n\"pinned\" = {shop:#010X}\n"),
            &recipe(made),
        );
        assert!(check(&files).is_empty(), "{:?}", check(&files));
        let t = compiled(&files).unwrap();
        let pinned = t.shops.iter().find(|s| s.key == "pinned").unwrap();
        assert_eq!((pinned.id, pinned.pinned), (shop, true));
        let other = t.shops.iter().find(|s| s.key == "other").unwrap();
        assert!((first..=last).contains(&other.id) && other.id != shop);
        assert_eq!(t.crafts.recipes.keys().copied().collect::<Vec<_>>(), [made]);
    }

    // A shop pinned past an edge of its range, or at a recipe's id, is a problem.
    for shop in [0x6F0F_FFFF, 0x6F7E_0000, 0x6F7E_1601, 0x6FFF_FFFF] {
        let files = with(
            &format!("[store]\n\"pinned\" = {shop:#010X}\n"),
            &recipe(0x6F7E_1601),
        );
        let problems = compiled(&files).unwrap_err();
        assert_eq!(
            problems[0],
            format!(
                "town/server/stores.toml:1: world.lock gives store pinned {shop:#010X}, outside the shops' copies (0x6F100000 to 0x6F7DFFFF)"
            ),
            "{problems:?}"
        );
    }

    // Two shops one id.
    let files = with(
        "[store]\n\"other\" = 0x6F100005\n\"pinned\" = 0x6F100005\n",
        &recipe(0x6F7E_0000),
    );
    assert!(
        compiled(&files)
            .unwrap_err()
            .contains(&"world.lock: store: other and pinned are both given 0x6F100005".to_string()),
        "{:?}",
        compiled(&files)
    );

    // A recipe row past an edge of its range, or among the shops' copies or the install's own
    // states, is a problem.
    for made in [0x6F7D_FFFF, 0x6F7F_0000, 0x6F10_0000, 0x6F00_02BF] {
        let files = with("", &recipe(made));
        assert_eq!(
            check(&files)
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            [format!(
                "town/server/crafting.toml:1: recipe: {made:#010X} is outside the world's recipes (0x6F7E0000 to 0x6F7EFFFF)"
            )],
        );
    }

    // Two packs' recipe rows one id: a conflict, unless the world says which wins (one pack's row
    // twice is too, as `recipe_rows_compile_by_their_ids_and_a_step_names_the_recipes_it_teaches`
    // shows).
    let mut files = with("", &recipe(0x6F7E_0000));
    files.insert(
        "town-fixes/server/crafting.toml".into(),
        recipe(0x6F7E_0000).replace("product = 0x47002224", "product = 0x4700115B"),
    );
    let t = compiled(&files).unwrap();
    assert_eq!(
        t.crafts.recipes[&0x6F7E_0000].product, 0x4700_115B,
        "the fixes win"
    );
    edit(
        &mut files,
        "world.toml",
        "[[override]]\npack = \"town-fixes\"\nover = \"town\"\n",
        "",
    );
    assert!(
        check(&files).iter().any(|p| p
            .message
            .starts_with("recipe 0x6f7e0000 is set by pack town ")),
        "{:?}",
        check(&files)
    );

    // However many shops the world holds, a new one takes the next of the shops' copies, and none
    // of the recipes'.
    use yalain_world_db::compile::next_shop_id;
    assert_eq!(next_shop_id(&|_| false), Some(first));
    assert_eq!(next_shop_id(&|id| id < last), Some(last));
    assert_eq!(next_shop_id(&|id| id <= last), None);
}

/// An object states row names the templates whose objects hold a state, each with its first, the
/// states, when an object goes back and the changes items given make; a sequence row names a quest
/// and its uses in order, each a template and the state its object must be in, the lines said at a
/// right use and a wrong one, and the place its last right use takes the player to. Both compile
/// into the item rows; a state no row of the template names, a template of two rows, a template
/// the install lacks and a place the world lacks are problems.
/// Behaviour: server.puzzles.rows
#[test]
fn object_states_and_sequence_rows_compile_into_the_item_rows() {
    use yalain_content::item_rows::{ObjectStates, Sequence, StateChange};
    let prov = "prov = { from = \"authored\", by = \"a test\", note = \"a test\" }";
    let states = format!(
        "[[object_states]]\nkey = \"tiles\"\ntemplates = [{{ template = 0x4700115B, start = \"red\" }}]\n\
         states = [\"red\", \"white\"]\nreverts = 90\n\
         changes = [{{ item = 0x47002224, from = \"red\", to = \"white\" }}]\n{prov}\n"
    );
    let sequence = format!(
        "[[sequence]]\nkey = \"one\"\nquest = 0x40000088\n\
         uses = [{{ use = 0x4700115B, state = \"white\" }}, {{ use = 0x47002224 }}]\n\
         right = {{ table = 0x250029AC, string = 0x257C1464 }}\nwrong = {{ table = 0x250029AC, string = 0xFFFB8534 }}\nto = \"inn\"\n{prov}\n"
    );
    let mut files = fixture();
    files.insert(
        "town/server/puzzles.toml".into(),
        format!("{states}\n{sequence}"),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.items.object_states,
        [ObjectStates {
            key: "tiles".into(),
            templates: vec![(0x4700_115B, "red".into())],
            states: vec!["red".into(), "white".into()],
            reverts: Some(90.0),
            changes: vec![StateChange {
                item: 0x4700_2224,
                from: "red".into(),
                to: "white".into(),
            }],
        }]
    );
    assert_eq!(
        t.items.sequences,
        [Sequence {
            key: "one".into(),
            quest: Some(0x4000_0088),
            forgets_after: None,
            uses: vec![(0x4700_115B, Some("white".into())), (0x4700_2224, None)],
            objects: Vec::new(),
            wrong_starts_over: true,
            right: Some((0x257C_1464, 0x2500_29AC)),
            wrong: Some((0xFFFB_8534, 0x2500_29AC)),
            to: Some(yalain_content::quests::Place {
                cell: 0x77B8_0003,
                origin: [1.18, 53.42, 183.82],
                heading: yalain_world_db::compile::heading_byte(
                    yalain_world_db::compile::rotation_heading(
                        yalain_world_db::compile::heading_rotation(320.5),
                    ),
                ),
            }),
        }]
    );

    // A state the template's row doesn't name, a template of two rows, a template the install
    // lacks, a place the world lacks.
    for (what, files, wanted) in [
        (
            "an unknown place",
            format!(
                "{states}\n{}",
                sequence.replace("to = \"inn\"", "to = \"nowhere\"")
            ),
            "no place nowhere",
        ),
        (
            "an unknown state",
            format!(
                "{states}\n{}",
                sequence.replace("state = \"white\"", "state = \"blue\"")
            ),
            "holds no state blue",
        ),
        (
            "a template of two rows",
            format!("{states}\n{}", states.replace("\"tiles\"", "\"more\"")),
            "holds a state of another row",
        ),
        (
            "a template the install lacks",
            states.replace("template = 0x4700115B", "template = 0x47009999"),
            "template 47009999 is not in the install",
        ),
    ] {
        let mut f = fixture();
        f.insert("town/server/puzzles.toml".into(), files);
        let problems = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap_err();
        assert!(
            problems.iter().any(|p| p.to_string().contains(wanted)),
            "{what}: {problems:?}"
        );
    }

    // Their shapes.
    for bad in [
        states.replace("states = [\"red\", \"white\"]", "states = [\"red\"]"),
        states.replace(
            "states = [\"red\", \"white\"]",
            "states = [\"red\", \"red\"]",
        ),
        states.replace("start = \"red\"", "start = \"blue\""),
        states.replace("to = \"white\"", "to = \"blue\""),
        states.replace("reverts = 90", "reverts = 0"),
        states.replace(
            "templates = [{ template = 0x4700115B, start = \"red\" }]",
            "templates = []",
        ),
        sequence.replace(
            "uses = [{ use = 0x4700115B, state = \"white\" }, { use = 0x47002224 }]",
            "uses = []",
        ),
        sequence.replace("state = \"white\"", "state = \"White\""),
    ] {
        let mut f = fixture();
        f.insert("town/server/puzzles.toml".into(), bad.clone());
        assert!(read(&f).is_err(), "{bad}");
    }
}

/// A quest's name in the install's enumeration said as words: the leading `Quest` and underscores
/// left out, a word begun at a capital after a small letter, at the last of a run of capitals
/// before a small letter, and where a number begins or ends.
/// Behaviour: server.world-db.quest-name-in-words
#[test]
fn a_quests_enumeration_name_is_said_as_its_words() {
    use yalain_world_db::install::spoken_name;
    for (name, words) in [
        (
            "Quest_MarshTerrorMustBeStopped",
            "Marsh Terror Must Be Stopped",
        ),
        ("QuestMirraRelicAlabaster", "Mirra Relic Alabaster"),
        ("QuestTOMortal", "TO Mortal"),
        ("QuestDesolationMH", "Desolation MH"),
        ("Quest_DeadlyDummy60", "Deadly Dummy 60"),
        ("QuestIN", "IN"),
        ("Quest_Two_Words", "Two Words"),
        ("TheBeetleHunt", "The Beetle Hunt"),
    ] {
        assert_eq!(spoken_name(name).as_deref(), Some(words), "{name}");
    }
    assert_eq!(spoken_name("Quest"), None);
    assert_eq!(spoken_name("Quest_"), None);
}

/// A step's `escort` reads to its creature, icon, last phase, distance and portal rule, and
/// compiles to the escort table with its step whole; one whose creature has no `[[pet]]` row, one
/// lasting until a phase not after the step's own, one on a completing step and one that reads
/// wrong are problems.
/// Behaviour: server.quests.escorts-follow
#[test]
fn a_steps_escort_compiles_with_its_step_and_needs_a_pet_row_for_its_creature() {
    use yalain_content::escorts::Escort;
    let mut files = fixture();
    files.insert(
        "town/server/pets.toml".into(),
        "[[pet]]\neffect = 0x4700115B\ntemplate = 0x4700115B\nflags = 8\nprov = { from = \"authored\" }\n"
            .into(),
    );
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "update = \"bestow\"\n",
        "update = \"bestow\"\nescort = { template = 0x4700115B, icon = 0x4100034B, until = 2, far = 60, portal_fails = true }\n",
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let e = &t.content.escorts.steps;
    assert_eq!(e.len(), 1);
    assert_eq!(
        (e[0].0.trigger, e[0].0.update),
        (Trigger::Use(0x4700_33D0), Update::Bestow)
    );
    assert!(t.quests.steps.contains(&e[0].0), "the step whole");
    assert_eq!(
        e[0].1,
        Escort {
            template: 0x4700_115B,
            icon: 0x4100_034B,
            until: Some(2),
            far: Some(60.0),
            portal_fails: true,
        }
    );
    // No pet row for it.
    let mut f = files.clone();
    f.remove("town/server/pets.toml");
    let problems = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems
            .iter()
            .any(|p| p.to_string().contains("no [[pet]] row")),
        "{problems:?}"
    );
    // Lasting until the phase it starts at.
    let mut f = files.clone();
    edit(
        &mut f,
        "town/server/quests/40000088.toml",
        "until = 2",
        "until = 1",
    );
    let problems = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems
            .iter()
            .any(|p| p.to_string().contains("until must be after the phase")),
        "{problems:?}"
    );
    // On a step that completes its quest.
    let mut f = files.clone();
    edit(
        &mut f,
        "town/server/quests/40000088.toml",
        "update = \"complete\"\nxp = 40\n",
        "update = \"complete\"\nxp = 40\nescort = { template = 0x4700115B }\n",
    );
    let problems = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems
            .iter()
            .any(|p| p.to_string().contains("leaves nothing to escort")),
        "{problems:?}"
    );
    for bad in [
        "escort = { icon = 1 }",
        "escort = { template = 0x4700115B, until = 0 }",
        "escort = { template = 0x4700115B, far = -1 }",
        "escort = { template = 0x4700115B, portal_fails = 1 }",
        "escort = { template = 0x4700115B, lasts = 3 }",
    ] {
        let mut f = files.clone();
        edit(
            &mut f,
            "town/server/quests/40000088.toml",
            "escort = { template = 0x4700115B, icon = 0x4100034B, until = 2, far = 60, portal_fails = true }",
            bad,
        );
        assert!(read(&f).is_err(), "{bad}");
    }
}

/// A step's trigger may give any item of a class, and a give that moves no quest may take one; the
/// class compiles to the trigger and to the class gives' table, and a give naming both an item and
/// a class, or a class trigger that reads wrong, is a problem.
/// Behaviour: server.gives.any-item-of-a-class
#[test]
fn a_give_of_a_class_compiles_to_its_trigger_and_to_the_class_gives() {
    let mut files = fixture();
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "trigger = { give = 0x470020B9, to = 0x470033D0 }",
        "trigger = { give_class = 0x1049, to = 0x470033D0 }",
    );
    files.insert(
        "town/server/gives/470033D0.toml".into(),
        "[[give]]\nkey = \"weapons\"\nto = 0x470033D0\nitem_class = 0x1049\ngives = [0x470020B9]\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(t
        .quests
        .steps
        .iter()
        .any(|s| s.trigger == Trigger::GiveClass(0x1049, 0x4700_33D0)));
    let c: Vec<(usize, u32)> = t
        .content
        .class_gives
        .iter()
        .map(|(i, c)| (*i, *c))
        .collect();
    let row = t
        .quests
        .gives
        .iter()
        .position(|g| g.to == 0x4700_33D0 && g.gives == [0x4700_20B9])
        .expect("the give");
    assert_eq!(c, vec![(row, 0x1049)], "by its row");
    assert_eq!(t.quests.gives[row].item, None);
    for (path, from, to) in [
        (
            "town/server/gives/470033D0.toml",
            "item_class = 0x1049",
            "item_class = 0x1049\nitem = 0x470020B9",
        ),
        (
            "town/server/quests/40000088.toml",
            "{ give_class = 0x1049, to = 0x470033D0 }",
            "{ give_class = 0x1049 }",
        ),
    ] {
        let mut f = files.clone();
        edit(&mut f, path, from, to);
        assert!(read(&f).is_err(), "{to}");
    }
}

/// A quest's `companion_of` compiles to the quests that go with the one it names; one naming
/// itself, or a quest with no row, is a problem.
/// Behaviour: server.quests.companions-end-with-their-bearers
#[test]
fn a_quests_companion_of_compiles_to_the_quest_it_goes_with() {
    let mut files = fixture();
    let companion = |of: &str| {
        format!(
            "[[quest]]
id = 0x40000089
id_name = \"QuestRescueHoldProtect\"
companion_of = {of}
prov = {{ from = \"authored\" }}
"
        )
    };
    files.insert(
        "town/server/quests/40000089.toml".into(),
        companion("0x40000088"),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.content.companions.get(&0x4000_0088),
        Some(&vec![0x4000_0089])
    );
    assert_eq!(t.content.companions.len(), 1);
    for (of, says) in [
        ("0x40000089", "cannot go with itself"),
        ("0x40000099", "quest 40000099 has no row"),
    ] {
        let mut f = files.clone();
        f.insert("town/server/quests/40000089.toml".into(), companion(of));
        let problems = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap_err();
        assert!(
            problems.iter().any(|p| p.to_string().contains(says)),
            "{of}: {problems:?}"
        );
    }
}

/// The test world with one more quest's step, needing the quest at `needs`.
fn with_step_of(mut files: Files, quest: u32, needs: u32) -> Files {
    files.insert(
        format!("town/server/quests/{quest:08X}.toml"),
        format!(
            "[[step]]\nkey = \"extra\"\nquest = {quest:#010X}\nneeds = {needs}\n\
             trigger = {{ use = 0x470033D0 }}\nupdate = \"complete\"\nprov = {{ from = \"authored\" }}\n"
        ),
    );
    files
}

/// The problems of the steps of a database's merged rows that never run, against an install.
fn unrun(files: &Files, install: &Fake) -> Vec<String> {
    assert_eq!(check(files), Vec::new());
    unrun_steps(&merge(&read(files).unwrap()).unwrap(), install)
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// A step whose quest has no `[[quest]]` row, at any phase it needs, is a problem naming its file,
/// its pack, its key and the quest; with the quest's row, it is none.
#[test]
fn a_step_whose_quest_has_no_row_never_runs() {
    assert_eq!(unrun(&fixture(), &Fake::new()), Vec::<String>::new());
    for needs in [0, 1, 3] {
        let files = with_step_of(fixture(), 0x4000_0089, needs);
        assert_eq!(
            unrun(&files, &Fake::new()),
            ["town/server/quests/40000089.toml:1: [[step]] extra of pack town: quest 40000089 has no [[quest]] row and is no subquest of one, so the step never runs"],
            "needs {needs}"
        );
        let mut with_row = files.clone();
        with_row
            .get_mut("town/server/quests/40000089.toml")
            .unwrap()
            .push_str("\n[[quest]]\nid = 0x40000089\nprov = { from = \"authored\" }\n");
        assert_eq!(
            unrun(&with_row, &Fake::new()),
            Vec::<String>::new(),
            "needs {needs}"
        );
    }
}

/// A step of a subquest of a quest with a row runs with no row of its own, its definition the
/// install's; one of a subquest the install holds no definition of never moves it.
#[test]
fn a_subquests_step_runs_by_the_install_definition() {
    let mut install = Fake::new();
    install.subquests = vec![yalain_content::quests::Subquests {
        phase: 2,
        quests: vec![0x4000_0089, 0x4000_0090],
        any: false,
    }];
    let files = with_step_of(fixture(), 0x4000_0089, 1);
    assert_eq!(unrun(&files, &install), Vec::<String>::new());
    assert_eq!(unrun(&files, &Fake::new()).len(), 1);
    let files = with_step_of(fixture(), 0x4000_0090, 1);
    assert_eq!(
        unrun(&files, &install),
        ["town/server/quests/40000090.toml:1: [[step]] extra of pack town: quest 40000090 is a subquest the install holds no definition of, so the step never moves it"]
    );
}

/// The test world with one more static object, `lever@77B7`, a sign beside the gate.
fn with_lever(mut files: Files) -> Files {
    files
        .get_mut("town/server/landblocks/77B7.toml")
        .unwrap()
        .push_str(
            "\n[[object]]\nkey = \"lever\"\nkind = \"static\"\nid = 0x4077B70000000003\n\
             template = 0x4700115B\nat = [119.0, 111.0, 250.0]\nprov = { from = \"authored\" }\n",
        );
    files
}

/// The place in the compiled pack of the test world's placed object of this id.
fn placed_at(t: &yalain_world_db::compile::Tables, id: u64) -> usize {
    t.content
        .objects
        .iter()
        .position(|o| o.object == Some(id))
        .expect("placed")
}

#[test]
fn a_lever_row_names_its_levers_and_doors_by_placement_and_compiles_to_the_lever_table() {
    let mut files = with_lever(fixture());
    files.insert(
        "town/server/levers.toml".into(),
        "[[lever]]\nkey = \"gate-lever\"\nlevers = [\"lever@77B7\"]\nopens = [\"gate@77B7\"]\n\
         open_for = 20\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let lever = placed_at(&t, 0x4077_B700_0000_0003);
    let gate = placed_at(&t, 0x4077_B700_0000_0001);
    assert_eq!(
        t.content.levers.rows,
        vec![yalain_content::levers::Lever {
            key: "gate-lever".into(),
            levers: vec![lever],
            opens: vec![gate],
            open_for: Some(20.0),
            within: None,
        }]
    );

    let mut bad = files.clone();
    edit(
        &mut bad,
        "town/server/levers.toml",
        "opens = [\"gate@77B7\"]",
        "opens = [\"nowhere@77B7\"]",
    );
    assert!(
        check(&bad)
            .iter()
            .any(|p| p.to_string().contains("opens: no object nowhere@77B7")),
        "{:?}",
        check(&bad)
    );
    let problems = compile(&merge(&read(&bad).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems.iter().any(|p| p
            .to_string()
            .contains("opens: no placed object nowhere@77B7 is served")),
        "{problems:?}"
    );
    let mut bad = files;
    edit(
        &mut bad,
        "town/server/levers.toml",
        "open_for = 20",
        "open_for = 0",
    );
    assert!(
        check(&bad)
            .iter()
            .any(|p| p.to_string().contains("open_for: above 0")),
        "{:?}",
        check(&bad)
    );
}

#[test]
fn a_guarded_row_names_its_camp_and_objects_by_placement_and_compiles_to_the_guard_table() {
    let mut files = with_lever(fixture());
    files.insert(
        "town/server/puzzles.toml".into(),
        "[[guarded]]\nkey = \"rift\"\ncamp = \"beetles@77B7\"\nobjects = [\"lever@77B7\"]\n\
         refused = { table = 0x250028EF, string = 0xC844788A }\nhidden = true\ngone_for = 30\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let camp = t
        .spawns
        .camps
        .iter()
        .position(|c| c.id == "beetles")
        .unwrap();
    assert_eq!(
        t.content.guards.rows,
        vec![yalain_content::guards::Guarded {
            key: "rift".into(),
            camp,
            objects: vec![placed_at(&t, 0x4077_B700_0000_0003)],
            refused: Some((0xC844_788A, 0x2500_28EF)),
            hidden: true,
            gone_for: Some(30.0),
        }]
    );

    for (from, to, says) in [
        (
            "camp = \"beetles@77B7\"",
            "camp = \"wasps@77B7\"",
            "camp: no camp wasps@77B7",
        ),
        (
            "camp = \"beetles@77B7\"",
            "camp = \"beetles\"",
            "camp: a camp is named key@XXYY",
        ),
        (
            "objects = [\"lever@77B7\"]",
            "objects = [\"nowhere@77B7\"]",
            "objects: no object nowhere@77B7",
        ),
        ("gone_for = 30", "gone_for = 0", "gone_for: above 0"),
        (
            "objects = [\"lever@77B7\"]",
            "objects = []",
            "objects: at least one",
        ),
    ] {
        let mut bad = files.clone();
        edit(&mut bad, "town/server/puzzles.toml", from, to);
        assert!(
            check(&bad).iter().any(|p| p.to_string().contains(says)),
            "{to}: {:?}",
            check(&bad)
        );
    }
}

#[test]
fn a_shifting_row_names_its_objects_by_placement_and_compiles_to_the_shift_table() {
    let mut files = with_lever(fixture());
    files.insert(
        "town/server/puzzles.toml".into(),
        "[[shifting]]\n\
         key = \"remains\"\n\
         objects = [\"lever@77B7\", \"gate@77B7\"]\n\
         gone_for = 30\n\
         moves_after = 600\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let gate = placed_at(&t, 0x4077_B700_0000_0001);
    assert_eq!(
        t.content.shifting.rows,
        vec![yalain_content::shifting::Shifting {
            key: "remains".into(),
            objects: vec![placed_at(&t, 0x4077_B700_0000_0003), gate],
            gone_for: Some(30.0),
            moves_after: Some(600.0),
        }]
    );

    for (from, to, says) in [
        (
            "\"gate@77B7\"]",
            "\"nowhere@77B7\"]",
            "objects: no object nowhere@77B7",
        ),
        (
            "objects = [\"lever@77B7\", \"gate@77B7\"]",
            "objects = [\"lever@77B7\"]",
            "objects: at least two",
        ),
        ("gone_for = 30", "gone_for = 0", "gone_for: above 0"),
        (
            "moves_after = 600",
            "moves_after = -1",
            "moves_after: above 0",
        ),
    ] {
        let mut bad = files.clone();
        edit(&mut bad, "town/server/puzzles.toml", from, to);
        assert!(
            check(&bad).iter().any(|p| p.to_string().contains(says)),
            "{to}: {:?}",
            check(&bad)
        );
    }
    // An object in two rows is a problem of the compile.
    let mut twice = files.clone();
    twice.get_mut("town/server/puzzles.toml").unwrap().push_str(
        "\n\
         [[shifting]]\n\
         key = \"again\"\n\
         objects = [\"gate@77B7\", \"lever@77B7\"]\n\
         prov = { from = \"authored\" }\n",
    );
    let problems =
        compile(&merge(&read(&twice).unwrap()).unwrap(), &Fake::new()).expect_err("refused");
    assert!(
        problems
            .iter()
            .any(|p| p.to_string().contains("shifts in another row")),
        "{problems:?}"
    );
}

#[test]
fn a_hazard_row_names_its_objects_by_placement_and_its_spots_and_compiles_to_the_hazard_table() {
    use yalain_content::hazards::{Harm, Hazard};
    let mut files = with_lever(fixture());
    files.insert(
        "town/server/puzzles.toml".into(),
        "[[hazard]]\n\
         key = \"splendor\"\n\
         objects = [\"gate@77B7\"]\n\
         used = true\n\
         touch = 2.5\n\
         effects = [{ effect = 0x6F0011EF, spellcraft = 20 }, { effect = 0x6F001C66 }]\n\
         kills = true\n\
         prov = { from = \"authored\" }\n\
         \n\
         [[hazard]]\n\
         key = \"floor\"\n\
         spots = [{ cell = 0x77B70100, at = [10.0, 20.0, -0.9] }]\n\
         touch = 6\n\
         harm = 40\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.content.hazards.rows,
        vec![
            Hazard {
                key: "splendor".into(),
                objects: vec![placed_at(&t, 0x4077_B700_0000_0001)],
                spots: Vec::new(),
                used: true,
                touch: Some(2.5),
                effects: vec![(0x6F00_11EF, 20.0), (0x6F00_1C66, 1.0)],
                harm: Some(Harm::All),
            },
            Hazard {
                key: "floor".into(),
                objects: Vec::new(),
                spots: vec![(0x77B7_0100, [10.0, 20.0, -0.9])],
                used: false,
                touch: Some(6.0),
                effects: Vec::new(),
                harm: Some(Harm::Points(40)),
            },
        ]
    );

    for (from, to, says) in [
        (
            "objects = [\"gate@77B7\"]",
            "objects = [\"nowhere@77B7\"]",
            "objects: no object nowhere@77B7",
        ),
        (
            "objects = [\"gate@77B7\"]",
            "spots = [{ cell = 0x77B70100, at = [1.0, 2.0, 3.0] }]",
            "used: only a row with objects is used",
        ),
        (
            "spots = [{ cell = 0x77B70100, at = [10.0, 20.0, -0.9] }]\n",
            "",
            "objects: at least one object or spot",
        ),
        ("touch = 6", "touch = 0", "touch: above 0"),
        (
            "touch = 6\n",
            "",
            "touch: a row harms at a use or a touch, or both",
        ),
        ("harm = 40", "harm = 0", "harm: above 0"),
        (
            "kills = true",
            "kills = true\nharm = 3",
            "harm: a row that kills takes no harm of its own",
        ),
        (
            "harm = 40\n",
            "",
            "effects: a row puts effects on, harms or kills",
        ),
    ] {
        let mut bad = files.clone();
        edit(&mut bad, "town/server/puzzles.toml", from, to);
        assert!(
            check(&bad).iter().any(|p| p.to_string().contains(says)),
            "{to}: {:?}",
            check(&bad)
        );
    }
}

#[test]
fn a_wanting_row_names_its_objects_by_placement_and_weighted_set_and_compiles_to_the_want_table() {
    let mut files = with_lever(fixture());
    files.insert(
        "town/server/puzzles.toml".into(),
        "[[wanting]]\n\
         key = \"crystals\"\n\
         objects = [\"lever@77B7\", \"gate@77B7\"]\n\
         items = [{ template = 0x470013E9, weight = 1 }, { template = 0x470013EA, weight = 2 }]\n\
         refused = { table = 0x250028F0, string = 0xC844788B }\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let gate = placed_at(&t, 0x4077_B700_0000_0001);
    assert_eq!(
        t.content.wanting.rows,
        vec![yalain_content::wanting::Wanting {
            key: "crystals".into(),
            objects: vec![placed_at(&t, 0x4077_B700_0000_0003), gate],
            items: vec![(0x4700_13E9, 1), (0x4700_13EA, 2)],
            refused: Some((0xC844_788B, 0x2500_28F0)),
        }]
    );

    for (from, to, says) in [
        (
            "\"gate@77B7\"]",
            "\"nowhere@77B7\"]",
            "objects: no object nowhere@77B7",
        ),
        (
            "objects = [\"lever@77B7\", \"gate@77B7\"]",
            "objects = []",
            "objects: at least one",
        ),
        (
            ", { template = 0x470013EA, weight = 2 }]",
            "]",
            "items: ",
        ),
        ("weight = 2", "weight = 0", "items: "),
        ("0x470013EA", "0x470013E9", "items: each template once"),
        (
            "items = [{ template = 0x470013E9, weight = 1 }, { template = 0x470013EA, weight = 2 }]\n",
            "",
            "items: missing",
        ),
    ] {
        let mut bad = files.clone();
        edit(&mut bad, "town/server/puzzles.toml", from, to);
        assert!(
            check(&bad).iter().any(|p| p.to_string().contains(says)),
            "{to}: {:?}",
            check(&bad)
        );
    }
    // An object in two rows is a problem of the compile.
    let mut twice = files.clone();
    twice.get_mut("town/server/puzzles.toml").unwrap().push_str(
        "\n\
         [[wanting]]\n\
         key = \"again\"\n\
         objects = [\"gate@77B7\"]\n\
         items = [{ template = 0x470013E9, weight = 1 }, { template = 0x470013EB, weight = 1 }]\n\
         prov = { from = \"authored\" }\n",
    );
    let problems =
        compile(&merge(&read(&twice).unwrap()).unwrap(), &Fake::new()).expect_err("refused");
    assert!(
        problems
            .iter()
            .any(|p| p.to_string().contains("wants by another row")),
        "{problems:?}"
    );
}

#[test]
fn an_allegiance_hall_row_names_its_stone_and_place_and_compiles_to_the_hall_table() {
    let mut files = with_lever(fixture());
    edit(
        &mut files,
        "town/server/places.toml",
        "heading = 320.5\n",
        "heading = 320.5\ndestination = \"dng_test_allegiancerecall1\"\n",
    );
    files.insert(
        "town/server/allegiance.toml".into(),
        "[[allegiance_hall]]\n\
         key = \"town-hall\"\n\
         stone = \"lever@77B7\"\n\
         place = \"inn\"\n\
         cost = 20000\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let rows = &t.content.halls.rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key, "town-hall");
    assert_eq!(rows[0].stone, placed_at(&t, 0x4077_B700_0000_0003));
    assert_eq!(rows[0].place.cell, 0x77B8_0003);
    assert_eq!(rows[0].place.origin, [1.18, 53.42, 183.82]);
    assert_eq!(rows[0].name, "dng_test_allegiancerecall1");
    assert_eq!(rows[0].cost, 20_000);

    for (from, to, says) in [
        (
            "\"lever@77B7\"",
            "\"nowhere@77B7\"",
            "stone: no object nowhere@77B7",
        ),
        ("stone = \"lever@77B7\"\n", "", "stone: missing"),
        ("place = \"inn\"\n", "", "place: missing"),
        (
            "place = \"inn\"",
            "place = \"stable\"",
            "place: no place stable",
        ),
        ("cost = 20000", "cost = -1", "cost: "),
    ] {
        let mut bad = files.clone();
        edit(&mut bad, "town/server/allegiance.toml", from, to);
        assert!(
            check(&bad).iter().any(|p| p.to_string().contains(says)),
            "{to}: {:?}",
            check(&bad)
        );
    }
    // A stone two halls name is a problem of the compile.
    let mut twice = files.clone();
    twice
        .get_mut("town/server/allegiance.toml")
        .unwrap()
        .push_str(
            "\n\
         [[allegiance_hall]]\n\
         key = \"again\"\n\
         stone = \"lever@77B7\"\n\
         place = \"inn\"\n\
         prov = { from = \"authored\" }\n",
        );
    let problems =
        compile(&merge(&read(&twice).unwrap()).unwrap(), &Fake::new()).expect_err("refused");
    assert!(
        problems
            .iter()
            .any(|p| p.to_string().contains("is another hall's")),
        "{problems:?}"
    );
    // A place with no destination name gives the hall none.
    let mut unnamed = files.clone();
    edit(
        &mut unnamed,
        "town/server/places.toml",
        "destination = \"dng_test_allegiancerecall1\"\n",
        "",
    );
    let t = compile(&merge(&read(&unnamed).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(t.content.halls.rows[0].name, "");
}

#[test]
fn a_defense_row_names_its_device_attackers_and_what_it_leaves_and_bad_ones_are_problems() {
    use yalain_content::defenses::Defense;
    let mut files = fixture();
    files.insert(
        "town/server/creatures.toml".into(),
        "[[defense]]\ndevice = 0x4700115B\nholds = 180\nspawns = [{ template = 0x47002224, weight = 1 }]\n\
         population = 3\nradius = 12\nthen = 0x470020B9\nthen_lasts = 120\n\
         says = [{ at = 0, line = { table = 0x250026BE, string = 0x8B69133E } }, { at = 90, line = { table = 0x250026BE, string = 0xBB6BB931 } }]\n\
         hurt_line = { table = 0x250026BE, string = 0x2FA8FC8E }\nheld_line = { table = 0x250026BE, string = 0xFF1D266D }\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.content.defenses.rows,
        vec![Defense {
            device: 0x4700_115B,
            holds: 180.0,
            spawns: vec![(0x4700_2224, 1)],
            population: 3,
            regen: None,
            radius: 12.0,
            then: Some(0x4700_20B9),
            then_lasts: Some(120),
            says: vec![
                (0.0, (0x8B69_133E, 0x2500_26BE)),
                (90.0, (0xBB6B_B931, 0x2500_26BE))
            ],
            hurt_line: Some((0x2FA8_FC8E, 0x2500_26BE)),
            held_line: Some((0xFF1D_266D, 0x2500_26BE)),
            then_name: None,
        }]
    );
    assert!(merge(&read(&files).unwrap())
        .unwrap()
        .rows
        .iter()
        .filter_map(yalain_world_db::merge::item)
        .any(|i| i.to_string() == "defense 0x4700115b"));

    for (from, to) in [
        ("holds = 180", "holds = 0"),
        ("population = 3", "population = 0"),
        (
            "spawns = [{ template = 0x47002224, weight = 1 }]",
            "spawns = []",
        ),
        (
            "spawns = [{ template = 0x47002224, weight = 1 }]",
            "spawns = [{ template = 0x47002224, weight = 0 }]",
        ),
        ("then = 0x470020B9\n", ""),
        ("then_lasts = 120", "then_lasts = 0"),
        ("at = 90", "at = 200"),
        ("at = 0,", "at = 100,"),
        ("at = 0,", "at = -1,"),
    ] {
        let mut bad = files.clone();
        edit(&mut bad, "town/server/creatures.toml", from, to);
        assert!(read(&bad).is_err(), "{to}");
    }
    let mut bad = files;
    edit(
        &mut bad,
        "town/server/creatures.toml",
        "device = 0x4700115B",
        "device = 0x47009999",
    );
    let problems = compile(&merge(&read(&bad).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems.iter().any(|p| p
            .to_string()
            .contains("device: template 47009999 is not in the install")),
        "{problems:?}"
    );
}

fn offering_world() -> Files {
    let mut files = with_lever(fixture());
    files.insert(
        "town/server/offerings.toml".into(),
        "[[offering]]\nkey = \"altar\"\nobject = \"keeper@77B7\"\n\
         takes = [{ item = 0x47002224, shows = \"lever@77B7\" }, { item = 0x470020BB }]\n\
         opens = [\"gate@77B7\"]\nlasts = 300\nprov = { from = \"authored\" }\n"
            .into(),
    );
    files
}

#[test]
fn an_offering_row_names_its_object_parts_and_what_it_opens_and_compiles_to_the_offering_table() {
    use yalain_content::offerings::{Offering, Part};
    let files = offering_world();
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let keeper = t
        .content
        .objects
        .iter()
        .position(|o| o.template == 0x4700_33D0)
        .expect("the keeper");
    let flare = placed_at(&t, 0x4077_B700_0000_0003);
    let gate = placed_at(&t, 0x4077_B700_0000_0001);
    assert_eq!(
        t.content.offerings.offerings,
        vec![Offering {
            key: "altar".into(),
            object: keeper,
            takes: vec![
                Part {
                    item: 0x4700_2224,
                    shows: Some(flare)
                },
                Part {
                    item: 0x4700_20BB,
                    shows: None
                },
            ],
            opens: vec![gate],
            lasts: 300,
        }]
    );

    let mut twice = offering_world();
    edit(
        &mut twice,
        "town/server/offerings.toml",
        "{ item = 0x470020BB }",
        "{ item = 0x47002224 }",
    );
    assert!(
        check(&twice).iter().any(|p| p
            .to_string()
            .contains("takes: at least one, each item once")),
        "{:?}",
        check(&twice)
    );
    let mut two = offering_world();
    two.get_mut("town/server/offerings.toml").unwrap().push_str(
        "\n[[offering]]\nkey = \"altar-2\"\nobject = \"keeper@77B7\"\n\
         takes = [{ item = 0x470020BB }]\nopens = [\"gate@77B7\"]\nlasts = 60\n\
         prov = { from = \"authored\" }\n",
    );
    let problems = compile(&merge(&read(&two).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems
            .iter()
            .any(|p| p.to_string().contains("takes another row's offering")),
        "{problems:?}"
    );
}

/// A sequence row's use may name a placed object (`key@XXYY`) in place of a template: it compiles to
/// that object's place in the pack and its template, a use naming a template to none; a row may
/// start over only for an object already used. An object the world lacks is a problem to the
/// check and the build, and a use naming both a template and an object is refused.
/// Behaviour: server.puzzles.rows
#[test]
fn a_sequence_row_names_its_uses_by_placement_and_whether_a_wrong_use_starts_over() {
    let mut files = with_lever(fixture());
    files
        .get_mut("town/server/landblocks/77B7.toml")
        .unwrap()
        .push_str(
            "\n[[object]]\nkey = \"pillar\"\nkind = \"static\"\nid = 0x4077B70000000004\n\
             template = 0x4700115B\nat = [121.0, 111.0, 250.0]\nprov = { from = \"authored\" }\n",
        );
    let row = "[[sequence]]\nkey = \"pillars\"\nquest = 0x40000088\n\
               uses = [{ object = \"pillar@77B7\" }, { object = \"lever@77B7\" }, { use = 0x47002224 }]\n\
               wrong_starts_over = false\nprov = { from = \"authored\" }\n";
    files.insert("town/server/puzzles.toml".into(), row.to_string());
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let pillar = placed_at(&t, 0x4077_B700_0000_0004);
    let lever = placed_at(&t, 0x4077_B700_0000_0003);
    let q = &t.items.sequences[0];
    assert_eq!(
        q.uses,
        vec![
            (0x4700_115B, None),
            (0x4700_115B, None),
            (0x4700_2224, None)
        ]
    );
    assert_eq!(q.objects, vec![Some(pillar), Some(lever), None]);
    assert!(!q.wrong_starts_over);
    let mut bad = files.clone();
    edit(
        &mut bad,
        "town/server/puzzles.toml",
        "pillar@77B7",
        "nowhere@77B7",
    );
    assert!(
        check(&bad)
            .iter()
            .any(|p| p.to_string().contains("uses: no object nowhere@77B7")),
        "{:?}",
        check(&bad)
    );
    let problems = compile(&merge(&read(&bad).unwrap()).unwrap(), &Fake::new()).unwrap_err();
    assert!(
        problems.iter().any(|p| p
            .to_string()
            .contains("uses: no placed object nowhere@77B7")),
        "{problems:?}"
    );
    let mut bad = files;
    edit(
        &mut bad,
        "town/server/puzzles.toml",
        "{ object = \"pillar@77B7\" }",
        "{ object = \"pillar@77B7\", use = 0x4700115B }",
    );
    assert!(read(&bad).is_err());
}

/// An event's windows may follow the game's clock: its hours (a 24-hour clock of the game's day)
/// or its day or night; a window of the game's names nothing else.
/// Behaviour: server.events.windows-by-the-game
#[test]
fn an_event_row_reads_windows_of_the_games_hours_day_and_night() {
    use yalain_content::events::Window;
    let mut files = fixture();
    let row = "[[event]]\nkey = \"daylight\"\n\
               when = [{ game = \"day\" }, { game = \"night\" }, \
               { game = \"hours\", from = \"06:00\", until = \"18:30\" }]\n\
               prov = { from = \"authored\" }\n";
    files.insert("town/server/events.toml".into(), row.to_string());
    let db = read(&files).unwrap();
    let when = db
        .rows()
        .find_map(|l| match &l.row {
            Row::Event(e) => Some(e.when.clone()),
            _ => None,
        })
        .expect("the event");
    assert_eq!(
        when,
        vec![
            Window::GameDay { night: false },
            Window::GameDay { night: true },
            Window::GameHours {
                from: 6 * 3600,
                until: 18 * 3600 + 1800
            },
        ]
    );
    for (from, to) in [
        ("{ game = \"day\" }", "{ game = \"day\", from = \"06:00\" }"),
        ("{ game = \"day\" }", "{ game = \"noon\" }"),
        ("from = \"06:00\", ", ""),
        ("game = \"hours\", ", "game = \"hours\", days = [\"mon\"], "),
    ] {
        files.insert("town/server/events.toml".into(), row.replacen(from, to, 1));
        assert!(read(&files).is_err(), "{from} to {to}");
    }
}

#[test]
fn a_row_that_makes_something_reads_the_name_it_gives_it() {
    use yalain_content::Words;
    const PATH: &str = "town/server/made.toml";
    let mut files = fixture();
    let rows = "[[death_spawn]]\neffect = \"Eff_OpensTheLair\"\ntemplate = 0x47000C8C\n\
                offset = [0.0, 2.0, 0.0]\nname = { table = 0x25001B44, string = 0x1B6D27C1 }\n\
                prov = { from = \"authored\" }\n\n\
                [[defense]]\ndevice = 0x4700115B\nholds = 180\nspawns = [{ template = 0x47002224, weight = 1 }]\n\
                population = 3\nthen = 0x470020B9\nthen_name_text = \"Way Out\"\nprov = { from = \"authored\" }\n\n\
                [[effect_rule]]\neffect = \"Eff_PlaceTorchFestival\"\nplaces = 0x47002224\n\
                name_text = \"Festival Torch\"\nprov = { from = \"authored\" }\n";
    files.insert(PATH.into(), rows.to_string());
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.death_spawns["Eff_OpensTheLair"].name,
        Some(Words::Ref(0x1B6D_27C1, 0x2500_1B44))
    );
    assert_eq!(
        t.content.defenses.rows[0].then_name,
        Some(Words::Literal("Way Out".into()))
    );
    assert_eq!(
        t.effect_rules.places_named["Eff_PlaceTorchFestival"].name,
        Some(Words::Literal("Festival Torch".into()))
    );
    // A reference and prose: the reference names it.
    files.insert(
        PATH.into(),
        rows.replacen(
            "prov = { from = \"authored\" }\n\n[[defense]]",
            "name_text = \"Ignored\"\nprov = { from = \"authored\" }\n\n[[defense]]",
            1,
        ),
    );
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert_eq!(
        t.death_spawns["Eff_OpensTheLair"].name,
        Some(Words::Ref(0x1B6D_27C1, 0x2500_1B44))
    );
    // A name of nothing made; a name that is no reference.
    for (from, to) in [
        ("then = 0x470020B9\n", ""),
        ("places = 0x47002224\n", ""),
        (
            "name = { table = 0x25001B44, string = 0x1B6D27C1 }",
            "name = 7",
        ),
    ] {
        files.insert(PATH.into(), rows.replacen(from, to, 1));
        assert!(read(&files).is_err(), "{from} to {to}");
    }
    // A creature is named by a string reference alone, as its corpse is after it; so is what a
    // device leaves.
    files.insert(
        PATH.into(),
        rows.replacen("template = 0x47000C8C", "template = 0x47002226", 1)
            .replacen(
                "name = { table = 0x25001B44, string = 0x1B6D27C1 }",
                "name_text = \"Hound\"",
                1,
            ),
    );
    let problems = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new())
        .err()
        .unwrap_or_default();
    assert!(
        problems
            .iter()
            .any(|p| p.message.contains("name_text: a creature")),
        "{problems:?}"
    );
    files.insert(
        PATH.into(),
        rows.replacen("then = 0x470020B9", "then = 0x47002226", 1),
    );
    let problems = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new())
        .err()
        .unwrap_or_default();
    assert!(
        problems
            .iter()
            .any(|p| p.message.contains("then_name_text: a creature")),
        "{problems:?}"
    );
}

/// A sequence row with no quest keeps its own count, forgotten after its `forgets_after`; a step
/// and a give may wait on it, at a count or done, and compile with their gates. A gate naming an
/// order the world lacks, one counted by its quest, or a count past its uses is a problem; a time
/// to forget on a quest's order, or a gate both at a count and done, is refused.
#[test]
fn a_sequence_row_of_its_own_count_and_the_steps_and_gives_waiting_on_it() {
    use yalain_content::item_rows::{SequenceGate, SequenceNeed};
    const PATH: &str = "town/server/temple.toml";
    let mut files = fixture();
    let rows = "[[sequence]]\nkey = \"pillars\"\n\
                uses = [{ use = 0x4700115B }, { use = 0x47002224 }]\nforgets_after = 600\n\
                prov = { from = \"authored\" }\n\n\
                [[step]]\nkey = \"in\"\nquest = 0x40000088\nneeds = 0\ntrigger = { use = 0x470033D0 }\n\
                update = \"bestow\"\nrequires = [{ sequence = \"pillars\", done = true }]\n\
                prov = { from = \"authored\" }\n\n\
                [[give]]\nkey = \"gem\"\nto = 0x470033D0\nitem = 0x470020BB\n\
                requires = [{ sequence = \"pillars\", at = 1 }]\nprov = { from = \"authored\" }\n";
    files.insert(PATH.into(), rows.to_string());
    assert!(check(&files).is_empty(), "{:?}", check(&files));
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let q = &t.items.sequences[0];
    assert_eq!((q.quest, q.forgets_after), (None, Some(600.0)));
    let gate = |need| SequenceGate {
        key: "pillars".into(),
        need,
    };
    let steps: Vec<_> = t
        .items
        .sequence_steps
        .iter()
        .map(|(s, g)| (s.key.as_str(), g.clone()))
        .collect();
    assert_eq!(steps, [("in", gate(SequenceNeed::Done))]);
    let gives: Vec<_> = t
        .items
        .sequence_gives
        .iter()
        .map(|(_, g)| g.clone())
        .collect();
    assert_eq!(gives, [gate(SequenceNeed::At(1))]);
    // Problems for the build.
    for (from, to, says) in [
        (
            "sequence = \"pillars\", done",
            "sequence = \"columns\", done",
            "no [[sequence]] columns",
        ),
        ("at = 1", "at = 3", "has 2 uses, not 3"),
        (
            "forgets_after = 600\n",
            "quest = 0x40000088\n",
            "counts by its quest's phase",
        ),
    ] {
        files.insert(PATH.into(), rows.replacen(from, to, 1));
        let problems = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new())
            .err()
            .unwrap_or_default();
        assert!(
            problems.iter().any(|p| p.message.contains(says)),
            "{to}: {problems:?}"
        );
    }
    // Refused as read.
    for (from, to) in [
        (
            "forgets_after = 600\n",
            "forgets_after = 600\nquest = 0x40000088\n",
        ),
        ("forgets_after = 600", "forgets_after = 0"),
        ("at = 1", "at = 1, done = true"),
        (
            "{ sequence = \"pillars\", at = 1 }",
            "{ sequence = \"pillars\" }",
        ),
    ] {
        files.insert(PATH.into(), rows.replacen(from, to, 1));
        assert!(read(&files).is_err(), "{from} to {to}");
    }
}

/// A safe passage names a camp (the camp's row in the spawn table) or a template, and an item or an
/// effect; one naming both or neither of either pair, a camp the world lacks, and a template or an
/// item the install lacks are refused.
#[test]
fn safe_passage_rows_compile_to_their_camps_or_kinds_and_what_lets_pass() {
    use yalain_content::creature_rows::{Guards, Pass, SafePassage};
    const ROWS: &str = "[[safe_passage]]\nkey = \"by-camp\"\ncamp = \"beetles@77B7\"\n\
        effect = 0x6F001D2C\nprov = { from = \"authored\" }\n\n\
        [[safe_passage]]\nkey = \"by-kind\"\ntemplate = 0x47002224\nitem = 0x470020BB\n\
        prov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/creatures.toml".into(), ROWS.into());
    assert_eq!(check(&files), Vec::new());
    let db = read(&files).unwrap();
    let mut keys: Vec<String> = db
        .rows()
        .filter(|l| l.file.ends_with("creatures.toml"))
        .filter_map(yalain_world_db::merge::item_key)
        .collect();
    keys.sort();
    assert_eq!(keys, ["safe_passage by-camp", "safe_passage by-kind"]);
    for k in &keys {
        let words: Vec<&str> = k.split(' ').collect();
        let item = auberean_pack::Item::parse(&words).unwrap_or_else(|| panic!("{k} parses"));
        assert_eq!(&item.to_string(), k, "{k} reads back");
    }
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    let row = t
        .spawns
        .camps
        .iter()
        .position(|c| c.id == "beetles")
        .map(|r| u32::try_from(r).unwrap())
        .unwrap();
    let mut got = t.creatures.safe_passage.clone();
    got.sort_by_key(|r| matches!(r.guards, Guards::Template(_)));
    assert_eq!(
        got,
        [
            SafePassage {
                guards: Guards::Camp(row),
                pass: Pass::Effect(0x6F00_1D2C),
            },
            SafePassage {
                guards: Guards::Template(0x4700_2224),
                pass: Pass::Item(0x4700_20BB),
            },
        ]
    );
    // A camp named alone, where one camp has the key, is that camp.
    let mut f = fixture();
    f.insert(
        "town/server/creatures.toml".into(),
        ROWS.replace("beetles@77B7", "beetles"),
    );
    let t = compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).unwrap();
    assert!(t
        .creatures
        .safe_passage
        .iter()
        .any(|r| r.guards == Guards::Camp(row)));

    for (from, to) in [
        ("camp = \"beetles@77B7\"\n", ""),
        (
            "camp = \"beetles@77B7\"\n",
            "camp = \"beetles@77B7\"\ntemplate = 0x47002224\n",
        ),
        ("effect = 0x6F001D2C\n", ""),
        (
            "effect = 0x6F001D2C\n",
            "effect = 0x6F001D2C\nitem = 0x470020BB\n",
        ),
        ("key = \"by-camp\"\n", ""),
        (
            "effect = 0x6F001D2C\n",
            "effect = 0x6F001D2C\nclass = 0x65\n",
        ),
    ] {
        let mut f = fixture();
        f.insert(
            "town/server/creatures.toml".into(),
            ROWS.replacen(from, to, 1),
        );
        assert!(read(&f).is_err(), "{to:?} for {from:?}");
    }
    let mut f = fixture();
    f.insert(
        "town/server/creatures.toml".into(),
        ROWS.replace("beetles@77B7", "wasps@77B7"),
    );
    let problems: Vec<String> = check(&f).iter().map(ToString::to_string).collect();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("camp: no camp wasps@77B7")),
        "{problems:?}"
    );
    assert!(compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).is_err());
    for (from, to) in [
        ("template = 0x47002224", "template = 0x47009999"),
        ("item = 0x470020BB", "item = 0x47009999"),
    ] {
        let mut f = fixture();
        f.insert("town/server/creatures.toml".into(), ROWS.replace(from, to));
        assert!(
            compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).is_err(),
            "{to}: the install lacks it"
        );
    }
}

/// A creature effect row names its creatures' templates, the effect they hold from their first
/// moment and its spellcraft (a number, or a line of `[level, spellcraft]`; none: 1); a give's step
/// that hands its item back may name the effects it puts on it; an effect rule may name the effects
/// a dispel takes off. Each compiles to its table; a row with no templates, no effect, a spellcraft
/// that is no number or line, an install template it lacks, given effects on a step that keeps its
/// item or is no give, and an empty dispel list are refused.
/// Behaviour: server.content.creature-effects-given-effects-and-dispels
#[test]
fn creature_effects_a_steps_given_effects_and_dispels_compile_to_their_tables() {
    use yalain_content::creature_rows::CreatureEffect;
    const ROWS: &str = "[[creature_effect]]\nkey = \"by-level\"\ntemplates = [0x47002224]\n\
        effect = 0x6F001E06\nspellcraft = [[30, 30.0], [70, 50]]\nprov = { from = \"authored\" }\n\n\
        [[creature_effect]]\nkey = \"plain\"\ntemplates = [0x47002224, 0x470020BB]\n\
        effect = 0x70001C79\nprov = { from = \"authored\" }\n\n\
        [[creature_effect]]\nkey = \"number\"\ntemplates = [0x470020BB]\neffect = 0x6F000E94\n\
        spellcraft = 12\nprov = { from = \"authored\" }\n";
    let mut files = fixture();
    files.insert("town/server/creatures.toml".into(), ROWS.into());
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "trigger = { give = 0x470020B9, to = 0x470033D0 }\nupdate = \"complete\"",
        "trigger = { give = 0x470020B9, to = 0x470033D0 }\nupdate = \"complete\"\n\
         given_effects = [0x6F001E04]",
    );
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F001E05\ndispels = [0x6F001E06]\nprov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let db = read(&files).unwrap();
    let mut keys: Vec<String> = db
        .rows()
        .filter(|l| l.file.ends_with("creatures.toml"))
        .filter_map(yalain_world_db::merge::item_key)
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "creature_effect by-level",
            "creature_effect number",
            "creature_effect plain"
        ]
    );
    for k in &keys {
        let words: Vec<&str> = k.split(' ').collect();
        let item = auberean_pack::Item::parse(&words).unwrap_or_else(|| panic!("{k} parses"));
        assert_eq!(&item.to_string(), k, "{k} reads back");
    }
    let t = compile(&merge(&db).unwrap(), &Fake::new()).unwrap();
    let mut got = t.creatures.effects.clone();
    got.sort_by_key(|e| e.effect);
    assert_eq!(
        got,
        [
            CreatureEffect {
                templates: vec![0x4700_20BB],
                effect: 0x6F00_0E94,
                spellcraft: vec![(0.0, 12.0)],
            },
            CreatureEffect {
                templates: vec![0x4700_2224],
                effect: 0x6F00_1E06,
                spellcraft: vec![(30.0, 30.0), (70.0, 50.0)],
            },
            CreatureEffect {
                templates: vec![0x4700_2224, 0x4700_20BB],
                effect: 0x7000_1C79,
                spellcraft: vec![(0.0, 1.0)],
            },
        ]
    );
    assert_eq!(
        t.content
            .given_effects
            .get(&(0x4000_0088, "s4".to_string())),
        Some(&vec![0x6F00_1E04])
    );
    assert_eq!(t.content.given_effects.len(), 1);
    assert_eq!(
        t.effect_rules.dispels.get(&0x6F00_1E05),
        Some(&vec![0x6F00_1E06])
    );
    for (from, to) in [
        ("templates = [0x47002224]\n", ""),
        ("templates = [0x47002224]\n", "templates = []\n"),
        ("effect = 0x6F001E06\n", ""),
        (
            "spellcraft = [[30, 30.0], [70, 50]]",
            "spellcraft = [[30, 30.0, 1], [70, 50]]",
        ),
        ("spellcraft = [[30, 30.0], [70, 50]]", "spellcraft = []"),
        ("spellcraft = [[30, 30.0], [70, 50]]", "spellcraft = \"30\""),
        ("key = \"plain\"\n", ""),
    ] {
        let mut f = files.clone();
        edit(&mut f, "town/server/creatures.toml", from, to);
        assert!(read(&f).is_err(), "{to:?} for {from:?}");
    }
    let mut f = files.clone();
    edit(
        &mut f,
        "town/server/effects.toml",
        "dispels = [0x6F001E06]",
        "dispels = []",
    );
    assert!(read(&f).is_err(), "an empty dispel list");
    let mut f = files.clone();
    edit(
        &mut f,
        "town/server/creatures.toml",
        "templates = [0x470020BB]",
        "templates = [0x47009999]",
    );
    assert!(
        compile(&merge(&read(&f).unwrap()).unwrap(), &Fake::new()).is_err(),
        "the install lacks it"
    );
    // Given effects on a step that keeps the item, or that is no give.
    for (from, to) in [
        (
            "given_effects = [0x6F001E04]",
            "given_effects = [0x6F001E04]\ntakes = [0x470020B9]",
        ),
        (
            "trigger = { give = 0x470020B9, to = 0x470033D0 }",
            "trigger = { use = 0x470033D0 }",
        ),
    ] {
        let mut f = files.clone();
        edit(&mut f, "town/server/quests/40000088.toml", from, to);
        let problems: Vec<String> = check(&f).iter().map(ToString::to_string).collect();
        assert!(
            problems.iter().any(|p| p.contains("given_effects:")),
            "{to}: {problems:?}"
        );
    }
}

/// The rows of the general mechanisms a timed race calls on read and compile: an event ended by a
/// quest's completion, a weekly window to the second, a line said as an event starts and a notice,
/// a step out of turn, a quest whose time runs on the calendar, and an effect that holds back a
/// quality's rises. A line said as an event starts with no event or said as a tell, a step out of
/// turn that moves a quest or names no phase, and a hold back with no quality are refused.
/// Behaviour: server.content.race-mechanism-rows
#[test]
fn the_rows_of_a_races_mechanisms_read_and_compile() {
    use yalain_content::events::Window;
    let mut files = fixture();
    files.insert(
        "town/server/events.toml".into(),
        "[[event]]\nkey = \"race\"\nwhen = [{ days = [\"mon\"], from = \"23:59:40\", until = \"00:00\" }]\n\
         ended_by = [0x40000088]\nprov = { from = \"authored\" }\n"
            .into(),
    );
    files.get_mut("town/server/talk/470033D0.toml").unwrap().push_str(
        "\n[[talk]]\nkey = \"countdown\"\nwho = 0x470033D0\nline = { table = 0x25002AFC, string = 0x2824938C }\n\
         how = \"broadcast\"\nwhen = \"event\"\nrequires = [{ event = \"race\" }]\nprov = { from = \"authored\" }\n\n\
         [[talk]]\nkey = \"warning\"\nwho = 0x470033D0\nline = { table = 0x25002AFC, string = 0x2824938C }\n\
         how = \"notice\"\nwhen = \"event\"\nrequires = [{ event = \"race\" }]\nprov = { from = \"authored\" }\n",
    );
    edit(
        &mut files,
        "town/server/quests/40000088.toml",
        "duration = 72000\n",
        "duration = 72000\nduration_by_calendar = true\n",
    );
    files
        .get_mut("town/server/quests/40000088.toml")
        .unwrap()
        .push_str(
            "\n[[step]]\nkey = \"meddled\"\nquest = 0x40000088\nneeds = 1\ntrigger = { use = 0x470033D0 }\n\
             update = \"none\"\nout_of_turn = true\neffects = [0x70002015]\nprov = { from = \"authored\" }\n",
        );
    files.insert(
        "town/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F001E05\nholds_back = { quality = 0x30127, except = [0x6F001E06] }\n\
         prov = { from = \"authored\" }\n"
            .into(),
    );
    assert_eq!(check(&files), Vec::new());
    let t = compile(&merge(&read(&files).unwrap()).unwrap(), &Fake::new()).unwrap();
    let race = t.content.events.event("race").expect("the event");
    assert_eq!(race.ended_by, [0x4000_0088]);
    assert_eq!(
        race.windows,
        [Window::Weekly {
            days: 1,
            from: 23 * 3600 + 59 * 60 + 40,
            until: 0
        }]
    );
    let said: Vec<(How, When)> = t
        .content
        .events
        .lines
        .iter()
        .filter(|(_, g)| g.event == "race" && g.on)
        .map(|(l, _)| (l.how, l.when))
        .collect();
    assert_eq!(
        said,
        [(How::Broadcast, When::Event), (How::Notice, When::Event)]
    );
    let q = t.quests.quest(0x4000_0088).expect("the quest");
    assert!(q.duration_by_calendar);
    assert!(t.quests.steps.iter().any(|s| s.key == "meddled"
        && s.out_of_turn
        && s.update == Update::Nothing
        && s.needs == 1));
    assert_eq!(
        t.effect_rules
            .holds_back
            .get(&0x6F00_1E05)
            .map(|h| (h.quality, h.except.clone())),
        Some((0x3_0127, vec![0x6F00_1E06]))
    );
    for (path, from, to) in [
        (
            "town/server/talk/470033D0.toml",
            "how = \"broadcast\"\nwhen = \"event\"\nrequires = [{ event = \"race\" }]\n",
            "how = \"broadcast\"\nwhen = \"event\"\n",
        ),
        (
            "town/server/talk/470033D0.toml",
            "how = \"broadcast\"\nwhen = \"event\"",
            "how = \"tell\"\nwhen = \"event\"",
        ),
        (
            "town/server/quests/40000088.toml",
            "update = \"none\"\nout_of_turn = true",
            "update = \"complete\"\nout_of_turn = true",
        ),
        (
            "town/server/quests/40000088.toml",
            "key = \"meddled\"\nquest = 0x40000088\nneeds = 1",
            "key = \"meddled\"\nquest = 0x40000088\nneeds = 0",
        ),
        (
            "town/server/effects.toml",
            "holds_back = { quality = 0x30127, except = [0x6F001E06] }",
            "holds_back = { except = [0x6F001E06] }",
        ),
        (
            "town/server/events.toml",
            "from = \"23:59:40\"",
            "from = \"23:59:60\"",
        ),
    ] {
        let mut f = files.clone();
        if f[path].contains(from) {
            edit(&mut f, path, from, to);
            assert!(read(&f).is_err(), "{to:?} for {from:?}");
        } else {
            panic!("{from:?} not in {path}");
        }
    }
}
