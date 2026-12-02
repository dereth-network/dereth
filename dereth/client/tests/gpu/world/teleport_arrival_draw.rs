//! A server teleport into a dungeon from outside draws what logging in there draws: the same
//! streaming window, the same interior traversal and the same painted pixel count. Driven through
//! a real headless `App`: the server's `Movement_PositionEvent 0xF748` with an advanced teleport
//! timestamp is fed in, and `App::player_teleport_use_time` -> `complete_player_teleport_at` ->
//! `apply_player_teleport_at` moves the body with the destination block prefetched. That is the one
//! path that relocates the player on portal travel; a later `Item_CreateObject 0xF745` for the
//! player moves nothing, and `Effects_PlayerTeleport 0xF751` carries no position. Station: Drudge
//! Hideout `0x019E_0114`, teleported into from Holtburg `0xA9B4_0021` and logged into directly.
//! A teleport's own block waits for the portal tunnel to be on the screen and is then baked on the
//! frame.
//! Fixture: the retail dats; fails without them or a headless device.

#![cfg(gpu)]

use dereth_client::app::App;
use dereth_client_net::client_session::SessionEvent;
use dereth_client_runtime::config::Config;
use dereth_client_runtime::present::Scene as _;
use dereth_client_runtime::scene::SceneConfig;
use dereth_dat::RetailDatStore;
use dereth_primitives::{CellId, LandblockId, LocalTime, ObjectId, Vec3};
use dereth_protocol::movement::{MovementPositionEvent, PositionPack};
use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
use dereth_protocol::types::{physicsdesc, Origin, PositionWire};
use dereth_protocol::Opcode;
use dereth_scene::world_scene::SceneReads;
use std::sync::Arc;
use {dereth_world_data::env_cells::physics_geometry, dereth_world_data::env_cells::EnvCellLoader};

const W: u32 = 400;
const H: u32 = 300;

/// **Drudge Hideout**, `weenie 2068`'s portal destination in the ACE world database.
const DRUDGE_BLOCK: u16 = 0x019E;
const DRUDGE_CELL: u32 = 0x019E_0114;

/// The outdoor block the client is standing on when the portal is used. Any block but the
/// dungeon's does; this one is the usual Holtburg station.
const SURFACE: u16 = 0xA9B4;
/// A landcell of [`SURFACE`], so the "before" body is genuinely outdoors.
const SURFACE_CELL: u32 = 0xA9B4_0021;

const PLAYER: ObjectId = ObjectId(0x5000_0F30);

fn store() -> Arc<RetailDatStore> {
    crate::common::dats()
}

fn app() -> Option<App> {
    App::new(Config {
        headless: true,
        sound: false,
        ui: false,
        width: W,
        height: H,
        dat_dir: dereth_dat::testing::dat_dir(),
        preferences_file: std::env::temp_dir()
            .join("dere-teleport-arrival-draw-not-created")
            .join("preferences.ini"),
        ..Config::default()
    })
    .map(Some)
    .unwrap_or_else(|e| panic!("the gpu tier needs a headless device and none opened: {e}"))
}

fn scene(landblock: u16, start_cell: Option<u32>) -> SceneConfig {
    SceneConfig {
        landblock,
        start_cell: start_cell.map(CellId),
        time_of_day: Some(0.35),
        character: true,
        ..SceneConfig::default()
    }
}

/// A non-solid point inside `cell`. The same search `world::dungeon_landblock_window::teleport_into_a_dungeon` uses, and for
/// the same reason: a dungeon's cells share frame origins that `WorldScene::standable_point`'s
/// +/-6 m box does not cover.
fn point_in(store: &RetailDatStore, cell: u32) -> Option<Vec3> {
    #[allow(clippy::cast_possible_truncation)] // a cell id's top 16 bits are its landblock
    let block = (cell >> 16) as u16;
    let d = EnvCellLoader::new()
        .load_block(store, block)
        .into_iter()
        .find(|d| d.id.0 == cell)?;
    let g = physics_geometry(&d);
    let bsp = g.cell_bsp.as_ref()?;
    for zi in -24i32..=24 {
        for i in -40i32..=40 {
            for j in -40i32..=40 {
                #[allow(clippy::cast_precision_loss)] // small loop counters
                let local = Vec3::new(i as f32 * 0.5, j as f32 * 0.5, zi as f32 * 0.5);
                if !bsp.point_inside_cell_bsp(local) {
                    continue;
                }
                if g.physics_bsp
                    .as_ref()
                    .is_some_and(|b| b.point_intersects_solid(local))
                {
                    continue;
                }
                return Some(dereth_physics::math::localtoglobal(&g.frame, local));
            }
        }
    }
    None
}

/// `Item_CreateObject 0xF745` for the player, at `cell`. Establishes the `Presence` that
/// `ObjectStream::received_position` needs and the timestamps its gates are measured against.
fn create_player_at(cell: u32, origin: Vec3) -> SessionEvent {
    let mut p = ObjectCreatePayload {
        id: PLAYER,
        ..ObjectCreatePayload::default()
    };
    p.physicsdesc.bitfield |= physicsdesc::flags::SETUP | physicsdesc::flags::POSITION;
    p.physicsdesc.setup_id = Some(0x0200_0001);
    p.physicsdesc.position = Some(PositionWire {
        objcell_id: cell,
        frame: dereth_protocol::types::Frame {
            origin: dereth_protocol::types::Vec3 {
                x: origin.x,
                y: origin.y,
                z: origin.z,
            },
            orientation: dereth_protocol::types::Quat::default(),
        },
    });
    p.physicsdesc.timestamps.instance = 1;
    let body = dereth_protocol::write_blob(&ItemCreateObject(p)).expect("the create encodes");
    SessionEvent::WorldObject {
        opcode: Opcode::ITEM_CREATE_OBJECT,
        body: body[4..].to_vec(),
    }
}

/// `Movement_PositionEvent 0xF748` about the player, with `TELEPORT_TS` advanced. Retail responds
/// by relocating the player through its simple-position path. This is the message ACE sends for
/// portal travel and the server-teleport path exercised here.
fn server_teleport(cell: u32, origin: Vec3, teleport_ts: u16) -> SessionEvent {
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

/// What an arrival looks like once the picture has settled.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Arrival {
    painted: usize,
    window: Option<(i32, i32)>,
    settled: u32,
    traversal: (usize, usize),
    origin: Vec3,
}

fn drive(app: &mut App, frames: u32) {
    for _ in 0..frames {
        assert!(app.frame(), "the app's own frame loop ended early");
    }
}

/// Run until the painted total stabilizes or 64 frames elapse, then read the arrival from `App`.
fn settle(app: &mut App) -> Arrival {
    let mut last = usize::MAX;
    let mut stable = 0;
    let mut trace = Vec::new();
    for i in 0..64 {
        assert!(app.frame());
        let p = app.renderer_mut().lit_pixel_count().expect("a capture");
        trace.push(p);
        if p == last {
            stable += 1;
            if stable >= 6 && i >= 8 {
                break;
            }
        } else {
            stable = 0;
        }
        last = p;
    }
    if std::env::var("DERETH_TEST_TELEPORT_ARRIVAL_TRACE").is_ok() {
        eprintln!("teleport arrival trace: {trace:?}");
    }
    let painted = app.renderer_mut().lit_pixel_count().expect("a capture");
    // A PNG for eyeballing, when a human is driving the suite.
    if let Ok(dir) = std::env::var("DERETH_TEST_TELEPORT_ARRIVAL_DUMP") {
        let n = std::path::Path::new(&dir)
            .read_dir()
            .map_or(0, Iterator::count);
        app.renderer_mut()
            .capture_png(&std::path::Path::new(&dir).join(format!("teleport_arrival_{n}.png")))
            .expect("dump");
    }
    let world = app.world_scene().expect("a world");
    let c = world.character.as_ref().expect("a body");
    Arrival {
        painted,
        window: world.viewer_block(),
        settled: c.position().cell.0,
        traversal: world.indoor_traversal_counts(),
        origin: c.position().frame.origin,
    }
}

/// **Teleport in from outside**, as a player taking a portal does: the scene is standing on an
/// outdoor landblock, the server sends one `0xF748` whose `TELEPORT_TS` advances, and nothing else
/// in the test touches the body.
fn teleport_in(store: &Arc<RetailDatStore>, point: Vec3) -> Option<Arrival> {
    let mut app = app()?;
    app.probe_mut()
        .load_world(store, scene(SURFACE, None))
        .expect("the surface loads");
    app.probe_mut()
        .objects_mut()
        .apply_event(&SessionEvent::PlayerCreated(PLAYER), LocalTime(0.0));
    app.probe_mut().objects_mut().apply_event(
        &create_player_at(SURFACE_CELL, Vec3::new(96.0, 96.0, 0.0)),
        LocalTime(0.0),
    );
    drive(&mut app, 4);
    app.probe_mut()
        .objects_mut()
        .apply_event(&server_teleport(DRUDGE_CELL, point, 1), LocalTime(1.0));
    Some(settle(&mut app))
}

/// **Log in inside**, the control: the scene is built on the dungeon's own block and the
/// body is placed in the destination cell before the first frame. The same `0xF748` then arrives,
/// so the arms compare different initial scene/body placements followed by the same server move.
fn log_in(store: &Arc<RetailDatStore>, point: Vec3) -> Option<Arrival> {
    let mut app = app()?;
    app.probe_mut()
        .load_world(store, scene(DRUDGE_BLOCK, Some(DRUDGE_CELL)))
        .expect("the dungeon loads");
    app.probe_mut()
        .objects_mut()
        .apply_event(&SessionEvent::PlayerCreated(PLAYER), LocalTime(0.0));
    app.probe_mut()
        .objects_mut()
        .apply_event(&create_player_at(DRUDGE_CELL, point), LocalTime(0.0));
    drive(&mut app, 4);
    app.probe_mut()
        .objects_mut()
        .apply_event(&server_teleport(DRUDGE_CELL, point, 1), LocalTime(1.0));
    Some(settle(&mut app))
}

/// Behaviour: world.teleport.a-teleport-into-a-dungeon-draws-what-logging-in-there-draws
///
/// **Both arrivals end in the same cell at the same point by the same message, and draw the same
/// dungeon.**
#[test]
fn a_server_teleport_into_a_dungeon_draws_what_logging_in_there_draws() {
    let store = store();
    let point = point_in(&store, DRUDGE_CELL).expect("the destination cell has a standable point");
    let Some(teleported) = teleport_in(&store, point) else {
        return;
    };
    let Some(login) = log_in(&store, point) else {
        return;
    };
    eprintln!(
        "drudge {DRUDGE_CELL:#010X} ({} pixels):
           teleport from {SURFACE:#06X}: settled {:#010X} window {:?} traversal {:?} painted {} origin {:?}
           login inside:                 settled {:#010X} window {:?} traversal {:?} painted {} origin {:?}",
        (W * H) as usize,
        teleported.settled, teleported.window, teleported.traversal, teleported.painted,
        teleported.origin,
        login.settled, login.window, login.traversal, login.painted, login.origin,
    );
    // The premise: the server's message really did move the body into the dungeon on both arms.
    for (what, a) in [("teleported", &teleported), ("login", &login)] {
        assert_eq!(
            a.settled, DRUDGE_CELL,
            "the {what} arm's body settled in {:#010X}, not in the destination cell",
            a.settled
        );
    }
    // Non-vacuity: the control really is drawing an interior.
    assert!(
        login.traversal.0 > 1 && login.traversal.1 == login.traversal.0 && login.painted > 0,
        "the login control reached {:?} cells and {} pixels -- it is not drawing an interior",
        login.traversal,
        login.painted
    );
    assert_eq!(
        teleported.window, login.window,
        "the teleported arrival's streaming window is {:?} and the login arrival's is {:?}",
        teleported.window, login.window
    );
    assert_eq!(
        teleported.traversal, login.traversal,
        "the teleported arrival traverses {:?} interior cells and the login arrival {:?} -- the \
         dungeon that draws on login does not draw on a teleport",
        teleported.traversal, login.traversal
    );
    assert_eq!(
        teleported.painted, login.painted,
        "the teleported arrival paints {} pixels and the login arrival {}",
        teleported.painted, login.painted
    );
}

/// What the body's physics holds of the window's interior cells once a teleport into the
/// dungeon has settled, and how many blocks' cells were taken in made ready off the frame.
fn physics_after_teleport(
    store: &Arc<RetailDatStore>,
    point: Vec3,
    streamed: bool,
) -> (String, u64) {
    let mut app = app().expect("a headless app");
    let budget = streamed.then(|| std::time::Duration::from_millis(4));
    app.probe_mut()
        .load_world(
            store,
            SceneConfig {
                stream_budget: budget,
                ..scene(SURFACE, None)
            },
        )
        .expect("the surface loads");
    app.probe_mut()
        .objects_mut()
        .apply_event(&SessionEvent::PlayerCreated(PLAYER), LocalTime(0.0));
    app.probe_mut().objects_mut().apply_event(
        &create_player_at(SURFACE_CELL, Vec3::new(96.0, 96.0, 0.0)),
        LocalTime(0.0),
    );
    drive(&mut app, 4);
    app.probe_mut()
        .objects_mut()
        .apply_event(&server_teleport(DRUDGE_CELL, point, 1), LocalTime(1.0));
    // A guard against a hang, not a measure: the threads finish in seconds.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(240);
    loop {
        assert!(app.frame(), "the app's own frame loop ended early");
        let world = app.world_scene().expect("a world");
        if world.pending_slot_count() == 0 && world.draw.cells_waiting() == 0 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the window never finished"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let world = app.world_scene().expect("a world");
    let land = world.character.as_ref().expect("a body").land();
    // What physics holds now, block by block round the window's centre: whether the block is
    // in, and which of its interior cells. What it loaded and released on the way differs with
    // how much of the window it left had been loaded before the teleport.
    let (vx, vy) = world.viewer_block().expect("a window");
    let mut held = format!(
        "window ({vx}, {vy}): {} cells, {} buildings, {} building cells",
        land.resident_cells(),
        land.resident_buildings(),
        land.building_cell_count()
    );
    for (x, y) in (vx - 4..=vx + 4).flat_map(|x| (vy - 4..=vy + 4).map(move |y| (x, y))) {
        let (Ok(x), Ok(y)) = (u8::try_from(x), u8::try_from(y)) else {
            continue;
        };
        let block = (u16::from(x) << 8) | u16::from(y);
        let cells = (0x0100..=0xFFFF_u32)
            .filter(|k| {
                let id = CellId((u32::from(block) << 16) | k);
                dereth_physics::LandSource::env_cell(land.as_ref(), id).is_some()
            })
            .count();
        let resident =
            dereth_physics::LandSource::landblock_resident(land.as_ref(), LandblockId(block));
        held.push_str(&format!("; {block:04X} {resident} {cells}"));
    }
    (held, land.blocks_taken())
}

/// Behaviour: none (an equivalence of two load paths inside the client, not a retail claim)
///
/// **A streamed teleport's interior cells are made ready off the frame and are the cells a loaded
/// one holds.** The same server teleport into Drudge Hideout, once while the landscape streams
/// over several frames and once built at once: streamed, the blocks' cells for the body's
/// physics are taken in made ready off the frame rather than decoded on it, and once the window
/// has settled the physics holds the same blocks, cells and buildings as the window built at once.
#[test]
fn a_streamed_teleport_takes_its_cells_made_off_the_frame_and_holds_what_a_loaded_one_does() {
    let store = store();
    let point = point_in(&store, DRUDGE_CELL).expect("the destination cell has a standable point");
    let (streamed, taken) = physics_after_teleport(&store, point, true);
    let (loaded, loaded_taken) = physics_after_teleport(&store, point, false);
    assert!(
        taken > 0,
        "the streamed window's cells were all decoded on the frame"
    );
    assert_eq!(
        loaded_taken, 0,
        "the window built at once loads its cells in place"
    );
    assert_eq!(
        streamed, loaded,
        "the physics' cells, streamed against built at once"
    );
}

/// `Effects_PlayerTeleport 0xF751`: a teleport is coming. It carries a sequence and nothing else.
fn teleport_coming() -> SessionEvent {
    SessionEvent::WorldObject {
        opcode: Opcode::EFFECTS_PLAYER_TELEPORT,
        body: vec![1, 0],
    }
}

/// Holtburg streamed until settled in an app of its own, the player standing in it: what a
/// teleport into Drudge Hideout leaves from. Returns the app, how many blocks it baked on the
/// frame, and how many of the viewer's blocks took rooms made off the frame.
fn holtburg_streamed(rooms_off_frame: bool) -> (App, u64, u64) {
    let store = store();
    let mut app = app().expect("a headless app");
    app.probe_mut()
        .load_world(
            &store,
            SceneConfig {
                stream_budget: Some(std::time::Duration::from_millis(4)),
                ..scene(SURFACE, None)
            },
        )
        .expect("the surface loads");
    // Made off the frame unless told not to.
    if !rooms_off_frame {
        if let Some(world) = app.world_scene_mut() {
            world.draw.make_arrival_rooms_off_frame(false);
        }
    }
    app.probe_mut()
        .objects_mut()
        .apply_event(&SessionEvent::PlayerCreated(PLAYER), LocalTime(0.0));
    app.probe_mut().objects_mut().apply_event(
        &create_player_at(SURFACE_CELL, Vec3::new(96.0, 96.0, 0.0)),
        LocalTime(0.0),
    );
    settle_streaming(&mut app, "Holtburg");
    let world = app.world_scene().expect("a world");
    let (before, taken) = (
        world.draw.objects_baked().0,
        world.draw.arrival_rooms_taken(),
    );
    (app, before, taken)
}

/// Frames until nothing is left to build or take in.
fn settle_streaming(app: &mut App, what: &str) {
    // A guard against a hang, not a measure: the threads finish in seconds.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(240);
    let settled = |app: &App| {
        let world = app.world_scene().expect("a world");
        world.pending_slot_count() == 0 && world.draw.cells_waiting() == 0
    };
    while !settled(app) {
        assert!(app.frame(), "the app's own frame loop ended early");
        assert!(
            std::time::Instant::now() < deadline,
            "{what} never finished"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// The server's `0xF751` and its teleport into Drudge Hideout, landing at the top of the next
/// frame. The teleport state learns of the player only now, so that no login tunnel plays first.
fn portal_to_drudge_hideout(app: &mut App) {
    let point =
        point_in(&store(), DRUDGE_CELL).expect("the destination cell has a standable point");
    let teleport = server_teleport(DRUDGE_CELL, point, 1);
    app.probe_mut().teleport_mut().apply_events(&[
        SessionEvent::PlayerCreated(PLAYER),
        teleport_coming(),
        teleport.clone(),
    ]);
    app.probe_mut()
        .objects_mut()
        .apply_event(&teleport, LocalTime(1.0));
}

/// Behaviour: none (when this client builds a teleport's own block, a scheduling choice inside
/// the client, not a retail claim)
///
/// **A teleport's own block waits for the portal tunnel to be on the screen and for its rooms,
/// made off the frame as it lands, and is then baked on the frame.** Holtburg streamed and
/// settled, the server's `0xF751` and its teleport into Drudge Hideout arrive: the frame they
/// land in starts the tunnel and bakes nothing on the frame, its own block among it, which holds
/// the tunnel, and asks nothing of the bake threads; once the tunnel is on the screen, that block
/// waits, holding the tunnel, until its rooms are made, and is then baked on the frame with them,
/// and the tunnel is no longer held.
#[test]
fn a_teleports_own_block_waits_for_the_tunnel_and_is_then_baked_on_the_frame() {
    let (mut app, before, taken) = holtburg_streamed(true);
    portal_to_drudge_hideout(&mut app);
    assert!(app.frame());
    assert!(
        app.teleport().anim.state.is_tunnel(),
        "the frame the teleport lands starts the tunnel: {:?}",
        app.teleport().anim.state
    );
    let world = app.world_scene().expect("a world");
    assert_eq!(
        world.character.as_ref().expect("a body").position().cell.0,
        DRUDGE_CELL,
        "the teleport moved the body"
    );
    assert_eq!(
        world.draw.objects_baked().0,
        before,
        "nothing baked on the frame the teleport lands"
    );
    assert!(
        world.loading_near_viewer(),
        "the teleport's own block waits, and holds the tunnel"
    );
    assert_eq!(
        world.draw.bakes_waiting(),
        0,
        "nothing at the destination is asked of the bake threads before its own block is built"
    );

    // From the next frame the tunnel has been on the screen; the block waits for its rooms.
    // A guard against a hang, not a measure: the rooms are made in well under a second.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        assert!(app.frame());
        let world = app.world_scene().expect("a world");
        if world.draw.objects_baked().0 > before {
            break;
        }
        assert!(
            world.loading_near_viewer(),
            "while it waits for its rooms, the block holds the tunnel"
        );
        assert!(std::time::Instant::now() < deadline, "the rooms never came");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let world = app.world_scene().expect("a world");
    assert_eq!(
        world.draw.objects_baked().0,
        before + 1,
        "the teleport's own block is baked on the frame once the tunnel is on the screen"
    );
    assert_eq!(
        world.draw.arrival_rooms_taken(),
        taken + 1,
        "with the rooms made off the frame"
    );
    assert!(
        !world.loading_near_viewer(),
        "in a dungeon, its own block built, nothing holds the tunnel"
    );
}

/// Behaviour: none (an equivalence of two bake paths inside the client, not a retail claim)
///
/// **A teleport's own block baked with its rooms made off the frame is the block that makes them
/// on it.** The same streamed teleport into Drudge Hideout twice, once with the rooms made off the
/// frame as it lands and once without: settled, both windows hold the same baked objects and
/// interior cells, byte for byte, and only the first took rooms made off the frame (once, or again
/// where the block was baked again once its pictures' chains were done).
#[test]
fn a_teleports_own_block_baked_with_rooms_made_off_the_frame_is_the_block_that_makes_them() {
    let mut digests = Vec::new();
    for off_frame in [true, false] {
        let (mut app, _, taken) = holtburg_streamed(off_frame);
        portal_to_drudge_hideout(&mut app);
        assert!(app.frame());
        settle_streaming(&mut app, "Drudge Hideout");
        let world = app.world_scene().expect("a world");
        digests.push((
            world.draw.arrival_rooms_taken() - taken,
            world.draw.baked_objects_digest(),
        ));
    }
    // Taken once, or twice where the block was baked again for its pictures' finished chains.
    assert!(
        digests[0].0 >= 1 && digests[1].0 == 0,
        "rooms made off the frame were taken only where they were made: {} and {}",
        digests[0].0,
        digests[1].0
    );
    assert_eq!(
        digests[0].1, digests[1].1,
        "the windows' baked objects, byte for byte"
    );
}
