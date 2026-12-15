//! Builds a world's portal table and places for an era from the era's public world database,
//! fetching and caching the database first.
//!
//! The library is what the program does and what a launcher does for a world it joins.
//!
//! **Depends on** `dereth-world-places` (the documents, the dump reader and where each era's
//! database is published), `dereth-world-release` (a world release's manifest, which names each
//! layer's world SQL zipped) and `dereth-primitives`. **Used by** the `dereth-places` program and the
//! launcher's knowledge (`dereth-launch`), which builds the places of a world's era.
//!
//! The network arrives through [`Fetch`]: the program fetches with its own HTTP client, and the
//! launcher with its own. With the `cli` feature off, nothing here brings an HTTP client.
//!
//! **Must never** write anywhere but the cache folder and the folder it is given.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use dereth_primitives::EraId;
use dereth_world_places::eras::{EraDatabase, Form};
use dereth_world_places::{sql, Source, WorldPlaces};
use sha2::{Digest, Sha256};

/// The largest download (a dump's or a layer's zip is about 20 to 35 MB, the Launch world's SQL
/// unzipped about 44 MB).
pub const ZIP_LIMIT: u64 = 512 * 1024 * 1024;

/// The largest manifest fetched.
const MANIFEST_LIMIT: u64 = 16 * 1024 * 1024;

/// What the network is to this crate: the text at an address, or its bytes.
pub trait Fetch {
    /// The text at `url`, asked for as `accept`.
    ///
    /// # Errors
    /// The address did not answer, or answered with an error; the text says which.
    fn text(&self, url: &str, accept: &str) -> Result<String, String>;

    /// The bytes at `url`, at most `limit` of them.
    ///
    /// # Errors
    /// As [`Self::text`], or the answer was longer than `limit`.
    fn bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String>;
}

/// The per-user folder Empyrean's import tool keeps the world databases in, from the environment:
/// `%LOCALAPPDATA%\Empyrean\world-database` on Windows, `~/Library/Caches/Empyrean/world-database`
/// on macOS, and `$XDG_CACHE_HOME/empyrean/world-database` (else `~/.cache/...`) elsewhere.
#[must_use]
pub fn cache_dir() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if cfg!(windows) {
        var("LOCALAPPDATA").map(|d| d.join("Empyrean").join("world-database"))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Caches/Empyrean/world-database"))
    } else {
        var("XDG_CACHE_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".cache")))
            .map(|d| d.join("empyrean").join("world-database"))
    }
}

/// A release to fetch: its tag, its asset's address and the SHA-256 the asset must have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub url: String,
    pub sha256: String,
}

/// The release of `db` to fetch: the pinned one, or the newest its release list names.
///
/// # Errors
/// The release list did not answer, or not as expected.
pub fn release(db: &EraDatabase, fetch: &dyn Fetch) -> Result<Release, String> {
    if db.pinned() {
        return Ok(Release {
            tag: db.tag.to_owned(),
            url: db.download_url(db.tag),
            sha256: db.sha256.to_owned(),
        });
    }
    let url = db.latest_url();
    let text = fetch.text(&url, "application/vnd.github+json")?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{url}: not the answer expected: {e}"))?;
    let tag = v["tag_name"]
        .as_str()
        .ok_or_else(|| format!("{url}: the release has no tag"))?
        .to_owned();
    let asset = v["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| {
            a["name"]
                .as_str()
                .is_some_and(|n| db.is_world_asset(n, &tag))
        })
        .ok_or_else(|| format!("release {tag} of {} has no world zip", db.repository))?;
    let sha256 = asset["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or_else(|| format!("release {tag} lists no SHA-256 for its world zip"))?
        .to_ascii_lowercase();
    let url = asset["browser_download_url"]
        .as_str()
        .ok_or_else(|| format!("release {tag}'s world zip has no address"))?
        .to_owned();
    Ok(Release { tag, url, sha256 })
}

/// The copy of `db`'s release `tag` in `dir` ([`EraDatabase::kept_file`]), when a fetch has kept it
/// there.
#[must_use]
pub fn cached(db: &EraDatabase, dir: &Path, tag: &str) -> Option<PathBuf> {
    Some(dir.join(db.kept_file(tag))).filter(|p| p.is_file())
}

/// The era's database in the cache `dir`, fetched first unless it is there: its path and tag.
/// `say` hears what is being done (a download, and how long it took).
///
/// # Errors
/// The release could not be found or fetched, its SHA-256 is not the one expected, or the cache
/// could not be written.
pub fn fetch_database(
    era: EraId,
    dir: &Path,
    fetch: &dyn Fetch,
    say: &mut dyn FnMut(&str),
) -> Result<(PathBuf, String), String> {
    fetch_database_of(EraDatabase::of(era), dir, fetch, say)
}

/// The database `db` in the cache `dir`, as [`fetch_database`] gives an era's.
///
/// # Errors
/// As [`fetch_database`].
pub fn fetch_database_of(
    db: &EraDatabase,
    dir: &Path,
    fetch: &dyn Fetch,
    say: &mut dyn FnMut(&str),
) -> Result<(PathBuf, String), String> {
    if db.form == Form::Layer {
        return fetch_layer(db, dir, fetch, say);
    }
    if db.pinned() {
        if let Some(path) = cached(db, dir, db.tag) {
            return Ok((path, db.tag.to_owned()));
        }
    }
    let r = release(db, fetch)?;
    if let Some(path) = cached(db, dir, &r.tag) {
        return Ok((path, r.tag));
    }
    say(&format!("downloading {}", r.url));
    let bytes = fetch.bytes(&r.url, ZIP_LIMIT)?;
    let actual: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if actual != r.sha256 {
        return Err(format!(
            "{} has SHA-256 {actual}, not {}: nothing is kept",
            r.url, r.sha256
        ));
    }
    let path = match db.form {
        Form::Sql => keep(db, &r.tag, &bytes, dir)?,
        Form::SqlZip | Form::BuiltWorld | Form::Layer => unzip(db, &r.tag, &bytes, dir)?,
    };
    say(&format!("kept {}", path.display()));
    Ok((path, r.tag))
}

/// A layer's world SQL ([`Form::Layer`]): the zip the newest release's manifest names for it,
/// downloaded unless it is kept already, or, until a release zips it, the fallback's database. With
/// the network down, a copy of the fallback kept already serves.
fn fetch_layer(
    db: &EraDatabase,
    dir: &Path,
    fetch: &dyn Fetch,
    say: &mut dyn FnMut(&str),
) -> Result<(PathBuf, String), String> {
    let fallback = db
        .fallback
        .ok_or_else(|| format!("the {} layer names no fallback", db.layer))?;
    let zipped = match newest_zip(db, fetch) {
        Ok(z) => z,
        Err(e) => {
            if fallback.pinned() {
                if let Some(path) = cached(fallback, dir, fallback.tag) {
                    return Ok((path, fallback.tag.to_owned()));
                }
            }
            return Err(e);
        }
    };
    let Some(z) = zipped else {
        say(&format!(
            "{}'s newest release doesn't zip the {} layer's world SQL: reading {}",
            db.world(),
            db.layer,
            fallback.repository
        ));
        return fetch_database_of(fallback, dir, fetch, say);
    };
    if let Some(path) = cached(db, dir, &z.release) {
        return Ok((path, z.release));
    }
    let url = db.asset_url(&z.release, &z.asset);
    say(&format!("downloading {url}"));
    let zip = fetch.bytes(&url, ZIP_LIMIT)?;
    let path = keep_layer(db, &z, &zip, dir)?;
    say(&format!("kept {}", path.display()));
    Ok((path, z.release))
}

/// The world SQL zip the newest release's manifest names for `db`'s layer: `None` when it names
/// none. The manifest is checked against the SHA-256 its release lists.
fn newest_zip(
    db: &EraDatabase,
    fetch: &dyn Fetch,
) -> Result<Option<dereth_world_release::WorldSql>, String> {
    let url = db.latest_url();
    let text = fetch.text(&url, "application/vnd.github+json")?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{url}: not the answer expected: {e}"))?;
    let tag = v["tag_name"]
        .as_str()
        .ok_or_else(|| format!("{url}: the release has no tag"))?
        .to_owned();
    let asset = v["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["name"].as_str() == Some(dereth_world_release::MANIFEST))
        .ok_or_else(|| format!("release {tag} of {} has no manifest", db.repository))?;
    let sha256 = asset["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or_else(|| format!("release {tag} lists no SHA-256 for its manifest"))?
        .to_ascii_lowercase();
    let at = asset["browser_download_url"]
        .as_str()
        .ok_or_else(|| format!("release {tag}'s manifest has no address"))?;
    let bytes = fetch.bytes(at, MANIFEST_LIMIT)?;
    if hex(&Sha256::digest(&bytes)) != sha256 {
        return Err(format!(
            "release {tag}'s manifest isn't the one its release lists"
        ));
    }
    let text =
        String::from_utf8(bytes).map_err(|_| format!("release {tag}'s manifest isn't text"))?;
    let m = dereth_world_release::Manifest::parse(&text)
        .map_err(|e| format!("release {tag}'s manifest: {e}"))?;
    if m.world != db.world() || m.release != tag {
        return Err(format!(
            "release {tag} of {}'s manifest is of {} {}",
            db.repository, m.world, m.release
        ));
    }
    Ok(m.layers
        .iter()
        .find(|l| l.id == db.layer)
        .and_then(|l| l.pack.as_ref())
        .and_then(|p| p.world_sql.as_deref().cloned()))
}

/// The layer's zip `zip`, kept in `dir` under its cache name once the world SQL it holds is the SQL
/// `z` names: its size and SHA-256.
fn keep_layer(
    db: &EraDatabase,
    z: &dereth_world_release::WorldSql,
    zip: &[u8],
    dir: &Path,
) -> Result<PathBuf, String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip))
        .map_err(|e| format!("{}: not a zip: {e}", z.asset))?;
    let want = format!("{}.world.sql", db.layer);
    let index = (0..archive.len())
        .find(|&i| {
            archive
                .by_index(i)
                .is_ok_and(|e| e.is_file() && e.name().rsplit('/').next() == Some(want.as_str()))
        })
        .ok_or_else(|| format!("{} holds no {want}", z.asset))?;
    let entry = archive
        .by_index(index)
        .map_err(|e| format!("{}: {e}", z.asset))?;
    // Never more than the SQL the manifest names, and one byte to tell a longer one.
    let mut entry = entry.take(z.size.saturating_add(1));
    let mut h = Sha256::new();
    let mut read = 0u64;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = entry
            .read(&mut buf)
            .map_err(|e| format!("{}: {e}", z.asset))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        read += n as u64;
    }
    if read != z.size || hex(&h.finalize()) != z.sha256 {
        return Err(format!(
            "{}'s {want} isn't the SQL its manifest names: nothing is kept",
            z.asset
        ));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let name = db.kept_file(&z.release);
    let dest = dir.join(&name);
    let partial = dir.join(format!("{name}.partial"));
    std::fs::write(&partial, zip).map_err(|e| format!("{}: {e}", partial.display()))?;
    std::fs::rename(&partial, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(dest)
}

/// Lowercase hex.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The SQL `sql`, a release's asset, written into `dir` under its cache name.
///
/// # Errors
/// The cache could not be written.
fn keep(db: &EraDatabase, tag: &str, sql: &[u8], dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let name = db.sql_name(tag);
    let dest = dir.join(&name);
    let partial = dir.join(format!("{name}.partial"));
    std::fs::write(&partial, sql).map_err(|e| format!("{}: {e}", partial.display()))?;
    std::fs::rename(&partial, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(dest)
}

/// The SQL member of the release zip `zip`, written into `dir` under its cache name.
///
/// # Errors
/// The bytes are not a zip holding a world database, or the cache could not be written.
pub fn unzip(db: &EraDatabase, tag: &str, zip: &[u8], dir: &Path) -> Result<PathBuf, String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip))
        .map_err(|e| format!("the download is not a zip: {e}"))?;
    let index = (0..archive.len())
        .find(|&i| {
            archive
                .by_index(i)
                .is_ok_and(|e| e.is_file() && db.is_sql_member(e.name(), tag))
        })
        .or_else(|| {
            // A dump zip holding one SQL file under another name is that dump.
            let sql: Vec<usize> = (0..archive.len())
                .filter(|&i| {
                    archive
                        .by_index(i)
                        .is_ok_and(|e| e.is_file() && e.name().ends_with(".sql"))
                })
                .collect();
            (db.form == Form::SqlZip && sql.len() == 1).then(|| sql[0])
        })
        .ok_or_else(|| "the zip holds no world database".to_owned())?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let name = db.sql_name(tag);
    let dest = dir.join(&name);
    let partial = dir.join(format!("{name}.partial"));
    let mut entry = archive
        .by_index(index)
        .map_err(|e| format!("the zip: {e}"))?;
    // The file is closed at the end of this block, before it's renamed.
    {
        let mut out =
            std::fs::File::create(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| format!("{}: {e}", partial.display()))?;
        out.flush()
            .map_err(|e| format!("{}: {e}", partial.display()))?;
    }
    std::fs::rename(&partial, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(dest)
}

/// Reads the world database at `path`: a dump, or a zip holding one (a release's, or a layer's
/// world SQL zipped), its SQL read as it is unzipped.
///
/// # Errors
/// The file could not be read, or holds no world database.
pub fn read_database(
    db: &EraDatabase,
    path: &Path,
) -> Result<dereth_world_places::WorldContent, String> {
    let is_zip = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let at = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    if is_zip {
        let file = std::fs::File::open(path).map_err(|e| at(&e))?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| at(&e))?;
        let index = (0..archive.len())
            .find(|&i| {
                archive.by_index(i).is_ok_and(|e| {
                    e.is_file()
                        && (e.name().ends_with("/world.sql")
                            || e.name() == "world.sql"
                            || e.name().ends_with(".world.sql")
                            || (db.form == Form::SqlZip && e.name().ends_with(".sql")))
                })
            })
            .ok_or_else(|| at(&"the zip holds no world database"))?;
        let entry = archive.by_index(index).map_err(|e| at(&e))?;
        return sql::read(std::io::BufReader::with_capacity(1 << 20, entry)).map_err(|e| at(&e));
    }
    let file = std::fs::File::open(path).map_err(|e| at(&e))?;
    sql::read(std::io::BufReader::with_capacity(1 << 20, file)).map_err(|e| at(&e))
}

/// The names of a place package's two documents in its folder.
pub const PORTALS_FILE: &str = "portals.tsv";
pub const PLACES_FILE: &str = "places.tsv";

/// What [`build`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    pub portals: usize,
    /// Of them, the portals spawned rather than placed.
    pub spawned: usize,
    pub places: usize,
    pub towns: usize,
    pub landmarks: usize,
}

/// Builds the portal table and places of the world database `content` for the world `world`,
/// their knowledge from `source`, into the folder `out` ([`PORTALS_FILE`], [`PLACES_FILE`]). Each
/// document is written beside its name and then put in place.
///
/// # Errors
/// The folder or a document could not be written.
pub fn build(
    content: &dereth_world_places::WorldContent,
    world: &str,
    source: Source,
    out: &Path,
) -> Result<Built, String> {
    let places = WorldPlaces::of(content);
    let docs = places.documents(world, source);
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    for (name, text) in [(PORTALS_FILE, &docs.portals), (PLACES_FILE, &docs.places)] {
        let p = out.join(name);
        let part = out.join(format!("{name}.partial"));
        std::fs::write(&part, text).map_err(|e| format!("{}: {e}", part.display()))?;
        std::fs::rename(&part, &p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    let spawned = places
        .portals
        .iter()
        .filter(|p| {
            matches!(
                p.standing,
                dereth_world_places::documents::Standing::Spawned(_)
            )
        })
        .count();
    let towns = places
        .towns
        .iter()
        .filter(|t| t.kind == dereth_world_places::towns::TownKind::Town)
        .count();
    Ok(Built {
        portals: places.portals.len(),
        spawned,
        places: places.places.len(),
        towns,
        landmarks: places.towns.len() - towns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A release list naming one built world's zip, and the asset fetched; the downloads counted.
    struct Fake {
        list: String,
        zip: Vec<u8>,
        downloads: Cell<usize>,
    }

    impl Fetch for Fake {
        fn text(&self, _url: &str, _accept: &str) -> Result<String, String> {
            Ok(self.list.clone())
        }
        fn bytes(&self, _url: &str, _limit: u64) -> Result<Vec<u8>, String> {
            self.downloads.set(self.downloads.get() + 1);
            Ok(self.zip.clone())
        }
    }

    fn world_zip(sql: &str) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        let mut w = zip::ZipWriter::new(&mut out);
        w.start_file("world/world.sql", zip::write::SimpleFileOptions::default())
            .expect("a member");
        w.write_all(sql.as_bytes()).expect("written");
        w.finish().expect("finished");
        out.into_inner()
    }

    fn sha256(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn fake(zip: Vec<u8>, digest: &str) -> Fake {
        let list = serde_json::json!({
            "tag_name": "v9.9.9",
            "assets": [
                { "name": "a-world-v9.9.9-source.zip", "digest": "sha256:00",
                  "browser_download_url": "https://example.invalid/source.zip" },
                { "name": "a-world-v9.9.9.zip", "digest": format!("sha256:{digest}"),
                  "browser_download_url": "https://example.invalid/world.zip" },
            ],
        });
        Fake {
            list: list.to_string(),
            zip,
            downloads: Cell::new(0),
        }
    }

    /// A database published as its SQL, pinned to the SHA-256 `sha256`, as the Launch world is.
    fn pinned_sql(sha256: String) -> EraDatabase {
        EraDatabase {
            repository: "an-owner/a-world",
            asset_prefix: "a-world-base-",
            tag: "v9.9.9",
            sha256: Box::leak(sha256.into_boxed_str()),
            ..dereth_world_places::eras::LAUNCH_SQL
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

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dereth-places-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Behaviour: none (tooling: a pinned release's SQL is downloaded once, checked against the
    /// pinned SHA-256, and kept in the cache as it came)
    #[test]
    fn a_pinned_releases_sql_is_checked_kept_and_not_fetched_again() {
        let dir = scratch("sql");
        let sql = b"-- the world\n".to_vec();
        let db = pinned_sql(sha256(&sql));
        let net = fake(sql, "");
        let (path, tag) = fetch_database_of(&db, &dir, &net, &mut |_| {}).expect("fetched");
        assert_eq!(tag, "v9.9.9");
        assert_eq!(path, dir.join("a-world-base-v9.9.9.sql"));
        assert_eq!(
            std::fs::read_to_string(&path).expect("kept"),
            "-- the world\n"
        );
        let again = fetch_database_of(&db, &dir, &net, &mut |_| {}).expect("cached");
        assert_eq!(again.0, path);
        assert_eq!(net.downloads.get(), 1, "the kept copy is used");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Behaviour: none (tooling: the newest release of a built world is downloaded once, checked
    /// against the SHA-256 its release lists, and its world database kept in the cache)
    #[test]
    fn the_newest_built_world_release_is_checked_kept_and_not_fetched_again() {
        let dir = scratch("kept");
        let zip = world_zip("-- the world\n");
        let digest = sha256(&zip);
        let net = fake(zip, &digest);
        let db = newest_built();
        let (path, tag) = fetch_database_of(&db, &dir, &net, &mut |_| {}).expect("fetched");
        assert_eq!(tag, "v9.9.9");
        assert_eq!(path, dir.join("a-world-v9.9.9.sql"));
        assert_eq!(
            std::fs::read_to_string(&path).expect("kept"),
            "-- the world\n"
        );
        let again = fetch_database_of(&db, &dir, &net, &mut |_| {}).expect("cached");
        assert_eq!(again.0, path);
        assert_eq!(net.downloads.get(), 1, "the kept copy is used");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Behaviour: none (tooling: a download whose SHA-256 is not the release's is not kept)
    #[test]
    fn a_download_that_is_not_the_release_it_says_keeps_nothing() {
        let dir = scratch("refused");
        let net = fake(world_zip("-- the world\n"), &"0".repeat(64));
        let e = fetch_database_of(&newest_built(), &dir, &net, &mut |_| {}).expect_err("refused");
        assert!(e.contains("nothing is kept"), "{e}");
        assert!(!dir.join("a-world-v9.9.9.sql").exists());
        let db = pinned_sql("0".repeat(64));
        let e = fetch_database_of(&db, &dir, &net, &mut |_| {}).expect_err("refused");
        assert!(e.contains("nothing is kept"), "{e}");
        assert!(!dir.join("a-world-base-v9.9.9.sql").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A world released in layers, `an-owner/a-world`, as GitHub serves it: the newest release
    /// `v9.9.9` with its manifest, the zip and the SQL of its releases; the downloads counted by
    /// file, and nothing answered once `down`.
    struct World {
        manifest: String,
        zip: Vec<u8>,
        sql: Vec<u8>,
        downloads: std::cell::RefCell<Vec<String>>,
        down: Cell<bool>,
    }

    impl World {
        /// The world, its base's world SQL `sql` zipped in release `zipped_in` when that is given.
        fn new(sql: &str, zipped_in: Option<&str>, sql_sha256: &str) -> Self {
            let mut out = std::io::Cursor::new(Vec::new());
            let mut w = zip::ZipWriter::new(&mut out);
            w.start_file("base.world.sql", zip::write::SimpleFileOptions::default())
                .expect("a member");
            w.write_all(sql.as_bytes()).expect("written");
            w.finish().expect("finished");
            let world_sql = zipped_in.map_or(serde_json::Value::Null, |r| {
                serde_json::json!({ "release": r, "asset": "base.world.sql.zip",
                                    "sha256": sql_sha256, "size": sql.len() })
            });
            let manifest = serde_json::json!({
                "format": 2, "world": "a-world", "release": "v9.9.9",
                "layers": [{ "id": "base", "dataset_id": "00", "era": "launch", "written": true,
                             "pack": { "release": "v9.9.8", "asset": "base.pack", "sha256": "00",
                                       "size": 1, "sql": [], "world_sql": world_sql } }],
            });
            Self {
                manifest: manifest.to_string(),
                zip: out.into_inner(),
                sql: sql.as_bytes().to_vec(),
                downloads: std::cell::RefCell::new(Vec::new()),
                down: Cell::new(false),
            }
        }

        fn fetched(&self, end: &str) -> usize {
            self.downloads
                .borrow()
                .iter()
                .filter(|u| u.ends_with(end))
                .count()
        }
    }

    impl Fetch for World {
        fn text(&self, _url: &str, _accept: &str) -> Result<String, String> {
            if self.down.get() {
                return Err("no network".into());
            }
            Ok(serde_json::json!({
                "tag_name": "v9.9.9",
                "assets": [{ "name": "manifest.json",
                             "digest": format!("sha256:{}", sha256(self.manifest.as_bytes())),
                             "browser_download_url": "https://example.invalid/v9.9.9/manifest.json" }],
            })
            .to_string())
        }
        fn bytes(&self, url: &str, _limit: u64) -> Result<Vec<u8>, String> {
            if self.down.get() {
                return Err("no network".into());
            }
            self.downloads.borrow_mut().push(url.to_owned());
            Ok(if url.ends_with("manifest.json") {
                self.manifest.as_bytes().to_vec()
            } else if url.ends_with(".zip") {
                self.zip.clone()
            } else {
                self.sql.clone()
            })
        }
    }

    /// The base of `an-owner/a-world`, read through its manifest, falling back to its SQL pinned
    /// to `sql`'s SHA-256 in a release of its own.
    fn layer(sql: &str) -> EraDatabase {
        let fallback = EraDatabase {
            asset_prefix: "a-world-sql-",
            ..pinned_sql(sha256(sql.as_bytes()))
        };
        EraDatabase {
            repository: "an-owner/a-world",
            asset_prefix: "a-world-base-",
            fallback: Some(Box::leak(Box::new(fallback))),
            ..dereth_world_places::eras::LAUNCH
        }
    }

    const SQL: &str = "-- the world\n";

    /// Behaviour: none (tooling: a layer's world SQL is the zip its world's newest manifest names,
    /// in whichever release holds it, checked against the SQL the manifest names and kept; the
    /// manifest is asked again, the zip never downloaded again)
    #[test]
    fn a_layers_world_sql_is_the_zip_its_newest_manifest_names_checked_and_kept() {
        let dir = scratch("layer");
        let net = World::new(SQL, Some("v9.9.8"), &sha256(SQL.as_bytes()));
        let db = layer(SQL);
        let (path, tag) = fetch_database_of(&db, &dir, &net, &mut |_| {}).expect("fetched");
        assert_eq!(
            (path.clone(), tag.as_str()),
            (dir.join("a-world-base-v9.9.8.sql.zip"), "v9.9.8")
        );
        assert_eq!(
            std::fs::read(&path).expect("kept"),
            net.zip,
            "kept as it came"
        );
        assert_eq!(net.fetched("v9.9.8/base.world.sql.zip"), 1);
        let again = fetch_database_of(&db, &dir, &net, &mut |_| {}).expect("kept");
        assert_eq!(again.0, path);
        assert_eq!((net.fetched("manifest.json"), net.fetched(".zip")), (2, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Behaviour: none (tooling: until a release zips a layer's world SQL, its fallback's database
    /// is read; with the network down, a copy of the fallback kept already serves, and with none
    /// kept nothing does)
    #[test]
    fn until_a_release_zips_a_layer_its_fallback_is_read() {
        let dir = scratch("fallback");
        let net = World::new(SQL, None, "");
        let db = layer(SQL);
        let (path, tag) = fetch_database_of(&db, &dir, &net, &mut |_| {}).expect("fetched");
        assert_eq!(
            (path.clone(), tag.as_str()),
            (dir.join("a-world-sql-v9.9.9.sql"), "v9.9.9")
        );
        assert_eq!(std::fs::read_to_string(&path).expect("kept"), SQL);
        net.down.set(true);
        let kept = fetch_database_of(&db, &dir, &net, &mut |_| {}).expect("kept");
        assert_eq!(kept.0, path);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(fetch_database_of(&db, &dir, &net, &mut |_| {}).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Behaviour: none (tooling: a zip whose SQL isn't the one the manifest names, and a manifest
    /// that isn't the one its release lists, keep nothing)
    #[test]
    fn a_zip_or_a_manifest_that_isnt_the_one_named_keeps_nothing() {
        let dir = scratch("layer-refused");
        let net = World::new(SQL, Some("v9.9.9"), &"0".repeat(64));
        let e = fetch_database_of(&layer(SQL), &dir, &net, &mut |_| {}).expect_err("refused");
        assert!(e.contains("nothing is kept"), "{e}");
        assert!(!dir.join("a-world-base-v9.9.9.sql.zip").exists());
        let mut other = World::new(SQL, Some("v9.9.9"), &sha256(SQL.as_bytes()));
        let listed = other.text("", "").expect("answers");
        other.manifest = other.manifest.replace("\"00\"", "\"01\"");
        struct Stale<'a>(&'a World, String);
        impl Fetch for Stale<'_> {
            fn text(&self, _url: &str, _accept: &str) -> Result<String, String> {
                Ok(self.1.clone())
            }
            fn bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
                self.0.bytes(url, limit)
            }
        }
        let e = fetch_database_of(&layer(SQL), &dir, &Stale(&other, listed), &mut |_| {})
            .expect_err("refused");
        assert!(e.contains("isn't the one its release lists"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
