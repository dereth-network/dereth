//! ACE: Source/ACE.Server/WorldObjects/Player.cs::LogOut_Final
//! A character killed while its log-out gesture plays leaves the world when its death is done,
//! sooner than the gesture ends; logged back in before the gesture would have ended, it keeps its
//! body, its place on the landblock and its stance changes once that moment passes.
//! Divergence: V599
//! Fixture: a virtual-time TestServer, isolated stores and synthetic dats whose motion table gives
//! the log-out gesture and the death the end-of-retail human lengths.

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_assets::geometry::AnimFrame;
use dereth_assets::motion::{AnimData, MotionData};
use dereth_assets::{Animation, MotionTable};
use dereth_primitives::{DataId, NetQueue, ObjectId};
use dereth_protocol::combat::CombatChangeCombatMode;
use dereth_protocol::login::{
    LoginExecuteLogOffRequest, LoginSendEnterWorld, LoginSendEnterWorldRequest,
};
use empyrean_content::models::world::Weenie;
use empyrean_content::MemContent;
use empyrean_dat::fake::sample;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::{
    AccessLevel, CombatMode, MotionCommand as Mc, MotionStance, PositionType, PropertyDataId,
    PropertyInt, PropertyInt64, PropertyString, WeenieType,
};
use empyrean_entity::{Biota, ObjectGuid};
use empyrean_net::enums::SessionTerminationReason;
use empyrean_net::{SessionId, SessionState};
use empyrean_testkit::{land, ClientId, EmptyShard, TestServer};
use empyrean_world::managers::world_manager::WorldStatusState;
use empyrean_world::managers::{guid_manager, player_manager};
use empyrean_world::physics::phys_ext;
use empyrean_world::world_objects::creature_combat;
use empyrean_world::World;

const ACCOUNT: &str = "acct";
const PLAYER: u32 = 0x5000_0001;
const PLAYER_SETUP: u32 = 0x0200_0001;
const START: u16 = 0xA9B4;
const HEIGHT: u8 = 47;

const CORPSE_WCID: u32 = 21;

const MT: u32 = 0x0900_0310;
const CYCLE: u32 = 0x0300_0210;
const STANCE: u32 = 0x0300_0211;
const LOGOUT: u32 = 0x0300_0213;
const DEAD: u32 = 0x0300_0214;
const NC: u32 = MotionStance::NonCombat.0;
const HC: u32 = MotionStance::HandCombat.0;

/// The end-of-retail human log-out gesture: 170 frames at 30 a second, 5.67 s.
const LOGOUT_FRAMES: u32 = 170;
/// The end-of-retail human death: 32 frames at 30 a second, 1.07 s.
const DEAD_FRAMES: u32 = 32;

fn anim(id: u32) -> AnimData {
    AnimData {
        anim_id: DataId(id),
        low_frame: 0,
        high_frame: -1,
        framerate: 30.0,
    }
}

fn data(key: u32, anims: Vec<AnimData>) -> MotionData {
    MotionData {
        key,
        bitfield: 0,
        flags: 0,
        anims,
        velocity: None,
        omega: None,
    }
}

fn key(style: u32, motion: u32) -> u32 {
    style.wrapping_shl(16) | (motion & 0xFF_FFFF)
}

fn animation(id: u32, n: u32) -> Animation {
    Animation {
        id: DataId(id),
        flags: 0,
        num_parts: 0,
        num_frames: n,
        has_hooks: false,
        pos_frames: None,
        part_frames: (0..n)
            .map(|_| AnimFrame {
                frames: Vec::new(),
                hooks: Vec::new(),
            })
            .collect(),
    }
}

/// The Vitae spell (666) a death lays on the player, as the dat describes it.
fn spell_table() -> dereth_assets::SpellTable {
    let vitae = dereth_assets::tables::SpellBase {
        name: "Vitae".to_owned(),
        description: String::new(),
        school: 4,
        icon: 0,
        category: 204,
        bitfield: 0,
        base_mana: 0,
        base_range_constant: 0.0,
        base_range_mod: 0.0,
        power: 0,
        spell_economy_mod: 1.0,
        formula_version: 0,
        component_loss: 0.0,
        meta_spell_type: 1,
        meta_spell_id: 666,
        duration: Some((-1.0, 0.0, 0.0)),
        portal_lifetime: None,
        raw_comps: [0; 8],
        comp_key: 0,
        comps: Vec::new(),
        caster_effect: 0,
        target_effect: 0,
        fizzle_effect: 0,
        recovery_interval: 0.0,
        recovery_amount: 0.0,
        display_order: 0,
        non_component_target_type: 0,
        mana_mod: 0,
    };
    dereth_assets::SpellTable {
        id: DataId(0x0E00_000E),
        spell_buckets: 64,
        spells: [(666, vitae)].into_iter().collect(),
        spellset_bucket_index: 1,
        spellsets: BTreeMap::new(),
        spellset_order: Vec::new(),
    }
}

/// The human, the corpse a death leaves and the Vitae spell's world-database row.
fn content() -> MemContent {
    use empyrean_entity::enums::EnchantmentTypeFlags as F;
    MemContent::new()
        .weenie(
            Weenie::new(1, "human", WeenieType::Creature)
                .with_did(PropertyDataId::CombatTable, 0x3000_0000)
                .with_int(PropertyInt::ItemsCapacity, 102)
                .with_int(PropertyInt::ContainersCapacity, 7),
        )
        .weenie(
            Weenie::new(CORPSE_WCID, "corpse", WeenieType::Corpse)
                .with_string(PropertyString::Name, "Corpse")
                .with_int(PropertyInt::ItemsCapacity, 120)
                .with_did(PropertyDataId::Setup, land::TEST_SETUP),
        )
        .spell(empyrean_content::models::world::Spell {
            id: 666,
            name: "Vitae".to_owned(),
            stat_mod_type: Some(
                (F::MultipleStat.0 | F::Multiplicative.0 | F::Vitae.0).cast_unsigned(),
            ),
            stat_mod_key: Some(0),
            stat_mod_val: Some(1.0),
            ..empyrean_content::models::world::Spell::default()
        })
}

/// The player's motion table: peace and hand combat, a way from peace into each, and from peace's
/// `Ready` into the log-out gesture and the death.
fn dats() -> Arc<empyrean_dat::DatManager> {
    let mut cycles = Vec::new();
    let mut style_defaults = BTreeMap::new();
    for style in [NC, HC] {
        style_defaults.insert(style, Mc::Ready.0);
        cycles.push(data(key(style, Mc::Ready.0), vec![anim(CYCLE)]));
    }
    cycles.push(data(key(NC, Mc::Dead.0), vec![anim(CYCLE)]));
    let mut links = BTreeMap::new();
    links.insert(
        key(NC, Mc::Ready.0),
        vec![
            data(HC, vec![anim(STANCE)]),
            data(Mc::LogOut.0, vec![anim(LOGOUT)]),
            data(Mc::Dead.0, vec![anim(DEAD)]),
        ],
    );
    links.insert(key(HC, Mc::Ready.0), vec![data(NC, vec![anim(STANCE)])]);
    let table = MotionTable {
        id: DataId(MT),
        default_style: NC,
        style_defaults,
        cycles,
        modifiers: Vec::new(),
        links,
    };
    empyrean_testkit::dats::with_stat_tables(FakeDats::new())
        .with_skill_table(sample::skill_table())
        .with_spell_table(spell_table())
        .with_portal(MT, table)
        .with_portal(CYCLE, animation(CYCLE, 10))
        .with_portal(STANCE, animation(STANCE, 15))
        .with_portal(LOGOUT, animation(LOGOUT, LOGOUT_FRAMES))
        .with_portal(DEAD, animation(DEAD, DEAD_FRAMES))
        .build()
        .expect("fake dats")
}

fn blocks() -> Vec<u16> {
    let mut v = Vec::new();
    for dx in [-1i32, 0, 1] {
        for dy in [-1i32, 0, 1] {
            let x = u16::try_from(i32::from(START >> 8) + dx).expect("on the map");
            let y = u16::try_from(i32::from(START & 0xFF) + dy).expect("on the map");
            v.push(x << 8 | y);
        }
    }
    v
}

/// A server with the character seeded (its motion table the one above), and no client yet.
fn server() -> TestServer {
    let setup = |w: &mut World| {
        let account_id = w
            .auth
            .lock()
            .create_account(
                ACCOUNT,
                "pw",
                AccessLevel::Player,
                std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
            )
            .expect("created")
            .account_id;
        let mut biota = Biota {
            id: PLAYER,
            weenie_class_id: 1,
            weenie_type: WeenieType::Creature,
            ..Default::default()
        };
        biota.set_property(PropertyDataId::CombatTable, 0x3000_0000);
        biota.set_property(PropertyDataId::MotionTable, MT);
        biota.set_property(PropertyString::Name, "Aldric".to_owned());
        biota.set_property(PropertyDataId::Setup, PLAYER_SETUP);
        biota.set_property(PropertyInt::HeritageGroup, 1);
        biota.set_property(PropertyInt::Level, 17);
        biota.set_property(PropertyInt64::TotalExperience, 0);
        biota.set_property(PropertyInt64::AvailableExperience, 0);
        biota.set_property(PropertyInt::ItemsCapacity, 102);
        biota.set_property(PropertyInt::ContainersCapacity, 7);
        biota.set_property_position(
            PositionType::Location,
            empyrean_entity::models::PropertiesPosition {
                obj_cell_id: 0xA9B4_0019,
                position_x: 84.0,
                position_y: 7.1,
                position_z: 94.005,
                rotation_w: 1.0,
                ..Default::default()
            },
        );
        biota.properties_enchantment_registry = Some(Vec::new());
        let character = empyrean_store::models::shard::Character {
            id: PLAYER,
            account_id,
            name: "Aldric".to_owned(),
            ..Default::default()
        };
        assert!(w.shard.base_database().add_character_in_parallel(
            &mut biota,
            &mut Vec::new(),
            &character
        ));
    };
    let mut ts = TestServer::with_setup(dats(), setup);
    ts.world.content = Arc::new(content());
    ts.world.world_manager.world_status = WorldStatusState::Open;
    guid_manager::initialize(&mut ts.world, &mut EmptyShard);
    land::use_flat_land_with_setup(
        &mut ts.world,
        &blocks(),
        HEIGHT,
        PLAYER_SETUP,
        land::test_setup_geometry(),
    );
    phys_ext::register_setup(&mut ts.world, land::TEST_SETUP, land::test_setup_geometry());
    ts
}

/// A new client for the account, at character select: its id and its session.
fn connect(ts: &mut TestServer) -> (ClientId, SessionId) {
    let before: Vec<SessionId> = ts.world.sessions.iter().map(|(s, _)| s).collect();
    let id = ts.connect(ACCOUNT, "pw");
    let session = ts
        .world
        .sessions
        .iter()
        .map(|(s, _)| s)
        .find(|s| !before.contains(s))
        .expect("the new session");
    assert!(ts.run_until(1.0, |ts| ts
        .world
        .sessions
        .get(session)
        .is_some_and(|s| s.state == SessionState::AuthConnected)));
    (id, session)
}

fn enter(ts: &mut TestServer, id: ClientId) {
    ts.send_message(id, NetQueue::Logon, &LoginSendEnterWorldRequest);
    ts.advance(0.1);
    ts.send_message(
        id,
        NetQueue::Logon,
        &LoginSendEnterWorld {
            character: ObjectId(PLAYER),
            account: ACCOUNT.to_owned(),
        },
    );
    ts.advance(0.5);
    assert!(
        player_manager::get_online_player(&ts.world, PLAYER).is_some(),
        "in the world"
    );
}

/// The player has a body and stands on a landblock.
fn in_the_world(ts: &TestServer) -> bool {
    let g = ObjectGuid::new(PLAYER);
    phys_ext::physics_obj(&ts.world, g).is_some()
        && ts
            .world
            .objects
            .get(g)
            .is_some_and(|o| o.current_landblock.is_some())
}

/// The character logs out, dies 1 s into the log-out gesture, leaves the world when the death is
/// done, and the account logs back in from a new client before the gesture's 5.67 s are up.
/// Returns the new client and how many seconds after the log-out began it entered the world.
fn killed_while_logging_out_then_back() -> (TestServer, ClientId, f64) {
    let mut ts = server();
    let (first, first_session) = connect(&mut ts);
    enter(&mut ts, first);
    assert!(in_the_world(&ts));

    let logout_at = ts.seconds();
    ts.send_message(
        first,
        NetQueue::Logon,
        &LoginExecuteLogOffRequest {
            character: ObjectId(PLAYER),
        },
    );
    ts.advance(1.0);
    let g = ObjectGuid::new(PLAYER);
    assert!(
        player_manager::get_online_player(&ts.world, PLAYER).is_some(),
        "still playing the gesture"
    );
    empyrean_world::dispatch::die::die(&mut ts.world, g, None, None);

    // The first client goes away as the character dies; the death runs to its end, and the
    // log-out with it.
    let now = ts.world.now;
    ts.world.net.terminate(
        first_session,
        SessionTerminationReason::NetworkTimeout,
        None,
        String::new(),
        now,
    );
    assert!(
        ts.run_until(4.0, |ts| player_manager::get_online_player(
            &ts.world, PLAYER
        )
        .is_none()
            && ts.world.sessions.get(first_session).is_none()),
        "the death done, the log-out finishes"
    );

    // The account comes back from a new client.
    let (second, _) = connect(&mut ts);
    enter(&mut ts, second);
    let back_after = ts.seconds() - logout_at;
    let gesture = f64::from(LOGOUT_FRAMES) / 30.0;
    assert!(
        back_after < gesture,
        "back in the world {back_after:.2} s after the log-out began, before its {gesture:.2} s \
         gesture would have ended"
    );
    assert!(in_the_world(&ts), "entered with a body");
    (ts, second, back_after)
}

/// Back in the world before the old log-out gesture would have ended, the character is still in
/// the world after that moment: its body, its landblock and its place among the online players.
#[test]
fn a_character_killed_while_logging_out_and_back_before_the_gesture_ends_stays_in_the_world() {
    let (mut ts, _client, back_after) = killed_while_logging_out_then_back();
    let gesture = f64::from(LOGOUT_FRAMES) / 30.0;
    ts.advance(gesture - back_after + 1.0);
    assert!(in_the_world(&ts), "the body and the landblock are kept");
    assert!(
        player_manager::get_online_player(&ts.world, PLAYER).is_some(),
        "still online"
    );
}

/// Its stance changes go through: a `ChangeCombatMode` to melee is taken.
#[test]
fn a_character_killed_while_logging_out_and_back_before_the_gesture_ends_can_change_stance() {
    let (mut ts, client, back_after) = killed_while_logging_out_then_back();
    let gesture = f64::from(LOGOUT_FRAMES) / 30.0;
    ts.advance(gesture - back_after + 1.0);
    let g = ObjectGuid::new(PLAYER);
    let panics = ts.world.sessions.inbound.handler_exceptions;
    ts.send_game_action(
        client,
        &CombatChangeCombatMode {
            combat_mode: u32::try_from(CombatMode::Melee.0).expect("a mode"),
        },
    );
    ts.advance(2.0);
    assert_eq!(
        ts.world.sessions.inbound.handler_exceptions, panics,
        "handled without a panic"
    );
    assert_eq!(
        creature_combat::combat_mode(&ts.world, g),
        CombatMode::Melee
    );
}

/// A character that logs in normally changes stance as before.
#[test]
fn a_character_logged_in_normally_changes_stance() {
    let mut ts = server();
    let (client, _) = connect(&mut ts);
    enter(&mut ts, client);
    ts.advance(1.0);
    ts.send_game_action(
        client,
        &CombatChangeCombatMode {
            combat_mode: u32::try_from(CombatMode::Melee.0).expect("a mode"),
        },
    );
    ts.advance(2.0);
    assert!(in_the_world(&ts));
    assert_eq!(
        creature_combat::combat_mode(&ts.world, ObjectGuid::new(PLAYER)),
        CombatMode::Melee
    );
}

/// A character that logs out and lives leaves the world when its gesture ends, as before.
#[test]
fn a_character_that_logs_out_leaves_the_world_when_its_gesture_ends() {
    let mut ts = server();
    let (client, _) = connect(&mut ts);
    enter(&mut ts, client);
    let gesture = f64::from(LOGOUT_FRAMES) / 30.0;
    ts.send_message(
        client,
        NetQueue::Logon,
        &LoginExecuteLogOffRequest {
            character: ObjectId(PLAYER),
        },
    );
    ts.advance(gesture - 0.2);
    assert!(
        player_manager::get_online_player(&ts.world, PLAYER).is_some() && in_the_world(&ts),
        "still playing the gesture"
    );
    ts.advance(0.4);
    assert!(
        player_manager::get_online_player(&ts.world, PLAYER).is_none() && !in_the_world(&ts),
        "gone when it ends"
    );
}

/// A character killed early in its log-out leaves the world when its death is done, and its
/// log-out is finished then, once: when the gesture's own end comes due afterwards, the departed
/// player is not saved again, so its log-off time stays the one it left at.
#[test]
fn a_character_killed_while_logging_out_finishes_its_log_out_once() {
    use empyrean_entity::enums::PropertyFloat;

    let mut ts = server();
    let (client, _session) = connect(&mut ts);
    enter(&mut ts, client);
    let g = ObjectGuid::new(PLAYER);

    ts.send_message(
        client,
        NetQueue::Logon,
        &LoginExecuteLogOffRequest {
            character: ObjectId(PLAYER),
        },
    );
    ts.advance(1.0);
    empyrean_world::dispatch::die::die(&mut ts.world, g, None, None);
    assert!(
        ts.run_until(4.0, |ts| player_manager::get_online_player(
            &ts.world, PLAYER
        )
        .is_none()),
        "the death done, the log-out finishes"
    );
    let logoff = |ts: &TestServer| {
        ts.world
            .player_manager
            .offline_players
            .get(&PLAYER)
            .and_then(|o| o.biota.get_property(PropertyFloat::LogoffTimestamp))
    };
    let left_at = logoff(&ts);

    // Past the end of the gesture the log-out began with.
    ts.advance(f64::from(LOGOUT_FRAMES) / 30.0);
    assert_eq!(
        logoff(&ts),
        left_at,
        "the log-off time is the one it left at"
    );
}
