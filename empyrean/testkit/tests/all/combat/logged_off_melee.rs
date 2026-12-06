//! ACE: Source/ACE.Server/WorldObjects/Player_Melee.cs::Attack
//! A player killer's melee against another who logs out mid-fight, in the moment between the
//! character leaving the world (its body destroyed) and its being let go: the steps already
//! queued measure the target as ACE's destroyed body answers, from cell 0, far away. The swing
//! that was under way ends the attack, a cleave strikes the others, and an attack that waited on
//! the power bar ends without moving. None of them panics.
//! Divergence: V600
//! Fixture: a virtual-time TestServer, isolated stores and synthetic dats (the slash: 30 frames,
//! its strike at frame 10).

use dereth_primitives::ObjectId;
use dereth_protocol::combat::{
    CombatChangeCombatMode, CombatHandleAttackDoneEvent, CombatTargetedMeleeAttack,
};
use empyrean_entity::enums::{
    CharacterOptions1, CombatMode, EquipMask, PhysicsState, PlayerKillerStatus, PropertyInt,
    PropertyInt64, WeenieError,
};
use empyrean_entity::{LandblockId, ObjectGuid};
use empyrean_net::{SessionId, SessionState};
use empyrean_testkit::{ClientId, TestServer};
use empyrean_world::dispatch::Class;
use empyrean_world::entity::actions::i_actor::{action_queue_mut, Actor};
use empyrean_world::managers::landblock_manager as lm;
use empyrean_world::physics::phys_ext;
use empyrean_world::world_objects::{
    monster_navigation, player, player_combat, player_melee, player_move, player_move2,
};

use super::player_combat::{
    creature, drudge_at, enter, got, health, kinds, server, Got, ATTACK_DONE, CLEAVER, LB, MONSTER,
    MOVEMENT, PLAYER, SWORD,
};

/// The other player killer, the one who logs out.
const VICTIM: ObjectGuid = ObjectGuid::new(0x5000_0002);

/// The slash's length at the attacker's speed: 30 frames at 30 a second over
/// 1 / (1 - Quickness 100 / 300 + WeaponTime 30 / 150).
fn swing_seconds() -> f64 {
    1.0 - 100.0 / 300.0 + 30.0 / 150.0
}

fn pk(ts: &mut TestServer, g: ObjectGuid) {
    ts.world
        .objects
        .get_mut(g)
        .expect("in the store")
        .set_property(
            PropertyInt::PlayerKillerStatus,
            PlayerKillerStatus::PK.0.cast_signed(),
        );
}

/// A second player killer `dist` m north of the attacker (who faces north), with a client of its
/// own; the attacker is made a player killer too.
fn victim(ts: &mut TestServer, dist: f32) -> ClientId {
    let before: Vec<SessionId> = ts.world.sessions.iter().map(|(id, _)| id).collect();
    let id = ts.connect("victim", "pw");
    ts.advance(0.1);
    let session = ts
        .world
        .sessions
        .iter()
        .map(|(id, _)| id)
        .find(|s| !before.contains(s))
        .expect("the new session");
    let w = &mut ts.world;
    creature(
        w,
        Class::Player,
        VICTIM,
        1,
        "Victim",
        5000,
        &[],
        100.0,
        100.0 + dist,
    );
    let o = w.objects.get_mut(VICTIM).unwrap();
    o.set_property(PropertyInt::Level, 1);
    o.set_property(PropertyInt64::TotalExperience, 0);
    o.set_property(PropertyInt64::AvailableExperience, 0);
    o.player.as_mut().expect("a player").player.character =
        Some(empyrean_store::models::shard::Character::default());
    let s = w.sessions.get_mut(session).expect("the game half");
    s.state = SessionState::WorldConnected;
    s.set_player(Some(VICTIM));
    assert!(
        lm::add_object(w, VICTIM, false),
        "the victim joins its landblock"
    );
    phys_ext::set_physics_state(w, VICTIM, PhysicsState::Hidden, Some(false));
    pk(ts, VICTIM);
    pk(ts, PLAYER);
    id
}

/// The attacker in melee mode, wielding `weapon`, with the victim 1.4 m in front of it.
fn duel(options: CharacterOptions1, weapon: u32) -> (TestServer, ClientId) {
    let mut ts = server();
    let (id, _session) = enter(&mut ts, options, &[(weapon, EquipMask::MeleeWeapon)]);
    victim(&mut ts, 1.4);
    ts.advance(0.2);
    ts.send_game_action(
        id,
        &CombatChangeCombatMode {
            combat_mode: u32::try_from(CombatMode::Melee.0).unwrap(),
        },
    );
    ts.advance(1.0);
    (ts, id)
}

fn attack(ts: &mut TestServer, id: ClientId) {
    ts.send_game_action(
        id,
        &CombatTargetedMeleeAttack {
            target: ObjectId(VICTIM.full()),
            attack_height: 2,
            power_level: 1.0,
        },
    );
}

/// The victim's log-out ends: it leaves its landblock, its body destroyed, and is still held, as
/// it is until its connection lets it go.
fn log_out_victim(ts: &mut TestServer) {
    player::finalize_logout(&mut ts.world, VICTIM);
    assert!(ts.world.objects.get(VICTIM).is_some(), "still held");
    assert!(
        phys_ext::physics_obj(&ts.world, VICTIM).is_none(),
        "no body"
    );
}

/// How many steps on the test landblock have panicked so far.
fn panics(ts: &mut TestServer) -> u64 {
    action_queue_mut(
        &mut ts.world,
        Actor::Landblock(LandblockId::new(LB | 0xFFFF)),
    )
    .map_or(0, |q| q.act_exceptions())
}

/// The errors of the `AttackDone`s among `g`.
fn attack_done(g: &[Got]) -> Vec<u32> {
    g.iter()
        .filter(|m| m.kind == ATTACK_DONE)
        .map(|m| m.decode::<CombatHandleAttackDoneEvent>().error)
        .collect()
}

fn cancelled() -> u32 {
    WeenieError::ActionCancelled.0.cast_unsigned()
}

/// With repeat attacks on, the victim logs out after the strike and before the swing ends: the
/// swing's end finds it out of reach (its destroyed body in cell 0) and ends the attack with
/// AttackDone(ActionCancelled). No further swing follows.
#[test]
fn a_swing_at_a_player_who_logged_out_during_it_ends_the_attack() {
    let (mut ts, id) = duel(CharacterOptions1::AutoRepeatAttack, SWORD);
    let before = panics(&mut ts);
    attack(&mut ts, id);
    assert!(
        ts.run_until(swing_seconds() / 2.0, |ts| health(ts, VICTIM)
            .is_some_and(|h| h < 5000)),
        "the strike lands"
    );
    assert!(player_combat::fields(&ts.world, PLAYER).attacking);
    let n = ts.received_raw(id).len();
    log_out_victim(&mut ts);

    ts.advance(swing_seconds());
    assert_eq!(panics(&mut ts), before, "no panic");
    assert_eq!(
        attack_done(&got(&ts, id, n)),
        [cancelled()],
        "the attack ends"
    );
    assert!(player_melee::fields(&ts.world, PLAYER)
        .melee_target
        .is_none());

    ts.advance(3.0);
    assert!(
        !player_combat::fields(&ts.world, PLAYER).attacking,
        "no further swing"
    );
    assert_eq!(attack_done(&got(&ts, id, n)), [cancelled()]);
}

/// A cleaving swing whose target logs out before the strike: the strike still cleaves the
/// creature beside it (no body of the target's is among those it sees, so none is skipped).
#[test]
fn a_cleave_at_a_player_who_logged_out_before_the_strike_reaches_the_others() {
    let (mut ts, id) = duel(CharacterOptions1(0), CLEAVER);
    drudge_at(&mut ts, MONSTER, 100.8, 101.4, 5000);
    ts.advance(0.2);
    let before = panics(&mut ts);
    attack(&mut ts, id);
    ts.advance(0.05);
    assert!(player_combat::fields(&ts.world, PLAYER).attacking);
    assert_eq!(health(&ts, MONSTER), Some(5000), "before the strike");
    log_out_victim(&mut ts);

    ts.advance(swing_seconds() + 0.5);
    assert_eq!(panics(&mut ts), before, "no panic");
    assert!(
        health(&ts, MONSTER).is_some_and(|h| h < 5000),
        "the cleave strikes the drudge"
    );
}

/// A second click while the power bar refills waits for it; the victim logs out meanwhile. When
/// the wait ends the attack ends with AttackDone(ActionCancelled), the attacker neither moving
/// nor left waiting on a move.
#[test]
fn an_attack_that_waited_on_the_power_bar_ends_when_its_target_logged_out() {
    let (mut ts, id) = duel(CharacterOptions1(0), SWORD);
    let before = panics(&mut ts);
    attack(&mut ts, id);
    ts.advance(0.05);
    assert!(player_combat::fields(&ts.world, PLAYER).attacking);
    assert!(
        ts.run_until(swing_seconds() + 0.5, |ts| !player_combat::fields(
            &ts.world, PLAYER
        )
        .attacking),
        "the first swing ends"
    );
    assert!(player_melee::fields(&ts.world, PLAYER)
        .melee_target
        .is_none());

    // the bar refills for the power level, 1 s
    let n = ts.received_raw(id).len();
    attack(&mut ts, id);
    ts.advance(0.1);
    assert!(
        !player_combat::fields(&ts.world, PLAYER).attacking,
        "waiting on the power bar"
    );
    log_out_victim(&mut ts);

    ts.advance(2.0);
    assert_eq!(panics(&mut ts), before, "no panic");
    let g = got(&ts, id, n);
    assert_eq!(attack_done(&g), [cancelled()], "the attack ends");
    assert!(
        !kinds(&g).contains(&MOVEMENT),
        "no move toward the target: {:04X?}",
        kinds(&g)
    );
    let w = &ts.world;
    assert!(!player_combat::fields(w, PLAYER).attacking);
    assert!(player_melee::fields(w, PLAYER).melee_target.is_none());
    assert!(!monster_navigation::fields(w, PLAYER).is_moving);
    assert!(!player_move::is_player_moving_to(w, PLAYER));
    let moving = player_move2::fields(w, PLAYER);
    assert!(!moving.is_player_moving_to2);
    assert!(moving.move_to_params.is_none());
}
