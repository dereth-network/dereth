//! A converted world's glows in the remaster (`CD-ac2-glow-layer`): the additive cards of its own
//! effects are added to the finished frame in display values, as the classic look adds them, so
//! the remaster's linear light and smoothing dim them no more than retail's light alone does; and
//! the game's own effects draw as they always have.
//!
//! Fixture: Holtburg's candelabra (the particle stations' emitter) on the retail dats, its flames'
//! cards (`0x010016FD`, `0x01001689`, both additive) copied under ids of a converted land's own,
//! and its emitters pointed at the copies.

use std::sync::Arc;

use dereth_client_runtime::objects::ObjectStream;
use dereth_client_runtime::render_prefs::FidelityPreferences;
use dereth_client_runtime::scene::SceneConfig;
use dereth_dat::RetailDatStore;
use dereth_primitives::{DataId, LocalTime, Vec3};
use dereth_render::device::{DeviceConfig, Gpu};
use dereth_scene::world_scene::WorldScene;
use {dereth_scene::world_scene::SceneReads as _, dereth_scene::world_scene::SceneWrites as _};

use super::{converted_world, moved, store};

/// The candelabra's flames' cards, and the ids of a converted land's own their copies take.
const CARDS: [(u32, u32); 2] = [(0x0100_16FD, 0x0100_F6FD), (0x0100_1689, 0x0100_F689)];

/// The candelabra the camera looks at, where it stands in the scene's render space (the particle
/// stations' emitter).
const CANDELABRA: Vec3 = Vec3::new(77.609_375, -105.0, 97.505);

/// The remaster with retail's light alone, and with every box a player ticks (the linear light
/// and the smoothing among them).
const BOXES: [(&str, &str); 2] = [
    ("retail's light", "Remaster=1"),
    (
        "every box",
        crate::instruments::remaster_look_frames::EVERY_BOX,
    ),
];

/// A copy of `store`'s record `id` under `to`.
fn copied(store: &RetailDatStore, id: u32, to: u32) -> (DataId, Vec<u8>) {
    let mut bytes = store.read_portal(DataId(id)).expect("the record reads");
    bytes[..4].copy_from_slice(&to.to_le_bytes());
    (DataId(to), bytes)
}

/// The world's records: the flames' cards copied under a converted land's ids, and, when `used`,
/// every emitter that names one of them naming its copy instead.
fn records(store: &RetailDatStore, used: bool) -> Vec<(DataId, Vec<u8>)> {
    let mut out: Vec<(DataId, Vec<u8>)> = CARDS
        .iter()
        .map(|&(card, copy)| copied(store, card, copy))
        .collect();
    if used {
        for id in store.ids_of(dereth_dat::DbType::ParticleEmitter) {
            let mut bytes = store.read_portal(id).expect("the emitter reads");
            let mut named = false;
            for (card, copy) in CARDS {
                let (from, to) = (card.to_le_bytes(), copy.to_le_bytes());
                for at in 4..bytes.len().saturating_sub(3) {
                    if bytes[at..at + 4] == from {
                        bytes[at..at + 4].copy_from_slice(&to);
                        named = true;
                    }
                }
            }
            if named {
                out.push((id, bytes));
            }
        }
    }
    out
}

/// One frame of the candelabra drawn by the remaster under `boxes` from `store`, with its
/// particles drawn or not, on a device of its own; with how many items the frame added in the
/// glow layer.
fn candelabra(store: &Arc<RetailDatStore>, boxes: &str, particles: bool) -> (Vec<u8>, u32) {
    let device = DeviceConfig {
        width: 400,
        height: 300,
        remaster: true,
        ..DeviceConfig::default()
    };
    let mut gpu =
        Gpu::new_on(crate::common::remaster_backend(), None, &device).expect("a remaster device");
    let base = SceneConfig::default();
    let cfg = SceneConfig {
        character: false,
        scenery_radius: 2,
        time_of_day: Some(0.5),
        game_time: Some(0.0),
        particles,
        render: dereth_client_runtime::render_prefs::RenderPreferences {
            fidelity: FidelityPreferences::parse_switch(boxes).expect("the boxes read"),
            ..base.render
        },
        ..base
    };
    let mut scene = WorldScene::load(store, &mut gpu, cfg).expect("the scene loads");
    scene
        .update_from_preferences(store, &mut gpu)
        .expect("the preferences poll");
    assert!(
        scene.draw.remaster_on(),
        "the remaster did not start on this device"
    );
    scene.wait_for_remaster_ground();
    let mut stream = ObjectStream::new();
    let mut now = 0.0f64;
    let mut rgba = Vec::new();
    for frame in 0..64 {
        if frame == 4 {
            let o = scene
                .emitter_host_origins()
                .into_iter()
                .find(|o| {
                    let (dx, dy, dz) = (o.x - CANDELABRA.x, o.y - CANDELABRA.y, o.z - CANDELABRA.z);
                    dx * dx + dy * dy + dz * dz < 0.01
                })
                .expect("the candelabra is a live emitter");
            scene.camera.position = Vec3::new(o.x, o.y - 8.0, o.z + 1.5);
            scene.camera.yaw = 0.0;
            scene.camera.pitch = 0.0;
        }
        now += dereth_client_runtime::platform::clock::HEADLESS_STEP;
        scene
            .sync_objects(store, &mut gpu, &mut stream)
            .expect("sync_objects");
        scene.update(
            dereth_client_runtime::camera::CameraInput::default(),
            dereth_client_runtime::character::CharacterInput::default(),
            LocalTime(now),
            1.0 / 30.0,
        );
        scene.stream(store, &mut gpu).expect("stream");
        scene
            .update_from_preferences(store, &mut gpu)
            .expect("the preferences poll");
        scene
            .reserve_upload_arena(&mut gpu)
            .expect("reserve the arena");
        gpu.begin_frame().expect("begin");
        scene.draw(&mut gpu).expect("draw");
        gpu.end_frame().expect("end");
        rgba = gpu.capture().expect("capture").to_rgba();
    }
    let glow = scene
        .draw
        .remaster_counts(&mut gpu)
        .map_or(0, |c| c.glow_items);
    scene.release_textures(&mut gpu);
    (rgba, glow)
}

/// The light the particles add to a frame, summed over its pixels' color bytes, and the share of
/// it in red, green and blue: `on` less `off`, where it is more.
fn added(on: &[u8], off: &[u8]) -> (u64, [f64; 3]) {
    let mut per = [0u64; 3];
    for (p, q) in on.as_chunks::<4>().0.iter().zip(off.as_chunks::<4>().0) {
        for k in 0..3 {
            per[k] += u64::from(p[k].saturating_sub(q[k]));
        }
    }
    let total: u64 = per.iter().sum();
    #[allow(clippy::cast_precision_loss)] // sums of a frame's bytes
    let share = per.map(|c| c as f64 / total.max(1) as f64);
    (total, share)
}

/// A frame's bytes folded to one number (FNV-1a), to set beside another build's.
fn fingerprint(rgba: &[u8]) -> u64 {
    rgba.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

/// The retail world, the world holding the flames' cards' copies alone, and the world whose
/// emitters draw the copies, in `scratch`.
fn worlds(
    scratch: &dereth_dat::testing::ScratchDir,
) -> (
    Arc<RetailDatStore>,
    Arc<RetailDatStore>,
    Arc<RetailDatStore>,
) {
    let plain = Arc::new(store());
    let held = Arc::new(converted_world(scratch, "held", &records(&plain, false)));
    let used = Arc::new(converted_world(scratch, "used", &records(&plain, true)));
    (plain, held, used)
}

/// Behaviour: rendering.converted-content.the-remaster-adds-a-worlds-own-glows-to-the-finished-frame
/// **A converted world's flames keep their strength in the remaster.** Holtburg's candelabra,
/// its flames drawn with a converted land's own copies of their additive cards, adds as much
/// light to the remaster's frame with every box (its linear light, bloom and smoothing among
/// them) as with retail's light alone, in the same colors: its cards are added to the finished
/// frame in display values. Measured on the Mac: 4,192,709 against 4,243,924, 98.8%; the game's
/// own cards add 35% with every box.
///
/// Oracle: the retail dats, the flames' cards copied under a converted land's ids; a GPU device.
#[test]
fn a_converted_worlds_flames_add_as_much_light_with_every_box_as_with_retails_light_alone() {
    let _gpu = crate::common::gpu_lock();
    let scratch = dereth_dat::testing::ScratchDir::new("ac2-glow").expect("scratch");
    let (_, _, used) = worlds(&scratch);
    let lit = |boxes: &str, how: &str| {
        let (off, none) = candelabra(&used, boxes, false);
        let (on, glow) = candelabra(&used, boxes, true);
        assert_eq!(
            none, 0,
            "the frame without particles added a glow with {how}"
        );
        assert!(glow > 0, "the converted flames added no glow with {how}");
        added(&on, &off)
    };
    let (retail, retail_share) = lit(BOXES[0].1, BOXES[0].0);
    let (every, every_share) = lit(BOXES[1].1, BOXES[1].0);
    assert!(
        retail > 1_000_000,
        "the flames add next to nothing: {retail}"
    );
    #[allow(clippy::cast_precision_loss)] // sums of a frame's bytes
    let ratio = every as f64 / retail as f64;
    eprintln!(
        "the converted flames add {every} with every box, {retail} with retail's light \
         ({ratio:.3}); shares {every_share:.3?} and {retail_share:.3?}"
    );
    assert!(
        (0.95..=1.05).contains(&ratio),
        "with every box the converted flames add {ratio:.3} of the light they add with retail's \
         light alone"
    );
    for k in 0..3 {
        assert!(
            (every_share[k] - retail_share[k]).abs() < 0.02,
            "their colors moved: {every_share:.3?} against {retail_share:.3?}"
        );
    }
}

/// Behaviour: rendering.converted-content.the-games-own-flames-draw-in-the-remaster-as-they-always-have
/// **The game's own flames are untouched.** Holtburg's candelabra, its flames on their own
/// cards, adds nothing to the glow layer in the remaster, with retail's light alone and with
/// every box; and with retail's light it draws byte for byte the same beside a converted
/// land's copies of its cards that no emitter of it names. Two plain runs first, so "the same"
/// is a measurement. Each frame's fingerprint is printed, to set beside another build's.
///
/// Oracle: the retail dats, the flames' cards copied under a converted land's ids; a GPU device.
#[test]
fn the_games_own_flames_draw_in_the_remaster_as_they_always_have_beside_a_converted_worlds_cards() {
    let _gpu = crate::common::gpu_lock();
    let scratch = dereth_dat::testing::ScratchDir::new("ac2-glow-retail").expect("scratch");
    let (plain, held, _) = worlds(&scratch);
    for (how, boxes) in BOXES {
        let (a, glow) = candelabra(&plain, boxes, true);
        assert_eq!(glow, 0, "the game's own flames added a glow with {how}");
        eprintln!("the candelabra, {how}: {:016x}", fingerprint(&a));
        let (c, glow) = candelabra(&held, boxes, true);
        assert_eq!(
            glow, 0,
            "unused copies of the cards added a glow with {how}"
        );
        if how == BOXES[0].0 {
            let (b, _) = candelabra(&plain, boxes, true);
            assert_eq!(moved(&a, &b), 0, "two plain runs with {how} already differ");
            assert_eq!(
                moved(&a, &c),
                0,
                "unused copies of the cards moved the frame's pixels with {how}"
            );
        }
    }
}
