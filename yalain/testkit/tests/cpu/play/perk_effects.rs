//! Effects that raise a perk: what a player has of a perk is the rank its skills give, the effects'
//! changes to the perk's quality added, wherever the perk is read; one holding no rank has the
//! effect's alone. Fixture: the start's player, each perk a made-up skill of its kind, each effect
//! one that adds to a perk for a while; the other readers' tests are with their own (heals, mining,
//! the money bag, swimming).

use yalain_net::{ConnId, LocalTime};
use yalain_testkit::{raise_perk, Harness};
use yalain_world::player::quality;
use yalain_world::skills::{perk_kind, player_perk, Perk, SkillDef};
use yalain_world::state::SkillState;

/// A player in the world: the harness and its connection.
fn in_world() -> (Harness, ConnId) {
    let mut h = Harness::new();
    let (_, me) = h.player_in_world("one", "Elara");
    h.run(5);
    let world = *h
        .server
        .players
        .iter()
        .find(|(_, p)| p.character == me)
        .expect("in the world")
        .0;
    (h, world)
}

/// Give a player a perk of a kind at a value (its own made-up skill).
fn holds_perk(h: &mut Harness, world: ConnId, kind: u32, value: f64) {
    let skill = 9_000 + kind;
    h.server.skill_table.skills.insert(
        skill,
        SkillDef {
            id: skill,
            perk: Some(Perk {
                kind,
                value,
                priority: 1,
            }),
            ..SkillDef::default()
        },
    );
    h.server
        .players
        .get_mut(&world)
        .expect("in the world")
        .play
        .skills
        .push(SkillState {
            skill,
            granted: 0,
            mask: 0x1,
            cost: 0,
            children: 0,
            dependents: 0,
            spent: 0,
        });
}

/// Step the clock on by so many seconds.
fn wait(h: &mut Harness, seconds: f64) {
    h.run_to(LocalTime(h.now.0 + seconds));
}

/// An effect that raises a perk gives a player that holds no rank of it the effect's magnitude,
/// adds it to a rank held, and once it has run out leaves the rank alone; with neither, the player
/// has none.
/// Behaviour: server.perks.raised-by-effects
#[test]
fn an_effect_raising_a_perk_adds_to_the_rank_held_and_gives_it_to_one_without() {
    let (mut h, world) = in_world();
    let perk = |h: &Harness| player_perk(&h.server, &h.server.players[&world], 43);
    assert_eq!(perk(&h), None, "nothing held, nothing on");
    raise_perk(&mut h, world, 0x6F00_7D01, 43, 2.0, 30.0);
    assert_eq!(perk(&h), Some(2.0), "the effect's alone");
    holds_perk(&mut h, world, 43, 3.0);
    assert_eq!(perk(&h), Some(5.0), "added to the rank held");
    wait(&mut h, 31.0);
    assert_eq!(perk(&h), Some(3.0), "the rank once it has run out");
}

/// An effect that raises Nocturnal Blood adds to a player's vigor regained by night while it runs,
/// nothing by day, and nothing once it has run out.
/// Behaviour: server.perks.raised-by-effects
#[test]
fn an_effect_raising_nocturnal_blood_adds_to_the_vigor_regained_by_night_until_it_runs_out() {
    use yalain_world::regen::{rate, rate_of};
    let (mut h, world) = in_world();
    let rate = |h: &Harness, night: bool| {
        rate_of(
            &h.server,
            &h.server.players[&world],
            rate::PEACE_VIGOR,
            night,
        )
    };
    let (night, day) = (rate(&h, true), rate(&h, false));
    raise_perk(&mut h, world, 0x6F00_7D02, perk_kind::NOCTURNAL, 0.3, 30.0);
    assert!((rate(&h, true) - (night + 0.3)).abs() < 1e-6, "by night");
    assert!((rate(&h, false) - day).abs() < 1e-6, "not by day");
    wait(&mut h, 31.0);
    assert!((rate(&h, true) - night).abs() < 1e-6, "run out");
}

/// An effect that raises Vitality adds to a player's greatest health while it runs, and nothing
/// once it has run out.
/// Behaviour: server.perks.raised-by-effects
#[test]
fn an_effect_raising_vitality_adds_to_the_greatest_health_until_it_runs_out() {
    let (mut h, world) = in_world();
    let greatest = |h: &Harness| {
        yalain_world::effects::max_vital(&h.server, &h.server.players[&world], quality::HEALTH_MAX)
    };
    let own = greatest(&h);
    raise_perk(&mut h, world, 0x6F00_7D03, perk_kind::VITALITY, 50.0, 30.0);
    assert_eq!(greatest(&h), own + 50, "raised");
    wait(&mut h, 31.0);
    assert_eq!(greatest(&h), own, "run out");
}

/// An effect that raises Fast Learner adds to the factor of the rank held, for what a kill pays,
/// while it runs: 100 at 1.1 and 0.2 more is 130; once it has run out, 110 again.
/// Behaviour: server.perks.raised-by-effects
#[test]
fn an_effect_raising_fast_learner_makes_a_kill_pay_more_until_it_runs_out() {
    let (mut h, world) = in_world();
    let pays = |h: &Harness| {
        (
            yalain_world::skills::with_fast_learner(&h.server, world, 100),
            yalain_world::death::kill_pays(&h.server, world, 100),
        )
    };
    holds_perk(&mut h, world, perk_kind::FAST_LEARNER, 1.1);
    assert_eq!(pays(&h), (110, 110), "the rank");
    raise_perk(
        &mut h,
        world,
        0x6F00_7D04,
        perk_kind::FAST_LEARNER,
        0.2,
        30.0,
    );
    assert_eq!(pays(&h), (130, 130), "raised");
    wait(&mut h, 31.0);
    assert_eq!(pays(&h), (110, 110), "run out");
}
