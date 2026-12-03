//! The recipe of New Dereth's land from the world's newest release, which the Library's New Dereth
//! data set and a hosted New Dereth world's land are built from: never the rows Lyceum fetches.
//!
//! - **The recipe** is the world file and the few files its land is built from
//!   ([`dereth_pack::land::Recipe`]). A release carries it as a file of its own, named with its
//!   SHA-256 under the manifest's `land`; a release made before releases carried it gives it from
//!   its tag's archive instead, and only the recipe's files are kept.
//! - **Checked** against the land digest the release's manifest names (the manifest itself
//!   checked as a hosted world checks it), so what is built is the land the release's world is
//!   served on.
//! - **Kept** in [`FOLDER`], in the launcher's library folder, with [`MARKER`] naming the release
//!   and the digest. A newer release whose land is another replaces it, whole.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_pack::land::{Recipe, WORLD_FILE};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::host_world::{Folder, Releases};
use crate::world_repos::{Remote, NEW_DERETH};

/// The recipe's folder, in the launcher's library folder.
pub const FOLDER: &str = "newdereth-release";

/// The folder a recipe is written into until it is whole.
const STAGING: &str = ".newdereth-release-new";

/// The folder a release's archive is unpacked into while its recipe is read from it.
const ARCHIVE: &str = ".newdereth-release-archive";

/// The file in [`FOLDER`] naming the release its recipe is from.
pub const MARKER: &str = ".dereth-release.json";

/// The largest recipe file read.
const RECIPE_LIMIT: u64 = 16 * 1024 * 1024;

/// The release the kept recipe is from, and the land digest its manifest names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub release: String,
    pub digest: String,
}

/// The release the recipe in the library folder `library` is from, when one is kept.
#[must_use]
pub fn held(library: &Path) -> Option<Held> {
    let text = std::fs::read_to_string(library.join(FOLDER).join(MARKER)).ok()?;
    serde_json::from_str(&text).ok()
}

/// The world file of the recipe kept in the library folder `library`, when one is.
#[must_use]
pub fn world_file(library: &Path) -> Option<PathBuf> {
    held(library)?;
    let world = library.join(FOLDER).join(WORLD_FILE);
    world.is_file().then_some(world)
}

/// A folder of releases ([`crate::host_world::RELEASES_VAR`]) as a world repository: its releases
/// alone, with no refs and no archives.
pub struct ReleaseFolder {
    pub folder: Folder,
    pub repository: String,
}

impl Remote for ReleaseFolder {
    fn head(&self, branch: &str) -> Result<String, String> {
        Err(format!("A folder of releases has no branch {branch}."))
    }

    fn tags(&self) -> Result<BTreeMap<String, String>, String> {
        Ok(BTreeMap::new())
    }

    fn releases(&self) -> (&dyn Releases, String) {
        (&self.folder, self.repository.clone())
    }

    fn archive_reporting(
        &self,
        _commit: &str,
        _progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Vec<u8>, String> {
        Err("A folder of releases has no archives.".into())
    }

    fn source(&self) -> String {
        format!("folder:{}", self.folder.0.display())
    }
}

/// Where New Dereth's releases are read: the folder of releases
/// [`crate::host_world::RELEASES_VAR`] names, when it names one; else GitHub's.
#[must_use]
pub fn remote() -> Box<dyn Remote> {
    match std::env::var_os(crate::host_world::RELEASES_VAR).filter(|v| !v.is_empty()) {
        Some(folder) => Box::new(ReleaseFolder {
            folder: Folder(PathBuf::from(folder)),
            repository: format!("{}/{}", NEW_DERETH.owner, NEW_DERETH.repo),
        }),
        None => Box::new(crate::world_repos::GitHub {
            owner: NEW_DERETH.owner,
            repo: NEW_DERETH.repo,
        }),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Bring the recipe kept in the library folder `library` up to the newest release of `remote`,
/// read only when it is another release than the one kept. Answers the recipe's world file.
///
/// # Errors
/// A release that can't be read or doesn't check, one that names no land, a recipe file that
/// isn't the one its manifest names, a recipe whose land isn't the manifest's, and folders that
/// won't be written.
pub fn bring_up_to_date(remote: &dyn Remote, library: &Path) -> Result<PathBuf, String> {
    let (net, repository) = remote.releases();
    let (manifest, _) = crate::host_world::newest(net, &repository)
        .map_err(|e| format!("New Dereth's newest release can't be read: {e}"))?;
    let release = manifest.release.as_str();
    let land = manifest
        .land
        .as_ref()
        .ok_or_else(|| format!("New Dereth {release} names no land."))?;
    let now = Held {
        release: release.to_owned(),
        digest: land.digest.clone(),
    };
    if held(library).as_ref() == Some(&now) {
        if let Some(world) = world_file(library) {
            return Ok(world);
        }
    }
    let recipe = match &land.recipe {
        Some(a) => {
            if a.asset.is_empty()
                || a.asset.contains(['/', '\\'])
                || a.asset == dereth_world_release::MANIFEST
            {
                return Err(format!(
                    "New Dereth {release}'s manifest names its land recipe {}.",
                    a.asset
                ));
            }
            let bytes = net.asset(&repository, release, &a.asset, RECIPE_LIMIT)?;
            if sha256_hex(&bytes) != a.sha256 {
                return Err(format!(
                    "New Dereth {release}'s {} is not the file its manifest names.",
                    a.asset
                ));
            }
            let text = std::str::from_utf8(&bytes)
                .map_err(|_| format!("New Dereth {release}'s {} is not text.", a.asset))?;
            Recipe::parse(text)?
        }
        None => from_archive(remote, release, library)?,
    };
    if recipe.release_digest()?.as_deref() != Some(land.digest.as_str()) {
        return Err(format!(
            "New Dereth {release}'s land recipe is not the one its manifest names."
        ));
    }
    place(&recipe, &now, library)
}

/// The recipe of release `release` of `remote`, read from its tag's archive: the release came
/// before releases carried their recipe.
fn from_archive(remote: &dyn Remote, release: &str, library: &Path) -> Result<Recipe, String> {
    let commit = remote
        .tags()?
        .get(release)
        .cloned()
        .ok_or_else(|| format!("{} has no tag {release}.", remote.source()))?;
    let bytes = remote.archive(&commit)?;
    let dir = library.join(ARCHIVE);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let recipe = crate::world_repos::unpack(&bytes, &dir)
        .and_then(|_| Recipe::of_world(&dir.join(WORLD_FILE)));
    let _ = std::fs::remove_dir_all(&dir);
    recipe
}

/// Keep `recipe`, from the release `held` names, in the library folder `library`, in place of
/// the one there only once it is whole. Answers its world file.
fn place(recipe: &Recipe, held: &Held, library: &Path) -> Result<PathBuf, String> {
    let staging = library.join(STAGING);
    let folder = library.join(FOLDER);
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    recipe.write_into(&staging)?;
    let marker = serde_json::to_vec_pretty(held).map_err(|e| e.to_string())?;
    std::fs::write(staging.join(MARKER), marker).map_err(|e| e.to_string())?;
    if folder.exists() {
        std::fs::remove_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    std::fs::rename(&staging, &folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(folder.join(WORLD_FILE))
}

#[cfg(test)]
pub(crate) mod tests {
    //! Behaviour: none (the launcher keeps New Dereth's land recipe from its newest release)
    use super::*;

    pub(crate) const WORLD: &str =
        "format_version = 2\nkey = \"newdereth\"\n[land]\nland_format = 1\n\
        recipes = \"land/recipes.tsv\"\nconverter_args = [\"--vaults\", \"land/vaults.txt\"]\n";

    pub(crate) fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("dereth-release-land-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A recipe whose vaults file says `vaults`.
    pub(crate) fn recipe(vaults: &str) -> Recipe {
        Recipe {
            files: [
                (WORLD_FILE.to_owned(), WORLD.to_owned()),
                ("land/vaults.txt".to_owned(), vaults.to_owned()),
                ("land/recipes.tsv".to_owned(), "1\tabc\n".to_owned()),
            ]
            .into(),
        }
    }

    /// Release `tag` into the folder of releases `root`: its manifest naming `digest` for the land,
    /// and, when `carried`, the recipe file the release carries.
    pub(crate) fn release(root: &Path, tag: &str, digest: &str, carried: Option<&Recipe>) {
        let dir = root.join(tag);
        std::fs::create_dir_all(&dir).unwrap();
        let recipe = carried.map(|r| {
            let text = r.text();
            std::fs::write(dir.join(dereth_pack::land::RECIPE), &text).unwrap();
            serde_json::json!({ "asset": dereth_pack::land::RECIPE, "sha256": sha256_hex(text.as_bytes()) })
        });
        let manifest = serde_json::json!({
            "format": 2, "world": "empyrean-world-newdereth", "release": tag, "layers": [],
            "land": { "digest": digest, "content_sha256": null, "generation": 1001, "recipe": recipe },
        });
        std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    }

    pub(crate) fn digest(r: &Recipe) -> String {
        r.release_digest().unwrap().unwrap()
    }

    pub(crate) fn folder_remote(root: &Path) -> ReleaseFolder {
        ReleaseFolder {
            folder: Folder(root.to_path_buf()),
            repository: "dereth-network/empyrean-world-newdereth".into(),
        }
    }

    /// The newest release's recipe is kept in the library, checked against its manifest; it is
    /// read again only for another release, and a newer release whose land is another replaces it.
    #[test]
    fn the_newest_releases_recipe_is_kept_in_the_library_and_follows_newer_releases() {
        let dir = scratch("follows");
        let (root, library) = (dir.join("releases"), dir.join("library"));
        let first = recipe("a vault\n");
        release(&root, "v0.1.0", &digest(&first), Some(&first));
        let remote = folder_remote(&root);
        let world = bring_up_to_date(&remote, &library).unwrap();
        assert_eq!(world, library.join(FOLDER).join(WORLD_FILE));
        assert_eq!(Recipe::of_world(&world).unwrap(), first);
        assert_eq!(
            held(&library),
            Some(Held {
                release: "v0.1.0".into(),
                digest: digest(&first)
            })
        );
        // The same release: nothing read again.
        std::fs::remove_file(root.join("v0.1.0").join(dereth_pack::land::RECIPE)).unwrap();
        assert_eq!(bring_up_to_date(&remote, &library), Ok(world.clone()));
        // A newer release with another land: its recipe takes the old one's place.
        let second = recipe("two vaults\n");
        release(&root, "v0.1.1", &digest(&second), Some(&second));
        assert_eq!(bring_up_to_date(&remote, &library), Ok(world.clone()));
        assert_eq!(Recipe::of_world(&world).unwrap(), second);
        assert_eq!(held(&library).unwrap().release, "v0.1.1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A recipe file that isn't the one the manifest hashes, or a recipe whose land isn't the one
    /// the manifest names, is refused, and the recipe kept stays as it was.
    #[test]
    fn a_recipe_the_manifest_does_not_name_is_refused_and_the_kept_one_stays() {
        let dir = scratch("refused");
        let (root, library) = (dir.join("releases"), dir.join("library"));
        let first = recipe("a vault\n");
        release(&root, "v0.1.0", &digest(&first), Some(&first));
        let remote = folder_remote(&root);
        let world = bring_up_to_date(&remote, &library).unwrap();
        // A land digest of another recipe.
        let other = recipe("another vault\n");
        release(&root, "v0.1.1", &digest(&other), Some(&first));
        assert_eq!(
            bring_up_to_date(&remote, &library),
            Err("New Dereth v0.1.1's land recipe is not the one its manifest names.".into())
        );
        // A recipe file changed after its manifest was made.
        release(&root, "v0.1.2", &digest(&first), Some(&first));
        std::fs::write(
            root.join("v0.1.2").join(dereth_pack::land::RECIPE),
            other.text(),
        )
        .unwrap();
        assert_eq!(
            bring_up_to_date(&remote, &library),
            Err("New Dereth v0.1.2's land-recipe.json is not the file its manifest names.".into())
        );
        assert_eq!(held(&library).unwrap().release, "v0.1.0");
        assert_eq!(Recipe::of_world(&world).unwrap(), first);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A release made before releases carried their recipe gives it from its tag's archive: only
    /// the recipe's files are kept, none of the world's rows.
    #[test]
    fn a_release_without_its_recipe_gives_it_from_its_tags_archive() {
        struct Archived(ReleaseFolder, Vec<u8>);
        impl Remote for Archived {
            fn head(&self, b: &str) -> Result<String, String> {
                self.0.head(b)
            }
            fn tags(&self) -> Result<BTreeMap<String, String>, String> {
                Ok([("v0.1.0".to_owned(), format!("{:040x}", 7))].into())
            }
            fn releases(&self) -> (&dyn Releases, String) {
                self.0.releases()
            }
            fn archive_reporting(
                &self,
                commit: &str,
                _progress: &mut dyn FnMut(u64, Option<u64>),
            ) -> Result<Vec<u8>, String> {
                assert_eq!(commit, format!("{:040x}", 7));
                Ok(self.1.clone())
            }
            fn source(&self) -> String {
                "a stand-in".into()
            }
        }
        let dir = scratch("archive");
        let (root, library) = (dir.join("releases"), dir.join("library"));
        let first = recipe("a vault\n");
        release(&root, "v0.1.0", &digest(&first), None);
        let mut archive = Vec::new();
        {
            let gz = flate2::write::GzEncoder::new(&mut archive, flate2::Compression::fast());
            let mut tar = tar::Builder::new(gz);
            let rows = [("base/rows.toml", "rows the land doesn't need\n")];
            for (path, text) in first
                .files
                .iter()
                .map(|(p, t)| (p.as_str(), t.as_str()))
                .chain(rows)
            {
                let mut h = tar::Header::new_gnu();
                h.set_size(text.len() as u64);
                h.set_mode(0o644);
                h.set_cksum();
                tar.append_data(&mut h, format!("world-v0.1.0/{path}"), text.as_bytes())
                    .unwrap();
            }
            tar.into_inner().unwrap().finish().unwrap();
        }
        let remote = Archived(folder_remote(&root), archive);
        let world = bring_up_to_date(&remote, &library).unwrap();
        assert_eq!(Recipe::of_world(&world).unwrap(), first);
        assert!(!library.join(FOLDER).join("base").exists());
        assert!(!library.join(ARCHIVE).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
