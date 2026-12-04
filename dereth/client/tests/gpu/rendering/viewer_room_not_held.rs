//! A viewer whose room the scene holds no drawing of still sees the world. The client holds solid
//! only the rooms it draws, so the camera never comes to stand in such a room; the drawing keeps a
//! guard for it all the same. Walked from a room it has not drawn, the frame would draw nothing at
//! all, neither the land nor the objects nor the body; it is drawn as from outdoors instead.
//! Fixture: the retail dats' Holtburg (landblock 0xA9B4), a body standing outdoors, and the
//! viewer's cell set by the test to a room id of the block two north, which the window holds
//! without its rooms.
//! Behaviour: none (a guard for a state the client no longer reaches; the test sets the room)

#![cfg(gpu)]

use dereth_client_runtime::character::CharacterInput;
use dereth_client_runtime::objects::ObjectStream;
use dereth_client_runtime::present::Scene as _;
use dereth_primitives::{CellId, LocalTime};
use {dereth_client_runtime::scene::SceneConfig, dereth_scene::world_scene::WorldScene};
use {dereth_scene::world_scene::SceneReads as _, dereth_scene::world_scene::SceneWrites as _};

const W: u32 = 320;
const H: u32 = 240;

/// A room of the block two north of Holtburg: held by the window, which grows no scenery and
/// draws no rooms there.
const UNHELD_ROOM: u32 = 0xA9B6_0100;

/// Pixels that are not the black clear.
fn painted(rgba: &[u8]) -> usize {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .filter(|p| (p[0], p[1], p[2]) != (0, 0, 0))
        .count()
}

#[test]
fn a_viewer_in_a_room_the_scene_does_not_draw_still_sees_the_world() {
    let store = crate::common::dats();
    let mut gpu = crate::common::test_gpu(W, H);
    let region = dereth_world_data::landblock::load_region(&store).expect("the region decodes");
    let cfg = SceneConfig {
        landblock: 0xA9B4,
        time_of_day: Some(0.5),
        scenery_radius: 1,
        land_radius: 2,
        ..SceneConfig::default()
    };
    let mut scene = WorldScene::load(&store, &mut gpu, cfg).expect("the scene loads");
    scene
        .attach_character(&store, &region, &mut gpu)
        .expect("the body is created");
    let mut stream = ObjectStream::new();
    let mut t = 0.0f64;
    let mut frame = |scene: &mut WorldScene, room: Option<u32>| -> Vec<u8> {
        t += dereth_client_runtime::platform::clock::HEADLESS_STEP;
        scene
            .sync_objects(&store, &mut gpu, &mut stream)
            .expect("sync_objects");
        scene.update(
            dereth_client_runtime::camera::CameraInput::default(),
            CharacterInput::default(),
            LocalTime(t),
            1.0 / 30.0,
        );
        dereth_client_runtime::camera::update_viewer(
            scene,
            dereth_client_runtime::camera::CameraInput::default(),
            LocalTime(t),
            dereth_client_runtime::platform::clock::HEADLESS_STEP,
        );
        if let Some(room) = room {
            scene.character.as_mut().expect("a body").camera.viewer_cell = Some(CellId(room));
        }
        scene.stream(&store, &mut gpu).expect("stream");
        scene
            .reserve_upload_arena(&mut gpu)
            .expect("reserve the arena");
        gpu.begin_frame().expect("begin");
        scene.draw(&mut gpu).expect("draw");
        gpu.end_frame().expect("end");
        gpu.capture().expect("capture").to_rgba()
    };
    for _ in 0..8 {
        frame(&mut scene, None);
    }
    let outdoors = frame(&mut scene, None);
    assert_eq!(
        scene.room_not_drawn(),
        None,
        "outdoors, the viewer's cell is drawn"
    );
    let seen = painted(&outdoors);
    assert!(
        seen > (W * H / 2) as usize,
        "the control draws the world: {seen} px"
    );

    let in_room = frame(&mut scene, Some(UNHELD_ROOM));
    let not_drawn = scene
        .room_not_drawn()
        .expect("the viewer's room is not drawn");
    assert_eq!(
        not_drawn.room,
        CellId(UNHELD_ROOM),
        "the viewer's room is one the scene holds no drawing of"
    );
    assert_eq!(
        (
            not_drawn.room_block(),
            not_drawn.viewer_block,
            not_drawn.blocks_apart()
        ),
        ((0xA9, 0xB6), Some((0xA9, 0xB4)), Some(2)),
        "it names the room's block and the window's"
    );
    let still = painted(&in_room);
    assert!(
        still * 10 >= seen * 9,
        "the world is still drawn from that room: {still} px against {seen} outdoors"
    );
}
