//! Out-of-process plugins over loopback TCP: the connection, the script engine that starts a
//! plugin's program or takes a plugin that connects of its own accord, and a small client for a
//! plugin written in Rust.
//!
//! **Depends on** the interface (`dereth-plugin-api`), the frames (`dereth-plugin-remote`) and the
//! package (`dereth-plugin-package`), with the system's random source (`getrandom`) and, on
//! Windows, the system's own interface for an access list (`windows-sys`).
//! **Used by** the products that run plugins in processes of their own: the desktop client
//! (`dereth-client`), and the headless client through the client SDK's `process-plugins` feature.
//!
//! **Must never** depend on the plugin host or another crate of this workspace
//! (`cargo xtask seams`, `seam: plugin-process deps`). A browser has no sockets and no processes,
//! so for `wasm32-unknown-unknown` the crate is empty. Its one `unsafe` is the Windows access list
//! ([`owner_only`]).
//!
//! The socket binding is `contract/spec/remote.md`: [`transport`] is the connection, [`engine`] the
//! script engine whose instances start a plugin and carry its entries and calls over that
//! connection, [`outbox`] what waits to be written to a plugin in mirror mode, never waiting on
//! it, [`ProcessLauncher`] what starts a package's `[process]` command, [`attach`] the
//! listener plugins that start of their own accord connect to and the endpoint file they find it
//! by, [`owner_only`] where that file is kept so only the player's account can read it, and
//! [`client`] a plugin's side, in Rust. Every connection proves a token made afresh for it, which
//! a child is handed in its environment and nowhere else.

#![cfg(not(target_arch = "wasm32"))]

pub mod attach;
pub mod client;
pub mod engine;
pub mod outbox;
pub mod owner_only;
pub mod transport;

#[cfg(test)]
mod tests;

use std::process::{Child, Command, Stdio};

use dereth_plugin_api::Manifest;

pub use attach::{endpoint_file_in, AttachPoint, ENDPOINTS_DIR_NAME};
pub use engine::{Admits, Attached, HostFacts, Launcher, RemoteEngine, Started, ATTACHED_ORIGIN};
pub use transport::{Connection, Listener, RecvError, ENV_ENDPOINT, ENV_TOKEN};

/// The most lines a program's output keeps waiting for the plugin's console; past them the oldest
/// are let go.
const OUTPUT_KEPT: usize = 1000;

/// A started process, and the lines it writes.
#[derive(Debug)]
pub struct ChildProcess {
    child: Option<Child>,
    output: Option<std::sync::mpsc::Receiver<String>>,
}

impl Started for ChildProcess {
    fn ended(&mut self) -> Option<String> {
        let child = self.child.as_mut()?;
        match child.try_wait() {
            Ok(Some(status)) => Some(format!("its program ended ({status})")),
            Ok(None) => None,
            Err(e) => Some(e.to_string()),
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn output(&mut self) -> Vec<String> {
        let Some(rx) = self.output.as_ref() else {
            return Vec::new();
        };
        let mut lines: std::collections::VecDeque<String> = rx.try_iter().collect();
        while lines.len() > OUTPUT_KEPT {
            lines.pop_front();
        }
        lines.into()
    }
}

impl ChildProcess {
    /// The next line its program writes, waited for; `None` once its output has ended, or after
    /// `guard`, which only guards a test against a hang.
    #[cfg(test)]
    pub(crate) fn next_line(&mut self, guard: std::time::Duration) -> Option<String> {
        self.output.as_ref()?.recv_timeout(guard).ok()
    }
}

impl Drop for ChildProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Read `from` line by line on a thread of its own, each line sent on `to`, until it ends.
fn read_lines(from: impl std::io::Read + Send + 'static, to: std::sync::mpsc::Sender<String>) {
    let _ = std::thread::Builder::new()
        .name("plugin-output".into())
        .spawn(move || {
            use std::io::BufRead as _;
            for line in std::io::BufReader::new(from).lines() {
                let Ok(line) = line else { break };
                if to.send(line).is_err() {
                    break;
                }
            }
        });
}

/// Start `argv` in `dir` with the endpoint and token in its environment. Its standard output and
/// error are read line by line for the plugin's console ([`Started::output`]), and on Windows it
/// opens no console window of its own.
///
/// # Errors
/// It could not be started.
pub fn spawn(
    argv: &[String],
    dir: Option<&std::path::Path>,
    endpoint: &str,
    token: &str,
) -> Result<ChildProcess, String> {
    let (program, rest) = argv.split_first().ok_or("an empty command")?;
    let mut c = Command::new(program);
    c.args(rest)
        .env(ENV_ENDPOINT, endpoint)
        .env(ENV_TOKEN, token)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = dir {
        c.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        /// The process gets no console window: a console program run as a plugin shows none.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = c.spawn().map_err(|e| format!("{program}: {e}"))?;
    let (to, output) = std::sync::mpsc::channel();
    if let Some(out) = child.stdout.take() {
        read_lines(out, to.clone());
    }
    if let Some(err) = child.stderr.take() {
        read_lines(err, to);
    }
    Ok(ChildProcess {
        child: Some(child),
        output: Some(output),
    })
}

/// The program a package's command names, `program`, as it is started from the package's folder
/// `dir`: a path (`bin/sidecar`, `./sidecar.exe`) is the file in that folder, refused where it
/// lands outside it or is not there; a bare name is the file of that name in the folder where
/// there is one (with `.exe` added on Windows where it has no extension), else the system's
/// program of that name (`python3`); an absolute path is itself.
///
/// # Errors
/// A path that lands outside the package's folder, or names no file in it.
pub fn program_in(dir: &std::path::Path, program: &str, windows: bool) -> Result<String, String> {
    let p = std::path::Path::new(program);
    if p.is_absolute() {
        return Ok(program.to_owned());
    }
    let bare = p.components().count() == 1
        && matches!(p.components().next(), Some(std::path::Component::Normal(_)));
    let folder = dir
        .canonicalize()
        .map_err(|e| format!("the package's folder: {e}"))?;
    let mut tries = vec![dir.join(p)];
    if windows && p.extension().is_none() {
        tries.push(dir.join(p).with_extension("exe"));
    }
    for t in tries {
        let Ok(found) = t.canonicalize() else {
            continue;
        };
        if !found.starts_with(&folder) {
            return Err(format!("{program} is outside the package's folder"));
        }
        if found.is_file() {
            return Ok(found.to_string_lossy().into_owned());
        }
    }
    if bare {
        Ok(program.to_owned())
    } else {
        Err(format!("{program} is not in the package's folder"))
    }
}

/// Starts a package's own `[process]` command, in the package's folder. A package that came as a
/// zip, or names no command, is not started.
#[derive(Debug, Default)]
pub struct ProcessLauncher;

impl Launcher for ProcessLauncher {
    fn start(
        &self,
        manifest: &Manifest,
        origin: &str,
        endpoint: &str,
        token: &str,
    ) -> Result<Box<dyn Started>, String> {
        let p = manifest
            .process
            .as_ref()
            .ok_or("its manifest says no command to start")?;
        if !p.runs_on(dereth_plugin_api::manifest::THIS_PLATFORM) {
            return Err(format!(
                "its program runs on {} only",
                p.platforms.join(", ")
            ));
        }
        let dir = std::path::Path::new(origin);
        if !dir.is_dir() {
            return Err("only a package in a folder is started as a program".into());
        }
        let mut argv = p.command(cfg!(windows)).to_vec();
        if let Some(program) = argv.first_mut() {
            *program = program_in(dir, program, cfg!(windows))?;
        }
        Ok(Box::new(spawn(&argv, Some(dir), endpoint, token)?))
    }
}

/// Starts one program for every package, whatever its own entry: a program that plays the parts
/// of many plugins, as a conformance run's does. It learns which it is from the welcome.
#[derive(Debug)]
pub struct StandInLauncher {
    pub argv: Vec<String>,
}

impl Launcher for StandInLauncher {
    fn start(
        &self,
        _manifest: &Manifest,
        _origin: &str,
        endpoint: &str,
        token: &str,
    ) -> Result<Box<dyn Started>, String> {
        Ok(Box::new(spawn(&self.argv, None, endpoint, token)?))
    }
}
