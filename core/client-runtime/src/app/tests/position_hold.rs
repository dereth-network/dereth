//! The server's word on where the player stands holds his body near it: a position of his own
//! that is not a teleport constrains the body to it, as each frame's object step takes it.
//! Fixture: the retail dats' Holtburg (landblock 0xA9B4), a body built with no device, frames
//! stepped by a fixed clock.

use dereth_client_net::client_session::SessionEvent;
use dereth_primitives::Vec3;
use dereth_protocol::movement::{MovementPositionEvent, PositionPack};
use dereth_protocol::types::Origin;
use dereth_protocol::Opcode;

use dereth_primitives::ObjectId;

use super::teleport_arrival::{create_at, logged_in, object_step, HOME, PLAYER};

/// `Movement_PositionEvent 0xF748` about the player at `origin` in Holtburg, position stamp
/// `stamp`, no teleport, on the ground when `grounded`.
fn position_at(origin: Vec3, stamp: u16, grounded: bool) -> SessionEvent {
    position_of(PLAYER, origin, stamp, grounded)
}

/// `Movement_PositionEvent 0xF748` about `id` at `origin` in Holtburg, position stamp `stamp`,
/// no teleport, on the ground when `grounded`.
fn position_of(id: ObjectId, origin: Vec3, stamp: u16, grounded: bool) -> SessionEvent {
    let m = MovementPositionEvent {
        id,
        position: PositionPack {
            flags: if grounded {
                dereth_protocol::movement::position_flags::IS_GROUNDED
            } else {
                0
            },
            origin: Origin {
                objcell_id: HOME,
                origin: dereth_protocol::types::Vec3 {
                    x: origin.x,
                    y: origin.y,
                    z: origin.z,
                },
            },
            orientation: dereth_protocol::types::Quat::default(),
            velocity: None,
            placement_id: None,
            instance_timestamp: 1,
            position_timestamp: stamp,
            teleport_timestamp: 0,
            force_position_timestamp: 0,
        },
    };
    let body = dereth_protocol::write_blob(&m).expect("the position event encodes");
    SessionEvent::WorldObject {
        opcode: Opcode::MOVEMENT_POSITION_EVENT,
        body: body[4..].to_vec(),
    }
}

/// Behaviour: physics.constraint.a-body-held-by-the-servers-position-stops-after-fifty-meters
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_position_of_the_players_own_holds_his_body_near_it() {
    let (mut app, mut shell) = logged_in();
    // A metre and a bit from where the body stands.
    let here = app
        .world
        .as_ref()
        .and_then(|w| w.character.as_ref())
        .expect("the body")
        .position()
        .frame
        .origin;
    let at = Vec3::new(here.x + 1.0, here.y + 0.5, here.z);
    object_step(&mut app, &mut shell, &position_at(at, 40, true));
    let c = app
        .world
        .as_ref()
        .and_then(|w| w.character.as_ref())
        .expect("the body");
    let hold = c
        .world
        .get(c.handle)
        .and_then(|o| o.constraint.clone())
        .expect("the body is held");
    assert!(hold.is_constrained);
    let held_at = hold.constraint_pos.expect("held at a position");
    assert_eq!(
        (held_at.frame.origin.x, held_at.frame.origin.y),
        (at.x, at.y)
    );
    assert_eq!(
        (hold.constraint_distance_start, hold.constraint_distance_max),
        (10.0, 50.0),
        "outdoors"
    );
    assert!(
        (hold.constraint_pos_offset - 1.25_f32.sqrt()).abs() < 1e-3,
        "it starts at its distance from the position: {}",
        hold.constraint_pos_offset
    );
    assert!(!c.world.is_fully_constrained(c.handle));
}

/// Behaviour: physics.constraint.a-body-held-by-the-servers-position-stops-after-fifty-meters
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_remote_body_the_server_moves_is_held_where_it_then_stands() {
    let (mut app, mut shell) = logged_in();
    let here = app
        .world
        .as_ref()
        .and_then(|w| w.character.as_ref())
        .expect("the body")
        .position()
        .frame
        .origin;
    let other = ObjectId(0x5000_0F31);
    let start = Vec3::new(here.x + 3.0, here.y, here.z);
    object_step(
        &mut app,
        &mut shell,
        &create_at(other, 0x0200_0001, 0x0000_0408, HOME, start),
    );
    for _ in 0..10 {
        assert!(app.frame(&mut shell));
    }
    let held = |app: &super::App<super::NullShell>| {
        let c = app
            .world
            .as_ref()
            .and_then(|w| w.character.as_ref())
            .expect("the body");
        let h = c.world.by_object_id(other).expect("the other body");
        (
            c.world.get(h).and_then(|o| o.constraint.clone()),
            c.world.get(h).map(|o| o.position),
        )
    };
    assert!(held(&app).0.is_none(), "a create is not a hold");
    object_step(
        &mut app,
        &mut shell,
        &position_of(other, Vec3::new(here.x + 4.0, here.y, here.z), 2, true),
    );
    assert!(app.frame(&mut shell));
    let (hold, _) = held(&app);
    let hold = hold.expect("moved by the server, it is held");
    assert!(hold.is_constrained);
    assert_eq!(
        (hold.constraint_distance_start, hold.constraint_distance_max),
        (10.0, 50.0)
    );
    assert!(
        hold.constraint_pos_offset < 1.0,
        "held where it stood: {}",
        hold.constraint_pos_offset
    );
}
