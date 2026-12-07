//! The remaster's grass and flowers draw the same frame every time: a held view of a meadow at
//! noon, grass and flowers on, drawn on one device after another, gives the same frame byte for
//! byte each time.
//!
//! Fixture: the retail dats (`DERETH_TEST_DAT_DIR`) and a hardware Vulkan 1.3 device (or Direct3D
//! 12, as `DERETH_TEST_RENDERER` asks).
//!
//! Behaviour: none (a property of the renderer: what a held view draws does not change)

#![cfg(gpu)]
#![cfg(feature = "remaster")]

use std::sync::Arc;

use dereth_client_runtime::render_prefs::FidelityPreferences;
use dereth_dat::RetailDatStore;
use dereth_render::device::{DeviceConfig, Gpu};
use dereth_scene::world_scene::{RemasterLight, SceneWrites};

use crate::instruments::stations::{capture, Clock, Place, Shot, Station, HOLTBURG};

const W: u32 = 640;
const H: u32 = 480;

/// A meadow by a cottage outside Holtburg at noon, at eye height and looking down a little: grass
/// and flowers fill most of the view.
fn meadow() -> Station {
    Station {
        name: "meadow",
        why: "a meadow by a cottage outside Holtburg at noon, at eye height, looking down into the grass",
        place: Place::Free {
            block: HOLTBURG,
            x: 40.0,
            y: 150.0,
            eye: 1.6,
            yaw: 0.8,
            pitch: -0.3,
        },
        clock: Clock::Sunny(0.5),
        weather: false,
        land_radius: 3,
    }
}

/// The remaster's box ticked in a fresh profile, with every box ticked there at first and `more`.
fn fresh_profile(more: &str) -> String {
    let mut spec = "Remaster=1".to_owned();
    for f in dereth_client_contract::options::remaster::FEATURES {
        if f.at_first {
            spec.push_str(&format!(",{}=1", f.name.trim_start_matches("Fidelity.")));
        }
    }
    if !more.is_empty() {
        spec.push(',');
        spec.push_str(more);
    }
    spec
}

fn device() -> Gpu {
    let cfg = DeviceConfig {
        width: W,
        height: H,
        remaster: true,
        debug: true,
        ..DeviceConfig::default()
    };
    let gpu = Gpu::new_on(crate::common::remaster_backend(), None, &cfg).expect("a device");
    assert_eq!(
        gpu.adapter_kind(),
        dereth_render::device::AdapterKind::Hardware,
        "{} is a software rasterizer",
        gpu.adapter_name()
    );
    gpu
}

/// A frame of the meadow on a device of its own with the remaster's `[Fidelity]` boxes as `spec`
/// says, its clock held, once its ground is in and a few frames more.
fn frame(store: &Arc<RetailDatStore>, spec: &str) -> Vec<u8> {
    let mut gpu = device();
    let mut shot = Shot::open(store, &mut gpu, &meadow());
    shot.scene.draw.cfg.render.fidelity =
        FidelityPreferences::parse_switch(spec).expect("a fidelity spec");
    let work = shot
        .scene
        .update_from_preferences(store, &mut gpu)
        .expect("the preferences poll");
    assert_eq!(work.remaster_refused, None, "{spec}");
    shot.scene
        .draw
        .set_remaster_light(RemasterLight::Pixel, &mut gpu);
    shot.step_held(&mut gpu);
    shot.scene.wait_for_remaster_ground();
    for _ in 0..8 {
        shot.step_held(&mut gpu);
    }
    capture(&mut gpu)
}

/// The pixels where two frames differ, as a share of the frame.
fn apart(a: &[u8], b: &[u8]) -> f64 {
    let differ = a
        .chunks(4)
        .zip(b.chunks(4))
        .filter(|(p, q)| p[..3] != q[..3])
        .count();
    #[allow(clippy::cast_precision_loss)] // a frame's pixels
    let share = differ as f64 / (a.len() / 4) as f64;
    share
}

/// **A held view of grass and flowers draws the same frame every time**: the meadow at noon, its
/// clock held, drawn on three devices one after another, gives byte for byte the same frame on
/// each; and the grass and flowers are in it, the frame without them differing over much of it.
/// (One frame and the next differ anyway: the anti-aliasing moves the view a little each frame.)
#[test]
fn a_held_view_of_grass_and_flowers_draws_the_same_frame_every_time() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let frames: Vec<Vec<u8>> = (0..3).map(|_| frame(&store, &fresh_profile(""))).collect();
    let bare = frame(&store, &fresh_profile("RemasterGrass=0,RemasterFlowers=0"));
    let grass = apart(&frames[0], &bare);
    eprintln!(
        "grass and flowers change {:.1}% of the frame; the other devices' frames differ over {:.4}% and {:.4}%",
        grass * 100.0,
        apart(&frames[0], &frames[1]) * 100.0,
        apart(&frames[0], &frames[2]) * 100.0
    );
    assert!(grass > 0.25, "the grass fills the view: {grass:.3}");
    assert!(
        frames[0] == frames[1],
        "the second device's frame is the same"
    );
    assert!(
        frames[0] == frames[2],
        "the third device's frame is the same"
    );
    let errors = dereth_render::vulkan::take_validation_errors();
    assert!(errors.is_empty(), "the validation layer: {errors:#?}");
}
