//! The place package of a world's era: the portal table and places `dereth-places` builds from the
//! era's public world database, which the Dereth client takes in as hints for its travel
//! (`--nav-hints`), under what the character learns in play and what the world's server
//! publishes.
//!
//! A world plays the era it says it plays ([`crate::eras`]); a world of Asheron's Call 2 has no
//! package. Each package is kept in the launcher's data folder, one folder for each era and
//! release of its database (`places/<era>-<release>/`), and built the first time a world of that
//! era is joined: the database is fetched into the per-user folder Empyrean's import tool keeps
//! world databases in (so a machine that hosts Empyrean downloads nothing twice), read, and
//! written out, in about a second once it is there.
//!
//! Each era's database is a layer of `empyrean-world`, the world SQL its newest release names for
//! the layer, or until a release zips it, one pinned database ([`EraDatabase`]). A package is used
//! for [`FRESH`] after it was built before the newest release is asked again, and kept on when the
//! release list does not answer; a package built from the pinned database is used until a
//! release zips the layer, and then one is built from that.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use dereth_places::{Fetch, PLACES_FILE, PORTALS_FILE};
use dereth_primitives::EraId;
use dereth_world_places::eras::EraDatabase;
use dereth_world_places::Source;

/// How long a package of a database that follows its newest release is used before the release
/// list is asked whether there is a newer one.
pub const FRESH: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Which rules a package was built by: raised whenever what goes into a package changes, so one
/// built before is built again rather than used. 2: destroyed portals are left out. 3: the spells
/// that send to a fixed place are in its places.
pub const BUILT_BY: u32 = 3;

/// The folder in the launcher's data folder that holds the packages.
#[must_use]
pub fn root(data: &Path) -> PathBuf {
    data.join("places")
}

/// The era a world's package is of: the one it plays, or none for a world of Asheron's Call 2.
#[must_use]
pub fn era_of(world: &crate::world::World) -> Option<EraId> {
    if world.game != crate::world::Game::Dereth {
        return None;
    }
    Some(
        world
            .era
            .as_deref()
            .and_then(EraId::parse)
            .unwrap_or(EraId::Eor),
    )
}

/// The folder of `era`'s package built from release `tag` by these rules ([`BUILT_BY`]).
#[must_use]
pub fn folder(root: &Path, era: EraId, tag: &str) -> PathBuf {
    root.join(format!("{}-{tag}-{}", era.name(), built_by()))
}

/// The end of a package folder's name that says which rules built it.
fn built_by() -> String {
    format!("b{BUILT_BY}")
}

/// Whether `dir` holds a whole package.
fn whole(dir: &Path) -> bool {
    dir.join(PORTALS_FILE).is_file() && dir.join(PLACES_FILE).is_file()
}

/// When the package in `dir` was built.
fn built_at(dir: &Path) -> Option<SystemTime> {
    std::fs::metadata(dir.join(PLACES_FILE))
        .and_then(|m| m.modified())
        .ok()
}

/// The newest whole package of `era` in `root`, by when it was built.
fn newest(root: &Path, era: EraId) -> Option<PathBuf> {
    let prefix = format!("{}-", era.name());
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix) && n.ends_with(&format!("-{}", built_by())))
                && whole(p)
        })
        .max_by_key(|p| built_at(p))
}

/// The package of `era` ready to use without the network: the pinned release's, or for a database
/// that follows its newest release, the newest built within [`FRESH`] of `now`.
#[must_use]
pub fn ready(root: &Path, era: EraId, now: SystemTime) -> Option<PathBuf> {
    ready_of(root, EraDatabase::of(era), now)
}

fn ready_of(root: &Path, db: &EraDatabase, now: SystemTime) -> Option<PathBuf> {
    let era = db.era;
    if db.pinned() {
        return Some(folder(root, era, db.tag)).filter(|d| whole(d));
    }
    newest(root, era).filter(|d| {
        // Built after `now` (a clock set back): new.
        built_at(d)
            .map(|t| now.duration_since(t).unwrap_or(Duration::ZERO))
            .is_some_and(|age| age < FRESH)
    })
}

/// The package of `era`, built into `root` first when there is none ready: its database fetched
/// into `databases` (the per-user world-database folder) through `fetch` unless it is there,
/// read, and written out. `say` hears what is being done. A package of a database following its
/// newest release that the network cannot renew is used as it is.
///
/// # Errors
/// There was no package and none could be built: the database could not be fetched or read, or
/// the package could not be written.
pub fn prepare(
    root: &Path,
    databases: &Path,
    era: EraId,
    fetch: &dyn Fetch,
    now: SystemTime,
    say: &mut dyn FnMut(&str),
) -> Result<PathBuf, String> {
    prepare_of(root, databases, EraDatabase::of(era), fetch, now, say)
}

fn prepare_of(
    root: &Path,
    databases: &Path,
    db: &EraDatabase,
    fetch: &dyn Fetch,
    now: SystemTime,
    say: &mut dyn FnMut(&str),
) -> Result<PathBuf, String> {
    let era = db.era;
    if let Some(dir) = ready_of(root, db, now) {
        return Ok(dir);
    }
    let (sql, tag) = match dereth_places::fetch_database_of(db, databases, fetch, say) {
        Ok(found) => found,
        Err(e) => {
            return newest(root, era).ok_or(e);
        }
    };
    let dir = folder(root, era, &tag);
    if whole(&dir) {
        // Built before from this release: used again from now.
        let _ = std::fs::File::options()
            .append(true)
            .open(dir.join(PLACES_FILE))
            .and_then(|f| f.set_modified(now));
        return Ok(dir);
    }
    say(&format!("building the places of {}", era.name()));
    let content = dereth_places::read_database(db, &sql)?;
    dereth_places::build(&content, "Dereth", Source::Hint, &dir)?;
    drop_superseded(root, era);
    Ok(dir)
}

/// Remove `era`'s packages built by earlier rules (a folder of the era's whose name does not end
/// with these rules' mark), now one by these rules is there: they are never used again.
fn drop_superseded(root: &Path, era: EraId) {
    let prefix = format!("{}-", era.name());
    let mark = format!("-{}", built_by());
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for p in entries.flatten().map(|e| e.path()) {
        let stale = p.is_dir()
            && p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix) && !n.ends_with(&mark));
        if stale {
            let _ = std::fs::remove_dir_all(&p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::io::Write;

    /// The newest release of a built world, its zip holding `sql`, or a pinned release whose
    /// asset is `sql` itself; the release list's answers and the downloads counted, and nothing
    /// answered once `down`.
    struct Net {
        zip: Vec<u8>,
        sql: Vec<u8>,
        asked: Cell<usize>,
        downloads: Cell<usize>,
        down: Cell<bool>,
    }

    impl Net {
        fn new(sql: &str) -> Self {
            let mut out = std::io::Cursor::new(Vec::new());
            let mut w = zip::ZipWriter::new(&mut out);
            w.start_file("world/world.sql", zip::write::SimpleFileOptions::default())
                .expect("a member");
            w.write_all(sql.as_bytes()).expect("written");
            w.finish().expect("finished");
            Self {
                zip: out.into_inner(),
                sql: sql.as_bytes().to_vec(),
                asked: Cell::new(0),
                downloads: Cell::new(0),
                down: Cell::new(false),
            }
        }
    }

    fn sha256(bytes: &[u8]) -> String {
        use sha2::Digest;
        sha2::Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    impl Fetch for Net {
        fn text(&self, _url: &str, _accept: &str) -> Result<String, String> {
            if self.down.get() {
                return Err("no network".into());
            }
            self.asked.set(self.asked.get() + 1);
            Ok(serde_json::json!({
                "tag_name": "v9.9.9",
                "assets": [{ "name": "a-world-v9.9.9.zip",
                             "digest": format!("sha256:{}", sha256(&self.zip)),
                             "browser_download_url": "https://example.invalid/world.zip" }],
            })
            .to_string())
        }
        fn bytes(&self, url: &str, _limit: u64) -> Result<Vec<u8>, String> {
            if self.down.get() {
                return Err("no network".into());
            }
            self.downloads.set(self.downloads.get() + 1);
            Ok(if url.ends_with(".sql") {
                self.sql.clone()
            } else {
                self.zip.clone()
            })
        }
    }

    /// A database following its newest release of a built world's zip.
    fn newest_built() -> EraDatabase {
        EraDatabase {
            era: dereth_primitives::EraId::NewDereth,
            repository: "a/world",
            asset_prefix: "a-world-",
            tag: "",
            sha256: "",
            form: dereth_world_places::eras::Form::BuiltWorld,
            asset: "",
            layer: "",
            fallback: None,
        }
    }

    /// The Launch era's database as it is published, pinned to `sql`'s SHA-256.
    fn pinned_sql(sql: &str) -> EraDatabase {
        EraDatabase {
            tag: "v9.9.9",
            sha256: Box::leak(sha256(sql.as_bytes()).into_boxed_str()),
            ..dereth_world_places::eras::LAUNCH_SQL
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "dereth-launch-places-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// A world database of one lifestone: enough for a package.
    const SQL: &str = "CREATE TABLE `weenie` (`class_Id` int, `class_Name` varchar(100), `type` int, `last_Modified` datetime);\n\
CREATE TABLE `landblock_instance` (`guid` int, `weenie_Class_Id` int, `obj_Cell_Id` int, `origin_X` float, `origin_Y` float, `origin_Z` float, `angles_W` float, `angles_X` float, `angles_Y` float, `angles_Z` float, `is_Link_Child` bit(1), `last_Modified` datetime);\n\
CREATE TABLE `weenie_properties_string` (`id` int, `object_Id` int, `type` smallint, `value` text);\n\
INSERT INTO `weenie` VALUES (1001,'lifestone',25,'2005-02-09 10:00:00');\n\
INSERT INTO `weenie_properties_string` VALUES (1,1001,1,'Life Stone');\n\
INSERT INTO `landblock_instance` VALUES (2,1001,2847146017,84,7.5,94.005,1,0,0,0,'\\0','2005-02-09');\n";

    /// Behaviour: none (tooling: the launcher builds a world's era's place package from the
    /// pinned release's SQL the first time the era is joined, and uses it again without the
    /// network)
    #[test]
    fn a_pinned_eras_package_is_built_once_and_used_again_without_the_network() {
        let dir = scratch("pinned");
        let (root, dbs) = (dir.join("places"), dir.join("databases"));
        let net = Net::new(SQL);
        let db = pinned_sql(SQL);
        let t0 = SystemTime::now();
        let built = prepare_of(&root, &dbs, &db, &net, t0, &mut |_| {}).expect("built");
        assert_eq!(built, folder(&root, EraId::Launch, "v9.9.9"));
        assert!(whole(&built), "both documents written");
        assert!(
            dbs.join("empyrean-world-base-v9.9.9.sql").is_file(),
            "kept as it came"
        );
        net.down.set(true);
        let later = t0 + Duration::from_secs(365 * 24 * 60 * 60);
        assert_eq!(ready_of(&root, &db, later), Some(built.clone()));
        let again = prepare_of(&root, &dbs, &db, &net, later, &mut |_| {}).expect("ready");
        assert_eq!(again, built);
        assert_eq!((net.asked.get(), net.downloads.get()), (0, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Behaviour: none (tooling: the launcher builds a world's era's place package the first time
    /// the era is joined, uses it again without the network, and keeps a package of a database
    /// following its newest release on when the release list cannot be asked)
    #[test]
    fn an_eras_package_is_built_once_used_again_and_kept_when_the_network_is_down() {
        let dir = scratch("built");
        let (root, dbs) = (dir.join("places"), dir.join("databases"));
        let net = Net::new(SQL);
        let db = newest_built();
        let era = db.era;
        let t0 = SystemTime::now();
        let built = prepare_of(&root, &dbs, &db, &net, t0, &mut |_| {}).expect("built");
        assert_eq!(built, folder(&root, era, "v9.9.9"));
        assert!(whole(&built), "both documents written");
        assert!(
            std::fs::read_to_string(built.join(PORTALS_FILE))
                .expect("the portal table")
                .starts_with("dereth-navigation-store"),
            "a portal table"
        );
        // Fresh: used again without asking.
        let again = prepare_of(&root, &dbs, &db, &net, t0, &mut |_| {}).expect("ready");
        assert_eq!(again, built);
        assert_eq!((net.asked.get(), net.downloads.get()), (1, 1));
        // A fortnight on, the list is asked again; with no answer, the package is kept on.
        let later = t0 + Duration::from_secs(14 * 24 * 60 * 60);
        net.down.set(true);
        let kept = prepare_of(&root, &dbs, &db, &net, later, &mut |_| {}).expect("kept");
        assert_eq!(kept, built);
        // With an answer, the same release: no download, and fresh again.
        net.down.set(false);
        prepare_of(&root, &dbs, &db, &net, later, &mut |_| {}).expect("renewed");
        assert_eq!((net.asked.get(), net.downloads.get()), (2, 1));
        assert_eq!(ready_of(&root, &db, later), Some(built));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Behaviour: none (tooling: a package built by earlier rules, which let destroyed portals
    /// in, is built again rather than used, and then removed)
    #[test]
    fn a_package_built_by_earlier_rules_is_built_again() {
        let dir = scratch("stale");
        let (root, dbs) = (dir.join("places"), dir.join("databases"));
        let net = Net::new(SQL);
        let db = pinned_sql(SQL);
        let t0 = SystemTime::now();
        // Another era's package stays, whatever built it.
        let other = root.join("eor-v0.9.1");
        std::fs::create_dir_all(&other).expect("a folder");
        // A whole package of the same release, in the folder the earlier rules named.
        let stale = root.join("launch-v9.9.9");
        std::fs::create_dir_all(&stale).expect("a folder");
        std::fs::write(stale.join(PORTALS_FILE), "stale").expect("written");
        std::fs::write(stale.join(PLACES_FILE), "stale").expect("written");
        assert_eq!(ready_of(&root, &db, t0), None, "not used");
        let built = prepare_of(&root, &dbs, &db, &net, t0, &mut |_| {}).expect("built");
        assert_ne!(built, stale);
        assert!(
            !stale.exists(),
            "the package of the earlier rules is removed"
        );
        assert!(other.exists(), "another era's package is left");
        assert!(std::fs::read_to_string(built.join(PORTALS_FILE))
            .expect("the portal table")
            .starts_with("dereth-navigation-store"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Behaviour: none (tooling: a world's package is of the era it plays, the end of retail when
    /// it names none, and an Asheron's Call 2 world has none)
    #[test]
    fn a_worlds_package_is_of_the_era_it_plays() {
        let mut w = crate::world::World::new("w", "W");
        assert_eq!(era_of(&w), Some(EraId::Eor));
        w.era = Some("infiltration".into());
        assert_eq!(era_of(&w), Some(EraId::Infiltration));
        w.game = crate::world::Game::Auberean;
        assert_eq!(era_of(&w), None);
    }

    /// `empyrean-world` as GitHub serves it: its newest release's manifest, which zips the base's
    /// world SQL (`SQL`) in `v9.9.9` once `zipped`, and the files of its releases.
    struct World {
        zipped: Cell<bool>,
        sql: Vec<u8>,
        zip: Vec<u8>,
    }

    impl World {
        fn manifest(&self) -> String {
            let world_sql = if self.zipped.get() {
                serde_json::json!({ "release": "v9.9.9", "asset": "base.world.sql.zip",
                                    "sha256": sha256(&self.sql), "size": self.sql.len() })
            } else {
                serde_json::Value::Null
            };
            serde_json::json!({
                "format": 2, "world": "empyrean-world", "release": "v9.9.9",
                "layers": [{ "id": "base", "dataset_id": "00", "era": "launch", "written": true,
                             "pack": { "release": "v9.9.9", "asset": "base.pack", "sha256": "00",
                                       "size": 1, "sql": [], "world_sql": world_sql } }],
            })
            .to_string()
        }
    }

    impl Fetch for World {
        fn text(&self, _url: &str, _accept: &str) -> Result<String, String> {
            Ok(serde_json::json!({
                "tag_name": "v9.9.9",
                "assets": [{ "name": "manifest.json",
                             "digest": format!("sha256:{}", sha256(self.manifest().as_bytes())),
                             "browser_download_url": "https://example.invalid/manifest.json" }],
            })
            .to_string())
        }
        fn bytes(&self, url: &str, _limit: u64) -> Result<Vec<u8>, String> {
            Ok(if url.ends_with("manifest.json") {
                self.manifest().into_bytes()
            } else if url.ends_with(".zip") {
                self.zip.clone()
            } else {
                self.sql.clone()
            })
        }
    }

    /// Behaviour: none (tooling: while `empyrean-world`'s releases don't zip an era's world SQL,
    /// the era's package is built from its pinned database and used; once a release zips it, the
    /// package is built from that the next time the release is asked, and the earlier one is never
    /// missing in between)
    #[test]
    fn an_eras_package_follows_its_world_release_once_one_zips_its_world_sql() {
        let dir = scratch("follows");
        let (root, dbs) = (dir.join("places"), dir.join("databases"));
        let mut out = std::io::Cursor::new(Vec::new());
        let mut w = zip::ZipWriter::new(&mut out);
        w.start_file("base.world.sql", zip::write::SimpleFileOptions::default())
            .expect("a member");
        w.write_all(SQL.as_bytes()).expect("written");
        w.finish().expect("finished");
        let net = World {
            zipped: Cell::new(false),
            sql: SQL.as_bytes().to_vec(),
            zip: out.into_inner(),
        };
        // The base, falling back to its SQL pinned to `SQL` in `v9.9.8`.
        let fallback = EraDatabase {
            tag: "v9.9.8",
            sha256: Box::leak(sha256(SQL.as_bytes()).into_boxed_str()),
            ..dereth_world_places::eras::LAUNCH_SQL
        };
        let db = EraDatabase {
            fallback: Some(Box::leak(Box::new(fallback))),
            ..dereth_world_places::eras::LAUNCH
        };
        let t0 = SystemTime::now();
        let pinned = prepare_of(&root, &dbs, &db, &net, t0, &mut |_| {}).expect("built");
        assert_eq!(pinned, folder(&root, EraId::Launch, "v9.9.8"));
        assert_eq!(ready_of(&root, &db, t0), Some(pinned.clone()));
        // A release zips it: the package built before is used until the release is asked again.
        net.zipped.set(true);
        let later = t0 + FRESH + Duration::from_secs(1);
        assert_eq!(ready_of(&root, &db, t0), Some(pinned.clone()));
        assert_eq!(ready_of(&root, &db, later), None, "asked again");
        let followed = prepare_of(&root, &dbs, &db, &net, later, &mut |_| {}).expect("built");
        assert_eq!(followed, folder(&root, EraId::Launch, "v9.9.9"));
        assert!(whole(&followed));
        assert!(dbs.join("empyrean-world-base-v9.9.9.sql.zip").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
