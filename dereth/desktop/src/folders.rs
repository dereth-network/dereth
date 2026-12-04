//! **Where the client keeps its own files**, and the first-run copy of the original game's.
//!
//! Everything the player saves lands in one directory, the *settings directory*, through the
//! parent of the preferences file:
//!
//! | file | built by |
//! |---|---|
//! | `UserPreferences.ini` | [`default_preferences_file`] |
//! | `dereth-modern.keymap`, `dereth-classic.keymap` and the saved `<name>-modern.keymap` and `<name>-classic.keymap` | the front end's `keymap_path_for` |
//! | `UI-Default.txt`, `UI-<char>-<world>-<h>-<w>.txt` | `dereth_client_shell::persist::layout_path` |
//! | `ScreenShot%05d.png` | `dereth_client::app::App::screenshot_path` |
//! | `Journal-<world>-<char>.txt` | `dereth_client_contract::journal::JournalIdentity::client_path` |
//!
//! The crash logs are here too, in [`crash_log_dir`], though they are written before anything else
//! starts: the directory is computed from the environment alone, so a log about a start-up that
//! failed does not depend on start-up having succeeded. A run that ends cleanly removes its own,
//! and each start keeps only the newest [`CRASH_LOGS_KEPT`] ([`prune_crash_logs`]). `@log`'s chat
//! log is the one write that keeps the original rule and is resolved against the working directory.
//!
//! # The per-platform place
//!
//! Dereth's state lives under one folder per platform, shared by the launcher and the client, each
//! in a folder of its own inside it. The client's is `client`:
//!
//! | platform | the client's settings directory |
//! |---|---|
//! | Windows | `%APPDATA%\Dereth\client` |
//! | macOS | `~/Library/Application Support/Dereth/client` |
//! | Linux and other Unix | `$XDG_CONFIG_HOME/dereth/client`, or `~/.config/dereth/client` |
//!
//! The folder is named for this client and not for the original game (client divergence CD-007):
//! this client's files are not the original's, and a folder of its own keeps them from sharing a
//! directory with a retail installation. The client keeps nothing large or rebuildable, so it has
//! no cache folder.
//!
//! **`DERETH_SETTINGS_DIR`** ([`SETTINGS_DIR_ENV`]) names the running product's settings directory
//! outright, in place of every rule in this section and of a `UserPreferences.ini` in the working
//! directory; only `-prefs` still wins over it. A relative value is taken against the working
//! directory. It is how a test, a script or a second copy of the client runs with folders of its
//! own and leaves the player's untouched, crash logs included.
//!
//! On Windows `%APPDATA%` is the roaming profile folder, so a player's settings follow them the way
//! the rest of their profile does; a program that ships as a zip keeps nothing beside itself.
//! On Linux the base is the XDG base directory specification's, whose rule for a relative or unset
//! `XDG_CONFIG_HOME` is to ignore it and fall back.
//!
//! This is the desktop host's question: resolving a place from the environment is platform I/O,
//! and the runtime below takes the answer as a path.
//!
//! # The original game's settings
//!
//! On Windows the first run **copies** the original game's `Documents\Asheron's Call` in
//! ([`copy_settings_dir`]) when the client's directory still holds nothing: a retail installation
//! is still using that directory, so it is left exactly as it was. Its key maps come in as the
//! modern interface's (`<name>-modern.keymap`). The interface the player chose in the launcher
//! before the client's first run is kept: the launcher's file, which names only that, does not
//! count as settings, and the original's preferences come in with the choice in them. A run given
//! its folder by [`SETTINGS_DIR_ENV`] copies nothing in ([`import_source`]): that folder is the
//! run's own.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use dereth_client_runtime::config::{Config, ConfigError, PREFERENCES_FILE_NAME};

/// The Dereth client's folder inside the state root. The launcher keeps its own beside it, and
/// another product on this host keeps its own beside both (`Product::SETTINGS_DIR_NAME`).
pub const CLIENT_DIR_NAME: &str = "client";

/// The folder inside the settings directory that holds the crash logs, one
/// `dereth-client-<pid>.log` per run.
pub const CRASH_LOG_DIR_NAME: &str = "crash-logs";

/// How many crash logs [`prune_crash_logs`] keeps at each start.
pub const CRASH_LOGS_KEPT: usize = 20;

/// The environment variable that names the settings directory outright. See the module
/// documentation.
pub const SETTINGS_DIR_ENV: &str = "DERETH_SETTINGS_DIR";

/// The environment variable that names the art packs the remaster draws: each its folder, or the
/// file it was packed into, several joined with the platform's path-list separator (`:`, or `;`
/// on Windows), bottom first, a later pack winning over an earlier one. It wins over
/// `[Fidelity] ArtPack` in the profile; `--art-pack` wins over it.
pub const ART_PACK_ENV: &str = "DERETH_ART_PACK";

/// The original game's settings directory under `Documents`, which a retail installation writes.
pub const RETAIL_SETTINGS_DIR_NAME: &str = "Asheron's Call";

/// The environment, as the resolvers below read it: one variable by name.
type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// A variable's value as a path, when it is set, non-empty and absolute. A relative value is no
/// answer at all: it would resolve against whatever the working directory happens to be.
fn absolute(env: Env<'_>, name: &str) -> Option<PathBuf> {
    env(name).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// Windows' state root, `%APPDATA%\Dereth`, or `%USERPROFILE%\AppData\Roaming\Dereth` when
/// `APPDATA` is unset. `None` when neither is.
fn windows_state_root(env: Env<'_>) -> Option<PathBuf> {
    absolute(env, "APPDATA")
        .or_else(|| absolute(env, "USERPROFILE").map(|h| h.join("AppData").join("Roaming")))
        .map(|base| base.join("Dereth"))
}

/// macOS' state root, `~/Library/Application Support/Dereth`.
fn macos_state_root(env: Env<'_>) -> Option<PathBuf> {
    absolute(env, "HOME").map(|h| h.join("Library").join("Application Support").join("Dereth"))
}

/// The XDG state root, `$XDG_CONFIG_HOME/dereth`, or `~/.config/dereth`. Lower case, as the
/// convention there is.
fn xdg_state_root(env: Env<'_>) -> Option<PathBuf> {
    absolute(env, "XDG_CONFIG_HOME")
        .or_else(|| absolute(env, "HOME").map(|h| h.join(".config")))
        .map(|base| base.join("dereth"))
}

/// `%USERPROFILE%\Documents`, spelled the way the original resolves its documents folder.
fn windows_documents(env: Env<'_>) -> Option<PathBuf> {
    absolute(env, "USERPROFILE").map(|h| h.join("Documents"))
}

/// The art packs [`ART_PACK_ENV`] names, in its order: each path of the list, the empty ones
/// left out.
#[must_use]
pub fn art_packs_in(value: &OsString) -> Vec<PathBuf> {
    std::env::split_paths(value)
        .filter(|p| !p.as_os_str().is_empty())
        .collect()
}

/// The process environment.
fn process_env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

/// **The person's Documents folder**, where the files they make and keep go: the folder Windows
/// knows as Documents, wherever it has been moved (OneDrive among them), else
/// `%USERPROFILE%\Documents`; `~/Documents` on macOS; and on Linux the XDG user directory
/// `XDG_DOCUMENTS_DIR` that `user-dirs.dirs` names, else `~/Documents`. `None` when the
/// environment names no home at all.
#[must_use]
pub fn documents_dir() -> Option<PathBuf> {
    let env: Env<'_> = &process_env;
    #[cfg(windows)]
    {
        windows::Storage::UserDataPaths::GetDefault()
            .and_then(|paths| paths.Documents())
            .ok()
            .map(|path| PathBuf::from(path.to_os_string()))
            .filter(|path| path.is_absolute())
            .or_else(|| windows_documents(env))
    }
    #[cfg(not(windows))]
    {
        if cfg!(target_os = "macos") {
            return absolute(env, "HOME").map(|h| h.join("Documents"));
        }
        let config = absolute(env, "XDG_CONFIG_HOME")
            .or_else(|| absolute(env, "HOME").map(|h| h.join(".config")));
        let user_dirs = config.and_then(|c| std::fs::read_to_string(c.join("user-dirs.dirs")).ok());
        xdg_documents(env, user_dirs.as_deref())
    }
}

/// The XDG documents folder: what `XDG_DOCUMENTS_DIR` names in `user-dirs.dirs` (whose text is
/// `user_dirs`), a path under `$HOME/` or an absolute one; else `~/Documents`. A value that names
/// the home folder itself means the person has none, and `~/Documents` is taken then too.
#[cfg_attr(windows, allow(dead_code))]
fn xdg_documents(env: Env<'_>, user_dirs: Option<&str>) -> Option<PathBuf> {
    let home = absolute(env, "HOME")?;
    let named = user_dirs.and_then(|text| {
        text.lines().find_map(|line| {
            let value = line
                .trim()
                .strip_prefix("XDG_DOCUMENTS_DIR=")?
                .trim()
                .trim_matches('"');
            match value.strip_prefix("$HOME") {
                Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
                None => Some(PathBuf::from(value)).filter(|p| p.has_root()),
            }
        })
    });
    Some(
        named
            .filter(|p| *p != home)
            .unwrap_or_else(|| home.join("Documents")),
    )
}

/// **The folder new worlds go in when the person chooses none**: the directory the variable
/// `env_name` names, outright, as [`SETTINGS_DIR_ENV`] names a settings directory (a relative value
/// taken against the working directory); else `folder` in [`documents_dir`]. A test, a script or
/// a live run sets the variable to keep the worlds it makes out of the person's Documents.
#[must_use]
pub fn default_worlds_dir(env_name: &str, folder: &str) -> Option<PathBuf> {
    worlds_dir_in(&process_env, env_name, folder, documents_dir)
}

/// [`default_worlds_dir`] in environment `env`, with `documents` the Documents folder.
fn worlds_dir_in(
    env: Env<'_>,
    env_name: &str,
    folder: &str,
    documents: impl FnOnce() -> Option<PathBuf>,
) -> Option<PathBuf> {
    env(env_name)
        .filter(|v| !v.is_empty())
        .and_then(|v| std::path::absolute(v).ok())
        .or_else(|| documents().map(|d| d.join(folder)))
}

/// The folder Dereth's launcher and client keep their settings under, on this platform. `None`
/// when the environment names no home at all, in which case the client saves nothing.
#[must_use]
pub fn state_root() -> Option<PathBuf> {
    let env: Env<'_> = &process_env;
    if cfg!(windows) {
        windows_state_root(env)
    } else if cfg!(target_os = "macos") {
        macos_state_root(env)
    } else {
        xdg_state_root(env)
    }
}

/// **The one directory every setting a product writes lives in**: [`SETTINGS_DIR_ENV`] when it
/// is set, otherwise its folder `dir_name` (for the Dereth client, [`CLIENT_DIR_NAME`]) in
/// [`state_root`]. See the module documentation for each platform's answer.
#[must_use]
pub fn default_settings_dir(dir_name: &str) -> Option<PathBuf> {
    settings_dir_override().or_else(|| state_root().map(|root| root.join(dir_name)))
}

/// [`SETTINGS_DIR_ENV`]'s directory, made absolute against the working directory; `None` when the
/// variable is unset or empty.
fn settings_dir_override() -> Option<PathBuf> {
    process_env(SETTINGS_DIR_ENV)
        .filter(|v| !v.is_empty())
        .and_then(|v| std::path::absolute(v).ok())
}

/// Where the client binary writes its crash logs: [`CRASH_LOG_DIR_NAME`] in
/// [`default_settings_dir`], whatever `-prefs` says, because the log is opened before the command
/// line is read.
#[must_use]
pub fn crash_log_dir(dir_name: &str) -> Option<PathBuf> {
    default_settings_dir(dir_name).map(|dir| dir.join(CRASH_LOG_DIR_NAME))
}

/// Remove all but the newest `keep` crash logs of the binary `binary` (`<binary>-*.log`) in `dir`,
/// newest by modification time, and return how many were removed. Nothing else in `dir` is
/// touched, and a file that cannot be read or removed is left where it is: this runs at start-up
/// and must never stop a run.
pub fn prune_crash_logs(dir: &Path, binary: &str, keep: usize) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let prefix = format!("{binary}-");
    let mut logs: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with(&prefix) && name.ends_with(".log")
        })
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            meta.is_file()
                .then(|| (meta.modified().unwrap_or(std::time::UNIX_EPOCH), e.path()))
        })
        .collect();
    // Newest first; a tie falls to the name, so the order is the same on every listing.
    logs.sort_by(|a, b| b.cmp(a));
    logs.iter()
        .skip(keep)
        .filter(|(_, path)| std::fs::remove_file(path).is_ok())
        .count()
}

/// `%USERPROFILE%\Documents\Asheron's Call`, the original game's settings directory. Windows only;
/// `None` everywhere else, because the original never ran anywhere else.
#[must_use]
pub fn retail_settings_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        windows_documents(&process_env).map(|d| d.join(RETAIL_SETTINGS_DIR_NAME))
    } else {
        None
    }
}

/// Where the first run copies settings in from: [`retail_settings_dir`], unless
/// [`SETTINGS_DIR_ENV`] names the settings folder outright, in which case nothing is copied.
#[must_use]
pub fn import_source() -> Option<PathBuf> {
    import_source_in(&process_env, cfg!(windows))
}

fn import_source_in(env: Env<'_>, windows: bool) -> Option<PathBuf> {
    if env(SETTINGS_DIR_ENV).is_some_and(|v| !v.is_empty()) || !windows {
        return None;
    }
    windows_documents(env).map(|d| d.join(RETAIL_SETTINGS_DIR_NAME))
}

/// Choose the one in [`SETTINGS_DIR_ENV`]'s folder when that is set, else
/// `<cwd>/UserPreferences.ini` when it exists, otherwise the one in [`default_settings_dir`];
/// `None` when there is none.
///
/// The cwd probe is the original's first branch and is kept on every platform: it is what makes a
/// portable install -- drop a `UserPreferences.ini` beside the binary and the whole settings
/// directory moves with it -- and it is the override that needs no new flag. `-prefs <file>`
/// replaces the answer outright.
#[must_use]
pub fn default_preferences_file(dir_name: &str) -> Option<PathBuf> {
    // A folder named outright is a stronger request than a file that happens to be in the cwd.
    if let Some(dir) = settings_dir_override() {
        return Some(dir.join(PREFERENCES_FILE_NAME));
    }
    let cwd = std::env::current_dir()
        .unwrap_or_default()
        .join(PREFERENCES_FILE_NAME);
    if cwd.exists() {
        return Some(cwd);
    }
    default_settings_dir(dir_name).map(|dir| dir.join(PREFERENCES_FILE_NAME))
}

/// Whether `dir` already holds settings: anything but the crash logs, which are written before the
/// first-run copy runs and so do not mean it has run, and a preferences file naming the interface
/// and nothing else, which the launcher writes when the player chooses one before the client has
/// ever run ([`interface_chosen_alone`]).
fn holds_settings(dir: &Path) -> bool {
    std::fs::read_dir(dir).map_or(dir.exists(), |entries| {
        entries.flatten().any(|e| {
            let name = e.file_name();
            name != CRASH_LOG_DIR_NAME
                && !(name == PREFERENCES_FILE_NAME && interface_chosen_alone(&e.path()).is_some())
        })
    })
}

/// The interface the preferences file at `path` names, when that is all it says: the launcher's
/// answer to its first-start question, written before the client's first run. `None` for a file
/// that says anything else, names no interface, or cannot be read.
fn interface_chosen_alone(
    path: &Path,
) -> Option<dereth_client_contract::options::interface::Interface> {
    use dereth_client_contract::options::interface::{named_in, INTERFACE};
    let text = std::fs::read_to_string(path).ok()?;
    let ini = dereth_client_contract::persist::preferences::UserPreferences::parse(&text).ok()?;
    let alone = ini
        .entries
        .iter()
        .all(|(key, _)| key.trim().eq_ignore_ascii_case(INTERFACE));
    if alone {
        named_in(&ini)
    } else {
        None
    }
}

/// Put the interface the player chose in the launcher (`chosen`) into the original game's
/// preferences, as the client's own preferences file in `to`: the original's lines, with the
/// interface under `[UI]`. Returns 1 when it did; 0, leaving the launcher's file as it is, when
/// `from` has no preferences file this client can read.
fn carry_interface(
    from: &Path,
    to: &Path,
    chosen: dereth_client_contract::options::interface::Interface,
) -> std::io::Result<u32> {
    use dereth_client_contract::persist::preferences::UserPreferences;
    let Some(mut ini) = std::fs::read_to_string(from.join(PREFERENCES_FILE_NAME))
        .ok()
        .and_then(|text| UserPreferences::parse(&text).ok())
    else {
        return Ok(0);
    };
    dereth_client_contract::options::interface::write_in(&mut ini, chosen);
    std::fs::write(to.join(PREFERENCES_FILE_NAME), ini.to_text())?;
    Ok(1)
}

/// **The first-run copy of the original game's settings**, `from` being [`retail_settings_dir`]
/// and `to` [`default_settings_dir`]. Returns how many files were copied.
///
/// It **copies and does not move**: `from` is `Documents\Asheron's Call`, which a live retail
/// installation is also using, and moving it would take the retail client's own preferences,
/// keymap, journals and screenshots away from it. Nothing is ever written into `from`.
///
/// A key map in `from` itself comes in as the modern interface's, `<name>-modern.keymap`, so the
/// modern interface's key page lists it.
///
/// "One time" is expressed by the state on disk rather than by a stamp file: **`to` must hold no
/// settings.** A `to` holding only [`CRASH_LOG_DIR_NAME`] still counts as new, because the crash
/// log is written before this runs; after a copy `to` holds the player's files, so a later start
/// cannot re-enter, and a player who already has this client's files keeps them. Subdirectories
/// are carried too, and an entry already present in `to` is left alone.
///
/// One file in `to` does not count as settings: a preferences file that names the interface and
/// nothing else, which the launcher writes when the player chooses an interface before the
/// client's first run. The copy runs over it, and the original's preferences come in with that
/// interface in them ([`carry_interface`]), so the player keeps both.
///
/// `Ok(0)` covers every reason not to act -- `to` already holding settings, `from` not there, or
/// not a directory. A copy that fails part-way leaves what it managed and reports the error; the
/// caller tolerates it, because a client that could not carry settings over must still run.
///
/// # Errors
/// The first `std::fs` error from creating `to` or walking and copying `from`.
pub fn copy_settings_dir(from: &Path, to: &Path) -> std::io::Result<u32> {
    if holds_settings(to) || !from.is_dir() {
        return Ok(0);
    }
    let chosen = interface_chosen_alone(&to.join(PREFERENCES_FILE_NAME));
    std::fs::create_dir_all(to)?;
    let copied = copy_dir_contents(from, to, true)?;
    match chosen {
        Some(chosen) => Ok(copied + carry_interface(from, to, chosen)?),
        None => Ok(copied),
    }
}

/// The name a file of the original's folder takes in this client's: a key map at the top as the
/// modern interface's, `<name>-modern.keymap`; anything else its own name.
fn imported_name(name: &std::ffi::OsStr, top: bool) -> OsString {
    let path = Path::new(name);
    match (path.file_stem(), path.extension()) {
        (Some(stem), Some(ext)) if top && ext.eq_ignore_ascii_case("keymap") => {
            let mut out = stem.to_os_string();
            out.push("-modern.keymap");
            out
        }
        _ => name.to_os_string(),
    }
}

/// What the first-run copy did: from where, to where, and how many files (or why it failed).
pub type FirstRunCopy = (PathBuf, PathBuf, std::io::Result<u32>);

/// The command line parsed and the preferences loaded, **after** the first-run copy.
///
/// The copy runs when this run loads the settings folder's own preferences file (no `-prefs`, no
/// `UserPreferences.ini` in the working directory, not a headless run that named none) and that
/// folder holds nothing yet. When it copied anything, the configuration is read again, so the
/// window and the options screen both start from the copied settings rather than one of them from
/// the defaults loaded before the copy.
///
/// # Errors
/// [`ConfigError`] for a command line that does not parse.
pub fn load_config(
    argv: &[String],
    default_preferences: &Path,
    settings_dir: Option<&Path>,
    original_settings_dir: Option<&Path>,
) -> Result<(Config, Option<FirstRunCopy>), ConfigError> {
    let load = || -> Result<Config, ConfigError> {
        // A settings folder named in the environment is asked for outright: a headless run
        // reads its profile and writes it back at exit, as it does a `-prefs` file.
        let mut cfg = Config::from_args_and_prefs_named_at(
            argv,
            default_preferences,
            settings_dir_override().is_some(),
        )?;
        if !cfg.art_pack_argument {
            let packs = process_env(ART_PACK_ENV).map_or_else(Vec::new, |v| art_packs_in(&v));
            if !packs.is_empty() {
                cfg.art_packs = packs;
                cfg.art_pack_argument = true;
                cfg.tick_art_pack_box();
            }
        }
        if cfg.preferences_file.as_os_str().is_empty() && !cfg.headless {
            cfg.preferences_file = default_preferences.to_path_buf();
        }
        // A player whose settings name no interface starts in the modern interface: the launcher
        // asks a new player once and writes the answer, so a file naming none is a client started
        // on its own. A run that keeps no settings (a headless run that named none) is a tool's,
        // and keeps the modern one too.
        if !cfg.preferences_file.as_os_str().is_empty() {
            cfg.new_player_interface =
                Some(dereth_client_contract::options::interface::NEW_PLAYER_ON_ITS_OWN);
        }
        Ok(cfg)
    };
    let mut cfg = load()?;
    // `default_preferences` answers the working directory's file when there is one, so a path
    // equal to the settings folder's own file means no `-prefs`, no file beside the binary, and a
    // load from the settings folder: the three conditions in one comparison.
    let copied = settings_dir
        .filter(|to| cfg.preferences_file == to.join(PREFERENCES_FILE_NAME))
        .and_then(|to| {
            original_settings_dir.map(|from| {
                let outcome = copy_settings_dir(from, to);
                (from.to_path_buf(), to.to_path_buf(), outcome)
            })
        });
    if matches!(copied, Some((_, _, Ok(n))) if n > 0) {
        cfg = load()?;
    }
    Ok((cfg, copied))
}

/// [`copy_settings_dir`]'s recursive half; `top` for the original's folder itself.
fn copy_dir_contents(from: &Path, to: &Path, top: bool) -> std::io::Result<u32> {
    let mut copied = 0;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(imported_name(&entry.file_name(), top));
        if entry.file_type()?.is_dir() {
            if !target.exists() {
                std::fs::create_dir_all(&target)?;
            }
            copied += copy_dir_contents(&entry.path(), &target, false)?;
        } else if !target.exists() {
            std::fs::copy(entry.path(), &target)?;
            copied += 1;
        }
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An environment of the given variables and nothing else.
    fn env_of(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let vars: Vec<(String, OsString)> = vars
            .iter()
            .map(|(k, v)| ((*k).to_string(), OsString::from(v)))
            .collect();
        move |name| vars.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    }

    /// Behaviour: none (experimental hi-fi art packs)
    ///
    /// The environment names a stack of art packs with the platform's path-list separator, bottom
    /// first; an empty part names nothing.
    #[test]
    fn the_environment_names_several_art_packs_in_their_order() {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let list = OsString::from(format!("{}{sep}{sep}{}", abs("base"), abs("bush")));
        assert_eq!(
            art_packs_in(&list),
            vec![PathBuf::from(abs("base")), PathBuf::from(abs("bush"))]
        );
        assert_eq!(
            art_packs_in(&OsString::from(abs("one"))),
            vec![PathBuf::from(abs("one"))]
        );
        assert!(art_packs_in(&OsString::new()).is_empty());
    }

    /// An absolute path that is absolute on the host running the test, whatever that host is.
    fn abs(tail: &str) -> String {
        let base = if cfg!(windows) { "C:\\home" } else { "/home" };
        format!("{base}{}{tail}", std::path::MAIN_SEPARATOR)
    }

    /// A scratch folder under the system temporary folder, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(what: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "dereth-folders-{what}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos())
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("a scratch folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// On Linux the Documents folder is the one the person's `user-dirs.dirs` names, under their
    /// home or anywhere; one naming the home folder itself, or none, means `~/Documents`.
    #[test]
    fn the_documents_folder_is_the_one_user_dirs_names_else_documents_at_home() {
        let home = abs("a");
        let env = env_of(&[("HOME", &home)]);
        let home = PathBuf::from(home);
        let named = |line: &str| {
            xdg_documents(
                &env,
                Some(&format!("# written by xdg-user-dirs-update\n{line}\n")),
            )
        };
        assert_eq!(xdg_documents(&env, None), Some(home.join("Documents")));
        assert_eq!(
            named("XDG_DOCUMENTS_DIR=\"$HOME/Papers\""),
            Some(home.join("Papers"))
        );
        assert_eq!(
            named("XDG_DOCUMENTS_DIR=\"$HOME/\""),
            Some(home.join("Documents"))
        );
        assert_eq!(
            named("XDG_MUSIC_DIR=\"$HOME/Music\""),
            Some(home.join("Documents"))
        );
        let elsewhere = abs("shared");
        assert_eq!(
            named(&format!("XDG_DOCUMENTS_DIR=\"{elsewhere}\"")),
            Some(PathBuf::from(elsewhere))
        );
        assert_eq!(xdg_documents(&env_of(&[]), None), None);
    }

    /// Behaviour: none (the world editors' default folder for new worlds)
    ///
    /// The variable names the folder outright, a relative value against the working directory;
    /// unset or empty, the folder is the one in Documents. The environment is the test's own, so
    /// no other test's variables reach it.
    #[test]
    fn a_variable_names_the_default_worlds_folder_in_place_of_documents() {
        let documents = || Some(PathBuf::from("/home/a/Documents"));
        let worlds = |env: &[(&str, &str)]| worlds_dir_in(&env_of(env), "W", "Lyceum", documents);
        assert_eq!(worlds(&[]), Some(PathBuf::from("/home/a/Documents/Lyceum")));
        assert_eq!(
            worlds(&[("W", "")]),
            Some(PathBuf::from("/home/a/Documents/Lyceum"))
        );
        let elsewhere = std::env::temp_dir().join("run-worlds");
        assert_eq!(
            worlds(&[("W", elsewhere.to_str().unwrap())]),
            Some(elsewhere)
        );
        assert_eq!(
            worlds(&[("W", "run")]),
            Some(std::env::current_dir().unwrap().join("run"))
        );
        // Another variable is not this one.
        assert_eq!(
            worlds(&[("X", "run")]),
            Some(PathBuf::from("/home/a/Documents/Lyceum"))
        );
        // Named, it is taken without asking for Documents at all.
        let named = worlds_dir_in(&env_of(&[("W", "/w")]), "W", "Lyceum", || {
            panic!("Documents asked for")
        });
        assert!(named.is_some_and(|p| p.ends_with("w")));
    }

    /// On Windows the Documents folder is the one the system names, wherever it was moved.
    #[cfg(windows)]
    #[test]
    fn windows_names_the_documents_folder() {
        let documents = documents_dir().expect("a Documents folder");
        assert!(documents.is_absolute(), "{}", documents.display());
    }

    /// Each platform's rule, asserted on every host: the resolvers take the environment as an
    /// argument, so all three are pure path arithmetic.
    ///
    /// Behaviour: presentation.settings.the-client-keeps-its-files-in-a-folder-of-its-own
    #[test]
    fn the_settings_directory_follows_the_platform_convention() {
        let user = abs("user");
        let roaming = abs("roaming");
        let xdg = abs("xdg");

        // Windows: `%APPDATA%\Dereth`, else the roaming folder under the profile.
        let env = env_of(&[("APPDATA", &roaming), ("USERPROFILE", &user)]);
        assert_eq!(
            windows_state_root(&env),
            Some(PathBuf::from(&roaming).join("Dereth"))
        );
        let env = env_of(&[("USERPROFILE", &user)]);
        assert_eq!(
            windows_state_root(&env),
            Some(
                PathBuf::from(&user)
                    .join("AppData")
                    .join("Roaming")
                    .join("Dereth")
            )
        );

        // macOS: Application Support, capitalised.
        let env = env_of(&[("HOME", &user)]);
        assert_eq!(
            macos_state_root(&env),
            Some(
                PathBuf::from(&user)
                    .join("Library")
                    .join("Application Support")
                    .join("Dereth")
            )
        );

        // XDG: `$XDG_CONFIG_HOME/dereth` when set and absolute, else `~/.config/dereth`.
        let env = env_of(&[("XDG_CONFIG_HOME", &xdg), ("HOME", &user)]);
        assert_eq!(
            xdg_state_root(&env),
            Some(PathBuf::from(&xdg).join("dereth"))
        );
        let env = env_of(&[("XDG_CONFIG_HOME", "relative/config"), ("HOME", &user)]);
        assert_eq!(
            xdg_state_root(&env),
            Some(PathBuf::from(&user).join(".config").join("dereth")),
            "a relative XDG_CONFIG_HOME is ignored"
        );

        // No home at all is no directory, rather than one relative to the working directory.
        let empty = env_of(&[]);
        assert_eq!(windows_state_root(&empty), None);
        assert_eq!(macos_state_root(&empty), None);
        assert_eq!(xdg_state_root(&empty), None);
        let env = env_of(&[("HOME", "relative")]);
        assert_eq!(macos_state_root(&env), None);

        // And this host's answer is the client's folder inside its own platform's root, unless the
        // environment running the test names a folder outright.
        if let Some(dir) =
            default_settings_dir(CLIENT_DIR_NAME).filter(|_| settings_dir_override().is_none())
        {
            assert_eq!(
                dir.file_name().and_then(|n| n.to_str()),
                Some(CLIENT_DIR_NAME)
            );
            assert!(dir.is_absolute(), "{} is not absolute", dir.display());
            let root = dir
                .parent()
                .and_then(Path::file_name)
                .and_then(|n| n.to_str());
            if cfg!(any(windows, target_os = "macos")) {
                assert_eq!(root, Some("Dereth"));
            } else {
                assert_eq!(root, Some("dereth"));
            }
        }
    }

    /// Only Windows has the original game's folder to copy from, because the original never ran
    /// anywhere else.
    #[test]
    fn only_windows_has_the_original_games_settings_directory() {
        #[cfg(windows)]
        assert_eq!(
            retail_settings_dir().and_then(|d| d.file_name().map(ToOwned::to_owned)),
            Some(OsString::from(RETAIL_SETTINGS_DIR_NAME))
        );
        #[cfg(not(windows))]
        assert_eq!(retail_settings_dir(), None);
    }

    /// A run given its settings folder outright copies nothing in from the original's; without
    /// it, Windows copies from `Documents\Asheron's Call`.
    #[test]
    fn a_settings_folder_given_outright_takes_nothing_from_the_originals() {
        let home = abs("home");
        let plain = env_of(&[("USERPROFILE", home.as_str())]);
        assert_eq!(
            import_source_in(&plain, true),
            Some(
                PathBuf::from(&home)
                    .join("Documents")
                    .join(RETAIL_SETTINGS_DIR_NAME)
            )
        );
        let given = env_of(&[("USERPROFILE", home.as_str()), (SETTINGS_DIR_ENV, "run")]);
        assert_eq!(import_source_in(&given, true), None);
        assert_eq!(import_source_in(&plain, false), None);
    }

    /// The preferences file is the settings directory's `UserPreferences.ini` -- unless the
    /// working directory has one, which is the original's first branch and the portable-install
    /// override.
    #[test]
    fn the_preferences_file_is_the_settings_directorys_unless_the_cwd_has_one() {
        let cwd_file = std::env::current_dir()
            .unwrap_or_default()
            .join(PREFERENCES_FILE_NAME);
        let actual = default_preferences_file(CLIENT_DIR_NAME);
        if let Some(dir) = settings_dir_override() {
            assert_eq!(
                actual,
                Some(dir.join(PREFERENCES_FILE_NAME)),
                "a named folder wins"
            );
        } else if cwd_file.exists() {
            assert_eq!(actual, Some(cwd_file), "a cwd UserPreferences.ini wins");
        } else {
            assert_eq!(
                actual,
                default_settings_dir(CLIENT_DIR_NAME).map(|d| d.join(PREFERENCES_FILE_NAME)),
                "otherwise the settings directory's"
            );
        }
    }

    /// Only the newest [`CRASH_LOGS_KEPT`] crash logs survive a start, oldest removed first, and
    /// nothing in the folder that is not one of the binary's crash logs is touched.
    ///
    /// Behaviour: none (tooling: how many diagnostic logs the client keeps).
    #[test]
    fn pruning_keeps_the_newest_twenty_crash_logs() {
        let scratch = Scratch::new("prune");
        let dir = &scratch.0;
        let base = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        for n in 0..25u64 {
            let path = dir.join(format!("dereth-client-{}.log", 1000 + n));
            put(&path, b"[START]");
            let f = std::fs::File::options()
                .write(true)
                .open(&path)
                .expect("opens");
            // The pid order is the reverse of the age order, so a name sort would keep the wrong
            // twenty.
            f.set_modified(base + std::time::Duration::from_secs(100 - n))
                .expect("a settable time");
        }
        put(&dir.join("notes.txt"), b"not a log");
        // Another product's log in the same folder is that product's to prune.
        put(&dir.join("other-product-1.log"), b"[START]");
        assert_eq!(CRASH_LOGS_KEPT, 20);
        assert_eq!(prune_crash_logs(dir, "dereth-client", CRASH_LOGS_KEPT), 5);
        let mut left: Vec<String> = std::fs::read_dir(dir)
            .expect("listed")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        let mut want: Vec<String> = (0..20u64)
            .map(|n| format!("dereth-client-{}.log", 1000 + n))
            .collect();
        want.push("notes.txt".to_owned());
        want.push("other-product-1.log".to_owned());
        want.sort();
        assert_eq!(
            left, want,
            "the five oldest went, and the other files stayed"
        );
        assert_eq!(
            prune_crash_logs(dir, "dereth-client", CRASH_LOGS_KEPT),
            0,
            "a second pass removes nothing"
        );
    }

    /// Write `bytes` at `path`, making its folder.
    fn put(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        std::fs::write(path, bytes).expect("writable");
    }

    /// A machine with no original game's folder is the ordinary case; it is not a failure and it
    /// makes nothing.
    #[test]
    fn a_copy_with_nothing_to_copy_is_not_a_failure() {
        let scratch = Scratch::new("none");
        let to = scratch.0.join("new");
        assert_eq!(
            copy_settings_dir(&scratch.0.join("absent"), &to).expect("not an error"),
            0
        );
        assert!(!to.exists(), "and it did not create the destination");
    }

    /// The original game's folder is copied, everything including subfolders, and **left exactly
    /// as it was found** -- a retail installation is still using it. Only while the new folder
    /// holds nothing.
    #[test]
    fn the_first_run_copy_of_the_originals_folder_copies_everything_and_takes_nothing() {
        let scratch = Scratch::new("copy");
        let (from, to) = (scratch.0.join("Asheron's Call"), scratch.0.join("client"));
        // This run's own crash log, written before the copy, does not count as settings.
        put(
            &to.join(CRASH_LOG_DIR_NAME).join("dereth-client-2.log"),
            b"new",
        );
        put(
            &from.join("UserPreferences.ini"),
            b"[Net]\r\nUserName=keep-me\r\n",
        );
        put(&from.join("acclient.keymap"), b"keymap");
        put(&from.join("shots").join("ScreenShot00000.png"), b"png");

        assert_eq!(copy_settings_dir(&from, &to).expect("the copy runs"), 3);
        assert!(to.join("UserPreferences.ini").is_file());
        assert!(
            to.join("acclient-modern.keymap").is_file() && !to.join("acclient.keymap").exists(),
            "the key map comes in as the modern interface's"
        );
        assert!(to.join("shots").join("ScreenShot00000.png").is_file());
        assert!(
            from.join("UserPreferences.ini").is_file(),
            "the source keeps its files"
        );
        assert_eq!(std::fs::read_dir(&from).expect("listed").count(), 3);

        put(
            &to.join("UserPreferences.ini"),
            b"[Net]\r\nUserName=mine\r\n",
        );
        assert_eq!(
            copy_settings_dir(&from, &to).expect("refused, not failed"),
            0
        );
        assert_eq!(
            std::fs::read(to.join("UserPreferences.ini")).expect("still there"),
            b"[Net]\r\nUserName=mine\r\n"
        );
    }

    /// The interface the player chose in the launcher before the client ever ran survives the
    /// first-run copy: the launcher's file, which names only the interface, does not stop the
    /// copy, and the original game's preferences come in with the choice in them. Once copied,
    /// the folder holds settings and nothing is copied again.
    ///
    /// Behaviour: none (the launcher's first-start interface question)
    #[test]
    fn the_first_run_copy_keeps_the_interface_chosen_in_the_launcher() {
        use dereth_client_contract::options::interface::{named_in, Interface};
        use dereth_client_contract::persist::preferences::UserPreferences;
        let named = |path: &Path| {
            let text = std::fs::read_to_string(path).expect("a preferences file");
            named_in(&UserPreferences::parse(&text).expect("parses"))
        };
        let scratch = Scratch::new("launcher-choice");
        let (from, to) = (scratch.0.join("Asheron's Call"), scratch.0.join("client"));
        put(
            &to.join(CRASH_LOG_DIR_NAME).join("dereth-client-2.log"),
            b"new",
        );
        put(
            &to.join(PREFERENCES_FILE_NAME),
            b"[UI]\r\nInterface=Classic\r\n",
        );
        let original = b"[Display]\r\nFullScreen=True\r\n[Net]\r\nUserName=keep-me\r\n";
        put(&from.join(PREFERENCES_FILE_NAME), original);
        put(&from.join("acclient.keymap"), b"keymap");

        assert_eq!(copy_settings_dir(&from, &to).expect("the copy runs"), 2);
        assert!(to.join("acclient-modern.keymap").is_file());
        assert_eq!(
            std::fs::read_to_string(to.join(PREFERENCES_FILE_NAME)).expect("copied"),
            "[Display]\r\nFullScreen=True\r\n[Net]\r\nUserName=keep-me\r\n[UI]\r\nInterface=Classic\r\n"
        );
        assert_eq!(
            named(&to.join(PREFERENCES_FILE_NAME)),
            Some(Interface::Classic)
        );
        assert_eq!(
            std::fs::read(from.join(PREFERENCES_FILE_NAME)).expect("still there"),
            original,
            "the original's file is left as it was"
        );
        assert_eq!(
            copy_settings_dir(&from, &to).expect("refused, not failed"),
            0,
            "the folder holds settings now"
        );

        // An original folder without a preferences file leaves the launcher's as it is.
        let scratch = Scratch::new("launcher-choice-alone");
        let (from, to) = (scratch.0.join("Asheron's Call"), scratch.0.join("client"));
        put(
            &to.join(PREFERENCES_FILE_NAME),
            b"[UI]\r\nInterface=Modern\r\n",
        );
        put(&from.join("acclient.keymap"), b"keymap");
        assert_eq!(copy_settings_dir(&from, &to).expect("the copy runs"), 1);
        assert_eq!(
            std::fs::read(to.join(PREFERENCES_FILE_NAME)).expect("kept"),
            b"[UI]\r\nInterface=Modern\r\n"
        );

        // A preferences file that says anything besides the interface is the player's settings.
        let scratch = Scratch::new("launcher-choice-more");
        let (from, to) = (scratch.0.join("Asheron's Call"), scratch.0.join("client"));
        put(
            &to.join(PREFERENCES_FILE_NAME),
            b"[UI]\r\nInterface=Modern\r\n[Display]\r\nFullScreen=False\r\n",
        );
        put(&from.join(PREFERENCES_FILE_NAME), original);
        assert_eq!(copy_settings_dir(&from, &to).expect("refused"), 0);
    }

    /// The first run's copy is what the run starts from: the original game's `FullScreen=True`
    /// and resolution reach the loaded configuration, not the defaults read before the copy.
    #[test]
    fn the_first_run_loads_the_settings_it_just_copied() {
        let root =
            std::env::temp_dir().join(format!("dereth-first-run-load-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let original = root.join("Asheron's Call");
        let settings = root.join("Dereth").join("client");
        std::fs::create_dir_all(&original).unwrap();
        std::fs::write(
            original.join(PREFERENCES_FILE_NAME),
            "[Display]
FullScreen=True
",
        )
        .unwrap();
        let prefs = settings.join(PREFERENCES_FILE_NAME);
        let (cfg, copied) = load_config(&[], &prefs, Some(&settings), Some(&original)).unwrap();
        assert!(matches!(copied, Some((_, _, Ok(1)))), "{copied:?}");
        assert!(
            cfg.display.full_screen,
            "the copied FullScreen=True was loaded"
        );
        assert_eq!(cfg.preferences_file, prefs);
        // A second run copies nothing and loads the same file.
        let (again, copied) = load_config(&[], &prefs, Some(&settings), Some(&original)).unwrap();
        assert!(matches!(copied, Some((_, _, Ok(0)))), "{copied:?}");
        assert!(again.display.full_screen);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A run that keeps the player's settings starts a player whose settings name no interface in
    /// the modern interface, as the retail client starts; a headless run that keeps none is a
    /// tool's, and names no new player's interface at all.
    ///
    /// Behaviour: none (this client's choice of the interface a client started on its own opens in)
    #[test]
    fn a_players_run_started_on_its_own_starts_a_new_player_in_the_modern_interface() {
        use dereth_client_contract::options::interface::{Interface, NEW_PLAYER_ON_ITS_OWN};
        let scratch = Scratch::new("new-player");
        let settings = scratch.0.join("client");
        let prefs = settings.join(PREFERENCES_FILE_NAME);
        let (cfg, _) = load_config(&[], &prefs, Some(&settings), None).unwrap();
        assert_eq!(cfg.new_player_interface, Some(NEW_PLAYER_ON_ITS_OWN));
        assert_eq!(NEW_PLAYER_ON_ITS_OWN, Interface::Modern);
        let (tool, _) =
            load_config(&["--headless".to_owned()], &prefs, Some(&settings), None).unwrap();
        // Unless the environment names a settings folder outright, which such a run then keeps.
        assert_eq!(
            tool.new_player_interface.is_some(),
            !tool.preferences_file.as_os_str().is_empty(),
            "only a run that keeps settings starts a player"
        );
    }
}
