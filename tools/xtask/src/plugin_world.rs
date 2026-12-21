//! A private Empyrean world and desktop client settings for live plugin runs.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use crate::util::{run, target_dir};

/// How long the server is waited for at each step: a guard against a hang, never a limit a server
/// meets.
const SERVER_WAIT: Duration = Duration::from_secs(300);

/// A program of this workspace's, as built.
pub fn bin(name: &str) -> PathBuf {
    target_dir()
        .join("test-release")
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

/// The account created through the local server console for this run.
pub struct Account<'a> {
    pub name: &'a str,
    pub password: &'a str,
    pub admin: bool,
}

/// Keep the desktop client's settings and caches separate from the player's.
pub fn client_env(dir: &Path) -> Result<[(&'static str, PathBuf); 4], String> {
    let folders = ["settings", "local", "data", "cache"].map(|f| dir.join("client").join(f));
    for f in &folders {
        std::fs::create_dir_all(f).map_err(|e| format!("{}: {e}", f.display()))?;
    }
    let [settings, local, data, cache] = folders;
    Ok([
        ("DERETH_SETTINGS_DIR", settings),
        ("LOCALAPPDATA", local),
        ("XDG_DATA_HOME", data),
        ("XDG_CACHE_HOME", cache),
    ])
}

/// An Empyrean of the run's own on the loopback: its console, and the lines it writes.
pub struct Server {
    child: Child,
    console: ChildStdin,
    pub port: u16,
}

impl Server {
    /// Start the server in `dir` over `dats` and the world database, with a new account
    /// created once its console is ready.
    pub fn start(dir: &Path, dats: &Path, account: Account<'_>) -> Result<Self, String> {
        Self::with_accounts(dir, dats, &[account], false)
    }

    /// A group of local players can use the server's portal table for their journeys.
    pub fn with_accounts(
        dir: &Path,
        dats: &Path,
        accounts: &[Account<'_>],
        portals: bool,
    ) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let pack = match std::env::var_os("EMPYREAN_TEST_WORLD_PACK").filter(|p| !p.is_empty()) {
            Some(p) => {
                std::path::absolute(p).map_err(|e| format!("EMPYREAN_TEST_WORLD_PACK: {e}"))?
            }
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
        let port = free_port(portals)?;
        let config = dir.join("empyrean.toml");
        std::fs::write(&config, config_text(dats, &pack, dir, port, portals))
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
                // Only startup consumes the channel. Keep draining the pipe into
                // the log after the receiver is dropped, even on long hunts.
                let _ = tx.send(line);
            }
        });
        let mut server = Self {
            child,
            console,
            port,
        };
        Self::wait_for(&lines, "command prompt ready")?;
        for account in accounts {
            let role = if account.admin { "Admin" } else { "Player" };
            server.say(&format!(
                "accountcreate {} {} {role}",
                account.name, account.password
            ))?;
            Self::wait_for(&lines, "Account successfully created")?;
        }
        println!("Empyrean on 127.0.0.1:{port}, in {}", dir.display());
        Ok(server)
    }

    /// A line typed at its console.
    fn say(&mut self, line: &str) -> Result<(), String> {
        writeln!(self.console, "{line}")
            .and_then(|()| self.console.flush())
            .map_err(|e| format!("the console: {e}"))
    }

    /// Wait for a line of its output holding `text`.
    fn wait_for(lines: &Receiver<String>, text: &str) -> Result<(), String> {
        loop {
            match lines.recv_timeout(SERVER_WAIT) {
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
/// `pack`, its accounts' and characters' databases in `dir`, an account made by the console, each
/// character given its account's access level, its console on.
fn config_text(dats: &Path, pack: &Path, dir: &Path, port: u16, portals: bool) -> String {
    let publish = if portals {
        format!("publish_portals = true\nstatus_address = \"127.0.0.1:{port}\"\n")
    } else {
        String::new()
    };
    let p = |p: &Path| {
        p.display()
            .to_string()
            .replace('\\', "/")
            .replace('"', "\\\"")
    };
    format!(
        "# The plugin run's own server: the loopback only.\n\
         [server]\n\
         world_name = \"Conformance\"\n\
         dat_files_directory = \"{dats}\"\n\
         world_pack_path = \"{pack}\"\n\
         interactive_console = true\n\
         {publish}\
         landblock_preloading = false\n\
         log_level = \"info\"\n\
         update = \"off\"\n\
         \n\
         [server.network]\n\
         host = \"127.0.0.1\"\n\
         port = {port}\n\
         \n\
         [server.accounts]\n\
         allow_auto_account_creation = false\n\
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
fn free_port(portals: bool) -> Result<u16, String> {
    for _ in 0..2048 {
        let p = std::net::UdpSocket::bind("127.0.0.1:0")
            .and_then(|s| s.local_addr())
            .map_err(|e| e.to_string())?
            .port();
        if p < 65_000
            && std::net::UdpSocket::bind(("127.0.0.1", p + 1)).is_ok()
            && (!portals || std::net::TcpListener::bind(("127.0.0.1", p)).is_ok())
        {
            return Ok(p);
        }
    }
    Err("no free port on the loopback".into())
}
