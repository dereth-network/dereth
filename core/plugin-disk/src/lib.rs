//! Plugins' folders on disk, for the products that keep them: packages found under folders, stores
//! as files, each plugin's data folder, and the programs that connect as plugins through the
//! settings folder.
//!
//! The products that keep them are the desktop and headless clients and the retail client's host:
//! packages found under folders, each a folder or a zip ([`DirSource`]); each plugin's stores as
//! JSON files ([`DirStorage`]); and each plugin's data folder ([`DirFiles`]). With the `process`
//! feature, the programs that connect as plugins through the endpoint file in the settings folder
//! (`Sidecars`), and what the host tells each in its welcome (`host_facts`). Despite its name,
//! this crate is also where a host's attach point for plugins in their own process lives, behind
//! that feature.
//!
//! **Depends on** the plugin interface (`dereth-plugin-api`) and the plugin host
//! (`dereth-plugin-host`), and with the `process` feature the plugins in their own process
//! (`dereth-plugin-process`). **Used by** the desktop client (`dereth-client`), and through the
//! client SDK (`dereth-client-sdk`) by the headless client and the retail client's host.
//!
//! **Must never** open a socket or start a process of its own (those are
//! `dereth-plugin-process`'s), or reach the game: it reads and writes the player's folders.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use dereth_plugin_api::PluginId;
use dereth_plugin_host::package::{is_package_root, MANIFEST_FILE};
use dereth_plugin_host::{Package, PluginSource, PluginStorage};

#[cfg(not(target_arch = "wasm32"))]
mod publications;

/// The most files one package may hold before it is refused unread.
const MAX_FILES: usize = 2_000;

/// Every file of a package folder by `/`-separated relative path, with the newest modification
/// time among them. Hidden files and folders (a leading `.`) are skipped.
fn read_dir_package(dir: &Path) -> Result<(Package, Option<SystemTime>), String> {
    if !is_package_root(|f| dir.join(f).is_file()) {
        return Err(format!("{} has no {MANIFEST_FILE}", dir.display()));
    }
    let mut files = BTreeMap::new();
    let mut newest = None;
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let entries = std::fs::read_dir(dir.join(&rel)).map_err(|e| e.to_string())?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = rel.join(&name);
            let meta = entry.metadata().map_err(|e| e.to_string())?;
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() {
                if files.len() >= MAX_FILES {
                    return Err(format!(
                        "{} holds more than {MAX_FILES} files",
                        dir.display()
                    ));
                }
                newest = newest.max(meta.modified().ok());
                let bytes = std::fs::read(dir.join(&path)).map_err(|e| e.to_string())?;
                let key = path
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                files.insert(key, bytes);
            }
        }
    }
    Ok((
        Package {
            origin: dir.display().to_string(),
            files,
        },
        newest,
    ))
}

fn is_zip(p: &Path) -> bool {
    p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// A zip package file, with its modification time.
fn read_zip_package(file: &Path) -> Result<(Package, Option<SystemTime>), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let when = std::fs::metadata(file).and_then(|m| m.modified()).ok();
    let p = Package::from_zip(&file.display().to_string(), &bytes).map_err(|e| e.to_string())?;
    Ok((p, when))
}

/// Packages under folders: each root is a package itself (a folder or a zip), or holds packages
/// (folders and zips) one level down.
#[derive(Debug, Default)]
pub struct DirSource {
    pub roots: Vec<PathBuf>,
    /// Each package's newest file time when last read, by id.
    seen: BTreeMap<String, SystemTime>,
}

impl DirSource {
    #[must_use]
    pub fn new(mut roots: Vec<PathBuf>) -> Self {
        // A folder named twice is read once: its packages would otherwise be offered twice, and
        // the second of each refused as already loaded.
        let mut seen = std::collections::BTreeSet::new();
        roots.retain(|r| seen.insert(r.clone()));
        Self {
            roots,
            seen: BTreeMap::new(),
        }
    }

    /// The package folders and zip files: each root, or what it holds one level down.
    fn package_dirs(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for root in &self.roots {
            if is_package_root(|f| root.join(f).is_file()) || is_zip(root) {
                out.push(root.clone());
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
            out.extend(found);
        }
        out
    }

    fn read_all(&mut self) -> Vec<(Package, Option<SystemTime>)> {
        let mut out = Vec::new();
        for d in self.package_dirs() {
            let read = if is_zip(&d) {
                read_zip_package(&d)
            } else {
                read_dir_package(&d)
            };
            match read {
                Ok(p) => out.push(p),
                Err(e) => tracing::warn!("plugin package {e}"),
            }
        }
        out
    }
}

impl PluginSource for DirSource {
    fn list(&mut self) -> Vec<Package> {
        let all = self.read_all();
        for (p, t) in &all {
            if let (Ok(m), Some(t)) = (p.manifest(), t) {
                self.seen.insert(m.id.to_string(), *t);
            }
        }
        all.into_iter().map(|(p, _)| p).collect()
    }

    fn changed(&mut self) -> Vec<PluginId> {
        let mut out = Vec::new();
        for (p, t) in self.read_all() {
            let (Ok(m), Some(t)) = (p.manifest(), t) else {
                continue;
            };
            let before = self.seen.insert(m.id.to_string(), t);
            if before.is_some_and(|b| b != t) {
                out.push(m.id);
            }
        }
        out
    }
}

/// Stores as JSON files: `<root>/<plugin id>/<scope>.json`, a scope's `:` written as `_`.
#[derive(Debug, Clone)]
pub struct DirStorage {
    pub root: PathBuf,
}

impl DirStorage {
    fn path(&self, plugin: &str, scope: &str) -> PathBuf {
        let safe: String = scope
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.root.join(plugin).join(format!("{safe}.json"))
    }
}

impl PluginStorage for DirStorage {
    fn load(&mut self, plugin: &str, scope: &str) -> Option<String> {
        std::fs::read_to_string(self.path(plugin, scope)).ok()
    }

    fn save(&mut self, plugin: &str, scope: &str, text: &str) {
        let p = self.path(plugin, scope);
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&p, text) {
            tracing::warn!("plugin store {}: {e}", p.display());
        }
    }
}

/// Each plugin's data folder, `<root>/<plugin id>/`: the files the player puts there for it and
/// the files it saves. Paths stay inside the folder (the host checks them before they get here).
#[derive(Debug, Clone)]
pub struct DirFiles {
    pub root: PathBuf,
}

impl dereth_plugin_host::PluginFiles for DirFiles {
    fn fits_file_limit(&mut self, plugin: &str, path: &str, limit: usize) -> bool {
        // A status file can change every second. Count the folder only for a new path.
        self.root.join(plugin).join(path).is_file() || self.list(plugin).len() < limit
    }

    fn list(&mut self, plugin: &str) -> Vec<String> {
        let base = self.root.join(plugin);
        let mut out = Vec::new();
        let mut stack = vec![PathBuf::new()];
        while let Some(rel) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(base.join(&rel)) else {
                continue;
            };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let path = rel.join(&name);
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    stack.push(path);
                } else {
                    out.push(
                        path.components()
                            .map(|c| c.as_os_str().to_string_lossy().into_owned())
                            .collect::<Vec<_>>()
                            .join("/"),
                    );
                }
            }
        }
        out
    }

    fn read(&mut self, plugin: &str, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(plugin).join(path)).ok()
    }

    fn write(&mut self, plugin: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
        let p = self.root.join(plugin).join(path);
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, bytes).map_err(|e| format!("{}: {e}", p.display()))
    }

    fn append(&mut self, plugin: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
        use std::io::Write as _;
        let p = self.root.join(plugin).join(path);
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&p)
            .and_then(|mut f| f.write_all(bytes))
            .map_err(|e| format!("{}: {e}", p.display()))
    }
}

// A browser has no sockets and no processes.
#[cfg(all(feature = "process", not(target_arch = "wasm32")))]
mod sidecars;
#[cfg(all(feature = "process", not(target_arch = "wasm32")))]
pub use sidecars::{host_facts, Sidecars};

#[cfg(test)]
mod tests {
    use super::DirFiles;
    use dereth_plugin_host::PluginFiles;

    /// Behaviour: none (the disk host enforces the data folder's file limit).
    #[test]
    fn a_full_folder_allows_replacing_a_report_but_refuses_another_file() {
        let mut files = DirFiles {
            root: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        };
        // Use a read-only fixture already present in every checkout.
        assert!(files.fits_file_limit("src", "lib.rs", 1));
        assert!(!files.fits_file_limit("src", "new-report.json", 1));
    }
}
