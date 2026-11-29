//! Not ACE: the ACE-World release this server build is tested against, and where
//! `empyrean-import fetch` keeps the SQL dump it downloads.
//!
//! The release is the SQL asset of `ACEmulator/ACE-World-16PY-Patches` on GitHub. Bumping it is
//! the three constants below: the tag, the SHA-256 of the release's `.sql.zip`
//! (`empyrean-import fetch --latest` prints both for the newest release), and the dataset id a
//! pack built from its dump records (`empyrean-import fetch --pack --report <it>` writes it as
//! `dataset_id`). The tests refuse a `world.pack` whose dataset id is another
//! ([`crate::test_paths::world_pack`]).
//!
//! Each world database `fetch` knows is a [`WorldLine`]: [`PATCHES`] (the end of retail, the
//! default), [`SIXTEEN_PY`] (ACE-World-16PY, the February 2005 world, pinned the same way) and
//! [`AC1999`] (the Launch world, a built pack, whose newest published release is the one to use).
//!
//! The cache is a per-user folder, not a place in the workspace, so it survives `cargo clean` and
//! every checkout of the workspace on the machine shares one download:
//!
//! | host | folder |
//! |---|---|
//! | Windows | `%LOCALAPPDATA%\Empyrean\world-database` |
//! | macOS | `~/Library/Caches/Empyrean/world-database` |
//! | Linux and other Unix | `$XDG_CACHE_HOME/empyrean/world-database`, else `~/.cache/empyrean/world-database` |
//!
//! It holds one `ACE-World-Database-<tag>.sql` per fetched release, and nothing else once a
//! fetch has finished.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::era::EraId;

/// The GitHub repository whose releases carry ACE's world database.
pub const REPOSITORY: &str = "ACEmulator/ACE-World-16PY-Patches";

/// The release this build is tested against.
pub const PINNED_TAG: &str = "v0.9.296";

/// The SHA-256 of [`PINNED_TAG`]'s `.sql.zip` asset, lowercase hex.
pub const PINNED_ZIP_SHA256: &str =
    "e56c594197b03a96963b14e3db61ad205d47f63a69d0c1c72e9bef78878f180c";

/// The dataset id of a pack built from [`PINNED_TAG`]'s dump (the first 16 bytes of the dump's
/// BLAKE3 hash), lowercase hex.
pub const PINNED_DATASET_ID: &str = "0987f246c5c800a33963fd8044aadd4b";

/// What a world's release carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseForm {
    /// A zipped SQL dump, `<prefix><tag>.sql.zip`, which `--pack` builds a pack from.
    SqlDump,
    /// A zip holding the built `world.pack`, `<prefix><anything>.zip`, beside a `-source.zip`.
    BuiltPack,
}

/// A world database `empyrean-import fetch` can download: the asset of a GitHub repository's
/// releases, pinned to one release and its SHA-256, or, with no pin, its newest published release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldLine {
    /// The name `fetch --world` takes.
    pub id: &'static str,
    /// The GitHub repository whose releases carry the dump.
    pub repository: &'static str,
    /// The asset is `<prefix><tag>.sql.zip`, and the dump is cached as `<prefix><tag>.sql`.
    pub asset_prefix: &'static str,
    /// The release this build is tested against; empty for a world that follows its newest.
    pub pinned_tag: &'static str,
    /// The SHA-256 of the pinned release's `.sql.zip`, lowercase hex.
    pub pinned_zip_sha256: &'static str,
    /// The dataset id of a pack built from the pinned release's dump, lowercase hex; empty for a
    /// world with no pin.
    pub pinned_dataset_id: &'static str,
    /// The era the world is, which a pack built from it records.
    pub era: EraId,
    /// What its releases carry.
    pub form: ReleaseForm,
}

/// ACE-World with its patches: the end-of-retail world.
pub const PATCHES: WorldLine = WorldLine {
    id: "patches",
    repository: REPOSITORY,
    asset_prefix: "ACE-World-Database-",
    pinned_tag: PINNED_TAG,
    pinned_zip_sha256: PINNED_ZIP_SHA256,
    pinned_dataset_id: PINNED_DATASET_ID,
    era: EraId::Eor,
    form: ReleaseForm::SqlDump,
};

/// ACE-World-16PY without the patches: the world as of February 2005 (Infiltration).
pub const SIXTEEN_PY: WorldLine = WorldLine {
    id: "16py",
    repository: "ACEmulator/ACE-World-16PY",
    asset_prefix: "ACE-World-16PY-db-",
    pinned_tag: "v0.8.8",
    pinned_zip_sha256: "bbd0396e4382c555388d89e2f341fd79cf3647e78a9ef34e5f8717ddd3d9cb49",
    pinned_dataset_id: "eaad46237744c2e10860df74d837c5bb",
    era: EraId::Infiltration,
    form: ReleaseForm::SqlDump,
};

/// ac1999's world converted for Empyrean: the world as it launched in November 1999. Its packs are
/// published by hand from a checked build, so it follows its newest published release, verified by
/// the digest GitHub publishes.
pub const AC1999: WorldLine = WorldLine {
    id: "ac1999",
    repository: "dereth-network/empyrean-world-launch",
    asset_prefix: "empyrean-world-launch-",
    pinned_tag: "",
    pinned_zip_sha256: "",
    pinned_dataset_id: "",
    era: EraId::Launch,
    form: ReleaseForm::BuiltPack,
};

/// New Dereth's world, built as ac1999's is; it has no release yet, so it is not in [`WORLDS`].
pub const NEW_DERETH: WorldLine = WorldLine {
    id: "newdereth",
    repository: "dereth-network/empyrean-world-newdereth",
    asset_prefix: "empyrean-world-newdereth-",
    pinned_tag: "",
    pinned_zip_sha256: "",
    pinned_dataset_id: "",
    era: EraId::NewDereth,
    form: ReleaseForm::BuiltPack,
};

/// Every world `fetch` knows, the default first.
pub const WORLDS: [WorldLine; 3] = [PATCHES, SIXTEEN_PY, AC1999];

/// A world kept as patch layers in a repository of its own, served at one of its layers: each of
/// its releases carries the packs of its written layers and a manifest naming every layer, its
/// world's dataset id and era, and the release and asset holding its pack. `fetch` reads the
/// manifest of one release and downloads the one pack its layer names, which may be in an earlier
/// release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldRepo {
    /// The name `fetch --world` takes.
    pub id: &'static str,
    /// The GitHub repository whose releases carry the world.
    pub repository: &'static str,
    /// The release this build is tested against; empty for a world that follows its newest.
    pub pinned_tag: &'static str,
    /// The SHA-256 of the pinned release's `manifest.json`, lowercase hex; empty with no pin. It
    /// pins every layer's pack at once, since the manifest names each pack's SHA-256.
    pub pinned_manifest_sha256: &'static str,
    /// The layer served unless another is named; empty for the newest written layer the release's
    /// manifest names, so a later written patch is served with no change here.
    pub layer: &'static str,
}

/// The manifest every release of a world repository carries.
pub const MANIFEST: &str = "manifest.json";

/// Dereth from launch, at Launch: its base. Its release pin is the one `empyrean-world` release
/// every Dereth line follows and the tests read (the lines below take it from here); empty until
/// that world's first release is published, while the tests read a folder of releases instead
/// ([`RELEASES_VAR`]).
pub const DERETH_LAUNCH: WorldRepo = WorldRepo {
    id: "dereth-launch",
    repository: "dereth-network/empyrean-world",
    pinned_tag: "",
    pinned_manifest_sha256: "",
    layer: "base",
};

/// Dereth at Infiltration, February 2005: its checkpoint.
pub const DERETH_INFILTRATION: WorldRepo = WorldRepo {
    layer: "2005-02-infiltration",
    id: "dereth-infiltration",
    ..DERETH_LAUNCH
};

/// Dereth at the end of retail, the May 2014 patch: its checkpoint.
pub const DERETH_EOR: WorldRepo = WorldRepo {
    layer: "2014-05-may-patch",
    id: "dereth-eor",
    ..DERETH_LAUNCH
};

/// New Dereth from Emergence, its first day: its newest written layer. Its base is the library
/// alone, which places nothing.
pub const NEW_DERETH_EMERGENCE: WorldRepo = WorldRepo {
    id: "newdereth-emergence",
    repository: "dereth-network/empyrean-world-newdereth",
    pinned_tag: "",
    pinned_manifest_sha256: "",
    layer: "",
};

/// The variable naming a folder of world repositories' releases to read in place of GitHub's: one
/// folder a release, named by its tag (`v0.1.0`), holding what `empyrean-import world release`
/// wrote (its `manifest.json` and packs), either in the folder itself or in a folder of it named
/// for the world (`empyrean-world/v0.1.0`). For a release tried out before it is published, and
/// for the tests while a world has no published release.
pub const RELEASES_VAR: &str = "DERETH_WORLD_RELEASES";

/// Every world repository line `fetch` knows. The Dereth lines are what Launch, Infiltration and
/// the end of retail are hosted from; ACE's worlds ([`WORLDS`]) stay an operator's choice.
pub const WORLD_REPOS: [WorldRepo; 4] = [
    DERETH_LAUNCH,
    DERETH_INFILTRATION,
    DERETH_EOR,
    NEW_DERETH_EMERGENCE,
];

impl WorldRepo {
    /// The line named `id` (any case).
    #[must_use]
    pub fn by_id(id: &str) -> Option<&'static WorldRepo> {
        WORLD_REPOS
            .iter()
            .find(|w| w.id.eq_ignore_ascii_case(id.trim()))
    }

    /// The world's own name, the repository's: what its manifests say they are of.
    #[must_use]
    pub fn key(&self) -> &'static str {
        self.repository
            .rsplit_once('/')
            .map_or(self.repository, |(_, name)| name)
    }

    /// Whether this build names one release of the world.
    #[must_use]
    pub fn has_pin(&self) -> bool {
        !self.pinned_tag.is_empty()
    }

    /// The download address of release `tag`'s asset `asset` (GitHub redirects it to the file).
    #[must_use]
    pub fn asset_url(&self, tag: &str, asset: &str) -> String {
        format!(
            "https://github.com/{}/releases/download/{tag}/{asset}",
            self.repository
        )
    }

    /// The releases API's address of release `tag`, or of the newest with `None`.
    #[must_use]
    pub fn release_api(&self, tag: Option<&str>) -> String {
        let api = format!("https://api.github.com/repos/{}/releases", self.repository);
        match tag {
            Some(t) => format!("{api}/tags/{t}"),
            None => format!("{api}/latest"),
        }
    }

    /// The folder of this world's releases [`RELEASES_VAR`] names, when it names one: its folder
    /// named for the world when it has one, else the folder itself.
    #[must_use]
    pub fn release_folder(&self) -> Option<PathBuf> {
        release_folder_for(self.key(), std::env::var_os(RELEASES_VAR))
    }

    /// The copy of release `tag`'s manifest a fetch keeps in the cache beside the packs:
    /// `<world>-<tag>.manifest.json`.
    #[must_use]
    pub fn manifest_name(&self, tag: &str) -> String {
        format!("{}-{tag}.{MANIFEST}", self.key())
    }

    /// The cached pack of the world with dataset id `dataset_id`: layers of one world, in any
    /// release, share it.
    #[must_use]
    pub fn pack_name(&self, dataset_id: &str) -> String {
        format!("{}-{dataset_id}.pack", self.key())
    }
}

/// The folder of world `key`'s releases in the folder `var` names (unset or empty: none): its
/// folder named `key` when it has one, else the folder itself.
#[must_use]
pub fn release_folder_for(key: &str, var: Option<OsString>) -> Option<PathBuf> {
    let root = PathBuf::from(var.filter(|v| !v.is_empty())?);
    let own = root.join(key);
    Some(if own.is_dir() { own } else { root })
}

impl WorldLine {
    /// The world an era plays unless its operator names another.
    #[must_use]
    pub const fn for_era(era: EraId) -> &'static WorldLine {
        match era {
            EraId::Launch => &AC1999,
            EraId::Infiltration => &SIXTEEN_PY,
            EraId::Eor => &PATCHES,
            EraId::NewDereth => &NEW_DERETH,
        }
    }

    /// The world named `id` (any case).
    #[must_use]
    pub fn by_id(id: &str) -> Option<&'static WorldLine> {
        WORLDS.iter().find(|w| w.id.eq_ignore_ascii_case(id.trim()))
    }

    /// Whether this build names one release of the world.
    #[must_use]
    pub fn has_pin(&self) -> bool {
        !self.pinned_tag.is_empty()
    }

    /// Whether the asset named `name` is the release `tag`'s world: the SQL zip by its exact name,
    /// or the built pack's zip, whose name carries the source commit, and never its source zip.
    #[must_use]
    pub fn is_world_asset(&self, name: &str, tag: &str) -> bool {
        match self.form {
            ReleaseForm::SqlDump => name == self.zip_name(tag),
            ReleaseForm::BuiltPack => {
                name.starts_with(self.asset_prefix)
                    && name.ends_with(".zip")
                    && !name.ends_with("-source.zip")
            }
        }
    }

    /// The cached pack of a built-pack release: `<prefix><tag>.pack`.
    #[must_use]
    pub fn pack_name(&self, tag: &str) -> String {
        format!("{}{tag}.pack", self.asset_prefix)
    }

    /// The release's SQL asset: `<prefix><tag>.sql.zip`.
    #[must_use]
    pub fn zip_name(&self, tag: &str) -> String {
        format!("{}{tag}.sql.zip", self.asset_prefix)
    }

    /// The cached dump: `<prefix><tag>.sql`.
    #[must_use]
    pub fn sql_name(&self, tag: &str) -> String {
        format!("{}{tag}.sql", self.asset_prefix)
    }

    /// The asset's stable download address (GitHub redirects it to the file).
    #[must_use]
    pub fn download_url(&self, tag: &str) -> String {
        format!(
            "https://github.com/{}/releases/download/{tag}/{}",
            self.repository,
            self.zip_name(tag)
        )
    }

    /// The cached dump of `tag`, when a fetch has put it in the cache.
    #[must_use]
    pub fn cached_sql(&self, tag: &str) -> Option<PathBuf> {
        cache_dir()
            .map(|d| d.join(self.sql_name(tag)))
            .filter(|p| p.is_file())
    }
}

/// A release tag from what a user types: `0.9.295` or `v0.9.295` (three dot-separated numbers)
/// gives `v0.9.295`; anything else is `None`.
#[must_use]
pub fn parse_tag(s: &str) -> Option<String> {
    let s = s.trim();
    let digits = s.strip_prefix('v').unwrap_or(s);
    let parts: Vec<&str> = digits.split('.').collect();
    let numeric = |p: &&str| !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit());
    (parts.len() == 3 && parts.iter().all(numeric)).then(|| format!("v{digits}"))
}

/// The release's SQL asset: `ACE-World-Database-<tag>.sql.zip`.
#[must_use]
pub fn zip_name(tag: &str) -> String {
    PATCHES.zip_name(tag)
}

/// The dump inside the asset: `ACE-World-Database-<tag>.sql`.
#[must_use]
pub fn sql_name(tag: &str) -> String {
    PATCHES.sql_name(tag)
}

/// The asset's stable download address (GitHub redirects it to the file).
#[must_use]
pub fn download_url(tag: &str) -> String {
    PATCHES.download_url(tag)
}

/// The host family the cache folder follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    Windows,
    MacOs,
    Unix,
}

impl Host {
    /// The host this was built for.
    #[must_use]
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Unix
        }
    }
}

/// The per-user cache folder on `host`, reading the environment through `env` (a variable that is
/// unset, empty or not an absolute path counts as absent). `None` when the variables it needs are
/// all absent.
#[must_use]
pub fn cache_dir_for(host: Host, env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let var = |name: &str| {
        env(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = match host {
        Host::Windows => var("LOCALAPPDATA")?.join("Empyrean"),
        Host::MacOs => var("HOME")?.join("Library/Caches/Empyrean"),
        Host::Unix => var("XDG_CACHE_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".cache")))?
            .join("empyrean"),
    };
    Some(base.join("world-database"))
}

/// The per-user cache folder on this host.
#[must_use]
pub fn cache_dir() -> Option<PathBuf> {
    cache_dir_for(Host::current(), |name| std::env::var_os(name))
}

/// The cached dump of `tag`, when a fetch has put it in the cache.
#[must_use]
pub fn cached_sql(tag: &str) -> Option<PathBuf> {
    PATCHES.cached_sql(tag)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (checks repository tools: the release pin and the cache location)
    use super::*;
    use std::collections::HashMap;

    fn env(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let map: HashMap<String, OsString> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), OsString::from(v)))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn a_tag_is_three_numbers_with_or_without_the_v() {
        assert_eq!(parse_tag("0.9.295").as_deref(), Some("v0.9.295"));
        assert_eq!(parse_tag("v0.9.295").as_deref(), Some("v0.9.295"));
        assert_eq!(parse_tag(" v1.10.0 ").as_deref(), Some("v1.10.0"));
        for bad in [
            "",
            "v",
            "latest",
            "0.9",
            "0.9.295.1",
            "v0.9.x",
            "0..295",
            "vv0.9.295",
            "0.9.295/../x",
            "-1.2.3",
            "0.9.2951234567",
        ] {
            assert_eq!(parse_tag(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_pin_is_a_tag_and_a_sha256() {
        assert_eq!(parse_tag(PINNED_TAG).as_deref(), Some(PINNED_TAG));
        assert_eq!(PINNED_ZIP_SHA256.len(), 64);
        assert!(PINNED_ZIP_SHA256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    }

    #[test]
    fn each_world_is_pinned_to_a_tag_and_a_sha256_of_its_era() {
        for w in WORLDS {
            assert_eq!(WorldLine::by_id(w.id), Some(&w));
            // A built pack follows its newest published release.
            if w.form == ReleaseForm::BuiltPack {
                assert!(!w.has_pin(), "{}", w.id);
                continue;
            }
            assert_eq!(
                parse_tag(w.pinned_tag).as_deref(),
                Some(w.pinned_tag),
                "{}",
                w.id
            );
            assert_eq!(w.pinned_zip_sha256.len(), 64, "{}", w.id);
            assert!(w
                .pinned_zip_sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        }
        assert_eq!(AC1999.era, EraId::Launch);
        assert_eq!(WORLDS[0], PATCHES, "the default world comes first");
        assert_eq!(
            WorldLine::by_id("16PY").map(|w| w.era),
            Some(EraId::Infiltration)
        );
        assert_eq!(PATCHES.era, EraId::Eor);
        assert_eq!(WorldLine::by_id("tod"), None);
        assert_eq!(
            SIXTEEN_PY.download_url("v0.8.8"),
            "https://github.com/ACEmulator/ACE-World-16PY/releases/download/v0.8.8/ACE-World-16PY-db-v0.8.8.sql.zip"
        );
        assert_eq!(
            SIXTEEN_PY.sql_name("v0.8.8"),
            "ACE-World-16PY-db-v0.8.8.sql"
        );
    }

    /// A folder of releases is the world's own folder in it when it has one, else the folder
    /// itself; an unset or empty variable names none. Every Dereth line follows one release.
    #[test]
    fn a_folder_of_releases_is_the_worlds_own_folder_in_it_when_it_has_one() {
        let root = std::env::temp_dir().join(format!("release-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let var = || Some(root.clone().into_os_string());
        assert_eq!(
            release_folder_for("empyrean-world", var()),
            Some(root.clone())
        );
        std::fs::create_dir_all(root.join("empyrean-world")).unwrap();
        assert_eq!(
            release_folder_for("empyrean-world", var()),
            Some(root.join("empyrean-world"))
        );
        assert_eq!(
            release_folder_for("empyrean-world-newdereth", var()),
            Some(root.clone())
        );
        assert_eq!(release_folder_for("empyrean-world", None), None);
        assert_eq!(
            release_folder_for("empyrean-world", Some(OsString::new())),
            None
        );
        for line in [DERETH_INFILTRATION, DERETH_EOR] {
            assert_eq!(line.repository, DERETH_LAUNCH.repository);
            assert_eq!(line.pinned_tag, DERETH_LAUNCH.pinned_tag);
            assert_eq!(
                line.pinned_manifest_sha256,
                DERETH_LAUNCH.pinned_manifest_sha256
            );
        }
        assert_eq!(
            DERETH_EOR.manifest_name("v0.1.0"),
            "empyrean-world-v0.1.0.manifest.json"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_asset_and_its_dump_are_named_after_the_tag() {
        assert_eq!(zip_name("v0.9.295"), "ACE-World-Database-v0.9.295.sql.zip");
        assert_eq!(sql_name("v0.9.295"), "ACE-World-Database-v0.9.295.sql");
        assert_eq!(
            download_url("v0.9.295"),
            "https://github.com/ACEmulator/ACE-World-16PY-Patches/releases/download/v0.9.295/ACE-World-Database-v0.9.295.sql.zip"
        );
    }

    #[test]
    fn the_cache_is_the_hosts_per_user_cache_folder() {
        let (win, home, xdg) = if cfg!(windows) {
            (r"C:\Users\p\AppData\Local", r"C:\Users\p", r"C:\x")
        } else {
            ("/win/local", "/home/p", "/xdg")
        };
        let win_dir = cache_dir_for(Host::Windows, env(&[("LOCALAPPDATA", win), ("HOME", home)]));
        assert_eq!(
            win_dir,
            Some(PathBuf::from(win).join("Empyrean").join("world-database"))
        );
        assert_eq!(
            cache_dir_for(Host::MacOs, env(&[("HOME", home)])),
            Some(PathBuf::from(home).join("Library/Caches/Empyrean/world-database"))
        );
        assert_eq!(
            cache_dir_for(Host::Unix, env(&[("HOME", home), ("XDG_CACHE_HOME", xdg)])),
            Some(PathBuf::from(xdg).join("empyrean").join("world-database"))
        );
        assert_eq!(
            cache_dir_for(Host::Unix, env(&[("HOME", home)])),
            Some(
                PathBuf::from(home)
                    .join(".cache")
                    .join("empyrean")
                    .join("world-database")
            )
        );
        // A relative or empty XDG_CACHE_HOME is ignored, as the XDG specification says.
        assert_eq!(
            cache_dir_for(
                Host::Unix,
                env(&[("HOME", home), ("XDG_CACHE_HOME", "rel")])
            ),
            cache_dir_for(Host::Unix, env(&[("HOME", home), ("XDG_CACHE_HOME", "")])),
        );
        // Without the variables it needs there is no cache folder.
        assert_eq!(cache_dir_for(Host::Windows, env(&[("HOME", home)])), None);
        assert_eq!(cache_dir_for(Host::Unix, env(&[])), None);
    }
}
