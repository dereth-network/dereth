//! The starter's command line, and the settings the host is handed when the client starts with it.
//!
//! ```text
//! dereth-retail-start [--host <dll>] [--test] [--endpoint <file>] [--conformance <file>] [--plugin <folder>]... [--log <file>] [--nav-hints <dir>] [--world-status <url>] [--peers <dir>] [--settings-folder <dir>] [--offer-plugins <dir>]... <client.exe> [client arguments...]
//! ```
//!
//! The launcher starts the client with the same settings, made rather than read
//! ([`HostSettings`]); the starter program is the live harness's.
//!
//! `--fix <name>=on|off`, again for each, switches a client fix ([`crate::fixes`]) on or off for
//! this start, over the player's own file. `--high-memory`, for a test only, keeps the client out
//! of the address space below two gigabytes, as only a long session would otherwise.
//! `--count-palettes`, for a test only and never in a player's client, counts the palettes the
//! client's modified-palette makers make and those it lets go, in the host's log.
//! `--start-behind`, for a test only, has the client make its game window hidden and show it
//! first at its normal size but not in use, and never bring it forward itself (the host changes those calls of the client's); no other window
//! is touched, and nothing activates, raises or minimizes any window.
//! `--refuse-exclusive`, for a test only, refuses every request of the client's for exclusive full
//! screen, as a system that refuses it would, without asking the graphics device: the full-screen
//! fallback's test.
//!
//! `--nav-hints <dir>` names the place package of the world's era (its `portals.tsv` and
//! `places.tsv`), which the plugins' travel takes in as hints; without it, the newest end-of-retail
//! package the launcher built is used, if there is one. `--world-status <url>` names the world's
//! status, whose published portals and places the travel takes in too.
//!
//! `--peers <dir>` names the folder the player's clients on this machine find each other in, for
//! the plugins' messages between them (`peers.local`); without it, the settings folder's
//! `plugin-peers`, as the desktop's.
//!
//! `--settings-folder <dir>` names the host's settings folder outright ([`settings_folder`]): the
//! launcher names the Dereth client's, so both clients share the player's plugins, their stores,
//! what the player enabled and the client fixes' file. `--offer-plugins <dir>`, again for each,
//! names a folder of plugins the launcher installed (or one plugin), offered as the desktop client
//! offers them: each enabled the first time the host sees it, until the player disables it.
//!
//! `--crash-dump`, for a test only, has the host write a small dump of the process and a line in
//! its log when the client crashes.
//!
//! `--depth-probe`, for a test only, has the host draw its depth probe under the client's interface
//! each frame: a band that shows only where nothing of the
//! world stands, so a picture of the frame tells whether the world's depth is there.
//!
//! `--log-messages` has the host log the messages to and from the server, by type and length, for
//! a while after the client starts and after each of the plugins' requests: a live run's, off for
//! a player.
//!
//! Everything after the client's path goes to the client as given. The host is handed its
//! settings as lines of text ([`HostSettings`]).

use std::path::{Path, PathBuf};

/// What the starter is asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartPlan {
    pub client: PathBuf,
    pub client_args: Vec<String>,
    /// The host library; beside the starter when not given.
    pub host: Option<PathBuf>,
    pub settings: HostSettings,
}

/// The starter's usage line.
pub const USAGE: &str = "usage: dereth-retail-start [--host <dll>] [--test] [--endpoint <file>] [--conformance <file>] [--plugin <folder>]... [--log <file>] [--nav-hints <dir>] [--world-status <url>] [--peers <dir>] [--settings-folder <dir>] [--offer-plugins <dir>]... <client.exe> [client arguments...]";

impl StartPlan {
    /// The plan from the starter's arguments (without the program's own name).
    ///
    /// # Errors
    /// An option without its value, an unknown option, or no client.
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Self, String> {
        let mut args = args.into_iter();
        let mut host = None;
        let mut settings = HostSettings::default();
        let client = loop {
            let Some(a) = args.next() else {
                return Err(format!("no client given\n{USAGE}"));
            };
            let mut value = |name: &str| {
                args.next()
                    .map(PathBuf::from)
                    .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
            };
            match a.as_str() {
                "--host" => host = Some(value("--host")?),
                "--test" => settings.test = true,
                "--endpoint" => settings.endpoint = Some(value("--endpoint")?),
                "--conformance" => settings.conformance = Some(value("--conformance")?),
                "--plugin" => settings.plugins.push(value("--plugin")?),
                "--log" => settings.log = Some(value("--log")?),
                // A client fix on or off for this start, over the player's own file.
                "--fix" => {
                    let v = value("--fix")?;
                    settings
                        .fixes
                        .push(crate::fixes::parse_switch(&v.to_string_lossy())?);
                }
                // A test's client shown first not in use and not in front: nothing else is moved.
                "--start-behind" => settings.start_behind = true,
                "--refuse-exclusive" => settings.refuse_exclusive = true,
                // A test's crash dumps; never a player's.
                "--crash-dump" => settings.crash_dump = true,
                // A test's depth probe under the interface; never a player's.
                "--depth-probe" => settings.depth_probe = true,
                // The messages both ways in the host's log, by type and length.
                "--log-messages" => settings.log_messages = true,
                // A test's client given memory above two gigabytes only.
                "--high-memory" => settings.high_memory = true,
                // A test's count of palettes made and let go; never a player's.
                "--count-palettes" => settings.count_palettes = true,
                // The place package of the world's era, and the world's status: the travel's.
                "--nav-hints" => settings.nav_hints = Some(value("--nav-hints")?),
                "--world-status" => {
                    settings.world_status =
                        Some(value("--world-status")?.to_string_lossy().into_owned());
                }
                // The folder the player's clients find each other in.
                "--peers" => settings.peers = Some(value("--peers")?),
                // The host's settings folder, and the launcher's plugins offered to it.
                "--settings-folder" => {
                    settings.settings_folder = Some(value("--settings-folder")?);
                }
                "--offer-plugins" => settings.offered.push(value("--offer-plugins")?),
                "--" => {
                    break PathBuf::from(
                        args.next()
                            .ok_or_else(|| format!("no client given\n{USAGE}"))?,
                    )
                }
                s if s.starts_with("--") => return Err(format!("unknown option {s}\n{USAGE}")),
                s => break PathBuf::from(s),
            }
        };
        if settings.endpoint.is_some() && !settings.test {
            return Err(format!("--endpoint is only for --test\n{USAGE}"));
        }
        if settings.conformance.is_some() && !settings.test {
            return Err(format!("--conformance is only for --test\n{USAGE}"));
        }
        if !settings.plugins.is_empty() && !settings.test {
            return Err(format!("--plugin is only for --test\n{USAGE}"));
        }
        if settings.high_memory && !settings.test {
            return Err(format!("--high-memory is only for --test\n{USAGE}"));
        }
        if settings.count_palettes && !settings.test {
            return Err(format!("--count-palettes is only for --test\n{USAGE}"));
        }
        if settings.start_behind && !settings.test {
            return Err(format!("--start-behind is only for --test\n{USAGE}"));
        }
        if settings.refuse_exclusive && !settings.test {
            return Err(format!("--refuse-exclusive is only for --test\n{USAGE}"));
        }
        if settings.crash_dump && !settings.test {
            return Err(format!("--crash-dump is only for --test\n{USAGE}"));
        }
        if settings.depth_probe && !settings.test {
            return Err(format!("--depth-probe is only for --test\n{USAGE}"));
        }
        let client_args: Vec<String> = args.collect();
        settings.server = server_of(&client_args);
        Ok(Self {
            client,
            client_args,
            host,
            settings,
        })
    }
}

/// What the host is started with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostSettings {
    /// Offer the loopback test socket.
    pub test: bool,
    /// Where the test socket's address and token are written; the host's folder when not given.
    pub endpoint: Option<PathBuf>,
    /// A test's client started for the plugin API's conformance runner: the endpoint file the
    /// runner reaches the host's fixture through is written here.
    pub conformance: Option<PathBuf>,
    /// Where the host's log goes; the host's folder when not given.
    pub log: Option<PathBuf>,
    /// A test's own plugins, each a folder, run beside the host's own.
    pub plugins: Vec<PathBuf>,
    /// The client fixes switched on or off for this start, each by name, in order; over the
    /// player's own file.
    pub fixes: Vec<(String, bool)>,
    /// Reserve the free address space below two gigabytes before the client runs, so that it is
    /// given memory above it (a test's only).
    pub high_memory: bool,
    /// Count the palettes the client's modified-palette makers make and those it lets go, in the
    /// host's log (a test's only: the hooks that count are never armed in a player's client).
    pub count_palettes: bool,
    /// Keep a test's client behind: its game window shown first at its normal size but not in
    /// use, and never brought forward by the client itself (a test's only).
    pub start_behind: bool,
    /// Refuse every request of the client's for exclusive full screen without asking the device
    /// (a test's only).
    pub refuse_exclusive: bool,
    /// Write a dump of the process, and a line in the host's log, when the client crashes (a
    /// test's only).
    pub crash_dump: bool,
    /// A test's depth probe under the interface.
    pub depth_probe: bool,
    /// Log the messages to and from the server, by type and length (`--log-messages`).
    pub log_messages: bool,
    /// The place package of the world's era, for the travel's hints (`--nav-hints`).
    pub nav_hints: Option<PathBuf>,
    /// The world's status, whose published documents the travel takes in (`--world-status`).
    pub world_status: Option<String>,
    /// The folder the player's clients on this machine find each other in (`--peers`).
    pub peers: Option<PathBuf>,
    /// The server the client connects to, `host:port`, as its own command line names it: with the
    /// world's name, what the travel keeps each world's knowledge under.
    pub server: Option<String>,
    /// The host's settings folder, named outright (`--settings-folder`): over
    /// `DERETH_SETTINGS_DIR` and the user's own ([`settings_folder`]).
    pub settings_folder: Option<PathBuf>,
    /// Folders of plugins the launcher installed, offered to the player (`--offer-plugins`).
    pub offered: Vec<PathBuf>,
}

impl HostSettings {
    /// The settings as the starter hands them over: one setting a line.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut lines = Vec::new();
        if self.test {
            lines.push("test".to_owned());
        }
        if let Some(p) = &self.endpoint {
            lines.push(format!("endpoint={}", p.display()));
        }
        if let Some(p) = &self.conformance {
            lines.push(format!("conformance={}", p.display()));
        }
        if let Some(p) = &self.log {
            lines.push(format!("log={}", p.display()));
        }
        for p in &self.plugins {
            lines.push(format!("plugin={}", p.display()));
        }
        for (name, on) in &self.fixes {
            lines.push(format!("fix={name}={}", if *on { "on" } else { "off" }));
        }
        if self.high_memory {
            lines.push("high-memory".to_owned());
        }
        if self.count_palettes {
            lines.push("count-palettes".to_owned());
        }
        if self.start_behind {
            lines.push("start-behind".to_owned());
        }
        if self.refuse_exclusive {
            lines.push("refuse-exclusive".to_owned());
        }
        if self.crash_dump {
            lines.push("crash-dump".to_owned());
        }
        if self.depth_probe {
            lines.push("depth-probe".to_owned());
        }
        if self.log_messages {
            lines.push("log-messages".to_owned());
        }
        if let Some(p) = &self.nav_hints {
            lines.push(format!("nav-hints={}", p.display()));
        }
        if let Some(u) = &self.world_status {
            lines.push(format!("world-status={u}"));
        }
        if let Some(p) = &self.peers {
            lines.push(format!("peers={}", p.display()));
        }
        if let Some(s) = &self.server {
            lines.push(format!("server={s}"));
        }
        if let Some(p) = &self.settings_folder {
            lines.push(format!("settings-folder={}", p.display()));
        }
        for p in &self.offered {
            lines.push(format!("offer={}", p.display()));
        }
        lines.join("\n")
    }

    /// The settings from that text. A line it does not know is left alone.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines().map(str::trim) {
            match line.split_once('=') {
                None if line == "test" => s.test = true,
                None if line == "high-memory" => s.high_memory = true,
                None if line == "count-palettes" => s.count_palettes = true,
                None if line == "start-behind" => s.start_behind = true,
                None if line == "refuse-exclusive" => s.refuse_exclusive = true,
                None if line == "crash-dump" => s.crash_dump = true,
                None if line == "depth-probe" => s.depth_probe = true,
                None if line == "log-messages" => s.log_messages = true,
                Some(("endpoint", p)) => s.endpoint = Some(PathBuf::from(p)),
                Some(("conformance", p)) => s.conformance = Some(PathBuf::from(p)),
                Some(("log", p)) => s.log = Some(PathBuf::from(p)),
                Some(("plugin", p)) => s.plugins.push(PathBuf::from(p)),
                Some(("nav-hints", p)) => s.nav_hints = Some(PathBuf::from(p)),
                Some(("world-status", u)) => s.world_status = Some(u.to_owned()),
                Some(("peers", p)) => s.peers = Some(PathBuf::from(p)),
                Some(("server", a)) => s.server = Some(a.to_owned()),
                Some(("settings-folder", p)) => s.settings_folder = Some(PathBuf::from(p)),
                Some(("offer", p)) => s.offered.push(PathBuf::from(p)),
                Some(("fix", f)) => {
                    if let Ok(f) = crate::fixes::parse_switch(f) {
                        s.fixes.push(f);
                    }
                }
                _ => {}
            }
        }
        s
    }
}

/// The server the client's command line names, `host:port`: its `-h` (which may carry the port),
/// with `-p` for the port where it does not. None when it names none.
#[must_use]
pub fn server_of(client_args: &[String]) -> Option<String> {
    let after = |flag: &str| {
        client_args
            .iter()
            .position(|a| a == flag)
            .and_then(|i| client_args.get(i + 1))
            .filter(|v| !v.is_empty())
    };
    let host = after("-h")?;
    if host.contains(':') {
        return Some(host.clone());
    }
    Some(match after("-p") {
        Some(port) => format!("{host}:{port}"),
        None => host.clone(),
    })
}

/// The host's settings folder, where everything it keeps on disk goes: its log and the test
/// socket's endpoint file (in its `retail` folder), the plugins the player puts there (`plugins`), their stores
/// (`plugin-store`), their data folders (`plugin-data/<id>`) and the client fixes' file. The one
/// named outright when given (`settings_dir`: `--settings-folder`, else `DERETH_SETTINGS_DIR`), else `Dereth\retail` in the user's own application data (`app_data`). None
/// where that is not an absolute path, or where it lies inside the retail client's own folder
/// (`install`): the host writes nothing there, and with no folder it keeps nothing on disk.
#[must_use]
pub fn settings_folder(
    settings_dir: Option<&std::ffi::OsStr>,
    app_data: Option<&std::ffi::OsStr>,
    install: &Path,
) -> Option<PathBuf> {
    let folder = match settings_dir.filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(app_data.filter(|d| !d.is_empty())?)
            .join("Dereth")
            .join("retail"),
    };
    (folder.is_absolute() && !inside(&folder, install)).then_some(folder)
}

/// Whether `path` is `folder` or lies inside it, letter case aside (as Windows names them).
fn inside(path: &Path, folder: &Path) -> bool {
    let lower = |p: &Path| -> Vec<String> {
        p.components()
            .filter(|c| !matches!(c, std::path::Component::CurDir))
            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    };
    let (path, folder) = (lower(path), lower(folder));
    !folder.is_empty() && path.starts_with(&folder)
}

#[cfg(test)]
mod tests;
