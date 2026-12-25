//! Plugins on the desktop: packages found in the plugins folder in the settings folder, in each
//! `--offer-plugins` folder (the launcher's installs) and among the plugins that come with the
//! client, packages named with `--plugins`, stores kept beside them, and the host installed as the
//! runtime's frame hook.
//!
//! A package is a folder holding `plugin.toml`. A found plugin loads once it is enabled in the
//! plugin panel (`/plugin`); once loaded it may do what every permission covers. The plugins the
//! launcher offers (`--offer-plugins`: its installs and the player's own folders) are enabled the
//! first time the client sees them, and the others wait for the player's Enable; a Disable is kept
//! as an Enable is. A `--plugins` folder's plugins load at once: the command line names them. With
//! `--plugin-dev` a plugin is reloaded whenever one of its files changes. Plugins beside the
//! program are found too ([`bundled_dir_for`]): releases carry
//! none (players install Dereth's from its plugin source, through the launcher). A client built
//! from the repository finds what any client finds and no more: a developer names the samples'
//! folder with `--plugins`, or adds it as a folder on the launcher's Plugins page.
//!
//! The desktop offers every drawn capability (windows, HUDs, markers, the arrow, radar and map
//! marks), movement, the character list, a bus between the player's clients on this machine
//! ([`LoopbackPeers`]: loopback datagrams, each client's port listed in the settings folder), and
//! HTTPS off the frame's thread ([`ThreadNet`]). The world's policy comes from `--plugin-policy`,
//! a file or an `https://` URL, which the launcher passes from the world's entry. Each plugin's
//! data folder ([`DirFiles`]) is `plugin-data/<id>` in the settings
//! folder: the player puts files there for it (a profile, a route) and it saves files there.
//!
//! A package with a `[process]` table runs as a program of its own, started across frames as it is
//! enabled; a program the player starts connects as a plugin through the endpoint file
//! `plugin-endpoints/<process id>.json` in the settings folder, proving its token
//! ([`Sidecars`]).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use dereth_client_runtime::travel::Fetched;
use dereth_plugin_api::HostCapability;
use dereth_plugin_host::{HostConfig, PluginHook, PluginHost, PluginStorage};
use dereth_plugin_host::{HttpRequest, HttpResponse, PeerMessage, PluginPeers};
#[cfg(test)]
use dereth_plugin_net::PublicOnly;
use dereth_plugin_net::ThreadNet;

pub use dereth_plugin_disk::{DirFiles, DirSource, DirStorage, Sidecars};

/// The plugins folder's name in the settings folder, and of the folder of plugins that come with
/// the client, beside its program.
pub const PLUGINS_DIR_NAME: &str = "plugins";

/// The folder of the plugins that come with the client, for the client's program at `exe`: beside
/// the program (the Windows release's folder), among a macOS bundle's resources, or in the
/// AppImage's own folder of the app's files. None when there is none: a build of one's own, run
/// from a source checkout's `target` folder, finds none of the checkout's plugins by itself.
#[must_use]
pub fn bundled_dir_for(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    [
        dir.join(PLUGINS_DIR_NAME),
        dir.join("..").join("Resources").join(PLUGINS_DIR_NAME),
        dir.join("..")
            .join("lib")
            .join("Dereth")
            .join(PLUGINS_DIR_NAME),
    ]
    .into_iter()
    .find(|d| d.is_dir())
}

/// The plugin stores' folder's name in the settings folder.
pub const STORE_DIR_NAME: &str = "plugin-store";
/// The plugins' data folders' folder's name in the settings folder.
pub const DATA_DIR_NAME: &str = "plugin-data";

/// The folder, in the settings folder, where each client lists its bus port.
pub const PEERS_DIR_NAME: &str = "plugin-peers";

/// How long a client's port listing lives without being refreshed, in seconds.
const PEER_STALE_SECS: u64 = 60;

/// The bus between the player's clients on this machine: each client binds a loopback datagram
/// socket and lists its port as a file in the settings folder's `plugin-peers` folder; a message
/// is sent to every other listed port. Nothing leaves the machine.
#[derive(Debug)]
pub struct LoopbackPeers {
    socket: std::net::UdpSocket,
    dir: PathBuf,
    port: u16,
    refreshed: std::time::Instant,
}

impl LoopbackPeers {
    /// Bind and list this client.
    ///
    /// # Errors
    /// The socket or the listing could not be made.
    pub fn open(settings_dir: &Path) -> std::io::Result<Self> {
        let socket = std::net::UdpSocket::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        let dir = settings_dir.join(PEERS_DIR_NAME);
        let peers = Self {
            socket,
            dir,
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

impl PluginPeers for LoopbackPeers {
    fn send(&mut self, m: &PeerMessage) {
        let text = dereth_plugin_api::Value::map()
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

    fn receive(&mut self) -> Vec<PeerMessage> {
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
                        .and_then(|t| dereth_plugin_api::Value::from_json(t).map_err(|_| ()))
                    else {
                        continue;
                    };
                    let s = |k: &str| v.get(k).as_str().unwrap_or_default().to_owned();
                    out.push(PeerMessage {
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

/// The user agent a plugin's request (and the client's own) carries.
const USER_AGENT: &str = concat!("dereth-plugins/", env!("CARGO_PKG_VERSION"));

/// The client that makes a request ([`dereth_plugin_net::agent`]), with the client's user agent.
#[cfg(test)]
fn agent(public_only: bool) -> ureq::Agent {
    dereth_plugin_net::agent(USER_AGENT, public_only)
}

/// One request, made now ([`dereth_plugin_net::fetch`]), with the client's user agent.
fn fetch(r: &HttpRequest, public_only: bool) -> Result<HttpResponse, String> {
    dereth_plugin_net::fetch(r, USER_AGENT, public_only)
}

/// The world's policy document from `--plugin-policy`: a file's text, or an `https://` URL's.
fn policy_text(source: &str) -> Result<String, String> {
    if source.starts_with("https://") {
        fetch_text(source)
    } else {
        std::fs::read_to_string(source).map_err(|e| format!("{source}: {e}"))
    }
}

/// A text a client switch names: an `http://` or `https://` URL's, or a file's.
///
/// # Errors
/// The fetch or the read failed, the server answered other than 200, or the text is not UTF-8.
pub fn fetch_text(source: &str) -> Result<String, String> {
    if is_url(source) {
        let r = get(source)?;
        if r.status != 200 {
            return Err(format!("{source} answered HTTP {}", r.status));
        }
        String::from_utf8(r.body).map_err(|_| format!("{source} is not text"))
    } else {
        std::fs::read_to_string(source).map_err(|e| format!("{source}: {e}"))
    }
}

/// What a client switch's text brought ([`fetch_text`]'s, with the server's answer kept): the
/// text of a file or of an `http://` or `https://` URL's `200`, the code of any other answer,
/// or why there was none.
#[must_use]
pub fn fetched(source: &str) -> Fetched {
    if !is_url(source) {
        return std::fs::read_to_string(source)
            .map_or_else(|e| Fetched::Failed(e.to_string()), Fetched::Text);
    }
    match get(source) {
        Err(why) => Fetched::Failed(why),
        Ok(r) if r.status != 200 => Fetched::Http(r.status),
        Ok(r) => String::from_utf8(r.body)
            .map_or_else(|_| Fetched::Failed("not text".to_owned()), Fetched::Text),
    }
}

fn is_url(source: &str) -> bool {
    source.starts_with("https://") || source.starts_with("http://")
}

/// A `GET` of `url`, made now, for the client itself.
fn get(url: &str) -> Result<HttpResponse, String> {
    fetch(
        &HttpRequest {
            method: "GET".into(),
            url: url.to_owned(),
            headers: Vec::new(),
            body: None,
        },
        false,
    )
}

/// What the desktop's plugin host is, and where it looks.
#[derive(Debug, Clone, Default)]
pub struct DesktopPlugins {
    /// The settings folder; its `plugins` folder is always where plugins are found, and
    /// `plugin-store` holds the stores.
    pub settings_dir: Option<PathBuf>,
    /// `--plugins` folders: their plugins load at once.
    pub extra_dirs: Vec<PathBuf>,
    /// `--offer-plugins` folders (the launcher's installs and the player's own folders): their
    /// plugins are found, each ticked the first time the client sees it.
    pub offered_dirs: Vec<PathBuf>,
    /// The plugins that come with the client ([`bundled_dir_for`]): found, after the others.
    pub bundled_dir: Option<PathBuf>,
    /// `--plugin-dev`.
    pub watch: bool,
    /// `--plugin-policy`: the world's policy document, a file or an `https://` URL.
    pub policy: Option<String>,
    /// How long a plugin's entry may run before it is stopped, in milliseconds; the host's own
    /// when `None`. A busy machine may raise it.
    pub call_budget_ms: Option<f64>,
}

impl DesktopPlugins {
    /// The host: the `--plugins` packages queued for the first frame, and the found ones listed in
    /// this order: the plugins folder's, each off until the player ticks it; the launcher's, each
    /// ticked the first time the client sees it; and the ones that come with the client, each off
    /// until the player ticks it.
    #[must_use]
    pub fn host(&self) -> PluginHost {
        self.host_with_sound(true)
    }

    /// [`Self::host`], offering `audio.play` only when the client has sound (`sound`): with no
    /// sound device (`--no-sound`, or none that would open), a plugin finds it not there.
    #[must_use]
    pub fn host_with_sound(&self, sound: bool) -> PluginHost {
        let mut own = Vec::new();
        if let Some(dir) = &self.settings_dir {
            let plugins = dir.join(PLUGINS_DIR_NAME);
            let _ = std::fs::create_dir_all(&plugins);
            own.push(plugins);
        }
        let storage: Box<dyn PluginStorage> = match &self.settings_dir {
            Some(dir) => Box::new(DirStorage {
                root: dir.join(STORE_DIR_NAME),
            }),
            None => Box::new(dereth_plugin_host::MemoryStorage::default()),
        };
        let mut config = HostConfig::new(
            "dereth-desktop",
            vec![
                HostCapability::Core,
                HostCapability::UiWindow,
                HostCapability::UiHud,
                HostCapability::OverlayWorld,
                HostCapability::OverlayArrow,
                HostCapability::OverlayRadar,
                HostCapability::OverlayMap,
                HostCapability::MapClicks,
                HostCapability::WorldPicks,
                HostCapability::UiCamera,
                HostCapability::WorldLight,
                HostCapability::AudioPlay,
                HostCapability::NavMoveto,
                HostCapability::NavSit,
                HostCapability::NavJourney,
                HostCapability::NavPath,
                HostCapability::SessionPregame,
                HostCapability::SessionNotice,
                HostCapability::PeersLocal,
                HostCapability::NetHttp,
                HostCapability::Messages,
                HostCapability::UiIcons,
                HostCapability::RetailUi,
                HostCapability::GameData,
                HostCapability::CraftRecipes,
                HostCapability::Quests,
                HostCapability::QuestsFlags,
                HostCapability::Toolbar,
                HostCapability::Bindings,
                HostCapability::UiImmediate,
                HostCapability::UiImmediateText,
                HostCapability::UiDrag,
                HostCapability::Status,
            ],
        );
        if !sound {
            config
                .capabilities
                .retain(|c| *c != HostCapability::AudioPlay);
        }
        config.watch = self.watch;
        if let Some(ms) = self.call_budget_ms {
            config.limits.call_budget_ms = ms;
        }
        config.facts = [
            dereth_plugin_host::observe::GAME_FACTS,
            dereth_plugin_host::observe::SCREEN_FACTS,
            &[dereth_plugin_host::observe::DRAG_FACT],
        ]
        .concat();
        let facts = dereth_plugin_disk::host_facts(&config);
        let mut processes = dereth_plugin_process::RemoteEngine::new(
            std::rc::Rc::new(dereth_plugin_process::ProcessLauncher),
            dereth_plugin_process::Admits::Host,
            facts,
        )
        .starting_across_frames();
        let sidecars = self.settings_dir.as_deref().and_then(|dir| {
            let opened = dereth_plugin_process::endpoint_file_in(dir)
                .map_err(|e| e.to_string())
                .and_then(|file| {
                    dereth_plugin_process::AttachPoint::open_as(&config.name, Some(&file))
                });
            match opened {
                Ok(point) => Some(point),
                Err(e) => {
                    tracing::warn!("programs cannot connect as plugins: {e}");
                    None
                }
            }
        });
        if let Some(point) = &sidecars {
            processes = processes.with_attached(point.attached());
        }
        // `DERETH_PLUGIN_PROFILE=1`: each Lua plugin writes where its time goes to its console
        // (and so to the log, `dereth::plugin` at debug) every half minute.
        config.limits.profile =
            std::env::var_os("DERETH_PLUGIN_PROFILE").is_some_and(|v| !v.is_empty() && v != "0");
        let lua = dereth_plugin_lua::LuauEngine::dereth();
        #[cfg(any(target_os = "macos", target_os = "linux", windows))]
        let lua = lua.with_thread_clock(|| {
            cpu_time::ThreadTime::try_now()
                .ok()
                .map(|t| t.as_duration())
        });
        let mut host = PluginHost::new(
            config,
            Box::new(lua),
            Box::new(DirSource::new(self.extra_dirs.clone())),
            storage,
        )
        .with_engine(Box::new(dereth_plugin_wasm::WasmEngine::interpreted()))
        .with_engine(Box::new(processes))
        .with_net(Box::new(ThreadNet::new(USER_AGENT)))
        .with_found(Box::new(DirSource::new(own)))
        .with_offered(Box::new(DirSource::new(self.offered_dirs.clone())))
        .with_found(Box::new(DirSource::new(
            self.bundled_dir.iter().cloned().collect(),
        )));
        if let Some(point) = sidecars {
            host = host.with_arrivals(Box::new(Sidecars(point)));
        }
        if let Some(dir) = &self.settings_dir {
            host = host.with_files(Box::new(
                DirFiles {
                    root: dir.join(DATA_DIR_NAME),
                }
                .with_publications(),
            ));
        }
        if let Some(dir) = &self.settings_dir {
            match LoopbackPeers::open(dir) {
                Ok(p) => host = host.with_peers(Box::new(p)),
                Err(e) => tracing::warn!("the plugin bus between clients is off: {e}"),
            }
        }
        if let Some(source) = &self.policy {
            match policy_text(source).and_then(|t| dereth_plugin_host::policy_doc::parse(&t)) {
                Ok(p) => host.set_world_policy(p),
                Err(e) => tracing::warn!("--plugin-policy: {e}; the defaults apply"),
            }
        }
        host.load_all();
        host
    }

    /// Install the host into the application's frame, reading the game's data through the
    /// application's data files.
    pub fn install(&self, app: &mut crate::app::CoreApp) {
        let host = self
            .host_with_sound(app.audio.as_ref().is_some_and(|a| a.has_device()))
            .with_game_data(Box::new(StoreData(app.store.clone())));
        app.install_frame_hook(Box::new(PluginHook { host }));
    }
}

/// The game's data, as the application's data files hold it, for a plugin host made apart from
/// [`DesktopPlugins::install`] (a conformance case's).
#[must_use]
pub fn game_data(
    app: &crate::app::CoreApp,
) -> Box<dyn dereth_plugin_host::gamedata::PluginGameData> {
    Box::new(StoreData(app.store.clone()))
}

/// The retail data files, as the plugin host reads the game's data for plugins.
#[derive(Debug, Clone)]
struct StoreData(std::sync::Arc<dereth_dat::RetailDatStore>);

impl dereth_plugin_host::gamedata::PluginGameData for StoreData {
    fn read_cell(&self, id: u32) -> Option<Vec<u8>> {
        self.0.read_cell(dereth_primitives::DataId(id)).ok()
    }

    fn read_portal(&self, id: u32) -> Option<Vec<u8>> {
        self.0.read_portal(dereth_primitives::DataId(id)).ok()
    }
}

/// Write every plugin store out, at shutdown.
pub fn flush(app: &mut crate::app::CoreApp) {
    if let Some(hook) = app
        .frame_hook_mut()
        .and_then(|h| h.as_any_mut().downcast_mut::<PluginHook>())
    {
        hook.host.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::{DirSource, DirStorage};
    use dereth_plugin_host::{PluginSource, PluginStorage};

    /// Behaviour: none (the desktop's own transport: a plugin's request reaches no address of this
    /// machine or a private network).
    #[test]
    fn a_plugins_request_to_a_name_of_this_machine_is_not_made() {
        use ureq::unversioned::resolver::Resolver as _;
        let uri: ureq::http::Uri = "https://localhost:443/".parse().unwrap();
        let config = ureq::config::Config::default();
        let timeout = ureq::unversioned::transport::NextTimeout {
            after: ureq::unversioned::transport::time::Duration::NotHappening,
            reason: ureq::Timeout::Resolve,
        };
        let refused = super::PublicOnly::default().resolve(&uri, &config, timeout);
        assert!(
            matches!(&refused, Err(ureq::Error::Io(e)) if e.kind() == std::io::ErrorKind::PermissionDenied),
            "{refused:?}"
        );
        let r = super::fetch(
            &dereth_plugin_host::HttpRequest {
                method: "GET".into(),
                url: "https://localhost:1/".into(),
                headers: Vec::new(),
                body: None,
            },
            true,
        );
        assert!(
            r.as_ref().is_err_and(|e| e.contains("private network")),
            "{r:?}"
        );
    }

    /// A server on loopback that answers each connection once with `answer` (its whole HTTP
    /// response) and then closes it; its address.
    fn answering(answer: Vec<u8>) -> std::net::SocketAddr {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let at = listener.local_addr().expect("its address");
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut head = [0u8; 4096];
                let _ = stream.read(&mut head);
                let _ = stream.write_all(&answer);
            }
        });
        at
    }

    fn get(url: String) -> Result<dereth_plugin_host::HttpResponse, String> {
        super::fetch(
            &dereth_plugin_host::HttpRequest {
                method: "GET".into(),
                url,
                headers: Vec::new(),
                body: None,
            },
            false,
        )
    }

    /// Behaviour: none (the desktop's own transport: the limits on a plugin's requests).
    #[test]
    fn a_plugins_request_gives_up_after_thirty_seconds_follows_no_redirect_and_goes_straight() {
        let agent = super::agent(true);
        let config = agent.config();
        assert_eq!(
            config.timeouts().global,
            Some(std::time::Duration::from_secs(30))
        );
        assert_eq!(config.max_redirects(), 0);
        assert!(config.proxy().is_none());
    }

    /// Behaviour: none (the desktop's own transport: a redirect is the answer, not followed).
    #[test]
    fn a_redirect_is_answered_as_it_is_and_not_followed() {
        let at = answering(
            b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/elsewhere\r\nContent-Length: 0\r\n\r\n"
                .to_vec(),
        );
        let r = get(format!("http://{at}/moved")).expect("an answer");
        assert_eq!(r.status, 302);
    }

    /// Behaviour: none (the desktop's own transport: an answer's body is at most 8 MiB).
    #[test]
    fn an_answer_over_eight_mib_fails_and_one_of_eight_mib_arrives() {
        let answer = |len: usize| {
            let mut a = format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\n\r\n").into_bytes();
            a.resize(a.len() + len, b'x');
            a
        };
        let cap = dereth_plugin_host::net::MAX_BODY;
        assert_eq!(cap, 8 << 20);
        let at = answering(answer(cap));
        let r = get(format!("http://{at}/at")).expect("an answer of the cap itself");
        assert_eq!(r.body.len(), cap);
        let at = answering(answer(cap + 1));
        assert!(get(format!("http://{at}/over")).is_err());
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("dereth-plugins-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("scratch");
        d
    }

    #[test]
    fn a_folder_of_packages_is_read_and_an_edited_one_is_reported_changed() {
        let root = scratch("source");
        let pkg = root.join("xp");
        std::fs::create_dir_all(pkg.join(".git")).expect("dirs");
        std::fs::write(
            pkg.join("plugin.toml"),
            "id = \"t.xp\"\nname = \"X\"\nversion = \"1.0.0\"\napi = \"0.1\"\n",
        )
        .expect("write");
        std::fs::write(pkg.join("main.lua"), "print(1)").expect("write");
        std::fs::write(pkg.join(".git/HEAD"), "x").expect("write");
        let mut s = DirSource::new(vec![root.clone()]);
        let list = s.list();
        assert_eq!(list.len(), 1);
        assert_eq!(
            list[0].files.keys().cloned().collect::<Vec<_>>(),
            ["main.lua", "plugin.toml"]
        );
        assert!(s.changed().is_empty());
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        let f = std::fs::File::options()
            .write(true)
            .open(pkg.join("main.lua"))
            .expect("open");
        f.set_modified(later).expect("touch");
        assert_eq!(
            s.changed()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["t.xp"]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn two_clients_on_the_loopback_bus_hear_each_other_and_not_themselves() {
        use dereth_plugin_host::{PeerMessage, PluginPeers};
        let root = scratch("peers");
        let mut a = super::LoopbackPeers::open(&root).expect("a");
        let mut b = super::LoopbackPeers::open(&root).expect("b");
        let m = PeerMessage {
            from: "Leader".into(),
            plugin: "network.dereth.follow".into(),
            channel: "where".into(),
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
        drop(a);
        drop(b);
        assert_eq!(
            std::fs::read_dir(root.join(super::PEERS_DIR_NAME))
                .map(Iterator::count)
                .unwrap_or(0),
            0,
            "each client takes its listing down"
        );
        let _ = std::fs::remove_dir_all(&root);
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
    fn refresh_due(p: &mut super::LoopbackPeers) {
        p.refreshed = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_secs(11))
            .expect("the clock has run eleven seconds");
    }

    /// Behaviour: none (the desktop's own transport between its processes: a running client's
    /// listing keeps being found).
    #[test]
    fn a_refresh_moves_a_listing_back_past_the_stale_limit_and_makes_a_removed_one_again() {
        use dereth_plugin_host::PluginPeers;
        let root = scratch("peers-refresh");
        let mut a = super::LoopbackPeers::open(&root).expect("a");
        let b = super::LoopbackPeers::open(&root).expect("b");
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
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Behaviour: none (the desktop's own transport between its processes: a clock set back
    /// does not drop running clients).
    #[test]
    fn a_listing_dated_ahead_of_the_clock_is_kept() {
        let root = scratch("peers-ahead");
        let a = super::LoopbackPeers::open(&root).expect("a");
        let b = super::LoopbackPeers::open(&root).expect("b");
        let ahead = std::time::SystemTime::now() + std::time::Duration::from_secs(3_600);
        date_listing(&a.listing(), ahead);
        assert_eq!(b.others(), vec![a.port]);
        assert!(a.listing().is_file(), "the listing is not removed");
        drop((a, b));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Behaviour: none (the desktop's own transport between its processes: earlier clients
    /// list themselves with an empty file and read only a listing's name and time).
    #[test]
    fn an_earlier_clients_empty_listing_is_sent_to_and_ours_reads_as_its_did() {
        use dereth_plugin_host::{PeerMessage, PluginPeers};
        let root = scratch("peers-earlier");
        let mut a = super::LoopbackPeers::open(&root).expect("a");
        let earlier = std::net::UdpSocket::bind((std::net::Ipv4Addr::LOCALHOST, 0)).expect("bound");
        // The bound only ends a hang.
        earlier
            .set_read_timeout(Some(std::time::Duration::from_secs(30)))
            .expect("timeout");
        let port = earlier.local_addr().expect("addr").port();
        let dir = root.join(super::PEERS_DIR_NAME);
        std::fs::write(dir.join(format!("{port}.peer")), b"").expect("listed");
        let m = PeerMessage {
            from: "Leader".into(),
            plugin: "network.dereth.follow".into(),
            channel: "where".into(),
            data: "{\"n\":1}".into(),
        };
        a.send(&m);
        let mut buf = vec![0_u8; 65_536];
        let (n, _) = earlier.recv_from(&mut buf).expect("heard");
        let v = dereth_plugin_api::Value::from_json(std::str::from_utf8(&buf[..n]).expect("text"))
            .expect("json");
        assert_eq!(v.get("channel").as_str(), Some("where"));
        let name = a
            .listing()
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        assert_eq!(name, Some(format!("{}.peer", a.port)));
        let age = std::fs::metadata(a.listing())
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok());
        assert!(
            age.is_some_and(|age| age.as_secs() <= super::PEER_STALE_SECS),
            "{age:?}"
        );
        drop(a);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_store_round_trips_through_its_file() {
        let root = scratch("store");
        let mut s = DirStorage { root: root.clone() };
        s.save("t.xp", "character:Aldric", "{\"n\":1}");
        assert_eq!(
            s.load("t.xp", "character:Aldric").as_deref(),
            Some("{\"n\":1}")
        );
        assert!(root.join("t.xp").join("character_Aldric.json").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Behaviour: none (the desktop's own data folders: each plugin's files kept by path under its
    /// own folder, listed but for hidden ones, read back as written).
    #[test]
    fn a_plugins_data_folder_keeps_its_files_by_path_and_lists_all_but_hidden_ones() {
        use dereth_plugin_host::PluginFiles as _;
        let root = scratch("data");
        let mut f = super::DirFiles { root: root.clone() };
        f.write("t.xp", "routes/home.nav", b"route")
            .expect("written");
        f.write("t.xp", "profile.txt", b"profile").expect("written");
        std::fs::write(root.join("t.xp").join(".hidden"), b"x").expect("written");
        assert!(root.join("t.xp").join("routes").join("home.nav").is_file());
        let mut listed = f.list("t.xp");
        listed.sort();
        assert_eq!(listed, ["profile.txt", "routes/home.nav"]);
        assert_eq!(
            f.read("t.xp", "routes/home.nav").as_deref(),
            Some(&b"route"[..])
        );
        assert_eq!(f.read("t.xp", "missing.txt"), None);
        assert!(f.list("t.other").is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The plugins that come with the client are found where each release puts them for its
    /// program: beside it (the Windows folder), among a macOS bundle's resources, in the
    /// AppImage's own folder of the app's files; a build with none finds none, and a build of
    /// one's own in a source checkout finds none of the checkout's plugins by itself.
    /// Behaviour: plugins.load.a-found-plugin-is-listed-off-until-the-player-ticks-it
    #[test]
    fn the_plugins_that_come_with_the_client_are_found_where_each_release_puts_them() {
        let root = scratch("bundled-dirs");
        let windows = root.join("dereth-0.5.0");
        std::fs::create_dir_all(windows.join("plugins")).expect("dirs");
        assert_eq!(
            super::bundled_dir_for(&windows.join("dereth-client.exe")),
            Some(windows.join("plugins"))
        );
        let mac = root.join("Dereth.app").join("Contents");
        std::fs::create_dir_all(mac.join("MacOS")).expect("dirs");
        std::fs::create_dir_all(mac.join("Resources").join("plugins")).expect("dirs");
        let found = super::bundled_dir_for(&mac.join("MacOS").join("dereth-client"));
        assert!(found.is_some_and(|d| d.ends_with("Resources/plugins") && d.is_dir()));
        let appimage = root.join("squashfs-root").join("usr");
        std::fs::create_dir_all(appimage.join("bin")).expect("dirs");
        std::fs::create_dir_all(appimage.join("lib").join("Dereth").join("plugins")).expect("dirs");
        let found = super::bundled_dir_for(&appimage.join("bin").join("dereth-client"));
        assert!(found.is_some_and(|d| d.ends_with("lib/Dereth/plugins") && d.is_dir()));
        let own_build = root.join("target").join("release");
        std::fs::create_dir_all(&own_build).expect("dirs");
        assert_eq!(
            super::bundled_dir_for(&own_build.join("dereth-client.exe")),
            None
        );
        // A build of one's own in a source checkout's `target` folder finds none of the
        // checkout's plugins, for its profile's folder and for a target's: it finds what any
        // client finds.
        let checkout = root.join("checkout");
        std::fs::create_dir_all(checkout.join("dereth").join("plugins")).expect("dirs");
        for build in [
            checkout.join("target").join("release"),
            checkout
                .join("target")
                .join("x86_64-pc-windows-msvc")
                .join("release"),
        ] {
            std::fs::create_dir_all(&build).expect("dirs");
            assert_eq!(
                super::bundled_dir_for(&build.join("dereth-client.exe")),
                None
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// One frame of `host`, at `t` seconds, with no character in the world: answers the commands
    /// the host claims.
    fn step(host: &mut dereth_plugin_host::PluginHost, t: f64) -> Vec<String> {
        let view = dereth_client_contract::EmptyGameView;
        let world = dereth_client_model::World::new();
        let table = dereth_client_model::cmd::CommandInterp::new();
        let mut frame = dereth_client_runtime::frame_hook::HookFrame::new(
            &view,
            &world,
            &table,
            t,
            t,
            &[],
            &[],
        );
        host.step(&mut frame);
        frame.into_output().verbs.unwrap_or_default()
    }

    /// A plugin package folder `dir`/`folder` of id `id`, active before the world too.
    fn plugin_at(dir: &std::path::Path, folder: &str, id: &str) {
        let at = dir.join(folder);
        std::fs::create_dir_all(&at).expect("dirs");
        std::fs::write(
            at.join("plugin.toml"),
            format!(
                "id = \"{id}\"\nname = \"{folder}\"\nversion = \"1.0.0\"\napi = \"0.1\"\ncontexts = [\"pregame\", \"world\"]\n"
            ),
        )
        .expect("write");
        std::fs::write(at.join("main.lua"), "print('up')").expect("write");
    }

    /// Every way the desktop finds a plugin (its settings folder's `plugins`, a folder the
    /// launcher offers with `--offer-plugins`, the plugins that come with the client) lists it,
    /// and `/plugin` is the client's from the first frame, with nothing to turn on first. The
    /// launcher's plugin loads at the first start with no tick; the others wait for theirs, and a
    /// `--plugins` folder's plugin loads at once. Each tick and untick is kept in the settings
    /// folder for the next start: the launcher's plugin, unticked, stays off though the launcher
    /// offers it still.
    /// Behaviour: plugins.load.a-plugin-a-launcher-offers-starts-on-and-an-untick-is-kept
    #[test]
    fn the_launchers_plugins_load_at_first_and_the_others_wait_for_their_tick() {
        let root = scratch("found-sources");
        let settings = root.join("settings");
        plugin_at(&settings.join("plugins"), "mine", "t.mine");
        let offered = root.join("launcher");
        plugin_at(&offered, "installed", "t.installed");
        let bundled = root.join("bundled");
        plugin_at(&bundled, "sample", "t.sample");
        let named = root.join("named");
        plugin_at(&named, "asked", "t.asked");
        let desktop = super::DesktopPlugins {
            settings_dir: Some(settings),
            extra_dirs: vec![named],
            offered_dirs: vec![offered],
            bundled_dir: Some(bundled),
            ..super::DesktopPlugins::default()
        };
        let loaded = |h: &dereth_plugin_host::PluginHost| -> Vec<String> {
            h.plugins().into_iter().map(|p| p.id).collect()
        };
        let listed = |h: &dereth_plugin_host::PluginHost| -> Vec<(String, bool)> {
            h.found().into_iter().map(|f| (f.id, f.on)).collect()
        };
        let mut host = desktop.host();
        let verbs = step(&mut host, 1.0);
        assert!(
            verbs.iter().any(|v| v == dereth_plugin_host::HOST_VERB),
            "{verbs:?}"
        );
        for t in 2..4 {
            step(&mut host, f64::from(t));
        }
        assert_eq!(loaded(&host), ["t.asked", "t.installed"]);
        assert_eq!(
            listed(&host),
            [
                ("t.mine".to_owned(), false),
                ("t.installed".to_owned(), true),
                ("t.sample".to_owned(), false)
            ]
        );
        // The plugins folder's, enabled: it loads.
        assert!(host.set_ticked("t.mine", true).is_ok());
        step(&mut host, 5.0);
        assert_eq!(loaded(&host), ["t.asked", "t.installed", "t.mine"]);
        // The launcher's, disabled: it unloads.
        assert!(host.set_ticked("t.installed", false).is_ok());
        step(&mut host, 6.0);
        step(&mut host, 7.0);
        assert_eq!(loaded(&host), ["t.asked", "t.mine"]);
        drop(host);
        // The next start keeps both as the player left them.
        let mut again = desktop.host();
        step(&mut again, 1.0);
        step(&mut again, 2.0);
        assert_eq!(loaded(&again), ["t.asked", "t.mine"]);
        assert_eq!(
            listed(&again),
            [
                ("t.mine".to_owned(), true),
                ("t.installed".to_owned(), false),
                ("t.sample".to_owned(), false)
            ]
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
