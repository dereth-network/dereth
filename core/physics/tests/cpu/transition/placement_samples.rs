//! Placement where a body does not fit: which of the points tried around it count.
//! Fixture: a synthetic room that holds every point south of a line and has no walls or floor, and
//! flat land; a post standing where the body is asked to go or beside it.

use std::sync::Arc;

use dereth_physics::geom::{BspNode, BspNodeKind, BspTree, Plane, Sphere};
use dereth_physics::source::EnvCellGeometry;
use dereth_physics::{PhysicsWorld, SetupGeometry, StaticLandSource};
use dereth_primitives::num::math;
use dereth_primitives::{CellId, Frame, LandblockId, ObjectId, Position, Quat, Vec3};

use crate::common::physics_fixture::{flat_world, sphere_body};

const BLOCK: LandblockId = LandblockId(0xA9B4);
const ROOM: CellId = CellId(0xA9B4_0100);
/// The room's north edge, with no room and no way out beyond it.
const EDGE: f32 = 80.0;

fn room_world() -> PhysicsWorld {
    let mut land = StaticLandSource::linear();
    land.add_flat_block(BLOCK, 10);
    let inside = BspTree {
        nodes: vec![BspNode {
            sphere: Sphere::new(Vec3::new(80.0, EDGE, 100.0), 200.0),
            splitting_plane: Plane {
                normal: Vec3::new(0.0, -1.0, 0.0),
                d: EDGE,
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

fn at(cell: CellId, x: f32, y: f32, z: f32) -> Position {
    Position::new(cell, Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
}

/// A body put where a post stands, 0.2 m from the room's edge, passes over the free points beyond
/// the edge, which are in no room, and stands at a free one inside.
///
/// Behaviour: physics.transition.a-placement-point-in-no-room-is-not-free
#[test]
fn a_placement_passes_over_the_points_outside_every_room() {
    let mut w = room_world();
    let asked = at(ROOM, 80.0, EDGE - 0.2, 100.0);
    let post = w.create(ObjectId(1), sphere_body(0.2, 0.3, 0.4), true);
    assert!(w.enter_world(post, &asked));
    let h = w.create(ObjectId(2), sphere_body(0.5, 0.3, 1.0), true);
    assert!(w.enter_world(h, &asked), "it found no place");
    let o = w.get(h).expect("live");
    assert_eq!(o.cell, Some(ROOM));
    let to = o.position.frame.origin;
    assert!(to.y <= EDGE + 0.001, "it stands outside: {to:?}");
    let moved = math::hypotf(to.x - 80.0, to.y - asked.frame.origin.y);
    assert!((0.6..1.6).contains(&moved), "it stands {moved} m away");
}

/// A body whose model has no spheres is placed as a ball of 0.1 m radius however large it is
/// drawn: at eight times its size it still stands 0.6 m from a post, where asked.
///
/// Behaviour: physics.transition.a-body-without-spheres-is-a-small-ball-at-any-size
#[test]
fn a_body_without_spheres_is_placed_as_the_same_small_ball_at_any_scale() {
    for scale in [1.0, 8.0] {
        let mut w = flat_world();
        let cell = BLOCK.cell(28);
        let post = w.create(ObjectId(1), sphere_body(0.3, 0.3, 0.6), true);
        assert!(w.enter_world(post, &at(cell, 80.0, 80.0, 20.0)));
        let h = w.create(ObjectId(2), Arc::new(SetupGeometry::default()), true);
        w.get_mut(h).expect("live").scale = scale;
        assert!(w.enter_world(h, &at(cell, 80.6, 80.0, 20.0)));
        let to = w.get(h).expect("live").position.frame.origin;
        assert!(
            (to.x - 80.6).abs() < 1e-3 && (to.y - 80.0).abs() < 1e-3,
            "at scale {scale} it stands at {to:?}"
        );
    }
}
