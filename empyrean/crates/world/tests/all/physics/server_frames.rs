//! Divergence: V594
//! The server steps the bodies of its creatures in frames of its own, as the client steps its
//! physics: it looks on whole 1/64 s of the clock, a frame runs once 1/30 s has passed since the
//! last, and each body steps by its own elapsed time, cut into 0.2 s pieces only past the cap.
//! Fixture: synthetic dats and motion table, flat land, a recording motion source, isolated world
//! state.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use dereth_assets::geometry::AnimFrame;
use dereth_assets::motion::{AnimData, MotionData};
use dereth_assets::{Animation, MotionTable};
use dereth_physics::geom::bsp::{BspNode, BspNodeKind, BspTree};
use dereth_physics::geom::{Plane, Sphere};
use dereth_physics::{EnvCellGeometry, PhysHandle, SetupGeometry, StaticLandSource};
use dereth_primitives::{CellId, DataId, Frame, LocalTime, Quat, Vec3};
use empyrean_common::clock::{ClockSnapshot, VirtualClock};
use empyrean_common::dotnet::DotNetDict;
use empyrean_common::not_ported::take_local;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::{
    MotionCommand as AceMotion, MotionStance, PropertyAttribute, PropertyAttribute2nd,
    PropertyDataId, Skill, SkillAdvancementClass, WeenieType,
};
use empyrean_entity::models::properties_attribute::PropertiesAttribute;
use empyrean_entity::models::properties_attribute_2nd::PropertiesAttribute2nd;
use empyrean_entity::models::properties_skill::PropertiesSkill;
use empyrean_entity::{LandblockId, ObjectGuid, Position};
use empyrean_testkit::{land, EmptyShard};
use empyrean_world::dispatch::Class;
use empyrean_world::entity::landblock;
use empyrean_world::entity::timers::TimersState;
use empyrean_world::managers::guid_manager as gm;
use empyrean_world::managers::landblock_manager::{self as lm, BODY_WAKE_INTERVAL};
use empyrean_world::network::motion::movement_data::Motion;
use empyrean_world::physics::phys_ext;
use empyrean_world::world_objects::entity::creature_attribute::CreatureAttribute;
use empyrean_world::world_objects::entity::creature_vital::CreatureVital;
use empyrean_world::world_objects::world_object::WorldObject;
use empyrean_world::world_objects::{creature_navigation, monster, monster_awareness};
use empyrean_world::World;

const LB: u32 = 0xA9B4_0000;
const SETUP: u32 = 0x0200_1100;
const MT: u32 = 0x0900_0500;
const CYCLE_ANIM: u32 = 0x0300_0500;
const NONCOMBAT: u32 = 0x8000_003D;
const READY: u32 = 0x4100_0003;
const RUN: u32 = 0x4400_0007;
const TURN_RIGHT: u32 = 0x6500_000D;
const MONSTER: ObjectGuid = ObjectGuid::new(0x8000_0200);

/// 1/30 s, the shortest step.
const MIN_QUANTUM: f64 = 1.0 / 30.0;
/// The run cycle's speed and the turn's rate (about 200 degrees a second).
const RUN_VELOCITY: f32 = 4.0;
const TURN_OMEGA: f32 = -3.49;

/// The room with no floor, in the monster's landblock.
const ROOM: CellId = CellId(0xA9B4_0100);

fn anim() -> AnimData {
    AnimData {
        anim_id: DataId(CYCLE_ANIM),
        low_frame: 0,
        high_frame: -1,
        framerate: 30.0,
    }
}

fn data(key: u32, velocity: Option<Vec3>, omega: Option<Vec3>, anims: bool) -> MotionData {
    MotionData {
        key,
        bitfield: 0,
        flags: 0,
        anims: if anims { vec![anim()] } else { Vec::new() },
        velocity,
        omega,
    }
}

fn key(motion: u32) -> u32 {
    NONCOMBAT.wrapping_shl(16) | (motion & 0xFF_FFFF)
}

/// Ready, a run and a turn (a cycle from Ready, a modifier on the run).
fn motion_table() -> MotionTable {
    let turn = Some(Vec3::new(0.0, 0.0, TURN_OMEGA));
    MotionTable {
        id: DataId(MT),
        default_style: NONCOMBAT,
        style_defaults: BTreeMap::from([(NONCOMBAT, READY)]),
        cycles: vec![
            data(key(READY), None, None, true),
            data(
                key(RUN),
                Some(Vec3::new(0.0, RUN_VELOCITY, 0.0)),
                None,
                true,
            ),
            MotionData {
                bitfield: 2,
                ..data(key(TURN_RIGHT), None, turn, true)
            },
        ],
        modifiers: vec![data(key(TURN_RIGHT), None, turn, false)],
        links: BTreeMap::new(),
    }
}

fn animation() -> Animation {
    Animation {
        id: DataId(CYCLE_ANIM),
        flags: 0,
        num_parts: 0,
        num_frames: 10,
        has_hooks: false,
        pos_frames: None,
        part_frames: (0..10)
            .map(|_| AnimFrame {
                frames: Vec::new(),
                hooks: Vec::new(),
            })
            .collect(),
    }
}

/// The cloud tyrant's body at its scale: a 2.47 m sphere stepping down 0.8 of it.
fn tyrant() -> SetupGeometry {
    let r = 2.4696;
    SetupGeometry {
        spheres: vec![Sphere::new(Vec3::new(0.0, 0.0, r), r)],
        sorting_sphere: Sphere::new(Vec3::new(0.0, 0.0, r), r * 1.5),
        step_up_height: 0.8 * r,
        step_down_height: 0.8 * r,
        radius: r * 1.4,
        height: r * 3.6,
        ..SetupGeometry::default()
    }
}

/// A world on flat land with one loaded landblock, holding an awake monster with the tyrant's
/// body at `x, y`, its clock at 0.
fn world() -> World {
    let clock = VirtualClock::default();
    let timers = TimersState::new(&clock);
    let now = ClockSnapshot::take(&clock, timers.portal_year_ticks);
    let dats = empyrean_testkit::dats::with_stat_tables(FakeDats::new())
        .with_portal(MT, motion_table())
        .with_portal(CYCLE_ANIM, animation())
        .build()
        .expect("fake dats");
    let mut w = World::new(now, dats);
    w.timers = timers;
    gm::initialize(&mut w, &mut EmptyShard);
    land::use_flat_land_with_setup(&mut w, &[0xA9B4], 10, SETUP, tyrant());
    lm::get_landblock(&mut w, LandblockId::new(LB | 0xFFFF), false, false);
    w
}

/// An awake monster (as `WakeUp` leaves it) at `x, y`, on the landblock and settled there.
fn monster_at(w: &mut World, x: f32, y: f32) -> PhysHandle {
    creature_at(w, MONSTER, x, y)
}

/// [`monster_at`], as `guid`.
fn creature_at(w: &mut World, guid: ObjectGuid, x: f32, y: f32) -> PhysHandle {
    let mut o = WorldObject::allocate(Class::Creature);
    o.guid = guid;
    o.biota.id = guid.full();
    o.biota.weenie_type = WeenieType::Creature;
    o.biota.properties_enchantment_registry = Some(Vec::new());
    let mut vitals = DotNetDict::new();
    let mut attributes = DotNetDict::new();
    for v in [
        PropertyAttribute2nd::MaxHealth,
        PropertyAttribute2nd::MaxStamina,
        PropertyAttribute2nd::MaxMana,
    ] {
        vitals.insert(
            v,
            PropertiesAttribute2nd {
                init_level: 100,
                level_from_cp: 0,
                cp_spent: 0,
                current_level: 100,
            },
        );
    }
    o.biota.properties_attribute_2nd = Some(vitals);
    for a in 1..=6u16 {
        attributes.insert(
            PropertyAttribute(a),
            PropertiesAttribute {
                init_level: 200,
                ..Default::default()
            },
        );
    }
    o.biota.properties_attribute = Some(attributes);
    for v in [
        PropertyAttribute2nd::MaxHealth,
        PropertyAttribute2nd::MaxStamina,
        PropertyAttribute2nd::MaxMana,
    ] {
        let cv = CreatureVital::new(&mut o, v);
        o.vitals_mut().insert(v, cv);
    }
    for a in 1..=6u16 {
        let ca = CreatureAttribute::new(&mut o, PropertyAttribute(a));
        o.attributes_mut().insert(PropertyAttribute(a), ca);
    }
    let mut skills = DotNetDict::new();
    skills.insert(
        Skill::Run,
        PropertiesSkill {
            sac: SkillAdvancementClass::Trained,
            ..Default::default()
        },
    );
    o.biota.properties_skill = Some(skills);
    o.set_property(PropertyDataId::Setup, SETUP);
    o.set_property(PropertyDataId::MotionTable, MT);
    o.set_location(Some(Position::from_components(
        LB | 0x0001,
        x,
        y,
        20.0,
        0.0,
        0.0,
        0.0,
        1.0,
        false,
    )));
    o.wo.world_object_properties.current_motion_state =
        Some(Motion::new(MotionStance::NonCombat, AceMotion::Ready, 1.0));
    monster::set_monster_state(&mut o);
    w.objects.insert(o).expect("fresh guid");
    assert!(lm::add_object(w, guid, false), "on the landblock");
    monster_awareness::fields_mut(w, guid).is_awake = true;
    let h = phys_ext::physics_obj(w, guid).expect("a body");
    // the landblock takes it in on its physics pass; it then settles on the ground in its frames
    let mut moved = Vec::new();
    landblock::tick_physics(
        w,
        LandblockId::new(LB | 0xFFFF),
        w.now.portal_year_ticks,
        &mut moved,
    );
    for _ in 0..30 {
        w.now.portal_year_ticks += 0.05;
        lm::tick_bodies(w);
    }
    let _ = take_local();
    h
}

/// The clock at `t`, then a look at the bodies' frame: whether it ran.
fn wake_at(w: &mut World, t: f64) -> bool {
    w.now.portal_year_ticks = t;
    lm::tick_bodies(w)
}

/// A motion source that records each step it is advanced by, and moves nothing.
#[derive(Debug)]
struct Steps(Rc<RefCell<Vec<f64>>>);

impl dereth_physics::MotionSource for Steps {
    fn advance(&mut self, quantum: f64) -> Frame {
        self.0.borrow_mut().push(quantum);
        Frame::new(Vec3::ZERO, Quat::IDENTITY)
    }
    fn tick_movement(&mut self, _now: LocalTime) {}
    fn hit_ground(&mut self) {}
    fn leave_ground(&mut self) {}
    fn process_hooks(&mut self) {}
    fn has_collision_geometry(&self) -> bool {
        true
    }
}

/// Puts a [`Steps`] on the body in place of its animation, and answers the steps it records.
fn record_steps(w: &mut World, h: PhysHandle) -> Rc<RefCell<Vec<f64>>> {
    let steps = Rc::new(RefCell::new(Vec::new()));
    w.physics
        .get_mut(h)
        .expect("a body")
        .set_motion(Box::new(Steps(Rc::clone(&steps))));
    steps
}

/// A frame a second after the last, then one 3/64 s later, which steps the body up to that
/// moment (the first can leave a remainder under 1/30 s for the next step to carry): answers
/// the second's time, with the recorded steps cleared.
fn frame_with_body_up_to_date(w: &mut World, steps: &Rc<RefCell<Vec<f64>>>) -> f64 {
    let t0 = next_wake(w.now.portal_year_ticks + 1.0);
    assert!(wake_at(w, t0), "a second after the last frame");
    let t1 = t0 + 3.0 * BODY_WAKE_INTERVAL;
    assert!(wake_at(w, t1));
    assert!(
        (w.physics
            .get(phys_ext::physics_obj(w, MONSTER).unwrap())
            .unwrap()
            .update_time()
            - t1)
            .abs()
            < 1e-6,
        "the body is up to date"
    );
    steps.borrow_mut().clear();
    t1
}

/// The next whole 1/64 s of the clock at or after `t`.
fn next_wake(t: f64) -> f64 {
    (t / BODY_WAKE_INTERVAL).ceil() * BODY_WAKE_INTERVAL
}

/// Woken every 1/64 s, the frame runs on the third wake (46.875 ms), never on the second
/// (31.25 ms, under 1/30 s), and the body steps by the time that passed.
#[test]
fn a_creature_on_a_1_64_s_wake_steps_every_third_wake_by_the_time_that_passed() {
    let mut w = world();
    let h = monster_at(&mut w, 100.0, 100.0);
    let steps = record_steps(&mut w, h);
    let t0 = frame_with_body_up_to_date(&mut w, &steps);

    let mut frames = Vec::new();
    for k in 1..=12u32 {
        if wake_at(&mut w, t0 + f64::from(k) * BODY_WAKE_INTERVAL) {
            frames.push(k);
        }
    }
    assert_eq!(frames, [3, 6, 9, 12], "every third wake");
    let three = 3.0 * BODY_WAKE_INTERVAL;
    let taken = steps.borrow().clone();
    assert_eq!(taken.len(), 4, "one step a frame: {taken:?}");
    for q in taken {
        assert!((q - three).abs() < 1e-6, "each step 46.875 ms: {q}");
    }
}

/// A wake that comes late enough to pass 1/30 s on the second tick (as timer jitter does) runs
/// the frame then, and the body steps by the 34.25 ms that passed, not a fixed step.
#[test]
fn a_late_second_wake_past_1_30_s_steps_the_body_by_the_time_that_passed() {
    let mut w = world();
    let h = monster_at(&mut w, 100.0, 100.0);
    let steps = record_steps(&mut w, h);
    let t0 = frame_with_body_up_to_date(&mut w, &steps);

    assert!(!wake_at(&mut w, t0 + BODY_WAKE_INTERVAL));
    let late = 2.0 * BODY_WAKE_INTERVAL + 0.003;
    assert!(late > MIN_QUANTUM);
    assert!(wake_at(&mut w, t0 + late), "past 1/30 s");
    let taken = steps.borrow().clone();
    assert_eq!(taken.len(), 1, "{taken:?}");
    assert!(
        (taken[0] - late).abs() < 1e-6,
        "the time that passed: {taken:?}"
    );
}

/// Looking more often than the wake changes nothing: a world loop running every millisecond,
/// with the landblock's own physics pass about 60 times a second, still lands the frames and
/// the creature's steps 3/64 s apart.
#[test]
fn a_world_loop_running_every_millisecond_lands_frames_about_47_ms_apart() {
    let mut w = world();
    let h = monster_at(&mut w, 100.0, 100.0);
    let steps = record_steps(&mut w, h);
    let t0 = frame_with_body_up_to_date(&mut w, &steps);
    let mut frames = Vec::new();
    for ms in 1..2000u32 {
        let t = t0 + f64::from(ms) / 1000.0;
        if wake_at(&mut w, t) {
            frames.push(t);
        }
        if ms % 17 == 0 {
            let mut moved = Vec::new();
            landblock::tick_physics(&mut w, LandblockId::new(LB | 0xFFFF), t, &mut moved);
        }
    }
    let gaps: Vec<f64> = frames.windows(2).map(|p| p[1] - p[0]).collect();
    assert!(gaps.len() > 40, "{} frames", frames.len());
    for g in &gaps {
        assert!(
            (g - 3.0 * BODY_WAKE_INTERVAL).abs() < 0.001 + 1e-6,
            "a frame {:.3} ms after the last",
            g * 1000.0
        );
    }
    let taken = steps.borrow().clone();
    assert_eq!(taken.len(), frames.len(), "one step a frame, none between");
    for q in taken {
        assert!(
            (q - 3.0 * BODY_WAKE_INTERVAL).abs() < 0.001 + 1e-6,
            "a step of {:.3} ms",
            q * 1000.0
        );
    }
}

/// A gap longer than 0.2 s is still cut into 0.2 s steps, the rest stepped whole.
#[test]
fn a_long_gap_between_frames_is_cut_into_0_2_s_steps() {
    let mut w = world();
    let h = monster_at(&mut w, 100.0, 100.0);
    let steps = record_steps(&mut w, h);
    let t0 = frame_with_body_up_to_date(&mut w, &steps);

    let gap = 0.5 + BODY_WAKE_INTERVAL;
    assert!(wake_at(&mut w, t0 + gap));
    let taken = steps.borrow().clone();
    assert_eq!(taken.len(), 3, "{taken:?}");
    assert!((taken[0] - 0.2).abs() < 1e-6 && (taken[1] - 0.2).abs() < 1e-6);
    assert!((taken[2] - (gap - 0.4)).abs() < 1e-6, "{taken:?}");
}

/// The tyrant running a MoveTo to a point off to its side: the seconds it takes to arrive, its
/// body stepped either by the frames (and by its 0.2 s tick, as the monster tick does), or only
/// once per 0.2 s tick.
fn tyrant_arrives(angle_degrees: f32, frames: bool) -> f64 {
    let mut w = world();
    let h = monster_at(&mut w, 100.0, 60.0);
    let (sin, cos) = dereth_primitives::num::math::sin_cosf(angle_degrees.to_radians());
    let target = Position::from_components(
        LB | 0x0001,
        100.0 + 60.0 * sin,
        60.0 + 60.0 * cos,
        20.0,
        0.0,
        0.0,
        0.0,
        1.0,
        false,
    );
    creature_navigation::creature_move_to_position(&mut w, MONSTER, &target, 1.0, true, None, None);
    let t0 = w.now.portal_year_ticks;
    for ms in 1..=20_000u32 {
        let t = t0 + f64::from(ms) / 1000.0;
        w.now.portal_year_ticks = t;
        if frames {
            lm::tick_bodies(&mut w);
        }
        if ms % 200 == 0 {
            phys_ext::update_object(&mut w, h);
        }
        if !phys_ext::is_moving_to(&w, h) {
            let _ = take_local();
            return t - t0;
        }
    }
    panic!("the tyrant never arrived");
}

/// Stepped in frames the tyrant runs and turns as it would on the client, and arrives sooner
/// than at one whole 0.2 s step per tick: it starts and stops turning within a frame of the
/// moment, not a tick.
#[test]
fn the_tyrants_move_to_arrives_sooner_stepped_in_frames_than_once_a_tick() {
    let mut gained = 0.0;
    for angle in [30.0, 60.0, 90.0, 120.0, 150.0] {
        let framed = tyrant_arrives(angle, true);
        let ticked = tyrant_arrives(angle, false);
        assert!(
            framed <= ticked - 0.2,
            "{angle} degrees: {framed:.3} s in frames against {ticked:.3} s once a tick"
        );
        gained += ticked - framed;
    }
    assert!(
        gained / 5.0 >= 0.3,
        "{:.3} s sooner on average",
        gained / 5.0
    );
}

/// Land with, in the monster's landblock, one closed room that has no floor: it holds every point
/// over 100 m up, and there is no room under it.
fn land_with_a_room_with_no_floor() -> StaticLandSource {
    let mut land = StaticLandSource::linear();
    land.add_flat_block(dereth_primitives::LandblockId(0xA9B4), 10);
    let inside = BspTree {
        nodes: vec![BspNode {
            sphere: Sphere::new(Vec3::new(80.0, 80.0, 100.0), 200.0),
            splitting_plane: Plane {
                normal: Vec3::new(0.0, 0.0, 1.0),
                d: -100.0,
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
    land
}

/// ACE: WorldObject.UpdateObjectPhysics
///
/// A monster whose step takes it out of every room is destroyed by that update, as ACE does with
/// whatever that update steps (`if (PhysicsObj.CurCell == null) Destroy()`), and doesn't hang
/// under the room for good.
#[test]
fn a_monster_that_falls_out_of_every_room_is_destroyed() {
    let mut w = world();
    phys_ext::use_land_source(&mut w, Arc::new(land_with_a_room_with_no_floor()));
    phys_ext::register_setup(&mut w, SETUP, tyrant());
    phys_ext::load_landblock(&mut w, 0xA9B4);
    let h = monster_at(&mut w, 80.0, 80.0);
    let inside = dereth_primitives::Position::new(
        ROOM,
        Frame::new(Vec3::new(80.0, 80.0, 105.0), Quat::IDENTITY),
    );
    assert!(phys_ext::set_position(&mut w, h, &inside));
    assert_eq!(phys_ext::cur_cell(&w, h), Some(ROOM));

    for _ in 0..60 {
        w.now.portal_year_ticks += 0.05;
        lm::tick_bodies(&mut w);
    }
    assert!(
        w.objects
            .get(MONSTER)
            .is_none_or(|o| o.wo.world_object.is_destroyed),
        "still there 3 s later, at {:?}",
        phys_ext::position(&w, h).map(|p| p.frame.origin)
    );
}
