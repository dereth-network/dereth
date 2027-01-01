//! Everything the web front end asks for, done here, with `dereth_launch` doing the thinking.
//!
//! The page holds only what is on screen. What the launcher knows (the Dereth client beside it, the
//! retail client and the dat sets, the accounts, the world list, the clients it started) lives in
//! one [`Backend`] behind a mutex, and the page reads it whole with [`Backend::snapshot`] and
//! changes it through one call per action. Slow work (the world list, a world's status, copying a
//! dat set) runs on its own thread and lands back in the same state, where the page's next snapshot
//! finds it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dereth_datfetch::Catalogue;
use dereth_launch::check::RunningClient;
use dereth_launch::choices::{self, ClientOption};
use dereth_launch::datset::{scan_dir, DatOrigin, DatSet, SetKind};
use dereth_launch::discord::Activity;
use dereth_launch::eras::{self, EraInfo, FeatureInfo};
use dereth_launch::folders::Folders;
use dereth_launch::install::{ClientKind, Installation};
use dereth_launch::interface::{self, Offer};
use dereth_launch::launch::{plan, LaunchRequest};
use dereth_launch::library::{self, FolderFind};
use dereth_launch::listing::WorldList;
use dereth_launch::plugins::{
    keep_tool, AutoUpdate, PluginError, PluginsView, Refresh, Shelf, TOOL_FILE,
};
use dereth_launch::serverlist::{ListCache, ListSource};
use dereth_launch::state::{Account, Favourite, LauncherState, Loaded, Realm, Recent, WorldPrefs};
use dereth_launch::status::LiveStatus;
use dereth_launch::vault::{target, SecretFile, Vault};
use dereth_launch::world::{
    AccountModel, Emulator, EraState, Game, StatusMethod, Told, World, WorldState,
};
use serde::{Deserialize, Serialize};

const STATUS_INTERVAL: Duration = Duration::from_secs(60);

/// How many servers are asked whether they are up at once.
const PROBES_AT_ONCE: usize = 8;

/// A world to ask whether it is up, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ProbeTarget {
    slug: String,
    host: String,
    port: u16,
    /// Ask with the status ping first.
    ping: bool,
    /// A Yalain world, which the server-tracker login says nothing of. Any other world, of either
    /// game, that does not answer the ping is asked with the login.
    yalain: bool,
    /// The world is of the November 1999 wire, played through a relay.
    wire_1999: bool,
}

/// Ask a server whether it is up with the server-tracker login ([`dereth_launch::probe`]): three
/// tries, 700 ms apiece. Any well-formed packet back from its address is a yes.
pub(crate) fn probe_host(host: &str, port: u16) -> bool {
    knock(
        host,
        port,
        &dereth_launch::probe::request(),
        dereth_launch::probe::is_reply,
    )
}

/// [`probe_host`] for a server of the November 1999 wire, in the form it reads.
pub(crate) fn probe_host_1999(host: &str, port: u16) -> bool {
    knock(
        host,
        port,
        &dereth_launch::probe::request_1999(),
        dereth_launch::probe::is_reply_1999,
    )
}

fn knock(host: &str, port: u16, request: &[u8], is_reply: fn(&[u8]) -> bool) -> bool {
    use std::net::{ToSocketAddrs, UdpSocket};
    let Some(addr) = (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.find(std::net::SocketAddr::is_ipv4))
    else {
        return false;
    };
    // A test never reaches past this computer, whatever address a list names.
    #[cfg(test)]
    if !addr.ip().is_loopback() {
        return false;
    }
    let Ok(sock) = UdpSocket::bind(("0.0.0.0", 0)) else {
        return false;
    };
    let wait = Duration::from_millis(700);
    let _ = sock.set_read_timeout(Some(wait));
    let mut buf = [0u8; 1500];
    for _ in 0..3 {
        if sock.send_to(request, addr).is_err() {
            return false;
        }
        let until = Instant::now() + wait;
        while Instant::now() < until {
            match sock.recv_from(&mut buf) {
                Ok((n, from)) if from.ip() == addr.ip() && is_reply(&buf[..n]) => return true,
                Ok(_) => {}
                // A timeout, or the system reporting that nothing listens there.
                Err(_) => break,
            }
        }
    }
    false
}

/// Ask a world's live status with the status ping ([`dereth_launch::probe::status_hello`]): the
/// hello, then the ask with the token it brings back. Two tries for each step, 600 ms apiece.
/// `None` when the server does not answer it, which a server other than Empyrean never does.
pub(crate) fn ping_status(host: &str, port: u16) -> Option<LiveStatus> {
    use std::net::{ToSocketAddrs, UdpSocket};
    let addr = (host, port)
        .to_socket_addrs()
        .ok()?
        .find(std::net::SocketAddr::is_ipv4)?;
    let sock = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    let wait = Duration::from_millis(600);
    sock.set_read_timeout(Some(wait)).ok()?;
    // Sends `request` and waits for a datagram from the server that `wanted` takes.
    let exchange = |request: &[u8], wanted: &dyn Fn(&[u8]) -> bool| {
        let mut buf = [0u8; 1500];
        for _ in 0..2 {
            sock.send_to(request, addr).ok()?;
            let until = Instant::now() + wait;
            while Instant::now() < until {
                match sock.recv_from(&mut buf) {
                    Ok((n, from)) if from == addr && wanted(&buf[..n]) => {
                        return Some(buf[..n].to_vec());
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        }
        None
    };
    let token = exchange(&dereth_launch::probe::status_hello(), &|d| {
        dereth_launch::probe::status_ask(d).is_some()
    })?;
    let ask = dereth_launch::probe::status_ask(&token)?;
    let reply = exchange(&ask, &|d| dereth_launch::probe::status_reply(d).is_some())?;
    dereth_launch::probe::status_reply(&reply)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// One HTTPS GET, bounded. Plain HTTP is refused, except to this machine itself: the URLs come
/// from configuration and the world list, and quietly downgrading either to plaintext is not a
/// favour; a hub or world run on this machine for testing is reached as it serves.
pub fn http_get(url: &str) -> Result<Vec<u8>, String> {
    http_get_bounded(url, 1 << 20, Duration::from_secs(8))
}

/// One HTTPS GET of at most `limit` bytes within `timeout` (or plain HTTP to this machine).
fn http_get_bounded(url: &str, limit: u64, timeout: Duration) -> Result<Vec<u8>, String> {
    if !url.to_ascii_lowercase().starts_with("https://") && !plain_http_to_loopback(url) {
        return Err(format!("{url}: only https is accepted"));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .build()
        .into();
    let mut resp = crate::github::access()
        .get(&agent, url)
        .call()
        .map_err(|e| format!("{url}: {e}"))?;
    resp.body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|e| format!("{url}: {e}"))
}

/// Whether `url` is plain `http://` to this machine: `127.0.0.1`, `[::1]` or `localhost`, at any
/// port.
fn plain_http_to_loopback(url: &str) -> bool {
    let Some(rest) = url
        .get(..7)
        .filter(|scheme| scheme.eq_ignore_ascii_case("http://"))
        .map(|_| &url[7..])
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return false;
    }
    let host = match authority.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some((host, tail)) if tail.is_empty() || tail.starts_with(':') => host,
            _ => return false,
        },
        None => authority.split(':').next().unwrap_or_default(),
    };
    host == "127.0.0.1" || host == "::1" || host.eq_ignore_ascii_case("localhost")
}

/// How the plugins' downloads are made: one HTTPS GET of at most `limit` bytes, the bytes or why
/// not in words for the page. The launcher's is [`fetch_plugin_file`]; a test's serves its own.
pub type Fetch<'a> = dyn Fn(&str, usize) -> Result<Vec<u8>, String> + Sync + 'a;

/// One HTTPS GET for the plugins: a source's list or a plugin's zip, at most `limit` bytes. Plain
/// HTTP is refused, except to this machine itself: a source served on this computer.
pub fn fetch_plugin_file(url: &str, limit: usize) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let loopback = plain_http_to_loopback(url);
    if !url.to_ascii_lowercase().starts_with("https://") && !loopback {
        return Err(format!("{url} is not an https:// address"));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(!loopback)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();
    let mut resp = crate::github::access()
        .get(&agent, url)
        .header("User-Agent", "Dereth-launcher")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(404) => format!("{url} was not found (404)"),
            ureq::Error::StatusCode(code) => format!("{url} answered with an error ({code})"),
            ureq::Error::Io(_)
            | ureq::Error::Timeout(_)
            | ureq::Error::HostNotFound
            | ureq::Error::ConnectionFailed
            | ureq::Error::Tls(_) => {
                format!("{url} could not be reached; check your internet connection")
            }
            other => format!("{url}: {other}"),
        })?;
    let mut bytes = Vec::new();
    resp.body_mut()
        .with_config()
        .limit(limit as u64 + 1)
        .reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| format!("{url}: the download stopped part way"))?;
    if bytes.len() > limit {
        return Err(format!("{url} is larger than its source says"));
    }
    Ok(bytes)
}

/// Open an `http`/`https` URL in the browser. Operator- and list-supplied links are not
/// trusted to be anything else.
pub fn open_url(url: &str) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err(format!("not opening {url}: only web links are opened"));
    }
    #[cfg(windows)]
    let mut cmd = {
        let mut c = crate::spawn::command("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = crate::spawn::command("open");
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut cmd = crate::spawn::command("xdg-open");
    cmd.arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// A client the launcher started.
#[derive(Debug)]
struct Running {
    child: Child,
    world_slug: String,
    account: String,
    kind: ClientKind,
    multi_instance: bool,
    dat_set_id: Option<String>,
    /// What Discord shows while it runs: its world, client and era, from when it started.
    activity: Activity,
    /// The file the client's own words go in, when the launcher keeps them (Auberean's), so a
    /// client that stops as it starts can say why ([`QUICK_EXIT`]).
    log: Option<PathBuf>,
    started: Instant,
    /// The relay the client plays through, which goes when it does.
    relay: Option<Child>,
}

/// A client that stops with an error within this long of its start stopped as it started: the
/// page says so, with the last thing it said.
const QUICK_EXIT: Duration = Duration::from_secs(10);

/// A long job, as the page shows it.
#[derive(Debug, Clone, Serialize)]
pub struct JobView {
    pub what: String,
    pub done: u64,
    pub total: u64,
    /// The page offers to cancel it ([`Backend::cancel_job`]).
    pub cancellable: bool,
}

/// A line for the status bar.
#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub text: String,
    pub error: bool,
}

/// Where the world list stands.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ListState {
    Loading,
    Loaded,
    Unavailable,
}

/// What the launcher says when asked for New Dereth while it does not offer it.
pub const NEW_DERETH_HIDDEN: &str = "New Dereth is not offered in this launcher.";

/// Everything the page draws from.
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub worlds: Vec<World>,
    pub list_state: ListState,
    pub list_error: Option<String>,
    /// When the world list was fetched, in seconds since the epoch; `None` before it ever was.
    pub list_fetched_at: Option<u64>,
    /// The eras a world can play, for the era drop-downs.
    pub eras: Vec<EraInfo>,
    /// The Classic pairs, by which the Library names a pair.
    pub classic_pairs: Vec<eras::PairInfo>,
    /// Every system an era has or lacks, for the check boxes.
    pub features: Vec<FeatureInfo>,
    pub state: LauncherState,
    /// The Dereth client the launcher found beside itself (or, in a build from the repository, the
    /// one that build made).
    pub dereth: Option<Installation>,
    pub running: Vec<RunningClient>,
    pub job: Option<JobView>,
    pub message: Option<Message>,
    pub vault_name: &'static str,
    pub platform: &'static str,
    pub library_dir: String,
    /// The interface the Dereth client starts in. `None` when the client keeps no preferences
    /// here (the system names no home), when there is nothing to ask.
    pub interface: Option<InterfaceView>,
    /// The Plugins page: the sources, what they list and what is installed for the Dereth client.
    pub plugins: PluginsView,
    /// The Library's art packs: the sources, what they list, and what is installed in its order.
    pub art: dereth_launch::art::ArtView,
    /// The art pack being fetched, when one is.
    pub art_progress: Option<ArtProgress>,
    /// The AC2 look the launcher builds from the player's own Asheron's Call 2 files.
    pub ac2_look: crate::ac2_look::View,
    /// The New Dereth data set the launcher builds from the player's own Asheron's Call 2 files.
    pub newdereth: crate::newdereth::View,
    /// Whether the launcher offers New Dereth ([`dereth_launch::eras::offers_new_dereth`]): the
    /// page draws the Library's New Dereth data set and offers its era and its world only when it
    /// does.
    pub new_dereth: bool,
    /// The data sets the Library can download, and the last download's status.
    pub downloads: DownloadsView,
    /// The Retail page's client fixes, while there is a retail client to start with them.
    pub retail_fixes: Option<crate::retail_host::FixesView>,
}

/// The data sets the Library downloads, the list built in, read once.
pub(crate) fn catalogue() -> &'static Catalogue {
    static LIST: std::sync::OnceLock<Catalogue> = std::sync::OnceLock::new();
    LIST.get_or_init(Catalogue::built_in)
}

/// A set on offer.
#[derive(Debug, Clone, Serialize)]
pub struct OfferView {
    #[serde(flatten)]
    pub offer: dereth_launch::downloads::Offer,
    /// It was downloaded and is in the Library: there is nothing to download.
    pub held: bool,
}

/// The Library's downloads: the sets on offer, and how the last one went, until the player clears
/// it.
#[derive(Debug, Clone, Serialize)]
pub struct DownloadsView {
    pub offers: Vec<OfferView>,
    /// The retail client's install on offer, which the Library's Retail row downloads.
    pub retail: Option<dereth_launch::downloads::InstallOffer>,
    pub status: Option<crate::downloads::Status>,
    /// Where a player reads how to get the files by hand.
    pub guide: String,
}

/// An art pack being fetched, as the page shows it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ArtProgress {
    pub id: String,
    pub name: String,
    pub version: String,
    pub done: u64,
    pub total: u64,
    /// Whether it replaces a version installed.
    pub update: bool,
}

/// What asking GitHub's API came to: nothing changed since the answer whose tag was sent, or a
/// fresh answer and its tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    NotModified,
    Fresh { body: Vec<u8>, etag: Option<String> },
}

/// How a GitHub repository's releases are asked for: the API's address and the tag of the answer
/// kept, if any (sent as `If-None-Match`). The launcher's is [`crate::art::ask_github`].
pub type FetchGithub<'a> = dyn Fn(&str, Option<&str>) -> Result<Asked, String> + Sync + 'a;

/// How an art pack is fetched: streamed into its download's file, telling the progress, answering
/// the file's length and SHA-256. The launcher's is [`crate::art::fetch_pack`]; a test's writes
/// its own.
pub type FetchPack<'a> = dyn Fn(&dereth_launch::art::Download, &dyn Fn(u64, u64)) -> Result<(u64, String), String>
    + Sync
    + 'a;

/// A plugin the Plugins page made: the repository's folder, the plugin's own folder in it, and
/// what was made, in the words the author's tool says it in.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MadePlugin {
    pub folder: PathBuf,
    pub plugin: String,
    pub said: String,
}

/// What the template is filled in from for a plugin the Plugins page makes: its name, the GitHub
/// repository when one is given, and the Dereth release `dereth`, as the author's tool of that
/// release fills it from its own.
fn new_plugin<'a>(
    name: &'a str,
    github: Option<&'a str>,
    dereth: &'a str,
) -> dereth_plugin_template::Options<'a> {
    dereth_plugin_template::Options {
        id: None,
        name: Some(name),
        github: github.map(str::trim).filter(|g| !g.is_empty()),
        dereth,
    }
}

/// The Dereth release in the tree this launcher was built from: the newest it can name with no
/// author's tool here to ask. The launcher has its own version, so its own says nothing of Dereth's.
fn dereth_at_build() -> &'static str {
    include_str!("../../tools/plugin/Cargo.toml")
        .lines()
        .find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"'))
        .unwrap_or_default()
}

/// The version in what the author's tool says of itself: its first line, `dereth-plugin 0.4.9`.
fn tool_says(text: &str) -> Option<&str> {
    let version = text.lines().next()?.strip_prefix("dereth-plugin ")?.trim();
    (!version.is_empty()).then_some(version)
}

/// The Dereth release whose author's tool a new plugin's workflows install: that of the tool that
/// came with the client, which is what the player has; else the one this launcher was built with.
fn dereth_release(tool: Option<&Path>) -> String {
    tool.and_then(|t| crate::components::command(t).arg("--version").output().ok())
        .filter(|o| o.status.success())
        .and_then(|o| tool_says(&String::from_utf8_lossy(&o.stdout)).map(str::to_owned))
        .unwrap_or_else(|| dereth_at_build().to_owned())
}

/// Make a plugin called `name` in the folder `dir`, as the author's tool's `dereth-plugin new`
/// does, for the Dereth release `dereth`, with links and workflows for the GitHub repository
/// `github` (`<username>/<repo>`) when there is one: a new plugin repository in a missing or empty
/// folder, or the plugin's own folder added to a folder that is a plugin repository already.
///
/// # Errors
/// Why not, in words for the page.
pub fn create_plugin(
    dir: &Path,
    name: &str,
    github: Option<&str>,
    dereth: &str,
) -> Result<MadePlugin, String> {
    let made = dereth_plugin_template::new(dir, &new_plugin(name, github, dereth))
        .map_err(new_plugin_error)?;
    Ok(MadePlugin {
        folder: dir.to_owned(),
        said: made.said(dir),
        plugin: made.plugin,
    })
}

/// Whether [`create_plugin`] can make a plugin of `name` and `github`, before the player is asked
/// for a folder.
///
/// # Errors
/// Why not, in words for the page.
pub fn check_new_plugin(name: &str, github: Option<&str>) -> Result<(), String> {
    dereth_plugin_template::values(Path::new(""), &new_plugin(name, github, dereth_at_build()))
        .map(drop)
        .map_err(new_plugin_error)
}

/// Why a plugin could not be made, in the page's words.
fn new_plugin_error(e: dereth_plugin_template::Error) -> String {
    use dereth_plugin_template::Error;
    match e {
        Error::Name(n) if n.is_empty() => "Give the plugin a name.".to_owned(),
        Error::Name(_) => "A plugin's name can't have quotes or backslashes.".to_owned(),
        Error::NoLetter(_) => "Start the name with a letter.".to_owned(),
        Error::Github(_) | Error::NotAnId { .. } | Error::Reserved(_) => {
            "Give the GitHub repository as username/repo.".to_owned()
        }
        Error::NotEmpty(_) => "Choose an empty folder or a plugin repository.".to_owned(),
        Error::InAPlugin(_) => "That is a plugin's own folder. Choose its repository.".to_owned(),
        Error::FolderTaken(dir) => format!(
            "The repository has a {} folder already. Give the plugin another name.",
            dir.file_name().unwrap_or_default().to_string_lossy()
        ),
        Error::IdTaken { id, .. } => format!("A plugin in the repository is {id} already."),
        Error::NoId(path) => format!("{} does not say its plugin's id.", path.display()),
        Error::Io(path, e) => format!("Could not write {}: {e}", path.display()),
    }
}

/// The interface the Dereth client starts every world in until the player changes it there in
/// game, and the question the launcher asks for it.
#[derive(Debug, Clone, Serialize)]
pub struct InterfaceView {
    /// The default; `None` while the player has chosen none, and the page asks.
    pub chosen: Option<&'static str>,
    /// The interfaces offered, in order: the first is chosen when the question opens.
    pub offers: Vec<Offer>,
}

/// A world page's options.
#[derive(Debug, Clone, Serialize)]
pub struct WorldView {
    pub world: World,
    pub clients: Vec<ClientView>,
    pub default_client: Option<ClientKind>,
    /// The Modern sets the Dereth client may be given here.
    pub dat_sets: Vec<DatSet>,
    /// The pairs the Dereth client may be given here: the Classic sets whose iterations suit the
    /// world, the 1999 pair on a world drawn from it and any other year's elsewhere.
    pub classic_sets: Vec<DatSet>,
    /// Which kind of set the world is drawn from. A Modern set is always needed besides; a
    /// Classic one is optional when this is Modern.
    pub requires: SetKind,
    /// The world is drawn from the 1999 pair ([`choices::plays_1999_pair`]).
    pub launch_pair: bool,
    /// Whether the retail client can play the world ([`choices::retail_can_play`]): with one that
    /// can't, the page doesn't show it.
    pub retail_can_play: bool,
    /// An Asheron's Call world's page offers a set of the world's own.
    pub offers_private_copy: bool,
    /// Playing the world with the retail client first makes it a copy of that client's install
    /// ([`Backend::copies_retail_at_play`]), which the page says.
    pub copies_retail: bool,
    pub accounts: Vec<Account>,
    pub prefs: WorldPrefs,
    pub live: Option<LiveStatus>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientView {
    #[serde(flatten)]
    pub option: ClientOption,
    /// Whether this machine can start it at all. A retail client needs Windows.
    pub runnable: bool,
}

/// What the player chose on a world page, or on Home.
#[derive(Debug, Clone, Deserialize)]
pub struct Choice {
    pub world_slug: String,
    pub account: String,
    /// `None` means "take it from the vault".
    pub password: Option<String>,
    #[serde(default)]
    pub remember: bool,
    pub client: ClientKind,
    /// The Dereth client's data files. A retail client plays with the ones beside it.
    pub dat_set_id: Option<String>,
    /// The Dereth client's Classic set, if one is chosen.
    #[serde(default)]
    pub classic_set_id: Option<String>,
}

/// The Add server form, as the player filled it in.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewServer {
    #[serde(default)]
    pub name: String,
    pub host: String,
    pub port: String,
    /// `PvE` or `PvP` for an Asheron's Call world, `Standard`, `KvK` or `FFA` for an Asheron's Call
    /// 2 world; `None` when not said.
    #[serde(default)]
    pub ruleset: Option<String>,
    /// Unknown when not said.
    #[serde(default)]
    pub emulator: Emulator,
    /// The game it runs; Dereth's when not said.
    #[serde(default)]
    pub game: dereth_launch::world::Game,
    /// The era an Asheron's Call world plays (`eor`, `infiltration` or `launch`); the end of
    /// retail when not said, until the world says otherwise.
    #[serde(default)]
    pub era: Option<String>,
}

/// What pressing PLAY came to.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LaunchOutcome {
    /// The client was started for this world and account; the page says so in those words.
    Launched {
        world: String,
        account: String,
    },
    NeedPassword {
        message: String,
    },
    /// The data files the choice names are no longer in the Library: the world's page opens for
    /// the player to choose others.
    ChooseSet {
        message: String,
    },
    Error {
        message: String,
    },
}

/// What the page says when the state file in `dir` did not read whole (`loaded`), the parts that
/// did not named in words; and why each did not, in the launcher's log, with the file's path.
fn load_notice(dir: &Path, loaded: &Loaded) -> Option<Message> {
    let path = dir.join(dereth_launch::state::STATE_FILE);
    let text = match loaded {
        Loaded::Fresh | Loaded::Read => return None,
        Loaded::SetAside(bad) => {
            eprintln!(
                "dereth-launcher: {} is not a launcher state; set aside as {}",
                path.display(),
                bad.display()
            );
            "Your saved settings couldn't be read and were reset.".to_owned()
        }
        Loaded::Partly { bad, reset } => {
            for r in reset {
                eprintln!(
                    "dereth-launcher: {}: its {} could not be read and was reset ({}); the file as \
                     it was is {}",
                    path.display(),
                    r.part,
                    r.error,
                    bad.display()
                );
            }
            let names: Vec<&str> = reset
                .iter()
                .map(|r| dereth_launch::state::part_name(r.part))
                .collect();
            format!(
                "Some saved settings couldn't be read and were reset: {}.",
                names.join(", ")
            )
        }
    };
    Some(Message { text, error: true })
}

/// What PLAY comes to when no password is typed and none is kept for `account`.
pub fn need_password(account: &str) -> LaunchOutcome {
    LaunchOutcome::NeedPassword {
        message: format!("Enter the password for {account}."),
    }
}

/// What the page says of a client of `kind` that stopped as it started: the last thing it said
/// in its `log` ([`last_said`]), or where that is.
fn stopped_at_once(kind: ClientKind, log: &Path) -> String {
    let name = match kind {
        ClientKind::Auberean => "Auberean",
        ClientKind::Dereth => "The Dereth client",
        ClientKind::Retail => "The retail client",
    };
    match std::fs::read(log)
        .ok()
        .and_then(|b| last_said(&String::from_utf8_lossy(&b)))
    {
        Some(said) => format!("{name} stopped at once: {said}"),
        None => format!("{name} stopped at once. Its log is {}.", log.display()),
    }
}

/// The last thing a program said in `log`: its last error line (`auberean: ...`, how it says why
/// it stopped), else its last line that is not a hint about backtraces, its colors taken out.
#[must_use]
pub fn last_said(log: &str) -> Option<String> {
    let lines: Vec<String> = log
        .lines()
        .map(|l| plain(l).trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect();
    lines
        .iter()
        .rev()
        .find_map(|l| l.strip_prefix("auberean: ").map(str::to_owned))
        .or_else(|| {
            lines
                .iter()
                .rev()
                .find(|l| !l.starts_with("note: run with `RUST_BACKTRACE"))
                .cloned()
        })
}

/// `line` without the terminal's color codes (`ESC [ ... m`).
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// `bytes` in gigabytes, to a tenth, as the page writes them: "1.7 GB".
fn gigabytes(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)] // a tenth of a gigabyte is all that is shown
    let gb = bytes as f64 / 1_073_741_824.0;
    format!("{gb:.1} GB")
}

fn can_run(kind: ClientKind) -> bool {
    kind != ClientKind::Retail || RETAIL_HERE
}

/// Whether this system can run the retail client at all. It is a Windows program; elsewhere the
/// launcher offers the Dereth client alone and never takes a folder's `acclient.exe`.
const RETAIL_HERE: bool = cfg!(windows);

/// The file in the data folder where earlier launchers kept the passwords they made for Asheron's
/// Call 2 accounts when the system had no secret store to keep them in (a Linux desktop with no
/// keyring): the player's alone, read and never added to.
pub const SECRETS_FILE: &str = "auberean/secrets.json";

/// The launcher's state and everything it is doing.
pub struct Backend {
    folders: Folders,
    state: LauncherState,
    dereth: Option<Installation>,
    /// The world list, read from its sources in order, its day's copy, and the hub's word on its
    /// worlds, read again about once a minute.
    list: WorldList,
    list_state: ListState,
    list_error: Option<String>,
    live: HashMap<String, LiveStatus>,
    polled: HashMap<String, Instant>,
    /// Whether each server answered the server-tracker login, for worlds with no status document.
    probed: HashMap<String, bool>,
    probing: HashSet<String>,
    /// The worlds this launcher hosts, by their slugs in the list, as their folders say: how each
    /// is, and its era and rules ([`crate::host_publication::hosted_worlds`]), read again each
    /// tick.
    hosted: BTreeMap<String, crate::host_publication::Hosted>,
    /// Whether the page shows the worlds (its home, the list or a world's page): only then are
    /// the worlds that answered asked again how they are.
    worlds_shown: bool,
    running: Vec<Running>,
    job: Option<JobView>,
    message: Option<Message>,
    vault: Box<dyn Vault + Send>,
    vault_name: &'static str,
    /// Where an earlier launcher kept an Asheron's Call 2 account's password it made, when the
    /// vault could not keep it ([`SECRETS_FILE`]).
    secrets: SecretFile,
    /// The preferences file the Dereth client reads when the launcher starts it, which names the
    /// interface it starts in ([`interface::preferences_file`]).
    client_preferences: Option<PathBuf>,
    /// The settings folder the Dereth client keeps its plugins in, which the retail host shares
    /// ([`interface::settings_folder`]).
    client_settings: Option<PathBuf>,
    /// The retail host library this launcher carries ([`crate::retail_host::host_library`]).
    retail_host: Option<PathBuf>,
    /// In a development build, why that library is not its checkout's own build
    /// ([`crate::retail_host::stale`]): said on the page at each hosted start.
    retail_host_stale: Option<String>,
    plugins: Shelf,
    art: dereth_launch::art::Shelf,
    art_progress: Option<ArtProgress>,
    /// The art tool's tables' versions, asked once it is known to be there.
    ac2_look_versions: Option<dereth_launch::ac2_look::Versions>,
    /// The AC2 look being built, when it is.
    ac2_look_progress: Option<crate::ac2_look::Progress>,
    /// The New Dereth data set being built, when it is.
    newdereth_progress: Option<crate::newdereth::Progress>,
    /// Why the last build of the New Dereth data set failed, until the next one.
    newdereth_failed: Option<String>,
    /// Lyceum's folder for worlds, where the New Dereth world is fetched to.
    worlds_home: Option<PathBuf>,
    /// Whether the launcher offers New Dereth ([`Backend::with_new_dereth`]).
    new_dereth: bool,
    /// The last data set download's status, and the flag that stops one going.
    download: Option<crate::downloads::Status>,
    download_cancel: Arc<AtomicBool>,
    /// The flag that stops a job the page may cancel.
    job_cancel: Arc<AtomicBool>,
    /// The plugin author's tool this launcher ships with, which it keeps a copy of in the folders
    /// Make Your Own wrote in; `None` when there is none to copy.
    tool: Option<PathBuf>,
    /// The place package of each world's era made ready before it was started, by its slug
    /// ([`dereth_launch::places`]).
    place_packages: HashMap<String, PathBuf>,
}

impl std::fmt::Debug for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Backend")
            .field("folders", &self.folders)
            .field("worlds", &self.list.worlds().len())
            .finish()
    }
}

pub type Shared = Arc<Mutex<Backend>>;

pub fn lock(b: &Shared) -> MutexGuard<'_, Backend> {
    // A panic on another thread must not take the launcher down with it.
    b.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Backend {
    /// Load the state from the settings folder and the last copy of the world list from the data
    /// folder, read the Dereth client at `dereth_exe`, and start. `list_sources` are where the list is
    /// read from, in the order they are tried ([`dereth_launch::serverlist::sources`]), and
    /// `client_preferences` the preferences file the Dereth client reads.
    ///
    /// A first run whose Dereth client has a full end-of-retail set beside it (a developer's
    /// checkout, say) takes that set as the shared one, so there is something to play with at once.
    pub fn new(
        folders: Folders,
        list_sources: Vec<ListSource>,
        dereth_exe: Option<PathBuf>,
        vault: Box<dyn Vault + Send>,
        vault_name: &'static str,
        client_preferences: Option<PathBuf>,
    ) -> Self {
        let (mut state, loaded, renamed) = LauncherState::load_moving(&folders.config);
        let notice = load_notice(&folders.config, &loaded);
        if matches!(loaded, Loaded::Partly { .. }) {
            // What did read is kept from now on, so the next start reads it whole.
            let _ = state.save(&folders.config);
        }
        // The one install folder an older launcher kept for Auberean's realm joins its library.
        if state.adopt_auberean_install() {
            let _ = state.save(&folders.config);
        }
        // The interface an earlier launcher wrote into the client's preferences is the default.
        if interface::adopt(
            &mut state,
            client_preferences.as_deref().and_then(interface::saved),
        ) {
            let _ = state.save(&folders.config);
        }
        // A copy of the retail client a launcher stopped part way through is never played: it goes.
        // So does that of a world the player removed.
        // Which those are is read again of each, for another launcher may have finished one since.
        // Nothing goes when what is recorded didn't read.
        let recorded = folders.config.join(dereth_launch::state::STATE_FILE);
        let read = match loaded {
            Loaded::Read => true,
            Loaded::Fresh => !recorded.exists(),
            Loaded::Partly { .. } | Loaded::SetAside(_) => false,
        };
        let games = [Game::Dereth, Game::Auberean];
        for game in games.into_iter().filter(|_| read) {
            let kept = || {
                let of = |s: &LauncherState| s.retail_copies_of(game).values().cloned().collect();
                let mut kept: Vec<PathBuf> = of(&state);
                let now = LauncherState::load_moving(&folders.config);
                kept.extend::<Vec<PathBuf>>(of(&now.0));
                kept
            };
            for gone in dereth_launch::copy::sweep_unfinished_copies(
                &state
                    .library_dir(&folders.data)
                    .join(dereth_launch::copy::retail_copies(game)),
                &kept,
            ) {
                eprintln!(
                    "dereth-launcher: removed {}, a copy of the retail client no world plays from",
                    gone.display()
                );
            }
        }
        // Files change outside the launcher (a patch, a copy, a deleted folder); each set's four
        // headers are re-read once at start, which costs a few small reads. Both realms' sets.
        for set in state
            .dat_sets
            .iter_mut()
            .chain(state.auberean.dat_sets.iter_mut())
        {
            set.refresh(now());
        }
        let dereth = dereth_exe.as_deref().and_then(|exe| {
            let recorded = crate::components::recorded_version(
                &folders.data,
                dereth_launch::components::Product::Dereth,
                exe,
            );
            library::dereth_client(exe, recorded.as_deref())
        });
        if state.dat_sets.is_empty() {
            if let Some(d) = &dereth {
                let find = library::read_folder(&d.path, &state);
                if find
                    .dats
                    .as_ref()
                    .is_some_and(|s| s.iterations().is_end_of_retail())
                {
                    library::add_find(
                        &mut state,
                        FolderFind {
                            retail: None,
                            ..find
                        },
                    );
                    let _ = state.save(&folders.config);
                }
            }
        }
        let mut list = WorldList::new(list_sources, ListCache::load(&folders.data));
        // The launcher asks each world how it is itself, with the status ping.
        list.set_asks_worlds(true);
        let plugins = Shelf::open(folders.plugins());
        let art = dereth_launch::art::Shelf::open(folders.art());
        let mut secrets = SecretFile::new(folders.data.join(SECRETS_FILE));
        let mut vault = vault;
        // A world added for Auberean that was given a name of its own takes its saved passwords
        // and its hosted world's link with it.
        for r in &renamed {
            for a in state.accounts_for(&r.to) {
                let (from, to) = (target(&r.from, &a.username), target(&r.to, &a.username));
                for v in [vault.as_mut(), &mut secrets as &mut dyn Vault] {
                    if let Ok(Some(kept)) = v.get(&from) {
                        if v.set(&to, &a.username, &kept).is_ok() {
                            let _ = v.delete(&from);
                        }
                    }
                }
            }
            if let Err(e) = crate::host_publication::rename_player(&folders.data, &r.from, &r.to) {
                eprintln!("dereth-launcher: {e}");
            }
        }
        // A world this launcher hosts plays the era its settings give, also while it is stopped;
        // one added before the launcher kept it takes it now.
        if crate::host_publication::sync_hosted_eras(&folders.data, &mut state) {
            let _ = state.save(&folders.config);
        }
        Self {
            plugins,
            art,
            art_progress: None,
            ac2_look_versions: None,
            ac2_look_progress: None,
            newdereth_progress: None,
            newdereth_failed: None,
            worlds_home: None,
            new_dereth: true,
            download: None,
            download_cancel: Arc::new(AtomicBool::new(false)),
            job_cancel: Arc::new(AtomicBool::new(false)),
            place_packages: HashMap::new(),
            hosted: crate::host_publication::hosted_worlds(&folders.data),
            folders,
            state,
            dereth,
            list,
            list_state: ListState::Loading,
            list_error: None,
            live: HashMap::new(),
            polled: HashMap::new(),
            probed: HashMap::new(),
            probing: HashSet::new(),
            worlds_shown: true,
            running: Vec::new(),
            job: None,
            message: notice,
            secrets,
            vault,
            vault_name,
            client_preferences,
            client_settings: None,
            retail_host: None,
            retail_host_stale: None,
            tool: None,
        }
    }

    /// The retail host library this launcher carries, at `library`: Asheron's Call's retail client
    /// starts with it in ([`crate::retail_host`]). In a development build, `stale` says why it is
    /// not the checkout's own build, which the page says at each hosted start.
    #[must_use]
    pub fn with_retail_host(mut self, library: Option<PathBuf>, stale: Option<String>) -> Self {
        self.retail_host = library;
        self.retail_host_stale = stale;
        self
    }

    /// The settings folder the Dereth client keeps its plugins in, at `folder`: the retail host
    /// shares it ([`crate::retail_host`]).
    #[must_use]
    pub fn with_client_settings(mut self, folder: Option<PathBuf>) -> Self {
        self.client_settings = folder;
        self
    }

    /// The plugin author's tool the launcher ships with, at `tool`, which it keeps a copy of in
    /// the folders Make Your Own writes in.
    #[must_use]
    pub fn with_tool(mut self, tool: Option<PathBuf>) -> Self {
        self.tool = tool;
        self
    }

    /// Offer New Dereth or not ([`dereth_launch::eras::offers_new_dereth`]), as the launcher was
    /// started; offered until this says otherwise.
    #[must_use]
    pub fn with_new_dereth(mut self, offered: bool) -> Self {
        self.new_dereth = offered;
        self
    }

    /// Whether the launcher offers New Dereth.
    pub fn offers_new_dereth(&self) -> bool {
        self.new_dereth
    }

    /// A first run (no state file yet) opens in `realm`, the one the launcher's package names;
    /// after that, the realm the player last showed.
    #[must_use]
    pub fn with_first_realm(mut self, defaults: dereth_launch::defaults::Defaults) -> Self {
        let first_run = !self
            .folders
            .config
            .join(dereth_launch::state::STATE_FILE)
            .is_file();
        self.state.settings.realm = defaults.opening_realm(first_run, self.state.settings.realm);
        self
    }

    /// Play with the Dereth client at `exe`, of the release `version`, from now on: one downloaded
    /// after the launcher started, for a launcher whose package carries another game's client. Its
    /// tool beside it comes too.
    pub fn use_dereth_client(&mut self, exe: &Path, version: Option<&str>) {
        self.dereth = library::dereth_client(exe, version);
        // The tool it replaces may be gone with the version it was beside.
        let tool = exe.with_file_name(dereth_launch::plugins::TOOL_FILE);
        if tool.is_file() {
            self.tool = Some(tool);
        }
    }

    fn save(&mut self) {
        if let Err(e) = self.state.save(&self.folders.config) {
            self.say(format!("Could not save the launcher's state: {e}"), true);
        }
    }

    fn say(&mut self, text: impl Into<String>, error: bool) {
        self.message = Some(Message {
            text: text.into(),
            error,
        });
    }

    /// Show an error in the notice, as any other part of the app can.
    pub fn notify_error(&mut self, text: impl Into<String>) {
        self.say(text, true);
    }

    pub fn dismiss_message(&mut self) {
        self.message = None;
    }

    fn library_dir(&self) -> PathBuf {
        self.state.library_dir(&self.folders.data)
    }

    /// The launcher's library folder, where the New Dereth data set and its recipe are kept.
    pub fn library_folder(&self) -> PathBuf {
        self.library_dir()
    }

    /// The folders of the Library's Asheron's Call data sets, Classic and Modern.
    #[must_use]
    pub fn dereth_set_folders(&self) -> Vec<PathBuf> {
        self.state
            .sets(Game::Dereth)
            .iter()
            .map(|s| s.path.clone())
            .collect()
    }

    /// Forget Play Again's entries for worlds the list read last no longer names. Only after a list
    /// was read whole: a failed fetch, or one that came back empty, forgets nothing.
    fn forget_unlisted(&mut self) {
        if self.list.worlds().is_empty() {
            return;
        }
        let listed: HashSet<&str> = self.list.worlds().iter().map(|w| w.slug.as_str()).collect();
        if self.state.forget_unlisted(&listed) {
            self.save();
        }
    }

    /// Every world: the list's, then the servers the player added, each with what it said of
    /// itself, else the hub's word, else whether it answered the server-tracker login.
    fn all_worlds(&self) -> impl Iterator<Item = World> + '_ {
        self.list
            .shown(&self.state, now(), |slug| {
                (self.live.get(slug), self.probed.get(slug).copied())
            })
            .map(|w| self.as_hosted(w))
    }

    /// `w`, when it is a world this launcher hosts, as the launcher knows it: up or down as its
    /// supervisor says, whatever any ping answered; its players, when the world itself gave no
    /// count; its rules, from its settings; and its era and month, and that it updates a client's
    /// files, from its settings and its folder while the world says none itself.
    fn as_hosted(&self, mut w: World) -> World {
        let Some(h) = self.hosted.get(&w.slug) else {
            return w;
        };
        w.state = match h.phase.as_str() {
            "running" if w.state == WorldState::High => WorldState::High,
            "running" => WorldState::Online,
            "starting" => WorldState::Starting,
            _ => WorldState::Offline,
        };
        if w.state == WorldState::Offline {
            w.players = None;
        } else if w.players.is_none() {
            w.players = h.players;
        }
        if w.dats.patches_over_wire.is_none() && h.patches {
            w.dats.patches_over_wire = Some(true);
        }
        if h.ruleset.is_some() {
            w.ruleset.clone_from(&h.ruleset);
            w.rules = w.rules_of().map(str::to_owned);
        }
        if w.era_source != Some(Told::World) {
            if let Some(era) = &h.era {
                w.era = Some(era.clone());
                w.era_source = Some(Told::Host);
                w.era_state = EraState::Known;
                w.month.clone_from(&h.month);
            }
        }
        w.host_phase = Some(h.phase.clone());
        w
    }

    /// Read again how each world this launcher hosts is, from its folder.
    pub fn refresh_hosted(&mut self) {
        self.hosted = crate::host_publication::hosted_worlds(&self.folders.data);
    }

    /// Put the hub this launcher reads in `command`'s environment, for the client it starts to
    /// report its world's count of players to, when it is not the network's own.
    pub fn report_players_to_hub(&self, command: &mut Command) {
        if let Some(hub) = self.player_count_hub() {
            command.env(dereth_launch::serverlist::PLAYER_COUNT_HUB_ENV, hub);
        }
    }

    /// The hub this launcher reads, when it is not the network's own: where the clients and relays
    /// it starts report their world's count of players.
    pub fn player_count_hub(&self) -> Option<String> {
        dereth_launch::serverlist::other_hub(self.list.sources())
    }

    /// The slugs of the worlds the Dereth Network's hub lists, as the list in use has them; none
    /// while the list is another's.
    pub fn hub_slugs(&self) -> HashSet<String> {
        self.list
            .worlds()
            .iter()
            .filter_map(|w| w.hub_slug.clone())
            .collect()
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            worlds: self.all_worlds().collect(),
            list_state: self.list_state.clone(),
            list_error: self.list_error.clone(),
            list_fetched_at: self.list.copy().map(|c| c.fetched_at),
            eras: eras::eras(self.new_dereth),
            classic_pairs: eras::classic_pairs(),
            features: eras::features(),
            state: self.state.clone(),
            dereth: self.dereth.clone(),
            running: self.running_clients(),
            job: self.job.clone(),
            message: self.message.clone(),
            vault_name: self.vault_name,
            platform: std::env::consts::OS,
            library_dir: self.library_dir().display().to_string(),
            interface: self.interface_view(),
            plugins: self.plugins.view(),
            art: self.art.view(),
            art_progress: self.art_progress.clone(),
            ac2_look: self.ac2_look_view(),
            newdereth: self.newdereth_view(),
            new_dereth: self.new_dereth,
            downloads: DownloadsView {
                offers: self.offers(catalogue()),
                retail: dereth_launch::downloads::retail_offer(catalogue()),
                status: self.download.clone(),
                guide: catalogue().guide.clone(),
            },
            retail_fixes: self.retail_fixes(),
        }
    }

    // ----- the retail client's host --------------------------------------------------------------

    /// The host's settings folder, the one the Dereth client keeps its plugins in.
    fn retail_settings(&self) -> Option<PathBuf> {
        self.client_settings.clone()
    }

    /// The Retail page's fixes, while Asheron's Call's retail client is chosen and there is a
    /// settings folder to keep them in.
    fn retail_fixes(&self) -> Option<crate::retail_host::FixesView> {
        let retail = self.state.retail.as_ref().filter(|_| RETAIL_HERE)?;
        let hosted = retail.client_id == dereth_launch::install::DOWNLOADED_RETAIL;
        Some(crate::retail_host::fixes(&self.retail_settings()?, hosted))
    }

    /// Switch the client fix `name` on or off, in the host's settings folder.
    ///
    /// # Errors
    /// There is no settings folder, no fix is called that, or its file can't be written.
    pub fn set_retail_fix(&mut self, name: &str, on: bool) -> Result<(), String> {
        let folder = self
            .retail_settings()
            .ok_or("There is no settings folder to keep the fixes in.")?;
        dereth_retail_start::fixes::switch_in(&folder, name, on)
    }

    /// Start the retail client `command` will run (its arguments `argv`) for `world`, with the
    /// host in it when it is acclient 00.00.11.6096 and the host library is here; else plain. The
    /// page says why when it starts plain.
    fn start_retail(
        &mut self,
        command: &mut Command,
        exe: &Path,
        argv: &[String],
        world: &World,
        nav_hints: Option<PathBuf>,
    ) -> std::io::Result<Child> {
        let library = match crate::retail_host::how(exe, self.retail_host.as_deref()) {
            crate::retail_host::How::Hosted(library) => library,
            crate::retail_host::How::Plain(why) => {
                self.say(why, false);
                return command.spawn();
            }
        };
        eprintln!(
            "dereth-launcher: retail starts with {}",
            crate::retail_host::describe(&library)
        );
        // A development build's library that isn't its checkout's: said, unless the start then
        // says something weightier.
        if let Some(why) = self.retail_host_stale.clone() {
            self.say(why, false);
        }
        let settings = crate::retail_host::settings(
            self.retail_settings(),
            self.offered_plugins(),
            nav_hints,
            dereth_launch::launch::world_status(world).map(str::to_owned),
            argv,
        );
        self.start_hosted(command, &library, &settings)
    }

    #[cfg(windows)]
    fn start_hosted(
        &mut self,
        command: &mut Command,
        library: &Path,
        settings: &dereth_retail_start::settings::HostSettings,
    ) -> std::io::Result<Child> {
        use std::os::windows::process::CommandExt;
        match dereth_retail_start::start(command, library, settings) {
            Ok(started) => {
                if started.answer != 0 {
                    self.say(crate::retail_host::STAYED_OFF, false);
                }
                Ok(started.child)
            }
            Err(why) => {
                eprintln!("dereth-launcher: the retail host did not start: {why}");
                self.say(crate::retail_host::refused(&why), false);
                command.creation_flags(0).spawn()
            }
        }
    }

    /// Elsewhere the retail client is never started ([`can_run`]).
    #[cfg(not(windows))]
    fn start_hosted(
        &mut self,
        command: &mut Command,
        _library: &Path,
        _settings: &dereth_retail_start::settings::HostSettings,
    ) -> std::io::Result<Child> {
        command.spawn()
    }

    // ----- the interface -------------------------------------------------------------------------

    /// The interface the Dereth client starts every world in until the player changes it there in
    /// game. `None` when the client keeps no preferences here, so a world could keep none of its
    /// own, and the launcher does not ask.
    fn interface_view(&self) -> Option<InterfaceView> {
        self.client_preferences.as_ref()?;
        Some(InterfaceView {
            chosen: interface::default_of(&self.state).map(interface::Interface::label),
            offers: interface::offers(),
        })
    }

    /// Start every world the player has not changed in game in the interface named `name`: the
    /// answer to the first-start question, or a change from the Library's settings. A client
    /// already running keeps the one it is in.
    pub fn set_interface(&mut self, name: &str) -> Result<(), String> {
        let choice = interface::by_name(name)
            .ok_or_else(|| format!("{name} is not an interface the Dereth client has."))?;
        interface::set_default(&mut self.state, choice);
        self.state
            .save(&self.folders.config)
            .map_err(|e| format!("Could not save the launcher's state: {e}"))
    }

    pub fn world(&self, slug: &str) -> Option<World> {
        self.all_worlds().find(|w| w.slug == slug)
    }

    // ----- Discord -------------------------------------------------------------------------------

    /// What Discord should show now ([`crate::discord`]): the last game started that is still
    /// running, or nothing when none is or the player turned the setting off.
    pub fn presence(&self) -> Option<Activity> {
        if !self.state.settings.discord_presence {
            return None;
        }
        self.running.last().map(|r| r.activity.clone())
    }

    /// "Show what I'm playing on Discord", on or off. Off clears what Discord shows within a
    /// second.
    pub fn set_discord_presence(&mut self, on: bool) {
        self.state.settings.discord_presence = on;
        self.save();
    }

    /// "Automatically update components": whether the programs the player fetched
    /// are kept up to date on their own ([`crate::components::keep_up_to_date`]).
    pub fn update_components(&self) -> bool {
        self.state.settings.update_components
    }

    pub fn set_update_components(&mut self, on: bool) {
        self.state.settings.update_components = on;
        self.save();
    }

    /// Whether the Library's section `key` is open, kept so it opens as it was left.
    pub fn set_library_open(&mut self, key: &str, open: bool) {
        if self.state.settings.set_library_open(key, open) {
            self.save();
        }
    }

    /// The game the page shows ([`Realm`]), kept so the launcher opens in it again.
    pub fn set_realm(&mut self, realm: Realm) {
        self.state.settings.realm = realm;
        self.save();
    }

    /// What the player told the launcher for Auberean's realm: their install and their account.
    pub fn auberean_settings(&self) -> dereth_launch::state::AubereanSettings {
        self.state.auberean.clone()
    }

    /// The library's Asheron's Call 2 data set `id`, else (for `None`, or an id it does not hold)
    /// its default set.
    pub fn auberean_dats(&self, id: Option<&str>) -> Option<DatSet> {
        id.and_then(|id| self.state.auberean_set(id))
            .or_else(|| self.state.auberean_default_set())
            .cloned()
    }

    /// Keep `client` as the client the player plays Asheron's Call 2 with.
    pub fn set_auberean_client(&mut self, client: dereth_launch::auberean::Client) {
        if self.state.auberean.client != client {
            self.state.auberean.client = client;
            self.save();
        }
    }

    /// The password `username` plays the world `slug` with: the one typed, else the one kept
    /// ([`Self::kept_password`]). `None` when there is neither, and the player is asked.
    pub fn password_for(&self, slug: &str, username: &str, typed: Option<&str>) -> Option<String> {
        typed
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .or_else(|| self.kept_password(slug, username))
    }

    /// The password kept for `username` on the world `slug`: in the system's secret store, else,
    /// for an Asheron's Call 2 account an earlier launcher made a password for on a system with no
    /// store, in the launcher's own file ([`SECRETS_FILE`]).
    pub fn kept_password(&self, slug: &str, username: &str) -> Option<String> {
        let key = target(slug, username);
        let kept = |v: &dyn Vault| v.get(&key).ok().flatten().filter(|p| !p.is_empty());
        kept(self.vault.as_ref()).or_else(|| kept(&self.secrets))
    }

    /// After a launch that worked: keep `password` for `username` on the world `slug` when the
    /// player asked to (`remember`), else forget any kept one.
    pub fn keep_password(&mut self, slug: &str, username: &str, password: &str, remember: bool) {
        let key = target(slug, username);
        if remember {
            if let Err(e) = self.vault.set(&key, username, password) {
                self.say(e.to_string(), true);
            }
        } else {
            self.forget_secret(&key);
        }
    }

    fn running_clients(&self) -> Vec<RunningClient> {
        self.running
            .iter()
            .map(|r| RunningClient {
                world_slug: r.world_slug.clone(),
                account: r.account.clone(),
                pid: r.child.id(),
                kind: r.kind,
                multi_instance: r.multi_instance,
            })
            .collect()
    }

    // ----- the world list ------------------------------------------------------------------------

    /// The world list at start: the day's copy when it is less than a day old, else fetched again.
    pub fn load_list(shared: &Shared) {
        let fresh = {
            let mut b = lock(shared);
            let fresh = !b.list.wants_reading(now());
            if fresh {
                b.list_state = ListState::Loaded;
            }
            fresh
        };
        if fresh {
            lock(shared).forget_unlisted();
            Self::probe_all(shared);
        } else {
            Self::refresh(shared);
        }
    }

    /// Fetch the list again on a thread, whatever the copy's age: the refresh button. Its sources
    /// are tried in order until one answers with a list; when none does, the last copy's worlds
    /// stay on screen. The hub's list, fetched, also brings each world's status as the hub has it
    /// now.
    pub fn refresh(shared: &Shared) {
        Self::refresh_with(shared, http_get);
    }

    /// [`Self::refresh`], fetching each address with `get`. Answers the thread that fetches.
    fn refresh_with<G>(shared: &Shared, mut get: G) -> std::thread::JoinHandle<()>
    where
        G: FnMut(&str) -> Result<Vec<u8>, String> + Send + 'static,
    {
        let mut fetch = {
            let mut b = lock(shared);
            b.list_state = ListState::Loading;
            b.list.reading()
        };
        let shared = shared.clone();
        std::thread::spawn(move || {
            while let Some(url) = fetch.next_url().map(str::to_owned) {
                fetch.take(get(&url));
            }
            let mut guard = lock(&shared);
            let b = &mut *guard;
            match b.list.read(fetch, now()) {
                Ok(copy) => {
                    if let Err(e) = copy.save(&b.folders.data) {
                        eprintln!("dereth-launcher: the world list's copy was not saved: {e}");
                    }
                    b.list_state = ListState::Loaded;
                    b.list_error = None;
                    b.forget_unlisted();
                }
                Err(e) => {
                    b.list_state = ListState::Unavailable;
                    b.list_error = Some(e);
                }
            }
            drop(guard);
            Self::probe_all(&shared);
        })
    }

    /// Ask every world without a status document (the player's own servers included) whether it
    /// is up.
    pub fn probe_all(shared: &Shared) {
        let slugs: Vec<String> = {
            let b = lock(shared);
            b.all_worlds()
                .filter(|w| w.status_method != StatusMethod::EmpyreanHttp)
                .map(|w| w.slug)
                .collect()
        };
        Self::probe(shared, slugs);
    }

    /// What each of the named worlds is asked, those not being asked already.
    fn probe_targets(&self, slugs: &[String]) -> Vec<ProbeTarget> {
        slugs
            .iter()
            .filter(|s| !self.probing.contains(*s))
            .filter_map(|s| self.world(s))
            .filter_map(|w| {
                // Empyrean and Yalain answer the status ping on their login port.
                let ping = w.status_method != StatusMethod::EmpyreanHttp
                    && matches!(
                        w.emulator,
                        Emulator::Empyrean | Emulator::Yalain | Emulator::Unknown
                    );
                let yalain = w.emulator == Emulator::Yalain;
                let wire_1999 = w.relayed;
                w.endpoint.map(|e| ProbeTarget {
                    slug: w.slug,
                    host: e.address,
                    port: e.port,
                    ping,
                    yalain,
                    wire_1999,
                })
            })
            .collect()
    }

    /// Ask the named worlds whether they are up, a few at a time, on threads of their own. A world
    /// with no status document that may be Empyrean (it says so, or nobody has said what it runs)
    /// is asked with the status ping first, which tells its state, players, era, systems, software
    /// and name; one that does not answer it, and every other, with the server-tracker login.
    pub fn probe(shared: &Shared, slugs: Vec<String>) {
        let queue: Vec<ProbeTarget> = {
            let mut b = lock(shared);
            let targets = b.probe_targets(&slugs);
            for target in &targets {
                b.probing.insert(target.slug.clone());
            }
            targets
        };
        let queue = Arc::new(Mutex::new(queue));
        for _ in 0..PROBES_AT_ONCE {
            let (queue, shared) = (queue.clone(), shared.clone());
            std::thread::spawn(move || loop {
                let next = queue
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .pop();
                let Some(ProbeTarget {
                    slug,
                    host,
                    port,
                    ping,
                    yalain,
                    wire_1999,
                }) = next
                else {
                    break;
                };
                let live = ping.then(|| ping_status(&host, port)).flatten();
                // A Yalain world is up by its ping alone.
                let up = live.is_some()
                    || (!yalain
                        && if wire_1999 {
                            probe_host_1999(&host, port)
                        } else {
                            probe_host(&host, port)
                        });
                let mut b = lock(&shared);
                b.probing.remove(&slug);
                b.probed.insert(slug.clone(), up);
                if ping {
                    b.polled.insert(slug.clone(), Instant::now());
                    // A world that stopped answering the ping is up or down by the login alone.
                    match live {
                        Some(live) => b.live.insert(slug, live),
                        None => b.live.remove(&slug),
                    };
                }
            });
        }
    }

    /// Read the hub's list for each world's status when a read is due at `at` (seconds since the
    /// epoch; `HubWatch::start`): on a thread, each page fetched with `get`. Answers the thread,
    /// when a read started.
    fn read_hub_status_at<G>(
        shared: &Shared,
        at: u64,
        mut get: G,
    ) -> Option<std::thread::JoinHandle<()>>
    where
        G: FnMut(&str) -> Result<Vec<u8>, String> + Send + 'static,
    {
        let mut read = lock(shared).list.hub_mut().start(at)?;
        let shared = shared.clone();
        Some(std::thread::spawn(move || {
            while let Some(url) = read.next_url().map(str::to_owned) {
                read.take(get(&url));
            }
            lock(&shared).list.hub_mut().finish(read, at);
        }))
    }

    /// Once a second: read the hub's list for each world's status when it is due, ask for each
    /// Empyrean world's status when it is due (its status document, or the status ping for a world
    /// that answered it), and watch the clients.
    pub fn tick(shared: &Shared) {
        Self::read_hub_status_at(shared, now(), http_get);
        let pings = lock(shared).pings_due();
        if !pings.is_empty() {
            Self::probe(shared, pings);
        }
        let due: Vec<(String, String)> = {
            let b = lock(shared);
            b.list
                .worlds()
                .iter()
                .filter(|w| w.status_method == StatusMethod::EmpyreanHttp)
                .filter_map(|w| w.status_url.clone().map(|u| (w.slug.clone(), u)))
                .filter(|(slug, _)| {
                    b.polled
                        .get(slug)
                        .is_none_or(|t| t.elapsed() >= STATUS_INTERVAL)
                })
                .collect()
        };
        for (slug, url) in due {
            lock(shared).polled.insert(slug.clone(), Instant::now());
            let shared = shared.clone();
            std::thread::spawn(move || {
                if let Some(live) = http_get(&url)
                    .ok()
                    .and_then(|b| dereth_launch::status::parse_world_document(&b))
                {
                    lock(&shared).live.insert(slug, live);
                }
            });
        }
        let mut b = lock(shared);
        b.refresh_hosted();
        b.poll_running();
    }

    /// The page shows the worlds, or no longer does ([`Self::pings_due`]).
    pub fn set_worlds_shown(&mut self, shown: bool) {
        self.worlds_shown = shown;
    }

    /// The worlds to ask how they are again, with the status ping: those that answered it, and
    /// those this launcher hosts while they run, each a minute after it was last asked, while the
    /// page shows the worlds.
    fn pings_due(&self) -> Vec<String> {
        if !self.worlds_shown {
            return Vec::new();
        }
        self.all_worlds()
            .filter(|w| w.status_method != StatusMethod::EmpyreanHttp)
            .filter(|w| {
                self.live.contains_key(&w.slug) || w.host_phase.as_deref() == Some("running")
            })
            .filter(|w| !self.probing.contains(&w.slug))
            .filter(|w| {
                self.polled
                    .get(&w.slug)
                    .is_none_or(|t| t.elapsed() >= STATUS_INTERVAL)
            })
            .map(|w| w.slug)
            .collect()
    }

    fn poll_running(&mut self) {
        let mut dirty = false;
        let mut i = 0;
        while i < self.running.len() {
            let ended = match self.running[i].child.try_wait() {
                Ok(Some(status)) => Some(status.success()),
                Err(_) => Some(false),
                Ok(None) => None,
            };
            if let Some(succeeded) = ended {
                let mut r = self.running.remove(i);
                if let Some(relay) = r.relay.take() {
                    crate::relayed::stop_after(relay, crate::relayed::LOG_OFF_WAIT);
                }
                if let (false, true, Some(log)) =
                    (succeeded, r.started.elapsed() < QUICK_EXIT, &r.log)
                {
                    self.say(stopped_at_once(r.kind, log), true);
                }
                // A patching world may have written to the set during the session.
                if let Some(set) = r
                    .dat_set_id
                    .as_deref()
                    .and_then(|id| self.state.dat_set_mut(id))
                {
                    set.refresh(now());
                    dirty = true;
                }
            } else {
                i += 1;
            }
        }
        if dirty {
            self.save();
        }
    }

    // ----- a world's page ------------------------------------------------------------------------

    pub fn world_view(&self, slug: &str) -> Result<WorldView, String> {
        let world = self.world(slug).ok_or("That world is no longer listed.")?;
        let prefs = self
            .state
            .world_prefs
            .get(slug)
            .cloned()
            .unwrap_or_default();
        // An Asheron's Call 2 world is played with that game's clients and the player's own
        // install, which the realm's view says ([`crate::auberean::View`]); its accounts and what
        // was played there last are kept as any world's.
        if world.game == Game::Auberean {
            return Ok(WorldView {
                clients: Vec::new(),
                default_client: prefs.client,
                dat_sets: Vec::new(),
                classic_sets: Vec::new(),
                requires: choices::required_set_for(&world),
                launch_pair: false,
                retail_can_play: choices::retail_can_play(&world),
                offers_private_copy: false,
                copies_retail: self.copies_retail_at_play(&self.with_hosted_facts(world.clone())),
                accounts: self.state.accounts_for(slug).cloned().collect(),
                prefs,
                live: self.live.get(slug).cloned(),
                world,
            });
        }
        let mut options = choices::clients_for(&self.state, &world, self.dereth.as_ref());
        options.retain(|o| can_run(o.kind));
        let default_client = choices::default_client(&options, &world, prefs.client);
        Ok(WorldView {
            clients: options
                .into_iter()
                .map(|option| ClientView {
                    runnable: can_run(option.kind),
                    option,
                })
                .collect(),
            default_client,
            dat_sets: choices::dat_sets_for(&self.state, &world),
            classic_sets: choices::classic_sets_for(&self.state, &world),
            requires: choices::required_set_for(&world),
            launch_pair: choices::plays_1999_pair(&world),
            retail_can_play: choices::retail_can_play(&world),
            offers_private_copy: choices::offers_private_copy(&self.state, &world),
            copies_retail: self.copies_retail_at_play(&world),
            accounts: self.state.accounts_for(slug).cloned().collect(),
            prefs,
            live: self.live.get(slug).cloned(),
            world,
        })
    }

    /// The client a choice names.
    fn client_for(&self, kind: ClientKind) -> Result<Installation, String> {
        match kind {
            ClientKind::Dereth => self
                .dereth
                .clone()
                .ok_or_else(|| "The Dereth client was not found beside the launcher.".to_owned()),
            ClientKind::Retail => self.state.retail.clone().ok_or_else(|| {
                "There is no retail client yet: choose its folder in the Library.".to_owned()
            }),
            ClientKind::Auberean => Err("Auberean plays Asheron's Call 2's worlds.".to_owned()),
        }
    }

    pub fn has_password(&self, slug: &str, username: &str) -> bool {
        self.kept_password(slug, username).is_some()
    }

    // ----- PLAY ----------------------------------------------------------------------------------

    /// Start the client on a choice. Nothing is checked against the world first: what a world
    /// accepts is not known well enough yet to stop anyone.
    /// Say which era the world the player added as `slug` plays, or `None` for not said.
    ///
    /// # Errors
    /// No such world of Asheron's Call, no era the client plays, or an era the launcher does not
    /// offer that the world was not said to play already.
    pub fn set_custom_world_era(&mut self, slug: &str, era: Option<&str>) -> Result<(), String> {
        let kept = self
            .state
            .custom_worlds
            .iter()
            .find(|w| w.slug == slug)
            .and_then(|w| w.era.clone());
        if era.is_some_and(|e| !eras::may_choose(e, kept.as_deref(), self.new_dereth))
            || !self.state.set_custom_world_era(slug, era)
        {
            return Err("Choose launch, infiltration or end of retail.".into());
        }
        self.save();
        Ok(())
    }

    /// The launcher's folders.
    pub fn folders(&self) -> &Folders {
        &self.folders
    }

    /// The place package of `slug`'s era, made ready for its next start.
    pub fn set_place_package(&mut self, slug: &str, package: PathBuf) {
        self.place_packages.insert(slug.to_owned(), package);
    }

    pub fn launch(&mut self, choice: Choice) -> LaunchOutcome {
        self.launch_at(choice, None)
    }

    /// [`Self::launch`] on a world played through a relay, with the relay `started`, which then
    /// goes when the client does.
    pub fn launch_through(
        &mut self,
        choice: Choice,
        mut started: crate::relayed::Started,
    ) -> LaunchOutcome {
        let out = self.launch_at(choice, Some(started.port));
        match (&out, self.running.last_mut()) {
            (LaunchOutcome::Launched { .. }, Some(running)) => running.relay = Some(started.child),
            _ => crate::relayed::stop(&mut started.child),
        }
        out
    }

    /// The launcher's data folder.
    pub fn data_folder(&self) -> &Path {
        &self.folders.data
    }

    /// Starts the client a choice names, towards the relay on `relay`'s port when there is one.
    fn launch_at(&mut self, choice: Choice, relay: Option<u16>) -> LaunchOutcome {
        let err = |m: String| LaunchOutcome::Error { message: m };
        let Some(world) = self.world(&choice.world_slug) else {
            return err("That world is no longer listed.".into());
        };
        // Home's Play or a favorite can name a client the world's page no longer offers.
        if choice.client == ClientKind::Retail && !choices::retail_can_play(&world) {
            return err(format!(
                "The retail client can't play {}: use the Dereth client.",
                world.name
            ));
        }
        let world = match relay {
            Some(port) => dereth_launch::relayed::on_relay(world, port),
            None => world,
        };
        let mut install = match self.client_for(choice.client) {
            Ok(i) => i,
            Err(e) => return err(e),
        };
        // A world that writes into the retail client's files has a copy of it to write into.
        let copy = (choice.client == ClientKind::Retail && choices::writes_retail_files(&world))
            .then(|| self.state.retail_copies_of(world.game).get(&world.slug))
            .flatten();
        if let Some(copy) = copy {
            install.path.clone_from(copy);
        }
        let writable = copy.is_some();
        if !can_run(install.kind) {
            return err(
                "The retail client needs Windows. Here, only the Dereth client can be started."
                    .into(),
            );
        }
        let dereth = choice.client == ClientKind::Dereth;
        let dat_set_id = dereth.then(|| choice.dat_set_id.clone()).flatten();
        let classic_set_id = dereth.then(|| choice.classic_set_id.clone()).flatten();
        // A combination saved with a set the player has since removed (and not added again, which
        // would have taken its place) is not started on another: the player chooses.
        let gone = |id: &Option<String>| {
            id.as_deref()
                .is_some_and(|id| self.state.dat_set(id).is_none())
        };
        if gone(&dat_set_id) || gone(&classic_set_id) {
            return LaunchOutcome::ChooseSet {
                message: format!(
                    "The data files you last played {} with are no longer in your Library. Choose others.",
                    world.name
                ),
            };
        }
        let path_of = |id: Option<&str>, kind: SetKind| {
            id.and_then(|id| self.state.dat_set(id))
                .filter(|s| s.kind == kind)
                .filter(|s| kind != SetKind::Classic || choices::pair_suits(&world, s))
                .map(|s| s.path.clone())
        };
        // A world that ships its own files is never started on another world's: the chosen set
        // must report what the world's files report.
        if let Some(set) = dat_set_id.as_deref().and_then(|id| self.state.dat_set(id)) {
            if let Err(why) = choices::set_matches(&world, set) {
                return err(why);
            }
        }
        let hosted =
            match crate::host_publication::play_inputs(&self.folders.data, &choice.world_slug) {
                Ok(hosted) => hosted,
                Err(error) => return err(error),
            };
        if hosted.as_ref().is_some_and(|h| !h.args.is_empty()) && !dereth {
            return err("This published world needs the Dereth client.".into());
        }
        // A world on the Dereth client's overlay blocklist would be refused as it starts: it is
        // not started.
        let blocked = hosted
            .as_ref()
            .and_then(|h| h.world_key.as_deref())
            .zip(self.client_preferences.as_deref())
            .is_some_and(|(key, prefs)| dereth_launch::interface::refuses_world(prefs, key));
        if dereth && blocked {
            return err("This world is on your overlay blocklist, so it can't be played.".into());
        }
        let Some(password) =
            self.password_for(&world.slug, &choice.account, choice.password.as_deref())
        else {
            return need_password(&choice.account);
        };
        if hosted.as_ref().is_some_and(|h| {
            world
                .endpoint
                .as_ref()
                .is_none_or(|e| e.address != h.host || e.port != h.port)
        }) {
            return err(
                "This world's address changed. Press Play on its page in Host a world again."
                    .into(),
            );
        }
        let extra_args = hosted.as_ref().map_or_else(Vec::new, |h| h.args.clone());
        let (dat_dir, classic_dat_dir) = if let Some(hosted) = hosted.filter(|_| dereth) {
            let modern = path_of(dat_set_id.as_deref(), SetKind::Modern);
            let classic = path_of(classic_set_id.as_deref(), SetKind::Classic);
            match hosted.client_dats(modern.as_deref(), classic.as_deref()) {
                Ok(d) => (Some(d.dat_dir), d.classic_dat_dir),
                Err(e) => return err(e),
            }
        } else if dereth {
            let modern = path_of(dat_set_id.as_deref(), SetKind::Modern);
            let classic = path_of(classic_set_id.as_deref(), SetKind::Classic);
            match choices::dat_dirs_for(&world, modern.as_deref(), classic.as_deref()) {
                Ok(d) => (Some(d.dat_dir), d.classic_dat_dir),
                Err(e) => return err(e.to_string()),
            }
        } else {
            (None, None)
        };
        // A policy written in the world's entry goes to the client as a file; one at a URL is
        // passed as the URL.
        let plugin_policy_file = world
            .plugin_policy
            .as_deref()
            .filter(|_| world.plugin_policy_url().is_none())
            .and_then(|doc| {
                let f =
                    std::env::temp_dir().join(format!("dereth-plugin-policy-{}.toml", world.slug));
                std::fs::write(&f, doc).ok().map(|()| f)
            });
        let nav_hints = self.place_packages.get(&world.slug).cloned();
        let req = LaunchRequest {
            world: &world,
            install: &install,
            writable,
            account: &choice.account,
            dat_dir,
            classic_dat_dir,
            extra_args: &extra_args,
            plugin_policy_file,
            plugins: self.offered_plugins(),
            art_packs: self.art.stack(),
            interface: interface::default_of(&self.state),
            nav_hints: nav_hints.clone(),
            // The land built here: a server on that very land sends only what it serves over it.
            dat_overlays: self.newdereth_overlay().into_iter().collect(),
        };
        let plan = match plan(&req) {
            Ok(p) => p,
            Err(e) => return err(e.to_string()),
        };
        if !plan.exe.exists() {
            return err(format!("Client not found: {}", plan.exe.display()));
        }
        // The one form of the command line that may be logged; the page names only the world and
        // account.
        let shown = plan.redacted();
        eprintln!("dereth-launcher: starting {shown}");

        let mut command = crate::spawn::command(&plan.exe);
        crate::components::leave_the_mount(&mut command, &plan.exe);
        // In the environment, which a client too old to report takes no notice of.
        if dereth {
            self.report_players_to_hub(&mut command);
        }
        let argv = plan.argv(&password);
        command.current_dir(&plan.working_dir).args(&argv);
        // Asheron's Call's retail client starts with Dereth's host in it, when it can.
        let started = if install.kind == ClientKind::Retail && world.game == Game::Dereth {
            self.start_retail(&mut command, &plan.exe, &argv, &world, nav_hints)
        } else {
            command.spawn()
        };
        let child = match started {
            Ok(c) => c,
            Err(e) => return err(format!("Could not start {}: {e}", plan.exe.display())),
        };

        // Remember what worked. The password goes in the vault only when asked to.
        self.keep_password(&world.slug, &choice.account, &password, choice.remember);
        let choice = Choice {
            dat_set_id,
            classic_set_id,
            ..choice
        };
        self.launched(&world, &choice, child, install.multi_instance, None)
    }

    /// What follows every launch, of either game's client: the account kept for the world, what
    /// was played there last, the combination first among the recent ones, and the running game,
    /// which Discord shows.
    /// `log` is the file the client's own words go in, when the launcher keeps them.
    pub fn launched(
        &mut self,
        world: &World,
        choice: &Choice,
        child: Child,
        multi_instance: bool,
        log: Option<PathBuf>,
    ) -> LaunchOutcome {
        let existing = self
            .state
            .account(&choice.world_slug, &choice.account)
            .cloned();
        let auto_create = world.account_model == AccountModel::AutoCreateOnFirstLogin;
        self.state.upsert_account(Account {
            world_slug: choice.world_slug.clone(),
            username: choice.account.clone(),
            label: existing.as_ref().and_then(|a| a.label.clone()),
            remember: choice.remember,
            created_by_launcher: existing.map_or(auto_create, |a| a.created_by_launcher),
        });
        self.state.remember_launch(
            &choice.world_slug,
            WorldPrefs {
                client: Some(choice.client),
                dat_set_id: choice.dat_set_id.clone(),
                classic_set_id: choice.classic_set_id.clone(),
                account: Some(choice.account.clone()),
                last_played: Some(now()),
            },
        );
        self.state.record_recent(Recent {
            world_slug: choice.world_slug.clone(),
            account: choice.account.clone(),
            client: choice.client,
            dat_set_id: choice.dat_set_id.clone(),
            classic_set_id: choice.classic_set_id.clone(),
            last_played: now(),
        });
        self.save();
        self.running.push(Running {
            child,
            world_slug: world.slug.clone(),
            account: choice.account.clone(),
            kind: choice.client,
            multi_instance,
            dat_set_id: choice.dat_set_id.clone(),
            // The launcher never learns which character is played, so the activity names none.
            activity: Activity::new(world, choice.client, None, now()),
            log,
            started: Instant::now(),
            relay: None,
        });
        LaunchOutcome::Launched {
            world: world.name.clone(),
            account: choice.account.clone(),
        }
    }

    // ----- the library ---------------------------------------------------------------------------

    /// Read a folder for `game`'s library: Asheron's Call's, or Auberean's realm's.
    pub fn read_folder(&self, path: &Path, game: Game) -> FolderFind {
        let find = match game {
            Game::Dereth => library::read_folder(path, &self.state),
            Game::Auberean => dereth_launch::auberean::read_folder(path, &self.state),
        };
        if RETAIL_HERE {
            find
        } else {
            FolderFind {
                retail: None,
                ..find
            }
        }
    }

    pub fn add_folder(&mut self, find: FolderFind) {
        let find = if RETAIL_HERE {
            find
        } else {
            FolderFind {
                retail: None,
                ..find
            }
        };
        library::add_find(&mut self.state, find);
        self.save();
    }

    /// Make a set the default of its kind, the one the Dereth client is offered first.
    pub fn set_default_set(&mut self, id: &str) -> Result<(), String> {
        if !self.state.set_default_set(id) {
            return Err("Only a folder you added can be the default; a world's own copy stays with its world.".into());
        }
        self.save();
        Ok(())
    }

    /// A downloaded custom set, checked against what its world published before it is kept.
    pub fn add_custom_dats(&mut self, slug: &str, path: &Path) -> Result<(), String> {
        let w = self.world(slug).ok_or("That world is no longer listed.")?;
        let custom = w
            .dats
            .custom
            .clone()
            .ok_or("This world does not ship its own data files.")?;
        let set = DatSet {
            id: self.state.new_id("d"),
            path: path.to_path_buf(),
            kind: SetKind::Modern,
            origin: DatOrigin::Custom {
                sha256: custom.sha256.clone().unwrap_or_default(),
            },
            files: scan_dir(path),
            last_patched_by_server: None,
            created_by_launcher: false,
        };
        // The files the world's server compares, as the world's own files report them.
        choices::set_matches(&w, &set)?;
        self.state.dat_sets.push(set);
        self.save();
        Ok(())
    }

    /// Remove `game`'s retail client. One the launcher downloaded into its library is deleted with
    /// its folder and the data files the Library took from it, but only when the player confirmed
    /// it (`delete`); one the player chose is only forgotten, and nothing on disk is touched.
    ///
    /// # Errors
    /// A downloaded one not confirmed, a download still going, or its folder not deleted.
    pub fn remove_retail(&mut self, game: Game, delete: bool) -> Result<(), String> {
        let Some(inst) = self.state.retail_mut(game).clone() else {
            return Ok(());
        };
        if let Some(folder) = self.downloaded_folder(&inst) {
            if !delete {
                return Err(
                    "Deleting the downloaded retail client needs your confirmation.".into(),
                );
            }
            if self
                .download
                .as_ref()
                .is_some_and(crate::downloads::Status::going)
            {
                return Err("A download is still going.".into());
            }
            if folder.exists() {
                std::fs::remove_dir_all(&folder)
                    .map_err(|e| format!("Could not delete {}: {e}", folder.display()))?;
            }
            let taken: Vec<String> = self
                .state
                .dat_sets
                .iter()
                .filter(|s| s.path.starts_with(&folder))
                .map(|s| s.id.clone())
                .collect();
            for id in taken {
                self.state.remove_set(&id);
            }
        }
        *self.state.retail_mut(game) = None;
        self.save();
        Ok(())
    }

    /// The folder of `inst` when the launcher downloaded it into its library, its own to delete.
    fn downloaded_folder(&self, inst: &Installation) -> Option<PathBuf> {
        let library = self.library_dir();
        (inst.downloaded && inst.path.starts_with(&library) && inst.path != library)
            .then(|| inst.path.clone())
    }

    /// What deleting `game`'s retail client frees, in bytes, when the launcher downloaded it.
    pub fn retail_frees(&self, game: Game) -> Option<u64> {
        let inst = match game {
            Game::Dereth => self.state.retail.as_ref(),
            Game::Auberean => self.state.auberean.retail.as_ref(),
        }?;
        let folder = self.downloaded_folder(inst)?;
        Some(dereth_launch::copy::install_size(&folder).unwrap_or(0))
    }

    // ----- the Library's downloads ---------------------------------------------------------------

    /// Download data set `id` from the community's archive into the library, in a thread, through
    /// `net`; the snapshot says how it goes, and the set joins the Library when it is in and
    /// checked. One at a time. `id` may name the retail client's install instead
    /// ([`Self::start_get_install`]).
    ///
    /// # Errors
    /// Another download is going, the set is not on offer, or it is in the Library already.
    pub fn get_dats(
        shared: &Shared,
        net: Arc<dyn crate::downloads::Net>,
        id: &str,
    ) -> Result<(), String> {
        Self::start_get_dats(shared, net, catalogue(), id).map(drop)
    }

    /// [`Self::get_dats`] from `catalogue`, answering the thread that does it.
    pub(crate) fn start_get_dats(
        shared: &Shared,
        net: Arc<dyn crate::downloads::Net>,
        catalogue: &Catalogue,
        id: &str,
    ) -> Result<std::thread::JoinHandle<()>, String> {
        if let Some(install) = catalogue.install(id) {
            if !RETAIL_HERE {
                return Err("The retail client runs on Windows only.".into());
            }
            return Self::start_get_install(shared, net, install);
        }
        let (source, kind, place, cancel) = {
            let mut b = lock(shared);
            if b.download
                .as_ref()
                .is_some_and(crate::downloads::Status::going)
            {
                return Err("Another download is still going.".into());
            }
            b.add_others_downloads(catalogue);
            let (source, kind) = crate::downloads::source(catalogue, id)
                .ok_or_else(|| format!("{id} is not a set the archive offers."))?;
            let place = crate::downloads::Place::in_library(&b.library_dir(), &source.id);
            let game = dereth_launch::downloads::kind_of(source).0;
            if b.state.sets(game).iter().any(|s| s.path == place.set) {
                return Err(format!("{} is in your Library already.", source.label));
            }
            b.download = Some(crate::downloads::Status::starting(source));
            b.download_cancel.store(false, Ordering::Relaxed);
            (source.clone(), kind, place, b.download_cancel.clone())
        };
        let shared = shared.clone();
        Ok(std::thread::spawn(move || {
            let progress_to = shared.clone();
            let report = move |p| {
                if let Some(s) = lock(&progress_to).download.as_mut() {
                    s.at(p);
                }
            };
            let end = crate::downloads::run(&source, kind, &place, net.as_ref(), &cancel, &report);
            let mut b = lock(&shared);
            let end = match end {
                crate::downloads::End::Done(note) => match b.add_downloaded(kind, &place.set) {
                    crate::downloads::End::Done(_) => crate::downloads::End::Done(note),
                    other => other,
                },
                other => other,
            };
            if let Some(s) = b.download.as_mut() {
                match end {
                    crate::downloads::End::Done(note) => {
                        s.stage = "done";
                        s.message = note;
                    }
                    crate::downloads::End::Cancelled => s.stage = "cancelled",
                    crate::downloads::End::Failed(why) => {
                        eprintln!("dereth-launcher: downloading {} failed: {why}", s.label);
                        s.stage = "failed";
                        s.message = Some(why);
                    }
                }
            }
        }))
    }

    /// Get the captures `ids` into the library's captures folder (`<library>/captures/<id>`), one
    /// after another in a thread, each the library doesn't keep whole already: the single data
    /// files a host builds a past month of the game from. Each is shown as the Library shows a
    /// download; the first that fails ends the rest.
    ///
    /// # Errors
    /// Another download is going, or an id is not a capture the archive offers.
    pub(crate) fn start_get_captures(
        shared: &Shared,
        net: Arc<dyn crate::downloads::Net>,
        catalogue: &Catalogue,
        ids: &[String],
    ) -> Result<std::thread::JoinHandle<()>, String> {
        let (wanted, library, cancel) = {
            let b = lock(shared);
            if b.download
                .as_ref()
                .is_some_and(crate::downloads::Status::going)
            {
                return Err("Another download is still going.".into());
            }
            let library = b.library_dir();
            let mut wanted = Vec::new();
            for id in ids {
                let source = catalogue
                    .capture(id)
                    .ok_or_else(|| format!("{id} is not a capture the archive offers."))?;
                if !crate::downloads::capture_held(&library, source) {
                    wanted.push(source.clone());
                }
            }
            b.download_cancel.store(false, Ordering::Relaxed);
            (wanted, library, b.download_cancel.clone())
        };
        let shared = shared.clone();
        Ok(std::thread::spawn(move || {
            for source in wanted {
                lock(&shared).download = Some(crate::downloads::Status::starting_capture(&source));
                let progress_to = shared.clone();
                let report = move |p| {
                    if let Some(s) = lock(&progress_to).download.as_mut() {
                        s.at(p);
                    }
                };
                let place = crate::downloads::Place::for_capture(&library, &source.id);
                let end =
                    crate::downloads::run_capture(&source, &place, net.as_ref(), &cancel, &report);
                let mut b = lock(&shared);
                let Some(s) = b.download.as_mut() else {
                    return;
                };
                match end {
                    crate::downloads::End::Done(_) => s.stage = "done",
                    crate::downloads::End::Cancelled => {
                        s.stage = "cancelled";
                        return;
                    }
                    crate::downloads::End::Failed(why) => {
                        eprintln!("dereth-launcher: downloading {} failed: {why}", s.label);
                        s.stage = "failed";
                        s.message = Some(why);
                        return;
                    }
                }
            }
        }))
    }

    /// [`Self::start_get_captures`] from the built-in list.
    ///
    /// # Errors
    /// As [`Self::start_get_captures`].
    pub fn get_captures(
        shared: &Shared,
        net: Arc<dyn crate::downloads::Net>,
        ids: &[String],
    ) -> Result<(), String> {
        Self::start_get_captures(shared, net, catalogue(), ids).map(drop)
    }

    /// Download the retail client's install `install` into the library (`<library>/<install id>`),
    /// in a thread, as [`Self::get_dats`] downloads a set: the launcher's own folder, kept with the
    /// data sets it downloads, so it is never a folder of the player's. When it is in and checked it
    /// is the retail client, and its data files join the Library, as a folder the player chose would.
    ///
    /// # Errors
    /// Another download is going, a folder of that name is there already that no download of the
    /// launcher's left unfinished, or the disk has no room for the archive beside the install.
    pub(crate) fn start_get_install(
        shared: &Shared,
        net: Arc<dyn crate::downloads::Net>,
        install: &dereth_datfetch::InstallSource,
    ) -> Result<std::thread::JoinHandle<()>, String> {
        let (place, cancel) = {
            let mut b = lock(shared);
            if b.download
                .as_ref()
                .is_some_and(crate::downloads::Status::going)
            {
                return Err("Another download is still going.".into());
            }
            let library = b.library_dir();
            let place = crate::downloads::Place::in_library(&library, &install.id);
            // A folder of that name the launcher did not leave unfinished is left alone: an
            // install it finished before, or the player's own.
            if place.set.exists()
                && !place
                    .set
                    .join(dereth_launch::downloads::INCOMPLETE)
                    .exists()
            {
                return Err(format!(
                    "{} is there already. Choose that folder instead, or move it.",
                    place.set.display()
                ));
            }
            let kept: u64 = install
                .archive_names()
                .iter()
                .filter_map(|n| std::fs::metadata(place.archives.join(n)).ok())
                .map(|m| m.len())
                .sum();
            let free = crate::art::free_space(&library);
            if !dereth_launch::art::room_for(free, install.peak_bytes(), kept) {
                return Err(format!(
                    "Downloading {} needs {} free beside the Library ({}); there is {}.",
                    install.label,
                    gigabytes(install.peak_bytes().saturating_sub(kept)),
                    library.display(),
                    gigabytes(free.unwrap_or(0)),
                ));
            }
            b.download = Some(crate::downloads::Status::starting_install(install));
            b.download_cancel.store(false, Ordering::Relaxed);
            (place, b.download_cancel.clone())
        };
        let install = install.clone();
        let shared = shared.clone();
        Ok(std::thread::spawn(move || {
            let progress_to = shared.clone();
            let report = move |p| {
                if let Some(s) = lock(&progress_to).download.as_mut() {
                    s.at(p);
                }
            };
            let end =
                crate::downloads::run_install(&install, &place, net.as_ref(), &cancel, &report);
            // Checked once more as it is taken, recorded as checked; hashed before the launcher
            // is held, so the page goes on answering meanwhile.
            let taken = matches!(end, crate::downloads::End::Done(_))
                .then(|| dereth_launch::install::check_downloaded_retail(&place.set, now()));
            let mut b = lock(&shared);
            let end = match taken {
                Some(checked) => b.add_downloaded_retail(&place.set, checked),
                None => end,
            };
            if let Some(s) = b.download.as_mut() {
                match end {
                    crate::downloads::End::Done(_) => s.stage = "done",
                    crate::downloads::End::Cancelled => s.stage = "cancelled",
                    crate::downloads::End::Failed(why) => {
                        eprintln!("dereth-launcher: downloading {} failed: {why}", s.label);
                        s.stage = "failed";
                        s.message = Some(why);
                    }
                }
            }
        }))
    }

    /// The retail install a download left whole in `dir`, as its last check found it: the retail
    /// client, with its data files in the Library as a folder the player chose would have them.
    /// The folder is the launcher's: removing the client deletes it, once the player confirms.
    fn add_downloaded_retail(
        &mut self,
        dir: &Path,
        checked: Result<Installation, String>,
    ) -> crate::downloads::End {
        let inst = match checked {
            Ok(inst) => inst,
            Err(why) => {
                // The launcher's own folder, never left to be taken for an install.
                let _ = std::fs::remove_dir_all(dir);
                return crate::downloads::End::Failed(why);
            }
        };
        let mut find = library::read_folder(dir, &self.state);
        // The launcher's own folder: Remove deletes it.
        find.retail = Some(Installation {
            downloaded: true,
            ..inst
        });
        library::add_find(&mut self.state, find);
        self.save();
        crate::downloads::End::Done(None)
    }

    /// The set a download left whole in `dir`, added to the Library as one the launcher made.
    fn add_downloaded(&mut self, kind: SetKind, dir: &Path) -> crate::downloads::End {
        let mut find = if kind == SetKind::Auberean {
            dereth_launch::auberean::read_folder(dir, &self.state)
        } else {
            library::read_folder(dir, &self.state)
        };
        find.retail = None;
        for set in find.dats.iter_mut().chain(find.classic.iter_mut()) {
            set.created_by_launcher = true;
        }
        if find.dats.is_none() && find.classic.is_none() {
            return crate::downloads::End::Failed(
                find.error
                    .unwrap_or_else(|| "the files did not read as a set".into()),
            );
        }
        library::add_find(&mut self.state, find);
        self.save();
        crate::downloads::End::Done(None)
    }

    /// The sets `catalogue` offers, each with whether it was downloaded and is in the Library.
    pub(crate) fn offers(&self, catalogue: &Catalogue) -> Vec<OfferView> {
        let library = self.library_dir();
        let view = |offer: dereth_launch::downloads::Offer| {
            let dir = crate::downloads::Place::in_library(&library, &offer.id).set;
            let held = self.state.sets(offer.game).iter().any(|s| s.path == dir);
            OfferView { offer, held }
        };
        let all = dereth_launch::downloads::offers(catalogue);
        all.into_iter().map(view).collect()
    }

    /// Add to the Library each of `catalogue`'s sets that is whole in its folder but was put there by
    /// another program: Lyceum and the server's tool download into the same place. A few looks at
    /// the disk where there is nothing new.
    pub(crate) fn add_others_downloads(&mut self, catalogue: &Catalogue) {
        if self
            .download
            .as_ref()
            .is_some_and(crate::downloads::Status::going)
        {
            return;
        }
        let library = self.library_dir();
        for source in &catalogue.sets {
            let (game, kind) = dereth_launch::downloads::kind_of(source);
            let dir = crate::downloads::Place::in_library(&library, &source.id).set;
            // Removing a set of the other game's forgets it and leaves its files.
            if game != Game::Dereth
                || self.state.sets(game).iter().any(|s| s.path == dir)
                || !dir.is_dir()
                || dir.join(dereth_datfetch::INCOMPLETE).exists()
            {
                continue;
            }
            let files = crate::downloads::read_set(kind, &dir);
            if dereth_launch::downloads::check(source, &files).is_ok() {
                self.add_downloaded(kind, &dir);
            }
        }
    }

    /// Stop the download that is going; what it downloaded is kept for the next try.
    pub fn cancel_get_dats(&mut self) {
        self.download_cancel.store(true, Ordering::Relaxed);
    }

    /// How the last download goes, or went.
    #[must_use]
    pub fn download_status(&self) -> Option<crate::downloads::Status> {
        self.download.clone()
    }

    /// Forget how the last download went, once it is over.
    pub fn clear_get_dats(&mut self) {
        if !self
            .download
            .as_ref()
            .is_some_and(crate::downloads::Status::going)
        {
            self.download = None;
        }
    }

    /// Forget a set; delete its files too when the launcher made them, and only inside the library.
    /// A set of Auberean's realm's is the player's own folder, only ever forgotten.
    pub fn delete_set(&mut self, id: &str) -> Result<(), String> {
        if self.state.auberean_set(id).is_some() {
            self.state.remove_set(id);
            self.save();
            return Ok(());
        }
        let set = self.state.dat_set(id).cloned().ok_or("No such set.")?;
        if set.created_by_launcher {
            let library = self.library_dir();
            if set.path.starts_with(&library) && set.path != library {
                std::fs::remove_dir_all(&set.path)
                    .map_err(|e| format!("Could not delete {}: {e}", set.path.display()))?;
            }
        }
        self.state.remove_set(id);
        self.save();
        Ok(())
    }

    fn start_job(
        shared: &Shared,
        what: String,
        work: impl FnOnce(&dyn Fn(u64, u64)) -> Result<(), String> + Send + 'static,
    ) {
        {
            let mut b = lock(shared);
            if b.job.is_some() {
                b.say("Another copy is still running.", true);
                return;
            }
            b.job = Some(JobView {
                what: what.clone(),
                done: 0,
                total: 0,
                cancellable: false,
            });
        }
        let shared = shared.clone();
        std::thread::spawn(move || {
            let progress_to = shared.clone();
            let report = move |done, total| {
                if let Some(j) = lock(&progress_to).job.as_mut() {
                    j.done = done;
                    j.total = total;
                }
            };
            let result = work(&report);
            let mut b = lock(&shared);
            b.job = None;
            if let Err(e) = result {
                b.say(e, true);
            }
        });
    }

    /// `world` with what it writes into a retail Asheron's Call 2 install as the configuration
    /// of the Yalain world this launcher hosts for it says, when it is one: the case its operator
    /// meets before any list says so.
    pub fn with_hosted_facts(&self, mut world: World) -> World {
        if world.game != Game::Auberean {
            return world;
        }
        let Some(dir) = crate::host_publication::hosted_yalain(&self.folders.data, &world.slug)
        else {
            return world;
        };
        let text =
            std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).unwrap_or_default();
        let (patches, library) = crate::host_yalain::writes_players_install(&text);
        if patches {
            world.dats.patches_over_wire = Some(true);
        }
        if library {
            world.dats.admin_library = Some(true);
        }
        world
    }

    /// Copy the retail client's install into a copy of the world `slug`'s own, as playing it with
    /// that client does first: the world then plays from it, and may write to its data files. A copy
    /// it has that lost files gets those again and keeps the rest. The page shows it as a job, which
    /// it may cancel. The copy's folder, or what stopped it in words for a person; the player's own
    /// install is never written either way.
    ///
    /// # Errors
    /// No retail client, another job running, no room for the copy, the copy cancelled or failing.
    pub fn copy_retail_for_play(shared: &Shared, slug: &str) -> Result<PathBuf, String> {
        use dereth_launch::copy;
        let (from, had, copies, name, cancel, game) = {
            let mut b = lock(shared);
            let game = b.world(slug).map(|w| w.game).unwrap_or_default();
            let retail = b.state.retail_of(game).cloned().ok_or(match game {
                Game::Dereth => "There is no retail client in the Library. Play with Dereth.",
                Game::Auberean => "There is no retail client in the Library. Play with Auberean.",
            })?;
            if b.job.is_some() {
                return Err("Another copy is still running. Play again when it is done.".into());
            }
            let copies = b.library_dir().join(copy::retail_copies(game));
            let had = b.state.retail_copies_of(game).get(slug).cloned();
            let had = had.filter(|c| c.is_dir());
            let name = b.world(slug).map_or_else(|| slug.to_owned(), |w| w.name);
            b.job_cancel.store(false, Ordering::Relaxed);
            b.job = Some(JobView {
                what: format!("Copying the retail client for {name}"),
                done: 0,
                total: 0,
                cancellable: true,
            });
            let cancel = b.job_cancel.clone();
            (retail.path, had, copies, name, cancel, game)
        };
        // Held until the copy is recorded: a launcher started meanwhile leaves it be.
        let locked = match &had {
            Some(had) => copy::lock_copy(had).map(|held| (had.clone(), held)),
            None => copy::lock_new_copy(&copies),
        };
        let (to, held) = match locked {
            Ok(locked) => locked,
            Err(e) => {
                lock(shared).job = None;
                return Err(format!("Could not copy the retail client for {name}: {e}"));
            }
        };
        let no_room = |bytes: u64| {
            let needs = match bytes {
                100_000_000.. => format!("{:.1} GB", bytes as f64 / 1e9),
                _ => format!("{} MB", bytes.div_ceil(1_000_000)),
            };
            format!(
                "There isn't room for {name}'s copy of the retail client: it needs {needs}. Free \
                 some space and play again.",
            )
        };
        let copied = (|| {
            let files = copy::missing(&from, &to)
                .map_err(|e| format!("Could not read the retail client's folder: {e}"))?;
            let size = files.iter().map(|(_, n)| n).sum();
            if crate::art::free_space(&to).is_some_and(|free| free < size) {
                return Err(no_room(size));
            }
            let progress_to = shared.clone();
            let mut report = move |done, total| {
                if let Some(j) = lock(&progress_to).job.as_mut() {
                    j.done = done;
                    j.total = total;
                }
            };
            let copied = match had {
                Some(_) => copy::copy_missing(&from, &to, &files, &mut report, &cancel),
                None => copy::copy_install(&from, &to, &mut report, &cancel),
            };
            copied.map_err(|e| {
                use std::io::ErrorKind::{QuotaExceeded, StorageFull};
                if cancel.load(Ordering::Relaxed) {
                    "The copy of the retail client was cancelled, so the game didn't start.".into()
                } else if matches!(e.kind(), StorageFull | QuotaExceeded) {
                    no_room(size)
                } else {
                    format!("Could not copy the retail client for {name}: {e}")
                }
            })
        })();
        let mut b = lock(shared);
        b.job = None;
        // One of a world that was removed while it was made is of no use to anybody.
        let copied = copied.and_then(|_| match b.world(slug) {
            Some(_) => Ok(()),
            None => Err("That world is no longer listed.".to_owned()),
        });
        if copied.is_ok() {
            b.state
                .retail_copies_mut(game)
                .insert(slug.to_owned(), to.clone());
            b.save();
        }
        drop(b);
        if copied.is_err() && had.is_none() {
            let _ = std::fs::remove_dir_all(&to);
        }
        copy::unlock_copy(&to, held);
        copied.map(|()| to)
    }

    /// Whether the copy of the retail client that `world` plays from lost files the client has,
    /// which playing it gives back ([`Self::copy_retail_for_play`]).
    pub fn retail_copy_lost_files(&self, world: &World) -> bool {
        let copy = self.state.retail_copies_of(world.game).get(&world.slug);
        let (Some(copy), Some(retail)) = (copy, self.state.retail_of(world.game)) else {
            return false;
        };
        choices::writes_retail_files(world)
            && dereth_launch::copy::missing(&retail.path, copy).is_ok_and(|m| !m.is_empty())
    }

    /// Whether playing `world` with the retail client first makes it a copy of the retail client's
    /// install ([`choices::copies_retail_at_play`]), one whose copy is gone from the disk among them.
    pub fn copies_retail_at_play(&self, world: &World) -> bool {
        let copy = self.state.retail_copies_of(world.game).get(&world.slug);
        let gone = copy.is_some_and(|c| !c.is_dir());
        choices::copies_retail_at_play(&self.state, world)
            || (gone
                && choices::writes_retail_files(world)
                && self.state.retail_of(world.game).is_some())
    }

    /// [`Self::launch`], once a world that writes into the retail client's files has a copy of
    /// that client to play from: made now when it has none ([`Self::copy_retail_for_play`]).
    pub fn play(shared: &Shared, choice: Choice) -> LaunchOutcome {
        let copies = {
            let b = lock(shared);
            let may_start = || {
                let password = choice.password.as_deref();
                b.password_for(&choice.world_slug, &choice.account, password)
                    .is_some()
            };
            choice.client == ClientKind::Retail
                && can_run(choice.client)
                && b.world(&choice.world_slug)
                    .is_some_and(|w| b.copies_retail_at_play(&w) || b.retail_copy_lost_files(&w))
                && may_start()
        };
        if copies {
            if let Err(message) = Self::copy_retail_for_play(shared, &choice.world_slug) {
                return LaunchOutcome::Error { message };
            }
        }
        lock(shared).launch(choice)
    }

    /// Stop the job the page shows, when it may be cancelled.
    pub fn cancel_job(&mut self) {
        if self.job.as_ref().is_some_and(|j| j.cancellable) {
            self.job_cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Copy the shared set into a set of the world's own, in the background. An Asheron's Call 2
    /// world's copy is made as it is played ([`Self::copy_retail_for_play`]), not here.
    pub fn create_private_copy(shared: &Shared, slug: &str) {
        if lock(shared)
            .world(slug)
            .is_some_and(|w| w.game == Game::Auberean)
        {
            return;
        }
        let (from, to, id, name) = {
            let mut b = lock(shared);
            let Some(set) = b.state.shared_set().cloned() else {
                b.say(
                    "There is no shared set to copy yet. Add a folder of data files first.",
                    true,
                );
                return;
            };
            let id = b.state.new_id("d");
            let to = b.library_dir().join("datsets").join(&id);
            let name = b.world(slug).map_or_else(|| slug.to_owned(), |w| w.name);
            (set.path, to, id, name)
        };
        let slug = slug.to_owned();
        let done_to = shared.clone();
        Self::start_job(
            shared,
            format!("Copying data files for {name}"),
            move |report| {
                dereth_launch::copy::copy_dat_set(&from, &to, &mut |d, t| report(d, t))
                    .map_err(|e| format!("The copy failed: {e}"))?;
                let mut b = lock(&done_to);
                b.state.dat_sets.push(DatSet {
                    id,
                    files: scan_dir(&to),
                    path: to,
                    kind: SetKind::Modern,
                    origin: DatOrigin::World { slug },
                    last_patched_by_server: None,
                    created_by_launcher: true,
                });
                b.save();
                b.say(format!("{name} has its own data files now."), false);
                Ok(())
            },
        );
    }

    pub fn reset_set(shared: &Shared, id: &str) {
        let (from, set) = {
            let b = lock(shared);
            match (b.state.shared_set().cloned(), b.state.dat_set(id).cloned()) {
                (Some(s), Some(set)) if set.created_by_launcher => (s.path, set),
                _ => return,
            }
        };
        let done_to = shared.clone();
        Self::start_job(shared, "Resetting data files".into(), move |report| {
            dereth_launch::copy::copy_dat_set(&from, &set.path, &mut |d, t| report(d, t))
                .map_err(|e| format!("The reset failed: {e}"))?;
            let mut b = lock(&done_to);
            if let Some(s) = b.state.dat_set_mut(&set.id) {
                s.refresh(now());
                s.last_patched_by_server = None;
            }
            b.save();
            Ok(())
        });
    }

    /// Check `game`'s retail client's whole folder against its build's manifest, in the background.
    pub fn verify_retail(shared: &Shared, game: Game) {
        let Some(inst) = lock(shared).state.retail_mut(game).clone() else {
            return;
        };
        let done_to = shared.clone();
        Self::start_job(
            shared,
            format!("Checking {}", inst.display_name()),
            move |_| {
                let mut inst = inst;
                dereth_launch::install::verify(&mut inst, now());
                let mut b = lock(&done_to);
                let summary = inst.manifest_result.as_ref().map(|r| r.summary());
                let kept = b.state.retail_mut(game);
                if kept.as_ref().is_some_and(|r| r.path == inst.path) {
                    *kept = Some(inst);
                }
                b.save();
                if let Some(s) = summary {
                    b.say(s, false);
                }
                Ok(())
            },
        );
    }

    // ----- favourites, accounts ------------------------------------------------------------------

    pub fn save_favourite(&mut self, mut fav: Favourite) {
        if fav.id.is_empty() {
            fav.id = self.state.new_id("f");
        }
        self.state.favourites.retain(|f| f.id != fav.id);
        self.state.favourites.push(fav);
        self.save();
    }

    pub fn remove_favourite(&mut self, id: &str) {
        self.state.favourites.retain(|f| f.id != id);
        self.save();
    }

    /// Star the world `slug` in the world list, or take its star away.
    pub fn set_world_favorite(&mut self, slug: &str, favorite: bool) {
        self.state.set_favorite_world(slug, favorite);
        self.save();
    }

    /// Add a server by hand, with the rules and the emulator the player says it has. Its era is
    /// what it says when asked, else the end of retail; it may be said to play only an era the
    /// launcher offers.
    pub fn add_custom_world(&mut self, s: &NewServer) -> Result<String, String> {
        if s.game == dereth_launch::world::Game::Dereth
            && s.era
                .as_deref()
                .is_some_and(|e| eras::known(e) && !eras::may_choose(e, None, self.new_dereth))
        {
            return Err("Choose launch, infiltration or end of retail.".into());
        }
        let slug = self
            .state
            .add_custom_world_for(
                s.game,
                &s.name,
                &s.host,
                &s.port,
                s.ruleset.as_deref(),
                s.emulator,
            )
            .map_err(|e| e.to_string())?;
        self.state.set_custom_world_game(&slug, s.game);
        if s.game == dereth_launch::world::Game::Dereth {
            self.state.set_custom_world_era(&slug, s.era.as_deref());
        }
        self.save();
        Ok(slug)
    }

    pub fn open_host_world(&mut self, dir: &Path) -> Result<String, String> {
        let definition = crate::host_runtime::read_definition(dir)?;
        let settings = crate::host_runtime::read_settings(dir, definition.game)?;
        let host = crate::host_yalain::local_host(&settings.bind);
        // A Yalain world's rules are its own; Empyrean's say nothing of them.
        let ruleset = match definition.game {
            Game::Dereth => None,
            Game::Auberean => {
                crate::host_yalain::listed_ruleset(&settings.ruleset).map(str::to_owned)
            }
        };
        let slug = self.add_custom_world(&NewServer {
            name: settings.name,
            host,
            port: settings.port.to_string(),
            ruleset,
            emulator: match definition.game {
                Game::Dereth => Emulator::Empyrean,
                Game::Auberean => Emulator::Yalain,
            },
            game: definition.game,
            // A hosted world says its own era when asked; its settings give it until then.
            era: None,
        })?;
        // The world's game data goes in its realm's Library.
        let find = self.read_folder(&settings.dats, definition.game);
        self.add_folder(find);
        crate::host_publication::register_player(&self.folders.data, &definition.id, &slug)?;
        self.hosted_eras_changed();
        Ok(slug)
    }

    /// The worlds this launcher hosts take the eras their settings give now (after a save of
    /// them), so the list shows each while it is stopped.
    pub fn hosted_eras_changed(&mut self) {
        if crate::host_publication::sync_hosted_eras(&self.folders.data, &mut self.state) {
            self.save();
        }
        self.refresh_hosted();
    }

    /// Remove a server the player added, and every password kept for it.
    pub fn remove_custom_world(&mut self, slug: &str) {
        if let Err(error) = crate::host_publication::forget_player(&self.folders.data, slug) {
            self.say(error, true);
            return;
        }
        let targets: Vec<String> = self
            .state
            .accounts_for(slug)
            .map(|a| target(slug, &a.username))
            .collect();
        for t in targets {
            self.forget_secret(&t);
        }
        self.state.remove_custom_world(slug);
        self.save();
    }

    /// Forget the password kept under `target`: in the vault, and in the launcher's own file,
    /// where a secret it made is when the vault could not keep it.
    fn forget_secret(&mut self, target: &str) {
        let _ = self.vault.delete(target);
        let _ = self.secrets.delete(target);
    }

    /// Forget every account, and every password kept for one.
    pub fn forget_all_accounts(&mut self) {
        let all: Vec<(String, String)> = self
            .state
            .accounts
            .iter()
            .map(|a| (a.world_slug.clone(), a.username.clone()))
            .collect();
        for (slug, username) in all {
            self.forget_secret(&target(&slug, &username));
            self.state.forget_account(&slug, &username);
        }
        self.save();
    }

    pub fn forget_account(&mut self, slug: &str, username: &str) {
        self.forget_secret(&target(slug, username));
        self.state.forget_account(slug, username);
        self.save();
    }

    pub fn set_remember(&mut self, slug: &str, username: &str, remember: bool) {
        if !remember {
            self.forget_secret(&target(slug, username));
        }
        if let Some(a) = self
            .state
            .accounts
            .iter_mut()
            .find(|a| a.world_slug == slug && a.username.eq_ignore_ascii_case(username))
        {
            a.remember = remember;
        }
        self.save();
    }

    // ----- plugins -------------------------------------------------------------------------------

    /// Refresh: read every source's list again, then apply the updates the setting lets apply on
    /// their own (a thread's work: it fetches). Answers what is new, a line each: the plugins a
    /// source lists now that it did not, the updates applied and waiting, and the sources that
    /// could not be read. Empty when nothing is.
    pub fn refresh_plugins(shared: &Shared, fetch: &Fetch<'_>) -> String {
        Self::walk_plugins(shared, fetch).said(&lock(shared).plugins)
    }

    /// Every source read, and the updates the setting allows applied: the walk, done.
    fn walk_plugins(shared: &Shared, fetch: &Fetch<'_>) -> Refresh {
        let mut walk = Refresh::new(&lock(shared).plugins);
        let mut fetched = None;
        loop {
            // The lock is let go while each download is made.
            let next = walk.next(&mut lock(shared).plugins, fetched.take(), now());
            let Some(download) = next else { break };
            fetched = Some(fetch(&download.url, download.limit));
        }
        walk
    }

    /// At start: [`Backend::refresh_plugins`], and what is new in the notice. A source that could
    /// not be read says so on its own row, not in the notice: started with no connection, the
    /// launcher would otherwise say so each time.
    pub fn refresh_plugins_at_start(shared: &Shared, fetch: &Fetch<'_>) {
        let said = Self::walk_plugins(shared, fetch).said_at_start(&lock(shared).plugins);
        if !said.is_empty() {
            lock(shared).say(format!("Plugins: {}", said.replace('\n', " ")), false);
        }
    }

    /// Add the source at `url`, which the page has the player confirm first, and read its list
    /// (a thread's work).
    ///
    /// # Errors
    /// The address was refused, in words for the page.
    pub fn add_plugin_source(
        shared: &Shared,
        fetch: &Fetch<'_>,
        url: &str,
    ) -> Result<String, String> {
        let url = lock(shared)
            .plugins
            .add_source(url)
            .map_err(|e| e.to_string())?;
        let fetched = fetch(&url, dereth_launch::plugins::MAX_LIST);
        let mut b = lock(shared);
        b.plugins
            .record_read(&url, fetched, now())
            .map_err(|e| e.to_string())?;
        let s = b.plugins.source(&url).ok_or("the source went away")?;
        Ok(match &s.error {
            Some(e) => format!("Added {url}, but its list could not be read: {e}"),
            None => match s.catalog.plugins.len() {
                1 => format!("Added {}: 1 plugin.", s.label()),
                n => format!("Added {}: {n} plugins.", s.label()),
            },
        })
    }

    /// Import the player's files of plugin `id`'s import `index` (the local plugin's in `folder`
    /// when one is named) into its data folder in the client's settings folder (a thread's work:
    /// it copies files, with the backend let go meanwhile).
    ///
    /// # Errors
    /// No such import, no settings folder, none of its folders here, or the copy failed.
    pub fn import_plugin_files(
        shared: &Shared,
        id: &str,
        folder: Option<&str>,
        index: usize,
    ) -> Result<String, String> {
        let (record, settings) = {
            let b = lock(shared);
            let record = b.plugins.import_of(id, folder.map(Path::new), index)?;
            let settings = b
                .client_settings
                .clone()
                .ok_or("Dereth's settings folder is not known here.")?;
            (record, settings)
        };
        dereth_launch::plugins::import::run(&record, id, &settings, &|n| std::env::var_os(n))
    }

    /// Remove the source at `url`; what was installed from it stays, with no updates.
    ///
    /// # Errors
    /// Dereth's own source, or not a source.
    pub fn remove_plugin_source(&mut self, url: &str) -> Result<(), String> {
        self.plugins.remove_source(url).map_err(|e| e.to_string())
    }

    /// Install plugin `id` from `source` (a thread's work: it downloads the zip).
    ///
    /// # Errors
    /// The download, or a check the release failed, in words for the page.
    pub fn install_plugin(
        shared: &Shared,
        fetch: &Fetch<'_>,
        source: &str,
        id: &str,
    ) -> Result<String, String> {
        let plan = lock(shared)
            .plugins
            .plan_install(source, id)
            .map_err(|e| e.to_string())?;
        let zip = fetch(&plan.url, plan.limit)?;
        let done = lock(shared)
            .plugins
            .install(source, id, &zip)
            .map_err(|e| e.to_string())?;
        Ok(done.said())
    }

    /// Update plugin `id` from its own source (a thread's work: it downloads the zip).
    ///
    /// # Errors
    /// Nothing newer, the download, or a check the release failed.
    pub fn update_plugin(shared: &Shared, fetch: &Fetch<'_>, id: &str) -> Result<String, String> {
        let plan = lock(shared)
            .plugins
            .plan_update(id)
            .map_err(|e| e.to_string())?;
        let zip = fetch(&plan.url, plan.limit)?;
        let done = lock(shared)
            .plugins
            .update(id, &zip)
            .map_err(|e| e.to_string())?;
        Ok(done.said())
    }

    /// Remove `id`.
    ///
    /// # Errors
    /// What stood in the way, in words for the page.
    pub fn remove_plugin(&mut self, id: &str) -> Result<(), String> {
        self.plugins.remove(id).map_err(|e| e.to_string())
    }

    // ----- art packs -----------------------------------------------------------------------------

    /// Whether a Dereth client the launcher started is running, which may have the art packs open:
    /// nothing replaces one while it does.
    fn dereth_running(&self) -> bool {
        self.running.iter().any(|r| r.kind == ClientKind::Dereth)
    }

    /// Read every art pack source's list again, then, while the Library's setting for added
    /// optional components is on, update each installed pack with a newer version in its own
    /// source (a thread's work: it fetches). Answers what is new, a line each: the packs a source
    /// lists now that it did not, the updates made or waiting, and the sources that could not be
    /// read. Empty when nothing is.
    pub fn refresh_art(
        shared: &Shared,
        fetch: &Fetch<'_>,
        fetch_github: &FetchGithub<'_>,
        fetch_pack: &FetchPack<'_>,
    ) -> String {
        let urls: Vec<String> = lock(shared)
            .art
            .sources
            .iter()
            .map(|s| s.url.clone())
            .collect();
        let mut said = Vec::new();
        for url in urls {
            let Ok(new) = Self::read_art_source(shared, fetch, fetch_github, &url) else {
                continue;
            };
            let b = lock(shared);
            if let Some(s) = b.art.source(&url) {
                if let Some(e) = &s.error {
                    said.push(format!("{}: {e}", s.label()));
                } else if !new.is_empty() {
                    said.push(format!("New from {}: {}.", s.label(), new.join(", ")));
                }
            }
        }
        let (auto, waiting) = {
            let b = lock(shared);
            let pending = b.art.pending();
            if pending.is_empty() {
                (Vec::new(), Vec::new())
            } else if !b.state.settings.update_components || b.dereth_running() {
                (Vec::new(), pending)
            } else {
                (pending, Vec::new())
            }
        };
        for p in auto {
            match Self::fetch_art(shared, fetch_pack, None, &p.id) {
                Ok(done) => said.push(done),
                Err(e) => said.push(format!("{} could not update to {}: {e}", p.name, p.to)),
            }
        }
        for p in waiting {
            said.push(format!("{} {} is ready to update.", p.name, p.to));
        }
        said.join("\n")
    }

    /// At start: [`Backend::refresh_art`], and what it came to in the notice. A source that could
    /// not be read says so on its own row, not in the notice.
    pub fn refresh_art_at_start(
        shared: &Shared,
        fetch: &Fetch<'_>,
        fetch_github: &FetchGithub<'_>,
        fetch_pack: &FetchPack<'_>,
    ) {
        let said = Self::refresh_art(shared, fetch, fetch_github, fetch_pack);
        let lines: Vec<&str> = said
            .lines()
            .filter(|l| {
                l.starts_with("New from")
                    || l.starts_with("Updated")
                    || l.contains("ready to update")
                    || l.contains("could not update")
            })
            .collect();
        if !lines.is_empty() {
            lock(shared).say(format!("Art packs: {}", lines.join(" ")), false);
        }
    }

    /// Add the art pack source at `url`, which the page has the player confirm first, and read its
    /// list (a thread's work).
    ///
    /// # Errors
    /// The address was refused, in words for the page.
    pub fn add_art_source(
        shared: &Shared,
        fetch: &Fetch<'_>,
        fetch_github: &FetchGithub<'_>,
        url: &str,
    ) -> Result<String, String> {
        let url = lock(shared)
            .art
            .add_source(url)
            .map_err(|e| e.to_string())?;
        Self::read_art_source(shared, fetch, fetch_github, &url)?;
        let b = lock(shared);
        let s = b.art.source(&url).ok_or("the source went away")?;
        if s.github().is_some() && s.error.is_none() {
            return Ok(format!("Added the GitHub repository {}.", s.label()));
        }
        Ok(match &s.error {
            Some(e) => format!("Added {url}, but its list could not be read: {e}"),
            None => match s.catalog.packs.len() {
                1 => format!("Added {}: 1 art pack.", s.label()),
                n => format!("Added {}: {n} art packs.", s.label()),
            },
        })
    }

    /// Read the art pack source at `url` again (a thread's work: it fetches): its `art.json`, or for
    /// a GitHub repository its releases, asked with the tag of the answer kept so an unchanged one
    /// costs nothing, and its newest release's checksum file. Answers the packs it lists that it
    /// did not.
    fn read_art_source(
        shared: &Shared,
        fetch: &Fetch<'_>,
        fetch_github: &FetchGithub<'_>,
        url: &str,
    ) -> Result<Vec<String>, String> {
        use dereth_launch::art::github;
        let ask = lock(shared).art.github_ask(url);
        let Some((api, etag)) = ask else {
            let fetched = fetch(url, dereth_launch::art::MAX_LIST);
            return lock(shared)
                .art
                .record_read(url, fetched, now())
                .map_err(|e| e.to_string());
        };
        let (owner, repo) = github::repository(url).ok_or("not a GitHub repository")?;
        let answer = match fetch_github(&api, etag.as_deref()) {
            Ok(Asked::NotModified) => Ok(None),
            Ok(Asked::Fresh { body, etag }) => (|| {
                let newest = github::newest_in(&body, crate::github::channel())?;
                let sums = match &newest.sums_url {
                    Some(at) => Some(
                        String::from_utf8(fetch(at, github::MAX_SUMS)?)
                            .map_err(|_| "its checksum file is not text".to_owned())?,
                    ),
                    None => None,
                };
                let list = github::catalog(&owner, &repo, &newest, sums.as_deref())?;
                Ok(Some((list.to_json().into_bytes(), etag)))
            })(),
            Err(e) => Err(e),
        };
        lock(shared)
            .art
            .record_github(url, answer, now())
            .map_err(|e| e.to_string())
    }

    /// Remove the art pack source at `url`; what was installed from it stays, with no updates.
    ///
    /// # Errors
    /// Dereth's own source, or not a source.
    pub fn remove_art_source(&mut self, url: &str) -> Result<(), String> {
        self.art.remove_source(url).map_err(|e| e.to_string())
    }

    /// Install art pack `id` from `source`, or (with no source) update it from its own (a thread's
    /// work: it downloads the pack, showing how far it has got). One at a time.
    fn fetch_art(
        shared: &Shared,
        fetch_pack: &FetchPack<'_>,
        source: Option<&str>,
        id: &str,
    ) -> Result<String, String> {
        let plan = {
            let mut b = lock(shared);
            if b.art_progress.is_some() {
                return Err("Another art pack is downloading.".into());
            }
            let plan = match source {
                Some(source) => b.art.plan_install(source, id),
                None => b.art.plan_update(id),
            }
            .map_err(|e| e.to_string())?;
            let update = b.art.get(id).is_some();
            if update && b.dereth_running() {
                return Err(format!("Close Dereth to update {}.", plan.name));
            }
            b.art_progress = Some(ArtProgress {
                id: plan.id.clone(),
                name: plan.name.clone(),
                version: plan.version.clone(),
                done: 0,
                total: plan.size,
                update,
            });
            plan
        };
        let progress_to = shared.clone();
        let fetched = fetch_pack(&plan, &move |done, total| {
            if let Some(p) = lock(&progress_to).art_progress.as_mut() {
                p.done = done;
                p.total = total;
            }
        });
        let mut b = lock(shared);
        b.art_progress = None;
        let (size, sha256) = fetched?;
        if b.art.get(id).is_some() && b.dereth_running() {
            return Err(format!("Close Dereth to update {}.", plan.name));
        }
        b.art
            .finish(&plan, size, &sha256)
            .map(|done| done.said())
            .map_err(|e| e.to_string())
    }

    /// Install art pack `id` from `source` (a thread's work).
    ///
    /// # Errors
    /// The download, or a check the pack failed, in words for the page.
    pub fn install_art_pack(
        shared: &Shared,
        fetch_pack: &FetchPack<'_>,
        source: &str,
        id: &str,
    ) -> Result<String, String> {
        Self::fetch_art(shared, fetch_pack, Some(source), id)
    }

    /// Update art pack `id` from its own source (a thread's work).
    ///
    /// # Errors
    /// Nothing newer, the download, or a check the pack failed.
    pub fn update_art_pack(
        shared: &Shared,
        fetch_pack: &FetchPack<'_>,
        id: &str,
    ) -> Result<String, String> {
        Self::fetch_art(shared, fetch_pack, None, id)
    }

    /// Remove art pack `id` and its file; a pack on this computer only leaves the list.
    ///
    /// # Errors
    /// Not installed, a Dereth client is running (for a file the launcher keeps), or its folder
    /// could not be deleted.
    pub fn remove_art_pack(&mut self, id: &str) -> Result<(), String> {
        let on_this_computer = self.art.get(id).is_some_and(|p| p.file.is_some());
        if self.dereth_running() && !on_this_computer {
            return Err("Close Dereth to remove an art pack.".into());
        }
        self.art.remove(id).map_err(|e| e.to_string())
    }

    /// Turn art pack `id` on or off, for the next client started.
    ///
    /// # Errors
    /// Not installed.
    pub fn set_art_pack_on(&mut self, id: &str, on: bool) -> Result<(), String> {
        self.art.set_on(id, on).map_err(|e| e.to_string())
    }

    /// Move art pack `id` one place: `up` so it wins over one more, or down.
    ///
    /// # Errors
    /// Not installed.
    pub fn move_art_pack(&mut self, id: &str, up: bool) -> Result<(), String> {
        self.art.move_pack(id, up).map_err(|e| e.to_string())
    }

    /// Add the art pack in `file`, on this computer, to the stack, last and on. The file stays
    /// where it is, and the client is given it from there.
    ///
    /// # Errors
    /// It is not an art pack, is one of Dereth's own, or is on the list already, in words for the
    /// page.
    pub fn add_art_file(&mut self, file: &Path) -> Result<String, String> {
        self.art
            .add_file(file)
            .map(|done| format!("Added {} {}.", done.name, done.version))
            .map_err(|e| e.to_string())
    }

    // ----- the AC2 look ---------------------------------------------------------------------------

    /// The AC2 look's folder in the art folder.
    fn ac2_look_dir(&self) -> PathBuf {
        self.folders.art().join(dereth_launch::ac2_look::FOLDER)
    }

    /// The art tool beside the client in use, when it is there.
    fn art_tool(&self) -> Option<PathBuf> {
        let d = self.dereth.as_ref()?;
        let tool = d.path.join(format!(
            "{}{}",
            dereth_launch::ac2_look::PROGRAM,
            std::env::consts::EXE_SUFFIX
        ));
        tool.is_file().then_some(tool)
    }

    /// The Asheron's Call 2 install the look is built from: the folder the player chose for it,
    /// else the Library's.
    fn ac2_look_install(&self, choices: &dereth_launch::ac2_look::Choices) -> Option<PathBuf> {
        choices
            .install
            .clone()
            .or_else(|| self.state.auberean_default_set().map(|s| s.path.clone()))
    }

    fn ac2_look_view(&self) -> crate::ac2_look::View {
        use dereth_launch::ac2_look::{Built, Choices, FILE};
        let dir = self.ac2_look_dir();
        let choices = Choices::load(&dir);
        let install = self.ac2_look_install(&choices);
        let built = Built::load(&dir).filter(|_| dir.join(FILE).is_file());
        crate::ac2_look::View {
            tool: self.art_tool().is_some(),
            install_ok: install
                .as_deref()
                .is_some_and(|d| dereth_launch::auberean::check_install(d).ok),
            install: install.map(|d| d.display().to_string()),
            ac1: self.state.shared_set().is_some(),
            parts: crate::ac2_look::parts_view(&choices.parts),
            creatures: crate::ac2_look::creatures_view(&choices.creatures),
            stale: match (&built, &self.ac2_look_versions) {
                (Some(b), Some(now)) => b.stale(now),
                _ => false,
            },
            built: built.map(|b| b.versions.look),
            progress: self.ac2_look_progress.clone(),
        }
    }

    /// Tick or untick a part of the AC2 look for the next build.
    ///
    /// # Errors
    /// Not a part, or the choices will not write.
    pub fn set_ac2_look_part(&mut self, part: &str, on: bool) -> Result<(), String> {
        use dereth_launch::ac2_look::{known_parts, Choices};
        if known_parts(&[part.to_owned()]).is_empty() {
            return Err(format!(
                "{part} is not a part of the Asheron's Call 2 Art Pack"
            ));
        }
        let dir = self.ac2_look_dir();
        let mut c = Choices::load(&dir);
        c.parts.retain(|p| p != part);
        if on {
            c.parts.push(part.to_owned());
        }
        c.parts = known_parts(&c.parts);
        c.save(&dir).map_err(|e| e.to_string())
    }

    /// Tick or untick a creature of the AC2 look for the next build.
    ///
    /// # Errors
    /// Not a creature, or the choices will not write.
    pub fn set_ac2_look_creature(&mut self, creature: &str, on: bool) -> Result<(), String> {
        use dereth_launch::ac2_look::{known_creatures, Choices};
        if known_creatures(&[creature.to_owned()]).is_empty() {
            return Err(format!(
                "{creature} is not a creature of the Asheron's Call 2 Art Pack"
            ));
        }
        let dir = self.ac2_look_dir();
        let mut c = Choices::load(&dir);
        c.creatures.retain(|x| x != creature);
        if on {
            c.creatures.push(creature.to_owned());
        }
        c.creatures = known_creatures(&c.creatures);
        c.save(&dir).map_err(|e| e.to_string())
    }

    /// Build the AC2 look from the Asheron's Call 2 install in `folder` from now on.
    ///
    /// # Errors
    /// Its files do not check, in words for the page, or the choice will not write.
    pub fn set_ac2_look_folder(&mut self, folder: &Path) -> Result<String, String> {
        let check = dereth_launch::auberean::check_install(folder);
        if !check.ok {
            return Err(check.summary);
        }
        let dir = self.ac2_look_dir();
        let mut c = dereth_launch::ac2_look::Choices::load(&dir);
        c.install = Some(folder.to_owned());
        c.save(&dir).map_err(|e| e.to_string())?;
        Ok(format!(
            "The Asheron's Call 2 Art Pack is built from {}.",
            folder.display()
        ))
    }

    /// The art tool's tables' versions, asked of it the first time (a thread's work: it runs the
    /// tool). `None` with no tool, or one that will not say.
    pub fn ac2_look_versions(
        shared: &Shared,
        run: &crate::ac2_look::RunTool<'_>,
    ) -> Option<dereth_launch::ac2_look::Versions> {
        let tool = {
            let b = lock(shared);
            if let Some(v) = &b.ac2_look_versions {
                return Some(v.clone());
            }
            b.art_tool()?
        };
        let v = crate::ac2_look::versions(run, &tool).ok()?;
        lock(shared).ac2_look_versions = Some(v.clone());
        Some(v)
    }

    /// Build the AC2 look with the parts and creatures ticked (a thread's work: it runs the art
    /// tool, showing how far it has got), and add it to the art packs on this computer, or read it
    /// again there. One at a time.
    ///
    /// # Errors
    /// No tool, no install, no part ticked, Dereth running with the look in use, or the build.
    pub fn build_ac2_look(
        shared: &Shared,
        run: &crate::ac2_look::RunTool<'_>,
    ) -> Result<String, String> {
        use dereth_launch::ac2_look::{self as look, Built, Choices};
        let versions = Self::ac2_look_versions(shared, run);
        let (tool, args, dir, out, choices, install) = {
            let mut b = lock(shared);
            if b.ac2_look_progress.is_some() {
                return Err("The Asheron's Call 2 Art Pack is being built.".into());
            }
            let tool = b
                .art_tool()
                .ok_or("This Dereth has no art tool beside it.")?;
            let dir = b.ac2_look_dir();
            let choices = Choices::load(&dir);
            if choices.ticked().is_empty() {
                return Err("Tick at least one part of the Asheron's Call 2 Art Pack.".into());
            }
            let install = b
                .ac2_look_install(&choices)
                .ok_or("Add your Asheron's Call 2 data set first.")?;
            let check = dereth_launch::auberean::check_install(&install);
            if !check.ok {
                return Err(check.summary);
            }
            let ac1 = if choices.parts.iter().any(|p| p == look::NEEDS_AC1) {
                Some(
                    b.state
                        .shared_set()
                        .map(|s| s.path.clone())
                        .ok_or("The rocks need Asheron's Call's data files. Add them first.")?,
                )
            } else {
                None
            };
            let out = dir.join(look::FILE);
            if b.dereth_running() && b.art.stack().contains(&out) {
                return Err("Close Dereth to rebuild the Asheron's Call 2 Art Pack.".into());
            }
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let args = look::build_args(&install, ac1.as_deref(), &out, &choices.ticked());
            b.ac2_look_progress = Some(crate::ac2_look::Progress::default());
            (tool, args, dir, out, choices, install)
        };
        let progress_to = shared.clone();
        let made = crate::ac2_look::build(run, &tool, &args, &mut |p| {
            if let Some(at) = lock(&progress_to).ac2_look_progress.as_mut() {
                *at = p;
            }
        });
        let mut b = lock(shared);
        b.ac2_look_progress = None;
        let (file, version) = made?;
        if file != out {
            return Err(format!(
                "The art tool wrote {}, not {}.",
                file.display(),
                out.display()
            ));
        }
        let built = Built {
            parts: choices.ticked(),
            versions: versions.unwrap_or_else(|| look::Versions {
                look: version.clone(),
                ..look::Versions::default()
            }),
            install,
        };
        built.save(&dir).map_err(|e| e.to_string())?;
        b.art.refresh_file(&out).map_err(|e| e.to_string())?;
        Ok(format!("Built the Asheron's Call 2 Art Pack {version}."))
    }

    /// Build the AC2 look again when the art tool has come with a newer table than one it was
    /// built from (a thread's work, at start). What it said, when it built.
    pub fn rebuild_stale_ac2_look(
        shared: &Shared,
        run: &crate::ac2_look::RunTool<'_>,
    ) -> Option<Result<String, String>> {
        use dereth_launch::ac2_look::{Built, FILE};
        let now = Self::ac2_look_versions(shared, run)?;
        let stale = {
            let b = lock(shared);
            let dir = b.ac2_look_dir();
            dir.join(FILE).is_file()
                && Built::load(&dir).is_some_and(|built| built.stale(&now))
                && !b.dereth_running()
        };
        stale.then(|| Self::build_ac2_look(shared, run))
    }

    // ----- the New Dereth data set ----------------------------------------------------------------

    /// Lyceum's folder for worlds, where the New Dereth world is fetched to.
    pub fn set_worlds_home(&mut self, home: Option<PathBuf>) {
        self.worlds_home = home;
    }

    /// The Library's Asheron's Call 2 files, when they check: the ones the New Dereth data set is
    /// built from, and Lyceum makes AC2's dungeon kits from.
    pub fn ac2_files(&self) -> Option<PathBuf> {
        self.state
            .auberean_default_set()
            .map(|s| s.path.clone())
            .filter(|d| dereth_launch::auberean::check_install(d).ok)
    }

    /// The New Dereth world's file, fetched into Lyceum's folder for worlds, when it is there.
    pub fn newdereth_world(&self) -> Option<PathBuf> {
        let world = self
            .worlds_home
            .as_ref()?
            .join(crate::world_repos::NEW_DERETH.folder)
            .join("world.toml");
        world.is_file().then_some(world)
    }

    /// The world file of New Dereth's land recipe, from its newest release, kept in the library
    /// folder ([`crate::release_land`]): what the data set is built from and judged against.
    pub fn newdereth_recipe(&self) -> Option<PathBuf> {
        crate::release_land::world_file(&self.library_dir())
    }

    /// The data set built on this computer, while its data files are still there.
    fn newdereth_built(&self) -> Option<&dereth_launch::newdereth::Built> {
        self.state.newdereth.as_ref().filter(|b| b.overlay.is_dir())
    }

    /// The data set's folder of data files, when one is built: what a hosted New Dereth world
    /// plays.
    pub fn newdereth_overlay(&self) -> Option<PathBuf> {
        self.newdereth_built().map(|b| b.overlay.clone())
    }

    /// The land world repository `world` (its world file) is opened over: the data set built here,
    /// when it holds the content the world pins.
    pub fn newdereth_land(&self, world: &Path) -> Option<PathBuf> {
        self.newdereth_built()
            .filter(|b| b.serves(world))
            .map(|b| b.overlay.clone())
    }

    /// The land format and revision this launcher's converter makes, and the content it is pinned
    /// to make, as it says with `--version`, asked once for each copy of the tool.
    fn newdereth_tool_land(&self) -> Option<dereth_launch::newdereth::ToolLand> {
        type Said = Option<(
            PathBuf,
            Option<std::time::SystemTime>,
            Option<dereth_launch::newdereth::ToolLand>,
        )>;
        static SAID: Mutex<Said> = Mutex::new(None);
        let tool = self.art_tool()?;
        let modified = std::fs::metadata(&tool).and_then(|m| m.modified()).ok();
        let mut said = SAID
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((t, m, land)) = said.as_ref() {
            if *t == tool && *m == modified {
                return land.clone();
            }
        }
        let land = crate::components::command(&tool)
            .args([dereth_launch::newdereth::COMMAND, "--version"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                dereth_launch::newdereth::ToolLand::read(&String::from_utf8_lossy(&o.stdout))
            });
        *said = Some((tool, modified, land.clone()));
        land
    }

    fn newdereth_view(&self) -> crate::newdereth::View {
        let ac2 = self.state.auberean_default_set().map(|s| s.path.clone());
        let missing = self
            .state
            .shared_set()
            .zip(ac2.as_deref())
            .map(|(dats, ac2)| dereth_launch::newdereth::missing_inputs(&dats.path, ac2))
            .unwrap_or_default();
        let world = self.newdereth_recipe();
        let built = self.newdereth_built();
        // Out of date when the newest release asks for a land the set is not, or this launcher's
        // converter makes other land than the set holds: a later revision, or other content. What
        // it makes is compared with Dereth's newest release too ([`crate::newdereth::note_newer_land`]).
        let tool_land = (self.new_dereth || built.and(world.as_ref()).is_some())
            .then(|| self.newdereth_tool_land())
            .flatten();
        let stale = built
            .zip(world.as_deref())
            .is_some_and(|(b, w)| b.wants_building(w, tool_land.as_ref()));
        crate::newdereth::View {
            tool: self.art_tool().is_some(),
            ac2_ok: ac2
                .as_deref()
                .is_some_and(|d| dereth_launch::auberean::check_install(d).ok),
            ac2: ac2.map(|d| d.display().to_string()),
            ac1: self.state.shared_set().is_some(),
            missing,
            world_from: world
                .as_ref()
                .and_then(|_| crate::release_land::held(&self.library_dir()))
                .map(|h| format!("{} {}", crate::world_repos::NEW_DERETH.name, h.release)),
            world: world.map(|w| w.display().to_string()),
            stale,
            built: built.map(|b| crate::newdereth::BuiltView {
                generation: b.generation,
                overlay: b.overlay.display().to_string(),
                converter: b.converter.clone(),
            }),
            progress: self.newdereth_progress.clone(),
            failed: self.newdereth_failed.clone(),
            rebuild_offer: dereth_launch::newdereth::rebuild_offer(
                built,
                tool_land.as_ref(),
                self.state.newdereth_rebuild_later,
            ),
            tool_land,
            newer_land: None,
        }
    }

    /// Put off building the data set again for the converter's land revision a host is asked
    /// about ([`crate::newdereth::View::rebuild_offer`]): it is not asked again until a later one.
    pub fn put_off_newdereth_rebuild(&mut self) {
        if let Some(revision) = self.newdereth_view().rebuild_offer {
            self.state.newdereth_rebuild_later = Some(revision);
            self.save();
        }
    }

    /// Build the New Dereth data set (a thread's work: it runs the art tool, showing how far it
    /// has got) from the player's Asheron's Call files and Asheron's Call 2 files, for the land
    /// recipe of New Dereth's newest release, which `recipe` brings up to date in the library
    /// folder it is given and answers the world file of ([`crate::release_land`]); the recipe kept
    /// before stands in when the release can't be read. Lyceum's fetched world is never read. The
    /// set takes the place of the one there only once it is whole, and `remember_land` is told it
    /// is the land of Lyceum's New Dereth world when it is one that world is served on. One at a
    /// time.
    ///
    /// # Errors
    /// A launcher that does not offer New Dereth ([`NEW_DERETH_HIDDEN`]), no tool, no files of
    /// either game, no recipe, the build, or a set that will not take the old one's place.
    pub fn build_newdereth(
        shared: &Shared,
        run: &crate::ac2_look::RunTool<'_>,
        recipe: &dyn Fn(&Path) -> Result<PathBuf, String>,
        remember_land: &dyn Fn(&Path, &Path),
    ) -> Result<String, String> {
        use dereth_launch::newdereth::{self as nd, Built};
        let (tool, lyceum_world, dats, ac2, library, of, hosts) = {
            let mut b = lock(shared);
            if !b.new_dereth {
                return Err(NEW_DERETH_HIDDEN.into());
            }
            if b.newdereth_progress.is_some() {
                return Err("The New Dereth data set is being built.".into());
            }
            let tool = b
                .art_tool()
                .ok_or("This Dereth has no art tool beside it.")?;
            let dats = b
                .state
                .shared_set()
                .map(|s| s.path.clone())
                .ok_or("Add your Asheron's Call data files first.")?;
            let ac2 = b
                .state
                .auberean_default_set()
                .map(|s| s.path.clone())
                .ok_or("Add your Asheron's Call 2 data files first.")?;
            let check = dereth_launch::auberean::check_install(&ac2);
            if !check.ok {
                return Err(check.summary);
            }
            if let Some(first) = dereth_launch::newdereth::missing_inputs(&dats, &ac2)
                .into_iter()
                .next()
            {
                return Err(first);
            }
            let lyceum_world = b.newdereth_world();
            let of = b
                .state
                .newdereth
                .as_ref()
                .map(|n| n.steps)
                .filter(|&n| n > 0)
                .or(Some(dereth_launch::newdereth::STEPS.len()));
            b.newdereth_failed = None;
            b.newdereth_progress = Some(crate::newdereth::Progress {
                doing: "Reading New Dereth's newest release".into(),
                steps: 0,
                of,
            });
            (
                tool,
                lyceum_world,
                dats,
                ac2,
                b.library_dir(),
                of,
                b.folders.data.join("hosts"),
            )
        };
        let staging = library.join(nd::BUILDING);
        let set = library.join(nd::FOLDER);
        let made = (|| -> Result<Built, String> {
            let world = match recipe(&library) {
                Ok(world) => world,
                Err(e) => crate::release_land::world_file(&library).ok_or(e)?,
            };
            if staging.exists() {
                std::fs::remove_dir_all(&staging).map_err(|e| e.to_string())?;
            }
            std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
            let args = nd::build_args(&world, &dats, &ac2, &staging.join(nd::OVERLAY));
            let progress_to = shared.clone();
            let said = crate::newdereth::build(run, &tool, &args, of, &mut |p| {
                if let Some(at) = lock(&progress_to).newdereth_progress.as_mut() {
                    *at = p;
                }
            })?;
            let wrote = crate::newdereth::inside(&said.overlay, &staging).ok_or_else(|| {
                format!(
                    "The converter wrote {}, not into {}.",
                    said.overlay.display(),
                    staging.display()
                )
            })?;
            let (content, generation) = nd::stats_file(&wrote, &staging)
                .and_then(|f| std::fs::read_to_string(f).ok())
                .and_then(|t| nd::content_of_stats(&t))
                .ok_or("The converter's stats.txt names no content.")?;
            let overlay = nd::placed(&wrote, &staging, &set).ok_or("Missing data set folder")?;
            // Only what something reads goes into the set; the set it replaces goes whole, with
            // anything an older build left in it.
            nd::keep_only_used(&staging, &wrote)?;
            let built = Built {
                land: nd::Land::of(&wrote),
                overlay,
                content,
                generation,
                files: crate::newdereth::land_files(&wrote)?,
                converter: said.converter,
                pinned: said.pinned,
                steps: said.steps,
            };
            let record = serde_json::to_vec_pretty(&built).map_err(|e| e.to_string())?;
            std::fs::write(staging.join(nd::MARKER), record).map_err(|e| e.to_string())?;
            crate::newdereth::place(&staging, &set, &library.join(nd::REPLACED))?;
            // Each world that plays it as a system service is given read on it again: on Windows
            // such a service runs as an account of its own, and the new folder has given it none.
            for said in crate::host_service::grant_land(&hosts, &built.overlay) {
                eprintln!("dereth-launcher: {said}");
            }
            if let Some(w) = lyceum_world.as_deref().filter(|w| built.serves(w)) {
                remember_land(w, &built.overlay);
            }
            Ok(built)
        })();
        let mut b = lock(shared);
        b.newdereth_progress = None;
        let built = match made {
            Ok(built) => built,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&staging);
                // Kept on the data set's row until the next build.
                b.newdereth_failed = Some(e.clone());
                return Err(e);
            }
        };
        let generation = built.generation;
        b.state.newdereth = Some(built);
        b.save();
        Ok(format!(
            "Built the New Dereth data set, generation {generation}."
        ))
    }

    /// [`Self::build_newdereth`] for the land recipe of the newest release `remote` holds
    /// ([`crate::release_land::bring_up_to_date`]): what the Library's Build and a hosted New
    /// Dereth world's land both build from. `remember_land` as there.
    ///
    /// # Errors
    /// As [`Self::build_newdereth`].
    pub fn build_newdereth_from_release(
        shared: &Shared,
        run: &crate::ac2_look::RunTool<'_>,
        remote: &dyn crate::world_repos::Remote,
        remember_land: &dyn Fn(&Path, &Path),
    ) -> Result<String, String> {
        Self::build_newdereth(
            shared,
            run,
            &|library: &Path| crate::release_land::bring_up_to_date(remote, library),
            remember_land,
        )
    }

    /// Which plugins update without the player: `none`, `all` or `first_party`.
    ///
    /// # Errors
    /// Not one of those.
    pub fn set_plugin_updates(&mut self, setting: &str) -> Result<(), String> {
        let setting = AutoUpdate::parse(setting)
            .ok_or_else(|| format!("{setting} is not an update setting"))?;
        self.plugins
            .set_auto_update(setting)
            .map_err(|e| e.to_string())
    }

    /// Add `folder`, one plugin's folder or a plugin repository (the folders directly in it hold
    /// plugins), to the folders on this computer whose plugins the client is offered as they are
    /// on disk. The page adds the folder the player chose at once.
    ///
    /// # Errors
    /// It is neither, or is on the list already, in words for the page.
    pub fn add_plugin_folder(&mut self, folder: &Path) -> Result<String, String> {
        let found = self.plugins.add_local(folder).map_err(|e| match e {
            PluginError::NoPluginIn(_) => {
                "That folder has no plugin.toml, and neither do the folders in it.".to_owned()
            }
            PluginError::FolderListed(_) => "That folder is on the list already.".to_owned(),
            e => e.to_string(),
        })?;
        Ok(match found {
            1 => format!("Added 1 plugin from {}.", folder.display()),
            n => format!("Added {n} plugins from {}.", folder.display()),
        })
    }

    /// Take `folder` off the folders on this computer. Nothing in it is deleted.
    ///
    /// # Errors
    /// It is not on the list.
    pub fn remove_plugin_folder(&mut self, folder: &Path) -> Result<(), String> {
        self.plugins.remove_local(folder).map_err(|e| e.to_string())
    }

    /// Make Your Own: [`create_plugin`], and the folder it wrote in put on the folders on this
    /// computer, so the new plugin is offered to the client at once, as one the launcher keeps
    /// the author's tool in: a copy of the tool it ships with goes at the folder's root, and stays
    /// that tool ([`Backend::keep_tools_current`]).
    ///
    /// # Errors
    /// As [`create_plugin`].
    pub fn make_plugin(
        &mut self,
        dir: &Path,
        name: &str,
        github: Option<&str>,
    ) -> Result<MadePlugin, String> {
        let dereth = dereth_release(self.tool.as_deref());
        let made = create_plugin(dir, name, github, &dereth)?;
        self.plugins.add_own(dir).map_err(|e| e.to_string())?;
        if let Some(bytes) = self.tool.as_deref().and_then(|t| std::fs::read(t).ok()) {
            let kept = keep_tool(dir, TOOL_FILE, &bytes).is_ok();
            self.plugins.tool_failed.retain(|f| f != dir);
            if !kept {
                self.plugins.tool_failed.push(dir.to_owned());
            }
        }
        Ok(made)
    }

    /// At start: the author's tool's copy in each folder Make Your Own wrote in made the tool this
    /// launcher ships with again, which after an update is the new release's (a thread's work: it
    /// reads and writes those folders). A copy that is that tool already is left alone, a folder
    /// that is gone is passed over, and one whose copy could not be written says so on its row.
    pub fn keep_tools_current(shared: &Shared) {
        let (tool, folders) = {
            let b = lock(shared);
            (b.tool.clone(), b.plugins.tool_folders.clone())
        };
        let Some(bytes) = tool.and_then(|t| std::fs::read(t).ok()) else {
            return;
        };
        // The lock is let go while the folders are written.
        let done: Vec<(PathBuf, bool)> = folders
            .into_iter()
            .filter(|f| f.is_dir())
            .map(|f| {
                let kept = keep_tool(&f, TOOL_FILE, &bytes).is_ok();
                (f, kept)
            })
            .collect();
        let mut b = lock(shared);
        for (folder, kept) in done {
            b.plugins.tool_failed.retain(|f| *f != folder);
            if !kept && b.plugins.tool_folders.contains(&folder) {
                b.plugins.tool_failed.push(folder);
            }
        }
    }

    /// What the Dereth client is offered when the launcher starts it: the plugins in the folders
    /// on this computer and the installed plugins, a program's new files put in place first where
    /// they waited for it to end.
    fn offered_plugins(&mut self) -> Vec<PathBuf> {
        self.plugins.finish_waiting();
        self.plugins.offered_packages()
    }

    /// Every password this launcher stored. The secret store cannot be listed by prefix, so it goes
    /// account by account, which is every entry the launcher can have written.
    pub fn forget_all_passwords(&mut self) {
        let targets: Vec<String> = self
            .state
            .accounts
            .iter()
            .map(|a| target(&a.world_slug, &a.username))
            .collect();
        for t in targets {
            self.forget_secret(&t);
        }
        for a in &mut self.state.accounts {
            a.remember = false;
        }
        self.save();
        self.say("Every remembered password is forgotten.", false);
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the desktop launcher's backend: worlds, their status, the list, PLAY).
    use super::*;
    use dereth_launch::plugins as launcher_plugins;
    use dereth_launch::serverlist;
    use dereth_launch::testing::{write_auberean_set, write_dat_set};
    use dereth_launch::vault::MemoryVault;
    use dereth_launch::world::{Emulator, Endpoint, Told};
    use dereth_launch::Iterations;

    /// A folder in the temporary directory, made anew and removed with everything in it when
    /// dropped, even by a test that fails.
    struct Scratch(PathBuf);

    impl std::ops::Deref for Scratch {
        type Target = PathBuf;
        fn deref(&self) -> &PathBuf {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tmp(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!("dereth-tauri-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Scratch(d)
    }

    /// A launcher that doesn't list the worlds it knows of its own: these tests read the list
    /// whole, and those worlds are real servers.
    fn without_built_in_worlds(mut b: Backend) -> Backend {
        b.state.hide_built_in_worlds = true;
        b
    }

    /// A state folder, and a "Dereth client" with an end-of-retail set beside it. On a Unix system
    /// the client is a script that records how it was started.
    fn backend(name: &str) -> (Backend, Scratch) {
        let dir = tmp(name);
        let client = dir.join("client");
        write_dat_set(&client, Iterations::END_OF_RETAIL);
        let exe = client.join("dereth-client");
        std::fs::write(
            &exe,
            "#!/bin/sh\necho \"$@\" > \"$(dirname \"$0\")/args.txt\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut b = Backend::new(
            Folders::single(dir.join("state")),
            Vec::new(),
            Some(exe),
            Box::new(MemoryVault::default()),
            "memory",
            Some(dir.join("settings").join("UserPreferences.ini")),
        )
        .with_client_settings(Some(dir.join("settings")));
        // These tests never reach a real server, and a world the launcher knows of its own is one.
        b.state.hide_built_in_worlds = true;
        let mut w = World::new("eulmore", "Eulmore");
        w.emulator = Emulator::Empyrean;
        w.state = WorldState::Online;
        w.endpoint = Some(Endpoint {
            address: "127.0.0.1".into(),
            port: 9000,
            transport: None,
        });
        w.dats.expected = Some(Iterations::END_OF_RETAIL);
        *b.list.worlds_mut() = vec![w];
        (b, dir)
    }

    fn choice(password: Option<&str>) -> Choice {
        Choice {
            world_slug: "eulmore".into(),
            account: "player".into(),
            password: password.map(Into::into),
            remember: true,
            client: ClientKind::Dereth,
            dat_set_id: Some("eor".into()),
            classic_set_id: None,
        }
    }

    /// A secret store that keeps nothing, as a Linux desktop's with no keyring.
    #[derive(Debug)]
    struct NoKeyring;

    impl Vault for NoKeyring {
        fn get(&self, _: &str) -> Result<Option<String>, dereth_launch::vault::VaultError> {
            Err(dereth_launch::vault::VaultError("no keyring".into()))
        }
        fn set(
            &mut self,
            _: &str,
            _: &str,
            _: &str,
        ) -> Result<(), dereth_launch::vault::VaultError> {
            Err(dereth_launch::vault::VaultError("no keyring".into()))
        }
        fn delete(&mut self, _: &str) -> Result<(), dereth_launch::vault::VaultError> {
            Err(dereth_launch::vault::VaultError("no keyring".into()))
        }
        fn list(&self, _: &str) -> Result<Vec<String>, dereth_launch::vault::VaultError> {
            Ok(Vec::new())
        }
    }

    /// An account's password is the player's in both realms: the one typed, else the one kept, else
    /// none (and the player is asked); kept after a launch only when the player asked, however the
    /// account's name was typed.
    #[test]
    fn a_password_is_typed_or_kept_and_kept_only_when_asked() {
        let (mut b, _dir) = backend("password");
        assert_eq!(b.password_for("shardfall", "player", None), None);
        assert_eq!(b.password_for("shardfall", "player", Some("")), None);
        assert_eq!(
            b.password_for("shardfall", "player", Some("hunter2"))
                .as_deref(),
            Some("hunter2")
        );
        b.keep_password("shardfall", "player", "hunter2", false);
        assert!(!b.has_password("shardfall", "player"));
        b.keep_password("shardfall", "Player", "hunter2", true);
        assert!(b.has_password("shardfall", "player"));
        assert_eq!(
            b.password_for("shardfall", "player", None).as_deref(),
            Some("hunter2")
        );
        assert_eq!(
            b.password_for("shardfall", "player", Some("other"))
                .as_deref(),
            Some("other"),
            "the one typed wins"
        );
        b.keep_password("shardfall", "player", "hunter2", false);
        assert_eq!(b.kept_password("shardfall", "player"), None);
    }

    /// With no secret store, a password an earlier launcher made up for an Asheron's Call 2 account
    /// and kept in its own data folder still plays the account, shows as saved and can be read,
    /// and is forgotten with the account.
    #[test]
    fn with_no_keyring_a_password_an_earlier_launcher_made_up_still_plays() {
        let dir = tmp("no-keyring");
        let mut b = Backend::new(
            Folders::single(dir.join("state")),
            Vec::new(),
            None,
            Box::new(NoKeyring),
            "nothing",
            None,
        );
        let file = b.folders.data.join(SECRETS_FILE);
        SecretFile::new(&file)
            .set(&target("shardfall", "player"), "player", "made-up")
            .unwrap();
        assert!(b.has_password("shardfall", "Player"));
        assert_eq!(
            b.kept_password("shardfall", "player").as_deref(),
            Some("made-up")
        );
        assert_eq!(
            b.password_for("shardfall", "player", None).as_deref(),
            Some("made-up")
        );
        b.forget_account("shardfall", "player");
        assert!(!file.exists(), "forgotten with the account");
        assert_eq!(b.password_for("shardfall", "player", None), None);
    }

    /// The last thing a client said: its last error line, else its last line but a hint about
    /// backtraces, without its terminal colors.
    #[test]
    fn the_last_thing_a_client_said_is_its_error_line_else_its_last_line() {
        let usage = "auberean: You must specify a host name\n\nusage: auberean --host <name> ...\n";
        assert_eq!(
            last_said(usage).as_deref(),
            Some("You must specify a host name")
        );
        let panicked = "\u{1b}[32m INFO\u{1b}[0m settings\nthread 'main' panicked at src/main.rs:9:5:\nno adapter\nnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n";
        assert_eq!(last_said(panicked).as_deref(), Some("no adapter"));
        assert_eq!(
            last_said("\u{1b}[31mERROR\u{1b}[0m the device was lost\n").as_deref(),
            Some("ERROR the device was lost")
        );
        assert_eq!(last_said("\n  \n"), None);
    }

    /// A process that ends at once with an error.
    fn a_failing_process() -> Child {
        let mut cmd = if cfg!(windows) {
            let mut c = crate::spawn::command("cmd");
            c.args(["/C", "exit 1"]);
            c
        } else {
            crate::spawn::command("false")
        };
        cmd.spawn().unwrap()
    }

    /// A client the launcher keeps the words of that stops with an error as it starts has the
    /// page say so, with the last thing it said; one that ends well, or whose words it does not
    /// keep, has nothing said.
    #[test]
    fn a_client_that_stops_at_once_has_the_page_say_why() {
        let (mut b, dir) = backend("quick-exit");
        let world = b.world("eulmore").unwrap();
        let ac2 = Choice {
            client: ClientKind::Auberean,
            ..choice(None)
        };
        let log = dir.join("auberean-player.log");
        std::fs::write(
            &log,
            "auberean: You must specify a host name\n\nusage: auberean ...\n",
        )
        .unwrap();
        let ended = |b: &mut Backend| {
            let until = Instant::now() + Duration::from_secs(30);
            while !b.running.is_empty() && Instant::now() < until {
                b.poll_running();
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(b.running.is_empty());
        };
        b.launched(&world, &choice(None), a_failing_process(), true, None);
        b.launched(&world, &ac2, a_process(), true, Some(log.clone()));
        ended(&mut b);
        assert!(
            b.message.is_none(),
            "{:?}",
            b.message.as_ref().map(|m| &m.text)
        );
        b.launched(&world, &ac2, a_failing_process(), true, Some(log.clone()));
        ended(&mut b);
        let said = b.message.take().expect("said");
        assert!(said.error);
        assert_eq!(
            said.text,
            "Auberean stopped at once: You must specify a host name"
        );
        std::fs::write(&log, "").unwrap();
        b.launched(&world, &ac2, a_failing_process(), true, Some(log.clone()));
        ended(&mut b);
        let said = b.message.take().expect("said");
        assert!(
            said.text
                .starts_with("Auberean stopped at once. Its log is "),
            "{}",
            said.text
        );
    }

    /// A state file with parts that do not read starts the launcher with the rest of it, the page
    /// saying in words which were reset; what did read is kept from then on, so the next start
    /// reads it whole and says nothing. A file that is not a state at all says everything was.
    #[test]
    fn a_state_with_parts_that_do_not_read_says_which_were_reset() {
        let dir = tmp("state-partly");
        let state = dir.join("state");
        std::fs::create_dir_all(&state).unwrap();
        let file = state.join(dereth_launch::state::STATE_FILE);
        std::fs::write(
            &file,
            r#"{"schema":1,"accounts":[{"world_slug":"eulmore","username":"player"}],
               "recent":"not a list","settings":{"auto_update":"maybe","discord_presence":false}}"#,
        )
        .unwrap();
        let open = || {
            Backend::new(
                Folders::single(&state),
                Vec::new(),
                None,
                Box::new(MemoryVault::default()),
                "memory",
                None,
            )
        };
        let b = open();
        let said = b.message.as_ref().expect("said");
        assert!(said.error);
        assert_eq!(
            said.text,
            "Some saved settings couldn't be read and were reset: your recent games, your settings."
        );
        assert_eq!(b.state.accounts[0].username, "player", "the rest kept");
        assert!(state.join("launcher-state.json.bad").is_file());
        let again = open();
        assert!(again.message.is_none());
        assert_eq!(again.state.accounts[0].username, "player");

        std::fs::write(&file, "not a state").unwrap();
        let b = open();
        assert_eq!(
            b.message.as_ref().map(|m| m.text.as_str()),
            Some("Your saved settings couldn't be read and were reset.")
        );
    }

    /// A world added for Auberean under an older name, `custom-<n>`, is given one of its own at
    /// start, and its saved passwords (in the store and in the launcher's own file) and its hosted
    /// world's link go with it.
    #[test]
    fn a_world_of_auberean_s_renamed_at_start_keeps_its_passwords_and_its_hosted_world() {
        let dir = tmp("auberean-rename");
        let state = dir.join("state");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(
            state.join(dereth_launch::state::STATE_FILE),
            r#"{"schema":1,
               "custom_worlds":[{"slug":"custom-1","name":"Trial","host":"127.0.0.1","port":9200,
                                 "emulator":"yalain","game":"auberean"}],
               "accounts":[{"world_slug":"custom-1","username":"trialist","remember":true},
                           {"world_slug":"custom-1","username":"alt","remember":true}],
               "recent":[{"world_slug":"custom-1","account":"trialist","client":"auberean","last_played":5}]}"#,
        )
        .unwrap();
        std::fs::write(state.join("host-worlds.json"), r#"{"custom-1":"host-1"}"#).unwrap();
        let mut vault = MemoryVault::default();
        vault
            .set(&target("custom-1", "trialist"), "trialist", "typed")
            .unwrap();
        SecretFile::new(state.join(SECRETS_FILE))
            .set(&target("custom-1", "alt"), "alt", "made-up")
            .unwrap();
        let b = Backend::new(
            Folders::single(&state),
            Vec::new(),
            None,
            Box::new(vault),
            "memory",
            None,
        );
        assert_eq!(b.state.custom_worlds[0].slug, "auberean-1");
        assert_eq!(b.state.recent[0].world_slug, "auberean-1");
        assert_eq!(
            b.kept_password("auberean-1", "trialist").as_deref(),
            Some("typed")
        );
        assert_eq!(
            b.kept_password("auberean-1", "alt").as_deref(),
            Some("made-up")
        );
        assert_eq!(b.kept_password("custom-1", "trialist"), None);
        assert_eq!(b.kept_password("custom-1", "alt"), None);
        let links = std::fs::read_to_string(state.join("host-worlds.json")).unwrap();
        assert_eq!(links, r#"{"auberean-1":"host-1"}"#);
        let file = std::fs::read_to_string(state.join(dereth_launch::state::STATE_FILE)).unwrap();
        assert!(
            !file.contains("custom-1") && !file.contains("auberean"),
            "{file}"
        );
    }

    /// A process that ends at once, standing in for a client the launcher started.
    fn a_process() -> Child {
        let mut cmd = if cfg!(windows) {
            let mut c = crate::spawn::command("cmd");
            c.args(["/C", "exit"]);
            c
        } else {
            crate::spawn::command("true")
        };
        cmd.spawn().unwrap()
    }

    /// A Yalain world the launcher hosts goes on the realm's list as Yalain's, of Asheron's Call 2,
    /// at the address it listens on.
    #[test]
    fn a_hosted_yalain_world_is_listed_as_yalain_s() {
        let (mut b, dir) = backend("yalain-host");
        let host = dir.join("host-1");
        std::fs::create_dir_all(&host).unwrap();
        let definition = crate::host_runtime::Definition {
            id: "host-1".into(),
            version: "0.1.0".into(),
            program: dir.join("yalain.exe"),
            wrapper: dir.join("dereth-host.exe"),
            checkout: false,
            game: Game::Auberean,
        };
        crate::host_runtime::write_json(&host.join("host.json"), &definition).unwrap();
        let settings = crate::host_config::Settings {
            name: "Dawnsong".into(),
            dats: dir.join("ac2"),
            bind: "127.0.0.1".into(),
            port: 9200,
            accounts: true,
            ..crate::host_config::Settings::default()
        };
        crate::host_yalain::write(&host, &settings).unwrap();
        let slug = b.open_host_world(&host).unwrap();
        let world = b.world(&slug).unwrap();
        assert_eq!(
            (world.emulator, world.game),
            (Emulator::Yalain, Game::Auberean)
        );
        assert_eq!(
            world.endpoint.map(|e| (e.address, e.port)),
            Some(("127.0.0.1".into(), 9200))
        );
    }

    /// A Dereth world the launcher hosts plays the era its settings give, shown while it is
    /// stopped and says nothing (a New Dereth world as New Dereth, not unknown), and the one a
    /// save of its settings gives after.
    #[test]
    fn a_hosted_worlds_era_is_its_settings_while_it_says_none() {
        let (mut b, _dir) = backend("hosted-era");
        let data = b.folders.data.clone();
        let host = data.join("hosts").join("host-2");
        std::fs::create_dir_all(&host).unwrap();
        let definition = crate::host_runtime::Definition {
            id: "host-2".into(),
            version: "0.3.9".into(),
            program: data.join("empyrean-server"),
            wrapper: data.join("dereth-host"),
            checkout: false,
            game: Game::Dereth,
        };
        crate::host_runtime::write_json(&host.join("host.json"), &definition).unwrap();
        let settings = |era: &str| crate::host_config::Settings {
            name: "Emergence".into(),
            dats: data.join("dats"),
            bind: "127.0.0.1".into(),
            port: 9300,
            accounts: true,
            era: era.into(),
            ..crate::host_config::Settings::default()
        };
        let write = |s: &crate::host_config::Settings| {
            std::fs::write(host.join("empyrean.toml"), s.update_config("").unwrap()).unwrap();
        };
        write(&settings("newdereth"));
        let slug = b.open_host_world(&host).unwrap();
        let w = b.world(&slug).unwrap();
        assert_eq!(
            (w.era.as_deref(), w.era_state),
            (Some("newdereth"), dereth_launch::world::EraState::Known),
            "stopped, it is the New Dereth its settings give"
        );
        write(&settings("eor"));
        b.hosted_eras_changed();
        assert_eq!(b.world(&slug).unwrap().era.as_deref(), Some("eor"));
    }

    /// An Empyrean world the launcher hosts, in the backend's data folder, as Host a world makes
    /// it, added to the list: its folder and its slug.
    fn hosted_empyrean(b: &mut Backend, era: &str) -> (PathBuf, String) {
        let data = b.folders.data.clone();
        let host = data.join("hosts").join("host-3");
        std::fs::create_dir_all(&host).unwrap();
        let definition = crate::host_runtime::Definition {
            id: "host-3".into(),
            version: "0.3.9".into(),
            program: data.join("empyrean-server"),
            wrapper: data.join("dereth-host"),
            checkout: false,
            game: Game::Dereth,
        };
        crate::host_runtime::write_json(&host.join("host.json"), &definition).unwrap();
        let settings = crate::host_config::Settings {
            name: "Emergence".into(),
            dats: data.join("dats"),
            bind: "127.0.0.1".into(),
            port: 9400,
            era: era.into(),
            ..crate::host_config::Settings::default()
        };
        std::fs::write(
            host.join("empyrean.toml"),
            settings.update_config("").unwrap(),
        )
        .unwrap();
        let slug = b.open_host_world(&host).unwrap();
        (host, slug)
    }

    /// The supervisor of a hosted world says `phase`, with `players` on it; while it runs it holds
    /// the world's lock, which the guard returned keeps.
    fn supervisor_says(host: &Path, phase: &str, players: Option<u64>) -> Option<std::fs::File> {
        let guard = matches!(phase, "starting" | "running" | "stopping").then(|| {
            let guard = std::fs::File::create(host.join("run.lock")).unwrap();
            guard.lock().unwrap();
            guard
        });
        crate::host_runtime::write_json(
            &host.join("status.json"),
            &crate::host_runtime::Status {
                phase: phase.into(),
                players,
                ..Default::default()
            },
        )
        .unwrap();
        guard
    }

    /// A world the launcher hosts is up or down as its supervisor says, with no answer to the
    /// status ping: online while it runs, with the players it counts, starting while it starts,
    /// offline once it stops or fails. Its rules and era are its settings', the era marked as the
    /// host's, never unknown or assumed.
    #[test]
    fn a_hosted_world_shows_its_supervisors_status_and_its_settings_rules_and_era() {
        let (mut b, _dir) = backend("hosted-status");
        let (host, slug) = hosted_empyrean(&mut b, "infiltration");
        let shown = |b: &Backend| {
            let w = b.world(&slug).unwrap();
            (w.state, w.players, w.host_phase)
        };

        // Never started: stopped.
        b.refresh_hosted();
        assert_eq!(
            shown(&b),
            (WorldState::Offline, None, Some("stopped".into()))
        );
        let w = b.world(&slug).unwrap();
        assert_eq!(
            (w.ruleset.as_deref(), w.rules.as_deref()),
            (Some("PvE"), Some("pve")),
            "an Empyrean world's settings never turn player killing on"
        );
        assert_eq!(
            (w.era.as_deref(), w.era_source, w.era_state),
            (Some("infiltration"), Some(Told::Host), EraState::Known)
        );

        let starting = supervisor_says(&host, "starting", None);
        b.refresh_hosted();
        assert_eq!(
            shown(&b),
            (WorldState::Starting, None, Some("starting".into()))
        );
        drop(starting);

        let running = supervisor_says(&host, "running", Some(3));
        b.refresh_hosted();
        assert!(!b.live.contains_key(&slug), "no ping answered");
        assert_eq!(
            shown(&b),
            (WorldState::Online, Some(3), Some("running".into()))
        );

        // Stopped, its last count goes with it.
        drop(running);
        supervisor_says(&host, "stopped", Some(3));
        b.refresh_hosted();
        assert_eq!(
            shown(&b),
            (WorldState::Offline, None, Some("stopped".into()))
        );

        // A supervisor that ended without stopping it: failed, offline.
        drop(supervisor_says(&host, "running", Some(3)));
        b.refresh_hosted();
        assert_eq!(
            shown(&b),
            (WorldState::Offline, None, Some("failed".into()))
        );
    }

    /// A hosted world that answers the status ping is still up or down as its supervisor says;
    /// the answer gives it its players, its version and its era, which is then the world's own.
    /// While it runs and has not answered, it is asked.
    #[test]
    fn a_hosted_worlds_ping_answer_adds_its_players_version_and_era() {
        let (mut b, _dir) = backend("hosted-ping");
        let (host, slug) = hosted_empyrean(&mut b, "eor");
        b.refresh_hosted();
        assert!(!b.pings_due().contains(&slug), "stopped: not asked");

        let _running = supervisor_says(&host, "running", Some(1));
        b.refresh_hosted();
        assert!(b.pings_due().contains(&slug), "running: asked");

        b.live.insert(
            slug.clone(),
            LiveStatus {
                state: WorldState::Starting,
                players: Some(4),
                version: Some("0.4.0".into()),
                era: Some("eor".into()),
                software: Some("Empyrean".into()),
                ..LiveStatus::default()
            },
        );
        let w = b.world(&slug).unwrap();
        assert_eq!(
            (w.state, w.players, w.emulator_version.as_deref()),
            (WorldState::Online, Some(4), Some("0.4.0"))
        );
        assert_eq!(
            (w.era.as_deref(), w.era_source),
            (Some("eor"), Some(Told::World))
        );
        assert_eq!(w.ruleset.as_deref(), Some("PvE"));
    }

    /// A hosted world on a month of the game shows it while it is stopped and says nothing; once it
    /// says an era of its own, what it says is shown.
    #[test]
    fn a_hosted_worlds_month_is_shown_while_it_says_none() {
        use dereth_launch::world::Month;
        let (mut b, _dir) = backend("hosted-month");
        let (host, slug) = hosted_empyrean(&mut b, "eor");
        b.refresh_hosted();
        assert_eq!(b.world(&slug).unwrap().month, None);
        let may = Month::of("2014-05-may-patch", "May Patch", "2014-05-08");
        crate::host_world::save(
            &host,
            &crate::host_world::Record {
                named: may.clone(),
                ..Default::default()
            },
        )
        .unwrap();
        b.refresh_hosted();
        let w = b.world(&slug).unwrap();
        assert_eq!((w.month, w.era_source), (may, Some(Told::Host)));

        let _running = supervisor_says(&host, "running", None);
        let june = Month::of(
            "2001-06-chains-of-command",
            "Chains of Command",
            "2001-06-19",
        );
        b.live.insert(
            slug.clone(),
            LiveStatus {
                state: WorldState::Online,
                era: Some("launch".into()),
                month: june.clone(),
                ..LiveStatus::default()
            },
        );
        b.refresh_hosted();
        let w = b.world(&slug).unwrap();
        assert_eq!((w.month, w.era_source), (june, Some(Told::World)));
    }

    /// A launch of an Asheron's Call 2 world is kept as any launch is: the account for the world,
    /// what was played there last, the combination first on Play, and the running game, which
    /// Discord shows as that game's.
    #[test]
    fn an_asheron_s_call_2_launch_keeps_the_account_the_combination_and_the_running_game() {
        let (mut b, _dir) = backend("ac2-launched");
        let slug = b
            .add_custom_world(&NewServer {
                name: "Dawnsong".into(),
                host: "127.0.0.1".into(),
                port: "9200".into(),
                game: Game::Auberean,
                ..NewServer::default()
            })
            .unwrap();
        let world = b.world(&slug).unwrap();
        let view = b.world_view(&slug).unwrap();
        assert!(
            view.clients.is_empty() && view.dat_sets.is_empty(),
            "the realm's own clients"
        );
        let choice = Choice {
            world_slug: slug.clone(),
            account: "player".into(),
            password: None,
            remember: true,
            client: ClientKind::Retail,
            dat_set_id: None,
            classic_set_id: None,
        };
        let out = b.launched(&world, &choice, a_process(), true, None);
        assert!(matches!(out, LaunchOutcome::Launched { .. }));
        assert!(b.state.account(&slug, "player").is_some());
        let recent = &b.state.recent[0];
        assert_eq!(
            (
                recent.world_slug.as_str(),
                recent.account.as_str(),
                recent.client
            ),
            (slug.as_str(), "player", ClientKind::Retail)
        );
        assert_eq!(b.state.world_prefs[&slug].client, Some(ClientKind::Retail));
        assert_eq!(
            b.presence().unwrap().state,
            "Retail client · Asheron's Call 2"
        );
        // And the world's page offers that client again, as the backend says.
        assert_eq!(
            b.world_view(&slug).unwrap().default_client,
            Some(ClientKind::Retail)
        );
    }

    /// The list and the worlds' status documents are read over HTTPS only, except from this
    /// machine itself, where a hub or world run for testing serves plain HTTP; an address that
    /// only looks like this machine is refused.
    #[test]
    fn plain_http_is_read_only_from_this_machine() {
        for here in [
            "http://127.0.0.1:8102/v1/servers",
            "http://localhost/v1/servers",
            "HTTP://LocalHost:9000",
            "http://[::1]:8102/v1/servers?limit=100",
        ] {
            assert!(plain_http_to_loopback(here), "{here}");
        }
        for elsewhere in [
            "http://hub.dereth.network/v1/servers",
            "http://127.0.0.1.example.org/v1/servers",
            "http://localhost.example.org/",
            "http://user@127.0.0.1/",
            "http://example.org/?127.0.0.1",
            "http://[::1].example.org/",
            "http://10.0.0.1/",
            "ftp://127.0.0.1/",
            "https://127.0.0.1/",
        ] {
            assert!(!plain_http_to_loopback(elsewhere), "{elsewhere}");
        }
        let refused = http_get("http://hub.dereth.network/v1/servers").unwrap_err();
        assert!(refused.contains("only https"), "{refused}");
    }

    #[test]
    fn the_dereth_client_and_the_set_beside_it_are_found_without_first_run() {
        let (b, _dir) = backend("found");
        let s = b.snapshot();
        assert_eq!(
            s.dereth.as_ref().map(|d| d.exe.as_str()),
            Some("dereth-client")
        );
        assert!(s.state.shared_set().is_some());
        assert!(s.state.retail.is_none());
        let v = b.world_view("eulmore").unwrap();
        assert_eq!(v.default_client, Some(ClientKind::Dereth));
        assert_eq!(
            v.clients.len(),
            1,
            "no retail client until the player adds one"
        );
        assert_eq!(v.dat_sets.len(), 1);
    }

    /// The plugins' downloads, served from memory: each address's bytes, and every address asked.
    struct Served {
        files: HashMap<String, Vec<u8>>,
        asked: Mutex<Vec<String>>,
    }

    impl Served {
        fn new(files: &[(&str, Vec<u8>)]) -> Self {
            Self {
                files: files
                    .iter()
                    .map(|(u, b)| ((*u).to_owned(), b.clone()))
                    .collect(),
                asked: Mutex::new(Vec::new()),
            }
        }

        fn fetch(&self, url: &str, limit: usize) -> Result<Vec<u8>, String> {
            self.asked.lock().unwrap().push(url.to_owned());
            let bytes = self
                .files
                .get(url)
                .cloned()
                .ok_or_else(|| format!("{url} was not found (404)"))?;
            if bytes.len() > limit {
                return Err(format!("{url} is larger than its source says"));
            }
            Ok(bytes)
        }
    }

    const ZIP_AT: &str = "https://plugins.dereth.network/";

    /// Plugins are on with no switch: a new launcher's page has its Plugins section, which shows
    /// what is installed, and the client is offered every plugin installed, with nothing more to
    /// turn on.
    #[test]
    fn the_plugins_section_is_there_and_the_client_is_offered_the_installed_plugins() {
        use dereth_launch::testing::{plugin_list, plugin_zip};
        let (mut b, _dir) = backend("plugins-on");
        let id = "network.dereth.counter";
        let zip = plugin_zip(id, "1.0.0", "0.1", "");
        assert!(b.snapshot().plugins.installed.is_empty());
        assert!(b.offered_plugins().is_empty(), "nothing installed yet");
        b.plugins
            .record_read(launcher_plugins::FIRST_PARTY, Ok(plugin_list(&[&zip])), 1)
            .unwrap();
        b.plugins
            .install(launcher_plugins::FIRST_PARTY, id, &zip)
            .unwrap();

        let view = b.snapshot().plugins;
        assert_eq!(view.installed.len(), 1);
        assert_eq!(b.offered_plugins(), b.plugins.offered_packages());
        assert_eq!(b.offered_plugins().len(), 1);
        b.remove_plugin(id).expect("removed");
        assert!(b.offered_plugins().is_empty());
    }

    /// Every file under `dir`, by its `/`-separated path there, and its bytes.
    fn files_under(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
        let mut out = std::collections::BTreeMap::new();
        let mut stack = vec![PathBuf::new()];
        while let Some(rel) = stack.pop() {
            for entry in std::fs::read_dir(dir.join(&rel)).unwrap() {
                let entry = entry.unwrap();
                let path = rel.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    stack.push(path);
                } else {
                    let key = path
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/");
                    out.insert(key, std::fs::read(dir.join(&path)).unwrap());
                }
            }
        }
        out
    }

    /// The Plugins page's Make Your Own writes what `dereth-plugin new <folder> --name <name> --github
    /// <username>/<repo>` of the same Dereth release writes, byte for byte, and says what it says, and
    /// the workflows install that release's tool. It writes a whole repository only into an empty
    /// folder.
    #[test]
    fn creating_a_plugin_writes_what_the_authors_tool_writes_and_only_into_an_empty_folder() {
        let (_b, dir) = backend("plugin-create");
        let version = dereth_at_build();

        let made = dir.join("made");
        let said = format!(
            "Added xp-tracker/ to plugin repository at {}.",
            made.display()
        );
        assert_eq!(
            create_plugin(&made, "XP Tracker", Some(" Someone/xp-tracker "), version),
            Ok(MadePlugin {
                folder: made.clone(),
                plugin: "xp-tracker".into(),
                said,
            })
        );
        // The author's tool fills the template with its own version; its `new` with these words is
        // this.
        let by_tool = dir.join("by-tool");
        dereth_plugin_template::new(
            &by_tool,
            &dereth_plugin_template::Options {
                id: None,
                name: Some("XP Tracker"),
                github: Some("Someone/xp-tracker"),
                dereth: version,
            },
        )
        .unwrap();
        let written = files_under(&made);
        assert_eq!(written, files_under(&by_tool));
        assert!(
            written.contains_key("xp-tracker/plugin.toml"),
            "{written:?}"
        );
        for workflow in ["check.yml", "release.yml"] {
            let text = String::from_utf8_lossy(&written[&format!(".github/workflows/{workflow}")])
                .into_owned();
            assert!(text.contains(&format!("DERETH: '{version}'")), "{text}");
        }
        let manifest = String::from_utf8_lossy(&written["xp-tracker/plugin.toml"]).into_owned();
        assert!(
            manifest.contains("id = \"io.github.someone.xp-tracker\""),
            "{manifest}"
        );

        // Without a repository it is the template's placeholders for one.
        let bare = dir.join("bare");
        create_plugin(&bare, "XP Tracker", Some(""), version).unwrap();
        let manifest = std::fs::read_to_string(bare.join("xp-tracker/plugin.toml")).unwrap();
        assert!(
            manifest.contains("id = \"example.xp-tracker\""),
            "{manifest}"
        );

        // A folder that holds anything is left as it is.
        let held = dir.join("held");
        std::fs::create_dir_all(&held).unwrap();
        std::fs::write(held.join("notes.txt"), "mine").unwrap();
        assert_eq!(
            create_plugin(&held, "XP Tracker", None, version),
            Err("Choose an empty folder or a plugin repository.".to_owned())
        );
        assert_eq!(files_under(&held).len(), 1);

        // The name and the repository are checked before the player is asked for a folder.
        assert!(check_new_plugin("XP Tracker", Some("Someone/xp")).is_ok());
        assert_eq!(
            check_new_plugin(" ", None),
            Err("Give the plugin a name.".to_owned())
        );
        assert_eq!(
            check_new_plugin("123", None),
            Err("Start the name with a letter.".to_owned())
        );
        assert_eq!(
            check_new_plugin("XP", Some("someone")),
            Err("Give the GitHub repository as username/repo.".to_owned())
        );
    }

    /// A new plugin's workflows install the tool the player has, whose Dereth release isn't the
    /// launcher's; with no tool that answers, the Dereth release the launcher was built with.
    #[cfg(unix)]
    #[test]
    fn a_new_plugin_names_the_dereth_release_of_the_tool_that_came_with_the_client() {
        use std::os::unix::fs::PermissionsExt;
        let (_b, dir) = backend("plugin-release");
        let tool = dir.join("dereth-plugin");
        let script = |text: &str| {
            std::fs::write(&tool, text).unwrap();
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        script("#!/bin/sh\necho 'dereth-plugin 9.8.7'\necho 'commit: x'\n");
        assert_eq!(dereth_release(Some(&tool)), "9.8.7");
        script("#!/bin/sh\nexit 1\n");
        assert_eq!(dereth_release(Some(&tool)), dereth_at_build());
        assert_eq!(dereth_release(None), dereth_at_build());
        assert_ne!(dereth_at_build(), "");
        assert_eq!(tool_says("dereth-plugin 0.4.9\ncommit: x"), Some("0.4.9"));
        assert_eq!(tool_says("something else 0.4.9"), None);
    }

    /// A client's update removes the version it replaces, and the tool beside it: the launcher
    /// moves to the tool beside the new one.
    #[test]
    fn a_new_client_brings_its_tool_in_place_of_the_one_it_replaced() {
        let (mut b, dir) = backend("plugin-tool-moves");
        let new = dir.join("new");
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join(dereth_launch::plugins::TOOL_FILE), b"tool").unwrap();
        let exe = new.join(if cfg!(windows) {
            "dereth-client.exe"
        } else {
            "dereth-client"
        });
        std::fs::write(&exe, b"client").unwrap();
        b.tool = Some(dir.join("old").join(dereth_launch::plugins::TOOL_FILE));
        b.use_dereth_client(&exe, None);
        assert_eq!(b.tool, Some(new.join(dereth_launch::plugins::TOOL_FILE)));
    }

    /// Make Your Own in a folder that is a plugin repository already adds only the new plugin's folder,
    /// as the author's tool's `new` does there, byte for byte, and says what it says. A folder
    /// name or an id the repository has is refused in the page's words, and nothing is written.
    #[test]
    fn building_into_a_plugin_repository_adds_only_the_plugins_folder_as_the_tool_does() {
        let (_b, dir) = backend("plugin-add");
        let version = dereth_at_build();
        let options = |name| dereth_plugin_template::Options {
            id: None,
            name: Some(name),
            github: Some("Someone/plugins"),
            dereth: version,
        };
        let (here, by_tool) = (dir.join("here"), dir.join("by-tool"));
        create_plugin(&here, "XP Tracker", Some("Someone/plugins"), version).unwrap();
        dereth_plugin_template::new(&by_tool, &options("XP Tracker")).unwrap();
        let before = files_under(&here);

        let added = create_plugin(&here, "Loot Helper", Some("Someone/plugins"), version).unwrap();
        let tool = dereth_plugin_template::new(&by_tool, &options("Loot Helper")).unwrap();
        assert_eq!(files_under(&here), files_under(&by_tool));
        let mut new_files: Vec<String> = files_under(&here)
            .into_keys()
            .filter(|k| !before.contains_key(k))
            .collect();
        new_files.sort();
        assert_eq!(
            new_files,
            [
                "loot-helper/CHANGES.md",
                "loot-helper/main.lua",
                "loot-helper/plugin.toml"
            ]
        );
        assert!(files_under(&here)
            .iter()
            .filter(|(k, _)| before.contains_key(*k))
            .all(|(k, v)| &before[k] == v));
        assert_eq!(added.plugin, "loot-helper");
        assert_eq!(added.said, tool.said(&here));
        assert_eq!(
            added.said,
            format!(
                "Added loot-helper/ to plugin repository at {}.",
                here.display()
            )
        );

        let now = files_under(&here);
        assert_eq!(
            create_plugin(&here, "Loot Helper", None, version),
            Err(
                "The repository has a loot-helper folder already. Give the plugin another name."
                    .to_owned()
            )
        );
        std::fs::rename(here.join("loot-helper"), here.join("loot")).unwrap();
        assert_eq!(
            create_plugin(&here, "Loot Helper", Some("Someone/plugins"), version),
            Err("A plugin in the repository is io.github.someone.loot-helper already.".to_owned())
        );
        std::fs::rename(here.join("loot"), here.join("loot-helper")).unwrap();
        assert_eq!(
            create_plugin(&here.join("xp-tracker"), "Nested", None, version),
            Err("That is a plugin's own folder. Choose its repository.".to_owned())
        );
        assert_eq!(files_under(&here), now, "nothing is written when refused");
    }

    /// The Plugins page's flow over a fake network: Dereth's own source is read, a plugin is
    /// installed from it, another source is added and read at once, and a check for
    /// updates applies Dereth's own plugin's update on its own while one that asks for more waits.
    /// An art pack is fetched into its own file and checked, and the client is given the packs
    /// that are on, in their order. An installed pack updates on its own only while the Library's
    /// setting to update components is on; off, the update waits for the player.
    /// The AC2 look builds through the art tool beside the client, from the install the player
    /// chose, with the parts and creatures ticked; joins the art packs on this computer; and is
    /// built again, in the same place in the stack, only when the tool comes with a newer table.
    #[test]
    fn the_ac2_look_builds_joins_the_art_packs_and_is_built_again_when_a_table_is_newer() {
        use dereth_launch::ac2_look::{Built, FILE, FOLDER};
        use std::sync::atomic::{AtomicU32, Ordering};
        let (b, dir) = backend("ac2-look");
        let shared: Shared = Arc::new(Mutex::new(b));
        // Before the tool is there, nothing builds.
        let never: &crate::ac2_look::RunTool<'_> = &|_, _, _| Err("not run".into());
        assert_eq!(
            Backend::build_ac2_look(&shared, never),
            Err("This Dereth has no art tool beside it.".into())
        );
        let tool = dir.join("client").join(format!(
            "{}{}",
            dereth_launch::ac2_look::PROGRAM,
            std::env::consts::EXE_SUFFIX
        ));
        std::fs::write(&tool, b"a stand-in").unwrap();
        let ac2 = dir.join("ac2");
        write_auberean_set(&ac2, dereth_launch::auberean::END_OF_RETAIL);
        let said = lock(&shared).set_ac2_look_folder(&ac2).unwrap();
        assert!(said.contains("built from"), "{said}");
        lock(&shared).set_ac2_look_part("rocks", false).unwrap();
        assert!(lock(&shared).set_ac2_look_part("dungeons", true).is_err());
        let creatures = dereth_launch::ac2_look::every_creature();
        assert!(lock(&shared)
            .snapshot()
            .ac2_look
            .creatures
            .iter()
            .all(|c| c.on));
        for c in creatures
            .iter()
            .filter(|c| !["drudge", "wasp"].contains(&c.as_str()))
        {
            lock(&shared).set_ac2_look_creature(c, false).unwrap();
        }
        assert!(lock(&shared).set_ac2_look_creature("dragon", true).is_err());
        // The stand-in: its tables at `table`, and a build writes a pack at the look's version.
        let table = AtomicU32::new(1);
        let asked = Mutex::new(Vec::<Vec<String>>::new());
        let run = |_: &Path, args: &[std::ffi::OsString], line: &mut dyn FnMut(&str)| {
            let words: Vec<String> = args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let n = table.load(Ordering::SeqCst);
            if words.iter().any(|w| w == "--versions") {
                line(&format!("look 0.1.{n}"));
                line(&format!("terrain {n}"));
                line("sky 1");
                return Ok(());
            }
            let out = &words[words.iter().position(|w| w == "--out").unwrap() + 1];
            std::fs::write(
                out,
                dereth_launch::testing::art_pack("local.ac2-look", &format!("0.1.{n}")),
            )
            .unwrap();
            line("step ground GrassLand");
            line(&format!("built {out} 0.1.{n}"));
            asked.lock().unwrap().push(words);
            Ok(())
        };
        assert_eq!(
            Backend::build_ac2_look(&shared, &run),
            Ok("Built the Asheron's Call 2 Art Pack 0.1.1.".into())
        );
        let words = asked.lock().unwrap()[0].clone();
        assert!(
            words.contains(&"terrain,red-desert,trees,sky,drudge,wasp".to_owned()),
            "{words:?}"
        );
        assert!(
            !words.contains(&"--ac1".to_owned()),
            "no rocks, no Asheron's Call files"
        );
        let view = lock(&shared).snapshot();
        assert_eq!(view.ac2_look.built.as_deref(), Some("0.1.1"));
        assert!(!view.ac2_look.stale && view.ac2_look.progress.is_none());
        let shown = &view.art.installed[0];
        assert_eq!(
            (shown.id.as_str(), shown.release.version.as_str()),
            ("local.ac2-look", "0.1.1")
        );
        // The same tables: nothing to build again.
        assert!(Backend::rebuild_stale_ac2_look(&shared, &run).is_none());
        // A newer table, with a launcher that has asked afresh: built again, still one pack.
        table.store(2, Ordering::SeqCst);
        lock(&shared).ac2_look_versions = None;
        assert_eq!(
            Backend::rebuild_stale_ac2_look(&shared, &run),
            Some(Ok("Built the Asheron's Call 2 Art Pack 0.1.2.".into()))
        );
        let view = lock(&shared).snapshot();
        assert_eq!(view.art.installed.len(), 1);
        assert_eq!(view.art.installed[0].release.version, "0.1.2");
        let built = Built::load(&lock(&shared).folders.art().join(FOLDER)).unwrap();
        assert_eq!(built.versions.parts.get("terrain"), Some(&2));
        assert!(lock(&shared)
            .folders
            .art()
            .join(FOLDER)
            .join(FILE)
            .is_file());
    }

    /// Build is offered for the New Dereth data set only when both games' files hold every file
    /// the land is built from: a set without its high-resolution textures is named on the page,
    /// with where they come from, and a build is refused at once rather than minutes in.
    #[test]
    fn the_newdereth_set_is_not_built_from_files_without_the_high_resolution_textures() {
        let (b, dir) = backend("newdereth-inputs");
        let shared: Shared = Arc::new(Mutex::new(b));
        let never: &crate::ac2_look::RunTool<'_> = &|_, _, _| Err("not run".into());
        let no_fetch = |_: &Path| -> Result<PathBuf, String> { Err("not fetched".into()) };
        let remember = |_: &Path, _: &Path| {};
        std::fs::write(
            dir.join("client").join(format!(
                "{}{}",
                dereth_launch::newdereth::PROGRAM,
                std::env::consts::EXE_SUFFIX
            )),
            b"a stand-in",
        )
        .unwrap();
        let ac2 = dir.join("ac2");
        write_auberean_set(&ac2, dereth_launch::auberean::END_OF_RETAIL);
        {
            let mut b = lock(&shared);
            let find = dereth_launch::auberean::read_folder(&ac2, &b.state);
            library::add_find(&mut b.state, find);
        }
        assert!(lock(&shared).snapshot().newdereth.missing.is_empty());
        let dats = lock(&shared).state.shared_set().unwrap().path.clone();
        // The high-resolution textures of either game.
        let high_res = |of_ac2: bool| {
            dereth_launch::newdereth::INPUTS
                .iter()
                .find(|i| i.ac2 == of_ac2 && i.what.contains("high-resolution"))
                .unwrap()
                .name
        };
        std::fs::remove_file(dats.join(high_res(false))).unwrap();
        let view = lock(&shared).snapshot().newdereth;
        assert!(view.ac1 && view.ac2_ok, "both sets are there and check");
        let said =
            "Your Asheron's Call data files have no client_highres.dat, the high-resolution \
                    textures. Download them again in the Library, or add a folder that has it.";
        assert_eq!(view.missing, [said]);
        assert_eq!(
            Backend::build_newdereth(&shared, never, &no_fetch, &remember),
            Err(said.into())
        );
        assert!(lock(&shared).snapshot().newdereth.progress.is_none());
        // Asheron's Call 2's too, which its install can be without.
        std::fs::remove_file(ac2.join(high_res(true))).unwrap();
        let missing = lock(&shared).snapshot().newdereth.missing;
        assert_eq!(missing.len(), 2);
        assert!(missing[1].contains("Asheron's Call 2 data files have no highres.dat"));
    }

    /// The New Dereth data set builds through the art tool beside the client, from the Library's
    /// Asheron's Call files and Auberean's library's Asheron's Call 2 files, for the New Dereth
    /// world (fetched first when it is not there), following the tool's steps; it takes the place
    /// of the set there only once whole, is what Lyceum opens that world over while it is the land
    /// the world pins, and is to be built again when the world pins another land: other content, or
    /// another of the land's files. A refused build leaves nothing behind.
    #[test]
    fn the_newdereth_set_builds_from_both_games_files_and_is_built_again_when_out_of_date() {
        let (b, dir) = backend("newdereth");
        let shared: Shared = Arc::new(Mutex::new(b));
        let never: &crate::ac2_look::RunTool<'_> = &|_, _, _| Err("not run".into());
        let no_fetch = |_: &Path| -> Result<PathBuf, String> { Err("not fetched".into()) };
        let remembered = Mutex::new(Vec::<(PathBuf, PathBuf)>::new());
        let remember = |w: &Path, l: &Path| {
            remembered
                .lock()
                .unwrap()
                .push((w.to_path_buf(), l.to_path_buf()));
        };
        let view = lock(&shared).snapshot().newdereth;
        assert!(!view.tool && view.ac2.is_none() && view.built.is_none());
        assert_eq!(
            Backend::build_newdereth(&shared, never, &no_fetch, &remember),
            Err("This Dereth has no art tool beside it.".into())
        );
        let tool = dir.join("client").join(format!(
            "{}{}",
            dereth_launch::newdereth::PROGRAM,
            std::env::consts::EXE_SUFFIX
        ));
        std::fs::write(&tool, b"a stand-in").unwrap();
        assert_eq!(
            Backend::build_newdereth(&shared, never, &no_fetch, &remember),
            Err("Add your Asheron's Call 2 data files first.".into())
        );
        // The Asheron's Call 2 files, added to Auberean's library as either Library adds them.
        let ac2 = dir.join("ac2");
        write_auberean_set(&ac2, dereth_launch::auberean::END_OF_RETAIL);
        {
            let mut b = lock(&shared);
            let find = dereth_launch::auberean::read_folder(&ac2, &b.state);
            library::add_find(&mut b.state, find);
        }
        let view = lock(&shared).snapshot().newdereth;
        assert_eq!(
            view.ac2.as_deref(),
            Some(ac2.display().to_string().as_str())
        );
        assert!(view.ac2_ok && view.ac1 && view.tool);
        // No release read and no recipe kept: nothing to build from.
        assert_eq!(
            Backend::build_newdereth(&shared, never, &no_fetch, &remember),
            Err("not fetched".into())
        );
        // Lyceum's own New Dereth world, which pins another land: never what the set is built
        // from or judged against.
        let home = dir.join("Lyceum");
        lock(&shared).set_worlds_home(Some(home.clone()));
        let lyceum_world = home.join("New Dereth").join("world.toml");
        std::fs::create_dir_all(lyceum_world.parent().unwrap()).unwrap();
        std::fs::write(
            &lyceum_world,
            "lineage = []\n[land]\ncontent_sha256 = \"ff99\"\n",
        )
        .unwrap();
        // The land recipe of the newest release, kept in the library by the build.
        let library = lock(&shared).library_dir();
        let world = library.join(crate::release_land::FOLDER).join("world.toml");
        // The stand-in's cell file is "cell", which hashes to this.
        const CELL: &str = "39d02b42938b2b75d027ebeb25c9d1fd0b71b6e0453e217a2e85cedc7e4637b4";
        let pin_files = |content: &str, cell: &str| {
            std::fs::create_dir_all(world.parent().unwrap()).unwrap();
            std::fs::write(
                world.with_file_name(crate::release_land::MARKER),
                r#"{"release":"v0.1.0","digest":"d"}"#,
            )
            .unwrap();
            std::fs::write(
                &world,
                format!("lineage = []\n[land]\ncontent_sha256 = \"{content}\"\ncell_overlay_sha256 = \"{cell}\"\n"),
            )
            .unwrap();
        };
        let pin = |content: &str| pin_files(content, CELL);
        let fetch = |at: &Path| -> Result<PathBuf, String> {
            assert_eq!(at, library);
            pin("aa11");
            Ok(world.clone())
        };
        // The stand-in: the protocol the converter prints, its data files and its stats.
        let content = Mutex::new("aa11".to_owned());
        let asked = Mutex::new(Vec::<Vec<String>>::new());
        let seen = Mutex::new(Vec::new());
        let run = |_: &Path, args: &[std::ffi::OsString], line: &mut dyn FnMut(&str)| {
            let words: Vec<String> = args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            asked.lock().unwrap().push(words.clone());
            let out = PathBuf::from(&words[words.iter().position(|w| w == "--out").unwrap() + 1]);
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("overlay_cell.dat"), b"cell").unwrap();
            std::fs::write(out.join("overlay_portal.dat"), b"portal").unwrap();
            let c = content.lock().unwrap().clone();
            line("converter 0123456789abcdef");
            std::fs::write(
                out.parent().unwrap().join("stats.txt"),
                format!(
                    "overlay content {c} is generation 4 (generations.tsv): iterations 1..=4\n"
                ),
            )
            .unwrap();
            for step in ["step inputs", "step land", "step writing"] {
                line(step);
                seen.lock()
                    .unwrap()
                    .push(lock(&shared).snapshot().newdereth.progress);
            }
            line(&format!("built {} 4", out.display()));
            Ok(())
        };
        assert_eq!(
            Backend::build_newdereth(&shared, &run, &fetch, &remember),
            Ok("Built the New Dereth data set, generation 4.".into())
        );
        let words = asked.lock().unwrap()[0].clone();
        let staging = library.join(dereth_launch::newdereth::BUILDING);
        let dats = lock(&shared).state.shared_set().unwrap().path.clone();
        assert_eq!(
            words,
            dereth_launch::newdereth::build_args(&world, &dats, &ac2, &staging.join("overlay"))
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        );
        let steps: Vec<_> = seen
            .lock()
            .unwrap()
            .iter()
            .map(|p| p.as_ref().map(|p| (p.doing.clone(), p.steps, p.of)))
            .collect();
        assert_eq!(
            steps,
            [
                Some(("Reading the files".into(), 1, Some(13))),
                Some(("Land".into(), 2, Some(13))),
                Some(("Writing".into(), 3, Some(13)))
            ]
        );
        let overlay = library.join("newdereth").join("overlay");
        assert_eq!(
            std::fs::read(overlay.join("overlay_cell.dat")).unwrap(),
            b"cell"
        );
        assert!(!staging.exists());
        // Marked as the launcher's set, so a hosted world plays it without being held to it.
        assert!(dereth_launch::newdereth::is_data_set(&overlay));
        // Lyceum's world pins another land: not told this one is its land.
        assert!(remembered.lock().unwrap().is_empty());
        assert_eq!(lock(&shared).newdereth_land(&lyceum_world), None);
        let view = lock(&shared).snapshot().newdereth;
        assert_eq!(
            view.built,
            Some(crate::newdereth::BuiltView {
                generation: 4,
                overlay: overlay.display().to_string(),
                converter: "0123456789abcdef".into()
            })
        );
        assert!(!view.stale);
        assert!(view.progress.is_none());
        assert_eq!(view.world_from.as_deref(), Some("New Dereth v0.1.0"));
        assert_eq!(lock(&shared).newdereth_land(&world), Some(overlay.clone()));
        // Kept in the launcher's state, read again at the next start.
        let saved = lock(&shared).state.newdereth.clone().unwrap();
        assert_eq!((saved.content.as_str(), saved.steps), ("aa11", 3));
        assert_eq!(
            saved.files.get("cell_overlay_sha256").map(String::as_str),
            Some(CELL)
        );
        // Another of the land's files pinned: Rebuild.
        pin_files("aa11", "another");
        assert!(lock(&shared).snapshot().newdereth.stale);
        assert_eq!(lock(&shared).newdereth_land(&world), None);

        // The world pins another land: Rebuild, and Lyceum no longer opens it over this set.
        pin("bb22");
        assert!(lock(&shared).snapshot().newdereth.stale);
        assert_eq!(lock(&shared).newdereth_land(&world), None);
        // A refused build leaves the set there as it was, nothing of its own (it made its folder
        // and left it empty), and says why.
        let failing = |_: &Path,
                       args: &[std::ffi::OsString],
                       line: &mut dyn FnMut(&str)|
         -> Result<(), String> {
            let out = args.iter().position(|a| a == "--out").unwrap() + 1;
            std::fs::create_dir_all(&args[out]).unwrap();
            line("converter 0123456789abcdef");
            line("step inputs");
            Err("The New Dereth data set could not be built: the content is not the one the world pins".into())
        };
        let refused = Backend::build_newdereth(&shared, &failing, &no_fetch, &remember);
        assert!(
            refused
                .as_ref()
                .is_err_and(|e| e.contains("not the one the world pins")),
            "{refused:?}"
        );
        assert_eq!(
            std::fs::read(overlay.join("overlay_cell.dat")).unwrap(),
            b"cell"
        );
        assert!(!staging.exists());
        assert!(lock(&shared).snapshot().newdereth.progress.is_none());
        // The failure stays on the data set's row, after its notice has gone, until the next build.
        assert_eq!(lock(&shared).snapshot().newdereth.failed, refused.err());
        // Rebuilt for the new land (the release can't be read, so the recipe kept stands in),
        // measured against the last build's steps.
        *content.lock().unwrap() = "bb22".into();
        seen.lock().unwrap().clear();
        assert!(Backend::build_newdereth(&shared, &run, &no_fetch, &remember).is_ok());
        assert_eq!(
            seen.lock().unwrap()[0].as_ref().map(|p| p.of),
            Some(Some(3))
        );
        assert!(!lock(&shared).snapshot().newdereth.stale);
        assert_eq!(lock(&shared).snapshot().newdereth.failed, None);
        // A different converter binary is no reason to build again: only the pins are.
        std::fs::write(&tool, b"a newer stand-in").unwrap();
        assert!(!lock(&shared).snapshot().newdereth.stale);
    }

    /// Every file under `dir`, folders walked into.
    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
        out
    }

    /// A launcher ready to build the New Dereth data set, with no Lyceum folder for worlds: its
    /// art tool and both games' files.
    fn ready_for_newdereth(name: &str) -> (Shared, Scratch) {
        let (b, dir) = backend(name);
        let shared: Shared = Arc::new(Mutex::new(b));
        let tool = dir.join("client").join(format!(
            "{}{}",
            dereth_launch::newdereth::PROGRAM,
            std::env::consts::EXE_SUFFIX
        ));
        std::fs::write(&tool, b"a stand-in").unwrap();
        let ac2 = dir.join("ac2");
        write_auberean_set(&ac2, dereth_launch::auberean::END_OF_RETAIL);
        {
            let mut b = lock(&shared);
            let find = dereth_launch::auberean::read_folder(&ac2, &b.state);
            library::add_find(&mut b.state, find);
            assert!(b.worlds_home.is_none());
        }
        (shared, dir)
    }

    /// A stand-in converter: it builds land 1001 of format 1 from the recipe of the world file it
    /// is given, saying so as the converter does.
    fn land_converter(
        _: &Path,
        args: &[std::ffi::OsString],
        line: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        let after =
            |flag: &str| PathBuf::from(&args[args.iter().position(|a| a == flag).unwrap() + 1]);
        let asked = dereth_pack::land::read(&after("--world"))?.ok_or("no land")?;
        let out = after("--out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("overlay_cell.dat"), b"cell").unwrap();
        let built = dereth_pack::land::BuiltLand {
            format: 1,
            revision: 1,
            recipe: asked.recipe_hex(),
            recipe_generation: 1,
            land: 1001,
            world: "newdereth land 1001".into(),
            content: "c0".into(),
        };
        // The portal overlay, holding what land it is and its places.
        let mut portal = dereth_dat::DatWriter::create(
            &out.join("overlay_portal.dat"),
            0x400,
            1,
            0,
            0x400 + 0x400 * 64,
        )
        .unwrap();
        for (id, record) in [
            (dereth_pack::land::LAND_RECORD, built.record()),
            (
                dereth_pack::land::PLACES_RECORD,
                dereth_pack::land::places_record("dereth-places-store\t1\n"),
            ),
        ] {
            portal
                .save(dereth_primitives::DataId(id), &record, 1, 2, 0)
                .unwrap();
        }
        drop(portal);
        // What the set keeps besides, and what it doesn't: a report in the overlay folder, and a
        // report and a work folder beside it.
        for kept in ["world.toml", "vista.toml"] {
            std::fs::write(out.join(kept), b"kept").unwrap();
        }
        std::fs::write(out.join("creatures.tsv"), b"a report").unwrap();
        std::fs::write(out.parent().unwrap().join("README.txt"), b"a report").unwrap();
        std::fs::create_dir_all(out.parent().unwrap().join("work").join("ledge-walks")).unwrap();
        std::fs::write(
            out.parent().unwrap().join("stats.txt"),
            "overlay content c0 is land 1001 (land format 1, revision 1)\n",
        )
        .unwrap();
        line("converter 0123456789abcdef");
        line("step land");
        line(&format!("built {} 1001", out.display()));
        Ok(())
    }

    /// A player with no Lyceum folder builds the New Dereth data set from the land recipe of the
    /// newest release alone; a newer release whose land is another says Rebuild, and rebuilding
    /// brings the set to it.
    #[test]
    fn a_player_with_no_lyceum_folder_builds_new_dereths_land_from_its_newest_release() {
        use crate::release_land::tests::{digest, folder_remote, recipe, release};
        let (shared, dir) = ready_for_newdereth("newdereth-player");
        let releases = dir.join("releases");
        let first = recipe("a vault\n");
        release(&releases, "v0.1.0", &digest(&first), Some(&first));
        let remote = folder_remote(&releases);
        let view = lock(&shared).snapshot().newdereth;
        assert!(
            view.built.is_none() && view.world.is_none(),
            "not built: Build"
        );
        assert_eq!(
            Backend::build_newdereth_from_release(&shared, &land_converter, &remote, &|_, _| {}),
            Ok("Built the New Dereth data set, generation 1001.".into())
        );
        let view = lock(&shared).snapshot().newdereth;
        assert!(
            view.built.is_some() && !view.stale,
            "current: nothing to do"
        );
        assert_eq!(view.world_from.as_deref(), Some("New Dereth v0.1.0"));
        // The set holds only what something reads, and the launcher's marker.
        let set = lock(&shared)
            .library_dir()
            .join(dereth_launch::newdereth::FOLDER);
        let held = |set: &Path| {
            let mut files: Vec<String> = walk(set)
                .into_iter()
                .map(|p| {
                    p.strip_prefix(set)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/")
                })
                .collect();
            files.sort();
            files
        };
        let exactly = [
            "newdereth.json",
            "overlay/overlay_cell.dat",
            "overlay/overlay_portal.dat",
            "overlay/vista.toml",
            "overlay/world.toml",
        ];
        assert_eq!(held(&set), exactly);
        // The content the build said, kept in the marker now that stats.txt is gone.
        let marker: dereth_launch::newdereth::Built = serde_json::from_slice(
            &std::fs::read(set.join(dereth_launch::newdereth::MARKER)).unwrap(),
        )
        .unwrap();
        assert_eq!((marker.content.as_str(), marker.generation), ("c0", 1001));
        // A leftover an older build left in the set.
        std::fs::write(set.join("overlay").join("generations.tsv"), b"left over").unwrap();
        // A newer release, read as the launcher reads it at start: another land, so Rebuild.
        let second = recipe("two vaults\n");
        release(&releases, "v0.1.1", &digest(&second), Some(&second));
        let library = lock(&shared).library_dir();
        crate::release_land::bring_up_to_date(&remote, &library).unwrap();
        assert!(
            lock(&shared).snapshot().newdereth.stale,
            "the release's land differs: Rebuild"
        );
        Backend::build_newdereth_from_release(&shared, &land_converter, &remote, &|_, _| {})
            .unwrap();
        assert!(!lock(&shared).snapshot().newdereth.stale);
        assert_eq!(
            held(&set),
            exactly,
            "the leftover is gone with the set it was in"
        );
        let built = lock(&shared).state.newdereth.clone().unwrap();
        let want = second.land().unwrap().unwrap().recipe_hex();
        assert_eq!(built.land.map(|l| l.recipe), Some(want));
    }

    /// A host with no Lyceum folder, whose New Dereth world's release changed its land, builds the
    /// land from that release's recipe as the update goes in, and the world serves it.
    #[test]
    fn a_host_with_no_lyceum_folder_builds_its_worlds_land_from_the_release_and_serves_it() {
        use crate::release_land::tests::{digest, folder_remote, recipe, release};
        let (shared, dir) = ready_for_newdereth("newdereth-host");
        let releases = dir.join("releases");
        let first = recipe("a vault\n");
        release(&releases, "v0.1.0", &digest(&first), Some(&first));
        let remote = folder_remote(&releases);
        Backend::build_newdereth_from_release(&shared, &land_converter, &remote, &|_, _| {})
            .unwrap();
        let overlay = lock(&shared).newdereth_overlay().unwrap();
        // A hosted New Dereth world on the data set, offered v0.1.1, whose land is another.
        let world = dir.join("hosted");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(
            world.join("empyrean.toml"),
            format!(
                "[server]\nworld_pack_path = \"world.pack.newdereth\"\n[dat_overlay]\npath = \"{}\"\n[era]\nprofile = \"newdereth\"\n",
                overlay.display().to_string().replace('\\', "/")
            ),
        )
        .unwrap();
        let second = recipe("two vaults\n");
        release(&releases, "v0.1.1", &digest(&second), Some(&second));
        let to = dereth_world_release::Served {
            world: "empyrean-world-newdereth".into(),
            release: "v0.1.1".into(),
            land: Some(digest(&second)),
            ..Default::default()
        };
        crate::host_runtime::write_json(
            &world.join(crate::host_world::RECORD),
            &crate::host_world::Record {
                pending: Some(crate::host_world::Offer {
                    to,
                    build: false,
                    land_only: true,
                    land: Some(digest(&second)),
                    restore_changed: false,
                    restore: None,
                    notes: String::new(),
                }),
                ..Default::default()
            },
        )
        .unwrap();
        let build = move || {
            Backend::build_newdereth_from_release(&shared, &land_converter, &remote, &|_, _| {})
                .map(|_| ())
        };
        crate::host_world::apply_pending_with(&world, Some(&build)).unwrap();
        let served = crate::host_world::record(&world).served.unwrap();
        assert_eq!(served.release, "v0.1.1");
        let played = dereth_pack::land::BuiltLand::read(&overlay)
            .unwrap()
            .unwrap();
        assert_eq!(played.release_digest(), digest(&second));
    }

    #[test]
    fn art_packs_install_reach_the_client_in_order_and_update_as_the_setting_says() {
        use dereth_launch::art::FIRST_PARTY as ART;
        use dereth_launch::testing::{art_list, art_pack};
        let (b, dir) = backend("art-packs");
        let shared: Shared = Arc::new(Mutex::new(b));
        let at = ART.trim_end_matches("art.json");
        let serve = |packs: &[&[u8]]| {
            let mut files = vec![(ART.to_owned(), art_list(packs))];
            for p in packs {
                let bytes = p.to_vec();
                let id = String::from_utf8_lossy(&bytes)
                    .split("id = \"")
                    .nth(1)
                    .and_then(|r| r.split('"').next())
                    .unwrap()
                    .to_owned();
                files.push((format!("{at}{id}.dat"), bytes));
            }
            files
        };
        let fetch_pack = |files: &[(String, Vec<u8>)]| {
            let files = files.to_vec();
            move |d: &dereth_launch::art::Download, progress: &dyn Fn(u64, u64)| {
                let bytes = files
                    .iter()
                    .find(|(u, _)| *u == d.url)
                    .map(|(_, b)| b.clone())
                    .ok_or_else(|| format!("{} was not found (404)", d.url))?;
                std::fs::create_dir_all(d.partial.parent().unwrap()).unwrap();
                std::fs::write(&d.partial, &bytes).unwrap();
                progress(bytes.len() as u64, d.size);
                Ok((
                    bytes.len() as u64,
                    dereth_plugin_package::catalog::sha256_hex(&bytes),
                ))
            }
        };
        let no_github = |_: &str, _: Option<&str>| -> Result<super::Asked, String> {
            Err("no GitHub repository here".into())
        };
        let (trees1, rocks1) = (
            art_pack("network.dereth.trees", "1.0.0"),
            art_pack("network.dereth.rocks", "1.0.0"),
        );
        let files = serve(&[&trees1, &rocks1]);
        let served = Served::new(
            &files
                .iter()
                .map(|(u, b)| (u.as_str(), b.clone()))
                .collect::<Vec<_>>(),
        );
        let fetch = |u: &str, l: usize| served.fetch(u, l);
        let packs = fetch_pack(&files);
        assert_eq!(
            Backend::refresh_art(&shared, &fetch, &no_github, &packs),
            ""
        );
        assert_eq!(lock(&shared).snapshot().art.available.len(), 2);
        for id in ["network.dereth.trees", "network.dereth.rocks"] {
            let said = Backend::install_art_pack(&shared, &packs, ART, id);
            assert_eq!(said, Ok(format!("Installed {id} 1.0.0.")));
        }
        assert!(lock(&shared).snapshot().art_progress.is_none());
        let stack = lock(&shared).art.stack();
        let art = dir.join("state").join("art");
        assert_eq!(
            stack,
            [
                art.join("network.dereth.trees").join("current.dat"),
                art.join("network.dereth.rocks").join("current.dat")
            ]
        );
        lock(&shared)
            .move_art_pack("network.dereth.trees", true)
            .unwrap();
        lock(&shared)
            .set_art_pack_on("network.dereth.rocks", false)
            .unwrap();
        assert_eq!(
            lock(&shared).art.stack(),
            [art.join("network.dereth.trees").join("current.dat")]
        );

        // A newer trees: with the setting off it waits; on, it is fetched.
        let trees2 = art_pack("network.dereth.trees", "1.1.0");
        let files = serve(&[&trees2, &rocks1]);
        let served = Served::new(
            &files
                .iter()
                .map(|(u, b)| (u.as_str(), b.clone()))
                .collect::<Vec<_>>(),
        );
        let fetch = |u: &str, l: usize| served.fetch(u, l);
        let packs = fetch_pack(&files);
        lock(&shared).set_update_components(false);
        let said = Backend::refresh_art(&shared, &fetch, &no_github, &packs);
        assert_eq!(said, "network.dereth.trees 1.1.0 is ready to update.");
        assert_eq!(
            lock(&shared)
                .art
                .get("network.dereth.trees")
                .unwrap()
                .release
                .version,
            "1.0.0"
        );
        lock(&shared).set_update_components(true);
        let said = Backend::refresh_art(&shared, &fetch, &no_github, &packs);
        assert_eq!(said, "Updated network.dereth.trees to 1.1.0.");
        assert_eq!(
            lock(&shared)
                .art
                .get("network.dereth.trees")
                .unwrap()
                .release
                .version,
            "1.1.0"
        );
        assert_eq!(
            Backend::refresh_art(&shared, &fetch, &no_github, &packs),
            ""
        );
    }

    /// Add a pack file: a packed pack on this computer joins the stack last, from where it is,
    /// and the page shows it as from this computer, with its path; a file that is not a pack is
    /// refused in words for the page, and Remove takes it off the list and leaves the file.
    #[test]
    fn an_art_pack_file_reaches_the_client_from_where_it_is_and_remove_keeps_the_file() {
        let (mut b, dir) = backend("art-file");
        let mine = dir.join("my art");
        std::fs::create_dir_all(&mine).unwrap();
        let file = mine.join("flowers.dat");
        let bytes = dereth_launch::testing::art_pack("org.example.flowers", "0.3.0");
        std::fs::write(&file, &bytes).unwrap();
        let junk = mine.join("notes.dat");
        std::fs::write(&junk, b"not a pack").unwrap();

        let said = b.add_art_file(&junk).unwrap_err();
        assert!(said.contains("is not an art pack"), "{said}");
        assert_eq!(
            b.add_art_file(&file),
            Ok("Added org.example.flowers 0.3.0.".to_owned())
        );
        let shown = &b.snapshot().art.installed[0];
        assert_eq!(shown.source_name, "local");
        assert_eq!(shown.file, Some(file.display().to_string()));
        assert_eq!(b.art.stack(), std::slice::from_ref(&file));

        b.remove_art_pack("org.example.flowers").unwrap();
        assert!(b.art.stack().is_empty());
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "the file stays");
    }

    /// A GitHub repository added as an art pack source is read from its releases: its newest
    /// release's pack, with the SHA-256 its checksum file gives. Asked again, the tag of the last
    /// answer goes with it, and an answer of "not modified" keeps the list.
    #[test]
    fn a_github_repository_is_an_art_pack_source_asked_again_with_its_last_answers_tag() {
        let (b, _dir) = backend("art-github");
        let shared: Shared = Arc::new(Mutex::new(b));
        let repo = "https://github.com/jacobjohnston/dereth-enhanced-environment";
        let releases: &[u8] =
            include_bytes!("../crates/launch/src/art/testdata/github-releases.json");
        let sums =
            include_bytes!("../crates/launch/src/art/testdata/enhanced-environment.dat.sha256");
        let served = Served::new(&[(
            &format!("{repo}/releases/download/v0.1.1/enhanced-environment.dat.sha256"),
            sums.to_vec(),
        )]);
        let fetch = |u: &str, l: usize| served.fetch(u, l);
        let sent = Mutex::new(Vec::new());
        let github = |api: &str, etag: Option<&str>| -> Result<super::Asked, String> {
            sent.lock()
                .unwrap()
                .push((api.to_owned(), etag.map(str::to_owned)));
            Ok(match etag {
                Some(_) => super::Asked::NotModified,
                None => super::Asked::Fresh {
                    body: releases.to_vec(),
                    etag: Some("W/\"3fc7\"".into()),
                },
            })
        };
        let said = Backend::add_art_source(&shared, &fetch, &github, &format!("{repo}/"));
        assert_eq!(
            said.as_deref(),
            Ok("Added the GitHub repository jacobjohnston/dereth-enhanced-environment.")
        );
        let view = lock(&shared).snapshot().art;
        let source = view
            .sources
            .iter()
            .find(|s| s.url == repo)
            .expect("kept by its address");
        assert!(source.github);
        let pack = view
            .available
            .iter()
            .find(|p| p.source == repo)
            .expect("its pack");
        assert_eq!(pack.release.name, "Enhanced Environment");
        assert_eq!(pack.release.version, "0.1.1");
        assert_eq!(pack.release.size, 252_625_920);
        assert_eq!(
            pack.release.sha256,
            "67a13b64610f2562769c33060f9f216fe33c58d39beaf44c49baf2e8014fc9f8"
        );

        let no_packs = |_: &dereth_launch::art::Download, _: &dyn Fn(u64, u64)| {
            Err::<(u64, String), String>("nothing to fetch".into())
        };
        let _ = Backend::refresh_art(&shared, &fetch, &github, &no_packs);
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 2);
        assert_eq!(
            sent[0],
            (
                "https://api.github.com/repos/jacobjohnston/dereth-enhanced-environment/releases?per_page=30".to_owned(),
                None
            )
        );
        assert_eq!(
            sent[1].1.as_deref(),
            Some("W/\"3fc7\""),
            "asked with the last answer's tag"
        );
        let view = lock(&shared).snapshot().art;
        assert!(
            view.available.iter().any(|p| p.source == repo),
            "not modified: the list stays"
        );
        assert!(view
            .sources
            .iter()
            .all(|s| s.error.is_none() || s.url != repo));
    }

    #[test]
    fn plugins_install_from_sources_and_update_as_the_setting_says() {
        use dereth_launch::testing::{plugin_list, plugin_zip};
        let (b, _dir) = backend("plugins-sources");
        let shared: Shared = Arc::new(Mutex::new(b));
        let own = "network.dereth.counter";
        let theirs = "org.example.meter";
        let other = "https://example.github.io/plugins/plugins.json";
        let other_at = "https://example.github.io/plugins/";
        let own1 = plugin_zip(own, "1.0.0", "0.1", "");
        let theirs1 = plugin_zip(theirs, "1.0.0", "0.1", "");
        let served = Served::new(&[
            (launcher_plugins::FIRST_PARTY, plugin_list(&[&own1])),
            (&format!("{ZIP_AT}{own}.zip"), own1.clone()),
            (other, plugin_list(&[&theirs1])),
            (&format!("{other_at}{theirs}.zip"), theirs1.clone()),
        ]);
        let fetch = |u: &str, l: usize| served.fetch(u, l);

        // Read, and offered: nothing is installed until the player asks.
        assert_eq!(Backend::refresh_plugins(&shared, &fetch), "");
        let view = lock(&shared).snapshot().plugins;
        assert_eq!(view.available.len(), 1);
        assert!(view.installed.is_empty());
        let said = Backend::install_plugin(&shared, &fetch, launcher_plugins::FIRST_PARTY, own);
        assert_eq!(said.as_deref(), Ok("Installed Meter 1.0.0."));
        assert_eq!(lock(&shared).offered_plugins().len(), 1);

        // Another source: added, and read at once.
        let added = Backend::add_plugin_source(&shared, &fetch, other);
        assert_eq!(added.as_deref(), Ok("Added example.github.io: 1 plugin."));
        Backend::install_plugin(&shared, &fetch, other, theirs).expect("installed");

        // Both sources move on. Dereth's own updates on its own; the other's asks for a
        // permission, so it waits whatever the setting.
        lock(&shared).set_plugin_updates("all").expect("set");
        let own2 = plugin_zip(own, "1.1.0", "0.1", "");
        let theirs2 = plugin_zip(
            theirs,
            "1.1.0",
            "0.1",
            "[permissions]\n\"auto.loot\" = \"Loots.\"\n",
        );
        let served = Served::new(&[
            (launcher_plugins::FIRST_PARTY, plugin_list(&[&own2])),
            (&format!("{ZIP_AT}{own}.zip"), own2.clone()),
            (other, plugin_list(&[&theirs2])),
            (&format!("{other_at}{theirs}.zip"), theirs2.clone()),
        ]);
        let fetch = |u: &str, l: usize| served.fetch(u, l);
        let said = Backend::refresh_plugins(&shared, &fetch);
        assert_eq!(said, "Updated Meter to 1.1.0.\n1 plugin update is waiting.");
        let view = lock(&shared).snapshot().plugins;
        let waiting = view
            .installed
            .iter()
            .find(|p| p.id == theirs)
            .and_then(|p| p.update.clone())
            .expect("waiting");
        assert_eq!(waiting.new_permissions, ["auto.loot"]);
        assert!(
            !served
                .asked
                .lock()
                .unwrap()
                .iter()
                .any(|u| u.ends_with(&format!("{theirs}.zip"))),
            "a release that waits is not downloaded"
        );
        // The player applies it.
        let said = Backend::update_plugin(&shared, &fetch, theirs);
        assert_eq!(said.as_deref(), Ok("Updated Meter to 1.1.0."));
        // A plugin a source lists now that it did not is named as new; nothing new is nothing.
        let fresh = plugin_zip("org.example.fresh", "1.0.0", "0.1", "");
        let served = Served::new(&[
            (launcher_plugins::FIRST_PARTY, plugin_list(&[&own2])),
            (other, plugin_list(&[&theirs2, &fresh])),
        ]);
        let fetch = |u: &str, l: usize| served.fetch(u, l);
        let said = Backend::refresh_plugins(&shared, &fetch);
        assert_eq!(said, "New from example.github.io: Meter.");
        assert_eq!(Backend::refresh_plugins(&shared, &fetch), "");
        // A source that cannot be read says so, and its plugins stay.
        let gone = Served::new(&[]);
        let fetch = |u: &str, l: usize| gone.fetch(u, l);
        let said = Backend::refresh_plugins(&shared, &fetch);
        assert!(said.contains("example.github.io: https://example.github.io/plugins/plugins.json was not found (404)"), "{said}");
        assert_eq!(lock(&shared).offered_plugins().len(), 2);
    }

    /// At start every source is read and what is new is said in the notice, whatever the update
    /// setting: with None, an update installs nothing and the notice says it waits.
    #[test]
    fn at_start_the_updates_that_wait_are_told_whatever_the_setting() {
        use dereth_launch::testing::{plugin_list, plugin_zip};
        let (b, _dir) = backend("plugins-at-start");
        let shared: Shared = Arc::new(Mutex::new(b));
        let own = "network.dereth.counter";
        let v1 = plugin_zip(own, "1.0.0", "0.1", "");
        let v2 = plugin_zip(own, "1.1.0", "0.1", "");
        {
            let mut b = lock(&shared);
            b.plugins
                .record_read(launcher_plugins::FIRST_PARTY, Ok(plugin_list(&[&v1])), 1)
                .unwrap();
            b.plugins
                .install(launcher_plugins::FIRST_PARTY, own, &v1)
                .unwrap();
            b.set_plugin_updates("none").expect("set");
        }
        let served = Served::new(&[
            (launcher_plugins::FIRST_PARTY, plugin_list(&[&v2])),
            (&format!("{ZIP_AT}{own}.zip"), v2.clone()),
        ]);
        let fetch = |u: &str, l: usize| served.fetch(u, l);
        Backend::refresh_plugins_at_start(&shared, &fetch);
        let b = lock(&shared);
        assert_eq!(
            b.plugins.get(own).map(|p| p.release.version.as_str()),
            Some("1.0.0"),
            "nothing installs on its own"
        );
        assert_eq!(
            b.snapshot().message.map(|m| m.text).as_deref(),
            Some("Plugins: 1 plugin update is waiting.")
        );
        drop(b);
    }

    /// Started with no connection, the launcher says nothing of its sources in the notice: each
    /// source's row says it could not be read. Refresh still says so.
    #[test]
    fn at_start_a_source_that_cannot_be_read_says_so_on_its_row_and_not_in_the_notice() {
        let (b, _dir) = backend("plugins-offline");
        let shared: Shared = Arc::new(Mutex::new(b));
        let offline = Served::new(&[]);
        let fetch = |u: &str, l: usize| offline.fetch(u, l);
        Backend::refresh_plugins_at_start(&shared, &fetch);
        let snap = lock(&shared).snapshot();
        assert!(snap.message.is_none(), "{:?}", snap.message.map(|m| m.text));
        assert!(snap.plugins.sources[0]
            .error
            .as_deref()
            .is_some_and(|e| e.contains("was not found")));
        let said = Backend::refresh_plugins(&shared, &fetch);
        assert!(said.starts_with("Dereth: "), "{said}");
    }

    /// A folder on this computer is added and taken off by the page; its plugins are offered to
    /// the client as their folders, before the installed plugins, and taking it off deletes
    /// nothing.
    #[test]
    fn a_folder_on_this_computer_is_offered_to_the_client_and_taken_off_deleting_nothing() {
        use dereth_launch::testing::{plugin_list, plugin_zip, write_plugin_folder};
        let (mut b, dir) = backend("plugins-local");
        let id = "network.dereth.counter";
        let zip = plugin_zip(id, "1.0.0", "0.1", "");
        b.plugins
            .record_read(launcher_plugins::FIRST_PARTY, Ok(plugin_list(&[&zip])), 1)
            .unwrap();
        b.plugins
            .install(launcher_plugins::FIRST_PARTY, id, &zip)
            .unwrap();
        let repo = dir.join("repo");
        write_plugin_folder(&repo.join("counter"), id, "Counter", "1.1.0");
        write_plugin_folder(&repo.join("hello"), "org.example.hello", "Hello", "0.1.0");
        assert_eq!(
            b.add_plugin_folder(&repo).as_deref(),
            Ok(format!("Added 2 plugins from {}.", repo.display()).as_str())
        );
        assert_eq!(
            b.offered_plugins(),
            [repo.join("counter"), repo.join("hello")],
            "the installed one of the same id is not offered"
        );
        let view = b.snapshot().plugins;
        assert_eq!(view.local.len(), 2);
        assert!(view.installed[0].local_in_its_place);
        let before = files_under(&repo);
        b.remove_plugin_folder(&repo).expect("taken off");
        assert_eq!(files_under(&repo), before);
        assert_eq!(b.offered_plugins(), b.plugins.offered_packages());
        assert_eq!(b.offered_plugins().len(), 1, "the installed one again");
        assert!(b.remove_plugin_folder(&repo).is_err());
    }

    /// Adding a folder is one step, with no question first, and says what it added in one short
    /// line: a plugin's own folder, or a repository whose folders directly in it hold plugins. A
    /// folder whose plugins are all further down, or one on the list already, is refused in one
    /// short line of the page's, and is not listed.
    #[test]
    fn a_plugin_folder_is_added_in_one_step_and_one_holding_plugins_only_further_down_is_refused() {
        use dereth_launch::testing::write_plugin_folder;
        let (mut b, dir) = backend("plugins-local-add");
        let single = dir.join("hello");
        write_plugin_folder(&single, "org.example.hello", "Hello", "0.1.0");
        assert_eq!(
            b.add_plugin_folder(&single),
            Ok(format!("Added 1 plugin from {}.", single.display()))
        );
        let code = dir.join("code");
        write_plugin_folder(
            &code.join("plugins").join("meter"),
            "org.example.meter",
            "Meter",
            "0.1.0",
        );
        assert_eq!(
            b.add_plugin_folder(&code),
            Err("That folder has no plugin.toml, and neither do the folders in it.".to_owned())
        );
        assert_eq!(
            b.add_plugin_folder(&single),
            Err("That folder is on the list already.".to_owned())
        );
        assert_eq!(b.plugins.local, std::slice::from_ref(&single));
        assert_eq!(
            b.add_plugin_folder(&code.join("plugins")),
            Ok(format!(
                "Added 1 plugin from {}.",
                code.join("plugins").display()
            ))
        );
    }

    /// Make Your Own puts the folder it wrote in on the folders on this computer, once, so the
    /// new plugin is offered to the client at once.
    #[test]
    fn make_your_own_puts_its_folder_on_the_list_so_the_new_plugin_is_offered() {
        let (mut b, dir) = backend("plugins-build-local");
        let repo = dir.join("repo");
        let made = b
            .make_plugin(&repo, "XP Tracker", Some("Someone/plugins"))
            .unwrap();
        assert_eq!(
            made.said,
            format!(
                "Added xp-tracker/ to plugin repository at {}.",
                repo.display()
            )
        );
        assert_eq!(b.plugins.local, std::slice::from_ref(&repo));
        assert_eq!(b.offered_plugins(), [repo.join("xp-tracker")]);
        b.make_plugin(&repo, "Loot Helper", Some("Someone/plugins"))
            .unwrap();
        assert_eq!(b.plugins.local, std::slice::from_ref(&repo), "listed once");
        assert_eq!(
            b.offered_plugins(),
            [repo.join("loot-helper"), repo.join("xp-tracker")]
        );
        let names: Vec<String> = b
            .snapshot()
            .plugins
            .local
            .into_iter()
            .map(|l| l.name)
            .collect();
        assert_eq!(names, ["Loot Helper", "XP Tracker"]);
        // A folder refused is not listed.
        let held = dir.join("held");
        std::fs::create_dir_all(&held).unwrap();
        std::fs::write(held.join("notes.txt"), "mine").unwrap();
        assert!(b.make_plugin(&held, "XP Tracker", None).is_err());
        assert_eq!(b.plugins.local, [repo]);
    }

    /// Make Your Own puts a copy of the author's tool the launcher ships with at the root of the
    /// folder it wrote in, kept out of git there, and keeps it that tool: at start, a copy that is
    /// not the tool (after an update, the older release's) is written again. A folder Add Plugin
    /// Folder added gets none. A folder taken off the list keeps its copy, which is no longer
    /// written; a folder that is gone is passed over, and one whose copy cannot be written says so
    /// on its row until it can.
    #[test]
    fn make_your_own_keeps_the_launchers_tool_in_its_folder_and_add_plugin_folder_does_not() {
        let (b, dir) = backend("plugins-tool");
        let tool = dir.join("release").join(TOOL_FILE);
        std::fs::create_dir_all(tool.parent().unwrap()).unwrap();
        std::fs::write(&tool, "the tool, 1.0").unwrap();
        let shared: Shared = Arc::new(Mutex::new(b.with_tool(Some(tool.clone()))));
        let copy_in = |folder: &Path| std::fs::read_to_string(folder.join(TOOL_FILE)).ok();
        let ignored = |folder: &Path| std::fs::read_to_string(folder.join(".gitignore")).unwrap();
        let template_ignore = dereth_plugin_template::FILES
            .iter()
            .find(|(p, _)| *p == ".gitignore")
            .unwrap()
            .1;

        // Made new: the copy at its root, which the template's .gitignore keeps out already.
        let repo = dir.join("repo");
        lock(&shared)
            .make_plugin(&repo, "XP Tracker", Some("Someone/plugins"))
            .unwrap();
        assert_eq!(copy_in(&repo).as_deref(), Some("the tool, 1.0"));
        assert_eq!(ignored(&repo), template_ignore, "its lines once");

        // An older repository, whose .gitignore lacks the lines: added with Add Plugin Folder, no
        // copy, then or at start; Make Your Own adding a plugin to it puts one, and the lines.
        let older = dir.join("older");
        dereth_plugin_template::new(
            &older,
            &dereth_plugin_template::Options {
                id: None,
                name: Some("Meter"),
                github: None,
                dereth: "0.1.0",
            },
        )
        .unwrap();
        std::fs::write(older.join(".gitignore"), "/dist/\n/site/\n").unwrap();
        lock(&shared).add_plugin_folder(&older).unwrap();
        assert_eq!(copy_in(&older), None);
        Backend::keep_tools_current(&shared);
        assert_eq!(copy_in(&older), None, "not a folder it keeps the tool in");
        lock(&shared)
            .make_plugin(&older, "Loot Helper", None)
            .unwrap();
        assert_eq!(copy_in(&older).as_deref(), Some("the tool, 1.0"));
        let older_ignore = "/dist/\n/site/\n/dereth-plugin\n/dereth-plugin.exe\n";
        assert_eq!(ignored(&older), older_ignore);

        // An update brings the next release's tool: at start each copy is that one, and the
        // .gitignore files are as they were.
        std::fs::write(&tool, "the tool, 1.1").unwrap();
        Backend::keep_tools_current(&shared);
        for folder in [&repo, &older] {
            assert_eq!(
                copy_in(folder).as_deref(),
                Some("the tool, 1.1"),
                "{folder:?}"
            );
        }
        assert_eq!(ignored(&older), older_ignore);
        assert_eq!(ignored(&repo), template_ignore);

        // Taken off the list, a folder keeps its copy as it is. A folder gone is passed over, and
        // one whose copy cannot be written says so on its row.
        lock(&shared).remove_plugin_folder(&older).unwrap();
        let gone = dir.join("gone");
        let blocked = dir.join("blocked");
        for folder in [&gone, &blocked] {
            lock(&shared).make_plugin(folder, "Radar", None).unwrap();
        }
        std::fs::remove_dir_all(&gone).unwrap();
        std::fs::remove_file(blocked.join(TOOL_FILE)).unwrap();
        std::fs::create_dir(blocked.join(TOOL_FILE)).unwrap();
        std::fs::write(&tool, "the tool, 1.2").unwrap();
        Backend::keep_tools_current(&shared);
        assert_eq!(copy_in(&older).as_deref(), Some("the tool, 1.1"));
        assert_eq!(copy_in(&repo).as_deref(), Some("the tool, 1.2"));
        assert!(!gone.exists(), "nothing made where a folder went");
        let problem = |folder: &Path| {
            lock(&shared)
                .snapshot()
                .plugins
                .local
                .into_iter()
                .filter(|r| r.listed == folder.display().to_string())
                .find_map(|r| r.tool_problem)
        };
        assert_eq!(
            problem(&blocked).as_deref(),
            Some("Could not update dereth-plugin in this folder.")
        );
        assert_eq!((problem(&repo), problem(&gone)), (None, None));
        std::fs::remove_dir(blocked.join(TOOL_FILE)).unwrap();
        Backend::keep_tools_current(&shared);
        assert_eq!(copy_in(&blocked).as_deref(), Some("the tool, 1.2"));
        assert_eq!(problem(&blocked), None);

        // With no tool to copy, a folder Make Your Own wrote in is still one it keeps the tool in:
        // the first start that has one puts the copy there.
        lock(&shared).tool = None;
        let later = dir.join("later");
        lock(&shared).make_plugin(&later, "Bank", None).unwrap();
        assert_eq!(copy_in(&later), None);
        lock(&shared).tool = Some(tool);
        Backend::keep_tools_current(&shared);
        assert_eq!(copy_in(&later).as_deref(), Some("the tool, 1.2"));
    }

    #[cfg(unix)]
    #[test]
    fn play_passes_the_password_with_v_and_remembers_it_only_in_the_vault() {
        let (mut b, dir) = backend("play");
        let out = b.launch(choice(Some("hunter2")));
        assert!(
            matches!(out, LaunchOutcome::Launched { ref world, ref account }
                if world == "Eulmore" && account == "player"),
            "{out:?}"
        );
        let mut child = b.running.remove(0).child;
        child.wait().unwrap();
        let args = std::fs::read_to_string(dir.join("client/args.txt")).unwrap();
        assert!(
            args.contains("-v hunter2") && args.contains("--dat-dir"),
            "{args}"
        );
        assert!(b.has_password("eulmore", "player"));
        let saved =
            std::fs::read_to_string(dir.join("state").join(dereth_launch::state::STATE_FILE))
                .unwrap();
        assert!(!saved.contains("hunter2"));

        // Next time, from Home, the vault supplies it.
        let out = b.launch(choice(None));
        assert!(matches!(out, LaunchOutcome::Launched { .. }), "{out:?}");
        assert_eq!(
            b.state.recent.len(),
            1,
            "the same combination is listed once"
        );
        b.running.remove(0).child.wait().unwrap();
    }

    #[test]
    fn no_password_anywhere_asks_for_one() {
        let (mut b, _dir) = backend("nopw");
        assert!(matches!(
            b.launch(choice(None)),
            LaunchOutcome::NeedPassword { .. }
        ));
    }

    /// Auberean's realm's Library takes its folders as Dereth's does, into a library of its own:
    /// the retail client and its data set, a second set beside it, the default changed, a set
    /// removed (its files kept) and the retail client forgotten, Asheron's Call's untouched.
    #[test]
    fn auberean_s_library_keeps_its_own_retail_client_and_data_sets() {
        let (mut b, dir) = backend("ac2-library");
        let (install, older) = (dir.join("ac2"), dir.join("ac2-2005"));
        write_auberean_set(&install, dereth_launch::auberean::END_OF_RETAIL);
        std::fs::write(install.join("AC2client.exe"), b"MZ").unwrap();
        let older_files = Iterations {
            portal: Some(5085),
            cell: Some(612),
            local: Some(1605),
            highres: Some(2165),
        };
        write_auberean_set(&older, older_files);
        let dereth_sets = b.state.dat_sets.clone();

        let find = b.read_folder(&install, Game::Auberean);
        assert_eq!(find.game, Game::Auberean);
        b.add_folder(find);
        let find = b.read_folder(&older, Game::Auberean);
        b.add_folder(find);
        let sets = b.state.auberean.dat_sets.clone();
        assert_eq!(
            sets.iter()
                .map(|s| (s.iterations(), s.origin.clone()))
                .collect::<Vec<_>>(),
            [
                (dereth_launch::auberean::END_OF_RETAIL, DatOrigin::Shared),
                (older_files, DatOrigin::Unassigned),
            ]
        );
        assert_eq!(b.auberean_dats(None).map(|s| s.path), Some(install.clone()));
        assert_eq!(
            b.auberean_dats(Some(&sets[1].id)).map(|s| s.path),
            Some(older.clone())
        );
        assert_eq!(
            b.state.auberean.retail.is_some(),
            RETAIL_HERE,
            "the retail client only where it runs"
        );

        b.set_default_set(&sets[1].id).unwrap();
        assert_eq!(b.auberean_dats(None).map(|s| s.path), Some(older.clone()));
        b.delete_set(&sets[1].id).unwrap();
        assert!(
            older.join("portal.dat").is_file(),
            "a removed set's files stay"
        );
        assert_eq!(b.state.auberean.dat_sets.len(), 1);
        b.remove_retail(Game::Auberean, false).unwrap();
        assert!(b.state.auberean.retail.is_none());
        assert_eq!(
            b.state.dat_sets, dereth_sets,
            "Asheron's Call's library is untouched"
        );
    }

    #[test]
    fn a_retail_folder_offers_the_retail_client_and_leaves_the_default_set_alone() {
        let (mut b, dir) = backend("retail");
        let game = dir.join("game");
        write_dat_set(&game, Iterations::END_OF_RETAIL);
        std::fs::write(game.join("acclient.exe"), b"MZ").unwrap();
        let find = b.read_folder(&game, Game::Dereth);
        b.add_folder(find);
        assert_eq!(
            b.state.shared_set().unwrap().path,
            dir.join("client"),
            "the first set stays the default"
        );
        if RETAIL_HERE {
            assert_eq!(b.world_view("eulmore").unwrap().clients.len(), 2);
        } else {
            // Off Windows the folder's acclient.exe is not taken, and only Dereth is offered.
            assert!(b.state.retail.is_none());
            assert_eq!(b.world_view("eulmore").unwrap().clients.len(), 1);
            let out = b.launch(Choice {
                client: ClientKind::Retail,
                ..choice(Some("pw"))
            });
            assert!(matches!(out, LaunchOutcome::Error { .. }), "{out:?}");
        }
    }

    /// A world added from a join link that names Auberean is listed in Auberean's realm, not
    /// Dereth's.
    #[test]
    fn a_world_added_for_auberean_is_listed_in_auberean_s_realm() {
        let (mut b, _dir) = backend("auberean-world");
        let slug = b
            .add_custom_world(&NewServer {
                name: "A friend's".into(),
                host: "203.0.113.7".into(),
                port: "9200".into(),
                game: dereth_launch::world::Game::Auberean,
                ..NewServer::default()
            })
            .unwrap();
        let world = b
            .snapshot()
            .worlds
            .into_iter()
            .find(|w| w.slug == slug)
            .expect("listed");
        assert_eq!(world.game, dereth_launch::world::Game::Auberean);
        assert!(Realm::Auberean.shows(&world) && !Realm::Dereth.shows(&world));
    }

    /// A first run opens in the realm the launcher's package names; once there is a state file,
    /// the realm the player last showed wins.
    #[test]
    fn a_first_run_opens_in_the_package_s_realm_and_later_runs_in_the_last_one() {
        use dereth_launch::defaults::Defaults;
        let auberean = Defaults::parse(r#"{"realm":"auberean","updates":"auberean"}"#);
        let dir = tmp("first-realm");
        let open = || {
            Backend::new(
                Folders::single(dir.join("state")),
                Vec::new(),
                None,
                Box::new(MemoryVault::default()),
                "memory",
                None,
            )
            .with_first_realm(auberean)
        };
        let mut b = open();
        assert_eq!(b.state.settings.realm, Realm::Auberean, "a first run");
        b.set_realm(Realm::Dereth);
        drop(b);
        assert_eq!(
            open().state.settings.realm,
            Realm::Dereth,
            "the last one shown"
        );
    }

    /// While the launcher does not offer New Dereth, the page is told so and offers its era to no
    /// new world, the Library does not build its data set, and a world the player adds cannot be
    /// said to play it; a world said to play it already keeps it, and the data set built before
    /// stays what a New Dereth world plays.
    #[test]
    fn hidden_new_dereth_is_offered_to_no_new_world_and_what_plays_it_keeps_playing() {
        let (b, dir) = backend("newdereth-hidden");
        let mut b = b.with_new_dereth(false);
        let s = b.snapshot();
        assert!(!s.new_dereth);
        let nd = s
            .eras
            .iter()
            .find(|e| e.name == "newdereth")
            .expect("described");
        assert!(!nd.offered);
        assert!(s
            .eras
            .iter()
            .filter(|e| e.name != "newdereth")
            .all(|e| e.offered));
        // A world the player adds.
        let form = |era: &str| NewServer {
            host: "127.0.0.1".into(),
            port: "9000".into(),
            era: Some(era.into()),
            ..NewServer::default()
        };
        assert!(b.add_custom_world(&form("newdereth")).is_err());
        let slug = b.add_custom_world(&form("eor")).unwrap();
        assert!(b.set_custom_world_era(&slug, Some("newdereth")).is_err());
        assert_eq!(b.world(&slug).and_then(|w| w.era).as_deref(), Some("eor"));
        // One said to play it while it was offered keeps it.
        b.new_dereth = true;
        b.set_custom_world_era(&slug, Some("newdereth")).unwrap();
        b.new_dereth = false;
        b.set_custom_world_era(&slug, Some("newdereth"))
            .expect("the era it plays already");
        assert_eq!(
            b.world(&slug).and_then(|w| w.era).as_deref(),
            Some("newdereth")
        );
        // The data set built before is still played, and not built again.
        let overlay = dir.join("library").join("newdereth").join("overlay");
        std::fs::create_dir_all(&overlay).unwrap();
        b.state.newdereth = Some(dereth_launch::newdereth::Built {
            overlay: overlay.clone(),
            content: "aa11".into(),
            generation: 4,
            files: std::collections::BTreeMap::new(),
            converter: String::new(),
            pinned: String::new(),
            steps: 3,
            land: None,
        });
        assert_eq!(b.newdereth_overlay(), Some(overlay));
        let shared: Shared = Arc::new(Mutex::new(b));
        let never: &crate::ac2_look::RunTool<'_> = &|_, _, _| panic!("not built");
        let no_fetch = |_: &Path| -> Result<PathBuf, String> { panic!("not fetched") };
        assert_eq!(
            Backend::build_newdereth(&shared, never, &no_fetch, &|_, _| {}),
            Err(NEW_DERETH_HIDDEN.into())
        );
        // Offered again, the same launcher builds it.
        lock(&shared).new_dereth = true;
        assert_ne!(
            Backend::build_newdereth(&shared, never, &no_fetch, &|_, _| {}),
            Err(NEW_DERETH_HIDDEN.into())
        );
    }

    #[test]
    fn a_server_added_by_hand_is_a_world_and_goes_with_its_accounts() {
        let (mut b, _dir) = backend("custom");
        let slug = b
            .add_custom_world(&NewServer {
                name: "Home".into(),
                host: "127.0.0.1".into(),
                port: "9001".into(),
                ruleset: Some("PvP".into()),
                emulator: Emulator::ClassicAce,
                game: dereth_launch::world::Game::Dereth,
                era: Some("infiltration".into()),
            })
            .unwrap();
        assert!(b
            .snapshot()
            .worlds
            .iter()
            .any(|w| w.slug == slug && w.name == "Home"));
        assert_eq!(
            b.world(&slug).and_then(|w| w.era).as_deref(),
            Some("infiltration"),
            "the era the player gave it"
        );
        assert!(b.set_custom_world_era(&slug, Some("launch")).is_ok());
        assert_eq!(
            b.world(&slug).and_then(|w| w.era).as_deref(),
            Some("launch")
        );
        assert!(b.set_custom_world_era(&slug, Some("2003")).is_err());
        b.set_custom_world_era(&slug, None).expect("not said again");
        let v = b.world_view(&slug).unwrap();
        assert_eq!(v.world.ruleset.as_deref(), Some("PvP"));
        assert_eq!(v.world.emulator, Emulator::ClassicAce);
        // The form as the page sends it.
        let form: NewServer = serde_json::from_str(
            r#"{"name":"","host":"h","port":"9000","ruleset":null,"emulator":"classic_ace"}"#,
        )
        .unwrap();
        assert_eq!(form.emulator, Emulator::ClassicAce);
        assert_eq!(
            (v.world.era.as_deref(), v.world.era_source),
            (None, None),
            "it says no era: the end of retail"
        );
        assert_eq!(v.requires, SetKind::Modern);
        b.state.upsert_account(Account {
            world_slug: slug.clone(),
            username: "player".into(),
            label: None,
            remember: true,
            created_by_launcher: false,
        });
        b.remove_custom_world(&slug);
        assert!(b.world_view(&slug).is_err());
        assert!(b.state.accounts.is_empty());
    }

    #[test]
    fn a_server_that_answers_the_tracker_login_is_online_and_one_that_does_not_is_offline() {
        use std::net::UdpSocket;
        // A stand-in server on loopback that answers any packet with its own request.
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let mut buf = [0u8; 1500];
            if let Ok((n, from)) = server.recv_from(&mut buf) {
                assert!(dereth_launch::probe::is_reply(&buf[..n]));
                let _ = server.send_to(&dereth_launch::probe::request(), from);
            }
        });
        assert!(probe_host("127.0.0.1", port));
        let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
        assert!(!probe_host(
            "127.0.0.1",
            silent.local_addr().unwrap().port()
        ));

        let (mut b, _dir) = backend("probe");
        b.probed.insert("eulmore".into(), false);
        assert_eq!(b.world("eulmore").unwrap().state, WorldState::Offline);
    }

    /// A world starred in the world list is a favorite, which the list shows first, and the star
    /// is saved; taken away, it is not.
    #[test]
    fn a_world_starred_in_the_list_is_a_favorite_and_is_saved() {
        let (mut b, _dir) = backend("world-favorite");
        assert!(!b.world("eulmore").unwrap().favorite);
        b.set_world_favorite("eulmore", true);
        assert!(b.world("eulmore").unwrap().favorite);
        let (saved, _) = dereth_launch::state::LauncherState::load(&b.folders.config);
        assert_eq!(
            saved.favorite_worlds,
            ["eulmore"],
            "the star is in the launcher's file"
        );
        b.set_world_favorite("eulmore", false);
        assert!(!b.world("eulmore").unwrap().favorite);
    }

    /// The desktop shows an Empyrean world's era as being checked until it has asked the world,
    /// then the era the world says, or unknown when it says none; and it asks the worlds that
    /// answered again only while the page shows the worlds.
    #[test]
    fn an_empyrean_worlds_era_is_checked_until_asked_and_asked_again_only_while_shown() {
        use dereth_launch::status::LiveStatus;
        use dereth_launch::world::EraState;
        let (mut b, _dir) = backend("era-state");
        assert_eq!(b.world("eulmore").unwrap().era_state, EraState::Checking);
        b.probed.insert("eulmore".into(), true);
        assert_eq!(b.world("eulmore").unwrap().era_state, EraState::Unknown);
        b.live.insert(
            "eulmore".into(),
            LiveStatus {
                state: WorldState::Online,
                era: Some("infiltration".into()),
                ..LiveStatus::default()
            },
        );
        let w = b.world("eulmore").unwrap();
        assert_eq!(
            (w.era_state, w.era.as_deref()),
            (EraState::Known, Some("infiltration"))
        );
        assert_eq!(b.pings_due(), ["eulmore"]);
        b.set_worlds_shown(false);
        assert!(b.pings_due().is_empty(), "nothing is asked off screen");
        b.set_worlds_shown(true);
        assert_eq!(b.pings_due(), ["eulmore"]);
    }

    /// A stand-in for Empyrean's side of the status ping: a token for the hello, the status for
    /// the ask that carries it.
    #[test]
    fn a_server_that_answers_the_status_ping_tells_its_state_players_era_software_and_name() {
        use dereth_launch::probe::status_ping as sp;
        use std::net::UdpSocket;
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let token = sp::Token {
            window: 1,
            mac: [5; 16],
        };
        std::thread::spawn(move || {
            let mut buf = [0u8; 1500];
            for _ in 0..2 {
                let Ok((n, from)) = server.recv_from(&mut buf) else {
                    return;
                };
                let reply = match sp::parse_request(&buf[..n]) {
                    Some(sp::Request::Hello) => sp::token_reply(token),
                    Some(sp::Request::Ask(t)) if t == token => sp::StatusReply {
                        format_version: 1,
                        state: sp::WorldState::Open,
                        players: 4,
                        era: "infiltration".into(),
                        era_table_version: 1,
                        era_features: vec![0, 0, 0xdf],
                        software: "Empyrean".into(),
                        software_version: "0.2.0".into(),
                        world_name: "Loopback".into(),
                        month: None,
                        updates_files: None,
                    }
                    .encode(),
                    _ => return,
                };
                let _ = server.send_to(&reply, from);
            }
        });
        let live = ping_status("127.0.0.1", port).expect("answered");
        assert_eq!(live.state, WorldState::Online);
        assert_eq!(live.players, Some(4));
        assert_eq!(live.era.as_deref(), Some("infiltration"));

        // A server that does not answer it is asked no further.
        let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
        assert_eq!(
            ping_status("127.0.0.1", silent.local_addr().unwrap().port()),
            None
        );

        // A server the player added without a name is called what it says it is called.
        let (mut b, _dir) = backend("ping");
        let slug = b
            .add_custom_world(&NewServer {
                host: "127.0.0.1".into(),
                port: port.to_string(),
                ..NewServer::default()
            })
            .unwrap();
        b.live.insert(slug.clone(), live);
        let w = b.world(&slug).unwrap();
        assert_eq!(w.name, "Loopback");
        assert_eq!(w.emulator, Emulator::Empyrean);
        assert_eq!(w.emulator_version.as_deref(), Some("0.2.0"));
        assert_eq!(w.players, Some(4));
        assert_eq!(w.era_source, Some(Told::World));
        assert_eq!(w.features_source, Some(Told::World));
    }

    /// A world the player added plays the era they set for it only while it says none of its own:
    /// the era it says wins, whatever is set, and the one set plays again once it says none. The
    /// era that wins is the one the client is told and whose place package it is given.
    #[test]
    fn a_world_added_by_hand_plays_its_own_era_over_the_one_set_for_it() {
        use dereth_launch::status::LiveStatus;
        use dereth_launch::world::EraState;
        // What the client is told the era is, and the era of the place package it is given.
        let given = |w: &World| {
            (
                dereth_launch::launch::describe(w).era,
                dereth_launch::places::era_of(w).map(|e| e.name()),
            )
        };
        let (mut b, _dir) = backend("own-era");
        // An Empyrean world on this computer, as a hosted world is added.
        let slug = b
            .add_custom_world(&NewServer {
                host: "127.0.0.1".into(),
                port: "9000".into(),
                emulator: Emulator::Empyrean,
                era: Some("infiltration".into()),
                ..NewServer::default()
            })
            .unwrap();
        let w = b.world(&slug).unwrap();
        assert_eq!(
            (w.era.as_deref(), w.era_source),
            (Some("infiltration"), Some(Told::Player))
        );
        assert_eq!(
            given(&w),
            (Some("infiltration".into()), Some("infiltration"))
        );
        // Its status says the end of retail.
        b.live.insert(
            slug.clone(),
            LiveStatus {
                state: WorldState::Online,
                era: Some("eor".into()),
                software: Some("Empyrean".into()),
                ..LiveStatus::default()
            },
        );
        let w = b.world(&slug).unwrap();
        assert_eq!(
            (w.era.as_deref(), w.era_source, w.era_state),
            (Some("eor"), Some(Told::World), EraState::Known)
        );
        assert_eq!(given(&w), (Some("eor".into()), Some("eor")));
        b.set_custom_world_era(&slug, Some("launch")).unwrap();
        assert_eq!(
            given(&b.world(&slug).unwrap()),
            (Some("eor".into()), Some("eor")),
            "a setting changes nothing the world says"
        );
        // Saying none, it plays the one set for it.
        b.live.get_mut(&slug).unwrap().era = None;
        let w = b.world(&slug).unwrap();
        assert_eq!(
            (w.era.as_deref(), w.era_source),
            (Some("launch"), Some(Told::Player))
        );
        assert_eq!(given(&w), (Some("launch".into()), Some("launch")));
    }

    /// A world's era and systems are its own word, and a world that says none plays the end of
    /// retail; the page is given nothing to choose them with.
    #[test]
    fn a_world_plays_the_era_it_says_and_any_other_the_end_of_retail() {
        let (mut b, _dir) = backend("eras");
        let mut w = World::new("leafcull", "Leafcull");
        w.emulator = Emulator::Ace;
        w.endpoint = b.list.worlds()[0].endpoint.clone();
        b.list.worlds_mut().push(w);

        // Leafcull says nothing: the end of retail, from the later files.
        let w = b.world("leafcull").unwrap();
        assert_eq!((w.era.as_deref(), w.era_source), (None, None));
        assert_eq!(b.world_view("leafcull").unwrap().requires, SetKind::Modern);

        // Eulmore's status says its era and systems.
        b.live.insert(
            "eulmore".into(),
            dereth_launch::status::parse_world_document(
                br#"{"world_open":true,"version":"0.1.2","era":"infiltration","features":{"trade":false}}"#,
            )
            .unwrap(),
        );
        let w = b.world("eulmore").unwrap();
        assert_eq!(
            (w.era.as_deref(), w.era_source, w.features_source),
            (Some("infiltration"), Some(Told::World), Some(Told::World))
        );
        assert_eq!(w.emulator_version.as_deref(), Some("0.1.2"));
        assert_eq!(b.world_view("eulmore").unwrap().requires, SetKind::Classic);

        // Saying its era but not its systems, it has that era's whole table.
        b.live.get_mut("eulmore").unwrap().era_features = None;
        let w = b.world("eulmore").unwrap();
        assert_eq!((w.era_features.as_deref(), w.features_source), (None, None));
        let json = serde_json::to_string(&b.snapshot()).unwrap();
        assert!(!json.contains("world_eras"), "{json}");

        // A world the launcher's table knows plays the table's era, until it says its own; an era
        // it names alone has that era's whole table, not the systems the table gave another.
        let mut seedsow = World::new("seedsow", "Seedsow");
        seedsow.list_id = Some("394C58D0-885D-466B-B17F-D7E0B96FE3E2".into());
        dereth_launch::known::apply(&mut seedsow);
        seedsow.endpoint = b.list.worlds()[0].endpoint.clone();
        b.list.worlds_mut().push(seedsow);
        let w = b.world("seedsow").unwrap();
        assert_eq!(
            (w.era.as_deref(), w.era_source),
            (Some("infiltration"), Some(Told::World))
        );
        b.live.insert(
            "seedsow".into(),
            dereth_launch::status::parse_world_document(br#"{"world_open":true,"era":"eor"}"#)
                .unwrap(),
        );
        let w = b.world("seedsow").unwrap();
        assert_eq!(
            (w.era.as_deref(), w.era_features.as_deref()),
            (Some("eor"), None)
        );
    }

    #[test]
    fn a_classic_era_world_is_not_started_without_classic_data_files() {
        let (mut b, dir) = backend("classic-needed");
        b.list.worlds_mut()[0].era = Some("infiltration".into());
        let out = b.launch(choice(Some("pw")));
        assert!(
            matches!(&out, LaunchOutcome::Error { message } if message.contains("Infiltration data files")),
            "{out:?}"
        );
        // A Classic set's id is not taken as the Modern one.
        let classic = dir.join("feb2005");
        std::fs::create_dir_all(&classic).unwrap();
        std::fs::write(classic.join("portal.dat"), b"p").unwrap();
        std::fs::write(classic.join("cell.dat"), b"c").unwrap();
        let find = b.read_folder(&classic, Game::Dereth);
        let id = find.classic.as_ref().unwrap().id.clone();
        b.add_folder(find);
        b.list.worlds_mut()[0].era = None;
        let out = b.launch(Choice {
            dat_set_id: Some(id),
            ..choice(Some("pw"))
        });
        assert!(
            matches!(&out, LaunchOutcome::Error { message } if message.contains("Modern")),
            "{out:?}"
        );
    }

    /// Play Again's combination, saved with a set the player removed and then added again from the
    /// same folder, names the set added again, which has another id now.
    #[test]
    fn play_again_follows_its_data_files_when_they_are_removed_and_added_again() {
        let (mut b, dir) = backend("play-again-readd");
        let mine = dir.join("mine");
        write_dat_set(&mine, Iterations::END_OF_RETAIL);
        // Another set, of other files.
        let other = dir.join("other");
        write_dat_set(
            &other,
            Iterations {
                portal: Some(2000),
                ..Iterations::END_OF_RETAIL
            },
        );
        let find = b.read_folder(&mine, Game::Dereth);
        b.add_folder(find);
        let id = b
            .state
            .dat_sets
            .iter()
            .find(|s| s.path == mine)
            .unwrap()
            .id
            .clone();
        b.state.record_recent(Recent {
            world_slug: "eulmore".into(),
            account: "player".into(),
            client: ClientKind::Dereth,
            dat_set_id: Some(id.clone()),
            classic_set_id: None,
            last_played: 10,
        });
        b.delete_set(&id).unwrap();
        // Another folder takes the freed place first, so the set added again has another id.
        let find = b.read_folder(&other, Game::Dereth);
        b.add_folder(find);
        let find = b.read_folder(&mine, Game::Dereth);
        b.add_folder(find);
        let again = b
            .state
            .dat_sets
            .iter()
            .find(|s| s.path == mine)
            .unwrap()
            .id
            .clone();
        assert_ne!(again, id, "the set added again is a new entry");
        assert_eq!(
            b.state.recent[0].dat_set_id.as_deref(),
            Some(again.as_str())
        );
    }

    /// A combination whose data files are gone from the Library opens its world's page to choose
    /// others, rather than failing to start.
    #[test]
    fn a_combination_whose_data_files_are_gone_asks_for_others() {
        let (mut b, _dir) = backend("play-again-gone");
        let out = b.launch(Choice {
            dat_set_id: Some("removed-long-ago".into()),
            ..choice(Some("pw"))
        });
        assert!(
            matches!(&out, LaunchOutcome::ChooseSet { message } if message.contains("no longer in your Library")),
            "{out:?}"
        );
        let out = b.launch(Choice {
            classic_set_id: Some("gone-pair".into()),
            ..choice(Some("pw"))
        });
        assert!(matches!(out, LaunchOutcome::ChooseSet { .. }), "{out:?}");
    }

    /// A choice saved before a world said it plays Launch can't start the retail client on it.
    #[test]
    fn a_launch_world_is_not_started_on_the_retail_client() {
        let (mut b, _dir) = backend("retail-on-launch");
        b.list.worlds_mut()[0].era = Some("launch".into());
        let out = b.launch(Choice {
            client: ClientKind::Retail,
            ..choice(Some("pw"))
        });
        assert!(
            matches!(&out, LaunchOutcome::Error { message } if message.contains("can't play")),
            "{out:?}"
        );
    }

    /// A world that names an early month and says nothing of its files, as its status ping does,
    /// can't be played with the retail client: neither its page nor a saved choice starts it.
    /// Its server saying it opened the end of retail's own files brings the client back.
    #[test]
    fn a_month_the_retail_client_cannot_join_is_not_started_on_it() {
        use dereth_launch::status::LiveStatus;
        use dereth_launch::world::Month;
        let (mut b, _dir) = backend("retail-on-a-month");
        let refused = |b: &mut Backend| {
            let out = b.launch(Choice {
                client: ClientKind::Retail,
                ..choice(Some("pw"))
            });
            matches!(&out, LaunchOutcome::Error { message } if message.contains("can't play"))
        };
        assert!(b.world_view("eulmore").unwrap().retail_can_play);
        b.live.insert(
            "eulmore".into(),
            LiveStatus {
                era: Some("eor".into()),
                month: Month::of("2009-01-shifting-tactics", "Shifting Tactics", "2009-01-13"),
                ..LiveStatus::default()
            },
        );
        assert!(!b.world_view("eulmore").unwrap().retail_can_play);
        assert!(refused(&mut b));
        b.live.get_mut("eulmore").unwrap().dats = Some(Iterations::END_OF_RETAIL);
        assert!(b.world_view("eulmore").unwrap().retail_can_play);
        assert!(!refused(&mut b));
    }

    /// A world that updates a client's files is played with the retail client from a copy of its
    /// install, made once the launcher has a password to start with and again when it is gone.
    /// Removing the world lets go of the copy, which the next launcher removes.
    #[test]
    fn a_world_that_updates_files_is_played_from_its_own_copy_of_the_retail_client() {
        let (mut b, dir) = backend("retail-own-copy");
        let slug = b
            .add_custom_world(&NewServer {
                name: "Plate".into(),
                host: "127.0.0.1".into(),
                port: "9400".into(),
                ..NewServer::default()
            })
            .unwrap();
        b.live.insert(
            slug.clone(),
            LiveStatus {
                patching: Some(true),
                ..LiveStatus::default()
            },
        );
        let install = dir.join("retail");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join("acclient.exe"), b"no program").unwrap();
        std::fs::write(install.join("data.bin"), b"portal").unwrap();
        b.state.retail = Some(retail_in(&install));
        let view = b.world_view(&slug).unwrap();
        assert!(view.copies_retail && view.retail_can_play);
        assert!(!b.world_view("eulmore").unwrap().copies_retail);
        let library = b.library_dir();
        let shared: Shared = Arc::new(Mutex::new(b));
        let choice = |password| Choice {
            world_slug: slug.clone(),
            client: ClientKind::Retail,
            dat_set_id: None,
            ..choice(password)
        };
        let copies = library.join("retail-copies");
        let _ = Backend::play(&shared, choice(None));
        assert!(!copies.exists(), "no password to start with");

        let copy = if RETAIL_HERE {
            // The client in the copy is no program, so it is the copy's that doesn't start.
            let out = Backend::play(&shared, choice(Some("pw")));
            let first = copies.join("copy-1");
            let at = first.join("acclient.exe").display().to_string();
            assert!(
                matches!(&out, LaunchOutcome::Error { message } if message.contains(&at)),
                "{out:?}"
            );
            first
        } else {
            Backend::copy_retail_for_play(&shared, &slug).unwrap()
        };
        assert_eq!(std::fs::read(copy.join("data.bin")).unwrap(), b"portal");
        assert!(!lock(&shared).world_view(&slug).unwrap().copies_retail);
        std::fs::remove_dir_all(&copy).unwrap();
        assert!(lock(&shared).world_view(&slug).unwrap().copies_retail);
        let copy = Backend::copy_retail_for_play(&shared, &slug).unwrap();

        // A copy that lost the client gets it again, and keeps what the world wrote.
        let w = lock(&shared).world(&slug).unwrap();
        assert!(!lock(&shared).retail_copy_lost_files(&w));
        std::fs::write(copy.join("data.bin"), b"patched").unwrap();
        std::fs::remove_file(copy.join("acclient.exe")).unwrap();
        assert!(lock(&shared).retail_copy_lost_files(&w));
        assert_eq!(Backend::copy_retail_for_play(&shared, &slug).unwrap(), copy);
        assert!(copy.join("acclient.exe").is_file());
        assert_eq!(std::fs::read(copy.join("data.bin")).unwrap(), b"patched");

        // One another launcher is giving its files back is said to be.
        let held = dereth_launch::copy::lock_copy(&copy).unwrap();
        let why = Backend::copy_retail_for_play(&shared, &slug).unwrap_err();
        assert!(why.contains("another launcher"), "{why}");
        assert!(lock(&shared).job.is_none());
        drop(held);

        // A launcher that can't read what is recorded removes none.
        let state = dir.join("state").join(dereth_launch::state::STATE_FILE);
        let recorded = std::fs::read(&state).unwrap();
        std::fs::write(&state, b"{ not a state").unwrap();
        let start = || {
            Backend::new(
                Folders::single(dir.join("state")),
                Vec::new(),
                None,
                Box::new(MemoryVault::default()),
                "memory",
                None,
            )
        };
        drop(start());
        assert!(copy.exists());
        std::fs::write(&state, recorded).unwrap();

        lock(&shared).remove_custom_world(&slug);
        assert!(lock(&shared).state.retail_copies.is_empty());
        // One whose world is gone by the time it is made leaves none.
        Backend::copy_retail_for_play(&shared, &slug).unwrap_err();
        let mut left = std::fs::read_dir(&copies).unwrap().flatten();
        assert!(left.all(|e| e.path() == copy || !e.path().is_dir()));
        let again = Backend::new(
            Folders::single(dir.join("state")),
            Vec::new(),
            None,
            Box::new(MemoryVault::default()),
            "memory",
            None,
        );
        assert!(!copy.exists() && install.join("data.bin").exists());
        drop(again);
    }

    /// The retail client in the folder `path`, as the Library keeps it.
    fn retail_in(path: &Path) -> Installation {
        Installation {
            id: "r".into(),
            path: path.to_owned(),
            exe: "acclient.exe".into(),
            kind: ClientKind::Retail,
            client_id: "acclient-6096".into(),
            version: None,
            build_date: None,
            net_version: Some("1802".into()),
            identified_by: dereth_launch::install::IdentifiedBy::ExeSha256,
            modifications: vec![],
            multi_instance: true,
            own_dats: Iterations::END_OF_RETAIL,
            verified_at: None,
            manifest_result: None,
            downloaded: false,
        }
    }

    /// A hosted world says that it updates files in its settings, before its server says so.
    #[test]
    fn a_hosted_world_that_updates_files_is_known_by_its_settings() {
        let (mut b, _dir) = backend("hosted-patches");
        let (host, slug) = hosted_empyrean(&mut b, "eor");
        b.refresh_hosted();
        assert!(!b.world(&slug).unwrap().patches());
        let file = host.join("empyrean.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        let text = format!("{text}\n[ddd]\nenable_dat_patching = true\n");
        std::fs::write(&file, text).unwrap();
        b.refresh_hosted();
        assert!(b.world(&slug).unwrap().patches());
    }

    /// A Launch world is drawn from the February 2005 pair, its month laid over it: the 1999 pair
    /// is not offered for it, and the launcher asks for the Library's Infiltration set.
    #[test]
    fn a_launch_world_takes_the_pair_its_server_opened_the_february_2005_one_when_it_says_none() {
        let (mut b, dir) = backend("launch-pair");
        b.list.worlds_mut()[0].era = Some("launch".into());
        let original = dir.join("nov1999");
        dereth_launch::testing::write_classic_set(&original, 105, 67);
        let find = b.read_folder(&original, Game::Dereth);
        let id = find.classic.as_ref().unwrap().id.clone();
        b.add_folder(find);
        assert!(b.world_view("eulmore").unwrap().classic_sets.is_empty());
        let out = b.launch(Choice {
            classic_set_id: Some(id),
            ..choice(Some("pw"))
        });
        assert!(
            matches!(&out, LaunchOutcome::Error { message } if message.contains("Infiltration data files")),
            "{out:?}"
        );
        let feb = dir.join("feb2005");
        dereth_launch::testing::write_classic_set(&feb, 2112, 1593);
        let find = b.read_folder(&feb, Game::Dereth);
        b.add_folder(find);
        let view = b.world_view("eulmore").unwrap();
        assert_eq!(view.requires, SetKind::Classic);
        assert!(!view.launch_pair);
        assert_eq!(view.classic_sets.len(), 1);
        assert_eq!(view.classic_sets[0].path, feb);
        // A Launch world whose server says it opened the 1999 files (one restoring no month) is
        // offered those instead.
        b.list.worlds_mut()[0].dats.served = Some(dereth_launch::Iterations {
            portal: Some(105),
            cell: Some(67),
            ..dereth_launch::Iterations::default()
        });
        let view = b.world_view("eulmore").unwrap();
        assert!(view.launch_pair);
        assert_eq!(view.classic_sets.len(), 1);
        assert_eq!(view.classic_sets[0].path, original);
    }

    #[cfg(unix)]
    #[test]
    fn the_dereth_client_is_given_the_classic_set_and_the_era_the_world_says() {
        let (mut b, dir) = backend("classic-play");
        let classic = dir.join("feb2005");
        std::fs::create_dir_all(&classic).unwrap();
        std::fs::write(classic.join("portal.dat"), b"p").unwrap();
        std::fs::write(classic.join("cell.dat"), b"c").unwrap();
        let find = b.read_folder(&classic, Game::Dereth);
        let id = find.classic.as_ref().unwrap().id.clone();
        b.add_folder(find);
        b.live.insert(
            "eulmore".into(),
            LiveStatus {
                era: Some("infiltration".into()),
                era_features: Some("aetheria=true".into()),
                ..LiveStatus::default()
            },
        );
        let systems = dereth_launch::launch::describe(&b.world("eulmore").unwrap())
            .era_features
            .expect("the systems it says");
        let out = b.launch(Choice {
            classic_set_id: Some(id.clone()),
            ..choice(Some("pw"))
        });
        assert!(matches!(out, LaunchOutcome::Launched { .. }), "{out:?}");
        b.running.remove(0).child.wait().unwrap();
        let args = std::fs::read_to_string(dir.join("client/args.txt")).unwrap();
        assert!(
            args.contains(&format!("--classic-dat-dir {}", classic.display()))
                && args.contains(&format!("--era infiltration --era-features {systems}")),
            "{args}"
        );
        assert_eq!(
            b.state.recent[0].classic_set_id.as_deref(),
            Some(id.as_str())
        );
    }

    #[test]
    fn the_last_copy_of_the_list_is_on_screen_at_start() {
        let dir = tmp("list-copy");
        let folders = Folders::single(dir.join("state"));
        ListCache {
            fetched_at: now(),
            list: "<ArrayOfServerItem><ServerItem><name>Leafcull</name><server_host>l.example</server_host>\
                   <server_port>9000</server_port><type>PvE</type></ServerItem></ArrayOfServerItem>"
                .into(),
            hub: Vec::new(),
            // The sources the launcher below reads: none.
            sources: Vec::new(),
        }
        .save(&folders.data)
        .unwrap();
        let b = without_built_in_worlds(Backend::new(
            folders,
            Vec::new(),
            None,
            Box::new(MemoryVault::default()),
            "memory",
            None,
        ));
        let s = b.snapshot();
        assert_eq!(s.worlds.len(), 1);
        assert_eq!(s.worlds[0].slug, "leafcull");
        assert!(s.list_fetched_at.is_some());
        assert!(!b.list.wants_reading(now()), "fresh: no fetch at start");
        assert_eq!(s.eras.len(), eras::eras(true).len());
    }

    /// A launcher started on another hub's list (`DERETH_HUB_LIST`) reads that hub's list at
    /// start, however fresh the copy of the network's, and the launcher started after it on the
    /// usual sources reads the network's again, however fresh the other hub's copy.
    #[test]
    fn a_launcher_on_another_hubs_list_reads_it_at_start_and_the_next_reads_the_networks_again() {
        const DEV: &str = "https://dev-hub.example.org/v1/servers";
        let page = |name: &str| {
            serde_json::json!({"data": [{"slug": serverlist::slug_for(name), "name": name,
                "isDemo": false, "emulator": {"family": "ACE"},
                "endpoint": {"mode": "manual", "address": "127.0.0.1", "port": 9}}],
                "nextOffset": null})
            .to_string()
        };
        let dir = tmp("list-other-hub");
        let folders = Folders::single(dir.join("state"));
        let usual = serverlist::sources(None);
        ListCache {
            fetched_at: now(),
            hub: vec![page("Leafcull")],
            sources: serverlist::source_urls(&usual),
            ..ListCache::default()
        }
        .save(&folders.data)
        .unwrap();
        let launcher = |sources: Vec<ListSource>| -> Shared {
            Arc::new(Mutex::new(without_built_in_worlds(Backend::new(
                folders.clone(),
                sources,
                None,
                Box::new(MemoryVault::default()),
                "memory",
                None,
            ))))
        };
        let slugs = |shared: &Shared| -> Vec<String> {
            lock(shared)
                .snapshot()
                .worlds
                .into_iter()
                .map(|w| w.slug)
                .collect()
        };

        let on_dev = launcher(serverlist::sources_from(None, Some(DEV)));
        assert!(slugs(&on_dev).is_empty(), "the network's copy is not shown");
        assert!(
            lock(&on_dev).list.wants_reading(now()),
            "the dev hub's list is read at start"
        );
        let dev_page = page("Dev World");
        Backend::refresh_with(&on_dev, move |url| {
            assert!(url.starts_with(DEV), "{url}");
            Ok(dev_page.clone().into_bytes())
        })
        .join()
        .unwrap();
        assert_eq!(slugs(&on_dev), ["dev-world"]);

        let after = launcher(usual);
        assert!(slugs(&after).is_empty(), "the dev hub's copy is not shown");
        assert!(
            lock(&after).list.wants_reading(now()),
            "the network's list is read again"
        );
    }

    /// The list the launcher fetches by default comes from the hub, or from the community's own
    /// list when the hub does not answer with its list, and becomes the day's copy; when neither
    /// answers with a list that shows a world, the last copy's worlds stay on screen and the list is
    /// unavailable. A world keeps its key, and what is remembered under it, whichever list it came
    /// from.
    #[test]
    fn the_community_list_stands_in_for_the_hub_and_neither_answering_keeps_the_last_copy() {
        use serverlist::{COMMUNITY_LIST_URL, HUB_LIST_URL};
        let list_of = |names: &[&str]| {
            let items: String = names
                .iter()
                .map(|n| format!("<ServerItem><name>{n}</name></ServerItem>"))
                .collect();
            format!("<ArrayOfServerItem>{items}</ArrayOfServerItem>")
        };
        // The hub lists the world under a slug of its own; its address is this machine's.
        let hub_page = serde_json::json!({"data": [{"slug": "leafcull", "name": "Leafcull Isle",
            "isDemo": false, "emulator": {"family": "ACE"},
            "endpoint": {"mode": "manual", "address": "127.0.0.1", "port": 9}}],
            "nextOffset": null})
        .to_string();
        let dir = tmp("list-sources");
        let folders = Folders::single(dir.join("state"));
        ListCache {
            fetched_at: 1,
            list: list_of(&["Leafcull Isle"]),
            hub: Vec::new(),
            sources: serverlist::source_urls(&serverlist::sources(None)),
        }
        .save(&folders.data)
        .unwrap();
        let shared: Shared = Arc::new(Mutex::new(without_built_in_worlds(Backend::new(
            folders.clone(),
            serverlist::sources(None),
            None,
            Box::new(MemoryVault::default()),
            "memory",
            None,
        ))));
        lock(&shared).state.record_recent(Recent {
            world_slug: "leafcull-isle".into(),
            account: "player".into(),
            client: ClientKind::Dereth,
            dat_set_id: None,
            classic_set_id: None,
            last_played: 1,
        });
        let slugs = || -> Vec<String> {
            lock(&shared)
                .snapshot()
                .worlds
                .into_iter()
                .map(|w| w.slug)
                .collect()
        };
        let remembered = || -> Vec<String> {
            let b = lock(&shared);
            b.state
                .recent
                .iter()
                .map(|r| r.world_slug.clone())
                .collect()
        };
        assert_eq!(
            slugs(),
            ["leafcull-isle"],
            "the last copy, before any fetch"
        );

        let fetch = |hub: Result<String, &'static str>, community: Result<String, &'static str>| {
            let asked = Arc::new(Mutex::new(Vec::new()));
            let ask = asked.clone();
            Backend::refresh_with(&shared, move |url| {
                ask.lock().unwrap().push(url.to_owned());
                let answer = if url.starts_with(HUB_LIST_URL) {
                    hub.clone()
                } else {
                    community.clone()
                };
                answer
                    .map(String::into_bytes)
                    .map_err(|e| format!("{url}: {e}"))
            })
            .join()
            .unwrap();
            let asked = asked.lock().unwrap().clone();
            asked
        };

        let asked = fetch(Ok(hub_page.clone()), Ok(list_of(&["Eulmore"])));
        assert_eq!(asked.len(), 1, "{asked:?}: the hub answered");
        assert!(asked[0].starts_with(HUB_LIST_URL), "{asked:?}");
        assert_eq!(
            slugs(),
            ["leafcull-isle"],
            "kept under its name, not the hub's slug"
        );
        assert_eq!(
            remembered(),
            ["leafcull-isle"],
            "and what was remembered with it"
        );
        assert_eq!(lock(&shared).list_state, ListState::Loaded);
        let copy = ListCache::load(&folders.data).unwrap();
        assert_eq!(
            copy.hub,
            std::slice::from_ref(&hub_page),
            "the hub's list is the day's copy"
        );

        let started = now();
        let asked = fetch(
            Err("http status: 502"),
            Ok(list_of(&["Leafcull Isle", "Eulmore"])),
        );
        assert_eq!(asked.len(), 2, "{asked:?}");
        assert!(asked[0].starts_with(HUB_LIST_URL), "{asked:?}");
        assert_eq!(asked[1], COMMUNITY_LIST_URL);
        assert_eq!(slugs(), ["leafcull-isle", "eulmore"]);
        assert_eq!(remembered(), ["leafcull-isle"]);
        assert_eq!(lock(&shared).list_state, ListState::Loaded);
        assert_eq!(lock(&shared).list_error, None);
        let copy = ListCache::load(&folders.data).unwrap();
        assert_eq!(
            copy.list,
            list_of(&["Leafcull Isle", "Eulmore"]),
            "the community's list is the day's copy"
        );
        assert!(copy.hub.is_empty() && copy.fetched_at >= started);

        fetch(Err("connection refused"), Err("connection refused"));
        assert_eq!(
            slugs(),
            ["leafcull-isle", "eulmore"],
            "the last copy's worlds stay"
        );
        assert_eq!(lock(&shared).list_state, ListState::Unavailable);
        let error = lock(&shared).list_error.clone().unwrap();
        assert!(
            error.contains(HUB_LIST_URL) && error.contains(COMMUNITY_LIST_URL),
            "{error}"
        );
        assert_eq!(
            ListCache::load(&folders.data).as_ref(),
            Some(&copy),
            "the copy is kept as it was"
        );

        // Lists that show no world are no answer either: nothing empty takes the place of the
        // worlds on screen or of the day's copy.
        let empty_hub = serde_json::json!({"data": [], "total": 0, "nextOffset": null}).to_string();
        fetch(Ok(empty_hub), Ok(list_of(&[])));
        assert_eq!(slugs(), ["leafcull-isle", "eulmore"]);
        assert_eq!(remembered(), ["leafcull-isle"]);
        assert_eq!(lock(&shared).list_state, ListState::Unavailable);
        assert_eq!(
            ListCache::load(&folders.data),
            Some(copy),
            "an empty list is never the day's copy"
        );
    }

    /// The window shows the same worlds as the web client's front page from the same answers: the
    /// hub's list, with how many are on as the hub has it, or the community's own when the hub does
    /// not answer.
    #[test]
    fn the_window_shows_the_worlds_every_launcher_shows_from_the_same_answers() {
        use dereth_launch::testing::world_list as fixture;
        let dir = tmp("same-worlds");
        let shared: Shared = Arc::new(Mutex::new(without_built_in_worlds(Backend::new(
            Folders::single(dir.join("state")),
            serverlist::sources(None),
            None,
            Box::new(MemoryVault::default()),
            "memory",
            None,
        ))));
        let read = |hub_answers: bool| {
            Backend::refresh_with(&shared, fixture::fetch(hub_answers))
                .join()
                .unwrap();
            let b = lock(&shared);
            assert_eq!(b.list_state, ListState::Loaded);
            b.snapshot()
                .worlds
                .iter()
                .map(fixture::summary)
                .collect::<Vec<_>>()
        };
        assert_eq!(read(true), fixture::from_the_hub());
        assert_eq!(read(false), fixture::from_the_community());
    }

    #[test]
    fn play_again_forgets_a_world_the_list_no_longer_names_but_not_on_an_empty_list() {
        let (mut b, dir) = backend("unlisted");
        for world in ["eulmore", "gone"] {
            b.state.record_recent(Recent {
                world_slug: world.into(),
                account: "player".into(),
                client: ClientKind::Dereth,
                dat_set_id: None,
                classic_set_id: None,
                last_played: 1,
            });
        }
        let all = b.list.worlds().to_vec();
        b.list.worlds_mut().clear();
        b.forget_unlisted();
        assert_eq!(b.state.recent.len(), 2, "an empty list forgets nothing");
        *b.list.worlds_mut() = all;
        b.forget_unlisted();
        assert_eq!(
            b.state
                .recent
                .iter()
                .map(|r| r.world_slug.as_str())
                .collect::<Vec<_>>(),
            ["eulmore"]
        );
        let (saved, _) = LauncherState::load(&dir.join("state"));
        assert_eq!(saved.recent.len(), 1, "and the history on disk with it");
    }

    /// The first start asks which interface the Dereth client plays in, until the launcher keeps
    /// an answer as the default for every world; the launcher started again does not ask, nor does
    /// one whose client's preferences name the answer an earlier launcher wrote there. The
    /// default reaches the client on its command line, with the world's name.
    #[test]
    fn the_launcher_asks_for_the_interface_until_it_keeps_a_default_for_every_world() {
        let (mut b, dir) = backend("interface");
        let file = dir.join("settings").join("UserPreferences.ini");
        let view = b
            .snapshot()
            .interface
            .expect("the client keeps preferences");
        assert_eq!(view.chosen, None, "nothing chosen: the page asks");
        assert_eq!(
            view.offers.iter().map(|o| o.name).collect::<Vec<_>>(),
            ["Horizon", "Modern", "Fixed", "Classic"]
        );
        let json = serde_json::to_string(&b.snapshot()).unwrap();
        assert!(json.contains("\"interface\":{\"chosen\":null"), "{json}");

        assert!(b.set_interface("Retail").is_err());
        b.set_interface("classic").unwrap();
        assert_eq!(b.snapshot().interface.unwrap().chosen, Some("Classic"));
        assert!(!file.exists(), "the client's own file is the client's");
        // Changed while a Dereth client runs: the next start takes it.
        b.running.push(running_game(
            &b.world("eulmore").unwrap(),
            ClientKind::Dereth,
        ));
        b.set_interface("Modern").unwrap();
        b.running.remove(0).child.wait().unwrap();

        let again = Backend::new(
            Folders::single(dir.join("state")),
            Vec::new(),
            None,
            Box::new(MemoryVault::default()),
            "memory",
            Some(file.clone()),
        );
        assert_eq!(again.snapshot().interface.unwrap().chosen, Some("Modern"));

        // An earlier launcher's answer, in the client's file, is the default from now on, and
        // the client's later saves of the file do not move it.
        let earlier = dir.join("earlier");
        std::fs::create_dir_all(&earlier).unwrap();
        let earlier_file = earlier.join("UserPreferences.ini");
        std::fs::write(
            &earlier_file,
            "[UI]
Interface=Classic
",
        )
        .unwrap();
        let open = || {
            Backend::new(
                Folders::single(earlier.join("state")),
                Vec::new(),
                None,
                Box::new(MemoryVault::default()),
                "memory",
                Some(earlier_file.clone()),
            )
        };
        assert_eq!(open().snapshot().interface.unwrap().chosen, Some("Classic"));
        std::fs::write(
            &earlier_file,
            "[UI]
Interface=Horizon
",
        )
        .unwrap();
        assert_eq!(open().snapshot().interface.unwrap().chosen, Some("Classic"));

        // With no preferences at all, nothing is asked.
        let none = Backend::new(
            Folders::single(dir.join("state")),
            Vec::new(),
            None,
            Box::new(MemoryVault::default()),
            "memory",
            None,
        );
        assert!(none.snapshot().interface.is_none());
    }

    /// A row of the hub's list: the world `name` on this machine's discard port, its status
    /// `state` (a heartbeat's, counting until `expires`, when `expires` is given).
    fn hub_row(
        name: &str,
        state: &str,
        players: Option<u32>,
        expires: Option<&str>,
    ) -> serde_json::Value {
        let status = match expires {
            Some(at) => serde_json::json!({"state": state, "playersOnline": players,
                "source": "server-heartbeat", "expiresAt": at,
                "playersKind": "connected-characters"}),
            None => serde_json::json!({"state": state, "playersOnline": null}),
        };
        serde_json::json!({"slug": serverlist::slug_for(name), "name": name, "isDemo": false,
            "emulator": {"family": "ACE"},
            "endpoint": {"mode": "manual", "address": "127.0.0.1", "port": 9},
            "status": status})
    }

    /// A page of the hub's list holding `rows`, the next starting at `next`.
    fn hub_page_of(rows: &[serde_json::Value], next: Option<u64>) -> String {
        serde_json::json!({"data": rows, "nextOffset": next, "total": rows.len()}).to_string()
    }

    /// The expiry of a heartbeat that counts for as long as any test runs, and of one long past.
    const LATER: &str = "2999-01-01T00:00:00.000Z";
    const LONG_AGO: &str = "2000-01-01T00:00:00.000Z";

    /// A launcher whose day's copy of the list is `copy`, read from the usual sources, or from the
    /// `Servers.xml` `named` alone.
    /// A launcher reading the usual sources, or the list `named` alone, with `copy` kept as the
    /// day's copy of what they gave.
    fn launcher_with(name: &str, copy: &ListCache, named: Option<&str>) -> (Shared, Scratch) {
        let dir = tmp(name);
        let folders = Folders::single(dir.join("state"));
        let sources = serverlist::sources(named);
        ListCache {
            sources: serverlist::source_urls(&sources),
            ..copy.clone()
        }
        .save(&folders.data)
        .unwrap();
        let b = Backend::new(
            folders,
            sources,
            None,
            Box::new(MemoryVault::default()),
            "memory",
            None,
        );
        (Arc::new(Mutex::new(b)), dir)
    }

    /// The state and players a world is shown with.
    fn seen(shared: &Shared, slug: &str) -> (WorldState, Option<u32>) {
        let w = lock(shared).world(slug).unwrap();
        (w.state, w.players)
    }

    /// What was asked of a stand-in for the hub.
    type Asked = Arc<Mutex<Vec<String>>>;

    /// A stand-in for the hub that answers the addresses asked with `answers`, in order, and
    /// records them.
    fn stand_in(
        answers: Vec<Result<String, &'static str>>,
    ) -> (
        Asked,
        impl FnMut(&str) -> Result<Vec<u8>, String> + Send + 'static,
    ) {
        let asked: Asked = Arc::new(Mutex::new(Vec::new()));
        let ask = asked.clone();
        let get = move |url: &str| {
            let mut asked = ask.lock().unwrap();
            asked.push(url.to_owned());
            answers
                .get(asked.len() - 1)
                .cloned()
                .unwrap_or(Err("no answer"))
                .map(String::into_bytes)
                .map_err(|e| format!("{url}: {e}"))
        };
        (asked, get)
    }

    /// The day's copy holds the hub's list as it was: none of its status is shown. The hub's list,
    /// read again a page at a time about once a minute, gives each world's state and players, an
    /// ACE world's included; a read that fails changes nothing, and a heartbeat past its expiry
    /// leaves the world to its probe.
    #[test]
    fn the_hubs_list_read_once_a_minute_shows_an_ace_worlds_state_and_players() {
        use serverlist::HUB_LIST_URL;
        let copy = ListCache {
            fetched_at: now(),
            list: String::new(),
            hub: vec![hub_page_of(
                &[
                    hub_row("Coldeve", "online", Some(99), Some(LATER)),
                    hub_row("Frostfell", "online", Some(5), Some(LATER)),
                ],
                None,
            )],
            ..ListCache::default()
        };
        let (shared, _dir) = launcher_with("hub-status", &copy, None);
        assert_eq!(
            seen(&shared, "coldeve"),
            (WorldState::Unknown, None),
            "nothing from the copy, however fresh"
        );
        // Neither answered the server-tracker login: down, until the hub says otherwise.
        lock(&shared).probed.insert("coldeve".into(), false);
        lock(&shared).probed.insert("frostfell".into(), false);
        assert_eq!(seen(&shared, "coldeve"), (WorldState::Offline, None));

        let t0 = now();
        let (asked, get) = stand_in(vec![
            Ok(hub_page_of(
                &[hub_row("Coldeve", "online", Some(12), Some(LATER))],
                Some(100),
            )),
            Ok(hub_page_of(
                &[hub_row("Frostfell", "maintenance", Some(0), Some(LATER))],
                None,
            )),
        ]);
        Backend::read_hub_status_at(&shared, t0, get)
            .expect("a read is due at once")
            .join()
            .unwrap();
        assert_eq!(
            *asked.lock().unwrap(),
            [
                format!("{HUB_LIST_URL}?game=all&limit=100&offset=0"),
                format!("{HUB_LIST_URL}?game=all&limit=100&offset=100")
            ],
            "one list, a page at a time"
        );
        assert_eq!(seen(&shared, "coldeve"), (WorldState::Online, Some(12)));
        assert_eq!(seen(&shared, "frostfell"), (WorldState::Starting, Some(0)));
        // The world's own answer (Empyrean's status ping) goes before the hub's word.
        lock(&shared).live.insert(
            "frostfell".into(),
            LiveStatus {
                state: WorldState::Online,
                players: Some(3),
                ..LiveStatus::default()
            },
        );
        assert_eq!(seen(&shared, "frostfell"), (WorldState::Online, Some(3)));
        lock(&shared).live.remove("frostfell");
        let json = serde_json::to_string(&lock(&shared).snapshot()).unwrap();
        assert!(json.contains("\"players\":12"), "{json}");

        let (asked, get) = stand_in(Vec::new());
        assert!(
            Backend::read_hub_status_at(&shared, t0 + 59, get).is_none(),
            "not within the minute"
        );
        assert!(asked.lock().unwrap().is_empty());

        let (asked, get) = stand_in(vec![Err("connection refused")]);
        Backend::read_hub_status_at(&shared, t0 + 60, get)
            .expect("due a minute later")
            .join()
            .unwrap();
        assert_eq!(asked.lock().unwrap().len(), 1, "the hub alone is asked");
        assert_eq!(
            seen(&shared, "coldeve"),
            (WorldState::Online, Some(12)),
            "a failed read changes nothing"
        );

        let (_, get) = stand_in(vec![Ok(hub_page_of(
            &[
                hub_row("Coldeve", "online", Some(12), Some(LONG_AGO)),
                hub_row("Frostfell", "unknown", None, None),
            ],
            None,
        ))]);
        lock(&shared).probed.insert("frostfell".into(), true);
        Backend::read_hub_status_at(&shared, t0 + 120, get)
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(
            seen(&shared, "coldeve"),
            (WorldState::Offline, None),
            "an expired heartbeat leaves the world to its probe"
        );
        assert_eq!(seen(&shared, "frostfell"), (WorldState::Online, None));
    }

    /// The refresh button's list, when it is the hub's, brings each world's status at once. The
    /// community's list read in its place brings none, nor does a list the player names, and no
    /// status is read while either is shown.
    #[test]
    fn the_refresh_buttons_hub_list_brings_the_status_and_no_other_list_does() {
        let xml = "<ArrayOfServerItem><ServerItem><name>Coldeve</name>\
                   <server_host>127.0.0.1</server_host><server_port>9</server_port>\
                   </ServerItem></ArrayOfServerItem>";
        let community = ListCache {
            fetched_at: now(),
            list: xml.into(),
            ..ListCache::default()
        };
        let (shared, dir) = launcher_with("hub-refresh", &community, None);
        let (_, get) = stand_in(Vec::new());
        assert!(
            Backend::read_hub_status_at(&shared, now(), get).is_none(),
            "the community's list is on screen"
        );

        let hub = hub_page_of(&[hub_row("Coldeve", "online", Some(31), Some(LATER))], None);
        Backend::refresh_with(&shared, move |url| {
            assert!(url.starts_with(serverlist::HUB_LIST_URL), "{url}");
            Ok(hub.clone().into_bytes())
        })
        .join()
        .unwrap();
        assert_eq!(seen(&shared, "coldeve"), (WorldState::Online, Some(31)));
        let (_, get) = stand_in(Vec::new());
        assert!(
            Backend::read_hub_status_at(&shared, now() + 30, get).is_none(),
            "the list just fetched counts as a read"
        );

        Backend::refresh_with(&shared, move |url| {
            if url.starts_with(serverlist::HUB_LIST_URL) {
                Err("http status: 502".into())
            } else {
                Ok(xml.as_bytes().to_vec())
            }
        })
        .join()
        .unwrap();
        assert_eq!(
            seen(&shared, "coldeve").1,
            None,
            "the community's list says nothing of players"
        );
        let (_, get) = stand_in(Vec::new());
        assert!(Backend::read_hub_status_at(&shared, now() + 600, get).is_none());
        drop(dir);

        let hub_copy = ListCache {
            fetched_at: now(),
            hub: vec![hub_page_of(
                &[hub_row("Coldeve", "online", Some(31), Some(LATER))],
                None,
            )],
            ..ListCache::default()
        };
        let (shared, _dir) = launcher_with(
            "hub-named",
            &hub_copy,
            Some("https://lists.example/Servers.xml"),
        );
        let (asked, get) = stand_in(Vec::new());
        assert!(Backend::read_hub_status_at(&shared, now(), get).is_none());
        assert!(
            asked.lock().unwrap().is_empty(),
            "a named list is read alone, and says nothing of status"
        );
        assert_eq!(seen(&shared, "coldeve"), (WorldState::Unknown, None));
    }

    /// A game the launcher "started" on `world`: this test program again, listing its tests,
    /// which ends at once.
    fn running_game(world: &World, kind: ClientKind) -> Running {
        let child = crate::spawn::command(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        Running {
            child,
            world_slug: world.slug.clone(),
            account: "player".into(),
            kind,
            multi_instance: true,
            dat_set_id: None,
            activity: Activity::new(world, kind, None, 1_700_000_000),
            log: None,
            started: Instant::now(),
            relay: None,
        }
    }

    /// A launcher with an empty state folder lists AC1999, and so does one whose file still says it
    /// was turned off; nothing is asked of it here.
    #[test]
    fn a_new_launcher_lists_ac1999_whatever_an_old_state_file_says() {
        let dir = tmp("relayed-new");
        let folders = Folders::single(dir.join("state"));
        let listed = |folders: &Folders| {
            let b = Backend::new(
                folders.clone(),
                Vec::new(),
                None,
                Box::new(MemoryVault::default()),
                "memory",
                None,
            );
            b.snapshot().worlds.iter().any(|w| w.slug == "ac1999")
        };
        assert!(listed(&folders), "an empty state folder");
        std::fs::create_dir_all(&folders.data).unwrap();
        std::fs::write(
            folders.data.join(dereth_launch::state::STATE_FILE),
            r#"{"schema": 1, "settings": {"relayed_worlds": false}}"#,
        )
        .unwrap();
        assert!(listed(&folders), "a file that had it turned off");
    }

    /// A client started by a launcher that reads another hub's list is told that hub, for the count
    /// of players it reports; one started by a launcher on the network's own list is told nothing.
    /// The Dereth client and Auberean are told alike.
    #[test]
    fn a_client_reports_its_players_to_the_hub_whose_list_the_launcher_reads() {
        const DEV: &str = "https://dev-hub.example.org/v1/servers";
        let dir = tmp("player-count-hub");
        let told = |sources: Vec<ListSource>| {
            let b = Backend::new(
                Folders::single(dir.join("state")),
                sources,
                None,
                Box::new(MemoryVault::default()),
                "memory",
                None,
            );
            let mut command = crate::spawn::command("auberean");
            b.report_players_to_hub(&mut command);
            // What the hub adds: every command keeps the GitHub token out (crate::spawn).
            command
                .get_envs()
                .filter(|(name, _)| *name != std::ffi::OsStr::new(crate::github::TOKEN_VAR))
                .map(|(k, v)| (k.to_owned(), v.map(std::ffi::OsStr::to_owned)))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            told(serverlist::sources_from(None, Some(DEV))),
            [(
                std::ffi::OsString::from(serverlist::PLAYER_COUNT_HUB_ENV),
                Some(std::ffi::OsString::from("https://dev-hub.example.org"))
            )]
        );
        assert!(told(serverlist::sources(None)).is_empty());
        assert_eq!(serverlist::PLAYER_COUNT_HUB_ENV, "DERETH_PLAYER_COUNT_HUB");
    }

    /// A launcher with an empty state folder lists Icefire in Asheron's Call 2's realm, and so does
    /// one whose file is from before it was listed; nothing is asked of it here.
    #[test]
    fn a_new_launcher_lists_icefire_whatever_an_old_state_file_says() {
        let dir = tmp("icefire-new");
        let folders = Folders::single(dir.join("state"));
        let icefire = |folders: &Folders| {
            let b = Backend::new(
                folders.clone(),
                Vec::new(),
                None,
                Box::new(MemoryVault::default()),
                "memory",
                None,
            );
            b.snapshot()
                .worlds
                .into_iter()
                .find(|w| w.slug == "icefire")
        };
        let w = icefire(&folders).expect("an empty state folder");
        assert_eq!((w.game, w.emulator), (Game::Auberean, Emulator::Icefire));
        assert_eq!(w.state, WorldState::Unknown);
        std::fs::create_dir_all(&folders.data).unwrap();
        std::fs::write(
            folders.data.join(dereth_launch::state::STATE_FILE),
            r#"{"schema": 1, "settings": {"relayed_worlds": false},
                "auberean": {"account": "player"}}"#,
        )
        .unwrap();
        assert!(icefire(&folders).is_some(), "an older file");
    }

    /// Icefire is asked whether it is up with the server-tracker login alone, as any world that
    /// takes no status ping is, and shows what that said. A server added for Asheron's Call 2 whose
    /// software nobody names is asked with the ping, then the login; a Yalain world, the ping alone.
    /// This doesn't send anything: Icefire's address is real.
    #[test]
    fn icefire_is_asked_with_the_login_and_shows_what_it_said() {
        let (b, _dir) = backend("icefire-probe");
        let shared: Shared = Arc::new(Mutex::new(b));
        let slugs = ["icefire".to_owned()];
        lock(&shared).state.hide_built_in_worlds = false;
        let world = lock(&shared).world("icefire").expect("listed");
        assert_eq!(world.state, WorldState::Unknown, "not asked yet");
        let targets = lock(&shared).probe_targets(&slugs);
        let [target] = &targets[..] else {
            panic!("{targets:?}");
        };
        assert!(!target.ping && !target.yalain && !target.wire_1999);
        assert_eq!(
            (target.host.as_str(), target.port),
            ("icefire.portalspace.net", 8610)
        );
        lock(&shared).probed.insert("icefire".into(), false);
        assert_eq!(
            lock(&shared).world("icefire").unwrap().state,
            WorldState::Offline
        );
        lock(&shared).probed.insert("icefire".into(), true);
        assert_eq!(
            lock(&shared).world("icefire").unwrap().state,
            WorldState::Online
        );

        let ask = |emulator: Emulator, port: &str| {
            let added = lock(&shared)
                .state
                .add_custom_world_for(Game::Auberean, "", "127.0.0.1", port, None, emulator)
                .unwrap();
            let targets = lock(&shared).probe_targets(&[added]);
            let [target] = &targets[..] else {
                panic!("{targets:?}");
            };
            (target.ping, !target.yalain, target.wire_1999)
        };
        assert_eq!(ask(Emulator::Unknown, "9300"), (true, true, false));
        assert_eq!(ask(Emulator::Yalain, "9400"), (true, false, false));
    }

    /// A world played through a relay is listed with nothing set, and asked as any world is, in the
    /// form its wire reads, and with no status ping. Off the list, it is asked nothing. This doesn't
    /// send anything: its address is real.
    #[test]
    fn a_relayed_world_is_listed_and_asked_in_its_own_form() {
        let (b, _dir) = backend("relayed");
        let shared: Shared = Arc::new(Mutex::new(b));
        let slugs = ["ac1999".to_owned()];
        assert!(lock(&shared).world("ac1999").is_none(), "the tests hide it");
        assert!(lock(&shared).probe_targets(&slugs).is_empty());

        lock(&shared).state.hide_built_in_worlds = false;
        let world = lock(&shared).world("ac1999").expect("listed");
        assert!(world.relayed);
        let targets = lock(&shared).probe_targets(&slugs);
        let [target] = &targets[..] else {
            panic!("{targets:?}");
        };
        assert!(target.wire_1999 && !target.ping && !target.yalain);
        assert_eq!(
            (target.host.as_str(), target.port),
            ("ac1999.cobradragon.com", 9110)
        );

        // What it answered is what the list shows.
        lock(&shared).probed.insert("ac1999".into(), false);
        assert_eq!(
            lock(&shared).world("ac1999").unwrap().state,
            WorldState::Offline
        );
        lock(&shared).probed.insert("ac1999".into(), true);
        assert_eq!(
            lock(&shared).world("ac1999").unwrap().state,
            WorldState::Online
        );
    }

    /// A server of the 1999 wire is asked in that wire's form, and its login failure is a yes; silence
    /// is a no. A stand-in on loopback.
    #[test]
    fn a_server_of_the_1999_wire_is_online_by_its_login_failure() {
        use std::net::UdpSocket;
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let mut buf = [0u8; 1500];
            if let Ok((n, from)) = server.recv_from(&mut buf) {
                assert_eq!(&buf[..n], &dereth_launch::probe::request_1999()[..]);
                let mut failure = [0_u8; 28];
                failure[4..8].copy_from_slice(&0x10_0000_u32.to_le_bytes());
                failure[16..18].copy_from_slice(&8_u16.to_le_bytes());
                let _ = server.send_to(&failure, from);
            }
        });
        assert!(probe_host_1999("127.0.0.1", port));
        let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
        assert!(!probe_host_1999(
            "127.0.0.1",
            silent.local_addr().unwrap().port()
        ));
    }

    /// The knock against a real server of the 1999 wire, on this computer only.
    #[test]
    #[ignore = "needs a local ac1999 server; DERETH_TEST_AC1999 names its loopback host:port"]
    fn a_real_server_of_the_1999_wire_answers_the_knock() {
        let address = std::env::var("DERETH_TEST_AC1999").expect("DERETH_TEST_AC1999");
        let (host, port) = address.rsplit_once(':').expect("host:port");
        assert!(
            host == "127.0.0.1" || host == "localhost",
            "this test never leaves this computer, not {host}"
        );
        assert!(probe_host_1999(host, port.parse().expect("a port")));
    }

    /// The relay goes when the client it serves ends.
    #[test]
    fn a_relay_stops_when_its_client_ends() {
        let (mut b, _dir) = backend("relay-stops");
        let world = b.world("eulmore").unwrap();
        let mut game = running_game(&world, ClientKind::Dereth);
        let mut relay = if cfg!(windows) {
            let mut c = crate::spawn::command("cmd");
            c.args(["/C", "pause"]);
            c
        } else {
            let mut c = crate::spawn::command("sh");
            c.args(["-c", "read x"]);
            c
        };
        let relay = relay
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let id = relay.id();
        game.relay = Some(relay);
        // The game ends by itself: wait for it, then let the launcher see it.
        game.child.wait().unwrap();
        b.running.push(game);
        b.poll_running();
        assert!(b.running.is_empty(), "the game ended");
        // Its relay follows once it has had its moment; the guard only stops a hang.
        let until = Instant::now() + Duration::from_secs(120);
        while process_alive(id) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!process_alive(id), "and its relay with it");
    }

    /// Whether a process of this id still runs.
    fn process_alive(id: u32) -> bool {
        if cfg!(windows) {
            let out = crate::spawn::command("tasklist")
                .args(["/FI", &format!("PID eq {id}"), "/NH"])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).contains(&id.to_string())
        } else {
            crate::spawn::command("kill")
                .args(["-0", &id.to_string()])
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .success()
        }
    }

    /// Discord is shown the last game started while it runs, and cleared once the games exit;
    /// with "Show what I'm playing on Discord" off (it is on to begin with, and kept with the
    /// launcher's state) Discord is not even looked for.
    #[test]
    fn discord_shows_the_running_game_until_it_exits_and_nothing_with_the_setting_off() {
        use crate::discord::tests::{endpoint, next, quiet, stand_in, Script, Seen};
        use crate::discord::Presence;
        let (mut b, dir) = backend("discord");
        assert!(b.state.settings.discord_presence, "on to begin with");
        assert_eq!(b.presence(), None, "no game, nothing shown");

        let eulmore = b.world("eulmore").unwrap();
        let mut leafcull = World::new("leafcull", "Leafcull");
        leafcull.era = Some("infiltration".into());
        b.running.push(running_game(&eulmore, ClientKind::Dereth));
        b.running.push(running_game(&leafcull, ClientKind::Retail));
        let shown = b.presence().expect("a game runs");
        assert_eq!(
            (shown.details.as_str(), shown.state.as_str()),
            ("Leafcull", "Retail client · Infiltration (February 2005)"),
            "the last game started"
        );

        let path = endpoint("backend");
        let rx = stand_in(&path, Script::Answer);
        let app = dereth_launch::discord::Application {
            id: "1".into(),
            large_image: None,
        };
        let mut discord = Presence::new(app, vec![path]);
        b.set_discord_presence(false);
        assert_eq!(b.presence(), None);
        discord.update(b.presence().as_ref(), Instant::now());
        assert!(quiet(&rx), "the setting off: nothing is said");
        let (saved, _) = LauncherState::load(&dir.join("state"));
        assert!(!saved.settings.discord_presence, "kept with the state");

        b.set_discord_presence(true);
        let t0 = Instant::now();
        discord.update(b.presence().as_ref(), t0);
        assert!(matches!(next(&rx), Seen::Frame(0, _)));
        match next(&rx) {
            Seen::Frame(1, v) => assert_eq!(v["args"]["activity"]["details"], "Leafcull"),
            other => panic!("{other:?}"),
        }

        let until = Instant::now() + Duration::from_secs(30);
        while !b.running.is_empty() && Instant::now() < until {
            b.poll_running();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(b.running.is_empty(), "the games exit");
        assert_eq!(b.presence(), None);
        discord.update(b.presence().as_ref(), t0 + Duration::from_secs(1));
        match next(&rx) {
            Seen::Frame(1, v) => assert_eq!(v["args"].get("activity"), None, "cleared"),
            other => panic!("{other:?}"),
        }
        assert_eq!(next(&rx), Seen::Closed);
    }

    /// "Automatically update components" is on to begin with, and what the player
    /// sets it to is there after a restart.
    #[test]
    fn updating_added_components_is_on_to_begin_with_and_kept_across_a_restart() {
        let (mut b, dir) = backend("update-components");
        assert!(b.update_components(), "on to begin with");
        b.set_update_components(false);
        let (saved, _) = LauncherState::load(&dir.join("state"));
        assert!(!saved.settings.update_components, "kept with the state");
        let json = serde_json::to_value(b.snapshot()).unwrap();
        assert_eq!(json["state"]["settings"]["update_components"], false);
        b.set_update_components(true);
        let (saved, _) = LauncherState::load(&dir.join("state"));
        assert!(saved.settings.update_components);
    }

    /// A Library section the player folds stays folded across a restart, and the page is told.
    #[test]
    fn a_folded_library_section_stays_folded_across_a_restart() {
        let (mut b, dir) = backend("library-folds");
        b.set_library_open("dereth.sets.classic", false);
        b.set_library_open("auberean.settings", true);
        let (saved, _) = LauncherState::load(&dir.join("state"));
        assert_eq!(
            saved.settings.library_open.get("dereth.sets.classic"),
            Some(&false)
        );
        assert_eq!(
            saved.settings.library_open.get("auberean.settings"),
            Some(&true)
        );
        let json = serde_json::to_value(b.snapshot()).unwrap();
        assert_eq!(
            json["state"]["settings"]["library_open"]["dereth.sets.classic"],
            false
        );
    }

    #[test]
    fn the_realm_picked_is_kept_with_the_state_and_shown_to_the_page() {
        let (mut b, dir) = backend("realm");
        assert_eq!(
            b.state.settings.realm,
            Realm::Dereth,
            "Dereth to begin with"
        );
        b.set_realm(Realm::Auberean);
        let (saved, _) = LauncherState::load(&dir.join("state"));
        assert_eq!(saved.settings.realm, Realm::Auberean, "kept with the state");
        let json = serde_json::to_value(b.snapshot()).unwrap();
        assert_eq!(json["state"]["settings"]["realm"], "auberean");
    }

    #[test]
    fn snapshots_serialise_for_the_page() {
        let (b, _dir) = backend("json");
        let json = serde_json::to_string(&b.snapshot()).unwrap();
        assert!(json.contains("\"slug\":\"eulmore\""));
        assert!(json.contains("\"list_state\":\"loading\""));
        let view = serde_json::to_string(&b.world_view("eulmore").unwrap()).unwrap();
        assert!(
            view.contains("\"kind\":\"dereth\"") && view.contains("\"default_client\":\"dereth\""),
            "{view}"
        );
    }
    #[test]
    fn a_host_address_change_refuses_play_before_starting_a_client_on_the_old_address() {
        let (mut b, dir) = backend("host-address");
        let host = b.folders.data.join("hosts/host-test");
        std::fs::create_dir_all(&host).unwrap();
        let settings = crate::host_config::Settings {
            dats: dir.join("client"),
            port: 9001,
            ..Default::default()
        };
        std::fs::write(
            host.join("empyrean.toml"),
            settings.update_config("").unwrap(),
        )
        .unwrap();
        crate::host_runtime::write_json(
            &host.join("host.json"),
            &crate::host_runtime::Definition {
                id: "host-test".into(),
                version: "1.0.0".into(),
                program: host.join("server"),
                wrapper: host.join("wrapper"),
                checkout: false,
                game: dereth_launch::world::Game::Dereth,
            },
        )
        .unwrap();
        let guard = std::fs::File::create(host.join("run.lock")).unwrap();
        guard.lock().unwrap();
        crate::host_runtime::write_json(
            &host.join("status.json"),
            &crate::host_runtime::Status {
                phase: "running".into(),
                ..Default::default()
            },
        )
        .unwrap();
        crate::host_publication::register_player(&b.folders.data, "host-test", "eulmore").unwrap();
        assert!(
            matches!(b.launch(choice(Some("test"))), LaunchOutcome::Error { message } if message.contains("address changed"))
        );
        assert!(b.running.is_empty());
    }

    /// A published Lyceum world on the Dereth client's overlay blocklist is not started: Play says
    /// so, before it asks for a password. Off the list, Play goes on.
    #[test]
    fn play_refuses_a_hosted_world_on_the_clients_overlay_blocklist() {
        use sha2::{Digest, Sha256};
        let (mut b, dir) = backend("host-blocked");
        let host = b.folders.data.join("hosts/host-test");
        let snapshot = host.join("published/snapshot-0");
        std::fs::create_dir_all(snapshot.join("overlay")).unwrap();
        let settings = crate::host_config::Settings {
            dats: dir.join("client"),
            port: 9000,
            ..Default::default()
        };
        let config = settings.update_config("").unwrap();
        let overlay = snapshot.join("overlay");
        std::fs::write(
            host.join("empyrean.toml"),
            format!(
                "{config}\n[dat_overlay]\npath = '{}'\n",
                overlay.to_string_lossy().replace('\\', "/")
            ),
        )
        .unwrap();
        let files = std::collections::BTreeMap::<String, String>::new();
        crate::host_runtime::write_json(
            &snapshot.join("publication.json"),
            &crate::host_publication::Publication {
                source: host.join("source.toml"),
                key: "blocked-world".into(),
                build: format!("{:x}", Sha256::digest(serde_json::to_vec(&files).unwrap())),
                files,
                ..crate::host_publication::Publication::default()
            },
        )
        .unwrap();
        crate::host_runtime::write_json(
            &host.join("host.json"),
            &crate::host_runtime::Definition {
                id: "host-test".into(),
                version: "1.0.0".into(),
                program: host.join("server"),
                wrapper: host.join("wrapper"),
                checkout: false,
                game: dereth_launch::world::Game::Dereth,
            },
        )
        .unwrap();
        let guard = std::fs::File::create(host.join("run.lock")).unwrap();
        guard.lock().unwrap();
        crate::host_runtime::write_json(
            &host.join("status.json"),
            &crate::host_runtime::Status {
                phase: "running".into(),
                ..Default::default()
            },
        )
        .unwrap();
        crate::host_publication::register_player(&b.folders.data, "host-test", "eulmore").unwrap();
        std::fs::create_dir_all(dir.join("settings")).unwrap();
        std::fs::write(
            dir.join("settings").join("overlay-blocklist.txt"),
            "# refused\nblocked-world\n",
        )
        .unwrap();
        let out = b.launch(choice(None));
        assert!(
            matches!(&out, LaunchOutcome::Error { message } if message.contains("blocklist")),
            "{out:?}"
        );
        assert!(b.running.is_empty(), "no client started");
        // Off the list, Play goes on to the password.
        std::fs::write(
            dir.join("settings").join("overlay-blocklist.txt"),
            "another\n",
        )
        .unwrap();
        assert!(
            matches!(b.launch(choice(None)), LaunchOutcome::NeedPassword { .. }),
            "past the check"
        );
        drop(guard);
    }

    /// A New Dereth world hosted here, which plays the Library's New Dereth data set and has
    /// published nothing, is played: Play goes on to the password.
    #[test]
    fn play_starts_a_hosted_new_dereth_world_that_plays_the_data_set() {
        let (mut b, dir) = backend("host-newdereth");
        let host = b.folders.data.join("hosts/host-test");
        std::fs::create_dir_all(&host).unwrap();
        let set = b.folders.data.join(dereth_launch::newdereth::FOLDER);
        let land = set.join(dereth_launch::newdereth::OVERLAY);
        std::fs::create_dir_all(&land).unwrap();
        std::fs::write(set.join(dereth_launch::newdereth::MARKER), "{}").unwrap();
        let settings = crate::host_config::Settings {
            dats: dir.join("client"),
            era: "newdereth".into(),
            port: 9000,
            ..Default::default()
        };
        let config = settings.update_config("").unwrap();
        let config = crate::host_config::with_data_set(&config, &host, Some(&land)).unwrap();
        std::fs::write(host.join("empyrean.toml"), config).unwrap();
        crate::host_runtime::write_json(
            &host.join("host.json"),
            &crate::host_runtime::Definition {
                id: "host-test".into(),
                version: "1.0.0".into(),
                program: host.join("server"),
                wrapper: host.join("wrapper"),
                checkout: false,
                game: dereth_launch::world::Game::Dereth,
            },
        )
        .unwrap();
        let guard = std::fs::File::create(host.join("run.lock")).unwrap();
        guard.lock().unwrap();
        crate::host_runtime::write_json(
            &host.join("status.json"),
            &crate::host_runtime::Status {
                phase: "running".into(),
                ..Default::default()
            },
        )
        .unwrap();
        crate::host_publication::register_player(&b.folders.data, "host-test", "eulmore").unwrap();
        let out = b.launch(choice(None));
        assert!(matches!(out, LaunchOutcome::NeedPassword { .. }), "{out:?}");
        drop(guard);
    }

    /// Playing an Asheron's Call 2 world that writes into the retail client's files first copies
    /// the retail client's install into the library as the world's own, which it then plays from,
    /// and leaves the player's install as it was; a launcher started later keeps that copy and
    /// removes one never finished. A copy that can't be made stops PLAY in words for a person and
    /// keeps no copy; so does one asked for while another job runs.
    #[test]
    fn a_worlds_copy_of_the_retail_client_is_made_in_the_library_and_the_install_left_alone() {
        let dir = tmp("retail-copy");
        let install = dir.join("retail");
        std::fs::create_dir_all(install.join("data")).unwrap();
        std::fs::write(install.join("AC2client.exe"), b"a client").unwrap();
        std::fs::write(install.join("data").join("portal.dat"), b"portal").unwrap();
        let mut b = without_built_in_worlds(Backend::new(
            Folders::single(dir.join("state")),
            Vec::new(),
            None,
            Box::new(MemoryVault::default()),
            "memory",
            None,
        ));
        let mut w = World::new("dawnsong", "Dawnsong");
        w.game = Game::Auberean;
        w.dats.patches_over_wire = Some(true);
        *b.list.worlds_mut() = vec![w.clone()];
        assert!(!b.copies_retail_at_play(&w), "no retail client to copy");
        b.state.auberean.retail = Some(Installation {
            id: "r".into(),
            path: install.clone(),
            exe: "AC2client.exe".into(),
            kind: ClientKind::Retail,
            client_id: "ac2client-0930".into(),
            version: None,
            build_date: None,
            net_version: None,
            identified_by: dereth_launch::install::IdentifiedBy::ExeSha256,
            modifications: vec![],
            multi_instance: true,
            own_dats: Iterations::default(),
            verified_at: None,
            manifest_result: None,
            downloaded: false,
        });
        assert!(b.copies_retail_at_play(&w));
        let shared: Shared = Arc::new(Mutex::new(b));

        lock(&shared).job = Some(JobView {
            what: "Copying data files".into(),
            done: 0,
            total: 0,
            cancellable: false,
        });
        let e = Backend::copy_retail_for_play(&shared, "dawnsong").unwrap_err();
        assert!(e.starts_with("Another copy is still running"), "{e}");
        lock(&shared).job = None;

        let copy = Backend::copy_retail_for_play(&shared, "dawnsong").unwrap();
        {
            let b = lock(&shared);
            assert!(copy.starts_with(b.library_dir()), "{}", copy.display());
            assert!(b.job.is_none(), "the job is over");
            assert_eq!(b.state.auberean.retail_copies.get("dawnsong"), Some(&copy));
            assert!(!b.copies_retail_at_play(&w), "it has one now");
        }
        assert_eq!(
            std::fs::read(copy.join("data").join("portal.dat")).unwrap(),
            b"portal"
        );
        std::fs::write(copy.join("data").join("portal.dat"), b"patched").unwrap();
        assert_eq!(
            std::fs::read(install.join("data").join("portal.dat")).unwrap(),
            b"portal",
            "the player's install as it was"
        );

        // A launcher started later removes a copy never finished, and keeps the recorded one.
        let unfinished = copy.with_file_name("copy-9");
        std::fs::create_dir_all(unfinished.join("data")).unwrap();
        let again = Backend::new(
            Folders::single(dir.join("state")),
            Vec::new(),
            None,
            Box::new(MemoryVault::default()),
            "memory",
            None,
        );
        assert!(!unfinished.exists(), "never finished");
        assert_eq!(
            std::fs::read(copy.join("data").join("portal.dat")).unwrap(),
            b"patched",
            "the recorded copy as it was"
        );
        assert_eq!(
            again.state.auberean.retail_copies.get("dawnsong"),
            Some(&copy)
        );
        drop(again);

        std::fs::remove_dir_all(&install).unwrap();
        lock(&shared).state.auberean.retail_copies.clear();
        let e = Backend::copy_retail_for_play(&shared, "dawnsong").unwrap_err();
        assert!(
            e.starts_with("Could not read the retail client's folder"),
            "{e}"
        );
        let b = lock(&shared);
        assert!(b.job.is_none());
        assert!(b.state.auberean.retail_copies.is_empty());
        drop(b);
    }

    /// A retail client's record at `path`, downloaded by the launcher or chosen by the player.
    fn retail_at(path: &Path, downloaded: bool) -> Installation {
        Installation {
            id: "retail".into(),
            path: path.to_path_buf(),
            exe: "acclient.exe".into(),
            kind: ClientKind::Retail,
            client_id: "acclient-6096".into(),
            version: None,
            build_date: None,
            net_version: None,
            identified_by: dereth_launch::install::IdentifiedBy::ExeSha256,
            modifications: vec![],
            multi_instance: true,
            own_dats: Iterations::default(),
            verified_at: None,
            manifest_result: None,
            downloaded,
        }
    }

    /// A downloaded install's folder in the library, with the client and its data files.
    fn downloaded_install(b: &mut Backend) -> PathBuf {
        let folder = b
            .library_dir()
            .join(dereth_launch::install::DOWNLOADED_RETAIL);
        write_dat_set(&folder, Iterations::END_OF_RETAIL);
        std::fs::write(folder.join("acclient.exe"), vec![0u8; 4096]).unwrap();
        folder
    }

    /// The retail client the launcher downloaded is its own, so Remove deletes its folder and the
    /// data files the Library took from it, but only once the player confirmed, having been told
    /// what it frees; unconfirmed, nothing is deleted or forgotten.
    #[test]
    fn a_downloaded_retail_client_is_deleted_only_once_the_player_confirms() {
        let (mut b, _dir) = backend("retail-delete");
        let folder = downloaded_install(&mut b);
        assert!(matches!(
            b.add_downloaded_retail(&folder, Ok(retail_at(&folder, false))),
            crate::downloads::End::Done(_)
        ));
        assert!(
            b.state.retail.as_ref().unwrap().downloaded,
            "marked as the launcher's"
        );
        assert!(b.state.dat_sets.iter().any(|s| s.path == folder));
        let frees = b.retail_frees(Game::Dereth).unwrap();
        assert!(frees >= 4096, "{frees}");
        let why = b.remove_retail(Game::Dereth, false).unwrap_err();
        assert!(why.contains("confirmation"), "{why}");
        assert!(folder.join("acclient.exe").is_file() && b.state.retail.is_some());
        b.remove_retail(Game::Dereth, true).unwrap();
        assert!(!folder.exists(), "deleted");
        assert!(b.state.retail.is_none());
        assert!(!b.state.dat_sets.iter().any(|s| s.path.starts_with(&folder)));
    }

    /// A retail client the player chose is only forgotten, confirmed or not, and its folder is
    /// never deleted; nor is one marked downloaded whose folder isn't in the launcher's library.
    #[test]
    fn a_chosen_retail_client_is_never_deleted() {
        let (mut b, dir) = backend("retail-chosen");
        let chosen = dir.join("Turbine").join("Asheron's Call");
        std::fs::create_dir_all(&chosen).unwrap();
        std::fs::write(chosen.join("acclient.exe"), b"MZ").unwrap();
        b.state.retail = Some(retail_at(&chosen, false));
        assert_eq!(b.retail_frees(Game::Dereth), None);
        b.remove_retail(Game::Dereth, true).unwrap();
        assert!(b.state.retail.is_none() && chosen.join("acclient.exe").is_file());
        b.state.retail = Some(retail_at(&chosen, true));
        assert_eq!(
            b.retail_frees(Game::Dereth),
            None,
            "not the launcher's folder"
        );
        b.remove_retail(Game::Dereth, true).unwrap();
        assert!(b.state.retail.is_none() && chosen.join("acclient.exe").is_file());
        // A chosen folder inside the library is still the player's.
        let inside = downloaded_install(&mut b);
        b.state.retail = Some(retail_at(&inside, false));
        b.remove_retail(Game::Dereth, true).unwrap();
        assert!(inside.join("acclient.exe").is_file());
    }

    /// The launcher's downloaded folder is deleted whole even when a later download into it was
    /// left unfinished, but never while a download is going.
    #[test]
    fn an_unfinished_download_in_the_downloaded_folder_goes_with_it_but_not_while_one_runs() {
        let (mut b, _dir) = backend("retail-unfinished");
        let folder = downloaded_install(&mut b);
        std::fs::write(folder.join(dereth_launch::downloads::INCOMPLETE), b"").unwrap();
        b.state.retail = Some(retail_at(&folder, true));
        let install = dereth_launch::downloads::retail_install(catalogue()).unwrap();
        b.download = Some(crate::downloads::Status::starting_install(install));
        let why = b.remove_retail(Game::Dereth, true).unwrap_err();
        assert!(why.contains("still going"), "{why}");
        assert!(folder.join("acclient.exe").is_file());
        b.download = None;
        b.remove_retail(Game::Dereth, true).unwrap();
        assert!(!folder.exists() && b.state.retail.is_none());
    }

    /// A fix switched on the Retail page goes to the Dereth client's settings folder, the host's,
    /// where the host reads it; one there isn't is refused.
    #[test]
    fn a_retail_fix_switched_on_the_page_is_written_to_the_shared_settings_folder() {
        let (mut b, dir) = backend("retail-fix");
        b.set_retail_fix("close-on-disconnect", true).unwrap();
        let (s, said) = dereth_retail_start::fixes::Switches::read_in(&dir.join("settings"));
        assert!(said.is_empty(), "{said:?}");
        assert!(s.is_on("close-on-disconnect") && s.is_on("view-fit"));
        assert!(b.set_retail_fix("faster", true).is_err());
        b.state.retail = Some(retail_at(&dir.join("AC"), false));
        let shown = b.snapshot().retail_fixes;
        assert_eq!(
            shown.is_some(),
            RETAIL_HERE,
            "the page's checkboxes only where retail runs"
        );
    }
}
