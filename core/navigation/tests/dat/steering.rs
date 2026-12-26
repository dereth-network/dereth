//! Routes in Holtburg and its Training Academy where a new character's walks went wrong, planned over
//! the retail cells and driven by keys through the physics world at 60, 20, 10 and 5 frames a
//! second, as the client's travel drives the player's character.

use dereth_navigation::NavPath;
use dereth_primitives::{CellId, Frame, Position, Quat, Vec3};

use crate::common::*;
use crate::drive::drive;

fn at(cell: u32, x: f32, y: f32, z: f32) -> Position {
    Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
}

/// Plan from `from` to `to` and drive the route at each frame rate: it arrives, never stuck, in
/// little more than a body running it without a stop would take.
fn driven_at_every_frame_rate(d: &mut Dungeon, what: &str, from: &Position, to: &Position) {
    let path: NavPath = d
        .nav
        .plan_toward(from, to)
        .unwrap_or_else(|e| panic!("{what}: no route: {e}"))
        .0;
    for fps in [60.0, 20.0, 10.0, 5.0] {
        let player = std::sync::Arc::clone(&d.player);
        let Dungeon { world, nav, .. } = d;
        nav.unblock();
        let mut replan = |p: &Position, toward: &Position| {
            nav.block_ahead(p, toward);
            nav.plan_toward(p, to).ok().map(|(p, _)| p)
        };
        let r = drive(world, &player, path.clone(), fps, &mut replan);
        assert!(
            r.arrived,
            "{what} at {fps} frames a second: did not arrive ({r:?})"
        );
        assert_eq!(r.stuck, 0, "{what} at {fps} frames a second: stuck ({r:?})");
        assert!(
            r.seconds <= r.ideal * 1.5 + 3.0,
            "{what} at {fps} frames a second: {:.1} s against {:.1} s",
            r.seconds,
            r.ideal
        );
    }
}

/// Behaviour: plugins.nav.a-route-is-followed-at-any-frame-rate
#[test]
fn academy_routes_that_went_wrong_are_driven_to_their_end_at_60_20_10_and_5_frames_a_second() {
    let mut d = dungeon(0x8602);
    // Through the Outer Courtyard portal, to the Sentry: the first straight walk stopped against
    // the courtyard's floor.
    driven_at_every_frame_rate(
        &mut d,
        "outer courtyard",
        &at(0x8602_02C3, 119.0, -141.0, 0.0),
        &at(0x8602_02C2, 123.75, -133.0, 0.0),
    );
    // Through the Central Courtyard portal, to the Foreman.
    driven_at_every_frame_rate(
        &mut d,
        "central courtyard",
        &at(0x8602_021E, 50.0, -54.0, 0.0),
        &at(0x8602_01F4, 36.75, -73.75, 0.0),
    );
    // Up the ramp between the hive's levels, to a place seven metres off on the level above.
    driven_at_every_frame_rate(
        &mut d,
        "hive ramp",
        &at(0x8602_01A5, 188.75, -209.0, -8.04),
        &at(0x8602_01A7, 187.75, -216.25, -6.0),
    );
    // To a waypoint three metres off in the hive, which a body circled for fifteen seconds.
    driven_at_every_frame_rate(
        &mut d,
        "hive waypoint",
        &at(0x8602_010E, 178.25, -246.75, -12.0),
        &at(0x8602_0108, 179.5, -244.25, -12.0),
    );
    // Into the woodpile, where a wasp was given up as out of reach.
    driven_at_every_frame_rate(
        &mut d,
        "woodpile",
        &at(0x8602_01F4, 36.75, -73.75, 0.0),
        &at(0x8602_01AF, 9.0, -84.0, 0.0),
    );
}

/// Behaviour: plugins.nav.a-route-is-followed-at-any-frame-rate
#[test]
fn the_dry_wells_tunnels_are_driven_from_its_portal_to_its_far_end() {
    let mut d = dungeon(0x015A);
    let (from, to) = {
        let region = d.nav.region(CellId(0x015A_01AE)).expect("the Dry Well");
        let arrival = region
            .nearest_place(&at(0x015A_01AE, 10.0, -90.0, 0.0), 3.0)
            .expect("where its portal sets one down");
        let far = farthest_from(region, arrival);
        (region.position(arrival), region.position(far))
    };
    driven_at_every_frame_rate(&mut d, "dry well", &from, &to);
}

/// The excavation under the Direlands, whose rooms go on from a building's stairs. The character
/// has walked in, so its land holds the building's rooms and those in sight.
///
/// Behaviour: plugins.nav.a-dungeon-walked-into-from-the-land-is-planned-whole
#[test]
fn a_walk_goes_on_inside_a_dungeon_walked_into_from_the_land() {
    use dereth_client_runtime::planning::{Answer, Goal, Job, Planning};
    use dereth_physics::source::LandSource;
    use dereth_world_data::land_source::DatLandSource;

    let from = at(0x2172_0300, 58.5, 116.7, 150.405);
    let to = at(0x2172_0277, 52.9, 143.8, 144.405);
    let region = dereth_world_data::landblock::load_region(&store()).expect("the region");
    let body = std::sync::Arc::new(DatLandSource::new(store(), &region).expect("the land"));
    body.set_rooms_by_sight(true);
    body.load_block_cells(dereth_primitives::LandblockId(0x2172));
    assert!(
        body.env_cell(CellId(0x2172_032D)).is_some() && body.env_cell(from.cell).is_none(),
        "the character's land holds the way in and not the rooms far inside"
    );
    let mut planning = Planning::in_frame(&body, &store(), None).expect("planner");
    planning.ask(Job::Route {
        id: 1,
        from,
        to: Goal::Place(to),
        reach: None,
        snap: None,
        from_snap: None,
    });
    let Some(Answer::Route { route, .. }) = planning.answers_waited().pop() else {
        panic!("the planner answers with a route");
    };
    let (path, whole) = route.expect("a walk leads on inside");
    assert!(whole && path.length() > 20.0, "{} m", path.length());
}

/// Behaviour: plugins.nav.a-walking-route-on-the-retail-data-goes-round-a-building-and-a-line-of-sight-stops-at-it
#[test]
fn a_long_walk_to_holtburg_goes_around_the_casino_between_the_two_ends() {
    use dereth_client_runtime::planning::{Answer, Goal, Job, Planning};

    // Physics knows the casino. The journey starts two landblocks short of it and ends two
    // beyond it, so loading only the buildings around the two ends leaves its wall out.
    let mut d = load(
        &[0xA9B0, 0xA9B1, 0xA9B2, 0xA9B3, 0xA9B4],
        true,
        Default::default(),
    );
    let from = at(0xA9B0_0011, 71.184_14, 5.692_749_5, 73.124_2);
    let to = at(0xA9B4_0019, 82.75, 10.25, 94.005);
    let body = std::sync::Arc::new(dereth_world_data::land_source::DatLandSource::beside(
        &d.nav.source().land,
    ));
    let mut planning = Planning::in_frame(&body, &store(), None).expect("planner");
    planning.ask(Job::Journey {
        id: 1,
        from,
        to: Goal::Place(to),
        portals: Vec::new(),
        refused: Vec::new(),
        teleports: Vec::new(),
        hand_backs: Vec::new(),
        reach: None,
        highest_drop: 0.0,
        falls: None,
    });
    let Some(Answer::Journey {
        first: Some(Ok((path, true))),
        ..
    }) = planning.answers_waited().pop()
    else {
        panic!("the journey is one walk into Holtburg");
    };
    for fps in [60.0, 20.0, 10.0, 5.0] {
        let r = drive(&mut d.world, &d.player, path.clone(), fps, &mut |_, _| None);
        assert!(r.arrived && r.stuck == 0, "at {fps} frames a second: {r:?}");
    }
    // The same map must also take a character already up against the south wall around it.
    for (x, y) in [
        (77.508_12, 74.435_78),
        (77.990_42, 74.351_19),
        (78.498_31, 74.355_34),
    ] {
        let from = at(0xA9B2_001C, x, y, 94.005);
        planning.ask(Job::Route {
            id: 2,
            from,
            to: Goal::Place(to),
            reach: None,
            snap: Some(6.0),
            from_snap: None,
        });
        let Some(Answer::Route {
            route: Ok((path, true)),
            ..
        }) = planning.answers_waited().pop()
        else {
            panic!("no route from the wall at {x}, {y}");
        };
        let r = drive(&mut d.world, &d.player, path, 30.0, &mut |_, _| None);
        assert!(
            r.arrived && r.stuck == 0,
            "from the wall at {x}, {y}: {r:?}"
        );
    }
}
