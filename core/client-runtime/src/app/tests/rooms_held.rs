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
use dereth_primitives::{CellId, LandblockId, Vec3};

use super::teleport_arrival::{
    create_player_at, object_step, sim, sim_mut, teleport_coming, teleport_to, world_drawn, HOME,
    PLAYER,
};
use super::*;
use crate::sim_present::SimPresentation;

/// The Redoubt's hall, beside the dais.
const HALL: u32 = 0x0163_0136;

/// A device-free `App` at 60 frames a second, logged in at Holtburg; `outer_rooms_solid` is the
/// arm.
fn bring_up(outer_rooms_solid: bool) -> (App<NullShell>, NullShell) {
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
