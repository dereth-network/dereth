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

/// A started process.
#[derive(Debug)]
pub struct ChildProcess(Option<Child>);

impl Started for ChildProcess {
    fn ended(&mut self) -> Option<String> {
        let child = self.0.as_mut()?;
        match child.try_wait() {
            Ok(Some(status)) => Some(format!("its program ended ({status})")),
            Ok(None) => None,
            Err(e) => Some(e.to_string()),
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ChildProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Start `argv` in `dir` with the endpoint and token in its environment. Its standard output is
/// let go and its standard error is the host's.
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
        .stdout(Stdio::null())
        .stderr(Stdio::inherit());
    if let Some(dir) = dir {
        c.current_dir(dir);
    }
    c.spawn()
        .map(|child| ChildProcess(Some(child)))
        .map_err(|e| format!("{program}: {e}"))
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
        let dir = std::path::Path::new(origin);
        if !dir.is_dir() {
            return Err("only a package in a folder is started as a program".into());
        }
        let argv = p.command(cfg!(windows));
        Ok(Box::new(spawn(argv, Some(dir), endpoint, token)?))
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
