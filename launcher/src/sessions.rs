//! The Dereth clients running on this computer, for the page: who plays where and how they do, and
//! what the page asks of one.
//!
//! Every client keeps an entry in its settings folder's `sessions`, or the folder that
//! `DERETH_SESSIONS_DIR` names: `<key>.json` says how it is,
//! `<key>.lock` is held locked while it runs, and a file named for what is asked (`<key>.watch`)
//! is taken by it. In `last` it says how each account was last seen, which stays when it ends.
//! `dereth/client/src/sessions.rs` has the whole of it.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dereth_launch::folders::System;

/// What the page may ask of a session.
const ASKS: [&str; 5] = ["attach", "watch", "front", "detach", "quit"];

fn folder() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name);
    if let Some(named) = var("DERETH_SESSIONS_DIR").filter(|v| !v.is_empty()) {
        return Some(named.into());
    }
    dereth_launch::interface::settings_folder(System::HOST, &var, None).map(|d| d.join("sessions"))
}

/// The files a session has, its lock last.
const KINDS: [&str; 10] = [
    "json", "attach", "watch", "front", "detach", "quit", "say", "look", "chat", "lock",
];

/// The file `kind` of the running session `key`, which is a process and perhaps a number in it.
/// Nothing is left for one that has ended: another program may be given its process number.
fn file(dir: &Path, key: &str, kind: &str) -> Result<PathBuf, String> {
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return Err("No such session.".into());
    }
    if !held(&dir.join(format!("{key}.lock"))) {
        return Err("That game has ended.".into());
    }
    Ok(dir.join(format!("{key}.{kind}")))
}

/// Whether the client whose lock is the file `lock` still runs.
fn held(lock: &Path) -> bool {
    File::open(lock).is_ok_and(|f| matches!(f.try_lock(), Err(TryLockError::WouldBlock)))
}

fn sessions_folder() -> Result<PathBuf, String> {
    Ok(folder().ok_or("There is no settings folder.")?)
}

/// The sessions running, and how each account was last seen when none is.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Sessions {
    pub running: Vec<serde_json::Value>,
    pub last: Vec<serde_json::Value>,
}

/// What the page shows of the sessions, a few times a second while it shows them.
#[tauri::command(async)]
pub fn sessions_now() -> Sessions {
    Sessions {
        running: folder().map(|d| running(&d)).unwrap_or_default(),
        last: last_seen().into_iter().map(|(_, seen)| seen).collect(),
    }
}

/// How each account was last seen, with the file that says so.
fn last_seen() -> Vec<(PathBuf, serde_json::Value)> {
    folder()
        .and_then(|d| std::fs::read_dir(d.join("last")).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .filter_map(|p| {
            let seen = serde_json::from_str(&std::fs::read_to_string(&p).ok()?).ok()?;
            Some((p, seen))
        })
        .collect()
}

/// Forget how accounts were last seen: `account` on `server`, or with none named every one.
#[tauri::command(async)]
pub fn forget_last_seen(account: Option<String>, server: Option<String>) {
    let is = |seen: &serde_json::Value, key: &str, wanted: &Option<String>| {
        let said = seen[key].as_str().unwrap_or_default();
        wanted.as_ref().is_none_or(|w| said.eq_ignore_ascii_case(w))
    };
    for (file, seen) in last_seen() {
        if is(&seen, "account", &account) && is(&seen, "server", &server) {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// The sessions running, by name, each as its client says it is. What a client that was killed left
/// behind, its chat among it, is removed.
pub fn running(dir: &Path) -> Vec<serde_json::Value> {
    let mut found: Vec<serde_json::Value> = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        if held(&path.with_extension("lock")) {
            let said = std::fs::read_to_string(&path).ok();
            found.extend(said.and_then(|t| serde_json::from_str(&t).ok()));
        } else {
            for kind in KINDS {
                let _ = std::fs::remove_file(path.with_extension(kind));
            }
        }
    }
    let name = |s: &serde_json::Value| s["character"].as_str().unwrap_or_default().to_owned();
    found.sort_by_key(name);
    found
}

/// Wait until the client has taken `file`.
fn taken(file: &std::path::Path) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(5);
    while file.exists() {
        if Instant::now() > until {
            let _ = std::fs::remove_file(file);
            return Err("The character's client does not answer.".into());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    Ok(())
}

/// Let the client `pid` bring the window it opens to the front.
#[cfg(windows)]
fn allow_front(pid: u32) {
    // SAFETY: the call takes a number and answers whether it was allowed.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid);
    }
}
#[cfg(not(windows))]
fn allow_front(_pid: u32) {}

/// Ask `ask` of the session `key`.
#[tauri::command(async)]
pub fn session_ask(key: String, ask: String) -> Result<(), String> {
    if !ASKS.contains(&ask.as_str()) {
        return Err("A session can't be asked that.".into());
    }
    let file = file(&sessions_folder()?, &key, &ask)?;
    if let Some(pid) = key.split('-').next().and_then(|p| p.parse().ok()) {
        allow_front(pid);
    }
    File::create(&file).map_err(|e| e.to_string())?;
    taken(&file)
}

/// Have each of the characters `keys` say `text`: a line of chat or a command.
#[tauri::command(async)]
pub fn session_say(keys: Vec<String>, text: String) -> Result<(), String> {
    let dir = sessions_folder()?;
    for key in &keys {
        let file = file(&dir, key, "say")?;
        taken(&file)?;
        let part = file.with_extension("say-launcher");
        std::fs::write(&part, &text)
            .and_then(|()| std::fs::rename(&part, &file))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The latest chat of the session `key`, each line with its kind. Asking keeps the client writing
/// it for a while; `None` until the client has.
#[tauri::command(async)]
pub fn session_chat(key: String) -> Result<Option<Vec<serde_json::Value>>, String> {
    // With something in it: writing nothing to an empty file leaves its time as it was.
    let dir = sessions_folder()?;
    std::fs::write(file(&dir, &key, "look")?, "look").map_err(|e| e.to_string())?;
    let Ok(text) = std::fs::read_to_string(file(&dir, &key, "chat")?) else {
        return Ok(None);
    };
    Ok(Some(
        text.lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_that_ended_is_not_listed_or_written_to_and_what_it_left_goes() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let put = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        put("10.json", r#"{"key":"10","character":"Ann"}"#);
        let lock = File::create(dir.join("10.lock")).unwrap();
        lock.try_lock().unwrap();
        for (name, text) in [
            ("11.json", r#"{"key":"11","character":"Bo"}"#),
            ("11.lock", ""),
            ("11.chat", "a whisper"),
            ("11.say", "/quit"),
        ] {
            put(name, text);
        }
        assert!(file(dir, "10", "say").is_ok());
        assert!(file(dir, "11", "say").is_err());
        assert!(file(dir, "../10", "say").is_err());
        let names: Vec<_> = running(dir)
            .iter()
            .map(|s| s["character"].clone())
            .collect();
        assert_eq!(names, ["Ann"]);
        let left: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("11."))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        drop(lock);
        assert!(running(dir).is_empty());
    }
}
