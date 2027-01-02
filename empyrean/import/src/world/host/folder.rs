//! The folder a month is hosted from.
//!
//! ```text
//! empyrean.toml                 the server's configuration: which month it serves, and the rest
//! README.txt                    how to start the server and how to join
//! months/<layer>/world.pack     the month's world
//! months/<layer>/overlay/       its data files, over the base pair; none for a month that is one
//! months/<layer>/month.json     what the month is, for moving the world on from it
//! shard.db, auth.db             the server's own: characters and accounts
//! backups/                      the characters as they were before each move
//! making.lock                   held by the command that is making a month here
//! ```
//!
//! A folder another program keeps a world in (the launcher's, `--serves`) has more in it, which is
//! left alone, no README, and until its first move the world and its data files wherever its
//! configuration names them.
//!
//! `empyrean.toml` alone says which month is served, and it is replaced in one step once
//! everything else is in place. Until then the folder still serves the month it did, and a making
//! that is stopped there leaves nothing the next one minds.

use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use dereth_dat::overlay::OverlayDir;
use dereth_primitives::era::EraFeatureBits;
use empyrean_common::config_paths::PathBase;
use empyrean_common::era::{EraFeatures, EraId};
use empyrean_common::master_configuration::MasterConfiguration;
use empyrean_common::network_settings::NetworkSettings;
use empyrean_common::toml_config;
use serde::{Deserialize, Serialize};
use toml_edit::{value, DocumentMut, Item, Table};

use super::files;
use super::months::{Month, Pair};
use crate::world::stage::{OVERLAY, PACK, UNFINISHED};

/// The server's configuration, by the name it looks for.
pub(super) const CONFIG: &str = "empyrean.toml";

/// The folder the months are in.
pub(super) const MONTHS: &str = "months";

/// The folder the characters' backups are in.
pub(super) const BACKUPS: &str = "backups";

/// What a month's folder says the month is.
pub(super) const RECORD: &str = "month.json";

/// Held by the command that makes a month in the folder, for as long as it does. The file stays
/// when that command is stopped, and nobody holds it then.
pub(super) const MAKING: &str = "making.lock";

/// Where the server says how a program on this computer reaches its console.
const CHANNEL: &str = "admin-channel.json";

/// How to start the server and join.
pub(super) const README: &str = "README.txt";

/// Where a new folder's server listens: this computer alone.
const LISTEN: ([u8; 4], u16) = ([127, 0, 0, 1], 9000);

/// What `--serves` says of a world that has served nothing yet.
pub(super) const NOTHING: &str = "none";

/// What the month in a folder is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Record {
    /// Its layer's id.
    pub(super) layer: String,
    pub(super) title: String,
    /// The world's key in its overlays, by which a returning player's client knows the files it
    /// has. A base pair's months all carry one key. Empty for a world with no overlay that this
    /// command didn't make.
    pub(super) world_key: String,
    /// The base pair, by its files' iterations.
    pub(super) portal: u32,
    pub(super) cell: u32,
    /// What its own data files were built by, when they aren't the base pair as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) recipe: Option<String>,
    /// Its systems and whether each is on, before the ones `empyrean.toml` turns on or off.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) systems: BTreeMap<String, bool>,
}

/// A folder already hosting a month.
#[derive(Debug, Clone)]
pub(super) struct Hosted {
    /// The text of its `empyrean.toml`.
    pub(super) text: String,
    /// What it serves; `None` for a world another program made that has served nothing yet.
    pub(super) record: Option<Record>,
    /// The month's folder.
    pub(super) month: PathBuf,
    /// The overlay it serves; `None` for a month whose files are the base pair as it is.
    pub(super) overlay: Option<PathBuf>,
    /// Its characters' database, once a server has made it.
    pub(super) shard: Option<PathBuf>,
}

impl Hosted {
    /// The base pair its data files are, or lie over.
    pub(super) fn pair(&self) -> Option<Pair> {
        self.record.as_ref().map(|r| Pair {
            portal: r.portal,
            cell: r.cell,
            local: None,
        })
    }
}

/// `text` as the server reads its configuration.
pub(super) fn parse(text: &str) -> Result<MasterConfiguration, String> {
    toml_config::from_toml_str(text)
        .map(|p| p.config)
        .map_err(|e| format!("{CONFIG}: {e}"))
}

/// What the folder `out` hosts: `None` for a new or an empty one. `serves` is what another program
/// says of a world it keeps there: the layer it serves, or [`NOTHING`]. It goes for a month this
/// command didn't make; one it did says so itself.
///
/// # Errors
/// A folder holding anything else, or one that has served nothing and has characters.
pub(super) fn read(out: &Path, serves: Option<&str>) -> Result<Option<Hosted>, String> {
    let there: Vec<_> = match std::fs::read_dir(out) {
        Ok(d) => d.flatten().map(|e| e.file_name()).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("{}: {e}", out.display())),
    };
    // What the first making here had written when it was stopped: it never came to serve a month.
    let unfinished = there.iter().any(|n| n == MAKING)
        && there
            .iter()
            .all(|n| n == MAKING || n == MONTHS || n == next(CONFIG).as_str());
    if there.is_empty() || unfinished {
        return Ok(None);
    }
    let not_ours = || {
        format!(
            "{} holds something else than a month this command hosted. Name a new folder with --out.",
            out.display()
        )
    };
    let config = out.join(CONFIG);
    let text = std::fs::read_to_string(&config).map_err(|_| not_ours())?;
    let parsed = parse(&text).map_err(|e| format!("{}: {e}", out.display()))?;
    let base = PathBase::new(Some(&config), out, None, None);
    let month = base
        .resolve(&parsed.server.world_pack_path)
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(not_ours)?;
    let shard = Some(base.resolve(&parsed.database.shard_db_path)).filter(|s| s.is_file());
    let own = std::fs::read_to_string(month.join(RECORD)).ok();
    let (record, overlay) = match (own, serves) {
        (Some(own), _) => {
            let record = serde_json::from_str(&own)
                .map_err(|e| format!("{}: {e}", month.join(RECORD).display()))?;
            let overlay = month.join(OVERLAY);
            (Some(record), overlay.is_dir().then_some(overlay))
        }
        (None, None) => return Err(not_ours()),
        (None, Some(NOTHING)) if shard.is_some() => {
            return Err(format!(
                "{} has characters. Say which month it serves with --serves.",
                out.display()
            ))
        }
        (None, Some(NOTHING)) => (None, None),
        (None, Some(layer)) => {
            // The overlay says whose it is; one that doesn't is none a month can follow on from.
            let served = Some(parsed.dat_overlay.path.as_str())
                .filter(|p| !p.trim().is_empty())
                .and_then(|p| OverlayDir::new(&base.resolve(p)).ok())
                .and_then(|o| Some((o.world_key()?, o.path().to_path_buf())));
            let (world_key, overlay) = served.unzip();
            let dats = base.resolve(&parsed.server.dat_files_directory);
            let pair = files::pair_in(&dats, parsed.era.profile.container_era());
            let record = Record {
                layer: layer.to_owned(),
                title: String::new(),
                world_key: world_key.unwrap_or_default(),
                portal: pair.map_or(0, |p| p.portal),
                cell: pair.map_or(0, |p| p.cell),
                recipe: None,
                systems: BTreeMap::new(),
            };
            (Some(record), overlay)
        }
    };
    Ok(Some(Hosted {
        text,
        record,
        month,
        overlay,
        shard,
    }))
}

/// The folder while a month is made in it: no other command makes one there meanwhile.
#[derive(Debug)]
pub(super) struct Held {
    out: PathBuf,
    lock: Option<File>,
}

/// Hold the folder `out`, made if need be, to make a month in it. What a making that was stopped
/// left half done goes.
///
/// # Errors
/// Another command is making one there.
pub(super) fn hold(out: &Path) -> Result<Held, String> {
    let path = out.join(MAKING);
    let why = |e: std::io::Error| format!("{}: {e}", path.display());
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut options = File::options();
    options.write(true).create(true).truncate(false);
    let lock = options.open(&path).map_err(why)?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            return Err(format!(
                "Another command is making a month in {}. Run this again when it has ended.",
                out.display()
            ))
        }
        Err(TryLockError::Error(e)) => return Err(why(e)),
    }
    let months = std::fs::read_dir(out.join(MONTHS)).into_iter().flatten();
    for left in months.flatten() {
        if left.file_name().to_string_lossy().starts_with(UNFINISHED) {
            let _ = std::fs::remove_dir_all(left.path());
        }
    }
    Ok(Held {
        out: out.to_path_buf(),
        lock: Some(lock),
    })
}

impl Drop for Held {
    fn drop(&mut self) {
        drop(self.lock.take());
        // A folder that came to serve nothing is as it was: gone, when there is nothing in it.
        if !self.out.join(CONFIG).exists() {
            let _ = std::fs::remove_file(self.out.join(MAKING));
            let _ = std::fs::remove_dir(&self.out);
        }
    }
}

/// Whether a server is running from the folder `out`: one answers as a server does where it keeps
/// its console for programs on this computer. A server that was stopped without a word leaves an
/// address nobody answers at, or another program does; it is forgotten.
pub(super) fn running(out: &Path) -> bool {
    #[derive(Deserialize)]
    struct Channel {
        address: SocketAddr,
        secret: String,
    }
    /// A refusal can take some two seconds to come, and a busy server as long to answer.
    const WAIT: Duration = Duration::from_secs(5);
    let file = out.join(CHANNEL);
    let channel = std::fs::read_to_string(&file).ok();
    let Some(channel) = channel.and_then(|t| serde_json::from_str::<Channel>(&t).ok()) else {
        return false;
    };
    let hello = |channel: &Channel| -> std::io::Result<bool> {
        let mut to = TcpStream::connect_timeout(&channel.address, WAIT)?;
        to.set_read_timeout(Some(WAIT))?;
        writeln!(to, "{}", channel.secret)?;
        let mut said = Vec::new();
        BufReader::new(to.take(4096)).read_until(b'\n', &mut said)?;
        let said = serde_json::from_slice::<serde_json::Value>(&said).unwrap_or_default();
        Ok(said["hello"] == "empyrean")
    };
    let answers = hello(&channel);
    let is_gone = match &answers {
        Ok(it_is) => !it_is,
        Err(e) => e.kind() == std::io::ErrorKind::ConnectionRefused,
    };
    if is_gone {
        let _ = std::fs::remove_file(&file);
    }
    // One that took the call and said nothing in time may be a server that is busy.
    answers.unwrap_or_else(|e| {
        use std::io::ErrorKind::{TimedOut, WouldBlock};
        matches!(e.kind(), TimedOut | WouldBlock)
    })
}

/// What the official world's months are called after.
pub(super) const DERETH: &str = "Dereth";

/// The name a hosted world is given when the person gives none, at the month `title` of the world
/// called `of`.
pub(super) fn default_name(of: &str, title: &str) -> String {
    format!("{of}: {title}")
}

/// The address the server listens on, as its configuration says.
///
/// # Errors
/// A port that is none, or a host with no address.
pub(super) fn address(network: &NetworkSettings) -> Result<SocketAddr, String> {
    let host = network.host.as_str();
    let port = u16::try_from(network.port)
        .ok()
        .filter(|p| two_ports(*p))
        .ok_or_else(|| format!("{} is no port for a server", network.port))?;
    (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .ok_or_else(|| format!("{host} has no address on this computer"))
}

/// Whether a server can listen on `port`: it takes the one after it, too.
fn two_ports(port: u16) -> bool {
    (1..u16::MAX).contains(&port)
}

/// Where the server listens, from `--listen`: an address, with a port or on the usual one.
///
/// # Errors
/// Anything else.
pub(crate) fn listen(text: &str) -> Result<SocketAddr, String> {
    let (_, port) = LISTEN;
    text.parse()
        .or_else(|_| text.parse().map(|ip: IpAddr| SocketAddr::new(ip, port)))
        .ok()
        .filter(|a: &SocketAddr| two_ports(a.port()))
        .ok_or_else(|| {
            format!("--listen wants an address such as 0.0.0.0 or 0.0.0.0:{port}, not {text:?}")
        })
}

/// Where a server on `port` has its status page, for this computer alone: beside the game's own two
/// ports, so that two worlds on one computer differ in both.
pub(crate) fn status_address(port: u16) -> String {
    format!("127.0.0.1:{}", port.checked_add(100).unwrap_or(port - 100))
}

/// What a month sets in the server's configuration.
#[derive(Debug, Clone)]
pub(super) struct Setting<'a> {
    pub(super) month: &'a Month,
    pub(super) era: EraId,
    /// The month's folder, by its name under [`MONTHS`].
    pub(super) folder: &'a str,
    /// The folder of its data files that lie over the base pair, when there are any.
    pub(super) overlay: Option<&'a str>,
    /// Whether the retail client is sent those too, into its own files.
    pub(super) retail: bool,
    /// The folder holding the base pair.
    pub(super) pair: &'a Path,
    /// The world's name, when the person gave one.
    pub(super) name: Option<&'a str>,
    /// Where to listen, when the person said.
    pub(super) listen: Option<SocketAddr>,
}

/// A new folder's `empyrean.toml`, before its month is set.
const TEMPLATE: &str = r#"# Written by `empyrean-import world host`. Hosting another month from this folder changes the keys
# marked "the month's" and keeps the rest of the file as you leave it. The keys not here keep their
# defaults: empyrean.toml.example lists every one.

[server]
world_name = ""
# The month's: the base data files, and the world.
dat_files_directory = ""
world_pack_path = ""
# The status page, for this computer alone. It has no password: keep it on 127.0.0.1.
status_address = ""
# Players' clients are sent every portal of this month, the hidden ones too, so that their plugins
# can plan routes. With false, plugins only know the portals of the whole era.
publish_portals = true

[server.network]
# 127.0.0.1 lets only this computer in; 0.0.0.0 lets others in.
host = ""
port = 0

[database]
shard_db_path = "shard.db"
auth_db_path = "auth.db"

[dat_overlay]
# The month's: its own data files, over the base ones. Clients are sent them as they join.
path = ""

[ddd]
# The month's: whether the retail client is sent them too, which it writes into its own files.
enable_dat_patching = false

[era]
# The month's: the rules it is played by.
profile = ""
"#;

/// What `was` hosted, its `empyrean.toml` (`None`: a new folder's), serving `to` in place of the
/// month it served.
///
/// # Errors
/// A file that isn't TOML.
pub(super) fn configure(was: Option<&Hosted>, to: &Setting<'_>) -> Result<String, String> {
    let text = was.map_or(TEMPLATE, |h| h.text.as_str());
    let from = was.and_then(|h| h.record.as_ref());
    let mut doc: DocumentMut = text.parse().map_err(|e| format!("{CONFIG}: {e}"))?;
    let set = |doc: &mut DocumentMut, path: &[&str], v: Item| {
        let (key, tables) = path.split_last().expect("a key");
        let mut at: &mut Item = doc.as_item_mut();
        for t in tables {
            at = &mut at[*t];
            if at.is_none() {
                *at = Item::Table(Table::new());
            }
        }
        // The key's place and the comment above it stay.
        match at.get_mut(key).and_then(Item::as_value_mut) {
            Some(old) => {
                let decor = old.decor().clone();
                if let Item::Value(mut new) = v {
                    *new.decor_mut() = decor;
                    *old = new;
                }
            }
            None => at[*key] = v,
        }
    };
    let name = doc["server"]["world_name"].as_str().unwrap_or_default();
    let unnamed =
        name.is_empty() || from.is_some_and(|f| name == default_name(&to.month.of, &f.title));
    let name = to
        .name
        .map(str::to_owned)
        .or_else(|| unnamed.then(|| default_name(&to.month.of, &to.month.title)));
    if let Some(name) = name {
        set(&mut doc, &["server", "world_name"], value(name));
    }
    let listen = to
        .listen
        .or_else(|| was.is_none().then(|| SocketAddr::from(LISTEN)));
    if let Some(at) = listen {
        let port = at.port();
        set(
            &mut doc,
            &["server", "network", "host"],
            value(at.ip().to_string()),
        );
        set(
            &mut doc,
            &["server", "network", "port"],
            value(i64::from(port)),
        );
        let status = value(status_address(port));
        set(&mut doc, &["server", "status_address"], status);
    }
    let folder = format!("{MONTHS}/{}", to.folder);
    let pair = to.pair.display().to_string();
    set(&mut doc, &["server", "dat_files_directory"], value(pair));
    let pack = value(format!("{folder}/{PACK}"));
    set(&mut doc, &["server", "world_pack_path"], pack);
    let overlay = to.overlay.unwrap_or_default().to_owned();
    set(&mut doc, &["dat_overlay", "path"], value(overlay));
    let patching = ["ddd", "enable_dat_patching"];
    if to.retail || doc.get(patching[0]).is_some() {
        set(&mut doc, &patching, value(to.retail));
    }
    set(&mut doc, &["era", "profile"], value(to.era.name()));
    let text = doc.to_string();
    parse(&text)?;
    Ok(text)
}

/// What the file `name` is called until it is whole.
fn next(name: &str) -> String {
    format!("{name}.new")
}

/// Write `text` as the file `name` of the folder `out`, in place of the one there in one step.
pub(super) fn replace(out: &Path, name: &str, text: &str) -> Result<(), String> {
    let path = out.join(name);
    let next = out.join(next(name));
    // On the disk before it takes the other's place, or the file would be empty when the power goes.
    File::create(&next)
        .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&next, &path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&next);
            format!("{}: {e}", path.display())
        })
}

/// A path or a word of a command line, quoted when it has a space.
fn quoted(text: impl std::fmt::Display) -> String {
    let text = text.to_string();
    if text.contains(' ') {
        format!("\"{text}\"")
    } else {
        text
    }
}

/// The command that starts the folder's server.
pub(super) fn server_command(out: &Path) -> String {
    format!(
        "empyrean-server --config {}",
        quoted(out.join(CONFIG).display())
    )
}

/// What a client needs to be told, joining by its command line: its data files, and the world's
/// era and systems.
#[derive(Debug, Clone)]
pub(super) struct Joining {
    /// Where the server listens.
    pub(super) at: SocketAddr,
    pub(super) era: EraId,
    pub(super) features: EraFeatures,
    /// The folder of the end-of-retail files, which the Dereth client needs for every month, when
    /// it is on this computer.
    pub(super) modern: Option<PathBuf>,
    /// The folder of the files from before Throne of Destiny: those a month before it is drawn
    /// from, or for a later one those the client's classic interface is, when they are on this
    /// computer.
    pub(super) classic: Option<PathBuf>,
    /// Whether the month has textures, models, looks or land of the world's own.
    pub(super) own: bool,
    /// Whether the retail client is sent them too.
    pub(super) retail: bool,
}

impl Joining {
    /// The address a player on this computer joins at.
    pub(super) fn address(&self) -> SocketAddr {
        let mut at = self.at;
        if at.ip().is_unspecified() {
            at.set_ip(std::net::Ipv4Addr::LOCALHOST.into());
        }
        at
    }

    /// The switches both clients take: the data files, the era and its systems.
    pub(super) fn switches(&self) -> String {
        let mut out = String::new();
        if self.modern.is_none() {
            out.push_str("--dat-dir \"<the folder of your end-of-retail data files>\" ");
        }
        let all: Vec<String> = self.arguments().iter().map(quoted).collect();
        out + &all.join(" ")
    }

    /// The same, one by one, for a program: without the end-of-retail files when they aren't on
    /// this computer.
    fn arguments(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut say = |switch: &str, value: String| out.extend([switch.to_owned(), value]);
        if let Some(modern) = &self.modern {
            say("--dat-dir", modern.display().to_string());
        }
        if let Some(classic) = &self.classic {
            say("--classic-dat-dir", classic.display().to_string());
        }
        say("--era", self.era.name().to_owned());
        let bits = EraFeatureBits::of(self.features);
        say("--era-features", bits.to_string());
        out
    }

    /// What a program needs to start the server of the folder `out` and have a client join it.
    pub(super) fn json(&self, out: &Path) -> serde_json::Value {
        let at = self.address();
        serde_json::json!({
            "config": out.join(CONFIG),
            "host": at.ip(),
            "port": at.port(),
            // Every client draws its interface from the end-of-retail files.
            "end_of_retail": self.modern.is_some(),
            "client": self.arguments(),
        })
    }
}

/// The folder's `README.txt`; `pair` is the folder of the month's base pair.
pub(super) fn readme(out: &Path, month: &Month, pair: &Path, name: &str, join: &Joining) -> String {
    let at = join.address();
    let (host, port, udp) = (at.ip(), at.port(), at.port() + 1);
    let open = if join.at.ip().is_loopback() {
        format!(
            "Only this computer can join. To let others in, run the command that made this folder again\n\
             with --listen 0.0.0.0:{port}.\n"
        )
    } else {
        format!(
            "Others join at this computer's address. Open UDP {port} and {udp} and TCP {port} to them in the\n\
             firewall, and on your router for players elsewhere. TCP {port} is where they are sent the\n\
             month's data files.\n"
        )
    };
    let switches = join.switches();
    let own = if join.retail {
        format!(
            "With the retail client:\n\
             \n\
             acclient.exe -rodat off -h {host} -p {port} -a <account> -v <password>\n\
             \n\
             The world has textures, models, looks or land of its own. The server sends them to every client,\n\
             and land to the retail client as you come to it. The retail client writes them into its own data\n\
             files, so start it from a copy of its folder. The Dereth launcher makes that copy for you.\n\
             \n"
        )
    } else if join.own {
        "The world has textures, models, looks or land of its own. The server sends them to the Dereth client\n\
         as you join. It sends none to the retail client, which can show things wrongly here.\n\
         \n"
            .to_owned()
    } else {
        String::new()
    };
    format!(
        "{name}\n\
         {id}, {date}\n\
         \n\
         START THE SERVER\n\
         \n\
         {server}\n\
         \n\
         Type exit in its window to stop it. The first account made becomes the world's administrator.\n\
         {open}\
         \n\
         JOIN\n\
         \n\
         With the Dereth launcher: in Worlds, choose Add world, and give the host {host} and the port\n\
         {port}. It asks the server for the month's era and systems, and says which data files the month\n\
         needs. Its Library downloads them, or takes them from a folder with Add Folder: this month's are in\n\
         {pair}\n\
         \n\
         With the Dereth client alone:\n\
         \n\
         dereth-client -a <account> -v <password> -h {host} -p {port} {switches}\n\
         \n\
         With no window (<script> is a file of commands, such as: enter <character name>):\n\
         \n\
         dereth-headless --world --connect {host}:{port} --account <account> --password-file <file> --script <script> {switches}\n\
         \n\
         A new account is made the first time you log in with it.\n\
         \n\
         {own}\
         MOVE ON TO A LATER MONTH\n\
         \n\
         Stop the server, then run this in {whose}:\n\
         \n\
         empyrean-import world host <month> --out {folder}\n\
         \n\
         The world keeps its characters. They are copied to {backups} first, and that copy\n\
         is the only way back to an earlier month.\n",
        id = month.id,
        date = month.date,
        pair = pair.display(),
        server = server_command(out),
        folder = quoted(out.display()),
        backups = BACKUPS,
        whose = match month.of.as_str() {
            DERETH => "your copy of the empyrean-world repository",
            _ => "your world's folder",
        },
    )
}
