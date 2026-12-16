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

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use crate::util::{run, target_dir, workspace_root};

/// The headless client's claims, from the workspace root.
const HEADLESS_CLAIMS: &str = "dereth/headless/conformance-claims.toml";
/// The desktop client's claims on its own frames, and connected to a server.
const DESKTOP_CLAIMS: &str = "dereth/client/conformance-claims.toml";
const DESKTOP_LIVE_CLAIMS: &str = "dereth/client/conformance-claims-live.toml";

/// The live world's account (its password the same) and character.
const ACCOUNT: &str = "conformance";
const CHARACTER: &str = "Conformer";

/// How long the server is waited for at each step: a guard against a hang, never a limit a server
/// meets.
const SERVER_WAIT: Duration = Duration::from_secs(300);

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

/// A program of this workspace's, as built.
fn bin(name: &str) -> PathBuf {
    target_dir()
        .join("test-release")
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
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
    let folders = ["settings", "local", "data", "cache"].map(|f| dir.join("client").join(f));
    for f in &folders {
        if let Err(e) = std::fs::create_dir_all(f) {
            eprintln!("{}: {e}", f.display());
            return 1;
        }
    }
    let [settings, local, data, cache] = folders;
    let env = [
        ("DERETH_SETTINGS_DIR", settings),
        ("LOCALAPPDATA", local),
        ("XDG_DATA_HOME", data),
        ("XDG_CACHE_HOME", cache),
    ];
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
        match Server::start(&dir.join("server"), dats) {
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

/// An Empyrean of the run's own on the loopback: its console, and the lines it writes.
struct Server {
    child: Child,
    console: ChildStdin,
    lines: Receiver<String>,
    port: u16,
}

impl Server {
    /// Start the server in `dir` over `dats` and the world database, with the live world's
    /// account an administrator's, once its console is ready.
    fn start(dir: &Path, dats: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let pack = match std::env::var_os("EMPYREAN_TEST_WORLD_PACK").filter(|p| !p.is_empty()) {
            Some(p) => PathBuf::from(p),
            None => {
                let pack = dir.join("world.pack");
                let out = pack.to_string_lossy().into_owned();
                if !run(
                    dir,
                    &bin("empyrean-import").to_string_lossy(),
                    &["fetch", "--pack", "--out", &out],
                ) {
                    return Err("the world database was not made".into());
                }
                pack
            }
        };
        let port = free_port()?;
        let config = dir.join("empyrean.toml");
        std::fs::write(&config, config_text(dats, &pack, dir, port))
            .map_err(|e| format!("{}: {e}", config.display()))?;
        let mut child = Command::new(bin("empyrean-server"))
            .arg("--config")
            .arg(&config)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("empyrean-server: {e}"))?;
        let console = child.stdin.take().ok_or("no console")?;
        let out = child.stdout.take().ok_or("no output")?;
        let (tx, lines) = channel();
        let log = dir.join("server.log");
        std::thread::spawn(move || {
            let mut file = std::fs::File::create(log).ok();
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(f) = file.as_mut() {
                    let _ = writeln!(f, "{line}");
                }
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut server = Self {
            child,
            console,
            lines,
            port,
        };
        server.wait_for("command prompt ready")?;
        server.say(&format!("accountcreate {ACCOUNT} {ACCOUNT} Admin"))?;
        server.wait_for("Account successfully created")?;
        println!(
            "plugin-conformance: Empyrean on 127.0.0.1:{port}, in {}",
            dir.display()
        );
        Ok(server)
    }

    /// A line typed at its console.
    fn say(&mut self, line: &str) -> Result<(), String> {
        writeln!(self.console, "{line}")
            .and_then(|()| self.console.flush())
            .map_err(|e| format!("the console: {e}"))
    }

    /// Wait for a line of its output holding `text`.
    fn wait_for(&self, text: &str) -> Result<(), String> {
        loop {
            match self.lines.recv_timeout(SERVER_WAIT) {
                Ok(line) if line.contains(text) => return Ok(()),
                Ok(_) => {}
                Err(_) => return Err(format!("it never said \"{text}\"")),
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The server's configuration: the loopback only at `port`, over `dats` and the world database
/// `pack`, its accounts' and characters' databases in `dir`, an account made on first login, each
/// character given its account's access level, its console on.
fn config_text(dats: &Path, pack: &Path, dir: &Path, port: u16) -> String {
    let p = |p: &Path| p.display().to_string().replace('\\', "/");
    format!(
        "# The plugin conformance run's own server: the loopback only.\n\
         [server]\n\
         world_name = \"Conformance\"\n\
         dat_files_directory = \"{dats}\"\n\
         world_pack_path = \"{pack}\"\n\
         interactive_console = true\n\
         landblock_preloading = false\n\
         log_level = \"info\"\n\
         update = \"off\"\n\
         \n\
         [server.network]\n\
         host = \"127.0.0.1\"\n\
         port = {port}\n\
         \n\
         [server.accounts]\n\
         allow_auto_account_creation = true\n\
         override_character_permissions = true\n\
         \n\
         [database]\n\
         shard_db_path = \"{dir}/shard.db\"\n\
         auth_db_path = \"{dir}/auth.db\"\n\
         \n\
         [status]\n\
         udp_ping = false\n",
        dats = p(dats),
        pack = p(pack),
        dir = p(dir),
    )
}

/// A port on the loopback with the next one free too (the server listens on both).
fn free_port() -> Result<u16, String> {
    for _ in 0..2048 {
        let p = std::net::UdpSocket::bind("127.0.0.1:0")
            .and_then(|s| s.local_addr())
            .map_err(|e| e.to_string())?
            .port();
        if p < 65_000 && std::net::UdpSocket::bind(("127.0.0.1", p + 1)).is_ok() {
            return Ok(p);
        }
    }
    Err("no free port on the loopback".into())
}
