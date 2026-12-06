//! ACE: Source/ACE.Server/Managers/PlayerManager.cs::Tick
//! A step that comes due after its character has left the world, and before it comes back, finds
//! no character and does what ACE's does with the departed one, without a panic: a switch's
//! refusal still goes to the connection the character had, the legacy chess game ends quietly,
//! and a player killer's delayed log-off whose character is already gone is dropped, so the ones
//! queued behind it still leave on time.
//! Divergence: V599
//! Fixture: a virtual-time TestServer, isolated stores and synthetic dats whose motion table gives
//! the log-out gesture 1 s and a switch's use 10 s.

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_assets::geometry::AnimFrame;
use dereth_assets::motion::{AnimData, MotionData};
use dereth_assets::{Animation, MotionTable};
use dereth_primitives::{DataId, NetQueue, ObjectId};
use dereth_protocol::comms::CommunicationTextboxString;
use dereth_protocol::login::{
    CharacterLoginCompleteNotification, LoginExecuteLogOffRequest, LoginSendEnterWorld,
    LoginSendEnterWorldRequest,
};
use empyrean_content::models::world::Weenie;
use empyrean_content::MemContent;
use empyrean_dat::fake::sample;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::{
    AccessLevel, MotionCommand as Mc, MotionStance, PlayerKillerStatus, PositionType, PropertyBool,
    PropertyDataId, PropertyFloat, PropertyInt, PropertyInt64, PropertyString, WeenieType,
};
use empyrean_entity::{Biota, ObjectGuid, Position};
use empyrean_net::enums::SessionTerminationReason;
use empyrean_net::{SessionId, SessionState};
use empyrean_testkit::{land, ClientId, EmptyShard, TestServer};
use empyrean_world::entity::actions::i_actor::{action_queue_mut, Actor};
use empyrean_world::managers::world_manager::WorldStatusState;
use empyrean_world::managers::{guid_manager, landblock_manager, player_manager};
use empyrean_world::physics::phys_ext;
use empyrean_world::world_objects::world_object::CtorEnv;
use empyrean_world::World;

const ACCOUNT: &str = "acct";
const PLAYER: u32 = 0x5000_0001;
/// A second character, on its own account.
const OTHER: u32 = 0x5000_0002;
const OTHER_ACCOUNT: &str = "acct2";
const PLAYER_SETUP: u32 = 0x0200_0001;
const START: u16 = 0xA9B4;
const HEIGHT: u8 = 47;
/// Where the character stands: cell 0x19 of the start landblock.
const SPOT: (f32, f32, f32) = (84.0, 7.1, 94.005);

const SWITCH_WCID: u32 = 2;
const BOARD_WCID: u32 = 3;
/// The legacy game's pieces: drudges from this wcid on, mosswarts 10 later.
const PIECE_WCID: u32 = 10;
const PIECES: [&str; 6] = ["pawn", "rook", "knight", "bishop", "queen", "king"];

const MT: u32 = 0x0900_0310;
const CYCLE: u32 = 0x0300_0210;
const LOGOUT: u32 = 0x0300_0213;
const TWITCH: u32 = 0x0300_0216;
const NC: u32 = MotionStance::NonCombat.0;

/// The log-out gesture: 30 frames at 30 a second.
const LOGOUT_FRAMES: u32 = 30;
/// A switch's use: 300 frames at 30 a second, long enough to log off during it.
const TWITCH_FRAMES: u32 = 300;

/// What a switch says while it is still resetting.
const STUCK: &str = "The lever will not budge.";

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

/// One motion table for the characters and the switch: peace, and from its `Ready` the log-out
/// gesture and the switch's use.
fn dats() -> Arc<empyrean_dat::DatManager> {
    let mut style_defaults = BTreeMap::new();
    style_defaults.insert(NC, Mc::Ready.0);
    let cycles = vec![data(key(NC, Mc::Ready.0), vec![anim(CYCLE)])];
    let mut links = BTreeMap::new();
    links.insert(
        key(NC, Mc::Ready.0),
        vec![
            data(Mc::LogOut.0, vec![anim(LOGOUT)]),
            data(Mc::Twitch1.0, vec![anim(TWITCH)]),
        ],
    );
    let table = MotionTable {
        id: DataId(MT),
        default_style: NC,
        style_defaults,
        cycles,
        modifiers: Vec::new(),
        links,
    };
    empyrean_testkit::dats::with_stat_tables(FakeDats::new())
        .with_xp_table(sample::xp_table())
        .with_skill_table(sample::skill_table())
        .with_portal(MT, table)
        .with_portal(CYCLE, animation(CYCLE, 10))
        .with_portal(LOGOUT, animation(LOGOUT, LOGOUT_FRAMES))
        .with_portal(TWITCH, animation(TWITCH, TWITCH_FRAMES))
        .build()
        .expect("fake dats")
}

fn content() -> MemContent {
    let mut c = MemContent::new()
        .weenie(
            Weenie::new(1, "human", WeenieType::Creature)
                .with_did(PropertyDataId::CombatTable, 0x3000_0000)
                .with_int(PropertyInt::ItemsCapacity, 102)
                .with_int(PropertyInt::ContainersCapacity, 7),
        )
        .weenie(
            Weenie::new(SWITCH_WCID, "lever", WeenieType::Switch)
                .with_string(PropertyString::Name, "Lever")
                .with_string(PropertyString::ActivationFailure, STUCK)
                .with_did(PropertyDataId::Setup, land::TEST_SETUP)
                .with_did(PropertyDataId::MotionTable, MT)
                .with_bool(PropertyBool::Stuck, true),
        )
        .weenie(
            Weenie::new(BOARD_WCID, "chessboard", WeenieType::Game)
                .with_string(PropertyString::Name, "Chess Board")
                .with_did(PropertyDataId::Setup, land::TEST_SETUP)
                .with_float(PropertyFloat::HeartbeatInterval, 1.0),
        );
    for (ci, army) in ["drudge", "mosswart"].into_iter().enumerate() {
        for (ti, piece) in PIECES.into_iter().enumerate() {
            let wcid = PIECE_WCID + 10 * u32::try_from(ci).unwrap() + u32::try_from(ti).unwrap();
            let name = format!("{army}{piece}");
            c = c.weenie(
                Weenie::new(wcid, &name, WeenieType::GamePiece)
                    .with_string(PropertyString::Name, &name)
                    .with_did(PropertyDataId::Setup, land::TEST_SETUP)
                    .with_bool(PropertyBool::NoCorpse, true),
            );
        }
    }
    c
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

/// Seeds a level-1 character `name` under `guid` for a new account `account`, standing `dx` m
/// east of [`SPOT`].
fn seed(w: &mut World, account: &str, guid: u32, name: &str, dx: f32) {
    let account_id = w
        .auth
        .lock()
        .create_account(
            account,
            "pw",
            AccessLevel::Player,
            std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        )
        .expect("created")
        .account_id;
    let mut biota = Biota {
        id: guid,
        weenie_class_id: 1,
        weenie_type: WeenieType::Creature,
        ..Default::default()
    };
    biota.set_property(PropertyDataId::CombatTable, 0x3000_0000);
    biota.set_property(PropertyDataId::MotionTable, MT);
    biota.set_property(PropertyString::Name, name.to_owned());
    biota.set_property(PropertyDataId::Setup, PLAYER_SETUP);
    biota.set_property(PropertyInt::HeritageGroup, 1);
    biota.set_property(PropertyInt::Gender, 1);
    biota.set_property(PropertyInt::Level, 1);
    biota.set_property(PropertyInt64::TotalExperience, 0);
    biota.set_property(PropertyInt64::AvailableExperience, 0);
    biota.set_property(PropertyInt::ItemsCapacity, 102);
    biota.set_property(PropertyInt::ContainersCapacity, 7);
    biota.set_property_position(
        PositionType::Location,
        empyrean_entity::models::PropertiesPosition {
            obj_cell_id: 0xA9B4_0019,
            position_x: SPOT.0 + dx,
            position_y: SPOT.1,
            position_z: SPOT.2,
            rotation_w: 1.0,
            ..Default::default()
        },
    );
    biota.properties_enchantment_registry = Some(Vec::new());
    let character = empyrean_store::models::shard::Character {
        id: guid,
        account_id,
        name: name.to_owned(),
        ..Default::default()
    };
    assert!(w.shard.base_database().add_character_in_parallel(
        &mut biota,
        &mut Vec::new(),
        &character
    ));
}

/// A server with both characters seeded (their motion table the one above), and no client yet.
fn server() -> TestServer {
    let setup = |w: &mut World| {
        seed(w, ACCOUNT, PLAYER, "Aldric", 0.0);
        seed(w, OTHER_ACCOUNT, OTHER, "Brannoc", 4.0);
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

/// A new client for `account`, at character select: its id and its session.
fn connect(ts: &mut TestServer, account: &str) -> (ClientId, SessionId) {
    let before: Vec<SessionId> = ts.world.sessions.iter().map(|(s, _)| s).collect();
    let id = ts.connect(account, "pw");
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

/// `account`'s client enters the world as `guid`, and is done loading it.
fn enter(ts: &mut TestServer, id: ClientId, account: &str, guid: u32) {
    ts.send_message(id, NetQueue::Logon, &LoginSendEnterWorldRequest);
    ts.advance(0.1);
    ts.send_message(
        id,
        NetQueue::Logon,
        &LoginSendEnterWorld {
            character: ObjectId(guid),
            account: account.to_owned(),
        },
    );
    ts.advance(0.5);
    assert!(
        player_manager::get_online_player(&ts.world, guid).is_some(),
        "in the world"
    );
    ts.send_game_action(id, &CharacterLoginCompleteNotification);
    ts.advance(0.1);
}

fn player() -> ObjectGuid {
    ObjectGuid::new(PLAYER)
}

/// The character in the world: the server, its client and its session.
fn playing() -> (TestServer, ClientId, SessionId) {
    let mut ts = server();
    let (client, session) = connect(&mut ts, ACCOUNT);
    enter(&mut ts, client, ACCOUNT, PLAYER);
    (ts, client, session)
}

fn log_off(ts: &mut TestServer, client: ClientId, guid: u32) {
    ts.send_message(
        client,
        NetQueue::Logon,
        &LoginExecuteLogOffRequest {
            character: ObjectId(guid),
        },
    );
}

/// Whether the character has left the world and nothing holds it any more.
fn released(ts: &TestServer) -> bool {
    player_manager::get_online_player(&ts.world, PLAYER).is_none()
        && !ts.world.objects.contains(player())
}

/// A new object of `wcid` at `pos` on its landblock.
fn place(ts: &mut TestServer, wcid: u32, pos: Position) -> ObjectGuid {
    let w = &mut ts.world;
    let weenie = w.content.get_cached_weenie(wcid).expect("test weenie");
    let guid = guid_manager::new_dynamic_guid(w);
    let o = CtorEnv::with_world(w, |env| {
        empyrean_world::factories::world_object_factory::create_world_object(
            env,
            Some(weenie),
            guid,
        )
    })
    .expect("constructible");
    w.objects.insert(o).expect("fresh");
    w.objects.get_mut(guid).unwrap().set_location(Some(pos));
    assert!(landblock_manager::add_object(w, guid, false), "placed");
    ts.advance(0.1);
    guid
}

/// A spot `dx` m east of the character's.
fn beside(dx: f32) -> Position {
    Position::from_components(
        0xA9B4_0019,
        SPOT.0 + dx,
        SPOT.1,
        SPOT.2,
        0.0,
        0.0,
        0.0,
        1.0,
        false,
    )
}

/// How many steps of `object`'s landblock have panicked so far.
fn panics(ts: &mut TestServer, object: ObjectGuid) -> u64 {
    let lb = ts
        .world
        .objects
        .get(object)
        .and_then(|o| o.current_landblock)
        .expect("on a landblock");
    action_queue_mut(&mut ts.world, Actor::Landblock(lb)).map_or(0, |q| q.act_exceptions())
}

// ------------------------------------------------------------------ a switch

fn switch_use_time() -> f64 {
    f64::from(TWITCH_FRAMES) / 30.0
}

/// A switch beside the character that has just been thrown, so that the next pull is refused.
fn resetting_switch(ts: &mut TestServer) -> ObjectGuid {
    let lever = place(ts, SWITCH_WCID, beside(0.5));
    let until = ts.world.now.unix_time + 600.0;
    ts.world
        .objects
        .get_mut(lever)
        .unwrap()
        .set_reset_timestamp(Some(until));
    lever
}

/// How many times the client was told the switch would not budge.
fn refusals(ts: &TestServer, client: ClientId) -> usize {
    ts.received::<CommunicationTextboxString>(client)
        .iter()
        .filter(|m| m.text.contains(STUCK))
        .count()
}

fn pull(ts: &mut TestServer, lever: ObjectGuid) {
    empyrean_world::world_objects::switch::switch_on_activate(&mut ts.world, lever, player());
}

/// A character that pulls a resetting switch and logs off before the switch's use ends is still
/// told, on its connection now at character select, that the switch would not budge.
#[test]
fn a_switch_refusal_that_comes_after_its_character_left_reaches_the_connection_it_had() {
    let (mut ts, client, _) = playing();
    let lever = resetting_switch(&mut ts);
    let before = panics(&mut ts, lever);
    let start = ts.seconds();
    pull(&mut ts, lever);
    log_off(&mut ts, client, PLAYER);
    assert!(
        ts.run_until(switch_use_time() - 1.0, |ts| released(ts)),
        "the character left before the switch's use ended"
    );
    assert_eq!(refusals(&ts, client), 0, "not yet");
    ts.advance(switch_use_time() - (ts.seconds() - start) + 1.0);
    assert_eq!(panics(&mut ts, lever), before, "no panic");
    assert_eq!(refusals(&ts, client), 1);
}

/// A character that pulls a resetting switch, drops and comes back on a new connection before
/// the switch's use ends is not told on the new one: the refusal went to the connection it had.
#[test]
fn a_switch_refusal_does_not_reach_a_character_back_on_a_new_connection() {
    let (mut ts, _, session) = playing();
    let lever = resetting_switch(&mut ts);
    let before = panics(&mut ts, lever);
    pull(&mut ts, lever);
    let now = ts.world.now;
    ts.world.net.terminate(
        session,
        SessionTerminationReason::NetworkTimeout,
        None,
        String::new(),
        now,
    );
    assert!(
        ts.run_until(4.0, |ts| released(ts)),
        "the character left before the switch's use ended"
    );
    let (client, _) = connect(&mut ts, ACCOUNT);
    enter(&mut ts, client, ACCOUNT, PLAYER);
    ts.advance(switch_use_time());
    assert_eq!(panics(&mut ts, lever), before, "no panic");
    assert_eq!(refusals(&ts, client), 0);
}

/// A character that stays is told the switch would not budge once its use ends.
#[test]
fn a_switch_refusal_reaches_a_character_that_stayed() {
    let (mut ts, client, _) = playing();
    let lever = resetting_switch(&mut ts);
    pull(&mut ts, lever);
    ts.advance(switch_use_time() - 0.5);
    assert_eq!(refusals(&ts, client), 0, "not yet");
    ts.advance(1.0);
    assert_eq!(refusals(&ts, client), 1);
}

// ------------------------------------------------------------------ the legacy chess game

/// A character that joins the legacy chess game and logs off at once has left by the game's end
/// 7 s later: the end finds no character and passes quietly.
#[test]
fn the_legacy_chess_game_ends_quietly_for_a_character_that_left_before_it() {
    let (mut ts, client, _) = playing();
    let board = place(&mut ts, BOARD_WCID, beside(5.0));
    assert!(empyrean_world::managers::property_manager::modify_bool(
        &ts.world,
        "chess_enabled",
        false
    ));
    let before = panics(&mut ts, board);
    let start = ts.seconds();
    empyrean_world::world_objects::game::act_on_join(&mut ts.world, board, player());
    log_off(&mut ts, client, PLAYER);
    assert!(
        ts.run_until(7.0, |ts| released(ts)),
        "left before the game's end"
    );
    ts.advance(7.0 - (ts.seconds() - start) + 1.0);
    assert_eq!(panics(&mut ts, board), before, "no panic");
}

// ------------------------------------------------------------------ the player killer log-off queue

/// `guid` is a player killer that has just fought.
fn fresh_from_battle(ts: &mut TestServer, guid: u32) {
    let now = ts.world.now.unix_time;
    let o = ts
        .world
        .objects
        .get_mut(ObjectGuid::new(guid))
        .expect("the character");
    o.set_property(
        PropertyInt::PlayerKillerStatus,
        PlayerKillerStatus::PK.0.cast_signed(),
    );
    o.set_property(PropertyFloat::LastPkAttackTimestamp, now);
}

/// How long a player killer's log-off is delayed.
fn pk_timer(ts: &TestServer) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let secs = empyrean_world::managers::property_manager::get_long(&ts.world, "pk_timer", 0, true)
        .item as f64;
    secs
}

/// Two player killers ask to log off, one after the other. The first one's connection drops and,
/// while it waits, it is forced out of the world at once (as a server shutdown or an operator's
/// deletion does): its character has left before its delayed log-off comes due. The second one
/// still leaves when its own delay is up, and the queue is left empty.
#[test]
fn a_delayed_player_killer_log_off_whose_character_left_does_not_hold_up_the_next() {
    let (mut ts, client, session) = playing();
    let (other, _) = connect(&mut ts, OTHER_ACCOUNT);
    enter(&mut ts, other, OTHER_ACCOUNT, OTHER);
    fresh_from_battle(&mut ts, PLAYER);
    fresh_from_battle(&mut ts, OTHER);
    log_off(&mut ts, client, PLAYER);
    ts.advance(0.2);
    log_off(&mut ts, other, OTHER);
    ts.advance(0.2);
    assert_eq!(
        ts.world.player_manager.players_pending_logoff.len(),
        2,
        "both delayed log-offs wait their turns"
    );

    let now = ts.world.now;
    ts.world.net.terminate(
        session,
        SessionTerminationReason::NetworkTimeout,
        None,
        String::new(),
        now,
    );
    assert!(
        ts.run_until(5.0, |ts| ts.world.net.session(session).is_none()),
        "the connection is gone"
    );
    assert!(
        player_manager::get_online_player(&ts.world, PLAYER).is_some(),
        "its delayed log-off holds the character in the world"
    );
    empyrean_world::sessions::log_off_player(&mut ts.world, session, true);
    assert!(
        ts.run_until(5.0, |ts| released(ts)),
        "the first character left"
    );
    assert!(
        player_manager::get_online_player(&ts.world, OTHER).is_some(),
        "the second has not yet"
    );

    ts.advance(pk_timer(&ts));
    assert!(
        player_manager::get_online_player(&ts.world, OTHER).is_none(),
        "the second character left when its delay was up"
    );
    assert!(ts.world.player_manager.players_pending_logoff.is_empty());
}
