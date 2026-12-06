//! ACE: Source/ACE.Server/WorldObjects/Player_Tick.cs::Player_Tick
//! A character's delayed steps run only on the character that began them: a step still waiting
//! when the character logs out is left with it, and the character back in the world under the
//! same guid never runs it. Each kind is shown with the character back before the step is due:
//! a recall, a confirmation's timeout, the death of a character that has already logged out, a
//! healing kit, PK Lite entry, the missing experience given at login, the move after a failed
//! entry and the shutdown notice. A character that stays in the world still recalls and still has
//! its confirmations time out.
//! Fixture: a virtual-time TestServer, isolated stores and synthetic dats whose motion table gives
//! the log-out gesture, the death and PK Lite entry the end-of-retail human lengths, and the heal a
//! longer one than a dropped client takes to come back. A clean log-out comes back on the same
//! client once it is back at character select; a dropped client comes back on a new one, from a
//! table with no log-out gesture so that the character leaves at once (a fast reconnect).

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
use dereth_protocol::objects::EffectsPlayerTeleport;
use empyrean_content::models::world::Weenie;
use empyrean_content::MemContent;
use empyrean_dat::fake::sample;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::{
    AccessLevel, ConfirmationType, MotionCommand as Mc, MotionStance, PlayerKillerStatus,
    PositionType, PropertyAttribute2nd, PropertyDataId, PropertyFloat, PropertyInt, PropertyInt64,
    PropertyString, WeenieType,
};
use empyrean_entity::{Biota, ObjectGuid};
use empyrean_net::enums::SessionTerminationReason;
use empyrean_net::{SessionId, SessionState};
use empyrean_testkit::{land, ClientId, EmptyShard, TestServer};
use empyrean_world::entity::confirmation::Confirmation;
use empyrean_world::factories::world_object_factory;
use empyrean_world::managers::world_manager::WorldStatusState;
use empyrean_world::managers::{guid_manager, player_manager};
use empyrean_world::physics::phys_ext;
use empyrean_world::world_objects::managers::confirmation_manager;
use empyrean_world::world_objects::{healer, player, player_location};
use empyrean_world::World;

const ACCOUNT: &str = "acct";
const PLAYER: u32 = 0x5000_0001;
const PLAYER_SETUP: u32 = 0x0200_0001;
const START: u16 = 0xA9B4;
const HEIGHT: u8 = 47;

const CORPSE_WCID: u32 = 21;
const KIT_WCID: u32 = 22;
const MARKETPLACE_WCID: u32 = 23;

const MT: u32 = 0x0900_0310;
const CYCLE: u32 = 0x0300_0210;
const STANCE: u32 = 0x0300_0211;
const LOGOUT: u32 = 0x0300_0213;
const DEAD: u32 = 0x0300_0214;
const HEAL: u32 = 0x0300_0215;
const PK_LITE: u32 = 0x0300_0216;
const NC: u32 = MotionStance::NonCombat.0;
const HC: u32 = MotionStance::HandCombat.0;

/// The end-of-retail human log-out gesture: 170 frames at 30 a second, 5.67 s.
const LOGOUT_FRAMES: u32 = 170;
/// The end-of-retail human death: 32 frames at 30 a second, 1.07 s.
const DEAD_FRAMES: u32 = 32;
/// The heal on oneself, 4 s. The end-of-retail human one is 1.47 s (22 frames forward and back at
/// 30 a second), shorter than this transport takes to close a dropped client and let it back.
const HEAL_FRAMES: u32 = 120;
/// The end-of-retail human PK Lite entry: 309 frames at 30 a second, 10.3 s.
const PK_LITE_FRAMES: u32 = 309;

/// The marketplace recall's fixed wait.
const MARKETPLACE_RECALL: f64 = 14.0;

/// How the character leaves: a clean log-out with the retail gesture, or a dropped client with
/// no gesture.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leave {
    Clean,
    Dropped,
}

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

/// The human, the corpse a death leaves, a healing kit, the marketplace portal (its drop on this
/// land) and the Vitae spell's world-database row.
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
        .weenie(
            Weenie::new(KIT_WCID, "healingkit", WeenieType::Healer)
                .with_string(PropertyString::Name, "Healing Kit")
                .with_int(
                    PropertyInt::BoosterEnum,
                    i32::from(PropertyAttribute2nd::Health.0),
                )
                .with_int(PropertyInt::BoostValue, 5000)
                .with_float(PropertyFloat::HealkitMod, 1.0)
                .with_int(PropertyInt::Structure, 10)
                .with_int(PropertyInt::MaxStructure, 10),
        )
        .weenie(
            Weenie::new(MARKETPLACE_WCID, "portalmarketplace", WeenieType::Portal).with_position(
                PositionType::Destination,
                0xAAB4_0019,
                [84.0, 7.1, 94.005],
                [1.0, 0.0, 0.0, 0.0],
            ),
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
/// `Ready` into the death, the heal on oneself, PK Lite entry and, for a clean log-out, the
/// log-out gesture.
fn dats(leave: Leave) -> Arc<empyrean_dat::DatManager> {
    let mut cycles = Vec::new();
    let mut style_defaults = BTreeMap::new();
    for style in [NC, HC] {
        style_defaults.insert(style, Mc::Ready.0);
        cycles.push(data(key(style, Mc::Ready.0), vec![anim(CYCLE)]));
    }
    cycles.push(data(key(NC, Mc::Dead.0), vec![anim(CYCLE)]));
    let mut from_peace = vec![
        data(HC, vec![anim(STANCE)]),
        data(Mc::Dead.0, vec![anim(DEAD)]),
        data(Mc::SkillHealSelf.0, vec![anim(HEAL)]),
        data(Mc::EnterPKLite.0, vec![anim(PK_LITE)]),
    ];
    if leave == Leave::Clean {
        from_peace.push(data(Mc::LogOut.0, vec![anim(LOGOUT)]));
    }
    let mut links = BTreeMap::new();
    links.insert(key(NC, Mc::Ready.0), from_peace);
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
        .with_xp_table(sample::xp_table())
        .with_skill_table(sample::skill_table())
        .with_spell_table(spell_table())
        .with_portal(MT, table)
        .with_portal(CYCLE, animation(CYCLE, 10))
        .with_portal(STANCE, animation(STANCE, 15))
        .with_portal(LOGOUT, animation(LOGOUT, LOGOUT_FRAMES))
        .with_portal(DEAD, animation(DEAD, DEAD_FRAMES))
        .with_portal(HEAL, animation(HEAL, HEAL_FRAMES))
        .with_portal(PK_LITE, animation(PK_LITE, PK_LITE_FRAMES))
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

/// A server with the character seeded (its motion table the one above; `seed` adds to its
/// record), and no client yet.
fn server(leave: Leave, seed: impl FnOnce(&mut Biota)) -> TestServer {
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
        seed(&mut biota);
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
    let mut ts = TestServer::with_setup(dats(leave), setup);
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

fn g() -> ObjectGuid {
    ObjectGuid::new(PLAYER)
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

/// The character enters the world from client `id` and the client finishes loading it.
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
    ts.send_game_action(id, &CharacterLoginCompleteNotification);
    ts.advance(0.2);
}

/// A server and the character in the world on its first client.
fn in_world(leave: Leave, seed: impl FnOnce(&mut Biota)) -> (TestServer, ClientId, SessionId) {
    let mut ts = server(leave, seed);
    let (client, session) = connect(&mut ts);
    enter(&mut ts, client);
    (ts, client, session)
}

/// Whether the character has left the world and nothing holds it any more.
fn released(ts: &TestServer) -> bool {
    player_manager::get_online_player(&ts.world, PLAYER).is_none()
        && !ts.world.objects.contains(g())
}

/// The character logs out with its gesture, and the same client enters it again as soon as it is
/// back at character select.
fn log_out_and_back(ts: &mut TestServer, client: ClientId, session: SessionId) {
    ts.send_message(
        client,
        NetQueue::Logon,
        &LoginExecuteLogOffRequest {
            character: ObjectId(PLAYER),
        },
    );
    assert!(
        ts.run_until(10.0, |ts| released(ts)
            && ts
                .world
                .sessions
                .get(session)
                .is_some_and(|s| s.state == SessionState::AuthConnected)),
        "logged out, back at character select"
    );
    let incarnation = ts.world.objects.incarnation(g());
    enter(ts, client);
    assert_ne!(ts.world.objects.incarnation(g()), incarnation);
}

/// The client drops, the character leaves at once, and the account comes back from a new client.
fn drop_and_back(ts: &mut TestServer, session: SessionId) -> ClientId {
    let now = ts.world.now;
    ts.world.net.terminate(
        session,
        SessionTerminationReason::NetworkTimeout,
        None,
        String::new(),
        now,
    );
    assert!(
        ts.run_until(4.0, |ts| released(ts)
            && ts.world.sessions.get(session).is_none()),
        "the character has left"
    );
    let (client, _) = connect(ts);
    enter(ts, client);
    client
}

/// How many times the client was sent into portal space.
fn teleports(ts: &TestServer, client: ClientId) -> usize {
    ts.received::<EffectsPlayerTeleport>(client).len()
}

/// How many chat lines the client was sent that hold `text`.
fn lines_with(ts: &TestServer, client: ClientId, text: &str) -> usize {
    ts.received::<CommunicationTextboxString>(client)
        .iter()
        .filter(|m| m.text.contains(text))
        .count()
}

/// A marketplace recall, then out and back before the recall's 14 s are up: the returned
/// character is not recalled, and stays where it entered.
#[test]
fn a_marketplace_recall_begun_before_a_log_out_does_not_move_the_character_back_in_the_world() {
    let (mut ts, client, session) = in_world(Leave::Clean, |_| {});
    let recall_at = ts.seconds();
    player_location::handle_action_tele_to_market_place(&mut ts.world, g());
    log_out_and_back(&mut ts, client, session);
    let back_after = ts.seconds() - recall_at;
    assert!(
        back_after < MARKETPLACE_RECALL,
        "back {back_after:.2} s after the recall began"
    );
    let before = teleports(&ts, client);
    ts.advance(MARKETPLACE_RECALL - back_after + 1.0);
    assert_eq!(teleports(&ts, client), before, "no teleport");
    let o = ts.world.objects.get(g()).expect("in the world");
    assert_eq!(o.location().map(|l| l.cell()), Some(0xA9B4_0019));
}

/// A character that stays is recalled when the 14 s are up.
#[test]
fn a_marketplace_recall_moves_a_character_that_stays_in_the_world() {
    let (mut ts, client, _) = in_world(Leave::Clean, |_| {});
    player_location::handle_action_tele_to_market_place(&mut ts.world, g());
    ts.advance(MARKETPLACE_RECALL - 0.5);
    assert_eq!(teleports(&ts, client), 0, "not before its time");
    ts.advance(1.0);
    assert_eq!(teleports(&ts, client), 1, "recalled");
}

/// The character is asked a yes-or-no question; its context.
fn ask(ts: &mut TestServer) -> u32 {
    assert!(confirmation_manager::enqueue_send(
        &mut ts.world,
        g(),
        Confirmation::custom(g(), Box::new(|_| {})),
        "Ready?",
    ));
    open_question(ts).expect("open")
}

/// The context of the character's open yes-or-no question, if it has one.
fn open_question(ts: &TestServer) -> Option<u32> {
    ts.world
        .objects
        .get(g())
        .and_then(|o| o.player.as_ref())
        .and_then(|p| p.player.confirmation_manager.get(ConfirmationType::Yes_No))
        .map(|c| c.context_id)
}

/// How many times the character was told it waited too long to answer.
fn timed_out(ts: &TestServer, client: ClientId) -> usize {
    lines_with(ts, client, "You waited too long to answer the question!")
}

/// A question left open at a log-out does not time out the first question of its kind the returned
/// character is asked, though it has the same context, when the first one's 30 s are up.
#[test]
fn a_question_left_open_at_a_log_out_does_not_time_out_the_returned_characters_question() {
    let (mut ts, client, session) = in_world(Leave::Clean, |_| {});
    let asked_at = ts.seconds();
    let first = ask(&mut ts);
    log_out_and_back(&mut ts, client, session);
    assert_eq!(ask(&mut ts), first, "the same context");
    let since = ts.seconds() - asked_at;
    ts.advance(confirmation_manager::CONFIRMATION_TIMEOUT - since + 1.0);
    assert_eq!(timed_out(&ts, client), 0);
}

/// A character that stays is told it waited too long to answer when the 30 s are up.
#[test]
fn a_question_times_out_for_a_character_that_stays_in_the_world() {
    let (mut ts, client, _) = in_world(Leave::Clean, |_| {});
    ask(&mut ts);
    ts.advance(confirmation_manager::CONFIRMATION_TIMEOUT - 0.5);
    assert_eq!(timed_out(&ts, client), 0, "not before its time");
    ts.advance(1.0);
    assert_eq!(timed_out(&ts, client), 1);
}

/// A character killed after its log-out is done, while the server still holds it, and back in
/// the world before its death would have ended: the returned character leaves no corpse and is
/// not sent to its lifestone.
#[test]
fn a_death_after_a_log_out_leaves_the_returned_character_where_it_is() {
    let (mut ts, client, session) = in_world(Leave::Clean, |_| {});
    ts.send_message(
        client,
        NetQueue::Logon,
        &LoginExecuteLogOffRequest {
            character: ObjectId(PLAYER),
        },
    );
    assert!(
        ts.run_until(7.0, |ts| player_manager::get_online_player(
            &ts.world, PLAYER
        )
        .is_none()),
        "logged out"
    );
    assert!(ts.world.objects.contains(g()), "still held");
    let died_at = ts.seconds();
    empyrean_world::dispatch::die::die(&mut ts.world, g(), None, None);
    assert!(
        ts.run_until(3.0, |ts| released(ts)
            && ts
                .world
                .sessions
                .get(session)
                .is_some_and(|s| s.state == SessionState::AuthConnected)),
        "back at character select"
    );
    enter(&mut ts, client);
    let death = f64::from(DEAD_FRAMES) / 30.0 + 1.0;
    let back_after = ts.seconds() - died_at;
    assert!(
        back_after < death,
        "back {back_after:.2} s after the death, before its {death:.2} s"
    );
    let objects = ts.world.objects.len();
    let before = teleports(&ts, client);
    ts.advance(death - back_after + 1.0);
    assert_eq!(teleports(&ts, client), before, "not sent to its lifestone");
    assert_eq!(ts.world.objects.len(), objects, "no corpse");
    assert!(
        !ts.world
            .objects
            .get(g())
            .expect("in the world")
            .wo
            .world_object
            .is_busy
    );
}

/// A heal with a kit, the client dropped during the heal and back before it ends: the returned
/// character is not healed and the kit keeps its uses.
#[test]
fn a_heal_begun_before_a_log_out_does_not_heal_the_returned_character() {
    let (mut ts, _, session) = in_world(Leave::Dropped, |_| {});
    let kit =
        world_object_factory::create_new_world_object_by_wcid_in_world(&mut ts.world, KIT_WCID)
            .expect("a kit");
    let kit_guid = kit.guid;
    assert!(ts.world.objects.insert(kit).is_ok());
    let healed_at = ts.seconds();
    healer::do_heal_motion(&mut ts.world, kit_guid, g(), g(), true);
    let client = drop_and_back(&mut ts, session);
    let heal = f64::from(HEAL_FRAMES) / 30.0;
    let back_after = ts.seconds() - healed_at;
    assert!(
        back_after < heal,
        "back {back_after:.2} s after the heal began, before its {heal:.2} s"
    );
    ts.advance(heal - back_after + 1.0);
    assert_eq!(
        ts.world.objects.get(kit_guid).and_then(|k| k.structure()),
        Some(10),
        "the kit keeps its uses"
    );
    assert_eq!(lines_with(&ts, client, "heal yourself"), 0);
}

/// PK Lite entry, then out and back before the entry's 10.3 s are up: the returned character is
/// still not a player killer.
#[test]
fn pk_lite_entry_begun_before_a_log_out_does_not_make_the_returned_character_pk_lite() {
    let (mut ts, client, session) = in_world(Leave::Clean, |_| {});
    let entered_at = ts.seconds();
    player::handle_action_enter_pk_lite(&mut ts.world, g());
    log_out_and_back(&mut ts, client, session);
    let entry = f64::from(PK_LITE_FRAMES) / 30.0;
    let back_after = ts.seconds() - entered_at;
    assert!(
        back_after < entry,
        "back {back_after:.2} s after the entry began, before its {entry:.2} s"
    );
    ts.advance(entry - back_after + 1.0);
    assert_eq!(
        ts.world
            .objects
            .get(g())
            .expect("in the world")
            .player_killer_status(),
        PlayerKillerStatus::NPK
    );
}

/// A character missing 1,000 experience points, its client dropped and back within the 5 s the
/// login waits to give them: they are given once.
#[test]
fn missing_experience_is_given_once_to_a_character_back_within_five_seconds_of_logging_in() {
    let (mut ts, _, session) = in_world(Leave::Dropped, |b| {
        b.set_property(PropertyInt64::VerifyXp, -1000);
    });
    let logged_in_at = ts.seconds();
    let client = drop_and_back(&mut ts, session);
    let back_after = ts.seconds() - logged_in_at;
    assert!(back_after < 5.0, "back {back_after:.2} s after logging in");
    ts.advance(6.0);
    let o = ts.world.objects.get(g()).expect("in the world");
    assert_eq!(o.total_experience(), Some(1000));
    assert_eq!(lines_with(&ts, client, "missing some experience points"), 1);
}

/// A character whose saved place takes no body enters at the fallback and is moved there again
/// 5 s later, through the client it entered from. Its client dropped and back within those 5 s,
/// the returned character, which enters where it left, is not moved.
#[test]
fn the_move_after_a_failed_entry_does_not_move_a_character_back_within_five_seconds() {
    let (mut ts, _, session) = in_world(Leave::Dropped, |b| {
        b.set_property_position(
            PositionType::Location,
            empyrean_entity::models::PropertiesPosition {
                obj_cell_id: 0x5368_0001,
                position_x: 10.0,
                position_y: 10.0,
                position_z: 0.0,
                rotation_w: 1.0,
                ..Default::default()
            },
        );
    });
    assert_eq!(
        ts.world
            .objects
            .get(g())
            .and_then(|o| o.location())
            .map(|l| l.cell()),
        Some(0xA9B4_0019),
        "entered at the fallback"
    );
    let logged_in_at = ts.seconds();
    let client = drop_and_back(&mut ts, session);
    let back_after = ts.seconds() - logged_in_at;
    assert!(back_after < 5.0, "back {back_after:.2} s after logging in");
    ts.advance(6.0);
    assert_eq!(teleports(&ts, client), 0, "not moved");
}

/// A character that logs in while the server is counting down to a shutdown is told how long is
/// left 10 s later. Out and back before then, the returned character is told once, 10 s after it
/// came back.
#[test]
fn the_shutdown_notice_is_given_once_to_a_character_back_before_it_is_due() {
    let mut ts = server(Leave::Clean, |_| {});
    ts.world.server_manager.shutdown_initiated = true;
    ts.world.server_manager.shutdown_time = ts.world.now.utc.add_seconds(3600.0);
    let (client, session) = connect(&mut ts);
    enter(&mut ts, client);
    let logged_in_at = ts.seconds();
    log_out_and_back(&mut ts, client, session);
    let back_at = ts.seconds();
    assert!(back_at - logged_in_at < 10.0, "back before the notice");
    let notices = |ts: &TestServer| lines_with(ts, client, "shutting down in");
    ts.advance(logged_in_at + 10.0 - back_at + 1.0);
    assert_eq!(notices(&ts), 0, "none for the first login");
    ts.advance(back_at + 10.0 - ts.seconds() + 1.0);
    assert_eq!(notices(&ts), 1, "the returned character's own");
}
