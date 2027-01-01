//! A world's layers known by what they are made of, whatever builds them: each layer's digest,
//! from the files its fold reads, and the digest of the recipe its land is built by.
//!
//! A layer's digest is the SHA-256, in lowercase hex, of a text of lines, each ending `\n`:
//!
//! ```text
//! dereth-world-layer 1
//! layer base
//! world <world.toml as canonical JSON, without lineage and with [land] cut to its *_iteration keys>
//! file <path> <SHA-256 of the file>
//! ...
//! ```
//!
//! for the base, and for each patch after it
//!
//! ```text
//! dereth-world-layer 1
//! layer <id>
//! below <the digest of the layer below>
//! file <path> <SHA-256 of the file>
//! ...
//! ```
//!
//! A path is the file's, from the world file's folder, with `/` between its parts. A TOML file
//! (`world.lock`, and every `*.toml`) is hashed as its parsed values written as canonical JSON, so
//! its comments, its layout and the order of its keys change nothing; any other file is hashed as
//! its bytes, each `\r\n` read as `\n`. The base's files are `world.lock`, `FEATURES.toml` and
//! `restore.toml` when the world has them, then each of the base's packs in `world.toml`'s order;
//! a patch's are its own folder's `*.toml` files (`patch.toml`, `checkpoint.toml`, `drift.toml`,
//! `keys.toml`, `features.toml`, ...) by name, then each of its packs in `patch.toml`'s order. A pack's files
//! are every `.toml` file under its folder, its world builder's `records/` and `edits/` among them,
//! and every file under its `art/`, by path. So a layer's digest moves when a value it serves does,
//! its own or any layer's below, and only then: never with a comment, a note outside `art/`, the
//! builder, or a later layer added.
//!
//! The land's digest is of the world file's `[land]`, whole, and the files it names (its
//! `ledger`, and each word of `converter_args` that is a file of the world), by path:
//!
//! ```text
//! dereth-world-land 1
//! land <[land] as canonical JSON>
//! file <path> <SHA-256 of the file>
//! ...
//! ```
//!
//! Canonical JSON has no spaces; a table's keys are in order of their UTF-8 bytes; a string
//! escapes `"`, `\`, `\b`, `\f`, `\n`, `\r`, `\t` and every other character below U+0020 as
//! `\u00xx`, and nothing else; an integer is decimal; a float is `{"float":"<its 64 bits in hex>"}`;
//! a date or time is `{"datetime":"<text>"}`, the text its parts: the date `YYYY-MM-DD`, the time
//! `HH:MM:SS` with the fraction of a second to the microsecond, its trailing zeros dropped (and the
//! point with them when none is left), the two joined by `T`, then the offset, `Z` when it is zero,
//! else `+HH:MM` or `-HH:MM`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use dereth_pack::lineage::Lineage;
use dereth_pack::store::DiskStore;
use empyrean_content::world_migrations::Month;
use empyrean_world_db::world::{month_of, Ac1World};

use super::release::hex;

/// The first line of a layer's digested text: what it is, and which definition.
pub const LAYER: &str = "dereth-world-layer 1";

/// The first line of the land's digested text.
pub const LAND: &str = "dereth-world-land 1";

/// The files at a world's root that its base reads besides `world.toml`, when they are there.
const BASE_FILES: [&str; 3] = ["world.lock", "FEATURES.toml", "restore.toml"];

/// A pack's world builder folder of pictures and models: every file in it counts, not only its
/// `.toml` files.
const ART: &str = "art";

/// One layer as its files make it: its id, whether its rows are written, whether a release packs
/// its world, and its digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerInputs {
    pub id: String,
    /// What its month is called and when it began; `None` for a base that is no month of the
    /// game's.
    pub month: Option<Month>,
    pub written: bool,
    /// Whether a release holds its world as a pack: the base, a checkpoint, and in a world without
    /// checkpoints every written patch. The months between checkpoints are built where they are
    /// hosted, from their rows: a pack for each would be most of a release's size.
    pub packed: bool,
    pub digest: String,
    /// The digest of the world's own table rows up to the layer, which its pack carries
    /// ([`super::table_rows_digest`]); `None` when there are none.
    pub table_rows: Option<String>,
    /// How its month's data files are built, when it says ([`restore_of`]).
    pub restore: Option<RestoreRecipe>,
}

/// A layer's restore as a release carries it: the recipe as JSON, of the shape its `restore.toml`
/// has, and the SHA-256, in lowercase hex, of `dereth-world-restore 1\n` and that JSON written
/// with no spaces and its keys in order. A host builds the month's files from the release alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreRecipe {
    pub recipe: serde_json::Value,
    pub digest: String,
}

/// The release's form of a layer's restore.
#[must_use]
pub fn restore_of(r: &dereth_pack::lineage::Restore) -> RestoreRecipe {
    use dereth_pack::lineage::RestoreStep;
    use serde_json::{json, Map, Value};
    let mut files = Map::new();
    for (name, f) in &r.files {
        let steps: Vec<Value> = f
            .steps
            .iter()
            .map(|s| match s {
                RestoreStep::Whole { capture, removes } => {
                    json!({ "whole": capture, "removes": removes })
                }
                RestoreStep::Partial(c) => json!({ "partial": c }),
                RestoreStep::Adds(c) => json!({ "adds": c }),
                RestoreStep::UpTo { iteration, held } => {
                    json!({ "up_to": iteration, "held": held })
                }
                RestoreStep::Records { ids, from } => json!({ "records": ids, "from": from }),
                RestoreStep::BaseRecords(ids) => json!({ "base_records": ids }),
                RestoreStep::RegionSwaps(swaps) => json!({ "swaps": swaps }),
                RestoreStep::Swaps { swaps, blocks } => {
                    json!({ "swaps": swaps, "blocks": blocks })
                }
                RestoreStep::Landblocks { blocks, from } => {
                    json!({ "landblocks": blocks, "from": from })
                }
                RestoreStep::Image {
                    id,
                    url,
                    sha256,
                    cut,
                    or,
                } => {
                    let mut step = json!({ "image": id, "url": url, "sha256": sha256, "or": or });
                    if let Some(cut) = cut {
                        step["cut"] = json!(cut);
                    }
                    step
                }
                RestoreStep::LayoutPicture {
                    layout,
                    picture,
                    becomes,
                } => json!({ "layout": layout, "picture": picture, "becomes": becomes }),
                RestoreStep::AddSpells { ids, from } => json!({ "add_spells": ids, "from": from }),
                RestoreStep::TakeSpells { ids, from } => {
                    json!({ "take_spells": ids, "from": from })
                }
                RestoreStep::TakeSets { ids, from } => json!({ "take_sets": ids, "from": from }),
                RestoreStep::TakeTemplates { from } => {
                    json!({ "take_templates": true, "from": from })
                }
                RestoreStep::TerrainPalettes { types, from } => {
                    json!({ "terrain_palettes": types, "from": from })
                }
                RestoreStep::TerrainTextures { types, from } => {
                    json!({ "terrain_textures": types, "from": from })
                }
            })
            .collect();
        files.insert(name.clone(), json!({ "base": f.base, "steps": steps }));
    }
    let recipe = Value::Object(files);
    let text = format!("dereth-world-restore 1\n{recipe}");
    RestoreRecipe {
        digest: hex(&Sha256::digest(text.as_bytes())),
        recipe,
    }
}

/// The land a world's files pin: the digest of its recipe, and the content and generation its
/// `[land]` says the recipe builds, when it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Land {
    pub digest: String,
    pub content_sha256: Option<String>,
    pub generation: Option<u64>,
    /// The release's file holding the recipe, when it carries one: a land is built from the
    /// release alone.
    pub recipe: Option<RecipeAsset>,
}

/// A release's file holding its land's recipe (`dereth_pack::land::RECIPE`), and its SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeAsset {
    pub asset: String,
    pub sha256: String,
}

/// A world as its files make it: its format, every layer and its land.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inputs {
    /// `world.toml`'s `format_version`.
    pub format_version: u64,
    pub layers: Vec<LayerInputs>,
    /// `None` for a world whose `[land]` names no converter.
    pub land: Option<Land>,
}

/// A world's inputs: each layer's digest, from the files its fold reads, and its land's.
///
/// # Errors
/// A world file or lineage that doesn't read, and a file that doesn't.
pub fn inputs_of(world: &Path) -> Result<Inputs, String> {
    layers_of(world).map(|(inputs, _)| inputs)
}

/// Each layer's own digest, by its id: its digest's text without the `below` line, so it moves
/// when the layer's own files do and not when a layer below it does.
///
/// # Errors
/// What [`inputs_of`] finds.
pub fn own_digests(world: &Path) -> Result<Vec<(String, String)>, String> {
    layers_of(world).map(|(i, own)| i.layers.into_iter().map(|l| l.id).zip(own).collect())
}

/// [`inputs_of`], and each layer's own digest ([`own_digests`]).
fn layers_of(world: &Path) -> Result<(Inputs, Vec<String>), String> {
    let lineage =
        Lineage::read_world_file::<Ac1World>(&DiskStore, world).map_err(|e| e.to_string())?;
    // The base is written in the world this one begins in, when it begins in one.
    let dir = lineage.layers[0].world.as_path();
    let world_file = world;
    let world = lineage.base_file.as_path();
    let text = std::fs::read(world).map_err(|e| format!("{}: {e}", world.display()))?;
    let file: toml::Table = std::str::from_utf8(&text)
        .map_err(|e| format!("{}: {e}", world.display()))?
        .parse()
        .map_err(|e| format!("{}: {e}", world.display()))?;
    let format_version = file
        .get("format_version")
        .and_then(toml::Value::as_integer)
        .and_then(|v| u64::try_from(v).ok())
        .ok_or_else(|| format!("{}: no format_version", world.display()))?;
    let mut layers = Vec::with_capacity(lineage.layers.len());
    let mut owns = Vec::with_capacity(lineage.layers.len());
    let mut below: Option<String> = None;
    let checkpoints = lineage.layers.iter().any(|l| l.is_checkpoint());
    for def in &lineage.layers {
        let written =
            below.is_none() || def.is_checkpoint() || def.patch.as_ref().is_some_and(|p| p.written);
        let head = format!("{LAYER}\nlayer {}\n", def.id);
        let mut own = String::new();
        let mut text = head.clone();
        let mut files: Vec<PathBuf> = Vec::new();
        match &below {
            None => {
                own.push_str("world ");
                own.push_str(&canonical(&toml::Value::Table(world_part(&file))));
                own.push('\n');
                files.extend(
                    BASE_FILES
                        .iter()
                        .map(|n| dir.join(n))
                        .filter(|p| p.is_file()),
                );
            }
            Some(d) => {
                text.push_str(&format!("below {d}\n"));
                files.extend(own_tomls(&def.dir)?);
            }
        }
        for f in &files {
            line(&mut own, &def.world, f)?;
        }
        for pack in &def.packs {
            for rel in pack_files(pack)? {
                line(&mut own, &def.world, &pack.join(rel))?;
            }
        }
        text.push_str(&own);
        owns.push(hex(&Sha256::digest(format!("{head}{own}").as_bytes())));
        let digest = hex(&Sha256::digest(text.as_bytes()));
        layers.push(LayerInputs {
            id: def.id.clone(),
            month: month_of(def, &file).map_err(|e| format!("{}: {e}", world.display()))?,
            written,
            packed: written && (!checkpoints || below.is_none() || def.is_checkpoint()),
            digest: digest.clone(),
            table_rows: super::table_rows_digest(&super::table_rows_of(world_file, Some(&def.id))?),
            restore: def.restore.as_ref().map(restore_of),
        });
        below = Some(digest);
    }
    let land = land_of(dir, &file)?;
    Ok((
        Inputs {
            format_version,
            layers,
            land,
        },
        owns,
    ))
}

/// What of the world file the base's digest covers: all of it but `lineage`, which the layers
/// above it are, and `[land]` but its data files' iterations, which the land's digest covers.
fn world_part(file: &toml::Table) -> toml::Table {
    let mut t = file.clone();
    t.remove("lineage");
    if let Some(land) = t.remove("land") {
        let kept: toml::Table = land
            .as_table()
            .into_iter()
            .flatten()
            .filter(|(k, _)| k.ends_with("_iteration"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if !kept.is_empty() {
            t.insert("land".into(), toml::Value::Table(kept));
        }
    }
    t
}

/// The land's digest, when the world file's `[land]` names a converter.
fn land_of(dir: &Path, file: &toml::Table) -> Result<Option<Land>, String> {
    let Some(land) = file.get("land").and_then(toml::Value::as_table) else {
        return Ok(None);
    };
    if !land.contains_key("converter") {
        return Ok(None);
    }
    // A world of source format 2 names its land by format and recipe: its digest is of those
    // alone, never of what `[land.authored]` records of the land it was written on.
    let format2 = file
        .get("format_version")
        .and_then(toml::Value::as_integer)
        .is_some_and(|v| v >= i64::from(dereth_pack::land::LAND_BY_FORMAT));
    if format2 {
        let format = land
            .get("land_format")
            .and_then(toml::Value::as_integer)
            .and_then(|v| u32::try_from(v).ok())
            .ok_or("[land] names no land_format, which a world of format 2 must")?;
        let words: Vec<String> = land
            .get("converter_args")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        let recipe = dereth_pack::land::recipe_digest(&words, &|name| {
            let path = dir.join(name);
            std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
        })?;
        let authored = land.get("authored").and_then(toml::Value::as_table);
        return Ok(Some(Land {
            digest: dereth_pack::land::land_digest(format, &hex(&recipe)),
            content_sha256: authored
                .and_then(|a| a.get("content_sha256"))
                .and_then(toml::Value::as_str)
                .map(str::to_owned)
                .filter(|s| !s.is_empty()),
            generation: authored
                .and_then(|a| a.get("land"))
                .and_then(toml::Value::as_integer)
                .and_then(|g| u64::try_from(g).ok()),
            recipe: None,
        }));
    }
    let mut text = format!(
        "{LAND}\nland {}\n",
        canonical(&toml::Value::Table(land.clone()))
    );
    let words = land
        .get("ledger")
        .into_iter()
        .chain(
            land.get("converter_args")
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten(),
        )
        .filter_map(toml::Value::as_str);
    let named: BTreeMap<String, PathBuf> = words
        .filter(|w| !w.starts_with('-') && !dereth_pack::symbol::leads_out(w))
        .map(|w| dir.join(w))
        .filter(|p| p.is_file())
        .map(|p| Ok((rel_of(dir, &p)?, p)))
        .collect::<Result<_, String>>()?;
    for p in named.values() {
        line(&mut text, dir, p)?;
    }
    let s = |k: &str| land.get(k).and_then(toml::Value::as_str).map(str::to_owned);
    Ok(Some(Land {
        digest: hex(&Sha256::digest(text.as_bytes())),
        content_sha256: s("content_sha256").filter(|s| !s.is_empty()),
        generation: land
            .get("generation")
            .and_then(toml::Value::as_integer)
            .and_then(|g| u64::try_from(g).ok()),
        recipe: None,
    }))
}

/// A patch folder's own `*.toml` files, by name.
fn own_tomls(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_toml_name(p))
        .collect();
    out.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
    Ok(out)
}

/// A pack's files, by path from its folder in the order of their UTF-8 bytes: every `.toml` file
/// under it, its world builder's `records/` and `edits/` among them, and every file under its
/// `art/`. A link to a folder is not followed.
fn pack_files(pack: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut todo = vec![(pack.to_path_buf(), false)];
    while let Some((d, in_art)) = todo.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let e = e.map_err(|e| format!("{}: {e}", d.display()))?;
            let p = e.path();
            let kind = e.file_type().map_err(|e| format!("{}: {e}", p.display()))?;
            if kind.is_dir() {
                todo.push((p, in_art || (d == pack && e.file_name() == ART)));
            } else if kind.is_symlink() && p.is_dir() {
                continue;
            } else if in_art || is_toml_name(&p) {
                out.push(rel_of(pack, &p)?);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// `path` from the folder `dir`, with `/` between its parts.
fn rel_of(dir: &Path, path: &Path) -> Result<String, String> {
    Ok(path
        .strip_prefix(dir)
        .map_err(|_| format!("{} is outside {}", path.display(), dir.display()))?
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/"))
}

/// One `file <path> <sha256>` line for `path`: a TOML file's parsed values as canonical JSON, any
/// other's bytes with each `\r\n` read as `\n`.
fn line(text: &mut String, dir: &Path, path: &Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let sha = if is_toml(path) {
        let t: toml::Table = std::str::from_utf8(&bytes)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .parse()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Sha256::digest(canonical(&toml::Value::Table(t)).as_bytes())
    } else {
        Sha256::digest(lf(&bytes))
    };
    text.push_str(&format!("file {} {}\n", rel_of(dir, path)?, hex(&sha)));
    Ok(())
}

/// Whether a file is TOML: `world.lock`, or a `.toml` file.
fn is_toml(path: &Path) -> bool {
    is_toml_name(path) || path.file_name().is_some_and(|n| n == "world.lock")
}

/// Whether a file's name ends `.toml` after something other than dots (`.toml` alone, or `..toml`,
/// is a name with no extension).
fn is_toml_name(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(".toml"))
        .is_some_and(|stem| stem.chars().any(|c| c != '.'))
}

/// `bytes` with each `\r\n` as `\n`.
fn lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut it = bytes.iter().peekable();
    while let Some(&b) = it.next() {
        if b == b'\r' && it.peek() == Some(&&b'\n') {
            continue;
        }
        out.push(b);
    }
    out
}

/// A TOML value as canonical JSON (the module's own definition, kept apart from any JSON
/// library's so it never moves with one).
#[must_use]
pub fn canonical(v: &toml::Value) -> String {
    let mut out = String::new();
    write_canonical(v, &mut out);
    out
}

fn write_canonical(v: &toml::Value, out: &mut String) {
    match v {
        toml::Value::String(s) => string(s, out),
        toml::Value::Integer(i) => out.push_str(&i.to_string()),
        toml::Value::Float(f) => {
            out.push_str(&format!("{{\"float\":\"{:016x}\"}}", f.to_bits()));
        }
        toml::Value::Boolean(b) => out.push_str(if *b { "true" } else { "false" }),
        toml::Value::Datetime(d) => {
            out.push_str("{\"datetime\":");
            string(&datetime(d), out);
            out.push('}');
        }
        toml::Value::Array(a) => {
            out.push('[');
            for (n, x) in a.iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                write_canonical(x, out);
            }
            out.push(']');
        }
        toml::Value::Table(t) => {
            let mut keys: Vec<&String> = t.keys().collect();
            keys.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
            out.push('{');
            for (n, k) in keys.into_iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                string(k, out);
                out.push(':');
                write_canonical(&t[k.as_str()], out);
            }
            out.push('}');
        }
    }
}

/// A date or time as canonical JSON writes it: its parts, the same however the file wrote them.
fn datetime(d: &toml::value::Datetime) -> String {
    use toml::value::Offset;
    let mut out = String::new();
    if let Some(day) = &d.date {
        out.push_str(&format!("{:04}-{:02}-{:02}", day.year, day.month, day.day));
    }
    if let Some(t) = &d.time {
        if d.date.is_some() {
            out.push('T');
        }
        out.push_str(&format!(
            "{:02}:{:02}:{:02}",
            t.hour,
            t.minute,
            t.second.unwrap_or(0)
        ));
        let micros = t.nanosecond.unwrap_or(0) / 1000;
        if micros != 0 {
            out.push('.');
            out.push_str(format!("{micros:06}").trim_end_matches('0'));
        }
    }
    match d.offset {
        None => {}
        Some(Offset::Z | Offset::Custom { minutes: 0 }) => out.push('Z'),
        Some(Offset::Custom { minutes }) => {
            let sign = if minutes < 0 { '-' } else { '+' };
            let m = minutes.unsigned_abs();
            out.push_str(&format!("{sign}{:02}:{:02}", m / 60, m % 60));
        }
    }
    out
}

fn string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
}
