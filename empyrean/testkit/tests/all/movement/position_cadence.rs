//! ACE: Source/ACE.Server/WorldObjects/Player_Tick.cs::UpdatePlayerPosition
//! Which of a moving player's positions (UpdatePosition `0xF748`) reach the players around it, and
//! when: by the observer's outdoor create window and the mover's cell.
//! Fixture: a virtual-time TestServer, isolated stores and synthetic dats; flat land, and one
//! interior cell.

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_assets::motion::{AnimData, MotionData};
use dereth_assets::{Animation, MotionTable};
use dereth_primitives::{DataId, Vec3};
use dereth_protocol::movement::{
    MoveTimestamps, MoveToStatePack, MovementMoveToState, RawMotionState,
};
use empyrean_common::dotnet::DotNetDict;
use empyrean_content::models::world::Weenie;
use empyrean_content::MemContent;
use empyrean_entity::enums::{
    MotionCommand as Mc, MotionStance, PlayerKillerStatus, PropertyDataId, PropertyInt, Skill,
    SkillAdvancementClass, WeenieType,
};
use empyrean_entity::models::properties_skill::PropertiesSkill;
use empyrean_entity::Position;
use empyrean_testkit::{ClientId, EmptyShard, TestServer};
use empyrean_world::managers::{guid_manager, player_manager};

use super::player_movement::{
    autonomous_position, enter, fake_dats, log_in, outdoor, seed_with, server_with, wire, BLOCKS,
    HOME,
};

const UPDATE_POSITION: u32 = 0xF748;

/// A position a client received for one object, read off the message.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Received {
    pub(crate) cell: u32,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) z: f32,
    /// The force-position stamp: a new one tells the player's own client to go there.
    pub(crate) force: u16,
}

/// The positions `id` received for `guid` from message `mark` on.
pub(crate) fn positions_of(ts: &TestServer, id: ClientId, mark: usize, guid: u32) -> Vec<Received> {
    let f = |b: &[u8], at: usize| f32::from_le_bytes(b[at..at + 4].try_into().expect("a float"));
    ts.received_raw(id)[mark..]
        .iter()
        .filter(|m| m.opcode == UPDATE_POSITION && m.body[0..4] == guid.to_le_bytes())
        .map(|m| {
            let b = &m.body;
            let flags = u32::from_le_bytes(b[4..8].try_into().expect("flags"));
            // the rotation's components the flags keep, then the velocity and the placement
            let mut at = 24;
            for bit in [0x8, 0x10, 0x20, 0x40] {
                if flags & bit == 0 {
                    at += 4;
                }
            }
            if flags & 1 != 0 {
                at += 12;
            }
            if flags & 2 != 0 {
                at += 4;
            }
            // the instance, position, teleport and force-position stamps
            Received {
                cell: u32::from_le_bytes(b[8..12].try_into().expect("a cell")),
                x: f(b, 12),
                y: f(b, 16),
                z: f(b, 20),
                force: u16::from_le_bytes(b[at + 6..at + 8].try_into().expect("a stamp")),
            }
        })
        .collect()
}

/// The players' motion table and its one animation.
pub(crate) const MT: u32 = 0x0900_0320;
const CYCLE: u32 = 0x0300_0220;

/// The fake dats with a motion table that runs at 4 m/s a unit of speed and turns at a quarter
/// turn a second, in the peace stance.
pub(crate) fn dats() -> Arc<empyrean_dat::DatManager> {
    let nc = MotionStance::NonCombat.0;
    let key = |motion: u32| nc.wrapping_shl(16) | (motion & 0xFF_FFFF);
    let data = |motion: u32, velocity: Option<Vec3>, omega: Option<Vec3>| MotionData {
        key: key(motion),
        bitfield: 0,
        flags: 0,
        anims: vec![AnimData {
            anim_id: DataId(CYCLE),
            low_frame: 0,
            high_frame: -1,
            framerate: 30.0,
        }],
        velocity,
        omega,
    };
    let omega = Some(Vec3::new(0.0, 0.0, -std::f32::consts::FRAC_PI_2));
    let table = MotionTable {
        id: DataId(MT),
        default_style: nc,
        style_defaults: BTreeMap::from([(nc, Mc::Ready.0)]),
        cycles: vec![
            data(Mc::Ready.0, None, None),
            data(Mc::WalkForward.0, Some(Vec3::new(0.0, 3.12, 0.0)), None),
            data(Mc::RunForward.0, Some(Vec3::new(0.0, 4.0, 0.0)), None),
            MotionData {
                bitfield: 2,
                ..data(Mc::TurnRight.0, None, omega)
            },
        ],
        modifiers: vec![MotionData {
            anims: Vec::new(),
            ..data(Mc::TurnRight.0, None, omega)
        }],
        // a short link into each forward motion, as the retail tables have
        links: BTreeMap::from([(
            key(Mc::Ready.0),
            vec![
                MotionData {
                    key: Mc::WalkForward.0,
                    ..data(Mc::WalkForward.0, Some(Vec3::new(0.0, 3.12, 0.0)), None)
                },
                MotionData {
                    key: Mc::RunForward.0,
                    ..data(Mc::RunForward.0, Some(Vec3::new(0.0, 4.0, 0.0)), None)
                },
            ],
        )]),
    };
    let cycle = Animation {
        id: DataId(CYCLE),
        flags: 0,
        num_parts: 0,
        num_frames: 10,
        has_hooks: false,
        pos_frames: None,
        part_frames: (0..10)
            .map(|_| dereth_assets::geometry::AnimFrame {
                frames: Vec::new(),
                hooks: Vec::new(),
            })
            .collect(),
    };
    fake_dats()
        .with_portal(MT, table)
        .with_portal(CYCLE, cycle)
        .build()
        .expect("fake dats")
}

/// `HoldKey.Run`, `MotionCommand.WalkForward` and `MotionCommand.TurnRight`.
const HOLD_RUN: u32 = 2;
const WALK_FORWARD: u32 = 0x4500_0005;
pub(crate) const TURN_RIGHT: u32 = 0x6500_000D;

/// How fast the fixture's players run, in meters a second: the table's 4 m/s at the run rate
/// Run 100 gives.
pub(crate) const RUN_SPEED: f32 = 4.0 * 23.0 / 12.0;

/// `at` facing north (the way the fixture's players run with no rotation) or south.
pub(crate) fn facing(at: Position, north: bool) -> Position {
    let mut p = at;
    (p.rotation_w, p.rotation_z) = if north { (1.0, 0.0) } else { (0.0, 1.0) };
    p
}

/// Where a fixture player running from `from` the way it faces (north or south) is `secs` on.
pub(crate) fn ahead(from: &Position, secs: f32) -> Position {
    let north = from.rotation_w > 0.5;
    let y = from.position_y + if north { RUN_SPEED } else { -RUN_SPEED } * secs;
    let lb = u16::try_from(from.cell() >> 16).expect("a landblock");
    facing(outdoor(lb, from.position_x, y, from.position_z), north)
}

/// A MoveToState at `at`: running forward when `run`, turning right when `turn`, else standing.
pub(crate) fn move_to_state(at: &Position, run: bool, turn: bool) -> MovementMoveToState {
    MovementMoveToState(MoveToStatePack {
        raw_motion_state: RawMotionState {
            current_holdkey: Some(HOLD_RUN),
            forward_command: run.then_some(WALK_FORWARD),
            forward_holdkey: run.then_some(HOLD_RUN),
            turn_command: turn.then_some(TURN_RIGHT),
            turn_holdkey: turn.then_some(HOLD_RUN),
            ..RawMotionState::default()
        },
        position: wire(at),
        timestamps: MoveTimestamps::default(),
        contact: true,
        longjump_mode: false,
    })
}

/// A server with one character per `(account, guid, at)`, each with the motion table and Run
/// trained, in the world and out of the login bubble; their clients, in order.
pub(crate) fn world(players: &[(&str, u32, Position)]) -> (TestServer, Vec<ClientId>) {
    world_with(players, |_| ())
}

/// [`world`], with `edit` run on the server before anyone is placed.
pub(crate) fn world_with(
    players: &[(&str, u32, Position)],
    edit: impl FnOnce(&mut TestServer),
) -> (TestServer, Vec<ClientId>) {
    let mut ts = server_with(dats());
    edit(&mut ts);
    ts.world.content = Arc::new(MemContent::new().weenie(
        Weenie::new(1, "human", WeenieType::Creature).with_did(
            empyrean_entity::enums::PropertyDataId::CombatTable,
            0x3000_0000,
        ),
    ));
    guid_manager::initialize(&mut ts.world, &mut EmptyShard);
    for &(account, guid, at) in players {
        seed_with(&ts, account, guid, account, at, |b| {
            b.set_property(PropertyDataId::MotionTable, MT);
            b.properties_skill
                .get_or_insert_with(DotNetDict::new)
                .insert(
                    Skill::Run,
                    PropertiesSkill {
                        init_level: 100,
                        sac: SkillAdvancementClass::Trained,
                        ..PropertiesSkill::default()
                    },
                );
        });
    }
    player_manager::initialize(&mut ts.world);
    let clients = players
        .iter()
        .map(|&(account, guid, at)| enter(&mut ts, account, guid, at).0)
        .collect();
    ts.advance(1.0);
    (ts, clients)
}

mod far_observers {
    //! Divergence: V548
    //! Outdoors, an observer whose create window (the round window of outdoor cells around it) a
    //! player is outside gets its position only when the player enters a new cell; one with the
    //! player in its window gets every position, and so does everyone who is sent the player's
    //! position while the player is indoors, however far off (V286 has who that is).
    use super::*;
    use dereth_physics::geom::{BspNode, BspNodeKind, BspTree, Plane, Sphere};
    use empyrean_world::physics::phys_ext;

    const RUNNER: u32 = 0x5000_0001;
    const NEAR: u32 = 0x5000_0002;
    const FAR: u32 = 0x5000_0003;
    const OBSERVER_3: u32 = 0x5000_0004;
    const OBSERVER_4: u32 = 0x5000_0005;

    /// An interior cell of `HOME` that is not seen from outside, like a cellar's.
    const CELLAR: u32 = (HOME as u32) << 16 | 0x0100;

    /// The runner's start, facing north.
    fn start() -> Position {
        facing(outdoor(HOME, 10.0, 10.5, 20.0), true)
    }

    /// Starts the runner north from `from`, then reports where it has run every 0.4 s, `n` times;
    /// answers the positions reported.
    fn run_north_from(
        ts: &mut TestServer,
        runner: ClientId,
        from: Position,
        n: u16,
    ) -> Vec<Position> {
        ts.send_game_action(runner, &move_to_state(&from, true, false));
        ts.advance(0.4);
        (1..=n)
            .map(|k| {
                let at = ahead(&from, 0.4 * f32::from(k));
                ts.send_game_action(runner, &autonomous_position(&at, true));
                ts.advance(0.4);
                at
            })
            .collect()
    }

    /// [`run_north_from`] the runner's [`start`].
    fn run_north(ts: &mut TestServer, runner: ClientId, n: u16) -> Vec<Position> {
        run_north_from(ts, runner, start(), n)
    }

    /// Whether outdoor positions `a` and `b` of `HOME` are in each other's create window: their
    /// outdoor cells differ by (dx, dy) with dx² + dy² ≤ 13.
    fn in_window(a: &Position, b: &Position) -> bool {
        #[allow(clippy::cast_possible_truncation)]
        let cell = |p: &Position| {
            (
                (p.position_x / 24.0).floor() as i32,
                (p.position_y / 24.0).floor() as i32,
            )
        };
        let ((ax, ay), (bx, by)) = (cell(a), cell(b));
        (ax - bx).pow(2) + (ay - by).pow(2) <= 13
    }

    /// The y of each position `id` received for the runner since `mark` that is one of `ys`.
    fn got_of(ts: &TestServer, id: ClientId, mark: usize, ys: &[f32]) -> Vec<f32> {
        positions_of(ts, id, mark, RUNNER)
            .iter()
            .map(|p| p.y)
            .filter(|y| ys.contains(y))
            .collect()
    }

    #[test]
    fn outdoors_an_observer_outside_the_window_gets_a_players_position_only_in_a_new_cell() {
        let (mut ts, clients) = world(&[
            ("runner", RUNNER, start()),
            // 50 m east of the runner, two cells over
            ("near", NEAR, outdoor(HOME, 60.0, 10.5, 20.0)),
            // about 120 m north-east of the runner, three cells over and three up
            ("far", FAR, outdoor(HOME, 95.0, 95.0, 20.0)),
        ]);
        let [runner, near, far] = clients[..] else {
            unreachable!()
        };
        let marks = [near, far].map(|id| ts.received_raw(id).len());

        // the first four reports stay in the runner's cell (y up to 24), the fifth enters the next
        let reported = run_north(&mut ts, runner, 5);
        let ys: Vec<f32> = reported.iter().map(|p| p.position_y).collect();
        assert!(reported[..4].iter().all(|p| p.cell() == start().cell()));
        assert_ne!(reported[4].cell(), start().cell());

        assert_eq!(
            got_of(&ts, near, marks[0], &ys),
            ys,
            "the near observer gets every report"
        );
        assert_eq!(
            got_of(&ts, far, marks[1], &ys),
            [ys[4]],
            "the far observer gets the new cell's alone"
        );
    }

    /// The window's edge, where it and a distance part: cells (0, 3) and (2, 3) away are in it
    /// (the second over 100 m off), cells (0, 4) and (3, 3) away are not (the first under 96 m).
    #[test]
    fn the_window_is_round_in_cells_not_a_distance() {
        // the runner runs north inside cell (2, 2), from its south-west corner
        let from = facing(outdoor(HOME, 48.5, 48.5, 20.0), true);
        let in_0_3 = outdoor(HOME, 48.5, 125.0, 20.0);
        let in_2_3 = outdoor(HOME, 119.5, 143.5, 20.0);
        let out_0_4 = outdoor(HOME, 48.5, 144.5, 20.0);
        let out_3_3 = outdoor(HOME, 125.0, 125.0, 20.0);
        let (mut ts, clients) = world(&[
            ("runner", RUNNER, from),
            ("in03", NEAR, in_0_3),
            ("in23", FAR, in_2_3),
            ("out04", OBSERVER_3, out_0_4),
            ("out33", OBSERVER_4, out_3_3),
        ]);
        let [runner, a, b, c, d] = clients[..] else {
            unreachable!()
        };
        let marks = [a, b, c, d].map(|id| ts.received_raw(id).len());

        let reported = run_north_from(&mut ts, runner, from, 6);
        assert!(reported.iter().all(|p| p.cell() == from.cell()));
        let ys: Vec<f32> = reported.iter().map(|p| p.position_y).collect();
        for p in &reported {
            assert!(p.distance_to(&in_2_3) > 100.0 && p.distance_to(&out_0_4) < 96.0);
            assert!(in_window(p, &in_0_3) && in_window(p, &in_2_3));
            assert!(!in_window(p, &out_0_4) && !in_window(p, &out_3_3));
        }

        assert_eq!(got_of(&ts, a, marks[0], &ys), ys, "(0, 3) is in the window");
        assert_eq!(got_of(&ts, b, marks[1], &ys), ys, "(2, 3) is in the window");
        assert_eq!(
            got_of(&ts, c, marks[2], &ys),
            Vec::<f32>::new(),
            "(0, 4) is out"
        );
        assert_eq!(
            got_of(&ts, d, marks[3], &ys),
            Vec::<f32>::new(),
            "(3, 3) is out"
        );
    }

    #[test]
    fn an_observer_whose_window_the_player_enters_gets_every_position_again() {
        // five cells north of the runner's start
        let observer = outdoor(HOME, 12.0, 130.5, 20.0);
        let (mut ts, clients) = world(&[("runner", RUNNER, start()), ("far", FAR, observer)]);
        let [runner, far] = clients[..] else {
            unreachable!()
        };
        let mark = ts.received_raw(far).len();

        let reported = run_north(&mut ts, runner, 15);
        let ys: Vec<f32> = reported.iter().map(|p| p.position_y).collect();
        let got = got_of(&ts, far, mark, &ys);
        let mut cell = start().cell();
        for p in &reported {
            let new_cell = p.cell() != cell;
            cell = p.cell();
            assert_eq!(
                got.contains(&p.position_y),
                new_cell || in_window(p, &observer),
                "{p:?}: {got:?}"
            );
        }
        // the run passes within 96 m of the observer before it enters the window, and then
        // reports more than once in the window
        assert!(reported
            .iter()
            .any(|p| !in_window(p, &observer) && p.distance_to(&observer) < 96.0));
        assert!(reported.iter().filter(|p| in_window(p, &observer)).count() > 1);
    }

    /// Flat land with [`CELLAR`] added, and the synthetic body.
    fn with_cellar(ts: &mut TestServer) {
        let blocks = BLOCKS.map(dereth_primitives::LandblockId);
        let mut land = empyrean_dat::physics::flat_land_source(&blocks, 10);
        // a room that holds every point above its floor (z 0)
        let above_the_floor = BspTree {
            nodes: vec![BspNode {
                sphere: Sphere::default(),
                splitting_plane: Plane {
                    normal: dereth_primitives::Vec3::new(0.0, 0.0, 1.0),
                    d: 0.0,
                },
                pos_child: None,
                neg_child: None,
                kind: BspNodeKind::Node,
                in_polys: Vec::new(),
            }],
            polygons: Vec::new().into(),
        };
        land.add_cell(dereth_physics::EnvCellGeometry {
            id: dereth_primitives::CellId(CELLAR),
            cell_bsp: Some(Arc::new(above_the_floor)),
            holds_without_portals: true,
            seen_outside: false,
            ..Default::default()
        });
        phys_ext::use_land_source(&mut ts.world, Arc::new(land));
        phys_ext::register_setup(
            &mut ts.world,
            empyrean_testkit::land::TEST_SETUP,
            empyrean_testkit::land::test_setup_geometry(),
        );
    }

    #[test]
    fn indoors_an_observer_who_can_see_the_room_gets_every_position_however_far() {
        let inside = |y: f32| {
            let mut p = facing(outdoor(HOME, 48.5, y, 20.0), true);
            p.set_landblock_id(empyrean_entity::LandblockId::new(CELLAR));
            p
        };
        // both four cells north of the mover: out of its window were it outdoors. One is in the
        // mover's room, the other outside it, where the room can't be seen
        let (mut ts, clients) = world_with(
            &[
                ("mover", RUNNER, inside(50.0)),
                ("far", FAR, inside(144.5)),
                ("out", OBSERVER_3, outdoor(HOME, 48.5, 144.5, 20.0)),
            ],
            with_cellar,
        );
        let [mover, far, out] = clients[..] else {
            unreachable!()
        };
        let marks = [far, out].map(|id| ts.received_raw(id).len());

        let ys = [51.0, 52.0, 53.0, 54.0];
        for y in ys {
            ts.send_game_action(mover, &autonomous_position(&inside(y), true));
            ts.advance(0.4);
        }
        let g = empyrean_entity::ObjectGuid::new(RUNNER);
        assert_eq!(
            ts.world
                .objects
                .get(g)
                .and_then(empyrean_world::world_objects::world_object::WorldObject::location)
                .map(|p| (p.cell(), p.position_y)),
            Some((CELLAR, 54.0)),
            "the mover moved in the cellar"
        );
        assert_eq!(got_of(&ts, far, marks[0], &ys), ys, "every report");
        assert_eq!(
            got_of(&ts, out, marks[1], &ys),
            Vec::<f32>::new(),
            "none outside the closed room"
        );
    }
}

mod server_movement {
    //! Divergence: V550
    //! The server moves every player between its reports, its location following: the players
    //! around get that position each second while it changes, and the player itself every half
    //! second (unless its option is off). With the motion correction option on (the default), the
    //! body is swept through the world's collision to each of the player's reports as it arrives:
    //! a report it reaches is taken, one it cannot reach sends the player back to where the sweep
    //! stopped half a second later, by any distance; with it off, every report is taken. Reports
    //! that are not numbers are ignored, a teleport ends the body's motion.
    use super::*;
    use empyrean_entity::ObjectGuid;
    use empyrean_world::managers::property_manager;
    use empyrean_world::physics::phys_ext;
    use empyrean_world::world_objects::world_object::WorldObject;

    use dereth_protocol::login::CharacterLoginCompleteNotification;
    use dereth_protocol::movement::MovementAutonomousPosition;

    const RUNNER: u32 = 0x5000_0001;
    const NEAR: u32 = 0x5000_0002;
    const OTHER: u32 = 0x5000_0003;

    /// A landblock far from `HOME`, loaded with it (a teleport's destination).
    const FAR_BLOCK: u16 = 0x2B2C;

    /// The runner's start, facing north.
    fn start() -> Position {
        facing(outdoor(HOME, 50.0, 30.5, 20.0), true)
    }

    fn pair() -> (TestServer, ClientId, ClientId) {
        let (ts, clients) = world(&[
            ("runner", RUNNER, start()),
            ("near", NEAR, outdoor(HOME, 60.0, 30.5, 20.0)),
        ]);
        (ts, clients[0], clients[1])
    }

    /// Where the server has the runner's body now.
    fn body(ts: &TestServer) -> Position {
        let h = phys_ext::physics_obj(&ts.world, ObjectGuid::new(RUNNER)).expect("a body");
        let p = phys_ext::position(&ts.world, h).expect("placed");
        empyrean_world::world_objects::player_tick::physics_position_to_location(&p)
    }

    fn location(ts: &TestServer) -> Position {
        ts.world
            .objects
            .get(ObjectGuid::new(RUNNER))
            .and_then(WorldObject::location)
            .expect("a location")
    }

    /// An AutonomousPosition carrying the force-position stamp `force`.
    fn report(at: &Position, force: u16) -> MovementAutonomousPosition {
        let mut m = autonomous_position(at, true);
        m.0.timestamps.force_position = force;
        m
    }

    /// `at`, `east` meters further east, facing north.
    fn east(at: &Position, east: f32) -> Position {
        facing(
            outdoor(HOME, at.position_x + east, at.position_y, at.position_z),
            true,
        )
    }

    /// Whether the runner's own client has been sent somewhere new since message `own`.
    fn sent_back(ts: &TestServer, runner: ClientId, own: usize) -> bool {
        positions_of(ts, runner, own, RUNNER)
            .iter()
            .any(|p| p.force != 0)
    }

    /// The option that sweeps the body to each report and sends back what it cannot reach.
    const CORRECTION: &str = "server_motion_correction";

    /// [`pair`] with the motion correction on.
    fn corrected_pair() -> (TestServer, ClientId, ClientId) {
        let (mut ts, runner, near) = pair();
        set_option(&mut ts, CORRECTION, true);
        (ts, runner, near)
    }

    /// Sets a server option, and has the world read it at once.
    fn set_option(ts: &mut TestServer, key: &str, value: bool) {
        assert!(property_manager::modify_bool(&ts.world, key, value));
        empyrean_world::world_objects::player_tick::refresh_movement_options(&mut ts.world);
    }

    #[test]
    fn others_get_where_the_server_has_moved_a_running_player_each_second() {
        let (mut ts, runner, near) = pair();
        let own = ts.received_raw(runner).len();
        let mark = ts.received_raw(near).len();
        ts.send_game_action(runner, &move_to_state(&start(), true, false));
        let t0 = ts.seconds();

        // no report for 3.5 s: note when each position reached the observer
        let mut got: Vec<(f64, f32)> = Vec::new();
        while ts.seconds() < t0 + 3.5 {
            ts.step();
            let all = positions_of(&ts, near, mark, RUNNER);
            for p in &all[got.len()..] {
                got.push((ts.seconds() - t0, p.y));
            }
        }
        // the MoveToState's own, then one a second as the body runs on
        assert!(got.len() >= 4, "{got:?}");
        assert!(
            (got[0].1 - start().position_y).abs() < 0.01,
            "the MoveToState's own: {got:?}"
        );
        for w in got.windows(2) {
            let ((ta, ya), (tb, yb)) = (w[0], w[1]);
            assert!((0.95..=1.1).contains(&(tb - ta)), "a second apart: {got:?}");
            #[allow(clippy::cast_possible_truncation)]
            let ran = RUN_SPEED * (tb - ta) as f32;
            assert!((yb - ya - ran).abs() < 0.5, "run on: {got:?}");
        }
        // the player itself gets them twice as often
        let own = positions_of(&ts, runner, own, RUNNER);
        assert!(own.len() >= 2 * (got.len() - 1), "{own:?} against {got:?}");
    }

    #[test]
    fn a_player_standing_still_sends_no_heartbeat() {
        let (mut ts, runner, near) = pair();
        ts.send_game_action(runner, &move_to_state(&start(), true, false));
        ts.advance(1.5);
        let stop = body(&ts);
        ts.send_game_action(runner, &move_to_state(&stop, false, false));
        ts.advance(1.5);

        let mark = ts.received_raw(near).len();
        ts.advance(3.0);
        assert_eq!(positions_of(&ts, near, mark, RUNNER), Vec::new());
    }

    #[test]
    fn with_its_option_on_the_player_gets_where_the_server_has_moved_it_every_half_second() {
        let (mut ts, runner, _near) = pair();
        set_option(&mut ts, "player_own_position_heartbeat", true);
        ts.send_game_action(runner, &move_to_state(&start(), true, false));
        ts.advance(0.1);
        let own = ts.received_raw(runner).len();
        ts.advance(2.05);
        let got = positions_of(&ts, runner, own, RUNNER);
        assert_eq!(got.len(), 4, "{got:?}");
        for w in got.windows(2) {
            assert!(w[1].y > w[0].y, "it runs on: {got:?}");
        }
    }

    /// A retail client stops its player after 50 m of travel without a position of it from the
    /// server. On the server's defaults, a player running 60 m north across open land, its client
    /// reporting each second, is sent its own position at least every half second of server time
    /// (to the tick) while it runs, none of them sending it back.
    #[test]
    fn by_default_a_player_running_60_m_gets_its_own_position_every_half_second() {
        let (mut ts, clients) = world(&[("runner", RUNNER, start())]);
        let runner = clients[0];
        let own = ts.received_raw(runner).len();
        ts.send_game_action(runner, &move_to_state(&start(), true, false));
        let t0 = ts.seconds();

        // note when each of its own positions reached the player
        let mut got: Vec<(f64, Received)> = Vec::new();
        let mut reported = 0.0_f32;
        while body(&ts).position_y < start().position_y + 60.0 {
            assert!(ts.seconds() - t0 < 10.0, "it runs 60 m: {got:?}");
            ts.step();
            #[allow(clippy::cast_possible_truncation)]
            let now = (ts.seconds() - t0) as f32;
            if now >= reported + 1.0 {
                reported += 1.0;
                ts.send_game_action(runner, &report(&ahead(&start(), reported), 0));
            }
            let all = positions_of(&ts, runner, own, RUNNER);
            for p in &all[got.len()..] {
                got.push((ts.seconds() - t0, *p));
            }
        }
        let end = ts.seconds() - t0;

        let tick = empyrean_testkit::TestServer::TICK.as_secs_f64();
        let times: Vec<f64> = std::iter::once(0.0)
            .chain(got.iter().map(|g| g.0))
            .chain(std::iter::once(end))
            .collect();
        for w in times.windows(2) {
            assert!(
                w[1] - w[0] <= 0.5 + tick + 1e-6,
                "a gap of {:.3} s at {:.3} s: {got:?}",
                w[1] - w[0],
                w[0]
            );
        }
        assert!(
            got.iter().all(|g| g.1.force == 0),
            "never sent back: {got:?}"
        );
        for w in got.windows(2) {
            assert!(w[1].1.y > w[0].1.y, "it runs on: {got:?}");
        }
    }

    /// A static pillar 1.5 m wide (3 m across) standing at `at`.
    fn pillar(ts: &mut TestServer, at: &Position) -> dereth_physics::PhysHandle {
        ball(ts, at, 1.5, false)
    }

    /// A ball of radius `r` resting on the ground at `at`: a `creature`'s body, or a static one.
    fn ball(
        ts: &mut TestServer,
        at: &Position,
        r: f32,
        creature: bool,
    ) -> dereth_physics::PhysHandle {
        const PILLAR: u32 = 0x0200_1001;
        phys_ext::register_setup(
            &mut ts.world,
            PILLAR,
            dereth_physics::SetupGeometry {
                spheres: vec![dereth_physics::geom::Sphere::new(
                    dereth_primitives::Vec3::new(0.0, 0.0, r),
                    r,
                )],
                sorting_sphere: dereth_physics::geom::Sphere::new(
                    dereth_primitives::Vec3::new(0.0, 0.0, r),
                    r + 0.5,
                ),
                radius: r,
                height: r * 2.0,
                ..dereth_physics::SetupGeometry::default()
            },
        );
        let h = phys_ext::make_object(&mut ts.world, PILLAR, 0x7000_0001, creature);
        assert!(phys_ext::enter_world(
            &mut ts.world,
            h,
            &phys_ext::to_physics_position(at)
        ));
        h
    }

    /// A creature as wide as a [`pillar`], standing at `at` and never moving.
    fn wide_creature(ts: &mut TestServer, at: &Position) {
        creature_of(ts, at, 1.5);
    }

    /// A creature of radius `r` standing at `at` and never moving.
    fn creature_of(ts: &mut TestServer, at: &Position, r: f32) {
        let h = ball(ts, at, r, true);
        phys_ext::set_weenie_obj(
            &mut ts.world,
            h,
            empyrean_world::physics::weenie_object::WeenieObject {
                is_creature: true,
                ..Default::default()
            },
        );
    }

    /// The runner standing at `start()` with a pillar 4 m to its east; it reports 8 m east, past
    /// the pillar. The motion correction is on. Answers the server and the runner's client.
    fn report_past_a_pillar() -> (TestServer, ClientId, ClientId) {
        let (mut ts, runner, near) = corrected_pair();
        pillar(&mut ts, &east(&start(), 4.0));
        ts.advance(0.5);
        (ts, runner, near)
    }

    #[test]
    fn a_report_the_sweep_cannot_reach_sends_the_player_back_to_where_the_sweep_stopped() {
        let (mut ts, runner, near) = report_past_a_pillar();
        let own = ts.received_raw(runner).len();
        let mark = ts.received_raw(near).len();
        let claimed = east(&start(), 8.0);
        ts.send_game_action(runner, &report(&claimed, 0));
        ts.advance(0.6);

        // the held body's own position may reach the player on its heartbeat first
        let got = positions_of(&ts, runner, own, RUNNER);
        let back: Vec<_> = got.iter().filter(|p| p.force != 0).collect();
        assert_eq!(back.len(), 1, "{got:?}");
        assert_eq!(back[0].force, 1, "a new force stamp");
        assert!(
            got.iter().all(|p| (p.x - back[0].x).abs() < 0.01),
            "only where the sweep stopped: {got:?}"
        );
        // stopped short of the pillar (its 1.5 m and the body's half meter), on the way east
        let x = back[0].x - start().position_x;
        assert!((1.0..2.1).contains(&x), "where the sweep stopped: {back:?}");
        assert!(
            (body(&ts).position_x - back[0].x).abs() < 0.01,
            "the body stays there"
        );
        assert!((location(&ts).position_x - back[0].x).abs() < 0.01);
        // the held body may reach them on its heartbeat first
        assert_eq!(
            positions_of(&ts, near, mark, RUNNER)
                .last()
                .map(|p| p.force),
            Some(1),
            "the players around see it go back"
        );
    }

    /// The runner standing at `start()` on open land, its body left with `edit` from earlier steps,
    /// reporting 6 m north: the report is taken.
    fn a_clear_report_is_taken_whatever_the_body_was_left_with(
        edit: impl Fn(&mut dereth_physics::PhysicsObj),
    ) {
        let (mut ts, runner, _near) = corrected_pair();
        ts.advance(0.5);
        let own = ts.received_raw(runner).len();
        let h = phys_ext::physics_obj(&ts.world, ObjectGuid::new(RUNNER)).expect("a body");
        if let Some(o) = ts.world.physics.get_mut(h) {
            edit(o);
        }
        let mut north = start();
        north.position_y += 6.0;
        ts.send_game_action(runner, &report(&north, 0));
        ts.advance(0.6);
        assert!(!sent_back(&ts, runner, own), "not sent back");
        assert!((body(&ts).position_y - north.position_y).abs() < 0.01);
    }

    #[test]
    fn a_sweep_is_not_held_by_a_wall_the_body_slid_along_before() {
        // facing north into a wall it left behind
        a_clear_report_is_taken_whatever_the_body_was_left_with(|o| {
            o.sliding_normal = dereth_primitives::Vec3::new(0.0, -1.0, 0.0);
            o.transient_state.set_sliding(true);
        });
    }

    #[test]
    fn a_report_taken_puts_the_body_on_the_ground_where_it_is_now() {
        let (mut ts, runner, _near) = corrected_pair();
        ts.advance(0.5);
        let h = phys_ext::physics_obj(&ts.world, ObjectGuid::new(RUNNER)).expect("a body");
        // a slope the body stood on somewhere else
        if let Some(o) = ts.world.physics.get_mut(h) {
            o.contact_plane = dereth_primitives::shape::Plane {
                normal: dereth_primitives::Vec3::new(0.0, 0.5, 0.866),
                d: -40.0,
            };
        }
        let mut north = start();
        north.position_y += 3.0;
        ts.send_game_action(runner, &report(&north, 0));
        ts.advance(0.6);
        let o = ts.world.physics.get(h).expect("the body");
        assert!(
            (o.contact_plane.normal.z - 1.0).abs() < 1e-3,
            "the flat land under it: {:?}",
            o.contact_plane
        );
        let under = o.contact_plane.normal.dot(o.position.frame.origin) + o.contact_plane.d;
        assert!(under.abs() < 0.1, "through its feet: {under}");
    }

    #[test]
    fn a_body_in_the_air_takes_the_report_unswept() {
        let (mut ts, runner, _near) = report_past_a_pillar();
        let own = ts.received_raw(runner).len();
        // the body 3 m up, falling
        let h = phys_ext::physics_obj(&ts.world, ObjectGuid::new(RUNNER)).expect("a body");
        let mut up = start();
        up.position_z += 3.0;
        assert!(phys_ext::set_position(
            &mut ts.world,
            h,
            &phys_ext::to_physics_position(&up)
        ));
        if let Some(o) = ts.world.physics.get_mut(h) {
            o.transient_state.set_contact(false);
            o.set_on_walkable(false);
        }
        ts.send_game_action(runner, &report(&east(&start(), 8.0), 0));
        ts.advance(0.6);
        assert!(!sent_back(&ts, runner, own), "not sent back");
    }

    /// The client turned off before the pillar; the body, whose last keys ran it north, stands
    /// where the pillar is between it and the report.
    #[test]
    fn a_report_reached_from_the_last_one_is_taken_though_the_body_ran_on_past_the_turn() {
        let (mut ts, runner, _near) = report_past_a_pillar();
        let own = ts.received_raw(runner).len();
        ts.send_game_action(runner, &move_to_state(&start(), true, false));
        while body(&ts).position_y < start().position_y + 6.0 {
            ts.step();
        }
        let mut turned = east(&start(), 8.0);
        turned.position_y -= 6.0;
        ts.send_game_action(runner, &report(&turned, 0));
        ts.advance(0.1);
        assert!(
            location(&ts).distance_to(&turned) < 0.01,
            "the report is taken: {:?}",
            location(&ts)
        );
        ts.advance(0.6);
        assert!(!sent_back(&ts, runner, own), "not sent back");
    }

    #[test]
    fn the_sweep_comes_half_a_second_after_the_report() {
        let (mut ts, runner, _near) = report_past_a_pillar();
        // long after any earlier sweep
        ts.advance(2.0);
        let own = ts.received_raw(runner).len();
        ts.send_game_action(runner, &report(&east(&start(), 8.0), 0));
        ts.advance(0.3);
        assert!(!sent_back(&ts, runner, own), "not yet");
        ts.advance(0.3);
        assert!(sent_back(&ts, runner, own), "half a second on");
    }

    #[test]
    fn a_report_the_sweep_reaches_is_taken_with_nothing_sent_to_the_player() {
        let (mut ts, runner, _near) = report_past_a_pillar();
        // the player's own heartbeat off, which would send it where its body is now
        set_option(&mut ts, "player_own_position_heartbeat", false);
        let own = ts.received_raw(runner).len();
        // north, clear of the pillar
        let mut claimed = start();
        claimed.position_y += 6.0;
        ts.send_game_action(runner, &report(&claimed, 0));
        ts.advance(0.6);
        assert!((body(&ts).position_y - claimed.position_y).abs() < 0.01);
        assert!((location(&ts).position_y - claimed.position_y).abs() < 0.01);
        assert_eq!(
            positions_of(&ts, runner, own, RUNNER),
            Vec::new(),
            "nothing to the player"
        );
    }

    #[test]
    fn a_turn_in_place_is_taken() {
        let (mut ts, runner, _near) = report_past_a_pillar();
        let own = ts.received_raw(runner).len();
        let turned = facing(start(), false);
        ts.send_game_action(runner, &report(&turned, 0));
        ts.advance(0.6);
        assert_eq!(
            location(&ts).rotation(),
            turned.rotation(),
            "facing the new way"
        );
        assert!(!sent_back(&ts, runner, own));
    }

    #[test]
    fn a_report_far_across_open_land_is_taken_however_far() {
        let (mut ts, runner, _near) = corrected_pair();
        ts.send_game_action(runner, &move_to_state(&start(), true, false));
        ts.advance(1.0);

        let own = ts.received_raw(runner).len();
        let claimed = east(&body(&ts), 60.0);
        ts.send_game_action(runner, &report(&claimed, 0));
        ts.advance(0.6);
        assert!((body(&ts).position_x - claimed.position_x).abs() < 0.01);
        assert!(!sent_back(&ts, runner, own));
    }

    /// A running body blocked head-on by something in its path, then put past it by an accepted
    /// report, runs on from there with no new keys. It had stood at each report until new keys,
    /// still pressing against what had blocked it and with no velocity to step by, its reports'
    /// lead growing until the client was pulled back.
    #[test]
    fn a_running_body_blocked_and_then_put_past_the_block_runs_on() {
        // a pillar 1.5 m wide stands 4 m ahead of the runner
        let ahead = facing(outdoor(HOME, 50.0, 34.5, 20.0), true);
        let (mut ts, clients) = world(&[("runner", RUNNER, start())]);
        let runner = clients[0];
        pillar(&mut ts, &ahead);
        ts.send_game_action(runner, &move_to_state(&start(), true, false));
        ts.advance(1.0);
        let blocked = body(&ts);
        assert!(
            blocked.position_y < ahead.position_y - 0.5,
            "held short of the pillar: {blocked:?}"
        );
        ts.advance(0.5);
        assert!(
            (body(&ts).position_y - blocked.position_y).abs() < 0.05,
            "still held: {:?}",
            body(&ts)
        );

        // the client slid aside: its report beside the pillar, which the sweep reaches, is taken
        let past = facing(outdoor(HOME, 53.0, 31.5, 20.0), true);
        ts.send_game_action(runner, &report(&past, 0));
        let taken_at = ts.seconds();
        ts.run_until(1.0, |ts| {
            (body(ts).position_x - past.position_x).abs() < 0.01
        });
        ts.advance(0.1 - (ts.seconds() - taken_at).min(0.1));
        let taken = body(&ts).position_y - past.position_y;
        assert!(
            (body(&ts).position_x - past.position_x).abs() < 0.01 && (0.0..1.0).contains(&taken),
            "taken: {:?}",
            body(&ts)
        );
        ts.advance(1.0);
        let ran = body(&ts).position_y - past.position_y;
        assert!(
            ran > RUN_SPEED * 0.7,
            "runs on from the report: {ran} m in 1 s"
        );
    }

    #[test]
    fn reports_sent_before_the_client_took_the_forced_position_are_ignored() {
        let (mut ts, runner, _near) = report_past_a_pillar();
        ts.send_game_action(runner, &report(&east(&start(), 8.0), 0));
        ts.advance(0.6);
        let forced_x = body(&ts).position_x;
        assert!(forced_x - start().position_x < 2.1, "sent back");

        // one more from the client's old spot with the old stamp: ignored
        let own = ts.received_raw(runner).len();
        ts.send_game_action(runner, &report(&east(&start(), 8.5), 0));
        ts.advance(0.6);
        assert_eq!(positions_of(&ts, runner, own, RUNNER), Vec::new());
        assert!((body(&ts).position_x - forced_x).abs() < 0.01);

        // the client where it was sent, with the new stamp: taken
        let mut at = body(&ts);
        at.position_y += 0.3;
        ts.send_game_action(runner, &report(&at, 1));
        ts.advance(0.6);
        assert!((body(&ts).position_y - at.position_y).abs() < 0.01);
    }

    #[test]
    fn by_default_a_report_the_sweep_cannot_reach_sends_the_player_back() {
        let (mut ts, runner, _near) = pair();
        pillar(&mut ts, &east(&start(), 4.0));
        ts.advance(0.5);

        let own = ts.received_raw(runner).len();
        ts.send_game_action(runner, &report(&east(&start(), 8.0), 0));
        ts.advance(0.6);
        assert!(sent_back(&ts, runner, own), "sent back");
        assert!(
            body(&ts).position_x - start().position_x < 4.0,
            "held short of the pillar"
        );
    }

    #[test]
    fn with_the_correction_off_a_report_the_sweep_cannot_reach_is_taken_and_heartbeats_go_on() {
        let (mut ts, runner, near) = pair();
        set_option(&mut ts, CORRECTION, false);
        pillar(&mut ts, &east(&start(), 4.0));
        ts.advance(0.5);

        let own = ts.received_raw(runner).len();
        let claimed = east(&start(), 8.0);
        ts.send_game_action(runner, &report(&claimed, 0));
        ts.advance(0.6);
        assert!(!sent_back(&ts, runner, own), "not sent back");
        assert!((body(&ts).position_x - claimed.position_x).abs() < 0.01);
        assert!((location(&ts).position_x - claimed.position_x).abs() < 0.01);

        ts.send_game_action(runner, &move_to_state(&claimed, true, false));
        ts.advance(0.1);
        let mark = ts.received_raw(near).len();
        ts.advance(1.5);
        assert!(
            !positions_of(&ts, near, mark, RUNNER).is_empty(),
            "the heartbeat goes on"
        );
    }

    #[test]
    fn with_server_movement_off_nobody_is_brought_back_or_sent_a_heartbeat() {
        let (mut ts, runner, near) = pair();
        set_option(&mut ts, "player_server_movement", false);
        ts.send_game_action(runner, &move_to_state(&start(), true, false));
        ts.advance(0.1);
        let own = ts.received_raw(runner).len();
        let mark = ts.received_raw(near).len();
        ts.advance(2.5);
        assert_eq!(
            positions_of(&ts, near, mark, RUNNER),
            Vec::new(),
            "no heartbeat"
        );

        let claimed = east(&start(), 17.0);
        ts.send_game_action(runner, &report(&claimed, 0));
        ts.advance(0.1);
        let got = positions_of(&ts, runner, own, RUNNER);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].force, got[0].x), (0, claimed.position_x));
    }

    #[test]
    fn a_report_that_is_not_a_number_is_ignored_and_a_blocked_report_after_it_still_sends_back() {
        let (mut ts, runner, near) = report_past_a_pillar();
        let own = ts.received_raw(runner).len();
        let mark = ts.received_raw(near).len();
        let mut bad = east(&start(), 1.0);
        bad.position_x = f32::NAN;
        ts.send_game_action(runner, &report(&bad, 0));
        ts.advance(0.6);
        assert_eq!(
            positions_of(&ts, runner, own, RUNNER),
            Vec::new(),
            "not taken"
        );
        assert!(positions_of(&ts, near, mark, RUNNER)
            .iter()
            .all(|p| p.x.is_finite()));
        assert!(location(&ts).position_x.is_finite() && body(&ts).position_x.is_finite());

        ts.send_game_action(runner, &report(&east(&start(), 8.0), 0));
        ts.advance(0.6);
        assert!(sent_back(&ts, runner, own), "sent back");
    }

    #[test]
    fn a_move_to_state_that_is_not_a_number_is_ignored() {
        let (mut ts, runner, near) = pair();
        let mark = ts.received_raw(near).len();
        let mut bad = start();
        bad.position_y = f32::INFINITY;
        ts.send_game_action(runner, &move_to_state(&bad, true, false));
        ts.advance(1.5);
        assert!(
            !ts.received_raw(near)[mark..]
                .iter()
                .any(|m| m.opcode == 0xF74C && m.body[0..4] == RUNNER.to_le_bytes()),
            "no motion goes out"
        );
        assert!((body(&ts).position_y - start().position_y).abs() < 0.01);
    }

    /// Flat land over the fixture's landblocks and the row north of them.
    fn with_north_row(ts: &mut TestServer) {
        let mut blocks: Vec<dereth_primitives::LandblockId> = BLOCKS
            .iter()
            .copied()
            .map(dereth_primitives::LandblockId)
            .collect();
        blocks.extend([0xA8B6, 0xA9B6, 0xAAB6].map(dereth_primitives::LandblockId));
        let land = empyrean_dat::physics::flat_land_source(&blocks, 10);
        phys_ext::use_land_source(&mut ts.world, Arc::new(land));
        phys_ext::register_setup(
            &mut ts.world,
            empyrean_testkit::land::TEST_SETUP,
            empyrean_testkit::land::test_setup_geometry(),
        );
    }

    #[test]
    fn a_client_that_falls_silent_mid_run_is_followed_into_the_next_landblock() {
        // from near the north edge of HOME, north into the next landblock
        let from = facing(outdoor(HOME, 50.0, 180.0, 20.0), true);
        let (mut ts, clients) = world_with(
            &[
                ("runner", RUNNER, from),
                // two landblocks north of HOME, next to the one the runner enters
                ("north", NEAR, outdoor(0xA9B6, 50.0, 20.0, 20.0)),
                // the landblock south of HOME: two from the one the runner enters
                ("south", OTHER, outdoor(0xA9B3, 50.0, 100.0, 20.0)),
            ],
            with_north_row,
        );
        let [runner, north, south] = clients[..] else {
            unreachable!()
        };
        let marks = [north, south].map(|id| ts.received_raw(id).len());

        // the run starts, then the client says nothing more
        ts.send_game_action(runner, &move_to_state(&from, true, false));
        ts.advance(10.0);

        let ran = body(&ts);
        assert_eq!(
            ran.cell() >> 16,
            0xA9B5,
            "the body ran into the next landblock"
        );
        assert!(ran.position_y > 50.0, "{ran:?}");
        assert!(
            location(&ts).cell() >> 16 == 0xA9B5
                && location(&ts).distance_to(&ran) < RUN_SPEED * 1.1,
            "the location follows it, a heartbeat behind at most: {:?}",
            location(&ts)
        );
        assert_eq!(
            ts.world
                .objects
                .get(ObjectGuid::new(RUNNER))
                .and_then(|o| o.current_landblock)
                .map(|b| b.landblock()),
            Some(0xA9B5),
            "and so does its landblock"
        );
        let in_next = |p: &Received| p.cell >> 16 == 0xA9B5;
        assert!(
            positions_of(&ts, north, marks[0], RUNNER)
                .iter()
                .any(in_next),
            "the observer beside the new landblock gets its positions"
        );
        // the first position in the new landblock may go out before it moves there
        let late: Vec<Received> = positions_of(&ts, south, marks[1], RUNNER)
            .into_iter()
            .filter(|p| in_next(p) && p.y > 9.0)
            .collect();
        assert_eq!(late, Vec::new(), "nothing reaches two landblocks back");
    }

    #[test]
    fn a_running_report_still_on_the_way_at_a_teleport_does_not_restart_the_runner_at_arrival() {
        let dest = facing(outdoor(FAR_BLOCK, 50.0, 60.0, 20.0), true);
        let (mut ts, clients) = world(&[
            ("runner", RUNNER, start()),
            ("watcher", NEAR, outdoor(FAR_BLOCK, 70.0, 60.0, 20.0)),
        ]);
        let runner = clients[0];
        let running = move_to_state(&start(), true, false);
        ts.send_game_action(runner, &running);
        ts.advance(0.5);
        empyrean_world::world_objects::player_location::teleport(
            &mut ts.world,
            ObjectGuid::new(RUNNER),
            &dest,
            false,
        );
        // In flight from the old landblock. No more keys at arrival.
        ts.send_game_action(runner, &running);
        ts.advance(3.0);
        ts.send_game_action(runner, &CharacterLoginCompleteNotification);
        ts.advance(3.0);
        assert!(
            body(&ts).distance_to(&dest) < 0.1,
            "stood at {dest:?}, now {:?}",
            body(&ts)
        );
        ts.send_game_action(runner, &move_to_state(&dest, true, false));
        ts.advance(1.);
        assert!(
            body(&ts).distance_to(&dest) > 2.,
            "fresh movement after arrival"
        );
    }

    #[test]
    fn a_teleport_taken_while_running_leaves_the_body_standing_at_the_destination() {
        let dest = facing(outdoor(FAR_BLOCK, 50.0, 60.0, 20.0), true);
        let (mut ts, clients) = world(&[
            ("runner", RUNNER, start()),
            // 20 m east of the destination
            ("watcher", NEAR, outdoor(FAR_BLOCK, 70.0, 60.0, 20.0)),
        ]);
        let [runner, watcher] = clients[..] else {
            unreachable!()
        };
        ts.send_game_action(runner, &move_to_state(&start(), true, false));
        ts.advance(0.5);

        empyrean_world::world_objects::player_location::teleport(
            &mut ts.world,
            ObjectGuid::new(RUNNER),
            &dest,
            false,
        );
        ts.advance(3.0);
        ts.send_game_action(runner, &CharacterLoginCompleteNotification);
        let own = ts.received_raw(runner).len();
        let mark = ts.received_raw(watcher).len();
        // the client stands at the destination and says nothing for 3 s
        ts.advance(3.0);
        assert!(
            body(&ts).distance_to(&dest) < 0.1,
            "the body waits: {:?}",
            body(&ts)
        );
        let seen = positions_of(&ts, watcher, mark, RUNNER);
        assert!(
            seen.iter().all(|p| (p.y - dest.position_y).abs() < 0.1),
            "nobody sees it run off: {seen:?}"
        );

        // then it takes a step
        let mut step = dest;
        step.position_y += 0.5;
        ts.send_game_action(runner, &report(&step, 0));
        ts.advance(0.2);
        assert!(!sent_back(&ts, runner, own), "not sent back");
    }

    /// Sends the runner to `dest`; its client leaves portal space 3 s later. Answers what the
    /// client was told and what the players around were.
    fn sent_to(ts: &mut TestServer, clients: &[ClientId], dest: &Position) -> [Received; 2] {
        let marks = [0, 1].map(|i: usize| ts.received_raw(clients[i]).len());
        empyrean_world::world_objects::player_location::teleport(
            &mut ts.world,
            ObjectGuid::new(RUNNER),
            dest,
            false,
        );
        ts.advance(3.0);
        ts.send_game_action(clients[0], &CharacterLoginCompleteNotification);
        ts.advance(1.0);
        [0, 1].map(|i| {
            *positions_of(ts, clients[i], marks[i], RUNNER)
                .first()
                .expect("told of the arrival")
        })
    }

    /// `p` on the far landblock, facing north.
    fn there(p: &Received) -> Position {
        facing(outdoor(FAR_BLOCK, p.x, p.y, p.z), true)
    }

    /// The runner at `start()`, and a watcher 20 m east of [`arrival`].
    fn far_pair() -> (TestServer, Vec<ClientId>) {
        world(&[
            ("runner", RUNNER, start()),
            ("watcher", NEAR, outdoor(FAR_BLOCK, 70.0, 60.0, 20.0)),
        ])
    }

    fn arrival() -> Position {
        facing(outdoor(FAR_BLOCK, 50.0, 60.0, 20.0), true)
    }

    #[test]
    fn a_player_sent_where_a_creature_stands_is_told_the_free_place_its_body_was_given() {
        let (mut ts, clients) = far_pair();
        // 1.2 m north of the spot, its shape reaching over it
        let mut north = arrival();
        north.position_y += 1.2;
        wide_creature(&mut ts, &north);
        let runner = clients[0];
        let own = ts.received_raw(runner).len();
        let [told, seen] = sent_to(&mut ts, &clients, &arrival());

        let (dx, dy) = (told.x - 50.0, told.y - 60.0);
        let aside = empyrean_common::math::hypotf(dx, dy);
        assert!((0.3..4.05).contains(&aside), "beside the spot: {told:?}");
        assert!(
            empyrean_common::math::hypotf(told.x - north.position_x, told.y - north.position_y)
                > 1.9,
            "clear of the creature: {told:?}"
        );
        assert!(
            (told.z - 20.005).abs() < 0.001,
            "5 mm over the ground, as every arrival: {told:?}"
        );
        assert_eq!((seen.x, seen.y, seen.z), (told.x, told.y, told.z));
        let mut told = there(&told);
        assert!(body(&ts).distance_to(&told) < 0.01, "{:?}", body(&ts));
        assert!(location(&ts).distance_to(&told) < 0.01);

        // its client stands where it was told, comes to rest on the ground, and walks off away from
        // the creature
        told.position_z = 20.0;
        ts.send_game_action(runner, &report(&told, 0));
        ts.advance(1.0);
        for step in 1_u8..=6 {
            let mut at = told;
            at.position_x += dx / aside * 0.3 * f32::from(step);
            at.position_y += dy / aside * 0.3 * f32::from(step);
            ts.send_game_action(runner, &report(&at, 0));
            ts.advance(0.5);
            assert!(body(&ts).distance_to(&at) < 0.1, "step {step}: {at:?}");
        }
        // and the creature is as solid to it as to anyone
        assert!(!sent_back(&ts, runner, own), "never sent back");
        ts.send_game_action(runner, &report(&north, 0));
        ts.advance(1.0);
        assert!(sent_back(&ts, runner, own), "not into it");
    }

    /// The runner put by the console at the spot of `arrival()`, `said` after the place; where its
    /// body is then, and the direction in which it looks.
    fn put_by_the_console(
        ts: &mut TestServer,
        client: ClientId,
        said: &[&str],
    ) -> (Position, Vec3) {
        let spot = arrival();
        let cell = format!("0x{:08X}", spot.cell());
        let [x, y, z] = [spot.position_x, spot.position_y, spot.position_z].map(|v| v.to_string());
        let words = [cell.as_str(), &x, &y, &z]
            .into_iter()
            .chain(said.iter().copied());
        let words: Vec<String> = words.map(str::to_owned).collect();
        empyrean_command::empyrean::playtest_character::teleloc(&mut ts.world, "runner", &words)
            .expect("in the world");
        ts.advance(3.0);
        ts.send_game_action(client, &CharacterLoginCompleteNotification);
        ts.advance(1.0);
        let at = body(ts);
        let frame = phys_ext::to_physics_position(&at).frame;
        let heading = dereth_primitives::frame::get_heading(&frame).to_radians();
        let (east, north) = (
            empyrean_common::math::sinf(heading),
            empyrean_common::math::cosf(heading),
        );
        (at, Vec3::new(east, north, 0.0))
    }

    #[test]
    fn the_console_puts_a_character_beside_what_stands_there_and_facing_it() {
        for said in [&[][..], &["1", "0", "0", "0"]] {
            let (mut ts, clients) = far_pair();
            let mut there = arrival();
            // Off the spot, so that the free place is south-east of it.
            there.position_x -= 0.3;
            there.position_y += 0.3;
            wide_creature(&mut ts, &there);
            let (at, looks) = put_by_the_console(&mut ts, clients[0], said);
            let (dx, dy) = (50.0 - at.position_x, 60.0 - at.position_y);
            let far = empyrean_common::math::hypotf(dx, dy);
            assert!((0.3..4.05).contains(&far), "beside it: {at:?}");
            let ahead = (looks.x * dx + looks.y * dy) / far;
            // A heading that is said is kept.
            assert_eq!(ahead > 0.999, said.is_empty(), "{at:?} looks {looks:?}");
        }
    }

    fn creature(class: u32, name: &str) -> Weenie {
        Weenie::new(class, name, WeenieType::Creature)
            .with_did(PropertyDataId::CombatTable, 0x3000_0000)
            .with_did(PropertyDataId::Setup, empyrean_testkit::land::TEST_SETUP)
    }

    /// A landblock with a creature of `class` on the spot of `arrival()`: its own, or brought there
    /// by a generator that stands elsewhere. The world has a guard, of class 2, and no class 4.
    fn guarded(class: u32, is_brought: bool) -> MemContent {
        guarded_at(&arrival(), class, is_brought)
    }

    /// [`guarded`], with the creature on `spot`.
    fn guarded_at(spot: &Position, class: u32, is_brought: bool) -> MemContent {
        use empyrean_content::models::world::{
            LandblockInstance, LandblockInstanceLink, WeeniePropertiesGenerator,
        };
        use empyrean_entity::enums::{PropertyFloat, PropertyInt};
        const GUARD: u32 = 0x72B2_C001;
        const BRINGS: u32 = 0x72B2_C002;
        let at = [spot.position_x, spot.position_y, spot.position_z];
        let mut generator = Weenie::new(3, "generator", WeenieType::Generic)
            .with_did(PropertyDataId::Setup, empyrean_testkit::land::TEST_SETUP)
            .with_int(PropertyInt::InitGeneratedObjects, 1)
            .with_int(PropertyInt::MaxGeneratedObjects, 1)
            .with_float(PropertyFloat::RegenerationInterval, 1.0);
        // What the links are to be made like, itself nothing.
        generator.weenie_properties_generator = vec![WeeniePropertiesGenerator {
            id: 1,
            object_id: 3,
            probability: -1.0,
            weenie_class_id: 3666,
            init_create: 1,
            max_create: 1,
            where_create: empyrean_entity::enums::RegenLocationType::Specific.bits(),
            ..Default::default()
        }];
        let mut guard = LandblockInstance::new(GUARD, class, spot.cell(), at);
        guard.is_link_child = is_brought;
        let content = MemContent::new()
            .weenie(creature(1, "human"))
            .weenie(creature(2, "guard"))
            .weenie(generator)
            .landblock_instance(guard);
        if !is_brought {
            return content;
        }
        let mut brings = LandblockInstance::new(BRINGS, 3, spot.cell(), [60.0, 70.0, 20.0]);
        brings.landblock_instance_link.push(LandblockInstanceLink {
            id: 1,
            parent_guid: BRINGS,
            child_guid: GUARD,
            ..Default::default()
        });
        content.landblock_instance(brings)
    }

    /// Where the creature of `class` in the landblock of `arrival()` is.
    fn creature_there(ts: &TestServer, class: u32) -> Position {
        let landblocks = &ts.world.landblock_manager.landblocks;
        let landblock = landblocks.get(arrival().landblock_id()).expect("loaded");
        let mut there = landblock
            .world_object_guids()
            .filter_map(|&guid| ts.world.objects.get(guid));
        let one = there.find(|o| o.biota.weenie_class_id == class);
        one.expect("there").location().expect("a location")
    }

    #[test]
    fn who_belongs_on_the_spot_has_it_when_the_console_puts_the_first_character_there() {
        for is_brought in [false, true] {
            let (mut ts, clients) = world(&[("runner", RUNNER, start())]);
            ts.world.content = Arc::new(guarded(2, is_brought));
            let (runner, looks) = put_by_the_console(&mut ts, clients[0], &[]);
            let guard = creature_there(&ts, 2);
            assert!(guard.distance_to(&arrival()) < 0.1, "{guard:?}");
            let (dx, dy) = (50.0 - runner.position_x, 60.0 - runner.position_y);
            let far = empyrean_common::math::hypotf(dx, dy);
            assert!((0.3..4.05).contains(&far), "beside it: {runner:?}");
            assert!((looks.x * dx + looks.y * dy) / far > 0.999, "{runner:?}");
        }
    }

    #[test]
    fn who_came_after_the_character_and_was_set_down_beside_it_is_faced() {
        for is_brought in [false, true] {
            let (mut ts, clients) = world(&[("runner", RUNNER, start())]);
            // A little south-east of the spot, so that the free place north of it, where the guard
            // comes to stand, isn't where the character looks anyway.
            let mut belongs = arrival();
            belongs.position_x += 0.35;
            belongs.position_y -= 0.35;
            ts.world.content = Arc::new(guarded_at(&belongs, 2, is_brought));
            // Not as the console does it: the character has the spot before the guard comes.
            empyrean_world::world_objects::player_location::teleport(
                &mut ts.world,
                ObjectGuid::new(RUNNER),
                &arrival(),
                false,
            );
            ts.advance(3.0);
            ts.send_game_action(clients[0], &CharacterLoginCompleteNotification);
            ts.advance(3.0);
            let (at, looks) = put_by_the_console(&mut ts, clients[0], &[]);
            let guard = creature_there(&ts, 2);
            assert!(guard.distance_to(&belongs) > 0.3, "moved aside: {guard:?}");
            let (dx, dy) = (
                guard.position_x - at.position_x,
                guard.position_y - at.position_y,
            );
            let far = empyrean_common::math::hypotf(dx, dy);
            assert!(dy / far < 0.9, "not north of it: {at:?} {guard:?}");
            assert!(
                (looks.x * dx + looks.y * dy) / far > 0.999,
                "{at:?} {guard:?} {looks:?}"
            );
        }
    }

    #[test]
    fn the_console_waits_for_who_a_generator_brings_a_little_later() {
        let (mut ts, clients) = world(&[("runner", RUNNER, start())]);
        // The generator can bring nobody until the world has class 4.
        ts.world.content = Arc::new(guarded(4, true));
        let spot = arrival();
        let mut words = vec![format!("0x{:08X}", spot.cell())];
        words.extend([spot.position_x, spot.position_y, spot.position_z].map(|v| v.to_string()));
        empyrean_command::empyrean::playtest_character::teleloc(&mut ts.world, "runner", &words)
            .expect("in the world");
        ts.advance(1.5);
        assert!(
            body(&ts).distance_to(&start()) < 0.1,
            "waits: {:?}",
            body(&ts)
        );
        ts.world.content = Arc::new(guarded(4, true).weenie(creature(4, "late")));
        ts.advance(3.0);
        ts.send_game_action(clients[0], &CharacterLoginCompleteNotification);
        ts.advance(1.0);
        let far = body(&ts).distance_to(&spot);
        assert!((0.3..4.05).contains(&far), "beside it: {:?}", body(&ts));
    }

    #[test]
    fn the_console_does_not_wait_long_for_who_does_not_come() {
        let (mut ts, clients) = world(&[("runner", RUNNER, start())]);
        ts.world.content = Arc::new(guarded(4, true));
        put_by_the_console(&mut ts, clients[0], &[]);
        ts.advance(3.0);
        assert!(body(&ts).distance_to(&arrival()) < 0.1, "{:?}", body(&ts));
    }

    #[test]
    fn the_console_puts_a_character_on_a_free_spot_facing_north() {
        let (mut ts, clients) = far_pair();
        let (at, looks) = put_by_the_console(&mut ts, clients[0], &[]);
        assert!(at.distance_to(&arrival()) < 0.01, "{at:?}");
        assert!(looks.y > 0.999, "{looks:?}");
    }

    #[test]
    fn a_player_sent_to_a_free_spot_is_told_that_spot_to_the_last_digit() {
        let (mut ts, clients) = far_pair();
        let dest = facing(outdoor(FAR_BLOCK, 50.123_456, 60.654_32, 20.0), true);
        let [told, seen] = sent_to(&mut ts, &clients, &dest);
        let want = (dest.position_x, dest.position_y, 20.0 + 0.005);
        assert_eq!((told.x, told.y, told.z), want);
        assert_eq!((seen.x, seen.y, seen.z), want);
    }

    #[test]
    fn a_player_sent_onto_another_is_set_aside_only_where_the_two_can_fight() {
        for (killers, moved) in [(false, false), (true, true)] {
            let players = [("runner", RUNNER, start()), ("watcher", NEAR, arrival())];
            let (mut ts, _) = world_with(&[], |ts| {
                for (account, guid, at) in players {
                    seed_with(ts, account, guid, account, at, |b| {
                        b.set_property(PropertyDataId::MotionTable, MT);
                        if killers {
                            b.set_property(
                                PropertyInt::PlayerKillerStatus,
                                PlayerKillerStatus::PK.0.cast_signed(),
                            );
                        }
                    });
                }
            });
            let clients = players.map(|(account, guid, at)| enter(&mut ts, account, guid, at).0);
            ts.send_game_action(clients[1], &CharacterLoginCompleteNotification);
            ts.advance(1.0);
            let [told, _] = sent_to(&mut ts, &clients, &arrival());
            let aside = empyrean_common::math::hypotf(told.x - 50.0, told.y - 60.0);
            assert_eq!(aside > 0.5, moved, "killers {killers}: {told:?}");
        }
    }

    #[test]
    fn a_player_sent_where_there_is_no_room_stands_there_and_walks_out_but_not_back() {
        let (mut ts, clients) = far_pair();
        let runner = clients[0];
        let away = |west: f32| facing(outdoor(FAR_BLOCK, 50.0 - west, 60.0, 20.0), true);
        // the spot is deep inside it: nothing within 4 m is free
        creature_of(&mut ts, &arrival(), 10.0);
        let own = ts.received_raw(runner).len();
        let [told, _] = sent_to(&mut ts, &clients, &arrival());
        assert_eq!((told.x, told.y), (50.0, 60.0), "told the spot");
        assert!(
            body(&ts).distance_to(&arrival()) < 0.05,
            "the body is there too: {:?}",
            body(&ts)
        );
        ts.send_game_action(runner, &report(&there(&told), 0));
        ts.advance(1.0);
        assert!(body(&ts).distance_to(&arrival()) < 0.05, "it stands inside");

        for step in 1_u8..=24 {
            let at = away(f32::from(step) * 0.3);
            ts.send_game_action(runner, &report(&at, 0));
            ts.advance(0.5);
            assert!(!sent_back(&ts, runner, own), "sent back at step {step}");
            assert!(
                body(&ts).distance_to(&at) < 0.05,
                "the body walks along: {:?} for {at:?}",
                body(&ts)
            );
        }
        // to a player outside the creature is as solid as ever
        ts.send_game_action(runner, &report(&away(0.0), 0));
        ts.advance(1.0);
        assert!(sent_back(&ts, runner, own), "not back into it");
    }

    #[test]
    fn a_player_logging_in_where_a_creature_stands_is_told_the_free_place_its_body_was_given() {
        use dereth_protocol::objects::ItemCreateObject;
        let (mut ts, _) = world_with(
            &[("watcher", NEAR, outdoor(HOME, 70.0, 30.5, 20.0))],
            |ts| {
                seed_with(ts, "runner", RUNNER, "runner", start(), |b| {
                    b.set_property(PropertyDataId::MotionTable, MT);
                });
            },
        );
        let mut spot = start();
        spot.position_y += 1.2;
        wide_creature(&mut ts, &spot);
        let (runner, _) = log_in(&mut ts, "runner", RUNNER);
        ts.advance(1.0);
        let told = ts
            .received::<ItemCreateObject>(runner)
            .into_iter()
            .find(|c| c.0.id.0 == RUNNER)
            .expect("told of itself");
        let p = told
            .0
            .physicsdesc
            .position
            .expect("where it is")
            .frame
            .origin;
        let aside =
            empyrean_common::math::hypotf(p.x - start().position_x, p.y - start().position_y);
        assert!((0.3..4.05).contains(&aside), "beside the spot: {p:?}");
        let at = facing(outdoor(HOME, p.x, p.y, p.z), true);
        assert!(body(&ts).distance_to(&at) < 0.01, "{:?}", body(&ts));

        // its client stands there and walks off
        let own = ts.received_raw(runner).len();
        ts.send_game_action(runner, &report(&at, 0));
        ts.advance(1.0);
        let mut off = at;
        off.position_x += (p.x - start().position_x) / aside;
        off.position_y += (p.y - start().position_y) / aside;
        ts.send_game_action(runner, &report(&off, 0));
        ts.advance(1.0);
        assert!(!sent_back(&ts, runner, own), "not sent back");
        assert!(body(&ts).distance_to(&off) < 0.1);
    }

    #[test]
    fn a_player_pressed_against_a_creature_never_gets_through_it() {
        let (mut ts, runner, _near) = corrected_pair();
        wide_creature(&mut ts, &east(&start(), 4.0));
        ts.advance(0.5);
        // each time it is sent back to where it touches the creature, and claims the far side again
        for force in 0..4 {
            ts.send_game_action(runner, &report(&east(&start(), 8.0), force));
            ts.advance(1.0);
            let x = body(&ts).position_x - start().position_x;
            assert!((1.0..2.1).contains(&x), "held in front of it: {x}");
        }
    }

    #[test]
    fn a_report_while_walking_a_move_to_is_taken_wherever_it_is() {
        // a target 60 m north of the runner
        let (mut ts, clients) = world(&[
            ("runner", RUNNER, start()),
            ("target", NEAR, outdoor(HOME, 50.0, 90.5, 20.0)),
        ]);
        let runner = clients[0];
        empyrean_world::world_objects::player_move::create_move_to_chain(
            &mut ts.world,
            ObjectGuid::new(RUNNER),
            ObjectGuid::new(NEAR),
            Box::new(|_, _| {}),
            None,
            false,
        );
        ts.advance(0.5);
        assert!(
            empyrean_world::world_objects::player_move::is_player_moving_to(
                &ts.world,
                ObjectGuid::new(RUNNER)
            )
        );

        // the client, walking it, reports 20 m on from where the server has it
        let own = ts.received_raw(runner).len();
        let mut at = body(&ts);
        at.position_y += 20.0;
        ts.send_game_action(runner, &report(&facing(at, true), 0));
        ts.advance(0.1);
        assert!(!sent_back(&ts, runner, own), "not sent back");
        assert!((location(&ts).position_y - at.position_y).abs() < 0.5);
    }
}
