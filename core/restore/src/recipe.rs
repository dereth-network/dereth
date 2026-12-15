//! A month's restore as a world's release carries it, and its build: the recipe, read from its
//! JSON, built into an overlay folder from the base pair's files and the captures it names.
//!
//! The recipe is an object of each data file it restores (`portal`, `cell`), each
//! `{ "base": <the base pair's file's iteration>, "steps": [...] }`, a step one of
//! `{ "whole": <capture>, "removes": <bool> }`, `{ "partial": <capture> }`, `{ "adds": <capture> }`,
//! `{ "up_to": <iteration>, "held": [<capture>, ...] }` and
//! `{ "records": [<record id>, ...], "from": <capture> }`, each capture by its id in the archive's
//! list of captures. A world's `restore.toml` has the same shape.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dereth_dat::overlay::OverlayDir;
use dereth_dat::{DatFile, ModernDat};
use serde_json::Value;

use crate::Composer;

/// The data files a recipe restores, by name.
pub const FILES: &[&str] = &["portal", "cell"];

/// A month's restore: each data file it restores, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recipe {
    pub files: BTreeMap<String, FileRecipe>,
}

/// How one data file is built: from the base pair's file of iteration `base`, by its steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRecipe {
    pub base: u32,
    pub steps: Vec<Step>,
}

/// One step, naming captures by their ids ([`Composer`] says what each does).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Whole { capture: String, removes: bool },
    Partial(String),
    Adds(String),
    UpTo { iteration: u32, held: Vec<String> },
    Records { ids: Vec<u32>, from: String },
}

impl Step {
    /// The captures it names.
    #[must_use]
    pub fn captures(&self) -> Vec<&str> {
        match self {
            Self::Whole { capture, .. } | Self::Partial(capture) | Self::Adds(capture) => {
                vec![capture.as_str()]
            }
            Self::UpTo { held, .. } => held.iter().map(String::as_str).collect(),
            Self::Records { from, .. } => vec![from.as_str()],
        }
    }
}

/// Why a recipe could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// A file it needs is not to hand: the base pair's file of an iteration, or a capture.
    Missing(String),
    /// A file to hand would not read or build, or the overlay would not write.
    Failed(String),
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(s) | Self::Failed(s) => f.write_str(s),
        }
    }
}

impl Recipe {
    /// A recipe read from its JSON.
    ///
    /// # Errors
    /// JSON of another shape, said in words.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let files = v
            .as_object()
            .ok_or("a restore is an object of data files")?;
        let mut out = BTreeMap::new();
        for (name, f) in files {
            if !FILES.contains(&name.as_str()) {
                return Err(format!("{name} is no data file a restore builds"));
            }
            let base = f["base"]
                .as_u64()
                .and_then(|b| u32::try_from(b).ok())
                .ok_or_else(|| format!("{name}: no base"))?;
            let steps = f["steps"]
                .as_array()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("{name}: no steps"))?;
            let id = |v: &Value| {
                v.as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{name}: a step names no capture"))
            };
            let mut parsed = Vec::new();
            for s in steps {
                parsed.push(if !s["whole"].is_null() {
                    Step::Whole {
                        capture: id(&s["whole"])?,
                        removes: s["removes"].as_bool().unwrap_or(false),
                    }
                } else if !s["partial"].is_null() {
                    Step::Partial(id(&s["partial"])?)
                } else if !s["adds"].is_null() {
                    Step::Adds(id(&s["adds"])?)
                } else if let Some(i) = s["up_to"].as_u64().and_then(|i| u32::try_from(i).ok()) {
                    Step::UpTo {
                        iteration: i,
                        held: s["held"]
                            .as_array()
                            .map(|h| h.iter().map(id).collect::<Result<_, _>>())
                            .transpose()?
                            .unwrap_or_default(),
                    }
                } else if let Some(ids) = s["records"].as_array() {
                    let ids = ids
                        .iter()
                        .map(|v| v.as_u64().and_then(|i| u32::try_from(i).ok()))
                        .collect::<Option<Vec<u32>>>()
                        .filter(|ids| !ids.is_empty())
                        .ok_or_else(|| format!("{name}: records names no record ids"))?;
                    Step::Records {
                        ids,
                        from: id(&s["from"])?,
                    }
                } else {
                    return Err(format!("{name}: a step of no kind"));
                });
            }
            out.insert(
                name.clone(),
                FileRecipe {
                    base,
                    steps: parsed,
                },
            );
        }
        Ok(Self { files: out })
    }

    /// Every capture it names, once each, by id.
    #[must_use]
    pub fn captures(&self) -> BTreeSet<&str> {
        self.files
            .values()
            .flat_map(|f| f.steps.iter().flat_map(Step::captures))
            .collect()
    }
}

/// Build `recipe` into the overlay folder `dir`, for the world `world_key`: each file it restores
/// from the base pair's file `base` finds (by name, `portal` or `cell`, and iteration), with the
/// captures `capture` finds (by id) laid over it by its steps.
///
/// # Errors
/// [`BuildError::Missing`] for a base file or a capture not found; [`BuildError::Failed`] for one
/// that won't read, a step that won't run, or an overlay that won't write.
pub fn build(
    recipe: &Recipe,
    base: &dyn Fn(&str, u32) -> Option<PathBuf>,
    capture: &dyn Fn(&str) -> Option<PathBuf>,
    dir: &Path,
    world_key: &str,
) -> Result<(), BuildError> {
    let failed = |what: &Path, e: &dyn std::fmt::Display| {
        BuildError::Failed(format!("{}: {e}", what.display()))
    };
    let overlay = OverlayDir::new(dir).map_err(|e| failed(dir, &e))?;
    for (name, f) in &recipe.files {
        let base_path = base(name, f.base).ok_or_else(|| {
            BuildError::Missing(format!("no {name} file of iteration {}", f.base))
        })?;
        let base_file = DatFile::open(&base_path).map_err(|e| failed(&base_path, &e))?;
        let mut opened: BTreeMap<&str, DatFile> = BTreeMap::new();
        for id in f.steps.iter().flat_map(Step::captures) {
            if opened.contains_key(id) {
                continue;
            }
            let path = capture(id)
                .ok_or_else(|| BuildError::Missing(format!("capture {id} isn't to hand")))?;
            opened.insert(id, DatFile::open(&path).map_err(|e| failed(&path, &e))?);
        }
        let cell = name == "cell";
        let mut month = Composer::new(&base_file, cell);
        for step in &f.steps {
            let done: Result<(), String> = match step {
                Step::Whole { capture, removes } => month
                    .whole(&opened[capture.as_str()], *removes)
                    .map(drop)
                    .map_err(|e| e.to_string()),
                Step::Partial(capture) => month
                    .partial(&opened[capture.as_str()])
                    .map(drop)
                    .map_err(|e| e.to_string()),
                Step::Adds(capture) => month
                    .adds(&opened[capture.as_str()])
                    .map(drop)
                    .map_err(|e| e.to_string()),
                Step::UpTo { iteration, held } => {
                    let files: Vec<&DatFile> = held.iter().map(|id| &opened[id.as_str()]).collect();
                    month
                        .up_to(&files, *iteration)
                        .map(drop)
                        .map_err(|e| e.to_string())
                }
                Step::Records { ids, from } => month
                    .records(&opened[from.as_str()], ids)
                    .map(drop)
                    .map_err(|e| e.to_string()),
            };
            done.map_err(|e| BuildError::Failed(format!("[{name}]: {e}")))?;
        }
        let target = if cell {
            ModernDat::Cell
        } else {
            ModernDat::Portal
        };
        let base_name = base_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        month
            .write(&overlay.container(target), &base_name, world_key)
            .map_err(|e| BuildError::Failed(format!("[{name}]: {e}")))?;
    }
    Ok(())
}
