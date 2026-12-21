//! The Tank sample's quest steps, the plugin's own (VTank gives and uses items only through its
//! meta expressions): an item handed to a person, one picked up off the ground, one used on
//! something, each finished before the route that types it goes on; a journey with the macro
//! stopped; the Training Academy profile it ships, read whole for each starting town; and the
//! litmus profile, a fresh character's hunt from Holtburg.

use dereth_rules::slots::loc;
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::{
    read_package, PluginRun, ScriptedDoor, ScriptedObject, SCRIPTED_PLAYER,
};

use super::samples;
use super::tank::{held, logged, tank, TANK};

dereth_testkit::scenarios! {
    scenario_the_tank_hands_an_item_over_picks_one_up_and_uses_one_on_something_before_its_route_goes_on => the_tank_hands_an_item_over_picks_one_up_and_uses_one_on_something_before_its_route_goes_on ["plugins.samples.the-tank-hands-an-item-over-picks-one-up-and-uses-one-on-something-before-its-route-goes-on"],
    scenario_the_tank_goes_somewhere_by_a_journey_with_the_macro_stopped => the_tank_goes_somewhere_by_a_journey_with_the_macro_stopped ["plugins.samples.the-tank-goes-somewhere-by-a-journey-with-the-macro-stopped"],
    scenario_the_tank_hunts_at_a_dungeon_named_as_the_navigator_names_it => the_tank_hunts_at_a_dungeon_named_as_the_navigator_names_it ["plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it"],
    scenario_the_tanks_journey_steps_down_a_ledge_only_a_drop_leads_on_from_when_no_higher_than_a_step_down => the_tanks_journey_steps_down_a_ledge_only_a_drop_leads_on_from_when_no_higher_than_a_step_down ["plugins.samples.the-tanks-journey-steps-down-a-ledge-only-a-drop-leads-on-from-when-no-higher-than-a-step-down"],
    scenario_the_tank_walks_within_reach_of_a_door_before_using_a_key_on_it => the_tank_walks_within_reach_of_a_door_before_using_a_key_on_it ["plugins.samples.the-tank-walks-within-reach-of-what-it-uses-an-item-on"],
    scenario_the_tanks_academy_profile_reads_whole_for_every_starting_town => the_tanks_academy_profile_reads_whole_for_every_starting_town ["plugins.samples.the-tanks-academy-profile-reads-whole-for-every-starting-town"],
    scenario_the_tanks_litmus_profile_sets_up_travels_to_its_dungeon_and_goes_back_when_far => the_tanks_litmus_profile_sets_up_travels_to_its_dungeon_and_goes_back_when_far ["plugins.samples.the-tanks-litmus-profile-sets-up-travels-to-its-dungeon-and-goes-back-when-far"],
}

const MASTER: u32 = 0x8000_00A0;
const TOKEN: u32 = 0x8000_00A1;
const CAP: u32 = 0x8000_00A2;
const KEY: u32 = 0x8000_00A3;
const LIBRARY: u32 = 0x8000_00A4;
const OIL: u32 = 0x8000_00A5;
const DIRK: u32 = 0x8000_00A6;

/// A person, a token in the pack for them, a cap on the ground, a key in the pack and the locked
/// door it opens, an oil in the pack and the training weapon it is used on, wielded, which the oil
/// remakes as the Academy's own.
fn academy_room() -> Vec<ScriptedObject> {
    vec![
        ScriptedObject {
            id: MASTER,
            name: "Training Master".into(),
            obj_type: item_type::CREATURE,
            // A person stands where they are: used, they are not picked up.
            bitfield: bitfield::STUCK,
            place: Some((42.2, 33.8001)),
            ..ScriptedObject::default()
        },
        held(TOKEN, "Academy Token", item_type::MISC),
        ScriptedObject {
            id: CAP,
            name: "Leather Cap".into(),
            obj_type: item_type::ARMOR,
            place: Some((42.2001, 33.8)),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            useability: Some(0x0020_0008),
            target_type: Some(0x280),
            ..held(KEY, "Academy Library Key", item_type::KEY)
        },
        ScriptedObject {
            id: LIBRARY,
            name: "Academy Library".into(),
            obj_type: item_type::MISC,
            place: Some((42.2, 33.7999)),
            door: Some(ScriptedDoor { locked: true }),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            useability: Some(0x000A_0008),
            target_type: Some(item_type::MELEE_WEAPON),
            ..held(OIL, "Oil of Rendering", item_type::MISC)
        },
        ScriptedObject {
            locations: Some(loc::MELEE_WEAPON),
            worn: true,
            remade_as: Some("Academy Dirk".into()),
            ..held(DIRK, "Training Dirk", item_type::MELEE_WEAPON)
        },
    ]
}

/// A route of four chat waypoints typing the quest steps, then a point: the token handed to the
/// Training Master, the cap picked up, the key used on the library's door, the oil on whatever
/// training weapon the character holds (a name ending in `*`). Each is done, in order, before the
/// route goes on; the items go where the steps say, and the weapon the oil remakes, which comes back
/// in the pack, is wielded again. The window's Route page
/// makes the same waypoints from the item named and the selection, and does a step at once.
fn the_tank_hands_an_item_over_picks_one_up_and_uses_one_on_something_before_its_route_goes_on() {
    let (mut run, _) = tank(academy_room());
    for line in [
        "/tank set EnableCombat false",
        "/tank set EnableBuffing false",
        "/tank route new once",
        "/tank route chat /tank give Academy Token to Training Master",
        "/tank route chat /tank pickup Leather Cap",
        "/tank route chat /tank useon Academy Library Key on Academy Library",
        "/tank route chat /tank useon Oil of Rendering on Training *",
        "/tank route add",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(30.0);
    let console = run.console(TANK);
    let at = |needle: &str| console.iter().position(|l| l.contains(needle));
    let (gave, picked, used, rearmed, oiled, finished) = (
        at("gave Academy Token to Training Master"),
        at("picked up Leather Cap"),
        at("used Academy Library Key on Academy Library"),
        at("wielding Academy Dirk"),
        at("used Oil of Rendering on Training Dirk"),
        at("route: finished"),
    );
    assert!(
        gave.is_some()
            && gave < picked
            && picked < used
            && used < rearmed
            && rearmed < oiled
            && oiled < finished,
        "each step in order, the remade weapon wielded, the route finished last: {console:#?}"
    );
    let sent = run.sent();
    for request in [
        format!("give {TOKEN:#x} {MASTER:#x} 1"),
        format!("put_item_in_container {CAP:#x} {SCRIPTED_PLAYER:#x} 0"),
        format!("use_with_target {KEY:#x} {LIBRARY:#x}"),
        format!("use_with_target {OIL:#x} {DIRK:#x}"),
    ] {
        assert!(sent.contains(&request), "{request}: {sent:?}");
    }
    let names: Vec<String> = run.held_items().into_iter().map(|(_, n, _)| n).collect();
    assert!(
        names.iter().any(|n| n == "Leather Cap") && !names.iter().any(|n| n == "Academy Token"),
        "the cap held, the token gone: {names:?}"
    );

    // The Route page: an item named and a person selected make a give waypoint; the item named
    // alone a pick-up; Give does it at once.
    let (mut run, _) = tank(academy_room());
    run.type_line("/tank route new once");
    run.set(TANK, "editor.r_item", "Academy Token".into());
    run.select(MASTER);
    run.click(TANK, "editor.r_give");
    run.set(TANK, "editor.r_item", "Leather Cap".into());
    run.click(TANK, "editor.r_pickup");
    run.type_line("/tank route points");
    assert!(
        run.printed()
            .iter()
            .any(|l| l == "[Tank] Route: once, 2 waypoints: chat, chat"),
        "{:#?}",
        run.printed()
    );
    run.set(TANK, "editor.r_item", "Academy Token".into());
    run.select(MASTER);
    run.click(TANK, "editor.q_give");
    run.advance(10.0);
    assert!(
        logged(&run, "gave Academy Token to Training Master")
            && run
                .sent()
                .contains(&format!("give {TOKEN:#x} {MASTER:#x} 1")),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-hands-an-item-over-picks-one-up-and-uses-one-on-something-before-its-route-goes-on",
    );
}

/// A key used on a locked door two and a half metres off: the Tank walks to within a metre and a
/// half of the door first, so the use is made where the character stands and not after a walk of
/// the server's own, which a closed door can stop.
fn the_tank_walks_within_reach_of_a_door_before_using_a_key_on_it() {
    let (ns, ew) = (42.2, 33.8 + 2.5 / 240.0);
    let (mut run, _) = tank(vec![
        ScriptedObject {
            useability: Some(0x0020_0008),
            target_type: Some(0x280),
            ..held(KEY, "Academy Library Key", item_type::KEY)
        },
        ScriptedObject {
            id: LIBRARY,
            name: "Academy Library".into(),
            obj_type: item_type::MISC,
            place: Some((ns, ew)),
            door: Some(ScriptedDoor { locked: true }),
            ..ScriptedObject::default()
        },
    ]);
    for line in [
        "/tank set EnableCombat false",
        "/tank set EnableBuffing false",
        "/tank route new once",
        "/tank route chat /tank useon Academy Library Key on Academy Library",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(15.0);
    assert!(
        logged(&run, "used Academy Library Key on Academy Library"),
        "{:#?}",
        run.console(TANK)
    );
    let request = format!("use_with_target {KEY:#x} {LIBRARY:#x}");
    assert!(run.sent().contains(&request), "{:?}", run.sent());
    let (pns, pew, _) = run.player_place().expect("placed");
    let (dn, de) = ((pns - ns) * 240.0, (pew - ew) * 240.0);
    assert!(
        dn * dn + de * de <= 1.5 * 1.5,
        "within reach of the door: {dn:.2} m north, {de:.2} m east of it"
    );
    note_asserted("plugins.samples.the-tank-walks-within-reach-of-what-it-uses-an-item-on");
}

/// A portal refused because the character came through another a moment before (the server's few
/// seconds between teleports) is used again once they pass, not given up on.
/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn a_portal_refused_for_a_teleport_just_before_is_used_again_once_it_passes() {
    use dereth_testkit::plugins::ui_event;
    let (mut run, _) = tank(vec![ScriptedObject {
        id: 0x8000_0D01,
        name: "Portal to Mite Tunnels".into(),
        obj_type: item_type::PORTAL,
        bitfield: 0x0004_0000 | bitfield::STUCK,
        place: Some((42.2, 33.805)),
        ..ScriptedObject::default()
    }]);
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank hunt Mite Tunnels");
    let uses = |run: &PluginRun| run.sent().iter().filter(|s| *s == "use 0x80000d01").count();
    let mut t = 0.0;
    while t < 5.0 && uses(&run) < 1 {
        run.advance(0.1);
        t += 0.1;
    }
    assert_eq!(uses(&run), 1, "{:#?}", run.console(TANK));
    run.server_says(&[ui_event(
        &dereth_protocol::comms::CommunicationWeenieError { error_type: 0x04A7 },
    )]);
    let mut t = 0.0;
    while t < 10.0 && uses(&run) < 2 {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(
        logged(
            &run,
            "portal Portal to Mite Tunnels: teleported too recently; trying again in 4 s"
        ),
        "{:#?}",
        run.console(TANK)
    );
    assert_eq!(uses(&run), 2, "{:#?}", run.console(TANK));
    run.teleport(35.0, 31.2);
    run.advance(2.0);
    assert!(
        logged(&run, "hunting at Mite Tunnels"),
        "{:#?}",
        run.console(TANK)
    );
    assert!(!logged(&run, "stopped"), "{:#?}", run.console(TANK));
}

/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn a_visible_named_portal_can_start_a_first_hunt_but_an_ambiguous_one_cannot() {
    let entrance = |id, name: &str| ScriptedObject {
        id,
        name: name.into(),
        obj_type: item_type::PORTAL,
        bitfield: 0x0004_0000 | bitfield::STUCK,
        place: Some((42.2, 33.805)),
        ..ScriptedObject::default()
    };
    let (mut run, _) = tank(vec![entrance(0x8000_0D01, "Portal to Mite Tunnels")]);
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank hunt Mite Tunnels");
    run.advance(1.5);
    assert!(
        run.sent().iter().any(|s| s == "use 0x80000d01"),
        "{:?} {:?}",
        run.sent(),
        run.console(TANK)
    );
    assert!(!logged(&run, "hunting at"));
    run.teleport(35.0, 31.2);
    run.advance(2.0);
    assert!(
        logged(&run, "hunting at Mite Tunnels"),
        "{:?}",
        run.console(TANK)
    );
    let (mut run, _) = tank(vec![
        entrance(0x8000_0D01, "Mite Tunnels Portal"),
        entrance(0x8000_0D02, "Mite Tunnels"),
    ]);
    run.type_line("/tank hunt Mite Tunnels");
    run.advance(2.0);
    assert!(!run.sent().iter().any(|s| s.starts_with("use ")));
    assert!(run.ui_dump().contains("several nearby portals match"));
}

/// `/tank go <place>`: the macro running stops, and the character travels there by a journey (here
/// through a portal), the Tank saying it arrived; it does not hunt there. The Run page's Go does
/// the same with the place typed beside Hunt.
fn the_tank_goes_somewhere_by_a_journey_with_the_macro_stopped() {
    use dereth_testkit::scripted_travel::ScriptedPortal;
    let place = |ns: f64, ew: f64| {
        dereth_plugin_host::places::from_coords(ns, ew, 0.0).expect("on the map")
    };
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    run.scripted_portals(
        &[ScriptedPortal {
            name: "Exit to Holtburg".into(),
            class: 29338,
            at: place(42.2, 33.85),
            to: place(40.0, 30.0),
            source: dereth_navigation::EdgeSource::Published,
            refuses: false,
        }],
        Vec::new(),
    );
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: 0x8000_00A8,
            name: "Drudge Skulker".into(),
            obj_type: item_type::CREATURE,
            bitfield: bitfield::ATTACKABLE,
            place: Some((40.0, 30.0002)),
            ..ScriptedObject::default()
        }],
    );
    for line in [
        "/tank set EnableBuffing false",
        "/tank start",
        "/tank go portal Exit to Holtburg",
    ] {
        run.type_line(line);
    }
    run.advance(25.0);
    let console = run.console(TANK);
    let at = |needle: &str| console.iter().position(|l| l.contains(needle));
    let (stopped, planned, arrived) = (
        at("stopped: going to portal Exit to Holtburg"),
        at("journey: walk, portal Exit to Holtburg"),
        at("arrived at portal Exit to Holtburg"),
    );
    assert!(
        stopped.is_some() && stopped < planned && planned < arrived,
        "stopped, then the journey, then there: {console:#?}"
    );
    assert!(
        at("target Drudge Skulker").is_none(),
        "no hunting where it went: {console:#?}"
    );
    let (ns, ew, _) = run.player_place().expect("a place");
    assert!(
        (ns - 40.0).abs() < 0.01 && (ew - 30.0).abs() < 0.01,
        "at {ns}, {ew}"
    );
    // Stop also cancels a standalone Go, even between a walk to a ledge and the step down.
    let mut run = penned_above_a_ledge(0.9);
    run.type_line("/tank go 42.4N 33.8E");
    for _ in 0..40 {
        if logged(&run, "stepping down it") {
            break;
        }
        run.advance(0.05);
    }
    assert!(logged(&run, "stepping down it"), "{:#?}", run.console(TANK));
    run.type_line("/tank stop");
    run.advance(30.0);
    let (ns, _, _) = run.player_place().expect("on the starting side");
    assert!(
        ns < 42.24 && !logged(&run, "arrived at"),
        "{ns}: {:#?}",
        run.console(TANK)
    );
    note_asserted("plugins.samples.the-tank-goes-somewhere-by-a-journey-with-the-macro-stopped");
}

/// The Training Academy profile the Tank ships: a meta for each starting town's Academy, its
/// routes embedded, each read whole (its twenty-one states, nothing it holds left uncarried), and
/// the loot profile that keeps the quest's items.
fn the_tanks_academy_profile_reads_whole_for_every_starting_town() {
    let (mut run, _) = tank(Vec::new());
    for town in ["holtburg", "shoushi", "yaraq", "sanamar"] {
        run.type_line(&format!("/tank meta academy-{town}.met"));
        run.advance(1.0);
        let console = run.console(TANK);
        let read = format!("meta academy-{town}.met: 21 states");
        assert!(
            console.iter().any(|l| l.ends_with(&read)),
            "{read}: {console:#?}"
        );
    }
    assert!(
        !logged(&run, "not carried") && !logged(&run, "does not read"),
        "{:#?}",
        run.console(TANK)
    );
    run.type_line("/tank profile academy.utl");
    run.advance(1.0);
    assert!(
        logged(&run, "loot profile academy.utl: 3 rules"),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted("plugins.samples.the-tanks-academy-profile-reads-whole-for-every-starting-town");
}

/// The litmus profile: a VTank meta for a fresh character in Holtburg. Run, it reads whole (its six
/// states), loads its loot profile, sets the macro up (a full pack goes to the vendor) and its
/// vendor, travels by a journey through the Holtburg Redoubt portal into the dungeon, and walks its
/// route there. Dead, with nothing to go back for (as the game says), and back to life in town,
/// the macro travels to its hunting place again by itself.
fn the_tanks_litmus_profile_sets_up_travels_to_its_dungeon_and_goes_back_when_far() {
    use dereth_plugin_api::Value;
    use dereth_testkit::scripted_travel::ScriptedPortal;
    const BROKER: u32 = 0x8000_00B8;
    let outdoors = |ns: f64, ew: f64| {
        dereth_plugin_host::places::from_coords(ns, ew, 0.0).expect("on the map")
    };
    // The Redoubt's entrance, where its portal sends: block 0x0163, (140, -40, 0).
    let entrance = dereth_plugin_host::places::from_value(
        &Value::map()
            .with("cell", 0x0163_01AC_u32)
            .with("x", 140.0)
            .with("y", -40.0)
            .with("z", 0.0),
    )
    .expect("a cell place");
    let (mut run, _) = tank(vec![ScriptedObject {
        id: BROKER,
        name: "Contract Broker".into(),
        obj_type: item_type::CREATURE,
        bitfield: bitfield::VENDOR,
        place: Some((42.2, 33.8002)),
        vendor: Some(dereth_testkit::plugins::ScriptedVendor {
            buys: item_type::MELEE_WEAPON,
            ..Default::default()
        }),
        ..ScriptedObject::default()
    }]);
    run.scripted_portals(
        &[ScriptedPortal {
            name: "Holtburg Redoubt".into(),
            class: 4935,
            at: outdoors(42.2, 33.85),
            to: entrance,
            source: dereth_navigation::EdgeSource::Published,
            refuses: false,
        }],
        Vec::new(),
    );
    run.type_line("/tank meta litmus-holtburg.met");
    run.advance(1.0);
    run.type_line("/tank start");
    let mut t = 0.0;
    while t < 90.0 && !logged(&run, "(1 portals, 0 recalls)") {
        run.advance(0.5);
        t += 0.5;
    }
    let console = run.console(TANK);
    let at = |needle: &str| {
        console
            .iter()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("{needle:?} not in {console:#?}"))
    };
    at("meta litmus-holtburg.met: 6 states");
    at("loot profile litmus.utl: 8 rules");
    at("meta: onfullpack = vendor");
    at("meta: recovercorpse = true");
    let planned = at("journey: walk, portal Holtburg Redoubt");
    assert!(at("travelling to portal Holtburg Redoubt") < planned);
    assert!(planned < at("(1 portals, 0 recalls)"));
    at("route from the meta: linear, 15 waypoints");
    assert!(
        !logged(&run, "not carried") && !logged(&run, "does not read"),
        "{console:#?}"
    );
    let vendor = store_vendor(&mut run);
    assert_eq!(vendor.as_deref(), Some("Contract Broker"));
    // The pyreals the sales bring are bought as trade notes there.
    run.type_line("/tank buy");
    assert!(
        run.printed()
            .iter()
            .any(|l| l.contains("buy Trade Note (250,000) up to 250 (0 held)")),
        "{:#?}",
        run.printed()
    );
    // A death that left nothing to go back for, and back to life in town: to the hunting place
    // again.
    let before = run
        .console(TANK)
        .iter()
        .filter(|l| l.contains("travelling to portal Holtburg Redoubt"))
        .count();
    run.die();
    run.server_says(&[dereth_testkit::plugins::ui_event(
        &dereth_protocol::comms::CommunicationTextboxString {
            text: "You have retained all your items. You do not need to recover your corpse!"
                .into(),
            text_type: 0,
        },
    )]);
    run.teleport(42.2, 33.8);
    let mut t = 0.0;
    while t < 60.0
        && run
            .console(TANK)
            .iter()
            .filter(|l| l.contains("travelling to portal Holtburg Redoubt"))
            .count()
            == before
    {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(
        run.console(TANK)
            .iter()
            .filter(|l| l.contains("travelling to portal Holtburg Redoubt"))
            .count()
            > before,
        "{:#?}",
        run.console(TANK)
    );
    note_asserted("plugins.samples.the-tanks-litmus-profile-sets-up-travels-to-its-dungeon-and-goes-back-when-far");
}

/// The character in a pen whose walls stand 10 m off on three sides and whose fourth, north, is a
/// ledge `height` metres high; a journey to a place 48 m north answers that only a drop off the
/// ledge leads on.
fn penned_above_a_ledge(height: f64) -> PluginRun {
    use dereth_testkit::plugins::{START_EW, START_NS};
    let (mut run, _) = tank(Vec::new());
    let m = |metres: f64| metres / 240.0;
    let (s, n, w, e) = (
        START_NS - m(10.0),
        START_NS + m(10.0),
        START_EW - m(10.0),
        START_EW + m(10.0),
    );
    run.wall((s, w), (n, w));
    run.wall((s, e), (n, e));
    run.wall((s, w), (s, e));
    run.ledge((n, w), (n, e), height);
    run.type_line("/tank set EnableBuffing false");
    run
}

/// Where only a drop off a ledge leads on (the client's journeys leave a drop to the player), a
/// journey of the Tank's steps down one no higher than the body steps down without falling: it
/// walks to the ledge's edge, steps off, and makes the journey again, arriving. A higher one it
/// leaves, the journey failing as the client's did.
fn the_tanks_journey_steps_down_a_ledge_only_a_drop_leads_on_from_when_no_higher_than_a_step_down()
{
    use dereth_testkit::plugins::START_NS;
    let mut run = penned_above_a_ledge(0.9);
    run.type_line("/tank go 42.4N 33.8E");
    let mut t = 0.0;
    while t < 60.0 && !logged(&run, "arrived ") {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(
        logged(
            &run,
            "journey: only a drop of 0.9 m off a ledge leads on; stepping down it"
        ),
        "{:#?}",
        run.console(TANK)
    );
    assert!(logged(&run, "arrived "), "{:#?}", run.console(TANK));
    let (ns, _, _) = run.player_place().expect("placed");
    assert!(
        ns > START_NS + 40.0 / 240.0,
        "beyond the ledge: {:.1} m north",
        (ns - START_NS) * 240.0
    );
    // Two metres high: left as it is.
    let mut run = penned_above_a_ledge(2.0);
    run.type_line("/tank go 42.4N 33.8E");
    let mut t = 0.0;
    while t < 60.0 && !logged(&run, "journey failed: only_by_drop: a drop of 2.0 m") {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(
        logged(&run, "journey failed: only_by_drop: a drop of 2.0 m"),
        "{:#?}",
        run.console(TANK)
    );
    assert!(
        !logged(&run, "stepping down it"),
        "{:#?}",
        run.console(TANK)
    );
    let (ns, _, _) = run.player_place().expect("placed");
    assert!(ns < START_NS + 10.0 / 240.0, "still above the ledge");
    note_asserted("plugins.samples.the-tanks-journey-steps-down-a-ledge-only-a-drop-leads-on-from-when-no-higher-than-a-step-down");
}

/// The vendor the Tank's vendor trip goes to, as its setting says.
fn store_vendor(run: &mut PluginRun) -> Option<String> {
    run.type_line("/tank settings");
    run.advance(0.5);
    run.printed()
        .iter()
        .find_map(|l| l.strip_prefix("[Tank] Vendor = ").map(str::to_owned))
}

/// The owner's restart inside Tusker Barracks: a world that knows only a portal of that name to the
/// land beside the dungeon (Facility Hub's), the character already inside, having walked in by the
/// dungeon's own portal of that name. `/tank hunt Tusker Barracks` hunts where it stands, rather
/// than travelling out to the land beside it and back in.
/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn a_named_hunt_restarted_inside_its_dungeon_hunts_where_it_stands() {
    use dereth_testkit::scripted_travel::ScriptedPortal;
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    run.scripted_portals(
        &[ScriptedPortal {
            name: "Tusker Barracks".into(),
            class: 42176,
            at: dereth_plugin_host::places::from_coords(42.2, 33.85, 0.0).expect("on the map"),
            to: dereth_plugin_host::places::from_coords(30.0, 30.0, 0.0).expect("on the map"),
            source: dereth_navigation::EdgeSource::Learned,
            refuses: false,
        }],
        Vec::new(),
    );
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: 0x8000_0E02,
            name: "Tusker Barracks".into(),
            obj_type: item_type::PORTAL,
            bitfield: 0x0004_0000 | bitfield::STUCK,
            place: Some((42.2, 33.805)),
            ..ScriptedObject::default()
        }],
    );
    run.type_line("/tank set EnableBuffing false");
    run.advance(1.5);
    run.teleport_to(
        dereth_plugin_host::places::from_value(
            &dereth_plugin_api::Value::map()
                .with("cell", 0x5A48_01B5u32)
                .with("x", 40.0)
                .with("y", -170.0)
                .with("z", 0.005),
        )
        .expect("a cell place"),
    );
    run.advance(1.5);
    run.type_line("/tank hunt tusker barracks");
    run.advance(3.0);
    assert!(
        logged(&run, "hunting at tusker barracks"),
        "{:#?}",
        run.console(TANK)
    );
    assert!(!logged(&run, "travelling"), "{:#?}", run.console(TANK));
}

/// A dungeon the character went into by a portal no journey learned (walked into by the player,
/// then hunted where it stands): dead in there and back to life outside, the Tank goes back in by
/// the portal it stood at as it went in, rather than giving up with no journey known.
/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn a_journey_back_into_a_dungeon_walked_into_goes_in_by_the_portal_it_was_entered_by() {
    let inside = dereth_plugin_host::places::from_value(
        &dereth_plugin_api::Value::map()
            .with("cell", 0x01A4_0100u32)
            .with("x", 10.0)
            .with("y", -40.0)
            .with("z", 0.0),
    )
    .unwrap();
    let (mut run, _) = tank(vec![ScriptedObject {
        id: 0x8000_0D02,
        name: "Tusker Barracks".into(),
        obj_type: item_type::PORTAL,
        bitfield: 0x0004_0000 | bitfield::STUCK,
        place: Some((42.2, 33.805)),
        ..ScriptedObject::default()
    }]);
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank set StopMacroOnDeath false");
    let uses = |run: &PluginRun| run.sent().iter().filter(|s| *s == "use 0x80000d02").count();
    // Walked into by the player, beside it, then hunted where it stands.
    run.advance(1.5);
    run.teleport_to(inside);
    run.advance(1.5);
    run.type_line("/tank start");
    run.advance(2.0);
    assert_eq!(uses(&run), 0);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.die();
    run.advance(1.0);
    run.teleport(42.2, 33.8);
    let mut t = 0.0;
    while t < 60.0 && uses(&run) < 1 {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(
        logged(&run, "going in by Tusker Barracks"),
        "{:#?}",
        run.console(TANK)
    );
    run.teleport_to(inside);
    let mut t = 0.0;
    while t < 30.0 && !logged(&run, "arrived ") {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(logged(&run, "arrived "), "{:#?}", run.console(TANK));
}

/// A dungeon hunted from its visible entrance, on a world without a portal table: the client's
/// journeys never learn a portal used by hand, so a journey back into the dungeon from outside
/// knows no way in. The Tank goes in by the entrance it first used, and on from where it lands.
/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn a_journey_back_into_a_dungeon_hunted_from_its_entrance_goes_in_by_that_entrance() {
    let inside = dereth_plugin_host::places::from_value(
        &dereth_plugin_api::Value::map()
            .with("cell", 0x01A4_0100u32)
            .with("x", 10.0)
            .with("y", -40.0)
            .with("z", 0.0),
    )
    .unwrap();
    let (mut run, _) = tank(vec![ScriptedObject {
        id: 0x8000_0D01,
        name: "Portal to Mite Tunnels".into(),
        obj_type: item_type::PORTAL,
        bitfield: 0x0004_0000 | bitfield::STUCK,
        place: Some((42.2, 33.805)),
        ..ScriptedObject::default()
    }]);
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank set StopMacroOnDeath false");
    run.type_line("/tank hunt Mite Tunnels");
    run.advance(1.5);
    let uses = |run: &PluginRun| run.sent().iter().filter(|s| *s == "use 0x80000d01").count();
    assert_eq!(uses(&run), 1, "{:?}", run.console(TANK));
    run.teleport_to(inside);
    run.advance(2.0);
    assert!(
        logged(&run, "hunting at Mite Tunnels"),
        "{:#?}",
        run.console(TANK)
    );
    // Dead in there, and back to life outside: back in for the corpse.
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.die();
    run.advance(1.0);
    run.teleport(42.2, 33.8);
    let mut t = 0.0;
    while t < 60.0 && uses(&run) < 2 {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(
        logged(&run, "going in by Portal to Mite Tunnels"),
        "{:#?}",
        run.console(TANK)
    );
    assert_eq!(uses(&run), 2, "{:#?}", run.console(TANK));
    run.teleport_to(inside);
    let mut t = 0.0;
    while t < 30.0 && !logged(&run, "arrived ") {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(logged(&run, "arrived "), "{:#?}", run.console(TANK));
}

/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn the_place_picker_can_travel_once_through_a_visible_portal_on_a_world_without_a_table() {
    let (mut run, _) = tank(vec![ScriptedObject {
        id: 0x8000_0D01,
        name: "Portal to Mite Tunnels".into(),
        obj_type: item_type::PORTAL,
        bitfield: 0x0004_0000 | bitfield::STUCK,
        place: Some((42.2, 33.805)),
        ..ScriptedObject::default()
    }]);
    run.click(TANK, "main.places");
    run.set(TANK, "places.place_query", "mite".into());
    assert!(run.ui_dump().contains("Mite Tunnels"));
    run.choose(TANK, "places.place_matches", vec![1]);
    run.click(TANK, "places.place_go");
    run.advance(1.5);
    assert!(
        run.sent().iter().any(|s| s == "use 0x80000d01"),
        "{:?}",
        run.console(TANK)
    );
    run.teleport(35.0, 31.2);
    run.advance(2.0);
    assert!(logged(&run, "arrived at Mite Tunnels"));
    assert!(!logged(&run, "hunting at"));
}

/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn the_hunter_can_search_by_prefix_and_pick_the_second_of_two_dungeons_with_one_name() {
    use dereth_plugin_host::PluginFiles;
    use dereth_testkit::scripted_travel::ScriptedPortal;
    let entrance = |class, ew, to: u32| ScriptedPortal {
        name: "Hall of Trials Portal".into(),
        class,
        at: dereth_plugin_host::places::from_coords(42.2, ew, 0.0).unwrap(),
        to: dereth_plugin_host::places::from_value(
            &dereth_plugin_api::Value::map()
                .with("cell", to)
                .with("x", 10.0)
                .with("y", -40.0)
                .with("z", 0.0),
        )
        .unwrap(),
        source: dereth_navigation::EdgeSource::Published,
        refuses: false,
    };
    let mut run = PluginRun::on_a_work_clock(3.0);
    run.scripted_portals(
        &[
            entrance(1401, 33.83, 0x01A4_0100),
            entrance(1402, 33.86, 0x01A5_0100),
            entrance(1403, 33.9, 0x01A4_0100),
        ],
        Vec::new(),
    );
    let mut files = dereth_testkit::plugins::SharedFiles::default();
    let mut run = super::tank::tank_in(run, &files, Vec::new());
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank monitor on");
    run.set(TANK, "main.hunt_at", "hall tri".into());
    run.click(TANK, "main.places");
    let dump = run.ui_dump();
    let places = dump
        .lines()
        .find(|s| s.contains("place_matches"))
        .expect("destination list");
    assert_eq!(places.matches("Hall of Trials").count(), 2, "{places}");
    assert!(
        places.contains("33.9E") && places.contains("33.8E"),
        "{places}"
    );
    run.choose(TANK, "places.place_matches", vec![1]);
    run.set(TANK, "places.place_query", "nowhere".into());
    assert!(run.ui_dump().contains("No matches"));
    run.advance(0.5);
    assert!(run.moves().is_empty());
    run.set(TANK, "places.place_query", "hall".into());
    run.choose(TANK, "places.place_matches", vec![2]);
    run.click(TANK, "places.place_hunt");
    run.advance(15.0);
    let path = files
        .list(TANK)
        .into_iter()
        .find(|s| s.starts_with("monitor/"))
        .unwrap();
    let last: serde_json::Value =
        serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap();
    assert_eq!(
        last["cell"],
        0x01A5_0100_u32,
        "{:?} {:?}",
        run.moves(),
        run.console(TANK)
    );
    assert_eq!(last["hunt"], "Hall of Trials");
    assert_eq!(run.status(TANK), "running");
}

/// `/tank hunt <name>` naming a portal's destination outdoors, beside the dungeon of that name, on a
/// world that does not say where the dungeon's own portal leads: the Tank travels there, goes in
/// by the portal of that name it finds standing there, and hunts inside.
/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn a_hunt_named_for_the_land_beside_a_dungeon_goes_in_by_the_portal_standing_there() {
    use dereth_testkit::scripted_travel::ScriptedPortal;
    const DOOR: u32 = 0x8000_0E01;
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    run.scripted_portals(
        &[ScriptedPortal {
            name: "Tusker Barracks".into(),
            class: 22655,
            at: dereth_plugin_host::places::from_coords(42.2, 33.85, 0.0).expect("on the map"),
            to: dereth_plugin_host::places::from_coords(30.0, 30.0, 0.0).expect("on the map"),
            source: dereth_navigation::EdgeSource::Published,
            refuses: false,
        }],
        Vec::new(),
    );
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: DOOR,
            name: "Tusker Barracks".into(),
            obj_type: item_type::PORTAL,
            bitfield: 0x0004_0000 | bitfield::STUCK,
            place: Some((30.0, 30.005)),
            ..ScriptedObject::default()
        }],
    );
    run.advance(0.5);
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank hunt tusker barracks");
    let door = format!("use {DOOR:#x}");
    let mut t = 0.0;
    while t < 60.0 && !run.sent().contains(&door) {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(
        logged(&run, "going in by Tusker Barracks"),
        "{:#?}",
        run.console(TANK)
    );
    assert!(run.sent().contains(&door), "{:#?}", run.console(TANK));
    assert!(!logged(&run, "hunting at"), "{:#?}", run.console(TANK));
    run.teleport_to(
        dereth_plugin_host::places::from_value(
            &dereth_plugin_api::Value::map()
                .with("cell", 0x5A48_0100u32)
                .with("x", 10.0)
                .with("y", -40.0)
                .with("z", 0.0),
        )
        .expect("a cell place"),
    );
    let mut t = 0.0;
    while t < 30.0 && !logged(&run, "hunting at tusker barracks") {
        run.advance(0.5);
        t += 0.5;
    }
    assert!(
        logged(&run, "hunting at tusker barracks"),
        "{:#?}",
        run.console(TANK)
    );
}

/// `/tank hunt <name>` with a dungeon's name, as the Navigator lists it: two portals are named
/// "Tusker Abode", the dungeon's own outdoors and one in another dungeon sending to the land beside
/// it, and the Tank travels through the dungeon's own into it. Two dungeons of one name, and a name
/// nothing is, are each said with what they could be, and nothing is hunted.
fn the_tank_hunts_at_a_dungeon_named_as_the_navigator_names_it() {
    use dereth_testkit::scripted_travel::ScriptedPortal;
    let outdoors = |ns: f64, ew: f64| {
        dereth_plugin_host::places::from_coords(ns, ew, 0.0).expect("on the map")
    };
    let cell = |cell: u32, x: f64, y: f64| {
        dereth_plugin_host::places::from_value(
            &dereth_plugin_api::Value::map()
                .with("cell", cell)
                .with("x", x)
                .with("y", y)
                .with("z", 0.0),
        )
        .expect("a cell place")
    };
    let portal = |name: &str, class: u32, at, to| ScriptedPortal {
        name: name.into(),
        class,
        at,
        to,
        source: dereth_navigation::EdgeSource::Published,
        refuses: false,
    };
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    run.scripted_portals(
        &[
            portal(
                "Tusker Abode",
                22654,
                outdoors(42.2, 33.85),
                cell(0x019E_0114, 10.0, -40.0),
            ),
            portal(
                "Tusker Abode",
                42175,
                cell(0x01A0_0110, 20.0, -20.0),
                outdoors(30.0, 30.0),
            ),
            portal(
                "Drudge Hideout",
                2068,
                outdoors(42.25, 33.8),
                cell(0x01A4_0100, 5.0, -5.0),
            ),
            portal(
                "Drudge Hideout Portal",
                2069,
                outdoors(10.0, 10.0),
                cell(0x01A5_0100, 5.0, -5.0),
            ),
        ],
        Vec::new(),
    );
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    let said = |run: &PluginRun, from: usize| -> Vec<String> {
        run.printed().into_iter().skip(from).collect()
    };
    let from = run.printed().len();
    run.type_line("/tank hunt Drudge Hideout");
    run.type_line("/tank hunt Nowhere Keep");
    let lines = said(&run, from);
    assert!(
        lines.iter().any(|l| l.starts_with("[Tank] Drudge Hideout names 2 places: Drudge Hideout (dungeon) at 42.2N 33.8E; Drudge Hideout (dungeon) at 10.0N 10.0E")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l == "[Tank] No place named Nowhere Keep is known."),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|l| l.starts_with("[Tank] Hunting at")),
        "{lines:?}"
    );
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank hunt tusker abode");
    run.advance(15.0);
    let lines = said(&run, from);
    assert!(
        lines.iter().any(|l| l == "[Tank] Hunting at tusker abode."),
        "{lines:?}"
    );
    assert!(
        run.player_place().is_none(),
        "into the dungeon through its own portal: {:?} {:#?}",
        run.moves(),
        run.console(TANK)
    );
    // In the Find window the dungeon is listed first, and a hunt at the other Tusker Abode (the
    // land a portal of the name leads to) is a hunt inside the dungeon too.
    run.set(TANK, "main.hunt_at", "tusker abode".into());
    run.click(TANK, "main.places");
    let dump = run.ui_dump();
    let places = dump
        .lines()
        .find(|s| s.contains("place_matches"))
        .expect("destination list");
    assert!(
        places.find("dungeon") < places.find("destination"),
        "{places}"
    );
    run.choose(TANK, "places.place_matches", vec![2]);
    run.click(TANK, "places.place_hunt");
    run.advance(0.5);
    assert!(
        run.console(TANK)
            .iter()
            .any(|l| l.contains("hunting inside Tusker Abode, not at its door")),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it",
    );
}

/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn a_delayed_crossing_or_a_reused_id_cancels_a_pending_portal_retry() {
    use dereth_testkit::plugins::ui_event;
    for landed in [true, false] {
        let portal = || ScriptedObject {
            id: 0x8000_0D01,
            name: "Portal to Mite Tunnels".into(),
            obj_type: item_type::PORTAL,
            bitfield: 0x0004_0000 | bitfield::STUCK,
            place: Some((42.2, 33.805)),
            ..ScriptedObject::default()
        };
        let (mut run, _) = tank(vec![portal()]);
        run.type_line("/tank set EnableBuffing false");
        run.type_line("/tank hunt Mite Tunnels");
        for _ in 0..50 {
            run.advance(0.1);
            if run.sent().iter().any(|s| s == "use 0x80000d01") {
                break;
            }
        }
        run.server_says(&[ui_event(
            &dereth_protocol::comms::CommunicationWeenieError { error_type: 0x04A7 },
        )]);
        for _ in 0..20 {
            run.advance(0.1);
            if logged(&run, "teleported too recently") {
                break;
            }
        }
        assert!(
            logged(&run, "teleported too recently"),
            "{:#?}",
            run.console(TANK)
        );
        if landed {
            run.teleport(35.0, 31.2);
        } else {
            run.remove(portal().id);
            run.spawn(vec![ScriptedObject {
                name: "Another destination".into(),
                ..portal()
            }]);
        }
        for _ in 0..60 {
            run.advance(0.1);
        }
        let uses = run.sent().iter().filter(|s| *s == "use 0x80000d01").count();
        assert_eq!(uses, 1, "landed={landed} {:#?}", run.console(TANK));
        assert_eq!(
            logged(&run, "hunting at Mite Tunnels"),
            landed,
            "{:#?}",
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn a_named_hunt_inside_the_dungeon_never_starts_a_journey_to_its_drop() {
    use dereth_testkit::scripted_travel::ScriptedPortal;
    let room = |cell: u32, x: f64| {
        dereth_plugin_host::places::from_value(
            &dereth_plugin_api::Value::map()
                .with("cell", cell)
                .with("x", x)
                .with("y", -40.)
                .with("z", 0.),
        )
        .unwrap()
    };
    for (at, command, local) in [
        (0x5A48_0100_u32, "/tank hunt Tusker Barracks", true),
        (0x5A48_0104, "/tank hunt Tusker Barracks", true),
        (0x5A48_0100, "hunt button", true),
        (0x5A48_0104, "find and hunt", true),
        (0x5A48_0104, "empty hunt button", true),
        (0x5A48_0104, "/tank hunt here", true),
        (0x5A49_0100, "/tank hunt portal Tusker Barracks", false),
        (0x5A48_0100, "/tank hunt portal Tusker Barracks", true),
        (
            0x5A48_0104,
            "/tank hunt portal Tusker Barracks Portal",
            true,
        ),
        (
            0x5A49_0100,
            "/tank hunt portal Tusker Barracks Portal",
            false,
        ),
        (0x5A48_0100, "/tank go portal Tusker Barracks Portal", false),
        (0x5A48_0100, "/tank hunt 0x5A480100", true),
        (0x5A48_0104, "/tank hunt 0x5A480100", false),
        (0x5A49_0100, "/tank hunt Tusker Barracks", false),
        (0x5A48_0104, "/tank go Tusker Barracks", false),
    ] {
        let mut run = PluginRun::new();
        run.scripted_portals(
            &[ScriptedPortal {
                name: "Tusker Barracks Portal".into(),
                class: 22655,
                at: dereth_plugin_host::places::from_coords(42.2, 33.85, 0.0).unwrap(),
                to: room(0x5A48_0100_u32, 10.0),
                source: dereth_navigation::EdgeSource::Learned,
                refuses: false,
            }],
            Vec::new(),
        );
        let mut run = super::tank::tank_in(
            run,
            &dereth_testkit::plugins::SharedFiles::default(),
            Vec::new(),
        );
        run.teleport_to(room(at, if at == 0x5A48_0100 { 10.0 } else { 60.0 }));
        run.advance(0.5);
        run.type_line("/tank");
        let label = match at {
            0x5A48_0100 => "Tusker Barracks • At the drop",
            0x5A48_0104 => "Inside Tusker Barracks",
            _ => "Dungeon 0x5A49",
        };
        assert!(
            run.ui_dump().contains(label),
            "{label}: {:?}",
            run.console(TANK)
        );
        assert!(run.ui_dump().contains("Hunt here"));
        if command == "hunt button" {
            run.teleport_to(room(at, 25.0));
            run.advance(1.5);
            assert!(run.ui_dump().contains("Inside Tusker Barracks"));
            assert!(!run.ui_dump().contains("At the drop"));
        }
        run.type_line("/tank set EnableBuffing false");
        match command {
            "hunt button" => {
                run.set(TANK, "main.hunt_at", "Tusker Barracks".into());
                assert!(!run.ui_dump().contains("Hunt here"));
                run.click(TANK, "main.hunt");
            }
            "empty hunt button" => run.click(TANK, "main.hunt"),
            "find and hunt" => {
                run.set(TANK, "main.hunt_at", "Tusker Barracks".into());
                run.click(TANK, "main.places");
                run.choose(TANK, "places.place_matches", vec![1]);
                run.click(TANK, "places.place_hunt");
            }
            _ => run.type_line(command),
        }
        run.advance(3.);
        assert_eq!(
            run.last_journey_target().is_none(),
            local,
            "{command} from {at:#x} {:?} {:?}",
            run.console(TANK),
            run.printed()
        );
        if local {
            assert!(
                logged(&run, "hunting at"),
                "{:?} {:?}",
                run.console(TANK),
                run.printed()
            );
            assert!(!logged(&run, "travelling to"), "{:?}", run.console(TANK));
            assert_eq!(run.status(TANK), "running");
        }
    }
}

/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn the_current_dungeon_breaks_a_tie_for_hunting_but_traveling_still_needs_a_choice() {
    use dereth_testkit::scripted_travel::ScriptedPortal;
    let room = |cell: u32| {
        dereth_plugin_host::places::from_value(
            &dereth_plugin_api::Value::map()
                .with("cell", cell)
                .with("x", 10.0)
                .with("y", -40.)
                .with("z", 0.),
        )
        .unwrap()
    };
    let door = |class, ew, cell| ScriptedPortal {
        name: "Hall of Trials Portal".into(),
        class,
        at: dereth_plugin_host::places::from_coords(42.2, ew, 0.0).unwrap(),
        to: room(cell),
        source: dereth_navigation::EdgeSource::Learned,
        refuses: false,
    };
    for (cell, action, expect_local) in [
        (0x01A5_0100, "hunt", true),
        (0x01A4_0101, "hunt", true),
        (0x01A6_0100, "hunt", false),
        (0x01A5_0100, "go", false),
    ] {
        let mut run = PluginRun::new();
        run.scripted_portals(
            &[
                door(1401, 33.83, 0x01A4_0100),
                door(1402, 33.86, 0x01A5_0100),
            ],
            Vec::new(),
        );
        let mut run = super::tank::tank_in(
            run,
            &dereth_testkit::plugins::SharedFiles::default(),
            Vec::new(),
        );
        run.teleport_to(room(cell));
        run.advance(0.5);
        run.type_line("/tank set EnableBuffing false");
        run.type_line(&format!("/tank {action} Hall of Trials"));
        run.advance(2.0);
        assert!(run.last_journey_target().is_none());
        assert_eq!(
            logged(&run, "hunting at Hall of Trials"),
            expect_local,
            "{action} at {cell:x} {:?} {:?}",
            run.console(TANK),
            run.printed()
        );
        assert_eq!(
            run.printed()
                .iter()
                .any(|s| s.contains("use Find to choose one")),
            !expect_local
        );
    }
}

/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn a_bad_portal_or_recall_reports_a_destination_error_and_leaves_tank_responsive() {
    for command in ["/tank go portal Unknown Door", "/tank go marketplace"] {
        let (mut run, _) = tank(Vec::new());
        run.scripted_portals(&[], Vec::new());
        run.type_line(command);
        run.advance(2.0);
        let out = run.console(TANK);
        assert!(
            !out.iter()
                .any(|s| s.contains("runtime error") || s.contains("stack traceback")),
            "{command} {out:?}"
        );
        assert!(
            run.ui_dump().contains("Could not get to") || logged(&run, "no portal named"),
            "{command} {out:?}"
        );
        run.type_line("/tank set EnableBuffing false");
        run.type_line("/tank start");
        run.advance(2.);
        assert!(
            logged(&run, "started:"),
            "{command} {:?}",
            run.console(TANK)
        );
        assert_eq!(run.status(TANK), "running");
    }
}
