//! `cargo xtask plugin-conformance [--host headless|desktop] [--live] [runner options]`: the plugin
//! API's conformance runner against a client, over the plugin connection, as any host in a process
//! of its own is run.
//!
//! It builds `dereth-plugin-conformance` and the client in the `test-release` profile, then runs
//! the runner with the client as the host it starts (`-- <client> ... --conformance {endpoint}`),
//! the dats `DERETH_TEST_DAT_DIR`'s where it is set, and the client's claims. Any other arguments go
//! to the runner's `run` (`--profile`, `--case`, `--out`, `--summary`). It exits as the runner does:
//! 0 when the run backs the claims, 1 when it does not.
//!
//! - `--host headless` (the default): the headless client, which claims Core and UI on its own
//!   frames and in recorded sessions (`dereth/headless/conformance-claims.toml`).
//! - `--host desktop`: the desktop client drawing to no window (`--headless`), on the real clock,
//!   on its own frames (`dereth/client/conformance-claims.toml`). It draws with the machine's
//!   graphics device.
//! - `--host desktop --live`: the same, connected to an Empyrean of its own on the loopback, as a
//!   character an administrator plays, so it plays the cases in any world in the live one
//!   (`dereth/client/conformance-claims-live.toml`). The server runs as a program of its own over
//!   a world database `empyrean-import fetch --pack` makes (or `EMPYREAN_TEST_WORLD_PACK`'s), in a
//!   folder of its own, with a new account and character; it is stopped when the run ends.
//!
//! `--window` runs the desktop client in a window of its own on the display instead.
//!
//! The desktop client keeps its settings, caches and data in a folder of the run's own
//! (`DERETH_SETTINGS_DIR`, `LOCALAPPDATA`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`), never the player's.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::plugin_world::{bin, client_env, Account, Server};
use crate::util::{run, workspace_root};

/// The headless client's claims, from the workspace root.
const HEADLESS_CLAIMS: &str = "dereth/headless/conformance-claims.toml";
/// The desktop client's claims on its own frames, and connected to a server.
const DESKTOP_CLAIMS: &str = "dereth/client/conformance-claims.toml";
const DESKTOP_LIVE_CLAIMS: &str = "dereth/client/conformance-claims-live.toml";

/// The live world's account (its password the same) and character.
const ACCOUNT: &str = "conformance";
const CHARACTER: &str = "Conformer";

/// Which client a run plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Host {
    Headless,
    Desktop { live: bool, window: bool },
}

/// Build the programs and run the runner against the client.
pub fn plugin_conformance(args: &[String]) -> i32 {
    let (host, rest) = match host_of(args) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("plugin-conformance: {e}");
            return 2;
        }
    };
    let ws = workspace_root();
    let mut build = vec![
        "build",
        "--profile",
        "test-release",
        "-p",
        "dereth-plugin-conformance",
    ];
    match host {
        Host::Headless => build.extend(["-p", "dereth-headless"]),
        Host::Desktop { live, .. } => {
            build.extend(["-p", "dereth-client"]);
            if live {
                build.extend(["-p", "empyrean-server", "-p", "empyrean-import"]);
            }
        }
    }
    if !run(&ws, "cargo", &build) {
        return 1;
    }
    let dats = std::env::var_os("DERETH_TEST_DAT_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from);
    match host {
        Host::Headless => {
            let mut client = vec![bin("dereth-headless").to_string_lossy().into_owned()];
            if let Some(d) = &dats {
                client.extend(["--dat-dir".into(), d.to_string_lossy().into_owned()]);
            }
            client.extend(["--log".into(), "error".into()]);
            run_runner(&ws, HEADLESS_CLAIMS, &rest, &client, &[])
        }
        Host::Desktop { live, window } => desktop(&ws, (live, window), dats.as_deref(), &rest),
    }
}

/// `--host` and `--live` taken out of `args`; the rest is the runner's.
fn host_of(args: &[String]) -> Result<(Host, Vec<String>), String> {
    let (mut name, mut live, mut window, mut rest) =
        ("headless".to_owned(), false, false, Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--host" => name = it.next().ok_or("--host needs headless or desktop")?.clone(),
            "--live" => live = true,
            "--window" => window = true,
            _ => rest.push(a.clone()),
        }
    }
    match (name.as_str(), live || window) {
        ("headless", false) => Ok((Host::Headless, rest)),
        ("headless", true) => Err("--live and --window go with --host desktop".into()),
        ("desktop", _) => Ok((Host::Desktop { live, window }, rest)),
        (other, _) => Err(format!("no host {other}: headless or desktop")),
    }
}

/// The runner, its host the client started by `client` with `env` (its endpoint added), against
/// `claims`; it answers the runner's exit.
fn run_runner(
    ws: &Path,
    claims: &str,
    rest: &[String],
    client: &[String],
    env: &[(&str, PathBuf)],
) -> i32 {
    let runner = bin("dereth-plugin-conformance");
    let mut argv: Vec<String> = vec![
        "run".into(),
        "--cases".into(),
        ws.join("docs/plugins/conformance")
            .to_string_lossy()
            .into_owned(),
        "--claims".into(),
        ws.join(claims).to_string_lossy().into_owned(),
    ];
    argv.extend(rest.iter().cloned());
    argv.push("--".into());
    argv.extend(client.iter().cloned());
    argv.extend(["--conformance".into(), "{endpoint}".into()]);
    let mut cmd = Command::new(&runner);
    cmd.args(&argv).current_dir(ws);
    for (k, v) in env {
        cmd.env(k, v);
    }
    match cmd.status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("{}: {e}", runner.display());
            1
        }
    }
}

/// The desktop client's run: on its own frames, or connected to a server of its own (`live`).
fn desktop(ws: &Path, (live, window): (bool, bool), dats: Option<&Path>, rest: &[String]) -> i32 {
    let dir = std::env::temp_dir().join(format!("dereth-conformance-{}", std::process::id()));
    let env = match client_env(&dir) {
        Ok(env) => env,
        Err(e) => {
            eprintln!("plugin-conformance: {e}");
            return 1;
        }
    };
    let mut client = vec![bin("dereth-client").to_string_lossy().into_owned()];
    if !window {
        client.extend(["--headless".into(), "--real-time".into()]);
    }
    if let Some(d) = dats {
        client.extend(["--dat-dir".into(), d.to_string_lossy().into_owned()]);
    }
    let code = if live {
        let Some(dats) = dats else {
            eprintln!("plugin-conformance: a live world needs DERETH_TEST_DAT_DIR");
            return 1;
        };
        let account = Account {
            name: ACCOUNT,
            password: ACCOUNT,
            admin: true,
        };
        match Server::start(&dir.join("server"), dats, account) {
            Ok(server) => {
                client.extend([
                    "-h".into(),
                    format!("127.0.0.1:{}", server.port),
                    "-a".into(),
                    ACCOUNT.into(),
                    "-v".into(),
                    ACCOUNT.into(),
                    "--playtest".into(),
                    "-r".into(),
                    CHARACTER.into(),
                ]);
                let code = run_runner(ws, DESKTOP_LIVE_CLAIMS, rest, &client, &env);
                drop(server);
                code
            }
            Err(e) => {
                eprintln!("plugin-conformance: the server: {e}");
                1
            }
        }
    } else {
        run_runner(ws, DESKTOP_CLAIMS, rest, &client, &env)
    };
    let _ = std::fs::remove_dir_all(&dir);
    code
}
