//! ACE: Source/ACE.Server/WorldObjects/Managers/EmoteManager.cs::Enqueue
//! A step another object runs later for a character (an NPC's emote, a stone's binding, a game's
//! end, a log-off queue's turn) acts on the character that began it, as ACE's, which holds the
//! character itself: once that character has logged off and come back under the same guid, the
//! step does not reach the one now in the world, and the one that stayed still gets it. Nor
//! do the messages ACE sends the departed character over its connection.
//! Divergence: V599
//! Fixture: a virtual-time TestServer, isolated stores and synthetic dats whose motion table gives
//! the log-out gesture 1 s and the binding gesture 10 s.

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_assets::geometry::AnimFrame;
use dereth_assets::motion::{AnimData, MotionData};
use dereth_assets::{Animation, MotionTable};
use dereth_primitives::{DataId, NetQueue, ObjectId};
use dereth_protocol::login::{
    CharacterLoginCompleteNotification, LoginExecuteLogOffRequest, LoginSendEnterWorld,
    LoginSendEnterWorldRequest,
};
use empyrean_content::models::world::{Weenie, WeeniePropertiesEmote, WeeniePropertiesEmoteAction};
use empyrean_content::MemContent;
use empyrean_dat::fake::sample;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::{
    AccessLevel, EmoteCategory, EmoteType, MotionCommand as Mc, MotionStance, PositionType,
    PropertyBool, PropertyDataId, PropertyFloat, PropertyInt, PropertyInt64, PropertyString,
    WeenieType,
};
use empyrean_entity::models::properties_emote::PropertiesEmote;
use empyrean_entity::models::properties_emote_action::PropertiesEmoteAction;
use empyrean_entity::{Biota, ObjectGuid, Position};
use empyrean_net::{SessionId, SessionState};
use empyrean_testkit::{land, ClientId, EmptyShard, TestServer};
use empyrean_world::managers::world_manager::WorldStatusState;
use empyrean_world::managers::{guid_manager, landblock_manager, player_manager};
use empyrean_world::physics::phys_ext;
use empyrean_world::world_objects::container;
use empyrean_world::world_objects::managers::emote_manager;
use empyrean_world::world_objects::world_object::CtorEnv;
use empyrean_world::World;

use crate::inventory::trade::{got, weenie_errors};

const ACCOUNT: &str = "acct";
const PLAYER: u32 = 0x5000_0001;
/// A second character, on its own account, who swears allegiance to the first.
const VASSAL: u32 = 0x5000_0002;
const VASSAL_ACCOUNT: &str = "acct2";
const PLAYER_SETUP: u32 = 0x0200_0001;
const START: u16 = 0xA9B4;
const HEIGHT: u8 = 47;
/// Where the character stands: cell 0x19 of the start landblock.
const SPOT: (f32, f32, f32) = (84.0, 7.1, 94.005);

const NPC_WCID: u32 = 2;
const CHARM_WCID: u32 = 3;
const LIFESTONE_WCID: u32 = 4;
const BINDSTONE_WCID: u32 = 5;
const BOARD_WCID: u32 = 6;
const ALLEGIANCE_WCID: u32 = 7;
/// The legacy game's pieces: drudges from this wcid on, mosswarts 10 later.
const PIECE_WCID: u32 = 10;
const PIECES: [&str; 6] = ["pawn", "rook", "knight", "bishop", "queen", "king"];

const MT: u32 = 0x0900_0310;
const CYCLE: u32 = 0x0300_0210;
const LOGOUT: u32 = 0x0300_0213;
const SANCTUARY: u32 = 0x0300_0215;
const NC: u32 = MotionStance::NonCombat.0;

/// The log-out gesture: 30 frames at 30 a second.
const LOGOUT_FRAMES: u32 = 30;
/// The binding gesture: 300 frames at 30 a second, long enough to log off and back in during it.
const SANCTUARY_FRAMES: u32 = 300;

/// How long after its first step an NPC's or item's emote set gives its reward.
const REWARD_DELAY: f32 = 20.0;
/// The reward.
const REWARD_XP: i64 = 1000;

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

/// The character's motion table: peace, and from its `Ready` the log-out and binding gestures.
fn dats() -> Arc<empyrean_dat::DatManager> {
    let mut style_defaults = BTreeMap::new();
    style_defaults.insert(NC, Mc::Ready.0);
    let cycles = vec![data(key(NC, Mc::Ready.0), vec![anim(CYCLE)])];
    let mut links = BTreeMap::new();
    links.insert(
        key(NC, Mc::Ready.0),
        vec![
            data(Mc::LogOut.0, vec![anim(LOGOUT)]),
            data(Mc::Sanctuary.0, vec![anim(SANCTUARY)]),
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
        .with_portal(SANCTUARY, animation(SANCTUARY, SANCTUARY_FRAMES))
        .build()
        .expect("fake dats")
}

fn emote_action(t: EmoteType, delay: f32) -> PropertiesEmoteAction {
    PropertiesEmoteAction {
        r#type: t.0.cast_unsigned(),
        delay,
        ..PropertiesEmoteAction::default()
    }
}

/// An emote set that says something at once and gives [`REWARD_XP`] [`REWARD_DELAY`] s later.
fn reward_set(category: EmoteCategory) -> PropertiesEmote {
    let mut tell = emote_action(EmoteType::Tell, 0.0);
    tell.message = Some("Wait here.".to_owned());
    let mut award = emote_action(EmoteType::AwardNoShareXP, REWARD_DELAY);
    award.amount_64 = Some(REWARD_XP);
    let mut thanks = emote_action(EmoteType::Tell, 0.0);
    thanks.message = Some("Well done.".to_owned());
    PropertiesEmote {
        category,
        probability: 1.0,
        properties_emote_action: vec![tell, award, thanks],
        ..PropertiesEmote::default()
    }
}

/// The charm's weenie row: an item whose use runs [`reward_set`].
fn charm_weenie() -> Weenie {
    let set = reward_set(EmoteCategory::Use);
    let mut charm = Weenie::new(CHARM_WCID, "charm", WeenieType::Generic)
        .with_string(PropertyString::Name, "Charm")
        .with_did(PropertyDataId::Setup, land::TEST_SETUP)
        .with_int(PropertyInt::EncumbranceVal, 5);
    charm.weenie_properties_emote = vec![WeeniePropertiesEmote {
        object_id: CHARM_WCID,
        category: set.category.0.cast_unsigned(),
        probability: 1.0,
        weenie_properties_emote_action: set
            .properties_emote_action
            .iter()
            .enumerate()
            .map(|(i, a)| WeeniePropertiesEmoteAction {
                order: u32::try_from(i).expect("a few actions"),
                r#type: a.r#type,
                delay: a.delay,
                message: a.message.clone(),
                amount_64: a.amount_64,
                ..WeeniePropertiesEmoteAction::default()
            })
            .collect(),
        ..WeeniePropertiesEmote::default()
    }];
    charm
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
            Weenie::new(NPC_WCID, "guard", WeenieType::Creature)
                .with_string(PropertyString::Name, "Guard")
                .with_did(PropertyDataId::Setup, land::TEST_SETUP),
        )
        .weenie(charm_weenie())
        .weenie(Weenie::new(
            ALLEGIANCE_WCID,
            "allegiance",
            WeenieType::Allegiance,
        ))
        .weenie(
            Weenie::new(LIFESTONE_WCID, "lifestone", WeenieType::LifeStone)
                .with_string(PropertyString::Name, "Life Stone")
                .with_string(PropertyString::UseMessage, "You have attuned your spirit.")
                .with_did(PropertyDataId::Setup, land::TEST_SETUP)
                .with_float(PropertyFloat::UseRadius, 2.0)
                .with_bool(PropertyBool::Stuck, true),
        )
        .weenie(
            Weenie::new(BINDSTONE_WCID, "bindstone", WeenieType::AllegianceBindstone)
                .with_string(PropertyString::Name, "Allegiance Bindstone")
                .with_string(
                    PropertyString::UseMessage,
                    "You have bound your allegiance.",
                )
                .with_did(PropertyDataId::Setup, land::TEST_SETUP)
                .with_float(PropertyFloat::UseRadius, 2.0)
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

/// A server with the characters seeded (their motion table the one above), and no client yet.
fn server() -> TestServer {
    let setup = |w: &mut World| {
        seed(w, ACCOUNT, PLAYER, "Aldric", 0.0);
        seed(w, VASSAL_ACCOUNT, VASSAL, "Brannoc", 4.0);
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

/// The character logs off on its client and, once it has left the world, enters it again from
/// the same client. Returns how many seconds that took.
fn log_off_and_back(ts: &mut TestServer, client: ClientId) -> f64 {
    let before = ts.world.objects.incarnation(player());
    let start = ts.seconds();
    ts.send_message(
        client,
        NetQueue::Logon,
        &LoginExecuteLogOffRequest {
            character: ObjectId(PLAYER),
        },
    );
    assert!(
        ts.run_until(15.0, |ts| ts.world.objects.get(player()).is_none()),
        "the character leaves the world"
    );
    enter(ts, client, ACCOUNT, PLAYER);
    assert_ne!(
        ts.world.objects.incarnation(player()),
        before,
        "another object holds the guid"
    );
    ts.seconds() - start
}

/// The character's connection drops and, once it has left the world, it comes back on a new
/// client. Returns the new client and how many seconds that took.
fn drop_and_back(ts: &mut TestServer, session: SessionId) -> (ClientId, f64) {
    let before = ts.world.objects.incarnation(player());
    let start = ts.seconds();
    let now = ts.world.now;
    ts.world.net.terminate(
        session,
        empyrean_net::enums::SessionTerminationReason::NetworkTimeout,
        None,
        String::new(),
        now,
    );
    assert!(
        ts.run_until(15.0, |ts| ts.world.objects.get(player()).is_none()),
        "the character leaves the world"
    );
    let (client, _) = connect(ts, ACCOUNT);
    enter(ts, client, ACCOUNT, PLAYER);
    assert_ne!(
        ts.world.objects.incarnation(player()),
        before,
        "another object holds the guid"
    );
    (client, ts.seconds() - start)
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

fn total_xp(ts: &TestServer) -> i64 {
    ts.world
        .objects
        .get(player())
        .and_then(|o| o.get_property(PropertyInt64::TotalExperience))
        .unwrap_or(0)
}

// ------------------------------------------------------------------ an NPC's emote set

/// A tell to the character (`Communication_HearDirectSpeech`'s game event).
const TELL: u32 = 0x02BD;

/// An NPC standing next to the character, whose use runs [`reward_set`].
fn guard(ts: &mut TestServer) -> ObjectGuid {
    let npc = place(ts, NPC_WCID, beside(1.0));
    ts.world
        .objects
        .get_mut(npc)
        .unwrap()
        .biota
        .properties_emote = Some(Arc::new(vec![reward_set(EmoteCategory::Use)]));
    npc
}

/// A character that logs off and comes back while an NPC's emote set waits to reward it does not
/// get the reward, nor any later step of the set; the NPC finishes the set and is free again.
#[test]
fn an_npcs_reward_after_a_delay_does_not_reach_a_character_that_logged_off_and_came_back() {
    let (mut ts, client, _) = playing();
    let npc = guard(&mut ts);
    emote_manager::on_use(&mut ts.world, npc, player());
    assert!(emote_manager::is_busy(&ts.world, npc));

    let took = log_off_and_back(&mut ts, client);
    assert!(
        took < f64::from(REWARD_DELAY),
        "back in {took:.2} s, before the reward"
    );
    let from = ts.received_raw(client).len();
    ts.advance(f64::from(REWARD_DELAY) - took + 1.0);
    assert_eq!(total_xp(&ts), 0, "no reward");
    assert_eq!(
        got(&ts, client, from)
            .iter()
            .filter(|g| g.kind == TELL)
            .count(),
        0,
        "none of the set's tells"
    );
    assert!(!emote_manager::is_busy(&ts.world, npc), "the set is done");
}

/// A character that stays gets the NPC's reward when its delay is up.
#[test]
fn an_npcs_reward_after_a_delay_reaches_a_character_that_stayed() {
    let (mut ts, _, _) = playing();
    let npc = guard(&mut ts);
    emote_manager::on_use(&mut ts.world, npc, player());
    ts.advance(f64::from(REWARD_DELAY) - 0.5);
    assert_eq!(total_xp(&ts), 0, "not yet");
    ts.advance(1.0);
    assert_eq!(total_xp(&ts), REWARD_XP);
    assert!(!emote_manager::is_busy(&ts.world, npc), "the set is done");
}

// ------------------------------------------------------------------ an item's emote set

/// The character carries a charm whose use runs [`reward_set`].
fn charm(ts: &mut TestServer) -> ObjectGuid {
    let w = &mut ts.world;
    let weenie = w
        .content
        .get_cached_weenie(CHARM_WCID)
        .expect("charm weenie");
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
    assert!(container::try_add_to_inventory(
        w,
        player(),
        guid,
        0,
        false,
        true
    ));
    ts.advance(0.1);
    guid
}

/// A charm used just before its character logs off comes back with it as a new object; the set
/// the old one began ends there, and the charm the character carries now runs its own when used.
#[test]
fn an_items_emotes_begun_before_its_character_logged_off_end_with_the_departed_item() {
    let (mut ts, client, _) = playing();
    let charm = charm(&mut ts);
    emote_manager::on_use(&mut ts.world, charm, player());
    let before = ts.world.objects.incarnation(charm);

    let took = log_off_and_back(&mut ts, client);
    assert!(
        ts.world
            .objects
            .incarnation(charm)
            .is_some_and(|i| Some(i) != before),
        "the charm came back with the character"
    );
    ts.advance(f64::from(REWARD_DELAY) - took + 1.0);
    assert_eq!(total_xp(&ts), 0, "no reward from the departed charm's set");

    emote_manager::on_use(&mut ts.world, charm, player());
    ts.advance(f64::from(REWARD_DELAY) + 1.0);
    assert_eq!(total_xp(&ts), REWARD_XP, "the charm's own set rewards");
}

// ------------------------------------------------------------------ a lifestone

fn sanctuary(ts: &TestServer) -> Option<Position> {
    ts.world
        .objects
        .get(player())
        .and_then(empyrean_world::world_objects::world_object::WorldObject::sanctuary)
}

fn bind_time() -> f64 {
    f64::from(SANCTUARY_FRAMES) / 30.0
}

/// A character that logs off during its binding gesture at a lifestone and comes back before the
/// gesture would have ended is not bound by it.
#[test]
fn a_lifestone_does_not_bind_a_character_that_logged_off_during_the_binding_and_came_back() {
    let (mut ts, client, _) = playing();
    let stone = place(&mut ts, LIFESTONE_WCID, beside(0.5));
    empyrean_world::world_objects::lifestone::lifestone_act_on_use(&mut ts.world, stone, player());
    let took = log_off_and_back(&mut ts, client);
    assert!(
        took < bind_time(),
        "back in {took:.2} s, during the binding"
    );
    let from = ts.received_raw(client).len();
    ts.advance(bind_time() - took + 1.0);
    assert!(sanctuary(&ts).is_none(), "not bound");
    assert!(
        weenie_errors(&got(&ts, client, from)).is_empty(),
        "told nothing"
    );
}

/// Lands `bind` (a stone's use) so that its binding ends between the end of the character's
/// log-out and its release, when it has no body: the stone's step takes the character as out of
/// reach (ACE measures from the destroyed body, whose cell is cleared), without a panic. Returns
/// the weenie errors the client got from the use on.
fn bind_while_leaving(
    ts: &mut TestServer,
    client: ClientId,
    session: SessionId,
    stone: ObjectGuid,
    bind: fn(&mut World, ObjectGuid, ObjectGuid),
) -> Vec<u32> {
    let lb = ts
        .world
        .objects
        .get(stone)
        .and_then(|o| o.current_landblock)
        .expect("on a landblock");
    let exceptions = |ts: &mut TestServer| {
        empyrean_world::entity::actions::i_actor::action_queue_mut(
            &mut ts.world,
            empyrean_world::entity::actions::i_actor::Actor::Landblock(lb),
        )
        .map_or(0, |q| q.act_exceptions())
    };
    let before = exceptions(ts);
    let from = ts.received_raw(client).len();
    bind(&mut ts.world, stone, player());
    ts.advance(bind_time() - 4.0);
    ts.send_message(
        client,
        NetQueue::Logon,
        &LoginExecuteLogOffRequest {
            character: ObjectId(PLAYER),
        },
    );
    ts.advance(4.5);
    assert!(
        player_manager::get_online_player(&ts.world, PLAYER).is_none()
            && ts.world.objects.get(player()).is_some()
            && ts.world.sessions.player(session) == Some(player()),
        "the binding ended between the log-out's end and the character's release"
    );
    assert_eq!(exceptions(ts), before, "no panic");
    weenie_errors(&got(ts, client, from))
}

fn moved_too_far() -> u32 {
    empyrean_entity::enums::WeenieError::YouHaveMovedTooFar
        .0
        .cast_unsigned()
}

/// A character whose binding at a lifestone ends while it is leaving the world (its body gone) is
/// not bound and is told it moved too far, and the stone carries on.
#[test]
fn a_lifestone_binding_that_ends_while_its_character_is_leaving_the_world_is_out_of_reach() {
    let (mut ts, client, session) = playing();
    let stone = place(&mut ts, LIFESTONE_WCID, beside(0.5));
    let errors = bind_while_leaving(
        &mut ts,
        client,
        session,
        stone,
        empyrean_world::world_objects::lifestone::lifestone_act_on_use,
    );
    assert_eq!(errors, [moved_too_far()]);
    assert!(sanctuary(&ts).is_none(), "not bound");
}

/// A character that stays through its binding gesture is bound where it stands.
#[test]
fn a_lifestone_binds_a_character_that_stayed() {
    let (mut ts, _, _) = playing();
    let stone = place(&mut ts, LIFESTONE_WCID, beside(0.5));
    empyrean_world::world_objects::lifestone::lifestone_act_on_use(&mut ts.world, stone, player());
    ts.advance(bind_time() - 0.5);
    assert!(sanctuary(&ts).is_none(), "not yet");
    ts.advance(1.0);
    let bound = sanctuary(&ts).expect("bound");
    assert_eq!(bound.cell(), 0xA9B4_0019);
}

// ------------------------------------------------------------------ an allegiance bindstone

fn allegiance_sanctuary(ts: &TestServer) -> Option<Position> {
    empyrean_world::world_objects::player_allegiance::i_player_allegiance(
        &ts.world,
        empyrean_world::entity::i_player::IPlayer::Online(player()),
    )
    .and_then(|a| ts.world.objects.get(a))
    .and_then(empyrean_world::world_objects::world_object::WorldObject::sanctuary)
}

/// The character in the world as the monarch of an allegiance (the second character swore to
/// it), next to a bindstone.
fn monarch_at_a_bindstone() -> (TestServer, ClientId, ObjectGuid) {
    let (mut ts, client, _) = playing();
    let (vassal, _) = connect(&mut ts, VASSAL_ACCOUNT);
    enter(&mut ts, vassal, VASSAL_ACCOUNT, VASSAL);
    empyrean_world::world_objects::player_allegiance::swear_allegiance(
        &mut ts.world,
        ObjectGuid::new(VASSAL),
        PLAYER,
        true,
        true,
    );
    ts.advance(0.5);
    assert!(
        empyrean_world::world_objects::player_allegiance::i_player_allegiance(
            &ts.world,
            empyrean_world::entity::i_player::IPlayer::Online(player()),
        )
        .is_some(),
        "a monarch"
    );
    let stone = place(&mut ts, BINDSTONE_WCID, beside(0.5));
    (ts, client, stone)
}

/// A monarch that logs off during its binding gesture at an allegiance bindstone and comes back
/// before the gesture would have ended does not bind its allegiance there.
#[test]
fn a_bindstone_does_not_bind_for_a_character_that_logged_off_during_the_binding_and_came_back() {
    let (mut ts, client, stone) = monarch_at_a_bindstone();
    empyrean_world::world_objects::bindstone::bindstone_act_on_use(&mut ts.world, stone, player());
    let took = log_off_and_back(&mut ts, client);
    assert!(
        took < bind_time(),
        "back in {took:.2} s, during the binding"
    );
    assert!(
        empyrean_world::world_objects::player_allegiance::i_player_allegiance(
            &ts.world,
            empyrean_world::entity::i_player::IPlayer::Online(player()),
        )
        .is_some(),
        "still the monarch"
    );
    let from = ts.received_raw(client).len();
    ts.advance(bind_time() - took + 1.0);
    assert!(allegiance_sanctuary(&ts).is_none(), "not bound");
    assert!(
        weenie_errors(&got(&ts, client, from)).is_empty(),
        "told nothing"
    );
}

/// A monarch whose binding at an allegiance bindstone ends while it is leaving the world (its body
/// gone) does not bind its allegiance and is told it moved too far, and the stone carries on.
#[test]
fn a_bindstone_binding_that_ends_while_its_character_is_leaving_the_world_is_out_of_reach() {
    let (mut ts, client, stone) = monarch_at_a_bindstone();
    let session =
        player_manager::player_session(&ts.world, player()).expect("the character's session");
    let errors = bind_while_leaving(
        &mut ts,
        client,
        session,
        stone,
        empyrean_world::world_objects::bindstone::bindstone_act_on_use,
    );
    assert_eq!(errors, [moved_too_far()]);
    assert!(allegiance_sanctuary(&ts).is_none(), "not bound");
}

/// A monarch that stays through its binding gesture binds its allegiance where it stands.
#[test]
fn a_bindstone_binds_the_allegiance_of_a_character_that_stayed() {
    let (mut ts, _, stone) = monarch_at_a_bindstone();
    empyrean_world::world_objects::bindstone::bindstone_act_on_use(&mut ts.world, stone, player());
    ts.advance(bind_time() - 0.5);
    assert!(allegiance_sanctuary(&ts).is_none(), "not yet");
    ts.advance(1.0);
    assert!(allegiance_sanctuary(&ts).is_some(), "bound");
}

// ------------------------------------------------------------------ the legacy chess game

fn chess_counters(ts: &TestServer) -> (Option<i32>, Option<i32>) {
    let o = ts.world.objects.get(player()).expect("the character");
    (
        o.get_property(PropertyInt::ChessGamesLost),
        o.get_property(PropertyInt::ChessTotalGames),
    )
}

/// How many game-over events the client got from message `from` on.
fn game_overs(ts: &TestServer, client: ClientId, from: usize) -> usize {
    got(ts, client, from)
        .iter()
        .filter(|g| g.kind == GAME_OVER)
        .count()
}

/// The game-over event (`Game_GameOver`).
const GAME_OVER: u32 = 0x028C;

/// The character joins a board's game with chess turned off: the legacy game, whose end comes
/// 7 s later.
fn join_legacy_game(ts: &mut TestServer) -> ObjectGuid {
    let board = place(ts, BOARD_WCID, beside(5.0));
    assert!(empyrean_world::managers::property_manager::modify_bool(
        &ts.world,
        "chess_enabled",
        false
    ));
    empyrean_world::world_objects::game::act_on_join(&mut ts.world, board, player());
    board
}

/// The legacy game's end does not count a lost game for a character that logged off after
/// joining and came back before it.
#[test]
fn the_legacy_chess_game_does_not_count_for_a_character_that_logged_off_and_came_back() {
    let (mut ts, client, _) = playing();
    join_legacy_game(&mut ts);
    let took = log_off_and_back(&mut ts, client);
    assert!(took < 7.0, "back in {took:.2} s, before the game's end");
    ts.advance(7.0 - took + 1.0);
    assert_eq!(chess_counters(&ts), (None, None));
}

/// A character whose connection dropped after joining and that came back before the legacy game
/// ends is sent neither of the game's ends.
#[test]
fn the_legacy_chess_game_sends_no_end_to_a_character_that_dropped_and_came_back() {
    let (mut ts, _, session) = playing();
    join_legacy_game(&mut ts);
    let (client, took) = drop_and_back(&mut ts, session);
    assert!(
        took < 5.0,
        "back in {took:.2} s, before the game's first end"
    );
    let from = ts.received_raw(client).len();
    ts.advance(7.0 - took + 1.0);
    assert_eq!(game_overs(&ts, client, from), 0, "no game's end sent");
    assert_eq!(chess_counters(&ts), (None, None));
}

/// A character that stays has the legacy game counted as lost.
#[test]
fn the_legacy_chess_game_counts_for_a_character_that_stayed() {
    let (mut ts, client, _) = playing();
    let from = ts.received_raw(client).len();
    join_legacy_game(&mut ts);
    ts.advance(8.0);
    assert_eq!(chess_counters(&ts), (Some(1), Some(1)));
    assert_eq!(
        game_overs(&ts, client, from),
        2,
        "both of the game's ends sent"
    );
}

// ------------------------------------------------------------------ the log-off queues

/// The character is a player killer that has just fought.
fn fresh_from_battle(ts: &mut TestServer) {
    let now = ts.world.now.unix_time;
    let o = ts.world.objects.get_mut(player()).expect("the character");
    o.set_property(
        PropertyInt::PlayerKillerStatus,
        empyrean_entity::enums::PlayerKillerStatus::PK
            .0
            .cast_signed(),
    );
    o.set_property(PropertyFloat::LastPkAttackTimestamp, now);
}

fn ask_to_log_off(ts: &mut TestServer, client: ClientId) {
    ts.send_message(
        client,
        NetQueue::Logon,
        &LoginExecuteLogOffRequest {
            character: ObjectId(PLAYER),
        },
    );
    ts.advance(0.2);
}

/// A player killer's delayed log-off still waiting when another object holds the character's guid
/// (the character back in the world, whose own last log-out is past) does not log that one off.
/// No ordinary log-out leaves such an entry behind, so the character's return is made directly.
#[test]
fn a_delayed_player_killer_log_off_does_not_log_off_the_character_back_in_the_world() {
    let (mut ts, client, _) = playing();
    fresh_from_battle(&mut ts);
    ask_to_log_off(&mut ts, client);
    assert_eq!(
        ts.world.player_manager.players_pending_logoff.len(),
        1,
        "the delayed log-off waits its turn"
    );

    let mut back = ts.world.objects.remove(player()).expect("the character");
    back.incarnation = 0;
    back.set_property(
        PropertyFloat::LogoffTimestamp,
        ts.world.now.unix_time - 60.0,
    );
    ts.world.objects.insert(back).expect("the guid is free");
    ts.advance(5.0);
    assert!(
        player_manager::get_online_player(&ts.world, PLAYER).is_some()
            && ts
                .world
                .objects
                .get(player())
                .is_some_and(|o| o.current_landblock.is_some()),
        "still in the world"
    );
    assert!(ts.world.player_manager.players_pending_logoff.is_empty());
}

/// A player killer that asks to log off leaves when its delay is up.
#[test]
fn a_delayed_player_killer_log_off_logs_off_the_character_when_its_time_is_up() {
    let (mut ts, client, _) = playing();
    fresh_from_battle(&mut ts);
    ask_to_log_off(&mut ts, client);
    ts.advance(15.0);
    assert!(player_manager::get_online_player(&ts.world, PLAYER).is_some());
    ts.advance(10.0);
    assert!(player_manager::get_online_player(&ts.world, PLAYER).is_none());
}

fn final_log_off_minutes() -> f64 {
    player_manager::player_final_logout_duration().total_seconds()
}

/// A forced final log-off left behind for a character that has left the world does not force
/// off the character that comes back.
#[test]
fn a_final_log_off_left_for_a_departed_character_does_not_force_off_the_one_back() {
    let (mut ts, client, session) = playing();
    ask_to_log_off(&mut ts, client);
    assert!(
        ts.run_until(3.0, |ts| player_manager::get_online_player(
            &ts.world, PLAYER
        )
        .is_none()),
        "the log-out finished"
    );
    assert_eq!(
        ts.world.sessions.player(session),
        Some(player()),
        "not released yet"
    );
    player_manager::add_player_to_final_logoff_queue(&mut ts.world, player());
    assert!(
        ts.run_until(10.0, |ts| ts.world.objects.get(player()).is_none()),
        "released"
    );
    enter(&mut ts, client, ACCOUNT, PLAYER);
    ts.advance(final_log_off_minutes() + 5.0);
    assert!(
        player_manager::get_online_player(&ts.world, PLAYER).is_some(),
        "still in the world"
    );
}

/// A forced final log-off for the character in the world forces it off when its time is up.
#[test]
fn a_final_log_off_forces_off_the_character_in_the_world_when_its_time_is_up() {
    let (mut ts, _, _) = playing();
    player_manager::add_player_to_final_logoff_queue(&mut ts.world, player());
    ts.advance(final_log_off_minutes() - 5.0);
    assert!(player_manager::get_online_player(&ts.world, PLAYER).is_some());
    ts.advance(10.0);
    assert!(player_manager::get_online_player(&ts.world, PLAYER).is_none());
}
