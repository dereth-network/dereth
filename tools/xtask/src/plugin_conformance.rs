//! `cargo xtask plugin-conformance [runner options]`: the plugin API's conformance runner against
//! the headless client, over the plugin connection, as any host in a process of its own is run.
//!
//! It builds `dereth-plugin-conformance` and `dereth-headless` in the `test-release` profile, then
//! runs the runner with the headless client as the host it starts: `-- dereth-headless --dat-dir
//! <dats> --conformance {endpoint}`, the dats `DERETH_TEST_DAT_DIR`'s where it is set, and the
//! headless client's claims (`dereth/headless/conformance-claims.toml`). Any other arguments go to
//! the runner's `run` (`--profile`, `--case`, `--out`, `--summary`). It exits as the runner does: 0
//! when the run backs the claims, 1 when it does not. The headless client claims Core and UI and
//! plays no world: its claims name what its fixture lacks, and every case it plays must pass.

use std::path::PathBuf;

use crate::util::{run, target_dir, workspace_root};

/// The headless client's claims, from the workspace root.
const CLAIMS: &str = "dereth/headless/conformance-claims.toml";

/// Build both programs and run the one against the other.
pub fn plugin_conformance(args: &[String]) -> i32 {
    let ws = workspace_root();
    if !run(
        &ws,
        "cargo",
        &[
            "build",
            "--profile",
            "test-release",
            "-p",
            "dereth-plugin-conformance",
            "-p",
            "dereth-headless",
        ],
    ) {
        return 1;
    }
    let bin = |name: &str| -> PathBuf {
        target_dir()
            .join("test-release")
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    };
    let runner = bin("dereth-plugin-conformance");
    let headless = bin("dereth-headless");
    let cases = ws.join("docs/plugins/conformance");
    let mut argv: Vec<String> = vec![
        "run".into(),
        "--cases".into(),
        cases.to_string_lossy().into_owned(),
        "--claims".into(),
        ws.join(CLAIMS).to_string_lossy().into_owned(),
    ];
    argv.extend(args.iter().cloned());
    argv.push("--".into());
    argv.push(headless.to_string_lossy().into_owned());
    if let Some(dats) = std::env::var_os("DERETH_TEST_DAT_DIR").filter(|d| !d.is_empty()) {
        argv.push("--dat-dir".into());
        argv.push(dats.to_string_lossy().into_owned());
    }
    argv.extend(["--log".into(), "error".into()]);
    argv.extend(["--conformance".into(), "{endpoint}".into()]);
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    let status = std::process::Command::new(&runner)
        .args(&argv)
        .current_dir(&ws)
        .status();
    match status {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("{}: {e}", runner.display());
            1
        }
    }
}
