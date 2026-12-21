//! Plugins in the headless client: packages read from folders, stores kept in a folder or in
//! memory, and the host installed as the runtime's frame hook.
//!
//! A package is a folder holding `plugin.toml`. `--plugins <dir>` names either one package or a
//! folder of packages; `plugin load <dir>` in a script loads one more.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use dereth_client_sdk::plugin_api::{HostCapability, PluginId};
use dereth_client_sdk::plugins::package::{is_package_root, MANIFEST_FILE};
use dereth_client_sdk::plugins::{HostConfig, Package, PluginSource};

/// The most files one folder package may hold before it is refused unread.
const MAX_FILES: usize = 2_000;

/// Read one package folder: every file under it, by `/`-separated relative path. Hidden files and
/// folders (a leading `.`) are skipped.
///
/// # Errors
/// The folder has no `plugin.toml`, holds too many files, or cannot be read.
pub fn read_package(dir: &Path) -> Result<Package, String> {
    if !is_package_root(|f| dir.join(f).is_file()) {
        return Err(format!("{} has no {MANIFEST_FILE}", dir.display()));
    }
    let mut files = std::collections::BTreeMap::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let entries = std::fs::read_dir(dir.join(&rel))
            .map_err(|e| format!("{}: {e}", dir.join(&rel).display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = rel.join(&name);
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() {
                if files.len() >= MAX_FILES {
                    return Err(format!(
                        "{} holds more than {MAX_FILES} files",
                        dir.display()
                    ));
                }
                let bytes = std::fs::read(dir.join(&path))
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                let key = path
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                files.insert(key, bytes);
            }
        }
    }
    Ok(Package {
        origin: dir.display().to_string(),
        files,
    })
}

/// Read a zip package file.
///
/// # Errors
/// The file cannot be read, or is not a package's zip.
pub fn read_zip_package(file: &Path) -> Result<Package, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    Package::from_zip(&file.display().to_string(), &bytes).map_err(|e| e.to_string())
}

fn is_zip(p: &Path) -> bool {
    p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// Packages under folders: each root is a package itself (a folder or a zip), or holds packages
/// (folders and zips) one level down.
#[derive(Debug, Default, Clone)]
pub struct DirSource {
    pub roots: Vec<PathBuf>,
}

impl PluginSource for DirSource {
    fn list(&mut self) -> Vec<Package> {
        let mut out = Vec::new();
        let read = |p: &Path| {
            if is_zip(p) {
                read_zip_package(p)
            } else {
                read_package(p)
            }
        };
        for root in &self.roots {
            if is_package_root(|f| root.join(f).is_file()) || is_zip(root) {
                match read(root) {
                    Ok(p) => out.push(p),
                    Err(e) => tracing::warn!("plugin package {e}"),
                }
                continue;
            }
            let Ok(entries) = std::fs::read_dir(root) else {
                continue;
            };
            let mut found: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| is_package_root(|f| p.join(f).is_file()) || is_zip(p))
                .collect();
            found.sort();
            for d in found {
                match read(&d) {
                    Ok(p) => out.push(p),
                    Err(e) => tracing::warn!("plugin package {e}"),
                }
            }
        }
        out
    }

    fn fetch(&mut self, id: &PluginId) -> Option<Package> {
        self.list()
            .into_iter()
            .find(|p| p.manifest().is_ok_and(|m| &m.id == id))
    }
}

/// Stores as JSON files and each plugin's data folder, as the desktop keeps them.
pub use dereth_client_sdk::plugin_disk::{DirFiles, DirStorage};

/// The host this client is: no windows drawn, but their trees kept, so `ui dump` and `ui click`
/// can test a plugin's window logic, and the plugins' windows of their own drawing kept on a
/// screen of [`IMMEDIATE_SCREEN`] pixels, so `immediate press`, `key`, `type` and `paste` can
/// test their input; the character list and logging in and out; a bus between
/// clients (in this process, or with `--peers <dir>` the headless clients naming that folder); the
/// character's contracts (`quests`) and the server's quest flags (`quests.flags`); and, with a world (`--world`), the character's movement. Nothing is
/// drawn, so no overlays, and there is no network for plugins.
#[must_use]
pub fn host_config(world: bool) -> HostConfig {
    let mut caps = vec![
        HostCapability::Core,
        HostCapability::UiWindow,
        HostCapability::UiHud,
        HostCapability::SessionPregame,
        HostCapability::PeersLocal,
        HostCapability::Messages,
        HostCapability::Quests,
        HostCapability::QuestsFlags,
        HostCapability::Toolbar,
        HostCapability::UiImmediate,
        HostCapability::UiImmediateText,
        HostCapability::Status,
    ];
    if world {
        caps.push(HostCapability::NavMoveto);
        caps.push(HostCapability::NavSit);
        caps.push(HostCapability::NavJourney);
        caps.push(HostCapability::NavPath);
        caps.push(HostCapability::GameData);
        caps.push(HostCapability::CraftRecipes);
    }
    let mut config = HostConfig::new("dereth-headless", caps);
    // Its plugins' programs' output is printed with the chat, as a person running it reads it.
    config.print_program_output = true;
    // Windows and HUDs, and the plugins' windows of their own drawing and the text for them, are
    // kept for a script to read and drive, and drawn nowhere.
    for cap in [
        HostCapability::UiWindow,
        HostCapability::UiHud,
        HostCapability::UiImmediate,
        HostCapability::UiImmediateText,
    ] {
        config
            .backing
            .insert(cap, dereth_client_sdk::plugin_api::Backing::Kept);
    }
    config
}

/// The engine for plugins in processes of their own, starting each package's `[process]` command
/// as it loads.
#[must_use]
pub fn process_engine(config: &HostConfig) -> crate::remote::RemoteEngine {
    crate::remote::RemoteEngine::new(
        std::rc::Rc::new(crate::remote::ProcessLauncher),
        crate::remote::Admits::Host,
        host_facts(config),
    )
}

/// What a host configured as `config` says of itself in each welcome.
#[must_use]
pub fn host_facts(config: &HostConfig) -> crate::remote::HostFacts {
    crate::remote::HostFacts {
        game: dereth_client_sdk::plugin_api::Game::Dereth
            .name()
            .to_owned(),
        host_name: config.name.clone(),
        host_version: config.version.clone(),
        capabilities: config.backings(),
        unavailable: config.unavailable.iter().map(|s| (*s).to_owned()).collect(),
        facts: config.facts.iter().map(|s| (*s).to_owned()).collect(),
    }
}

/// The screen the plugins' windows of their own drawing are kept on, in pixels, one to one with
/// theirs.
pub const IMMEDIATE_SCREEN: (f64, f64) = (800.0, 600.0);

/// How long a client's port listing lives without being refreshed, in seconds.
const PEER_STALE_SECS: u64 = 60;

/// The bus between headless clients on this machine (`--peers <dir>`): each client binds a
/// loopback datagram socket and lists its port as a file in the folder; a message is sent to
/// every other listed port. Nothing leaves the machine.
#[derive(Debug)]
pub struct LoopbackPeers {
    socket: std::net::UdpSocket,
    dir: PathBuf,
    port: u16,
    refreshed: std::time::Instant,
}

impl LoopbackPeers {
    /// Bind and list this client in `dir`.
    ///
    /// # Errors
    /// The socket or the listing could not be made.
    pub fn open(dir: &Path) -> std::io::Result<Self> {
        let socket = std::net::UdpSocket::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        let peers = Self {
            socket,
            dir: dir.to_owned(),
            port,
            refreshed: std::time::Instant::now(),
        };
        peers.list()?;
        Ok(peers)
    }

    /// Write this client's listing, making it again if another client removed it. The listing
    /// holds the time it was written and its modified time is set to now: rewriting a file with
    /// the bytes it already holds leaves its modified time where it was on some file systems, and
    /// a listing whose time stops moving looks like a client that has gone.
    fn list(&self) -> std::io::Result<()> {
        use std::io::Write as _;
        let now = SystemTime::now();
        let stamp = now
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::fs::create_dir_all(&self.dir)?;
        let mut f = std::fs::File::create(self.listing())?;
        f.write_all(stamp.to_string().as_bytes())?;
        f.set_modified(now)
    }

    /// This client's listing.
    fn listing(&self) -> PathBuf {
        self.dir.join(format!("{}.peer", self.port))
    }

    /// The other clients' ports, dropping listings nobody has refreshed for a minute.
    fn others(&self) -> Vec<u16> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let now = SystemTime::now();
        let mut out = Vec::new();
        for e in entries.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(port) = name
                .strip_suffix(".peer")
                .and_then(|p| p.parse::<u16>().ok())
            else {
                continue;
            };
            if port == self.port {
                continue;
            }
            let fresh = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| listed_recently(t, now));
            if fresh {
                out.push(port);
            } else {
                let _ = std::fs::remove_file(e.path());
            }
        }
        out
    }
}

/// Whether a listing last written at `modified` is still a live client's at `now`. A time ahead
/// of now, as after the clock was set back, counts as fresh.
fn listed_recently(modified: SystemTime, now: SystemTime) -> bool {
    now.duration_since(modified)
        .map_or(true, |age| age.as_secs() <= PEER_STALE_SECS)
}

impl Drop for LoopbackPeers {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.listing());
    }
}

impl dereth_client_sdk::plugins::PluginPeers for LoopbackPeers {
    fn send(&mut self, m: &dereth_client_sdk::plugins::PeerMessage) {
        let text = dereth_client_sdk::plugin_api::Value::map()
            .with("from", m.from.as_str())
            .with("plugin", m.plugin.as_str())
            .with("channel", m.channel.as_str())
            .with("data", m.data.as_str())
            .to_json();
        for port in self.others() {
            let _ = self
                .socket
                .send_to(text.as_bytes(), (std::net::Ipv4Addr::LOCALHOST, port));
        }
    }

    fn receive(&mut self) -> Vec<dereth_client_sdk::plugins::PeerMessage> {
        if self.refreshed.elapsed().as_secs() >= 10 {
            self.refreshed = std::time::Instant::now();
            let _ = self.list();
        }
        let mut out = Vec::new();
        let mut buf = vec![0_u8; 65_536];
        for _ in 0..256 {
            match self.socket.recv_from(&mut buf) {
                Ok((n, from)) if from.ip().is_loopback() => {
                    let Ok(v) = std::str::from_utf8(&buf[..n])
                        .map_err(|_| ())
                        .and_then(|t| {
                            dereth_client_sdk::plugin_api::Value::from_json(t).map_err(|_| ())
                        })
                    else {
                        continue;
                    };
                    let s = |k: &str| v.get(k).as_str().unwrap_or_default().to_owned();
                    out.push(dereth_client_sdk::plugins::PeerMessage {
                        from: s("from"),
                        plugin: s("plugin"),
                        channel: s("channel"),
                        data: s("data"),
                    });
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                // A datagram to a client that has gone comes back as a reset on some systems.
                Err(_) => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the headless client's own transport between its processes, the bus's
    //! behavior pinned by `peers/message`; and what it says it keeps, its behavior pinned by the
    //! `immediate` cases).
    use super::LoopbackPeers;
    use dereth_client_sdk::plugins::{PeerMessage, PluginPeers};

    /// The headless client says it keeps, and draws nowhere, the declared windows and HUDs and
    /// the plugins' own windows and their text; everything else it offers it backs fully.
    #[test]
    fn the_headless_client_says_it_keeps_the_windows_it_draws_nowhere() {
        let facts = super::host_facts(&super::host_config(false));
        for cap in [
            "ui.window",
            "ui.hud",
            "ui.immediate",
            "ui.immediate.textinput",
        ] {
            assert_eq!(facts.capabilities.get(cap).as_str(), Some("kept"), "{cap}");
        }
        assert_eq!(facts.capabilities.get("core").as_str(), Some("full"));
    }

    /// The headless client draws nothing, so it offers nothing that needs the game drawn (the
    /// world's light among them), with a world or without.
    #[test]
    fn the_headless_client_offers_nothing_that_needs_the_game_drawn() {
        for world in [false, true] {
            let facts = super::host_facts(&super::host_config(world));
            for cap in dereth_client_sdk::plugin_api::HostCapability::ALL {
                if cap.needs_drawing() {
                    assert!(
                        facts.capabilities.get(cap.name()).is_nil(),
                        "{cap} with world {world}"
                    );
                }
            }
            assert!(facts.capabilities.get("world.light").is_nil());
        }
    }

    #[test]
    fn two_clients_naming_one_folder_hear_each_other_and_not_themselves() {
        let dir =
            std::env::temp_dir().join(format!("dereth-headless-peers-{}", std::process::id()));
        let mut a = LoopbackPeers::open(&dir).expect("bound");
        let mut b = LoopbackPeers::open(&dir).expect("bound");
        let m = PeerMessage {
            from: "Leader".into(),
            plugin: "network.dereth.tank".into(),
            channel: "fellow".into(),
            data: "{\"n\":1}".into(),
        };
        a.send(&m);
        // Polled until it arrives; the bound only ends a hang.
        let give_up = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let mut heard = Vec::new();
        while heard.is_empty() && std::time::Instant::now() < give_up {
            heard.extend(b.receive());
            if heard.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        assert_eq!(heard, vec![m]);
        assert!(a.receive().is_empty(), "the sender does not hear itself");
        drop((a, b));
        let left = std::fs::read_dir(&dir).map(Iterator::count).unwrap_or(0);
        let _ = std::fs::remove_dir(&dir);
        assert_eq!(left, 0, "each client's listing goes with it");
    }

    /// A folder of its own for one test.
    /// A store round-trips through its file, its scope's `:` written as `_`.
    #[test]
    fn a_store_round_trips_through_its_file() {
        use dereth_client_sdk::plugins::PluginStorage as _;
        let root = scratch("store");
        let mut s = super::DirStorage { root: root.clone() };
        s.save("t.xp", "character:Aldric", "{\"n\":1}");
        assert_eq!(
            s.load("t.xp", "character:Aldric").as_deref(),
            Some("{\"n\":1}")
        );
        assert!(root.join("t.xp").join("character_Aldric.json").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Each plugin's files are kept by path under its own data folder, listed but for hidden
    /// ones, and read back as written.
    #[test]
    fn a_plugins_data_folder_keeps_its_files_by_path_and_lists_all_but_hidden_ones() {
        use dereth_client_sdk::plugins::PluginFiles as _;
        let root = scratch("data");
        let mut f = super::DirFiles { root: root.clone() };
        f.write("t.xp", "routes/home.nav", b"route")
            .expect("written");
        f.write("t.xp", "profile.txt", b"profile").expect("written");
        std::fs::write(root.join("t.xp").join(".hidden"), b"x").expect("written");
        let mut listed = f.list("t.xp");
        listed.sort();
        assert_eq!(listed, ["profile.txt", "routes/home.nav"]);
        assert_eq!(
            f.read("t.xp", "routes/home.nav").as_deref(),
            Some(&b"route"[..])
        );
        assert_eq!(f.read("t.xp", "missing.txt"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "dereth-headless-peers-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Set a listing's modified time, as the clock would have left it.
    fn date_listing(path: &std::path::Path, at: std::time::SystemTime) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .and_then(|f| f.set_modified(at))
            .expect("dated");
    }

    /// Let the next poll refresh the listing, as if its interval had passed.
    fn refresh_due(p: &mut LoopbackPeers) {
        p.refreshed = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_secs(11))
            .expect("the clock has run eleven seconds");
    }

    #[test]
    fn a_refresh_moves_a_listing_back_past_the_stale_limit_and_makes_a_removed_one_again() {
        let dir = scratch("refresh");
        let mut a = LoopbackPeers::open(&dir).expect("a");
        let b = LoopbackPeers::open(&dir).expect("b");
        let limit = std::time::Duration::from_secs(super::PEER_STALE_SECS);
        let long_ago = std::time::SystemTime::now() - 2 * limit;
        date_listing(&a.listing(), long_ago);
        refresh_due(&mut a);
        let _ = a.receive();
        let refreshed = std::fs::metadata(a.listing())
            .and_then(|m| m.modified())
            .expect("listed");
        assert!(
            refreshed > long_ago + limit,
            "the refresh moved the listing's time: {long_ago:?} -> {refreshed:?}"
        );
        assert_eq!(b.others(), vec![a.port], "the other client still finds it");
        std::fs::remove_file(a.listing()).expect("removed");
        refresh_due(&mut a);
        let _ = a.receive();
        assert_eq!(b.others(), vec![a.port], "a removed listing is made again");
        drop((a, b));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_listing_dated_ahead_of_the_clock_is_kept() {
        let dir = scratch("ahead");
        let a = LoopbackPeers::open(&dir).expect("a");
        let b = LoopbackPeers::open(&dir).expect("b");
        let ahead = std::time::SystemTime::now() + std::time::Duration::from_secs(3_600);
        date_listing(&a.listing(), ahead);
        assert_eq!(b.others(), vec![a.port]);
        assert!(a.listing().is_file(), "the listing is not removed");
        drop((a, b));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
