//! Whether Tank can get out of a losing fight on ground it just crossed.

use dereth_plugin_host::PluginFiles;
use dereth_protocol::combat::DefenderNotification;
use dereth_rules::weenie::item_type;
use dereth_testkit::plugins::{ui_event, PluginRun, ScriptedObject, START_EW, START_NS};

use super::tank::{held, logged, monster, tank, TANK};

fn east(metres: f64) -> f64 {
    START_EW + metres / 240.0
}

fn prepared() -> PluginRun {
    let pack = (0..6)
        .map(|n| ScriptedObject {
            ints: vec![(89, 2), (90, 25)],
            ..held(0x8000_5301 + n, "Potion of Healing", item_type::FOOD)
        })
        .collect();
    let (mut run, _) = tank(pack);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank start");
    run.advance(0.6);
    for step in 1..=7 {
        run.place_player(START_NS, east(f64::from(step) * 2.0));
        run.advance(0.4);
    }
    run
}

fn strike(run: &mut PluginRun, damage: u32, health: u32) {
    run.server_says(&[ui_event(&DefenderNotification {
        attacker_name: "Lurker".into(),
        damage_type: 4,
        damage,
        damage_location: 1,
        percent: f64::from(damage) / 100.0,
        ..DefenderNotification::default()
    })]);
    run.set_vitals((health, 100), (100, 100), (100, 100));
}

fn attack(id: u32, metres: f64) -> ScriptedObject {
    monster(0x8000_5380 + id, "Lurker", START_NS, east(metres))
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_single_attacker_can_force_an_escape_when_the_next_blow_would_kill() {
    for case in ["danger", "small", "disabled", "manual", "behind"] {
        let mut run = prepared();
        match case {
            "disabled" => run.type_line("/tank set RetreatWhenHurt false"),
            "manual" => run.type_line("/tank set TargetSelectMethod 1"),
            _ => {}
        }
        run.spawn(vec![attack(1, if case == "behind" { 12.5 } else { 15.5 })]);
        strike(&mut run, if case == "small" { 7 } else { 42 }, 38);
        run.advance(2.5);
        assert_eq!(
            logged(&run, "escaping "),
            matches!(case, "danger" | "manual"),
            "{case}: {:?}",
            run.console(TANK)
        );
        if matches!(case, "danger" | "manual") {
            assert!(
                run.player_place().unwrap().1 < east(9.0),
                "{:?}",
                run.moves()
            );
        } else {
            assert!(
                run.sent().iter().any(|s| s.starts_with("use 0x8000530")),
                "{case}: {:?}",
                run.sent()
            );
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn an_escape_never_runs_through_the_pack_or_counts_a_monster_on_another_floor() {
    for case in ["ahead", "behind", "upstairs"] {
        let mut run = prepared();
        let base = if case == "behind" { 12.5 } else { 15.5 };
        run.spawn(vec![attack(1, base), attack(2, base + 0.4)]);
        if case == "upstairs" {
            let pos =
                dereth_plugin_host::places::from_coords(START_NS, east(base + 0.4), 6.0).unwrap();
            run.place_object_at(0x8000_5382, pos);
        }
        strike(&mut run, 31, 55);
        run.advance(2.5);
        assert_eq!(
            logged(&run, "escaping "),
            case == "ahead",
            "{case}: {:?}",
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn another_hit_while_fleeing_can_interrupt_a_long_escape_for_a_critical_heal() {
    let mut run = prepared();
    // A longer path than one potion's worth of time.
    for step in 8..=16 {
        run.place_player(START_NS, east(f64::from(step) * 2.0));
        run.advance(0.4);
    }
    run.spawn(vec![attack(1, 33.5)]);
    strike(&mut run, 42, 38);
    for _ in 0..15 {
        if logged(&run, "escaping ") {
            break;
        }
        run.advance(0.1);
    }
    assert!(logged(&run, "escaping "), "{:?}", run.console(TANK));
    run.advance(0.4);
    strike(&mut run, 22, 16);
    run.advance(1.5);
    assert!(
        run.sent().iter().any(|s| s.starts_with("use 0x8000530")),
        "{:?} {:?}",
        run.sent(),
        run.console(TANK)
    );
    assert!(
        run.player_place().unwrap().1 > east(9.0),
        "still on the escape path"
    );
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn an_escape_checks_the_turn_out_of_a_dead_end_before_running_at_an_attacker() {
    let mut run = prepared();
    let at = |north: f64, meters| (START_NS + north / 240.0, east(meters));
    // The way back is west, but the only way out of this room now
    // starts east through the pair of monsters.
    run.wall(at(-2.5, 11.0), at(2.5, 11.0));
    run.wall(at(-2.5, 11.0), at(-2.5, 19.0));
    run.wall(at(2.5, 11.0), at(2.5, 19.0));
    run.spawn(vec![attack(1, 15.5), attack(2, 16.5)]);
    strike(&mut run, 42, 38);
    run.advance(2.5);
    assert!(!logged(&run, "escaping "), "{:?}", run.console(TANK));
    assert!(run.sent().iter().any(|s| s.starts_with("use 0x8000530")));
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_long_run_to_a_fight_checks_the_first_turn_of_the_escape_beyond_the_straight_walk_limit() {
    let mut run = prepared();
    for step in 8..=31 {
        run.place_player(START_NS, east(f64::from(step) * 2.0));
        run.advance(0.4);
    }
    run.spawn(vec![attack(1, 63.5)]);
    strike(&mut run, 42, 38);
    run.advance(3.);
    assert!(!logged(&run, "error:"), "{:?}", run.console(TANK));
    assert!(logged(&run, "escaping "), "{:?}", run.console(TANK));
    assert!(
        run.player_place().unwrap().1 < east(57.),
        "{:?}",
        run.moves()
    );
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_heavy_hit_breaks_the_decision_to_fight_through_unproductive_heals() {
    for heavy in [false, true] {
        let mut run = prepared();
        run.type_line("/tank set RetreatWhenHurt false");
        run.spawn(vec![attack(1, 15.5)]);
        let drinks = |run: &PluginRun| {
            run.sent()
                .iter()
                .filter(|s| s.starts_with("use 0x8000530"))
                .count()
        };
        for i in 1..=3 {
            strike(&mut run, 10, 45);
            for _ in 0..25 {
                run.advance(0.1);
                if drinks(&run) >= i {
                    break;
                }
            }
            assert_eq!(drinks(&run), i, "{:?}", run.console(TANK));
            run.set_vitals(
                (if i == 3 && heavy { 90 } else { 55 }, 100),
                (100, 100),
                (100, 100),
            );
            run.advance(2.2);
        }
        strike(&mut run, if heavy { 45 } else { 10 }, 45);
        run.advance(2.0);
        assert_eq!(
            drinks(&run) > 3,
            heavy,
            "{heavy} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

fn here(run: &PluginRun) -> f64 {
    (run.player_place().unwrap().1 - START_EW) * 240.
}

fn withdraw_on_patrol(run: &mut PluginRun) -> f64 {
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank route new once");
    for i in 0..=11 {
        run.type_line(&format!(
            "/tank route add {START_NS}N {:.6}E",
            east(f64::from(i) * 10.)
        ));
    }
    run.type_line("/tank start");
    for _ in 0..350 {
        run.advance(0.1);
        if run.player_place().unwrap().1 >= east(71.) {
            break;
        }
    }
    let start = here(run);
    assert!(start >= 70., "{:?}", run.console(TANK));
    run.spawn(vec![attack(1, start + 7.)]);
    run.set_vitals((40, 100), (100, 100), (100, 100));
    for _ in 0..70 {
        run.advance(0.1);
        if logged(run, "keeping clear of Lurker") {
            break;
        }
    }
    assert!(
        logged(run, "keeping clear of Lurker"),
        "{:?}",
        run.console(TANK)
    );
    run.remove(0x8000_5381);
    start
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn consecutive_retreats_keep_going_away_from_the_room_the_patrol_just_left() {
    for case in ["pursuit", "counterattack", "another floor", "behind a wall"] {
        let (mut run, mut files) = tank(Vec::new());
        run.type_line("/tank monitor on");
        let start = withdraw_on_patrol(&mut run);
        run.advance(17.);
        let first = here(&run);
        assert!(
            start - first >= 20.,
            "{case} {start} {first}: {:?}",
            run.console(TANK)
        );
        let second = first + 7.;
        if case == "counterattack" {
            run.spawn(vec![attack(3, first - 5.)]);
        }
        if case == "behind a wall" {
            run.wall(
                (START_NS - 0.02, east(first + 4.)),
                (START_NS + 0.02, east(first + 4.)),
            );
        }
        run.spawn(vec![attack(2, second)]);
        if case == "another floor" {
            run.place_object_at(
                0x8000_5382,
                dereth_plugin_host::places::from_coords(START_NS, east(second), 7.).unwrap(),
            );
        }
        run.advance(10.);
        let back = first - here(&run);
        let turns = run
            .console(TANK)
            .iter()
            .filter(|l| l.contains("keeping clear of Lurker"))
            .count();
        assert_eq!(
            turns,
            if case == "pursuit" { 2 } else { 1 },
            "{case} {back}: {:?}",
            run.console(TANK)
        );
        let path = files.list(TANK).pop().unwrap();
        let snapshot: serde_json::Value =
            serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap();
        assert_eq!(snapshot["retreats"], turns, "{case}");
        if case == "pursuit" {
            assert!(back > 18., "{case} {back}: {:?}", run.console(TANK));
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_wounded_patrol_stops_short_of_a_second_group_even_if_it_appears_during_the_retreat() {
    for case in ["open", "crowd", "portals", "appearing", "above"] {
        let (mut run, _) = tank(Vec::new());
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.type_line("/tank set EnableBuffing false");
        run.type_line("/tank start");
        run.advance(0.6);
        for step in 1..=28 {
            run.place_player(START_NS, east(f64::from(step) * 2.));
            run.advance(0.4);
        }
        let pack = || vec![attack(2, 34.), attack(3, 33.)];
        if matches!(case, "crowd" | "above") {
            run.spawn(pack());
            if case == "above" {
                for id in [0x8000_5382, 0x8000_5383] {
                    run.place_object_at(
                        id,
                        dereth_plugin_host::places::from_coords(START_NS, east(34.), 7.).unwrap(),
                    );
                }
            }
        }
        if case == "portals" {
            run.spawn(vec![ScriptedObject {
                id: 0x8000_5101,
                name: "Exit".into(),
                obj_type: item_type::PORTAL,
                place: Some((START_NS, east(35.))),
                ..ScriptedObject::default()
            }]);
        }
        run.spawn(vec![attack(1, 63.)]);
        run.set_vitals((40, 100), (100, 100), (100, 100));
        let here = |r: &PluginRun| (r.player_place().unwrap().1 - START_EW) * 240.;
        let mut closest = here(&run);
        let mut appeared = false;
        for _ in 0..120 {
            run.advance(0.1);
            closest = closest.min(here(&run));
            if case == "appearing" && !appeared && closest <= 52. {
                run.spawn(pack());
                appeared = true;
            }
        }
        let retreat = 56. - closest;
        let expected = if matches!(case, "open" | "above") {
            18.0..=26.
        } else {
            5.0..=17.
        };
        assert!(
            expected.contains(&retreat),
            "{case} {retreat} m: {:?}",
            run.console(TANK)
        );
        assert_eq!(appeared, case == "appearing");
        assert_eq!(run.status(TANK), "running");
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_patrol_hurt_again_after_withdrawing_finds_quiet_ground_farther_back_before_sitting() {
    for case in [
        "pursued",
        "already clear",
        "exit behind",
        "guard behind",
        "disabled",
    ] {
        let (mut run, _) = tank(Vec::new());
        let start = withdraw_on_patrol(&mut run);
        for _ in 0..120 {
            run.advance(0.1);
            if logged(&run, "resting at") {
                break;
            }
        }
        let first = here(&run);
        assert!(
            start - first >= 18.,
            "{case} {start} {first}: {:?}",
            run.console(TANK)
        );
        match case {
            "exit behind" => run.spawn(vec![ScriptedObject {
                id: 0x8000_5382,
                name: "Exit".into(),
                obj_type: item_type::PORTAL,
                place: Some((START_NS, east(first - 5.))),
                ..ScriptedObject::default()
            }]),
            "guard behind" => run.spawn(vec![attack(2, first - 30.)]),
            "disabled" => run.type_line("/tank set RetreatWhenHurt false"),
            _ => (),
        }
        if case != "already clear" {
            strike(&mut run, 6, 34);
        }
        run.advance(12.);
        let back = first - here(&run);
        assert_eq!(
            back > 10.,
            case == "pursued",
            "{case} {back}: {:?}",
            run.console(TANK)
        );
        assert!(
            back >= -2.,
            "walked toward the pursuers: {:?}",
            run.console(TANK)
        );
    }
}
