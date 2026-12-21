//! Corpse recovery after more than one death, on the scripted world's clock.

use dereth_protocol::comms::CommunicationTextboxString;
use dereth_rules::slots::loc;
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::plugins::{
    ui_event, PluginRun, ScriptedObject, SCRIPTED_PLAYER, START_EW, START_NS,
};

use super::tank::{logged, monster, tank, TANK};

const FIRST: u32 = 0x8000_5900;
const SECOND: u32 = 0x8000_5902;
const RETAINED: &str = "You have retained all your items. You do not need to recover your corpse!";

fn north(meters: f64) -> f64 {
    START_NS + meters / 240.0
}

fn hunter() -> PluginRun {
    let (mut run, _) = tank(Vec::new());
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank set EnableLooting false");
    run.type_line("/tank set StopMacroOnDeath false");
    run.type_line("/tank start");
    run.advance(1.0);
    run.die();
    run
}

fn die_again(run: &mut PluginRun, meters: f64) {
    run.teleport(north(meters), START_EW);
    for _ in 0..150 {
        if logged(run, "alive again: back for the corpse first") {
            break;
        }
        run.advance(0.1);
    }
    assert!(logged(run, "alive again: back for the corpse first"));
    run.place_player(north(meters), START_EW);
    run.die();
}

fn body(id: u32, meters: f64) -> Vec<ScriptedObject> {
    vec![
        ScriptedObject {
            id,
            name: "Corpse of Tester".into(),
            obj_type: item_type::CONTAINER,
            bitfield: bitfield::CORPSE | bitfield::OPENABLE | bitfield::STUCK,
            place: Some((north(meters), START_EW)),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            id: id + 1,
            name: "Boots".into(),
            obj_type: item_type::ARMOR,
            container: Some(id),
            ..ScriptedObject::default()
        },
    ]
}

fn wait_for(run: &mut PluginRun, id: u32) {
    for _ in 0..600 {
        if run.container_of(id + 1) == Some(SCRIPTED_PLAYER) {
            break;
        }
        run.advance(0.1);
    }
    assert_eq!(
        run.container_of(id + 1),
        Some(SCRIPTED_PLAYER),
        "missing item from {id:#x}: {:#?} {:#?}",
        run.console(TANK),
        run.sent()
    );
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn both_bodies_are_recovered_newest_first_even_when_the_empty_one_stays_in_sight() {
    for (distance, relog) in [(0.6, false), (20.0, false), (0.6, true)] {
        let mut run = hunter();
        die_again(&mut run, distance);
        if relog {
            run.scripted_logout();
            run.scripted_world("Tester", Vec::new());
            run.advance(0.5);
            run.type_line("/tank start");
        }
        // The older body is nearest the character. Each must be opened just once.
        run.teleport(START_NS, START_EW);
        run.spawn(body(FIRST, 0.0));
        run.spawn(body(SECOND, distance));
        wait_for(&mut run, SECOND);
        wait_for(&mut run, FIRST);
        run.advance(2.0);
        let opened = run
            .sent()
            .into_iter()
            .filter(|s| s.starts_with("use 0x800059"))
            .collect::<Vec<_>>();
        assert_eq!(
            opened,
            [format!("use {SECOND:#x}"), format!("use {FIRST:#x}")]
        );
        assert_eq!(
            run.console(TANK)
                .iter()
                .filter(|s| s.contains("corpse: recovered"))
                .count(),
            2
        );
    }
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn retaining_everything_on_the_second_death_preserves_the_first_recovery() {
    let mut run = hunter();
    die_again(&mut run, 5.0);
    for _ in 0..2 {
        run.server_says(&[ui_event(&CommunicationTextboxString {
            text: RETAINED.into(),
            text_type: 0,
        })]);
    }
    run.teleport(north(7.0), START_EW);
    run.spawn(body(FIRST, 0.0));
    wait_for(&mut run, FIRST);
    assert!(logged(&run, "corpse: nothing was left in it"));
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn a_tell_or_quoted_notice_cannot_cancel_recovery() {
    let mut run = hunter();
    for (text_type, text) in [
        (3, RETAINED.to_owned()),
        (0, format!("Tester says, {RETAINED}")),
    ] {
        run.server_says(&[ui_event(&CommunicationTextboxString { text, text_type })]);
    }
    run.teleport(north(4.0), START_EW);
    run.spawn(body(FIRST, 0.0));
    wait_for(&mut run, FIRST);
    assert!(!logged(&run, "corpse: nothing was left in it"));
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn recovery_leaves_a_distant_monster_and_a_body_on_another_floor_alone() {
    let mut run = hunter();
    run.teleport(north(8.0), START_EW);
    run.spawn(body(SECOND, 8.0));
    let above = dereth_plugin_host::places::from_coords(north(8.0), START_EW, 6.0).unwrap();
    run.place_object_at(SECOND, above);
    run.spawn(body(FIRST, 0.0));
    run.spawn(vec![monster(0x8000_5920, "Drudge", north(15.0), START_EW)]);
    wait_for(&mut run, FIRST);
    assert!(!logged(&run, "target Drudge"));
    assert_eq!(run.container_of(SECOND + 1), Some(SECOND));
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn the_plan_and_report_distinguish_outstanding_bodies_from_completed_recoveries() {
    use dereth_plugin_host::PluginFiles;
    let (mut run, mut files) = tank(Vec::new());
    run.type_line("/tank monitor on");
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank start");
    run.advance(1.0);
    run.die();
    die_again(&mut run, 0.6);
    run.advance(2.0);
    let path = files.list(TANK).pop().expect("status");
    let mut report =
        || serde_json::from_slice::<serde_json::Value>(&files.read(TANK, &path).unwrap()).unwrap();
    let before = report();
    assert_eq!(before["recovering"], 2, "{before}");
    assert_eq!(before["recovered"], 0);
    assert!(
        run.ui_dump().contains("Corpse recovery • 2 left"),
        "{}",
        run.ui_dump()
    );
    run.spawn(body(FIRST, 0.0));
    run.spawn(body(SECOND, 0.6));
    wait_for(&mut run, FIRST);
    run.advance(2.0);
    let after = report();
    assert_eq!(after["recovered"], 2);
    assert_eq!(after["recovering"], 0);
    assert!(!run.ui_dump().contains("Corpse recovery •"));
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn personal_gear_can_use_slots_reserved_from_ordinary_looting() {
    let mut run = hunter();
    run.type_line("/tank set MinFreeSlots 10");
    run.spawn(
        (0..98)
            .map(|n| super::tank::held(0x8000_6000 + n, "Coin Bag", item_type::ARMOR))
            .collect(),
    );
    run.spawn(body(FIRST, 0.0));
    wait_for(&mut run, FIRST);
    assert!(logged(&run, "corpse: recovered"));
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn dying_while_opening_a_corpse_cannot_finish_the_new_recovery() {
    let mut run = hunter();
    run.spawn(body(FIRST, 0.0));
    let opening = format!("use {FIRST:#x}");
    for _ in 0..200 {
        if run.sent().contains(&opening) {
            break;
        }
        run.advance(0.1);
    }
    assert!(run.sent().contains(&opening), "{:?}", run.console(TANK));
    run.place_player(north(2.0), START_EW);
    run.die();
    run.spawn(body(SECOND, 2.0));
    wait_for(&mut run, SECOND);
    wait_for(&mut run, FIRST);
    run.advance(2.0);
    assert_eq!(
        run.console(TANK)
            .iter()
            .filter(|s| s.contains("corpse: recovered"))
            .count(),
        2
    );
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn a_hunter_arms_for_recovery_and_goes_back_to_the_chosen_weapon_afterward() {
    const LOST: u32 = 0x8000_5961;
    const SPARE: u32 = 0x8000_5962;
    let sword = |container| ScriptedObject {
        locations: Some(loc::TWO_HANDED),
        container: Some(container),
        ..super::tank::held(LOST, "Greatsword", item_type::MELEE_WEAPON)
    };
    let backup = ScriptedObject {
        locations: Some(loc::MELEE_WEAPON),
        ..super::tank::held(SPARE, "Dagger", item_type::MELEE_WEAPON)
    };
    let (mut run, _) = tank(vec![sword(SCRIPTED_PLAYER), backup]);
    for command in [
        "/tank set CombatStyle 2h",
        "/tank set EnableBuffing false",
        "/tank set EnableLooting false",
        "/tank set StopMacroOnDeath false",
        "/tank start",
    ] {
        run.type_line(command);
    }
    run.advance(2.0);
    run.die();
    run.teleport(north(80.0), START_EW);
    run.spawn(body(FIRST, 0.0));
    run.server_says(&[ui_event(
        &dereth_protocol::objects::ItemServerSaysContainId {
            item: dereth_primitives::ObjectId(LOST),
            container: dereth_primitives::ObjectId(FIRST),
            slot: 0,
            container_properties: 0,
        },
    )]);
    wait_for(&mut run, FIRST);
    run.advance(4.0);
    let sent = run.sent();
    let armed = sent
        .iter()
        .position(|s| s.starts_with(&format!("wield {SPARE:#x} ")));
    let opened = sent.iter().position(|s| s == &format!("use {FIRST:#x}"));
    let restored = sent
        .iter()
        .rposition(|s| s.starts_with(&format!("wield {LOST:#x} ")));
    assert!(
        matches!((armed, opened, restored),
        (Some(a), Some(b), Some(c)) if a < b && b < c),
        "{:?} {sent:?}",
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn a_recovering_caster_stops_in_range_of_the_killer_guarding_the_body() {
    use super::tank::wand;
    use dereth_protocol::combat::DefenderNotification;
    for (case, guard_at, shoot) in [
        ("killer", 1.5, true),
        ("away", 22.0, false),
        ("other", 1.5, false),
    ] {
        let killer = 0x8000_5921;
        let (mut run, _) = tank(vec![wand(), monster(killer, "Guard", north(1.5), START_EW)]);
        run.set_spell_range(27, 25.0);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        for line in [
            "/tank set EnableBuffing false",
            "/tank set StopMacroOnDeath false",
            "/tank set Weapon Wand",
            "/tank set CombatStyle war",
            "/tank start",
        ] {
            run.type_line(line);
        }
        run.advance(1.8);
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Guard".into(),
            damage_type: 4,
            damage: 95,
            damage_location: 1,
            percent: 0.95,
            ..Default::default()
        })]);
        run.advance(0.1);
        run.die();
        run.remove(killer);
        run.teleport(north(15.0), START_EW);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.spawn(body(FIRST, 0.0));
        run.spawn(vec![monster(
            0x8000_5922,
            if case == "other" { "Drudge" } else { "Guard" },
            north(guard_at),
            START_EW,
        )]);
        let start = run.sent().len();
        for _ in 0..160 {
            if run.sent()[start..].iter().any(|s| s.starts_with("cast "))
                || run.player_place().unwrap().0 < north(9.0)
            {
                break;
            }
            run.advance(0.1);
        }
        let fired = run.sent()[start..].iter().any(|s| s == "cast 27");
        assert!(
            !logged(&run, "Flame Bolt I at ?"),
            "{:?}",
            run.console(TANK)
        );
        assert_eq!(
            fired,
            shoot,
            "{case}: {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        if shoot {
            assert!(run.player_place().unwrap().0 > north(10.0));
        }
        run.remove(0x8000_5922);
        wait_for(&mut run, FIRST);
    }
}

fn returning_after_two_deaths(retained: bool) -> (PluginRun, u32) {
    use dereth_protocol::combat::DefenderNotification;
    let id = 0x8000_5923;
    let (mut run, _) = tank(vec![monster(id, "Guard", north(1.0), START_EW)]);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    for line in [
        "/tank set EnableBuffing false",
        "/tank set StopMacroOnDeath false",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(0.8);
    for i in 0..2 {
        if i == 1 {
            if retained {
                run.server_says(&[ui_event(&CommunicationTextboxString {
                    text: RETAINED.into(),
                    text_type: 0,
                })]);
            }
            run.teleport(START_NS, START_EW);
            run.set_vitals((100, 100), (100, 100), (100, 100));
            for _ in 0..130 {
                if logged(
                    &run,
                    if retained {
                        "back from death"
                    } else {
                        "alive again: back for the corpse first"
                    },
                ) {
                    break;
                }
                run.advance(0.1);
            }
        }
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Guard".into(),
            damage_type: 4,
            damage: 99,
            damage_location: 1,
            percent: 0.99,
            ..Default::default()
        })]);
        run.advance(0.1);
        run.die();
    }
    (run, id)
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn a_killer_that_stopped_one_recovery_is_given_room_until_it_moves_away() {
    let (mut run, id) = returning_after_two_deaths(false);
    run.teleport(north(18.0), START_EW);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.spawn(body(FIRST, 0.0));
    run.advance(16.0);
    assert!(
        logged(&run, "leaving Guard alone"),
        "{:?}",
        run.console(TANK)
    );
    assert!(
        run.player_place().unwrap().0 > north(15.0),
        "{:?}",
        run.console(TANK)
    );
    assert_eq!(run.container_of(FIRST + 1), Some(FIRST));
    run.move_object(id, north(-30.0), START_EW);
    wait_for(&mut run, FIRST);
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn a_hunter_avoids_a_repeat_killer_during_recovery_even_if_the_first_death_left_nothing() {
    for case in [
        "at the body",
        "in the way",
        "approaching",
        "opening",
        "behind",
        "upstairs",
    ] {
        let (mut run, id) = returning_after_two_deaths(true);
        let start = if case == "at the body" { 18. } else { 42. };
        run.teleport(north(start), START_EW);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.spawn(body(FIRST, 0.));
        let far = 63.;
        let guard = match case {
            "at the body" => 2.,
            "in the way" | "upstairs" => 21.,
            _ => far,
        };
        run.move_object(id, north(guard), START_EW);
        if case == "upstairs" {
            run.place_object_at(
                id,
                dereth_plugin_host::places::from_coords(north(guard), START_EW, 7.).unwrap(),
            );
        }
        if case == "approaching" {
            for _ in 0..300 {
                if run.player_place().unwrap().0 < north(34.) {
                    break;
                }
                run.advance(0.1);
            }
            assert!(run.player_place().unwrap().0 < north(34.));
            run.move_object(id, north(19.), START_EW);
        } else if case == "opening" {
            let opening = format!("use {FIRST:#x}");
            for _ in 0..400 {
                if run.sent().contains(&opening) {
                    break;
                }
                run.advance(0.1);
            }
            assert!(run.sent().contains(&opening), "{:?}", run.console(TANK));
            run.move_object(id, north(3.), START_EW);
        }
        run.advance(24.);
        if !matches!(case, "behind" | "upstairs") {
            assert_eq!(
                run.container_of(FIRST + 1),
                Some(FIRST),
                "{case} {:?}",
                run.console(TANK)
            );
            assert!(
                logged(&run, "waiting for Guard to move away"),
                "{case} {:?}",
                run.console(TANK)
            );
            if case != "opening" {
                assert!(
                    run.player_place().unwrap().0
                        > north(if case == "at the body" { 15. } else { 23. }),
                    "{case} {:?}",
                    run.moves()
                );
            }
            run.move_object(id, north(-40.), START_EW);
        }
        wait_for(&mut run, FIRST);
        assert!(logged(&run, "corpse: recovered"), "{case}");
    }
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn a_killer_still_blocking_the_way_after_three_minutes_leaves_the_body_saved_for_another_run() {
    let (mut run, id) = returning_after_two_deaths(true);
    run.teleport(north(42.), START_EW);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.move_object(id, north(21.), START_EW);
    run.spawn(body(FIRST, 0.));
    run.advance(205.);
    assert!(
        logged(&run, "stopped: Guard still blocks recovery"),
        "{:?}",
        run.console(TANK)
    );
    assert!(run.player_place().unwrap().0 > north(23.));
    assert_eq!(run.container_of(FIRST + 1), Some(FIRST));
    run.scripted_logout();
    run.scripted_world("Tester", body(FIRST, 0.));
    run.advance(0.5);
    run.type_line("/tank start");
    wait_for(&mut run, FIRST);
    assert!(logged(&run, "corpse: recovered"));
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn recovery_stops_before_a_group_that_moves_over_the_body_during_the_walk() {
    let mut run = hunter();
    run.teleport(north(48.), START_EW);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.spawn(body(FIRST, 0.));
    for _ in 0..400 {
        if run.player_place().unwrap().0 < north(38.) {
            break;
        }
        run.advance(0.1);
    }
    assert!(
        run.player_place().unwrap().0 < north(38.),
        "{:?}",
        run.console(TANK)
    );
    let guards = (0..3)
        .map(|i| monster(0x8000_5930 + i, "Watcher", north(i as f64 + 1.), START_EW))
        .collect();
    run.spawn(guards);
    run.advance(20.);
    assert!(
        logged(&run, "3 monsters stand over it"),
        "{:?}",
        run.console(TANK)
    );
    assert!(
        run.player_place().unwrap().0 > north(24.),
        "{:?}",
        run.moves()
    );
    assert!(!run.sent().contains(&format!("use {FIRST:#x}")));
    for i in 0..3 {
        run.move_object(0x8000_5930 + i, north(-40.), START_EW);
    }
    wait_for(&mut run, FIRST);
    assert!(logged(&run, "corpse: recovered"));
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn recovery_waits_for_a_group_within_a_short_charge_of_the_body_only_on_open_ground() {
    for case in ["visible", "hidden", "far", "upstairs"] {
        let mut run = hunter();
        run.teleport(north(36.), START_EW);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.spawn(body(FIRST, 0.));
        if case == "hidden" {
            run.screen((north(-13.), START_EW - 0.1), (north(-13.), START_EW + 0.1));
        }
        run.spawn(vec![
            monster(
                0x8000_5930,
                "Watcher",
                north(if case == "far" { -14. } else { -7. }),
                START_EW,
            ),
            monster(0x8000_5931, "Watcher", north(-16.), START_EW),
            monster(0x8000_5932, "Watcher", north(-17.), START_EW),
        ]);
        if case == "upstairs" {
            run.place_object_at(
                0x8000_5931,
                dereth_plugin_host::places::from_coords(north(-16.), START_EW, 7.).unwrap(),
            );
        }
        run.advance(15.);
        if case == "visible" {
            assert!(
                logged(&run, "3 monsters stand over it"),
                "{:?}",
                run.console(TANK)
            );
            assert!(run.player_place().unwrap().0 > north(24.));
            assert_eq!(run.container_of(FIRST + 1), Some(FIRST));
            run.move_object(0x8000_5930, north(-25.), START_EW);
        } else {
            assert!(
                !logged(&run, "stand over it"),
                "{case} {:?}",
                run.console(TANK)
            );
        }
        wait_for(&mut run, FIRST);
    }
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn recovery_finishes_an_open_corpse_after_distant_guards_stay_back_but_stops_if_they_advance() {
    for case in ["quiet", "nearby", "closing", "new hit", "moved away"] {
        let mut run = hunter();
        run.spawn(body(FIRST, 0.));
        let opening = format!("use {FIRST:#x}");
        for _ in 0..200 {
            if run.sent().contains(&opening) {
                break;
            }
            run.advance(0.1);
        }
        assert!(run.sent().contains(&opening));
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.spawn(
            (0..3)
                .map(|i| {
                    monster(
                        0x8000_5930 + i,
                        "Watcher",
                        north(10. + f64::from(i)),
                        START_EW,
                    )
                })
                .collect(),
        );
        if case == "nearby" {
            run.move_object(0x8000_5930, north(6.), START_EW);
        }
        run.advance(5.);
        assert_eq!(
            run.container_of(FIRST + 1),
            Some(FIRST),
            "{case}: {:?}",
            run.console(TANK)
        );
        match case {
            "closing" => run.move_object(0x8000_5930, north(7.), START_EW),
            "moved away" => run.place_player(north(-6.), START_EW),
            "new hit" => run.set_vitals((90, 100), (100, 100), (100, 100)),
            _ => {}
        }
        run.advance(5.);
        assert_eq!(
            run.container_of(FIRST + 1) == Some(SCRIPTED_PLAYER),
            case == "quiet",
            "{case} {:?}",
            run.console(TANK)
        );
        if case != "quiet" {
            for i in 0..3 {
                run.move_object(0x8000_5930 + i, north(48.), START_EW);
            }
            wait_for(&mut run, FIRST);
        }
    }
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn recovery_waits_for_a_visible_group_on_the_way_even_before_the_body_appears() {
    for case in [
        "approach",
        "unseen body",
        "behind",
        "off path",
        "upstairs",
        "wall",
    ] {
        let mut run = hunter();
        run.teleport(north(48.), START_EW);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        if case != "unseen body" {
            run.spawn(body(FIRST, 0.));
        }
        let east = START_EW + (if case == "off path" { 14. } else { 5. }) / 240.;
        let at = if case == "behind" { 61. } else { 31. };
        if case == "wall" {
            let wall = START_EW + 2. / 240.;
            run.screen((north(20.), wall), (north(48.), wall));
        }
        let guards = (0..3)
            .map(|i| monster(0x8000_5930 + i, "Watcher", north(at + f64::from(i)), east))
            .collect();
        run.spawn(guards);
        if case == "upstairs" {
            run.place_object_at(
                0x8000_5931,
                dereth_plugin_host::places::from_coords(north(32.), east, 7.).unwrap(),
            );
        }
        run.advance(12.);
        let held = matches!(case, "approach" | "unseen body");
        assert_eq!(
            logged(&run, "3 monsters block the way"),
            held,
            "{case} {:?}",
            run.console(TANK)
        );
        if held {
            assert!(
                run.player_place().unwrap().0 > north(44.),
                "{:?}",
                run.moves()
            );
            assert!(!run.sent().contains(&format!("use {FIRST:#x}")));
        }
        for i in 0..3 {
            run.move_object(0x8000_5930 + i, north(74.), START_EW);
        }
        if case == "unseen body" {
            run.spawn(body(FIRST, 0.));
        }
        wait_for(&mut run, FIRST);
    }
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn a_hurt_hunter_without_supplies_recovers_before_crossing_quiet_ground_to_a_distant_body() {
    for (distance, enabled, expect_rest) in
        [(26., true, true), (26., false, false), (0.7, true, false)]
    {
        let mut run = hunter();
        if !enabled {
            run.type_line("/tank set RestWhenIdle false");
        }
        run.teleport(north(distance), START_EW);
        run.set_vitals((58, 351), (100, 100), (100, 100));
        run.spawn(body(FIRST, 0.0));
        run.advance(12.);
        if expect_rest {
            assert!(
                logged(&run, "resting at H 17%"),
                "{:?} {:?}",
                run.console(TANK),
                run.sent()
            );
            let (ns, _, _) = run.player_place().unwrap();
            assert!((ns - north(distance)).abs() < 0.001);
            assert_ne!(run.container_of(FIRST + 1), Some(SCRIPTED_PLAYER));
            run.set_vitals((210, 351), (100, 100), (100, 100));
        }
        wait_for(&mut run, FIRST);
        if !expect_rest {
            assert!(
                !run.console(TANK)
                    .iter()
                    .take_while(|s| !s.contains("corpse: recovered"))
                    .any(|s| s.contains("resting at H")),
                "{:?}",
                run.console(TANK)
            );
        }
    }
}
