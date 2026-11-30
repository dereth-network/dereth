//! What the remaster's frames cost around the window going to the background and coming back: at
//! a place, with the player's boxes, frames drawn in the foreground, then in the background, then
//! in the foreground again, the clock held. For each frame it prints the size drawn, the
//! processor's time for the step (the frame recorded and handed to the device), the device's time
//! for the remaster's passes, the water's mirror's share, and the textures and pipelines the
//! device has made, so a frame that made or built anything at the switch shows. Each frame is
//! waited for before the next, so each is timed alone; then the same again drawn back to back, the
//! step's time then taking in the device's.
//!
//! Fixture: the retail dats (`DERETH_TEST_DAT_DIR`) and a hardware device.
//!
//! - `DERETH_BACKGROUND_PLACE`: a report line to stand at (default a lake under hills, water near
//!   and in view), or `DERETH_BACKGROUND_STATION`, a station's name.
//! - `DERETH_REMASTER_LOOK_BOXES`: the boxes, as `--fidelity` takes them, each set its own run
//!   when several are joined by `;` (default a fresh profile's with the remaster's box ticked,
//!   then the same with FSR at its default render scale).
//! - `DERETH_REMASTER_SIZE`: `WIDTHxHEIGHT` (default 2560x1440).
//! - `DERETH_BACKGROUND_FRAMES`: the frames drawn in each state (default 8).

#![cfg(gpu)]
#![cfg(feature = "remaster")]

use std::sync::Arc;
use std::time::Instant;

use dereth_client_runtime::render_prefs::FidelityPreferences;
use dereth_client_runtime::report::VisualReport;
use dereth_dat::RetailDatStore;
use dereth_render::device::{DeviceConfig, Gpu};
use dereth_scene::world_scene::RemasterLight;

use super::stations::{capture, report_station, Shot, Station};

/// A lake under hills at dusk, the camera on its bank looking across it.
const LAKE: &str = "dereth report 1; loc 0xA9B50011 [64.387108 22.052589 38.978706] 0.920786 \
                    0.000000 0.000000 -0.390069; camera 0xA9B5 [60.244957 18.04098 42.136875] \
                    yaw -0.8014121 pitch -0.27999994 cell 0xA9B50011; time 0.885; clock \
                    306487158.54054123; weather auto";

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// One frame's numbers.
struct Frame {
    background: bool,
    drawn: (u32, u32),
    step_ms: f64,
    device_ms: f64,
    mirror_ms: f64,
    textures: u64,
    pipelines: u64,
}

impl std::fmt::Display for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:<10} {:>4}x{:<4} step {:>7.2} ms  device {:>7.2} ms  mirror {:>6.2} ms  \
             textures {:>5}  pipelines {:>4}",
            if self.background {
                "background"
            } else {
                "foreground"
            },
            self.drawn.0,
            self.drawn.1,
            self.step_ms,
            self.device_ms,
            self.mirror_ms,
            self.textures,
            self.pipelines,
        )
    }
}

/// Draw one frame of `shot`, in the background or not; `wait`, the device finishes it before the
/// times of the frame before it are read (the device's times come back a frame late).
fn frame(shot: &mut Shot, gpu: &mut Gpu, background: bool, wait: bool) -> Frame {
    shot.scene.draw.set_remaster_background(background, gpu);
    let t = Instant::now();
    shot.step_held(gpu);
    let step_ms = t.elapsed().as_secs_f64() * 1000.0;
    let (mut device_ms, mut mirror_ms) = (f64::NAN, f64::NAN);
    if wait {
        let _ = capture(gpu);
        let passes = shot.scene.draw.remaster_timings(gpu);
        device_ms = passes.iter().map(|p| p.1).sum::<f64>() + 0.0;
        mirror_ms = passes
            .iter()
            .filter(|p| p.0 == "water mirrored")
            .map(|p| p.1)
            .sum::<f64>()
            + 0.0;
    }
    let c = shot.scene.draw.remaster_counts(gpu).unwrap_or_default();
    Frame {
        background,
        drawn: c.drawn,
        step_ms,
        device_ms,
        mirror_ms,
        textures: c.textures_made,
        pipelines: c.pipelines_built,
    }
}

/// Frames in the foreground, the background and the foreground again, `n` each, at `station`
/// with `boxes` on a device of `size`.
fn run(
    store: &Arc<RetailDatStore>,
    (station, report): (&Station, Option<&VisualReport>),
    boxes: &str,
    size: (u32, u32),
    n: usize,
) {
    let cfg = DeviceConfig {
        width: size.0,
        height: size.1,
        remaster: true,
        ..DeviceConfig::default()
    };
    let mut gpu = Gpu::new_on(crate::common::remaster_backend(), None, &cfg).expect("a device");
    println!("{} on {}", boxes, gpu.adapter_name());
    let mut shot = Shot::open(store, &mut gpu, station);
    if let Some(r) = report {
        shot.apply_report(r);
    }
    shot.scene.draw.cfg.render.fidelity =
        FidelityPreferences::parse_switch(boxes).expect("the boxes read");
    shot.poll(&mut gpu);
    shot.scene
        .draw
        .set_remaster_light(RemasterLight::Pixel, &mut gpu);
    shot.step_held(&mut gpu);
    shot.scene.wait_for_remaster_ground();
    for _ in 0..32 {
        shot.step_held(&mut gpu);
    }
    for wait in [true, false] {
        println!(
            "{}",
            if wait {
                "each frame waited for:"
            } else {
                "back to back:"
            }
        );
        let states = [false, true, false];
        let mut frames = Vec::new();
        for background in states {
            for _ in 0..n {
                frames.push(frame(&mut shot, &mut gpu, background, wait));
            }
        }
        // One more, for the last frame's times.
        let last = frame(&mut shot, &mut gpu, false, wait);
        // Each frame's own times are the next one's reading.
        for k in 0..frames.len() {
            let next = frames.get(k + 1).unwrap_or(&last);
            (frames[k].device_ms, frames[k].mirror_ms) = (next.device_ms, next.mirror_ms);
        }
        for (k, f) in frames.iter().enumerate() {
            let mark = if k > 0 && k % n == 0 { "switch ->" } else { "" };
            println!("  {mark:>9} {f}");
        }
    }
}

/// The frames around the window going to the background and back.
#[test]
#[ignore = "instrument: prints the remaster's frame costs around the background switch; run with --ignored"]
fn measure_the_frames_around_the_background_switch() {
    let _gpu = crate::common::gpu_lock();
    let store = crate::common::dats();
    let report = env("DERETH_BACKGROUND_STATION").is_none().then(|| {
        VisualReport::parse(&env("DERETH_BACKGROUND_PLACE").unwrap_or_else(|| LAKE.to_owned()))
            .expect("the place's report reads")
    });
    let station = report.as_ref().map_or_else(
        || {
            let name = env("DERETH_BACKGROUND_STATION").unwrap_or_else(|| "holtburg".to_owned());
            super::remaster_frames::stations(&store, &[name.as_str()])
                .pop()
                .unwrap_or_else(|| panic!("the {name} station"))
        },
        |r| report_station(r, Some(3)),
    );
    let size = env("DERETH_REMASTER_SIZE").map_or((2560, 1440), |_| super::remaster_frames::size());
    let fresh = dereth_client_contract::options::remaster::FEATURES
        .iter()
        .filter(|f| f.at_first)
        .fold("Remaster=1".to_owned(), |spec, f| {
            format!("{spec},{}=1", f.name.trim_start_matches("Fidelity."))
        });
    let boxes = env("DERETH_REMASTER_LOOK_BOXES")
        .unwrap_or_else(|| format!("{fresh};{fresh},RemasterUpscale=1"));
    let n = env("DERETH_BACKGROUND_FRAMES")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(8);
    for b in boxes.split(';') {
        run(&store, (&station, report.as_ref()), b.trim(), size, n);
    }
}
