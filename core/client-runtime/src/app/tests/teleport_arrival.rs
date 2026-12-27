//! A teleport to another place as it lands in a frame: the server's `Effects_PlayerTeleport`
//! (`0xF751`) and then its `Movement_PositionEvent` (`0xF748`) with a newer teleport stamp, handled
//! in the frame's object step, after the step that runs the teleport animation. From that moment
//! nothing of the world is drawn: the scene is told before the frame builds anything at the
//! destination, so it builds it off the frame, and the portal tunnel the next frame starts keeps
//! it hidden until the world fades back in.
//! Fixture: the retail dats' Holtburg (landblock 0xA9B4), a body built with no device.

use dereth_client_contract::teleport::TeleportAnimState;
use dereth_client_net::client_session::SessionEvent;
use dereth_primitives::{CellId, LocalTime, ObjectId, Vec3};
use dereth_protocol::movement::{MovementPositionEvent, PositionPack};
use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
use dereth_protocol::types::{physicsdesc, Origin, PositionWire};
use dereth_protocol::Opcode;

use super::*;
use crate::sim_present::SimPresentation;

pub(super) const PLAYER: ObjectId = ObjectId(0x5000_0F30);
/// Where the player stands before the portal: a land cell of Holtburg.
pub(super) const HOME: u32 = 0xA9B4_0021;
/// Where the portal puts him: a land cell of a block well outside Holtburg's window.
const AWAY: u32 = 0xC6A9_0001;

/// The physics script table the server gives a human body, which holds its hide and unhide
/// scripts.
const HUMAN_SCRIPTS: u32 = 0x3400_0004;

/// `Item_CreateObject 0xF745` for the player at `cell`, with the human body's script table.
pub(super) fn create_player_at(cell: u32, origin: Vec3) -> SessionEvent {
    create_with_scripts_at(
        PLAYER,
        0x0200_0001,
        0,
        cell,
        dereth_primitives::Frame::new(origin, dereth_primitives::Quat::IDENTITY),
        Some(HUMAN_SCRIPTS),
    )
}

/// `Item_CreateObject 0xF745` for `id` at `cell`, of setup `setup` and physics state `state`.
pub(super) fn create_at(
    id: ObjectId,
    setup: u32,
    state: u32,
    cell: u32,
    origin: Vec3,
) -> SessionEvent {
    create_turned_at(
        id,
        setup,
        state,
        cell,
        dereth_primitives::Frame::new(origin, dereth_primitives::Quat::IDENTITY),
    )
}

/// [`create_at`], standing at `frame`, turned as it is.
pub(super) fn create_turned_at(
    id: ObjectId,
    setup: u32,
    state: u32,
    cell: u32,
    frame: dereth_primitives::Frame,
) -> SessionEvent {
    create_with_scripts_at(id, setup, state, cell, frame, None)
}

/// [`create_at`], with the physics script table `scripts` when one is named.
fn create_with_scripts_at(
    id: ObjectId,
    setup: u32,
    state: u32,
    cell: u32,
    frame: dereth_primitives::Frame,
    scripts: Option<u32>,
) -> SessionEvent {
    let mut p = ObjectCreatePayload {
        id,
        ..ObjectCreatePayload::default()
    };
    p.physicsdesc.bitfield |= physicsdesc::flags::SETUP | physicsdesc::flags::POSITION;
    if let Some(table) = scripts {
        p.physicsdesc.bitfield |= physicsdesc::flags::PETABLE;
        p.physicsdesc.phstable_id = Some(table);
    }
    p.physicsdesc.setup_id = Some(setup);
    p.physicsdesc.state = state;
    p.physicsdesc.position = Some(PositionWire {
        objcell_id: cell,
        frame: dereth_protocol::types::Frame {
            origin: frame.origin.into(),
            orientation: frame.rotation.into(),
        },
    });
    p.physicsdesc.timestamps.instance = 1;
    let body = dereth_protocol::write_blob(&ItemCreateObject(p)).expect("the create encodes");
    SessionEvent::WorldObject {
        opcode: Opcode::ITEM_CREATE_OBJECT,
        body: body[4..].to_vec(),
    }
}

/// `Effects_PlayerTeleport 0xF751`: a teleport is coming. It carries a sequence and nothing else.
pub(super) fn teleport_coming() -> SessionEvent {
    SessionEvent::WorldObject {
        opcode: Opcode::EFFECTS_PLAYER_TELEPORT,
        body: vec![1, 0],
    }
}

/// `Movement_PositionEvent 0xF748` about the player with its teleport stamp advanced: the move.
pub(super) fn teleport_to(cell: u32, origin: Vec3, teleport_ts: u16) -> SessionEvent {
    let m = MovementPositionEvent {
        id: PLAYER,
        position: PositionPack {
            flags: 0,
            origin: Origin {
                objcell_id: cell,
                origin: dereth_protocol::types::Vec3 {
                    x: origin.x,
                    y: origin.y,
                    z: origin.z,
                },
            },
            orientation: dereth_protocol::types::Quat::default(),
            velocity: None,
            placement_id: None,
            instance_timestamp: 1,
            position_timestamp: teleport_ts,
            teleport_timestamp: teleport_ts,
            force_position_timestamp: 0,
        },
    };
    let body = dereth_protocol::write_blob(&m).expect("the position event encodes");
    SessionEvent::WorldObject {
        opcode: Opcode::MOVEMENT_POSITION_EVENT,
        body: body[4..].to_vec(),
    }
}

/// A body's physics state as the server hides it for a teleport: hidden, ignoring collisions,
/// with gravity.
const HIDDEN_WORD: u32 = 0x0000_4410;
/// The same body unhidden: reporting collisions, with gravity.
const SHOWN_WORD: u32 = 0x0000_0408;

/// `Item_SetState 0xF74B`: `id`'s whole physics state word, at state stamp `stamp`.
fn state_of(id: ObjectId, state: u32, stamp: u16) -> SessionEvent {
    let body = dereth_protocol::write_blob(&dereth_protocol::objects::ItemSetState {
        state,
        id,
        timestamps: dereth_protocol::types::physicsdesc::PhysicsEventStamp {
            instance: 1,
            event: stamp,
        },
    })
    .expect("the state event encodes");
    SessionEvent::WorldObject {
        opcode: Opcode::ITEM_SET_STATE,
        body: body[4..].to_vec(),
    }
}

/// The script type a human body's table plays to hide it: its first hook makes the body fully
/// see-through at once.
const HIDE_SCRIPT: i32 = 118;

/// `Effects_PlayScriptType 0xF755`: play script type `script_type` on `id`, at full strength.
fn play_script_type(id: ObjectId, script_type: i32) -> SessionEvent {
    let body = dereth_protocol::write_blob(&dereth_protocol::objects::EffectsPlayScriptType {
        id,
        script_type,
        intensity: 1.0,
    })
    .expect("the script event encodes");
    SessionEvent::WorldObject {
        opcode: Opcode::EFFECTS_PLAY_SCRIPT_TYPE,
        body: body[4..].to_vec(),
    }
}

/// One message as the frame's object step hands it on: to the object tables, to the teleport
/// state with the player's states the tables accepted, then the player's own teleport and
/// movement tail.
pub(super) fn object_step(app: &mut App<NullShell>, shell: &mut NullShell, event: &SessionEvent) {
    let now = LocalTime(app.timer.cur_time);
    app.objects.apply_event(event, now);
    app.teleport.apply_events(std::slice::from_ref(event));
    app.teleport_take_player_states();
    app.player_teleport_use_time(shell);
}

pub(super) fn sim_mut(app: &mut App<NullShell>) -> &mut SimPresentation {
    app.present
        .as_any_mut()
        .downcast_mut::<SimPresentation>()
        .expect("the sim presentation")
}

pub(super) fn sim(app: &App<NullShell>) -> &SimPresentation {
    app.present
        .as_any()
        .downcast_ref::<SimPresentation>()
        .expect("the sim presentation")
}

/// How many frames have drawn the world.
pub(super) fn world_drawn(app: &App<NullShell>) -> u64 {
    sim(app).device().counts().world_drawn
}

/// A device-free `App` at 60 frames a second, logged in at Holtburg: the player has arrived, the
/// login tunnel has played and the world is drawn again.
pub(super) fn logged_in() -> (App<NullShell>, NullShell) {
    let store = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    logged_in_at(store, HOME, Vec3::new(96.0, 96.0, 0.0))
}

/// [`logged_in`] over `store`, in land cell `home` at `at`.
fn logged_in_at(
    store: std::sync::Arc<dereth_dat::RetailDatStore>,
    home: u32,
    at: Vec3,
) -> (App<NullShell>, NullShell) {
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
        landblock: u16::try_from(home >> 16).expect("a landblock"),
        character: true,
        ..crate::scene::SceneConfig::default()
    })
    .expect("the world loads");
    object_step(&mut app, &mut shell, &SessionEvent::PlayerCreated(PLAYER));
    object_step(&mut app, &mut shell, &create_player_at(home, at));
    let mut frames = 0;
    while !(app.teleport.anim.state == TeleportAnimState::Off
        && app.teleport.tunnels_played == 1
        && sim(&app).world_hidden() == Some(false))
    {
        assert!(app.frame(&mut shell));
        frames += 1;
        assert!(frames < 1200, "the login tunnel never ended");
    }
    (app, shell)
}

/// A portal, after a frame's teleport animation has run with no teleport coming: the server's
/// two messages arrive in that frame's object step, and the body is moved.
fn portal(app: &mut App<NullShell>, shell: &mut NullShell) {
    object_step(app, shell, &teleport_coming());
    object_step(
        app,
        shell,
        &teleport_to(AWAY, Vec3::new(12.0, 12.0, 300.0), 1),
    );
    let ws = app.world.as_ref().expect("a world");
    assert_eq!(
        ws.character.as_ref().expect("a body").position().cell,
        CellId(AWAY),
        "the teleport moved the body"
    );
    assert_eq!(
        ws.viewer_block(),
        Some((0xC6, 0xA9)),
        "the landscape was let go and its window stands at the destination"
    );
}

/// Behaviour: world.teleport.nothing-is-drawn-or-built-on-the-frame-a-teleport-lands
///
/// **On the frame a teleport lands nothing of the world is drawn, and the scene is told before it
/// builds anything at the destination; the next frame starts the tunnel, which keeps it so.**
/// Logged in at Holtburg with the world drawn, the server's `0xF751` and `0xF748` arrive in one
/// frame's object step, after that frame's teleport animation has run: the scene is told at once
/// that the world is hidden, that frame draws no world, the next frame starts the tunnel, and no
/// frame draws the world again until the tunnel has ended.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_teleport_draws_no_world_from_the_frame_it_lands_until_the_tunnel_ends() {
    let (mut app, mut shell) = logged_in();
    let drawn = world_drawn(&app);
    assert!(app.frame(&mut shell));
    assert_eq!(
        world_drawn(&app),
        drawn + 1,
        "logged in, a frame draws the world"
    );

    let drawn = world_drawn(&app);
    portal(&mut app, &mut shell);
    assert_eq!(
        sim(&app).world_hidden(),
        Some(true),
        "the scene is told the world is hidden before the frame builds the destination"
    );
    // The rest of that frame: the destination is streamed in and the world drawn.
    app.stream_world();
    assert!(app.probe_mut().draw_world_scene().is_ok());
    assert_eq!(
        world_drawn(&app),
        drawn,
        "the frame the teleport lands draws no world"
    );

    // The next frame's teleport animation starts the tunnel, and no frame draws the world until it
    // has ended.
    assert!(app.frame(&mut shell));
    assert!(
        app.teleport.anim.state.is_tunnel(),
        "the next frame is in the tunnel: {:?}",
        app.teleport.anim.state
    );
    assert_eq!(app.teleport.tunnels_played, 2);
    let mut frames = 0;
    while app.teleport.anim.state.is_tunnel() {
        assert_eq!(
            sim(&app).world_hidden(),
            Some(true),
            "the tunnel hides the world"
        );
        assert_eq!(world_drawn(&app), drawn, "no world drawn in the tunnel");
        assert!(app.frame(&mut shell));
        frames += 1;
        assert!(frames < 1200, "the tunnel never ended");
    }
    assert!(app.frame(&mut shell));
    assert!(
        world_drawn(&app) > drawn,
        "the world is drawn again once the tunnel has ended"
    );
}

/// Behaviour: none (how this client's runtime tells its scene the tunnel is on the screen)
///
/// **The scene is told the portal tunnel has been on the screen from the frame after the tunnel's
/// first, and until the world is shown again.** The same portal: the frame it lands and the
/// tunnel's first frame say not yet; every frame after, while the tunnel lasts, says so; the frame
/// the world is shown again says no more.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_scene_is_told_the_tunnel_has_been_shown_from_the_frame_after_its_first() {
    let (mut app, mut shell) = logged_in();
    assert!(app.frame(&mut shell));
    assert_eq!(sim(&app).tunnel_shown(), Some(false), "no tunnel");
    portal(&mut app, &mut shell);
    assert_eq!(sim(&app).tunnel_shown(), Some(false), "the frame it lands");
    assert!(app.frame(&mut shell));
    assert!(app.teleport.anim.state.is_tunnel());
    assert_eq!(
        sim(&app).tunnel_shown(),
        Some(false),
        "the tunnel's first frame has not been on the screen yet"
    );
    let mut frames = 0;
    loop {
        assert!(app.frame(&mut shell));
        if !app.teleport.anim.state.is_tunnel() {
            break;
        }
        assert_eq!(
            sim(&app).tunnel_shown(),
            Some(true),
            "the tunnel has been on the screen"
        );
        frames += 1;
        assert!(frames < 1200, "the tunnel never ended");
    }
    assert!(frames > 0, "the tunnel lasted more than its first frame");
    assert_eq!(
        sim(&app).tunnel_shown(),
        Some(false),
        "the world is shown again"
    );
}

/// Frames until the portal tunnel has ended and the world is drawn again.
pub(super) fn through_the_tunnel(app: &mut App<NullShell>, shell: &mut NullShell) {
    let mut frames = 0;
    while !(app.teleport.anim.state == TeleportAnimState::Off
        && sim(app).world_hidden() == Some(false))
    {
        assert!(app.frame(shell));
        frames += 1;
        assert!(frames < 1200, "the tunnel never ended");
    }
}

/// Behaviour: world.teleport.an-object-left-behind-waits-for-its-cells-while-they-load
///
/// **A portal left behind by a portal trip outlives its destruction deadline while the cells it
/// stands in are still loading on the way back, and stands in the world again once they are in.**
/// Logged in at Holtburg with a portal standing there, the player portals away and comes back
/// fifteen seconds later; the window round Holtburg is then kept loading for twenty seconds more,
/// past the 25 s the portal had from the moment the trip let it go. Object maintenance waits while
/// the cells load, so the portal is still held when they come in, and is put back where it stood.
/// Destroyed meanwhile, it would be gone for good: the server, which the player came back to inside
/// its own forget time, still counts it known and never sends it again.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn an_object_left_behind_outlives_its_deadline_while_its_cells_load_on_the_way_back() {
    const PORTAL: ObjectId = ObjectId(0x7000_0001);
    let (mut app, mut shell) = logged_in();
    let ground = |app: &App<NullShell>, cell: u32, x: f32, y: f32| {
        let land = app
            .world
            .as_ref()
            .expect("a world")
            .character
            .as_ref()
            .expect("a body")
            .land();
        land.ground_height(CellId(cell).landblock(), x, y)
            .expect("the ground")
            + 0.5
    };
    let standing = |app: &App<NullShell>| {
        let c = app
            .world
            .as_ref()
            .expect("a world")
            .character
            .as_ref()
            .expect("a body");
        let o = c.world.get(c.world.by_object_id(PORTAL)?)?;
        o.cell.map(|_| o.position.frame.origin)
    };
    let frames = |app: &mut App<NullShell>, shell: &mut NullShell, seconds: f64| {
        let until = app.timer.cur_time + seconds;
        while app.timer.cur_time < until {
            assert!(app.frame(shell));
        }
    };

    // A portal on the ground at Holtburg.
    let at = Vec3::new(60.0, 60.0, ground(&app, HOME, 60.0, 60.0));
    object_step(
        &mut app,
        &mut shell,
        &create_at(PORTAL, 0x0200_01B3, 0x0C0C, HOME, at),
    );
    frames(&mut app, &mut shell, 1.0);
    let stood = standing(&app).expect("the portal stands at Holtburg");

    // Away for fifteen seconds; the trip let the portal go at its first frame.
    portal(&mut app, &mut shell);
    through_the_tunnel(&mut app, &mut shell);
    frames(&mut app, &mut shell, 15.0);
    assert!(
        app.objects.presence(PORTAL).is_some(),
        "the client still holds the portal"
    );

    // Back, with Holtburg's cells loading for twenty seconds.
    sim_mut(&mut app).hold_streaming(true);
    object_step(&mut app, &mut shell, &teleport_coming());
    let home = Vec3::new(96.0, 96.0, ground(&app, HOME, 96.0, 96.0));
    object_step(&mut app, &mut shell, &teleport_to(HOME, home, 2));
    frames(&mut app, &mut shell, 20.0);
    assert!(
        app.objects.presence(PORTAL).is_some(),
        "the portal was destroyed while its cells were loading"
    );

    sim_mut(&mut app).hold_streaming(false);
    through_the_tunnel(&mut app, &mut shell);
    frames(&mut app, &mut shell, 1.0);
    assert_eq!(
        standing(&app),
        Some(stood),
        "the portal stands where it stood once its cells are in"
    );
}

/// Behaviour: world.teleport.nothing-moves-while-the-cells-round-the-player-load
///
/// **The physics step waits while the cells round the player are still loading after a portal
/// trip, and steps again once they are in.** The player portals to a block well away and the
/// cells there are kept loading for two seconds: no physics tick runs the whole time, so the body's
/// own clock stands still where it was put, while the portal tunnel plays on. Once they are in,
/// the ticks run again, the time spent waiting dropped rather than caught up in one step.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_physics_step_waits_while_the_cells_round_the_player_load_after_a_portal_trip() {
    let (mut app, mut shell) = logged_in();
    let ticks = |app: &App<NullShell>| {
        let c = app
            .world
            .as_ref()
            .expect("a world")
            .character
            .as_ref()
            .expect("a body");
        let body = c.world.get(c.handle).expect("the body");
        (c.stats.physics_ticks, body.update_time, body.position)
    };

    sim_mut(&mut app).hold_streaming(true);
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(AWAY, Vec3::new(12.0, 12.0, 300.0), 1),
    );
    let landed = ticks(&app);
    let until = app.timer.cur_time + 2.0;
    while app.timer.cur_time < until {
        assert!(app.frame(&mut shell));
        assert_eq!(
            ticks(&app),
            landed,
            "physics stepped while the cells were loading"
        );
    }
    assert!(
        app.teleport.anim.state.is_tunnel(),
        "the portal tunnel plays on meanwhile: {:?}",
        app.teleport.anim.state
    );

    sim_mut(&mut app).hold_streaming(false);
    through_the_tunnel(&mut app, &mut shell);
    let (ticked, clock, _) = ticks(&app);
    assert!(
        ticked > landed.0,
        "physics steps again once the cells are in"
    );
    assert!(
        app.timer.cur_time - clock < 0.1,
        "the body's clock is brought up to the frame's: {clock} at {}",
        app.timer.cur_time
    );
}

/// Behaviour: world.landblock-arrival.an-arriving-player-waits-for-the-blocks-statics-and-stands-on-them
///
/// **A player portalled onto the top of a dais whose block is still loading waits out of the world
/// until the block is whole, and then stands on the dais, never inside it.** The Holtburg
/// Redoubt's hall is kept loading for two seconds after the server's teleport onto its dais: the
/// body is in no cell meanwhile, held at the place it was sent to. Once the block is built, the
/// body stands on the dais top, 0.92 m above the floor, where a teleport there puts it when the
/// block is already whole. Put down at once, it lands on the floor under the missing dais and
/// stands inside it once the dais comes.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_player_portalled_onto_a_dais_whose_block_is_loading_waits_and_then_stands_on_it() {
    const DAIS_CELL: u32 = 0x0163_0137;
    const DAIS_TOP: f32 = -11.08;
    let (mut app, mut shell) = logged_in();
    let body = |app: &App<NullShell>| {
        let c = app
            .world
            .as_ref()
            .expect("a world")
            .character
            .as_ref()
            .expect("a body");
        let b = c.world.get(c.handle).expect("the body");
        (b.cell, b.position.frame.origin)
    };

    sim_mut(&mut app).hold_streaming(true);
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(DAIS_CELL, Vec3::new(47.0, -25.75, DAIS_TOP), 1),
    );
    let until = app.timer.cur_time + 2.0;
    while app.timer.cur_time < until {
        assert!(app.frame(&mut shell));
        let (cell, at) = body(&app);
        assert_eq!(
            cell, None,
            "the body entered a block whose statics are missing"
        );
        assert_eq!(
            at,
            Vec3::new(47.0, -25.75, DAIS_TOP),
            "the body left the place it was sent to"
        );
    }

    sim_mut(&mut app).hold_streaming(false);
    through_the_tunnel(&mut app, &mut shell);
    let until = app.timer.cur_time + 1.0;
    while app.timer.cur_time < until {
        assert!(app.frame(&mut shell));
    }
    // On the dais top, where a teleport to the same spot puts the body when the block is already
    // whole: the placement's own nudge (0.8 m here) clears the body's spheres.
    let (cell, at) = body(&app);
    assert_eq!(
        cell,
        Some(CellId(DAIS_CELL)),
        "the body is not in the dais's cell"
    );
    assert!(
        (at.z - DAIS_TOP).abs() < 0.1
            && dereth_primitives::num::math::hypotf(at.x - 47.0, at.y + 25.75) < 1.0,
        "the body stands at {at:?}, not on the dais top at z {DAIS_TOP}"
    );
}

/// Behaviour: movement.teleport.a-refused-arrival-stays-where-it-was-put-and-walks-out
///
/// **A teleport to a place the body cannot be put down at, whose block is still loading, keeps
/// the body at that place once the block is whole: in the room and live, not out of the world.**
/// The training academy's first room, its feet sent 0.45 m under the floor, with the block kept
/// loading for two seconds after the server's teleport.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_refused_arrival_that_waited_for_its_block_stays_where_it_was_put() {
    const ROOM: u32 = 0x7F03_0100;
    let (mut app, mut shell) = logged_in();
    let body = |app: &App<NullShell>| {
        let c = app
            .world
            .as_ref()
            .expect("a world")
            .character
            .as_ref()
            .expect("a body");
        let b = c.world.get(c.handle).expect("the body");
        (b.cell, b.position.frame.origin)
    };
    // Premise: put down above the floor, the body stands on it.
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(ROOM, Vec3::new(150.0, -230.0, -11.3), 1),
    );
    through_the_tunnel(&mut app, &mut shell);
    let floor = body(&app).1;
    // Away, and back to the same spot 0.45 m under the floor while the block loads.
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(AWAY, Vec3::new(12.0, 12.0, 300.0), 2),
    );
    through_the_tunnel(&mut app, &mut shell);
    let sunk = Vec3::new(floor.x, floor.y, floor.z - 0.45);
    sim_mut(&mut app).hold_streaming(true);
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(&mut app, &mut shell, &teleport_to(ROOM, sunk, 3));
    let until = app.timer.cur_time + 2.0;
    while app.timer.cur_time < until {
        assert!(app.frame(&mut shell));
        assert_eq!(
            body(&app).0,
            None,
            "the body entered a block whose statics are missing"
        );
    }
    sim_mut(&mut app).hold_streaming(false);
    through_the_tunnel(&mut app, &mut shell);
    let (cell, at) = body(&app);
    assert_eq!(cell, Some(CellId(ROOM)), "the body is out of the room");
    assert!(
        (at.x - sunk.x).abs() < 1e-3 && (at.y - sunk.y).abs() < 1e-3,
        "the body is not where it was sent: {at:?} against {sunk:?}"
    );
}

/// The world's scene steps the body's scripts and timed hooks once a frame, after the frame's
/// object sync; a presentation with no device leaves that to the caller. Steps them at the
/// frame's time as the scene does and answers how see-through the body is: 1.0 unseen, 0.0 solid.
fn body_see_through(app: &App<NullShell>) -> f32 {
    let c = app
        .world
        .as_ref()
        .expect("a world")
        .character
        .as_ref()
        .expect("a body");
    c.update_scripts(LocalTime(app.timer.cur_time));
    let mut d = c.driver_mut();
    d.update_fp_hooks();
    d.translucency
}

/// Behaviour: world.teleport.a-body-hidden-on-the-way-stays-unseen-until-it-fades-in
///
/// **A player portalled to a place whose cells are still loading stops at once, and the server's
/// hide, which lands while he waits out of the world, keeps him unseen from the tunnel's end
/// until the server unhides him; then he fades in from unseen.** Running on auto-run, the player
/// is sent onto the Holtburg Redoubt's dais while its block is kept loading for two seconds,
/// with the server's `0xF751`, `0xF748` and `0xF74B` hide in one frame. The teleport turns the
/// run off and the body stands, before the tunnel starts; the body's animation is stepped again
/// before the tunnel ends. From the first frame the world is drawn again until the unhide, the
/// body is fully see-through, never solid; the unhide, sent once the client has said it has
/// arrived, starts the fade at fully see-through and the body is solid within the fade's 0.75 s.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_player_hidden_while_he_waits_for_his_cells_stays_unseen_until_he_fades_in() {
    use dereth_animation::command::MotionCommand;
    const DAIS_CELL: u32 = 0x0163_0137;
    let (mut app, mut shell) = logged_in();
    let motion = |app: &App<NullShell>| {
        let c = app
            .world
            .as_ref()
            .expect("a world")
            .character
            .as_ref()
            .expect("a body");
        let d = c.driver();
        (d.motion_table.state.substate, c.stats.physics_ticks)
    };
    let _ = app.movement.lists.set_auto_run(true);
    app.movement.apply_current_movement(&mut app.char_input);
    for _ in 0..30 {
        assert!(app.frame(&mut shell));
        assert_eq!(
            body_see_through(&app),
            0.0,
            "the body is solid before the portal"
        );
    }
    assert_ne!(
        motion(&app).0,
        MotionCommand::READY,
        "the body runs into the portal"
    );

    sim_mut(&mut app).hold_streaming(true);
    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(DAIS_CELL, Vec3::new(47.0, -25.75, -11.08), 1),
    );
    object_step(&mut app, &mut shell, &state_of(PLAYER, HIDDEN_WORD, 1));
    // The motion reset: at the teleport, before the tunnel starts.
    let (stood, landed) = motion(&app);
    assert_eq!(stood, MotionCommand::READY, "the teleport stood the body");
    assert!(
        !app.movement.lists.auto_run,
        "the teleport turned the run off"
    );
    assert!(
        !app.teleport.anim.state.is_tunnel(),
        "before the tunnel starts"
    );

    let until = app.timer.cur_time + 2.0;
    while app.timer.cur_time < until {
        assert!(app.frame(&mut shell));
        let _ = body_see_through(&app);
    }
    sim_mut(&mut app).hold_streaming(false);

    let asked = app.teleport.login_completes;
    let mut tunnel_end = None;
    let mut fade: Vec<(f64, f32)> = Vec::new();
    let mut frames = 0;
    while fade.last().is_none_or(|f| f.1 > 0.0) {
        assert!(app.frame(&mut shell));
        frames += 1;
        assert!(frames < 1500, "the body never faded in");
        let alpha = body_see_through(&app);
        let drawn = sim(&app).world_hidden() == Some(false);
        if !fade.is_empty() {
            fade.push((app.timer.cur_time, alpha));
            continue;
        }
        if drawn && tunnel_end.is_none() {
            tunnel_end = Some(app.timer.cur_time);
            assert!(
                motion(&app).1 > landed,
                "the body's animation stood it before the tunnel ended"
            );
        }
        if drawn {
            assert_eq!(
                alpha, 1.0,
                "the world is drawn at t={:.3} with the body {alpha} see-through before its \
                 unhide",
                app.timer.cur_time
            );
        }
        if app.teleport.login_completes > asked && !app.teleport.login_complete_owed() {
            // The client has said it has arrived; the server unhides the body.
            object_step(&mut app, &mut shell, &state_of(PLAYER, SHOWN_WORD, 2));
            assert!(app.frame(&mut shell));
            let alpha = body_see_through(&app);
            assert_eq!(alpha, 1.0, "the fade starts from fully see-through");
            fade.push((app.timer.cur_time, alpha));
        }
    }
    let tunnel_end = tunnel_end.expect("the world was drawn again");
    let (start, _) = fade[0];
    let (solid, _) = *fade.last().expect("the fade");
    assert!(tunnel_end < start, "the fade starts after the tunnel ends");
    assert!(
        fade.windows(2).all(|w| w[1].1 <= w[0].1),
        "the fade only ever clears: {fade:?}"
    );
    assert!(
        solid - start <= 0.75 + 1.0 / 30.0,
        "solid {:.3} s after the fade started",
        solid - start
    );
}

/// The retail store, its human script table numbered as the files before May 2006 number it: no
/// row 30, and every later row one lower.
fn store_with_the_older_scripts(dir: &std::path::Path) -> dereth_dat::RetailDatStore {
    use dereth_dat::overlay::{Layer, OverlayWriter};
    use dereth_primitives::DataId;

    let retail = dereth_dat::testing::open_store_or_fail();
    let id = DataId(HUMAN_SCRIPTS);
    let later = retail.portal().read(id).expect("the human script table");
    let word = |at: usize| u32::from_le_bytes(later[at..at + 4].try_into().expect("a word"));
    let (mut rows, mut at, mut count) = (Vec::new(), 8, 0u32);
    for _ in 0..word(4) {
        let end = at + 8 + 8 * word(at + 4) as usize;
        let number = word(at);
        if number != 30 {
            rows.extend((number - u32::from(number > 30)).to_le_bytes());
            rows.extend(&later[at + 4..end]);
            count += 1;
        }
        at = end;
    }
    let older = [&later[..4], &count.to_le_bytes(), rows.as_slice()].concat();

    let path = dir.join("overlay_portal.dat");
    let mut w = OverlayWriter::open_or_create(
        &path,
        retail.portal(),
        "client_portal.dat",
        "older scripts",
        1,
    )
    .expect("an overlay");
    w.save(retail.portal(), id, &older, 1, 2073, 1)
        .expect("the table");
    w.flush(1).expect("flushed");
    drop(w);
    let overlay = dereth_dat::DatFile::open(&path).expect("it opens");
    let layer = Layer::over(retail.portal(), overlay, None).expect("over its base");
    dereth_dat::RetailDatStore::open_with(
        retail.portal().layered(std::sync::Arc::new(layer)),
        dereth_dat::DatFile::open(&dereth_dat::testing::dat_file(dereth_dat::ModernDat::Cell))
            .expect("the cells"),
        dereth_dat::DatFile::open(&dereth_dat::testing::dat_file(dereth_dat::ModernDat::Local))
            .expect("the language file"),
        None,
    )
}

/// Behaviour: world.teleport.a-body-hidden-on-the-way-stays-unseen-until-it-fades-in
///
/// **A hidden player fades back in whichever way the world's files number their scripts.** Files
/// from before May 2006 have the hide where later ones have the unhide, so a player unhidden by
/// the later number there would stay unseen for good.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_hidden_player_fades_in_on_files_with_either_script_numbering() {
    let scratch = dereth_dat::testing::ScratchDir::new("older-scripts").expect("a folder");
    let older = store_with_the_older_scripts(scratch.path());
    for (files, store) in [
        ("the older numbers", older),
        (
            "the later numbers",
            dereth_dat::testing::open_store_or_fail(),
        ),
    ] {
        let (mut app, mut shell) =
            logged_in_at(std::sync::Arc::new(store), HOME, Vec3::new(96.0, 96.0, 0.0));
        let mut see_through_after = |state: u32, stamp: u16| {
            object_step(&mut app, &mut shell, &state_of(PLAYER, state, stamp));
            let mut alpha = 0.0;
            for _ in 0..90 {
                assert!(app.frame(&mut shell));
                alpha = body_see_through(&app);
            }
            alpha
        };
        assert_eq!(see_through_after(HIDDEN_WORD, 1), 1.0, "hidden: {files}");
        assert_eq!(see_through_after(SHOWN_WORD, 2), 0.0, "shown: {files}");
    }
}

/// Behaviour: world.teleport.a-body-hidden-on-the-way-stays-unseen-until-it-fades-in
///
/// **Another body the server hides while it is out of this client's world is unseen once it
/// enters.** A human body is sent onto the Holtburg Redoubt's dais, a block this client has not
/// loaded, so it stands in no cell; the server hides it there. The player then portals to the
/// dais: once the block is in, the body stands in its cell, fully see-through.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_body_hidden_while_it_has_no_cell_is_unseen_once_it_enters() {
    const OTHER: ObjectId = ObjectId(0x5000_0F31);
    const DAIS_CELL: u32 = 0x0163_0137;
    let (mut app, mut shell) = logged_in();
    let other = |app: &App<NullShell>| {
        let ws = app.world.as_ref().expect("a world");
        let o = ws.objects.get(&OTHER).expect("the other body");
        let translucency = o.sim.driver.borrow().translucency;
        let c = ws.character.as_ref().expect("a body");
        let cell = o
            .sim
            .physics_handle
            .and_then(|h| c.world.get(h))
            .and_then(|b| b.cell);
        (cell, translucency)
    };
    object_step(
        &mut app,
        &mut shell,
        &create_with_scripts_at(
            OTHER,
            0x0200_0001,
            0x0408,
            DAIS_CELL,
            dereth_primitives::Frame::new(
                Vec3::new(45.0, -25.75, -11.08),
                dereth_primitives::Quat::IDENTITY,
            ),
            Some(HUMAN_SCRIPTS),
        ),
    );
    assert!(app.frame(&mut shell));
    assert_eq!(other(&app).0, None, "the body stands in no cell");
    object_step(&mut app, &mut shell, &state_of(OTHER, HIDDEN_WORD, 1));
    for _ in 0..3 {
        assert!(app.frame(&mut shell));
    }
    assert_eq!(other(&app).0, None, "the body is still out of the world");

    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(DAIS_CELL, Vec3::new(47.0, -25.75, -11.08), 1),
    );
    through_the_tunnel(&mut app, &mut shell);
    let (cell, translucency) = other(&app);
    assert_eq!(cell, Some(CellId(DAIS_CELL)), "the body entered its cell");
    assert_eq!(translucency, 1.0, "the body entered solid");
}

/// Behaviour: world.teleport.a-players-effects-wait-while-he-is-out-of-the-world
///
/// **An effect the server plays on the player in his cell takes no step while he is out of every
/// cell or the client blocks for the cells round him, and runs once he stands in the world again,
/// every step whose time has passed at once.** The server's `0xF755` hide plays on the player at
/// Holtburg; before its first step he is portalled to a block well away whose cells are kept
/// loading. Two seconds out of every cell; then his own block is built, so he stands in a cell
/// while the blocks round him still load; then they are built too. The hide takes no step until
/// the first frame he stands in a cell with nothing to wait for, and on that frame all of it runs
/// and he is fully see-through.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_players_effect_waits_while_he_is_out_of_the_world_and_runs_once_he_is_back() {
    let (mut app, mut shell) = logged_in();
    let state = |app: &App<NullShell>| {
        let c = app
            .world
            .as_ref()
            .expect("a world")
            .character
            .as_ref()
            .expect("a body");
        let cell = c.world.get(c.handle).and_then(|b| b.cell);
        (cell, c.blocking_for_cells, c.driver().scripts.is_empty())
    };
    object_step(&mut app, &mut shell, &play_script_type(PLAYER, HIDE_SCRIPT));
    assert!(app.frame(&mut shell));
    let (cell, _, idle) = state(&app);
    assert!(cell.is_some(), "the player stands in his cell");
    assert!(!idle, "the effect is queued on him");

    sim_mut(&mut app).hold_streaming(true);
    portal(&mut app, &mut shell);
    let until = app.timer.cur_time + 2.0;
    while app.timer.cur_time < until {
        assert!(app.frame(&mut shell));
        assert_eq!(
            body_see_through(&app),
            0.0,
            "the effect ran while the player was out of the world"
        );
        assert_eq!(state(&app).0, None, "the player waits out of every cell");
    }

    // His own block, and not yet the blocks round it.
    let store = std::sync::Arc::clone(&app.store);
    let ws = app.world.as_mut().expect("a world");
    app.present
        .as_any_mut()
        .downcast_mut::<SimPresentation>()
        .expect("the sim presentation")
        .stream_block(ws, &store, CellId(AWAY).landblock());
    let mut blocked_in_a_cell = 0;
    for _ in 0..30 {
        assert!(app.frame(&mut shell));
        let (cell, blocking, _) = state(&app);
        let alpha = body_see_through(&app);
        assert!(blocking, "the blocks round the player are still loading");
        if cell.is_some() {
            blocked_in_a_cell += 1;
        }
        assert_eq!(
            alpha, 0.0,
            "the effect ran with the player in cell {cell:?} while the cells round him loaded"
        );
    }
    assert!(
        blocked_in_a_cell > 0,
        "the player stood in his cell while the cells round him loaded"
    );

    sim_mut(&mut app).hold_streaming(false);
    let mut frames = 0;
    loop {
        assert!(app.frame(&mut shell));
        frames += 1;
        assert!(frames < 1200, "the player never stood in the world again");
        let (cell, blocking, _) = state(&app);
        let alpha = body_see_through(&app);
        if cell.is_some() && !blocking {
            assert_eq!(
                alpha, 1.0,
                "the effect runs on the first frame the player stands in the world"
            );
            assert!(
                state(&app).2,
                "every step of the effect whose time has passed runs at once"
            );
            break;
        }
        assert_eq!(
            alpha, 0.0,
            "the effect ran with the player in cell {cell:?} while blocking was {blocking}"
        );
    }
}

/// Behaviour: rendering.effects.a-play-script-for-an-object-in-no-cell-plays-nothing
///
/// **An effect the server plays on an object it has put where this client stands it in no cell
/// is dropped; once it stands in a cell, the same effect plays.** A body is sent onto the
/// Holtburg Redoubt's dais, a block this client has not loaded, so it keeps the position it was
/// sent and stands in no cell; the server's `0xF755` hide on it there plays nothing, before or
/// after the player's portal trip to the dais brings it into its cell. Sent again once it stands
/// there, the hide makes it fully see-through.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_play_script_for_an_object_in_no_cell_is_dropped_and_plays_once_it_has_one() {
    const OTHER: ObjectId = ObjectId(0x5000_0F31);
    const DAIS_CELL: u32 = 0x0163_0137;
    let (mut app, mut shell) = logged_in();
    let other = |app: &App<NullShell>| {
        let ws = app.world.as_ref().expect("a world");
        let o = ws.objects.get(&OTHER).expect("the other body");
        let c = ws.character.as_ref().expect("a body");
        let cell = c
            .world
            .by_object_id(OTHER)
            .and_then(|h| c.world.get(h))
            .and_then(|b| b.cell);
        let d = o.sim.driver.borrow();
        (
            cell,
            o.sim.position.is_some(),
            d.translucency,
            d.scripts.is_empty(),
        )
    };
    object_step(
        &mut app,
        &mut shell,
        &create_with_scripts_at(
            OTHER,
            0x0200_0001,
            0x0408,
            DAIS_CELL,
            dereth_primitives::Frame::new(
                Vec3::new(45.0, -25.75, -11.08),
                dereth_primitives::Quat::IDENTITY,
            ),
            Some(HUMAN_SCRIPTS),
        ),
    );
    for _ in 0..3 {
        assert!(app.frame(&mut shell));
    }
    let (cell, placed, _, _) = other(&app);
    assert_eq!(cell, None, "the body stands in no cell");
    assert!(placed, "the body keeps the position it was sent");

    object_step(&mut app, &mut shell, &play_script_type(OTHER, HIDE_SCRIPT));
    for _ in 0..3 {
        assert!(app.frame(&mut shell));
        let (_, _, translucency, idle) = other(&app);
        assert!(idle, "the effect was queued on a body in no cell");
        assert_eq!(translucency, 0.0, "the effect ran on a body in no cell");
    }

    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(
        &mut app,
        &mut shell,
        &teleport_to(DAIS_CELL, Vec3::new(47.0, -25.75, -11.08), 1),
    );
    through_the_tunnel(&mut app, &mut shell);
    let (cell, _, translucency, _) = other(&app);
    assert_eq!(cell, Some(CellId(DAIS_CELL)), "the body entered its cell");
    assert_eq!(translucency, 0.0, "the dropped effect never ran");

    object_step(&mut app, &mut shell, &play_script_type(OTHER, HIDE_SCRIPT));
    let mut frames = 0;
    while other(&app).2 != 1.0 {
        assert!(app.frame(&mut shell));
        frames += 1;
        assert!(frames < 60, "the effect never ran on a body in its cell");
    }
}

/// Where the player's body stands: its cell and its place in it.
fn standing(app: &App<NullShell>) -> (u32, Vec3) {
    let p = app
        .world
        .as_ref()
        .expect("a world")
        .character
        .as_ref()
        .expect("a body")
        .position();
    (p.cell.0, p.frame.origin)
}

/// Behaviour: world.teleport.a-teleport-to-where-the-player-stands-ends-like-any-other
///
/// **A teleport to the very place the player stands plays the portal tunnel and ends it, as one
/// anywhere else does.** Logged in at Holtburg and standing still, the server sends what an
/// administrator's teleport to that spot brings: `Effects_PlayerTeleport` (`0xF751`), the player's
/// `Movement_PositionEvent` (`0xF748`) at the spot he stands on with the teleport stamp advanced,
/// and the `Item_SetState` (`0xF74B`) that hides him. The tunnel plays, ends on the world, and the
/// client says once that it has arrived; the body is where it stood.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_teleport_to_where_the_player_stands_plays_the_tunnel_and_ends_it() {
    let (mut app, mut shell) = logged_in();
    for _ in 0..30 {
        assert!(app.frame(&mut shell));
    }
    let (cell, at) = standing(&app);
    let arrived = app.teleport.login_completes;

    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(&mut app, &mut shell, &teleport_to(cell, at, 1));
    object_step(&mut app, &mut shell, &state_of(PLAYER, HIDDEN_WORD, 1));
    assert!(app.frame(&mut shell));
    assert!(
        app.teleport.anim.state.is_tunnel(),
        "the teleport starts the tunnel: {:?}",
        app.teleport.anim.state
    );
    through_the_tunnel(&mut app, &mut shell);
    assert!(!app.teleport.teleport_in_progress(), "the teleport is over");
    assert_eq!(
        app.teleport.tunnels_played, 2,
        "one tunnel for the teleport"
    );
    assert_eq!(
        app.teleport.login_completes,
        arrived + 1,
        "the client says once that it has arrived"
    );
    let (now_cell, now_at) = standing(&app);
    assert_eq!(now_cell, cell, "the body is in the cell it stood in");
    assert!(
        (now_at.x - at.x).abs() < 0.05 && (now_at.y - at.y).abs() < 0.05,
        "the body is where it stood: {now_at:?} against {at:?}"
    );
}

/// Behaviour: world.teleport.the-servers-unhide-ends-the-wait-for-a-teleport
///
/// **While the client waits for a teleport to land, the server unhiding the player ends the wait,
/// as a position with a newer teleport stamp does.** Logged in at Holtburg, the server sends
/// `Effects_PlayerTeleport` (`0xF751`) and the `Item_SetState` (`0xF74B`) that hides the player,
/// and then, with no position of his to follow, the one that unhides him. The tunnel the teleport
/// started ends on the world and the client says it has arrived. A hide alone, or a state that
/// is not newer than the one held, ends nothing.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_servers_unhide_ends_the_wait_for_a_teleport_with_no_position() {
    let (mut app, mut shell) = logged_in();
    let arrived = app.teleport.login_completes;

    object_step(&mut app, &mut shell, &teleport_coming());
    object_step(&mut app, &mut shell, &state_of(PLAYER, HIDDEN_WORD, 2));
    // An unhide older than the hide is refused, and refused it ends nothing.
    object_step(&mut app, &mut shell, &state_of(PLAYER, SHOWN_WORD, 1));
    let until = app.timer.cur_time + 10.0;
    while app.timer.cur_time < until {
        assert!(app.frame(&mut shell));
    }
    assert!(
        app.teleport.teleport_in_progress(),
        "a hide, or a stale unhide, does not end the wait"
    );
    assert!(app.teleport.anim.state.is_tunnel(), "still in the tunnel");

    object_step(&mut app, &mut shell, &state_of(PLAYER, SHOWN_WORD, 3));
    through_the_tunnel(&mut app, &mut shell);
    assert!(!app.teleport.teleport_in_progress(), "the teleport is over");
    assert_eq!(
        app.teleport.login_completes,
        arrived + 1,
        "the client says it has arrived"
    );
}
