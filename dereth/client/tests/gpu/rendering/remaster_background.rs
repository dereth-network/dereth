//! The remaster while the window is in the background: drawn at half the display's size each way
//! into the corner of the targets the player's settings made, without the water's mirror, the
//! grass's motion or the upscaler, and nothing made or let go on the way in or out; and once the
//! window is the active one again, the frame the player's settings draw.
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
use dereth_scene::world_scene::{RemasterCounts, RemasterLight, SceneWrites};

use crate::instruments::stations::{capture, report_station, Shot};

const W: u32 = 640;
const H: u32 = 480;

/// A lake under hills at dusk, the camera on its bank looking across it: water near and in view,
/// and grass on the bank.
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
/// polls them, its light per pixel, stepped until its ground is in and a few frames more with the
/// clock held.
fn open(store: &Arc<RetailDatStore>, gpu: &mut Gpu, spec: &str) -> Shot {
    let report = VisualReport::parse(LAKE).expect("the report reads");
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

/// Step `shot` one frame with the window in the background or not, the clock held; what the
/// remaster counted for it.
fn step(shot: &mut Shot, gpu: &mut Gpu, background: bool) -> RemasterCounts {
    shot.scene.draw.set_remaster_background(background, gpu);
    shot.step_held(gpu);
    shot.scene
        .draw
        .remaster_counts(gpu)
        .expect("the remaster drew")
}

/// How far apart two frames are: the mean difference in levels a channel.
fn apart(a: &[u8], b: &[u8]) -> f64 {
    let total: u64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    #[allow(clippy::cast_precision_loss)] // a frame's bytes
    let mean = total as f64 / a.len().max(1) as f64;
    mean
}

/// **A frame in the background is drawn at half the display's size without the mirror, the
/// grass's motion or the upscaler, and makes nothing**: with the water's mirror, the grass's
/// motion and FSR at three quarters drawn as the player's settings ask, the frames in the
/// background draw half the display each way with none of them, and neither they nor the frames
/// after the window is active again make a texture or build a pipeline. Back in the foreground,
/// each is drawn again at the player's render size.
///
/// Behaviour: remaster.background.a-background-frame-draws-less-and-makes-nothing
#[test]
fn a_background_frame_is_drawn_at_half_size_without_the_mirror_the_grass_motion_or_the_upscaler() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let mut gpu = device();
    let mut shot = open(
        &store,
        &mut gpu,
        &fresh_profile("RemasterUpscale=1,RemasterScale=75"),
    );
    let before = step(&mut shot, &mut gpu, false);
    eprintln!("foreground: {before:?}");
    assert_eq!(before.drawn, (480, 360), "three quarters each way");
    assert!(before.mirrored, "the lake's mirror is drawn");
    assert!(before.upscaled, "FSR draws");
    assert!(before.grass_motion, "the grass writes its motion");

    for k in 0..4 {
        let away = step(&mut shot, &mut gpu, true);
        assert_eq!(away.drawn, (W / 2, H / 2), "frame {k}: half the display");
        assert!(!away.mirrored, "frame {k}: no mirror");
        assert!(!away.upscaled, "frame {k}: no upscaler");
        assert!(!away.grass_motion, "frame {k}: no grass motion");
        assert!(away.water, "frame {k}: the water is still drawn");
        assert_eq!(
            away.textures_made, before.textures_made,
            "frame {k}: no texture made"
        );
        assert_eq!(
            away.pipelines_built, before.pipelines_built,
            "frame {k}: no pipeline built"
        );
    }

    let back = step(&mut shot, &mut gpu, false);
    assert_eq!(back.drawn, before.drawn, "the player's render size");
    assert!(back.mirrored && back.upscaled && back.grass_motion);
    assert_eq!(back.textures_made, before.textures_made, "no texture made");
    assert_eq!(back.pipelines_built, before.pipelines_built);
}

/// **Back in the foreground the frame is the one the player's settings draw**: with the smoothing
/// and no upscaler, a frame in the background is drawn at half the display's size, and once the
/// window is active again each frame is drawn at the display's, with the mirror, and its picture
/// settles back toward the one a window that never went to the background shows, the smoothing
/// gathering its frames again; nothing is made either way.
///
/// Behaviour: remaster.background.the-active-window-draws-as-the-players-settings-ask-again
#[test]
fn back_in_the_foreground_the_frame_is_the_one_the_players_settings_draw() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    // The lake drawn a while, then `away` frames in the background, then 24 in the foreground:
    // the counts before and after, and every frame from the first in the background on.
    let run = |away: usize| {
        let mut gpu = device();
        let mut shot = open(&store, &mut gpu, &fresh_profile(""));
        for _ in 0..16 {
            step(&mut shot, &mut gpu, false);
        }
        let before = step(&mut shot, &mut gpu, false);
        let mut frames = Vec::new();
        let mut counts = Vec::new();
        for k in 0..away + 25 {
            counts.push(step(&mut shot, &mut gpu, k < away));
            frames.push(capture(&mut gpu));
        }
        (before, counts, frames)
    };
    let (before, counts, away) = run(1);
    let (_, _, never) = run(0);
    assert_eq!(before.drawn, (W, H), "the display's size");
    assert_eq!(
        counts[0].drawn,
        (W / 2, H / 2),
        "half of it in the background"
    );
    for c in &counts[1..] {
        assert_eq!(c.drawn, (W, H), "the display's size again");
        assert!(c.mirrored, "the mirror again");
        assert_eq!(c.textures_made, before.textures_made, "no texture made");
        assert_eq!(
            c.pipelines_built, before.pipelines_built,
            "no pipeline built"
        );
    }
    let off: Vec<f64> = away.iter().zip(&never).map(|(a, b)| apart(a, b)).collect();
    eprintln!("levels from a window never in the background, frame by frame: {off:.3?}");
    let (first, last) = (off[0], off[off.len() - 1]);
    assert!(
        first > 0.5,
        "the background frame is drawn smaller: {first:.3}"
    );
    assert!(
        last < 0.5 && last < first / 4.0,
        "settled back: {last:.3} levels apart, from {first:.3}"
    );
}
