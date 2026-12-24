//! Frames of the fixed panels, drawn through the client's own presentation on a hardware device,
//! at 800 by 600 and on a wide screen: the screens of [`crate::common::fixed_scene`].
//!
//! Each frame is written to `DERETH_TEST_FIXED_PANEL_SHOTS` (default: `fixed-panels/` in cargo's
//! scratch folder for integration tests) as `<width>-<screen>.png`. They assert nothing; the
//! claims are the panels' own tests.

#![cfg(gpu)]

use super::options_shots::shoot_into;
use crate::common::{client_dir, fixed_scene, gpu_lock};

use dereth_client::app::App;

fn out_dir() -> std::path::PathBuf {
    std::env::var_os("DERETH_TEST_FIXED_PANEL_SHOTS").map_or_else(
        || std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("fixed-panels"),
        std::path::PathBuf::from,
    )
}

#[test]
#[ignore = "instrument: writes PNGs; run with DERETH_TEST_FIXED_PANEL_SHOTS set and --ignored"]
fn draw_the_screens_of_the_fixed_panels() {
    let _gpu = gpu_lock();
    for size in [(800, 600), (1920, 1080)] {
        let mut app = App::new(fixed_scene::config(size, client_dir()))
            .unwrap_or_else(|e| panic!("a headless App on a GPU device: {e:?}"));
        fixed_scene::show(&mut app, &mut |app, name| {
            shoot_into(app, &out_dir(), &format!("{}-{name}", size.0));
        });
    }
}
