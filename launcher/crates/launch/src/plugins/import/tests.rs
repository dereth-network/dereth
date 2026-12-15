//! Behaviour: none (the launcher's own plumbing for a plugin's imports; the row is anchored on the
//! tests that state it).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::{copy, expand, offered, run, Copied, ImportRecord};

/// A folder of its own for each test, removed when it ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let d =
            std::env::temp_dir().join(format!("dereth-launch-import-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("a folder");
        Self(d)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A fixed time, `secs` after one in 2020: the tests set every file's time, never read a clock.
fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000 + secs)
}

fn write(path: &Path, text: &str, when: SystemTime) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
    std::fs::write(path, text).expect("written");
    std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|f| f.set_modified(when))
        .expect("its time");
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn no_env(_: &str) -> Option<OsString> {
    None
}

/// Behaviour: plugins.packages.a-plugin-imports-the-players-files-it-declares-at-their-word
#[test]
fn an_import_copies_the_declared_kinds_and_replaces_only_an_older_copy() {
    let dir = Scratch::new("copy");
    let from = dir.0.join("tool");
    let into = dir.0.join("data/profiles");
    write(&from.join("a.json"), "a1", at(10));
    write(&from.join("Nested/b.JSON"), "b1", at(10));
    write(&from.join("notes.txt"), "not asked for", at(10));
    write(&from.join(".hidden.json"), "hidden", at(10));
    let kinds = vec!["json".to_owned()];
    assert_eq!(
        copy(&from, &into, &kinds),
        Ok(Copied {
            copied: 2,
            skipped: 0
        })
    );
    assert_eq!(read(&into.join("a.json")), "a1");
    assert_eq!(read(&into.join("Nested/b.JSON")), "b1");
    assert!(!into.join("notes.txt").exists() && !into.join(".hidden.json").exists());
    // The player's own files are where they were, as they were.
    assert_eq!(read(&from.join("a.json")), "a1");
    assert_eq!(read(&from.join("notes.txt")), "not asked for");
    // Again: nothing newer, nothing copied.
    assert_eq!(
        copy(&from, &into, &kinds),
        Ok(Copied {
            copied: 0,
            skipped: 2
        })
    );
    // A newer file replaces the older copy; a copy the plugin changed since is newer, and kept.
    write(&from.join("a.json"), "a2", at(20));
    write(&into.join("Nested/b.JSON"), "b changed here", at(30));
    assert_eq!(
        copy(&from, &into, &kinds),
        Ok(Copied {
            copied: 1,
            skipped: 1
        })
    );
    assert_eq!(read(&into.join("a.json")), "a2");
    assert_eq!(read(&into.join("Nested/b.JSON")), "b changed here");
    // Every kind when it names none.
    assert_eq!(copy(&from, &into, &[]).map(|c| c.copied), Ok(1));
    assert_eq!(read(&into.join("notes.txt")), "not asked for");
}

/// Behaviour: plugins.packages.a-plugin-imports-the-players-files-it-declares-at-their-word
#[test]
fn an_imports_folder_is_read_from_the_environment_and_never_climbs_out() {
    let home = std::env::temp_dir().join("home-of-test");
    let var = |name: &str| match name {
        "APPDATA" | "LOCALAPPDATA" | "HOME" => Some(home.clone().into_os_string()),
        _ => None,
    };
    assert_eq!(
        expand("%APPDATA%\\Tool\\profiles", &var),
        Some(home.join("Tool").join("profiles"))
    );
    assert_eq!(expand("%LOCALAPPDATA%/Tool", &var), Some(home.join("Tool")));
    assert_eq!(expand("~/.tool", &var), Some(home.join(".tool")));
    assert_eq!(expand("~", &var), Some(home.clone()));
    assert_eq!(expand("~/../other", &var), None);
    assert_eq!(expand("tool/profiles", &var), None);
    assert_eq!(expand("%APPDATA%/Tool", &no_env), None, "no such variable");
    let absolute = home.join("x").display().to_string();
    assert_eq!(expand(&absolute, &no_env), Some(home.join("x")));
}

/// Behaviour: plugins.packages.a-plugin-imports-the-players-files-it-declares-at-their-word
#[test]
fn an_import_is_offered_only_where_its_folder_is_and_lands_in_the_plugins_data_folder() {
    let dir = Scratch::new("run");
    let there = dir.0.join("second");
    write(&there.join("loot.utl"), "rules", at(10));
    let import = ImportRecord {
        name: "Loot profiles".into(),
        from: vec![
            dir.0.join("first").display().to_string(),
            there.display().to_string(),
        ],
        into: "loot".into(),
        kinds: vec!["utl".into()],
    };
    let missing = ImportRecord {
        name: "Elsewhere".into(),
        from: vec![dir.0.join("nowhere").display().to_string()],
        ..import.clone()
    };
    let offers = offered(&[missing.clone(), import.clone()], &no_env);
    assert_eq!(offers.len(), 1);
    assert_eq!(
        (offers[0].index, offers[0].name.as_str()),
        (1, "Loot profiles")
    );
    assert_eq!(offers[0].from, there.display().to_string());
    let settings = dir.0.join("settings");
    let said = run(&import, "org.example.loot", &settings, &no_env).expect("imported");
    assert_eq!(said, "Loot profiles: copied 1 file.");
    assert_eq!(
        read(&settings.join("plugin-data/org.example.loot/loot/loot.utl")),
        "rules"
    );
    assert!(run(&missing, "org.example.loot", &settings, &no_env).is_err());
}

/// Behaviour: plugins.packages.a-plugin-imports-the-players-files-it-declares-at-their-word
#[cfg(unix)]
#[test]
fn an_import_follows_no_link_and_writes_through_none() {
    let dir = Scratch::new("links");
    let from = dir.0.join("tool");
    let into = dir.0.join("data");
    write(&dir.0.join("secret.json"), "secret", at(10));
    write(&from.join("own.json"), "own", at(10));
    std::os::unix::fs::symlink(dir.0.join("secret.json"), from.join("link.json")).expect("a link");
    assert_eq!(copy(&from, &into, &[]).map(|c| c.copied), Ok(1));
    assert!(!into.join("link.json").exists());
    // A link in the way of a copy is not written through.
    write(&from.join("other.json"), "other", at(10));
    std::os::unix::fs::symlink(dir.0.join("secret.json"), into.join("other.json")).expect("a link");
    assert!(copy(&from, &into, &[]).is_err());
    assert_eq!(read(&dir.0.join("secret.json")), "secret");
}

#[test]
fn what_an_import_did_is_said_plainly() {
    let c = |copied, skipped| Copied { copied, skipped }.said("Profiles");
    assert_eq!(c(0, 0), "Profiles: nothing to import.");
    assert_eq!(c(3, 0), "Profiles: copied 3 files.");
    assert_eq!(c(0, 1), "Profiles: nothing new; 1 file already up to date.");
    assert_eq!(
        c(1, 2),
        "Profiles: copied 1 file; 2 files already up to date."
    );
}
