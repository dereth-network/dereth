//! The runner's own program against the headless client started for conformance, its fixture
//! served on a thread of the test's: every case the client plays passes, the recorded sessions'
//! among them; the cases in a scripted world are left out for what its fixture lacks, never failed;
//! and the run backs the client's claims.

use std::path::Path;

use dereth_plugin_conformance::socket::fresh_dir;

/// Wait for `file` to be there: a guard against a hang, never what decides the test.
fn wait_for(file: &Path) {
    let started = std::time::Instant::now();
    while !file.exists() {
        assert!(
            started.elapsed().as_secs() < 120,
            "{} never came",
            file.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Behaviour: plugins.conformance.the-headless-client-serves-the-runner-over-the-plugin-connection
#[test]
fn the_runner_plays_the_headless_clients_cases_over_the_plugin_connection() {
    let dir = fresh_dir("plugin-conformance-headless").expect("a folder of its own");
    let (file, report) = (dir.join("endpoint.json"), dir.join("report.json"));
    let opts = dereth_headless::Options {
        dat_dir: dereth_dat::testing::dat_dir(),
        ..dereth_headless::Options::default()
    };
    let host = {
        let file = file.clone();
        std::thread::spawn(move || dereth_headless::conformance::serve(&file, &opts))
    };
    wait_for(&file);
    let ran = std::process::Command::new(env!("CARGO_BIN_EXE_dereth-plugin-conformance"))
        .arg("run")
        .arg("--cases")
        .arg(dereth_plugin_conformance::built_suite())
        .arg("--host-endpoint")
        .arg(&file)
        .arg("--out")
        .arg(&report)
        .arg("--claims")
        .arg(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../dereth/headless/conformance-claims.toml"),
        )
        .output()
        .expect("the runner ran");
    host.join()
        .expect("the host's thread")
        .expect("the host served the runner");
    let summary = String::from_utf8_lossy(&ran.stdout).into_owned();
    // Its claims say what its fixture lacks, so the run backs them and passes.
    assert!(ran.status.success(), "{summary}");
    let report: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&report).unwrap_or_else(|e| panic!("{e}\n{summary}")),
    )
    .expect("the report is JSON");
    let _ = std::fs::remove_dir_all(&dir);
    let profiles: Vec<&serde_json::Value> = report["profiles"]
        .as_array()
        .expect("profiles")
        .iter()
        .filter(|p| p["verdict"] != "not claimed")
        .collect();
    let claimed: Vec<&str> = profiles
        .iter()
        .filter_map(|p| p["profile"].as_str())
        .collect();
    assert_eq!(claimed, ["core", "ui"], "{summary}");
    for p in profiles {
        assert_eq!(
            (p["failed"].as_u64(), p["errors"].as_u64()),
            (Some(0), Some(0)),
            "{summary}"
        );
        assert!(p["passed"].as_u64() > Some(10), "{summary}");
        // The cases in a scripted world are what the headless fixture lacks.
        assert_eq!(p["verdict"], "incomplete", "{summary}");
    }
    let lacks = |c: &&serde_json::Value| {
        c["reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("the fixture lacks"))
    };
    let cases = report["cases"].as_array().expect("cases");
    // A recorded session's cases are played: the order of the session's events, its chat lines
    // and a filter's hidden lines among them.
    for case in ["core/events-order", "core/chat-lines", "core/chat-filter"] {
        let result = cases
            .iter()
            .find(|c| c["case"] == case)
            .map(|c| c["result"].clone());
        assert_eq!(result, Some("pass".into()), "{case}\n{summary}");
    }
    assert!(
        cases
            .iter()
            .filter(lacks)
            .any(|c| c["reason"] == "the fixture lacks world.scripted"),
        "{summary}"
    );
}
