//! The plugin conformance runner against the desktop client's fixture over the plugin connection,
//! the client brought up on the retail dats with no graphics device: every case of the profiles it
//! claims that it plays passes, the rest are left out for what its fixture lacks, and the run
//! backs its claims (`dereth/client/conformance-claims.toml`).

use std::path::Path;

use dereth_client_runtime::config::Config;
use dereth_plugin_conformance::socket::{fresh_dir, SocketFixture};
use dereth_plugin_conformance::{run_suite, Claims, Options, Report};

/// The client's claims, committed beside it.
fn claims() -> Claims {
    Claims::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance-claims.toml"))
        .expect("the client's claims")
}

/// Behaviour: plugins.conformance.the-desktop-client-serves-the-runner-over-the-plugin-connection
#[test]
fn the_runner_plays_the_desktop_clients_cases_over_the_plugin_connection() {
    let d = dereth_dat::testing::dat_dir();
    assert!(
        dereth_dat::testing::have_dats(),
        "the retail dats are required at {} -- set DERETH_TEST_DAT_DIR",
        d.display()
    );
    let cfg = Config {
        headless: true,
        sound: false,
        ui: true,
        dat_dir: d,
        ..Config::default()
    };
    let mut app = crate::common::sim_app::new(cfg).expect("the application comes up");
    app.start_shell().expect("the UI comes up");
    app.load_first_pixel_scene()
        .expect("the first pixel's scene loads");
    let dir = fresh_dir("dereth-client-conformance").expect("a folder of its own");
    let file = dir.join("endpoint.json");
    let (to_frame, from_runner) = std::sync::mpsc::channel();
    let served = {
        let file = file.clone();
        std::thread::spawn(move || dereth_client::conformance::serve(&file, &to_frame))
    };
    let mut fixture = dereth_client::conformance::Conformance::new(
        from_runner,
        &dereth_client::plugins::DesktopPlugins::default(),
        false,
        false,
    );
    let claimed = claims();
    let runner = {
        let (file, profiles) = (file.clone(), claimed.profiles.clone());
        std::thread::spawn(move || -> Result<Report, String> {
            while !file.exists() {
                std::thread::yield_now();
            }
            let mut host = loop {
                // Written whole once it reads.
                if let Ok(f) = SocketFixture::attach(&file) {
                    break f;
                }
                std::thread::yield_now();
            };
            let options = Options {
                profiles: Some(profiles),
                ..Options::default()
            };
            run_suite(
                &mut host,
                &dereth_plugin_conformance::built_suite(),
                &options,
            )
        })
    };
    // The client's frames, until the runner is done; between its requests they run on.
    while !runner.is_finished() {
        fixture.frame(&mut app);
        assert!(app.frame(), "the client stopped");
    }
    let report = runner.join().expect("the runner").expect("the suite ran");
    while !served.is_finished() {
        fixture.frame(&mut app);
        assert!(app.frame(), "the client stopped");
    }
    served
        .join()
        .expect("the host's thread")
        .expect("the host served the runner");
    let _ = std::fs::remove_dir_all(&dir);
    let unbacked = claimed.problems(&report);
    assert!(
        claimed.run_passes(&report),
        "{}\n{}",
        report.summary(),
        unbacked.join("\n")
    );
    let ran: usize = report.profiles.iter().map(|p| p.passed).sum();
    assert!(ran > 30, "only {ran} cases passed\n{}", report.summary());
}
