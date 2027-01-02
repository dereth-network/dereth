//! `empyrean-import world release`: a world's release, its packs and its manifest.
//!
//! ```text
//! empyrean-import world release --world <world.toml> --version <x.y.z>|next --out <folder> [--previous <manifest.json>] [--builder <commit>] [--dumps <folder>] [--dats <folder>]...
//! empyrean-import world plan --world <world.toml> [--previous <manifest.json>]
//! ```
//!
//! The world is folded once, every layer checked as `world check` checks it (an error refuses the
//! release), and each layer's world known by its dataset id: a layer that changes nothing has the
//! world below it. The base and each checkpoint have a pack, `<layer>.pack`, beside their world
//! SQL, `<layer>.world.sql` and `<layer>.empyrean.sql`, and the world SQL zipped,
//! `<layer>.world.sql.zip`. In a world without checkpoints, so has each patch whose `patch.toml`
//! says `status = "written"`; in one with them, a written patch is only named so, and whoever hosts
//! it builds it from the world's rows (`world host`). A world already packed, by an earlier layer
//! of this release or in the release `--previous` describes, isn't packed again, and its layers name
//! that pack. A pack an earlier release made before releases zipped the world SQL has its world SQL
//! zipped in this one. A world no packed layer has is named by its dataset id alone.
//!
//! `manifest.json` names every layer, in order:
//!
//! ```json
//! {
//!   "format": 2,
//!   "world": "empyrean-world",
//!   "release": "v0.2.0",
//!   "version": "0.2.0",
//!   "previous": "v0.1.0",
//!   "format_version": 1,
//!   "builder": "<the dereth commit that built it>",
//!   "land": null,
//!   "layers": [
//!     { "id": "base", "dataset_id": "…", "era": "launch", "written": true,
//!       "digest": "…", "version": "0.1.0",
//!       "pack": { "release": "v0.1.0", "asset": "base.pack", "sha256": "…", "size": 116000000,
//!                 "sql": ["base.world.sql", "base.empyrean.sql"], "min_empyrean": "0.3.19",
//!                 "world_sql": { "release": "v0.1.0", "asset": "base.world.sql.zip",
//!                                "sha256": "…", "size": 44000000 } } },
//!     { "id": "1999-12-sudden-season", "dataset_id": "…", "era": "launch", "written": false,
//!       "digest": "…", "version": "0.2.0",
//!       "pack": { "release": "v0.1.0", "asset": "base.pack", … } },
//!     { "id": "…", "dataset_id": "…", "era": "launch", "written": false, "digest": "…",
//!       "version": "0.2.0", "pack": null }
//!   ]
//! }
//! ```
//!
//! so one manifest, the newest, says where every layer's world is, and fetching a layer is
//! downloading one pack. A layer's `era` is the era its world's pack records; its `digest` is of
//! its files and its packs' ([`super::digest`]), the same whatever builds it; its `version` is the
//! release its digest or its pack last changed in; a pack's `min_empyrean` is the version of the
//! Empyrean whose import tool made it ([`EMPYREAN`]), the oldest a host may serve it on, and a
//! host on an older one waits for its server's update. A pack's `world_sql` is its world SQL
//! zipped, for what reads the world and not the pack (a launcher's map places): the release
//! holding the zip, which may be later than the pack's, and the SHA-256 and size of the SQL it
//! holds, which is the same whatever builds it (the zip's own bytes depend on the compressor, so
//! the manifest names the SQL, and a reader checks the SQL it unzips). `land`, for a world whose land is built by a
//! converter, is `{ "digest", "content_sha256", "generation", "recipe" }`: the digest of its recipe
//! (the converter's pins and the files they name), what the recipe builds, and, for a world that
//! names its land by format and recipe, the release's own copy of the recipe
//! (`{ "asset": "land-recipe.json", "sha256" }`, `dereth_pack::land::Recipe`), from which a land
//! is built without the world's repository. `SHA256SUMS` lists every file written.
//!
//! **The version** moves by one rule, from the release before (`--previous`; none: `0.1.0`):
//! the world's `format_version` grew, the major number (before 1.0, the minor); a layer added, taken
//! away, renamed, moved or newly written or unwritten, the minor; any other layer's digest or the land's changed, or a
//! pack's world SQL newly zipped, the patch (a pack zipped anew moves no layer's version). When
//! nothing did there is nothing to release, and `--version next` says so. A release
//! whose version isn't the rule's, or with a layer whose pack or digest changed but whose version
//! didn't, is refused. `plan` says what the next release would be without folding anything.
//!
//! Memory is kept to a check's: the one fold holds one layer's world at a time and packs nothing;
//! each pack is made afterwards, its layer's world folded again on its own, and its dataset id
//! must be the one the fold found.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use empyrean_world_db::compare::dataset_of;
use empyrean_world_db::files::default_stamp;

use super::digest::{Inputs, Land};

/// The manifest's format: 2 gives each layer its era. The fields added since (`version`,
/// `previous`, `format_version`, `builder`, `land`, a layer's `digest`, `version`, `title` and
/// `date`, and a pack's `min_empyrean`, `table_rows`, `migrations` and `world_sql`) are left out of
/// older manifests, and a reader that doesn't know them passes them over.
pub const FORMAT: u64 = 2;

/// Where a world's pack is: the release holding it, its asset, its SHA-256 and size, its SQL, and
/// the oldest Empyrean that serves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackRef {
    pub release: String,
    pub asset: String,
    pub sha256: String,
    pub size: u64,
    pub sql: Vec<String>,
    /// The version of the Empyrean whose import tool made the pack ([`EMPYREAN`]); `None` in a
    /// manifest made before packs had one.
    pub min_empyrean: Option<String>,
    /// The SHA-256 of the world's own table rows the pack carries
    /// ([`super::table_rows_digest`]); `None` when it carries none, as no pack did before packs
    /// carried them.
    pub table_rows: Option<String>,
    /// The SHA-256 of what becomes of characters' things the pack carries
    /// ([`super::migrations_digest`]); `None` when it carries none, as no pack did before packs
    /// carried them.
    pub migrations: Option<String>,
    /// Its world SQL zipped; `None` in a manifest made before releases zipped it.
    pub world_sql: Option<WorldSqlRef>,
}

/// A pack's world SQL, zipped: the release holding the zip, its asset, and the SHA-256 and size of
/// the SQL it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldSqlRef {
    pub release: String,
    pub asset: String,
    pub sha256: String,
    pub size: u64,
}

/// The version of the Empyrean this import tool is part of: the oldest that serves a pack it makes,
/// as far as a release can say.
pub const EMPYREAN: &str = env!("CARGO_PKG_VERSION");

/// One layer of the manifest: its id, its world's dataset id and era, whether its rows are written,
/// the pack holding its world, if any does, the digest of its files and the release that last
/// changed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub id: String,
    /// What its month is called and when it began, `title` and `date` in the manifest; `None` for a
    /// base that is no month of the game's, and in a manifest made before layers had them.
    pub month: Option<empyrean_content::world_migrations::Month>,
    pub dataset_id: String,
    /// The era its world's pack records, by name (`launch`, `eor`, …).
    pub era: String,
    pub written: bool,
    pub pack: Option<PackRef>,
    /// `None` in a manifest made before layers had one.
    pub digest: Option<String>,
    /// The version of the release its digest or its pack last changed in; `None` in a manifest
    /// made before layers had one.
    pub version: Option<String>,
    /// How its month's data files are built, when it says: the recipe and its digest.
    pub restore: Option<super::digest::RestoreRecipe>,
}

/// A release's manifest: the world it is of, the release, every layer, and what made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub world: String,
    pub release: String,
    pub layers: Vec<Layer>,
    /// The release before, when there was one.
    pub previous: Option<String>,
    /// The world's `format_version`; `None` in a manifest made before it was recorded.
    pub format_version: Option<u64>,
    /// The dereth commit that built it, when it was named.
    pub builder: Option<String>,
    pub land: Option<Land>,
}

impl Manifest {
    /// The release's version: its tag without the `v`.
    #[must_use]
    pub fn version(&self) -> &str {
        self.release.strip_prefix('v').unwrap_or(&self.release)
    }

    /// The version layer `l` last changed in: its own, else (a manifest made before layers had
    /// one) the release's.
    #[must_use]
    pub fn layer_version<'a>(&'a self, l: &'a Layer) -> &'a str {
        l.version.as_deref().unwrap_or_else(|| self.version())
    }

    /// The manifest as JSON, two spaces deep, its keys in order.
    #[must_use]
    pub fn to_json(&self) -> String {
        let layers: Vec<Value> = self
            .layers
            .iter()
            .map(|l| {
                let mut o = json!({
                    "id": l.id,
                    "dataset_id": l.dataset_id,
                    "era": l.era,
                    "written": l.written,
                    "pack": l.pack.as_ref().map(|p| {
                        let mut o = json!({
                            "release": p.release,
                            "asset": p.asset,
                            "sha256": p.sha256,
                            "size": p.size,
                            "sql": p.sql,
                        });
                        if let Some(v) = &p.min_empyrean {
                            o["min_empyrean"] = v.clone().into();
                        }
                        if let Some(v) = &p.table_rows {
                            o["table_rows"] = v.clone().into();
                        }
                        if let Some(v) = &p.migrations {
                            o["migrations"] = v.clone().into();
                        }
                        if let Some(z) = &p.world_sql {
                            o["world_sql"] = json!({
                                "release": z.release,
                                "asset": z.asset,
                                "sha256": z.sha256,
                                "size": z.size,
                            });
                        }
                        o
                    }),
                });
                if let Some(m) = &l.month {
                    o["title"] = m.title.clone().into();
                    o["date"] = m.date.clone().into();
                }
                if let Some(d) = &l.digest {
                    o["digest"] = d.clone().into();
                }
                if let Some(v) = &l.version {
                    o["version"] = v.clone().into();
                }
                if let Some(r) = &l.restore {
                    o["restore"] = json!({ "digest": r.digest, "recipe": r.recipe });
                }
                o
            })
            .collect();
        let v = json!({
            "format": FORMAT,
            "world": self.world,
            "release": self.release,
            "version": self.version(),
            "previous": self.previous,
            "format_version": self.format_version,
            "builder": self.builder,
            "land": self.land.as_ref().map(|l| json!({
                "digest": l.digest,
                "content_sha256": l.content_sha256,
                "generation": l.generation,
                "recipe": l.recipe.as_ref().map(|r| json!({ "asset": r.asset, "sha256": r.sha256 })),
            })),
            "layers": layers,
        });
        let mut text = serde_json::to_string_pretty(&v).unwrap_or_default();
        text.push('\n');
        text
    }

    /// A manifest read back from its JSON, of this format whether or not it has the fields added
    /// since the format began.
    ///
    /// # Errors
    /// JSON that isn't a manifest of this format.
    pub fn parse(text: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
        if v["format"].as_u64() != Some(FORMAT) {
            return Err(format!("not a manifest of format {FORMAT}"));
        }
        let s = |v: &Value, k: &str| {
            v[k].as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("no {k}"))
        };
        let opt = |v: &Value, k: &str| v[k].as_str().map(str::to_owned);
        let mut layers = Vec::new();
        for l in v["layers"].as_array().ok_or("no layers")? {
            let pack = match &l["pack"] {
                Value::Null => None,
                p => Some(PackRef {
                    release: s(p, "release")?,
                    asset: s(p, "asset")?,
                    sha256: s(p, "sha256")?,
                    size: p["size"].as_u64().ok_or("no size")?,
                    sql: p["sql"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default(),
                    min_empyrean: opt(p, "min_empyrean"),
                    table_rows: opt(p, "table_rows"),
                    migrations: opt(p, "migrations"),
                    world_sql: match &p["world_sql"] {
                        Value::Object(_) => {
                            let z = &p["world_sql"];
                            Some(WorldSqlRef {
                                release: s(z, "release")?,
                                asset: s(z, "asset")?,
                                sha256: s(z, "sha256")?,
                                size: z["size"].as_u64().ok_or("no world SQL size")?,
                            })
                        }
                        _ => None,
                    },
                }),
            };
            layers.push(Layer {
                id: s(l, "id")?,
                month: opt(l, "title")
                    .zip(opt(l, "date"))
                    .map(|(title, date)| empyrean_content::world_migrations::Month { title, date }),
                dataset_id: s(l, "dataset_id")?,
                era: s(l, "era")?,
                written: l["written"].as_bool().unwrap_or(false),
                pack,
                digest: opt(l, "digest"),
                version: opt(l, "version"),
                restore: match &l["restore"] {
                    Value::Object(_) => Some(super::digest::RestoreRecipe {
                        digest: s(&l["restore"], "digest")?,
                        recipe: l["restore"]["recipe"].clone(),
                    }),
                    _ => None,
                },
            });
        }
        let land = match &v["land"] {
            Value::Object(_) => Some(Land {
                digest: s(&v["land"], "digest")?,
                content_sha256: opt(&v["land"], "content_sha256"),
                generation: v["land"]["generation"].as_u64(),
                recipe: match &v["land"]["recipe"] {
                    Value::Object(_) => Some(super::digest::RecipeAsset {
                        asset: s(&v["land"]["recipe"], "asset")?,
                        sha256: s(&v["land"]["recipe"], "sha256")?.to_ascii_lowercase(),
                    }),
                    _ => None,
                },
            }),
            _ => None,
        };
        Ok(Self {
            world: s(&v, "world")?,
            release: s(&v, "release")?,
            layers,
            previous: opt(&v, "previous"),
            format_version: v["format_version"].as_u64(),
            builder: opt(&v, "builder"),
            land,
        })
    }
}

/// A version, `<major>.<minor>.<patch>`, as its three numbers.
#[must_use]
pub fn version_numbers(v: &str) -> Option<(u64, u64, u64)> {
    let mut it = v.split('.');
    let mut n = || -> Option<u64> {
        let p = it.next()?;
        (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            .then(|| p.parse().ok())
            .flatten()
    };
    let out = (n()?, n()?, n()?);
    it.next().is_none().then_some(out)
}

/// What the version rule reads of a world, from its files or a manifest: its format, and each
/// layer's id, whether it is written and its digest; its land's digest; and whether every pack's
/// world SQL is zipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    pub format_version: u64,
    pub layers: Vec<(String, bool, Option<String>)>,
    pub land: Option<String>,
    /// Every pack's world SQL is zipped: always, for a world this builder releases from its files.
    pub sql_zipped: bool,
}

impl Shape {
    /// A world as its files make it.
    #[must_use]
    pub fn of_inputs(i: &Inputs) -> Self {
        Self {
            format_version: i.format_version,
            layers: i
                .layers
                .iter()
                .map(|l| {
                    let rows = l.table_rows.as_deref().filter(|_| l.packed);
                    (
                        l.id.clone(),
                        l.written,
                        Some(with_table_rows(&l.digest, rows)),
                    )
                })
                .collect(),
            land: i.land.as_ref().map(|l| l.digest.clone()),
            sql_zipped: true,
        }
    }

    /// A world as a manifest says it was; a manifest from before the format was recorded is of
    /// format 1.
    #[must_use]
    pub fn of_manifest(m: &Manifest) -> Self {
        Self {
            format_version: m.format_version.unwrap_or(1),
            layers: m
                .layers
                .iter()
                .map(|l| {
                    let rows = l.pack.as_ref().and_then(|p| p.table_rows.as_deref());
                    (
                        l.id.clone(),
                        l.written,
                        l.digest.as_deref().map(|d| with_table_rows(d, rows)),
                    )
                })
                .collect(),
            land: m.land.as_ref().map(|l| l.digest.clone()),
            sql_zipped: m
                .layers
                .iter()
                .filter_map(|l| l.pack.as_ref())
                .all(|p| p.world_sql.is_some()),
        }
    }
}

/// What the version rule compares of a written layer: its files' digest, and the digest of the
/// world's own table rows its pack carries when it carries any. A pack that comes to carry the
/// rows its files already had (an import that newly reads them) is a change of its own.
fn with_table_rows(digest: &str, table_rows: Option<&str>) -> String {
    match table_rows {
        None => digest.to_owned(),
        Some(c) => format!("{digest} table rows {c}"),
    }
}

/// What a release changes, which says which number of the version moves, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The first release.
    First,
    /// The world's format grew.
    Format(String),
    /// Its layers changed: one added, taken away, renamed, moved, or written or unwritten.
    Minor(String),
    /// A layer's files, or the land's, changed, or the packs' world SQL was newly zipped.
    Patch(String),
}

/// What changed from the world `previous` describes to `now`, and so which number moves; `None`
/// when nothing did.
///
/// # Errors
/// A world whose format went back.
pub fn change(previous: Option<&Shape>, now: &Shape) -> Result<Option<Change>, String> {
    let Some(p) = previous else {
        return Ok(Some(Change::First));
    };
    if now.format_version < p.format_version {
        return Err(format!(
            "the world's format_version went back from {} to {}",
            p.format_version, now.format_version
        ));
    }
    if now.format_version > p.format_version {
        return Ok(Some(Change::Format(format!(
            "format_version {} to {}",
            p.format_version, now.format_version
        ))));
    }
    let ids = |s: &Shape| s.layers.iter().map(|l| l.0.clone()).collect::<Vec<_>>();
    let (was, is) = (ids(p), ids(now));
    if was != is {
        let added: Vec<&String> = is.iter().filter(|i| !was.contains(i)).collect();
        let gone: Vec<&String> = was.iter().filter(|i| !is.contains(i)).collect();
        let why = match (added.is_empty(), gone.is_empty()) {
            (false, true) => format!("layers added: {}", join(&added)),
            (true, false) => format!("layers taken away: {}", join(&gone)),
            (false, false) => format!(
                "layers added: {}; taken away: {}",
                join(&added),
                join(&gone)
            ),
            (true, true) => "the layers' order changed".to_owned(),
        };
        return Ok(Some(Change::Minor(why)));
    }
    let flipped: Vec<&String> = p
        .layers
        .iter()
        .zip(&now.layers)
        .filter(|(a, b)| a.1 != b.1)
        .map(|(_, b)| &b.0)
        .collect();
    if !flipped.is_empty() {
        return Ok(Some(Change::Minor(format!(
            "written or unwritten: {}",
            join(&flipped)
        ))));
    }
    let changed: Vec<&String> = p
        .layers
        .iter()
        .zip(&now.layers)
        .filter(|(a, b)| a.2.is_none() || a.2 != b.2)
        .map(|(_, b)| &b.0)
        .collect();
    let land = p.land != now.land;
    let zipped = !p.sql_zipped && now.sql_zipped;
    if changed.is_empty() && !land && !zipped {
        return Ok(None);
    }
    let mut why = Vec::new();
    if !changed.is_empty() {
        why.push(format!("layers changed: {}", short_list(&changed)));
    }
    if land {
        why.push("the land's recipe changed".to_owned());
    }
    if zipped {
        why.push("the packs' world SQL zipped".to_owned());
    }
    Ok(Some(Change::Patch(why.join("; "))))
}

fn join(ids: &[&String]) -> String {
    ids.iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// `ids`, the first few and how many more.
fn short_list(ids: &[&String]) -> String {
    const SHOWN: usize = 6;
    if ids.len() <= SHOWN {
        return join(ids);
    }
    format!("{} and {} more", join(&ids[..SHOWN]), ids.len() - SHOWN)
}

/// The version after `previous`'s for `change`. A world below 1.0 stays there when its format
/// grows: the minor number moves, as it does for its layers.
///
/// # Errors
/// A previous release whose version isn't `<major>.<minor>.<patch>`.
pub fn next_version(previous: Option<&Manifest>, change: &Change) -> Result<String, String> {
    let (a, b, c) = match previous {
        None => return Ok("0.1.0".to_owned()),
        Some(p) => version_numbers(p.version())
            .ok_or_else(|| format!("the previous release {} isn't vX.Y.Z", p.release))?,
    };
    Ok(match change {
        Change::First => "0.1.0".to_owned(),
        Change::Format(_) if a > 0 => format!("{}.0.0", a + 1),
        Change::Format(_) | Change::Minor(_) => format!("{a}.{}.0", b + 1),
        Change::Patch(_) => format!("{a}.{b}.{}", c + 1),
    })
}

/// What a release must be after `previous` for the world `now`: its version and why; `None` when
/// nothing changed.
///
/// # Errors
/// A world whose format went back, or a previous release that isn't numbered.
pub fn planned(
    previous: Option<&Manifest>,
    now: &Shape,
) -> Result<Option<(String, Change)>, String> {
    let shape = previous.map(Shape::of_manifest);
    match change(shape.as_ref(), now)? {
        None => Ok(None),
        Some(c) => Ok(Some((next_version(previous, &c)?, c))),
    }
}

impl std::fmt::Display for Change {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::First => f.write_str("the first release"),
            Self::Format(w) => write!(f, "a new format: {w}"),
            Self::Minor(w) => write!(f, "minor: {w}"),
            Self::Patch(w) => write!(f, "patch: {w}"),
        }
    }
}

/// What is wrong with release `now` after `previous`: a version that isn't the rule's, and a
/// layer whose pack or digest changed but whose version didn't move, or that names a version
/// after the release's. Empty when nothing is.
#[must_use]
pub fn version_faults(previous: Option<&Manifest>, now: &Manifest) -> Vec<String> {
    let mut out = Vec::new();
    match planned(previous, &Shape::of_manifest(now)) {
        Err(e) => out.push(e),
        Ok(None) => out.push(format!(
            "nothing changed since {}, so there is nothing to release",
            previous.map_or("the last release", |p| p.release.as_str())
        )),
        Ok(Some((v, why))) if v != now.version() => out.push(format!(
            "{} should be v{v} ({why}), by the version rule",
            now.release
        )),
        Ok(Some(_)) => {}
    }
    let Some(released) = version_numbers(now.version()) else {
        out.push(format!("{} isn't vX.Y.Z", now.release));
        return out;
    };
    for l in &now.layers {
        let v = now.layer_version(l);
        match version_numbers(v) {
            Some(n) if n > released => out.push(format!(
                "{}: version {v} is after the release's {}",
                l.id,
                now.version()
            )),
            Some(_) => {}
            None => out.push(format!("{}: version {v} isn't X.Y.Z", l.id)),
        }
        let Some(p) = previous else { continue };
        let Some(was) = p.layers.iter().find(|w| w.id == l.id) else {
            continue;
        };
        let sha = |l: &Layer| l.pack.as_ref().map(|p| p.sha256.clone());
        let moved = sha(was) != sha(l) || was.digest.is_none() || was.digest != l.digest;
        let then = p.layer_version(was);
        if moved && version_numbers(v) <= version_numbers(then) {
            out.push(format!(
                "{}: its {} changed since {} but its version {v} didn't move past {then}",
                l.id,
                if sha(was) == sha(l) { "files" } else { "pack" },
                p.release
            ));
        }
    }
    out
}

/// Lowercase hex.
pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What a release is: the world's own name (its `world.toml`'s `key`), the release's tag, the
/// dereth commit building it when named, the world's files' digests, and the manifest of the
/// release before.
#[derive(Debug, Clone, Copy)]
pub struct ReleaseOf<'a> {
    pub key: &'a str,
    pub release: &'a str,
    pub builder: Option<&'a str>,
    pub inputs: &'a Inputs,
    pub previous: Option<&'a Manifest>,
    /// The land's recipe, which the release carries as a file of its own for a world that names
    /// its land by format and recipe.
    pub recipe: Option<&'a dereth_pack::land::Recipe>,
}

/// A world's release: every layer folded and checked once, the packs of the written layers whose
/// worlds aren't packed already written into `out`, and the manifest. `open` reads the world's
/// layers afresh (once for the fold, then once for each pack); `table_rows_at` is the world's own
/// table rows up to a layer ([`super::table_rows_of`]); `migrations_at` is what becomes of
/// characters' things up to a layer ([`empyrean_world_db::world::migrations_at`]); `calendar_at` is when the world's
/// calendar starts, for a layer played in an era ([`super::calendar_of`]); `of` says which world and
/// release it is, and what came before.
///
/// # Errors
/// A version that isn't the rule's, a world that doesn't read, any error a check finds, a
/// manifest of another world, a layer whose world folds otherwise the second time, digests of
/// other layers than the fold's, and files that can't be written.
pub fn release(
    open: &dyn Fn() -> Result<empyrean_world_db::layers::Folding, String>,
    keys_at: &dyn Fn(&str) -> Result<Option<empyrean_common::world_keys::WorldKeys>, String>,
    calendar_at: &dyn Fn(
        empyrean_common::era::EraId,
    ) -> Result<Option<empyrean_common::calendar::WorldCalendar>, String>,
    table_rows_at: &dyn Fn(&str) -> Result<Vec<empyrean_content::world_tables::TableRows>, String>,
    migrations_at: &dyn Fn(
        &str,
    ) -> Result<
        Vec<empyrean_content::world_migrations::LayerMigrations>,
        String,
    >,
    of: &ReleaseOf<'_>,
    out: &Path,
) -> Result<Manifest, String> {
    let (key, release, previous) = (of.key, of.release, of.previous);
    if let Some(p) = previous {
        if p.world != key {
            return Err(format!(
                "the previous manifest is of {}, not {key}",
                p.world
            ));
        }
        if p.release == release {
            return Err(format!("the previous manifest is of {release} itself"));
        }
    }
    let version = release
        .strip_prefix('v')
        .filter(|v| version_numbers(v).is_some())
        .ok_or_else(|| format!("{release} isn't vX.Y.Z"))?;
    match planned(previous, &Shape::of_inputs(of.inputs))? {
        None => {
            return Err(format!(
                "nothing changed since {}, so there is nothing to release",
                previous.map_or("the last release", |p| p.release.as_str())
            ))
        }
        Some((v, _)) if v != version => {
            return Err(format!(
                "{release} isn't the next version: the rule gives v{v} after {}",
                previous.map_or("no release", |p| p.release.as_str())
            ))
        }
        Some(_) => {}
    }
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let folding = open()?;
    let ids = folding.ids.clone();
    let written = folding.written().to_vec();
    let digests: Vec<&str> = of.inputs.layers.iter().map(|l| l.id.as_str()).collect();
    if digests != ids.iter().map(String::as_str).collect::<Vec<_>>()
        || of
            .inputs
            .layers
            .iter()
            .map(|l| l.written)
            .collect::<Vec<_>>()
            != written
    {
        return Err("the world's files name other layers than its fold has".into());
    }
    // Every world packed already, by its dataset id and the table rows its pack carries: the
    // previous release's, then this one's.
    let mut packed: BTreeMap<String, PackRef> = BTreeMap::new();
    if let Some(p) = previous {
        for l in &p.layers {
            if let Some(pack) = &l.pack {
                packed
                    .entry(pack_key(
                        &l.dataset_id,
                        pack.table_rows.as_deref(),
                        pack.migrations.as_deref(),
                    ))
                    .or_insert_with(|| pack.clone());
            }
        }
    }
    // The one fold: each layer's dataset id.
    let mut datasets: Vec<Option<(String, &'static str)>> = vec![None; ids.len()];
    let mut failure: Option<String> = None;
    let checks = folding.check_each(&mut |n, c| {
        if failure.is_some() {
            return;
        }
        let era = c.era.name();
        match dataset_of_world(c) {
            Ok((dataset, _)) => datasets[n] = Some((hex(&dataset), era)),
            Err(e) => failure = Some(format!("{}: {e}", ids[n])),
        }
    });
    if let Some(e) = failure {
        return Err(e);
    }
    let errors: Vec<String> = checks
        .iter()
        .flat_map(|l| {
            l.errors()
                .into_iter()
                .map(move |e| format!("{}: {e}", l.id))
        })
        .collect();
    if !errors.is_empty() {
        return Err(format!(
            "the world has errors; nothing released:\n{}",
            errors.join("\n")
        ));
    }
    // One pack serves every layer of its world, so those layers must carry the same keys.
    let keys = layer_keys(&ids, &datasets, keys_at)?;
    // Each layer's world, a layer that changes nothing having the world below it, and the world's
    // own table rows up to it, which its pack carries too.
    let mut worlds: Vec<(String, &'static str)> = Vec::with_capacity(ids.len());
    for (n, id) in ids.iter().enumerate() {
        let world = datasets[n]
            .clone()
            .or_else(|| worlds.last().cloned())
            .ok_or_else(|| format!("{id}: no world"))?;
        worlds.push(world);
    }
    let rows: Vec<Vec<empyrean_content::world_tables::TableRows>> = ids
        .iter()
        .map(|id| table_rows_at(id))
        .collect::<Result<_, _>>()?;
    let migrations: Vec<Vec<empyrean_content::world_migrations::LayerMigrations>> = ids
        .iter()
        .map(|id| migrations_at(id))
        .collect::<Result<_, _>>()?;
    let key_of = |n: usize| {
        pack_key(
            &worlds[n].0,
            super::table_rows_digest(&rows[n]).as_deref(),
            super::migrations_digest(&migrations[n]).as_deref(),
        )
    };
    // The layers a release packs whose worlds need one.
    let mut to_pack: BTreeMap<String, usize> = BTreeMap::new();
    for n in 0..ids.len() {
        if of.inputs.layers[n].packed && !packed.contains_key(&key_of(n)) {
            to_pack.entry(key_of(n)).or_insert(n);
        }
    }
    // Each pack, its layer's world folded again on its own.
    for (key, &n) in &to_pack {
        let id = &worlds[n].0;
        let c = open()?.checked_content_at(n)?;
        let (dataset, c) = dataset_of_world(c).map_err(|e| format!("{}: {e}", ids[n]))?;
        if hex(&dataset) != *id {
            return Err(format!(
                "{}: its world folded on its own is dataset {}, not the fold's {id}",
                ids[n],
                hex(&dataset)
            ));
        }
        let calendar = calendar_at(c.era)?;
        let p = pack_layer(
            &c,
            dataset,
            keys[n].as_ref(),
            calendar.as_ref(),
            &rows[n],
            &migrations[n],
            &ids[n],
            release,
            out,
        )?;
        packed.insert(key.clone(), p);
    }
    // A pack an earlier release made before releases zipped the world SQL: its world SQL zipped
    // in this release, from its layer's world folded again on its own.
    let mut unzipped: BTreeMap<String, usize> = BTreeMap::new();
    for n in 0..ids.len() {
        let key = key_of(n);
        if packed.get(&key).is_some_and(|p| p.world_sql.is_none()) {
            unzipped.entry(key).or_insert(n);
        }
    }
    for (key, &n) in &unzipped {
        let c = open()?.checked_content_at(n)?;
        let (dataset, c) = dataset_of_world(c).map_err(|e| format!("{}: {e}", ids[n]))?;
        if hex(&dataset) != worlds[n].0 {
            return Err(format!(
                "{}: its world folded on its own is dataset {}, not the fold's {}",
                ids[n],
                hex(&dataset),
                worlds[n].0
            ));
        }
        let s = crate::world_sql::write(&c)?;
        let zipped = zip_world_sql(&ids[n], &s.world, release, out)?;
        if let Some(p) = packed.get_mut(key) {
            p.world_sql = Some(zipped);
        }
    }
    let mut layers = Vec::with_capacity(ids.len());
    for (n, id) in ids.iter().enumerate() {
        let (dataset, era) = worlds[n].clone();
        let pack = packed.get(&key_of(n)).cloned();
        let digest = of.inputs.layers[n].digest.clone();
        // It keeps the version it had while neither its files nor its pack changed.
        let kept = previous.and_then(|p| {
            p.layers
                .iter()
                .find(|l| {
                    l.id == *id
                        && l.digest.as_deref() == Some(digest.as_str())
                        && l.pack.as_ref().map(|p| &p.sha256) == pack.as_ref().map(|p| &p.sha256)
                })
                .map(|l| p.layer_version(l).to_owned())
        });
        layers.push(Layer {
            id: id.clone(),
            month: of.inputs.layers[n].month.clone(),
            dataset_id: dataset.clone(),
            era: era.to_owned(),
            written: written.get(n).copied().unwrap_or(false),
            pack,
            digest: Some(digest),
            version: Some(kept.unwrap_or_else(|| version.to_owned())),
            restore: of.inputs.layers[n].restore.clone(),
        });
    }
    let manifest = Manifest {
        world: key.to_owned(),
        release: release.to_owned(),
        layers,
        previous: previous.map(|p| p.release.clone()),
        format_version: Some(of.inputs.format_version),
        builder: of.builder.map(str::to_owned),
        land: of.inputs.land.clone(),
    };
    let faults = version_faults(previous, &manifest);
    if !faults.is_empty() {
        return Err(format!("nothing released:\n{}", faults.join("\n")));
    }
    let mut manifest = manifest;
    if let (Some(land), Some(recipe)) = (manifest.land.as_mut(), of.recipe) {
        // Only the recipe the land's digest names: a host checks it against that digest.
        if recipe.release_digest()?.as_deref() != Some(land.digest.as_str()) {
            return Err("the land's recipe is not the one its digest names".into());
        }
        let text = recipe.text();
        write(out, dereth_pack::land::RECIPE, text.as_bytes())?;
        land.recipe = Some(super::digest::RecipeAsset {
            asset: dereth_pack::land::RECIPE.to_owned(),
            sha256: hex(&Sha256::digest(text.as_bytes())),
        });
    }
    write(out, "manifest.json", manifest.to_json().as_bytes())?;
    write_sums(out)?;
    Ok(manifest)
}

/// Each layer's world keys (`keys_at`), refused when two layers of one world (a dataset id of
/// `datasets`, a layer without one having the world below it) carry different keys: their one
/// pack can carry only one.
fn layer_keys(
    ids: &[String],
    datasets: &[Option<(String, &'static str)>],
    keys_at: &dyn Fn(&str) -> Result<Option<empyrean_common::world_keys::WorldKeys>, String>,
) -> Result<Vec<Option<empyrean_common::world_keys::WorldKeys>>, String> {
    let named = |k: &Option<empyrean_common::world_keys::WorldKeys>| {
        k.as_ref()
            .map_or_else(|| "none".to_owned(), |k| format!("{}'s", k.checkpoint))
    };
    let mut first: BTreeMap<&str, usize> = BTreeMap::new();
    let mut below: Option<&str> = None;
    let mut keys = Vec::with_capacity(ids.len());
    for (n, id) in ids.iter().enumerate() {
        let k = keys_at(id)?;
        let dataset = datasets[n].as_ref().map(|(d, _)| d.as_str()).or(below);
        if let Some(d) = dataset {
            let m = *first.entry(d).or_insert(n);
            let k0: &Option<empyrean_common::world_keys::WorldKeys> =
                if m == n { &k } else { &keys[m] };
            if *k0 != k {
                return Err(format!(
                    "{} and {id} have one world (dataset {d}) but not the same world keys ({} against {}), so one pack can't serve both; nothing released",
                    ids[m],
                    named(k0),
                    named(&k)
                ));
            }
        }
        below = dataset;
        keys.push(k);
    }
    Ok(keys)
}

/// A layer's world numbered by rule, and its dataset id: the hash of its rows as written.
fn dataset_of_world(
    mut c: empyrean_content::WorldContent,
) -> Result<([u8; 16], empyrean_content::WorldContent), String> {
    empyrean_world_db::number(&mut c);
    let files = empyrean_world_db::write(&c, default_stamp())?;
    Ok((dataset_of(&files), c))
}

/// What a pack is known by among a release's: the dataset id of its world, and the digests of the
/// world's own table rows and of what becomes of characters' things it carries, when it carries
/// any. A layer that only migrates characters' things has a pack of its own.
fn pack_key(dataset: &str, table_rows: Option<&str>, migrations: Option<&str>) -> String {
    let mut key = dataset.to_owned();
    if let Some(c) = table_rows {
        key.push_str(&format!(" table rows {c}"));
    }
    if let Some(m) = migrations {
        key.push_str(&format!(" migrations {m}"));
    }
    key
}

/// Layer `layer`'s pack and its world SQL written into `out`, for release `release`.
#[allow(clippy::too_many_arguments)]
fn pack_layer(
    c: &empyrean_content::WorldContent,
    dataset: [u8; 16],
    keys: Option<&empyrean_common::world_keys::WorldKeys>,
    calendar: Option<&empyrean_common::calendar::WorldCalendar>,
    table_rows: &[empyrean_content::world_tables::TableRows],
    migrations: &[empyrean_content::world_migrations::LayerMigrations],
    layer: &str,
    release: &str,
    out: &Path,
) -> Result<PackRef, String> {
    let (bytes, _) = c
        .to_pack_keyed(dataset, keys, calendar, table_rows, migrations)
        .map_err(|e| format!("{layer}: {e}"))?;
    let asset = format!("{layer}.pack");
    write(out, &asset, &bytes)?;
    let sha256 = hex(&Sha256::digest(&bytes));
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    drop(bytes);
    let s = crate::world_sql::write(c)?;
    let mut sql = Vec::new();
    for (suffix, text) in [("world.sql", &s.world), ("empyrean.sql", &s.empyrean)] {
        let name = format!("{layer}.{suffix}");
        write(out, &name, text.as_bytes())?;
        sql.push(name);
    }
    let world_sql = zip_world_sql(layer, &s.world, release, out)?;
    Ok(PackRef {
        release: release.to_owned(),
        asset,
        sha256,
        size,
        sql,
        min_empyrean: Some(EMPYREAN.to_owned()),
        table_rows: super::table_rows_digest(table_rows),
        migrations: super::migrations_digest(migrations),
        world_sql: Some(world_sql),
    })
}

/// Layer `layer`'s world SQL `sql` zipped into `out` as `<layer>.world.sql.zip`, its one file
/// `<layer>.world.sql`, for release `release`. The zip's file carries no time of its own.
fn zip_world_sql(layer: &str, sql: &str, release: &str, out: &Path) -> Result<WorldSqlRef, String> {
    use std::io::Write as _;
    let asset = format!("{layer}.world.sql.zip");
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default())
        .large_file(sql.len() >= 1 << 32);
    let zipped = zip
        .start_file(format!("{layer}.world.sql"), options)
        .and_then(|()| zip.write_all(sql.as_bytes()).map_err(Into::into))
        .and_then(|()| zip.finish())
        .map_err(|e| format!("{asset}: {e}"))?
        .into_inner();
    write(out, &asset, &zipped)?;
    Ok(WorldSqlRef {
        release: release.to_owned(),
        asset,
        sha256: hex(&Sha256::digest(sql.as_bytes())),
        size: u64::try_from(sql.len()).unwrap_or(u64::MAX),
    })
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// `SHA256SUMS` over every file in `dir` but itself, by name.
fn write_sums(dir: &Path) -> Result<(), String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n != "SHA256SUMS")
        .collect();
    names.sort();
    let mut text = String::new();
    for n in names {
        let path = dir.join(&n);
        let mut h = Sha256::new();
        let mut f = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        std::io::copy(&mut f, &mut h).map_err(|e| format!("{}: {e}", path.display()))?;
        text.push_str(&format!("{}  {n}\n", hex(&h.finalize())));
    }
    write(dir, "SHA256SUMS", text.as_bytes())
}

/// The world's own name: its `world.toml`'s `key`.
///
/// # Errors
/// A world file that doesn't read, or has no key.
pub fn key_of(world: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(world).map_err(|e| format!("{}: {e}", world.display()))?;
    let t: toml::Table = text
        .parse()
        .map_err(|e| format!("{}: {e}", world.display()))?;
    t.get("key")
        .and_then(toml::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{}: no key", world.display()))
}

/// The manifest at `path`.
fn read_manifest(path: &Path) -> Result<Manifest, String> {
    std::fs::read_to_string(path)
        .map_err(|e| format!("{}: {e}", path.display()))
        .and_then(|t| Manifest::parse(&t).map_err(|e| format!("{}: {e}", path.display())))
}

/// What `plan` prints: the version the next release takes and why (`null` when nothing changed),
/// and every layer's digest, whether it is written and whether it changed since `previous`.
///
/// # Errors
/// A world whose format went back, or a previous release that isn't numbered.
pub fn plan_json(
    key: &str,
    previous: Option<&Manifest>,
    inputs: &Inputs,
) -> Result<String, String> {
    let now = Shape::of_inputs(inputs);
    let plan = planned(previous, &now)?;
    let was = |id: &str| previous.and_then(|p| p.layers.iter().find(|l| l.id == id));
    let layers: Vec<Value> = inputs
        .layers
        .iter()
        .map(|l| {
            let changed = was(&l.id).is_none_or(|w| w.digest.as_deref() != Some(&l.digest));
            json!({ "id": l.id, "written": l.written, "digest": l.digest, "changed": changed })
        })
        .collect();
    let (version, why) = match &plan {
        None => (Value::Null, Value::Null),
        Some((v, c)) => (Value::from(v.clone()), Value::from(c.to_string())),
    };
    let v = json!({
        "world": key,
        "previous": previous.map(|p| p.release.clone()),
        "version": version,
        "why": why,
        "format_version": inputs.format_version,
        "land": inputs.land.as_ref().map(|l| json!({
            "digest": l.digest,
            "content_sha256": l.content_sha256,
            "generation": l.generation,
        })),
        "layers": layers,
    });
    let mut text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

pub(super) fn run_plan(args: &[String]) -> Result<bool, String> {
    let mut world: Option<PathBuf> = None;
    let mut previous: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--world" => world = Some(value()?.into()),
            "--previous" => previous = Some(value()?.into()),
            _ => return Err(super::USAGE.into()),
        }
    }
    let world = world.ok_or(super::USAGE)?;
    let previous = previous.map(|p| read_manifest(&p)).transpose()?;
    let key = key_of(&world)?;
    let inputs = super::digest::inputs_of(&world)?;
    print!("{}", plan_json(&key, previous.as_ref(), &inputs)?);
    Ok(true)
}

pub(super) fn run(args: &[String]) -> Result<bool, String> {
    let mut world: Option<PathBuf> = None;
    let mut version: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let mut previous: Option<PathBuf> = None;
    let mut builder: Option<String> = None;
    let mut dumps: Option<PathBuf> = None;
    let mut dats: Vec<PathBuf> = Vec::new();
    let mut captures: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--world" => world = Some(value()?.into()),
            "--captures" => captures = Some(value()?.into()),
            "--version" => version = Some(value()?),
            "--out" => out = Some(value()?.into()),
            "--previous" => previous = Some(value()?.into()),
            "--builder" => builder = Some(value()?),
            "--dumps" => dumps = Some(value()?.into()),
            "--dats" => dats.push(value()?.into()),
            _ => return Err(super::USAGE.into()),
        }
    }
    let (Some(world), Some(version), Some(out)) = (world, version, out) else {
        return Err(super::USAGE.into());
    };
    if super::own::over_months(&world, None)?.last().is_some() {
        return Err(
            "the world has textures, models, looks or land of its own, which a release can't carry: publish the world's folder as it is, and others host it from that"
                .into(),
        );
    }
    let previous = previous.map(|p| read_manifest(&p)).transpose()?;
    let key = key_of(&world)?;
    let inputs = super::digest::inputs_of(&world)?;
    let version = if version == "next" {
        match planned(previous.as_ref(), &Shape::of_inputs(&inputs))? {
            Some((v, _)) => v,
            None => {
                return Err(format!(
                    "nothing changed since {}, so there is nothing to release",
                    previous
                        .as_ref()
                        .map_or("the last release", |p| p.release.as_str())
                ))
            }
        }
    } else {
        version
    };
    // A world that names its land by format and recipe carries its recipe in each release.
    let recipe = match &inputs.land {
        Some(_) if inputs.format_version >= u64::from(dereth_pack::land::LAND_BY_FORMAT) => {
            Some(dereth_pack::land::Recipe::of_world(&world)?)
        }
        _ => None,
    };
    let open = || super::open_with(&world, dumps.as_deref(), &dats, captures.as_deref());
    let keys_at = |layer: &str| Ok(super::cutover::keys_at(&world, layer)?.and_then(|(_, k)| k));
    let calendar_at = |era| super::calendar_of(&world, era);
    let table_rows_at = |layer: &str| super::table_rows_of(&world, Some(layer));
    let migrations_at = |layer: &str| empyrean_world_db::world::migrations_at(&world, layer);
    let tag = format!("v{version}");
    let m = release(
        &open,
        &keys_at,
        &calendar_at,
        &table_rows_at,
        &migrations_at,
        &ReleaseOf {
            key: &key,
            release: &tag,
            builder: builder.as_deref(),
            inputs: &inputs,
            previous: previous.as_ref(),
            recipe: recipe.as_ref(),
        },
        &out,
    )?;
    let new = m
        .layers
        .iter()
        .filter_map(|l| l.pack.as_ref())
        .filter(|p| p.release == m.release)
        .map(|p| p.asset.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    println!(
        "{}: {} layers, {} packed in it ({}), {} in earlier releases, {} with none",
        m.release,
        m.layers.len(),
        new.len(),
        new.into_iter().collect::<Vec<_>>().join(", "),
        m.layers
            .iter()
            .filter(|l| l.pack.as_ref().is_some_and(|p| p.release != m.release))
            .count(),
        m.layers.iter().filter(|l| l.pack.is_none()).count(),
    );
    Ok(true)
}
