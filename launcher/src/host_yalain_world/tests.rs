//! Behaviour: none (tooling: a hosted Yalain world following the world database's releases, against a folder of releases and a stand-in for its Yalain).

use super::*;
use crate::host_world::{pending_release, pending_words, record, view, Folder};
use std::cell::RefCell;

/// The SHA-256 of release `tag`'s archive, in these tests.
fn sha(tag: &str) -> String {
    host_world::sha256_hex(tag.as_bytes())
}

/// A stand-in for the world's Yalain: it pins `pin`, fetches a release by making its folder in
/// `cache` (or the folder it is told), with its manifest beside it, and refuses every release
/// in a trial while `refuse` says why. It counts what it fetched and tried.
struct Fake {
    pin: Option<(String, Option<String>)>,
    cache: PathBuf,
    refuse: Option<&'static str>,
    fetched: RefCell<Vec<String>>,
    tried: RefCell<Vec<String>>,
}

impl Fake {
    fn pinning(tag: &str, cache: &Path) -> Self {
        Self {
            pin: Some((tag.to_owned(), Some(sha(tag)))),
            cache: cache.to_path_buf(),
            refuse: None,
            fetched: RefCell::default(),
            tried: RefCell::default(),
        }
    }
}

impl Yalain for Fake {
    fn pin(&self) -> Option<(String, Option<String>)> {
        self.pin.clone()
    }

    fn fetch(&self, tag: &str, sha256: &str, into: Option<&Path>) -> Result<PathBuf, String> {
        assert_eq!(sha256, sha(tag), "held to the archive's SHA-256");
        let root = into.unwrap_or(&self.cache);
        let folder = root.join(tag);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("world.toml"), "key = \"yalain-world\"\n").unwrap();
        std::fs::write(root.join(format!("{tag}.manifest.json")), "{}").unwrap();
        self.fetched.borrow_mut().push(tag.to_owned());
        Ok(folder)
    }

    fn trial(&self, folder: &Path, _dats: &Path, scratch: &Path) -> Result<(), String> {
        assert!(folder.join("world.toml").is_file());
        assert!(scratch.is_dir(), "a scratch folder of its own");
        self.tried
            .borrow_mut()
            .push(folder.file_name().unwrap().to_string_lossy().into_owned());
        self.refuse.map_or(Ok(()), |why| Err(why.to_owned()))
    }
}

/// Publish release `tag` of the world database in the folder of releases `releases`, with
/// `notes`, needing Yalain `min` when it says.
fn publish(releases: &Path, tag: &str, notes: &str, min: Option<&str>) {
    let dir = releases.join("yalain-world").join(tag);
    std::fs::create_dir_all(&dir).unwrap();
    let sha = sha(tag);
    let mut pack = serde_json::json!({
        "release": tag, "asset": format!("yalain-world-{tag}.zip"), "sha256": sha, "size": 1,
    });
    if let Some(min) = min {
        pack["min_yalain"] = min.into();
    }
    let version = tag.trim_start_matches('v');
    let manifest = serde_json::json!({
        "format": 2, "format_version": 1, "builder": null, "world": "yalain-world",
        "release": tag, "version": version, "previous": null, "land": null,
        "layers": [{ "id": "base", "dataset_id": &sha[..32], "era": "eor", "written": true,
                     "digest": format!("d-{tag}"), "version": version, "pack": pack }],
    });
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("NOTES.md"), notes).unwrap();
}

/// Hosted worlds, a folder of releases and a cache, for a test.
struct Bench {
    _temp: tempfile::TempDir,
    hosts: PathBuf,
    releases: PathBuf,
    cache: PathBuf,
}

impl Bench {
    /// With v0.45.0 published, the release every Yalain here pins.
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let (hosts, releases, cache) = (
            temp.path().join("hosts"),
            temp.path().join("releases"),
            temp.path().join("cache"),
        );
        for d in [&hosts, &releases, &cache] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::create_dir_all(cache.join("v0.45.0")).unwrap();
        publish(&releases, "v0.45.0", "- The pin.", None);
        Self {
            _temp: temp,
            hosts,
            releases,
            cache,
        }
    }

    /// A stopped Yalain world `id` on Yalain 0.10.0, whose fetch found the pin, v0.45.0;
    /// `config` added to its `[server]`.
    fn world(&self, id: &str, config: &str) -> PathBuf {
        let dir = self.hosts.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        host_runtime::write_json(
            &dir.join("host.json"),
            &host_runtime::Definition {
                id: id.into(),
                version: "0.10.0".into(),
                program: dir.join("server/yalain"),
                wrapper: dir.join("manager/dereth-host"),
                checkout: false,
                game: dereth_launch::world::Game::Auberean,
            },
        )
        .unwrap();
        std::fs::write(
            dir.join(host_yalain::CONFIG),
            format!("[server]\nworld_name = \"Dawnsong\"\n{config}"),
        )
        .unwrap();
        std::fs::write(dir.join(host_yalain::FETCHED), "v0.45.0").unwrap();
        dir
    }

    fn yalain(&self) -> Fake {
        Fake::pinning("v0.45.0", &self.cache)
    }

    fn check(
        &self,
        dir: &Path,
        y: &Fake,
        automatic: bool,
        take: Option<&str>,
    ) -> Result<(), String> {
        check(
            dir,
            &Folder(self.releases.clone()),
            y,
            automatic,
            take,
            1_800_000_000,
        )
    }
}

/// The release the world's configuration names by tag, and the SHA-256 beside it.
fn named(dir: &Path) -> Option<(String, String)> {
    Serving::of(&std::fs::read_to_string(dir.join(host_yalain::CONFIG)).unwrap()).named()
}

/// A world on its Yalain's pin that doesn't update by itself is offered the newer release with its
/// notes, and nothing is fetched. Taken, it is fetched held to its SHA-256 and tried, and goes in
/// at the next stop or start by being named in `yalain.toml`; Undo names the pin again, and the
/// release undone is offered, not taken by itself.
#[test]
fn a_newer_release_is_offered_taken_named_in_yalain_toml_and_undone() {
    let bench = Bench::new();
    let dir = bench.world("host-1", "");
    let y = bench.yalain();
    publish(&bench.releases, "v0.46.0", "- The Deru Tree opens.", None);
    bench.check(&dir, &y, false, None).unwrap();
    let v = view(&dir).unwrap();
    assert_eq!(v.name, "World database");
    assert_eq!(v.release.as_deref(), Some("v0.45.0"));
    assert_eq!(v.layer, None, "a world of one layer names none");
    assert_eq!(v.offered.as_deref(), Some("v0.46.0"));
    assert_eq!(v.offered_notes, "- The Deru Tree opens.");
    assert_eq!(v.message.as_deref(), Some("World database v0.46.0 is out."));
    assert!(y.fetched.borrow().is_empty(), "nothing fetched");

    bench.check(&dir, &y, false, Some("v0.46.0")).unwrap();
    assert_eq!(*y.fetched.borrow(), ["v0.46.0"]);
    assert_eq!(*y.tried.borrow(), ["v0.46.0"]);
    assert!(!dir.join(TRIAL).exists(), "the trial's scratch is gone");
    assert_eq!(pending_release(&dir).as_deref(), Some("v0.46.0"));
    assert_eq!(
        pending_words(&dir).as_deref(),
        Some("World database v0.46.0")
    );
    assert_eq!(named(&dir), None, "nothing changes until the world stops");

    apply_pending_with(&dir, Some("v0.45.0")).unwrap();
    assert_eq!(named(&dir), Some(("v0.46.0".into(), sha("v0.46.0"))));
    let text = std::fs::read_to_string(dir.join(host_yalain::CONFIG)).unwrap();
    assert!(text.contains("world_name = \"Dawnsong\""), "{text}");
    let v = view(&dir).unwrap();
    assert_eq!(v.release.as_deref(), Some("v0.46.0"));
    assert_eq!(v.undo.as_deref(), Some("v0.45.0"));
    assert_eq!(v.notes, "- The Deru Tree opens.");
    assert_eq!(
        v.message.as_deref(),
        Some("Updated the world database to v0.46.0.")
    );

    assert_eq!(rollback_with(&dir, Some("v0.45.0")).unwrap(), "v0.45.0");
    assert_eq!(named(&dir), None, "back on the pin, named by nothing");
    bench.check(&dir, &y, true, None).unwrap();
    let r = record(&dir);
    assert_eq!(r.pending, None, "an undone release waits for the host");
    assert_eq!(r.offer.map(|o| o.to.release).as_deref(), Some("v0.46.0"));
    assert_eq!(y.fetched.borrow().len(), 1);
    assert!(
        rollback_with(&dir, Some("v0.45.0")).is_err(),
        "nothing more to undo"
    );
}

/// Following is on unless the host turns it off, with the setting a world's server updates use:
/// a world that updates by itself fetches and tries a newer release at once, and one turned off
/// is only offered it.
#[test]
fn a_world_follows_releases_by_itself_until_its_host_turns_that_off() {
    let bench = Bench::new();
    let dir = bench.world("host-1", "");
    let y = bench.yalain();
    publish(&bench.releases, "v0.46.0", "- New.", None);
    assert!(host_updates::automatic(&dir), "on by default");
    bench
        .check(&dir, &y, host_updates::automatic(&dir), None)
        .unwrap();
    assert_eq!(pending_release(&dir).as_deref(), Some("v0.46.0"));
    assert_eq!(
        record(&dir).message.as_deref(),
        Some("World database v0.46.0 is downloaded. The world restarts into it after a countdown.")
    );

    let off = bench.world("host-2", "");
    host_updates::set_automatic(&off, false).unwrap();
    bench
        .check(&off, &y, host_updates::automatic(&off), None)
        .unwrap();
    assert_eq!(pending_release(&off), None);
    assert_eq!(
        view(&off).unwrap().offered.as_deref(),
        Some("v0.46.0"),
        "offered to the host"
    );
    assert_eq!(
        *y.fetched.borrow(),
        ["v0.46.0"],
        "fetched for the first alone"
    );
}

/// A world that plays a published Athenaeum world, or a world database of its own, is held and
/// says so: nothing is offered or fetched, and a release fetched before it came to play its own
/// doesn't go in.
#[test]
fn a_world_playing_its_hosts_own_edits_or_its_own_database_is_held() {
    let bench = Bench::new();
    let y = bench.yalain();
    publish(&bench.releases, "v0.46.0", "- New.", None);

    let own = bench.world("host-1", "world_database_path = \"mine\"\n");
    bench.check(&own, &y, true, None).unwrap();
    let r = record(&own);
    assert_eq!((r.offer, r.pending), (None, None));
    assert_eq!(
        r.message.as_deref(),
        Some(
            "This world plays a world database of its own, so it keeps it: world database releases \
             are not put in."
        )
    );

    let athenaeum = bench.world(
        "host-2",
        "world_database_path = \"published/snapshot-1/world\"\n",
    );
    let snapshot = athenaeum.join("published/snapshot-1");
    std::fs::create_dir_all(snapshot.join("world")).unwrap();
    std::fs::write(
        snapshot.join("publication.json"),
        serde_json::json!({ "source": "/w/world.toml", "key": "mine", "packs": [], "build": "b",
                            "files": {} })
        .to_string(),
    )
    .unwrap();
    bench.check(&athenaeum, &y, true, None).unwrap();
    assert_eq!(
        record(&athenaeum).message.as_deref(),
        Some(
            "This world plays your own edits, so it keeps them: world database releases are not \
             put in."
        )
    );
    assert!(y.fetched.borrow().is_empty());

    // Fetched while it played the pin; it came to play its own before it stopped.
    let later = bench.world("host-3", "");
    bench.check(&later, &y, true, None).unwrap();
    assert_eq!(pending_release(&later).as_deref(), Some("v0.46.0"));
    std::fs::write(
        later.join(host_yalain::CONFIG),
        "[server]\nworld_database_path = \"mine\"\n",
    )
    .unwrap();
    let said = apply_pending_with(&later, Some("v0.45.0")).unwrap_err();
    assert_eq!(
        said,
        "The world update did not go in: This world plays a world database of its own, so it \
         keeps it: world database releases are not put in. The world plays v0.45.0 as before."
    );
    assert_eq!(named(&later), None);
    assert_eq!(
        std::fs::read_to_string(later.join(host_yalain::CONFIG)).unwrap(),
        "[server]\nworld_database_path = \"mine\"\n",
        "never overwritten"
    );
}

/// A release that needs a newer Yalain than the world runs waits for Yalain's update, and so does
/// any release on a Yalain too old to name one by tag; nothing is fetched for either. A release the
/// world's Yalain tries and refuses waits too, and isn't fetched again until that Yalain changes.
#[test]
fn a_release_the_worlds_yalain_cant_serve_waits_for_yalains_update() {
    let bench = Bench::new();
    let dir = bench.world("host-1", "");
    let y = bench.yalain();
    publish(&bench.releases, "v0.46.0", "- New.", Some("0.11.0"));
    bench.check(&dir, &y, true, None).unwrap();
    let r = record(&dir);
    assert_eq!((r.offer, r.pending), (None, None));
    assert_eq!(
        r.message.as_deref(),
        Some(
            "World database v0.46.0 needs Yalain 0.11.0 or newer. It goes in after Yalain's update."
        )
    );
    assert!(y.fetched.borrow().is_empty());

    publish(&bench.releases, "v0.47.0", "- Newer.", None);
    let old = Fake {
        pin: Some(("v0.45.0".into(), None)),
        ..bench.yalain()
    };
    bench.check(&dir, &old, true, None).unwrap();
    assert_eq!(
        record(&dir).message.as_deref(),
        Some("World database v0.47.0 needs a newer Yalain. It goes in after Yalain's update.")
    );
    assert!(old.fetched.borrow().is_empty());

    let refusing = Fake {
        refuse: Some("3 problems"),
        ..bench.yalain()
    };
    bench.check(&dir, &refusing, true, None).unwrap();
    assert_eq!(
        record(&dir).message.as_deref(),
        Some(
            "World database v0.47.0 doesn't run on Yalain 0.10.0 (3 problems). It goes in after \
             Yalain's update."
        )
    );
    assert_eq!(pending_release(&dir), None);
    bench.check(&dir, &refusing, true, None).unwrap();
    assert_eq!(refusing.fetched.borrow().len(), 1, "not fetched again");
    let mut definition = host_runtime::read_definition(&dir).unwrap();
    definition.version = "0.10.1".into();
    host_runtime::write_json(&dir.join("host.json"), &definition).unwrap();
    bench.check(&dir, &y, true, None).unwrap();
    assert_eq!(
        pending_release(&dir).as_deref(),
        Some("v0.47.0"),
        "tried again"
    );
}

/// After Yalain updates, a world that followed the world database's releases serves the newer of
/// the release it followed and the one the new Yalain pins: a followed release newer than the pin
/// stays named; one older is dropped for the pin, Undo can't go below it, and the update's own Undo
/// gets the keys it dropped back.
#[test]
fn after_yalains_update_a_world_serves_the_newer_of_its_release_and_the_pin() {
    let bench = Bench::new();
    let s47 = sha("v0.47.0");
    let ahead = bench.world(
        "host-1",
        &format!("world_database = \"v0.47.0\"\nworld_database_sha256 = \"{s47}\"\n"),
    );
    let before = std::fs::read_to_string(ahead.join(host_yalain::CONFIG)).unwrap();
    assert_eq!(
        after_server_update(&ahead, &before, "v0.46.0", Some(&sha("v0.46.0"))).unwrap(),
        None
    );
    assert_eq!(named(&ahead), Some(("v0.47.0".into(), s47.clone())));

    let behind = bench.world(
        "host-2",
        &format!("world_database = \"v0.47.0\"\nworld_database_sha256 = \"{s47}\"\n"),
    );
    let mut r = record(&behind);
    r.served = Some(served_of("v0.47.0", Some(&s47)));
    r.undo = Some(served_of("v0.46.0", Some(&sha("v0.46.0"))));
    host_world::save(&behind, &r).unwrap();
    let before = std::fs::read_to_string(behind.join(host_yalain::CONFIG)).unwrap();
    let kept = after_server_update(&behind, &before, "v0.48.0", Some(&sha("v0.48.0")))
        .unwrap()
        .expect("the keys it dropped");
    assert_eq!(named(&behind), None, "the new pin, named by nothing");
    let r = record(&behind);
    assert_eq!(
        r.message.as_deref(),
        Some("Yalain's update moved the world database to v0.48.0.")
    );
    assert_eq!(r.served.map(|s| s.release).as_deref(), Some("v0.48.0"));
    assert_eq!(r.undo, None);
    restore(&behind, &kept).unwrap();
    assert_eq!(named(&behind), Some(("v0.47.0".into(), s47)));

    // A world that keeps its own world database serves the newer folder there.
    let own = bench.world(
        "host-3",
        "world_database_path = \"world-database/v0.47.0\"\n",
    );
    std::fs::create_dir_all(own.join(OWN_DATABASE)).unwrap();
    let before = std::fs::read_to_string(own.join(host_yalain::CONFIG)).unwrap();
    // The new Yalain's fetch named its pin there.
    host_yalain::serve_own(&own, "world_database_path", "v0.46.0").unwrap();
    assert!(after_server_update(&own, &before, "v0.46.0", None)
        .unwrap()
        .is_none());
    assert_eq!(
        Serving::of(&std::fs::read_to_string(own.join(host_yalain::CONFIG)).unwrap()).own(),
        Some("v0.47.0".into())
    );

    // A world that serves its Yalain's pin is left to it.
    let pinned = bench.world("host-4", "");
    assert_eq!(
        after_server_update(&pinned, "[server]\n", "v0.48.0", None).unwrap(),
        None
    );
}

/// Once a release goes in, the releases the world fetched that it no longer serves or can go back
/// to are removed from the cache with their manifests; one a world beside it still serves stays,
/// and so does the pin, which the world didn't fetch.
#[test]
fn releases_no_hosted_world_needs_leave_the_cache() {
    let bench = Bench::new();
    let dir = bench.world("host-1", "");
    let y = bench.yalain();
    let take = |tag: &str| {
        publish(&bench.releases, tag, "- New.", None);
        bench.check(&dir, &y, true, None).unwrap();
        apply_pending_with(&dir, Some("v0.45.0")).unwrap();
        assert_eq!(named(&dir).map(|n| n.0).as_deref(), Some(tag));
    };
    take("v0.46.0");
    take("v0.47.0");
    assert!(bench.cache.join("v0.46.0").is_dir(), "kept for Undo");
    take("v0.48.0");
    assert!(!bench.cache.join("v0.46.0").exists());
    assert!(!bench.cache.join("v0.46.0.manifest.json").exists());
    for kept in ["v0.45.0", "v0.47.0", "v0.48.0"] {
        assert!(bench.cache.join(kept).is_dir(), "{kept}");
    }
    assert_eq!(
        record(&dir)
            .cached
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>(),
        ["v0.47.0", "v0.48.0"]
    );

    // Another world here serves v0.48.0: it stays when this one moves past it and its Undo.
    let s48 = sha("v0.48.0");
    bench.world(
        "host-2",
        &format!("world_database = \"v0.48.0\"\nworld_database_sha256 = \"{s48}\"\n"),
    );
    take("v0.49.0");
    take("v0.50.0");
    assert!(
        bench.cache.join("v0.48.0").is_dir(),
        "another world serves it"
    );
    assert!(!bench.cache.join("v0.47.0").exists());
}

/// A world whose world database hasn't been fetched yet is told to get it first, and nothing is
/// fetched for it.
#[test]
fn a_world_without_its_world_database_is_told_to_get_it_first() {
    let bench = Bench::new();
    let dir = bench.world("host-1", "");
    std::fs::remove_file(dir.join(host_yalain::FETCHED)).unwrap();
    let y = bench.yalain();
    publish(&bench.releases, "v0.46.0", "- New.", None);
    bench.check(&dir, &y, true, None).unwrap();
    assert_eq!(
        record(&dir).message.as_deref(),
        Some("Get the world database first.")
    );
    assert!(y.fetched.borrow().is_empty());
}
