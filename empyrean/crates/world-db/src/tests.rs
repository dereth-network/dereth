//! Behaviour: none (tooling: a world's rows, written and read back into the world they came from)
//! A world written as rows and read back is the same world, its ids numbered by rule; the same
//! world always writes the same files. Fixture: small worlds built in memory; with
//! `launch-content`, the operator's Launch pack named by `EMPYREAN_TEST_LAUNCH_FIXTURE`.

use std::collections::BTreeMap;

use empyrean_content::models::world::{
    Encounter, LandblockInstance, LandblockInstanceLink, PointsOfInterest, Quest, TreasureWielded,
    Weenie, WeeniePropertiesCreateList, WeeniePropertiesDID, WeeniePropertiesEmote,
    WeeniePropertiesEmoteAction, WeeniePropertiesFloat, WeeniePropertiesGenerator,
    WeeniePropertiesInt, WeeniePropertiesPosition, WeeniePropertiesSpellBook,
    WeeniePropertiesString,
};
use empyrean_content::WorldContent;
use empyrean_entity::enums::{PositionType, RegenLocationType};

use crate::files::default_stamp;
use crate::{number, world, write};

fn sample() -> WorldContent {
    let stamp = default_stamp();
    WorldContent {
        weenies: vec![Weenie {
            class_id: 509,
            class_name: "lifestone".into(),
            r#type: 25,
            last_modified: stamp,
            weenie_properties_int: vec![
                WeeniePropertiesInt {
                    id: 9,
                    object_id: 509,
                    r#type: 93,
                    value: 1040,
                },
                WeeniePropertiesInt {
                    id: 4,
                    object_id: 509,
                    r#type: 1,
                    value: 268_435_456,
                },
                WeeniePropertiesInt {
                    id: 5,
                    object_id: 509,
                    r#type: 9999,
                    value: -3,
                },
            ],
            weenie_properties_float: vec![WeeniePropertiesFloat {
                id: 2,
                object_id: 509,
                r#type: 54,
                value: 2.0,
            }],
            weenie_properties_did: vec![WeeniePropertiesDID {
                id: 7,
                object_id: 509,
                r#type: 1,
                value: 0x0200_02EE,
            }],
            weenie_properties_string: vec![WeeniePropertiesString {
                id: 3,
                object_id: 509,
                r#type: 1,
                value: "Life \"Stone\"\nsecond line".into(),
            }],
            weenie_properties_position: vec![WeeniePropertiesPosition {
                id: 1,
                object_id: 509,
                position_type: 1,
                obj_cell_id: 0xA9B4_0011,
                origin_x: 0.17,
                origin_y: -12.5,
                origin_z: 94.0,
                angles_w: 0.746_783,
                angles_x: 0.0,
                angles_y: 0.0,
                angles_z: -0.665_067,
            }],
            weenie_properties_spell_book: vec![
                WeeniePropertiesSpellBook {
                    id: 1,
                    object_id: 509,
                    spell: 1000,
                    probability: 2.0,
                },
                WeeniePropertiesSpellBook {
                    id: 2,
                    object_id: 509,
                    spell: 47,
                    probability: 0.5,
                },
            ],
            weenie_properties_create_list: vec![
                WeeniePropertiesCreateList {
                    id: 8,
                    object_id: 509,
                    destination_type: 9,
                    weenie_class_id: 3703,
                    shade: 0.15,
                    ..Default::default()
                },
                WeeniePropertiesCreateList {
                    id: 6,
                    object_id: 509,
                    destination_type: 9,
                    ..Default::default()
                },
            ],
            weenie_properties_emote: vec![WeeniePropertiesEmote {
                id: 11,
                object_id: 509,
                category: 7,
                probability: 1.0,
                quest: Some(String::new()),
                weenie_properties_emote_action: vec![
                    WeeniePropertiesEmoteAction {
                        id: 30,
                        emote_id: 11,
                        r#type: 10,
                        message: Some("Hello".into()),
                        ..Default::default()
                    },
                    WeeniePropertiesEmoteAction {
                        id: 31,
                        emote_id: 11,
                        r#type: 5,
                        order: 1,
                        motion: Some(0x1300_0085),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Weenie::default()
        }],
        landblock_instances: vec![LandblockInstance {
            guid: 0x7A9B_400A,
            weenie_class_id: 509,
            obj_cell_id: 0xA9B4_0121,
            origin_x: 100.56,
            angles_w: 1.0,
            last_modified: stamp,
            landblock_instance_link: vec![LandblockInstanceLink {
                id: 3,
                parent_guid: 0x7A9B_400A,
                child_guid: 0x7A9B_400B,
                last_modified: stamp,
            }],
            ..Default::default()
        }],
        encounters: vec![Encounter {
            id: 5,
            landblock: 0xA9A0,
            weenie_class_id: 61023,
            cell_x: 2,
            cell_y: 0,
            last_modified: stamp,
        }],
        quests: vec![
            Quest {
                id: 4,
                name: "Pickup/Drop: Skull".into(),
                max_solves: -1,
                min_delta: 72000,
                message: Some("A flag".into()),
                last_modified: stamp,
            },
            Quest {
                id: 2,
                name: "Pickup:Drop/ Skull".into(),
                max_solves: 1,
                last_modified: stamp,
                ..Default::default()
            },
        ],
        treasure_wielded: vec![
            TreasureWielded {
                id: 10,
                treasure_type: 364,
                weenie_class_id: 2606,
                probability: 0.4,
                set_start: true,
                last_modified: stamp,
                ..Default::default()
            },
            TreasureWielded {
                id: 11,
                treasure_type: 364,
                weenie_class_id: 115,
                probability: 0.3,
                last_modified: stamp,
                ..Default::default()
            },
        ],
        ..WorldContent::default()
    }
}

/// Every table of two worlds, compared one by one.
fn same(a: &WorldContent, b: &WorldContent) {
    assert_eq!(a.weenies, b.weenies);
    assert_eq!(a.landblock_instances, b.landblock_instances);
    assert_eq!(a.encounters, b.encounters);
    assert_eq!(a.cook_books, b.cook_books);
    assert_eq!(a.recipes, b.recipes);
    assert_eq!(a.recipe_vital_requirements, b.recipe_vital_requirements);
    assert_eq!(a.events, b.events);
    assert_eq!(a.house_portals, b.house_portals);
    assert_eq!(a.points_of_interest, b.points_of_interest);
    assert_eq!(a.quests, b.quests);
    assert_eq!(a.spells, b.spells);
    assert_eq!(a.treasure_death, b.treasure_death);
    assert_eq!(a.grouped_treasure, b.grouped_treasure);
    assert_eq!(a.loot_policies, b.loot_policies);
    assert_eq!(a.treasure_gem_count, b.treasure_gem_count);
    assert_eq!(a.treasure_material_base, b.treasure_material_base);
    assert_eq!(a.treasure_material_color, b.treasure_material_color);
    assert_eq!(a.treasure_material_groups, b.treasure_material_groups);
    assert_eq!(a.treasure_wielded, b.treasure_wielded);
    assert_eq!(a.versions, b.versions);
    assert_eq!(a.loot_pools, b.loot_pools);
    assert_eq!(a.loot_mixes, b.loot_mixes);
    assert_eq!(a.era, b.era);
}

#[test]
fn a_world_written_as_rows_reads_back_as_the_same_world_numbered_by_rule() {
    let mut original = sample();
    number(&mut original);
    let files = write(&original, default_stamp()).expect("written");
    let back = world(&files).expect("read back");
    same(&original, &back);
    // Written again, the same bytes.
    assert_eq!(files, write(&back, default_stamp()).expect("written again"));
}

#[test]
fn a_weenie_is_one_file_by_its_class_with_its_properties_by_their_type_names() {
    let mut c = sample();
    number(&mut c);
    let files = write(&c, default_stamp()).expect("written");
    let w = &files["weenie/00509.toml"];
    for want in [
        "[[weenie]]\nclass = 509\nclass_name = \"lifestone\"\ntype = \"LifeStone\"\n",
        "[weenie.int]\nItemType = 268435456\n",
        "PhysicsState = 1040\n",
        "9999 = -3\n",
        "[weenie.did]\nSetup = 0x020002EE\n",
        "Name = \"Life \\\"Stone\\\"\\nsecond line\"",
        "Location = { cell = 0xA9B40011, at = [0.17, -12.5, 94.0], rotation = [0.746783, 0.0, 0.0, -0.665067] }",
        "[weenie.spell_book]\n47 = 0.5\n1000 = 2.0\n",
        "[[weenie.emote]]\ncategory = \"Use\"",
        "[[weenie.emote.action]]\ntype = \"Tell\"\nmessage = \"Hello\"\n",
        "motion = 0x13000085",
    ] {
        assert!(w.contains(want), "{want:?} in\n{w}");
    }
    // No ids, no stamp, no field at its default.
    assert!(
        !w.contains("object_id") && !w.contains("last_modified") && !w.contains("try_to_bond"),
        "{w}"
    );
}

#[test]
fn placements_encounters_and_named_rows_go_by_their_keys() {
    let mut c = sample();
    number(&mut c);
    let files = write(&c, default_stamp()).expect("written");
    let names: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "encounter/A9xx.toml",
            "landblock/A9B4.toml",
            "quest/Pickup_Drop__Skull.toml",
            "treasure_wielded/00364.toml",
            "weenie/00509.toml",
            "world-db.toml",
        ]
    );
    assert_eq!(
        files["landblock/A9B4.toml"],
        "[[placement]]\nguid = 0x7A9B400A\nclass = 509\ncell = 0xA9B40121\nat = [100.56, 0.0, 0.0]\nrotation = [1.0, 0.0, 0.0, 0.0]\nlinks = [0x7A9B400B]\n"
    );
    assert_eq!(
        files["encounter/A9xx.toml"],
        "[[encounter]]\nlandblock = 0xA9A0\ncell = [2, 0]\nclass = 61023\n"
    );
    // Names a file name spells alike share a file.
    assert_eq!(
        files["quest/Pickup_Drop__Skull.toml"]
            .matches("[[quest]]")
            .count(),
        2
    );
    let wielded = &files["treasure_wielded/00364.toml"];
    assert!(
        wielded.find("class_id = 2606").unwrap_or(usize::MAX)
            < wielded.find("class_id = 115").unwrap_or(0),
        "{wielded}"
    );
}

#[test]
fn numbering_by_rule_ignores_the_ids_and_order_a_dump_gave() {
    let mut a = sample();
    let mut b = sample();
    b.weenies[0].weenie_properties_int.reverse();
    b.quests.reverse();
    for (i, p) in b.weenies[0].weenie_properties_int.iter_mut().enumerate() {
        p.id = 100 + u32::try_from(i).expect("small");
    }
    number(&mut a);
    number(&mut b);
    same(&a, &b);
    assert_eq!(
        a.weenies[0]
            .weenie_properties_int
            .iter()
            .map(|p| (p.id, p.r#type))
            .collect::<Vec<_>>(),
        [(1, 1), (2, 93), (3, 9999)]
    );
}

#[test]
fn a_world_read_in_pieces_has_its_rows_in_order_and_names_the_first_that_is_wrong() {
    use crate::layers::{Folding, Layers, ROWS_AT_ONCE};

    let name = |n: i32| format!("quest{n:06}");
    let piece = i32::try_from(ROWS_AT_ONCE).expect("small");
    let many = 3 * piece + 1;
    let c = WorldContent {
        quests: (0..many)
            .rev()
            .map(|n| Quest {
                name: name(n),
                max_solves: n,
                last_modified: default_stamp(),
                ..Default::default()
            })
            .collect(),
        ..WorldContent::default()
    };
    let read = |base: BTreeMap<String, String>| {
        let layers = Layers {
            base,
            ..Default::default()
        };
        Folding::new(layers, c.era, default_stamp())
            .expect("read")
            .content_at(0)
    };
    let mut base = write(&c, default_stamp()).expect("written");
    let quests = read(base.clone()).expect("every row reads").quests;
    let read_in_order: Vec<_> = quests
        .iter()
        .map(|q| (q.name.clone(), q.max_solves))
        .collect();
    assert_eq!(
        read_in_order,
        (0..many).map(|n| (name(n), n)).collect::<Vec<_>>()
    );

    // One wrong row in the last piece and one in the piece before it.
    for n in [many - 1, 2 * piece + 5] {
        let own = format!("max_solves = {n}\n");
        let file = base.values_mut().find(|text| text.contains(&own));
        let file = file.expect("the quest's file");
        *file = file.replace(&own, "max_solves = \"often\"\n");
    }
    let e = read(base).expect_err("two rows are wrong");
    assert!(e.contains(&name(2 * piece + 5)), "{e}");
    assert!(!e.contains(&name(many - 1)), "{e}");
}

#[test]
fn two_rows_of_one_item_are_refused_names_matching_without_case() {
    let mut c = sample();
    c.quests[1].name = "pickup/drop: skull".into();
    let e = world(&write(&c, default_stamp()).expect("written")).expect_err("one quest twice");
    assert!(e.contains("quest pickup/drop: skull is given twice"), "{e}");
}

#[test]
fn a_patch_layer_sets_unsets_and_removes_over_its_base_field_by_field() {
    use crate::layers::{fold_layers, Layers, PatchLayer};
    let mut c = sample();
    number(&mut c);
    let mut base = write(&c, default_stamp()).expect("written");
    base.remove(crate::files::META);
    let patch = r#"
[[weenie]]
class = 509
int = { ItemType = 1, Value = 25 }
remove_fields = ["int.PhysicsState", "create_list"]

[[quest]]
name = "PICKUP/DROP: SKULL"
max_solves = 3

[[remove]]
items = ["spawn 0x7a9b400a", "wielded-treasure 364"]
"#;
    let layers = Layers {
        base,
        patches: vec![PatchLayer {
            id: "1999-12-dark-thaw".into(),
            era: None,
            packs: vec![(
                "fixes".into(),
                BTreeMap::from([("fixes.toml".into(), patch.into())]),
            )],
            overrides: Vec::new(),
            checkpoint: None,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut got = fold_layers(layers, c.era, default_stamp()).expect("folded");
    number(&mut got);
    let mut want = c.clone();
    let w = &mut want.weenies[0];
    w.weenie_properties_int.retain(|p| p.r#type != 93);
    w.weenie_properties_int[0].value = 1;
    w.weenie_properties_int.push(WeeniePropertiesInt {
        r#type: 19,
        value: 25,
        ..Default::default()
    });
    w.weenie_properties_create_list.clear();
    want.quests[0].max_solves = 3;
    want.quests[0].name = "PICKUP/DROP: SKULL".into();
    want.landblock_instances.clear();
    want.treasure_wielded.clear();
    number(&mut want);
    same(&want, &got);
}

#[test]
fn a_patch_that_removes_what_no_layer_has_or_names_no_item_is_refused() {
    use crate::layers::{fold_layers, Layers, PatchLayer};
    let mut base = write(&sample(), default_stamp()).expect("written");
    base.remove(crate::files::META);
    let layers = |text: &str| Layers {
        base: base.clone(),
        patches: vec![PatchLayer {
            id: "1999-12-dark-thaw".into(),
            era: None,
            packs: vec![(
                "fixes".into(),
                BTreeMap::from([("fixes.toml".into(), text.to_owned())]),
            )],
            overrides: Vec::new(),
            checkpoint: None,
            ..Default::default()
        }],
        authored_classes: vec![(1_000_000, 1_999_999)],
        ..Default::default()
    };
    let e = fold_layers(
        layers("[[remove]]\nitem = \"spawn banana\"\n"),
        Default::default(),
        default_stamp(),
    )
    .expect_err("no item");
    assert!(e.contains("names no item"), "{e}");
    let e = fold_layers(
        layers("[[spell]]\nname = \"no id\"\n"),
        Default::default(),
        default_stamp(),
    )
    .expect_err("no id");
    assert!(e.contains("no id"), "{e}");
    // A new weenie takes one of the world's own classes.
    let new = |class: u32| {
        format!("[[weenie]]\nclass = {class}\nclass_name = \"a new thing\"\ntype = \"Generic\"\n")
    };
    let e =
        fold_layers(layers(&new(4000)), Default::default(), default_stamp()).expect_err("not ours");
    assert!(
        e.contains(
            "weenie 4000: a class the base doesn't have is the world's own, 1000000 to 1999999"
        ),
        "{e}"
    );
    let ok =
        fold_layers(layers(&new(1_000_000)), Default::default(), default_stamp()).expect("ours");
    assert!(ok.weenies.iter().any(|w| w.class_id == 1_000_000));
}

#[test]
fn a_new_weenie_from_another_world_keeps_its_source_class_and_an_authored_one_takes_the_worlds_own()
{
    use crate::layers::{fold_layers, Layers, PatchLayer};
    let mut base = write(&sample(), default_stamp()).expect("written");
    base.remove(crate::files::META);
    let layers = |patches: &[&str]| Layers {
        base: base.clone(),
        patches: patches
            .iter()
            .enumerate()
            .map(|(i, text)| PatchLayer {
                id: format!("1999-12-patch-{i}"),
                packs: vec![(
                    format!("rows-{i}"),
                    BTreeMap::from([("rows.toml".into(), (*text).to_owned())]),
                )],
                ..Default::default()
            })
            .collect(),
        authored_classes: vec![(1_000_000, 1_999_999)],
        ..Default::default()
    };
    let fold = |patches: &[&str]| fold_layers(layers(patches), Default::default(), default_stamp());
    let sourced = "[[weenie]]\nclass = 4000\nclass_name = \"retail\"\ntype = \"Generic\"\n\
        prov = { from = \"source\", source = \"ACE-World-16PY\", revision = \"v0.8.8\" }\n";
    let w = fold(&[sourced]).expect("another world's class is its own");
    assert!(w.weenies.iter().any(|w| w.class_id == 4000));
    // A person's later edit of it leaves the rest of it the source's.
    let edit = "[[weenie]]\nclass = 4000\nint = { Value = 25 }\n";
    fold(&[sourced, edit]).expect("edited, still the source's");
    let authored = "[[weenie]]\nclass = 4000\nclass_name = \"made here\"\ntype = \"Generic\"\n\
        prov = { from = \"authored\", by = \"a-builder\" }\n";
    let e = fold(&[authored]).expect_err("an authored class outside the world's own");
    assert!(
        e.contains(
            "weenie 4000: a class the base doesn't have is the world's own, 1000000 to 1999999"
        ),
        "{e}"
    );
}

#[test]
fn a_world_file_folds_its_base_pack_and_each_patch_in_its_lineage() {
    let dir = std::env::temp_dir().join(format!("world-db-lineage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut c = sample();
    number(&mut c);
    let mut base = write(&c, default_stamp()).expect("written");
    crate::files::set_source(&mut base, "ac1999", "183e74f8").expect("a source");
    base.insert(
        "pack.toml".into(),
        "name = \"base\"\nversion = \"0.1.0\"\n".into(),
    );
    crate::write_dir(&dir.join("base"), &base).expect("base written");
    let patch = dir.join("patches").join("1999-12-dark-thaw");
    let files = BTreeMap::from([
        (
            "pack.toml".to_owned(),
            "name = \"fixes\"\nversion = \"0.1.0\"\n".to_owned(),
        ),
        (
            "weenie/00509.toml".to_owned(),
            "[[weenie]]\nclass = 509\nint = { Value = 25 }\n".to_owned(),
        ),
    ]);
    crate::write_dir(&patch.join("packs").join("fixes"), &files).expect("patch written");
    std::fs::write(
        patch.join("patch.toml"),
        "id = \"1999-12-dark-thaw\"\ntitle = \"Dark Thaw\"\ndate = \"1999-12-20\"\nafter = \"\"\npacks = [\"fixes\"]\n",
    )
    .expect("patch.toml");
    let world_toml = dir.join("world.toml");
    std::fs::write(
        &world_toml,
        "format_version = 1\ngame = \"ac1\"\npacks = [\"base\"]\nlineage = [\"1999-12-dark-thaw\"]\n[ids]\nclasses = [1000000, 1999999]\n",
    )
    .expect("world.toml");
    let got = crate::world::fold_world(&world_toml, None);
    let _ = std::fs::remove_dir_all(&dir);
    let mut got = got.expect("folded");
    number(&mut got);
    let mut want = c;
    want.weenies[0]
        .weenie_properties_int
        .push(WeeniePropertiesInt {
            r#type: 19,
            value: 25,
            ..Default::default()
        });
    number(&mut want);
    same(&want, &got);
}

#[test]
fn a_patch_can_change_one_loot_pool_and_one_tier_without_losing_the_others() {
    use crate::layers::{delta_of, snapshot_of, Ac1Rows};
    use dereth_pack::fold::{fold, merge_layer, Input};
    use dereth_pack::records::tables;

    let rows = |text: &str| BTreeMap::from([("loot_policy.toml".to_owned(), text.to_owned())]);
    let (base, kinds) = snapshot_of(&rows(
        r#"
        [[loot_policy]]
        [loot_policy.pools]
        armor = [{ category = "leather" }, { category = "plate" }]
        scrolls = [{ category = "magic" }]
        [loot_policy.tiers.1]
        armorBaseTierWeights = [10, 0]
        [loot_policy.tiers.2]
        armorBaseTierWeights = [7, 3]
        "#,
    ))
    .expect("base");
    let patch = rows(
        r#"
        [[loot_policy]]
        [loot_policy.pools]
        armor = [{ category = "chain" }]
        [loot_policy.tiers.2]
        armorBaseTierWeights = [5, 5]
        "#,
    );
    let (edits, _) = delta_of(&[("armor".into(), patch)], &[]).expect("patch");
    let folded = fold([
        Input::checkpoint("base", base, vec![], merge_layer(&[], &[], &[])),
        Input::delta("new-armor", edits),
    ]);
    assert!(folded.is_clean());
    let result = tables(&Ac1Rows, &folded.world, &kinds);
    let policy = &result["loot-policy"].table;
    let pools = &policy["pools"];
    assert_eq!(pools["scrolls"][0]["category"].as_str(), Some("magic"));
    assert_eq!(pools["armor"].as_array().expect("armor").len(), 1);
    assert_eq!(pools["armor"][0]["category"].as_str(), Some("chain"));
    let tiers = &policy["tiers"];
    assert_eq!(tiers["1"]["armorBaseTierWeights"][0].as_integer(), Some(10));
    assert_eq!(tiers["2"]["armorBaseTierWeights"][0].as_integer(), Some(5));
}

#[test]
fn a_base_row_that_says_nothing_of_its_source_is_the_snapshots() {
    use dereth_pack::provenance::Source;
    let mut c = sample();
    number(&mut c);
    let mut files = write(&c, default_stamp()).expect("written");
    crate::files::set_source(&mut files, "ac1999", "183e74f8").expect("a source");
    // One row says it was written by a person.
    let quest = files
        .get_mut("quest/Pickup_Drop__Skull.toml")
        .expect("the quests");
    *quest = quest.replacen(
        "[[quest]]\n",
        "[[quest]]\nprov = { from = \"authored\" }\n",
        1,
    );
    // A patch's pack says so the same way.
    let patch = BTreeMap::from([
        (
            "pack.toml".to_owned(),
            "name = \"fixes\"\nversion = \"1\"\nprov = { from = \"dat\", record = 0x6000 }\n"
                .to_owned(),
        ),
        (
            "fixes.toml".to_owned(),
            "[[weenie]]\nclass = 509\nint = { Value = 25 }\n".to_owned(),
        ),
    ]);
    let (merge, _) = crate::layers::delta_of(&[("fixes".into(), patch)], &[]).expect("merged");
    assert_eq!(
        merge.change.edits[0].set["int.Value"].prov.source,
        Source::Dat
    );
    let (snapshot, _) = crate::layers::snapshot_of(&files).expect("a snapshot");
    for e in snapshot.iter() {
        let want = if e.item.name == "quest pickup/drop: skull" {
            Source::Authored
        } else {
            Source::Snapshot
        };
        for (name, f) in &e.fields {
            assert_eq!(f.prov.source, want, "{} {name}", e.item.name);
        }
    }
}

#[test]
fn a_file_of_rows_no_kind_lives_in_is_refused() {
    let mut files: BTreeMap<String, String> =
        write(&WorldContent::default(), default_stamp()).expect("written");
    files.insert("weenies/1.toml".into(), String::new());
    let e = world(&files).expect_err("unknown folder");
    assert!(e.contains("weenies/1.toml"), "{e}");
}

/// A placement of class `class` with guid `guid` at `x`, `y` of cell 0xA9B40001.
fn spot(guid: u32, class: u32, x: f32, y: f32) -> LandblockInstance {
    LandblockInstance {
        guid,
        weenie_class_id: class,
        obj_cell_id: 0xA9B4_0001,
        origin_x: x,
        origin_y: y,
        angles_w: 1.0,
        last_modified: default_stamp(),
        ..Default::default()
    }
}

#[test]
fn a_link_child_needs_a_path_from_a_direct_placement_in_its_landblock() {
    let placed = |guid, child, links: &[u32]| LandblockInstance {
        is_link_child: child,
        landblock_instance_link: links
            .iter()
            .map(|&child_guid| LandblockInstanceLink {
                parent_guid: guid,
                child_guid,
                ..Default::default()
            })
            .collect(),
        ..spot(guid, 509, 10.0, 10.0)
    };
    let mut c = WorldContent {
        weenies: vec![Weenie {
            class_id: 509,
            ..Weenie::default()
        }],
        landblock_instances: vec![
            placed(1, false, &[2]),
            placed(2, true, &[3]),
            placed(3, true, &[]),
        ],
        ..WorldContent::default()
    };
    assert!(crate::refs::dangling(&c).is_empty());
    c.landblock_instances[0].landblock_instance_link.clear();
    let missing = crate::refs::dangling(&c);
    assert_eq!(missing.len(), 2);
    assert!(missing[0].starts_with("spawn 0x00000002:"));
    assert!(missing[1].starts_with("spawn 0x00000003:"));
    // A cycle disconnected from every directly placed object has no way to appear either.
    c.landblock_instances[2] = placed(3, true, &[2]);
    assert_eq!(crate::refs::dangling(&c), missing);
    c.landblock_instances[2] = placed(3, true, &[]);
    c.landblock_instances[0] = placed(1, false, &[2]);
    c.landblock_instances[0].obj_cell_id = 0xA9B5_0001;
    let remote = crate::refs::dangling(&c);
    assert_eq!(remote.len(), 3);
    assert!(remote[0].contains("another landblock"));
    assert_eq!(remote[1..], missing);
}

/// Spawner `class` with one spot, at `cell` (0: an offset from the spawner), placed as `place` says.
fn spawner(class: u32, place: RegenLocationType, cell: u32) -> Weenie {
    Weenie {
        class_id: class,
        weenie_properties_generator: vec![WeeniePropertiesGenerator {
            weenie_class_id: 509,
            init_create: 1,
            max_create: 1,
            where_create: place.0,
            obj_cell_id: Some(cell),
            ..Default::default()
        }],
        ..Weenie::default()
    }
}

/// A placement of `class` in `cell`.
fn placed_in(guid: u32, class: u32, cell: u32) -> LandblockInstance {
    LandblockInstance {
        obj_cell_id: cell,
        ..spot(guid, class, 10.0, 10.0)
    }
}

#[test]
fn a_placed_spawner_cant_have_a_spot_in_another_landblock() {
    let world = |place, spot_cell| WorldContent {
        weenies: vec![spawner(600, place, spot_cell)],
        landblock_instances: vec![
            placed_in(1, 600, 0xA9B4_0001),
            placed_in(2, 600, 0xA9B5_0001),
        ],
        ..WorldContent::default()
    };
    let specific = RegenLocationType::Specific;
    let found = crate::spots::misplaced(&world(specific, 0xA9B4_0102));
    assert!(found.known.is_empty());
    assert_eq!(
        found.errors,
        ["spawn 0x00000002: spawner 600 stands in landblock A9B5, but has a spot in A9B4, where it can't spawn"]
    );
    // The place is the spot's even where a treasure profile says what is made.
    let treasure = RegenLocationType(specific.0 | RegenLocationType::Treasure.0);
    assert_eq!(
        crate::spots::misplaced(&world(treasure, 0xA9B4_0102)),
        found
    );
    // An offset from the spawner fits anywhere, and what goes into a container has no spot.
    let fine = crate::spots::Misplaced::default();
    assert_eq!(crate::spots::misplaced(&world(specific, 0)), fine);
    let contain = RegenLocationType::Contain;
    assert_eq!(crate::spots::misplaced(&world(contain, 0xA9B4_0102)), fine);
}

#[test]
fn a_layer_that_misplaces_a_spawner_is_wrong_and_a_snapshots_own_is_only_said() {
    use crate::layers::{Folding, Layers, PatchLayer};

    let specific = RegenLocationType::Specific;
    let row = |guid: u32, class: u32, cell: u32| {
        format!("[[placement]]\nguid = {guid:#010X}\nclass = {class}\ncell = {cell:#010X}\nat = [1.0, 2.0, 3.0]\nrotation = [1.0, 0.0, 0.0, 0.0]\n")
    };
    let c = WorldContent {
        weenies: sample()
            .weenies
            .into_iter()
            .chain([
                spawner(600, specific, 0xA9B4_0001),
                spawner(72744, specific, 0x8C03_037E),
            ])
            .collect(),
        landblock_instances: vec![placed_in(0x7A9B_5001, 600, 0xA9B5_0001)],
        ..WorldContent::default()
    };
    let mut base = write(&c, default_stamp()).expect("written");
    base.remove(crate::files::META);
    let layers = Layers {
        base,
        patches: vec![PatchLayer {
            id: "2000-01-spawners".into(),
            packs: vec![(
                "spawners".into(),
                BTreeMap::from([
                    (
                        "landblock/A9B6.toml".into(),
                        row(0x7A9B_6001, 600, 0xA9B6_0001),
                    ),
                    (
                        "landblock/462F.toml".into(),
                        row(0x7462_F010, 72744, 0x462F_0001),
                    ),
                    // The same class anywhere else is no one's but the layer's.
                    (
                        "landblock/4630.toml".into(),
                        row(0x7463_0001, 72744, 0x4630_0001),
                    ),
                ]),
            )],
            written: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let checks = Folding::new(layers, c.era, default_stamp())
        .expect("read")
        .check();
    let about = |lines: &[String]| -> Vec<String> {
        let spots = lines.iter().filter(|l| l.contains("has a spot in"));
        spots.map(|l| l[..16].to_owned()).collect()
    };
    assert_eq!(about(&checks[0].inherited), ["spawn 0x7A9B5001"]);
    assert!(checks[0].problems.is_empty());
    // What the layer brings is its error, what the snapshot below it had is not said again, and
    // ACE's own is a warning.
    assert_eq!(
        about(&checks[1].problems),
        ["spawn 0x74630001", "spawn 0x7A9B6001"]
    );
    assert_eq!(about(&checks[1].warnings), ["spawn 0x7462F010"]);
}

/// A named place is where its class leads: it needs a class the world has, with a destination.
#[test]
fn a_named_places_class_is_in_the_world_and_leads_somewhere() {
    let place = |name: &str, class| PointsOfInterest {
        name: name.into(),
        weenie_class_id: class,
        ..PointsOfInterest::default()
    };
    let class = |class_id, positions: &[PositionType]| Weenie {
        class_id,
        weenie_properties_position: positions
            .iter()
            .map(|p| WeeniePropertiesPosition {
                position_type: p.0,
                ..WeeniePropertiesPosition::default()
            })
            .collect(),
        ..Weenie::default()
    };
    let mut c = WorldContent {
        weenies: vec![
            class(1, &[PositionType::Location, PositionType::Destination]),
            class(2, &[PositionType::Location]),
        ],
        points_of_interest: vec![place("Arwic", 1), place("Swank", 1)],
        ..WorldContent::default()
    };
    assert!(crate::refs::dangling(&c).is_empty());
    c.points_of_interest = vec![
        place("Arwic", 1),
        place("Night Club", 3),
        place("Outpost", 0),
        place("TN", 2),
    ];
    assert_eq!(
        crate::refs::dangling(&c),
        [
            "poi night club: class 3 is in no weenie",
            "poi outpost: class 0 is in no weenie",
            "poi tn: class 2 has no Destination",
        ]
    );
}

#[test]
fn a_placement_can_move_within_its_required_cell_without_a_redundant_edit_warning() {
    use crate::layers::{Folding, Layers, PatchLayer};
    use dereth_pack::fold::Finding;

    let c = WorldContent {
        weenies: sample().weenies,
        landblock_instances: vec![spot(0x7A9B_4001, 509, 1.0, 2.0)],
        ..WorldContent::default()
    };
    let mut base = write(&c, default_stamp()).expect("written");
    base.remove(crate::files::META);
    let change = |id: &str, cell: &str| {
        let row =
            format!("[[placement]]\nguid = 0x7A9B4001\ncell = {cell}\nat = [5.0, 2.0, 0.0]\n");
        PatchLayer {
            id: id.into(),
            packs: vec![(
                "move".into(),
                BTreeMap::from([("landblock/A9B4.toml".into(), row)]),
            )],
            ..Default::default()
        }
    };
    let layers = Layers {
        base,
        patches: vec![
            change("2000-01-along", "0xA9B40001"),
            change("2000-02-across", "0xA9B40002"),
        ],
        ..Default::default()
    };
    let checks = Folding::new(layers, c.era, default_stamp())
        .expect("read")
        .check();
    assert_eq!(checks.len(), 3);
    assert!(!checks[1]
        .findings
        .iter()
        .any(|f| matches!(f, Finding::NoOp { .. })));
    // Repeating an optional field and replacing the cell are both still reported.
    assert!(checks[2]
        .findings
        .iter()
        .any(|f| matches!(f, Finding::NoOp { field, .. } if field == "at")));
    assert!(checks[1]
        .findings
        .iter()
        .any(|f| matches!(f, Finding::Shadowed { field: Some(field), .. } if field == "cell")));
}

#[test]
fn a_draft_can_introduce_a_child_before_its_parent_but_never_a_broken_link() {
    use crate::layers::{Folding, Layers, PatchLayer};

    let c = WorldContent {
        weenies: sample().weenies,
        ..WorldContent::default()
    };
    let mut base = write(&c, default_stamp()).expect("written");
    base.remove(crate::files::META);
    let row = "[[placement]]\nguid = 0x7A9B4001\nclass = 509\ncell = 0xA9B40001\n\
        at = [1.0, 2.0, 3.0]\nrotation = [1.0, 0.0, 0.0, 0.0]\n\
        link_child = true\nlinks = [0x7A9B4002]\n";
    for written in [false, true] {
        let layers = Layers {
            base: base.clone(),
            patches: vec![PatchLayer {
                id: "2000-01-child".into(),
                packs: vec![(
                    "child".into(),
                    BTreeMap::from([("landblock/A9B4.toml".into(), row.into())]),
                )],
                written,
                ..Default::default()
            }],
            ..Default::default()
        };
        let checks = Folding::new(layers, c.era, default_stamp())
            .expect("read")
            .check();
        let layer = &checks[1];
        assert!(layer.problems.iter().any(|p| p.contains("in no placement")));
        assert_eq!(
            layer.problems.iter().any(|p| p.contains("no link from")),
            written
        );
        assert_eq!(
            layer.warnings.iter().any(|p| p.contains("no link from")),
            !written
        );
    }
}

#[test]
fn a_checkpoints_placements_keep_the_lineages_keys_by_guid_then_by_spot_else_are_new() {
    use crate::checkpoint::{match_keys, Known, Matched};
    let before = WorldContent {
        landblock_instances: vec![
            spot(0x7A9B_4001, 1, 10.0, 10.0),
            spot(0x7A9B_4002, 2, 20.0, 20.0),
            spot(0x7A9B_4003, 3, 30.0, 30.0),
        ],
        ..WorldContent::default()
    };
    let known = Known::of(&before);
    let used = known.iter().map(|k| k.key).collect();
    let source = [
        // The same guid, class and cell, 0.2 m away: the same placement.
        spot(0x7A9B_4001, 1, 10.2, 10.0),
        // The same class 1 m from 0x...4002, and another 0.5 m from it, which is nearer.
        spot(0x7A9B_4050, 2, 21.0, 20.0),
        spot(0x7A9B_4070, 2, 20.5, 20.0),
        // A guid the lineage gave another placement: renumbered, from the top of its landblock.
        spot(0x7A9B_4003, 9, 30.0, 30.0),
        // A guid the lineage never used: kept.
        spot(0x7A9B_4060, 5, 40.0, 40.0),
    ];
    let keys = match_keys(&known, &used, &source);
    assert_eq!(
        keys.matched,
        Matched {
            same: 1,
            near: 1,
            new_kept: 2,
            new_renumbered: 1
        }
    );
    assert_eq!(
        keys.map,
        BTreeMap::from([(0x7A9B_4070, 0x7A9B_4002), (0x7A9B_4003, 0x7A9B_4FFF)])
    );
    // 3 m away is no longer the same spot.
    let far = match_keys(&known, &used, &[spot(0x7A9B_4080, 1, 13.0, 10.0)]);
    assert_eq!(far.matched.new_kept, 1);
}

#[test]
fn a_world_made_a_snapshot_table_by_table_is_the_snapshot_its_written_rows_read_as() {
    use crate::files::set_source;
    use crate::layers::{snapshot_of, snapshot_of_content};
    let mut c = sample();
    number(&mut c);
    let mut rows = write(&c, default_stamp()).expect("written");
    // Every row's table, made without its text, is the table its text reads as.
    for (path, text) in crate::files::rows_only(&rows) {
        let read: toml::Table = toml::from_str(&text).expect("toml");
        let (kind, v) = read.iter().next().expect("a kind");
        let rows_read = v.as_array().expect("rows");
        let mut made = Vec::new();
        crate::files::each_row(c.clone(), default_stamp(), |p, k, r| {
            if p == path {
                assert_eq!(k, kind);
                made.push(toml::Value::Table(r.table()));
            }
            Ok(())
        })
        .expect("rows");
        assert_eq!(&made, rows_read, "{path}");
    }
    set_source(&mut rows, "a-world", "v1").expect("a source");
    let (want, want_kinds) = snapshot_of(&rows).expect("read from text");
    let (got, got_kinds) = snapshot_of_content(c, default_stamp(), "a-world", "v1").expect("made");
    assert_eq!(got_kinds, want_kinds);
    let names = |s: &dereth_pack::fold::Snapshot<toml::Value>| -> Vec<String> {
        s.iter().map(|e| e.item.name.clone()).collect()
    };
    assert_eq!(
        names(&got),
        names(&want),
        "the same items in the same order"
    );
    for e in want.iter() {
        assert_eq!(got.get(&e.item.name), Some(e), "{}", e.item.name);
    }
}

#[test]
fn a_checkpoints_dump_is_read_from_the_folder_it_is_given() {
    use crate::checkpoint::Pin;
    let pin = Pin {
        world: &empyrean_common::world_release::SIXTEEN_PY,
        source: "ACE-World-16PY".into(),
        tag: "v0.8.8".into(),
        dataset_id: String::new(),
        era: None,
    };
    let dir = std::env::temp_dir().join(format!("empyrean-world-db-dumps-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let e = pin.dump(Some(&dir)).expect_err("not there yet");
    assert!(e.contains("ACE-World-16PY-db-v0.8.8.sql is not in"), "{e}");
    let path = dir.join("ACE-World-16PY-db-v0.8.8.sql");
    std::fs::write(&path, b"").expect("a dump");
    assert_eq!(pin.dump(Some(&dir)), Ok(path));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_checkpoints_keys_are_written_read_back_and_carry_its_links() {
    use crate::checkpoint::{apply_keys, keys_of, keys_text, Keys, Pin};
    let keys = Keys {
        map: BTreeMap::from([(0x7A9B_400A, 0x7A9B_4FFF), (0x7A9B_400B, 0x7A9B_4FFE)]),
        matched: crate::checkpoint::Matched {
            same: 3,
            near: 2,
            new_kept: 1,
            new_renumbered: 2,
        },
    };
    let pin = Pin {
        world: &empyrean_common::world_release::SIXTEEN_PY,
        source: "ACE-World-16PY".into(),
        tag: "v0.8.8".into(),
        dataset_id: String::new(),
        era: None,
    };
    let text = keys_text(&keys, &pin);
    assert_eq!(keys_of(&text), Ok(keys.clone()));
    assert!(keys_of("format = 1\nkeys = [[1, 2], [3, 2]]\n")
        .expect_err("one key for two")
        .contains("listed twice"));
    let mut c = sample();
    apply_keys(&mut c, &keys.map);
    let p = &c.landblock_instances[0];
    assert_eq!(p.guid, 0x7A9B_4FFF);
    let l = &p.landblock_instance_link[0];
    assert_eq!((l.parent_guid, l.child_guid), (0x7A9B_4FFF, 0x7A9B_4FFE));
}

#[test]
fn a_checkpoint_takes_what_its_source_changed_and_keeps_a_fix_where_the_snapshots_agree() {
    use crate::checkpoint::change_by_kind;
    use crate::files::set_source;
    use crate::layers::{
        fold_inputs, fold_layers, snapshot_of, CheckpointLayer, Layers, PatchLayer,
    };
    use dereth_pack::lineage::{Ack, Take};
    let mut c = sample();
    number(&mut c);
    let mut base = write(&c, default_stamp()).expect("written");
    base.remove(crate::files::META);
    // The later world: one quest changed, one weenie more.
    let mut later = c.clone();
    later.quests[0].max_solves = 7;
    let mut added = later.weenies[0].clone();
    added.class_id = 510;
    later.weenies.push(added);
    number(&mut later);
    let mut rows = write(&later, default_stamp()).expect("written");
    set_source(&mut rows, "a-world", "v1").expect("a source");
    let (snapshot, kinds) = snapshot_of(&rows).expect("a snapshot");
    let (before, _) = snapshot_of(&base).expect("the base");
    let change = change_by_kind(&before, &snapshot);
    assert_eq!((change["quest"].changed, change["weenie"].added), (1, 1));
    // A fix of the base's own to a field both worlds agree on, and one to a field the later changed.
    let fix = r#"
[[quest]]
name = "Pickup/Drop: Skull"
max_solves = 3
message = "A fixed flag"
"#;
    let layers = |drift: Vec<Ack>| Layers {
        base: base.clone(),
        base_packs: vec![(
            "fixes".into(),
            BTreeMap::from([("fixes.toml".into(), fix.into())]),
        )],
        patches: vec![PatchLayer {
            id: "2005-02-later".into(),
            era: None,
            checkpoint: Some(Box::new(CheckpointLayer {
                snapshot: snapshot.clone(),
                kinds: kinds.clone(),
                drift,
            })),
            ..Default::default()
        }],
        ..Default::default()
    };
    // Unacknowledged, the fix the later world lacks is drift.
    let (folded, _, _) = fold_inputs(layers(Vec::new()), c.era).expect("folded");
    let drift: Vec<String> = folded.errors().map(|(_, f)| f.to_string()).collect();
    assert_eq!(drift.len(), 1, "{drift:?}");
    assert!(
        drift[0].contains("quest pickup/drop: skull message"),
        "{drift:?}"
    );
    let keep = Ack {
        item: "quest pickup/drop: skull".into(),
        field: Some("message".into()),
        layer: None,
        pack: None,
        take: Take::Keep,
        note: None,
        at: dereth_pack::Loc::new(std::path::Path::new("drift.toml"), 1),
    };
    let got = fold_layers(layers(vec![keep]), c.era, default_stamp()).expect("folded");
    let q = &got
        .quests
        .iter()
        .find(|q| q.name == "Pickup/Drop: Skull")
        .expect("the quest");
    // The source changed max_solves, so its value wins; it never changed the message, so the fix stands.
    assert_eq!(q.max_solves, 7);
    assert_eq!(q.message.as_deref(), Some("A fixed flag"));
    assert!(got.weenies.iter().any(|w| w.class_id == 510));
}

#[cfg(feature = "launch-content")]
mod launch {
    //! The operator's Launch pack: its rows, written and read back, rebuild its pack, and that pack
    //! holds every record of the converter's, field for field, its ids aside.
    use super::*;
    use crate::compare::{dataset_of, differences};
    use empyrean_content::pack::Pack;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// The fixture's pack, its bytes checked against the manifest's hash.
    fn pack() -> Pack {
        use sha2::{Digest, Sha256};
        let path = std::env::var_os("EMPYREAN_TEST_LAUNCH_FIXTURE")
            .expect("set EMPYREAN_TEST_LAUNCH_FIXTURE to the hash-pinned fixture manifest");
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).expect("manifest")).expect("json");
        let world = manifest["world_pack"].as_str().expect("world_pack");
        let want = manifest["world_pack_sha256"]
            .as_str()
            .expect("world_pack_sha256");
        let bytes = std::fs::read(world).expect("the Launch pack");
        assert_eq!(
            hex(&Sha256::digest(&bytes)),
            want.to_ascii_lowercase(),
            "fixture hash mismatch: {world}"
        );
        let p = Pack::from_bytes(bytes).expect("the Launch pack");
        assert_eq!(
            p.era(),
            empyrean_common::era::EraId::Launch,
            "never run this fixture with a later pack"
        );
        p
    }

    #[test]
    fn the_launch_worlds_rows_rebuild_its_pack_with_every_record_the_converter_wrote() {
        let original = pack();
        let mut content = crate::from_pack(&original).expect("read");
        number(&mut content);
        let mut files = write(&content, default_stamp()).expect("written");
        crate::files::set_source(&mut files, "ac1999", "183e74f8").expect("a source");
        let back = world(&files).expect("read back");
        same(&content, &back);
        // Two folds of the same rows make the same pack, byte for byte.
        let dataset = dataset_of(&files);
        let (a, _) = back.to_pack(dataset).expect("a pack");
        let (b, _) = world(&files)
            .expect("read again")
            .to_pack(dataset)
            .expect("a pack");
        assert!(a == b, "two folds differ");
        let rebuilt = Pack::from_bytes(a).expect("reads");
        eprintln!(
            "{} files; converter's pack {}, rows' pack {}",
            files.len(),
            hex(&original.header().content_hash),
            hex(&rebuilt.header().content_hash)
        );
        let found = differences(&original, &rebuilt).expect("compared");
        assert!(
            found.is_empty(),
            "{} differences, first {:?}",
            found.len(),
            found.first()
        );
    }
}

/// A checkpoint names the era the world is from there on by its name, or none; a name that is no
/// era, or an era that isn't a name, doesn't read.
#[test]
fn a_checkpoints_era_is_read_by_name_and_one_that_is_no_era_is_refused() {
    use empyrean_common::era::EraId;
    use empyrean_common::world_release::SIXTEEN_PY;
    let pin = |era: Option<toml::Value>| {
        let mut rest = toml::Table::new();
        rest.insert("world".into(), "16py".into());
        rest.insert(
            "dataset_id".into(),
            "eaad46237744c2e10860df74d837c5bb".into(),
        );
        if let Some(e) = era {
            rest.insert("era".into(), e);
        }
        crate::checkpoint::pin_of(&dereth_pack::lineage::Pin {
            source: "ACE-World-16PY".into(),
            revision: "v0.8.8".into(),
            url: Some(SIXTEEN_PY.download_url("v0.8.8")),
            sha256: Some(SIXTEEN_PY.pinned_zip_sha256.into()),
            converter: None,
            rest,
        })
    };
    assert_eq!(pin(None).expect("reads").era, None);
    assert_eq!(
        pin(Some("infiltration".into())).expect("reads").era,
        Some(EraId::Infiltration)
    );
    assert_eq!(
        pin(Some("EOR".into())).expect("reads").era,
        Some(EraId::Eor)
    );
    let e = pin(Some("medieval".into())).expect_err("refused");
    assert!(
        e.contains("\"medieval\" is not an era") && e.contains("launch"),
        "{e}"
    );
    let e = pin(Some(3.into())).expect_err("refused");
    assert!(e.contains("era is an era's name"), "{e}");
}

/// A layer is at parity with the world it stands for once the lineage's keys are given its
/// placements: none differs; without the keys its re-keyed placements do, and anything else that
/// differs is found.
#[test]
fn a_layer_is_at_parity_with_its_source_keyed_and_anything_else_is_found() {
    use crate::checkpoint::{Keys, Matched};
    use crate::parity::{against_source, keyed, pack_of};
    let source = sample();
    let guid = source.landblock_instances[0].guid;
    let keys = Keys {
        map: BTreeMap::from([(guid, guid | 0x0FFF)]),
        matched: Matched::default(),
    };
    let world = pack_of(&keyed(source.clone(), Some(&keys))).expect("packs");
    assert_eq!(
        against_source(&world, source.clone(), Some(&keys)).expect("compares"),
        Vec::<String>::new()
    );
    let unkeyed = against_source(&world, source.clone(), None).expect("compares");
    assert!(
        !unkeyed.is_empty() && unkeyed.iter().all(|d| d.starts_with("landblock_inst")),
        "{unkeyed:?}"
    );
    // A placement of another class in the world: a finding, keys or none.
    let mut changed = keyed(source.clone(), Some(&keys));
    changed.landblock_instances[0].weenie_class_id += 1;
    let world = pack_of(&changed).expect("packs");
    let found = against_source(&world, source, Some(&keys)).expect("compares");
    assert!(
        found.iter().any(|d| d.contains("weenie_class_id")),
        "{found:?}"
    );
}

/// The world's rules are a row of their own, written with skills and heritages by name and every
/// property in one table, and read back as they were; a patch layer sets one system and one
/// property over the base's rules and leaves the rest as the base says. A skill or heritage the
/// server doesn't know is refused.
#[test]
fn the_worlds_rules_row_names_its_skills_and_a_patch_sets_one_field_over_the_bases() {
    use crate::layers::{fold_layers, Layers, PatchLayer};
    use empyrean_common::world_rules::{Allowed, Properties, Setting, Start, WorldRules};
    let rules = WorldRules {
        max_level: Some(50),
        start: Some(Start::CharGen),
        heritages: Some(Allowed::Only(vec![1, 2, 9])),
        creation_skills: Some(Allowed::Only(vec![1, 6])),
        features: BTreeMap::from([("housing".to_owned(), false)]),
        formulas: BTreeMap::from([("older_melee_damage".to_owned(), Setting::Switch(true))]),
        properties: Properties {
            string: BTreeMap::from([("popup_welcome".to_owned(), String::new())]),
            ..Properties::default()
        },
        ..WorldRules::default()
    };
    let mut c = sample();
    c.rules = Some(rules.clone());
    number(&mut c);
    let mut base = write(&c, default_stamp()).expect("written");
    let text = &base["rules.toml"];
    for name in [
        "\"Aluvian\"",
        "\"Gharundim\"",
        "\"Empyrean\"",
        "\"Axe\"",
        "\"MeleeDefense\"",
    ] {
        assert!(text.contains(name), "{name} in {text}");
    }
    assert!(text.contains("popup_welcome = \"\""), "{text}");
    base.remove(crate::files::META);
    let patch = r#"
[[rules]]
features = { aetheria = false }
properties = { pk_server = true }
heritages = ["aluvian", "Gharu'ndim"]
"#;
    let layers = |patch: &str| Layers {
        base: base.clone(),
        patches: vec![PatchLayer {
            id: "2027-01-first".into(),
            packs: vec![(
                "rules".into(),
                BTreeMap::from([("rules.toml".into(), patch.into())]),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let got = fold_layers(layers(patch), c.era, default_stamp()).expect("folded");
    let mut want = rules;
    want.features.insert("aetheria".into(), false);
    want.properties.bool.insert("pk_server".into(), true);
    want.heritages = Some(Allowed::Only(vec![1, 2]));
    assert_eq!(got.rules, Some(want));
    let e = fold_layers(
        layers("[[rules]]\nheritages = [\"Drudge\"]\n"),
        c.era,
        default_stamp(),
    )
    .expect_err("no such heritage");
    assert!(e.contains("\"Drudge\" is not a heritage"), "{e}");
    let e = fold_layers(
        layers("[[rules]]\nfeatures = { cow_tipping = true }\n"),
        c.era,
        default_stamp(),
    )
    .expect_err("no such system");
    assert!(e.contains("cow_tipping"), "{e}");
}

fn fold_rule_patches(lines: &[&str]) -> Result<WorldContent, String> {
    use crate::layers::{fold_layers, Layers, PatchLayer};
    let mut c = sample();
    number(&mut c);
    let mut base = write(&c, default_stamp()).expect("written");
    base.remove(crate::files::META);
    let patches = lines
        .iter()
        .enumerate()
        .map(|(i, line)| PatchLayer {
            id: format!("2027-0{}-event", i + 1),
            packs: vec![(
                "rules".into(),
                BTreeMap::from([("rules.toml".into(), format!("[[rules]]\n{line}\n"))]),
            )],
            ..Default::default()
        })
        .collect();
    fold_layers(
        Layers {
            base,
            patches,
            ..Default::default()
        },
        c.era,
        default_stamp(),
    )
}

#[test]
fn a_patch_can_replace_starter_items_for_named_skills_and_heritages() {
    use empyrean_common::era::EOR;
    let items = r#"starter_items = [
        {skill = "Jump", class = 509, count = 2},
        {skill = "Sword", heritage = "Aluvian", class = 509},
    ]"#;
    let during = fold_rule_patches(&[items]).expect("named starter items");
    let rules = during.rules.as_ref().unwrap().apply(&EOR).unwrap();
    assert_eq!(rules.starter_items.len(), 2);
    let [jump, sword] = rules.starter_items else {
        unreachable!()
    };
    assert_eq!(
        (jump.skill, jump.heritage, jump.class, jump.count),
        (22, None, 509, 2)
    );
    assert_eq!((sword.skill, sword.heritage, sword.count), (11, Some(1), 1));
    let rows = write(&during, default_stamp()).unwrap();
    for name in ["Jump", "Sword", "Aluvian"] {
        assert!(rows["rules.toml"].contains(name));
    }
    let after = fold_rule_patches(&[items, r#"remove_fields = ["starter_items"]"#]).unwrap();
    assert!(after.rules.unwrap_or_default().starter_items.is_empty());
    for bad in [
        items.replace("Jump", "Invalid"),
        items.replace("Aluvian", "Invalid"),
        items.replace("509", "0"),
        items.replace("count = 2", "count = 0"),
        items
            .replace("Sword", "Jump")
            .replace("heritage = \"Aluvian\",", ""),
    ] {
        assert!(fold_rule_patches(&[&bad]).is_err(), "{bad}");
    }
    let absent = fold_rule_patches(&[&items.replace("509", "510")]).unwrap();
    assert!(crate::refs::dangling(&absent)
        .iter()
        .any(|e| e.contains("starter_items: class 510 is in no weenie")));
}

/// A layer can opt a trophy into a shard-wide claim and a later layer can end the rule.
#[test]
fn one_time_drops_are_checked_classes_and_can_end_with_the_event() {
    use empyrean_common::era::LAUNCH;
    let fold = fold_rule_patches;
    let event = "one_time_drops = [509]";
    let during = fold(&[event]).expect("event");
    assert!(LAUNCH.one_time_drops.is_empty());
    let rules = during.rules.as_ref().unwrap().apply(&LAUNCH).unwrap();
    assert_eq!(rules.one_time_drops, [509]);
    let rows = write(&during, default_stamp()).unwrap();
    assert!(rows["rules.toml"].contains(event));
    let after = fold(&[event, "remove_fields = [\"one_time_drops\"]"]).expect("event ended");
    assert!(after.rules.unwrap_or_default().one_time_drops.is_empty());
    for bad in ["[0]", "[509, 509]"] {
        let e = fold(&[&format!("one_time_drops = {bad}")]).expect_err("invalid classes");
        assert!(e.contains("one_time_drops"), "{e}");
    }
    let absent = fold(&["one_time_drops = [510]"]).expect("folded");
    assert!(crate::refs::dangling(&absent)
        .iter()
        .any(|e| e.contains("one_time_drops: class 510 is in no weenie")));
}

/// What the server counts and remembers is said on a quest's and an event's own row, is written
/// back as it was read, and ends with the field.
#[test]
fn a_quest_counted_for_the_server_and_a_remembered_event_are_marked_on_their_rows() {
    use crate::layers::{fold_layers, Layers, PatchLayer};
    use empyrean_content::server_marks::{RememberedEvent, ServerQuest};
    let marks = |lines: &[&str]| -> Result<WorldContent, String> {
        let mut c = sample();
        number(&mut c);
        let mut base = write(&c, default_stamp()).expect("written");
        base.remove(crate::files::META);
        let patches = (lines.iter().enumerate())
            .map(|(i, text)| server_layer(i, text, Vec::new()))
            .collect::<Vec<PatchLayer>>();
        let layers = Layers {
            base,
            patches,
            ..Default::default()
        };
        fold_layers(layers, c.era, default_stamp())
    };
    let c = marks(&[
        &format!("{FIRST}server = \"first\"\n{GATE}remembered = \"until_changed\"\n"),
        "[[quest]]\nname = \"together\"\nmax_solves = -1\nserver = \"total\"\n",
    ])
    .expect("folded");
    assert_eq!(c.marks.quest("FirstBlade"), Some(ServerQuest::First));
    assert_eq!(c.marks.quest("Together"), Some(ServerQuest::Total));
    assert_eq!(
        c.marks.events.get("thegate"),
        Some(&RememberedEvent::UntilChanged)
    );
    let rows = write(&c, default_stamp()).expect("written");
    let again = crate::read(&rows).expect("read");
    assert_eq!(again.marks, c.marks);

    let ended = marks(&[
        &format!("{FIRST}server = \"first\"\n"),
        "[[quest]]\nname = \"firstblade\"\nremove_fields = [\"server\"]\n",
    ])
    .expect("folded");
    assert!(ended.marks.quests.is_empty());
    for (row, bad) in [(FIRST, "server = \"second\""), (GATE, "remembered = true")] {
        marks(&[&format!("{row}{bad}\n")]).expect_err(bad);
    }
}

const FIRST: &str = "[[quest]]\nname = \"FirstBlade\"\nmax_solves = 1\n";
const GATE: &str = "[[event]]\nname = \"TheGate\"\nstate = 2\nstart_time = -1\nend_time = -1\n";

/// Layer `i` of a test's months, with these rows and these lines of `migrations.toml`.
fn server_layer(
    i: usize,
    rows: &str,
    migrations: Vec<dereth_pack::lineage::Migrate>,
) -> crate::layers::PatchLayer {
    crate::layers::PatchLayer {
        id: format!("2001-0{}-month", i + 1),
        packs: vec![(
            "fixes".into(),
            BTreeMap::from([("fixes.toml".into(), rows.to_owned())]),
        )],
        written: true,
        migrations,
        ..Default::default()
    }
}

/// The check refuses a mark that can't work, a line that forgets what nothing remembers, and a
/// remembered event that no later month ends unless its row says it stays for good.
#[test]
fn the_check_refuses_a_mark_that_cannot_work_and_a_remembered_event_that_never_ends() {
    use crate::layers::{Folding, Layers};
    use dereth_pack::lineage::{Migrate, MigrateTo};
    let forget = |line: usize, item: &str| Migrate {
        item: item.into(),
        to: MigrateTo::Forgotten,
        reason: "a reason".into(),
        at: dereth_pack::Loc::new(std::path::Path::new("migrations.toml"), line),
    };
    let problems = |months: Vec<(String, Vec<Migrate>)>, cut: bool| -> Vec<Vec<String>> {
        let mut c = sample();
        number(&mut c);
        let mut base = write(&c, default_stamp()).expect("written");
        base.remove(crate::files::META);
        let patches = (months.into_iter().enumerate())
            .map(|(i, (rows, forgets))| server_layer(i, &rows, forgets))
            .collect();
        let layers = Layers {
            base,
            patches,
            cut,
            ..Default::default()
        };
        let checks = Folding::new(layers, c.era, default_stamp())
            .expect("read")
            .check();
        let ours = |p: &String| {
            ["remember", "server = ", "forgotten", "StampQuest"]
                .iter()
                .any(|w| p.contains(w))
        };
        (checks.into_iter().skip(1))
            .map(|l| l.problems.into_iter().filter(ours).collect())
            .collect()
    };
    let none: Vec<String> = Vec::new();
    let remembered = |how: &str| format!("{GATE}remembered = \"{how}\"\n");
    let nothing = || (String::new(), Vec::new());

    // Ended by a changed state, by a line that forgets it, or by the mark's own end.
    let ends = [
        ("[[event]]\nname = \"thegate\"\nstate = 1\n", vec![]),
        ("", vec![forget(1, "event TheGate")]),
        (
            "[[event]]\nname = \"thegate\"\nremove_fields = [\"remembered\"]\n",
            vec![],
        ),
    ];
    for (rows, lines) in ends {
        let found = problems(
            vec![
                (remembered("until_changed"), vec![]),
                nothing(),
                (rows.to_owned(), lines),
            ],
            false,
        );
        assert_eq!(found, [none.clone(), none.clone(), none.clone()], "{rows}");
    }
    let never =
        |how: &str, cut| problems(vec![(remembered(how), vec![]), nothing()], cut).swap_remove(0);
    assert_eq!(
        never("until_changed", false),
        ["event thegate: remembered, and no later month changes its state or forgets it; if that is meant, remembered = \"for_good\""]
    );
    assert_eq!(never("for_good", false), none);
    assert_eq!(never("until_changed", true), none, "later months left out");
    let newest = problems(
        vec![nothing(), (remembered("until_changed"), vec![])],
        false,
    );
    assert_eq!(newest[1], none, "no later month yet");

    let one = |rows: &str, lines: Vec<Migrate>| {
        problems(vec![(rows.to_owned(), lines)], false).swap_remove(0)
    };
    assert_eq!(
        one(
            "[[quest]]\nname = \"firstblade\"\nmax_solves = -1\nserver = \"first\"\n",
            vec![]
        ),
        ["quest firstblade: server = \"first\" needs max_solves or min_delta: it has no first"]
    );
    assert_eq!(
        one(
            "[[event]]\nname = \"thegate\"\nstate = 2\nstart_time = 5\nend_time = 9\nremembered = \"until_changed\"\n",
            vec![]
        ),
        ["event thegate: a remembered event has no start or end time"]
    );
    assert_eq!(
        one("", vec![forget(1, "event thegate"), forget(5, "weenie 509")]),
        [
            "migrations.toml line 1: event thegate: no layer below has the server remember anything of it",
            "migrations.toml line 5: weenie 509: only a quest or an event is forgotten",
        ]
    );
    let stamps = |quest: &str| {
        let rows = format!(
            "{FIRST}server = \"first\"\n[[weenie]]\nclass = 509\n{quest}[[weenie.emote]]\ncategory = \"Use\"\n[[weenie.emote.action]]\ntype = \"StampQuest\"\nmessage = \"FirstBlade@done\"\n"
        );
        one(&rows, vec![])
    };
    assert_eq!(
        stamps(""),
        ["weenie 509: StampQuest of firstblade, which only the first may have: UpdateQuest asks and claims it"]
    );
    assert_eq!(stamps("string = { Quest = \"FirstBlade\" }\n"), none);
}

/// A layer sets the rate rares drop at and what each tier is picked from; a later layer sets one
/// tier again and leaves the others, and gives a tier back to the server's list.
#[test]
fn a_patch_sets_the_rare_rate_and_one_tier_of_rares_at_a_time() {
    use empyrean_common::era::EOR;
    let fold = fold_rule_patches;
    let first = "properties = { rare_drop_rate_percent = 0.0 }\nrares = { 1 = [509], 5 = [] }";
    let c = fold(&[first]).expect("rares");
    let r = c.rules.as_ref().unwrap().apply(&EOR).unwrap();
    assert_eq!(r.rares, &[(1, &[509][..]), (5, &[])]);
    assert_eq!(
        r.double_property_defaults,
        &[("rare_drop_rate_percent", 0.0)]
    );
    assert!(r.long_property_defaults.is_empty());
    let text = write(&c, default_stamp()).unwrap()["rules.toml"].clone();
    let again = fold(&[text.trim_start_matches("[[rules]]\n")]).expect("read back");
    assert_eq!(again.rules, c.rules, "{text}");

    let later = "rares = { 5 = [509] }\nremove_fields = [\"rares.1\", \"properties.rare_drop_rate_percent\"]";
    let c = fold(&[first, later]).expect("later");
    let r = c.rules.as_ref().unwrap().apply(&EOR).unwrap();
    assert_eq!(r.rares, &[(5, &[509][..])]);
    assert!(r.double_property_defaults.is_empty());

    for bad in [
        "{ 0 = [509] }",
        "{ 7 = [509] }",
        "{ 1 = [0] }",
        "{ 1 = [509, 509] }",
        "{ 1 = [509], 2 = [509] }",
    ] {
        let e = fold(&[&format!("rares = {bad}")]).expect_err(bad);
        assert!(e.contains("rares"), "{e}");
    }
    let absent = fold(&["rares = { 1 = [510] }"]).expect("folded");
    assert!(crate::refs::dangling(&absent)
        .iter()
        .any(|e| e.contains("rares.1: class 510 is in no weenie")));
}

/// A world's own loot pool is a file by its kind and tier, its classes a list of entries, and its
/// kind mix one by its group and number; both read back as they were. A patch's pool, named in any
/// case, replaces the pool's classes whole; a weapon without its weapon type is refused.
#[test]
fn a_worlds_loot_pools_and_mixes_are_files_by_their_keys_and_a_patch_replaces_a_pools_classes() {
    use crate::layers::{fold_layers, Layers, PatchLayer};
    use empyrean_content::loot_pools::{LootMix, LootPool, MixEntry, PoolEntry};
    let entry = |class: u32, weight: u32, heritage: Option<&str>| PoolEntry {
        spell_code: None,
        script: None,
        class,
        weight,
        heritage: heritage.map(str::to_owned),
        weapon_type: Some("Sword".into()),
        armor_type: None,
    };
    let pool = LootPool {
        kind: "Weapon".into(),
        tier: 3,
        entries: vec![entry(509, 3, None), entry(510, 1, Some("Sho"))],
    };
    let mix = LootMix {
        group: "MagicItem".into(),
        selection: 2601,
        entries: vec![
            MixEntry {
                kind: "Weapon".into(),
                weight: 2,
                tier: None,
            },
            MixEntry {
                kind: "Gem".into(),
                weight: 1,
                tier: None,
            },
        ],
    };
    let mut c = sample();
    c.loot_pools = vec![pool];
    c.loot_mixes = vec![mix];
    number(&mut c);
    let mut base = write(&c, default_stamp()).expect("written");
    let text = &base["loot_pool/3-weapon.toml"];
    assert_eq!(
        text.matches("[[loot_pool.entry]]").count(),
        2,
        "two entries in {text}"
    );
    assert!(text.contains("heritage = \"Sho\""), "{text}");
    assert!(
        text.contains("class = 509")
            && !text.contains(
                "weight = 1
"
            ),
        "a weight of 1 is left out: {text}"
    );
    assert!(
        base.contains_key("loot_mix/2601-magicitem.toml"),
        "{base:?}"
    );
    same(&c, &world(&base).expect("read back"));
    base.remove(crate::files::META);
    let layers = |patch: &str| Layers {
        base: base.clone(),
        patches: vec![PatchLayer {
            id: "2027-01-pools".into(),
            packs: vec![(
                "pools".into(),
                BTreeMap::from([("pools.toml".into(), patch.into())]),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let got = fold_layers(
        layers(
            "[[loot_pool]]
kind = \"weapon\"
tier = 3
[[loot_pool.entry]]
class = 509
weapon_type = \"Axe\"
",
        ),
        c.era,
        default_stamp(),
    )
    .expect("folded");
    assert_eq!(got.loot_pools.len(), 1, "{:?}", got.loot_pools);
    assert_eq!(
        got.loot_pools[0].entries,
        [PoolEntry {
            spell_code: None,
            script: None,
            weapon_type: Some("Axe".into()),
            ..entry(509, 1, None)
        }]
    );
    assert_eq!(got.loot_mixes, c.loot_mixes);
    let e = fold_layers(
        layers(
            "[[loot_pool]]
kind = \"Weapon\"
tier = 4
[[loot_pool.entry]]
class = 509
",
        ),
        c.era,
        default_stamp(),
    )
    .expect_err("a weapon without its type");
    assert!(
        e.contains("loot-pool 4 weapon") && e.contains("weapon_type"),
        "{e}"
    );
}

/// A name table is the world builder's row, one per heritage: a patch may carry one, which the
/// fold checks and the server never reads, so the world folds to what it was without it. A table
/// without slots, a slot without parts, a weight of 0 and a heritage that isn't one are refused.
#[test]
fn a_name_table_folds_unread_by_the_server_and_one_without_parts_is_refused() {
    use crate::layers::{fold_layers, Layers, PatchLayer};
    let mut c = sample();
    number(&mut c);
    let mut base = write(&c, default_stamp()).expect("written");
    base.remove(crate::files::META);
    let layers = |table: &str| Layers {
        base: base.clone(),
        patches: vec![PatchLayer {
            id: "2027-01-first".into(),
            packs: vec![(
                "names".into(),
                BTreeMap::from([("name_table/Aluvian.toml".into(), table.into())]),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let good = "[[name_table]]\nheritage = \"Aluvian\"\n[[name_table.slot]]\nparts = { Bre = 3, Cal = 1 }\n[[name_table.slot]]\nword = true\nparts = { Ash = 1, \"\" = 2 }\n";
    let plain = fold_layers(
        Layers {
            base: base.clone(),
            ..Default::default()
        },
        c.era,
        default_stamp(),
    )
    .expect("the base folds");
    let with = fold_layers(layers(good), c.era, default_stamp()).expect("a name table folds");
    assert_eq!(format!("{with:?}"), format!("{plain:?}"));
    for (table, why) in [
        (
            "[[name_table]]\nheritage = \"Aluvian\"\n",
            "at least one slot",
        ),
        (
            "[[name_table]]\nheritage = \"Aluvian\"\n[[name_table.slot]]\nparts = {}\n",
            "slot 1 has no parts",
        ),
        (
            "[[name_table]]\nheritage = \"Aluvian\"\n[[name_table.slot]]\nword = true\n",
            "slot 1 has no parts",
        ),
        (
            "[[name_table]]\nheritage = \"Aluvian\"\n[[name_table.slot]]\nparts = { Bre = 0 }\n",
            "above 0",
        ),
        (
            "[[name_table]]\nheritage = \"Drudge\"\n[[name_table.slot]]\nparts = { Bre = 1 }\n",
            "\"Drudge\" is not a heritage",
        ),
    ] {
        let e = fold_layers(layers(table), c.era, default_stamp()).expect_err(why);
        assert!(e.contains(why), "{why}: {e}");
    }
}

/// A pack that also holds the world builder's own folders at its root (its records, its edits of
/// the land, its pictures) reads as its rows alone; a folder of that name below the root is rows.
#[test]
fn a_packs_world_builder_folders_hold_no_rows_and_are_passed_over() {
    let dir = std::env::temp_dir().join(format!("world-db-builder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = |rel: &str, text: &str| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    file("weenie/00509.toml", "[[weenie]]\nclass = 509\n");
    file("records/rules.toml", "[[skill]]\nskill = \"Axe\"\n");
    file("edits/landblocks/A9B4.toml", "[[place]]\nname = \"post\"\n");
    file("art/README.toml", "x = 1\n");
    file("quest/records/odd.toml", "[[quest]]\nname = \"odd\"\n");
    let files = crate::files::read_dir(&dir).expect("reads");
    let paths: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(paths, ["quest/records/odd.toml", "weenie/00509.toml"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every kind written as SQL (the weenie, the quest, the death and wielded treasures) names a
/// column for every field its rows describe, and nothing else: its own fields, each map's values,
/// each table and each list's entries, an emote's actions among them.
#[test]
fn a_kinds_sql_tables_name_a_column_for_every_field_its_rows_hold() {
    use serde_json::Value;
    fn names(v: &Value) -> Vec<String> {
        v.as_object()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }
    // A description (`fields`, `maps`, `tables`, `lists`) against its `sql`.
    fn check(at: &str, d: &Value, sql: &Value, why: &mut Vec<String>) {
        let mut in_sql = names(&sql["columns"]);
        let own = sql["no_column"].as_array().into_iter().flatten();
        in_sql.extend(own.map(|f| f.as_str().unwrap().to_owned()));
        in_sql.sort_unstable();
        if names(&d["fields"]) != in_sql {
            why.push(format!(
                "{at}: {:?} described, {:?} in columns",
                names(&d["fields"]),
                in_sql
            ));
        }
        for (m, md) in d["maps"].as_object().into_iter().flatten() {
            let s = &sql["maps"][m];
            if !(s["table"].is_string() && s["key"].is_string()) {
                why.push(format!("{at}.{m}: no table or key"));
            }
            match md["value"].get("fields") {
                Some(f) if names(f) != names(&s["columns"]) => why.push(format!("{at}.{m}")),
                None if !s["value"].is_string() => why.push(format!("{at}.{m}: no value")),
                _ => {}
            }
        }
        for (t, td) in d["tables"].as_object().into_iter().flatten() {
            if names(td) != names(&sql["tables"][t]["columns"]) {
                why.push(format!("{at}.{t}"));
            }
        }
        for (l, ld) in d["lists"].as_object().into_iter().flatten() {
            check(&format!("{at}.{l}"), ld, &sql["lists"][l], why);
        }
    }
    let rows = crate::schema::rows();
    let mut why = Vec::new();
    let mut seen = Vec::new();
    for (kind, d) in rows.as_object().unwrap() {
        if let Some(sql) = d.get("sql") {
            seen.push(kind.as_str());
            check(kind, d, sql, &mut why);
        }
    }
    assert!(why.is_empty(), "{}", why.join("\n"));
    assert_eq!(
        seen,
        [
            "house_portal",
            "quest",
            "treasure_death",
            "treasure_wielded",
            "weenie"
        ]
    );
    assert_eq!(
        rows["house_portal"]["sql"]["columns"]["house_id"],
        "house_Id"
    );
    let w = &rows["weenie"]["sql"];
    assert_eq!(w["maps"]["attribute"]["key"], "type");
    assert_eq!(w["maps"]["position"]["columns"]["at"][0], "origin_X");
    assert_eq!(
        rows["treasure_death"]["sql"]["columns"]["type"],
        "treasure_Type"
    );
    assert_eq!(
        rows["treasure_wielded"]["sql"]["lists"]["entry"]["parent"],
        "treasure_Type"
    );
}

/// Every rule a world can set is one an editor can offer: it says what the rule is for and what it is
/// written as, each era's own value is of that type, and the server takes every name it offers for one
/// that chooses, and no other.
#[test]
fn every_rule_a_world_can_set_is_described_as_the_server_takes_it() {
    use empyrean_common::era::{EraExt, EraId};
    use empyrean_common::world_rules::{Setting, WorldRules};
    use serde_json::{json, Value};

    let rows = crate::schema::rows();
    let row = &rows["rules"];
    let about = crate::meaning::about();
    let mut types = std::collections::BTreeMap::new();
    for (name, of) in row["fields"].as_object().unwrap() {
        types.insert(name.clone(), of.clone());
    }
    for (table, all) in row["tables"].as_object().unwrap() {
        for (name, of) in all.as_object().unwrap() {
            types.insert(format!("{table}.{name}"), of.clone());
        }
    }
    let says = |f: &str| about["rules"][f].as_str().unwrap_or_default().to_owned();
    let mute: Vec<&String> = types.keys().filter(|f| says(f).is_empty()).collect();
    assert!(mute.is_empty(), "nothing says what {mute:?} are for");
    let linked: Vec<&String> = types
        .keys()
        .filter(|f| says(f).contains(['`', '[']))
        .collect();
    assert!(
        linked.iter().all(|f| f.starts_with("properties.")),
        "{linked:?} read as code"
    );
    // What is said is said of a rule there is.
    for f in about["rules"].as_object().unwrap().keys() {
        let known = types.contains_key(f) || row["maps"].get(f).is_some();
        assert!(known, "{f} is no rule");
    }

    // The names a choice offers are the server's.
    let takes = |field: &str, name: &str| match field.strip_prefix("formulas.") {
        Some(f) => {
            let rules = WorldRules {
                formulas: [(f.to_owned(), Setting::Name(name.to_owned()))].into(),
                ..WorldRules::default()
            };
            rules.apply(EraId::Eor.rules()).is_ok()
        }
        None => serde_json::from_value::<WorldRules>(json!({ field: name })).is_ok(),
    };
    for c in crate::schema::CHOICES {
        assert_eq!(types[c.field], json!({ "name": c.of }));
        for (name, _) in c.names {
            assert!(takes(c.field, name), "{} doesn't take {name}", c.field);
        }
        assert!(!takes(c.field, "no such name"), "{}", c.field);
    }

    // What the eras say is of the type its rule is described as.
    let is = |of: &Value, v: &Value| match of.as_str() {
        Some("bool") => v.is_boolean(),
        Some("int") => v.is_i64(),
        Some("float") => v.is_number(),
        Some("text") => v.is_string(),
        _ => false,
    };
    for era in EraId::ALL {
        let own = WorldRules::of_era(era.rules());
        let own = Value::Object(crate::kinds::rules_json(&own).unwrap());
        for (field, of) in &types {
            let Some(v) = own.pointer(&format!("/{}", field.replace('.', "/"))) else {
                continue;
            };
            let choice = crate::schema::CHOICES.iter().find(|c| c.field == field);
            let good = match (choice, of["either"].as_array()) {
                (Some(c), _) => c.names.iter().any(|(n, _)| v == n),
                (None, Some(any)) => v.is_array() || any.iter().any(|of| is(of, v)),
                // A list is described entry by entry, which the rows' own test looks at.
                (None, None) => is(of, v) || of["list"].is_object() || of["list"].is_string(),
            };
            assert!(good, "{}: {field} = {v} is not {of}", era.name());
        }
    }
}

/// ACE's loot pools and kind mixes as rows (`loot-rows`) are one file a pool and one a mix, and read
/// back as the same pools and mixes.
#[test]
fn aces_loot_pools_and_mixes_written_as_rows_read_back_as_they_were() {
    let (pools, mixes) = empyrean_world::ace_loot_rows::ace_rows();
    let c = WorldContent {
        loot_pools: pools.clone(),
        loot_mixes: mixes.clone(),
        ..WorldContent::default()
    };
    let files = write(&c, default_stamp()).expect("writes");
    let rows = |dir: &str| files.keys().filter(|k| k.starts_with(dir)).count();
    assert_eq!(rows("loot_pool/"), pools.len());
    assert_eq!(rows("loot_mix/"), mixes.len());
    assert!(files.contains_key("loot_pool/3-weapon.toml"));
    let back = crate::files::read(&files).expect("reads");
    let by_key = |mut v: Vec<(String, String)>| {
        v.sort();
        v
    };
    let pools_of = |p: &[empyrean_content::loot_pools::LootPool]| {
        by_key(p.iter().map(|p| (p.item(), format!("{p:?}"))).collect())
    };
    let mixes_of = |m: &[empyrean_content::loot_pools::LootMix]| {
        by_key(m.iter().map(|m| (m.item(), format!("{m:?}"))).collect())
    };
    assert!(pools_of(&back.loot_pools) == pools_of(&pools));
    assert!(mixes_of(&back.loot_mixes) == mixes_of(&mixes));
}

/// A world's own spell selections and cantrips are a file each, by code and by kind of item, and
/// read back as they were; world check refuses a family naming a spell the world doesn't have.
#[test]
fn a_worlds_spell_selections_and_cantrips_are_files_and_name_spells_the_world_has() {
    use empyrean_content::loot_pools::{LootCantrips, LootSpells, SpellFamily};
    use empyrean_content::models::world::Spell;
    let family = |first: u32, n: u32| SpellFamily {
        levels: (first..first + n).collect(),
        weight: 2,
    };
    let mut c = WorldContent {
        loot_spells: vec![LootSpells {
            code: 6,
            entries: vec![family(100, 8)],
        }],
        loot_cantrips: vec![LootCantrips {
            kind: "Melee".into(),
            entries: vec![family(200, 4)],
        }],
        ..WorldContent::default()
    };
    c.spells = (100..108)
        .chain(200..204)
        .map(|id| Spell {
            id,
            ..Spell::default()
        })
        .collect();
    let files = write(&c, default_stamp()).expect("writes");
    assert!(
        files.contains_key("loot_spells/6.toml"),
        "{:?}",
        files.keys()
    );
    assert!(files.contains_key("loot_cantrips/melee.toml"));
    let back = crate::files::read(&files).expect("reads");
    assert_eq!(back.loot_spells, c.loot_spells);
    assert_eq!(back.loot_cantrips, c.loot_cantrips);
    assert!(
        crate::refs::dangling(&c).is_empty(),
        "{:?}",
        crate::refs::dangling(&c)
    );
    c.spells.retain(|s| s.id != 202);
    let gone = crate::refs::dangling(&c);
    assert_eq!(
        gone,
        ["loot-cantrips melee entry[0]: spell 202 is in no spell"]
    );
}

#[test]
fn checking_a_weapon_pool_uses_the_worlds_loot_setting_over_its_era() {
    use empyrean_common::era::EraId;
    use empyrean_common::world_rules::{Loot, WorldRules};
    use empyrean_content::loot_pools::{LootPool, PoolEntry};
    let mut c = WorldContent {
        weenies: vec![Weenie {
            class_id: 351,
            ..Weenie::default()
        }],
        loot_pools: vec![LootPool {
            kind: "Weapon".into(),
            tier: 1,
            entries: vec![PoolEntry {
                class: 351,
                weight: 1,
                heritage: None,
                weapon_type: Some("Sword".into()),
                armor_type: None,
                spell_code: None,
                script: None,
            }],
        }],
        ..WorldContent::default()
    };
    for era in [EraId::Eor, EraId::Infiltration] {
        c.era = era;
        for loot in [Loot::Tables, Loot::PackOnly] {
            c.rules = Some(WorldRules {
                loot: Some(loot),
                ..WorldRules::default()
            });
            let found = crate::refs::loot_scripts(&c);
            assert_eq!(
                found.is_empty(),
                loot == Loot::PackOnly,
                "{era:?} {loot:?} {found:?}"
            );
        }
    }
}

/// World check refuses a world's own mutation script that doesn't compile, saying the line, and a
/// melee weapon of its own pools whose weapon skill and type name a script neither the world nor
/// ACE has; the world's own scripts of those names make it whole.
#[test]
fn world_check_refuses_a_broken_script_and_a_melee_weapon_with_no_script() {
    use empyrean_content::loot_pools::{LootMutation, LootPool, PoolEntry};
    use empyrean_world::factories::loot_generation_factory_melee::melee_scripts;
    let good = "Caster Mutation #1:\n\nTier chances: 1, 0, 0, 0, 0, 0, 0, 0\n\n    - Chance: 100%:\n        ManaConversionMod = 0.5\n";
    let mut c = WorldContent {
        loot_mutations: vec![LootMutation {
            script: "Casters.caster.txt".into(),
            text: good.replace("0.5", "banana"),
        }],
        ..WorldContent::default()
    };
    let found = crate::refs::loot_scripts(&c);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("loot-mutation casters.caster.txt: "),
        "{found:?}"
    );
    assert!(found[0].contains("banana"), "{found:?}");
    assert!(
        crate::refs::dangling(&c).contains(&found[0]),
        "world check says it"
    );
    c.loot_mutations[0].text = good.into();
    assert!(crate::refs::loot_scripts(&c).is_empty());
    // A sword whose weenie names no weapon skill: its scripts are for none, which ACE hasn't.
    c.weenies = vec![Weenie {
        class_id: 7,
        ..Weenie::default()
    }];
    c.loot_pools = vec![LootPool {
        kind: "Weapon".into(),
        tier: 1,
        entries: vec![PoolEntry {
            class: 7,
            weight: 1,
            heritage: None,
            weapon_type: Some("Sword".into()),
            armor_type: None,
            spell_code: None,
            script: None,
        }],
    }];
    // Its damage script is by skill, which it hasn't; its offense and defense script is by type.
    let found = crate::refs::loot_scripts(&c);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("loot-pool 1 weapon entry[0]: class 7 is made with "));
    // The script its entry names is made whatever its skill; a short bow's is for no element.
    c.loot_pools[0].entries[0].script = Some("sword".into());
    assert!(crate::refs::loot_scripts(&c).is_empty());
    let mut bow = c.clone();
    bow.loot_pools[0].entries[0].weapon_type = Some("Bow".into());
    bow.loot_pools[0].entries[0].script = Some("bow_short".into());
    assert!(crate::refs::loot_scripts(&bow).is_empty());
    bow.weenies[0].weenie_properties_int = vec![WeeniePropertiesInt {
        r#type: 45,
        value: 16,
        ..WeeniePropertiesInt::default()
    }];
    assert_eq!(crate::refs::loot_scripts(&bow).len(), 1);
    c.loot_pools[0].entries[0].script = None;
    let sword = empyrean_content::loot_pools::weapon_type_of("Sword").expect("a weapon type");
    let names = melee_scripts(7, 0, false, sword);
    c.loot_mutations.extend(names.iter().map(|n| LootMutation {
        script: n.clone(),
        text: good.into(),
    }));
    assert!(
        crate::refs::loot_scripts(&c).is_empty(),
        "{:?}",
        crate::refs::loot_scripts(&c)
    );
}

/// How often a kind of a world's loot is for one heritage is a file by the kind, and reads back as
/// it was.
#[test]
fn whose_a_kind_of_loot_may_be_is_a_file_by_its_kind() {
    use empyrean_content::loot_pools::{HeritageDraw, LootHeritage};
    let c = WorldContent {
        loot_heritages: vec![LootHeritage {
            kind: "Weapon".into(),
            chance: 33,
            draws: ["Aluvian", "Sho"]
                .map(|heritage| HeritageDraw {
                    heritage: heritage.into(),
                    weight: 1,
                })
                .into(),
        }],
        ..WorldContent::default()
    };
    let files = write(&c, default_stamp()).expect("writes");
    assert!(
        files.contains_key("loot_heritage/weapon.toml"),
        "{:?}",
        files.keys()
    );
    let back = crate::files::read(&files).expect("reads");
    assert_eq!(back.loot_heritages, c.loot_heritages);
}

/// A world's own mutation script is a file by its name, and reads back as it was.
#[test]
fn a_worlds_own_mutation_script_is_a_file_by_its_name() {
    use empyrean_content::loot_pools::LootMutation;
    let c = WorldContent {
        loot_mutations: vec![LootMutation {
            script: "Casters.caster.txt".into(),
            text: "Caster Mutation #1:\nTier chances: 1\n".into(),
        }],
        ..WorldContent::default()
    };
    let files = write(&c, default_stamp()).expect("writes");
    assert!(
        files.contains_key("loot_mutation/casters.caster.txt.toml"),
        "{:?}",
        files.keys()
    );
    let back = crate::files::read(&files).expect("reads");
    assert_eq!(back.loot_mutations, c.loot_mutations);
}

/// A layer that removes a weenie a character may carry, or a spell, says in its `migrations.toml`
/// what it becomes: unsaid, it is the layer's error once its rows are written, and a warning until
/// then. A weenie stuck where it stands or a creature needs no word. An entry for anything else,
/// for what the world below lacks, or to what the layer's world lacks, is an error.
#[test]
fn a_layer_that_removes_what_characters_may_hold_says_what_it_becomes() {
    use crate::layers::{Folding, Layers, PatchLayer};
    use dereth_pack::lineage::{Migrate, MigrateTo};
    use empyrean_content::models::world::{Spell, WeeniePropertiesBool};
    let thing = |class: u32, item_type: i32, name: &str, stuck: bool| Weenie {
        class_id: class,
        class_name: name.to_lowercase().replace(' ', ""),
        r#type: 1,
        last_modified: default_stamp(),
        weenie_properties_int: vec![WeeniePropertiesInt {
            r#type: 1,
            value: item_type,
            ..Default::default()
        }],
        weenie_properties_bool: if stuck {
            vec![WeeniePropertiesBool {
                r#type: 1,
                value: true,
                ..Default::default()
            }]
        } else {
            Vec::new()
        },
        weenie_properties_string: vec![WeeniePropertiesString {
            r#type: 1,
            value: name.into(),
            ..Default::default()
        }],
        ..Weenie::default()
    };
    let c = WorldContent {
        weenies: vec![
            thing(4001, 0x1, "Old Sword", false),
            thing(4002, 0x80, "Town Sign", true),
            thing(4003, 0x10, "Drudge", false),
            thing(4004, 0x4000, "Old Key", false),
            thing(4005, 0x1, "New Sword", false),
        ],
        spells: [(1, "Old Spell"), (2, "New Spell")]
            .into_iter()
            .map(|(id, name)| Spell {
                id,
                name: name.into(),
                ..Spell::default()
            })
            .collect(),
        ..WorldContent::default()
    };
    let mut base = write(&c, default_stamp()).expect("written");
    base.remove(crate::files::META);
    let migrate = |line: usize, item: &str, to: MigrateTo| Migrate {
        item: item.into(),
        to,
        reason: "a reason".into(),
        at: dereth_pack::Loc::new(std::path::Path::new("migrations.toml"), line),
    };
    let removes = |id: &str, items: &str, written: bool, migrations: Vec<Migrate>| PatchLayer {
        id: id.into(),
        packs: vec![(
            "fixes".into(),
            BTreeMap::from([(
                "fixes.toml".into(),
                format!("[[remove]]\nitems = [{items}]\n"),
            )]),
        )],
        written,
        migrations,
        ..Default::default()
    };
    let layers = Layers {
        base,
        patches: vec![
            removes(
                "2000-01-written",
                r#""weenie 4001", "weenie 4002", "weenie 4003", "spell 1""#,
                true,
                vec![migrate(
                    1,
                    "weenie 4001",
                    MigrateTo::Item("weenie 4005".into()),
                )],
            ),
            removes("2000-02-unwritten", r#""weenie 4004""#, false, Vec::new()),
            PatchLayer {
                id: "2000-03-migrations-only".into(),
                written: true,
                migrations: vec![
                    migrate(
                        1,
                        "weenie 4001",
                        MigrateTo::Removed {
                            refund: BTreeMap::new(),
                        },
                    ),
                    migrate(
                        5,
                        "spawn 0x7A9B4001",
                        MigrateTo::Removed {
                            refund: BTreeMap::new(),
                        },
                    ),
                    migrate(9, "weenie 4005", MigrateTo::Item("weenie 4242".into())),
                    migrate(
                        11,
                        "skills individual",
                        MigrateTo::Item("skills consolidated".into()),
                    ),
                    migrate(
                        12,
                        "skills consolidated",
                        MigrateTo::Item("skills individual".into()),
                    ),
                    migrate(
                        13,
                        "spell 2",
                        MigrateTo::Removed {
                            refund: BTreeMap::from([("gems".to_owned(), 1)]),
                        },
                    ),
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let checks = Folding::new(layers, c.era, default_stamp())
        .expect("read")
        .check();
    assert_eq!(checks.len(), 4, "{checks:?}");
    assert_eq!(
        checks[1].problems,
        ["spell 1 (Old Spell): the layer removes what characters may hold, and its migrations.toml says nothing of it"]
    );
    assert!(checks[1].warnings.is_empty(), "{:?}", checks[1].warnings);
    assert!(checks[2].problems.is_empty(), "{:?}", checks[2].problems);
    assert_eq!(
        checks[2].warnings,
        ["weenie 4004 (Old Key): the layer removes what characters may hold, and its migrations.toml says nothing of it; not an error until the layer is written"]
    );
    assert_eq!(
        checks[3].problems,
        [
            "migrations.toml line 1: weenie 4001: the world below the layer doesn't have it",
            "migrations.toml line 5: spawn 0x7A9B4001: expected a weenie, a spell, a skill change or rooms",
            "migrations.toml line 9: weenie 4005 becomes weenie 4242, which the layer's world doesn't have",
            "migrations.toml line 12: skills consolidated: skills consolidated is not an original skill set",
            "migrations.toml line 13: spell 2: a refund is in pyreals, not gems",
        ]
    );
}

/// A checkpoint whose packs give one of its source's classes another number says what the source's
/// number becomes, for a character from a world of the source's data, though no month before it had
/// that number. A number neither has is still an error.
#[test]
fn a_checkpoint_says_what_its_sources_own_numbers_become() {
    use crate::layers::{snapshot_of, CheckpointLayer, Folding, Layers, PatchLayer};
    use dereth_pack::lineage::{Migrate, MigrateTo};
    let rows = |classes: &[u32]| {
        let c = WorldContent {
            weenies: classes
                .iter()
                .map(|&class_id| Weenie {
                    class_id,
                    class_name: format!("rib{class_id}"),
                    r#type: 1,
                    last_modified: default_stamp(),
                    ..Weenie::default()
                })
                .collect(),
            ..WorldContent::default()
        };
        let mut files = write(&c, default_stamp()).expect("written");
        files.remove(crate::files::META);
        files
    };
    let renumbers = |line: usize, item: &str| Migrate {
        item: item.into(),
        to: MigrateTo::Item("weenie 35753".into()),
        reason: "a reason".into(),
        at: dereth_pack::Loc::new(std::path::Path::new("migrations.toml"), line),
    };
    let (snapshot, kinds) = snapshot_of(&rows(&[35753, 87365])).expect("read");
    let layers = Layers {
        base: rows(&[35753]),
        patches: vec![PatchLayer {
            id: "2014-05-may-patch".into(),
            packs: vec![(
                "numbers".into(),
                BTreeMap::from([(
                    "remove.toml".into(),
                    "[[remove]]\nitems = [\"weenie 87365\"]\n".into(),
                )]),
            )],
            checkpoint: Some(Box::new(CheckpointLayer {
                snapshot,
                kinds,
                drift: Vec::new(),
            })),
            written: true,
            migrations: vec![renumbers(1, "weenie 87365"), renumbers(5, "weenie 87366")],
            ..Default::default()
        }],
        ..Default::default()
    };
    let checks = Folding::new(layers, empyrean_common::era::EraId::Eor, default_stamp())
        .expect("read")
        .check();
    assert_eq!(
        checks[1].problems,
        ["migrations.toml line 5: weenie 87366: the world below the layer doesn't have it"]
    );
}

/// A pack built at a layer carries each layer's migrations up to it that says any, in lineage
/// order, read from the world's files; a refund in anything but pyreals is refused.
#[test]
fn a_pack_at_a_layer_carries_the_migrations_up_to_it() {
    use empyrean_content::world_migrations::{Held, LayerMigrations, Migration, Month};
    let dir = std::env::temp_dir().join(format!("world-db-migrations-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut base = write(&sample(), default_stamp()).expect("written");
    base.insert(
        "pack.toml".into(),
        "name = \"base\"\nversion = \"0.1.0\"\n".into(),
    );
    crate::write_dir(&dir.join("base"), &base).expect("base written");
    let ids = ["1999-12-first", "2000-01-second", "2000-02-third"];
    for (n, id) in ids.iter().enumerate() {
        let patch = dir.join("patches").join(id);
        std::fs::create_dir_all(&patch).expect("patch folder");
        let after = if n == 0 { "" } else { ids[n - 1] };
        std::fs::write(
            patch.join("patch.toml"),
            format!("id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-01\"\nafter = \"{after}\"\npacks = []\n", &id[..7]),
        )
        .expect("patch.toml");
    }
    let migrations = |id: &str, text: &str| {
        std::fs::write(dir.join("patches").join(id).join("migrations.toml"), text)
            .expect("migrations.toml");
    };
    migrations(
        ids[1],
        "[[migrate]]\nitem = \"weenie 509\"\nremove = true\nrefund = { pyreals = 250 }\nreason = \"gone\"\n\n[[migrate]]\nitem = \"spell 3\"\nto = \"spell 4\"\nreason = \"renamed\"\n",
    );
    let world_toml = dir.join("world.toml");
    std::fs::write(
        &world_toml,
        format!(
            "format_version = 1\ngame = \"ac1\"\npacks = [\"base\"]\nlineage = [{}]\n[ids]\nclasses = [1000000, 1999999]\n",
            ids.map(|id| format!("\"{id}\"")).join(", ")
        ),
    )
    .expect("world.toml");
    let at = |layer: &str| crate::world::migrations_at(&world_toml, layer);
    let first = at(ids[0]);
    let third = at(ids[2]);
    migrations(
        ids[2],
        "[[migrate]]\nitem = \"skills individual\"\nto = \"skills consolidated\"\nreason = \"new weapons\"\n",
    );
    let too_early = at(ids[2]);
    std::fs::write(
        dir.join("patches").join(ids[2]).join("features.toml"),
        "features_on = [\"consolidated_weapon_skills\"]\n",
    )
    .expect("features");
    let with_skills = at(ids[2]);
    migrations(
        ids[2],
        "[[migrate]]\nitem = \"skills individual\"\nremove = true\nreason = \"gone\"\n",
    );
    let invalid_skills = at(ids[2]);
    let bonus = "[[migrate]]\nitem = \"skills specialization-xp\"\nto = \"skills specialization-ranks\"\nreason = \"new bonus\"\n";
    migrations(ids[2], bonus);
    let features = dir.join("patches").join(ids[2]).join("features.toml");
    let setting = " = [\"creation_skill_bonus_as_experience\"]\n";
    std::fs::write(&features, format!("features_on{setting}")).expect("on");
    let wrong_direction = at(ids[2]);
    std::fs::write(&features, format!("features_off{setting}")).expect("off");
    let bonuses = at(ids[2]);
    migrations(
        ids[2],
        "[[migrate]]\nitem = \"weenie 509\"\nremove = true\nrefund = { gems = 1 }\nreason = \"gone\"\n",
    );
    let bad = at(ids[2]);
    migrations(ids[2], bonus);
    migrations(ids[1], bonus);
    std::fs::write(
        dir.join("patches").join(ids[1]).join("features.toml"),
        format!("features_off{setting}"),
    )
    .expect("same switch");
    let duplicate = at(ids[2]);
    let old = "[[migrate]]\nitem = \"rooms 78030100-78030102\"\nto = \"rooms 79030100-79030102 shift 0 -20 0\"\nreason = \"moved\"\n";
    migrations(ids[1], old);
    let rooms = at(ids[1]);
    let extra = "[[migrate]]\nitem = \"rooms 78030101\"\nto = \"rooms 79030100 at 1 2 3\"\nreason = \"gone\"\n";
    migrations(ids[1], &format!("{old}{extra}"));
    let overlap = at(ids[1]);
    let _ = std::fs::remove_dir_all(&dir);
    // Each layer that changes anything is named, with its lines or none; the first changes nothing.
    // A base whose world file gives no date is no month.
    let base = LayerMigrations {
        layer: "base".into(),
        month: None,
        migrations: Vec::new(),
        forget: Vec::new(),
    };
    assert_eq!(first.expect("read"), std::slice::from_ref(&base));
    assert!(too_early
        .unwrap_err()
        .contains("consolidated_weapon_skills"));
    let skills = with_skills.expect("read skill change");
    let change = &skills[2].migrations[0];
    assert_eq!(change.item.to_string(), "skills individual");
    assert_eq!(change.to.unwrap().to_string(), "skills consolidated");
    assert!(invalid_skills
        .unwrap_err()
        .contains("skills individual can only become skills consolidated"));
    assert!(wrong_direction
        .unwrap_err()
        .contains("creation_skill_bonus_as_experience in features_off"));
    assert_eq!(
        bonuses.expect("off switch")[2].migrations[0].item,
        Held::SpecializationXp
    );
    assert!(duplicate.unwrap_err().contains("migrated twice"));
    let read_rooms = rooms.expect("rooms");
    assert_eq!(
        read_rooms[1].migrations[0].to.unwrap().to_string(),
        "rooms 79030100-79030102 shift 0 -20 0"
    );
    assert!(overlap.unwrap_err().contains("overlap"));
    assert_eq!(
        third.expect("read")[1..],
        [LayerMigrations {
            layer: ids[1].into(),
            month: Some(Month {
                title: ids[1].into(),
                date: "2000-01-01".into(),
            }),
            migrations: vec![
                Migration {
                    item: Held::Weenie(509),
                    to: None,
                    refund_pyreals: 250,
                    reason: "gone".into(),
                },
                Migration {
                    item: Held::Spell(3),
                    to: Some(Held::Spell(4)),
                    refund_pyreals: 0,
                    reason: "renamed".into(),
                },
            ],
            forget: Vec::new(),
        }]
    );
    assert_eq!(
        bad.expect_err("refused"),
        "2000-02-third: migrations.toml line 1: weenie 509: a refund is in pyreals, not gems"
    );
}

/// Behaviour: none (tooling: who folds the rows by the schema folds them as the server's tools do)
#[test]
fn the_schema_calls_a_map_what_folds_key_by_key_and_nothing_else() {
    let rows = crate::schema::rows();
    let mut mapped = 0;
    for (kind, described) in rows.as_object().unwrap() {
        let named = |of: &str| {
            let of = described.get(of).and_then(serde_json::Value::as_object);
            of.into_iter().flatten().map(|(name, _)| name.as_str())
        };
        let mut said: Vec<&str> = named("maps").chain(named("tables")).collect();
        let mut folds = crate::layers::maps_of(kind).to_vec();
        said.sort_unstable();
        folds.sort_unstable();
        assert_eq!(said, folds, "{kind}");
        mapped += usize::from(!folds.is_empty());
    }
    assert_eq!(mapped, 3, "the weenies, the rules and the loot policy");
}

/// How likely things are is said by parts the rows have.
#[test]
fn chances_and_rolls_are_of_fields_there_are() {
    let rows = crate::schema::rows();
    let odds = crate::meaning::odds();
    let mut lists = 0;
    for (kind, all) in odds.as_object().unwrap() {
        for (list, says) in all.as_object().unwrap() {
            let has = &rows[kind]["lists"][list]["fields"];
            let one = ["in", "starts", "holds", "goes_on", "makes"].map(|k| says[k].as_str());
            let with = says["with"].as_array().into_iter().flatten();
            let when = says["when"].as_array().into_iter().flatten();
            let parts = one.into_iter().flatten();
            let parts = parts.chain(with.filter_map(|p| p.as_str()));
            for part in parts.chain(when.filter_map(|t| t["field"].as_str())) {
                assert!(has.get(part).is_some(), "{kind}.{list} has no {part}");
            }
            lists += 1;
        }
    }
    assert_eq!(lists, 7);
    let rolls = crate::meaning::rolled();
    for (kind, says) in rolls.as_object().unwrap() {
        for one in says["gives"].as_array().into_iter().flatten() {
            for part in ["chance", "least", "most"].map(|k| one[k].as_str().unwrap()) {
                let has = rows[kind]["fields"].get(part).is_some();
                assert!(has, "{kind} has no {part}");
            }
        }
        if let Some(after) = says["after"].as_str() {
            assert!(rolls.get(after).is_some() && rows.get(after).is_some());
        }
    }
}
