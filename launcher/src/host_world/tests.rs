//! Behaviour: none (tooling: a hosted world following its world repository's releases, against a stand-in for its releases).

use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// The repository the stand-in serves, and its download addresses.
const REPO: &str = "dereth-network/empyrean-world-newdereth";
const DOWNLOADS: &str =
    "https://github.com/dereth-network/empyrean-world-newdereth/releases/download/";

/// A published release: its tag, its notes, and its files by name.
type Published = (String, String, BTreeMap<String, Vec<u8>>);

/// A stand-in for a world repository's releases, as GitHub serves them: each release's notes and
/// files by its tag, the newest last. It answers the releases API for the newest release or a tag
/// (with the manifest's published digest) and serves a release's files at their download
/// addresses. It counts what was asked.
#[derive(Default)]
struct Stand {
    releases: RefCell<Vec<Published>>,
    asked: RefCell<Vec<String>>,
}

impl Stand {
    /// Publish release `tag` with `notes`, its manifest and its packs.
    fn publish(&self, tag: &str, notes: &str, manifest: &str, packs: &[(&str, &[u8])]) {
        let mut files: BTreeMap<String, Vec<u8>> = packs
            .iter()
            .map(|(name, bytes)| ((*name).to_owned(), bytes.to_vec()))
            .collect();
        files.insert("manifest.json".into(), manifest.as_bytes().to_vec());
        self.releases
            .borrow_mut()
            .push((tag.to_owned(), notes.to_owned(), files));
    }

    fn file(&self, tag: &str, name: &str) -> Option<Vec<u8>> {
        self.releases
            .borrow()
            .iter()
            .find(|(t, _, _)| t == tag)
            .and_then(|(_, _, files)| files.get(name).cloned())
    }

    fn downloads(&self) -> Vec<String> {
        self.asked
            .borrow()
            .iter()
            .filter(|a| a.ends_with(".pack"))
            .cloned()
            .collect()
    }
}

impl Releases for Stand {
    fn release(&self, repository: &str, tag: Option<&str>) -> Result<String, String> {
        assert!(
            repository == REPO || repository == "dereth-network/empyrean-world",
            "{repository}"
        );
        let releases = self.releases.borrow();
        let found = match tag {
            Some(t) => releases.iter().find(|(r, _, _)| r == t),
            None => releases.last(),
        };
        let (tag, notes, files) = found.ok_or("not found (HTTP 404)")?;
        Ok(serde_json::json!({
            "tag_name": tag,
            "body": notes,
            "assets": [{
                "name": "manifest.json",
                "browser_download_url": format!("{DOWNLOADS}{tag}/manifest.json"),
                "digest": format!("sha256:{}", sha256_hex(&files["manifest.json"])),
            }],
        })
        .to_string())
    }

    fn bytes(&self, url: &str, _limit: u64) -> Result<Vec<u8>, String> {
        let rest = url.strip_prefix(DOWNLOADS).ok_or("not this repository's")?;
        self.asked.borrow_mut().push(rest.to_owned());
        let (tag, name) = rest.split_once('/').ok_or("no file")?;
        self.file(tag, name)
            .ok_or_else(|| "not found (HTTP 404)".into())
    }
}

/// The download and build as the world's `empyrean-import` does them, from the stand-in: the
/// layer's pack, as its release's manifest names it. With `fail`, a download that fails part way.
struct Fetch<'a> {
    stand: &'a Stand,
    fail: bool,
    /// The land can be built again here.
    land: bool,
}

impl Fetcher for Fetch<'_> {
    fn pack(&self, _line: &Line, to: &Served, out: &Path) -> Result<(), String> {
        let text =
            String::from_utf8(self.stand.file(&to.release, "manifest.json").unwrap()).unwrap();
        let manifest = Manifest::parse(&text)?;
        let pack = manifest.layer(&to.layer)?.pack.clone().ok_or("no pack")?;
        let bytes = self.stand.bytes(
            &format!("{DOWNLOADS}{}/{}", pack.release, pack.asset),
            u64::MAX,
        )?;
        if self.fail {
            std::fs::write(out, &bytes[..bytes.len() / 2]).unwrap();
            return Err("The download stopped part way.".into());
        }
        std::fs::write(out, bytes).map_err(|e| e.to_string())
    }

    fn build(&self, _line: &Line, _to: &Served, _out: &Path) -> Result<(), String> {
        Err("no build here".into())
    }

    fn builds_land(&self) -> bool {
        self.land
    }
}

/// A manifest of New Dereth's world at `tag`: its written layer's digest, and its pack (the release
/// holding it, its bytes) needing `min` Empyrean.
fn manifest(tag: &str, digest: &str, pack: (&str, &[u8]), min: Option<&str>) -> String {
    let (holder, bytes) = pack;
    let mut p = serde_json::json!({
        "release": holder, "asset": "2026-12-emergence.pack", "sha256": sha256_hex(bytes),
        "size": bytes.len(), "sql": [],
    });
    if let Some(min) = min {
        p["min_empyrean"] = min.into();
    }
    serde_json::json!({
        "format": 2,
        "world": "empyrean-world-newdereth",
        "release": tag,
        "version": tag.trim_start_matches('v'),
        "land": null,
        "layers": [
            { "id": "base", "dataset_id": "00", "era": "newdereth", "written": false, "digest": "d0",
              "version": "0.1.0", "pack": null },
            { "id": "2026-12-emergence", "dataset_id": sha256_hex(bytes)[..32].to_owned(),
              "era": "newdereth", "written": true, "digest": digest,
              "version": tag.trim_start_matches('v'), "pack": p },
        ],
    })
    .to_string()
}

const OLD: &[u8] = b"the world as v0.1.0 packed it";
const NEW: &[u8] = b"the world as v0.2.0 packed it";

/// A stopped New Dereth world on Empyrean 0.3.19, playing its era's world database, which Get world
/// database fetched from v0.1.0 of a stand-in that has published v0.1.0 alone; `config` added to
/// its configuration.
fn world(stand: &Stand, config: &str) -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    host_runtime::write_json(
        &dir.join("host.json"),
        &host_runtime::Definition {
            id: "host-test".into(),
            version: "0.3.19".into(),
            program: dir.join("server/empyrean-server.exe"),
            wrapper: dir.join("manager/dereth-host.exe"),
            checkout: false,
            game: dereth_launch::world::Game::Dereth,
        },
    )
    .unwrap();
    std::fs::write(
        dir.join("empyrean.toml"),
        format!("[server]\nworld_pack_path = \"world.pack.newdereth\"\n{config}\n[era]\nprofile = \"newdereth\"\n"),
    )
    .unwrap();
    std::fs::write(dir.join("world.pack.newdereth"), OLD).unwrap();
    stand.publish(
        "v0.1.0",
        "- Emergence opens.",
        &manifest("v0.1.0", "d1", ("v0.1.0", OLD), None),
        &[("2026-12-emergence.pack", OLD)],
    );
    let said = format!(
        "downloading {DOWNLOADS}v0.1.0/2026-12-emergence.pack\ncached layer 2026-12-emergence of empyrean-world-newdereth v0.1.0 (dataset {}, from v0.1.0) as C:\\cache\\x.pack\nwrote world.pack.newdereth\n",
        &sha256_hex(OLD)[..32]
    );
    fetched(dir, &said).unwrap();
    temp
}

fn pack(dir: &Path) -> Vec<u8> {
    std::fs::read(dir.join("world.pack.newdereth")).unwrap()
}

/// The check, at a fixed time.
fn check_at(dir: &Path, stand: &Stand, fail: bool, automatic: bool) -> Result<(), String> {
    check(
        dir,
        stand,
        &Fetch {
            stand,
            fail,
            land: false,
        },
        automatic,
        None,
        1_800_000_000,
    )
}

#[test]
fn get_world_database_records_the_layer_and_release_it_fetched() {
    let cached = "layer 2026-12-emergence of empyrean-world-newdereth v0.1.0 is dataset 0a1b, already cached: C:\\x.pack";
    let s = fetched_layer(cached).unwrap();
    assert_eq!(
        (
            s.world.as_str(),
            s.release.as_str(),
            s.layer.as_str(),
            s.dataset_id.as_str()
        ),
        (
            "empyrean-world-newdereth",
            "v0.1.0",
            "2026-12-emergence",
            "0a1b"
        )
    );
    let downloaded =
        "cached layer base of empyrean-world v1.2.3 (dataset ff00, from v1.0.0) as /c/x.pack";
    assert_eq!(fetched_layer(downloaded).unwrap().release, "v1.2.3");
    assert_eq!(
        fetched_layer("v0.9.296 is already cached: ACE-World-Database-v0.9.296.sql"),
        None
    );
}

#[test]
fn a_layer_unchanged_in_the_newest_release_is_not_swapped() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    check_at(dir, &stand, false, true).unwrap();
    let r = record(dir);
    assert_eq!(r.pending, None);
    assert_eq!(r.offer, None);
    assert!(stand.downloads().is_empty(), "nothing downloaded");
    assert_eq!(r.checked, Some(1_800_000_000));
    let served = r.served.unwrap();
    assert_eq!(
        served.digest.as_deref(),
        Some("d1"),
        "the manifest filled the record in"
    );
    assert_eq!(
        r.notes, "- Emergence opens.",
        "the layer's change log entries"
    );
    apply_pending(dir).unwrap();
    assert_eq!(pack(dir), OLD);
    let v = view(dir).unwrap();
    assert_eq!(v.layer.as_deref(), Some("2026-12-emergence"));
    assert_eq!(v.release.as_deref(), Some("v0.1.0"));
    assert_eq!(v.notes, "- Emergence opens.");
}

#[test]
fn a_changed_pack_is_downloaded_put_in_at_the_next_stop_and_undone() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    stand.publish(
        "v0.2.0",
        "- The cave opens.",
        &manifest("v0.2.0", "d2", ("v0.2.0", NEW), None),
        &[("2026-12-emergence.pack", NEW)],
    );
    check_at(dir, &stand, false, true).unwrap();
    assert_eq!(stand.downloads(), ["v0.2.0/2026-12-emergence.pack"]);
    assert_eq!(pack(dir), OLD, "nothing changes while the world runs");
    assert_eq!(pending_release(dir).as_deref(), Some("v0.2.0"));
    assert_eq!(pending_words(dir).as_deref(), Some("New Dereth v0.2.0"));
    // The world stops for it: it goes in, the old one kept for Undo.
    apply_pending(dir).unwrap();
    assert_eq!(pack(dir), NEW);
    let r = record(dir);
    assert_eq!(
        r.served.as_ref().map(|s| s.release.as_str()),
        Some("v0.2.0")
    );
    assert_eq!(r.notes, "- The cave opens.");
    assert_eq!(view(dir).unwrap().undo.as_deref(), Some("v0.1.0"));
    // Undo: the world it played before, and v0.2.0 isn't taken by itself again.
    assert_eq!(rollback(dir).unwrap(), "v0.1.0");
    assert_eq!(pack(dir), OLD);
    check_at(dir, &stand, false, true).unwrap();
    let r = record(dir);
    assert_eq!(r.pending, None, "an undone update waits for the host");
    assert_eq!(
        r.offer.as_ref().map(|o| o.to.release.as_str()),
        Some("v0.2.0")
    );
    assert_eq!(stand.downloads().len(), 1);
    assert!(rollback(dir).is_err(), "nothing more to undo");
}

#[test]
fn a_world_that_doesnt_update_by_itself_waits_for_the_host_to_take_a_new_world() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    stand.publish(
        "v0.2.0",
        "- The cave opens.",
        &manifest("v0.2.0", "d2", ("v0.2.0", NEW), None),
        &[("2026-12-emergence.pack", NEW)],
    );
    check_at(dir, &stand, false, false).unwrap();
    let v = view(dir).unwrap();
    assert_eq!(v.offered.as_deref(), Some("v0.2.0"));
    assert_eq!(v.offered_notes, "- The cave opens.");
    assert!(stand.downloads().is_empty());
    check(
        dir,
        &stand,
        &Fetch {
            stand: &stand,
            fail: false,
            land: false,
        },
        false,
        Some("v0.2.0"),
        1_800_000_060,
    )
    .unwrap();
    assert_eq!(pending_release(dir).as_deref(), Some("v0.2.0"));
    cancel(dir).unwrap();
    assert_eq!(pending_release(dir), None);
    assert_eq!(view(dir).unwrap().offered.as_deref(), Some("v0.2.0"));
}

#[test]
fn a_world_fetched_before_it_kept_a_record_is_known_by_its_world_database() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    std::fs::remove_file(dir.join(RECORD)).unwrap();
    check_at(dir, &stand, false, true).unwrap();
    let r = record(dir);
    assert_eq!(
        r.pending, None,
        "the newest release's pack is the one it plays"
    );
    assert_eq!(r.served.map(|s| s.release).as_deref(), Some("v0.1.0"));
    // Another world database: the newest release's goes in.
    std::fs::remove_file(dir.join(RECORD)).unwrap();
    std::fs::write(dir.join("world.pack.newdereth"), b"some other world").unwrap();
    check_at(dir, &stand, false, true).unwrap();
    assert_eq!(pending_release(dir).as_deref(), Some("v0.1.0"));
}

#[test]
fn a_digest_that_moved_without_a_new_pack_swaps_nothing() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    check_at(dir, &stand, false, true).unwrap();
    // v0.1.1 changed the layer's text, not its world: its manifest names v0.1.0's pack.
    stand.publish(
        "v0.1.1",
        "- A comment fixed.",
        &manifest("v0.1.1", "d1b", ("v0.1.0", OLD), None),
        &[],
    );
    check_at(dir, &stand, false, true).unwrap();
    let r = record(dir);
    assert_eq!(r.pending, None);
    assert!(stand.downloads().is_empty());
    let served = r.served.unwrap();
    assert_eq!(served.release, "v0.1.1");
    assert_eq!(served.digest.as_deref(), Some("d1b"));
    assert_eq!(pack(dir), OLD);
}

#[test]
fn a_world_with_the_hosts_own_edits_or_its_own_world_database_is_held() {
    for config in ["world_overlay_path = \"overlay.sqlite\"\n", ""] {
        let stand = Stand::default();
        let temp = world(&stand, config);
        let dir = temp.path();
        if config.is_empty() {
            // A world database of its own.
            let text = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
            std::fs::write(
                dir.join("empyrean.toml"),
                text.replace("world.pack.newdereth", "mine.pack"),
            )
            .unwrap();
            std::fs::write(dir.join("mine.pack"), OLD).unwrap();
        }
        stand.publish(
            "v0.2.0",
            "",
            &manifest("v0.2.0", "d2", ("v0.2.0", NEW), None),
            &[("2026-12-emergence.pack", NEW)],
        );
        check_at(dir, &stand, false, true).unwrap();
        let r = record(dir);
        assert_eq!(r.pending, None, "{config:?}");
        assert!(stand.downloads().is_empty(), "{config:?}");
        let said = r.message.unwrap();
        assert!(
            said.contains("so it keeps") && said.contains("not put in"),
            "{said}"
        );
    }
    // A published Lyceum world: its data overlay beside its publication.
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    std::fs::create_dir_all(dir.join("published/snapshot-1/overlay")).unwrap();
    std::fs::write(dir.join("published/snapshot-1/publication.json"), "{}").unwrap();
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
    std::fs::write(
        dir.join("empyrean.toml"),
        format!("{text}[dat_overlay]\npath = \"published/snapshot-1/overlay\"\n"),
    )
    .unwrap();
    assert_eq!(
        hold_of(
            &std::fs::read_to_string(dir.join("empyrean.toml")).unwrap(),
            dir
        ),
        Some(Hold::HostEdits)
    );
}

#[test]
fn a_new_world_that_needs_a_newer_empyrean_waits_for_its_update() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    stand.publish(
        "v0.2.0",
        "",
        &manifest("v0.2.0", "d2", ("v0.2.0", NEW), Some("0.4.0")),
        &[("2026-12-emergence.pack", NEW)],
    );
    check_at(dir, &stand, false, true).unwrap();
    let r = record(dir);
    assert_eq!(r.pending, None);
    assert!(stand.downloads().is_empty());
    assert!(r.message.unwrap().contains("needs Empyrean 0.4.0"));
    // Once the server is updated, it goes in.
    let mut definition = host_runtime::read_definition(dir).unwrap();
    definition.version = "0.4.0".into();
    host_runtime::write_json(&dir.join("host.json"), &definition).unwrap();
    check_at(dir, &stand, false, true).unwrap();
    assert_eq!(pending_release(dir).as_deref(), Some("v0.2.0"));
}

#[test]
fn a_new_world_made_by_a_pre_release_goes_in_on_its_release_and_not_before() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    stand.publish(
        "v0.2.0",
        "",
        &manifest("v0.2.0", "d2", ("v0.2.0", NEW), Some("0.4.0-dev")),
        &[("2026-12-emergence.pack", NEW)],
    );
    check_at(dir, &stand, false, true).unwrap();
    let r = record(dir);
    assert_eq!(r.pending, None);
    assert!(stand.downloads().is_empty());
    assert!(r.message.unwrap().contains("needs Empyrean 0.4.0-dev"));
    let mut definition = host_runtime::read_definition(dir).unwrap();
    definition.version = "0.4.0".into();
    host_runtime::write_json(&dir.join("host.json"), &definition).unwrap();
    check_at(dir, &stand, false, true).unwrap();
    assert_eq!(pending_release(dir).as_deref(), Some("v0.2.0"));
}

#[test]
fn a_failed_download_keeps_the_world_it_played() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    stand.publish(
        "v0.2.0",
        "",
        &manifest("v0.2.0", "d2", ("v0.2.0", NEW), None),
        &[("2026-12-emergence.pack", NEW)],
    );
    let e = check_at(dir, &stand, true, true).unwrap_err();
    assert!(e.contains("plays v0.1.0 as before"), "{e}");
    let r = record(dir);
    assert_eq!(r.pending, None);
    assert_eq!(r.served.map(|s| s.release).as_deref(), Some("v0.1.0"));
    assert!(!dir.join(CANDIDATE).exists(), "the part downloaded is gone");
    apply_pending(dir).unwrap();
    assert_eq!(pack(dir), OLD);
    // A pack whose bytes aren't the manifest's is refused the same way.
    stand.publish(
        "v0.2.1",
        "",
        &manifest("v0.2.1", "d3", ("v0.2.1", b"what the manifest names"), None),
        &[("2026-12-emergence.pack", NEW)],
    );
    let e = check_at(dir, &stand, false, true).unwrap_err();
    assert!(e.contains("not the pack the release names"), "{e}");
    assert_eq!(pending_release(dir), None);
    assert_eq!(pack(dir), OLD);
}

#[test]
fn a_manifest_that_isnt_the_one_github_published_is_refused() {
    struct Tampered<'a>(&'a Stand);
    impl Releases for Tampered<'_> {
        fn release(&self, repository: &str, tag: Option<&str>) -> Result<String, String> {
            self.0.release(repository, tag)
        }
        fn bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
            let mut b = self.0.bytes(url, limit)?;
            b.push(b' ');
            Ok(b)
        }
    }
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    let e = check(
        dir,
        &Tampered(&stand),
        &Fetch {
            stand: &stand,
            fail: false,
            land: false,
        },
        true,
        None,
        0,
    )
    .unwrap_err();
    assert!(e.contains("not the file GitHub published"), "{e}");
    assert_eq!(record(dir).message.as_deref(), Some(e.as_str()));
}

#[test]
fn a_world_whose_era_plays_no_world_repository_is_left_alone() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
    std::fs::write(
        dir.join("empyrean.toml"),
        text.replace("newdereth\"\n", "dark-majesty\"\n"),
    )
    .unwrap();
    let before = record(dir);
    check_at(dir, &stand, false, true).unwrap();
    assert_eq!(record(dir), before);
    assert_eq!(view(dir), None);
}

/// A land of format 1 made from recipe `recipe`, as the converter says it beside the New Dereth data
/// set's overlay in `set`.
fn write_land(set: &Path, recipe: &str) {
    let overlay = set.join("overlay");
    std::fs::create_dir_all(&overlay).unwrap();
    std::fs::write(set.join(dereth_launch::newdereth::MARKER), "{}").unwrap();
    let built = dereth_pack::land::BuiltLand {
        format: 1,
        revision: 1,
        recipe: recipe.into(),
        recipe_generation: 1,
        land: 1001,
        world: "empyrean-world-newdereth land 1001".into(),
        content: "00".into(),
    };
    std::fs::write(overlay.join(dereth_pack::land::BUILT), built.text()).unwrap();
}

/// [`manifest`], its land the one made from recipe `recipe` in land format 1.
fn manifest_on_land(tag: &str, digest: &str, pack: (&str, &[u8]), recipe: &str) -> String {
    let mut m: serde_json::Value =
        serde_json::from_str(&manifest(tag, digest, pack, None)).unwrap();
    m["land"] = serde_json::json!({
        "digest": dereth_pack::land::land_digest(1, recipe),
        "content_sha256": null,
        "generation": 1001,
    });
    m.to_string()
}

/// A New Dereth world on the data set in `set`, which serves v0.1.0's land (recipe `aa`), and a
/// v0.2.0 whose pack and land (recipe `bb`) both changed.
fn world_on_land(stand: &Stand) -> (tempfile::TempDir, PathBuf) {
    let set = tempfile::tempdir().unwrap().keep();
    write_land(&set, "aa");
    let config = format!(
        "[dat_overlay]\npath = \"{}\"\n",
        set.join("overlay").display().to_string().replace('\\', "/")
    );
    let temp = world(stand, &config);
    // v0.1.0's land, as the world recorded it.
    let mut r = record(temp.path());
    if let Some(served) = r.served.as_mut() {
        served.land = Some(dereth_pack::land::land_digest(1, "aa"));
    }
    save(temp.path(), &r).unwrap();
    stand.publish(
        "v0.2.0",
        "- The land grows.",
        &manifest_on_land("v0.2.0", "d2", ("v0.2.0", NEW), "bb"),
        &[("2026-12-emergence.pack", NEW)],
    );
    (temp, set)
}

/// A release whose land changed, on a world whose land can be built here: the update is offered
/// with the land to build, and as it goes in the land is built first. A land built as the release
/// names it lets the world in; one built otherwise (another recipe) holds it, the world playing
/// what it played.
#[test]
fn a_release_that_changes_the_land_builds_it_before_the_world_goes_in() {
    let stand = Stand::default();
    let (temp, set) = world_on_land(&stand);
    let dir = temp.path();
    let fetch = Fetch {
        stand: &stand,
        fail: false,
        land: true,
    };
    assert_eq!(
        land_is_built(
            &Manifest::parse(
                &String::from_utf8(stand.file("v0.2.0", "manifest.json").unwrap()).unwrap()
            )
            .unwrap()
            .land
            .unwrap(),
            &std::fs::read_to_string(dir.join("empyrean.toml")).unwrap(),
            dir
        ),
        Some(false),
        "the data set plays recipe aa"
    );
    check(dir, &stand, &fetch, true, None, 1_800_000_000).unwrap();
    let pending = record(dir).pending.expect("an update");
    assert_eq!(
        pending.land.as_deref(),
        Some(dereth_pack::land::land_digest(1, "bb").as_str())
    );
    // Built otherwise: held, the world as it was.
    let wrong = |s: &Path| write_land(s, "cc");
    let set_for = set.clone();
    let err = apply_pending_with(
        dir,
        Some(&move || {
            wrong(&set_for);
            Ok(())
        }),
    )
    .unwrap_err();
    assert!(err.contains("isn't the one"), "{err}");
    assert_eq!(pack(dir), OLD);
    // Taken again, and built as the release names it: in.
    write_land(&set, "aa");
    check(dir, &stand, &fetch, true, Some("v0.2.0"), 1_800_000_100).unwrap();
    let set_for = set.clone();
    apply_pending_with(
        dir,
        Some(&move || {
            write_land(&set_for, "bb");
            Ok(())
        }),
    )
    .unwrap();
    assert_eq!(pack(dir), NEW);
    assert_eq!(
        record(dir).served.map(|s| s.release).as_deref(),
        Some("v0.2.0")
    );
    let _ = std::fs::remove_dir_all(&set);
}

/// A release whose land changed, where the land can't be built here: the world waits, saying to
/// build the data set again.
#[test]
fn a_release_that_changes_the_land_waits_where_the_land_cant_be_built() {
    let stand = Stand::default();
    let (temp, set) = world_on_land(&stand);
    let dir = temp.path();
    check_at(dir, &stand, false, true).unwrap();
    let r = record(dir);
    assert_eq!(r.pending, None);
    assert!(
        r.message
            .as_deref()
            .is_some_and(|m| m.contains("changes the land")),
        "{:?}",
        r.message
    );
    assert_eq!(pack(dir), OLD);
    let _ = std::fs::remove_dir_all(&set);
}

/// A folder of releases ([`RELEASES_VAR`]) is followed as GitHub's are: its newest release by
/// version, its manifest, and the pack it names, from the release folder that holds it.
#[test]
fn a_folder_of_releases_is_followed_as_githubs_are() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    let folder = tempfile::tempdir().unwrap();
    for (tag, bytes, notes) in [
        ("v0.1.0", OLD, "- Emergence opens."),
        ("v0.2.0", NEW, "- The cave opens."),
    ] {
        let d = folder.path().join(tag);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("manifest.json"),
            manifest(tag, &format!("d{tag}"), (tag, bytes), None),
        )
        .unwrap();
        std::fs::write(d.join("2026-12-emergence.pack"), bytes).unwrap();
        std::fs::write(d.join("NOTES.md"), notes).unwrap();
    }
    let releases = Folder(folder.path().to_path_buf());
    check(dir, &releases, &releases, true, None, 1_800_000_000).unwrap();
    assert_eq!(pending_release(dir).as_deref(), Some("v0.2.0"));
    apply_pending(dir).unwrap();
    assert_eq!(pack(dir), NEW);
    assert_eq!(record(dir).notes, "- The cave opens.");
    assert_eq!(rollback(dir).unwrap(), "v0.1.0");
    assert_eq!(pack(dir), OLD);
}

/// A manifest of `empyrean-world` at `tag`: its base, and its Infiltration checkpoint written with
/// its pack (the release holding it, its bytes).
fn ac1_manifest(tag: &str, pack: (&str, &[u8])) -> String {
    let (holder, bytes) = pack;
    serde_json::json!({
        "format": 2,
        "world": "empyrean-world",
        "release": tag,
        "version": tag.trim_start_matches('v'),
        "land": null,
        "layers": [
            { "id": "base", "dataset_id": "00", "era": "launch", "written": true, "digest": "b0",
              "version": "0.1.0", "pack": { "release": "v0.1.0", "asset": "base.pack",
              "sha256": sha256_hex(b"launch"), "size": 6, "sql": [] } },
            { "id": "2005-02-infiltration", "dataset_id": sha256_hex(bytes)[..32].to_owned(),
              "era": "infiltration", "written": true, "digest": format!("i{tag}"),
              "version": tag.trim_start_matches('v'),
              "pack": { "release": holder, "asset": "2005-02-infiltration.pack",
              "sha256": sha256_hex(bytes), "size": bytes.len(), "sql": [] } },
        ],
    })
    .to_string()
}

const ACE: &[u8] = b"ACE's February 2005 world";
const INFILTRATION: &[u8] = b"empyrean-world's Infiltration at v0.1.0";
const INFILTRATION_2: &[u8] = b"empyrean-world's Infiltration at v0.2.0";

/// A stopped Infiltration world on Empyrean 0.3.20 playing ACE's world database, which Get world
/// database fetched before the era played `empyrean-world`, beside a stand-in that has published
/// `empyrean-world` v0.1.0.
fn ace_world(stand: &Stand) -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    host_runtime::write_json(
        &dir.join("host.json"),
        &host_runtime::Definition {
            id: "host-ace".into(),
            version: "0.3.20".into(),
            program: dir.join("server/empyrean-server.exe"),
            wrapper: dir.join("manager/dereth-host.exe"),
            checkout: false,
            game: dereth_launch::world::Game::Dereth,
        },
    )
    .unwrap();
    std::fs::write(
        dir.join("empyrean.toml"),
        "[server]\nworld_pack_path = \"world.pack.infiltration\"\n[era]\nprofile = \"infiltration\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("world.pack.infiltration"), ACE).unwrap();
    std::fs::write(
        dir.join("world.pack.infiltration.base"),
        "ACE-World-16PY-db-v0.8.8.sql\n",
    )
    .unwrap();
    stand.publish(
        "v0.1.0",
        "- First release.",
        &ac1_manifest("v0.1.0", ("v0.1.0", INFILTRATION)),
        &[("2005-02-infiltration.pack", INFILTRATION)],
    );
    temp
}

fn ace_pack(dir: &Path) -> Vec<u8> {
    std::fs::read(dir.join("world.pack.infiltration")).unwrap()
}

fn fetch(stand: &Stand) -> Fetch<'_> {
    Fetch {
        stand,
        fail: false,
        land: false,
    }
}

/// Launch, Infiltration and the end of retail follow `empyrean-world`'s written layers, each named
/// as its era is.
#[test]
fn launch_infiltration_and_the_end_of_retail_follow_empyrean_worlds_layers() {
    for (era, line, layer, name) in [
        ("launch", "dereth-launch", "base", "Launch"),
        (
            "infiltration",
            "dereth-infiltration",
            "2005-02-infiltration",
            "Infiltration",
        ),
        ("eor", "dereth-eor", "2014-05-may-patch", "End of Retail"),
    ] {
        let l = line_of(era).unwrap();
        assert_eq!(
            (l.line, l.layer, l.repository, l.name),
            (line, layer, "dereth-network/empyrean-world", name)
        );
        assert!(l.moves_in);
    }
    assert!(!line_of("newdereth").unwrap().moves_in);
}

/// A world playing ACE's world database is never moved by itself: each check offers the one-time
/// move to `empyrean-world`'s layer, downloading nothing. The host takes it: the world's saved
/// houses are checked against the new world first, then it goes in, ACE's kept beside it, and from
/// then on the world follows `empyrean-world`'s releases. Undo puts ACE's back, as it was, and the
/// move is offered again.
#[test]
fn a_world_on_aces_database_is_offered_a_move_and_moves_only_when_the_host_takes_it() {
    let stand = Stand::default();
    let temp = ace_world(&stand);
    let dir = temp.path();
    for automatic in [true, false] {
        check(dir, &stand, &fetch(&stand), automatic, None, 1_800_000_000).unwrap();
    }
    let r = record(dir);
    assert_eq!(
        (r.pending.as_ref(), r.offer.as_ref(), r.served.as_ref()),
        (None, None, None)
    );
    assert!(stand.downloads().is_empty(), "nothing downloaded");
    assert_eq!(ace_pack(dir), ACE);
    let said = r.message.unwrap();
    assert_eq!(
        said,
        "This world plays ACE's Infiltration world database v0.8.8, so Infiltration's releases are not put in. Move it to Infiltration v0.1.0 to follow them."
    );
    let v = view(dir).unwrap();
    assert_eq!(v.movable.as_deref(), Some("v0.1.0"));
    assert_eq!(v.movable_notes, "- First release.");
    // The host takes it; the check runs against the downloaded world before it goes in.
    let checked = RefCell::new(Vec::new());
    let guard = |pack: &Path| {
        checked.borrow_mut().push(std::fs::read(pack).unwrap());
        Ok(())
    };
    assert_eq!(move_in(dir, &fetch(&stand), &guard).unwrap(), "v0.1.0");
    assert_eq!(*checked.borrow(), [INFILTRATION.to_vec()]);
    assert_eq!(ace_pack(dir), INFILTRATION);
    assert!(
        !dir.join("world.pack.infiltration.base").exists(),
        "no ACE release's now"
    );
    let v = view(dir).unwrap();
    assert_eq!(
        (
            v.release.as_deref(),
            v.layer.as_deref(),
            v.movable,
            v.moved_from.as_deref()
        ),
        (
            Some("v0.1.0"),
            Some("2005-02-infiltration"),
            None,
            Some("ACE's Infiltration world database v0.8.8")
        )
    );
    // It follows the releases now: v0.1.0 is the newest.
    check(dir, &stand, &fetch(&stand), true, None, 1_800_000_060).unwrap();
    assert!(record(dir).message.unwrap().ends_with("is the newest."));
    // Undo: ACE's back, its release record too, and the move offered again at the next check.
    assert_eq!(
        rollback(dir).unwrap(),
        "ACE's Infiltration world database v0.8.8"
    );
    assert_eq!(ace_pack(dir), ACE);
    assert_eq!(
        std::fs::read_to_string(dir.join("world.pack.infiltration.base")).unwrap(),
        "ACE-World-16PY-db-v0.8.8.sql\n"
    );
    assert_eq!(record(dir).served, None);
    check(dir, &stand, &fetch(&stand), true, None, 1_800_000_120).unwrap();
    assert_eq!(view(dir).unwrap().movable.as_deref(), Some("v0.1.0"));
    assert_eq!(ace_pack(dir), ACE);
}

/// A world imported from an ACE server keeps the world that came with it, its host's changes in it:
/// no check offers it a release's. Playing another world database, it is offered them like any other.
#[test]
fn a_world_imported_from_ace_is_offered_no_release_while_it_plays_what_came() {
    let stand = Stand::default();
    let temp = ace_world(&stand);
    let dir = temp.path();
    let imported = Record {
        from_ace: Some("ACE-World v0.9.281".into()),
        ..Record::default()
    };
    save(dir, &imported).unwrap();
    check(dir, &stand, &fetch(&stand), true, None, 1_800_000_000).unwrap();
    let v = view(dir).unwrap();
    assert_eq!((v.from_ace, v.movable.as_deref()), (None, Some("v0.1.0")));

    let config = "[server]\nworld_pack_path = \"world.pack\"\n[era]\nprofile = \"eor\"\n";
    std::fs::write(dir.join("empyrean.toml"), config).unwrap();
    std::fs::write(dir.join("world.pack"), ACE).unwrap();
    save(dir, &imported).unwrap();
    check(dir, &stand, &fetch(&stand), true, None, 1_800_000_060).unwrap();
    let v = view(dir).unwrap();
    assert_eq!(v.from_ace.as_deref(), Some("ACE-World v0.9.281"));
    assert_eq!((v.movable, v.offered, v.message), (None, None, None));
    assert_eq!(std::fs::read(dir.join("world.pack")).unwrap(), ACE);
}

/// A move whose check of the world's saved houses fails is refused, saying why, and the world
/// plays ACE's as before, nothing left behind; so is a move with none offered.
#[test]
fn a_move_that_would_move_saved_houses_is_refused_with_the_reason() {
    let stand = Stand::default();
    let temp = ace_world(&stand);
    let dir = temp.path();
    assert!(move_in(dir, &fetch(&stand), &|_: &Path| Ok(()))
        .unwrap_err()
        .contains("no move offered"));
    check(dir, &stand, &fetch(&stand), true, None, 1_800_000_000).unwrap();
    let refused = |_: &Path| {
        Err("1 of its saved houses would land on other places in the new world:\nsaved static 0x70009001 (weenie 9621, House): moved".to_owned())
    };
    let e = move_in(dir, &fetch(&stand), &refused).unwrap_err();
    assert!(
        e.starts_with("The world was not moved to Infiltration v0.1.0: 1 of its saved houses")
            && e.ends_with("It plays ACE's Infiltration world database v0.8.8 as before."),
        "{e}"
    );
    assert_eq!(record(dir).message.as_deref(), Some(e.as_str()));
    assert_eq!(ace_pack(dir), ACE);
    assert!(!dir.join(CANDIDATE).exists());
    assert!(!dir.join("world.pack.infiltration.previous").exists());
    assert_eq!(
        view(dir).unwrap().movable.as_deref(),
        Some("v0.1.0"),
        "still offered"
    );
    // A failed download, too.
    let failing = Fetch {
        stand: &stand,
        fail: true,
        land: false,
    };
    assert!(move_in(dir, &failing, &|_: &Path| Ok(())).is_err());
    assert_eq!(ace_pack(dir), ACE);
    assert!(!dir.join(CANDIDATE).exists());
}

/// A world playing ACE's world database that is the release's own pack (fetched by hand from it)
/// serves it from now on, with nothing to move.
#[test]
fn a_world_already_on_the_releases_pack_serves_it_without_a_move() {
    let stand = Stand::default();
    let temp = ace_world(&stand);
    let dir = temp.path();
    std::fs::write(dir.join("world.pack.infiltration"), INFILTRATION).unwrap();
    check(dir, &stand, &fetch(&stand), true, None, 1_800_000_000).unwrap();
    let r = record(dir);
    assert_eq!(r.movable, None);
    assert_eq!(r.served.map(|s| s.release).as_deref(), Some("v0.1.0"));
}

/// After a move, a newer release goes in as any update does; Undo then goes back to the release
/// the world moved to, since that update replaced the world database kept from before the move.
#[test]
fn an_update_after_a_move_is_undone_to_the_moved_world() {
    let stand = Stand::default();
    let temp = ace_world(&stand);
    let dir = temp.path();
    check(dir, &stand, &fetch(&stand), true, None, 1_800_000_000).unwrap();
    move_in(dir, &fetch(&stand), &|_: &Path| Ok(())).unwrap();
    stand.publish(
        "v0.2.0",
        "- A patch.",
        &ac1_manifest("v0.2.0", ("v0.2.0", INFILTRATION_2)),
        &[("2005-02-infiltration.pack", INFILTRATION_2)],
    );
    check(dir, &stand, &fetch(&stand), true, None, 1_800_000_060).unwrap();
    assert_eq!(pending_words(dir).as_deref(), Some("Infiltration v0.2.0"));
    apply_pending(dir).unwrap();
    assert_eq!(ace_pack(dir), INFILTRATION_2);
    assert_eq!(record(dir).moved_from, None);
    assert_eq!(rollback(dir).unwrap(), "v0.1.0");
    assert_eq!(ace_pack(dir), INFILTRATION);
    assert!(
        rollback(dir).is_err(),
        "ACE's is gone: nothing more to undo"
    );
}

/// Get world database fetching ACE's world database for a world that served a line's layer leaves
/// it serving nothing of the line, so it is offered the move rather than updated.
#[test]
fn fetching_aces_database_leaves_the_world_serving_nothing_of_its_line() {
    let stand = Stand::default();
    let temp = ace_world(&stand);
    let dir = temp.path();
    check(dir, &stand, &fetch(&stand), true, None, 1_800_000_000).unwrap();
    move_in(dir, &fetch(&stand), &|_: &Path| Ok(())).unwrap();
    fetched(
        dir,
        "v0.8.8 is already cached: ACE-World-16PY-db-v0.8.8.sql",
    )
    .unwrap();
    assert_eq!(record(dir), Record::default());
    std::fs::write(dir.join("world.pack.infiltration"), ACE).unwrap();
    check(dir, &stand, &fetch(&stand), true, None, 1_800_000_060).unwrap();
    assert_eq!(view(dir).unwrap().movable.as_deref(), Some("v0.1.0"));
}

/// The shard database a world's houses are saved in: its configuration's, else `shard.db` beside
/// it.
#[test]
fn a_worlds_shard_database_is_its_configurations_or_shard_db() {
    let stand = Stand::default();
    let temp = ace_world(&stand);
    let dir = temp.path();
    assert_eq!(shard_path(dir), dir.join("shard.db"));
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
    std::fs::write(
        dir.join("empyrean.toml"),
        format!("{text}[database]\nshard_db_path = \"data/shard.sqlite\"\n"),
    )
    .unwrap();
    assert_eq!(shard_path(dir), dir.join("data/shard.sqlite"));
}

/// A folder of releases holding several worlds' releases, each in a folder named for its world:
/// each line follows its own.
#[test]
fn a_folder_of_releases_serves_each_world_from_its_own_folder() {
    let stand = Stand::default();
    let temp = ace_world(&stand);
    let dir = temp.path();
    let folder = tempfile::tempdir().unwrap();
    let d = folder.path().join("empyrean-world/v0.1.0");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("manifest.json"),
        ac1_manifest("v0.1.0", ("v0.1.0", INFILTRATION)),
    )
    .unwrap();
    std::fs::write(d.join("2005-02-infiltration.pack"), INFILTRATION).unwrap();
    std::fs::create_dir_all(folder.path().join("empyrean-world-newdereth/v9.0.0")).unwrap();
    let releases = Folder(folder.path().to_path_buf());
    check(dir, &releases, &releases, true, None, 1_800_000_000).unwrap();
    assert_eq!(view(dir).unwrap().movable.as_deref(), Some("v0.1.0"));
    move_in(dir, &releases, &|_: &Path| Ok(())).unwrap();
    assert_eq!(ace_pack(dir), INFILTRATION);
}

/// A world on ACE's world database waits quietly while its line has no release: no error, no move
/// offered, and it plays ACE's as before.
#[test]
fn a_world_on_aces_database_waits_quietly_for_its_lines_first_release() {
    let stand = Stand::default();
    let temp = ace_world(&stand);
    let dir = temp.path();
    stand.releases.borrow_mut().clear();
    check(dir, &stand, &fetch(&stand), true, None, 1_800_000_000).unwrap();
    let r = record(dir);
    assert_eq!(r.movable, None);
    assert!(r
        .message
        .unwrap()
        .starts_with("Infiltration has no release to move this world to yet: "),);
    assert_eq!(ace_pack(dir), ACE);
}

/// With a maintainer's token, a world repository's newest release of all is read, a draft or a
/// pre-release among them, or the one a tag names, and its files' addresses are the releases
/// API's, which serve a draft's files to the token.
#[test]
fn with_a_token_a_worlds_newest_release_of_all_is_read_its_files_through_the_api() {
    let file = |tag: &str, id: u32| {
        serde_json::json!({
            "name": "manifest.json",
            "browser_download_url": format!("{DOWNLOADS}{tag}/manifest.json"),
            "url": format!("https://api.github.com/repos/{REPO}/releases/assets/{id}"),
            "digest": "sha256:00",
        })
    };
    let list = serde_json::to_vec(&serde_json::json!([
        {"tag_name": "v0.2.0", "draft": true, "prerelease": false, "body": "Next.", "assets": [file("untagged-9", 9)]},
        {"tag_name": "main-build", "draft": false, "prerelease": false, "assets": []},
        {"tag_name": "v0.1.3", "draft": false, "prerelease": true, "assets": [file("v0.1.3", 3)]},
        {"tag_name": "v0.1.2", "draft": false, "prerelease": false, "assets": [file("v0.1.2", 2)]},
    ]))
    .unwrap();
    let newest = answer(&drafts_release(&list, None).unwrap()).unwrap();
    assert_eq!(newest.tag, "v0.2.0");
    assert_eq!(newest.notes, "Next.");
    assert_eq!(
        newest.manifest,
        format!("https://api.github.com/repos/{REPO}/releases/assets/9")
    );
    assert_eq!(newest.digest.as_deref(), Some("00"));
    let named = answer(&drafts_release(&list, Some("v0.1.3")).unwrap()).unwrap();
    assert_eq!(named.tag, "v0.1.3");
    assert_eq!(
        named.manifest,
        format!("https://api.github.com/repos/{REPO}/releases/assets/3")
    );
    assert!(drafts_release(&list, Some("v9.9.9")).is_err_and(|e| e.contains("v9.9.9")));
    assert!(drafts_release(b"[]", None).is_err());
    assert!(drafts_release(br#"{"message":"Bad credentials"}"#, None).is_err());
}

/// A layer's pack is fetched into a folder of its own beside the world, emptied of whatever an
/// earlier fetch left there, so the world's own import tool, whatever its version, never hands back
/// a pack it cached under the layer's dataset id that a later release replaced.
#[test]
fn a_pack_is_fetched_into_an_empty_folder_of_its_own() {
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path().join("world.pack.new");
    let left = temp.path().join("pack-fetch");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(
        left.join("empyrean-world-newdereth-d34b.pack"),
        b"v0.1.2's pack",
    )
    .unwrap();
    let folder = fresh_fetch_folder(&out).unwrap();
    assert_eq!(folder, left);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0, "emptied");
    let line = line_of("newdereth").unwrap();
    let to = Served {
        world: "empyrean-world-newdereth".into(),
        release: "v0.1.3".into(),
        layer: "2026-12-emergence".into(),
        dataset_id: "d34b".into(),
        digest: None,
        pack_sha256: Some("4750".into()),
        land: None,
        version: None,
        restore: None,
    };
    let args = pack_arguments(line, &to, &out, &folder);
    let at = args.iter().position(|a| a == "--dir").expect("--dir");
    assert_eq!(args[at + 1], folder.as_os_str());
    assert_eq!(args.last().unwrap(), out.as_os_str());
}

/// While a folder of releases is followed in place of GitHub's, a host is told so, in one line
/// naming the folder and the variable; with none, nothing is said.
#[test]
fn a_folder_of_releases_followed_in_place_of_githubs_is_said() {
    let folder = Path::new("releases-tried-out");
    assert_eq!(
        releases_from(Some(folder)).as_deref(),
        Some(
            "World releases are read from releases-tried-out (DERETH_WORLD_RELEASES), not GitHub."
        )
    );
    assert_eq!(releases_from(None), None);
}

/// The stand-in's fetch, with a world's month built as `built` says (marked as the launcher marks
/// one), counting the builds.
struct Restoring<'a> {
    fetch: Fetch<'a>,
    built: crate::release_restore::Built,
    builds: RefCell<usize>,
}

impl Fetcher for Restoring<'_> {
    fn pack(&self, line: &Line, to: &Served, out: &Path) -> Result<(), String> {
        self.fetch.pack(line, to, out)
    }

    fn build(&self, line: &Line, to: &Served, out: &Path) -> Result<(), String> {
        self.fetch.build(line, to, out)
    }

    fn restore(&self, restore: &release::Restore) -> Result<crate::release_restore::Built, String> {
        assert_eq!(restore.digest, self.built.digest);
        *self.builds.borrow_mut() += 1;
        std::fs::create_dir_all(&self.built.folder).unwrap();
        std::fs::write(
            self.built.folder.join(crate::release_restore::MARKER),
            serde_json::to_string(&self.built).unwrap(),
        )
        .unwrap();
        Ok(self.built.clone())
    }
}

/// `manifest`'s text with its written layer's month restored by the recipe named `digest`.
fn with_restore_of(text: &str, digest: &str) -> String {
    let mut v: serde_json::Value = serde_json::from_str(text).unwrap();
    v["layers"][1]["restore"] = serde_json::json!({
        "digest": digest,
        "recipe": { "cell": { "base": 1593, "steps": [{ "adds": "cell-2000-02-29" }] } },
    });
    v.to_string()
}

/// A release whose layer comes to be restored, its world the same: its month is built as the
/// update downloads, and as it goes in the world plays it, over the base pair's folder, and is not
/// held for playing an overlay. A later release with no restore takes the overlay away.
#[test]
fn a_release_that_restores_the_month_builds_it_and_the_world_plays_it() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    let month = dir.join("library").join("restores").join("r1");
    let base_pair = dir.join("library").join("infiltration");
    let fetch = Restoring {
        fetch: Fetch {
            stand: &stand,
            fail: false,
            land: false,
        },
        built: crate::release_restore::Built {
            digest: "r1".into(),
            folder: month.clone(),
            dats: base_pair.clone(),
            without: false,
        },
        builds: RefCell::new(0),
    };
    stand.publish(
        "v0.2.0",
        "- The month is restored.",
        &with_restore_of(&manifest("v0.2.0", "d2", ("v0.1.0", OLD), None), "r1"),
        &[],
    );
    let before = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
    check(dir, &stand, &fetch, true, None, 1_800_000_000).unwrap();
    let pending = record(dir).pending.expect("an update");
    assert!(pending.restore_changed && pending.land_only, "{pending:?}");
    assert_eq!(pending.restore.as_ref().map(|b| &b.folder), Some(&month));
    assert_eq!(*fetch.builds.borrow(), 1);
    assert!(stand.downloads().is_empty(), "the world is the one served");
    apply_pending_with(dir, None).unwrap();
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
    let plays = host_config::plays(&text, dir);
    assert_eq!(
        plays.dat_overlay.as_deref(),
        Some(month.to_string_lossy().as_ref())
    );
    assert!(plays.month_files, "a month the launcher built");
    assert!(!plays.data_set, "and no New Dereth data set");
    assert_eq!(hold_of(&text, dir), None);
    assert!(text.contains(&*base_pair.to_string_lossy()), "{text}");
    assert_eq!(
        record(dir).served.and_then(|s| s.restore).as_deref(),
        Some("r1")
    );
    assert_eq!(pack(dir), OLD);
    // Undo, though the world database is the same: the data files alone go back.
    assert_eq!(view(dir).unwrap().undo.as_deref(), Some("v0.1.0"));
    let restored = text;
    assert_eq!(rollback(dir).unwrap(), "v0.1.0");
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
    assert_eq!(files(&text), files(&before));
    assert_eq!(pack(dir), OLD);
    assert_eq!(record(dir).served.and_then(|s| s.restore), None);
    assert!(rollback(dir).is_err(), "nothing more to undo");
    // Taken again, it plays the month as before.
    check(dir, &stand, &fetch, true, Some("v0.2.0"), 1_800_000_050).unwrap();
    apply_pending_with(dir, None).unwrap();
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
    assert_eq!(files(&text), files(&restored));
    let builds = *fetch.builds.borrow();
    // A release with no restore: the world plays the base pair alone again.
    stand.publish(
        "v0.3.0",
        "- No longer restored.",
        &manifest("v0.3.0", "d3", ("v0.1.0", OLD), None),
        &[],
    );
    check(dir, &stand, &fetch, true, None, 1_800_000_100).unwrap();
    apply_pending_with(dir, None).unwrap();
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
    assert_eq!(host_config::plays(&text, dir).dat_overlay, None);
    assert_eq!(record(dir).served.and_then(|s| s.restore), None);
    assert_eq!(*fetch.builds.borrow(), builds, "no month to build");
    // Undo puts the month back.
    assert_eq!(rollback(dir).unwrap(), "v0.2.0");
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
    assert_eq!(files(&text), files(&restored));
}

/// A world on a month its release's restore built starts, and is played and saved, with that month's
/// data files; another era leaves them, and the world then serves none.
#[test]
fn a_world_on_a_restored_month_keeps_its_data_files_until_its_era_changes() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let classic = dir.join("classic");
    dereth_launch::testing::write_classic_set(&classic, 2112, 1593);
    let month = dir.join("restores").join("r1");
    std::fs::create_dir_all(&month).unwrap();
    let built = crate::release_restore::Built {
        digest: "r1".into(),
        folder: month.clone(),
        dats: classic.clone(),
        without: false,
    };
    std::fs::write(
        month.join(crate::release_restore::MARKER),
        serde_json::to_string(&built).unwrap(),
    )
    .unwrap();
    let settings = host_config::Settings {
        era: "infiltration".into(),
        dats: classic,
        ..Default::default()
    };
    let text = format!(
        "{}\n[dat_overlay]\npath = '{}'\n",
        settings.update_config("").unwrap(),
        month.display()
    );
    std::fs::write(dir.join("empyrean.toml"), &text).unwrap();
    let served = |text: &str| host_config::plays(text, dir).month_files;
    assert!(served(&text));
    let started = host_config::with_data_set(&text, dir, None).unwrap();
    assert!(served(&started), "{started}");
    assert!(crate::host_publication::selected(dir).unwrap().is_none());
    let to = |era: &str, name: &str| host_config::Settings {
        era: era.into(),
        name: name.into(),
        ..settings.clone()
    };
    let saved = |next| host_config::save_over(&text, dir, &next).unwrap();
    assert!(served(&saved(to("infiltration", "Renamed"))));
    assert!(!served(&saved(to("launch", "Renamed"))));
    let record_of = |restore: Option<&str>| Record {
        served: Some(Served {
            layer: "2005-02-infiltration".into(),
            restore: restore.map(Into::into),
            ..Served::default()
        }),
        ..Record::default()
    };
    save(dir, &record_of(Some("r1"))).unwrap();
    without_month_files(dir).unwrap();
    assert_eq!(record(dir), record_of(None));
}

/// The data files the configuration `text` plays.
fn files(text: &str) -> DataFiles {
    DataFiles::of(&parsed(text).unwrap())
}

/// An update that brings a new world and a new month undoes both; a month that is gone stops the
/// undo before anything changes.
#[test]
fn undo_puts_the_world_database_and_the_data_files_back_together() {
    let stand = Stand::default();
    let temp = world(&stand, "");
    let dir = temp.path();
    let fetch = |digest: &str| Restoring {
        fetch: Fetch {
            stand: &stand,
            fail: false,
            land: false,
        },
        built: crate::release_restore::Built {
            digest: digest.into(),
            folder: dir.join("library").join("restores").join(digest),
            dats: dir.join("library").join("infiltration"),
            without: false,
        },
        builds: RefCell::new(0),
    };
    let text = || std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
    for (tag, digest, month, bytes) in [("v0.2.0", "d2", "r1", OLD), ("v0.3.0", "d3", "r2", NEW)] {
        stand.publish(
            tag,
            "- The month.",
            &with_restore_of(&manifest(tag, digest, (tag, bytes), None), month),
            &[("2026-12-emergence.pack", bytes)],
        );
        check(dir, &stand, &fetch(month), true, None, 1_800_000_000).unwrap();
        apply_pending_with(dir, None).unwrap();
        assert_eq!(
            files(&text()).overlay.map(PathBuf::from),
            Some(fetch(month).built.folder)
        );
    }
    assert_eq!(pack(dir), NEW);
    let newer = text();
    let first = fetch("r1").built.folder;
    let aside = first.with_extension("aside");
    std::fs::rename(&first, &aside).unwrap();
    assert!(rollback(dir).unwrap_err().contains("are gone"));
    assert_eq!((pack(dir).as_slice(), text()), (NEW, newer));
    std::fs::rename(&aside, &first).unwrap();
    assert_eq!(rollback(dir).unwrap(), "v0.2.0");
    assert_eq!(pack(dir), OLD);
    assert_eq!(files(&text()).overlay.map(PathBuf::from), Some(first));
}
