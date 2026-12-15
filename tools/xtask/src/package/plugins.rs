//! Dereth's own plugin source: the sample plugins of `dereth/plugins/`, each packed into a zip and
//! listed in a `plugins.json`, published on a host of their own ([`URL`]), from which the launcher
//! and the web client both read it.
//!
//! ```text
//! cargo xtask package plugins [--out <dir>] [--include <url>]...
//! ```
//!
//! writes the source into `<target dir>/package/plugins/` (or `--out`): `plugins.json`, and each
//! plugin's zip at `<id>/<id>-<version>-<hash>.zip`, which the list names relative to itself. Each
//! `--include` names another list, by its `https://` address, that the list includes: launchers
//! offer its plugins as this source's own. The addresses are given when the source is made, so the
//! tree names none. The
//! hash is the start of the zip's SHA-256, so a zip whose bytes change under the same version (a
//! deploy from a branch, a change that kept its version) has a name of its own: its host keeps
//! each zip a year as immutable, and a browser keeps what it fetched under the old name. Every folder
//! of [`TREE`] holding a `plugin.toml` that [`PUBLISHED`] names is listed, the others held back,
//! each with the files git tracks in it (a file left
//! in a sample's folder that git does not track, a route made for a test, say, is never packed),
//! packed as the author's tool packs, so the same tree gives the same bytes. Each entry is dated by
//! the last commit that changed its folder, and carries its version's section of the folder's
//! `CHANGES.md` when it has one.
//!
//! `cargo xtask deploy plugins` puts it on its Cloudflare Pages project (`crate::deploy::plugins`);
//! the owner runs that when plugins are ready. No release carries plugins of its own: a player
//! installs Dereth's plugins from its source, as anyone's.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_plugin_package::catalog::{Catalog, Entry};
use dereth_plugin_package::Package;

use super::guard;

/// Where the sample plugins are in the tree.
pub const TREE: &str = "dereth/plugins";

/// The source's list's address, the zips beside it. The launcher starts with this source.
pub const URL: &str = dereth_plugin_package::catalog::DERETH_SOURCE;

/// The source's name, as launchers show it.
pub const NAME: &str = "Dereth";

/// The list's file name.
pub const LIST: &str = dereth_plugin_package::catalog::FILE_NAME;

/// How many hexadecimal digits of the zip's SHA-256 its name carries.
const HASH_LEN: usize = 12;

/// The file in [`TREE`] naming the sample folders the source publishes, `publish = ["xp-meter"]`.
/// A sample it does not name is held back, so a new one never ships until it is named here.
pub const PUBLISHED: &str = "published.toml";

/// The folders a [`PUBLISHED`] file names.
fn publish_list(text: &str) -> Result<Vec<String>, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct File {
        publish: Vec<String>,
    }
    toml::from_str::<File>(text)
        .map(|f| f.publish)
        .map_err(|e| format!("{TREE}/{PUBLISHED}: {e}"))
}

/// The tracked files of each folder of [`TREE`], by folder, each below its folder.
fn folders(tracked: &[String]) -> BTreeMap<&str, Vec<&str>> {
    let mut folders: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in tracked {
        if let Some((folder, rest)) = path
            .strip_prefix(TREE)
            .and_then(|p| p.strip_prefix('/'))
            .and_then(|p| p.split_once('/'))
        {
            folders.entry(folder).or_default().push(rest);
        }
    }
    folders
}

/// The sample folders (each holding a `plugin.toml`) that `publish` does not name.
#[must_use]
pub fn held_back(tracked: &[String], publish: &[String]) -> Vec<String> {
    folders(tracked)
        .into_iter()
        .filter(|(folder, files)| {
            files.contains(&dereth_plugin_package::MANIFEST_FILE)
                && !publish.iter().any(|p| p == folder)
        })
        .map(|(folder, _)| folder.to_owned())
        .collect()
}

/// The source's files, each at its path on the source's host (`plugins.json`, and
/// `<id>/<id>-<version>-<hash>.zip` for each plugin), from a listing of tracked files (`/`-separated,
/// below the workspace) and `read`, which gives a tracked file's bytes, the sample folders `publish`
/// names and no others. `dated` gives the day each plugin folder last changed, `YYYY-MM-DD`.
///
/// # Errors
/// A folder whose files do not make a package, or that holds a file no release may carry (a game
/// data file, or one named like it), or a name in `publish` that is no sample's folder.
pub fn from_listing(
    tracked: &[String],
    publish: &[String],
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    dated: &dyn Fn(&str) -> Result<String, String>,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let folders = folders(tracked);
    let mut problems = Vec::new();
    for name in publish {
        if !folders
            .get(name.as_str())
            .is_some_and(|f| f.contains(&dereth_plugin_package::MANIFEST_FILE))
        {
            problems.push(format!(
                "{TREE}/{PUBLISHED}: `{name}` is not a plugin folder of {TREE}"
            ));
        }
    }
    let mut list = Catalog {
        name: NAME.to_owned(),
        plugins: Vec::new(),
        include: Vec::new(),
    };
    let mut out = Vec::new();
    for (folder, files) in folders {
        if !files.contains(&dereth_plugin_package::MANIFEST_FILE)
            || !publish.iter().any(|p| p == folder)
        {
            continue;
        }
        let mut package = Package {
            origin: folder.to_owned(),
            ..Package::default()
        };
        for rel in files {
            let path = format!("{TREE}/{folder}/{rel}");
            let bytes = read(&path)?;
            if let Some(why) = guard::name_finding(&path) {
                problems.push(format!("{path}: {why}"));
            }
            if guard::has_dat_magic(&bytes[..bytes.len().min(guard::HEAD_LEN)]) {
                problems.push(format!("{path}: carries the game's data-file header"));
            }
            package.files.insert(rel.to_owned(), bytes);
        }
        let manifest = match package.manifest() {
            Ok(m) => m,
            Err(e) => {
                problems.push(format!("{TREE}/{folder}: {e}"));
                continue;
            }
        };
        let zip = package.to_zip();
        let hash = dereth_plugin_package::catalog::sha256_hex(&zip);
        let at = format!(
            "{0}/{0}-{1}-{2}.zip",
            manifest.id,
            manifest.version,
            &hash[..HASH_LEN]
        );
        let notes = package
            .text("CHANGES.md")
            .and_then(|t| section(&t, &manifest.version.to_string()))
            .unwrap_or_default();
        let released = dated(&format!("{TREE}/{folder}"))?;
        let entry = Entry::for_zip(&zip, &at, &notes, &released)
            .map_err(|e| format!("{TREE}/{folder}: {e}"))?;
        if list.put(entry).is_some() {
            problems.push(format!(
                "{TREE}/{folder}: another sample has the id {}",
                manifest.id
            ));
        }
        out.push((at, zip));
    }
    if !problems.is_empty() {
        return Err(format!(
            "Dereth's plugin source:\n  {}",
            problems.join("\n  ")
        ));
    }
    out.push((LIST.to_owned(), list.to_json().into_bytes()));
    out.sort();
    Ok(out)
}

/// The lines under a change log's `## <version>` heading, trimmed.
fn section(text: &str, version: &str) -> Option<String> {
    let mut lines = text.lines().skip_while(|l| {
        !l.strip_prefix("## ")
            .and_then(|h| h.strip_prefix(version))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '(']))
    });
    lines.next()?;
    let body: Vec<&str> = lines.take_while(|l| !l.starts_with("## ")).collect();
    Some(body.join("\n").trim().to_owned())
}

/// A source's files: each one's path on the source's host, and its bytes.
pub type Files = Vec<(String, Vec<u8>)>;

/// The files git tracks in [`TREE`], `/`-separated, below the workspace.
fn tracked(ws: &Path) -> Result<Vec<String>, String> {
    let listing = super::git(ws, &["ls-files", "--", TREE])?;
    Ok(listing
        .lines()
        .map(|l| l.trim().replace('\\', "/"))
        .filter(|l| !l.is_empty())
        .collect())
}

/// The source, from the tree as git tracks it: each file's path on the source's host and its
/// bytes, with the sample folders [`PUBLISHED`] holds back. Its list includes the lists at
/// `include` ([`include_lists`]).
///
/// # Errors
/// As [`from_listing`], or git could not list the files, or the [`PUBLISHED`] file does not read.
pub fn source(ws: &Path, include: &[String]) -> Result<(Files, Vec<String>), String> {
    let tracked = tracked(ws)?;
    let text = super::read(&ws.join(TREE).join(PUBLISHED))?;
    let publish = publish_list(&String::from_utf8_lossy(&text))?;
    let mut files = from_listing(
        &tracked,
        &publish,
        &|p| super::read(&ws.join(p)),
        &|folder| super::git(ws, &["log", "-1", "--format=%cs", "--", folder]),
    )?;
    include_lists(&mut files, include)?;
    Ok((files, held_back(&tracked, &publish)))
}

/// An address the source's list may include: `https://`, and no more than the list holds.
///
/// # Errors
/// Not an `https://` address.
pub fn include_address(url: &str) -> Result<String, String> {
    let url = url.trim();
    if url.len() > 8
        && url[..8].eq_ignore_ascii_case("https://")
        && !url.chars().any(char::is_whitespace)
        && dereth_plugin_package::catalog::is_source_address(url)
    {
        Ok(url.to_owned())
    } else {
        Err(format!("--include {url:?}: not an https:// address"))
    }
}

/// Have the source's list (`files`' [`LIST`]) include the lists at `include`, in that order.
///
/// # Errors
/// No list among `files`, more than the list may include, or an address that is not `https://`.
pub fn include_lists(files: &mut Files, include: &[String]) -> Result<(), String> {
    if include.is_empty() {
        return Ok(());
    }
    let max = dereth_plugin_package::catalog::MAX_INCLUDES;
    if include.len() > max {
        return Err(format!("a list includes at most {max} lists"));
    }
    let (_, bytes) = files
        .iter_mut()
        .find(|(path, _)| path == LIST)
        .ok_or("the source has no list")?;
    let mut list = Catalog::parse(bytes).map_err(|e| e.to_string())?.catalog;
    for url in include {
        let url = include_address(url)?;
        if !list.include.contains(&url) {
            list.include.push(url);
        }
    }
    *bytes = list.to_json().into_bytes();
    Ok(())
}

pub const USAGE: &str =
    "usage: cargo xtask package plugins [--out <dir>] [--include <https://...plugins.json>]...";

/// `cargo xtask package plugins ...`.
pub fn package(args: &[String]) -> i32 {
    let mut out = crate::util::target_dir().join("package").join("plugins");
    let mut include = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match (a.as_str(), it.next()) {
            ("--out", Some(dir)) => out = PathBuf::from(dir),
            ("--include", Some(url)) => include.push(url.clone()),
            _ => {
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    match write_source(&crate::util::workspace_root(), &out, &include) {
        Ok(said) => {
            println!("{said}");
            0
        }
        Err(e) => {
            eprintln!("package: FAILED\n{e}");
            1
        }
    }
}

/// Write the source into `out`, replacing what a run before left there.
fn write_source(ws: &Path, out: &Path, include: &[String]) -> Result<String, String> {
    let (files, held) = source(ws, include)?;
    if out.exists() {
        std::fs::remove_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    for (path, bytes) in &files {
        let to = out.join(path);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        super::write(&to, bytes)?;
    }
    Ok(format!(
        "Dereth's plugin source: {} plugins in {}; `cargo xtask deploy plugins` publishes it at {URL}.{}",
        files.len() - 1,
        out.display(),
        said_held_back(&held)
    ))
}

/// A line naming the samples held back, or nothing when none is.
#[must_use]
pub fn said_held_back(held: &[String]) -> String {
    if held.is_empty() {
        String::new()
    } else {
        format!(
            "\nHeld back (not in {TREE}/{PUBLISHED}): {}",
            held.join(", ")
        )
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: Dereth's plugin source, packed and listed from the tree).
    use super::*;
    use crate::util::workspace_root;
    use dereth_plugin_package::catalog;

    /// The source from the tree, every sample published: each listed once, each zip the release
    /// its entry lists, named relative to the list, at the address the launcher starts with.
    #[test]
    fn dereths_source_lists_every_sample_with_its_zip_beside_the_list() {
        let ws = workspace_root();
        let tracked = tracked(&ws).expect("the listing");
        let every = held_back(&tracked, &[]);
        let files = from_listing(
            &tracked,
            &every,
            &|p| crate::package::read(&ws.join(p)),
            &|_| Ok("2026-10-27".to_owned()),
        )
        .expect("the source");
        let (_, list) = files.iter().find(|(p, _)| p == LIST).expect("plugins.json");
        let read = Catalog::parse(list).expect("reads");
        assert!(read.skipped.is_empty(), "{:?}", read.skipped);
        assert_eq!(read.catalog.name, NAME);
        let samples = std::fs::read_dir(ws.join(TREE))
            .expect("the samples")
            .filter_map(Result::ok)
            .filter(|e| e.path().join("plugin.toml").is_file())
            .count();
        assert_eq!(read.catalog.plugins.len(), samples);
        assert_eq!(files.len(), samples + 1, "the list and one zip each");
        for e in &read.catalog.plugins {
            assert_eq!(
                e.zip,
                format!(
                    "{0}/{0}-{1}-{2}.zip",
                    e.id,
                    e.version,
                    &e.sha256[..HASH_LEN]
                )
            );
            let (_, zip) = files.iter().find(|(p, _)| *p == e.zip).expect("its zip");
            e.check(zip).unwrap_or_else(|m| panic!("{}: {m}", e.id));
            assert!(e.id.as_str().starts_with("network.dereth."), "{}", e.id);
            assert_eq!(e.released.len(), 10, "{}: dated", e.id);
            assert_eq!(
                catalog::resolve(URL, &e.zip),
                Some(format!("https://plugins.dereth.network/{}", e.zip))
            );
        }
        let tank = read.catalog.get("network.dereth.tank").expect("the Tank");
        let (_, zip) = files.iter().find(|(p, _)| *p == tank.zip).expect("its zip");
        let package = Package::from_zip("tank", zip).expect("a package");
        assert!(
            package.files.contains_key("THIRD-PARTY.md"),
            "its licenses travel with it"
        );
    }

    /// The tree's own list of what is published reads, names only samples, and every sample it
    /// leaves out is said to be held back.
    #[test]
    fn the_trees_published_list_names_samples_and_holds_back_the_rest() {
        let ws = workspace_root();
        let (files, held) = source(&ws, &[]).expect("the source");
        let list = Catalog::parse(&files.iter().find(|(p, _)| p == LIST).expect("the list").1)
            .expect("reads")
            .catalog;
        let samples = held_back(&tracked(&ws).expect("the listing"), &[]);
        assert_eq!(list.plugins.len() + held.len(), samples.len());
        assert_eq!(files.len(), list.plugins.len() + 1);
    }

    /// Only the folders the published list names are packed; one it names that is no sample
    /// refuses the source; an empty list publishes a list of no plugins; a list file with a
    /// misspelt key does not read.
    #[test]
    fn only_the_samples_the_published_list_names_are_packed() {
        let (tracked, bytes) = files(&[
            (
                "dereth/plugins/a/plugin.toml",
                &manifest("network.dereth.a", "1.0.0"),
            ),
            ("dereth/plugins/a/main.lua", "print(1)"),
            (
                "dereth/plugins/b/plugin.toml",
                &manifest("network.dereth.b", "1.0.0"),
            ),
            ("dereth/plugins/b/main.lua", "print(1)"),
        ]);
        let read = |p: &str| bytes.get(p).cloned().ok_or_else(|| p.to_owned());
        let dated = |_: &str| Ok("2026-10-27".to_owned());
        let names = |publish: &[&str]| -> Vec<String> {
            let publish: Vec<String> = publish.iter().map(|s| (*s).to_owned()).collect();
            from_listing(&tracked, &publish, &read, &dated)
                .expect("the source")
                .into_iter()
                .map(|(p, _)| p)
                .collect()
        };
        let only_b = names(&["b"]);
        assert_eq!(only_b.len(), 2);
        assert!(only_b[0].starts_with("network.dereth.b/"), "{only_b:?}");
        assert_eq!(names(&[]), ["plugins.json"]);
        assert_eq!(held_back(&tracked, &["b".to_owned()]), ["a"]);
        let missing = from_listing(&tracked, &["c".to_owned()], &read, &dated);
        assert!(missing.is_err_and(|e| e.contains("`c`")));
        assert_eq!(publish_list("publish = []\n"), Ok(vec![]));
        assert_eq!(
            publish_list("publish = [\"a\", \"b\"]\n"),
            Ok(vec!["a".to_owned(), "b".to_owned()])
        );
        assert!(publish_list("published = [\"a\"]\n").is_err());
    }

    /// The list names the lists it includes, after its name, and reads back with them; nothing
    /// else in the source changes.
    #[test]
    fn the_list_includes_the_lists_named_when_the_source_is_made() {
        let (tracked, bytes) = files(&[
            (
                "dereth/plugins/a/plugin.toml",
                &manifest("network.dereth.a", "1.0.0"),
            ),
            ("dereth/plugins/a/main.lua", "print(1)"),
        ]);
        let read = |p: &str| bytes.get(p).cloned().ok_or_else(|| format!("{p}: missing"));
        let dated = |_: &str| Ok("2026-12-14".to_owned());
        let plain = from_listing(&tracked, &every(&tracked), &read, &dated).expect("the source");
        let mut files = plain.clone();
        let a = "https://example.org/a/releases/latest/download/plugins.json".to_owned();
        include_lists(&mut files, &[a.clone(), a.clone()]).expect("included");
        let (_, text) = files.iter().find(|(p, _)| p == LIST).expect("the list");
        let read = catalog::Catalog::parse(text).expect("a list");
        assert_eq!(read.catalog.include, std::slice::from_ref(&a));
        assert!(read.skipped.is_empty(), "{:?}", read.skipped);
        assert_eq!(read.catalog.plugins.len(), 1);
        assert!(String::from_utf8_lossy(text).contains(&format!("\"include\": [\"{a}\"]")));
        let zips = |f: &Files| {
            f.iter()
                .filter(|(p, _)| p != LIST)
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(zips(&files), zips(&plain));
        // None named: the list is as it was.
        let mut same = plain.clone();
        include_lists(&mut same, &[]).expect("nothing to include");
        assert_eq!(same, plain);
        assert!(include_lists(&mut same, &["http://example.org/plugins.json".to_owned()]).is_err());
        let many: Vec<String> = (0..=catalog::MAX_INCLUDES)
            .map(|i| format!("https://example.org/{i}.json"))
            .collect();
        assert!(include_lists(&mut same, &many).is_err());
    }

    #[test]
    fn the_sources_address_is_its_list_on_its_own_host() {
        assert_eq!(URL, dereth_launch::plugins::FIRST_PARTY);
        assert_eq!(URL, format!("https://plugins.dereth.network/{LIST}"));
    }

    fn files(list: &[(&str, &str)]) -> (Vec<String>, BTreeMap<String, Vec<u8>>) {
        let tracked = list.iter().map(|(p, _)| (*p).to_owned()).collect();
        let bytes = list
            .iter()
            .map(|(p, b)| ((*p).to_owned(), b.as_bytes().to_vec()))
            .collect();
        (tracked, bytes)
    }

    /// Every sample folder of a listing, as a published list naming them all.
    fn every(tracked: &[String]) -> Vec<String> {
        held_back(tracked, &[])
    }

    fn manifest(id: &str, version: &str) -> String {
        format!("id = \"{id}\"\nname = \"N\"\nversion = \"{version}\"\napi = \"0.7\"\n")
    }

    /// The same tree gives the same bytes; a folder with no manifest is not a plugin; a release's
    /// notes come from the folder's change log; a game data file, a folder that is not a package
    /// or two samples of one id refuse the source.
    #[test]
    fn the_source_is_the_same_bytes_from_the_same_tree_and_refuses_what_is_no_plugin() {
        let a = manifest("network.dereth.a", "1.2.0");
        let changes = "# Changes\n\n## 1.2.0 (2026-10-26)\n\n- Faster.\n\n## 1.1.0\n\n- Older.\n";
        let (tracked, bytes) = files(&[
            ("dereth/plugins/a/plugin.toml", &a),
            ("dereth/plugins/a/main.lua", "print(1)"),
            ("dereth/plugins/a/CHANGES.md", changes),
            ("dereth/plugins/notes/README.md", "not a plugin"),
        ]);
        let read = |p: &str| bytes.get(p).cloned().ok_or_else(|| p.to_owned());
        let dated = |_: &str| Ok("2026-10-26".to_owned());
        let once = from_listing(&tracked, &every(&tracked), &read, &dated).expect("the source");
        assert_eq!(
            once,
            from_listing(&tracked, &every(&tracked), &read, &dated).expect("again")
        );
        let names: Vec<&str> = once.iter().map(|(p, _)| p.as_str()).collect();
        let hash = &catalog::sha256_hex(&once[0].1)[..HASH_LEN];
        assert_eq!(
            names,
            [
                format!("network.dereth.a/network.dereth.a-1.2.0-{hash}.zip").as_str(),
                "plugins.json"
            ]
        );
        let list = Catalog::parse(&once[1].1).expect("reads").catalog;
        assert_eq!(list.plugins[0].notes, "- Faster.");

        // A change under the same version is a zip of another name.
        let mut changed = bytes.clone();
        changed.insert("dereth/plugins/a/main.lua".into(), b"print(2)".to_vec());
        let read_changed = |p: &str| changed.get(p).cloned().ok_or_else(|| p.to_owned());
        let other =
            from_listing(&tracked, &every(&tracked), &read_changed, &dated).expect("the source");
        assert_ne!(other[0].0, once[0].0);
        assert!(other[0]
            .0
            .starts_with("network.dereth.a/network.dereth.a-1.2.0-"));

        let mut odd = tracked.clone();
        odd.push("dereth/plugins/a/cell.dat".into());
        let mut odd_bytes = bytes.clone();
        odd_bytes.insert("dereth/plugins/a/cell.dat".into(), vec![0; 4]);
        let read_odd = |p: &str| odd_bytes.get(p).cloned().ok_or_else(|| p.to_owned());
        let refused = from_listing(&odd, &every(&odd), &read_odd, &dated).expect_err("refused");
        assert!(refused.contains("cell.dat"), "{refused}");

        let b = manifest("network.dereth.a", "2.0.0");
        let (twice, twice_bytes) = files(&[
            ("dereth/plugins/a/plugin.toml", &a),
            ("dereth/plugins/a/main.lua", "print(1)"),
            ("dereth/plugins/b/plugin.toml", &b),
            ("dereth/plugins/b/main.lua", "print(1)"),
        ]);
        let read_twice = |p: &str| twice_bytes.get(p).cloned().ok_or_else(|| p.to_owned());
        let refused =
            from_listing(&twice, &every(&twice), &read_twice, &dated).expect_err("refused");
        assert!(refused.contains("another sample has the id"), "{refused}");

        let (broken, broken_bytes) = files(&[("dereth/plugins/c/plugin.toml", "id = 1")]);
        let read_broken = |p: &str| broken_bytes.get(p).cloned().ok_or_else(|| p.to_owned());
        assert!(from_listing(&broken, &every(&broken), &read_broken, &dated).is_err());
    }
}
