//! A server object is drawn only while it stands in a cell. The game draws objects through the
//! object lists of the cells their bodies are registered in, so an object left out of every cell,
//! because its block moved out of the nearest blocks, or because it was sent into a block that is
//! not whole yet, is not drawn at all; it is drawn again from the frame it stands in a cell.
//! Fixture: the retail dats' Holtburg (0xA9B4) and the blocks west of it, portals sent by `0xF745`
//! onto the ground, the player looking west at them; a device.

#![cfg(gpu)]

use super::common::{retail_store, test_gpu};
use std::sync::Arc;
use {dereth_scene::world_scene::SceneReads as _, dereth_scene::world_scene::SceneWrites as _};

use dereth_client_net::client_session::SessionEvent;
use dereth_client_runtime::character::CharacterInput;
use dereth_client_runtime::objects::ObjectStream;
use dereth_client_runtime::scene::SceneConfig;
use dereth_dat::RetailDatStore;
use dereth_primitives::num::math;
use dereth_primitives::{CellId, Frame, LandblockId, LocalTime, ObjectId, Position, Quat, Vec3};
use dereth_protocol::types::PublicWeenieDesc;
use dereth_protocol::types::{physicsdesc::flags, ObjDesc, PhysicsDesc, PositionWire};
use dereth_render::device::Gpu;
use dereth_scene::world_scene::WorldScene;

const PORTAL_SETUP: u32 = 0x0200_01B3;

/// `Item_CreateObject` (`0xF745`) for a portal at `cell`/`at`.
fn portal(id: ObjectId, cell: CellId, at: Vec3) -> SessionEvent {
    let body = dereth_protocol::write_body(&dereth_protocol::objects::ItemCreateObject(
        dereth_protocol::objects::ObjectCreatePayload {
            id,
            objdesc: ObjDesc::default(),
            physicsdesc: PhysicsDesc {
                bitfield: flags::SETUP | flags::POSITION,
                setup_id: Some(PORTAL_SETUP),
                position: Some(PositionWire {
                    objcell_id: cell.0,
                    frame: dereth_protocol::types::Frame {
                        origin: at.into(),
                        orientation: Quat::IDENTITY.into(),
                    },
                }),
                state: 0x0C0C,
                ..PhysicsDesc::default()
            },
            wdesc: PublicWeenieDesc {
                name: "Portal".into(),
                obj_type: 0x0001_0000,
                ..PublicWeenieDesc::default()
            },
        },
    ))
    .expect("the create encodes");
    SessionEvent::WorldObject {
        opcode: dereth_protocol::Opcode::ITEM_CREATE_OBJECT,
        body,
    }
}

/// The ground of `block` at `(x, y)`: its land cell and the point on it.
fn ground(scene: &WorldScene, block: u16, x: f32, y: f32) -> (CellId, Vec3) {
    let land = Arc::clone(scene.character.as_ref().expect("a body").land());
    let z = land
        .ground_height(LandblockId(block), x, y)
        .expect("the ground");
    let mut cell = LandblockId(block).cell(1);
    let mut o = Vec3::new(x, y, z);
    dereth_physics::landdefs::adjust_to_outside(&mut cell, &mut o);
    (cell, o)
}

/// The scene, its object stream and its clock, stepped in the application's order.
struct Run {
    store: Arc<RetailDatStore>,
    gpu: Gpu,
    scene: WorldScene,
    stream: ObjectStream,
    now: f64,
}

impl Run {
    fn new() -> Self {
        let store = retail_store();
        let mut gpu = test_gpu(640, 480);
        let region = dereth_world_data::landblock::load_region(&store).expect("the region");
        let cfg = SceneConfig {
            landblock: 0xA9B4,
            land_radius: 3,
            scenery_radius: 1,
            time_of_day: Some(0.5),
            ..SceneConfig::default()
        };
        let mut scene = WorldScene::load(&store, &mut gpu, cfg).expect("the scene loads");
        scene
            .attach_character(&store, &region, &mut gpu)
            .expect("the body is created");
        Self {
            store,
            gpu,
            scene,
            stream: ObjectStream::new(),
            now: 1.0,
        }
    }

    /// The body stands on `block`'s ground facing west, toward the portals.
    fn stand(&mut self, block: u16) {
        let (cell, o) = ground(&self.scene, block, 96.0, 96.0);
        let half = std::f32::consts::FRAC_PI_4;
        let west = Quat::new(math::cosf(half), 0.0, 0.0, math::sinf(half));
        self.scene
            .character
            .as_mut()
            .expect("a body")
            .teleport(Position::new(
                cell,
                Frame::new(Vec3::new(o.x, o.y, o.z + 1.0), west),
            ));
        self.scene.follow_character_now();
    }

    /// One frame; whether `id` stood in a cell, and whether the frame drew it.
    fn frame(&mut self, id: ObjectId) -> (bool, bool) {
        self.now += 1.0 / 30.0;
        let Self {
            store,
            gpu,
            scene,
            stream,
            now,
        } = self;
        // The application's order: the object sync and its physics half, the world's update, the
        // streaming and what it lets go, then the draw.
        scene
            .sync_objects(store, gpu, stream)
            .expect("the objects synchronise");
        {
            let c = scene.character.as_mut().expect("a body");
            stream.sync_physics_at(store, &mut c.world, LocalTime(*now));
        }
        scene.update(
            dereth_client_runtime::camera::CameraInput::default(),
            CharacterInput::default(),
            LocalTime(*now),
            1.0 / 30.0,
        );
        stream.publish_physics_cells(&mut scene.character.as_mut().expect("a body").world);
        scene.stream(store, gpu).expect("the blocks build");
        dereth_client_runtime::world_objects::release_objects_let_go(scene, stream);
        scene.reserve_upload_arena(gpu).expect("the arena");
        gpu.begin_frame().expect("begin");
        scene.draw(gpu).expect("draw");
        gpu.end_frame().expect("end");
        let c = scene.character.as_ref().expect("a body");
        let stands = c
            .world
            .by_object_id(id)
            .and_then(|h| c.world.get(h))
            .is_some_and(|b| b.cell.is_some());
        let drawn = scene.draw.drawn_objects().is_some_and(|d| d.contains(&id));
        (stands, drawn)
    }

    /// `n` frames: each draws `id` exactly when it stands in a cell. Returns how many it stood
    /// in.
    fn frames(&mut self, n: u32, id: ObjectId) -> u32 {
        let mut stood = 0;
        for i in 0..n {
            let (stands, drawn) = self.frame(id);
            assert_eq!(
                drawn, stands,
                "frame {i}: {id:?} drawn {drawn} while standing in a cell {stands}"
            );
            stood += u32::from(stands);
        }
        stood
    }
}

/// Behaviour: objects.draw.only-an-object-standing-in-a-cell-is-drawn
///
/// **A portal left out of every cell is not drawn, and is drawn again on the frame it stands in
/// a cell.** A portal on Holtburg's ground, seen from one block east, is drawn; two blocks east
/// Holtburg's block lets it go and it is not drawn, though it is in plain view and the client
/// still holds it; one block east again, it is drawn from the frame it stands.
#[test]
fn a_portal_left_out_of_every_cell_is_not_drawn_until_it_stands_again() {
    const PORTAL: ObjectId = ObjectId(0x7000_0401);
    let mut run = Run::new();
    run.stand(0xAAB4);
    let (cell, at) = ground(&run.scene, 0xA9B4, 96.0, 96.0);
    run.stream
        .apply_event(&portal(PORTAL, cell, at), LocalTime(run.now));
    assert!(run.frames(20, PORTAL) > 0, "the portal never stood");
    assert!(
        run.frame(PORTAL).1,
        "the premise: the portal is drawn, in view one block west"
    );

    run.stand(0xABB4);
    assert_eq!(
        run.frames(20, PORTAL),
        0,
        "the portal stands though its block left the nearest blocks"
    );
    assert!(
        run.stream.presence(PORTAL).is_some(),
        "the portal was forgotten"
    );

    run.stand(0xAAB4);
    assert!(run.frames(20, PORTAL) > 0, "the portal never stood again");
}

/// Behaviour: objects.draw.only-an-object-standing-in-a-cell-is-drawn
///
/// **A portal sent into a block that is not whole is not drawn until it stands there.** From one
/// block east of Holtburg, a portal sent onto the ground of 0xA8B4, two blocks west, waits out of
/// the world and is not drawn, though it is in view; once the player stands on Holtburg, 0xA8B4 is
/// one of the nearest blocks, and the portal is drawn from the frame it stands there.
#[test]
fn a_portal_sent_into_a_block_not_whole_is_not_drawn_until_it_stands() {
    const PORTAL: ObjectId = ObjectId(0x7000_0402);
    let mut run = Run::new();
    run.stand(0xAAB4);
    run.frames(10, PORTAL);
    let (cell, at) = ground(&run.scene, 0xA8B4, 96.0, 96.0);
    run.stream
        .apply_event(&portal(PORTAL, cell, at), LocalTime(run.now));
    assert_eq!(
        run.frames(20, PORTAL),
        0,
        "the portal stood in a block not whole"
    );
    assert!(run.stream.presence(PORTAL).is_some(), "the portal is held");

    run.stand(0xA9B4);
    assert!(run.frames(20, PORTAL) > 0, "the portal never stood");
}
