//! Movement in the retail client: a plugin's movements go through the client's own turn, run
//! lock, movement keys and jump, and the player's place and run lock are read back from the
//! client each frame, so the plugin host's navigator steers by where the client has the player.
//! An action of the player's own movement keys, as the client's handler of them takes it, tells
//! the next frame's plugins that the player moved the character themselves, which ends a plugin's
//! movement and puts a charging jump down without a leap; the host's own movements never do.

use std::sync::Mutex;

use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
use dereth_client_sdk::protocol::actions::unpack_action;
use dereth_client_sdk::protocol::movement::MovementAutonomousPosition;
use dereth_client_sdk::protocol::Message;
use dereth_plugin_host_retail::game::heading_of;
use dereth_plugin_host_retail::hooks::{
    on_frame, on_line_typed, on_message, on_sent, take_log, Hooks,
};
use dereth_plugin_host_retail::table::Table;

use crate::common::{actor, keys, screen, seconds, Fake};

/// Holtburg's landblock, and a place beside its lifestone.
const HOLTBURG: u32 = 0xA9B4_0000;

/// The outdoor cell of a landblock holding a place in it.
fn cell_at(x: f32, y: f32) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // inside the block
    let (cx, cy) = ((x / 24.0) as u32, (y / 24.0) as u32);
    HOLTBURG | (cx * 8 + cy + 1)
}

fn place(x: f32, y: f32, heading: f32) -> Position {
    Position::new(
        CellId(cell_at(x, y)),
        Frame::new(Vec3::new(x, y, 94.0), Quat::from_heading(heading)),
    )
}

/// Hooks with the plugin, the player in the world (a recording's entry), and the client's body
/// beside Holtburg's lifestone, facing north.
fn in_town<'a>(table: &Table, hooks: &'a Mutex<Option<Hooks>>) -> (Fake<'a>, f64) {
    let mut client = Fake::new(hooks);
    client.screen = Some(screen(table, "in_world"));
    on_frame(hooks, &mut client, 0.0);
    let mut t = 0.0;
    for b in &Corpus::shared("fellowship-two-monarch").blobs {
        t = seconds(b);
        if b.dir == Direction::ServerToClient {
            on_message(hooks, &b.payload);
        } else {
            on_sent(hooks, &b.payload, t);
        }
        on_frame(hooks, &mut client, t);
        if hooks
            .lock()
            .expect("the hooks")
            .as_ref()
            .is_some_and(|h| h.game().world().player.is_some())
        {
            break;
        }
    }
    client.body = Some(place(80.0, 20.0, 0.0));
    on_frame(hooks, &mut client, t);
    (client, t)
}

/// Frames a twentieth of a second apart for `seconds`, the client's body running forward at
/// four metres a second while its run lock is on, as the client moves it.
fn run(hooks: &Mutex<Option<Hooks>>, client: &mut Fake<'_>, mut t: f64, seconds: f64) -> f64 {
    let end = t + seconds;
    while t < end {
        t += 0.05;
        client.time = t;
        if client.autorun {
            if let Some(b) = client.body.as_mut() {
                let h = heading_of(b.frame.rotation).to_radians();
                let o = b.frame.origin;
                let (x, y) = (
                    o.x + 0.2 * dereth_client_sdk::num::math::sinf(h),
                    o.y + 0.2 * dereth_client_sdk::num::math::cosf(h),
                );
                *b = Position::new(
                    CellId(cell_at(x, y)),
                    Frame::new(Vec3::new(x, y, o.z), b.frame.rotation),
                );
            }
        }
        on_frame(hooks, client, t);
    }
    t
}

fn hooks_for(table: &Table) -> Mutex<Option<Hooks>> {
    Mutex::new(Some(
        Hooks::with_packages(table, None, vec![actor()]).expect("hooks"),
    ))
}

/// A plugin's turn, run lock, held movement key, walk and jump go through the client's own turn,
/// run lock, movement key's motion, walk key and jump; and settle by the place the client has the
/// player in.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_plugins_movements_are_the_clients_own_turn_run_lock_keys_and_jump() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_for(&table);
    let (mut client, t) = in_town(&table, &hooks);

    assert!(on_line_typed(&hooks, "/face 90"));
    let t = run(&hooks, &mut client, t, 0.5);
    assert_eq!(client.turns, [90.0], "{:?}", client.chat);
    assert!(
        client.chat.contains(&"done nav.face".to_owned()),
        "{:?}",
        client.chat
    );

    assert!(on_line_typed(&hooks, "/runlock on"));
    let t = run(&hooks, &mut client, t, 0.2);
    assert!(on_line_typed(&hooks, "/runlock off"));
    let t = run(&hooks, &mut client, t, 0.2);
    assert_eq!(client.run_locks, [true, false], "{:?}", client.chat);

    // Forward held half a second, then let go: the client's own forward motion.
    assert!(on_line_typed(&hooks, "/motion forward 500"));
    let t = run(&hooks, &mut client, t, 1.0);
    assert_eq!(
        client.motions,
        [(0x4500_0005, true), (0x4500_0005, false)],
        "{:?}",
        client.chat
    );

    // Forward walked half a second: the walk key held with it, and let go first.
    let _ = take_log(&hooks);
    assert!(on_line_typed(&hooks, "/motion forward 500 walk"));
    let t = run(&hooks, &mut client, t, 1.0);
    assert_eq!(client.walks, [true, false], "{:?}", client.chat);
    // The host's log says where the client had the player at each press and letting go.
    let log = take_log(&hooks);
    let at = |line: &str| {
        log.iter()
            .any(|l| l.starts_with(line) && l.contains(" at A9B4"))
    };
    assert!(at("walk key true at "), "{log:?}");
    assert!(at("motion 0x45000005 true at "), "{log:?}");
    assert!(at("motion 0x45000005 false at "), "{log:?}");
    assert_eq!(
        client.motions[2..],
        [(0x4500_0005, true), (0x4500_0005, false)],
        "{:?}",
        client.chat
    );

    // A jump charged for a third of a second: the jump key's press and its letting go.
    assert!(on_line_typed(&hooks, "/leap 300"));
    run(&hooks, &mut client, t, 1.0);
    assert_eq!(client.jumps, ["charge", "leap"], "{:?}", client.chat);
    assert!(client.actions.is_empty(), "nothing through the sender");
}

/// A plugin's move to a place thirty metres away: the host turns the client's player toward it
/// with the client's own turn, sets the client's run lock, steers by the place the client has the
/// player in, and lets the run lock go on arrival, within the range asked for.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_plugins_move_runs_the_client_by_its_run_lock_to_the_place_and_stops() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_for(&table);
    let (mut client, t) = in_town(&table, &hooks);
    let (x, y) = (110.0_f32, 10.0_f32);
    assert!(on_line_typed(
        &hooks,
        &format!("/goto {} {x} {y} 94", cell_at(x, y))
    ));
    run(&hooks, &mut client, t, 20.0);
    assert!(
        client
            .chat
            .iter()
            .any(|l| l.starts_with("done nav.move_to")),
        "{:?}",
        client.chat
    );
    // Turned toward it first (east, a little south), ran, and let the run lock go.
    let first = *client.turns.first().expect("a turn toward the place");
    assert!((first - 108.4).abs() < 3.0, "turned to {first}");
    assert_eq!(client.run_locks.first(), Some(&true));
    assert_eq!(client.run_locks.last(), Some(&false));
    assert!(!client.autorun);
    let b = client.body.expect("the body");
    let d = ((b.frame.origin.x - x).powi(2) + (b.frame.origin.y - y).powi(2)).sqrt();
    assert!(d <= 2.5, "arrived within range: {d} m off");
    assert!(client.actions.is_empty(), "nothing through the sender");
}

/// Without the client's world view (its body and movement controls not found), the movements
/// fail at once as unavailable, with why.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn without_the_clients_world_view_movements_fail_at_once_with_why() {
    let table = Table::built_in().expect("the table");
    let mut state = Hooks::with_packages(&table, None, vec![actor()]).expect("hooks");
    state.missing(&["nav.face"], "world-view was not found in the client");
    let hooks = Mutex::new(Some(state));
    let (mut client, t) = in_town(&table, &hooks);
    assert!(on_line_typed(&hooks, "/face 90"));
    run(&hooks, &mut client, t, 0.2);
    assert!(
        client.chat.contains(
            &"failed nav.face unavailable (world-view was not found in the client)".to_owned()
        ),
        "{:?}",
        client.chat
    );
    assert!(client.turns.is_empty());
}

/// A plugin's move along its own places runs the client by its forward key, steering with the
/// client's own heading while it runs, and lets the key go at the last place.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_plugins_move_along_runs_the_clients_forward_key_and_steers_its_heading() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_for(&table);
    let (mut client, t) = in_town(&table, &hooks);
    // North ten metres, then east fifteen: the cell is the first place's, as a route gives it.
    assert!(on_line_typed(
        &hooks,
        &format!("/along {} 80 30 95 30", cell_at(80.0, 30.0))
    ));
    // The forward key held runs the body, as the run lock does in `run`; a turn key held turns
    // it, ninety degrees a second.
    let held = |client: &Fake<'_>, motion: u32| {
        client
            .motions
            .iter()
            .rev()
            .find(|(m, _)| *m == motion)
            .is_some_and(|(_, on)| *on)
    };
    let mut t = t;
    for _ in 0..600 {
        t += 0.05;
        client.time = t;
        let (forward, right, left) = (
            held(&client, 0x4500_0005),
            held(&client, 0x6500_000D),
            held(&client, 0x6500_000E),
        );
        if let Some(b) = client.body.as_mut() {
            let mut h = heading_of(b.frame.rotation);
            if right {
                h += 4.5;
            }
            if left {
                h -= 4.5;
            }
            let o = b.frame.origin;
            let (x, y) = if forward {
                let r = h.to_radians();
                (
                    o.x + 0.2 * dereth_client_sdk::num::math::sinf(r),
                    o.y + 0.2 * dereth_client_sdk::num::math::cosf(r),
                )
            } else {
                (o.x, o.y)
            };
            *b = Position::new(
                CellId(cell_at(x, y)),
                Frame::new(Vec3::new(x, y, o.z), Quat::from_heading(h)),
            );
        }
        on_frame(&hooks, &mut client, t);
        if client.chat.iter().any(|l| l.contains("nav.move_along")) {
            break;
        }
    }
    // A few frames more, for the keys' letting go after the move's end.
    for _ in 0..5 {
        t += 0.05;
        on_frame(&hooks, &mut client, t);
    }
    assert!(
        client
            .chat
            .iter()
            .any(|l| l.starts_with("done nav.move_along")),
        "{:?}",
        client.chat
    );
    // The forward key pressed first and let go at the end; the corner turned by the client's own
    // turn key, and the way between steered by its heading.
    assert_eq!(client.motions.first(), Some(&(0x4500_0005, true)));
    assert!(
        !held(&client, 0x4500_0005),
        "forward let go: {:x?}",
        client.motions
    );
    assert!(
        client.motions.contains(&(0x6500_000D, true)),
        "{:x?}",
        client.motions
    );
    assert!(!client.headings.is_empty(), "steered while running");
    let b = client.body.expect("the body");
    let d = ((b.frame.origin.x - 95.0).powi(2) + (b.frame.origin.y - 30.0).powi(2)).sqrt();
    assert!(d <= 2.5, "arrived within range: {d} m off");
}

/// The player's place the client reports to the server as it moves (each recorded
/// `Movement_AutonomousPosition`, `0xF753`), read back from the client as its body, is the place
/// the model has the player in: cell, origin and heading.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn the_place_the_client_moves_the_player_to_is_the_models() {
    let table = Table::built_in().expect("the table");
    let mut compared = 0;
    for name in ["long-solo-play", "long-movement-run"] {
        let hooks = hooks_for(&table);
        let mut client = Fake::new(&hooks);
        client.screen = Some(screen(&table, "in_world"));
        on_frame(&hooks, &mut client, 0.0);
        for b in &Corpus::shared(name).blobs {
            let t = seconds(b);
            if b.dir == Direction::ServerToClient {
                on_message(&hooks, &b.payload);
                continue;
            }
            on_sent(&hooks, &b.payload, t);
            let Ok(mut a) = unpack_action(&b.payload) else {
                continue;
            };
            if a.sub_type.0 != 0xF753 || b.payload[..4] != 0xF7B1_u32.to_le_bytes() {
                continue;
            }
            let p: Position = MovementAutonomousPosition::read(&mut a.body)
                .expect("a recorded position")
                .0
                .position
                .into();
            client.body = Some(p);
            on_frame(&hooks, &mut client, t);
            let s = hooks
                .lock()
                .expect("the hooks")
                .as_ref()
                .expect("hooks")
                .game()
                .summary();
            assert_eq!(s.cell, Some(p.cell.0), "{name} at {}", b.idx);
            let (x, y, z, heading) = s.place.expect("the place");
            let o = p.frame.origin;
            assert_eq!((x, y, z), (o.x, o.y, o.z), "{name} at {}", b.idx);
            assert!(
                (heading - heading_of(p.frame.rotation)).abs() < 1e-3,
                "{name} at {}",
                b.idx
            );
            compared += 1;
        }
    }
    // The two recordings' positions: 552 and 86.
    assert_eq!(compared, 638);
}

/// A plugin reads the player's place as the client has the body: its map coordinates, heading
/// and cell are what Dereth's own client gives for a body standing there.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_plugin_reads_the_players_coordinates_where_the_client_has_the_body() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_for(&table);
    let (mut client, t) = in_town(&table, &hooks);
    let mut t = t;
    for (x, y, heading) in [(80.0, 20.0, 0.0), (110.0, 10.0, 90.0), (30.0, 150.0, 270.0)] {
        let p = place(x, y, heading);
        client.body = Some(p);
        assert!(on_line_typed(&hooks, "/whereami"));
        t += 0.1;
        on_frame(&hooks, &mut client, t);
        t += 0.1;
        on_frame(&hooks, &mut client, t);
        let (cx, cy) = dereth_client_sdk::runtime::hud::player_coords(p.cell).expect("on the map");
        let want = format!("at {cx:.1} {cy:.1} heading {} cell {}", heading, p.cell.0);
        assert_eq!(client.chat.last(), Some(&want), "{:?}", client.chat);
    }
}

/// The client's turn in place takes time, and its run lock ends a turn where it is. So a move to
/// a place far off the way the player faces (here 108 degrees) turns once, holding the run lock
/// back until the client faces the place, then runs straight there: no stop-and-go of turns and
/// run locks on the way.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_move_far_off_the_players_heading_turns_once_then_runs_without_stopping() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_for(&table);
    let (mut client, mut t) = in_town(&table, &hooks);
    client.gradual_turns = true;
    let (x, y) = (110.0_f32, 10.0_f32);
    assert!(on_line_typed(
        &hooks,
        &format!("/goto {} {x} {y} 94", cell_at(x, y))
    ));
    let start = t;
    let mut arrived = None;
    for _ in 0..400 {
        t += 0.05;
        client.time = t;
        if let Some(b) = client.body.as_mut() {
            let mut h = heading_of(b.frame.rotation);
            // The client turns ninety degrees a second toward the heading asked for.
            if let Some(target) = client.turn_target {
                let d = (target - h + 540.0).rem_euclid(360.0) - 180.0;
                if d.abs() <= 4.5 {
                    h = target;
                    client.turn_target = None;
                } else {
                    h += 4.5 * d.signum();
                }
            }
            let o = b.frame.origin;
            let (nx, ny) = if client.autorun {
                let r = h.to_radians();
                (
                    o.x + 0.2 * dereth_client_sdk::num::math::sinf(r),
                    o.y + 0.2 * dereth_client_sdk::num::math::cosf(r),
                )
            } else {
                (o.x, o.y)
            };
            *b = Position::new(
                CellId(cell_at(nx, ny)),
                Frame::new(Vec3::new(nx, ny, o.z), Quat::from_heading(h)),
            );
        }
        on_frame(&hooks, &mut client, t);
        if client.chat.iter().any(|l| l.contains("nav.move_to")) {
            arrived = Some(t - start);
            break;
        }
    }
    // A few frames more, for the run lock's letting go after the move's end.
    for _ in 0..5 {
        t += 0.05;
        on_frame(&hooks, &mut client, t);
    }
    assert!(
        client
            .chat
            .iter()
            .any(|l| l.starts_with("done nav.move_to")),
        "{:?}",
        client.chat
    );
    assert_eq!(client.turns.len(), 1, "one turn: {:?}", client.turns);
    assert_eq!(client.run_locks, [true, false], "run, then stop at the end");
    // About 1.2 s to turn and 7.8 s to run 31 m at 4 m/s.
    let took = arrived.expect("the move ended");
    assert!(took < 10.0, "took {took} s");
}

/// A leap takes its way from the movement controls held as the character leaves the ground, which
/// the client does at its next update of the world, after the jump is asked: the host holds a
/// leap's controls until the client has the body off the ground (risen), and only then lets them
/// go, so the leap goes the way they point.
/// Behaviour: plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender
#[test]
fn a_leaps_controls_are_held_until_the_character_is_off_the_ground() {
    use crate::common::motions::{FORWARD, LEFT};
    let table = Table::built_in().expect("the table");
    let hooks = hooks_for(&table);
    let (mut client, mut t) = in_town(&table, &hooks);
    assert!(on_line_typed(&hooks, "/leapleft 300"));
    // Frames until the leap is asked for.
    for _ in 0..40 {
        t += 0.05;
        client.time = t;
        on_frame(&hooks, &mut client, t);
        if client.jumps.contains(&"leap") {
            break;
        }
    }
    assert_eq!(client.jumps, ["charge", "leap"], "{:?}", client.chat);
    // Not yet off the ground: forward and the side step stay held, whatever the plugin's leap has
    // let go of.
    for _ in 0..3 {
        t += 0.05;
        client.time = t;
        on_frame(&hooks, &mut client, t);
    }
    assert!(
        client.held.contains(&FORWARD) && client.held.contains(&LEFT),
        "{:?}",
        client.held
    );
    // Off the ground: both let go at the next frame.
    let _ = take_log(&hooks);
    if let Some(b) = client.body.as_mut() {
        b.frame.origin.z += 0.5;
    }
    t += 0.05;
    client.time = t;
    on_frame(&hooks, &mut client, t);
    assert!(client.held.is_empty(), "{:?}", client.held);
    // The flight is in the host's log, a line a move, until it is down where it left from.
    if let Some(b) = client.body.as_mut() {
        b.frame.origin.z -= 0.5;
        b.frame.origin.y += 1.0;
    }
    t += 0.05;
    client.time = t;
    on_frame(&hooks, &mut client, t);
    let log = take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l.starts_with("in the air at ") && l.contains(" velocity ")),
        "{log:?}"
    );
    assert!(log.iter().any(|l| l.starts_with("landed at ")), "{log:?}");
}

/// Frames a twentieth of a second apart from `t` for `seconds`, the client moving the body as it
/// does between them; answers the time of the last.
fn walked(hooks: &Mutex<Option<Hooks>>, client: &mut Fake<'_>, mut t: f64, seconds: f64) -> f64 {
    let end = t + seconds;
    while t < end {
        t += 0.05;
        client.time = t;
        client.walk(0.05);
        on_frame(hooks, client, t);
    }
    t
}

/// The player's stop key, as their key reaches the client's handler of the movement keys while a
/// plugin runs the character somewhere: the plugin's move ends as interrupted, and the run lock is
/// the player's (their key ended it; the host does not let go of it for them).
/// Behaviour: plugins.nav.the-players-own-movement-ends-a-plugins-movement-and-comes-first
#[test]
fn the_players_own_movement_key_ends_a_plugins_move_and_leaves_the_run_lock_to_them() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_for(&table);
    let (mut client, t) = in_town(&table, &hooks);
    // Thirty metres east.
    assert!(on_line_typed(
        &hooks,
        &format!("/goto {} 100 30 94", cell_at(100.0, 30.0))
    ));
    let mut t = t;
    while !client.autorun {
        t = walked(&hooks, &mut client, t, 0.05);
        assert!(t < 30.0, "the run lock never came on: {:?}", client.chat);
    }
    let t = walked(&hooks, &mut client, t, 0.5);
    assert!(client.chat.iter().all(|l| !l.contains("nav.move_to")));
    client.press_movement_key(keys::STOP, true);
    walked(&hooks, &mut client, t, 1.0);
    assert!(
        client
            .chat
            .contains(&"failed nav.move_to interrupted".to_owned()),
        "{:?}",
        client.chat
    );
    // The host set the run lock on and never let go of it: the player's key ended it.
    assert_eq!(client.run_locks, [true]);
    assert!(!client.autorun);
    assert_eq!(client.keys, [(keys::STOP, true)]);
}

/// The host's own movements are never the player's: were the client to route the host's own
/// movement calls through its handler of the movement keys (the retail client calls the movement
/// beneath that handler, so it never does), each would reach the handler as the host's, and a
/// plugin's held key, walk, run lock and jump end as asked, none of them interrupted.
/// Behaviour: plugins.nav.the-players-own-movement-ends-a-plugins-movement-and-comes-first
#[test]
fn the_hosts_own_movements_through_the_movement_keys_are_never_the_players() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_for(&table);
    let (mut client, t) = in_town(&table, &hooks);
    client.moves_through_keys = true;
    assert!(on_line_typed(&hooks, "/motion forward 500 walk"));
    let t = walked(&hooks, &mut client, t, 1.5);
    assert!(on_line_typed(&hooks, "/runlock on"));
    let t = walked(&hooks, &mut client, t, 0.5);
    assert!(on_line_typed(&hooks, "/runlock off"));
    let t = walked(&hooks, &mut client, t, 0.5);
    assert!(on_line_typed(&hooks, "/leap 300"));
    walked(&hooks, &mut client, t, 2.0);
    for done in ["nav.motion", "nav.autorun", "nav.jump"] {
        assert!(
            client.chat.iter().any(|l| l == &format!("done {done}")),
            "{done}: {:?}",
            client.chat
        );
    }
    assert!(
        client.chat.iter().all(|l| !l.contains("interrupted")),
        "{:?}",
        client.chat
    );
    // The forward key and the walk key pressed and let go, the run lock on and off, the jump
    // charged and let go: each reached the handler.
    assert_eq!(client.through_keys, 8);
    assert!(client.keys.is_empty());
}

/// The player's own movement while a plugin's jump charges puts the jump down through the
/// client's own path, with no leap: the character stays on the ground where it was.
/// Behaviour: plugins.nav.a-jump-faces-its-heading-charges-for-the-time-asked-and-leaps-the-way-held
#[test]
fn the_players_own_movement_puts_a_charging_jump_down_without_a_leap() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_for(&table);
    let (mut client, t) = in_town(&table, &hooks);
    assert!(on_line_typed(&hooks, "/leap 1000"));
    let t = walked(&hooks, &mut client, t, 0.3);
    assert_eq!(client.jumps, ["charge"]);
    let _ = take_log(&hooks);
    client.press_movement_key(keys::STOP, true);
    walked(&hooks, &mut client, t, 2.0);
    assert_eq!(client.jumps, ["charge", "put down"], "{:?}", client.chat);
    assert!(
        client
            .chat
            .contains(&"failed nav.jump interrupted".to_owned()),
        "{:?}",
        client.chat
    );
    assert!(client.charged.is_none() && client.leap.is_none() && client.flight.is_none());
    let body = client.body.expect("the body");
    assert_eq!(body.frame.origin, place(80.0, 20.0, 0.0).frame.origin);
    // The host's log says it put the jump down.
    let log = take_log(&hooks);
    assert!(
        log.iter().any(|l| l.starts_with("jump put down at ")),
        "{log:?}"
    );
}

/// A plugin's jump faces its heading, then charges: the client's turn in place takes time, and
/// the jump's presses (the charge, the walk key, forward) would end it where it is, a few degrees
/// short of the heading the plugin's face settles within. So the rest of the turn is set at once
/// before them, and the character leaps facing the heading asked for.
/// Behaviour: plugins.nav.a-jump-faces-its-heading-charges-for-the-time-asked-and-leaps-the-way-held
#[test]
fn a_jump_after_a_turn_in_place_leaps_facing_the_heading_asked_for() {
    let table = Table::built_in().expect("the table");
    let hooks = hooks_for(&table);
    let (mut client, t) = in_town(&table, &hooks);
    client.gradual_turns = true;
    let _ = take_log(&hooks);
    assert!(on_line_typed(&hooks, "/hop 90"));
    walked(&hooks, &mut client, t, 3.0);
    assert!(
        client.chat.contains(&"done nav.jump".to_owned()),
        "{:?}",
        client.chat
    );
    assert_eq!(client.turns, [90.0]);
    assert_eq!(client.jumps, ["charge", "leap"]);
    // The turn all but done when the charge came: its rest set at once, just before.
    assert_eq!(client.headings, [90.0]);
    let heading = heading_of(client.body.expect("the body").frame.rotation);
    assert!((heading - 90.0).abs() < 0.01, "{heading}");
    let log = take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l.starts_with("turn to 90.0 finished at once, ")),
        "{log:?}"
    );
}

/// A journey's steps are carried out as Dereth's own client carries them out: its movement keys
/// pressed and let go (a turn letting both turn keys go before holding the one it wants, a jump
/// charged and let go at once), its heading set at once while it walks, its uses, casts, stance,
/// wielding and gifts as a plugin's own actions, its recall commands said in the chat; and what
/// it would ask the player is not carried out at all.
/// Behaviour: plugins.retail.a-plugins-plans-routes-and-journeys-are-carried-out-in-the-retail-client
#[test]
fn a_journeys_steps_are_carried_out_as_the_clients_own_keys_and_actions() {
    use dereth_client_sdk::contract::view::InventoryIntent;
    use dereth_client_sdk::contract::UiRequest;
    use dereth_client_sdk::primitives::ObjectId;
    use dereth_client_sdk::runtime::frame_hook::{NavKey, NavRequest};
    use dereth_client_sdk::runtime::travel::TravelCommand as C;
    use dereth_plugin_host_retail::actions::{travel_out, TravelOut as O};
    let hold = |k, on| NavRequest::Hold(k, on);
    let (item, door) = (ObjectId(0x8000_0001), ObjectId(0x7000_0001));
    let cases = [
        (
            C::Forward(true),
            Some(O::Nav(vec![hold(NavKey::Forward, true)])),
        ),
        (
            C::Forward(false),
            Some(O::Nav(vec![hold(NavKey::Forward, false)])),
        ),
        (C::Walk(true), Some(O::Nav(vec![hold(NavKey::Walk, true)]))),
        (
            C::Jump,
            Some(O::Nav(vec![
                hold(NavKey::Jump, true),
                hold(NavKey::Jump, false),
            ])),
        ),
        (
            C::Turn(Some(true)),
            Some(O::Nav(vec![
                hold(NavKey::TurnLeft, false),
                hold(NavKey::TurnRight, false),
                hold(NavKey::TurnRight, true),
            ])),
        ),
        (
            C::Turn(Some(false)),
            Some(O::Nav(vec![
                hold(NavKey::TurnLeft, false),
                hold(NavKey::TurnRight, false),
                hold(NavKey::TurnLeft, true),
            ])),
        ),
        (
            C::Turn(None),
            Some(O::Nav(vec![
                hold(NavKey::TurnLeft, false),
                hold(NavKey::TurnRight, false),
            ])),
        ),
        (C::Face(90.0), Some(O::Nav(vec![NavRequest::Heading(90.0)]))),
        (C::Use(door), Some(O::Ui(UiRequest::Use(door)))),
        (
            C::Wield(item),
            Some(O::Ui(UiRequest::Inventory(InventoryIntent::Wield { item }))),
        ),
        (C::ToggleCombat, Some(O::Ui(UiRequest::ToggleCombatMode))),
        (
            C::Cast(1635),
            Some(O::Ui(UiRequest::CastSpell { spell_id: 1635 })),
        ),
        (
            C::Chat("@lifestone".to_owned()),
            Some(O::Say("@lifestone".to_owned())),
        ),
        (
            C::Give { item, target: door },
            Some(O::Ui(UiRequest::Inventory(InventoryIntent::Give {
                item,
                target: door,
                amount: 1,
            }))),
        ),
        (C::Ask("Leave the Training Academy?".to_owned()), None),
    ];
    for (c, out) in cases {
        assert_eq!(travel_out(c.clone()), out, "{c:?}");
    }
}
