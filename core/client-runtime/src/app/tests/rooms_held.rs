//! Which rooms are held changes nothing an arrival does: logged in at Holtburg, portalled into the
//! Holtburg Redoubt's hall (once with its cells kept loading for a second), portalled home and
//! walked two blocks out and back, the client holding every block's rooms solid and the client
//! holding only the nearest blocks' rooms build and draw the same blocks on the same frames, stop
//! and start the world on the same frames, and put the body in the same cell at the same place on
//! every frame. Only the rooms held beyond the nearest blocks differ. And on every frame the world
//! is drawn, the blocks round the player are built with their objects and the player's room and
//! the rooms it sees are held.
//! Fixture: the retail dats' Holtburg (landblock 0xA9B4) and the Holtburg Redoubt (0x0163), a
//! body built with no device.

use dereth_client_contract::teleport::TeleportAnimState;
use dereth_client_net::client_session::SessionEvent;
use dereth_physics::LandSource as _;
use dereth_primitives::{CellId, LandblockId, ObjectId, Vec3};

use super::teleport_arrival::{
    create_player_at, create_turned_at, object_step, sim, sim_mut, teleport_coming, teleport_to,
    world_drawn, HOME, PLAYER,
};
use super::*;
use crate::sim_present::SimPresentation;

/// The Redoubt's hall, beside the dais.
pub(super) const HALL: u32 = 0x0163_0136;

/// A device-free `App` at 60 frames a second, logged in at Holtburg; `outer_rooms_solid` is the
/// arm.
pub(super) fn bring_up(outer_rooms_solid: bool) -> (App<NullShell>, NullShell) {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let mut app = App::<NullShell>::bring_up_with_store(
        Config {
            headless: true,
            frames: None,
            connect: false,
            sound: false,
            dat_dir: std::path::PathBuf::from("a directory that does not exist"),
            ..Config::default()
        },
        Some(store),
        |_| {
            let mut p = Platform::headless(64, 64);
            p.clock = Box::new(crate::platform::clock::FixedStepClock::new(1.0 / 60.0));
            Ok(p)
        },
        |_, _, _, _| Ok(Box::new(SimPresentation::new(64, 64))),
    )
    .expect("bring-up");
    let mut shell = NullShell;
    app.start_shell(&mut shell).expect("the shell starts");
    app.load_static_scene(crate::scene::SceneConfig {
        landblock: u16::try_from(HOME >> 16).expect("a landblock"),
        character: true,
        outer_rooms_solid,
        ..crate::scene::SceneConfig::default()
    })
    .expect("the world loads");
    object_step(&mut app, &mut shell, &SessionEvent::PlayerCreated(PLAYER));
    object_step(
        &mut app,
        &mut shell,
        &create_player_at(HOME, Vec3::new(96.0, 96.0, 0.0)),
    );
    (app, shell)
}

/// What one frame did, as far as an arrival and the drawing go.
#[derive(Debug, Clone, PartialEq)]
struct Tick {
    blocking: bool,
    hidden: Option<bool>,
    tunnel: bool,
    drawn: u64,
    with_objects: Vec<(i32, i32)>,
    resident: usize,
    cell: Option<CellId>,
    at: [u32; 3],
}

fn tick(app: &App<NullShell>) -> Tick {
    let ws = app.world.as_ref().expect("a world");
    let c = ws.character.as_ref().expect("a body");
    let body = c.world.get(c.handle).expect("the body");
    let o = body.position.frame.origin;
    Tick {
        blocking: app.blocking_for_cells,
        hidden: sim(app).world_hidden(),
        tunnel: app.teleport.anim.state.is_tunnel(),
        drawn: world_drawn(app),
        with_objects: sim(app).blocks_with_objects(),
        resident: sim(app).resident_blocks().count(),
        cell: body.cell,
        at: [o.x.to_bits(), o.y.to_bits(), o.z.to_bits()],
    }
}

/// **Nothing the player can see from where they stand is missing on a frame the world is drawn:**
/// every block of the window's 3x3 that the window holds is built with its objects, and the
/// player's room and every room on its list are held.
pub(super) fn nothing_near_is_missing(app: &App<NullShell>) -> Result<(), String> {
    if sim(app).world_hidden() != Some(false) || app.blocking_for_cells {
        return Ok(());
    }
    let ws = app.world.as_ref().expect("a world");
    let Some((vx, vy)) = ws.viewer_block() else {
        return Ok(());
    };
    let built = sim(app).blocks_with_objects();
    for b in sim(app).resident_blocks() {
        if (b.0 - vx).abs() <= 1 && (b.1 - vy).abs() <= 1 && !built.contains(&b) {
            return Err(format!(
                "{b:?}, one of the nearest blocks, is drawn without its objects"
            ));
        }
    }
    let c = ws.character.as_ref().expect("a body");
    let Some(cell) = c.world.get(c.handle).and_then(|b| b.cell) else {
        return Ok(());
    };
    if cell.0 & 0xFFFF < 0x100 {
        return Ok(());
    }
    let land = c.land();
    let Some(room) = land.env_cell(cell) else {
        return Err(format!("the player's room {:#010X} is not held", cell.0));
    };
    for s in &room.stab_list {
        if land.env_cell(*s).is_none() {
            return Err(format!(
                "{:#010X}, which the player's room {:#010X} sees, is not held",
                s.0, cell.0
            ));
        }
    }
    Ok(())
}

/// One arm's run: its frames' ticks, and the rooms solid at each stage's end.
fn run(outer_rooms_solid: bool) -> (Vec<Tick>, Vec<usize>) {
    let (mut app, mut shell) = bring_up(outer_rooms_solid);
    let mut ticks = Vec::new();
    let mut rooms = Vec::new();
    let frames =
        |app: &mut App<NullShell>, shell: &mut NullShell, n: u32, ticks: &mut Vec<Tick>| {
            for _ in 0..n {
                assert!(app.frame(shell));
                if let Err(e) = nothing_near_is_missing(app) {
                    panic!("arm {outer_rooms_solid}: {e}");
                }
                ticks.push(tick(app));
            }
        };
    let solid = |app: &App<NullShell>| {
        app.world
            .as_ref()
            .expect("a world")
            .character
            .as_ref()
            .expect("a body")
            .land()
            .resident_cells()
    };
    // The login, its tunnel and a second more.
    frames(&mut app, &mut shell, 600, &mut ticks);
    rooms.push(solid(&app));
    // Into the Redoubt's hall.
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(HALL, Vec3::new(48.75, -23.0, -12.0), 1),
    );
    frames(&mut app, &mut shell, 600, &mut ticks);
    rooms.push(solid(&app));
    // Home, outdoors.
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(HOME, Vec3::new(96.0, 96.0, 0.0), 2),
    );
    frames(&mut app, &mut shell, 600, &mut ticks);
    rooms.push(solid(&app));
    // Into the hall again, its cells kept loading for a second.
    sim_mut(&mut app).hold_streaming(true);
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(HALL, Vec3::new(48.75, -23.0, -12.0), 3),
    );
    frames(&mut app, &mut shell, 60, &mut ticks);
    sim_mut(&mut app).hold_streaming(false);
    frames(&mut app, &mut shell, 600, &mut ticks);
    rooms.push(solid(&app));
    // Home, then two blocks south on foot and back.
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(HOME, Vec3::new(96.0, 96.0, 0.0), 4),
    );
    frames(&mut app, &mut shell, 600, &mut ticks);
    for (block, y) in [
        (0xA9B3u16, 96.0f32),
        (0xA9B2, 96.0),
        (0xA9B3, 96.0),
        (0xA9B4, 96.0),
    ] {
        let land = std::sync::Arc::clone(
            app.world
                .as_ref()
                .expect("a world")
                .character
                .as_ref()
                .expect("a body")
                .land(),
        );
        let ground = land
            .ground_height(LandblockId(block), 96.0, y)
            .expect("the ground");
        let at = dereth_primitives::Position::new(
            LandblockId(block).cell(1),
            dereth_primitives::Frame::new(
                Vec3::new(96.0, y, ground + 0.5),
                dereth_primitives::Quat::IDENTITY,
            ),
        );
        app.world
            .as_mut()
            .expect("a world")
            .character
            .as_mut()
            .expect("a body")
            .set_position_simple(at);
        frames(&mut app, &mut shell, 60, &mut ticks);
        rooms.push(solid(&app));
    }
    assert_eq!(
        app.teleport.anim.state,
        TeleportAnimState::Off,
        "a tunnel is still playing"
    );
    (ticks, rooms)
}

/// Behaviour: none (an equivalence of the client's two rules for which rooms it holds, not a retail claim)
///
/// **Holding only the nearest blocks' rooms changes nothing an arrival does or draws.** The same
/// run (a login, portal trips into the Redoubt's hall, once with its cells kept loading, and a
/// walk two blocks out and back) on both arms: every frame builds and draws the same blocks,
/// stops and starts the world at the same moments and puts the body in the same cell at the same
/// place. The rooms held solid differ, and only beyond the nearest blocks: at Holtburg 152 rooms
/// against more on the control arm.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn which_rooms_are_held_changes_no_arrival() {
    let (narrow, narrow_rooms) = run(false);
    let (wide, wide_rooms) = run(true);
    eprintln!(
        "{} frames; rooms solid at each stage: nearest blocks only {narrow_rooms:?}, every block \
         {wide_rooms:?}",
        narrow.len()
    );
    assert_eq!(narrow.len(), wide.len(), "the runs took different frames");
    for (i, (a, b)) in narrow.iter().zip(&wide).enumerate() {
        assert_eq!(a, b, "frame {i}: the arms differ");
    }
    assert_eq!(narrow_rooms[0], 152, "Holtburg's nearest blocks' rooms");
    assert!(
        narrow_rooms.iter().zip(&wide_rooms).all(|(n, w)| n <= w)
            && narrow_rooms.iter().zip(&wide_rooms).any(|(n, w)| n < w),
        "the control arm does not hold more rooms: {narrow_rooms:?} against {wide_rooms:?}"
    );
}

fn run_frames(app: &mut App<NullShell>, shell: &mut NullShell, n: u32) {
    for _ in 0..n {
        assert!(app.frame(shell));
    }
}

fn body_of(app: &App<NullShell>) -> &crate::character::Character {
    app.world
        .as_ref()
        .and_then(|w| w.character.as_ref())
        .expect("a body")
}

fn body_mut(app: &mut App<NullShell>) -> &mut crate::character::Character {
    app.world
        .as_mut()
        .and_then(|w| w.character.as_mut())
        .expect("a body")
}

/// The player's body falls and collides, as the server describes a player's.
fn falls_and_collides(app: &mut App<NullShell>) {
    let c = body_mut(app);
    let h = c.handle;
    c.world.get_mut(h).expect("a body").state = dereth_physics::PhysicsState(0x0040_0408);
}

const WEST: dereth_primitives::Quat = dereth_primitives::Quat::new(
    std::f32::consts::FRAC_1_SQRT_2,
    0.0,
    0.0,
    std::f32::consts::FRAC_1_SQRT_2,
);

/// The player put at `at` in `cell`, turned to `facing`.
fn put(app: &mut App<NullShell>, cell: CellId, at: Vec3, facing: dereth_primitives::Quat) {
    body_mut(app).set_position_simple(dereth_primitives::Position::new(
        cell,
        dereth_primitives::Frame::new(at, facing),
    ));
}

/// Behaviour: world.landblock-detail.what-reaches-into-a-room-taken-in-later-is-solid-there
///
/// **A player walks onto a rock that stands partly in a room taken in after the rock's own.** In
/// the dungeon 0x7E02 the room the walk starts in, 0x0209, sees the room of the rock and not
/// room 0x01B1, which the top of the rock reaches into. The player goes room by room toward it,
/// runs west onto the rock through 0x01B1, and stays on it: he does not fall the eight meters
/// to the floor under it.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_player_walks_onto_a_rock_that_reaches_into_a_room_taken_in_later() {
    const START: CellId = CellId(0x7E02_0209);
    const ROCKS_ROOM: CellId = CellId(0x7E02_0123);
    const LATER: CellId = CellId(0x7E02_01B1);
    // The way from the start to the rock, a place in each room.
    const WAY: [(u32, Vec3); 8] = [
        (0x7E02_01FD, Vec3::new(124.9, -29.8, 6.26)),
        (0x7E02_01F1, Vec3::new(114.38, -29.15, 6.18)),
        (0x7E02_01F3, Vec3::new(112.45, -28.73, 6.18)),
        (0x7E02_01F2, Vec3::new(110.88, -26.65, 6.18)),
        (0x7E02_01EF, Vec3::new(109.66, -24.43, 6.18)),
        (0x7E02_01EE, Vec3::new(106.95, -20.64, 6.18)),
        (0x7E02_01DD, Vec3::new(104.43, -20.09, 6.22)),
        (0x7E02_01C6, Vec3::new(94.06, -20.25, 6.23)),
    ];
    let (mut app, mut shell) = bring_up(false);
    run_frames(&mut app, &mut shell, 600);
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(START.0, Vec3::new(129.647, -31.3824, 6.09839), 1),
    );
    run_frames(&mut app, &mut shell, 900);
    let land = std::sync::Arc::clone(body_of(&app).land());
    assert_eq!(
        body_of(&app).position().cell,
        START,
        "where the walk starts"
    );
    assert!(
        land.env_cell(ROCKS_ROOM).is_some(),
        "the rock's room is held"
    );
    assert!(land.env_cell(LATER).is_none(), "the later room is held");
    falls_and_collides(&mut app);
    for (cell, at) in WAY {
        put(&mut app, CellId(cell), at, WEST);
        run_frames(&mut app, &mut shell, 20);
        assert!(
            land.env_cell(ROCKS_ROOM).is_some(),
            "the rock's room is let go"
        );
    }
    let _ = app.movement.lists.set_auto_run(true);
    app.movement.apply_current_movement(&mut app.char_input);
    let mut frames_in_later = 0;
    for _ in 0..900 {
        assert!(app.frame(&mut shell));
        let (at, on_ground) = (body_of(&app).position(), body_of(&app).on_ground());
        let p = at.frame.origin;
        assert!(p.z > 5.9, "the player fell through the rock at {p:?}");
        frames_in_later += u32::from(at.cell == LATER && on_ground);
        if p.x < 81.0 {
            break;
        }
    }
    let at = body_of(&app).position();
    assert!(
        at.frame.origin.x < 81.0 && frames_in_later > 10,
        "the player got no farther than {at:?}, {frames_in_later} frames on the rock"
    );
}

/// Behaviour: world.landblock-detail.what-reaches-into-a-room-taken-in-later-is-solid-there
///
/// **A player is stopped by an object the server sent before the room it reaches into was taken
/// in.** In the dungeon 0x8904 a double door hangs in the doorway 0x0109, its two leaves standing
/// more than a meter into room 0x010A, with less than a body's width between them. It is sent
/// while the player stands in 0x030A, which sees the doorway and not 0x010A, and comes to rest.
/// The player goes into 0x02FC, which sees both, and then runs at the leaves through 0x010A: he
/// stops at their edges, clear of the doorway.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_player_is_stopped_by_a_door_that_reaches_into_a_room_taken_in_later() {
    /// The parts of a turn of a quarter circle.
    const HALF_TURN: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const DOOR: ObjectId = ObjectId(0x7000_0001);
    const DOORS_ROOM: CellId = CellId(0x8904_0109);
    const LATER: CellId = CellId(0x8904_010A);
    const FIRST: CellId = CellId(0x8904_030A);
    const NEXT: CellId = CellId(0x8904_02FC);
    let (mut app, mut shell) = bring_up(false);
    run_frames(&mut app, &mut shell, 600);
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(FIRST.0, Vec3::new(27.5, -32.6, 24.005), 1),
    );
    run_frames(&mut app, &mut shell, 900);
    let land = std::sync::Arc::clone(body_of(&app).land());
    assert_eq!(
        body_of(&app).position().cell,
        FIRST,
        "where the player stands"
    );
    assert!(
        land.env_cell(DOORS_ROOM).is_some(),
        "the door's room is held"
    );
    assert!(land.env_cell(LATER).is_none(), "the later room is held");
    // It reports collisions and has a mesh; with no motion table it keeps its setup's pose.
    object_step(
        &mut app,
        &mut shell,
        &create_turned_at(
            DOOR,
            0x0200_09A9,
            0x0001_0008,
            DOORS_ROOM.0,
            dereth_primitives::Frame::new(
                Vec3::new(10.0, -40.0, 0.0),
                dereth_primitives::Quat::new(HALF_TURN, 0.0, 0.0, HALF_TURN),
            ),
        ),
    );
    run_frames(&mut app, &mut shell, 600);
    let door = body_of(&app)
        .world
        .by_object_id(DOOR)
        .and_then(|h| body_of(&app).world.get(h))
        .expect("the door has a body");
    assert_eq!(door.cell, Some(DOORS_ROOM), "the door hangs in its room");
    falls_and_collides(&mut app);
    put(&mut app, NEXT, Vec3::new(20.0, -32.6, 24.005), WEST);
    run_frames(&mut app, &mut shell, 20);
    assert!(land.env_cell(LATER).is_some(), "the later room is taken in");
    put(&mut app, LATER, Vec3::new(13.0, -40.08, 0.005), WEST);
    run_frames(&mut app, &mut shell, 20);
    let _ = app.movement.lists.set_auto_run(true);
    app.movement.apply_current_movement(&mut app.char_input);
    run_frames(&mut app, &mut shell, 300);
    let at = body_of(&app).position();
    assert!(
        (11.2..12.5).contains(&at.frame.origin.x),
        "the player is not stopped at the door's leaves: {at:?}"
    );
}
