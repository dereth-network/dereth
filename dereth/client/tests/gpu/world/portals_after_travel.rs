//! A portal left behind by portal travel stands on its statics when the player comes back. A trip
//! to a block a little way off keeps the block left behind in the window, beyond the scenery
//! radius, where it grows no static objects; the portal the client still holds waits out of the
//! world there rather than be put down on the floor under its missing dais, which would become
//! where it stands. Driven through a real headless `App`: the server's `Movement_PositionEvent`
//! (`0xF748`) with an advanced teleport stamp moves the player, and the scene releases and rebuilds
//! its window. Station: the Holtburg Redoubt's hall (`0x0163`), its dais `0x0163_0137`, and an
//! outdoor block two blocks east of it (`0x0363`).
//! Fixture: the retail dats; fails without them or a headless device.

#![cfg(gpu)]

use dereth_client::app::App;
use dereth_client_net::client_session::SessionEvent;
use dereth_client_runtime::config::Config;
use dereth_client_runtime::scene::SceneConfig;
use dereth_primitives::{LandblockId, LocalTime, ObjectId, Vec3};
use dereth_protocol::movement::{MovementPositionEvent, PositionPack};
use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
use dereth_protocol::types::{physicsdesc, Origin, PositionWire};
use dereth_protocol::Opcode;

const PLAYER: ObjectId = ObjectId(0x5000_0F30);
const PORTAL: ObjectId = ObjectId(0x7000_0001);
/// The Holtburg Redoubt, and two blocks east of it: each in the other's window of radius 3, and
/// beyond the other's scenery radius of 1.
const REDOUBT: LandblockId = LandblockId(0x0163);
const AWAY: LandblockId = LandblockId(0x0363);
/// The dais's top in the Redoubt's hall, and the floor beside it where the player arrives.
const DAIS_CELL: u32 = 0x0163_0137;
const DAIS: Vec3 = Vec3::new(47.0, -25.75, -11.08);
const FLOOR_CELL: u32 = 0x0163_0136;
const FLOOR: Vec3 = Vec3::new(48.75, -23.0, -12.0);

fn app() -> App {
    App::new(Config {
        headless: true,
        sound: false,
        ui: false,
        width: 320,
        height: 240,
        dat_dir: dereth_dat::testing::dat_dir(),
        preferences_file: std::env::temp_dir()
            .join("dere-portals-after-travel-not-created")
            .join("preferences.ini"),
        ..Config::default()
    })
    .unwrap_or_else(|e| panic!("the gpu tier needs a headless device and none opened: {e}"))
}

fn wire(v: Vec3) -> dereth_protocol::types::Vec3 {
    dereth_protocol::types::Vec3 {
        x: v.x,
        y: v.y,
        z: v.z,
    }
}

/// `Item_CreateObject 0xF745` for `id` at `at` in `cell`: the player's body, or a portal as the
/// server describes one (its own setup, ethereal, falling, lit).
fn create(id: ObjectId, setup: u32, state: u32, cell: u32, at: Vec3) -> SessionEvent {
    let mut p = ObjectCreatePayload {
        id,
        ..ObjectCreatePayload::default()
    };
    p.physicsdesc.bitfield |= physicsdesc::flags::SETUP | physicsdesc::flags::POSITION;
    p.physicsdesc.setup_id = Some(setup);
    p.physicsdesc.state = state;
    p.physicsdesc.position = Some(PositionWire {
        objcell_id: cell,
        frame: dereth_protocol::types::Frame {
            origin: wire(at),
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

/// The server's `0xF751` and its `0xF748` moving the player to `at` in `cell`, teleport stamp `ts`.
fn teleport(app: &mut App, cell: u32, at: Vec3, ts: u16) {
    let m = MovementPositionEvent {
        id: PLAYER,
        position: PositionPack {
            flags: 0,
            origin: Origin {
                objcell_id: cell,
                origin: wire(at),
            },
            orientation: dereth_protocol::types::Quat::default(),
            velocity: None,
            placement_id: None,
            instance_timestamp: 1,
            position_timestamp: ts,
            teleport_timestamp: ts,
            force_position_timestamp: 0,
        },
    };
    let body = dereth_protocol::write_blob(&m).expect("the position event encodes");
    let moved = SessionEvent::WorldObject {
        opcode: Opcode::MOVEMENT_POSITION_EVENT,
        body: body[4..].to_vec(),
    };
    let coming = SessionEvent::WorldObject {
        opcode: Opcode::EFFECTS_PLAYER_TELEPORT,
        body: vec![1, 0],
    };
    app.probe_mut()
        .teleport_mut()
        .apply_events(&[coming, moved.clone()]);
    let now = LocalTime(app.clock().cur_time);
    app.probe_mut().objects_mut().apply_event(&moved, now);
}

fn frames(app: &mut App, n: u32) {
    for _ in 0..n {
        assert!(app.frame(), "the app's own frame loop ended early");
    }
}

/// Where the portal stands, or `None` while it is out of the world.
fn portal(app: &App) -> Option<Vec3> {
    let world = app.world_scene().expect("a world");
    let c = world.character.as_ref().expect("a body");
    let o = c.world.get(c.world.by_object_id(PORTAL)?)?;
    o.cell.map(|_| o.position.frame.origin)
}

fn on_the_dais(at: Vec3) -> bool {
    (at.z - DAIS.z).abs() < 0.1 && (at.x - DAIS.x).abs() < 0.01 && (at.y - DAIS.y).abs() < 0.01
}

/// A portal standing on the dais of the Holtburg Redoubt's hall, left behind by a portal trip two
/// blocks east (the Redoubt still in the window, beyond the scenery radius), stays out of the world
/// while the player is away, and stands on the dais again when the player comes back. Put down in
/// the Redoubt while the window holds it without its statics, it lands on the floor under the
/// missing dais, and back home it is pushed off the dais onto the floor beside it.
///
/// Behaviour: world.landblock-arrival.an-object-sent-before-the-block-is-whole-waits-and-stands-on-its-statics
#[test]
fn a_portal_left_behind_inside_the_window_stands_on_its_dais_when_the_player_returns() {
    let store = crate::common::dats();
    let mut app = app();
    // Built at once, a whole window a frame, so what the player comes back to is decided by the
    // window and not by how fast the bakes are.
    app.probe_mut()
        .load_world(
            &store,
            SceneConfig {
                landblock: 0xA9B4,
                land_radius: 3,
                scenery_radius: 1,
                character: true,
                stream_budget: None,
                ..SceneConfig::default()
            },
        )
        .expect("Holtburg loads");
    app.probe_mut()
        .objects_mut()
        .apply_event(&SessionEvent::PlayerCreated(PLAYER), LocalTime(0.0));
    app.probe_mut().objects_mut().apply_event(
        &create(
            PLAYER,
            0x0200_0001,
            0,
            0xA9B4_0021,
            Vec3::new(96.0, 96.0, 0.0),
        ),
        LocalTime(0.0),
    );
    app.probe_mut()
        .teleport_mut()
        .apply_events(&[SessionEvent::PlayerCreated(PLAYER)]);
    frames(&mut app, 4);

    // Into the Redoubt, where the server puts the portal on its dais.
    teleport(&mut app, FLOOR_CELL, FLOOR, 1);
    frames(&mut app, 4);
    let now = LocalTime(app.clock().cur_time);
    app.probe_mut()
        .objects_mut()
        .apply_event(&create(PORTAL, 0x0200_01B3, 0x0C0C, DAIS_CELL, DAIS), now);
    frames(&mut app, 20);
    let home = portal(&app).expect("the portal stands in the Redoubt");
    assert!(on_the_dais(home), "the portal stands at {home:?}");

    // Two blocks east: the Redoubt is in the window, and resident, without its statics.
    let ground = {
        let world = app.world_scene().expect("a world");
        let land = world.character.as_ref().expect("a body").land();
        land.ground_height(AWAY, 96.0, 96.0).expect("the ground") + 0.5
    };
    teleport(&mut app, 0x0363_0021, Vec3::new(96.0, 96.0, ground), 2);
    frames(&mut app, 20);
    {
        let world = app.world_scene().expect("a world");
        assert_eq!(world.viewer_block(), Some((3, 0x63)), "the player is away");
        let land = world.character.as_ref().expect("a body").land();
        assert!(
            dereth_physics::LandSource::landblock_resident(land.as_ref(), REDOUBT),
            "the window holds the Redoubt"
        );
    }
    assert_eq!(
        portal(&app),
        None,
        "the portal entered the Redoubt while it has no dais"
    );

    // Back in the Redoubt: the portal stands on its dais, not beside it.
    teleport(&mut app, FLOOR_CELL, FLOOR, 3);
    frames(&mut app, 20);
    let back = portal(&app).expect("the portal stands in the Redoubt again");
    assert!(
        on_the_dais(back),
        "back in the Redoubt the portal stands at {back:?}, not on the dais at {DAIS:?}"
    );
}
