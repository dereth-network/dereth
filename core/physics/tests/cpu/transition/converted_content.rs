//! A body falling past a ledge, beside a wall that leans back, or onto a ledge's edge, in a room of
//! a dungeon of the game's own and in the same room of a dungeon the land marks as converted
//! Asheron's Call 2 content.
//! Fixture: a synthetic room whose floor is 10 m below a ledge open along `x = 80`, or whose wall
//! leans back from the room; the game's human, two spheres of 0.48 m, falling or walking at 30
//! frames a second.

use std::sync::Arc;

use dereth_physics::geom::bsp::{BspNode, BspNodeKind, BspTree};
use dereth_physics::geom::{Plane, Polygon, Sphere};
use dereth_physics::globals::LAND_HEIGHT_TABLE_LEN;
use dereth_physics::source::{EnvCellGeometry, LandSource};
use dereth_physics::{
    LandblockCollision, MotionSource, PhysHandle, PhysicsWorld, SetupGeometry, StaticLandSource,
};
use dereth_primitives::{CellId, Frame, LandblockId, LocalTime, ObjectId, Position, Quat, Vec3};

const BLOCK: LandblockId = LandblockId(0xA9B4);
/// The room.
const ROOM: CellId = CellId(0xA9B4_0100);
/// The room's floor, and the ledge 10 m over it whose edge runs along `x = EDGE`.
const FLOOR: f32 = 100.0;
const LEDGE: f32 = 110.0;
const EDGE: f32 = 80.0;
const HZ: f64 = 30.0;

/// The land, the room's dungeon marked as converted or not.
struct Land {
    inner: StaticLandSource,
    converted: bool,
}

impl LandSource for Land {
    fn landblock(&self, id: LandblockId) -> Option<Arc<LandblockCollision>> {
        self.inner.landblock(id)
    }

    fn height_table(&self) -> &[f32; LAND_HEIGHT_TABLE_LEN] {
        self.inner.height_table()
    }

    fn env_cell(&self, cell: CellId) -> Option<Arc<EnvCellGeometry>> {
        self.inner.env_cell(cell)
    }

    fn in_converted_dungeon(&self, cell: CellId) -> bool {
        self.converted && cell.0 >> 16 == ROOM.0 >> 16
    }
}

/// A square of `half` meters about `(x, y)` at height `z`, facing up.
fn level(x: f32, y: f32, half: f32, z: f32) -> Polygon {
    Polygon::new(vec![
        Vec3::new(x - half, y - half, z),
        Vec3::new(x + half, y - half, z),
        Vec3::new(x + half, y + half, z),
        Vec3::new(x - half, y + half, z),
    ])
}

/// A tree of one leaf holding `polygons`.
fn tree_of(polygons: Vec<Polygon>) -> BspTree {
    BspTree {
        nodes: vec![BspNode {
            sphere: Sphere::new(Vec3::new(EDGE, 80.0, FLOOR), 60.0),
            splitting_plane: Plane {
                normal: Vec3::new(0.0, 0.0, 1.0),
                d: 0.0,
            },
            pos_child: None,
            neg_child: None,
            kind: BspNodeKind::Leaf {
                leaf_index: 0,
                solid: false,
            },
            in_polys: (0..u32::try_from(polygons.len()).expect("few")).collect(),
        }],
        polygons: polygons.into(),
    }
}

/// The room's floor, and the ledge's: west of the edge, 10 m up at it and rising from it a
/// meter in three, open along its edge.
fn floor_and_ledge() -> Vec<Polygon> {
    vec![
        level(EDGE, 80.0, 20.0, FLOOR),
        Polygon::new(vec![
            Vec3::new(EDGE - 20.0, 60.0, LEDGE + 6.6),
            Vec3::new(EDGE, 60.0, LEDGE),
            Vec3::new(EDGE, 100.0, LEDGE),
            Vec3::new(EDGE - 20.0, 100.0, LEDGE + 6.6),
        ]),
    ]
}

/// The room's floor, and a wall rising from it along `x = EDGE` and leaning back west, 3 cm for
/// each meter up, as a cave's rock may: it faces east and a very little up.
fn floor_and_leaning_wall() -> Vec<Polygon> {
    vec![
        level(EDGE, 80.0, 20.0, FLOOR),
        Polygon::new(vec![
            Vec3::new(EDGE, 60.0, FLOOR),
            Vec3::new(EDGE, 100.0, FLOOR),
            Vec3::new(EDGE - 0.6, 100.0, FLOOR + 20.0),
            Vec3::new(EDGE - 0.6, 60.0, FLOOR + 20.0),
        ]),
    ]
}

/// A world holding the room, made of `polygons`, its dungeon converted or not.
fn world(polygons: Vec<Polygon>, converted: bool) -> PhysicsWorld {
    let mut inner = StaticLandSource::linear();
    inner.add_flat_block(BLOCK, 10);
    // The room holds every point over 50 m up.
    let inside = BspTree {
        nodes: vec![BspNode {
            sphere: Sphere::new(Vec3::new(EDGE, 80.0, FLOOR), 200.0),
            splitting_plane: Plane {
                normal: Vec3::new(0.0, 0.0, 1.0),
                d: -50.0,
            },
            pos_child: None,
            neg_child: None,
            kind: BspNodeKind::Node,
            in_polys: Vec::new(),
        }],
        polygons: Vec::new().into(),
    };
    inner.add_cell(EnvCellGeometry {
        id: ROOM,
        physics_polygons: polygons.clone().into(),
        physics_bsp: Some(Arc::new(tree_of(polygons))),
        cell_bsp: Some(Arc::new(inside)),
        holds_without_portals: true,
        ..EnvCellGeometry::default()
    });
    PhysicsWorld::new(Arc::new(Land { inner, converted }))
}

/// The game's human: two spheres stacked, stepping up 0.6 m and down 1.5 m.
fn human() -> Arc<SetupGeometry> {
    Arc::new(SetupGeometry {
        spheres: vec![
            Sphere::new(Vec3::new(0.0, 0.0, 0.475), 0.48),
            Sphere::new(Vec3::new(0.0, 0.0, 1.35), 0.48),
        ],
        sorting_sphere: Sphere::new(Vec3::new(0.0, 0.0, 0.9125), 0.9175),
        step_up_height: 0.6,
        step_down_height: 1.5,
        radius: 0.678_822_5,
        height: 1.835,
        ..SetupGeometry::default()
    })
}

/// A walk at a steady velocity (meters a second, in the world), or standing still.
#[derive(Debug)]
struct Push(Vec3);

impl MotionSource for Push {
    fn advance(&mut self, quantum: f64) -> Frame {
        #[allow(clippy::cast_possible_truncation)]
        let q = quantum as f32;
        Frame::new(
            Vec3::new(self.0.x * q, self.0.y * q, self.0.z * q),
            Quat::IDENTITY,
        )
    }
    fn tick_movement(&mut self, _now: LocalTime) {}
    fn hit_ground(&mut self) {}
    fn leave_ground(&mut self) {}
    fn process_hooks(&mut self) {}
    fn has_collision_geometry(&self) -> bool {
        true
    }
}

/// A body in the air at `origin` (the bottom of its feet), moving at `velocity`, kept from
/// walking off edges as a player's is.
fn drop_body(w: &mut PhysicsWorld, origin: Vec3, velocity: Vec3) -> PhysHandle {
    let h = w.create(ObjectId(0x5000_0001), human(), true);
    w.enter_cell(h, ROOM);
    {
        let o = w.get_mut(h).expect("live");
        o.position = Position::new(ROOM, Frame::new(origin, Quat::IDENTITY));
        o.state.set_edge_slide(true);
        o.transient_state.set_contact(false);
        o.set_on_walkable(false);
        o.velocity_vector = velocity;
        o.calc_acceleration();
        o.set_motion(Box::new(Push(Vec3::ZERO)));
    }
    w.calc_cross_cells(h, false);
    w.set_player(h);
    h
}

/// Runs `w` for `seconds`, the body walking at `walk`; where it ends.
fn run(w: &mut PhysicsWorld, h: PhysHandle, now: &mut f64, seconds: f64, walk: Vec3) -> Vec3 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let frames = (seconds * HZ) as u32;
    for _ in 0..frames {
        let o = w.get_mut(h).expect("live");
        o.set_motion(Box::new(Push(walk)));
        o.transient_state.set_active_bit(true);
        *now += 1.0 / HZ;
        w.use_time(LocalTime(*now), false);
    }
    w.get(h).expect("live").position.frame.origin
}

/// Whether the body stands on what it touches.
fn standing(w: &PhysicsWorld, h: PhysHandle) -> bool {
    let o = w.get(h).expect("live");
    o.transient_state.in_contact() && o.transient_state.on_walkable()
}

/// A body falling past a ledge's edge whose feet are clear of the ledge but whose head comes down
/// on the ledge's floor hangs there by its head, in the air, in a dungeon of the game's own; in a
/// converted Asheron's Call 2 dungeon it falls on past the edge to the floor below.
///
/// Behaviour: physics.converted-content.a-ledge-does-not-hold-a-falling-body-by-its-head
#[test]
fn a_converted_dungeons_ledge_does_not_hold_a_falling_body_by_its_head() {
    // The head's center 0.3 m out from the edge and 0.3 m over the ledge, the feet's 0.575 m
    // under it, falling at 1 m a second.
    let origin = Vec3::new(EDGE + 0.3, 80.0, LEDGE + 0.3 - 1.35);
    for converted in [false, true] {
        let mut w = world(floor_and_ledge(), converted);
        let h = drop_body(&mut w, origin, Vec3::new(0.0, 0.0, -1.0));
        let mut now = 0.0;
        let end = run(&mut w, h, &mut now, 3.0, Vec3::ZERO);
        if converted {
            assert!((end.z - FLOOR).abs() < 0.05, "fell to the floor: {end:?}");
            assert!(standing(&w, h));
        } else {
            assert!(
                end.z > LEDGE - 1.5,
                "held by the head beside the ledge: {end:?}"
            );
        }
    }
}

/// A body jumping up beside a wall that leans back a little, toward it, comes down with its feet
/// against the wall and hangs on it in a dungeon of the game's own; in a converted Asheron's Call 2
/// dungeon it slides down the wall to the floor.
///
/// Behaviour: physics.converted-content.a-wall-does-not-hold-a-body-falling-down-it
#[test]
fn a_converted_dungeons_wall_does_not_hold_a_body_falling_down_it() {
    for converted in [false, true] {
        let mut w = world(floor_and_leaning_wall(), converted);
        // Standing on the floor half a meter out from the wall, then jumping at it.
        let h = drop_body(&mut w, Vec3::new(EDGE + 0.5, 80.0, FLOOR + 0.2), Vec3::ZERO);
        let mut now = 0.0;
        run(&mut w, h, &mut now, 0.5, Vec3::ZERO);
        assert!(standing(&w, h));
        {
            let o = w.get_mut(h).expect("live");
            o.velocity_vector = Vec3::new(-1.0, 0.0, 5.0);
            o.transient_state.set_contact(false);
            o.set_on_walkable(false);
            o.calc_acceleration();
        }
        let end = run(&mut w, h, &mut now, 3.0, Vec3::ZERO);
        if converted {
            assert!(
                (end.z - FLOOR).abs() < 0.05,
                "slid down to the floor: {end:?}"
            );
            assert!(standing(&w, h));
        } else {
            assert!(end.z > FLOOR + 0.5, "held on the wall: {end:?}");
        }
    }
}

/// Feet coming down on a ledge's very edge, the body's middle past it, land there; in a dungeon
/// of the game's own the body is left perched on the edge, where a walk back onto the ledge is
/// refused; in a converted Asheron's Call 2 dungeon it stands just inside the edge and walks back
/// onto the ledge. In both, a walk off the edge stops at it.
///
/// Behaviour: physics.converted-content.a-ledges-edge-is-landed-on-inside-it
#[test]
fn a_converted_dungeons_ledge_edge_is_landed_on_inside_it() {
    let origin = Vec3::new(EDGE + 0.6, 80.0, LEDGE + 0.5);
    let (west, east) = (Vec3::new(-2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0));
    for converted in [false, true] {
        let mut w = world(floor_and_ledge(), converted);
        let h = drop_body(&mut w, origin, Vec3::new(-1.0, 0.0, -2.0));
        let mut now = 0.0;
        let landed = run(&mut w, h, &mut now, 1.0, Vec3::ZERO);
        assert!(
            (landed.z - LEDGE).abs() < 0.5,
            "landed on the ledge: {landed:?}"
        );
        assert!(standing(&w, h));
        let back = run(&mut w, h, &mut now, 1.0, west);
        if converted {
            assert!(back.x < EDGE - 1.0, "walked back onto the ledge: {back:?}");
        } else {
            assert!(back.x > EDGE + 0.3, "the walk back is refused: {back:?}");
        }
        let off = run(&mut w, h, &mut now, 2.0, east);
        assert!(
            off.z > LEDGE - 0.5 && off.x < EDGE + 0.5,
            "stopped at the edge: {off:?}"
        );
    }
}
