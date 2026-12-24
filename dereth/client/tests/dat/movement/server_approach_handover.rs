//! A server approach (`Movement_SetObjectMovement 0xF74C` move-to) handed over to the player:
//! the approach runs through real `App` frames, a fresh movement key takes control back from the
//! server and cancels the old move-to in the same frame, and releasing the key leaves the body
//! stopped. An accepted interpreted replacement also ends the approach before installing its own
//! motion. Fixture: real terrain and animation from the retail dats, with the player's identity
//! and assets from early-inventory-and-casting's recorded create, placed on the test terrain;
//! the movement messages and input events are constructed. No socket, window or file writes.

use crate::common::sim_app::{app_with_recorded_body as setup, frames, position};

use dereth_animation::MotionCommand;
use dereth_client::app::App;

use dereth_client_net::client_session::SessionEvent;
use dereth_primitives::{LocalTime, Position};
use dereth_protocol::movement::{
    MoveToArm, MovementBody, MovementBuffer, MovementParameters, MovementSetObjectMovement,
};

use dereth_protocol::Opcode;

fn approach(app: &mut App, metres: f32) -> Position {
    let start = position(app);
    let mut goal = start;
    goal.frame.origin.x += metres;
    let player = app.objects().player().unwrap();
    let presence = app.objects().presence(player).unwrap();
    let params = dereth_animation::motion::MovementParameters::default();
    let arm = MoveToArm::MoveToPosition {
        origin: dereth_protocol::types::Origin {
            objcell_id: goal.cell.0,
            origin: dereth_protocol::types::Vec3 {
                x: goal.frame.origin.x,
                y: goal.frame.origin.y,
                z: goal.frame.origin.z,
            },
        },
        params: MovementParameters::MoveTo {
            bitfield: params.flags,
            distance_to_object: 0.6,
            min_distance: params.min_distance,
            fail_distance: params.fail_distance,
            speed: params.speed,
            walk_run_threshold: params.walk_run_threshold,
            desired_heading: params.desired_heading,
        },
        run_rate: 1.0,
    };
    let message = MovementSetObjectMovement {
        id: player,
        instance_sequence: presence.instance,
        movement: MovementSetObjectMovement::encode_movement(&MovementBuffer {
            movement_timestamp: presence.movement_ts.wrapping_add(1),
            server_control_timestamp: presence.server_control_ts.wrapping_add(1),
            autonomous: false,
            body: MovementBody {
                current_style: 61, // NonCombat in the retail command_ids table.
                movement_type: dereth_protocol::movement::movement_type::MOVE_TO_POSITION,
                unhandled: MovementBody::encode_move_to(&arm),
                ..Default::default()
            },
        })
        .expect("source-derived movement"),
    };
    let accepted = app.objects().stats.movement_updates;
    app.probe_mut().objects_mut().apply_event(
        &SessionEvent::WorldObject {
            opcode: Opcode::MOVEMENT_SET_OBJECT_MOVEMENT,
            body: dereth_protocol::write_body(&message).unwrap(),
        },
        LocalTime(3.0),
    );
    assert_eq!(app.objects().stats.movement_updates, accepted + 1);
    frames(app, 1);
    assert!(app.probe().movement_commands().lists.controlled_by_server);
    assert!(app
        .world_state()
        .unwrap()
        .character
        .as_ref()
        .unwrap()
        .is_moving_to());
    goal
}

fn forward(app: &mut App, start: bool) {
    key(
        app,
        dereth_client_runtime::actions::movement::action::MOVE_FORWARD,
        start,
    );
}

fn key(app: &mut App, action: dereth_input::ActionId, start: bool) {
    app.input_manager_mut()
        .unwrap()
        .inject_action(dereth_input::InputEvent {
            action,
            input_map: dereth_input::InputMapId(4),
            toggle: dereth_input::ToggleType::Hold,
            extent: 1.0,
            start,
            repeat_delta: 0,
            repeat_total: 0,
            from_key_down: start,
        });
    frames(app, 1);
}

fn manual_move_and_stop(app: &mut App) {
    let stopped = position(app);
    let retakes = app
        .probe()
        .movement_commands()
        .control_retakes_from_commands;
    forward(app, true);
    assert!(!app.probe().movement_commands().lists.controlled_by_server);
    assert_eq!(
        app.probe()
            .movement_commands()
            .control_retakes_from_commands,
        retakes + 1
    );
    assert!(
        !app.world_state()
            .unwrap()
            .character
            .as_ref()
            .unwrap()
            .is_moving_to(),
        "the same input frame must cancel the old approach, not merely release its ownership"
    );
    frames(app, 90);
    assert!(
        dereth_animation::motion::moveto::distance(&stopped, &position(app)) > 1.0,
        "fresh input must move the SAME local collision body"
    );
    forward(app, false);
    frames(app, 60);
    let stopped = position(app);
    let c = app.world_state().unwrap().character.as_ref().unwrap();
    assert!(!c.is_moving_to());
    assert_eq!(
        c.driver().movement.interp.raw_state.forward_command,
        MotionCommand::READY
    );
    frames(app, 60);
    assert!(
        dereth_animation::motion::moveto::distance(&stopped, &position(app)) < 0.05,
        "release must remain stopped, not resume the server approach"
    );
}

/// Behaviour: movement.approach.once-it-is-over-the-player-can-walk-the-body-himself-again
#[test]
fn app_approach_arrives_then_fresh_input_moves_and_releases_the_same_body() {
    let mut app = setup();
    let start = position(&app);
    let goal = approach(&mut app, 3.0);
    frames(&mut app, 360);
    let c = app.world_state().unwrap().character.as_ref().unwrap();
    assert!(!c.is_moving_to() && !c.driver().movement.motions_pending());
    assert_eq!(c.stats.move_tos_failed, 0, "arrival is not cancellation");
    assert!(dereth_animation::motion::moveto::distance(&start, &c.position()) > 1.0);
    let clearance = dereth_animation::motion::moveto::cylinder_distance(
        c.radius(),
        c.height(),
        &c.position(),
        0.0,
        0.0,
        &goal,
    );
    assert!(
        clearance <= 0.6,
        "arrival must reach requested clearance: {clearance}"
    );
    assert!(
        app.probe().movement_commands().lists.controlled_by_server,
        "retail deliberately retains ownership until a real held/fresh command exists"
    );
    manual_move_and_stop(&mut app);
    app.shutdown();
}

/// Behaviour: movement.approach.a-key-press-ends-an-approach-on-the-spot
#[test]
fn app_fresh_input_interrupts_an_unfinished_server_approach_and_stays_stopped_on_release() {
    let mut app = setup();
    approach(&mut app, 30.0);
    frames(&mut app, 15);
    assert!(app
        .world_state()
        .unwrap()
        .character
        .as_ref()
        .unwrap()
        .is_moving_to());
    manual_move_and_stop(&mut app);
    let c = app.world_state().unwrap().character.as_ref().unwrap();
    assert_eq!(
        c.stats.last_move_to_error, 0x36,
        "explicit command cancellation"
    );
    app.shutdown();
}

/// The server's own motion for the player, as it sends one for a change of stance: it takes
/// control, and puts `command` in place of whatever the body was doing.
fn server_motion(app: &mut App, command: MotionCommand) {
    let player = app.objects().player().unwrap();
    let p = app.objects().presence(player).unwrap();
    let style = MotionCommand::NON_COMBAT.to_index().unwrap();
    let message = MovementSetObjectMovement {
        id: player,
        instance_sequence: p.instance,
        movement: MovementSetObjectMovement::encode_movement(&MovementBuffer {
            movement_timestamp: p.movement_ts.wrapping_add(1),
            server_control_timestamp: p.server_control_ts.wrapping_add(1),
            autonomous: false,
            body: MovementBody {
                current_style: style,
                interpreted: Some(dereth_protocol::movement::InterpretedMotionState {
                    current_style: Some(style),
                    forward_command: Some(command.to_index().unwrap()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        })
        .unwrap(),
    };
    app.probe_mut().objects_mut().apply_event(
        &SessionEvent::WorldObject {
            opcode: Opcode::MOVEMENT_SET_OBJECT_MOVEMENT,
            body: dereth_protocol::write_body(&message).unwrap(),
        },
        LocalTime(4.0),
    );
    frames(app, 1);
}

/// Behaviour: movement.server-control.a-press-during-the-servers-hold-is-sent-and-a-release-is-not
/// Letting a key go stops nothing while the server has the movement, so nothing may go on for it:
/// with every key up and the server's motion over, the body stands still, however the server's
/// hold began and ended.
#[test]
fn a_body_with_every_key_let_go_comes_to_rest_however_the_servers_hold_ended() {
    use dereth_client_runtime::actions::movement::action;

    const CASES: [&str; 7] = [
        "let go on the frame of the server's stop",
        "let go a little after the server's stop",
        "let go on the way, and the walk cut short",
        "the walk cut short, and then let go",
        "let go on the way, and the walk done",
        "let go, pressed again and let go on the way",
        "held with another key, which is let go last",
    ];
    for held in [
        action::MOVE_FORWARD,
        action::TURN_LEFT,
        action::STRAFE_RIGHT,
    ] {
        for (case, name) in CASES.iter().enumerate() {
            let mut app = setup();
            key(&mut app, held, true);
            let other = if held == action::MOVE_FORWARD {
                action::STRAFE_RIGHT
            } else {
                action::MOVE_FORWARD
            };
            frames(&mut app, 30);
            match case {
                0 => {
                    server_motion(&mut app, MotionCommand::READY);
                    key(&mut app, held, false);
                }
                1 => {
                    server_motion(&mut app, MotionCommand::READY);
                    frames(&mut app, 4);
                    key(&mut app, held, false);
                }
                2 => {
                    approach(&mut app, 12.0);
                    frames(&mut app, 20);
                    key(&mut app, held, false);
                    frames(&mut app, 10);
                    server_motion(&mut app, MotionCommand::READY);
                }
                3 => {
                    approach(&mut app, 12.0);
                    frames(&mut app, 20);
                    server_motion(&mut app, MotionCommand::READY);
                    key(&mut app, held, false);
                }
                4 => {
                    approach(&mut app, 6.0);
                    frames(&mut app, 20);
                    key(&mut app, held, false);
                    frames(&mut app, 420);
                }
                5 => {
                    approach(&mut app, 12.0);
                    frames(&mut app, 20);
                    key(&mut app, held, false);
                    key(&mut app, held, true);
                    frames(&mut app, 20);
                    key(&mut app, held, false);
                }
                _ => {
                    key(&mut app, other, true);
                    frames(&mut app, 10);
                    server_motion(&mut app, MotionCommand::READY);
                    key(&mut app, held, false);
                    frames(&mut app, 60);
                    key(&mut app, other, false);
                }
            }
            frames(&mut app, 120);
            let at = position(&app);
            frames(&mut app, 90);
            let later = position(&app);
            let what = format!("{held:?}, {name}");
            assert!(
                dereth_animation::motion::moveto::distance(&at, &later) < 0.01,
                "{what}: the body still goes"
            );
            assert_eq!(
                at.frame.rotation, later.frame.rotation,
                "{what}: the body still turns"
            );
            app.shutdown();
        }
    }
}

/// Behaviour: movement.server-control.a-press-during-the-servers-hold-is-sent-and-a-release-is-not
/// A player who runs up to something and uses it is still holding the keys when the server
/// starts walking them there. Letting go of any of them, the run key among them, leaves the
/// walk going to its end.
#[test]
fn letting_go_of_the_held_keys_leaves_a_server_approach_running() {
    use dereth_client_runtime::actions::movement::action;

    for held in [
        action::MOVE_FORWARD,
        action::TURN_LEFT,
        action::STRAFE_RIGHT,
        action::TOGGLE_RUN_WALK,
    ] {
        let mut app = setup();
        key(&mut app, held, true);
        frames(&mut app, 30);
        let start = position(&app);
        let goal = approach(&mut app, 12.0);
        frames(&mut app, 45);
        key(&mut app, held, false);
        assert!(
            app.probe().movement_commands().lists.controlled_by_server,
            "letting a key go takes nothing back from the server"
        );
        frames(&mut app, 600);
        let c = app.world_state().unwrap().character.as_ref().unwrap();
        assert_eq!(
            c.stats.move_tos_failed, 0,
            "{held:?}: the walk was cancelled, error {:#X}",
            c.stats.last_move_to_error
        );
        assert!(!c.is_moving_to(), "{held:?}: the walk is over");
        let left = dereth_animation::motion::moveto::cylinder_distance(
            c.radius(),
            c.height(),
            &c.position(),
            0.0,
            0.0,
            &goal,
        );
        assert!(
            left <= 0.6,
            "{held:?}: stopped {left} m short, having gone {} m",
            dereth_animation::motion::moveto::distance(&start, &c.position())
        );
        app.shutdown();
    }
}

/// Behaviour: movement.server-control.a-press-during-the-servers-hold-is-sent-and-a-release-is-not
/// The same for a mouse button under the orbit camera, which turns the camera and never the body:
/// with mouse turning on, looking round on the way and letting the button go leaves the walk
/// going to its end.
#[test]
fn letting_go_of_a_mouse_button_under_the_orbit_camera_leaves_a_server_approach_running() {
    let mut app = setup();
    app.orbit = Some(dereth_client_runtime::orbit::OrbitSettings::default());
    app.probe_mut()
        .world_state_mut()
        .unwrap()
        .character
        .as_mut()
        .unwrap()
        .camera
        .prefs
        .use_mouse_turning = true;
    frames(&mut app, 2);
    let goal = approach(&mut app, 12.0);
    frames(&mut app, 20);
    app.mouse_look_button(true);
    app.cursor_moved(100.0, 100.0);
    frames(&mut app, 1);
    app.cursor_moved(160.0, 100.0);
    frames(&mut app, 20);
    app.mouse_look_button(false);
    frames(&mut app, 600);
    let c = app.world_state().unwrap().character.as_ref().unwrap();
    assert_eq!(
        c.stats.move_tos_failed, 0,
        "the walk was cancelled, error {:#X}",
        c.stats.last_move_to_error
    );
    let left = dereth_animation::motion::moveto::cylinder_distance(
        c.radius(),
        c.height(),
        &c.position(),
        0.0,
        0.0,
        &goal,
    );
    assert!(left <= 0.6, "stopped {left} m short");
    app.shutdown();
}

/// Behaviour: movement.approach.a-replacement-ends-the-old-approach-before-the-new-one-is-installed
/// A constructed, accepted `0xF74C` interpreted-motion update (movement type 0) travels the
/// App's own path: object stream, then scene, then the local body's driver. READY and a moving
/// replacement both end the old approach before installing their state; a stale timestamp or
/// an autonomous echo of the player's own movement is refused and leaves the approach running.
#[test]
fn app_accepted_interpreted_replacement_cancels_before_installing_the_new_motion() {
    let mut app = setup();
    for command in [MotionCommand::READY, MotionCommand::WALK_FORWARD] {
        approach(&mut app, 30.0);
        frames(&mut app, 15);
        let player = app.objects().player().unwrap();
        let p = app.objects().presence(player).unwrap();
        let instance = p.instance;
        let movement_stamp = p.movement_ts;
        let server_stamp = p.server_control_ts;
        let failures = app
            .world_state()
            .unwrap()
            .character
            .as_ref()
            .unwrap()
            .stats
            .move_tos_failed;
        for control in 0..4 {
            let message = MovementSetObjectMovement {
                id: player,
                instance_sequence: instance,
                movement: MovementSetObjectMovement::encode_movement(&MovementBuffer {
                    movement_timestamp: if control == 0 {
                        movement_stamp.wrapping_sub(1)
                    } else {
                        movement_stamp.wrapping_add(control)
                    },
                    server_control_timestamp: if control == 0 {
                        server_stamp
                    } else {
                        server_stamp.wrapping_add(control)
                    },
                    autonomous: control == 1,
                    body: MovementBody {
                        current_style: MotionCommand::NON_COMBAT.to_index().unwrap(),
                        interpreted: Some(dereth_protocol::movement::InterpretedMotionState {
                            current_style: Some(MotionCommand::NON_COMBAT.to_index().unwrap()),
                            forward_command: Some(command.to_index().unwrap()),
                            forward_speed: Some(0.7),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                })
                .unwrap(),
            };
            let accepted = app.objects().stats.movement_updates;
            app.probe_mut().objects_mut().apply_event(
                &SessionEvent::WorldObject {
                    opcode: Opcode::MOVEMENT_SET_OBJECT_MOVEMENT,
                    body: dereth_protocol::write_body(&message).unwrap(),
                },
                LocalTime(4.0),
            );
            assert_eq!(
                app.objects().stats.movement_updates,
                accepted + u64::from(control >= 2)
            );
            frames(&mut app, 1);
            let c = app.world_state().unwrap().character.as_ref().unwrap();
            if control < 2 {
                assert!(
                    c.is_moving_to(),
                    "stale/autonomous controls preserve the approach"
                );
                assert_eq!(c.stats.move_tos_failed, failures);
            } else {
                assert!(
                    !c.is_moving_to(),
                    "accepted case 0 must cancel before replacement"
                );
                assert_eq!(
                    c.stats.move_tos_failed,
                    failures + 1,
                    "repeat replacement is idempotent"
                );
                assert_eq!(c.stats.last_move_to_error, 0x36);
                assert_eq!(
                    c.driver().movement.interp.interpreted_state.forward_command,
                    command
                );
                assert_eq!(
                    c.driver().movement.interp.interpreted_state.forward_speed,
                    0.7
                );
            }
        }
        if command == MotionCommand::READY {
            frames(&mut app, 60);
            let stopped = position(&app);
            frames(&mut app, 60);
            assert!(dereth_animation::motion::moveto::distance(&stopped, &position(&app)) < 0.05);
        } else {
            let start = position(&app);
            frames(&mut app, 90);
            assert!(
                dereth_animation::motion::moveto::distance(&start, &position(&app)) > 0.5,
                "cancellation must not stop the newly installed real animation/physics motion"
            );
        }
        manual_move_and_stop(&mut app);
    }
    app.shutdown();
}
