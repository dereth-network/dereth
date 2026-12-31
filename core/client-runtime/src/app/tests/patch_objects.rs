//! The objects round the player across a data patch that ends while they are in the world: the
//! world is built again from the patched files, and every object the client knows stands in it, a
//! door the server opened still open.
//! Fixture: the retail dats' Holtburg, a door and a human; a body built with no device.

use dereth_animation::MotionCommand;
use dereth_client_net::client_session::SessionEvent;
use dereth_primitives::{ObjectId, Vec3};
use dereth_protocol::movement::{
    movement_type, InterpretedMotionState, MovementBody, MovementBuffer, MovementSetObjectMovement,
};
use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
use dereth_protocol::types::physicsdesc::flags;
use dereth_protocol::types::{Frame, PositionWire};
use dereth_protocol::Message;

use super::teleport_arrival::{logged_in, object_step, HOME, PLAYER};
use super::*;

const DOOR: ObjectId = ObjectId(0x7000_0001);
const NEIGHBOR: ObjectId = ObjectId(0x5000_0002);
/// What the neighbor holds in the right hand.
const HELD: ObjectId = ObjectId(0x8000_0002);

fn event<M: Message>(message: &M) -> SessionEvent {
    SessionEvent::WorldObject {
        opcode: M::OPCODE,
        body: dereth_protocol::write_body(message).expect("the message encodes"),
    }
}

/// `id` as the server creates it at `east` in the player's cell, of `setup`, moving by `motions`.
fn create(id: ObjectId, setup: u32, motions: u32, east: f32) -> SessionEvent {
    let mut p = ObjectCreatePayload {
        id,
        ..ObjectCreatePayload::default()
    };
    p.physicsdesc.bitfield |= flags::SETUP | flags::MTABLE | flags::POSITION;
    p.physicsdesc.setup_id = Some(setup);
    p.physicsdesc.mtable_id = Some(motions);
    p.physicsdesc.state = 0x0000_0408;
    p.physicsdesc.position = Some(PositionWire {
        objcell_id: HOME,
        frame: Frame {
            origin: Vec3::new(east, 100.0, 66.0).into(),
            ..Frame::default()
        },
    });
    p.physicsdesc.timestamps.instance = 1;
    event(&ItemCreateObject(p))
}

/// The movement that puts `id` in `style`, doing `forward` (both by the wire's numbers).
fn movement(id: ObjectId, stamp: u16, style: u16, forward: u16) -> SessionEvent {
    let buffer = MovementBuffer {
        movement_timestamp: stamp,
        server_control_timestamp: 0,
        autonomous: false,
        body: MovementBody {
            movement_type: movement_type::INVALID,
            interpreted: Some(InterpretedMotionState {
                current_style: Some(style),
                forward_command: Some(forward),
                ..InterpretedMotionState::default()
            }),
            ..MovementBody::default()
        },
    };
    event(&MovementSetObjectMovement {
        id,
        instance_sequence: 1,
        movement: MovementSetObjectMovement::encode_movement(&buffer).expect("encodes"),
    })
}

/// The stance and forward motion object `id` is in; `None` when it does not stand in the world.
fn doing(app: &App<NullShell>, id: ObjectId) -> Option<(MotionCommand, MotionCommand)> {
    let ws = app.world.as_ref().expect("a world");
    let state = |d: &dereth_animation::driver::MotionDriver| {
        let s = &d.movement.interp.interpreted_state;
        (s.current_style, s.forward_command)
    };
    if id == PLAYER {
        return ws.character.as_ref().map(|c| state(&c.driver_mut()));
    }
    ws.objects.get(&id).map(|o| state(&o.sim.driver.borrow()))
}

/// Behaviour: net.dat-patch.known-objects-stand-in-the-world-built-again
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn every_known_object_stands_in_the_world_built_again_after_a_patch() {
    let (mut app, mut shell) = logged_in();
    let mut held = ObjectCreatePayload {
        id: HELD,
        ..ObjectCreatePayload::default()
    };
    held.physicsdesc.bitfield |= flags::SETUP | flags::PARENT;
    held.physicsdesc.setup_id = Some(0x0200_0001);
    held.physicsdesc.parent = Some((NEIGHBOR, 1));
    held.physicsdesc.timestamps.instance = 1;
    for e in [
        create(DOOR, 0x0200_024F, 0x0900_0016, 90.0),
        create(NEIGHBOR, 0x0200_0001, 0x0900_0001, 100.0),
        event(&ItemCreateObject(held)),
    ] {
        object_step(&mut app, &mut shell, &e);
    }
    assert!(app.frame(&mut shell));
    // The door opens, and the player and the neighbor take up a sword stance.
    for e in [
        movement(DOOR, 1, 0x003D, 0x000B),
        movement(NEIGHBOR, 1, 0x003E, 0x0003),
        movement(PLAYER, 1, 0x003E, 0x0003),
    ] {
        object_step(&mut app, &mut shell, &e);
    }
    for _ in 0..120 {
        assert!(app.frame(&mut shell));
    }
    let ids = [DOOR, NEIGHBOR, HELD, PLAYER];
    let before = ids.map(|id| doing(&app, id));
    assert!(before.iter().all(Option::is_some), "{before:?}");

    app.ddd_invalidation = Some(crate::ddd::DddSummary {
        applied: 1,
        changed: vec![crate::ddd::DatTarget::Portal],
        ..crate::ddd::DddSummary::default()
    });
    app.invalidate_after_ddd();
    assert!(app.world.is_none(), "the world is let go");
    assert!(app.frame(&mut shell));
    assert_eq!(ids.map(|id| doing(&app, id)), before);
}
