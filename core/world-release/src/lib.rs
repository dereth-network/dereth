//! A world repository's release as a host reads it: its manifest, what a host serving one of its
//! layers records, and what the newest release asks of that host.
//!
//! The manifest is [`Manifest`], what a host serves [`Served`], and what the newest release asks of
//! it [`step`].
//!
//! A world repository (rows and recipes kept as layers: a base, then one patch per month) is
//! released as packs, their world SQL and `manifest.json`, which names every layer, its digest (what
//! it is made of, the same whatever builds it), the release and asset holding its world's pack, and
//! the land's recipe digest. The format is `docs/formats/51-world-release.md`.
//!
//! A host follows the newest release. It reads that one manifest (not a listing of releases) and
//! compares the layer it serves with it:
//!
//! - the layer's pack and the land are what it serves: nothing to do, or, when only the layer's
//!   digest moved (its text changed, its world did not), the new digest is recorded and nothing is
//!   swapped;
//! - its pack changed (or, for a layer no release packs, its world), or the land's recipe did: the
//!   new world is swapped in;
//! - unless the world is held: one with the host's own edits, or on a world database of its own,
//!   is never overwritten ([`Hold`]); and a pack that needs a newer server waits for the server's
//!   update.
//!
//! The host's server is named by its game ([`Server`]): a pack names the oldest Empyrean that
//! serves it, the oldest Yalain, or neither, and only the host's own server's minimum counts.
//!
//! **Depends on** serde alone. **Used by** the launcher, which follows releases for the worlds it
//! hosts; `empyrean-import`'s tests, which read the manifests it writes as a host does; and Yalain,
//! which reads the minimum of a world database release it is asked to serve.
//!
//! **Must never** read a file, touch the network or keep a clock: the manifest arrives as text, and
//! what a host serves as a value. It builds for `wasm32-unknown-unknown`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The manifest every release carries.
pub const MANIFEST: &str = "manifest.json";

/// The manifest's format this reads: 2, in which each layer has its era. Fields added within it
/// are optional, and keys this doesn't know are passed over.
pub const FORMAT: u64 = 2;

/// Where a layer's world is packed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    /// The tag of the release holding it, which may be older than the manifest's.
    pub release: String,
    /// Its file name there.
    pub asset: String,
    pub sha256: String,
    /// Its size in bytes.
    pub size: u64,
    /// The oldest Empyrean that serves it, when the release says.
    pub min_empyrean: Option<String>,
    /// The oldest Yalain that serves it, when the release says.
    pub min_yalain: Option<String>,
    /// Its world SQL zipped, when the release says: what reads the world and not the pack (a
    /// launcher's map places) downloads this.
    pub world_sql: Option<Box<WorldSql>>,
}

/// A pack's world SQL, zipped: the release holding the zip, which may be later than the pack's, its
/// file name there, and the SHA-256 and size of the SQL it holds (the zip's own bytes depend on
/// the compressor that made it, so a reader checks the SQL it unzips).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldSql {
    pub release: String,
    pub asset: String,
    pub sha256: String,
    pub size: u64,
}

/// One layer of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    /// `base`, or the patch's id, `<yyyy-mm>-<name>`.
    pub id: String,
    /// What a person calls its month (`The Iron Coast`); `None` in a manifest from before layers had
    /// one, and for a base that is no month of the game's.
    pub title: Option<String>,
    /// The day its month began, `YYYY-MM-DD`, when it has a title.
    pub date: Option<String>,
    /// Its world, by the hash of its rows as the builder writes them.
    pub dataset_id: String,
    pub era: String,
    /// Whether its rows are written: only written layers are packed and hosted.
    pub written: bool,
    /// What it is made of, the same whatever builds it; `None` in a manifest from before layers had
    /// one.
    pub digest: Option<String>,
    /// The version of the release its digest or its pack last changed in; `None` in a manifest from
    /// before layers had one.
    pub version: Option<String>,
    /// Where its world is packed; `None` when no release packs it.
    pub pack: Option<Pack>,
    /// How its month's data files are built, when the layer says ([`Restore`]).
    pub restore: Option<Restore>,
}

/// A layer's restore: its month's data files are the base pair's with records of the captures
/// its recipe names laid over them, which a host builds from the release alone. `recipe` is the
/// JSON `docs/formats/51-world-release.md` describes; `digest` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restore {
    pub digest: String,
    pub recipe: Value,
}

/// The land of a world whose land is built by a converter: its recipe's digest, and what the
/// recipe builds when the world says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Land {
    pub digest: String,
    pub content_sha256: Option<String>,
    pub generation: Option<u64>,
    /// The release's own copy of the recipe, when it carries one: its file's name among the
    /// release's files, and its SHA-256.
    pub recipe: Option<RecipeAsset>,
}

/// A release's file holding its land's recipe, and the SHA-256 the manifest names it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeAsset {
    pub asset: String,
    pub sha256: String,
}

/// A release's manifest, as a host needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// The world's own name, its repository's.
    pub world: String,
    /// The release's tag, `v<version>`.
    pub release: String,
    /// The tag of the release before, when the manifest names it.
    pub previous: Option<String>,
    /// Every layer, the base first.
    pub layers: Vec<Layer>,
    pub land: Option<Land>,
}

impl Manifest {
    /// A manifest read from its JSON, with or without the fields added within its format.
    ///
    /// # Errors
    /// Text that isn't JSON, or isn't a manifest of [`FORMAT`].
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
                p => Some(Pack {
                    release: s(p, "release")?,
                    asset: s(p, "asset")?,
                    sha256: s(p, "sha256")?.to_ascii_lowercase(),
                    size: p["size"].as_u64().ok_or("no size")?,
                    min_empyrean: opt(p, "min_empyrean"),
                    min_yalain: opt(p, "min_yalain"),
                    world_sql: match &p["world_sql"] {
                        Value::Object(_) => {
                            let z = &p["world_sql"];
                            Some(Box::new(WorldSql {
                                release: s(z, "release")?,
                                asset: s(z, "asset")?,
                                sha256: s(z, "sha256")?.to_ascii_lowercase(),
                                size: z["size"].as_u64().ok_or("no world SQL size")?,
                            }))
                        }
                        _ => None,
                    },
                }),
            };
            layers.push(Layer {
                id: s(l, "id")?,
                title: opt(l, "title"),
                date: opt(l, "date"),
                dataset_id: s(l, "dataset_id")?,
                era: s(l, "era")?,
                written: l["written"].as_bool().unwrap_or(false),
                digest: opt(l, "digest"),
                version: opt(l, "version"),
                pack,
                restore: match &l["restore"] {
                    Value::Object(_) => Some(Restore {
                        digest: s(&l["restore"], "digest")?.to_ascii_lowercase(),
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
                    Value::Object(_) => Some(RecipeAsset {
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
            previous: opt(&v, "previous"),
            layers,
            land,
        })
    }

    /// The release's version: its tag without the `v`.
    #[must_use]
    pub fn version(&self) -> &str {
        self.release.strip_prefix('v').unwrap_or(&self.release)
    }

    /// The tag of the release layer `l` last changed in: its own version's, else (a manifest from
    /// before layers had one) this release's. Its change log entries are that release's notes.
    #[must_use]
    pub fn changed_in(&self, l: &Layer) -> String {
        l.version
            .as_deref()
            .map_or_else(|| self.release.clone(), |v| format!("v{v}"))
    }

    /// The layer a host serves for `wanted`: the one it names, or the newest written layer that has
    /// a pack (a release may name written layers it holds no pack of).
    ///
    /// # Errors
    /// A layer the world doesn't have, or a world with no written layer.
    pub fn layer(&self, wanted: &str) -> Result<&Layer, String> {
        if wanted.is_empty() {
            let newest = || self.layers.iter().rev().filter(|l| l.written);
            return newest()
                .find(|l| l.pack.is_some())
                .or_else(|| newest().next())
                .ok_or_else(|| format!("{} {} has no written layer", self.world, self.release));
        }
        self.layers
            .iter()
            .find(|l| l.id == wanted)
            .ok_or_else(|| format!("{} {} has no layer {wanted}", self.world, self.release))
    }
}

/// A version, `<major>.<minor>.<patch>` with or without a leading `v`, as its three numbers.
#[must_use]
pub fn version(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim();
    let mut it = v.strip_prefix('v').unwrap_or(v).split('.');
    let mut n = || -> Option<u64> {
        let p = it.next()?;
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        p.parse().ok()
    };
    let out = (n()?, n()?, n()?);
    it.next().is_none().then_some(out)
}

/// A server's version, `<major>.<minor>.<patch>` with an optional pre-release suffix (`-rc.1`,
/// `-dev`), ordered as semantic versioning orders them: a pre-release sorts before its release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerVersion {
    numbers: (u64, u64, u64),
    pre: Option<String>,
}

impl ServerVersion {
    /// Reads `0.4.0` or `0.4.0-dev` (a leading `v` is allowed); `None` for anything else.
    #[must_use]
    pub fn parse(v: &str) -> Option<Self> {
        let v = v.trim();
        let (core, pre) = match v.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (v, None),
        };
        if let Some(pre) = pre {
            let ok = pre.split('.').all(|id| {
                !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            });
            if !ok {
                return None;
            }
        }
        Some(Self {
            numbers: version(core)?,
            pre: pre.map(str::to_owned),
        })
    }
}

impl Ord for ServerVersion {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        self.numbers
            .cmp(&other.numbers)
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                // Identifier by identifier: numbers numerically and below words, and a shorter
                // list first when all else is equal.
                (Some(a), Some(b)) => {
                    let key = |id: &str| match id.parse::<u64>() {
                        Ok(n) => (0, n, String::new()),
                        Err(_) => (1, 0, id.to_owned()),
                    };
                    a.split('.').map(key).cmp(b.split('.').map(key))
                }
            })
    }
}

impl PartialOrd for ServerVersion {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// What a host serves: the layer it took, from which release, and what that layer was then.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Served {
    /// The world's own name.
    pub world: String,
    /// The tag of the release it was last compared with and taken from.
    pub release: String,
    /// The layer served.
    pub layer: String,
    pub dataset_id: String,
    /// The layer's digest; `None` until a manifest that has one was read.
    #[serde(default)]
    pub digest: Option<String>,
    /// The SHA-256 of its pack; `None` for a layer no release packs, or before its manifest was
    /// read.
    #[serde(default)]
    pub pack_sha256: Option<String>,
    /// The land's recipe digest, for a world whose land is built by a converter.
    #[serde(default)]
    pub land: Option<String>,
    /// The version of the release the layer last changed in.
    #[serde(default)]
    pub version: Option<String>,
    /// The digest of the restore its month's data files are built by, for a layer that has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<String>,
}

impl Served {
    /// What a host serving `layer` of `manifest` records.
    #[must_use]
    pub fn of(manifest: &Manifest, layer: &Layer) -> Self {
        Self {
            world: manifest.world.clone(),
            release: manifest.release.clone(),
            layer: layer.id.clone(),
            dataset_id: layer.dataset_id.clone(),
            digest: layer.digest.clone(),
            pack_sha256: layer.pack.as_ref().map(|p| p.sha256.clone()),
            land: manifest.land.as_ref().map(|l| l.digest.clone()),
            version: Some(
                manifest
                    .changed_in(layer)
                    .trim_start_matches('v')
                    .to_owned(),
            ),
            restore: layer.restore.as_ref().map(|r| r.digest.clone()),
        }
    }
}

/// Why a host's world doesn't follow its releases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hold {
    /// It plays the host's own edits: a world published from Lyceum, or changes made in the world
    /// over the database it plays.
    HostEdits,
    /// It plays a world database, or a land, of its own.
    OwnWorld,
}

impl Hold {
    /// The hold, said for the host.
    #[must_use]
    pub fn words(self, world: &str) -> String {
        match self {
            Self::HostEdits => format!(
                "This world plays your own edits, so it keeps them: {world}'s releases are not put in."
            ),
            Self::OwnWorld => format!(
                "This world plays a world of its own, so it keeps it: {world}'s releases are not put in."
            ),
        }
    }
}

/// The server a host runs, by its game, at its version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Server<'a> {
    /// Empyrean, Asheron's Call's server.
    Empyrean(&'a str),
    /// Yalain, Asheron's Call 2's server.
    Yalain(&'a str),
}

impl<'a> Server<'a> {
    /// The server's name, for the host.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Empyrean(_) => "Empyrean",
            Self::Yalain(_) => "Yalain",
        }
    }

    /// The version it runs.
    #[must_use]
    pub fn version(self) -> &'a str {
        match self {
            Self::Empyrean(v) | Self::Yalain(v) => v,
        }
    }

    /// The oldest of this server that `pack` says serves it, when it says.
    #[must_use]
    pub fn least(self, pack: &Pack) -> Option<&str> {
        match self {
            Self::Empyrean(_) => pack.min_empyrean.as_deref(),
            Self::Yalain(_) => pack.min_yalain.as_deref(),
        }
    }

    /// The version `pack` needs when this server is older than it: `None` when this server serves
    /// it. A server whose own version doesn't read is taken for one too old.
    ///
    /// # Errors
    /// The pack's minimum for this server isn't a version.
    pub fn too_old_for(self, pack: &Pack) -> Result<Option<&str>, String> {
        let Some(needs) = self.least(pack) else {
            return Ok(None);
        };
        let wanted = ServerVersion::parse(needs).ok_or_else(|| {
            format!(
                "{} names the minimum {} {needs:?}",
                pack.release,
                self.name()
            )
        })?;
        Ok(ServerVersion::parse(self.version())
            .is_none_or(|has| has < wanted)
            .then_some(needs))
    }
}

/// The host, as [`step`] needs it.
#[derive(Debug, Clone, Copy)]
pub struct Host<'a> {
    /// What it serves.
    pub served: &'a Served,
    /// The layer it serves: one named, or empty for the newest written layer.
    pub wanted: &'a str,
    /// The server it runs.
    pub server: Server<'a>,
    /// Why its world doesn't follow releases, when it doesn't.
    pub hold: Option<Hold>,
}

/// How a swap gets the new world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetch {
    /// Download this pack.
    Pack(Pack),
    /// No release packs the layer's world: it is built from the release's rows.
    Build,
}

/// A swap: the world the host takes, how it gets it, and whether the land changed with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swap {
    /// What the host serves once it is in.
    pub to: Served,
    /// How the new world is got; `None` when the world is the one served and only the land or its
    /// restore changed.
    pub fetch: Option<Fetch>,
    /// The land's recipe changed: the host builds its land again.
    pub land: bool,
    /// The layer's restore changed (one added, changed or taken away): the host builds its
    /// month's files again, from the new restore, or plays the base pair's alone where it has none.
    pub restore: bool,
    /// The new layer's restore, when it has one.
    pub recipe: Option<Restore>,
}

/// What the newest release asks of a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// It serves the newest release's layer as it is.
    Current,
    /// The layer's digest or release moved but its world and the land did not: this is recorded,
    /// and nothing is swapped.
    Record(Served),
    /// The world, or the land, changed: swap it in.
    Swap(Swap),
    /// Its world doesn't follow releases, and is never overwritten.
    Held(Hold),
    /// The new pack needs a newer version of the host's server: it waits for the server's update.
    WaitsForServer {
        /// The release with the new world.
        release: String,
        /// The oldest version of the host's server that serves it.
        needs: String,
    },
}

/// What the newest release, `newest`, asks of `host`.
///
/// # Errors
/// A manifest of another world, a layer it doesn't have, or a minimum server that isn't a version.
pub fn step(newest: &Manifest, host: &Host<'_>) -> Result<Step, String> {
    let served = host.served;
    if newest.world != served.world {
        return Err(format!(
            "the newest release's manifest is of {}, not {}",
            newest.world, served.world
        ));
    }
    if let Some(hold) = host.hold {
        return Ok(Step::Held(hold));
    }
    let layer = newest.layer(host.wanted)?;
    let to = Served::of(newest, layer);
    // The world is its pack while both have one, else the world's dataset id.
    let world = match (&layer.pack, &served.pack_sha256) {
        (Some(p), Some(sha)) => !p.sha256.eq_ignore_ascii_case(sha),
        _ => layer.dataset_id != served.dataset_id,
    };
    // A land not recorded yet is the one served.
    let land = match (&newest.land, &served.land) {
        (Some(l), Some(was)) => l.digest != *was,
        _ => false,
    };
    // The month's files: the restore the layer names, against the one served.
    let restore = to.restore != served.restore;
    if !world && !land && !restore {
        return Ok(if to == *served {
            Step::Current
        } else {
            Step::Record(to)
        });
    }
    if world {
        if let Some(pack) = &layer.pack {
            if let Some(needs) = host.server.too_old_for(pack)? {
                return Ok(Step::WaitsForServer {
                    release: newest.release.clone(),
                    needs: needs.to_owned(),
                });
            }
        }
    }
    Ok(Step::Swap(Swap {
        fetch: world.then(|| layer.pack.clone().map_or(Fetch::Build, Fetch::Pack)),
        to,
        land,
        restore,
        recipe: layer.restore.clone(),
    }))
}

#[cfg(test)]
mod tests;
