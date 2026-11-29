//! How the world comes back when the remaster is switched off: at a place in town, the remaster
//! drawing until the landscape is all built, then switched off through the preferences poll as
//! the player's box moves it, and Retail Look's frames drawn while the world's pictures are made
//! again, a few blocks a frame within a connected client's streaming budget. It prints, frame by
//! frame, the time each took, the blocks still owed and the textures the device holds, and how
//! long the world took to come back; with a still of the frames it names.
//!
//! Fixture: the retail dats (`DERETH_TEST_DAT_DIR`) and a hardware device.
//!
//! - `DERETH_REMASTER_OFF_STATION`: the station drawn (default `holtburg`).
//! - `DERETH_REMASTER_OFF_RADIUS`: the landscape's draw distance, blocks (default 8, the
//!   client's).
//! - `DERETH_REMASTER_OFF_BUDGET_MS`: the streaming budget a frame (default 4, a connected
//!   client's).
//! - `DERETH_REMASTER_OFF_DIR`: where the stills go, `off-<frame>.png`, frame 0 the last the
//!   remaster drew.
//!
//! Behaviour: none (an instrument)

#![cfg(gpu)]
#![cfg(feature = "remaster")]

use std::time::Instant;

use dereth_client_runtime::render_prefs::FidelityPreferences;
use dereth_render::device::{DeviceConfig, Gpu};
use dereth_scene::world_scene::SceneWrites;

use super::stations::{capture, write_png, Shot};

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// The frames a still is written for.
const STILLS: [usize; 9] = [0, 1, 2, 4, 8, 16, 32, 64, 128];

/// The remaster switched off where the station stands, its world brought back frame by frame.
#[test]
#[ignore = "instrument: prints how the world comes back when the remaster is switched off; run with --ignored"]
fn the_world_coming_back_when_the_remaster_is_switched_off() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let name = env("DERETH_REMASTER_OFF_STATION").unwrap_or_else(|| "holtburg".to_owned());
    let mut station = super::remaster_frames::stations(&store, &[name.as_str()])
        .pop()
        .unwrap_or_else(|| panic!("the {name} station"));
    station.land_radius = env("DERETH_REMASTER_OFF_RADIUS").map_or(8, |v| v.parse().unwrap_or(8));
    let budget = env("DERETH_REMASTER_OFF_BUDGET_MS").map_or(4, |v| v.parse().unwrap_or(4));
    let dir = env("DERETH_REMASTER_OFF_DIR").map(std::path::PathBuf::from);
    if let Some(d) = &dir {
        std::fs::create_dir_all(d).expect("the stills' folder");
    }
    let cfg = DeviceConfig {
        width: 1280,
        height: 720,
        remaster: true,
        ..DeviceConfig::default()
    };
    let mut gpu = Gpu::new_on(crate::common::remaster_backend(), None, &cfg).expect("a device");
    let mut shot = Shot::open(&store, &mut gpu, &station);
    shot.poll(&mut gpu);
    let poll = |shot: &mut Shot, gpu: &mut Gpu, on: bool| {
        shot.scene.draw.cfg.render.fidelity =
            FidelityPreferences::parse_switch(if on { "Remaster=1" } else { "off" })
                .expect("a fidelity spec");
        shot.scene
            .update_from_preferences(&store, gpu)
            .expect("the preferences poll");
    };
    let classic = gpu.live_textures();
    poll(&mut shot, &mut gpu, true);
    shot.scene.draw.cfg.stream_budget = Some(std::time::Duration::from_millis(budget));
    let mut settle = 0;
    while shot.scene.draw.pending_slot_count() > 0 || settle < 30 {
        shot.step(&mut gpu);
        settle += 1;
        assert!(
            settle < 2000,
            "the remaster's world never finished building"
        );
    }
    let held = gpu.live_textures();
    let save = |gpu: &mut Gpu, frame: usize| {
        if let Some(d) = &dir {
            let rgba = capture(gpu);
            let (w, h) = gpu.size();
            write_png(&d.join(format!("off-{frame:03}.png")), w, h, &rgba);
        }
    };
    save(&mut gpu, 0);
    eprintln!(
        "{name}, radius {}, budget {budget} ms: Retail Look held {classic} textures, the remaster {held}",
        station.land_radius
    );
    let t = Instant::now();
    poll(&mut shot, &mut gpu, false);
    let poll_ms = t.elapsed().as_secs_f64() * 1e3;
    eprintln!(
        "switched off: the poll took {poll_ms:.1} ms, {} blocks owed",
        shot.scene.draw.pending_slot_count()
    );
    let mut frame = 0;
    let mut slowest: f64 = 0.0;
    loop {
        frame += 1;
        let f = Instant::now();
        shot.step(&mut gpu);
        let ms = f.elapsed().as_secs_f64() * 1e3;
        slowest = slowest.max(ms);
        let owed = shot.scene.draw.pending_slot_count();
        eprintln!(
            "frame {frame}: {ms:.1} ms, {owed} blocks owed, {} textures",
            gpu.live_textures()
        );
        if STILLS.contains(&frame) {
            save(&mut gpu, frame);
        }
        if owed == 0 {
            break;
        }
        assert!(frame < 2000, "the world never came back");
    }
    eprintln!(
        "the world came back in {frame} frames, {:.0} ms after the switch, slowest frame {slowest:.1} ms; {} textures",
        t.elapsed().as_secs_f64() * 1e3,
        gpu.live_textures()
    );
    save(&mut gpu, frame);
}
