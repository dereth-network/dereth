//! A body whose own fall takes it out of every room that is held leaves the world where it left
//! the last one.
//! Fixture: a synthetic room that holds every point over 100 m up and has no floor; the game's
//! human falling in it at 30 frames a second, with the player's body near.

use std::sync::Arc;

use dereth_physics::geom::bsp::{BspNode, BspNodeKind, BspTree};
use dereth_physics::geom::{Plane, Sphere};
use dereth_physics::source::EnvCellGeometry;
use dereth_physics::{PhysHandle, PhysicsWorld, StaticLandSource};
use dereth_primitives::{CellId, Frame, LandblockId, LocalTime, ObjectId, Position, Quat, Vec3};

use crate::common::client_steps::human;

const BLOCK: LandblockId = LandblockId(0xA9B4);
const ROOM: CellId = CellId(0xA9B4_0100);
/// The bottom of the room, with nothing there to stand on and no room below.
const BOTTOM: f32 = 100.0;
const HZ: f64 = 30.0;

fn world() -> PhysicsWorld {
    let mut land = StaticLandSource::linear();
    land.add_flat_block(BLOCK, 10);
    let inside = BspTree {
        nodes: vec![BspNode {
            sphere: Sphere::new(Vec3::new(80.0, 80.0, BOTTOM), 200.0),
            splitting_plane: Plane {
                normal: Vec3::new(0.0, 0.0, 1.0),
                d: -BOTTOM,
            },
            pos_child: None,
            neg_child: None,
            kind: BspNodeKind::Node,
            in_polys: Vec::new(),
        }],
        polygons: Vec::new().into(),
    };
    land.add_cell(EnvCellGeometry {
        id: ROOM,
        cell_bsp: Some(Arc::new(inside)),
        holds_without_portals: true,
        ..EnvCellGeometry::default()
    });
    PhysicsWorld::new(Arc::new(land))
}

/// Runs `w` for `seconds` from `now`.
fn run(w: &mut PhysicsWorld, now: &mut f64, seconds: f64) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let frames = (seconds * HZ) as u32;
    for _ in 0..frames {
        *now += 1.0 / HZ;
        w.use_time(LocalTime(*now), false);
    }
}

fn place(w: &PhysicsWorld, h: PhysHandle) -> (Option<CellId>, Vec3) {
    let o = w.get(h).expect("live");
    (o.cell, o.position.frame.origin)
}

/// Behaviour: world.rooms.a-creature-over-a-floor-that-is-not-loaded-is-lost
///
/// **The body falls to the bottom of the room and no further.** It is in no cell from there, solid
/// to nothing, its place kept as the one it left the room at, and it stays there although the
/// player is near enough to keep it moving.
#[test]
fn a_body_that_falls_out_of_the_last_room_leaves_the_world_there() {
    let mut w = world();
    let player = w.create(ObjectId(1), human(), true);
    let near = Position::new(
        BLOCK.cell(28),
        Frame::new(Vec3::new(80.0, 80.0, 20.0), Quat::IDENTITY),
    );
    assert!(w.enter_world(player, &near));
    w.set_player(player);

    let h = w.create(ObjectId(2), human(), true);
    let start = Position::new(
        ROOM,
        Frame::new(Vec3::new(80.0, 80.0, BOTTOM + 1.0), Quat::IDENTITY),
    );
    assert!(w.enter_world(h, &start));
    assert_eq!(place(&w, h).0, Some(ROOM));
    assert!(w.transition_ctx(None).shadow_objects(ROOM).contains(&h));

    let mut now = 0.0;
    run(&mut w, &mut now, 2.0);
    let (cell, at) = place(&w, h);
    assert_eq!(cell, None, "it is in no cell, at {at:?}");
    assert!(
        at.z < BOTTOM && at.z > BOTTOM - 1.0,
        "it left the room at its bottom: {at:?}"
    );
    assert!(
        !w.transition_ctx(None).shadow_objects(ROOM).contains(&h),
        "the room it left still lists it"
    );
    assert!(w.get(h).expect("live").shadow_objects.is_empty());

    run(&mut w, &mut now, 5.0);
    assert_eq!(place(&w, h), (None, at), "it went on falling");
}
