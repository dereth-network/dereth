//! A month's restore as a world's release carries it, and its build: the recipe, read from its
//! JSON, built into an overlay folder from the base pair's files and the captures it names, with
//! what the month's records name and lack filled from those same files ([`crate::fill`]).
//!
//! The recipe is an object of each data file it restores (`portal`, `cell`), each
//! `{ "base": <the base pair's file's iteration>, "steps": [...] }`, a step one of
//! `{ "whole": <capture>, "removes": <bool> }`, `{ "partial": <capture> }`, `{ "adds": <capture> }`,
//! `{ "up_to": <iteration>, "held": [<capture>, ...] }`,
//! `{ "records": [<record id>, ...], "from": <capture> }`,
//! `{ "base_records": [<record id>, ...] }`: the base's own, however late,
//! `{ "landblocks": [<block number>, ...], "from": <capture> }`,
//! `{ "swaps": [[<id>, <id>], ...], "blocks": [<block number>, ...] }`: those blocks show the second,
//! in the portal file `{ "swaps": [[<id>, <id>], ...] }`: its regions name the second,
//! `{ "add_spells": [<spell id>, ...], "from": <capture> }`,
//! `{ "take_spells": [<spell id>, ...], "from": <capture> }`,
//! `{ "take_sets": [<spell set id>, ...], "from": <capture> }`,
//! `{ "take_templates": true, "from": <capture> }`,
//! `{ "terrain_palettes": [<type>, ...], "from": <capture> }` or
//! `{ "terrain_textures": [<type>, ...], "from": <capture> }`, each capture by its id in the archive's
//! list of captures. A step of the language file may also be
//! `{ "layout": <id>, "picture": <id>, "becomes": <id> }`: the layout shows another picture.
//! And one of the portal file `{ "image": <id>, "url": <address>, "sha256": <hex>, "cut": [<left>,
//! <top>, <width>, <height>], "or": <id> }`: a picture from an image file, or a part of it, with the
//! month's own picture `or` in its place when the file isn't to hand. A world's `restore.toml` has the same shape.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dereth_dat::overlay::OverlayDir;
use dereth_dat::{DatFile, ModernDat};
use dereth_primitives::DataId;
use serde_json::Value;

use crate::fill::Fill;
use crate::image::{is_sha256, Image};
use crate::{Capture, Composer, RestoreError};

/// Which files a build makes of a recipe: it goes up when [`build`] makes other files of the same
/// one. Whoever keeps a built month keeps it by this and its recipe, and so never takes one an older
/// build made for its own. From 2 on, a build fills what the month's records name and lack.
pub const BUILD: u32 = 2;

/// The data files a recipe restores, by name.
pub const FILES: &[&str] = &["portal", "cell", "local"];

/// The kinds of steps there are, each with what else one says.
const KINDS: &[(&str, &[&str])] = &[
    ("whole", &["removes"]),
    ("partial", &[]),
    ("adds", &[]),
    ("up_to", &["held"]),
    ("records", &["from"]),
    ("base_records", &[]),
    ("landblocks", &["from"]),
    ("terrain_palettes", &["from"]),
    ("terrain_textures", &["from"]),
    ("add_spells", &["from"]),
    ("take_spells", &["from"]),
    ("take_sets", &["from"]),
    ("take_templates", &["from"]),
    ("swaps", &["blocks"]),
    ("layout", &["picture", "becomes"]),
    ("image", &["url", "sha256", "cut", "or"]),
];

/// What the step `s` says that is none of what this version reads: all of it when it is of a kind
/// not known here, as a world made for a later version may have one.
fn unknown(s: &serde_json::Map<String, Value>) -> Vec<&str> {
    let kind = KINDS.iter().find(|(kind, _)| s.contains_key(*kind));
    let known = |key: &str| kind.is_some_and(|(kind, more)| key == *kind || more.contains(&key));
    s.keys().map(String::as_str).filter(|k| !known(k)).collect()
}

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
    Whole {
        capture: String,
        removes: bool,
    },
    Partial(String),
    Adds(String),
    UpTo {
        iteration: u32,
        held: Vec<String>,
    },
    Records {
        ids: Vec<u32>,
        from: String,
    },
    /// The named records as the base has them, however late.
    BaseRecords(Vec<u32>),
    Landblocks {
        blocks: Vec<u16>,
        from: String,
    },
    /// The blocks show the second model, surface or room shape of a pair where they had the first.
    Swaps {
        swaps: Vec<[u32; 2]>,
        blocks: Vec<u16>,
    },
    /// A classic file's regions name the second scenery, ground texture or palette where they had the first.
    RegionSwaps(Vec<[u32; 2]>),
    TerrainPalettes {
        types: Vec<u32>,
        from: String,
    },
    /// The same terrain types' textures, in the region for 3D hardware.
    TerrainTextures {
        types: Vec<u32>,
        from: String,
    },
    /// A picture made from an image file no capture holds.
    Image(Image),
    /// The language file's layout shows the picture `becomes` where it showed `picture`.
    LayoutPicture {
        layout: u32,
        picture: u32,
        becomes: u32,
    },
    AddSpells {
        ids: Vec<u32>,
        from: String,
    },
    /// Named spells, new or changed.
    TakeSpells {
        ids: Vec<u32>,
        from: String,
    },
    /// Named spell sets of a modern table, new or changed.
    TakeSets {
        ids: Vec<u32>,
        from: String,
    },
    /// The templates character creation offers.
    TakeTemplates {
        from: String,
    },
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
            Self::LayoutPicture { .. }
            | Self::Image(_)
            | Self::BaseRecords(_)
            | Self::Swaps { .. }
            | Self::RegionSwaps(_) => Vec::new(),
            Self::Records { from, .. }
            | Self::Landblocks { from, .. }
            | Self::TerrainPalettes { from, .. }
            | Self::TerrainTextures { from, .. }
            | Self::AddSpells { from, .. }
            | Self::TakeSpells { from, .. }
            | Self::TakeSets { from, .. }
            | Self::TakeTemplates { from } => vec![from.as_str()],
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
    /// A recipe read from its JSON. What it says that this version has no word for is an error and
    /// never passed over: the files would be others than the ones it is for.
    ///
    /// # Errors
    /// JSON of another shape, or a step of a kind not known here, said in words.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let files = v
            .as_object()
            .ok_or("a restore is an object of data files")?;
        let mut out = BTreeMap::new();
        for (name, f) in files {
            if !FILES.contains(&name.as_str()) {
                return Err(format!(
                    "this version doesn't know the data file {name}, only {}",
                    FILES.join(", ")
                ));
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
            for (n, s) in (1..).zip(steps) {
                let strange = s.as_object().map(unknown).unwrap_or_default();
                if !strange.is_empty() {
                    return Err(format!(
                        "this version doesn't know step {n} of the {name} file ({})",
                        strange.join(", ")
                    ));
                }
                let taken = s.get("take_spells");
                let sets = s.get("take_sets");
                let spells = s.get("add_spells").or(taken).or(sets);
                let textures = s.get("terrain_textures");
                parsed.push(if let Some(layout) = s.get("layout") {
                    let id = |v: &Value| v.as_u64().and_then(|i| u32::try_from(i).ok());
                    let ids = (id(layout), id(&s["picture"]), id(&s["becomes"]));
                    let (Some(layout), Some(picture), Some(becomes)) = ids else {
                        return Err(format!(
                            "{name}: layout takes a picture and what it becomes"
                        ));
                    };
                    if name != "local" || s.as_object().is_none_or(|o| o.len() != 3) {
                        return Err(format!(
                            "{name}: layout takes only picture and becomes, in local"
                        ));
                    }
                    Step::LayoutPicture {
                        layout,
                        picture,
                        becomes,
                    }
                } else if let Some(record) = s.get("image") {
                    if name != "portal" {
                        return Err(format!("{name}: an image goes only in portal"));
                    }
                    Step::Image(image(record, s).ok_or_else(|| {
                        format!("{name}: image takes url, sha256, or and maybe cut")
                    })?)
                } else if let Some(taken) = s.get("take_templates") {
                    if name != "portal"
                        || taken.as_bool() != Some(true)
                        || s.as_object().is_none_or(|o| o.len() != 2)
                    {
                        return Err(format!(
                            "{name}: take_templates is true and takes only from, in portal"
                        ));
                    }
                    Step::TakeTemplates {
                        from: id(&s["from"])?,
                    }
                } else if let Some(values) = s.get("landblocks") {
                    if name != "cell" || s.as_object().is_none_or(|o| o.len() != 2) {
                        return Err(format!("{name}: landblocks takes only from, in cell"));
                    }
                    Step::Landblocks {
                        blocks: block_numbers(values)
                            .ok_or_else(|| format!("{name}: expected distinct landblocks"))?,
                        from: id(&s["from"])?,
                    }
                } else if let Some(values) = s.get("swaps") {
                    let (region, fields) = match name.as_str() {
                        "cell" => (false, 2),
                        "portal" => (true, 1),
                        _ => return Err(format!("{name}: swaps goes only in cell and portal")),
                    };
                    if s.as_object().is_none_or(|o| o.len() != fields) {
                        return Err(format!(
                            "{name}: swaps takes only blocks, in cell, and nothing in portal"
                        ));
                    }
                    let swaps: Vec<[u32; 2]> = values
                        .as_array()
                        .and_then(|v| {
                            v.iter()
                                .map(|v| record_ids(v)?.try_into().ok())
                                .collect::<Option<Vec<[u32; 2]>>>()
                        })
                        .filter(|v| are_swaps(v, region))
                        .ok_or_else(|| {
                            let of = if region {
                                "sceneries, of ground textures or of palettes"
                            } else {
                                "models, of surfaces or of room shapes"
                            };
                            format!("{name}: swaps are pairs of {of}")
                        })?;
                    if region {
                        Step::RegionSwaps(swaps)
                    } else {
                        Step::Swaps {
                            swaps,
                            blocks: block_numbers(&s["blocks"])
                                .ok_or_else(|| format!("{name}: expected distinct blocks"))?,
                        }
                    }
                } else if let Some(values) =
                    spells.or(textures).or_else(|| s.get("terrain_palettes"))
                {
                    let (key, label) = if taken.is_some() {
                        ("take_spells", "nonzero spell ids")
                    } else if sets.is_some() {
                        ("take_sets", "nonzero spell set ids")
                    } else if spells.is_some() {
                        ("add_spells", "nonzero spell ids")
                    } else if textures.is_some() {
                        ("terrain_textures", "terrain types")
                    } else {
                        ("terrain_palettes", "terrain types")
                    };
                    let ids = values
                        .as_array()
                        .and_then(|ids| {
                            ids.iter()
                                .map(|v| u32::try_from(v.as_u64()?).ok())
                                .collect::<Option<Vec<_>>>()
                        })
                        .filter(|ids| {
                            !ids.is_empty()
                                && (spells.is_none() || !ids.contains(&0))
                                && ids.iter().collect::<BTreeSet<_>>().len() == ids.len()
                        })
                        .ok_or_else(|| format!("{name}: expected distinct {label}"))?;
                    if name != "portal" || s.as_object().is_none_or(|o| o.len() != 2) {
                        return Err(format!("{name}: {key} takes only from, in portal"));
                    }
                    let from = id(&s["from"])?;
                    if taken.is_some() {
                        Step::TakeSpells { ids, from }
                    } else if sets.is_some() {
                        Step::TakeSets { ids, from }
                    } else if spells.is_some() {
                        Step::AddSpells { ids, from }
                    } else if textures.is_some() {
                        Step::TerrainTextures { types: ids, from }
                    } else {
                        Step::TerrainPalettes { types: ids, from }
                    }
                } else if !s["whole"].is_null() {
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
                } else if let Some(ids) = s.get("base_records") {
                    if s.as_object().is_none_or(|o| o.len() != 1) {
                        return Err(format!("{name}: base_records takes nothing beside it"));
                    }
                    Step::BaseRecords(
                        record_ids(ids)
                            .ok_or_else(|| format!("{name}: base_records names no record ids"))?,
                    )
                } else if s["records"].is_array() {
                    Step::Records {
                        ids: record_ids(&s["records"])
                            .ok_or_else(|| format!("{name}: records names no record ids"))?,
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

    /// Every image file it names.
    pub fn images(&self) -> impl Iterator<Item = &Image> {
        self.files
            .values()
            .flat_map(|f| &f.steps)
            .filter_map(|s| match s {
                Step::Image(i) => Some(i),
                _ => None,
            })
    }
}

/// The landblocks `v` lists, each once, at least one.
fn block_numbers(v: &Value) -> Option<Vec<u16>> {
    v.as_array()?
        .iter()
        .map(|v| u16::try_from(v.as_u64()?).ok())
        .collect::<Option<Vec<_>>>()
        .filter(|b| !b.is_empty() && b.iter().collect::<BTreeSet<_>>().len() == b.len())
}

/// Whether `swaps` are pairs of two models, two surfaces or two room shapes, or for a `region` of two
/// sceneries, two ground textures or two palettes, each first id once, at least one.
fn are_swaps(swaps: &[[u32; 2]], region: bool) -> bool {
    let kind = |id: u32| match (region, id >> 24) {
        (false, 1 | 2) => Some(1),
        (false, k @ (8 | 13)) | (true, k @ (4 | 5 | 18)) => Some(k),
        _ => None,
    };
    let firsts: BTreeSet<u32> = swaps.iter().map(|[from, _]| *from).collect();
    !swaps.is_empty()
        && firsts.len() == swaps.len()
        && (swaps.iter()).all(|[a, b]| a != b && kind(*a).is_some() && kind(*a) == kind(*b))
}

/// The record ids `v` lists, at least one.
fn record_ids(v: &Value) -> Option<Vec<u32>> {
    v.as_array()?
        .iter()
        .map(|v| u32::try_from(v.as_u64()?).ok())
        .collect::<Option<Vec<_>>>()
        .filter(|ids| !ids.is_empty())
}

/// The image step `s`, for the picture record `id`.
fn image(id: &Value, s: &Value) -> Option<Image> {
    let number = |v: &Value| v.as_u64().and_then(|i| u32::try_from(i).ok());
    let cut = match s.get("cut") {
        None => None,
        Some(v) => {
            let part: Vec<u32> = v.as_array()?.iter().map(number).collect::<Option<_>>()?;
            Some(<[u32; 4]>::try_from(part).ok()?)
        }
    };
    let fields = 4 + usize::from(cut.is_some());
    if s.as_object()?.len() != fields {
        return None;
    }
    Some(Image {
        id: number(id)?,
        url: s["url"]
            .as_str()
            .filter(|u| u.starts_with("https://"))?
            .to_owned(),
        sha256: s["sha256"].as_str().filter(|h| is_sha256(h))?.to_owned(),
        cut,
        or: number(&s["or"])?,
    })
}

/// What the files of a month that were put together name in those still to come. A recipe's files
/// come in the order of their names, the portal file last: what the others name has to be there.
#[derive(Debug, Default)]
pub struct Named {
    /// The pictures that the language file's layouts were given.
    pictures: Vec<u32>,
    /// What the rooms that were filled name, each with its room ([`Fill::named`]).
    in_rooms: Vec<(DataId, DataId)>,
}

/// Put together the month's file `name` (one of [`FILES`]) that `recipe` describes over `base`,
/// its base pair's file, with the captures `capture` has opened, by id, and the image files `image`
/// finds; then fill what the month names and lacks from the same files. `named` goes from each of a
/// recipe's files to the next.
///
/// Answers the month's file, and what its fill did.
///
/// # Errors
/// [`BuildError::Missing`] for a capture it hasn't; [`BuildError::Failed`] for a step that won't
/// run, a picture a layout takes and the month's portal lacks, and a record that won't read.
pub fn compose<'a>(
    name: &str,
    recipe: &FileRecipe,
    base: &'a DatFile,
    capture: &dyn Fn(&str) -> Option<&'a dyn Capture>,
    image: &dyn Fn(&Image) -> Option<PathBuf>,
    named: &mut Named,
) -> Result<(Composer<'a>, Fill), BuildError> {
    let find = |id: &str| {
        capture(id).ok_or_else(|| BuildError::Missing(format!("capture {id} isn't to hand")))
    };
    let failed = |e: &dyn std::fmt::Display| BuildError::Failed(format!("[{name}]: {e}"));
    let mut month = Composer::new(base, name == "cell");
    let mut without = Vec::new();
    for step in &recipe.steps {
        let done = match step {
            Step::Whole { capture, removes } => month
                .whole(find(capture)?, *removes)
                .map_err(RestoreError::from),
            Step::Partial(capture) => month.partial(find(capture)?).map_err(RestoreError::from),
            Step::Adds(capture) => month.adds(find(capture)?),
            Step::UpTo { iteration, held } => {
                let held: Vec<&dyn Capture> =
                    held.iter().map(|id| find(id)).collect::<Result<_, _>>()?;
                month.up_to(&held, *iteration)
            }
            Step::Landblocks { blocks, from } => month.landblocks(find(from)?, blocks),
            Step::Swaps { swaps, blocks } => month.swaps(swaps, blocks),
            Step::RegionSwaps(swaps) => month.region_swaps(swaps),
            Step::Records { ids, from } => month.records(find(from)?, ids),
            Step::BaseRecords(ids) => month.base_records(ids),
            Step::TerrainPalettes { types, from } => month.terrain_palettes(find(from)?, types),
            Step::TerrainTextures { types, from } => month.terrain_textures(find(from)?, types),
            Step::Image(i) => {
                let said = month.image(i, image(i).as_deref());
                without.extend(said.map_err(|e| failed(&e))?);
                continue;
            }
            Step::LayoutPicture {
                layout,
                picture,
                becomes,
            } => {
                named.pictures.push(*becomes);
                month.layout_picture(*layout, *picture, *becomes)
            }
            Step::AddSpells { ids, from } => month.add_spells(find(from)?, ids),
            Step::TakeSpells { ids, from } => month.take_spells(find(from)?, ids),
            Step::TakeSets { ids, from } => month.take_sets(find(from)?, ids),
            Step::TakeTemplates { from } => month.take_templates(find(from)?),
        };
        done.map_err(|e| failed(&e))?;
    }
    let mut in_rooms = &[][..];
    if name == "portal" {
        if let Some(lacked) = named.pictures.iter().find(|id| !month.holds(**id)) {
            return Err(BuildError::Failed(format!(
                "[local]: a layout takes picture {lacked:#010X}, which the month's portal lacks"
            )));
        }
        in_rooms = &named.in_rooms;
    }
    // Each capture once, in the order the steps first name them.
    let mut files: Vec<(&str, &'a dyn Capture)> = Vec::new();
    for id in recipe.steps.iter().flat_map(Step::captures) {
        if files.iter().all(|(n, _)| *n != id) {
            files.push((id, find(id)?));
        }
    }
    let filled = month.fill(&files, in_rooms).map_err(|e| failed(&e))?;
    named.in_rooms.extend_from_slice(&filled.named);
    Ok((month, Fill { without, ..filled }))
}

/// Build `recipe` into the overlay folder `dir`, for the world `world_key`: each file it restores
/// from the base's file `base` finds (by name, one of [`FILES`], and iteration), with the
/// captures `capture` finds (by id; an image file by its SHA-256) laid over it by its steps, then what the month names and lacks
/// filled from the base and those captures. Answers what each file's fill did, by its name.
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
) -> Result<BTreeMap<String, Fill>, BuildError> {
    let failed = |what: &Path, e: &dyn std::fmt::Display| {
        BuildError::Failed(format!("{}: {e}", what.display()))
    };
    let overlay = OverlayDir::new(dir).map_err(|e| failed(dir, &e))?;
    let mut fills = BTreeMap::new();
    let mut named = Named::default();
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
        let (month, fill) = compose(
            name,
            f,
            &base_file,
            &|id| opened.get(id).map(|f| f as &dyn Capture),
            &|image| capture(&image.sha256),
            &mut named,
        )?;
        fills.insert(name.clone(), fill);
        let target = match name.as_str() {
            "cell" => ModernDat::Cell,
            "local" => ModernDat::Local,
            _ => ModernDat::Portal,
        };
        let base_name = base_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        month
            .write(&overlay.container(target), &base_name, world_key)
            .map_err(|e| BuildError::Failed(format!("[{name}]: {e}")))?;
    }
    Ok(fills)
}
