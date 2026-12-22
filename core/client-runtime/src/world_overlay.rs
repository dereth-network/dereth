//! The world's overlay folder: where a world's own records are kept, which worlds' overlays the
//! player refuses, and laying the overlay over the locked files.
//!
//! **A deliberate divergence from retail** (client divergence CD-031): retail patches its own
//! data files; this client keeps everything a world changes in an overlay folder of that world's
//! ([`dereth_dat::overlay`]) and never writes the files a player installed.
//!
//! - **Where.** `--overlay-dat-dir <dir>` names the folder for the run: it holds one world's
//!   overlay, and a world announcing another name is refused. Without it, a client that connects
//!   keeps a folder per server in the per-user cache, `overlays/<host>-<port>`, and in it one
//!   folder for each world the server has served, named by the world
//!   ([`world_folder_name`](crate::world_overlay::world_folder_name)), with `world.txt` naming
//!   the one it served last ([`LAST_WORLD_FILE`](crate::world_overlay::LAST_WORLD_FILE)). The
//!   run starts on that world's folder; when the server names another world during the data
//!   patch, that world's folder is used from then on, made when it is new. A server folder of an
//!   earlier client, which held one world's overlay itself, is moved into that world's folder the
//!   first time. A client that reaches its world through a relay on this computer is told the
//!   world's own server (`--overlay-address`), and its folder is that server's, not the relay's:
//!   the relay's port changes from run to run, and the world's overlay is kept across them.
//! - **Which world.** The containers name the world they belong to, and a folder whose
//!   containers name another world than the one it is for is refused.
//! - **The blocklist.** `overlay-blocklist.txt` beside the preferences file, one world name a
//!   line: those worlds' overlays are never opened or written, wherever their folder is.
//! - **Another base.** A world's overlay holds only what the world sent over the files it was
//!   made against. When the files in use now are others (another set chosen for the world, the
//!   same set downloaded again), the folder's overlay is thrown away before anything reads it
//!   ([`discard_other_bases`](crate::world_overlay::discard_other_bases)): the client answers
//!   with its files as installed, and the world patches it afresh.
//! - **A refusal ends the session.** A world whose overlay the client cannot take is not played
//!   with the installed files instead. A refusal the client can tell at the start (the folder's
//!   world is blocked, holds another world's data, or cannot be read) is made before it
//!   connects; one only the server can tell (the world is blocked, its overlay was made for other
//!   files, a record is not the one it names) is made during the data patch, before character
//!   select. Either way the player is told why
//!   ([`Refusal::message`](crate::world_overlay::Refusal::message)) and the session ends there.
//! - **Where it is kept.** On disk, unless the host keeps its folders elsewhere
//!   ([`install_folders`](crate::world_overlay::install_folders)): a browser keeps them in its
//!   own storage, and the overlay is the same.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_dat::overlay::{OverlayDir, OverlayError};
use dereth_dat::{DatFile, DatFolder, ModernDat, RetailDatStore};

use crate::config::Config;
use crate::platform::files as host_files;

/// The blocklist's file name, beside the preferences file.
pub const BLOCKLIST_FILE: &str = dereth_client_contract::persist::overlay_blocklist::FILE;

/// In a server's folder, the file naming the world the server served last: the world's name, on
/// one line.
pub const LAST_WORLD_FILE: &str = "world.txt";

/// Why the client did not take a world's overlay, as the player is told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The world is on the player's overlay blocklist.
    Blocked { world: String },
    /// The folder holds the overlay of another world, `held`.
    OtherWorld { folder: PathBuf, held: String },
    /// The world's overlay, as its server names it, was made against other data files than the
    /// player's.
    OtherFiles,
    /// The run keeps no folder for the world's overlay.
    NoFolder,
    /// A record the server sent is not the one the world's overlay names.
    BadRecord,
    /// The folder's files could not be read as an overlay.
    Unreadable,
    /// The server named another world than the one this client answered for, and patched it as
    /// that one: what it sent is not this world's whole overlay.
    WorldChanged,
}

impl Refusal {
    /// The refusal an error laying or writing the overlay stands for.
    #[must_use]
    pub fn from_error(e: &OverlayError) -> Self {
        match e {
            OverlayError::BaseMismatch { .. } => Self::OtherFiles,
            OverlayError::OtherWorld { path, found, .. } => Self::OtherWorld {
                folder: path
                    .parent()
                    .map_or_else(|| path.clone(), Path::to_path_buf),
                held: found.clone(),
            },
            _ => Self::Unreadable,
        }
    }

    /// What the player is told: that the world's data was refused, and why.
    #[must_use]
    pub fn message(&self) -> String {
        let why = match self {
            Self::Blocked { world } => format!("\"{world}\" is on your overlay blocklist"),
            Self::OtherWorld { held, .. } => {
                format!("its folder holds another world's data (\"{held}\")")
            }
            Self::OtherFiles => "it was made for other game files than yours".to_owned(),
            Self::NoFolder => "there is no folder to keep it in".to_owned(),
            Self::BadRecord => "the server sent data that does not match it".to_owned(),
            Self::Unreadable => "its folder could not be read".to_owned(),
            Self::WorldChanged => {
                return "This server now hosts another world. Connect again to update its data."
                    .to_owned()
            }
        };
        format!("This world's data was refused: {why}.")
    }
}

/// Where a host keeps the overlay folder named by a path: its storage for that folder, or `None`
/// when it keeps none there.
pub type FolderOpener = fn(&Path) -> Option<Arc<dyn DatFolder>>;

thread_local! {
    static FOLDERS: Cell<Option<FolderOpener>> = const { Cell::new(None) };
}

/// Keep this thread's overlay folders where `open` says, rather than on disk. A host with no disk
/// the client can write by path (a browser) installs one before the client starts.
pub fn install_folders(open: FolderOpener) {
    FOLDERS.with(|f| f.set(Some(open)));
}

/// The overlay folder at `dir`: on disk, or in the host's storage when it keeps its folders there.
///
/// # Errors
/// [`OverlayError::BaseFolder`] for a folder holding base files, and an I/O error when the host
/// keeps no folder at `dir`.
pub fn open_folder(dir: &Path) -> Result<OverlayDir, OverlayError> {
    match FOLDERS.with(Cell::get) {
        None => OverlayDir::new(dir),
        Some(open) => match open(dir) {
            Some(folder) => OverlayDir::in_folder(folder),
            None => Err(OverlayError::Dat(dereth_dat::DatError::Io(
                std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("{} is not kept here", dir.display()),
                ),
            ))),
        },
    }
}

/// The folder this run lays the world's overlay from at the start: `--overlay-dat-dir`, else, when
/// the client connects, the folder in its server's folder ([`address_folder`]) of the world the
/// server served last (the server's own name for a server that has named none); `None` for a run
/// with neither.
#[must_use]
pub fn overlay_dir(cfg: &Config) -> Option<PathBuf> {
    if let Some(d) = &cfg.overlay_dat_dir {
        return Some(d.clone());
    }
    let root = address_folder(cfg)?;
    adopt_single_world(&root);
    let world = last_world(&root).unwrap_or_else(|| address_key(cfg));
    Some(root.join(world_folder_name(&world)))
}

/// The server's folder in the per-user cache, `overlays/<host>-<port>`, which holds a folder for
/// each world the server has served: `None` for a run that names its folder
/// (`--overlay-dat-dir`), and for one that does not connect.
#[must_use]
pub fn address_folder(cfg: &Config) -> Option<PathBuf> {
    if cfg.overlay_dat_dir.is_some() || !cfg.connect {
        return None;
    }
    Some(
        host_files::cache_dir()?
            .join("overlays")
            .join(server_folder_name(cfg)),
    )
}

/// The name of the run's server folder: that of the server its world's overlay is kept under
/// ([`server_address`]).
#[must_use]
pub fn server_folder_name(cfg: &Config) -> String {
    let (host, port) = server_address(cfg);
    folder_name(host, port)
}

/// The server the run keeps its world's overlay under: the world's own, when the client reaches
/// it through a relay (`--overlay-address`), else the address it connects to.
#[must_use]
pub fn server_address(cfg: &Config) -> (&str, u32) {
    cfg.overlay_address
        .as_ref()
        .map_or((cfg.host.as_str(), cfg.port), |(host, port)| {
            (host.as_str(), *port)
        })
}

/// The per-server folder's name: the host and port, with anything a file name cannot hold made
/// an underscore.
#[must_use]
pub fn folder_name(host: &str, port: u32) -> String {
    let host: String = host
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{host}-{port}")
}

/// The name of a world's folder in its server's folder: the world's name when a file name can hold
/// it as it is, else the name with anything a file name cannot hold made an underscore and the
/// first eight hex digits of the name's SHA-256 after it, so two names never share a folder.
#[must_use]
pub fn world_folder_name(world_key: &str) -> String {
    let kept: String = world_key
        .chars()
        .take(48)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    // The names Windows keeps for its devices are never a folder's.
    let device = {
        let upper = kept.to_ascii_uppercase();
        ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str())
            || ((upper.starts_with("COM") || upper.starts_with("LPT"))
                && upper.len() == 4
                && upper.as_bytes()[3].is_ascii_digit())
    };
    if kept == world_key && !kept.is_empty() && !device {
        return kept;
    }
    let hash = dereth_dat::overlay::world_hash(world_key);
    format!("{kept}-{}", dereth_dat::overlay::hex(&hash[..4]))
}

/// The world's folder in the server's folder `root`.
#[must_use]
pub fn world_folder(root: &Path, world_key: &str) -> PathBuf {
    root.join(world_folder_name(world_key))
}

/// The world the server whose folder is `root` served last, as [`LAST_WORLD_FILE`] names it.
#[must_use]
pub fn last_world(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join(LAST_WORLD_FILE)).ok()?;
    let name = text.lines().next()?.trim_end_matches('\r');
    (!name.is_empty()).then(|| name.to_owned())
}

/// Note `world_key` as the world the server whose folder is `root` served last.
///
/// # Errors
/// The folder cannot be made or the file written.
pub fn remember_world(root: &Path, world_key: &str) -> std::io::Result<()> {
    if last_world(root).as_deref() == Some(world_key) {
        return Ok(());
    }
    std::fs::create_dir_all(root)?;
    std::fs::write(root.join(LAST_WORLD_FILE), format!("{world_key}\n"))
}

/// Move the overlay a server's folder `root` holds itself (as an earlier client kept one world's
/// overlay a server) into the folder of the world it names, and note that world as the one the
/// server served last when nothing is noted yet. A container the world's folder already holds is
/// left where it is. Answers the world moved, if any.
pub fn adopt_single_world(root: &Path) -> Option<String> {
    let dir = OverlayDir::new(root).ok()?;
    if dir.containers().is_empty() {
        return None;
    }
    let world = dir.world_key()?;
    let to = world_folder(root, &world);
    if let Err(e) = std::fs::create_dir_all(&to) {
        tracing::warn!("{} could not be made: {e}", to.display());
        return None;
    }
    for from in dir.containers() {
        let Some(name) = from.file_name() else {
            continue;
        };
        let dest = to.join(name);
        if dest.exists() {
            tracing::warn!(
                "{} is left where it is: {} already holds one",
                from.display(),
                to.display()
            );
            continue;
        }
        match std::fs::rename(&from, &dest) {
            Ok(()) => tracing::info!(
                "the world's overlay {} is now {}",
                from.display(),
                dest.display()
            ),
            Err(e) => tracing::warn!("{} could not be moved: {e}", from.display()),
        }
    }
    if last_world(root).is_none() {
        if let Err(e) = remember_world(root, &world) {
            tracing::warn!("{} could not be noted: {e}", root.display());
        }
    }
    Some(world)
}

/// The name the client knows the world by before the world names itself: its server's address
/// ([`server_address`]).
#[must_use]
pub fn address_key(cfg: &Config) -> String {
    let (host, port) = server_address(cfg);
    format!("{host}:{port}")
}

/// Where the blocklist is.
#[must_use]
pub fn blocklist_file(cfg: &Config) -> PathBuf {
    blocklist_beside(&cfg.preferences_file)
}

/// The blocklist beside the preferences file `preferences`.
#[must_use]
pub fn blocklist_beside(preferences: &Path) -> PathBuf {
    preferences
        .parent()
        .map_or_else(|| PathBuf::from(BLOCKLIST_FILE), |p| p.join(BLOCKLIST_FILE))
}

/// The worlds whose overlays the player refuses: the blocklist's lines, trimmed, blank lines and
/// `#` comments left out. An absent file blocks nothing.
#[must_use]
pub fn blocklist(cfg: &Config) -> BTreeSet<String> {
    parse_blocklist(&host_files::read_to_string(&blocklist_file(cfg)).unwrap_or_default())
}

/// The blocklist's text, read.
#[must_use]
pub fn parse_blocklist(text: &str) -> BTreeSet<String> {
    dereth_client_contract::persist::overlay_blocklist::parse(text)
}

/// The overlay folder, checked to be one: `None`, with the reason logged, when the path names a
/// folder holding base data files.
#[must_use]
pub fn folder(cfg: &Config) -> Option<OverlayDir> {
    let dir = overlay_dir(cfg)?;
    match open_folder(&dir) {
        Ok(d) => Some(d),
        Err(e) => {
            tracing::warn!("no world overlay is kept: {e}");
            None
        }
    }
}

/// `store` with the world's overlay over it when the folder holds one the player does not
/// refuse. A refused overlay is logged and left out.
#[must_use]
pub fn lay_over(store: RetailDatStore, cfg: &Config) -> RetailDatStore {
    lay_over_noting(store, cfg).0
}

/// [`lay_over`], with the reason when the folder's overlay is refused.
#[must_use]
pub fn lay_over_noting(store: RetailDatStore, cfg: &Config) -> (RetailDatStore, Option<Refusal>) {
    lay_folder(store, folder(cfg).as_ref(), &blocklist(cfg))
}

/// `store` with the overlay in `dir` over it, when there is one and the world it belongs to is
/// not in `blocked`; with the reason when it is refused. `store` carries no overlay of its own.
#[must_use]
pub fn lay_folder(
    store: RetailDatStore,
    dir: Option<&OverlayDir>,
    blocked: &BTreeSet<String>,
) -> (RetailDatStore, Option<Refusal>) {
    let Some(dir) = dir else {
        return (store, None);
    };
    if dir.containers().is_empty() {
        return (store, None);
    }
    // Each container opened once for all that is asked of it here.
    let dir = &dir.opened_once();
    let key = dir.world_key();
    let Some(k) = key else {
        tracing::warn!(
            "the overlay in {} names no world it belongs to; it is not read",
            dir.path().display()
        );
        return (store, Some(Refusal::Unreadable));
    };
    if blocked.contains(&k) {
        tracing::warn!(
            "the overlay in {} belongs to the world {k:?}, which is on the overlay blocklist; \
             it is not read",
            dir.path().display()
        );
        return (store, Some(Refusal::Blocked { world: k }));
    }
    if discard_other_bases(dir, |t| store_base(&store, t)) {
        return (store, None);
    }
    match store.clone().with_overlay(dir, Some(&k)) {
        Ok(with) => {
            tracing::info!(
                "the world's overlay for {k:?} is read from {}",
                dir.path().display()
            );
            (with, None)
        }
        Err(e) => {
            tracing::warn!("the world's overlay is refused and not read: {e}");
            (store, Some(Refusal::from_error(&e)))
        }
    }
}

/// The file of `store` that `target`'s container lies over: `None` for the language file of a set
/// whose portal file holds the strings, which no container lies over.
fn store_base(store: &RetailDatStore, target: ModernDat) -> Option<&DatFile> {
    let file = store.target_file(target)?;
    (target != ModernDat::Local || file.path() != store.portal().path()).then_some(file)
}

/// Throw away the overlay in `dir` when any of its containers was made against other files than
/// the ones `base` names for it: the world's overlay holds only what the world sent over the files
/// it was made against, and the world patches the files in use now afresh. Every container goes,
/// so what is left is never one world's data over two sets of files. Answers whether it did.
pub fn discard_other_bases<'a>(
    dir: &OverlayDir,
    base: impl Fn(ModernDat) -> Option<&'a DatFile>,
) -> bool {
    let other = ModernDat::ALL
        .into_iter()
        .find(|t| base(*t).is_some_and(|file| dir.made_against(*t, file) == Some(false)));
    let Some(other) = other else {
        return false;
    };
    tracing::warn!(
        "the world's overlay in {} was made against another {} than the one in use now; it is \
         thrown away, and the world patches these files afresh",
        dir.path().display(),
        other.file_name()
    );
    for t in ModernDat::ALL {
        if dir.holds(t) {
            if let Err(e) = dir.remove(t) {
                tracing::warn!("{} could not be removed: {e}", dir.container(t).display());
            }
        }
    }
    true
}

/// The world whose overlay `store`'s files read through, which the data patch's answer names.
#[must_use]
pub fn laid_world(store: &RetailDatStore) -> Option<String> {
    store.overlay_world()
}

/// Answer for the files alone, without the overlay over them, wherever that overlay may lack records
/// its world sent, so the world sends everything over the files again.
///
/// A relay (`--overlay-address`) plays worlds that send only what is newer than the answer says, and
/// a client once took such a list for the whole overlay and dropped the rest, then answered with the
/// newest iteration, so what it dropped never came back. A copy that does not say it is whole
/// ([`dereth_dat::overlay::ContainerManifest::whole`]) may be one of those. It says so once
/// everything is in, so this happens once. Any other server names all its overlay holds each time.
pub(crate) fn restart_short_copies(
    cfg: &Config,
    store: &RetailDatStore,
    response: &mut dereth_protocol::admin::DddInterrogationResponse,
) {
    if cfg.overlay_address.is_none() {
        return;
    }
    for (ty, id, f) in [(0, 1, store.portal()), (1, 2, store.cell())] {
        let short = f
            .layer()
            .is_some_and(|l| l.manifest().exact_iterations && !l.manifest().whole);
        let list = response
            .iters_with_keys
            .iter_mut()
            .find(|l| (l.dat_file_type, l.dat_file_id) == (ty, id));
        if let (true, Some(list), Some(own)) =
            (short, list, crate::app::iteration_set(&f.without_overlay()))
        {
            tracing::info!(
                "DDD the world's copy of {} may be short; it is asked for whole",
                f.path().display()
            );
            list.iterations = own;
        }
    }
}

/// The world whose overlay a run lays at the start, when its folder holds one: for a launcher to
/// tell, before it starts the client, that the client would refuse the world.
#[must_use]
pub fn start_world(cfg: &Config) -> Option<String> {
    folder(cfg)?.world_key()
}

/// Where this run's patches go: the overlay folder over the files `store` reads, with the
/// player's blocklist; for a run keeping a folder for each world at its server, that server's
/// folder too. `None` for a run with no overlay folder, whose patches are all refused.
#[must_use]
pub fn patcher(store: &RetailDatStore, cfg: &Config) -> crate::ddd::DddPatcher {
    let root = address_folder(cfg);
    let address = address_key(cfg);
    let target = folder(cfg).map(|dir| {
        let t = crate::ddd::OverlayTarget::new(dir, store, &address);
        match &root {
            Some(root) => {
                let world = last_world(root).unwrap_or_else(|| address.clone());
                t.for_each_world_in(root, &address, &world)
            }
            None => t,
        }
    });
    let mut p = crate::ddd::DddPatcher::new(target);
    p.set_blocklist(blocklist(cfg));
    p.set_dat_overlays(cfg.dat_overlays.clone());
    p
}

/// The land this computer built for the world `world` (a land's world name, `<key> land <n>`): the
/// folder of `lands` whose land (`dereth_pack::land::BuiltLand::read`) names that world.
#[must_use]
pub fn local_land<'a>(lands: &'a [PathBuf], world: &str) -> Option<&'a Path> {
    dereth_dat::overlay::split_land(world)?;
    lands.iter().map(PathBuf::as_path).find(|dir| {
        dereth_pack::land::BuiltLand::read(dir)
            .ok()
            .flatten()
            .is_some_and(|l| l.world == world)
    })
}

/// A world folder started from a land this computer built: every file of the land's folder
/// `land` copied into `to`, so a server serving that land sends only what it serves over it.
///
/// Each file is copied beside its place first, in order of name, and put in place once every one
/// has copied, so a copy that fails (a full disk) leaves `to` as it was, and the next start tries
/// again.
///
/// # Errors
/// A file that won't copy.
pub fn seed_from_land(land: &Path, to: &Path) -> std::io::Result<usize> {
    const PART: &str = "part";
    std::fs::create_dir_all(to)?;
    let mut files = Vec::new();
    for e in std::fs::read_dir(land)? {
        let path = e?.path();
        if path.is_file() {
            let name = path.file_name().unwrap_or_default().to_owned();
            files.push((path, to.join(&name)));
        }
    }
    files.sort();
    let copied = files.iter().try_for_each(|(from, dest)| {
        std::fs::copy(from, dest.with_added_extension(PART)).map(drop)
    });
    if let Err(e) = copied {
        for (_, dest) in &files {
            let part = dest.with_added_extension(PART);
            if part.is_file() {
                let _ = std::fs::remove_file(part);
            }
        }
        return Err(e);
    }
    for (_, dest) in &files {
        std::fs::rename(dest.with_added_extension(PART), dest)?;
    }
    Ok(files.len())
}

/// When a world's folder was last written: the newest of its files' times.
fn last_written(dir: &Path) -> std::time::SystemTime {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| e.metadata().ok()?.modified().ok())
        .max()
        .unwrap_or(std::time::UNIX_EPOCH)
}

/// How many folders of one world's lands a server's folder keeps: the land played now and the one
/// before it, so a server moving back is a land the client still holds.
pub const LANDS_KEPT: usize = 2;

/// In the server's folder `root`, the folders of the world `world`'s other lands (those whose
/// overlay names the same world key with another land number) past the [`LANDS_KEPT`] newest,
/// counting `keep` (the folder played now), taken away, the most lately written kept. Answers the
/// folders taken away.
#[must_use]
pub fn prune_lands(root: &Path, keep: &Path, world: &str) -> Vec<PathBuf> {
    let Some((key, _)) = dereth_dat::overlay::split_land(world) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut others: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p != keep)
        .filter(|p| {
            open_folder(p)
                .ok()
                .and_then(|d| d.world_key())
                .is_some_and(|w| dereth_dat::overlay::split_land(&w).is_some_and(|(k, _)| k == key))
        })
        .map(|p| (last_written(&p), p))
        .collect();
    // The newest first: those past the ones kept go.
    others.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut gone = Vec::new();
    for (_, p) in others.into_iter().skip(LANDS_KEPT.saturating_sub(1)) {
        if std::fs::remove_dir_all(&p).is_ok() {
            gone.push(p);
        }
    }
    gone
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Behaviour: none (tooling: where the overlay folder is and what the blocklist says)
    #[test]
    fn the_overlay_folder_is_the_switch_else_one_per_server_and_the_blocklist_reads_one_world_a_line(
    ) {
        assert_eq!(folder_name("127.0.0.1", 19661), "127.0.0.1-19661");
        assert_eq!(folder_name("a:b/c", 9000), "a_b_c-9000");
        let mut cfg = Config {
            connect: false,
            ..Config::default()
        };
        assert_eq!(overlay_dir(&cfg), None, "an offline run keeps none");
        cfg.overlay_dat_dir = Some(PathBuf::from("mine"));
        assert_eq!(overlay_dir(&cfg), Some(PathBuf::from("mine")));
        cfg.connect = true;
        assert_eq!(
            address_folder(&cfg),
            None,
            "a folder named for the run is the run's alone"
        );
        let b = parse_blocklist("# blocked\n  bad world \n\nanother\n");
        assert_eq!(
            b.into_iter().collect::<Vec<_>>(),
            vec!["another".to_owned(), "bad world".to_owned()]
        );
    }

    /// Behaviour: none (tooling: where the overlay folder is for a world reached through a relay)
    #[test]
    fn a_world_reached_through_a_relay_keeps_its_servers_folder_whatever_the_relays_port() {
        let at = |port: u32, server: Option<(&str, u32)>| Config {
            host: "127.0.0.1".into(),
            port,
            overlay_address: server.map(|(h, p)| (h.to_owned(), p)),
            ..Config::default()
        };
        let server = Some(("ac1999.example", 9110));
        let (first, second) = (at(9400, server), at(9402, server));
        assert_eq!(server_folder_name(&first), "ac1999.example-9110");
        assert_eq!(server_folder_name(&second), "ac1999.example-9110");
        assert_eq!(address_folder(&first), address_folder(&second));
        assert_eq!(address_key(&first), "ac1999.example:9110");
        assert_eq!(address_key(&second), address_key(&first));

        let direct = at(9400, None);
        assert_eq!(server_folder_name(&direct), "127.0.0.1-9400");
        assert_eq!(address_key(&direct), "127.0.0.1:9400");
        assert_ne!(address_folder(&direct), address_folder(&first));
        assert!(address_folder(&direct)
            .is_none_or(|f| f.ends_with(Path::new("overlays").join("127.0.0.1-9400"))));
    }

    /// Behaviour: none (tooling: the name of a world's folder)
    #[test]
    fn a_worlds_folder_is_its_name_or_a_name_a_folder_can_hold_with_the_names_hash() {
        assert_eq!(world_folder_name("my-world_2"), "my-world_2");
        let spaced = world_folder_name("my world");
        assert!(spaced.starts_with("my_world-") && spaced.len() == "my_world-".len() + 8);
        assert_ne!(
            world_folder_name("my world"),
            world_folder_name("my_world"),
            "two names, two folders"
        );
        for awkward in ["..", ".", "", "a/../b", "con", "LPT1", "127.0.0.1:9000"] {
            let name = world_folder_name(awkward);
            assert!(
                name.contains('-') && !name.contains(['.', '/', '\\', ':']),
                "{awkward:?} -> {name:?}"
            );
            assert_eq!(
                Path::new("root").join(&name).parent(),
                Some(Path::new("root"))
            );
        }
        let long = "x".repeat(200);
        assert!(world_folder_name(&long).len() < 64);
    }

    /// A store of three small files kept in memory, each with one record and the iteration list.
    fn memory_store() -> RetailDatStore {
        memory_store_of(b"base")
    }

    /// [`memory_store`] whose one record is `record`: files of another length are other files.
    fn memory_store_of(record: &[u8]) -> RetailDatStore {
        use dereth_dat::{write::DatWriter, DatFile, MemoryFile, ITERATION_LIST};
        let file = |name: &str, set: u32, subset: u32| {
            let bytes = MemoryFile::default();
            let mut w = DatWriter::create_in(
                PathBuf::from(name),
                Box::new(bytes.clone()),
                0x400,
                set,
                subset,
                0x400 * 17,
            )
            .unwrap();
            w.save(
                ITERATION_LIST,
                &dereth_dat::iteration::encode(&[1, 2]),
                1,
                0,
                1,
            )
            .unwrap();
            w.save(dereth_primitives::DataId(0x0600_0001), record, 1, 2, 1)
                .unwrap();
            drop(w);
            DatFile::from_storage(PathBuf::from(name), Box::new(bytes)).unwrap()
        };
        RetailDatStore::open_with(
            file("client_portal.dat", 1, 0),
            file("client_cell_1.dat", 2, 1),
            file("client_local_English.dat", 3, 1),
            None,
        )
    }

    /// Write one record of the world `world` into the portal overlay in `dir`.
    fn write_world(store: &RetailDatStore, dir: &Path, world: &str, bytes: &[u8]) {
        let dir = OverlayDir::new(dir).unwrap();
        let mut w = dir
            .writer(
                dereth_dat::ModernDat::Portal,
                store.portal(),
                "client_portal.dat",
                world,
                1,
            )
            .unwrap();
        w.save(
            store.portal(),
            dereth_primitives::DataId(0x0600_0001),
            bytes,
            1,
            3,
            1,
        )
        .unwrap();
        w.add_iteration(3, 1).unwrap();
        w.flush(1).unwrap();
    }

    /// Behaviour: none (the view behind character select is this client's own interface)
    /// The views a world names behind its character select are read from its overlay folder; a
    /// world whose folder names none, or one that does not read, has none, and neither have the
    /// files with no world over them.
    #[test]
    fn a_worlds_view_behind_character_select_is_read_from_its_overlay_folder() {
        let scratch = dereth_dat::testing::ScratchDir::new("overlay-vista").expect("scratch");
        let store = memory_store();
        let laid = |dir: &Path| {
            let (laid, refused) = lay_folder(
                store.clone(),
                Some(&OverlayDir::new(dir).unwrap()),
                &BTreeSet::new(),
            );
            assert_eq!(refused, None);
            laid
        };
        let named = scratch.path().join("named");
        write_world(&store, &named, "Vista", b"v");
        std::fs::write(
            named.join(crate::vista::FILE),
            "version = 1\ncamera = \"0x1D2C [96 40 140] yaw 0.5 pitch -0.2\"\n",
        )
        .unwrap();
        let [vista] = crate::vista::of_world(&laid(&named))[..] else {
            panic!("the world's one view")
        };
        assert_eq!(vista.camera.block, 0x1D2C);
        assert_eq!((vista.camera.yaw, vista.camera.pitch), (0.5, -0.2));

        let plain = scratch.path().join("plain");
        write_world(&store, &plain, "Plain", b"p");
        assert!(crate::vista::of_world(&laid(&plain)).is_empty());
        let broken = scratch.path().join("broken");
        write_world(&store, &broken, "Broken", b"b");
        std::fs::write(broken.join(crate::vista::FILE), "version = 1\n").unwrap();
        assert!(crate::vista::of_world(&laid(&broken)).is_empty());
        assert!(crate::vista::of_world(&store).is_empty());
    }

    /// Behaviour: none (tooling: an earlier client's folder for a server is kept as its world's)
    /// A server's folder that holds one world's overlay itself is moved into that world's folder
    /// the first time, the world noted as the one the server served last, and read from there:
    /// nothing of it is lost and nothing is fetched again.
    #[test]
    fn a_servers_folder_holding_one_worlds_overlay_becomes_that_worlds_folder() {
        let scratch = dereth_dat::testing::ScratchDir::new("overlay-adopt").expect("scratch");
        let root = scratch.path().join("127.0.0.1-9000");
        let store = memory_store();
        write_world(&store, &root, "Old World", b"old");
        assert_eq!(adopt_single_world(&root).as_deref(), Some("Old World"));
        assert!(
            OverlayDir::new(&root).unwrap().containers().is_empty(),
            "nothing is left in the server's folder itself"
        );
        assert_eq!(last_world(&root).as_deref(), Some("Old World"));
        let moved = OverlayDir::new(&world_folder(&root, "Old World")).unwrap();
        assert_eq!(moved.world_key().as_deref(), Some("Old World"));
        let (laid, refused) = lay_folder(store.clone(), Some(&moved), &BTreeSet::new());
        assert_eq!(refused, None);
        assert_eq!(
            laid.read_portal(dereth_primitives::DataId(0x0600_0001))
                .unwrap(),
            b"old"
        );
        assert_eq!(laid_world(&laid).as_deref(), Some("Old World"));
        assert_eq!(adopt_single_world(&root), None, "once");
        // Another world noted since is not displaced by the move.
        write_world(&store, &root, "Old World", b"again");
        remember_world(&root, "Newer").unwrap();
        adopt_single_world(&root);
        assert_eq!(last_world(&root).as_deref(), Some("Newer"));
    }

    /// What the world at `dir` patches into a client over `store` that has none of it: one
    /// picture in a revision past the files, written by the client's own patcher. Answers the
    /// files read through what is in the folder then.
    fn patch_world(store: &RetailDatStore, dir: &Path) -> RetailDatStore {
        use dereth_protocol::admin::{DddBeginDdd, DddData, PatchRevision};
        const PICTURE: u32 = 0x0600_0002;
        let folder = OverlayDir::new(dir).unwrap();
        let mut p = crate::ddd::DddPatcher::new(Some(crate::ddd::OverlayTarget::new(
            folder.clone(),
            store,
            "a world",
        )));
        p.on_interrogation();
        p.on_begin(&DddBeginDdd {
            data_expected: 7,
            revisions: vec![PatchRevision {
                dat_file_type: 0,
                dat_file_id: 1,
                iteration: 3,
                ids_to_download: vec![PICTURE],
                ids_to_purge: Vec::new(),
            }],
        });
        assert!(p
            .on_data(&DddData {
                dat_file_type: 0,
                dat_file_id: 1,
                resource_type: 6,
                resource_id: PICTURE,
                iteration: 3,
                compressed: 0,
                version: 1,
                data_size: 11,
                data: b"patched".to_vec(),
            })
            .0
            .wrote());
        p.on_end();
        assert_eq!(p.refused(), None);
        let (laid, refused) = lay_folder(store.clone(), Some(&folder), &BTreeSet::new());
        assert_eq!(refused, None);
        laid
    }

    /// Behaviour: net.dat-patch.an-overlay-made-for-other-files-is-thrown-away-and-patched-afresh
    /// A world's overlay is laid only over the files it was made against. With other files in use,
    /// the folder's overlay is thrown away unread and the world is not refused: the client answers
    /// with its files as installed, the world patches them afresh, and the folder then holds the
    /// world over those files. Changed back, the same happens the other way.
    #[test]
    fn a_worlds_overlay_is_thrown_away_when_its_files_change_and_the_world_patches_them_afresh() {
        use dereth_primitives::DataId;
        let scratch = dereth_dat::testing::ScratchDir::new("overlay-other-base").expect("scratch");
        let dir = scratch.path().join("a-world");
        let one = memory_store_of(b"one");
        let two = memory_store_of(b"second");
        let picture = DataId(0x0600_0002);
        let mut from = &one;
        for to in [&one, &two, &one, &two] {
            let folder = OverlayDir::new(&dir).unwrap();
            if !std::ptr::eq(from, to) {
                assert!(
                    matches!(
                        to.clone().with_overlay(&folder, Some("a world")),
                        Err(OverlayError::BaseMismatch { .. })
                    ),
                    "the overlay made over the other files does not lie over these"
                );
            }
            let (laid, refused) = lay_folder(to.clone(), Some(&folder), &BTreeSet::new());
            assert_eq!(refused, None, "the world is not refused");
            assert!(!laid.has_overlay(), "nothing made over other files is read");
            assert!(folder.containers().is_empty(), "it is thrown away");
            assert_eq!(laid.portal().iteration_list().unwrap(), [1, 2]);
            assert!(laid.read_portal(picture).is_err());

            let patched = patch_world(to, &dir);
            assert_eq!(patched.read_portal(picture).unwrap(), b"patched");
            assert_eq!(
                patched.read_portal(DataId(0x0600_0001)).unwrap(),
                to.read_portal(DataId(0x0600_0001)).unwrap(),
                "over the files in use"
            );
            assert_eq!(patched.portal().iteration_list().unwrap(), [1, 2, 3]);
            from = to;
        }
    }

    thread_local! {
        static KEPT: dereth_dat::MemoryFolder =
            dereth_dat::MemoryFolder::new(Path::new("overlays/127.0.0.1-9000"));
    }

    fn kept(dir: &Path) -> Option<Arc<dyn DatFolder>> {
        KEPT.with(|f| (f.path() == dir).then(|| Arc::new(f.clone()) as Arc<dyn DatFolder>))
    }

    /// Behaviour: net.dat-patch.the-overlay-extension-is-offered-only-with-an-overlay-kept
    #[test]
    fn a_host_kept_overlay_folder_is_written_and_laid_and_only_a_run_keeping_one_offers_the_extension(
    ) {
        use dereth_protocol::admin::DddInterrogationResponse;
        let store = memory_store();
        let offline = Config {
            connect: false,
            ..Config::default()
        };
        let none = patcher(&store, &offline);
        assert!(!none.keeps_overlay());
        let r = crate::app::ddd_interrogation_response(&store, 0, none.keeps_overlay(), None);
        assert_eq!(r.flags, 0);
        assert!(r.overlay_bases.is_empty(), "no overlay, no bases");

        install_folders(kept);
        let cfg = Config {
            connect: false,
            overlay_dat_dir: Some(PathBuf::from("overlays/127.0.0.1-9000")),
            ..Config::default()
        };
        let p = patcher(&store, &cfg);
        assert!(p.keeps_overlay());
        let r = crate::app::ddd_interrogation_response(&store, 0, p.keeps_overlay(), None);
        assert_ne!(r.flags & DddInterrogationResponse::FLAG_OVERLAY, 0);
        assert_ne!(r.flags & DddInterrogationResponse::FLAG_RECORDS, 0);
        assert_eq!(r.flags & DddInterrogationResponse::FLAG_WORLD, 0);
        assert_eq!(r.overlay_bases.len(), 3);
        // A folder the host does not keep is no folder.
        let elsewhere = Config {
            overlay_dat_dir: Some(PathBuf::from("overlays/other-9000")),
            ..cfg.clone()
        };
        assert!(!patcher(&store, &elsewhere).keeps_overlay());

        // What is written into the host's folder is laid over the store at the next open.
        let dir = folder(&cfg).expect("the host keeps it");
        let mut w = dir
            .writer(
                dereth_dat::ModernDat::Portal,
                store.portal(),
                "client_portal.dat",
                "a world",
                1,
            )
            .unwrap();
        w.save(
            store.portal(),
            dereth_primitives::DataId(0x0600_0001),
            b"patched",
            1,
            3,
            1,
        )
        .unwrap();
        w.add_iteration(3, 1).unwrap();
        w.flush(1).unwrap();
        drop(w);
        assert_eq!(
            KEPT.with(dereth_dat::MemoryFolder::names),
            ["overlay_portal.dat"]
        );
        let laid = lay_over(store.clone(), &cfg);
        assert!(laid.has_overlay());
        assert_eq!(
            laid.read_portal(dereth_primitives::DataId(0x0600_0001))
                .unwrap(),
            b"patched"
        );
        assert_eq!(
            store
                .read_portal(dereth_primitives::DataId(0x0600_0001))
                .unwrap(),
            b"base",
            "the base is never written"
        );
        // The answer names the world whose lists it carries, and the store without the overlay is
        // the files as installed.
        let world = laid_world(&laid);
        assert_eq!(world.as_deref(), Some("a world"));
        let r = crate::app::ddd_interrogation_response(&laid, 0, true, world.as_deref());
        assert_eq!(r.world(), Some(dereth_dat::overlay::world_hash("a world")));
        let bare = laid.without_overlay();
        assert!(!bare.has_overlay());
        assert_eq!(
            bare.read_portal(dereth_primitives::DataId(0x0600_0001))
                .unwrap(),
            b"base"
        );
    }

    /// Behaviour: none (tooling: a copy an earlier client may have left short is asked for again)
    /// Through a relay, a copy that numbers its iterations as its world does and does not say it is
    /// whole is answered for as the file without it, so the world sends everything again. One that
    /// says so is answered for as it is, as is any copy of a world reached directly, and one the
    /// client numbered itself.
    #[test]
    fn a_copy_that_may_be_short_is_answered_for_as_the_file_alone_through_a_relay() {
        let store = memory_store();
        let direct = Config::default();
        let relayed = Config {
            overlay_address: Some(("world.example".to_owned(), 9110)),
            ..Config::default()
        };
        let answered = |cfg: &Config, exact: bool, whole: bool| {
            let folder = dereth_dat::MemoryFolder::new(Path::new("overlay"));
            let dir = OverlayDir::in_folder(Arc::new(folder)).unwrap();
            let mut w = dir
                .writer(ModernDat::Portal, store.portal(), "portal", "a world", 1)
                .unwrap();
            if exact {
                w.set_exact_iterations(&[1, 2, 9], 1).unwrap();
            } else {
                w.add_iteration(9, 1).unwrap();
            }
            if whole {
                w.set_whole();
            }
            w.flush(1).unwrap();
            drop(w);
            let laid = store.clone().with_overlay(&dir, Some("a world")).unwrap();
            let mut answer = crate::app::ddd_interrogation_response(&laid, 0, true, None);
            restart_short_copies(cfg, &laid, &mut answer);
            let own = crate::app::ddd_interrogation_response(&store, 0, true, None);
            assert_eq!(
                answer.iters_with_keys[1..],
                own.iters_with_keys[1..],
                "the files with no overlay are answered for as ever"
            );
            answer.iters_with_keys[0].iterations == own.iters_with_keys[0].iterations
        };
        assert!(answered(&relayed, true, false), "asked for again");
        assert!(!answered(&relayed, true, true), "whole: only what is new");
        assert!(!answered(&relayed, false, false), "numbered by the client");
        assert!(!answered(&direct, true, false), "not through a relay");
    }

    /// Behaviour: none (tooling: which of several overlays a world on a land built here starts
    /// from)
    /// Each overlay is matched by the land it says it is, not by where it is in the list or what
    /// its folder is called; of two that are the same land, the first is used, and a folder that
    /// says nothing is passed over.
    #[test]
    fn of_several_dat_overlays_the_first_whose_land_is_the_servers_world_is_the_one_used() {
        let scratch =
            dereth_dat::testing::ScratchDir::new("overlay-several-lands").expect("scratch");
        let land = |name: &str, n: u32| {
            let dir = scratch.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let says = dereth_pack::land::BuiltLand {
                format: 1,
                revision: 1,
                recipe: "aa".into(),
                recipe_generation: 1,
                land: n,
                world: dereth_dat::overlay::land_world("World", n),
                content: "bb".into(),
            };
            std::fs::write(dir.join(dereth_pack::land::BUILT), says.text()).unwrap();
            dir
        };
        let silent = scratch.path().join("silent");
        std::fs::create_dir_all(&silent).unwrap();
        let one = land("a", 1001);
        let two = land("b", 1002);
        let two_again = land("c", 1002);
        let world = |n: u32| dereth_dat::overlay::land_world("World", n);
        let overlays = [silent.clone(), one.clone(), two.clone(), two_again.clone()];
        assert_eq!(local_land(&overlays, &world(1002)), Some(two.as_path()));
        assert_eq!(local_land(&overlays, &world(1001)), Some(one.as_path()));
        let reversed = [two_again.clone(), two, one];
        assert_eq!(
            local_land(&reversed, &world(1002)),
            Some(two_again.as_path())
        );
        assert_eq!(local_land(&reversed, &world(1003)), None);
        assert_eq!(local_land(&reversed, "World"), None, "not a land's world");
    }

    /// Behaviour: none (tooling: a world on a land this computer built starts from it)
    /// A world's folder is started from a land whole or not at all: a file that won't copy leaves
    /// none of the land's files in the folder, so the next start finds it empty and tries again.
    #[test]
    fn a_start_from_a_land_that_fails_leaves_the_folder_as_it_was() {
        let scratch = dereth_dat::testing::ScratchDir::new("overlay-seed-fails").expect("scratch");
        let land = scratch.path().join("land");
        std::fs::create_dir_all(&land).unwrap();
        for name in ["overlay_cell.dat", "overlay_portal.dat", "world.toml"] {
            std::fs::write(land.join(name), name).unwrap();
        }
        let to = scratch.path().join("world");
        // A copy that cannot be written, after the containers have copied: something already
        // stands where the last file is copied to.
        std::fs::create_dir_all(to.join("world.toml.part")).unwrap();
        assert!(seed_from_land(&land, &to).is_err());
        assert!(
            ["overlay_cell.dat", "overlay_portal.dat", "world.toml"]
                .iter()
                .all(|name| !to.join(name).exists() && !to.join(format!("{name}.part")).is_file()),
            "nothing of the land is left"
        );
        assert!(open_folder(&to).unwrap().containers().is_empty());
        std::fs::remove_dir(to.join("world.toml.part")).unwrap();
        assert_eq!(seed_from_land(&land, &to).unwrap(), 3);
        for name in ["overlay_cell.dat", "overlay_portal.dat", "world.toml"] {
            assert_eq!(std::fs::read_to_string(to.join(name)).unwrap(), name);
            assert!(!to.join(format!("{name}.part")).exists());
        }
    }
}
