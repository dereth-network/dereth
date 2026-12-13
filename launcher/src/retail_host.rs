//! Asheron's Call's retail client started with Dereth's plugin host in it, always, through
//! `dereth-retail-start`: with the player's plugins (the launcher's installs offered, as the
//! Dereth client is offered them) and the client fixes, even with no plugin enabled.
//!
//! - **Which client:** only acclient 00.00.11.6096, by its program's SHA-256, gets the host; any
//!   other starts plain, and the page says why ([`how`]).
//! - **The host library** is carried beside the launcher ([`host_library`]); without it, or when
//!   the start refuses, the client starts plain, and the page says so.
//! - **The settings folder** is the one the Dereth client keeps its plugins in, so the two clients
//!   share the plugins, what the player enabled, the stores, the data folders and the client
//!   fixes' file ([`dereth_launch::interface::settings_folder`]).
//! - **The fixes** are switched on the Library's Retail page, one checkbox each, written to that
//!   folder's `client-fixes.toml`; one never switched stays at the host's default ([`fixes`]).
//! - **Which build** of the library it is, read from the file, goes in the launcher's log as it
//!   starts and at each hosted start ([`describe`]). A development build warns, in its log and on
//!   the page, when its checkout's library was not built from the checkout's commit ([`stale`]):
//!   `cargo xtask run` builds it.

use std::path::{Path, PathBuf};

use dereth_retail_start::fixes::{Switches, FIXES};
use dereth_retail_start::settings::HostSettings;
use serde::Serialize;

/// How the retail client starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
    /// With the host library at this path in it.
    Hosted(PathBuf),
    /// Plain, as the page says why.
    Plain(String),
}

/// How the retail client at `exe` starts, with the host library `library` when the launcher has
/// one: hosted only when it is acclient 00.00.11.6096 by its SHA-256.
#[must_use]
pub fn how(exe: &Path, library: Option<&Path>) -> How {
    choose(dereth_retail_start::client::check(exe), library)
}

/// [`how`], from what the client's check found (`checked`).
fn choose(checked: Result<(), String>, library: Option<&Path>) -> How {
    match (checked, library) {
        (Err(why), _) => How::Plain(format!(
            "Retail started without Dereth's plugins and fixes: {why}."
        )),
        (Ok(()), None) => How::Plain(
            "Retail started without Dereth's plugins and fixes: the host library isn't beside the launcher."
                .to_owned(),
        ),
        (Ok(()), Some(l)) => How::Hosted(l.to_path_buf()),
    }
}

/// What the page says when the start refused (`why`) and the client started plain instead.
// Used on Windows: elsewhere the retail client is never started.
#[cfg_attr(not(windows), allow(dead_code))]
#[must_use]
pub fn refused(why: &str) -> String {
    format!("Retail started without Dereth's plugins and fixes: {why}")
}

/// What the page says when the host loaded but stayed off.
// Used on Windows: elsewhere the retail client is never started.
#[cfg_attr(not(windows), allow(dead_code))]
pub const STAYED_OFF: &str =
    "Retail started without Dereth's plugins and fixes: the host didn't start (its host.log says why).";

/// The host library this launcher carries: beside it, else in a development build that uses its
/// checkout's builds, the checkout's 32-bit Windows build of it.
pub fn host_library(here: &Path, checkout: bool) -> Option<PathBuf> {
    let beside = here.join(dereth_retail_start::HOST_LIBRARY);
    if beside.is_file() {
        return Some(beside);
    }
    let folders = if checkout {
        crate::components::build_folders(here)
    } else {
        Vec::new()
    };
    folders.into_iter().find_map(|d| {
        let profile = d.file_name()?;
        let p = d
            .parent()?
            .join("i686-pc-windows-msvc")
            .join(profile)
            .join(dereth_retail_start::HOST_LIBRARY);
        p.is_file().then_some(p)
    })
}

/// The host library at `path` as the launcher's log names it: where it is, and the commit it was
/// built from.
#[must_use]
pub fn describe(path: &Path) -> String {
    match build_in(path) {
        Ok(build) => format!("the retail host library {}, build {build}", path.display()),
        Err(why) => format!(
            "the retail host library {}, of no known build: {why}",
            path.display()
        ),
    }
}

/// The commit the host library at `path` was built from.
fn build_in(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    dereth_retail_start::pe::build_of(&bytes)
}

/// In a development build, why its checkout's host library at `path` is not the checkout's own
/// while the checkout is at commit `head`: retail would run another build of the host. `None`
/// when the library was built from `head`, or its build can't tell.
#[must_use]
pub fn stale(path: &Path, head: &str) -> Option<String> {
    stale_build(build_in(path).as_deref().map_err(String::as_str), head)
}

/// [`stale`], from the build the library names (`built`, or why it names none).
fn stale_build(built: Result<&str, &str>, head: &str) -> Option<String> {
    let rebuild = "`cargo xtask run` builds the checkout's.";
    match built {
        Ok("unknown") => None,
        Ok(b) if !b.is_empty() && head.starts_with(b) => None,
        Ok(b) => Some(format!(
            "The retail host library was built from {b}, not from this checkout's {}: retail runs that build of it. {rebuild}",
            &head[..head.len().min(12)]
        )),
        Err(_) => Some(format!(
            "The retail host library names no build, so it is older than this checkout: retail runs that old build of it. {rebuild}"
        )),
    }
}

/// The commit the checkout at `root` is at, as `git` says.
#[must_use]
pub fn head_of(root: &Path) -> Option<String> {
    let out = crate::spawn::command("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .ok()?;
    let head = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !head.is_empty()).then_some(head)
}

/// The settings the host is handed for a player's start: the settings folder, the launcher's
/// installed plugins, the era's place package, the world's status, and the server the client's
/// own arguments (`client_args`) name.
#[must_use]
pub fn settings(
    folder: Option<PathBuf>,
    offered: Vec<PathBuf>,
    nav_hints: Option<PathBuf>,
    world_status: Option<String>,
    client_args: &[String],
) -> HostSettings {
    HostSettings {
        settings_folder: folder,
        offered,
        nav_hints,
        world_status,
        server: dereth_retail_start::settings::server_of(client_args),
        ..HostSettings::default()
    }
}

/// One client fix as the Retail page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FixView {
    pub name: &'static str,
    pub label: &'static str,
    pub on: bool,
}

/// The Retail page's fixes: whether the chosen client gets them, why not when it doesn't, and each
/// fix with its checkbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FixesView {
    /// The chosen retail client is acclient 00.00.11.6096.
    pub hosted: bool,
    pub fixes: Vec<FixView>,
}

/// The fixes as the player's file in `folder` switches them, each at the host's default until
/// switched; `hosted` whether the chosen client gets them.
#[must_use]
pub fn fixes(folder: &Path, hosted: bool) -> FixesView {
    let (switches, _) = Switches::read_in(folder);
    FixesView {
        hosted,
        fixes: FIXES
            .iter()
            .map(|f| FixView {
                name: f.name,
                label: f.label,
                on: switches.is_on(f.name),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the desktop launcher: the retail client started with Dereth's host, or plain, and the fixes' checkboxes).

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "dereth-launcher-retail-host-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A development build's host library built from the checkout's commit is its own; one built
    /// from another commit is said to be another build, and one that names no build (built before
    /// libraries named theirs) an older one, each with how to build the checkout's; one whose build
    /// could not tell is let be.
    #[test]
    fn a_checkouts_host_library_built_from_another_commit_is_warned_of() {
        let head = "396f45369e2a7b1c0d9e8f7a6b5c4d3e2f1a0b9c";
        assert_eq!(stale_build(Ok("396f45369e2a"), head), None);
        assert_eq!(stale_build(Ok("unknown"), head), None);
        let older = stale_build(Ok("0f6d54635953"), head).expect("older");
        assert_eq!(
            older,
            "The retail host library was built from 0f6d54635953, not from this checkout's \
             396f45369e2a: retail runs that build of it. `cargo xtask run` builds the checkout's."
        );
        let none = stale_build(Err("the program exports no build"), head).expect("older");
        assert!(
            none.starts_with("The retail host library names no build"),
            "{none}"
        );
        assert!(stale_build(Ok(""), head).is_some());
    }

    /// A development launcher in its checkout's target finds the checkout's 32-bit Windows build
    /// of the library, where `cargo xtask build` puts it; a release looks only beside itself.
    #[test]
    fn a_development_launcher_finds_its_checkouts_build_of_the_library() {
        let ws = scratch("checkout");
        std::fs::write(ws.join("Cargo.toml"), "").unwrap();
        std::fs::create_dir_all(ws.join("dereth/client")).unwrap();
        std::fs::write(ws.join("dereth/client/Cargo.toml"), "").unwrap();
        let here = ws.join("launcher/target/release");
        std::fs::create_dir_all(&here).unwrap();
        let built = ws.join("target/i686-pc-windows-msvc/release");
        std::fs::create_dir_all(&built).unwrap();
        let lib = built.join(dereth_retail_start::HOST_LIBRARY);
        std::fs::write(&lib, b"a library").unwrap();
        assert_eq!(host_library(&here, true), Some(lib));
        assert_eq!(host_library(&here, false), None);
        assert_eq!(crate::components::checkout_of(&here), Some(ws.as_path()));
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// The log names the library by its path and its build, or says it names none.
    #[test]
    fn the_log_names_the_host_library_by_its_path_and_build() {
        let d = scratch("describe");
        let lib = d.join("dereth_plugin_host_retail.dll");
        std::fs::write(&lib, b"not a library").unwrap();
        let said = describe(&lib);
        assert!(
            said.starts_with(&format!(
                "the retail host library {}, of no known build: not a Windows program",
                lib.display()
            )),
            "{said}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The client the host is for is the one the launcher knows as acclient 00.00.11.6096.
    #[test]
    fn the_hosts_client_is_the_launchers_6096() {
        let b = dereth_launch::install::known_build_by_id("acclient-6096").unwrap();
        assert_eq!(dereth_retail_start::client::SHA256, b.exe_sha256);
    }

    /// acclient 00.00.11.6096 with the host library carried starts hosted; any other client
    /// starts plain with "not acclient 00.00.11.6096" said, and so does 6096 without the library.
    #[test]
    fn only_6096_with_the_library_starts_hosted_and_any_other_says_why() {
        let lib = PathBuf::from("dereth_plugin_host_retail.dll");
        assert_eq!(choose(Ok(()), Some(&lib)), How::Hosted(lib.clone()));
        let other = choose(Err("not acclient 00.00.11.6096".into()), Some(&lib));
        assert_eq!(
            other,
            How::Plain(
                "Retail started without Dereth's plugins and fixes: not acclient 00.00.11.6096."
                    .into()
            )
        );
        assert!(matches!(choose(Ok(()), None), How::Plain(w) if w.contains("host library")));
        assert_eq!(
            refused("the client did not start"),
            "Retail started without Dereth's plugins and fixes: the client did not start"
        );
        // A real file that isn't 6096 is checked by its SHA-256, whatever it is called.
        let d = scratch("other");
        let exe = d.join("acclient.exe");
        std::fs::write(&exe, b"MZ another acclient").unwrap();
        assert!(
            matches!(how(&exe, Some(&lib)), How::Plain(w) if w.contains("not acclient 00.00.11.6096"))
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A player's start hands the host the Dereth client's settings folder, the launcher's
    /// installed plugins to offer, the era's places, the world's status and the server its own
    /// arguments name; nothing of a test's.
    #[test]
    fn a_players_start_hands_the_host_the_shared_folder_and_the_launchers_plugins() {
        let folder = Some(PathBuf::from("/home/p/.config/dereth/client"));
        let args: Vec<String> = ["-a", "me", "-v", "secret", "-h", "play.example:9000"]
            .map(String::from)
            .to_vec();
        let s = settings(
            folder.clone(),
            vec![PathBuf::from("/plugins/radar")],
            Some(PathBuf::from("/places/eor")),
            Some("https://play.example/status".into()),
            &args,
        );
        assert_eq!(s.settings_folder, folder);
        assert_eq!(s.offered, [PathBuf::from("/plugins/radar")]);
        assert_eq!(s.server.as_deref(), Some("play.example:9000"));
        assert!(!s.test && s.plugins.is_empty() && s.fixes.is_empty());
        assert!(
            !s.to_text().contains("secret"),
            "the password never reaches the host"
        );
    }

    /// The Retail page's checkboxes start at the host's defaults, every fix on but closing on a
    /// lost server, and a box changed is written to the settings folder's file, where it reads
    /// back as the host reads it.
    #[test]
    fn the_fixes_checkboxes_start_at_the_defaults_and_write_the_players_file() {
        let d = scratch("fixes");
        let view = fixes(&d, true);
        assert!(view.hosted);
        assert_eq!(view.fixes.len(), FIXES.len());
        for f in &view.fixes {
            assert_eq!(f.on, f.name != "close-on-disconnect", "{}", f.name);
        }
        dereth_retail_start::fixes::switch_in(&d, "view-fit", false).unwrap();
        dereth_retail_start::fixes::switch_in(&d, "close-on-disconnect", true).unwrap();
        let view = fixes(&d, true);
        let on = |n: &str| view.fixes.iter().find(|f| f.name == n).unwrap().on;
        assert!(!on("view-fit") && on("close-on-disconnect") && on("palette-leak"));
        assert!(d.join(dereth_retail_start::fixes::FILE).is_file());
        let _ = std::fs::remove_dir_all(&d);
    }
}
