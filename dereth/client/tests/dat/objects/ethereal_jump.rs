//! A body that nothing collides with and that collides with nothing else that moves (ethereal and
//! ignoring collisions), as a world sends a player of another world, still stands on the ground.
//! Thrown up by a vector update, it rises and falls back onto the ground when it falls under
//! gravity, and on a slope it slides a little way down and stops, never below the ground; one
//! that does not fall flies on.
//!
//! Fixture: the device-free application over the retail dats, in its default static scene with the
//! local body, human bodies created through the object stream's own `0xF745 Item_CreateObject`
//! handling a few metres from the local body, on the hillside it stands on, thrown up by
//! `0xF74E Movement_VectorUpdate` handling, through the frames the application itself runs.

use dereth_client_net::client_session::SessionEvent;
use dereth_primitives::{CellId, LocalTime, ObjectId, Position, Vec3};
use dereth_protocol::movement::MovementVectorUpdate;
use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
use dereth_protocol::types::physicsdesc::flags;
use dereth_protocol::types::{PhysicsDesc, PhysicsEventStamp, PhysicsTimestamps, PositionWire};
use dereth_protocol::Message;

use crate::common::sim_app;

/// A human body and its motions.
const HUMAN: u32 = 0x0200_0001;
const HUMAN_MOTIONS: u32 = 0x0900_0001;

/// The state words: ethereal, ignoring collisions and lit, as a world sends a player of another
/// world, with gravity and without.
const ETHEREAL: u32 = 0x4;
const IGNORE_COLLISIONS: u32 = 0x10;
const LIGHTING_ON: u32 = 0x800;
const GRAVITY: u32 = 0x400;

/// How fast the body is thrown up: a jump's takeoff, in meters a second.
const UP: f32 = 4.0;

fn create(id: ObjectId, at: Position, state: u32) -> SessionEvent {
    let payload = ObjectCreatePayload {
        id,
        physicsdesc: PhysicsDesc {
            bitfield: flags::POSITION | flags::SETUP | flags::MTABLE | flags::TIMESTAMPS,
            setup_id: Some(HUMAN),
            mtable_id: Some(HUMAN_MOTIONS),
            position: Some(PositionWire {
                objcell_id: at.cell.raw(),
                frame: dereth_protocol::types::Frame {
                    origin: at.frame.origin.into(),
                    orientation: at.frame.rotation.into(),
                },
            }),
            state,
            timestamps: PhysicsTimestamps {
                instance: 1,
                ..PhysicsTimestamps::default()
            },
            ..Default::default()
        },
        ..Default::default()
    };
    let body = dereth_protocol::write_body(&ItemCreateObject(payload)).expect("the create encodes");
    SessionEvent::WorldObject {
        opcode: ItemCreateObject::OPCODE,
        body,
    }
}

fn thrown_up(id: ObjectId) -> SessionEvent {
    let body = dereth_protocol::write_body(&MovementVectorUpdate {
        id,
        velocity: Vec3::new(0.0, 0.0, UP).into(),
        omega: Vec3::ZERO.into(),
        timestamps: PhysicsEventStamp {
            instance: 1,
            event: 1,
        },
    })
    .expect("the vector update encodes");
    SessionEvent::WorldObject {
        opcode: MovementVectorUpdate::OPCODE,
        body,
    }
}

/// Where the object's collision body stands, if it is in a cell.
fn standing(app: &dereth_client::app::App, id: ObjectId) -> Option<Position> {
    let c = sim_app::body(app);
    let h = c.world.by_object_id(id)?;
    let o = c.world.get(h)?;
    o.cell.map(|_| o.position)
}

/// How far the body stands above the ground under it (below it, negative).
fn above_ground(app: &dereth_client::app::App, at: Position) -> f32 {
    let ground = sim_app::body(app)
        .land()
        .ground_height(at.cell.landblock(), at.frame.origin.x, at.frame.origin.y)
        .expect("its landblock is loaded");
    at.frame.origin.z - ground
}

/// Behaviour: movement.remote-body.an-ethereal-body-thrown-up-under-gravity-lands-back-on-the-ground
#[test]
fn an_ethereal_body_thrown_up_under_gravity_lands_on_the_ground_and_one_without_flies_on() {
    let mut app = sim_app::app_in_gameplay(60);
    sim_app::frames(&mut app, 30);
    let here = sim_app::position(&app);
    let spot = |dx: f32| -> Position {
        let (x, y) = (here.frame.origin.x + dx, here.frame.origin.y);
        assert!((1.0..191.0).contains(&x), "off the body's landblock");
        let ground = sim_app::body(&app)
            .land()
            .ground_height(here.cell.landblock(), x, y)
            .expect("the body's landblock is loaded");
        let mut cell: CellId = here.cell;
        let mut origin = Vec3::new(x, y, ground);
        assert!(dereth_physics::landdefs::adjust_to_outside(
            &mut cell,
            &mut origin
        ));
        Position::new(
            cell,
            dereth_primitives::Frame::new(origin, here.frame.rotation),
        )
    };
    let falls = ObjectId(0x6000_0101);
    let floats = ObjectId(0x6000_0102);
    let state = ETHEREAL | IGNORE_COLLISIONS | LIGHTING_ON;
    let (falls_at, floats_at) = (spot(4.0), spot(7.0));
    for (id, at, state) in [
        (falls, falls_at, state | GRAVITY),
        (floats, floats_at, state),
    ] {
        app.probe_mut()
            .objects_mut()
            .apply_event(&create(id, at, state), LocalTime(2.0));
    }
    sim_app::frames(&mut app, 30);
    for id in [falls, floats] {
        let at = standing(&app, id).expect("in a cell");
        let up = above_ground(&app, at);
        assert!(
            up.abs() < 0.05,
            "{id:?} stands on the ground: {up} above it"
        );
    }
    let took_off = standing(&app, falls).expect("in a cell");
    let start = standing(&app, floats).expect("in a cell").frame.origin.z;

    for id in [falls, floats] {
        app.probe_mut()
            .objects_mut()
            .apply_event(&thrown_up(id), LocalTime(3.0));
    }
    // Two seconds: a jump at this speed is back down in under one.
    let mut highest = f32::MIN;
    let mut lowest = f32::MAX;
    for _ in 0..120 {
        sim_app::frames(&mut app, 1);
        let up = above_ground(&app, standing(&app, falls).expect("in a cell"));
        highest = highest.max(up);
        lowest = lowest.min(up);
    }
    let landed = standing(&app, falls).expect("in a cell");
    let up = above_ground(&app, landed);
    let slid = {
        let (a, b) = (took_off.frame.origin, landed.frame.origin);
        ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
    };
    println!(
        "under gravity: up to {highest:.3} above the ground, never below {lowest:.3}, ending \
         {up:.3} above it after sliding {slid:.3} m down the slope"
    );
    assert!(highest > 0.4, "it rose: at most {highest} above the ground");
    assert!(
        up.abs() < 0.05,
        "it landed back on the ground: {up} above it"
    );
    assert!(lowest > -0.05, "never below the ground: {lowest}");
    assert!(
        slid < 1.0,
        "a hillside slides it a little way before it stops: {slid} m"
    );
    let flown = standing(&app, floats).expect("in a cell").frame.origin.z;
    assert!(
        flown > start + 4.0,
        "without gravity it flies on: {flown} against {start}"
    );
}
