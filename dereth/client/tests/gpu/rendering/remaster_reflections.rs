//! The remaster's water reflections: the mirror the water reflects drawn only while water stands
//! in the view, and as large as the player's Water reflections option asks.
//!
//! Fixture: the retail dats (`DERETH_TEST_DAT_DIR`) and a hardware Vulkan 1.3 device (or Direct3D
//! 12, as `DERETH_TEST_RENDERER` asks).

#![cfg(gpu)]
#![cfg(feature = "remaster")]

use std::sync::Arc;

use dereth_client_runtime::render_prefs::FidelityPreferences;
use dereth_client_runtime::report::VisualReport;
use dereth_dat::RetailDatStore;
use dereth_render::device::{DeviceConfig, Gpu};
use dereth_scene::world_scene::{RemasterLight, SceneWrites};

use crate::instruments::stations::{capture, report_station, Shot};

const W: u32 = 640;
const H: u32 = 480;

/// A lake under hills at dusk, the camera on its bank looking across it: water near and in view.
const LAKE: &str = "dereth report 1; loc 0xA9B50011 [64.387108 22.052589 38.978706] 0.920786 \
                    0.000000 0.000000 -0.390069; camera 0xA9B5 [60.244957 18.04098 42.136875] \
                    yaw -0.8014121 pitch -0.27999994 cell 0xA9B50011; time 0.885; clock \
                    306487158.54054123; weather auto";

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

/// The lake with the remaster's `[Fidelity]` boxes as `spec` says, polled as the application
/// polls them, its camera tilted up `up` radians from the report's, stepped until its ground is in
/// and a few frames more with the clock held.
fn open(store: &Arc<RetailDatStore>, gpu: &mut Gpu, spec: &str, up: f32) -> Shot {
    let mut report = VisualReport::parse(LAKE).expect("the report reads");
    if let Some(c) = report.camera.as_mut() {
        c.pitch += up;
    }
    let st = report_station(&report, Some(3));
    let mut shot = Shot::open(store, gpu, &st);
    shot.apply_report(&report);
    shot.scene.draw.cfg.render.fidelity =
        FidelityPreferences::parse_switch(spec).expect("a fidelity spec");
    let work = shot
        .scene
        .update_from_preferences(store, gpu)
        .expect("the preferences poll");
    assert_eq!(work.remaster_refused, None, "{spec}");
    shot.scene
        .draw
        .set_remaster_light(RemasterLight::Pixel, gpu);
    shot.step_held(gpu);
    shot.scene.wait_for_remaster_ground();
    for _ in 0..8 {
        shot.step_held(gpu);
    }
    shot
}

/// **The mirror is drawn only while water is in view**: on the lake's bank, looking across it,
/// the water's mirror is drawn; looking up at the sky, the lake below the view and well within
/// the mirror's reach, none is, and the frame still draws.
///
/// Behaviour: remaster.water.the-mirror-is-drawn-only-while-water-is-in-view
#[test]
fn the_water_is_mirrored_only_while_water_stands_in_the_view() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let mirror = |up: f32| {
        let mut gpu = device();
        let mut shot = open(&store, &mut gpu, &fresh_profile(""), up);
        shot.step_held(&mut gpu);
        let size = shot.scene.draw.remaster_mirror_size(&mut gpu);
        (size, capture(&mut gpu))
    };
    let (toward, _) = mirror(0.0);
    assert!(
        toward.is_some(),
        "looking across the lake, its mirror is drawn"
    );
    let (away, frame) = mirror(1.3);
    assert_eq!(away, None, "looking up at the sky, no mirror");
    assert!(frame.iter().any(|b| *b > 16), "the frame still draws");
}

/// **Water reflections draw the mirror at Full or a quarter of it**: a quarter at first, half the
/// frame's size each way at Full and a quarter each way at Quarter, and the water reflects the
/// same scene either way, a little softer at Quarter. The grass and the flowers stay off: their
/// blades are laid in an order the device's threads settle anew each run, and where two meet at
/// one depth a frame differs from another device's by a level there.
///
/// Behaviour: remaster.water.quarter-reflections-draw-a-quarter-of-the-mirror
#[test]
fn water_reflections_draw_the_mirror_at_full_or_a_quarter_of_it() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let mut sizes = Vec::new();
    let mut frames = Vec::new();
    for reflections in ["", ",RemasterReflections=1", ",RemasterReflections=2"] {
        let spec = format!("RemasterGrass=0,RemasterFlowers=0{reflections}");
        let mut gpu = device();
        let mut shot = open(&store, &mut gpu, &fresh_profile(&spec), 0.0);
        shot.step_held(&mut gpu);
        sizes.push(shot.scene.draw.remaster_mirror_size(&mut gpu));
        frames.push(capture(&mut gpu));
    }
    assert_eq!(sizes[0], Some((W / 4, H / 4)), "a quarter at first");
    assert_eq!(sizes[1], Some((W / 2, H / 2)), "Full");
    assert_eq!(sizes[2], Some((W / 4, H / 4)), "Quarter");
    assert_eq!(frames[0], frames[2], "at first is Quarter");
    let total: u64 = frames[1]
        .iter()
        .zip(&frames[2])
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    #[allow(clippy::cast_precision_loss)] // a frame's bytes
    let apart = total as f64 / frames[1].len() as f64;
    eprintln!("Full and Quarter: {apart:.3} levels apart");
    assert!(apart > 0.0, "a quarter is softer");
    assert!(apart < 2.0, "the same reflections: {apart:.3} levels apart");
}
