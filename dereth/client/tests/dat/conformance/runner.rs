//! The plugin conformance runner against the desktop client's fixture over the plugin connection,
//! the client brought up on the retail dats with no graphics device: every case of the profiles it
//! claims that it plays passes, the rest are left out for what its fixture lacks, and the run
//! backs its claims (`dereth/client/conformance-claims.toml`).

use std::path::Path;

use dereth_client::app::App;
use dereth_client_runtime::config::Config;
use dereth_plugin_api::Value;
use dereth_plugin_conformance::socket::{fresh_dir, SocketFixture};
use dereth_plugin_conformance::{built_suite, run_suite, Claims, Options, Report};
use dereth_plugin_process::fixture::{Answer, Ask};

/// The client's claims, committed beside it.
fn claims() -> Claims {
    Claims::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance-claims.toml"))
        .expect("the client's claims")
}

/// The client on the retail dats, with no graphics device.
fn client() -> App {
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
    app
}

/// Behaviour: plugins.conformance.the-desktop-client-serves-the-runner-over-the-plugin-connection
/// A runner so fast that no frame passes between its requests: all of a case's wait from the
/// start. The case has no steps, and ends once its plugin has heard what it is told as it starts.
#[test]
fn a_case_with_no_steps_is_played_whole_however_fast_the_runner_asks() {
    let mut app = client();
    let (runner, requests) = std::sync::mpsc::channel();
    let mut fixture = dereth_client::conformance::Conformance::new(
        requests,
        &dereth_client::plugins::DesktopPlugins::default(),
        false,
        false,
    );
    let case = built_suite().join("immediate/frames");
    let files = ["plugin.toml", "main.lua"].map(|name| {
        let bytes = std::fs::read(case.join(name)).expect("the case's plugin");
        (name.to_owned(), Value::Bytes(bytes))
    });
    let package = Value::map()
        .with("name", "frames")
        .with("files", Value::Map(files.into_iter().collect()));
    let answers = [
        ("case.begin", Value::map()),
        ("plugin.load", package),
        ("advance", Value::map().with("to", 0.0)),
        (
            "collect",
            Value::map().with("plugin", "conformance.immediate-frames"),
        ),
    ]
    .map(|(op, fields)| {
        let (reply, answer) = std::sync::mpsc::channel();
        runner
            .send((Ask::new(op, fields), reply))
            .expect("the fixture listens");
        answer
    });
    let collected = loop {
        fixture.frame(&mut app);
        if let Ok(answer) = answers[3].try_recv() {
            break answer;
        }
        assert!(app.frame(), "the client stopped");
    };
    let Answer::Ok(collected) = collected else {
        panic!("nothing collected: {collected:?}");
    };
    let console = collected.get("outcome").get("console");
    assert_eq!(
        console.as_list().and_then(<[Value]>::last),
        Some(&Value::from("screen\t800\t600\t1")),
        "{console:?}"
    );
}

/// Behaviour: plugins.conformance.the-desktop-client-serves-the-runner-over-the-plugin-connection
#[test]
fn the_runner_plays_the_desktop_clients_cases_over_the_plugin_connection() {
    let mut app = client();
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
            run_suite(&mut host, &built_suite(), &options)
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
