//! A body whose parts carry a collision mesh takes its parts' pose from its motion source when the
//! source is attached and after each step, so it collides in its animation's current frame without
//! its host handing the pose over. A body whose source leaves the pose to its host keeps the pose
//! the host wrote, and a body without a mesh is never posed. Fixture: nine flat synthetic
//! landblocks around `0xA9B4`, a body with one part, and a motion source whose pose moves on with
//! each advance.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use dereth_physics::geom::bsp::{BspNode, BspNodeKind, BspTree};
use dereth_physics::geom::{BBox, Plane, Polygon, Sphere};
use dereth_physics::source::SetupPart;
use dereth_physics::{landdefs, PhysHandle, PhysicsWorld, ScriptedMotion, SetupGeometry};
use dereth_primitives::motion::MotionSource;
use dereth_primitives::{Frame, LandblockId, LocalTime, ObjectId, Position, Quat, Vec3};

use crate::common::physics_fixture::flat_world;

const HOME: LandblockId = LandblockId(0xA9B4);
/// Ground level of the flat world.
const GROUND: f32 = 20.0;

/// A body on one half-metre collision sphere, with one part that carries a one-leaf physics mesh
/// (a two-metre square at the part's origin) when `meshed`.
fn body(meshed: bool) -> Arc<SetupGeometry> {
    let square = Polygon::new(vec![
        Vec3::new(-1.0, -1.0, 0.0),
        Vec3::new(1.0, -1.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(-1.0, 1.0, 0.0),
    ]);
    let mesh = Arc::new(BspTree {
        nodes: vec![BspNode {
            sphere: Sphere::new(Vec3::ZERO, 1.5),
            splitting_plane: Plane {
                normal: Vec3::new(0.0, 0.0, 1.0),
                d: 1000.0,
            },
            pos_child: None,
            neg_child: None,
            kind: BspNodeKind::Leaf {
                leaf_index: 0,
                solid: true,
            },
            in_polys: vec![0],
        }],
        polygons: vec![square].into(),
    });
    Arc::new(SetupGeometry {
        spheres: vec![Sphere::new(Vec3::new(0.0, 0.0, 0.5), 0.5)],
        sorting_sphere: Sphere::new(Vec3::new(0.0, 0.0, 0.5), 1.0),
        step_up_height: 0.3,
        step_down_height: 0.3,
        radius: 0.5,
        height: 1.0,
        parts: vec![SetupPart {
            physics_bsp: meshed.then_some(mesh),
            bound_box: Some(BBox::new(
                Vec3::new(-0.5, -0.5, 0.0),
                Vec3::new(0.5, 0.5, 1.0),
            )),
            ..SetupPart::default()
        }],
        ..SetupGeometry::default()
    })
}

/// The one part's pose `x` metres along: what [`Posing`] hands over.
fn posed_at(x: f32) -> Vec<Frame> {
    vec![Frame::new(Vec3::new(x, 0.0, 0.0), Quat::IDENTITY)]
}

/// A motion source that moves nothing but its pose: each advance takes its part a quarter of a
/// metre further, and it hands that pose over whenever it is asked and it changed.
#[derive(Debug)]
struct Posing {
    /// How far along the part is posed.
    reach: Rc<Cell<f32>>,
    /// How many advances physics has asked for.
    advances: Rc<Cell<u32>>,
}

impl Posing {
    fn new() -> (Self, Rc<Cell<f32>>, Rc<Cell<u32>>) {
        let reach = Rc::new(Cell::new(0.0));
        let advances = Rc::new(Cell::new(0));
        let source = Self {
            reach: Rc::clone(&reach),
            advances: Rc::clone(&advances),
        };
        (source, reach, advances)
    }
}

impl MotionSource for Posing {
    fn advance(&mut self, _quantum: f64) -> Frame {
        self.advances.set(self.advances.get() + 1);
        self.reach.set(self.reach.get() + 0.25);
        Frame::default()
    }
    fn tick_movement(&mut self, _now: LocalTime) {}
    fn hit_ground(&mut self) {}
    fn leave_ground(&mut self) {}
    fn process_hooks(&mut self) {}
    fn has_collision_geometry(&self) -> bool {
        true
    }
    fn pose_parts(&self, pose: &mut Option<Arc<Vec<Frame>>>) -> bool {
        let now = posed_at(self.reach.get());
        if pose.as_deref() == Some(&now) {
            return false;
        }
        *pose = Some(Arc::new(now));
        true
    }
}

/// A body of `geometry` standing awake on the ground of the home block, with `motion` attached.
fn standing(
    geometry: Arc<SetupGeometry>,
    motion: Box<dyn MotionSource>,
) -> (PhysicsWorld, PhysHandle) {
    let mut w: PhysicsWorld = flat_world();
    let origin = Vec3::new(100.0, 100.0, GROUND + 0.1);
    let cell = landdefs::get_outside_cell_id(HOME.cell(1), origin);
    let h = w.create(ObjectId(0x5000_0001), geometry, true);
    w.enter_cell(h, cell);
    {
        let o = w.get_mut(h).expect("live");
        o.position = Position::new(cell, Frame::new(origin, Quat::IDENTITY));
        o.set_motion(motion);
        o.transient_state.set_active_bit(true);
        o.calc_acceleration();
        o.update_time = 0.0;
    }
    w.calc_cross_cells(h, false);
    (w, h)
}

/// Ten frames of the world's time.
fn run(w: &mut PhysicsWorld) {
    let mut t = 0.0;
    for _ in 0..10 {
        t += 0.034;
        w.use_time(LocalTime(t), false);
    }
}

/// Behaviour: physics.parts.a-mesh-body-takes-its-pose-from-its-motion-source
#[test]
fn a_mesh_body_takes_its_pose_from_its_motion_source_when_attached_and_after_each_step() {
    let (source, reach, advances) = Posing::new();
    let (mut w, h) = standing(body(true), Box::new(source));
    assert_eq!(
        w.get(h).expect("live").part_frames.as_deref(),
        Some(&posed_at(0.0)),
        "attaching the source poses the parts"
    );
    run(&mut w);
    assert!(
        advances.get() > 1,
        "the body stepped ({} advances)",
        advances.get()
    );
    assert_eq!(
        w.get(h).expect("live").part_frames.as_deref(),
        Some(&posed_at(reach.get())),
        "after its steps the parts hold the pose the last advance reached"
    );
}

/// Behaviour: physics.parts.a-pose-its-host-wrote-is-kept-when-its-source-leaves-the-pose-to-it
#[test]
fn a_pose_its_host_wrote_is_kept_and_a_body_without_a_mesh_is_never_posed() {
    let written = Arc::new(posed_at(3.0));
    let (mut w, h) = standing(
        body(true),
        Box::new(ScriptedMotion::new(vec![Frame::default(); 40], true)),
    );
    w.get_mut(h).expect("live").part_frames = Some(Arc::clone(&written));
    run(&mut w);
    let kept = w.get(h).expect("live").part_frames.clone().expect("a pose");
    assert!(
        Arc::ptr_eq(&kept, &written),
        "a source that leaves the pose to its host keeps the host's ({kept:?})"
    );

    let (source, _, advances) = Posing::new();
    let (mut w, h) = standing(body(false), Box::new(source));
    run(&mut w);
    assert!(
        advances.get() > 1,
        "the body stepped ({} advances)",
        advances.get()
    );
    assert_eq!(
        w.get(h).expect("live").part_frames,
        None,
        "a body without a mesh has no parts' pose to collide by"
    );
}
