//! A client with no sound device and nothing drawn: what it leaves out, and that its world is the
//! one it would have had.
//!
//! Behaviour: none (what a client that nothing is seen or heard of leaves out)

use super::*;
use crate::present::{NullPresentation, Presentation};
use crate::sim_present::SimPresentation;

/// Holtburg's block.
const HOLTBURG: u16 = 0xA9B4;

/// A client over the retail files with the older set beside them, no sound device, the verdicts
/// on the objects' looks asked for from start-up, drawing through `present`.
fn client(present: Box<dyn Presentation>) -> App<NullShell> {
    App::<NullShell>::bring_up(
        Config {
            headless: true,
            sound: false,
            object_identity_ms: Some(3),
            dat_dir: dereth_dat::testing::both_sets_dir(),
            preferences_file: std::path::PathBuf::from("a folder that is not there/prefs.ini"),
            ..Config::default()
        },
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(present),
    )
    .expect("the client starts")
}

#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_client_with_no_sound_device_reads_its_sound_tables_and_no_wave() {
    let mut app = client(Box::new(SimPresentation::new(64, 64)));
    let mut shell = NullShell;
    app.start_shell(&mut shell).expect("the shell starts");
    app.load_static_scene(crate::scene::SceneConfig {
        landblock: HOLTBURG,
        character: true,
        ..crate::scene::SceneConfig::default()
    })
    .expect("the world loads");
    for _ in 0..60 {
        assert!(app.frame(&mut shell));
    }
    let audio = app.audio.as_ref().expect("the sound system");
    assert!(!audio.has_device());
    assert!(audio.stats.tables_loaded > 1, "{:?}", audio.stats);
    assert_eq!(audio.stats.waves_created, 0);
    assert_eq!(audio.stats.wave_decode_failures, 0);
}

#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_client_that_draws_no_objects_works_out_no_verdicts_on_their_looks() {
    let blind: [Box<dyn Presentation>; 2] = [
        Box::new(NullPresentation::new(64, 64)),
        Box::new(SimPresentation::new(64, 64)),
    ];
    for present in blind {
        let app = client(present);
        assert!(app.object_identity.is_none());
        // The files and the time to do it in are there: what is missing is anyone to draw them.
        let cfg = app.cfg.scene_config();
        let budget = cfg.object_identity_budget.expect("a share of each frame");
        assert!(ObjectIdentityPrep::start(&app.store, budget, false).is_some());
    }
}
