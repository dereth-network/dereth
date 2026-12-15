//! Divergence: V-layer-migrations
//! A character entering the world has every layer's migrations its world's pack carries after the
//! last it has had applied, once, in order, to what it holds and to its spellbook, and the newest
//! layer recorded: a thing that becomes another is made anew as it (in the pack, keeping its stack
//! up to the new class's most and its enchantments), a thing taken away is refunded in pyreals for
//! each one of a stack, and a spell becomes the new spell on its spell bars too. A character with
//! a layer recorded has only the later ones applied; one whose layer the pack doesn't carry has
//! none.
//! Fixture: synthetic weenies and migrations in memory, isolated world state.

use std::sync::Arc;
use std::time::Duration;

use empyrean_common::clock::ClockSnapshot;
use empyrean_common::dotnet::datetime::DotNetDateTime;
use empyrean_content::models::world::Weenie as ContentWeenie;
use empyrean_content::world_migrations::{Held, LayerMigrations, Migration};
use empyrean_content::MemContent;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::{EquipMask, PropertyDataId, PropertyInt, PropertyString, WeenieType};
use empyrean_entity::models::PropertiesEnchantmentRegistry;
use empyrean_entity::ObjectGuid;
use empyrean_net::SessionId;
use empyrean_store::models::shard::{Character, CharacterPropertiesSpellBar};
use empyrean_testkit::EmptyShard;
use empyrean_world::dispatch::Class;
use empyrean_world::managers::guid_manager;
use empyrean_world::network::game_messages::game_message::{start_capture, take_sent};
use empyrean_world::sessions::SessionData;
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
        },
        LayerMigrations {
            layer: "2000-02-second".into(),
            migrations: vec![
                migrate(Held::Weenie(GEM), None, 100, "gems are gone"),
                migrate(Held::Spell(10), Some(Held::Spell(11)), 0, "spell 10 is 11"),
                migrate(Held::Spell(12), None, 0, "spell 12 is gone"),
            ],
        },
    ]
}

fn world(migrations: &[LayerMigrations]) -> World {
    let now = ClockSnapshot {
        portal_year_ticks: 1000.0,
        unix_time: 1_767_225_600.0,
        utc: DotNetDateTime::new(2026, 1, 1),
        monotonic: Duration::ZERO,
    };
    let mut w = World::new(
        now,
        empyrean_testkit::dats::with_stat_tables(FakeDats::new())
            .build()
            .expect("fake dats"),
    );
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
        .weenie(stack(PIE, "Pie", 10))
        .weenie(stack(GEM, "Gem", 50));
    for l in migrations {
        content = content.migrations(l.clone());
    }
    w.content = Arc::new(content);
    guid_manager::initialize(&mut w, &mut EmptyShard);
    w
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
/// and spells 10 and 12, both on its first spell bar; with `recorded` as its last migrated layer.
fn player(w: &mut World, recorded: Option<&str>) -> ObjectGuid {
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
        world_migrated: recorded.map(str::to_owned),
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
        character(&w, p).world_migrated.as_deref(),
        Some("2000-02-second")
    );

    // Once: entering again changes nothing.
    let before = held(&w, p);
    player_migrations::migrate_on_login(&mut w, p);
    assert_eq!(held(&w, p), before);
    assert!(chat_lines().is_empty());
}

#[test]
fn a_character_has_only_the_layers_after_its_own_and_none_from_a_layer_the_pack_lacks() {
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
        character(&w, p).world_migrated.as_deref(),
        Some("2000-02-second")
    );

    // A layer the pack doesn't carry: nothing, and the record is kept.
    let mut w = world(&layers());
    let p = player(&mut w, Some("2001-01-elsewhere"));
    let before = held(&w, p);
    player_migrations::migrate_on_login(&mut w, p);
    assert_eq!(held(&w, p), before);
    assert_eq!(spells(&w, p), [10, 12]);
    assert_eq!(
        character(&w, p).world_migrated.as_deref(),
        Some("2001-01-elsewhere")
    );

    // A world without migrations: nothing, and none recorded.
    let mut w = world(&[]);
    let p = player(&mut w, None);
    let before = held(&w, p);
    player_migrations::migrate_on_login(&mut w, p);
    assert_eq!(held(&w, p), before);
    assert_eq!(character(&w, p).world_migrated, None);
}
