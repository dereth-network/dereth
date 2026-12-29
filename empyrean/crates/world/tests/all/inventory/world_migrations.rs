//! Divergence: V-layer-migrations
//! A character entering the world has every line of its world's layers it hasn't had applied, in
//! order, to what it holds and to its spellbook: a thing that becomes another is made anew as it
//! (in the pack, keeping its stack up to the new class's most and its enchantments), a thing taken
//! away is refunded in pyreals for each one of a stack, and a spell becomes the new spell on its
//! spell bars too. A line is applied once, however its file changes, and one added later to a
//! layer the character has had still reaches it. Saved places move past the layers after the one
//! it last entered.
//! Fixture: synthetic weenies and migrations in memory, isolated world state.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use empyrean_common::clock::ClockSnapshot;
use empyrean_common::dotnet::datetime::DotNetDateTime;
use empyrean_content::models::world::Weenie as ContentWeenie;
use empyrean_content::world_migrations::{Held, LayerMigrations, Migration};
use empyrean_content::MemContent;
use empyrean_dat::file_types::LandblockInfo;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::{EquipMask, PropertyDataId, PropertyInt, PropertyString, WeenieType};
use empyrean_entity::enums::{
    HeritageGroup, PropertyBool, Skill, SkillAdvancementClass as Sac, WeaponType,
};
use empyrean_entity::models::PropertiesEnchantmentRegistry;
use empyrean_entity::ObjectGuid;
use empyrean_net::SessionId;
use empyrean_store::models::shard::{Character, CharacterPropertiesSpellBar};
use empyrean_testkit::EmptyShard;
use empyrean_world::dispatch::Class;
use empyrean_world::managers::guid_manager;
use empyrean_world::network::game_messages::game_message::{start_capture, take_sent};
use empyrean_world::sessions::SessionData;
use empyrean_world::world_objects::player_skills;
use empyrean_world::world_objects::world_object::{CtorEnv, WorldObject};
use empyrean_world::world_objects::{
    container, creature_equipment, player_inventory, player_migrations, player_spells,
};
use empyrean_world::World;

const PLAYER: u32 = 1;
const SIDE: u32 = 2;
const COIN: u32 = 3;
const OLD_SWORD: u32 = 4;
const NEW_SWORD: u32 = 5;
const APPLE: u32 = 6;
const PIE: u32 = 7;
const GEM: u32 = 8;
const CHARM: u32 = 9;
/// An apple under another number.
const OTHER_APPLE: u32 = 12;
const NOTHING: [&str; 0] = [];
const S: SessionId = SessionId {
    client_id: 1,
    generation: 1,
};

fn thing(class: u32, name: &str, weenie_type: WeenieType) -> ContentWeenie {
    ContentWeenie::new(class, &name.to_lowercase(), weenie_type)
        .with_string(PropertyString::Name, name)
        .with_int(PropertyInt::EncumbranceVal, 1)
}

fn sword(class: u32, name: &str) -> ContentWeenie {
    thing(class, name, WeenieType::MeleeWeapon).with_int(
        PropertyInt::ValidLocations,
        i32::try_from(EquipMask::MeleeWeapon.0).unwrap(),
    )
}

fn stack(class: u32, name: &str, most: i32) -> ContentWeenie {
    thing(class, name, WeenieType::Food)
        .with_int(PropertyInt::MaxStackSize, most)
        .with_int(PropertyInt::StackSize, 1)
}

fn migrate(item: Held, to: Option<Held>, refund_pyreals: u64, reason: &str) -> Migration {
    Migration {
        item,
        to,
        refund_pyreals,
        reason: reason.into(),
    }
}

/// The world's two migrating layers: the first renames the sword and turns apples into pies;
/// the second takes the gems away for 100 pyreals each, renames spell 10 and takes spell 12.
fn layers() -> [LayerMigrations; 2] {
    [
        LayerMigrations {
            layer: "2000-01-first".into(),
            month: None,
            migrations: vec![
                migrate(
                    Held::Weenie(OLD_SWORD),
                    Some(Held::Weenie(NEW_SWORD)),
                    0,
                    "the old swords are new",
                ),
                migrate(
                    Held::Weenie(APPLE),
                    Some(Held::Weenie(PIE)),
                    0,
                    "apples are pies",
                ),
            ],
            forget: Vec::new(),
        },
        LayerMigrations {
            layer: "2000-02-second".into(),
            month: None,
            migrations: vec![
                migrate(Held::Weenie(GEM), None, 100, "gems are gone"),
                migrate(Held::Spell(10), Some(Held::Spell(11)), 0, "spell 10 is 11"),
                migrate(Held::Spell(12), None, 0, "spell 12 is gone"),
            ],
            forget: Vec::new(),
        },
    ]
}

fn world(migrations: &[LayerMigrations]) -> World {
    world_with_rooms(migrations, &[])
}

/// [`world`], each block of `rooms` having that many rooms.
fn world_with_rooms(migrations: &[LayerMigrations], rooms: &[(u32, u32)]) -> World {
    let now = ClockSnapshot {
        portal_year_ticks: 1000.0,
        unix_time: 1_767_225_600.0,
        utc: DotNetDateTime::new(2026, 1, 1),
        monotonic: Duration::ZERO,
    };
    let mut w = World::new(
        now,
        rooms
            .iter()
            .fold(
                empyrean_testkit::dats::with_stat_tables(FakeDats::new()),
                |dats, &(block, num_cells)| {
                    let id = block << 16 | 0xFFFE;
                    dats.with_cell(
                        id,
                        LandblockInfo {
                            id: dereth_primitives::DataId(id),
                            num_cells,
                            objects: Vec::new(),
                            pack_mask: 0,
                            buildings: Vec::new(),
                            restrictions: None,
                        },
                    )
                },
            )
            .with_xp_table(empyrean_dat::fake::sample::xp_table())
            .build()
            .expect("fake dats"),
    );
    w.content = Arc::new(content(migrations));
    guid_manager::initialize(&mut w, &mut EmptyShard);
    w
}

/// The test's classes, with `migrations`.
fn content(migrations: &[LayerMigrations]) -> MemContent {
    let mut content = MemContent::new()
        .weenie(
            ContentWeenie::new(PLAYER, "human", WeenieType::Creature)
                .with_did(PropertyDataId::CombatTable, 0x3000_0000)
                .with_int(PropertyInt::ItemsCapacity, 102)
                .with_int(PropertyInt::ContainersCapacity, 7),
        )
        .weenie(thing(SIDE, "Sack", WeenieType::Container).with_int(PropertyInt::ItemsCapacity, 24))
        .weenie(
            ContentWeenie::new(COIN, "coinstack", WeenieType::Coin)
                .with_string(PropertyString::Name, "Pyreal")
                .with_int(PropertyInt::MaxStackSize, 25_000)
                .with_int(PropertyInt::StackSize, 1)
                .with_int(PropertyInt::StackUnitValue, 1),
        )
        .weenie(sword(OLD_SWORD, "Old Sword"))
        .weenie(sword(NEW_SWORD, "New Sword"))
        .weenie(stack(APPLE, "Apple", 100))
        .weenie(stack(OTHER_APPLE, "Apple", 100))
        .weenie(stack(PIE, "Pie", 10))
        .weenie(stack(GEM, "Gem", 50))
        .weenie(stack(CHARM, "Charm", 50));
    for l in migrations {
        content = content.migrations(l.clone());
    }
    content
}

/// What a character keeps once it has entered `layers`' world: the last of them, and each line.
fn record(layers: &[LayerMigrations]) -> String {
    let lines: BTreeMap<&str, BTreeSet<String>> = layers
        .iter()
        .map(|l| {
            let things = l.migrations.iter().map(|m| m.item);
            let things = things.filter(|t| !matches!(t, Held::Rooms(_)));
            (l.layer.as_str(), things.map(|t| t.to_string()).collect())
        })
        .filter(|(_, things): &(_, BTreeSet<_>)| !things.is_empty())
        .collect();
    let at = &layers.last().expect("a layer").layer;
    serde_json::json!({ "at": at, "lines": lines }).to_string()
}

/// `layers` up to the one named `last`.
fn until<'a>(layers: &'a [LayerMigrations], last: &str) -> &'a [LayerMigrations] {
    let n = layers.iter().position(|l| l.layer == last);
    &layers[..=n.expect("the layer")]
}

fn spawn(w: &mut World, class: u32) -> ObjectGuid {
    let weenie = w.content.get_cached_weenie(class).expect("test weenie");
    let guid = guid_manager::new_dynamic_guid(w);
    let o = CtorEnv::with_world(w, |env| {
        empyrean_world::factories::world_object_factory::create_world_object(
            env,
            Some(weenie),
            guid,
        )
    })
    .expect("constructible");
    assert!(w.objects.insert(o).is_ok());
    guid
}

fn obj(w: &World, g: ObjectGuid) -> &WorldObject {
    w.objects.get(g).expect("live object")
}

fn character(w: &World, player: ObjectGuid) -> &Character {
    obj(w, player)
        .player
        .as_ref()
        .and_then(|p| p.player.character.as_ref())
        .expect("a character")
}

/// A player who wields an enchanted old sword and holds 25 apples in a sack, 3 gems in its pack
/// and spells 10 and 12, both on its first spell bar; it last entered its world at `recorded`.
fn player(w: &mut World, recorded: Option<&str>) -> ObjectGuid {
    let recorded = recorded.map(|id| record(until(&w.content.get_world_migrations(), id)));
    let weenie = w.content.get_cached_weenie(PLAYER).expect("test weenie");
    let guid = ObjectGuid::new(0x5000_0001);
    let mut o = CtorEnv::with_world(w, |env| {
        empyrean_world::world_objects::player::player_from_weenie(
            env,
            Class::Player,
            weenie,
            guid,
            1,
        )
    });
    o.player.as_mut().expect("a player").player.character = Some(Character {
        id: guid.full(),
        name: "Migrant".into(),
        world_migrated: recorded,
        character_properties_spell_bar: [(1, 10), (2, 12)]
            .into_iter()
            .map(|(index, spell_id)| CharacterPropertiesSpellBar {
                character_id: guid.full(),
                spell_bar_number: 1,
                spell_bar_index: index,
                spell_id,
            })
            .collect(),
        ..Default::default()
    });
    assert!(w.objects.insert(o).is_ok());
    w.sessions.insert(
        S,
        SessionData {
            player: Some(guid),
            ..SessionData::default()
        },
    );
    let sword = spawn(w, OLD_SWORD);
    w.objects
        .get_mut(sword)
        .expect("live")
        .biota
        .properties_enchantment_registry = Some(vec![PropertiesEnchantmentRegistry {
        spell_id: 99,
        ..Default::default()
    }]);
    assert!(creature_equipment::try_equip_object(
        w,
        guid,
        sword,
        EquipMask::MeleeWeapon
    ));
    let sack = spawn(w, SIDE);
    assert!(container::try_add_to_inventory(
        w, guid, sack, 0, false, false
    ));
    let apples = spawn(w, APPLE);
    w.objects
        .get_mut(apples)
        .expect("live")
        .set_stack_size(Some(25));
    assert!(container::try_add_to_inventory(
        w, sack, apples, 0, false, false
    ));
    let gems = spawn(w, GEM);
    w.objects
        .get_mut(gems)
        .expect("live")
        .set_stack_size(Some(3));
    assert!(container::try_add_to_inventory(
        w, guid, gems, 0, false, false
    ));
    for spell in [10, 12] {
        player_spells::add_known_spell(w, guid, spell);
    }
    guid
}

/// What the player holds: each class with its stack and whether it is wielded, in class order.
fn held(w: &World, player: ObjectGuid) -> Vec<(u32, i32, bool)> {
    let mut out: Vec<(u32, i32, bool)> = player_inventory::get_all_possessions(w, player)
        .into_iter()
        .map(|g| {
            let o = obj(w, g);
            (
                o.weenie_class_id(),
                o.stack_size().unwrap_or(1),
                o.wielder_id().is_some(),
            )
        })
        .collect();
    out.sort_unstable();
    out
}

/// The system-chat lines (`0xF7E0`) the player was sent.
fn chat_lines() -> Vec<String> {
    take_sent()
        .into_iter()
        .filter_map(|(_, _, b)| {
            let word = u32::from_le_bytes(b.get(0..4)?.try_into().ok()?);
            (word == 0xF7E0).then(|| {
                let len = usize::from(u16::from_le_bytes(b[4..6].try_into().unwrap()));
                String::from_utf8_lossy(&b[6..6 + len]).into_owned()
            })
        })
        .collect()
}

fn spells(w: &World, player: ObjectGuid) -> Vec<u32> {
    (10..=12)
        .filter(|&s| player_spells::spell_is_known(w, player, s))
        .collect()
}

fn spell_bar(w: &World, player: ObjectGuid) -> Vec<(u32, u32)> {
    character(w, player)
        .character_properties_spell_bar
        .iter()
        .map(|e| (e.spell_bar_index, e.spell_id))
        .collect()
}

fn training_world(heritage: HeritageGroup, logins: i32) -> (World, ObjectGuid) {
    let transition = LayerMigrations {
        layer: "2012-02-weapons".into(),
        month: None,
        migrations: vec![migrate(
            Held::IndividualSkills,
            Some(Held::ConsolidatedSkills),
            0,
            "New weapon skills.",
        )],
        forget: Vec::new(),
    };
    let mut w = world(&[transition]);
    let p = player(&mut w, None);
    let o = w.objects.get_mut(p).unwrap();
    o.player
        .as_mut()
        .unwrap()
        .player
        .character
        .as_mut()
        .unwrap()
        .total_logins = logins;
    o.set_heritage_group(heritage);
    o.set_total_skill_credits(Some(65));
    o.set_available_skill_credits(Some(3));
    o.set_available_experience(Some(555));
    o.set_total_experience(Some(50000));
    (w, p)
}

fn investment(w: &mut World, p: ObjectGuid, skill: Skill, class: Sac, xp: u32) {
    let o = w.objects.get_mut(p).unwrap();
    let s = o.get_creature_skill(skill, true).unwrap();
    s.set_advancement_class(o, class);
    s.set_ranks(o, 7);
    s.set_init_level(o, 5);
    s.set_experience_spent(o, xp);
}

fn training(o: &WorldObject, skill: Skill) -> (Sac, u32, u16, u32) {
    let s = o.biota.get_skill(skill).unwrap();
    (s.sac, s.pp, s.level_from_pp, s.init_level)
}

#[test]
fn the_weapon_change_refunds_paid_training_and_experience_once_and_keeps_other_skills() {
    let (mut w, p) = training_world(HeritageGroup::Aluvian, 3);
    for (id, class, xp) in [
        (Skill::Dagger, Sac::Trained, 10),
        (Skill::Sword, Sac::Specialized, 20),
        (Skill::Crossbow, Sac::Trained, 30),
        (Skill::AssessPerson, Sac::Specialized, 40),
        (Skill::ArcaneLore, Sac::Specialized, 50),
        (Skill::Gearcraft, Sac::Specialized, 60),
        (Skill::TwoHandedCombat, Sac::Trained, 70),
        (Skill::Healing, Sac::Specialized, 80),
    ] {
        investment(&mut w, p, id, class, xp);
    }
    start_capture();
    player_migrations::migrate_on_login(&mut w, p);
    let lines = chat_lines();
    assert!(
        lines
            .iter()
            .any(|s| s.contains("New weapon skills.") && s.contains("110")),
        "{lines:?}"
    );
    for _ in 0..2 {
        let o = obj(&w, p);
        // Sword to Heavy returns four credits. Crossbow to Missile breaks even.
        // Assess Person returns two, Arcane Lore four, Gearcraft two, plus two at creation.
        assert_eq!(o.available_skill_credits(), Some(17));
        assert_eq!(o.total_skill_credits(), Some(67));
        assert_eq!(o.available_experience(), Some(665));
        assert_eq!(o.total_experience(), Some(50000));
        for skill in [
            Skill::Dagger,
            Skill::Sword,
            Skill::Crossbow,
            Skill::Gearcraft,
        ] {
            assert_eq!(training(o, skill), (Sac::Inactive, 0, 0, 0));
        }
        assert_eq!(training(o, Skill::AssessPerson), (Sac::Untrained, 0, 0, 0));
        assert_eq!(
            training(o, Skill::HeavyWeapons),
            (Sac::Specialized, 20, 7, 5)
        );
        assert_eq!(training(o, Skill::MissileWeapons), (Sac::Trained, 30, 7, 5));
        assert_eq!(training(o, Skill::ArcaneLore), (Sac::Specialized, 50, 7, 5));
        assert_eq!(
            training(o, Skill::TwoHandedCombat),
            (Sac::Trained, 70, 7, 5)
        );
        assert_eq!(training(o, Skill::Healing), (Sac::Specialized, 80, 7, 5));
        assert_eq!(o.melee_mastery(), WeaponType::Dagger.0);
        assert_eq!(o.ranged_mastery(), WeaponType::Bow.0);
        for flag in [
            PropertyBool::SkillTemplesTimerReset,
            PropertyBool::FreeSkillResetRenewed,
            PropertyBool::FreeAttributeResetRenewed,
        ] {
            assert_eq!(o.get_property(flag), Some(true));
        }
        assert_eq!(
            character(&w, p).world_migrated,
            Some(record(until(
                &w.content.get_world_migrations(),
                "2012-02-weapons"
            )))
        );
        start_capture();
        player_migrations::migrate_on_login(&mut w, p);
        assert!(chat_lines().is_empty());
    }
    assert!(!player_skills::handle_action_train_skill(
        &mut w,
        p,
        Skill::Dagger,
        0
    ));
}

#[test]
fn free_heritage_training_returns_only_the_paid_upgrade_and_grants_arcane_lore() {
    for (heritage, skill, upgrade) in [
        (HeritageGroup::Aluvian, Skill::Dagger, 4),
        (HeritageGroup::Gharundim, Skill::Staff, 4),
        (HeritageGroup::Sho, Skill::UnarmedCombat, 6),
        (HeritageGroup::Gearknight, Skill::Mace, 6),
        (HeritageGroup::Undead, Skill::Alchemy, 6),
        (HeritageGroup::Shadowbound, Skill::Deception, 0),
        (HeritageGroup::Tumerok, Skill::AssessCreature, 0),
    ] {
        let (mut w, p) = training_world(heritage, 2);
        investment(&mut w, p, skill, Sac::Specialized, 72);
        player_migrations::migrate_on_login(&mut w, p);
        let o = obj(&w, p);
        assert_eq!(
            o.available_skill_credits(),
            Some(5 + upgrade),
            "{heritage:?}"
        );
        assert_eq!(o.available_experience(), Some(627));
        for id in [
            Skill::HeavyWeapons,
            Skill::LightWeapons,
            Skill::FinesseWeapons,
        ] {
            assert!(!o.biota.get_skill(id).is_some_and(|s| s.sac >= Sac::Trained));
        }
        assert_eq!(training(o, Skill::ArcaneLore), (Sac::Trained, 0, 0, 0));
    }
}

/// A character on its heritage's second set, whose world's rows still give it: `set`'s skills, each
/// with what specializing it costs.
fn on_the_second_set(heritage: HeritageGroup, set: &[(&str, i32)]) -> (World, ObjectGuid) {
    let (mut w, p) = training_world(heritage, 3);
    let mut cg = empyrean_dat::fake::sample::char_gen();
    let key = u32::try_from(heritage.0).unwrap();
    let group = cg.heritage_groups.remove(&1).unwrap();
    cg.heritage_groups.insert(key, group);
    cg.heritage_order = vec![key];
    let names = [
        ("Assess Creature", Skill::AssessCreature),
        ("Assess Person", Skill::AssessPerson),
        ("Armor Tinkering", Skill::ArmorTinkering),
        ("Loyalty", Skill::Loyalty),
        ("Alchemy", Skill::Alchemy),
        ("Arcane Lore", Skill::ArcaneLore),
    ];
    let mut table = empyrean_dat::fake::sample::skill_table();
    for (name, skill) in names {
        let mut row = table.skills[&6].clone();
        row.name = name.into();
        table.skills.insert(skill.0.cast_unsigned(), row);
    }
    w.dats = empyrean_testkit::dats::with_stat_tables(FakeDats::new())
        .with_char_gen(cg)
        .with_skill_table(table)
        .with_xp_table(empyrean_dat::fake::sample::xp_table())
        .build()
        .unwrap();
    let rows = set
        .iter()
        .map(|(name, specialized)| {
            format!(
                "[[heritage-skill]]\nheritage = \"Aluvian\"\nskill = \"{name}\"\ntrained_cost = 0\n\
                 specialized_cost = {specialized}\nsecond = true\n"
            )
        })
        .collect();
    let may = LayerMigrations {
        layer: "2014-05-may".into(),
        month: None,
        migrations: vec![migrate(Held::Weenie(GEM), None, 0, "gems are gone")],
        forget: Vec::new(),
    };
    let february = w.content.get_world_migrations()[0].clone();
    w.content = Arc::new(content(&[february, may]).table_rows(
        empyrean_content::world_tables::TableRows {
            layer: "2010-09-plans-within-plans".into(),
            file: "heritages.toml".into(),
            rows,
        },
    ));
    w.objects
        .get_mut(p)
        .unwrap()
        .set_property(PropertyInt::AlternateRacialSkills, 1);
    (w, p)
}

/// Divergence: V-second-heritage-skills
/// The later world's skill table no longer names the weapon skills, and its rows still do.
#[test]
fn a_character_on_the_second_set_has_that_sets_skills_taken_back_and_the_first_sets_refunded() {
    type Row = (Skill, Sac);
    type Given = &'static [(&'static str, i32)];
    type Case = (HeritageGroup, Given, &'static [Row], i32, &'static [Row]);
    // The skills it has; the credits it ends with beyond the 3 it had and the 2 all are given; and
    // what it is left trained in, with Arcane Lore, which is free for everyone.
    let cases: [Case; 7] = [
        // Dagger was bought: its 4 credits pay for Finesse Weapons.
        (
            HeritageGroup::Aluvian,
            &[("Assess Creature", 0)],
            &[
                (Skill::AssessCreature, Sac::Specialized),
                (Skill::Dagger, Sac::Trained),
                (Skill::AssessPerson, Sac::Specialized),
            ],
            0,
            &[
                (Skill::FinesseWeapons, Sac::Trained),
                (Skill::AssessPerson, Sac::Specialized),
                (Skill::AssessCreature, Sac::Untrained),
            ],
        ),
        // Thrown Weapons was free: only its specialization returns credits.
        (
            HeritageGroup::Gharundim,
            &[("Thrown Weapons", 6)],
            &[(Skill::ThrownWeapon, Sac::Specialized)],
            6,
            &[],
        ),
        (
            HeritageGroup::Viamontian,
            &[("Mace", 6)],
            &[
                (Skill::Mace, Sac::Trained),
                (Skill::ArmorTinkering, Sac::Trained),
                (Skill::Loyalty, Sac::Specialized),
            ],
            0,
            &[
                (Skill::ArmorTinkering, Sac::Trained),
                (Skill::Loyalty, Sac::Specialized),
            ],
        ),
        (
            HeritageGroup::Gearknight,
            &[("Armor Tinkering", 999), ("Loyalty", 0)],
            &[
                (Skill::ArmorTinkering, Sac::Trained),
                (Skill::Loyalty, Sac::Specialized),
            ],
            0,
            &[
                (Skill::ArmorTinkering, Sac::Untrained),
                (Skill::Loyalty, Sac::Trained),
            ],
        ),
        (
            HeritageGroup::Tumerok,
            &[("Spear", 4), ("Assess Person", 2)],
            &[
                (Skill::Spear, Sac::Specialized),
                (Skill::AssessPerson, Sac::Specialized),
            ],
            6,
            &[(Skill::AssessPerson, Sac::Untrained)],
        ),
        (
            HeritageGroup::Undead,
            &[("Arcane Lore", 0)],
            &[(Skill::ArcaneLore, Sac::Specialized)],
            0,
            &[],
        ),
        // Arcane Lore was bought for 4, and is free now.
        (
            HeritageGroup::Empyrean,
            &[("Alchemy", 6)],
            &[
                (Skill::Alchemy, Sac::Specialized),
                (Skill::ArcaneLore, Sac::Trained),
            ],
            10,
            &[(Skill::Alchemy, Sac::Untrained)],
        ),
    ];
    for (heritage, set, had, credits, left) in cases {
        let (mut w, p) = on_the_second_set(heritage, set);
        for &(skill, class) in had {
            investment(&mut w, p, skill, class, 10);
        }
        player_migrations::migrate_on_login(&mut w, p);
        for _ in 0..2 {
            let o = obj(&w, p);
            assert_eq!(
                o.available_skill_credits(),
                Some(5 + credits),
                "{heritage:?}"
            );
            for &(skill, class) in left {
                assert_eq!(training(o, skill).0, class, "{heritage:?} {skill:?}");
            }
            assert_eq!(training(o, Skill::ArcaneLore).0, Sac::Trained);
            // Nothing earned is lost: it is free to spend, or still in a skill.
            let kept: u32 = Skill::ALL
                .iter()
                .filter_map(|s| o.biota.get_skill(*s))
                .map(|s| s.pp)
                .sum();
            assert_eq!(
                o.available_experience().unwrap() + i64::from(kept),
                555 + 10 * i64::try_from(had.len()).unwrap(),
                "{heritage:?}"
            );
            assert_eq!(o.get_property(PropertyInt::AlternateRacialSkills), None);
            // On to May 2014, whose own line it has had too.
            assert!(!classes(&w, p).contains(&GEM));
            player_migrations::migrate_on_login(&mut w, p);
        }
    }
}

#[test]
fn only_one_paid_melee_skill_survives_in_heavy_finesse_light_order_and_missiles_are_separate() {
    for (skills, chosen, cost) in [
        (
            &[Skill::Axe, Skill::Dagger, Skill::Sword][..],
            Skill::HeavyWeapons,
            6,
        ),
        (&[Skill::Axe, Skill::Dagger][..], Skill::FinesseWeapons, 4),
        (&[Skill::Axe][..], Skill::LightWeapons, 4),
    ] {
        let (mut w, p) = training_world(HeritageGroup::Gharundim, 3);
        let mut paid = 0;
        let mut xp = 0;
        for &id in skills {
            let price = match id {
                Skill::Axe => 6,
                Skill::Dagger => 4,
                _ => 8,
            };
            paid += price;
            xp += price * 10;
            investment(
                &mut w,
                p,
                id,
                Sac::Trained,
                u32::try_from(price * 10).unwrap(),
            );
        }
        investment(&mut w, p, Skill::Bow, Sac::Trained, 700);
        investment(&mut w, p, Skill::ThrownWeapon, Sac::Specialized, 330);
        player_migrations::migrate_on_login(&mut w, p);
        let o = obj(&w, p);
        let kept = match chosen {
            Skill::HeavyWeapons => 80,
            Skill::FinesseWeapons => 40,
            _ => 60,
        };
        assert_eq!(training(o, chosen), (Sac::Trained, kept, 7, 5));
        for id in [
            Skill::HeavyWeapons,
            Skill::LightWeapons,
            Skill::FinesseWeapons,
        ] {
            if id != chosen {
                assert!(!o.biota.get_skill(id).is_some_and(|s| s.sac >= Sac::Trained));
            }
        }
        assert_eq!(
            training(o, Skill::MissileWeapons),
            (Sac::Specialized, 330, 7, 5)
        );
        assert_eq!(
            o.available_experience(),
            Some(555 + 700 + i64::from(xp) - i64::from(kept))
        );
        assert_eq!(o.available_skill_credits(), Some(3 + 2 + 8 + paid - cost));
    }
}

#[test]
fn consolidation_leaves_a_new_character_and_an_import_with_masteries_as_they_are() {
    for logins in [1, 4] {
        let (mut w, p) = training_world(HeritageGroup::Aluvian, logins);
        if logins > 1 {
            w.objects
                .get_mut(p)
                .unwrap()
                .set_melee_mastery(WeaponType::Axe.0);
        }
        investment(&mut w, p, Skill::AssessPerson, Sac::Trained, 112);
        start_capture();
        player_migrations::migrate_on_login(&mut w, p);
        assert!(chat_lines().is_empty());
        let o = obj(&w, p);
        assert_eq!(training(o, Skill::AssessPerson), (Sac::Trained, 112, 7, 5));
        assert_eq!(o.available_skill_credits(), Some(3));
        assert_eq!(o.total_skill_credits(), Some(65));
        assert_eq!(o.available_experience(), Some(555));
        assert_eq!(
            character(&w, p).world_migrated,
            Some(record(until(
                &w.content.get_world_migrations(),
                "2012-02-weapons"
            )))
        );
    }
}

#[test]
fn each_saved_location_moves_once_per_layer_even_when_two_dungeons_trade_places() {
    use empyrean_entity::enums::PositionType as Pt;
    use empyrean_entity::position::Position;
    let movement = |from: &str, to: &str| {
        migrate(
            Held::parse(from).expect(from),
            Some(Held::parse(to).expect(to)),
            0,
            "rooms moved",
        )
    };
    let moves = [
        LayerMigrations {
            layer: "base".into(),
            month: None,
            migrations: Vec::new(),
            forget: Vec::new(),
        },
        LayerMigrations {
            layer: "first".into(),
            month: None,
            migrations: vec![movement(
                "rooms 00070110-00070114",
                "rooms 00070120-00070124 shift 0 -20 0",
            )],
            forget: Vec::new(),
        },
        LayerMigrations {
            layer: "second".into(),
            month: None,
            migrations: vec![
                movement("rooms 00070100-000702F1", "rooms 8A040100-8A0402F1"),
                movement(
                    "rooms 8A040150-8A040159",
                    "rooms 00070110-00070119 shift -10 10 0",
                ),
                movement("rooms 8A040167", "rooms 00070143 at 70 -60 0"),
            ],
            forget: Vec::new(),
        },
    ];
    for (visits, already) in [
        (1, Some("base")),
        (4, Some("base")),
        (4, None),
        (4, Some("first")),
        (4, Some("second")),
    ] {
        let mut w = world_with_rooms(&moves, &[(0x0007, 0x200), (0x8A04, 0x200)]);
        let p = player(&mut w, already);
        let o = w.objects.get_mut(p).unwrap();
        o.player
            .as_mut()
            .unwrap()
            .player
            .character
            .as_mut()
            .unwrap()
            .total_logins = visits;
        let positions = [
            (Pt::Location, 0x00070111),
            (Pt::Sanctuary, 0x8A040152),
            (Pt::LastPortal, 0x8A040167),
            (Pt::Instantiation, 0x00070011),
            (Pt::LinkedPortalOne, 0x00080111),
            (Pt::RelativeDestination, 0x00070111),
        ];
        for (kind, cell) in positions {
            o.set_position(
                kind,
                Some(Position::from_components(
                    cell, 35.25, -41.0, 12.5, 0.0, 0.0, 1.0, 0.0, true,
                )),
            );
        }
        for _ in 0..2 {
            player_migrations::migrate_on_login(&mut w, p);
            let o = obj(&w, p);
            for (kind, cell) in positions {
                let pos = o.get_position(kind).unwrap();
                let expected = match (kind, visits, already) {
                    // One with nothing kept comes from the world it enters.
                    (_, 1, _) | (_, _, None | Some("second")) => (cell, 35.25, -41.0, 12.5),
                    (Pt::Location, _, Some("base")) => (0x8A040121, 35.25, -61.0, 12.5),
                    (Pt::Location, _, _) => (0x8A040111, 35.25, -41.0, 12.5),
                    (Pt::Sanctuary, _, _) => (0x00070112, 25.25, -31.0, 12.5),
                    (Pt::LastPortal, _, _) => (0x00070143, 70.0, -60.0, 0.0),
                    _ => (cell, 35.25, -41.0, 12.5),
                };
                assert_eq!(
                    (pos.cell(), pos.position_x, pos.position_y, pos.position_z),
                    expected,
                    "{kind:?}"
                );
                assert_eq!((pos.rotation_w, pos.rotation_z), (0.0, 1.0));
            }
        }
    }
}

#[test]
fn a_room_move_added_later_applies_only_to_a_place_whose_room_is_gone() {
    use empyrean_entity::enums::PositionType as Pt;
    use empyrean_entity::position::Position;
    let layer = |name: &str, moves: &[(&str, &str)]| LayerMigrations {
        layer: name.into(),
        month: None,
        migrations: moves
            .iter()
            .map(|(from, to)| migrate(Held::parse(from).unwrap(), Held::parse(to), 0, name))
            .collect(),
        forget: Vec::new(),
    };
    // The vault lost its last rooms in "first" and shifted; the hall moved in "second".
    let had = [
        layer("first", &[]),
        layer("second", &[("rooms 00080100", "rooms 00090101")]),
        layer("third", &[]),
    ];
    let mut now = had.clone();
    now[0] = layer(
        "first",
        &[
            (
                "rooms 00070100-0007010F",
                "rooms 00070100-0007010F shift 10 0 0",
            ),
            ("rooms 00070110", "rooms 00080100 at 1 2 3"),
        ],
    );
    let mut w = world_with_rooms(&now, &[(0x0007, 0x10), (0x0008, 0), (0x0009, 2)]);
    let p = player(&mut w, Some("third"));
    let o = w.objects.get_mut(p).unwrap();
    let player = &mut o.player.as_mut().unwrap().player;
    player.character.as_mut().unwrap().total_logins = 4;
    let places = [
        (Pt::Location, 0x0007_0105, (0x0007_0105, 5.0)),
        (Pt::Sanctuary, 0x0007_0110, (0x0009_0101, 1.0)),
        (Pt::LastPortal, 0x0007_0111, (0x0007_0111, 5.0)),
        (Pt::Save1, 0x0007_0001, (0x0007_0001, 5.0)),
    ];
    for (kind, cell, _) in places {
        let at = Position::from_components(cell, 5.0, 5.0, 5.0, 0.0, 0.0, 0.0, 1.0, false);
        o.set_position(kind, Some(at));
    }
    assert_eq!(enter(&mut w, p, &now), ["first", "second"]);
    for (kind, _, expected) in places {
        let at = obj(&w, p).get_position(kind).unwrap();
        assert_eq!((at.cell(), at.position_x), expected, "{kind:?}");
    }
}

fn classic_world(
    heritage: HeritageGroup,
    recorded: Option<&str>,
    logins: i32,
) -> (World, ObjectGuid) {
    let layers = [
        ("appraisal", "skills appraisal", "skills tinkering"),
        (
            "bonus",
            "skills specialization-xp",
            "skills specialization-ranks",
        ),
        ("salvaging", "skills without-salvaging", "skills salvaging"),
    ]
    .map(|(name, from, to)| LayerMigrations {
        layer: name.to_owned(),
        month: None,
        migrations: vec![migrate(
            Held::parse(from).unwrap(),
            Held::parse(to),
            0,
            name,
        )],
        forget: Vec::new(),
    });
    let mut w = world(&layers);
    let p = player(&mut w, recorded);
    let o = w.objects.get_mut(p).unwrap();
    o.player
        .as_mut()
        .unwrap()
        .player
        .character
        .as_mut()
        .unwrap()
        .total_logins = logins;
    o.set_heritage_group(heritage);
    o.set_available_skill_credits(Some(3));
    o.set_total_skill_credits(Some(65));
    o.set_available_experience(Some(10));
    o.set_total_experience(Some(5000));
    (w, p)
}

#[test]
fn appraisal_returns_all_investments_and_only_the_gharundim_keep_item_tinkering() {
    for (heritage, credits, item) in [
        (HeritageGroup::Aluvian, 22, Sac::Untrained),
        (HeritageGroup::Gharundim, 20, Sac::Trained),
    ] {
        let (mut w, p) = classic_world(heritage, None, 4);
        for (id, class, xp) in [
            (Skill::ItemTinkering, Sac::Specialized, 684),
            (Skill::ArmorTinkering, Sac::Trained, 200),
            (Skill::WeaponTinkering, Sac::Specialized, 900),
            (Skill::MagicItemTinkering, Sac::Specialized, 800),
        ] {
            investment(&mut w, p, id, class, xp);
        }
        investment(&mut w, p, Skill::Healing, Sac::Trained, 400);
        for _ in 0..2 {
            player_migrations::migrate_on_login(&mut w, p);
            let o = obj(&w, p);
            assert_eq!(o.total_skill_credits(), Some(65));
            assert_eq!(o.available_skill_credits(), Some(credits + 3));
            assert_eq!(o.available_experience(), Some(2594));
            assert_eq!(o.total_experience(), Some(5000));
            assert_eq!(training(o, Skill::ItemTinkering), (item, 0, 0, 0));
            for skill in [
                Skill::ArmorTinkering,
                Skill::WeaponTinkering,
                Skill::MagicItemTinkering,
            ] {
                assert_eq!(training(o, skill), (Sac::Untrained, 0, 0, 0));
            }
            assert_eq!(training(o, Skill::Healing), (Sac::Trained, 400, 7, 5));
            assert_eq!(training(o, Skill::Salvaging), (Sac::Trained, 0, 0, 0));
            assert_eq!(
                character(&w, p).world_migrated,
                Some(record(until(
                    &w.content.get_world_migrations(),
                    "salvaging"
                )))
            );
        }
    }
}

#[test]
fn conversion_subtracts_only_the_original_specialization_grant_and_recalculates_ranks() {
    let (mut w, p) = classic_world(HeritageGroup::Aluvian, Some("appraisal"), 4);
    for (id, xp) in [
        (Skill::MeleeDefense, 671),
        (Skill::Healing, 711),
        (Skill::Sword, 1000),
    ] {
        investment(&mut w, p, id, Sac::Specialized, xp);
        let o = w.objects.get_mut(p).unwrap();
        o.get_creature_skill(id, true).unwrap().set_init_level(o, 0);
    }
    investment(&mut w, p, Skill::ItemTinkering, Sac::Trained, 526);
    player_migrations::migrate_on_login(&mut w, p);
    let o = obj(&w, p);
    assert_eq!(
        training(o, Skill::MeleeDefense),
        (Sac::Specialized, 0, 0, 10)
    );
    assert_eq!(training(o, Skill::Healing), (Sac::Specialized, 40, 1, 10));
    assert_eq!(training(o, Skill::Sword), (Sac::Specialized, 329, 2, 10));
    assert_eq!(training(o, Skill::ItemTinkering), (Sac::Trained, 526, 7, 5));
    assert_eq!(o.available_experience(), Some(10));
    assert_eq!(o.available_skill_credits(), Some(3));
}

#[test]
fn a_new_character_or_one_already_trained_in_salvaging_keeps_later_investments() {
    for logins in [1, 2] {
        let (mut w, p) = classic_world(HeritageGroup::Aluvian, None, logins);
        investment(&mut w, p, Skill::ItemTinkering, Sac::Specialized, 990);
        investment(&mut w, p, Skill::Salvaging, Sac::Trained, 120);
        start_capture();
        player_migrations::migrate_on_login(&mut w, p);
        let o = obj(&w, p);
        assert_eq!(
            training(o, Skill::ItemTinkering),
            (Sac::Specialized, 990, 7, 5)
        );
        assert_eq!(training(o, Skill::Salvaging), (Sac::Trained, 120, 7, 5));
        assert!(chat_lines().is_empty());
    }
}

#[test]
fn the_gearcraft_augmentation_cost_is_returned_once_even_if_the_skill_was_reset() {
    for trained in [false, true] {
        let (mut w, p) = training_world(HeritageGroup::Aluvian, 4);
        let o = w.objects.get_mut(p).unwrap();
        o.set_property(PropertyInt::AugmentationSpecializeGearcraft, 1);
        o.set_total_experience(Some(2_000_000_000));
        if trained {
            investment(&mut w, p, Skill::Gearcraft, Sac::Specialized, 42);
        }
        for _ in 0..2 {
            player_migrations::migrate_on_login(&mut w, p);
            let o = obj(&w, p);
            assert_eq!(
                o.get_property(PropertyInt::AugmentationSpecializeGearcraft),
                None
            );
            assert_eq!(
                o.available_experience(),
                Some(1_000_000_555 + if trained { 42 } else { 0 })
            );
            assert_eq!(o.total_experience(), Some(2_000_000_000));
        }
    }
}

#[test]
fn a_character_entering_the_world_has_its_worlds_later_migrations_applied_once() {
    let mut w = world(&layers());
    let p = player(&mut w, None);
    start_capture();
    player_migrations::migrate_on_login(&mut w, p);
    assert_eq!(
        chat_lines(),
        [
            "Your Old Sword is now New Sword: the old swords are new",
            "Your Apple is now Pie: apples are pies",
            "Your Gem was taken away, and you were given 300 pyreals: gems are gone",
            "Your spell 10 is now 11: spell 10 is 11",
            "Your spell 12 was taken away: spell 12 is gone",
        ]
    );
    // The sword is new, in the pack, with its enchantment; 25 apples are the most pies a stack
    // holds; the gems are 300 pyreals.
    assert_eq!(
        held(&w, p),
        [
            (SIDE, 1, false),
            (COIN, 300, false),
            (NEW_SWORD, 1, false),
            (PIE, 10, false)
        ]
    );
    let sword = player_inventory::get_all_possessions(&w, p)
        .into_iter()
        .find(|&g| obj(&w, g).weenie_class_id() == NEW_SWORD)
        .expect("the new sword");
    assert_eq!(
        obj(&w, sword)
            .biota
            .properties_enchantment_registry
            .as_ref()
            .map(|e| e.iter().map(|e| e.spell_id).collect::<Vec<_>>()),
        Some(vec![99])
    );
    assert_eq!(obj(&w, p).coin_value(), Some(300));
    assert_eq!(spells(&w, p), [11]);
    assert_eq!(spell_bar(&w, p), [(1, 11)]);
    assert_eq!(
        character(&w, p).world_migrated,
        Some(record(until(
            &w.content.get_world_migrations(),
            "2000-02-second"
        )))
    );

    // Once: entering again changes nothing.
    let before = held(&w, p);
    player_migrations::migrate_on_login(&mut w, p);
    assert_eq!(held(&w, p), before);
    assert!(chat_lines().is_empty());
}

#[test]
fn a_character_has_only_the_lines_it_has_not_had_whichever_world_it_last_entered() {
    // Its first layer had: only the second's.
    let mut w = world(&layers());
    let p = player(&mut w, Some("2000-01-first"));
    player_migrations::migrate_on_login(&mut w, p);
    assert_eq!(
        held(&w, p),
        [
            (SIDE, 1, false),
            (COIN, 300, false),
            (OLD_SWORD, 1, true),
            (APPLE, 25, false)
        ]
    );
    assert_eq!(spells(&w, p), [11]);
    assert_eq!(
        character(&w, p).world_migrated,
        Some(record(until(
            &w.content.get_world_migrations(),
            "2000-02-second"
        )))
    );

    // One that last entered another world: this one's lines, each once.
    let mut w = world(&layers());
    let p = player(&mut w, None);
    keep(
        &mut w,
        p,
        r#"{"at":"2001-01-elsewhere","lines":{"2001-01-elsewhere":["weenie 6"]}}"#,
    );
    player_migrations::migrate_on_login(&mut w, p);
    assert_eq!(classes(&w, p), [SIDE, COIN, NEW_SWORD, PIE]);
    let before = held(&w, p);
    player_migrations::migrate_on_login(&mut w, p);
    assert_eq!(held(&w, p), before);

    // A world without layers: nothing, and nothing kept.
    let mut w = world(&[]);
    let p = player(&mut w, None);
    let before = held(&w, p);
    player_migrations::migrate_on_login(&mut w, p);
    assert_eq!(held(&w, p), before);
    assert_eq!(character(&w, p).world_migrated, None);
}

fn keep(w: &mut World, p: ObjectGuid, kept: &str) {
    let o = w.objects.get_mut(p).expect("live");
    let player = &mut o.player.as_mut().expect("a player").player;
    player
        .character
        .as_mut()
        .expect("a character")
        .world_migrated = Some(kept.into());
}

fn classes(w: &World, p: ObjectGuid) -> Vec<u32> {
    held(w, p).into_iter().map(|(class, _, _)| class).collect()
}

/// `count` more of `class` in the player's pack.
fn give(w: &mut World, p: ObjectGuid, class: u32, count: i32) {
    let g = spawn(w, class);
    let o = w.objects.get_mut(g).expect("live");
    o.set_stack_size(Some(count));
    assert!(container::try_add_to_inventory(w, p, g, 0, false, false));
}

/// The player enters `layers`' world and is told this.
fn enter(w: &mut World, p: ObjectGuid, layers: &[LayerMigrations]) -> Vec<String> {
    w.content = Arc::new(content(layers));
    start_capture();
    player_migrations::migrate_on_login(w, p);
    chat_lines()
}

#[test]
fn a_line_added_later_reaches_a_character_that_had_the_layer_and_no_line_is_given_twice() {
    let mut now = layers();
    let mut w = world(&now);
    let p = player(&mut w, None);
    give(&mut w, p, CHARM, 2);
    assert_eq!(enter(&mut w, p, &now).len(), 5);
    assert_eq!(enter(&mut w, p, &now), NOTHING, "the same world again");

    // Gems got since stay, though their line now comes first and another is gone.
    give(&mut w, p, GEM, 4);
    now[1].migrations.reverse();
    now[1].migrations.remove(0);
    now[0]
        .migrations
        .insert(0, migrate(Held::Weenie(CHARM), None, 5, "charms are gone"));
    let gone = ["Your Charm was taken away, and you were given 10 pyreals: charms are gone"];
    assert_eq!(enter(&mut w, p, &now), gone);
    assert_eq!(obj(&w, p).coin_value(), Some(310));
    assert!(classes(&w, p).contains(&GEM));
    give(&mut w, p, CHARM, 1);
    assert_eq!(enter(&mut w, p, &now), NOTHING, "once");
    assert_eq!(obj(&w, p).coin_value(), Some(310));
}

#[test]
fn a_character_away_for_several_releases_has_every_line_in_order() {
    let line = |from, to, why| migrate(Held::Weenie(from), Some(Held::Weenie(to)), 0, why);
    let had = [LayerMigrations {
        layer: "2000-01-first".into(),
        month: None,
        migrations: vec![line(OLD_SWORD, NEW_SWORD, "new")],
        forget: Vec::new(),
    }];
    // Two releases on: a line more in the layer it had, and two layers after it.
    let mut now = had.to_vec();
    now[0].migrations.push(line(APPLE, PIE, "baked"));
    for (layer, m) in [
        ("2000-02-second", line(PIE, GEM, "jeweled")),
        (
            "2000-03-third",
            migrate(Held::Weenie(GEM), None, 100, "sold"),
        ),
    ] {
        now.push(LayerMigrations {
            layer: layer.into(),
            month: None,
            migrations: vec![m],
            forget: Vec::new(),
        });
    }
    let mut w = world(&had);
    let p = player(&mut w, None);
    enter(&mut w, p, &had);
    // 25 apples are 10 pies, then 10 gems, sold with the 3 it had.
    assert_eq!(
        enter(&mut w, p, &now),
        [
            "Your Apple is now Pie: baked",
            "Your Pie is now Gem: jeweled",
            "Your Gem was taken away, and you were given 1300 pyreals: sold",
        ]
    );
    assert_eq!(classes(&w, p), [SIDE, COIN, NEW_SWORD]);
}

#[test]
fn what_a_later_line_makes_follows_the_lines_the_character_has_already_had() {
    let line = |from, to: Option<u32>, refund, why| {
        migrate(Held::Weenie(from), to.map(Held::Weenie), refund, why)
    };
    let had = [
        LayerMigrations {
            layer: "2000-01-first".into(),
            month: None,
            migrations: Vec::new(),
            forget: Vec::new(),
        },
        LayerMigrations {
            layer: "2000-02-second".into(),
            month: None,
            migrations: vec![line(PIE, None, 7, "stale")],
            forget: Vec::new(),
        },
    ];
    let mut now = had.clone();
    now[0].migrations.push(line(APPLE, Some(PIE), 0, "baked"));
    let mut w = world(&had);
    let p = player(&mut w, None);
    enter(&mut w, p, &had);
    assert_eq!(
        enter(&mut w, p, &now),
        ["Your Apple was taken away, and you were given 175 pyreals: baked"]
    );
    assert!(!classes(&w, p).contains(&PIE));
}

#[test]
fn a_thing_that_keeps_its_name_is_only_said_to_be_updated() {
    let now = [LayerMigrations {
        layer: "2000-01-first".into(),
        month: None,
        migrations: vec![migrate(
            Held::Weenie(APPLE),
            Some(Held::Weenie(OTHER_APPLE)),
            0,
            "apples have their own number again",
        )],
        forget: Vec::new(),
    }];
    let mut w = world(&now);
    let p = player(&mut w, None);
    assert_eq!(enter(&mut w, p, &now), ["Your Apple was updated."]);
    assert!(classes(&w, p).contains(&OTHER_APPLE));
    assert!(!classes(&w, p).contains(&APPLE));
}

#[test]
fn a_thing_whose_new_class_the_world_lacks_stays_until_a_world_has_it() {
    let becomes = |to| {
        [LayerMigrations {
            layer: "2000-01-first".into(),
            month: None,
            migrations: vec![migrate(
                Held::Weenie(APPLE),
                Some(Held::Weenie(to)),
                0,
                "baked",
            )],
            forget: Vec::new(),
        }]
    };
    let mut w = world(&becomes(999));
    let p = player(&mut w, None);
    assert_eq!(enter(&mut w, p, &becomes(999)), NOTHING);
    assert!(classes(&w, p).contains(&APPLE));
    assert_eq!(
        enter(&mut w, p, &becomes(PIE)),
        ["Your Apple is now Pie: baked"]
    );
}

/// The things and the record are written to the shard together: a server that stops before the
/// write has the character as it was, to change at its next login, and one that stops after it has
/// it changed.
#[test]
fn all_a_login_changes_is_one_write_to_the_shard() {
    let mut w = world(&layers());
    let p = player(&mut w, None);
    empyrean_world::world_objects::player_database::save_player_to_database(&mut w, p);
    drop(w.shard.take_completed());
    let kept = |w: &World| {
        let mut all: Vec<u32> = w
            .shard
            .base_database()
            .get_possessed_biotas_in_parallel(p.full())
            .inventory
            .iter()
            .map(|b| b.weenie_class_id)
            .collect();
        all.sort_unstable();
        all
    };
    assert!(kept(&w).contains(&GEM), "{:?}", kept(&w));
    player_migrations::migrate_on_login(&mut w, p);
    assert_eq!(w.shard.take_completed().len(), 1);
    assert_eq!(kept(&w), [SIDE, COIN, NEW_SWORD, PIE]);
}

/// Divergence: V-heritage-training
/// The augmentation answers for Gearcraft only while the old weapon skills are in use. At the end
/// of retail the skill is an ordinary one, whatever property a character still has.
#[test]
fn gearcraft_is_an_augmentations_skill_only_until_the_weapon_skills_are_consolidated() {
    use empyrean_common::era::{EraExt as _, EraId};
    let (mut w, p) = training_world(HeritageGroup::Aluvian, 2);
    let o = w.objects.get_mut(p).unwrap();
    o.set_property(PropertyInt::AugmentationSpecializeGearcraft, 1);
    for (era, by_augmentation) in [(EraId::Infiltration, true), (EraId::Eor, false)] {
        w.era = era.rules();
        assert_eq!(
            player_skills::is_skill_specialized_via_augmentation(&w, obj(&w, p), Skill::Gearcraft),
            (by_augmentation, by_augmentation),
            "{era:?}"
        );
    }
}
