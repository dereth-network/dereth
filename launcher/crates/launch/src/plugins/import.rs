//! Importing the player's files a plugin declares (`[[import]]`) into the plugin's data folder:
//! the folder they are in, the copy, and what the page offers. Files are copied, never moved,
//! linked or deleted, and a file already there is replaced only by a newer one.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use dereth_plugin_api::Import;
use serde::{Deserialize, Serialize};

/// The most files one import copies or looks at; past them it stops and says so.
pub const MAX_FILES: usize = 20_000;

/// The folder each plugin's data folder is in, inside the client's settings folder.
pub const DATA_DIR: &str = "plugin-data";

/// An import as the launcher keeps it with an installed plugin's release: what its manifest said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportRecord {
    pub name: String,
    pub from: Vec<String>,
    pub into: String,
    #[serde(default)]
    pub kinds: Vec<String>,
}

impl ImportRecord {
    /// The manifest's `import`.
    #[must_use]
    pub fn of(i: &Import) -> Self {
        Self {
            name: i.name.clone(),
            from: i.from.clone(),
            into: i.into.clone(),
            kinds: i.kinds.clone(),
        }
    }

    /// The first of its folders that exists, as `var` reads the environment.
    #[must_use]
    pub fn found(&self, var: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
        self.from
            .iter()
            .filter_map(|f| expand(f, var))
            .find(|p| p.is_dir())
    }
}

/// An import the page offers on a plugin's row: its place among the plugin's imports, its name,
/// and the folder its files would come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportView {
    pub index: usize,
    pub name: String,
    pub from: String,
}

/// The imports of `records` whose folder exists, as the page offers them.
#[must_use]
pub fn offered(
    records: &[ImportRecord],
    var: &dyn Fn(&str) -> Option<OsString>,
) -> Vec<ImportView> {
    records
        .iter()
        .enumerate()
        .filter_map(|(index, r)| {
            r.found(var).map(|from| ImportView {
                index,
                name: r.name.clone(),
                from: from.display().to_string(),
            })
        })
        .collect()
}

/// The folder `from` names, with `%APPDATA%`, `%LOCALAPPDATA%` or `~` at its start read from the
/// environment `var` reads (`~`: `USERPROFILE`, else `HOME`). `None` when the variable is not
/// set, or the result is not an absolute path.
#[must_use]
pub fn expand(from: &str, var: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if from.split(['/', '\\']).any(|c| c == "..") {
        return None;
    }
    let (root, rest) = if let Some(rest) = from.strip_prefix("%APPDATA%") {
        (var("APPDATA")?, rest)
    } else if let Some(rest) = from.strip_prefix("%LOCALAPPDATA%") {
        (var("LOCALAPPDATA")?, rest)
    } else if let Some(rest) = from.strip_prefix('~') {
        (var("USERPROFILE").or_else(|| var("HOME"))?, rest)
    } else {
        return Some(PathBuf::from(from)).filter(|p| p.is_absolute());
    };
    let mut path = PathBuf::from(root);
    for part in rest.split(['/', '\\']).filter(|p| !p.is_empty()) {
        path.push(part);
    }
    Some(path).filter(|p| p.is_absolute())
}

/// What an import did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Copied {
    /// Files copied: new ones, and newer ones over older copies.
    pub copied: usize,
    /// Files left as they were: the copy already there is as new or newer.
    pub skipped: usize,
}

impl Copied {
    /// What the page says of it, for the import named `name`.
    #[must_use]
    pub fn said(&self, name: &str) -> String {
        let files = |n: usize| {
            if n == 1 {
                "1 file".to_owned()
            } else {
                format!("{n} files")
            }
        };
        match (self.copied, self.skipped) {
            (0, 0) => format!("{name}: nothing to import."),
            (c, 0) => format!("{name}: copied {}.", files(c)),
            (0, s) => format!("{name}: nothing new; {} already up to date.", files(s)),
            (c, s) => format!(
                "{name}: copied {}; {} already up to date.",
                files(c),
                files(s)
            ),
        }
    }
}

/// Copy the files of the folder `from`, and of the folders in it, of the `kinds` (extensions,
/// lower-case; every kind when empty) into the folder `into`, keeping their places. A file
/// already there is replaced only when the one in `from` is newer, and the copy keeps that time.
/// Links are not followed, and a name starting with a dot is passed over, as the plugin would not
/// see it.
///
/// # Errors
/// `from` could not be read, a file could not be written, or more than [`MAX_FILES`] files.
pub fn copy(from: &Path, into: &Path, kinds: &[String]) -> Result<Copied, String> {
    let mut done = Copied::default();
    let mut seen = 0usize;
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let dir = from.join(&rel);
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for e in entries.flatten() {
            let name = e.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(kind) = e.file_type() else { continue };
            let path = rel.join(&name);
            if kind.is_dir() {
                stack.push(path);
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let wanted = kinds.is_empty()
                || Path::new(&name)
                    .extension()
                    .is_some_and(|x| kinds.iter().any(|k| x.eq_ignore_ascii_case(k.as_str())));
            if !wanted {
                continue;
            }
            seen += 1;
            if seen > MAX_FILES {
                return Err(format!(
                    "{} holds more than {MAX_FILES} files to import",
                    from.display()
                ));
            }
            if copy_one(&from.join(&path), &into.join(&path))? {
                done.copied += 1;
            } else {
                done.skipped += 1;
            }
        }
    }
    Ok(done)
}

/// Copy `src` to `dst` unless `dst` is as new; whether it was copied.
fn copy_one(src: &Path, dst: &Path) -> Result<bool, String> {
    let at = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let made = std::fs::metadata(src)
        .and_then(|m| m.modified())
        .map_err(|e| at(src, e))?;
    match std::fs::symlink_metadata(dst) {
        Ok(m) if m.file_type().is_symlink() || m.is_dir() => {
            return Err(format!("{} is in the way", dst.display()));
        }
        Ok(m) if m.modified().is_ok_and(|there| there >= made) => return Ok(false),
        _ => {}
    }
    if let Some(dir) = dst.parent() {
        std::fs::create_dir_all(dir).map_err(|e| at(dir, e))?;
    }
    std::fs::copy(src, dst).map_err(|e| at(dst, e))?;
    std::fs::File::options()
        .write(true)
        .open(dst)
        .and_then(|f| f.set_modified(made))
        .map_err(|e| at(dst, e))?;
    Ok(true)
}

/// Plugin `id`'s data folder in the client's settings folder `settings`.
#[must_use]
pub fn data_folder(settings: &Path, id: &str) -> PathBuf {
    settings.join(DATA_DIR).join(id)
}

/// Run `import` for plugin `id`: its files copied from the first of its folders that exists into
/// its folder in the plugin's data folder, in the client's settings folder `settings`.
///
/// # Errors
/// None of its folders is there, or the copy failed; in words for the page.
pub fn run(
    import: &ImportRecord,
    id: &str,
    settings: &Path,
    var: &dyn Fn(&str) -> Option<OsString>,
) -> Result<String, String> {
    let from = import
        .found(var)
        .ok_or_else(|| format!("{}: none of its folders is on this computer.", import.name))?;
    if !dereth_plugin_api::manifest::is_package_path(&import.into) {
        return Err(format!(
            "{}: it names no folder to import into.",
            import.name
        ));
    }
    let into = data_folder(settings, id).join(&import.into);
    copy(&from, &into, &import.kinds).map(|c| c.said(&import.name))
}

#[cfg(test)]
mod tests;
