//! The remaster's targets that the frame uses one after another share their memory: its frames
//! with every box ticked, by the shore and in the town, are the frames it draws with each target
//! in memory of its own, byte for byte, and no two of the targets sharing are ever used at once.
//!
//! Fixture: the retail dats (`DERETH_TEST_DAT_DIR`) and a hardware device with the remaster.

#![cfg(gpu)]
#![cfg(feature = "remaster")]

use dereth_client_runtime::render_prefs::FidelityPreferences;
use dereth_render::device::{DeviceConfig, Gpu};

use crate::instruments::remaster_look_frames::EVERY_BOX;
use crate::instruments::stations::{capture, moved, Shot};

/// The frames drawn before the one compared: the anti-aliasing's and the occlusion's histories
/// gathered, the water's wake under way.
const FRAMES: usize = 12;

/// The last of [`FRAMES`] frames the remaster draws at `station`, its targets sharing memory or
/// each in its own.
fn drawn(station: &crate::instruments::stations::Station, shared: bool) -> Vec<u8> {
    let store = crate::common::dats();
    let cfg = DeviceConfig {
        width: 800,
        height: 450,
        remaster: true,
        debug: crate::common::remaster_backend() == dereth_render::device::Backend::Vulkan,
        ..DeviceConfig::default()
    };
    let mut gpu = Gpu::new_on(crate::common::remaster_backend(), None, &cfg).expect("a device");
    let mut shot = Shot::open(&store, &mut gpu, station);
    shot.scene.draw.cfg.render.fidelity =
        FidelityPreferences::parse_switch(EVERY_BOX).expect("a fidelity spec");
    shot.poll(&mut gpu);
    assert!(
        shot.scene.draw.remaster_on(),
        "{}: the remaster draws",
        station.name
    );
    assert!(
        shot.scene.draw.set_remaster_share_targets(&mut gpu, shared),
        "{}",
        station.name
    );
    for _ in 0..FRAMES {
        shot.step_held(&mut gpu);
    }
    let counts = shot
        .scene
        .draw
        .remaster_counts(&mut gpu)
        .expect("the remaster counted");
    assert_eq!(
        counts.frames,
        u64::try_from(FRAMES).unwrap_or(0),
        "{}: every frame drew",
        station.name
    );
    let pixels = capture(&mut gpu);
    drop(shot);
    drop(gpu);
    let errors = dereth_render::vulkan::take_validation_errors();
    assert!(errors.is_empty(), "the validation layer: {errors:#?}");
    pixels
}

/// By the shore (the water and the air each copy the world) and in the town, with every box
/// ticked: the frame drawn with the targets sharing memory is the frame drawn without, byte for
/// byte, and every frame of it drew, none refused for two targets sharing memory used at once.
///
/// Behaviour: remaster.memory.targets-used-one-after-another-share-their-memory
#[test]
fn targets_sharing_memory_draw_the_frame_drawn_without_byte_for_byte() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    for station in crate::instruments::remaster_frames::stations(&store, &["shore", "holtburg"]) {
        let alone = drawn(&station, false);
        let shared = drawn(&station, true);
        assert_eq!(
            moved(&shared, &alone),
            0,
            "{}: the frame with the targets sharing memory",
            station.name
        );
    }
}
