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
        assert_eq!(repository, REPO);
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
        text.replace("newdereth\"\n", "eor\"\n"),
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
