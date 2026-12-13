//! A floor under the world's ambient light, as a plugin sets it: drawn in an enclosed room, whose
//! own ambient is the flat 0.2 white of a room that does not see outside, it lifts every channel
//! of the ambient to the floor and draws the room brighter; drawn outdoors at noon, whose own
//! ambient is already brighter than the floor, it changes nothing. Fixture: the retail dats'
//! training academy (0x8602), in the room a new character enters, and outdoor Holtburg at noon,
//! each drawn with a local body for a few frames with no floor and again with one.

#![cfg(gpu)]

use std::sync::Arc;

use dereth_client_runtime::character::CharacterInput;
use dereth_client_runtime::frame_hook::WorldLight;
use dereth_client_runtime::objects::ObjectStream;
use dereth_client_runtime::scene::SceneConfig;
use dereth_dat::RetailDatStore;
use dereth_primitives::{CellId, LocalTime};
use dereth_render::device::Gpu;
use dereth_scene::world_scene::{SceneReads, SceneWrites, WorldScene};
use dereth_world_data::landblock::DEFAULT_LANDBLOCK;

const W: u32 = 400;
const H: u32 = 300;

/// The academy room a new character enters: an enclosed cell, which sees nothing outside.
const ENCLOSED: CellId = CellId(0x8602_01AD);

/// The floor a plugin sets: a white above the enclosed room's own 0.2 and below noon's ambient
/// outdoors.
const FLOOR: u32 = 0x60_6060;

/// Frames drawn before the capture.
const FRAMES: u32 = 6;

/// What one drawing showed: the world's light, the ambient render state its view was drawn with,
/// and the last frame's pixels.
struct Drawn {
    light: WorldLight,
    state: u32,
    view: u32,
    rgba: Vec<u8>,
}

/// The scene of `cfg` with its body, `floor` set under its ambient light before the first frame,
/// drawn for [`FRAMES`] frames; its textures are let go before it is dropped.
fn drawn(store: &Arc<RetailDatStore>, gpu: &mut Gpu, cfg: SceneConfig, floor: u32) -> Drawn {
    let region = dereth_world_data::landblock::load_region(store).expect("the region decodes");
    let mut scene = WorldScene::load(store, gpu, cfg).expect("the scene loads");
    scene
        .attach_character(store, &region, gpu)
        .expect("the body is created");
    scene.draw.set_ambient_floor(floor);
    let mut stream = ObjectStream::new();
    let mut rgba = Vec::new();
    for i in 0..FRAMES {
        let t = f64::from(i + 1) * dereth_client_runtime::platform::clock::HEADLESS_STEP;
        scene
            .sync_objects(store, gpu, &mut stream)
            .expect("sync_objects");
        scene.update(
            dereth_client_runtime::camera::CameraInput::default(),
            CharacterInput::default(),
            LocalTime(t),
            1.0 / 30.0,
        );
        scene.stream(store, gpu).expect("stream");
        scene.reserve_upload_arena(gpu).expect("reserve the arena");
        gpu.begin_frame().expect("begin");
        scene.draw(gpu).expect("draw");
        gpu.end_frame().expect("end");
        rgba = gpu.capture().expect("capture").to_rgba();
    }
    let out = Drawn {
        light: scene.world_light(),
        state: scene.world_ambient_state(),
        view: scene.view_params(W, H).lights.ambient,
        rgba,
    };
    scene.release_textures(gpu);
    out
}

/// The mean of the pixels' channels.
fn mean(rgba: &[u8]) -> f64 {
    let (sum, n) = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .fold((0u64, 0u64), |(s, n), p| {
            (
                s + u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]),
                n + 3,
            )
        });
    #[allow(clippy::cast_precision_loss)] // a frame's channel sums
    {
        sum as f64 / n.max(1) as f64
    }
}

/// How many pixels are drawn darker in `b` than in `a`, by more than 2 in some channel.
fn darker(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(p, q)| {
            p.iter()
                .zip(q.iter())
                .take(3)
                .any(|(x, y)| y.saturating_add(2) < *x)
        })
        .count()
}

/// How many pixels differ by more than 2 in some channel.
fn changed(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(p, q)| {
            p.iter()
                .zip(q.iter())
                .take(3)
                .any(|(x, y)| x.abs_diff(*y) > 2)
        })
        .count()
}

/// Behaviour: rendering.lighting.a-floor-under-the-worlds-light-lifts-an-enclosed-room-and-leaves-a-brighter-place-as-it-is
/// The enclosed academy room is drawn with its own 0.2 white ambient (0x333333) and no floor; with
/// a brighter floor every channel of the ambient the world is drawn with is the floor's, the
/// read without the floor is still the room's own, and the room is drawn brighter across the
/// frame, no pixel darker. Outdoor Holtburg at noon has an ambient brighter than the floor in every channel, and is
/// drawn with the same ambient and the same pixels with the floor as without it.
#[test]
fn a_floor_under_the_worlds_light_lifts_an_enclosed_room_and_leaves_noon_outdoors_as_it_is() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let mut gpu = crate::common::test_gpu(W, H);
    let room = || SceneConfig {
        landblock: 0x8602,
        start_cell: Some(ENCLOSED),
        time_of_day: Some(0.5),
        ..SceneConfig::default()
    };
    let dark = drawn(&store, &mut gpu, room(), 0);
    assert_eq!(
        (
            dark.light.ambient,
            dark.light.without_floor,
            dark.state,
            dark.view
        ),
        (0x33_3333, 0x33_3333, 0xFF33_3333, 0xFF33_3333),
        "the enclosed room's own ambient is the 0.2 white of a room that sees nothing outside"
    );
    let lit = drawn(&store, &mut gpu, room(), FLOOR);
    assert_eq!(
        (lit.light.ambient, lit.light.without_floor),
        (FLOOR, 0x33_3333),
        "the floor lifts each channel of the room's ambient to its own"
    );
    assert_eq!(
        (lit.state, lit.view),
        (0xFF00_0000 | FLOOR, 0xFF00_0000 | FLOOR),
        "the room is drawn with the floored ambient"
    );
    let (before, after) = (mean(&dark.rgba), mean(&lit.rgba));
    let (moved, dimmed) = (
        changed(&dark.rgba, &lit.rgba),
        darker(&dark.rgba, &lit.rgba),
    );
    eprintln!(
        "enclosed room {:#010X}: mean {before:.1} -> {after:.1}, {moved} pixels changed, \
         {dimmed} darker",
        ENCLOSED.0
    );
    assert!(
        after > before + 2.0 && moved > 20_000 && dimmed == 0,
        "the floor does not light the room: mean {before:.1} -> {after:.1}, {moved} pixels \
         changed, {dimmed} darker"
    );

    let noon = || SceneConfig {
        landblock: DEFAULT_LANDBLOCK,
        time_of_day: Some(0.5),
        ..SceneConfig::default()
    };
    let day = drawn(&store, &mut gpu, noon(), 0);
    let sky = day.light.ambient;
    eprintln!("noon outdoors: ambient {sky:#08X}");
    assert!(
        [16, 8, 0]
            .iter()
            .all(|s| (sky >> s) & 0xFF > (FLOOR >> s) & 0xFF),
        "noon's ambient {sky:#08X} is not above the floor in every channel"
    );
    let floored = drawn(&store, &mut gpu, noon(), FLOOR);
    assert_eq!(
        (
            floored.light.ambient,
            floored.light.without_floor,
            floored.view
        ),
        (sky, sky, day.view),
        "a floor below the sky's ambient changes nothing"
    );
    assert_eq!(
        changed(&day.rgba, &floored.rgba),
        0,
        "noon outdoors is drawn differently with a floor below its ambient"
    );
}
