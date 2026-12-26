//! `empyrean-import fetch` for a world kept in a repository of its own: one layer's pack, from the
//! release the line follows. A plain fetch takes Dereth's own end of retail (`dereth-eor`), and
//! `--era` the era's own line (`dereth-launch`, `dereth-infiltration`, `dereth-eor`,
//! `newdereth-emergence`); ACE's world databases are fetched by naming them ([`crate::fetch`]).
//!
//! ```text
//! empyrean-import fetch [--world <line> | --era <era>] [--layer <id>] [--version <n> | --latest] [--dir <folder>] [--pack [--out <world.pack>]] [--progress]
//! ```
//!
//! A line (`empyrean_common::world_release::WORLD_REPOS`) is a repository and the layer it serves (a
//! layer it names, or the newest written layer of the release). With no version named it takes the
//! newest published release whose pack for that layer this Empyrean serves (the pack's
//! `min_empyrean`), saying which newer releases wait for a newer Empyrean; each manifest is checked
//! against the SHA-256 GitHub publishes. `--layer` serves another of the world's layers, and
//! `--version` or `--latest` another release, fetched even when it needs a newer Empyrean, which it
//! says.
//!
//! The release's `manifest.json` names every layer, its world's dataset id and era, and the release
//! and asset holding its pack ([`crate::world::release`]). `fetch` reads it, refuses a manifest of
//! another world or release, and downloads the one pack the layer names, which may be in an earlier
//! release; the pack must have the manifest's SHA-256, dataset id and era. A layer whose world no
//! release packs is refused: it is built with `world build` from the repository at that release.
//! A pack is cached by its world's dataset id, so layers and releases of one world share the file;
//! a cached pack is used again once its dataset id is checked, and the manifest is kept beside it
//! (`<world>-<tag>.manifest.json`), which is how the tests find the release they pin. `--pack`
//! copies the pack to `--out` (`world.pack` when left out). `--progress` says how far the download is
//! ([`crate::steps`]).
//!
//! With `DERETH_WORLD_RELEASES` naming a folder of releases
//! ([`world_release::RELEASES_VAR`]), the releases are read from it in place of GitHub's
//! ([`Folder`]), with the same checks: for a release tried out before it is published.

use std::path::{Path, PathBuf};

use empyrean_common::world_release::{self, WorldRepo, MANIFEST};

use crate::fetch::{read_telling, sha256_of, verify, Expected, Release, Version};
use crate::steps::Steps;
use crate::world::release::{Layer, Manifest};

/// The largest pack `fetch` accepts: GitHub's largest asset (an end-of-retail pack is about
/// 110 MB).
const PACK_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

/// The largest manifest `fetch` accepts.
const MANIFEST_LIMIT: u64 = 16 * 1024 * 1024;

/// `fetch`'s options for a world repository's line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoOptions {
    pub line: &'static WorldRepo,
    /// The layer served: the line's own unless `--layer` names another; empty for the newest
    /// written layer of the release.
    pub layer: String,
    /// The release: [`Version::Pinned`] (none named) for the newest this Empyrean serves.
    pub version: Version,
    /// Where to cache the pack instead of the per-user cache folder.
    pub dir: Option<PathBuf>,
    /// Where `--pack` copies the pack.
    pub out: Option<PathBuf>,
}

/// Whether `args` (after `fetch`) ask for a world repository's line: one named with `--world`, or
/// none named at all, as a plain fetch or one by `--era` asks. Only a `--world` naming one of ACE's
/// world databases ([`world_release::WORLDS`]) takes ACE's.
#[must_use]
pub fn names_a_repo(args: &[String]) -> bool {
    match args.iter().position(|a| a == "--world") {
        Some(k) => args
            .get(k + 1)
            .is_some_and(|w| WorldRepo::by_id(w).is_some()),
        None => true,
    }
}

/// The world repository's line era `era` plays from unless its operator names another: Dereth's
/// own worlds for Launch, Infiltration and the end of retail, New Dereth's for New Dereth.
#[must_use]
pub const fn line_for_era(era: dereth_primitives::EraId) -> &'static WorldRepo {
    use dereth_primitives::EraId;
    match era {
        EraId::Launch => &world_release::DERETH_LAUNCH,
        EraId::Infiltration => &world_release::DERETH_INFILTRATION,
        EraId::Eor => &world_release::DERETH_EOR,
        EraId::NewDereth => &world_release::NEW_DERETH_EMERGENCE,
    }
}

/// Reads the options for a world repository's line (the arguments after `fetch`).
///
/// # Errors
/// An argument the line doesn't take, or a value that doesn't read.
pub fn parse_args(args: &[String]) -> Result<RepoOptions, String> {
    let mut line = None;
    let mut era = None;
    let mut layer = None;
    let mut version = Version::Pinned;
    let mut dir = None;
    let mut pack = false;
    let mut out = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--latest" | "--version" if version != Version::Pinned => {
                return Err("give one of --version and --latest".into());
            }
            "--latest" => version = Version::Latest,
            "--version" => {
                let v = value()?;
                let tag = world_release::parse_tag(&v)
                    .ok_or_else(|| format!("--version wants a release such as 0.1.0, got {v:?}"))?;
                version = Version::Tag(tag);
            }
            "--world" => {
                let v = value()?;
                line = Some(
                    WorldRepo::by_id(&v)
                        .ok_or_else(|| format!("{v:?} is not a world repository's line"))?,
                );
            }
            "--era" => {
                let v = value()?;
                era = Some(dereth_primitives::EraId::parse(&v).ok_or_else(|| {
                    format!("--era wants launch, infiltration, eor or newdereth, got {v:?}")
                })?);
            }
            "--layer" => layer = Some(value()?),
            "--dir" => dir = Some(PathBuf::from(value()?)),
            "--pack" => pack = true,
            "--out" => out = Some(PathBuf::from(value()?)),
            "--report" => {
                return Err(
                    "--report does not apply to a world repository's line: it goes with ACE's world databases (--world patches, 16py)"
                        .into(),
                );
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    // A plain fetch takes the end of retail's.
    let line = match (line, era) {
        (Some(_), Some(_)) => return Err("give one of --era and --world".into()),
        (Some(line), None) => line,
        (None, Some(era)) => line_for_era(era),
        (None, None) => &world_release::DERETH_EOR,
    };
    if !pack && out.is_some() {
        return Err("--out goes with --pack".into());
    }
    Ok(RepoOptions {
        line,
        layer: layer.unwrap_or_else(|| line.layer.to_owned()),
        version,
        dir,
        out: pack.then(|| out.unwrap_or_else(|| PathBuf::from("world.pack"))),
    })
}

/// What fetching takes from the network: GitHub's answer about a release, and a file's bytes, at
/// most `limit` of them.
pub trait Get {
    /// The text at `url` (a releases API answer).
    ///
    /// # Errors
    /// A request that fails, said for someone who has to act on it.
    fn json(&self, url: &str) -> Result<String, String>;
    /// The bytes at `url`.
    ///
    /// # Errors
    /// A request that fails, or a file over `limit`.
    fn bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String>;
    /// What getting the file at `url` is, said: `downloading <url>`.
    fn getting(&self, url: &str) -> String {
        format!("downloading {url}")
    }
}

/// The release's manifest asset from GitHub's releases API answer: its tag, its address and the
/// SHA-256 GitHub publishes for it.
///
/// # Errors
/// An answer that isn't a release, or a release with no manifest.
pub fn parse_manifest_asset(json: &str) -> Result<Release, String> {
    let v: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| format!("GitHub's release answer is not JSON: {e}"))?;
    let raw_tag = v["tag_name"]
        .as_str()
        .ok_or("GitHub's release answer has no tag_name")?;
    let tag = world_release::parse_tag(raw_tag)
        .ok_or_else(|| format!("the release tag {raw_tag:?} is not a version such as v0.1.0"))?;
    let asset = v["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|a| a["name"].as_str() == Some(MANIFEST)))
        .ok_or_else(|| format!("release {tag} has no {MANIFEST}"))?;
    let url = asset["browser_download_url"]
        .as_str()
        .ok_or_else(|| format!("{MANIFEST} has no download address"))?
        .to_owned();
    let expected = match asset["digest"].as_str() {
        Some(d) => {
            let hex = d.strip_prefix("sha256:").unwrap_or(d).to_ascii_lowercase();
            if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!(
                    "{MANIFEST}'s published digest {d:?} is not a SHA-256"
                ));
            }
            Expected::Published(hex)
        }
        None => Expected::Unknown,
    };
    Ok(Release { tag, url, expected })
}

/// The releases of GitHub's releases list answer that carry a manifest, newest first: drafts,
/// pre-releases and releases with no manifest or no version for a tag are passed over.
///
/// # Errors
/// An answer that isn't a list of releases.
pub fn parse_release_list(json: &str) -> Result<Vec<Release>, String> {
    let v: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| format!("GitHub's releases answer is not JSON: {e}"))?;
    let list = v
        .as_array()
        .ok_or("GitHub's releases answer is not a list of releases")?;
    let mut out: Vec<Release> = list
        .iter()
        .filter(|r| r["draft"].as_bool() != Some(true) && r["prerelease"].as_bool() != Some(true))
        .filter_map(|r| parse_manifest_asset(&r.to_string()).ok())
        .collect();
    out.sort_by_key(|r| std::cmp::Reverse(numbers(&r.tag)));
    Ok(out)
}

/// Release `release`'s manifest, fetched through `get` and checked: its SHA-256, and that it is of
/// `line`'s world and of that release. Its text and what it says.
fn read_release(
    line: &WorldRepo,
    release: &Release,
    get: &dyn Get,
) -> Result<(String, Manifest), String> {
    let bytes = get.bytes(&release.url, MANIFEST_LIMIT)?;
    verify(release, MANIFEST, &sha256_of(&bytes))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{MANIFEST} is not text"))?;
    let manifest = Manifest::parse(&text).map_err(|e| format!("{MANIFEST}: {e}"))?;
    if manifest.world != line.key() {
        return Err(format!(
            "{} {}'s {MANIFEST} is of {}",
            line.key(),
            release.tag,
            manifest.world
        ));
    }
    if manifest.release != release.tag {
        return Err(format!(
            "{} {}'s {MANIFEST} is of {}",
            line.key(),
            release.tag,
            manifest.release
        ));
    }
    Ok((text, manifest))
}

/// The layer `id` of `manifest`, or its newest written layer for an empty `id`.
fn served_layer<'m>(manifest: &'m Manifest, id: &str) -> Result<&'m Layer, String> {
    if id.is_empty() {
        newest_written(manifest)
    } else {
        layer_of(manifest, id)
    }
}

/// The Empyrean `layer`'s pack needs when this one (`have`) is older: `None` when this one serves
/// it, or the layer has no pack. A minimum that isn't a version is taken for one this can't serve.
#[must_use]
pub fn needs_newer(layer: &Layer, have: &str) -> Option<String> {
    use dereth_world_release::ServerVersion;
    let needs = layer.pack.as_ref()?.min_empyrean.as_deref()?;
    let too_old = match (ServerVersion::parse(needs), ServerVersion::parse(have)) {
        (Some(needs), Some(have)) => have < needs,
        _ => true,
    };
    too_old.then(|| needs.to_owned())
}

/// The release `opts` names, its manifest read and checked: a tag, the newest, or with none named
/// the newest whose pack for the layer this Empyrean (`have`) serves. What it passes over, and a
/// named release that needs a newer Empyrean, it says.
fn chosen_release(
    opts: &RepoOptions,
    have: &str,
    get: &dyn Get,
) -> Result<(Release, String, Manifest), String> {
    let line = opts.line;
    let one = |release: Release| -> Result<(Release, String, Manifest), String> {
        let (text, manifest) = read_release(line, &release, get)?;
        if let Some(needs) = needs_newer(served_layer(&manifest, &opts.layer)?, have) {
            println!(
                "{} {} needs Empyrean {needs} (this is {have}): fetched as asked",
                line.key(),
                release.tag
            );
        }
        Ok((release, text, manifest))
    };
    match &opts.version {
        Version::Tag(t) => one(parse_manifest_asset(
            &get.json(&line.release_api(Some(t)))?,
        )?),
        Version::Latest => one(parse_manifest_asset(&get.json(&line.release_api(None))?)?),
        Version::Pinned => {
            let mut waiting = Vec::new();
            for release in parse_release_list(&get.json(&line.releases_api())?)? {
                let (text, manifest) = read_release(line, &release, get)?;
                match needs_newer(served_layer(&manifest, &opts.layer)?, have) {
                    Some(needs) => {
                        println!(
                            "{} {} needs Empyrean {needs} (this is {have}): it waits for a newer Empyrean",
                            line.key(),
                            release.tag
                        );
                        waiting.push(format!("{} needs Empyrean {needs}", release.tag));
                    }
                    None => {
                        if !waiting.is_empty() {
                            println!(
                                "fetching {}, the newest release of {} this Empyrean serves",
                                release.tag,
                                line.key()
                            );
                        }
                        return Ok((release, text, manifest));
                    }
                }
            }
            Err(if waiting.is_empty() {
                format!("{} has no published release", line.key())
            } else {
                format!(
                    "no release of {} is served by Empyrean {have}: {}",
                    line.key(),
                    waiting.join(", ")
                )
            })
        }
    }
}

/// The newest written layer of `manifest` that has a pack: a release may name written layers it
/// holds no pack of. With no pack at all, the newest written one.
///
/// # Errors
/// A manifest with no written layer.
pub fn newest_written(manifest: &Manifest) -> Result<&Layer, String> {
    let newest = || manifest.layers.iter().rev().filter(|l| l.written);
    newest()
        .find(|l| l.pack.is_some())
        .or_else(|| newest().next())
        .ok_or_else(|| {
            format!(
                "{} {} has no written layer",
                manifest.world, manifest.release
            )
        })
}

/// The layer `id` of `manifest`, or an error listing the layers there are.
///
/// # Errors
/// A layer the world doesn't have.
pub fn layer_of<'m>(manifest: &'m Manifest, id: &str) -> Result<&'m Layer, String> {
    manifest.layers.iter().find(|l| l.id == id).ok_or_else(|| {
        let ids: Vec<&str> = manifest.layers.iter().map(|l| l.id.as_str()).collect();
        let shown = if ids.len() > 6 {
            format!(
                "{}, …, {} ({} layers)",
                ids[..3].join(", "),
                ids[ids.len() - 2..].join(", "),
                ids.len()
            )
        } else {
            ids.join(", ")
        };
        format!(
            "{} {} has no layer {id:?}; its layers are {shown}",
            manifest.world, manifest.release
        )
    })
}

/// The SHA-256 of the file at `path`, read in pieces.
fn file_sha256(path: &Path) -> Result<String, String> {
    use sha2::Digest as _;
    let mut h = sha2::Sha256::new();
    let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    std::io::copy(&mut f, &mut h).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Whether the pack at `path` is layer `layer`'s world: its dataset id and era.
fn check_pack(path: &Path, layer: &Layer) -> Result<(), String> {
    let p =
        empyrean_content::pack::Pack::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dataset: String = p
        .header()
        .dataset_id
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if dataset != layer.dataset_id {
        return Err(format!(
            "{} is dataset {dataset}, and layer {} is {}",
            path.display(),
            layer.id,
            layer.dataset_id
        ));
    }
    if p.era().name() != layer.era {
        return Err(format!(
            "{} is of the era {}, and layer {} is of {}",
            path.display(),
            p.era().name(),
            layer.id,
            layer.era
        ));
    }
    Ok(())
}

/// Layer `opts.layer`'s pack, fetched through `get` into the cache (or `--dir`): its path.
///
/// # Errors
/// What [`Get`] refuses; a manifest or a pack that isn't the one it must be; a layer the world
/// doesn't have, or one whose world no release packs; and a cache that can't be written.
pub fn fetch(opts: &RepoOptions, get: &dyn Get) -> Result<PathBuf, String> {
    let dir = match &opts.dir {
        Some(d) => d.clone(),
        None => world_release::cache_dir().ok_or(
            "no per-user cache folder: set LOCALAPPDATA (Windows) or HOME, or pass --dir <folder>",
        )?,
    };
    let line = opts.line;
    let (release, text, manifest) = chosen_release(opts, crate::world::release::EMPYREAN, get)?;
    // The manifest beside the pack once that is cached, for whoever reads the release from the
    // cache (the tests).
    let keep_manifest = || {
        let kept = dir.join(line.manifest_name(&release.tag));
        if kept.is_file() {
            return Ok(());
        }
        std::fs::write(&kept, text.as_bytes()).map_err(|e| format!("{}: {e}", kept.display()))
    };
    let layer = served_layer(&manifest, &opts.layer)?;
    let Some(pack) = &layer.pack else {
        return Err(format!(
            "layer {} of {} {} has no pack in any release: build it with `empyrean-import world build \
             --world world.toml --layer {} --out world.pack` from https://github.com/{} at {}",
            layer.id, manifest.world, manifest.release, layer.id, line.repository, manifest.release
        ));
    };
    let dest = dir.join(line.pack_name(&layer.dataset_id));
    // A pack of the same world made by another release (its table rows, say) is cached under the
    // same name: it is used again only when it is the pack the manifest hashes, else replaced.
    let cached_is_it = dest.is_file() && file_sha256(&dest)? == pack.sha256;
    if dest.is_file() && !cached_is_it {
        println!(
            "the cached pack of dataset {} isn't {} {}'s: fetching it again",
            layer.dataset_id, manifest.world, manifest.release
        );
    }
    if cached_is_it {
        check_pack(&dest, layer).map_err(|e| {
            format!(
                "the cached pack isn't the layer's: {e}. Delete {} and fetch again",
                dest.display()
            )
        })?;
        println!(
            "layer {} of {} {} is dataset {}, already cached: {}",
            layer.id,
            manifest.world,
            manifest.release,
            layer.dataset_id,
            dest.display()
        );
        keep_manifest()?;
        return Ok(dest);
    }
    let url = line.asset_url(&pack.release, &pack.asset);
    println!("{}", get.getting(&url));
    let bytes = get.bytes(&url, PACK_LIMIT)?;
    let actual = sha256_of(&bytes);
    if actual != pack.sha256 {
        return Err(format!(
            "{} does not match the SHA-256 {MANIFEST} gives: expected {}, downloaded {actual}. Nothing was cached.",
            pack.asset, pack.sha256
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let part = dir.join(format!("{}.part", line.pack_name(&layer.dataset_id)));
    std::fs::write(&part, &bytes).map_err(|e| format!("{}: {e}", part.display()))?;
    drop(bytes);
    if let Err(e) = check_pack(&part, layer) {
        let _ = std::fs::remove_file(&part);
        return Err(format!("{e}. Nothing was cached."));
    }
    std::fs::rename(&part, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    println!(
        "cached layer {} of {} {} (dataset {}, from {}) as {}",
        layer.id,
        manifest.world,
        manifest.release,
        layer.dataset_id,
        pack.release,
        dest.display()
    );
    keep_manifest()?;
    Ok(dest)
}

/// The network as `fetch` reaches it.
struct Network<'a> {
    agent: ureq::Agent,
    /// What is told how far a pack's download has got.
    steps: &'a Steps,
}

impl<'a> Network<'a> {
    fn new(steps: &'a Steps) -> Self {
        Self {
            agent: ureq::Agent::config_builder()
                .user_agent(concat!("empyrean-import/", env!("CARGO_PKG_VERSION")))
                .timeout_global(Some(std::time::Duration::from_secs(1800)))
                .build()
                .into(),
            steps,
        }
    }
}

fn said(url: &str, e: &ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(404) => {
            format!("{url} was not found (HTTP 404): is there such a release?")
        }
        ureq::Error::StatusCode(c @ (403 | 429)) => format!(
            "GitHub refused {url} (HTTP {c}), usually its hourly limit on unauthenticated API calls: try again later"
        ),
        ureq::Error::StatusCode(c) => format!("{url} answered HTTP {c}"),
        other => format!(
            "could not reach {url}: {other}. Check the network connection (a proxy is read from HTTPS_PROXY or ALL_PROXY)"
        ),
    }
}

impl Get for Network<'_> {
    fn json(&self, url: &str) -> Result<String, String> {
        self.agent
            .get(url)
            .header("Accept", "application/vnd.github+json")
            .call()
            .and_then(|mut r| r.body_mut().read_to_string())
            .map_err(|e| said(url, &e))
    }

    fn bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
        let mut r = self.agent.get(url).call().map_err(|e| said(url, &e))?;
        let total = r.body().content_length();
        let body = r.body_mut().with_config().limit(limit).reader();
        let name = url.rsplit('/').next().unwrap_or(url);
        let download = self.steps.download(name);
        let pack = Path::new(name).extension().is_some_and(|e| e == "pack");
        read_telling(body, total, &mut |done, total| {
            if pack {
                download.at(done, total);
            }
        })
        .map_err(|e| said(url, &ureq::Error::Io(e)))
    }
}

/// A folder of a world's releases ([`world_release::RELEASES_VAR`]), answering as GitHub does: one
/// folder a release, named by its tag, holding its manifest and packs. Its releases API answer
/// names the manifest with the SHA-256 of the file in the folder, so a manifest is checked as
/// GitHub's are.
pub struct Folder(pub PathBuf);

impl Folder {
    fn tags(&self) -> Vec<String> {
        std::fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().join(MANIFEST).is_file())
            .filter_map(|e| e.file_name().to_str().map(str::to_owned))
            .filter(|t| world_release::parse_tag(t).as_deref() == Some(t.as_str()))
            .collect()
    }
}

/// A tag's three numbers, for finding the newest.
fn numbers(tag: &str) -> Vec<u64> {
    tag.trim_start_matches('v')
        .split('.')
        .map(|n| n.parse().unwrap_or(0))
        .collect()
}

impl Folder {
    /// The file in the folder that a release asset's address names.
    fn file(&self, url: &str) -> Result<PathBuf, String> {
        let (_, rest) = url
            .split_once("/releases/download/")
            .ok_or_else(|| format!("{url} is no release asset's address"))?;
        let (tag, asset) = rest
            .split_once('/')
            .filter(|(t, a)| {
                world_release::parse_tag(t).as_deref() == Some(*t)
                    && !a.contains(['/', '\\'])
                    && !a.starts_with('.')
            })
            .ok_or_else(|| format!("{url} is no release asset's address"))?;
        Ok(self.0.join(tag).join(asset))
    }
}

impl Get for Folder {
    fn json(&self, url: &str) -> Result<String, String> {
        let (repository, rest) = url
            .strip_prefix("https://api.github.com/repos/")
            .and_then(|r| r.split_once("/releases"))
            .ok_or_else(|| format!("{url} is no releases API address"))?;
        let tags = self.tags();
        let answer = |tag: &str| -> Result<serde_json::Value, String> {
            let manifest = std::fs::read(self.0.join(tag).join(MANIFEST))
                .map_err(|e| format!("{}: {e}", self.0.display()))?;
            Ok(serde_json::json!({
                "tag_name": tag,
                "assets": [{
                    "name": MANIFEST,
                    "browser_download_url":
                        format!("https://github.com/{repository}/releases/download/{tag}/{MANIFEST}"),
                    "digest": format!("sha256:{}", sha256_of(&manifest)),
                }],
            }))
        };
        // The list of releases.
        if rest.is_empty() || rest.starts_with('?') {
            let list = tags
                .iter()
                .map(|t| answer(t))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(serde_json::Value::Array(list).to_string());
        }
        let tag = match rest.strip_prefix("/tags/") {
            Some(t) => tags.iter().find(|x| *x == t),
            None if rest == "/latest" => tags.iter().max_by_key(|t| numbers(t)),
            None => None,
        }
        .ok_or_else(|| format!("{url} was not found in {} (HTTP 404)", self.0.display()))?;
        Ok(answer(tag)?.to_string())
    }

    fn bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
        let path = self.file(url)?;
        let size = std::fs::metadata(&path)
            .map_err(|e| format!("{}: {e} (HTTP 404)", path.display()))?
            .len();
        if size > limit {
            return Err(format!("{} is over {limit} bytes", path.display()));
        }
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn getting(&self, url: &str) -> String {
        match self.file(url) {
            Ok(path) => format!("reading {}", path.display()),
            Err(_) => format!("reading {url}"),
        }
    }
}

/// What `fetch` says while it reads a folder of releases ([`world_release::RELEASES_VAR`]) in place
/// of GitHub's: the words a launcher's world page says too.
fn reading_from(folder: &Path) -> String {
    format!(
        "World releases are read from {} ({}), not GitHub.",
        folder.display(),
        world_release::RELEASES_VAR
    )
}

/// `empyrean-import fetch --world <a world repository's line> …`, its download told to `steps`.
///
/// # Errors
/// What [`parse_args`] and [`fetch`] refuse, and a pack that can't be copied to `--out`.
pub fn run(args: &[String], steps: &Steps) -> Result<(), String> {
    let opts = parse_args(args)?;
    let path = match opts.line.release_folder() {
        Some(folder) => {
            println!("{}", reading_from(&folder));
            fetch(&opts, &Folder(folder))?
        }
        None => fetch(&opts, &Network::new(steps))?,
    };
    if let Some(out) = &opts.out {
        std::fs::copy(&path, out).map_err(|e| format!("{}: {e}", out.display()))?;
        println!("wrote {}", out.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (checks repository tools: a world repository's line, without the network)
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    /// A fetch reading a folder of releases says so, as a launcher's world page does.
    #[test]
    fn a_fetch_reading_a_folder_of_releases_says_so() {
        assert_eq!(
            reading_from(Path::new("releases-tried-out")),
            "World releases are read from releases-tried-out (DERETH_WORLD_RELEASES), not GitHub."
        );
    }

    /// A line serves its own layer unless `--layer` names another, and refuses what applies only
    /// to the other worlds.
    #[test]
    fn a_line_serves_its_layer_unless_another_is_named() {
        let o = parse_args(&args(&["--world", "dereth-eor"])).expect("reads");
        assert_eq!(o.line.id, "dereth-eor");
        assert_eq!(o.layer, "2014-05-may-patch");
        assert_eq!(o.line.key(), "empyrean-world");
        assert_eq!(o.version, Version::Pinned);
        assert_eq!(o.out, None);
        let o = parse_args(&args(&[
            "--world",
            "dereth-launch",
            "--layer",
            "2005-02-infiltration",
            "--version",
            "0.1.0",
            "--pack",
        ]))
        .expect("reads");
        assert_eq!(o.layer, "2005-02-infiltration");
        assert_eq!(o.version, Version::Tag("v0.1.0".into()));
        assert_eq!(o.out, Some(PathBuf::from("world.pack")));
        for bad in [
            &["--world", "dereth-eor", "--era", "eor"][..],
            &["--world", "dereth-eor", "--report", "r.json", "--pack"],
            &["--world", "dereth-eor", "--out", "w.pack"],
            &["--world", "dereth-eor", "--latest", "--version", "0.1.0"],
        ] {
            assert!(parse_args(&args(bad)).is_err(), "{bad:?}");
        }
        assert!(names_a_repo(&args(&["--world", "newdereth-emergence"])));
        // New Dereth's line serves its release's newest written layer: its base places nothing.
        let o = parse_args(&args(&["--world", "newdereth-emergence"])).expect("reads");
        assert_eq!(o.layer, "");
        assert!(!names_a_repo(&args(&["--world", "patches"])));
        assert!(!names_a_repo(&args(&["--world", "16py", "--pack"])));
    }

    /// A plain fetch, and one by era, take Dereth's own world releases: the end of retail's line
    /// unless an era names another. ACE's world databases are still fetched when `--world` names
    /// them.
    #[test]
    fn a_plain_fetch_and_one_by_era_take_dereths_own_world_releases() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        for plain in [&[][..], &["--pack"], &["--layer", "base"]] {
            assert!(names_a_repo(&args(plain)), "{plain:?}");
        }
        let o = parse_args(&args(&["--pack"])).expect("reads");
        assert_eq!(o.line.id, "dereth-eor");
        assert_eq!(o.layer, "2014-05-may-patch");
        for (era, id) in [
            ("launch", "dereth-launch"),
            ("infiltration", "dereth-infiltration"),
            ("eor", "dereth-eor"),
            ("newdereth", "newdereth-emergence"),
        ] {
            let a = args(&["--era", era]);
            assert!(names_a_repo(&a), "{era}");
            assert_eq!(parse_args(&a).expect("reads").line.id, id, "{era}");
        }
        assert!(parse_args(&args(&["--era", "tod"])).is_err());
        assert!(parse_args(&args(&["--report", "r.json", "--pack"]))
            .expect_err("refused")
            .contains("--world patches"));
        for ace in ["patches", "16py"] {
            assert!(!names_a_repo(&args(&["--world", ace])), "{ace}");
        }
    }

    /// The manifest asset of a release from GitHub's answer, with the digest it publishes.
    #[test]
    fn a_releases_manifest_is_its_asset_with_the_digest_github_publishes() {
        let hex = "ab".repeat(32);
        let answer = serde_json::json!({
            "tag_name": "v0.1.0",
            "assets": [
                { "name": "base.pack", "browser_download_url": "https://x/base.pack" },
                { "name": "manifest.json", "browser_download_url": "https://x/manifest.json",
                  "digest": format!("sha256:{hex}") },
            ],
        });
        let r = parse_manifest_asset(&answer.to_string()).expect("reads");
        assert_eq!(r.tag, "v0.1.0");
        assert_eq!(r.url, "https://x/manifest.json");
        assert_eq!(r.expected, Expected::Published(hex));
        let none = serde_json::json!({ "tag_name": "v0.1.0", "assets": [] });
        assert!(parse_manifest_asset(&none.to_string())
            .expect_err("refused")
            .contains("no manifest.json"));
        // The lines address their repositories' releases, and cache by dataset id.
        let l = WorldRepo::by_id("NEWDERETH-EMERGENCE").expect("a line");
        assert_eq!(
            l.asset_url("v0.2.0", "base.pack"),
            "https://github.com/dereth-network/empyrean-world-newdereth/releases/download/v0.2.0/base.pack"
        );
        assert_eq!(
            l.release_api(None),
            "https://api.github.com/repos/dereth-network/empyrean-world-newdereth/releases/latest"
        );
        assert_eq!(l.pack_name("00ff"), "empyrean-world-newdereth-00ff.pack");
    }
}
