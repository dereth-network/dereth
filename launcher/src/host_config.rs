//! The settings a host changes on a world's Settings screen, read from and written into its
//! `empyrean.toml` with everything else in the file kept: its comments, its other keys and tables,
//! and a key's own comment when its value changes. A key the file does not have is written only
//! when its value is not the server's default, so a new world's file stays short.
//!
//! The era chooses the world database too: the end of retail plays `world.pack`, Infiltration
//! `world.pack.infiltration`, Launch `world.pack.launch`, New Dereth `world.pack.newdereth`, each
//! fetched by Get world database for its era. A world whose configuration names a world database of its own keeps it.
//!
//! The era also chooses the game data the world is drawn from, by the client's own rule
//! ([`dereth_launch::eras::required_set`]): an era before Throne of Destiny the February 2005
//! pair (Launch's with its month laid over it, or the 1999 pair for a release that restores no
//! month), any other the Modern files. So the world, its server and the players' clients never disagree.

use dereth_launch::datset::{self, DatRole, SetKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use toml_edit::{value, DocumentMut};

/// The eras a world can play, as `[era] profile` names them ([`dereth_launch::eras::eras`]): every
/// one, offered or not, since a world keeps playing an era the launcher no longer offers. Which a
/// world may be set to is [`check_era_offered`]'s.
#[must_use]
pub fn eras() -> Vec<&'static str> {
    dereth_launch::eras::eras(true)
        .iter()
        .map(|e| e.name)
        .collect()
}

/// Whether a world may be set to play `era`, as one that plays `before` (`None` for a new world):
/// an era the launcher offers (`new_dereth` says whether it offers New Dereth), or the one it plays
/// already.
///
/// # Errors
/// An era the launcher does not offer, in words for a person.
pub fn check_era_offered(era: &str, before: Option<&str>, new_dereth: bool) -> Result<(), String> {
    if dereth_launch::eras::may_choose(era, before, new_dereth) {
        Ok(())
    } else {
        Err(format!(
            "This launcher does not offer {} for a world.",
            dereth_launch::eras::label(Some(era))
        ))
    }
}

/// The log levels `server.log_level` takes.
pub const LOG_LEVELS: [&str; 5] = ["error", "warn", "info", "debug", "trace"];

/// `[server.websocket]`: the endpoint browser players connect to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSocket {
    pub enabled: bool,
    /// `<ip>:<port>`.
    pub listen: String,
    /// The PEM certificate chain and its key, for `wss://`; both or neither.
    pub tls_certificate: String,
    pub tls_private_key: String,
    /// A proxy in front handles the secure connection, so plain `ws://` may be served.
    pub behind_tls_proxy: bool,
    /// The web pages allowed to connect, by origin.
    pub allowed_origins: Vec<String>,
    /// The address browsers connect to; empty works it out from `listen`.
    pub public_url: String,
}
impl Default for WebSocket {
    fn default() -> Self {
        Self {
            enabled: false,
            listen: "0.0.0.0:9443".into(),
            tls_certificate: String::new(),
            tls_private_key: String::new(),
            behind_tls_proxy: false,
            allowed_origins: Vec::new(),
            public_url: String::new(),
        }
    }
}

/// `[federation]`: the world's link to the Dereth Network. Its key is not a setting: the host
/// pastes it, and [`save_network_key`] keeps it in the world's folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Federation {
    pub enabled: bool,
    /// The world's name on the network's website, apart from its own name.
    pub slug: String,
}

/// The file in a world's folder that holds its Dereth Network key, as `[federation] key_file`
/// names it.
pub const NETWORK_KEY_FILE: &str = "network.key";

/// The first port a world's status endpoint may take.
const FIRST_STATUS_PORT: u16 = 9100;

/// `[dat_overlay]`'s patching: whether a Dereth client that joins without the world's data
/// overlay is sent it, and how fast.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Patching {
    /// `patching`.
    pub enabled: bool,
    pub records_per_minute: i64,
    pub bytes_per_second: i64,
}
impl Default for Patching {
    fn default() -> Self {
        Self {
            enabled: true,
            records_per_minute: 60_000,
            bytes_per_second: 1_048_576,
        }
    }
}

/// The world database each era plays, in the world's folder.
#[must_use]
pub fn era_pack(era: &str) -> &'static str {
    match era {
        "infiltration" => "world.pack.infiltration",
        "launch" => "world.pack.launch",
        "newdereth" => "world.pack.newdereth",
        _ => "world.pack",
    }
}

/// The world release a world database was made from: its world, by the era it is, and the
/// release's tag.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WorldBase {
    /// `eor` for ACE's end-of-retail world, `infiltration` for its February 2005 world, `launch`
    /// for ac1999's world as it launched in November 1999.
    pub era: &'static str,
    /// The release, as its tag names it: `v0.9.295`.
    pub version: String,
}

/// How each world release's file is named: the start of its name, the ways its name ends, and the
/// era that world is.
const BASE_DUMPS: [(&str, &[&str], &str); 3] = [
    ("ACE-World-Database-", &[".sql.zip", ".sql"], "eor"),
    ("ACE-World-16PY-db-", &[".sql.zip", ".sql"], "infiltration"),
    ("empyrean-world-launch-", &[".pack"], "launch"),
];

/// The release a world database's source file name names: ACE's end-of-retail world
/// (`ACE-World-Database-<tag>.sql`), its February 2005 world (`ACE-World-16PY-db-<tag>.sql`), or
/// the Launch world's built pack (`empyrean-world-launch-<tag>.pack`). `None` for any other name.
#[must_use]
pub fn world_base(dump: &str) -> Option<WorldBase> {
    BASE_DUMPS.iter().find_map(|(prefix, ends, era)| {
        let tag = dump.strip_prefix(prefix)?;
        let tag = ends.iter().find_map(|end| tag.strip_suffix(end))?;
        let digits = tag.strip_prefix('v')?;
        let parts: Vec<&str> = digits.split('.').collect();
        (parts.len() == 3
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit())))
        .then(|| WorldBase {
            era,
            version: tag.to_owned(),
        })
    })
}

/// The file a world database was made from, as the server's import tool says when it fetches one
/// (`… is already cached: <folder>/ACE-World-Database-v0.9.295.sql`, or the release it downloads
/// and caches): the first such name it prints. A built pack's download address names its source
/// commit rather than its release, so only the file it caches counts.
#[must_use]
pub fn fetched_dump(said: &str) -> Option<String> {
    said.split_whitespace().find_map(|word| {
        BASE_DUMPS.iter().find_map(|(prefix, _, _)| {
            let name = &word[word.rfind(prefix)?..];
            world_base(name)?;
            Some(name.strip_suffix(".zip").unwrap_or(name).to_owned())
        })
    })
}

/// The file beside a world database that names the dump it was made from: `<pack>.base`.
#[must_use]
pub fn base_record(pack: &Path) -> PathBuf {
    let mut name = pack.as_os_str().to_owned();
    name.push(".base");
    PathBuf::from(name)
}

/// The ACE world release the world database `pack` was made from, as its [`base_record`] says.
#[must_use]
pub fn recorded_base(pack: &Path) -> Option<WorldBase> {
    world_base(std::fs::read_to_string(base_record(pack)).ok()?.trim())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `server.world_name`.
    pub name: String,
    /// `server.dat_files_directory`.
    pub dats: PathBuf,
    /// `server.network.host`: every address (other players allowed) or this computer's alone.
    pub bind: String,
    /// `server.network.port`: the game port; the world takes the one after it too.
    pub port: u16,
    /// The status endpoint's port, on this computer (`server.status_address`), where the launcher
    /// counts the world's players. The launcher chooses it when it makes the world
    /// ([`free_status_port`]) and keeps it; the page never sees it or sets it.
    #[serde(skip)]
    pub status_port: u16,
    /// The status endpoint's address (`server.status_address`): this computer's alone, as the
    /// launcher makes a world, or every address, or one of them, as its operator may set it by hand
    /// (for a proxy on the local network). The page never sees it or sets it.
    #[serde(skip, default = "loopback")]
    pub status_host: IpAddr,
    /// `server.accounts.allow_auto_account_creation`.
    pub accounts: bool,
    /// `[era] profile`.
    pub era: String,
    /// `server.character_screen_message`: empty says `Welcome to <name>!`. Its lines are written
    /// as `\n` in the file.
    pub welcome: String,
    /// `server.network.maximum_allowed_sessions`.
    pub max_players: i64,
    /// `server.network.maximum_allowed_sessions_per_ip_address`: -1 for no limit.
    pub max_per_address: i64,
    /// `server.shutdown_interval`: the seconds of warning before a shutdown.
    pub shutdown_warning: i64,
    /// `server.log_level`.
    pub log_level: String,
    /// The `[era]` systems the world turns on or off over its era's own; a system not named here
    /// has the era's value.
    pub systems: BTreeMap<String, bool>,
    /// `[server.websocket]`.
    pub websocket: WebSocket,
    /// `[federation]`.
    pub federation: Federation,
    /// `[dat_overlay]`'s patching.
    pub patching: Patching,
    /// A Yalain world's `server.ruleset`: where its players may fight, `standard`,
    /// `kingdom-vs-kingdom` or `free-for-all` ([`crate::host_yalain::RULESETS`]).
    pub ruleset: String,
}
/// The status endpoint's address when nothing else is set: this computer's alone.
fn loopback() -> IpAddr {
    IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
}

impl Settings {
    /// Where the launcher asks the status endpoint: on this computer when it listens on every
    /// address, else at the address it listens on.
    #[must_use]
    pub fn status_url(&self) -> String {
        let host = if self.status_host.is_unspecified() {
            loopback()
        } else {
            self.status_host
        };
        format!("http://{}/status", SocketAddr::new(host, self.status_port))
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            name: "My world".into(),
            dats: PathBuf::new(),
            bind: "127.0.0.1".into(),
            port: 9000,
            status_port: FIRST_STATUS_PORT,
            status_host: loopback(),
            accounts: true,
            era: "eor".into(),
            welcome: String::new(),
            max_players: 128,
            max_per_address: -1,
            shutdown_warning: 60,
            log_level: "info".into(),
            systems: BTreeMap::new(),
            websocket: WebSocket::default(),
            federation: Federation::default(),
            patching: Patching::default(),
            ruleset: crate::host_yalain::RULESETS[0].0.into(),
        }
    }
}

/// The systems an `[era]` table may turn on or off, as the client's era table names them.
fn system_names() -> Vec<&'static str> {
    dereth_launch::eras::features()
        .into_iter()
        .map(|f| f.name)
        .collect()
}

/// Whether `slug` can be a world's name on the Dereth Network: 2 to 12 of `a-z` and `0-9`, with
/// single hyphens between them.
fn is_slug(slug: &str) -> bool {
    (2..=12).contains(&slug.chars().count())
        && slug.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// Whether `origin` is a web page's origin: `http://` or `https://` and a host, with no path.
fn is_origin(origin: &str) -> bool {
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"));
    rest.is_some_and(|host| {
        !host.is_empty()
            && !host.contains('/')
            && !host.chars().any(|c| c.is_whitespace() || c.is_control())
    })
}

/// Whether `text` holds no control character but, where `lines` allows, the end of a line.
fn plain_text(text: &str, lines: bool) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() && !(lines && c == '\n'))
}

/// Whether `key` is a Dereth Network key as Empyrean reads one from its key file: `drth_` and 43
/// more of `A-Z`, `a-z`, `0-9`, `-` and `_`.
fn is_network_key(key: &str) -> bool {
    key.len() == 48
        && key.starts_with("drth_")
        && key[5..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The key the host pasted, without the space around it, when it is a Dereth Network key.
///
/// # Errors
/// Why it is not, in words for a person. The paste itself is never in it.
pub fn network_key(pasted: &str) -> Result<&str, String> {
    let key = pasted.trim();
    if key.is_empty() {
        return Err("Paste the world's key from the Dereth Network first.".into());
    }
    if !is_network_key(key) {
        return Err("That is not a Dereth Network key. Paste the whole key the network gave you: it starts with drth_ and is 48 characters long.".into());
    }
    Ok(key)
}

/// Whether the file at `path` holds a Dereth Network key, as Empyrean reads it.
fn holds_network_key(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= 1024)
        && std::fs::read_to_string(path).is_ok_and(|text| is_network_key(text.trim()))
}

/// Keeps the world's network key, `pasted`, in [`NETWORK_KEY_FILE`] in its folder `dir`, readable
/// by this user alone where the system allows: on Unix the file is its owner's only; on Windows it
/// takes the permissions of the world's folder, which is in the user's own profile (and open to
/// the world's service account while the world runs in the background). Returns the
/// configuration `text` with `[federation] key_file` naming that file, its comments kept.
///
/// # Errors
/// Why the key or the configuration could not be kept, in words for a person. The key itself is
/// never in it.
pub fn save_network_key(dir: &Path, text: &str, pasted: &str) -> Result<String, String> {
    let key = network_key(pasted)?;
    let mut doc = text.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    if doc.get("federation").is_none() {
        doc["federation"] = toml_edit::Item::Table(toml_edit::Table::new());
    }
    if !doc["federation"].is_table() {
        return Err("federation must be a table.".into());
    }
    set(&mut doc["federation"]["key_file"], NETWORK_KEY_FILE);
    write_private(&dir.join(NETWORK_KEY_FILE), format!("{key}\n").as_bytes())
        .map_err(|e| format!("Could not save the key: {e}"))?;
    Ok(doc.to_string())
}

/// Writes `bytes` to `path` whole, through a new file beside it that only its owner may read on
/// Unix.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut temp = path.as_os_str().to_owned();
    temp.push(".new");
    let temp = PathBuf::from(temp);
    let _ = std::fs::remove_file(&temp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&temp).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    let result = written.and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// The port a new world's status endpoint takes: the first from 9100 up that no other world of
/// the launcher's names (`taken`) and nothing on this computer holds now (`free`).
pub fn free_status_port(taken: &[u16], free: impl Fn(u16) -> bool) -> Option<u16> {
    (FIRST_STATUS_PORT..u16::MAX).find(|p| !taken.contains(p) && free(*p))
}

impl WebSocket {
    pub(crate) fn validate(&self) -> Result<(), String> {
        let listen = self.listen.parse::<SocketAddr>().map_err(|_| {
            "Enter the address browser players connect to as <ip>:<port>, such as 0.0.0.0:9443."
        })?;
        if self.tls_certificate.is_empty() != self.tls_private_key.is_empty() {
            return Err("Give both the certificate and its key, or neither.".into());
        }
        if !plain_text(&self.tls_certificate, false) || !plain_text(&self.tls_private_key, false) {
            return Err("Enter the certificate and key as paths to their files.".into());
        }
        if self.enabled
            && self.tls_certificate.is_empty()
            && !self.behind_tls_proxy
            && !listen.ip().is_loopback()
        {
            return Err("Playing in a browser needs a secure connection: give a certificate and its key, or check Behind a TLS proxy.".into());
        }
        if let Some(bad) = self.allowed_origins.iter().find(|o| !is_origin(o)) {
            return Err(format!(
                "{bad} is not a web page's address. Write each as https://play.example.org, one a line."
            ));
        }
        let scheme = self.public_url.starts_with("wss://") || self.public_url.starts_with("ws://");
        if (!self.public_url.is_empty() && !scheme)
            || !plain_text(&self.public_url, false)
            || self.public_url.contains(' ')
        {
            return Err("The public address starts with wss://.".into());
        }
        Ok(())
    }
}

impl Federation {
    fn validate(&self) -> Result<(), String> {
        if (self.enabled || !self.slug.is_empty()) && !is_slug(&self.slug) {
            return Err("Give the world's slug: 2 to 12 lowercase letters and digits, with single hyphens between them.".into());
        }
        Ok(())
    }
}

/// Whether the folder `dats` holds the data files a world of `era` is drawn from, by the client's
/// rule: for an era before Throne of Destiny the February 2005 pair (`portal.dat` and `cell.dat`,
/// [`datset::pair_of`]), and for Launch the 1999 pair too: a world whose release restores Launch's
/// month plays it over the Library's February 2005 pair, whatever folder it was made with, and one
/// whose release restores none plays the 1999 files as they are. The Modern files for any other.
///
/// # Errors
/// What to choose instead, in words for a person.
pub fn check_game_data(era: &str, dats: &Path) -> Result<(), String> {
    match dereth_launch::eras::required_set(Some(era)) {
        SetKind::Classic => {
            let files = datset::scan_classic_dir(dats);
            let launch = era.trim().eq_ignore_ascii_case("launch");
            let pair = datset::pair_of(&files).filter(|_| datset::is_classic_pair(&files));
            match pair {
                Some(datset::ClassicPair::February2005) => Ok(()),
                Some(datset::ClassicPair::Of1999) if launch => Ok(()),
                _ if launch => Err(format!(
                    "{} is drawn from the Infiltration data files (February 2005) or the AC1999 ones: choose a folder holding either, which the Library offers.",
                    dereth_launch::eras::label(Some(era))
                )),
                _ => Err(format!(
                    "{} is drawn from the Infiltration data files (February 2005): choose a folder whose portal.dat and cell.dat are those, which the Library offers.",
                    dereth_launch::eras::label(Some(era))
                )),
            }
        }
        SetKind::Modern | SetKind::Auberean => {
            let files = datset::scan_dir(dats);
            if [DatRole::Portal, DatRole::Cell, DatRole::Local]
                .iter()
                .all(|r| files.iter().any(|f| f.role == *r))
            {
                Ok(())
            } else {
                Err(format!(
                    "{} plays the Modern data files (client_portal.dat and the rest): choose those for it.",
                    dereth_launch::eras::label(Some(era))
                ))
            }
        }
    }
}

/// What a world plays besides its settings, as its configuration and folder say.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Plays {
    /// Which world database: `era` (its era's own: `world.pack`, `world.pack.infiltration` or
    /// `world.pack.launch`, or the month's made in its folder, [`month_made`]),
    /// `lyceum` (one a Lyceum world was published as) or `own` (another its configuration names).
    pub database: &'static str,
    /// That world database, as the configuration names it.
    pub pack: String,
    /// The data overlay folder it plays, when it plays one.
    pub dat_overlay: Option<String>,
    /// That folder is the New Dereth data set the launcher built.
    pub data_set: bool,
    /// That folder is the month's own data files, over the base ones the world plays: made in its
    /// folder with its world ([`month_made`]), or built from its release's restore
    /// ([`crate::release_restore`]).
    pub month_files: bool,
    /// The systems of the month made in its folder and whether each is on, before the world's own
    /// changes to them; `None` where no month was made, or it doesn't say.
    pub month_systems: Option<BTreeMap<String, bool>>,
    /// The content overlay, where changes to content made in the world are kept, when it has one.
    pub content_overlay: Option<String>,
    /// When the Lyceum world it plays was published, in seconds since 1970.
    pub published: Option<u64>,
    /// Its Dereth Network key is kept: the file `[federation] key_file` names holds one.
    pub network_key: bool,
    /// The ACE world release its world database was made from, when that is known: the one Get
    /// world database fetched, or the one a published Lyceum world was built over.
    pub base: Option<WorldBase>,
    /// The releases the eras' own world databases in its folder were made from, those known.
    pub era_bases: Vec<WorldBase>,
}

/// A month made in a world's folder by its Empyrean's `empyrean-import world host`, as the
/// `month.json` beside its world database says.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct MonthMade {
    /// The month's layer.
    pub layer: String,
    /// The iterations of the portal and cell files its data files lie over.
    pub portal: u32,
    pub cell: u32,
    /// Its systems and whether each is on.
    #[serde(default)]
    pub systems: BTreeMap<String, bool>,
}

/// The month the world database `pack` of the world in `dir` was made with, when it is one made
/// there.
#[must_use]
pub fn month_made(pack: &Path, dir: &Path) -> Option<MonthMade> {
    let folder = pack
        .parent()
        .filter(|p| p.starts_with(dir.join("months")))?;
    let text = std::fs::read(folder.join("month.json")).ok()?;
    serde_json::from_slice(&text).ok()
}

/// Whether the folder `dats` holds a portal file of iteration `portal` beside a cell file of
/// iteration `cell`, under the names they had before Throne of Destiny or from it on.
#[must_use]
pub fn holds_pair(dats: &Path, portal: u32, cell: u32) -> bool {
    use dereth_dat::{DatFile, ModernDat};
    let is = |file: PathBuf, iteration: u32| {
        DatFile::read_iterations(&file).is_ok_and(|i| i.highest == iteration)
    };
    let older = [dats.join("portal.dat"), dats.join("cell.dat")];
    let later = [ModernDat::Portal, ModernDat::Cell].map(|f| f.in_dir(dats));
    [older, later]
        .into_iter()
        .any(|[p, c]| is(p, portal) && is(c, cell))
}

/// Write `text` as the configuration `path`: what was there stays until all of it is on the disk.
///
/// # Errors
/// A file that can't be written.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    use dereth_pack::store::{failed, DiskStore, SourceStore as _};
    let written = DiskStore.write(path, text.as_bytes());
    written.map_err(|e| failed(path, &e))
}

/// The configuration `text` of a world with data files of its own, sending them to every Dereth
/// player who joins.
///
/// # Errors
/// A configuration that does not read.
pub fn with_files_sent(text: &str) -> Result<String, String> {
    let mut doc = text.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    if let Some(overlay) = doc
        .get_mut("dat_overlay")
        .and_then(toml_edit::Item::as_table_like_mut)
    {
        overlay.remove("patching");
    }
    Ok(doc.to_string())
}

/// The configuration `text` of a new world on one month, whose portals its era's list doesn't
/// have right: every one is sent to its players' clients, so that plugins can plan routes.
///
/// # Errors
/// A configuration that does not read.
pub fn with_portals_sent(text: &str) -> Result<String, String> {
    let mut doc = text.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    doc["server"]["publish_portals"] = value(true);
    Ok(doc.to_string())
}

/// What the world in `dir`, configured by `text`, plays. A Lyceum world is one whose data overlay
/// sits beside a `publication.json`.
#[must_use]
pub fn plays(text: &str, dir: &Path) -> Plays {
    let doc = text.parse::<DocumentMut>().unwrap_or_default();
    let string = |table: Option<&toml_edit::Item>, key: &str| {
        table
            .and_then(|t| t.get(key))
            .and_then(toml_edit::Item::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let server = doc.get("server");
    let resolve = |path: &str| {
        let path = Path::new(path);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            dir.join(path)
        }
    };
    let pack = string(server, "world_pack_path").unwrap_or_else(|| "world.pack".into());
    let dat_overlay = string(doc.get("dat_overlay"), "path");
    let published = dat_overlay
        .as_deref()
        .and_then(|o| resolve(o).parent().map(|p| p.join("publication.json")))
        .and_then(|p| std::fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    let month = month_made(&resolve(&pack), dir);
    let month_folder = month
        .as_ref()
        .and_then(|_| resolve(&pack).parent().map(Path::to_path_buf));
    let plays_era_pack = month_folder.is_some()
        || eras()
            .iter()
            .any(|e| pack == era_pack(e) || pack.strip_prefix("./") == Some(era_pack(e)));
    let key_file =
        string(doc.get("federation"), "key_file").unwrap_or_else(|| NETWORK_KEY_FILE.into());
    // A published Lyceum world names the dump it was built over in its publication.
    let published_base = || {
        let overlay = resolve(dat_overlay.as_deref()?);
        let text = std::fs::read(overlay.parent()?.join("publication.json")).ok()?;
        let publication: serde_json::Value = serde_json::from_slice(&text).ok()?;
        world_base(publication.get("base")?.as_str()?)
    };
    let base = if published.is_some() {
        published_base()
    } else {
        recorded_base(&resolve(&pack))
    };
    Plays {
        database: if published.is_some() {
            "lyceum"
        } else if plays_era_pack {
            "era"
        } else {
            "own"
        },
        base,
        era_bases: eras()
            .into_iter()
            .map(|e| (e, dir.join(era_pack(e))))
            .filter(|(_, pack)| pack.is_file())
            .filter_map(|(e, pack)| recorded_base(&pack).filter(|b| b.era == e))
            .collect(),
        pack,
        data_set: dat_overlay
            .as_deref()
            .is_some_and(|o| dereth_launch::newdereth::is_data_set(&resolve(o))),
        month_files: dat_overlay.as_deref().is_some_and(|o| {
            let overlay = resolve(o);
            month_folder.is_some_and(|m| overlay.parent() == Some(m.as_path()))
                || crate::release_restore::read_built(&overlay).is_some()
        }),
        month_systems: month.map(|m| m.systems).filter(|s| !s.is_empty()),
        dat_overlay,
        content_overlay: string(server, "world_overlay_path"),
        published,
        network_key: holds_network_key(&resolve(&key_file)),
    }
}

/// Whether `next` may replace the settings the configuration `text` of the world in `dir` holds.
/// A world links to the Dereth Network only once its key is kept. A world that plays a data
/// overlay, as a published Lyceum world does, keeps the era and game data the overlay was made
/// for, unless the overlay is the New Dereth data set the launcher built or a month's files; a
/// world on a month made in its folder keeps that month's base files, wherever they are;
/// any other world plays the game data its era is drawn from ([`check_game_data`]).
///
/// # Errors
/// Why not, in words for a person.
pub fn check_change(text: &str, dir: &Path, next: &Settings) -> Result<(), String> {
    let before = Settings::from_config(text)?;
    let plays = plays(text, dir);
    if next.federation.enabled && !plays.network_key {
        return Err("Save the world's key before linking it to the Dereth Network.".into());
    }
    if plays.dat_overlay.is_some() && !plays.data_set && !plays.month_files {
        if before.era != next.era || before.dats != next.dats {
            return Err("The Lyceum world this world plays was built for its era and game data, so those stay as they are.".into());
        }
        return Ok(());
    }
    if let Some(month) = month_made(&dir.join(&plays.pack), dir) {
        if before.dats != next.dats && !holds_pair(&next.dats, month.portal, month.cell) {
            return Err(format!(
                "This world's month is made over other game data (portal {}, cell {}): choose a folder holding those files.",
                month.portal, month.cell
            ));
        }
    }
    check_game_data(&next.era, &next.dats)
}

/// The configuration `text` of the world in `dir` with the settings `next` saved over it, as
/// [`check_change`] allows, the status endpoint kept where the launcher put it. A published Lyceum
/// world and one on a month with files of its own keep sending their data to Dereth players: that is
/// how they get it. A month's files built for the world's release go with the era or the game data
/// they were built for.
///
/// # Errors
/// Why not, in words for a person.
pub fn save_over(text: &str, dir: &Path, next: &Settings) -> Result<String, String> {
    let mut next = next.clone();
    let before = Settings::from_config(text)?;
    next.status_port = before.status_port;
    next.status_host = before.status_host;
    let plays = plays(text, dir);
    if plays.published.is_some() || plays.month_files {
        next.patching.enabled = true;
    }
    check_change(text, dir, &next)?;
    let made_here = month_made(&dir.join(&plays.pack), dir).is_some();
    if plays.month_files && !made_here && (before.era != next.era || before.dats != next.dats) {
        return next.update_config(&without_overlay(text)?);
    }
    next.update_config(text)
}

/// The configuration `text` playing no data overlay.
fn without_overlay(text: &str) -> Result<String, String> {
    let mut doc = text.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    if let Some(overlay) = doc
        .get_mut("dat_overlay")
        .and_then(toml_edit::Item::as_table_like_mut)
    {
        overlay.remove("path");
    }
    Ok(doc.to_string())
}

/// What a New Dereth world is told when there is no New Dereth data set to play.
pub const NO_DATA_SET: &str = "Build the New Dereth data set in Library first.";

/// The configuration `text` of the world in `dir` made to play the New Dereth data set the
/// launcher built, whose data files are `land` (`None` when none is built): a New Dereth world
/// that plays no data overlay of its own, or plays the data set, plays `land`, sent to every
/// Dereth player who joins; a world of another era that plays the data set no longer does.
///
/// # Errors
/// A New Dereth world with no overlay of its own and no data set built ([`NO_DATA_SET`]), or a
/// configuration that does not read.
pub fn with_data_set(text: &str, dir: &Path, land: Option<&Path>) -> Result<String, String> {
    let mut doc = text.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    let era = Settings::from_config(text)?.era;
    let plays = plays(text, dir);
    // An overlay of its own that is gone, as the data set is once deleted, is played no longer.
    let own = !plays.data_set
        && plays
            .dat_overlay
            .as_deref()
            .is_some_and(|o| dir.join(o).is_dir());
    if era == "newdereth" {
        if own {
            return Ok(text.to_owned());
        }
        let land = land.ok_or(NO_DATA_SET)?;
        if !doc
            .get("dat_overlay")
            .is_some_and(toml_edit::Item::is_table)
        {
            doc["dat_overlay"] = toml_edit::Item::Table(toml_edit::Table::new());
        }
        doc["dat_overlay"]["path"] = value(land.to_string_lossy().as_ref());
        // The land is sent to every Dereth player who joins: that is how they get it.
        doc["dat_overlay"]["patching"] = value(true);
    } else if plays.data_set {
        return without_overlay(text);
    }
    Ok(doc.to_string())
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        self.validate_shared()?;
        if self.port == u16::MAX {
            return Err(
                "Choose a port from 1 to 65534: the world takes it and the one after it.".into(),
            );
        }
        if self.status_port == 0 {
            return Err("The world's status_address in empyrean.toml needs a port.".into());
        }
        if !self.dats.is_absolute() {
            return Err("Choose the full path to your game data folder.".into());
        }
        if !eras().contains(&self.era.as_str()) {
            return Err("Choose an era the world can play.".into());
        }
        let names = system_names();
        if let Some(unknown) = self.systems.keys().find(|k| !names.contains(&k.as_str())) {
            return Err(format!("{unknown} is not one of the era's systems."));
        }
        self.websocket.validate()?;
        if !(0..=i64::from(u32::MAX)).contains(&self.patching.records_per_minute)
            || !(1..=i64::from(u32::MAX)).contains(&self.patching.bytes_per_second)
        {
            return Err("Give the patching rates as whole numbers.".into());
        }
        Ok(())
    }

    /// What every world's settings must be, whatever its game: a name, an address to listen on,
    /// a port, a welcome message, player limits, a shutdown warning, a log level, and network
    /// settings that go together.
    ///
    /// # Errors
    /// What is wrong, in words for a person.
    pub fn validate_shared(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.len() > 128
            || self.name.chars().any(char::is_control)
        {
            return Err("Give the world a name of up to 128 characters.".into());
        }
        self.bind
            .parse::<IpAddr>()
            .map_err(|_| "Enter an IP address to listen on.")?;
        if self.port == 0 {
            return Err("Choose a port for the world.".into());
        }
        if self.welcome.chars().count() > 500 || !plain_text(&self.welcome, true) {
            return Err("Keep the welcome message to 500 characters of text.".into());
        }
        if !(1..=10_000).contains(&self.max_players) {
            return Err("Allow from 1 to 10,000 players at once.".into());
        }
        if self.max_per_address != -1 && !(1..=10_000).contains(&self.max_per_address) {
            return Err("Allow from 1 to 10,000 players from one address, or no limit.".into());
        }
        if !(0..=99_999).contains(&self.shutdown_warning) {
            return Err("Give a shutdown warning of 0 to 99,999 seconds.".into());
        }
        if !LOG_LEVELS.contains(&self.log_level.as_str()) {
            return Err("Choose a log level.".into());
        }
        self.federation.validate()
    }
    pub fn from_config(text: &str) -> Result<Self, String> {
        let doc = text.parse::<DocumentMut>().map_err(|e| e.to_string())?;
        let none = toml_edit::Item::None;
        let server = doc
            .get("server")
            .ok_or("The configuration has no server table.")?;
        let network = server.get("network").unwrap_or(&none);
        let get = |key: &str| server.get(key).unwrap_or(&none);
        let net = |key: &str| network.get(key).unwrap_or(&none);
        let status = get("status_address")
            .as_str()
            .unwrap_or("127.0.0.1:9100")
            .parse::<SocketAddr>()
            .map_err(|_| "The status address is invalid.")?;
        let port = match network.get("port") {
            None => 9000,
            Some(item) => item
                .as_integer()
                .and_then(|p| u16::try_from(p).ok())
                .ok_or("The game port is invalid.")?,
        };
        let defaults = Self::default();
        let era = doc
            .get("era")
            .and_then(|e| e.get("profile"))
            .and_then(toml_edit::Item::as_str)
            .unwrap_or("eor");
        let systems = system_names()
            .into_iter()
            .filter_map(|name| {
                let on = doc.get("era")?.get(name)?.as_bool()?;
                Some((name.to_owned(), on))
            })
            .collect();
        let table = |path: &[&str]| {
            path.iter()
                .try_fold(doc.as_item(), |item, key| item.get(key))
                .unwrap_or(&none)
        };
        let text = |item: &toml_edit::Item, key: &str, default: &str| {
            item.get(key)
                .and_then(toml_edit::Item::as_str)
                .unwrap_or(default)
                .to_owned()
        };
        let flag = |item: &toml_edit::Item, key: &str, default: bool| {
            item.get(key)
                .and_then(toml_edit::Item::as_bool)
                .unwrap_or(default)
        };
        let number = |item: &toml_edit::Item, key: &str, default: i64| {
            item.get(key)
                .and_then(toml_edit::Item::as_integer)
                .unwrap_or(default)
        };
        let ws = table(&["server", "websocket"]);
        let ws_defaults = WebSocket::default();
        let websocket = WebSocket {
            enabled: flag(ws, "enabled", ws_defaults.enabled),
            listen: text(ws, "listen", &ws_defaults.listen),
            tls_certificate: text(ws, "tls_certificate", ""),
            tls_private_key: text(ws, "tls_private_key", ""),
            behind_tls_proxy: flag(ws, "behind_tls_proxy", false),
            allowed_origins: ws
                .get("allowed_origins")
                .and_then(toml_edit::Item::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
            public_url: text(ws, "public_url", ""),
        };
        let fed = table(&["federation"]);
        let federation = Federation {
            enabled: flag(fed, "enabled", false),
            slug: text(fed, "slug", ""),
        };
        let overlay = table(&["dat_overlay"]);
        let patch_defaults = Patching::default();
        let patching = Patching {
            enabled: flag(overlay, "patching", patch_defaults.enabled),
            records_per_minute: number(
                overlay,
                "records_per_minute",
                patch_defaults.records_per_minute,
            ),
            bytes_per_second: number(overlay, "bytes_per_second", patch_defaults.bytes_per_second),
        };
        Ok(Self {
            name: get("world_name").as_str().unwrap_or("My world").into(),
            dats: PathBuf::from(get("dat_files_directory").as_str().unwrap_or("")),
            bind: net("host").as_str().unwrap_or("127.0.0.1").into(),
            port,
            status_port: status.port(),
            status_host: status.ip(),
            accounts: server
                .get("accounts")
                .and_then(|a| a.get("allow_auto_account_creation"))
                .unwrap_or(&none)
                .as_bool()
                .unwrap_or(true),
            era: era.into(),
            welcome: get("character_screen_message")
                .as_str()
                .unwrap_or("")
                .into(),
            max_players: net("maximum_allowed_sessions")
                .as_integer()
                .unwrap_or(defaults.max_players),
            max_per_address: net("maximum_allowed_sessions_per_ip_address")
                .as_integer()
                .unwrap_or(defaults.max_per_address),
            shutdown_warning: get("shutdown_interval")
                .as_integer()
                .unwrap_or(defaults.shutdown_warning),
            log_level: get("log_level").as_str().unwrap_or("info").into(),
            systems,
            websocket,
            federation,
            patching,
            // A Yalain world's own, which its settings read ([`crate::host_yalain::from_config`]).
            ruleset: defaults.ruleset.clone(),
        })
    }
    pub fn update_config(&self, original: &str) -> Result<String, String> {
        self.validate()?;
        let mut doc = original.parse::<DocumentMut>().map_err(|e| e.to_string())?;
        for table in ["server", "database", "era"] {
            if doc.get(table).is_none() {
                doc[table] = toml_edit::Item::Table(toml_edit::Table::new());
            }
            if !doc[table].is_table() {
                return Err(format!("{table} must be a table."));
            }
        }
        for table in ["network", "accounts"] {
            if doc["server"].get(table).is_none() {
                doc["server"][table] = toml_edit::Item::Table(toml_edit::Table::new());
            }
            if !doc["server"][table].is_table() {
                return Err(format!("server.{table} must be a table."));
            }
        }
        set(&mut doc["server"]["world_name"], &self.name);
        set(
            &mut doc["server"]["dat_files_directory"],
            self.dats.to_string_lossy().as_ref(),
        );
        set(
            &mut doc["server"]["status_address"],
            SocketAddr::new(self.status_host, self.status_port).to_string(),
        );
        set(&mut doc["server"]["interactive_console"], true);
        set(&mut doc["server"]["update"], "off");
        set(&mut doc["server"]["network"]["host"], &self.bind);
        set(&mut doc["server"]["network"]["port"], i64::from(self.port));
        set(
            &mut doc["server"]["accounts"]["allow_auto_account_creation"],
            self.accounts,
        );
        set(&mut doc["era"]["profile"], &self.era);
        set(
            &mut doc["server"]["character_screen_message"],
            escaped(&self.welcome)?,
        );
        // The era's systems: those the world names over the era's own, and no others.
        for name in system_names() {
            match self.systems.get(name) {
                Some(on) => set(&mut doc["era"][name], *on),
                None => {
                    if let Some(era) = doc["era"].as_table_like_mut() {
                        era.remove(name);
                    }
                }
            }
        }
        put_websocket(&mut doc, &self.websocket)?;
        let fed = &self.federation;
        put(&mut doc, &["federation"], "enabled", fed.enabled, false)?;
        put(&mut doc, &["federation"], "slug", fed.slug.as_str(), "")?;
        let patching = &self.patching;
        let defaults = Patching::default();
        let at = ["dat_overlay"];
        put(
            &mut doc,
            &at,
            "patching",
            patching.enabled,
            defaults.enabled,
        )?;
        put(
            &mut doc,
            &at,
            "records_per_minute",
            patching.records_per_minute,
            defaults.records_per_minute,
        )?;
        put(
            &mut doc,
            &at,
            "bytes_per_second",
            patching.bytes_per_second,
            defaults.bytes_per_second,
        )?;
        set(
            &mut doc["server"]["network"]["maximum_allowed_sessions"],
            self.max_players,
        );
        set(
            &mut doc["server"]["network"]["maximum_allowed_sessions_per_ip_address"],
            self.max_per_address,
        );
        set(
            &mut doc["server"]["shutdown_interval"],
            self.shutdown_warning,
        );
        set(&mut doc["server"]["log_level"], &self.log_level);
        // The era's own world database, unless the world names one of its own.
        let pack = doc["server"]
            .get("world_pack_path")
            .and_then(toml_edit::Item::as_str)
            .map(str::to_owned);
        let ours = |p: &str| {
            eras()
                .iter()
                .any(|e| p == era_pack(e) || p.strip_prefix("./") == Some(era_pack(e)))
        };
        if pack.as_deref().is_none_or(ours) {
            set(&mut doc["server"]["world_pack_path"], era_pack(&self.era));
        }
        for (table, key, default) in [
            ("server", "world_pack_path", "world.pack"),
            ("database", "auth_db_path", "auth.db"),
            ("database", "shard_db_path", "shard.db"),
        ] {
            if doc[table].get(key).is_none() {
                doc[table][key] = value(default);
            }
        }
        Ok(doc.to_string())
    }
}

/// Whether two values are the same value, however each is written.
fn same(a: &toml_edit::Value, b: &toml_edit::Value) -> bool {
    use toml_edit::Value as V;
    match (a, b) {
        (V::String(x), V::String(y)) => x.value() == y.value(),
        (V::Integer(x), V::Integer(y)) => x.value() == y.value(),
        (V::Boolean(x), V::Boolean(y)) => x.value() == y.value(),
        (V::Array(x), V::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(a, b)| same(a, b))
        }
        _ => false,
    }
}

/// `text` as a TOML basic string, its line ends written `\n`, as `empyrean.toml`'s own comments
/// ask for a message of several lines.
pub(crate) fn escaped(text: &str) -> Result<toml_edit::Value, String> {
    // A JSON string's escapes are all TOML basic-string escapes.
    serde_json::to_string(text)
        .map_err(|e| e.to_string())?
        .parse::<toml_edit::Value>()
        .map_err(|e| e.to_string())
}

/// `[server.websocket]` written into `doc`, each key only when it differs from the server's
/// default or the file already has it: Empyrean's and Yalain's file alike.
///
/// # Errors
/// The file's table is not a table.
pub(crate) fn put_websocket(doc: &mut DocumentMut, ws: &WebSocket) -> Result<(), String> {
    let ws_defaults = WebSocket::default();
    let at = ["server", "websocket"];
    put(doc, &at, "enabled", ws.enabled, ws_defaults.enabled)?;
    put(
        doc,
        &at,
        "listen",
        ws.listen.as_str(),
        ws_defaults.listen.as_str(),
    )?;
    put(doc, &at, "tls_certificate", ws.tls_certificate.as_str(), "")?;
    put(doc, &at, "tls_private_key", ws.tls_private_key.as_str(), "")?;
    put(doc, &at, "behind_tls_proxy", ws.behind_tls_proxy, false)?;
    put(
        doc,
        &at,
        "allowed_origins",
        ws.allowed_origins
            .iter()
            .map(String::as_str)
            .collect::<toml_edit::Array>(),
        toml_edit::Array::new(),
    )?;
    put(doc, &at, "public_url", ws.public_url.as_str(), "")?;
    Ok(())
}

/// Sets `key` in the table at `path` to `next`, as [`set`] does. A key the file does not have is
/// left out while `next` is the server's `default`, and so is a table it would be the first in.
pub(crate) fn put(
    doc: &mut DocumentMut,
    path: &[&str],
    key: &str,
    next: impl Into<toml_edit::Value>,
    default: impl Into<toml_edit::Value>,
) -> Result<(), String> {
    let (next, default) = (next.into(), default.into());
    let quiet = same(&next, &default);
    let mut item = doc.as_item_mut();
    for (i, part) in path.iter().enumerate() {
        if item.get(part).is_none() {
            if quiet {
                return Ok(());
            }
            item[part] = toml_edit::Item::Table(toml_edit::Table::new());
        }
        item = &mut item[part];
        if !item.is_table_like() {
            return Err(format!("{} must be a table.", path[..=i].join(".")));
        }
    }
    if item.get(key).is_none() && quiet {
        return Ok(());
    }
    set(&mut item[key], next);
    Ok(())
}

/// Sets `item` to `next`, keeping its comment; a value that is already `next` is left as written.
pub(crate) fn set(item: &mut toml_edit::Item, next: impl Into<toml_edit::Value>) {
    let next = next.into();
    if item.as_value().is_some_and(|v| same(v, &next)) {
        return;
    }
    let decor = item.as_value().map(|v| v.decor().clone());
    *item = value(next);
    if let Some(decor) = decor {
        *item.as_value_mut().expect("assigned value").decor_mut() = decor;
    }
}

pub fn validate_managed(text: &str, dir: &std::path::Path) -> Result<(), String> {
    let doc = text.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    let server = doc.get("server").ok_or("The server table is missing.")?;
    if server
        .get("interactive_console")
        .and_then(toml_edit::Item::as_bool)
        == Some(false)
    {
        return Err(
            "The launcher needs interactive_console = true to stop the world cleanly.".into(),
        );
    }
    if server
        .get("update")
        .and_then(toml_edit::Item::as_str)
        .unwrap_or("off")
        != "off"
    {
        return Err("The launcher updates this server itself: server.update must be 'off'.".into());
    }
    for key in ["auth_db_path", "shard_db_path"] {
        let path = doc
            .get("database")
            .and_then(|d| d.get(key))
            .and_then(toml_edit::Item::as_str)
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                dir.join(if key == "auth_db_path" {
                    "auth.db"
                } else {
                    "shard.db"
                })
            });
        let path = if path.is_absolute() {
            path
        } else {
            dir.join(path)
        };
        if !path.starts_with(dir)
            || path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(format!("{key} must stay inside this world's folder."));
        }
    }
    Ok(())
}

pub fn redact(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    if ["password", "authorization", "secret", "token", "credential"]
        .iter()
        .any(|s| lower.contains(s))
    {
        "[credential details hidden]".into()
    } else {
        line.chars().take(8192).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings() -> Settings {
        Settings {
            dats: std::env::temp_dir(),
            ..Settings::default()
        }
    }
    #[test]
    fn common_settings_keep_custom_tables_comments_and_database_locations() {
        let input = "# operator notes\n[server]\nworld_name = 'Old' # world label\ncustom = 7 # keep this\n[database]\nauth_db_path = 'accounts/custom.db'\n[era]\nprofile = 'infiltration'\n";
        let text = Settings {
            era: "infiltration".into(),
            ..settings()
        }
        .update_config(input)
        .unwrap();
        assert!(text.contains("# operator notes"));
        assert!(text.contains("# world label"));
        assert!(text.contains("custom = 7 # keep this"));
        assert!(text.contains("accounts/custom.db"));
        assert!(text.contains("profile = 'infiltration'"));
        let read = Settings::from_config(&text).unwrap();
        assert_eq!(read.name, "My world");
        assert_eq!(read.port, 9000);
        assert!(text.contains("update = \"off\""));
    }
    #[test]
    fn managed_hosts_require_valid_names_ports_addresses_and_absolute_data_paths() {
        let mut s = settings();
        s.validate().unwrap();
        s.port = 65535;
        assert!(s.validate().is_err());
        s.port = 9000;
        s.bind = "example.com".into();
        assert!(s.validate().is_err());
        s.bind = "127.0.0.1".into();
        s.dats = "relative".into();
        assert!(s.validate().is_err());
        s.dats = std::env::temp_dir();
        s.name = "\n".into();
        assert!(s.validate().is_err());
    }
    #[test]
    fn credential_lines_are_hidden_before_display_or_export() {
        for line in [
            "password=abc",
            "Authorization: Bearer abc",
            "hub token abc",
            "secret: abc",
        ] {
            assert_eq!(redact(line), "[credential details hidden]");
        }
        assert_eq!(redact("World ready"), "World ready");
    }
    #[test]
    fn invalid_ports_and_status_addresses_are_not_silently_replaced() {
        for port in ["-1", "65536", "'9000'"] {
            assert!(Settings::from_config(&format!("[server.network]\nport={port}\n")).is_err());
        }
        for status in ["'nowhere:9100'", "'127.0.0.1'"] {
            assert!(
                Settings::from_config(&format!("[server]\nstatus_address={status}\n")).is_err(),
                "{status}"
            );
        }
    }
    #[test]
    fn managed_hosts_refuse_an_independent_updater_or_external_character_databases() {
        let dir = std::env::temp_dir().join("managed-host");
        let good = settings().update_config("").unwrap();
        validate_managed(&good, &dir).unwrap();
        assert!(validate_managed(
            &good.replace("update = \"off\"", "update = \"patch\""),
            &dir
        )
        .is_err());
        assert!(validate_managed(&good.replace("auth.db", "../someone-else.db"), &dir).is_err());
        assert!(validate_managed(
            &good.replace("interactive_console = true", "interactive_console = false"),
            &dir
        )
        .is_err());
        assert!(Settings::from_config("").is_err());
        Settings::from_config("[server]\nworld_name='A'\n").unwrap();
    }

    /// The Settings screen's keys are read and written where `empyrean.toml` keeps them, every
    /// other key and comment kept, and a value that does not change stays as it was written.
    #[test]
    fn every_setting_is_read_and_written_in_its_place() {
        let input = "# notes\n[server]\nworld_name = 'Old' # its name\nlog_level = 'info'\ncustom = 7\n[server.network]\nmaximum_allowed_sessions = 64\n[era]\nprofile = 'eor'\ncloaks = false\n";
        let mut s = Settings::from_config(input).unwrap();
        assert_eq!(s.max_players, 64);
        assert_eq!(s.era, "eor");
        s.dats = std::env::temp_dir();
        s.name = "New".into();
        s.welcome = "Be kind".into();
        s.max_per_address = 2;
        s.shutdown_warning = 300;
        s.log_level = "debug".into();
        let text = s.update_config(input).unwrap();
        assert!(
            text.contains("# notes") && text.contains("custom = 7"),
            "{text}"
        );
        assert!(text.contains("world_name = \"New\" # its name"), "{text}");
        assert!(
            text.contains("profile = 'eor'"),
            "unchanged, as written: {text}"
        );
        assert!(text.contains("cloaks = false"), "{text}");
        let back = Settings::from_config(&text).unwrap();
        assert_eq!(back, s);
    }

    /// Each era plays its own world database, unless the world names one of its own.
    #[test]
    fn each_era_plays_its_own_world_database() {
        let mut s = settings();
        let text = s.update_config("").unwrap();
        assert!(text.contains("world_pack_path = \"world.pack\""), "{text}");
        s.era = "infiltration".into();
        let text = s.update_config(&text).unwrap();
        assert!(
            text.contains("world_pack_path = \"world.pack.infiltration\""),
            "{text}"
        );
        assert!(text.contains("profile = \"infiltration\""), "{text}");
        let own = "[server]\nworld_pack_path = 'published/snapshot-1/world.pack'\n";
        let text = s.update_config(own).unwrap();
        assert!(text.contains("published/snapshot-1/world.pack"), "{text}");
        assert_eq!(era_pack("eor"), "world.pack");
        s.era = "launch".into();
        s.validate().unwrap();
        let text = s.update_config("").unwrap();
        assert!(
            text.contains("world_pack_path = \"world.pack.launch\""),
            "{text}"
        );
        assert!(text.contains("profile = \"launch\""), "{text}");
        s.era = "gold".into();
        assert!(s.validate().is_err(), "no such era");
    }

    /// While the launcher does not offer New Dereth, no new world is made to play it and no world
    /// is moved to it, but a world that plays it still checks, saves and plays its world database.
    #[test]
    fn a_new_dereth_world_keeps_its_era_while_new_dereth_is_hidden() {
        assert!(check_era_offered("newdereth", None, false).is_err());
        assert!(check_era_offered("newdereth", Some("eor"), false).is_err());
        check_era_offered("newdereth", None, true).unwrap();
        check_era_offered("newdereth", Some("newdereth"), false).unwrap();
        check_era_offered("eor", Some("newdereth"), false).unwrap();
        check_era_offered("infiltration", None, false).unwrap();
        let nd = Settings {
            era: "newdereth".into(),
            ..settings()
        };
        nd.validate().expect("a New Dereth world still checks");
        let text = nd.update_config("").unwrap();
        assert!(
            text.contains("world_pack_path = \"world.pack.newdereth\""),
            "{text}"
        );
        let saved = nd.update_config(&text).unwrap();
        assert_eq!(Settings::from_config(&saved).unwrap().era, "newdereth");
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("world.pack.newdereth"), b"").unwrap();
        assert_eq!(plays(&text, dir.path()).database, "era");
    }

    /// Every era the Settings screen offers can be saved, each with a world database of its own.
    #[test]
    fn every_era_the_settings_screen_offers_can_be_saved() {
        let eras = dereth_launch::eras::eras(true);
        let mut packs: Vec<_> = eras.iter().map(|e| era_pack(e.name)).collect();
        packs.sort_unstable();
        packs.dedup();
        assert_eq!(packs.len(), eras.len(), "{packs:?}");
        for era in eras {
            let s = Settings {
                era: era.name.into(),
                ..settings()
            };
            s.validate().unwrap();
            let saved = s.update_config("").unwrap();
            assert_eq!(Settings::from_config(&saved).unwrap().era, era.name);
        }
    }

    /// The Settings screen's numbers and words are held to what the server takes.
    #[test]
    fn the_settings_are_held_to_what_the_server_takes() {
        let ok = settings();
        ok.validate().unwrap();
        for bad in [
            Settings {
                max_players: 0,
                ..settings()
            },
            Settings {
                max_per_address: 0,
                ..settings()
            },
            Settings {
                shutdown_warning: -1,
                ..settings()
            },
            Settings {
                log_level: "loud".into(),
                ..settings()
            },
            Settings {
                welcome: "a\tb".into(),
                ..settings()
            },
            Settings {
                welcome: "a".repeat(501),
                ..settings()
            },
            Settings {
                systems: BTreeMap::from([("flying".to_owned(), true)]),
                ..settings()
            },
            Settings {
                patching: Patching {
                    bytes_per_second: 0,
                    ..Patching::default()
                },
                ..settings()
            },
        ] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
        Settings {
            max_per_address: -1,
            ..settings()
        }
        .validate()
        .unwrap();
    }

    /// The welcome message keeps its lines, written `\n` in the file as its comment asks.
    #[test]
    fn a_welcome_of_several_lines_is_written_with_newline_escapes() {
        let s = Settings {
            welcome: "Welcome, \"traveller\".\nBe kind.".into(),
            ..settings()
        };
        let text = s.update_config("").unwrap();
        assert!(
            text.contains(r#"character_screen_message = "Welcome, \"traveller\".\nBe kind.""#),
            "{text}"
        );
        assert_eq!(Settings::from_config(&text).unwrap().welcome, s.welcome);
        // A message written by hand in a multi-line string, unchanged, stays as it was written.
        let by_hand = "[server]\ncharacter_screen_message = \"\"\"\nHi\nthere\"\"\"\n";
        let mut read = Settings::from_config(by_hand).unwrap();
        assert_eq!(read.welcome, "Hi\nthere");
        read.dats = std::env::temp_dir();
        assert!(read
            .update_config(by_hand)
            .unwrap()
            .contains("\"\"\"\nHi\nthere\"\"\""));
    }

    /// The era's systems a world turns on or off are its `[era]` keys over the profile: one
    /// changed is written, one given back to the profile loses its key, and keys the launcher
    /// does not know are kept.
    #[test]
    fn era_systems_are_the_keys_over_the_profile_and_others_are_kept() {
        let input =
            "[server]\n[era]\nprofile = 'eor'\ncloaks = false # no cloaks here\nmystery = 1\n";
        let mut s = Settings::from_config(input).unwrap();
        assert_eq!(s.systems, BTreeMap::from([("cloaks".to_owned(), false)]));
        s.dats = std::env::temp_dir();
        s.systems = BTreeMap::from([("aetheria".to_owned(), false), ("trade".to_owned(), true)]);
        let text = s.update_config(input).unwrap();
        assert!(!text.contains("cloaks"), "{text}");
        assert!(
            text.contains("aetheria = false") && text.contains("trade = true"),
            "{text}"
        );
        assert!(text.contains("mystery = 1"), "{text}");
        assert_eq!(Settings::from_config(&text).unwrap(), s);
    }

    /// The WebSocket endpoint, the Dereth Network and patching are read and written in their
    /// tables; a new world's file names none of them while they keep the server's defaults. The
    /// status endpoint's public address and the network key's file are not settings: a value the
    /// file gives them is kept as written.
    #[test]
    fn websocket_network_and_patching_settings_are_written_only_when_set() {
        let plain = settings().update_config("").unwrap();
        for absent in [
            "websocket",
            "federation",
            "dat_overlay",
            "status_public_url",
        ] {
            assert!(!plain.contains(absent), "{absent}: {plain}");
        }
        let input = "[server]\nstatus_public_url = 'https://status.example.org/status'\n[federation]\n# from the operators page\nslug = 'old'\nkey_file = 'keys/world.key'\n";
        let s = Settings {
            websocket: WebSocket {
                enabled: true,
                tls_certificate: "certs/play.pem".into(),
                tls_private_key: "certs/play.key".into(),
                allowed_origins: vec!["https://play.example.org".into()],
                public_url: "wss://play.example.org/ws".into(),
                ..WebSocket::default()
            },
            federation: Federation {
                enabled: true,
                slug: "my-world".into(),
            },
            patching: Patching {
                enabled: false,
                ..Patching::default()
            },
            ..settings()
        };
        let text = s.update_config(input).unwrap();
        assert!(text.contains("[server.websocket]"), "{text}");
        assert!(
            text.contains("allowed_origins = [\"https://play.example.org\"]"),
            "{text}"
        );
        assert!(
            text.contains("# from the operators page\nslug = \"my-world\""),
            "{text}"
        );
        assert!(text.contains("[dat_overlay]\npatching = false"), "{text}");
        assert!(!text.contains("listen"), "defaults: {text}");
        assert!(
            text.contains("status_public_url = 'https://status.example.org/status'")
                && text.contains("key_file = 'keys/world.key'"),
            "kept as written: {text}"
        );
        assert_eq!(Settings::from_config(&text).unwrap(), s);
    }

    #[test]
    fn browser_players_need_a_secure_connection_and_allowed_pages() {
        let ws = |f: fn(&mut WebSocket)| {
            let mut w = WebSocket {
                enabled: true,
                behind_tls_proxy: true,
                ..WebSocket::default()
            };
            f(&mut w);
            w.validate()
        };
        ws(|_| {}).unwrap();
        ws(|w| w.listen = "127.0.0.1:9180".into()).unwrap();
        ws(|w| {
            w.behind_tls_proxy = false;
            w.listen = "127.0.0.1:9180".into();
        })
        .unwrap();
        assert!(
            ws(|w| w.behind_tls_proxy = false).is_err(),
            "plain on every address"
        );
        ws(|w| {
            w.behind_tls_proxy = false;
            w.tls_certificate = "a.pem".into();
            w.tls_private_key = "a.key".into();
        })
        .unwrap();
        assert!(ws(|w| w.tls_certificate = "a.pem".into()).is_err(), "half");
        assert!(ws(|w| w.listen = "9443".into()).is_err());
        assert!(ws(|w| w.allowed_origins = vec!["play.example.org".into()]).is_err());
        assert!(ws(|w| w.allowed_origins = vec!["https://a.example/page".into()]).is_err());
        assert!(ws(|w| w.public_url = "https://play.example.org".into()).is_err());
    }

    #[test]
    fn a_network_name_is_two_to_twelve_lowercase_letters_and_digits() {
        for good in ["ab", "my-world", "coldeve2", "a-b-c"] {
            assert!(is_slug(good), "{good}");
        }
        for bad in [
            "a",
            "My-World",
            "-ab",
            "ab-",
            "a--b",
            "thirteen-char",
            "a b",
        ] {
            assert!(!is_slug(bad), "{bad}");
        }
        let on = Federation {
            enabled: true,
            ..Federation::default()
        };
        assert!(on.validate().is_err(), "on, with no name");
        Federation::default().validate().unwrap();
    }

    /// A world plays the data files its era is drawn from, by the client's rule: Infiltration the
    /// February 2005 pair, Launch that or the 1999 pair, the end of retail the Modern files.
    #[test]
    fn an_era_before_throne_of_destiny_plays_its_pair() {
        let temp = tempfile::tempdir().unwrap();
        let modern = temp.path().join("modern");
        let classic = temp.path().join("classic");
        dereth_launch::testing::write_dat_set(&modern, dereth_launch::Iterations::END_OF_RETAIL);
        dereth_launch::testing::write_classic_set(&classic, 2112, 1593);
        check_game_data("eor", &modern).unwrap();
        check_game_data("infiltration", &classic).unwrap();
        let wrong = check_game_data("infiltration", &modern).unwrap_err();
        assert!(wrong.contains("Infiltration data files"), "{wrong}");
        assert!(check_game_data("eor", &classic).is_err());
        // Launch takes the February 2005 pair, which a release restoring its month plays over, or
        // the 1999 pair, which one restoring none plays as it is; Infiltration not the 1999 pair.
        check_game_data("launch", &classic).unwrap();
        let original = temp.path().join("original");
        dereth_launch::testing::write_classic_set(&original, 105, 67);
        check_game_data("launch", &original).unwrap();
        let older = check_game_data("infiltration", &original).unwrap_err();
        assert!(
            older.contains("Infiltration data files") && older.contains("Library"),
            "the server takes no 1999 pair for Infiltration: {older}"
        );
        let later = temp.path().join("aug2000");
        dereth_launch::testing::write_classic_set(&later, 124, 108);
        let other = check_game_data("launch", &later).unwrap_err();
        assert!(other.contains("AC1999"), "{other}");
    }

    /// A world that plays a Lyceum world keeps the era and game data it was published for; any
    /// other world may change them, to data files its era is drawn from.
    #[test]
    fn a_published_world_keeps_its_era_and_game_data() {
        let temp = tempfile::tempdir().unwrap();
        let modern = temp.path().join("modern");
        let classic = temp.path().join("classic");
        dereth_launch::testing::write_dat_set(&modern, dereth_launch::Iterations::END_OF_RETAIL);
        dereth_launch::testing::write_classic_set(&classic, 2112, 1593);
        let world = Settings {
            dats: modern.clone(),
            ..Settings::default()
        };
        let text = world.update_config("").unwrap();
        let infiltration = |dats: &Path| Settings {
            era: "infiltration".into(),
            dats: dats.to_path_buf(),
            ..world.clone()
        };
        let dir = temp.path();
        check_change(&text, dir, &infiltration(&classic)).unwrap();
        assert!(check_change(&text, dir, &infiltration(&modern)).is_err());
        let published = format!("{text}\n[dat_overlay]\npath = 'published/snapshot-0/overlay'\n");
        assert!(check_change(&published, dir, &infiltration(&classic)).is_err());
        assert!(check_change(
            &published,
            dir,
            &Settings {
                dats: classic.clone(),
                ..world.clone()
            }
        )
        .is_err());
        check_change(
            &published,
            dir,
            &Settings {
                name: "Renamed".into(),
                ..world.clone()
            },
        )
        .unwrap();
    }

    /// A New Dereth world plays the data set the Library built, sent to every Dereth player who
    /// joins, and is not held to New Dereth by it: moved to another era it no longer plays it. A
    /// published Lyceum world's overlay still holds its world to its era and game data, and stays
    /// what a New Dereth world plays. With no data set built, a New Dereth world is told to build
    /// one.
    #[test]
    fn a_new_dereth_world_plays_the_data_set_without_being_held_to_it() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let modern = dir.join("modern");
        dereth_launch::testing::write_dat_set(&modern, dereth_launch::Iterations::END_OF_RETAIL);
        let set = dir.join("library").join(dereth_launch::newdereth::FOLDER);
        let land = set.join("overlay");
        std::fs::create_dir_all(&land).unwrap();
        std::fs::write(set.join(dereth_launch::newdereth::MARKER), "{}").unwrap();
        let nd = Settings {
            era: "newdereth".into(),
            dats: modern.clone(),
            ..Settings::default()
        };
        let plain = nd.update_config("").unwrap();
        assert_eq!(
            with_data_set(&plain, dir, None).unwrap_err(),
            NO_DATA_SET,
            "nothing to play"
        );
        assert_eq!(
            NO_DATA_SET,
            "Build the New Dereth data set in Library first."
        );
        let text = with_data_set(&plain, dir, Some(&land)).unwrap();
        let shown = plays(&text, dir);
        assert_eq!(
            shown.dat_overlay.as_deref(),
            Some(land.to_string_lossy().as_ref())
        );
        assert!(shown.data_set && shown.published.is_none());
        assert!(text.contains("patching = true"), "{text}");
        assert_eq!(with_data_set(&text, dir, Some(&land)).unwrap(), text);
        // Not held to New Dereth: another era may be saved, and then plays no data set.
        let eor = Settings {
            era: "eor".into(),
            ..nd.clone()
        };
        check_change(&text, dir, &eor).unwrap();
        let moved = with_data_set(&save_over(&text, dir, &eor).unwrap(), dir, Some(&land)).unwrap();
        assert_eq!(plays(&moved, dir).dat_overlay, None);
        assert_eq!(Settings::from_config(&moved).unwrap().era, "eor");
        // A published world's overlay holds it, and a New Dereth world keeps playing it.
        let published = format!(
            "{}\n[dat_overlay]\npath = 'published/snapshot-0/overlay'\n",
            plain.trim_end()
        );
        assert!(!plays(&published, dir).data_set);
        let held = check_change(&published, dir, &eor).unwrap_err();
        assert!(held.contains("stay as they are"), "{held}");
        std::fs::create_dir_all(dir.join("published/snapshot-0/overlay")).unwrap();
        assert_eq!(with_data_set(&published, dir, None).unwrap(), published);
        // A data set deleted since: a New Dereth world is told to build it again.
        std::fs::remove_dir_all(&set).unwrap();
        assert_eq!(with_data_set(&text, dir, None).unwrap_err(), NO_DATA_SET);
        // An end-of-retail world plays no data set.
        let other = eor.update_config("").unwrap();
        assert_eq!(with_data_set(&other, dir, None).unwrap(), other);
    }

    /// What a world plays: its era's world database, its own, or a published Lyceum world's, with
    /// when that was published; and whether its network key file is there.
    #[test]
    fn a_world_plays_its_eras_database_its_own_or_a_lyceum_worlds() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let era = plays(
            "[server]\nworld_pack_path = './world.pack.infiltration'\n",
            dir,
        );
        assert_eq!((era.database, era.network_key), ("era", false));
        let own = plays(
            "[server]\nworld_pack_path = 'D:/packs/mine.pack'\nworld_overlay_path = 'content.db'\n",
            dir,
        );
        assert_eq!(own.database, "own");
        assert_eq!(own.content_overlay.as_deref(), Some("content.db"));
        let snapshot = dir.join("published/snapshot-0");
        std::fs::create_dir_all(snapshot.join("overlay")).unwrap();
        std::fs::write(snapshot.join("publication.json"), b"{}").unwrap();
        std::fs::write(dir.join("network.key"), format!("{KEY}\n")).unwrap();
        let lyceum = plays(
            "[server]\nworld_pack_path = 'published/snapshot-0/world.pack'\n[dat_overlay]\npath = 'published/snapshot-0/overlay'\n",
            dir,
        );
        assert_eq!(lyceum.database, "lyceum");
        assert!(lyceum.published.is_some() && lyceum.network_key);
        assert_eq!(
            lyceum.dat_overlay.as_deref(),
            Some("published/snapshot-0/overlay")
        );
    }

    /// A world database's base is the ACE release its dump names: read from what the import tool
    /// says when it fetches one, kept beside the pack, and shown for a world that plays the era's
    /// own database or a Lyceum world built over one; a name of any other shape is no release.
    #[test]
    fn a_world_databases_base_is_the_ace_release_its_dump_names() {
        assert_eq!(
            world_base("ACE-World-Database-v0.9.295.sql"),
            Some(WorldBase {
                era: "eor",
                version: "v0.9.295".into()
            })
        );
        assert_eq!(
            world_base("ACE-World-16PY-db-v0.8.8.sql.zip").map(|b| (b.era, b.version)),
            Some(("infiltration", "v0.8.8".into()))
        );
        for other in [
            "mine.sql",
            "ACE-World-Database-v0.9.sql",
            "ACE-World-Database-0.9.295.sql",
            "ACE-World-Database-v0.9.295x.sql",
            "ACE-World-Database-v0.9.295",
        ] {
            assert_eq!(world_base(other), None, "{other}");
        }
        // What `fetch` prints, cached or downloaded.
        let cached = "v0.9.295 is already cached: C:\\Users\\you\\AppData\\Local\\Empyrean\\world-database\\ACE-World-Database-v0.9.295.sql\nwrote world.pack";
        assert_eq!(
            fetched_dump(cached).as_deref(),
            Some("ACE-World-Database-v0.9.295.sql")
        );
        let downloaded = "downloading https://github.com/ACEmulator/ACE-World-16PY/releases/download/v0.8.8/ACE-World-16PY-db-v0.8.8.sql.zip\nzip SHA-256 0a matches the pin\ncached /home/you/.cache/empyrean/world-database/ACE-World-16PY-db-v0.8.8.sql (1 bytes) in 1.0s\n";
        assert_eq!(
            fetched_dump(downloaded).as_deref(),
            Some("ACE-World-16PY-db-v0.8.8.sql")
        );
        assert_eq!(fetched_dump("nothing fetched"), None);
        // A built pack's address names its source commit; the file it caches names the release.
        let built = "downloading https://github.com/dereth-network/empyrean-world-launch/releases/download/v0.1.0/empyrean-world-launch-80adf514.zip\nzip SHA-256 0a matches GitHub's digest\ncached C:\\Users\\a you\\world-database\\empyrean-world-launch-v0.1.0.pack (1 bytes) in 1.0s\nwrote C:\\worlds\\world.pack.launch\n";
        assert_eq!(
            fetched_dump(built).as_deref(),
            Some("empyrean-world-launch-v0.1.0.pack")
        );
        assert_eq!(
            world_base("empyrean-world-launch-v0.1.0.pack").map(|b| (b.era, b.version)),
            Some(("launch", "v0.1.0".into()))
        );
        assert_eq!(world_base("empyrean-world-launch-80adf514.pack"), None);
        assert_eq!(world_base("empyrean-world-launch-v0.1.0.sql"), None);

        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("world.pack"), b"pack").unwrap();
        std::fs::write(
            base_record(&dir.join("world.pack")),
            "ACE-World-Database-v0.9.295.sql\n",
        )
        .unwrap();
        // A record left beside a pack that is gone says nothing.
        std::fs::write(
            base_record(&dir.join("world.pack.infiltration")),
            "ACE-World-16PY-db-v0.8.8.sql\n",
        )
        .unwrap();
        let era = plays("[server]\nworld_pack_path = 'world.pack'\n", dir);
        assert_eq!(
            era.base.as_ref().map(|b| b.version.as_str()),
            Some("v0.9.295")
        );
        assert_eq!(era.era_bases.len(), 1);
        assert_eq!(era.era_bases[0].era, "eor");
        let snapshot = dir.join("published/snapshot-0");
        std::fs::create_dir_all(snapshot.join("overlay")).unwrap();
        std::fs::write(
            snapshot.join("publication.json"),
            br#"{"base":"ACE-World-16PY-db-v0.8.8.sql"}"#,
        )
        .unwrap();
        let lyceum = plays(
            "[server]\nworld_pack_path = 'published/snapshot-0/world.pack'\n[dat_overlay]\npath = 'published/snapshot-0/overlay'\n",
            dir,
        );
        assert_eq!(
            lyceum.base.map(|b| (b.era, b.version)),
            Some(("infiltration", "v0.8.8".into()))
        );
        let unknown = plays("[server]\nworld_pack_path = 'D:/packs/mine.pack'\n", dir);
        assert_eq!(unknown.base, None);
    }

    /// A key of the shape Empyrean reads, made up for these tests.
    const KEY: &str = "drth_AbCdEfGhIjKlMnOpQrStUvWxYz0123456789-_xyzAB";

    /// A pasted key is taken without the space around it when it has the shape Empyrean reads
    /// from its key file, and refused in plain words otherwise, the paste never repeated.
    #[test]
    fn a_pasted_network_key_is_held_to_the_shape_empyrean_reads() {
        assert_eq!(KEY.len(), 48);
        assert_eq!(network_key(&format!("  {KEY}\r\n")), Ok(KEY));
        let short = &KEY[..47];
        let spaced = format!("{} {}", &KEY[..20], &KEY[21..]);
        let other = format!("drth-{}", &KEY[5..]);
        let symbol = format!("{}!", &KEY[..47]);
        for bad in ["", "   ", short, &spaced, &other, &symbol] {
            let said = network_key(bad).unwrap_err();
            assert!(
                !said.contains("AbCdEf"),
                "the paste is never repeated: {said}"
            );
        }
    }

    /// The key is kept in `network.key` in the world's folder, which `[federation] key_file`
    /// then names, the file's comments kept; only a file holding a key counts as one kept, and
    /// on Unix only its owner may read it.
    #[test]
    fn a_saved_network_key_is_kept_in_the_worlds_folder_and_named_by_its_configuration() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let input = "# notes\n[server]\nworld_name = 'Mine'\n[federation]\nslug = 'mine' # its slug\nkey_file = 'old.key' # was here\n";
        assert!(!plays(input, dir).network_key);
        let text = save_network_key(dir, input, &format!("{KEY}\n")).unwrap();
        assert!(
            text.contains("# notes") && text.contains("# its slug"),
            "{text}"
        );
        assert!(
            text.contains("key_file = \"network.key\" # was here"),
            "{text}"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join(NETWORK_KEY_FILE)).unwrap(),
            format!("{KEY}\n")
        );
        assert!(plays(&text, dir).network_key);
        assert!(!dir.join("network.key.new").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(NETWORK_KEY_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // A configuration with no [federation] table gains one naming the file.
        let bare = save_network_key(dir, "[server]\n", KEY).unwrap();
        assert!(
            bare.contains("[federation]\nkey_file = \"network.key\""),
            "{bare}"
        );
        // A malformed paste changes nothing.
        assert!(save_network_key(dir, input, "drth_short").is_err());
        assert_eq!(
            std::fs::read_to_string(dir.join(NETWORK_KEY_FILE)).unwrap(),
            format!("{KEY}\n")
        );
        // A key file holding something else is no key.
        std::fs::write(dir.join(NETWORK_KEY_FILE), b"not a key").unwrap();
        assert!(!plays(&text, dir).network_key);
    }

    /// A world links to the Dereth Network only once its key is kept.
    #[test]
    fn linking_to_the_network_waits_for_the_worlds_key() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let modern = dir.join("modern");
        dereth_launch::testing::write_dat_set(&modern, dereth_launch::Iterations::END_OF_RETAIL);
        let world = Settings {
            dats: modern,
            ..Settings::default()
        };
        let text = world.update_config("").unwrap();
        let linked = Settings {
            federation: Federation {
                enabled: true,
                slug: "my-world".into(),
            },
            ..world.clone()
        };
        let said = check_change(&text, dir, &linked).unwrap_err();
        assert!(said.contains("key"), "{said}");
        let text = save_network_key(dir, &text, KEY).unwrap();
        check_change(&text, dir, &linked).unwrap();
    }

    /// A new world's status endpoint takes the first port from 9100 up that no other world names
    /// and nothing holds; the page neither sees that port nor sets it, and saving keeps it.
    #[test]
    fn the_status_port_is_chosen_once_by_the_launcher_and_kept() {
        assert_eq!(free_status_port(&[], |_| true), Some(9100));
        assert_eq!(free_status_port(&[9100, 9101], |p| p != 9102), Some(9103));
        assert_eq!(free_status_port(&[], |_| false), None);
        let page = serde_json::to_value(settings()).unwrap();
        assert!(page.get("status_port").is_none(), "{page}");
        let mut from_page: Settings =
            serde_json::from_value(serde_json::json!({ "status_port": 1234 })).unwrap();
        assert_eq!(from_page.status_port, Settings::default().status_port);
        let temp = tempfile::tempdir().unwrap();
        let modern = temp.path().join("modern");
        dereth_launch::testing::write_dat_set(&modern, dereth_launch::Iterations::END_OF_RETAIL);
        let text = Settings {
            status_port: 9107,
            dats: modern.clone(),
            ..Settings::default()
        }
        .update_config("")
        .unwrap();
        assert!(
            text.contains("status_address = \"127.0.0.1:9107\""),
            "{text}"
        );
        from_page.dats = modern;
        let saved = save_over(&text, temp.path(), &from_page).unwrap();
        assert!(
            saved.contains("status_address = \"127.0.0.1:9107\""),
            "{saved}"
        );
    }

    /// A status address set by hand, on every address or on one of them, is read, kept by the
    /// next save from the page, and asked by the launcher: on this computer for every address,
    /// else at the address itself.
    #[test]
    fn a_status_address_set_by_hand_is_read_kept_and_asked_where_it_listens() {
        let temp = tempfile::tempdir().unwrap();
        let modern = temp.path().join("modern");
        dereth_launch::testing::write_dat_set(&modern, dereth_launch::Iterations::END_OF_RETAIL);
        let made = Settings {
            status_port: 9107,
            dats: modern.clone(),
            ..Settings::default()
        }
        .update_config("")
        .unwrap();
        let every = made.replace("127.0.0.1:9107", "0.0.0.0:39100");
        let read = Settings::from_config(&every).unwrap();
        assert_eq!(read.status_url(), "http://127.0.0.1:39100/status");
        let mut from_page: Settings = serde_json::from_value(serde_json::json!({})).unwrap();
        from_page.dats = modern;
        let saved = save_over(&every, temp.path(), &from_page).unwrap();
        assert!(
            saved.contains("status_address = \"0.0.0.0:39100\""),
            "{saved}"
        );
        let one = made.replace("127.0.0.1:9107", "10.21.23.5:9100");
        assert_eq!(
            Settings::from_config(&one).unwrap().status_url(),
            "http://10.21.23.5:9100/status"
        );
    }

    /// Settings turn sending the world's data to Dereth players off for any world but one that
    /// plays a published Lyceum world: that is how its players get it.
    #[test]
    fn a_published_lyceum_world_keeps_sending_its_data_to_dereth_players() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let modern = dir.join("modern");
        dereth_launch::testing::write_dat_set(&modern, dereth_launch::Iterations::END_OF_RETAIL);
        let plain = Settings {
            dats: modern.clone(),
            ..Settings::default()
        }
        .update_config("")
        .unwrap();
        let off = Settings {
            dats: modern,
            patching: Patching {
                enabled: false,
                ..Patching::default()
            },
            ..Settings::default()
        };
        let saved = save_over(&plain, dir, &off).unwrap();
        assert!(!Settings::from_config(&saved).unwrap().patching.enabled);

        let snapshot = dir.join("published/snapshot-0");
        std::fs::create_dir_all(snapshot.join("overlay")).unwrap();
        std::fs::write(snapshot.join("publication.json"), b"{}").unwrap();
        let published = format!(
            "{plain}\n[dat_overlay]\npath = 'published/snapshot-0/overlay'\npatching = true\n"
        );
        let saved = save_over(&published, dir, &off).unwrap();
        assert!(
            Settings::from_config(&saved).unwrap().patching.enabled,
            "{saved}"
        );
    }
}
