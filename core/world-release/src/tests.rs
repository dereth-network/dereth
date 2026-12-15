//! Behaviour: none (tooling: a host reading a world repository's newest release and choosing what to do).

use super::*;

/// A manifest of `test-world` at `release`, its one written layer `layer` with `digest` and its
/// pack's SHA-256 (none: no release packs it), needing `min` Empyrean, and the land's digest.
fn manifest(
    release: &str,
    layer: &str,
    digest: &str,
    pack: Option<&str>,
    min: Option<&str>,
    land: Option<&str>,
) -> Manifest {
    let pack = pack.map(|sha| {
        let mut p = serde_json::json!({
            "release": release, "asset": format!("{layer}.pack"), "sha256": sha, "size": 4,
            "sql": [format!("{layer}.world.sql"), format!("{layer}.empyrean.sql")],
        });
        if let Some(min) = min {
            p["min_empyrean"] = min.into();
        }
        p
    });
    let text = serde_json::json!({
        "format": 2,
        "world": "test-world",
        "release": release,
        "version": release.trim_start_matches('v'),
        "previous": null,
        "format_version": 1,
        "builder": null,
        "land": land.map(|d| serde_json::json!({ "digest": d, "content_sha256": null, "generation": null })),
        "layers": [
            { "id": "base", "dataset_id": "00", "era": "newdereth", "written": false,
              "digest": "d0", "version": "0.1.0", "pack": null },
            { "id": layer, "dataset_id": format!("ds-{}", pack.as_ref().map_or("none", |p| p["sha256"].as_str().unwrap_or(""))),
              "era": "newdereth", "written": true, "digest": digest,
              "version": release.trim_start_matches('v'), "pack": pack },
        ],
    })
    .to_string();
    Manifest::parse(&text).expect("a manifest")
}

fn host<'a>(served: &'a Served, empyrean: &'a str, hold: Option<Hold>) -> Host<'a> {
    Host {
        served,
        wanted: "",
        server: Server::Empyrean(empyrean),
        hold,
    }
}

/// A Yalain world database release's manifest: one layer, `base`, whose pack is the release's
/// archive with SHA-256 `sha`, needing `min` Yalain.
fn archive_manifest(release: &str, sha: &str, min: Option<&str>) -> Manifest {
    let mut pack = serde_json::json!({
        "release": release, "asset": format!("yalain-world-{release}.zip"), "sha256": sha,
        "size": 23_455_540,
    });
    if let Some(min) = min {
        pack["min_yalain"] = min.into();
    }
    let text = serde_json::json!({
        "format": 2,
        "world": "yalain-world",
        "release": release,
        "version": release.trim_start_matches('v'),
        "previous": null,
        "format_version": 1,
        "builder": null,
        "land": null,
        "layers": [
            { "id": "base", "dataset_id": &sha[..sha.len().min(32)], "era": "eor", "written": true,
              "digest": format!("digest-{sha}"), "version": release.trim_start_matches('v'),
              "pack": pack },
        ],
    })
    .to_string();
    Manifest::parse(&text).expect("a manifest")
}

fn yalain<'a>(served: &'a Served, version: &'a str) -> Host<'a> {
    Host {
        served,
        wanted: "",
        server: Server::Yalain(version),
        hold: None,
    }
}

/// The serving record of `m`'s newest written layer.
fn serving(m: &Manifest) -> Served {
    Served::of(m, m.layer("").unwrap())
}

#[test]
fn a_manifest_reads_with_and_without_the_fields_added_within_its_format() {
    let m = manifest(
        "v0.2.0",
        "2026-12-emergence",
        "d1",
        Some("AA"),
        Some("0.3.20"),
        Some("l1"),
    );
    let layer = m.layer("").unwrap();
    assert_eq!(layer.id, "2026-12-emergence");
    let pack = layer.pack.as_ref().unwrap();
    assert_eq!(pack.sha256, "aa", "a pack's SHA-256 reads in lowercase");
    assert_eq!(pack.min_empyrean.as_deref(), Some("0.3.20"));
    assert_eq!(m.land.as_ref().map(|l| l.digest.as_str()), Some("l1"));
    assert_eq!(m.land.as_ref().and_then(|l| l.recipe.clone()), None);
    assert_eq!(m.changed_in(layer), "v0.2.0");
    // A land whose release carries its recipe names the file and its SHA-256, read in lowercase.
    let carried = Manifest::parse(
        r#"{"format":2,"world":"w","release":"v0.1.1","layers":[],
            "land":{"digest":"l1","recipe":{"asset":"land-recipe.json","sha256":"CC"}}}"#,
    )
    .unwrap();
    assert_eq!(
        carried.land.and_then(|l| l.recipe),
        Some(crate::RecipeAsset {
            asset: "land-recipe.json".into(),
            sha256: "cc".into()
        })
    );
    let old = r#"{"format":2,"world":"w","release":"v0.1.0","layers":[
        {"id":"base","dataset_id":"00","era":"eor","written":true,
         "pack":{"release":"v0.1.0","asset":"base.pack","sha256":"bb","size":1,"sql":[]}}]}"#;
    let old = Manifest::parse(old).unwrap();
    assert_eq!(old.layers[0].digest, None);
    assert_eq!(old.layers[0].pack.as_ref().unwrap().world_sql, None);
    // A pack's world SQL zipped, in a later release than the pack's, read in lowercase.
    let zipped = Manifest::parse(
        r#"{"format":2,"world":"w","release":"v0.1.1","layers":[
        {"id":"base","dataset_id":"00","era":"eor","written":true,
         "pack":{"release":"v0.1.0","asset":"base.pack","sha256":"bb","size":1,"sql":[],
                 "world_sql":{"release":"v0.1.1","asset":"base.world.sql.zip","sha256":"DD","size":7}}}]}"#,
    )
    .unwrap();
    assert_eq!(
        zipped.layers[0].pack.as_ref().unwrap().world_sql,
        Some(Box::new(crate::WorldSql {
            release: "v0.1.1".into(),
            asset: "base.world.sql.zip".into(),
            sha256: "dd".into(),
            size: 7
        }))
    );
    assert_eq!(old.changed_in(&old.layers[0]), "v0.1.0");
    assert!(Manifest::parse(r#"{"format":1,"world":"w","release":"v1.0.0","layers":[]}"#).is_err());
    assert!(m.layer("2027-01-nothing").is_err());
}

#[test]
fn a_layer_served_as_the_newest_release_has_it_asks_nothing() {
    let m = manifest(
        "v0.1.0",
        "2026-12-emergence",
        "d1",
        Some("aa"),
        None,
        Some("l1"),
    );
    let served = serving(&m);
    assert_eq!(step(&m, &host(&served, "0.3.19", None)), Ok(Step::Current));
}

#[test]
fn a_digest_that_moved_without_a_new_pack_is_recorded_and_nothing_swapped() {
    let was = manifest(
        "v0.1.0",
        "2026-12-emergence",
        "d1",
        Some("aa"),
        None,
        Some("l1"),
    );
    let served = serving(&was);
    let now = manifest(
        "v0.1.1",
        "2026-12-emergence",
        "d2",
        Some("aa"),
        None,
        Some("l1"),
    );
    let Ok(Step::Record(to)) = step(&now, &host(&served, "0.3.19", None)) else {
        panic!("recorded");
    };
    assert_eq!(to.release, "v0.1.1");
    assert_eq!(to.digest.as_deref(), Some("d2"));
    assert_eq!(to.pack_sha256.as_deref(), Some("aa"));
}

#[test]
fn a_changed_pack_is_swapped_in_and_a_changed_land_says_so() {
    let was = manifest(
        "v0.1.0",
        "2026-12-emergence",
        "d1",
        Some("aa"),
        None,
        Some("l1"),
    );
    let served = serving(&was);
    let now = manifest(
        "v0.2.0",
        "2026-12-emergence",
        "d2",
        Some("bb"),
        None,
        Some("l1"),
    );
    let Ok(Step::Swap(swap)) = step(&now, &host(&served, "0.3.19", None)) else {
        panic!("swapped");
    };
    assert!(matches!(&swap.fetch, Some(Fetch::Pack(p)) if p.sha256 == "bb"));
    assert!(!swap.land);
    assert_eq!(swap.to.release, "v0.2.0");
    // Only the land's recipe changed: the world is the one served, and the land is built again.
    let land = manifest(
        "v0.1.1",
        "2026-12-emergence",
        "d1",
        Some("aa"),
        None,
        Some("l2"),
    );
    let Ok(Step::Swap(swap)) = step(&land, &host(&served, "0.3.19", None)) else {
        panic!("swapped");
    };
    assert_eq!(swap.fetch, None);
    assert!(swap.land);
}

#[test]
fn a_layer_no_release_packs_is_built_when_its_world_changed() {
    let was = manifest("v0.1.0", "2026-12-emergence", "d1", None, None, None);
    let served = serving(&was);
    let mut now = was.clone();
    now.release = "v0.1.1".into();
    now.layers[1].digest = Some("d2".into());
    assert!(matches!(
        step(&now, &host(&served, "0.3.19", None)),
        Ok(Step::Record(_))
    ));
    now.layers[1].dataset_id = "ds-other".into();
    let Ok(Step::Swap(swap)) = step(&now, &host(&served, "0.3.19", None)) else {
        panic!("swapped");
    };
    assert_eq!(swap.fetch, Some(Fetch::Build));
}

#[test]
fn a_held_world_is_never_swapped() {
    let was = manifest("v0.1.0", "2026-12-emergence", "d1", Some("aa"), None, None);
    let served = serving(&was);
    let now = manifest("v0.2.0", "2026-12-emergence", "d2", Some("bb"), None, None);
    for hold in [Hold::HostEdits, Hold::OwnWorld] {
        assert_eq!(
            step(&now, &host(&served, "0.3.19", Some(hold))),
            Ok(Step::Held(hold))
        );
        assert!(hold.words("New Dereth").contains("not put in"));
    }
}

#[test]
fn a_pack_that_needs_a_newer_empyrean_waits_for_the_servers_update() {
    let was = manifest("v0.1.0", "2026-12-emergence", "d1", Some("aa"), None, None);
    let served = serving(&was);
    let now = manifest(
        "v0.2.0",
        "2026-12-emergence",
        "d2",
        Some("bb"),
        Some("0.4.0"),
        None,
    );
    assert_eq!(
        step(&now, &host(&served, "0.3.19", None)),
        Ok(Step::WaitsForServer {
            release: "v0.2.0".into(),
            needs: "0.4.0".into()
        })
    );
    assert!(matches!(
        step(&now, &host(&served, "0.4.0", None)),
        Ok(Step::Swap(_))
    ));
    // A minimum on a pack the host already serves holds nothing back.
    let text = manifest(
        "v0.2.1",
        "2026-12-emergence",
        "d3",
        Some("aa"),
        Some("9.0.0"),
        None,
    );
    assert!(matches!(
        step(&text, &host(&served, "0.3.19", None)),
        Ok(Step::Record(_))
    ));
}

#[test]
fn a_pre_release_minimum_or_server_is_read_and_sorts_before_its_release() {
    let was = manifest("v0.1.0", "2026-12-emergence", "d1", Some("aa"), None, None);
    let served = serving(&was);
    let built = |min: &str| {
        manifest(
            "v0.2.0",
            "2026-12-emergence",
            "d2",
            Some("bb"),
            Some(min),
            None,
        )
    };
    let swaps = |now: &Manifest, empyrean: &str| {
        matches!(step(now, &host(&served, empyrean, None)), Ok(Step::Swap(_)))
    };
    // A pack made by a pre-release's import tool goes on that pre-release, a later one and the
    // release itself; an older release waits.
    let dev = built("0.4.0-dev");
    for empyrean in ["0.4.0-dev", "0.4.0-rc.1", "0.4.0", "0.4.1"] {
        assert!(swaps(&dev, empyrean), "{empyrean}");
    }
    assert_eq!(
        step(&dev, &host(&served, "0.3.20", None)),
        Ok(Step::WaitsForServer {
            release: "v0.2.0".into(),
            needs: "0.4.0-dev".into()
        })
    );
    // A server on a pre-release of the release a pack needs is still older than it.
    let release = built("0.4.0");
    for empyrean in ["0.4.0-dev", "0.4.0-rc.2"] {
        assert!(!swaps(&release, empyrean), "{empyrean}");
    }
    assert!(swaps(&release, "0.4.0"));
    assert!(step(&built("0.4.0-"), &host(&served, "0.4.0", None)).is_err());

    let v = |s: &str| ServerVersion::parse(s).unwrap_or_else(|| panic!("{s} reads"));
    let ordered = [
        "0.3.20",
        "0.4.0-1",
        "0.4.0-dev",
        "0.4.0-rc.1",
        "0.4.0-rc.1.1",
        "0.4.0-rc.2",
        "0.4.0-rc.10",
        "0.4.0",
        "v0.4.1",
    ];
    for pair in ordered.windows(2) {
        assert!(v(pair[0]) < v(pair[1]), "{} < {}", pair[0], pair[1]);
    }
    for bad in ["0.4.0-", "0.4.0-rc..1", "0.4.0-rc_1", "0.4", "0.4.0.1-dev"] {
        assert_eq!(ServerVersion::parse(bad), None, "{bad}");
    }
}

#[test]
fn a_record_made_before_its_manifest_was_read_compares_by_dataset() {
    let now = manifest(
        "v0.1.0",
        "2026-12-emergence",
        "d1",
        Some("aa"),
        None,
        Some("l1"),
    );
    let seeded = Served {
        world: "test-world".into(),
        release: "v0.1.0".into(),
        layer: "2026-12-emergence".into(),
        dataset_id: now.layers[1].dataset_id.clone(),
        ..Served::default()
    };
    let Ok(Step::Record(to)) = step(&now, &host(&seeded, "0.3.19", None)) else {
        panic!("recorded");
    };
    assert_eq!(to, serving(&now));
}

#[test]
fn a_manifest_of_another_world_is_refused() {
    let m = manifest("v0.1.0", "2026-12-emergence", "d1", Some("aa"), None, None);
    let mut served = serving(&m);
    served.world = "another-world".into();
    assert!(step(&m, &host(&served, "0.3.19", None)).is_err());
}

#[test]
fn versions_read_with_or_without_their_v() {
    assert_eq!(version("v0.3.19"), Some((0, 3, 19)));
    assert_eq!(version("1.2.3"), Some((1, 2, 3)));
    assert_eq!(version("1.2"), None);
    assert_eq!(version("1.2.3.4"), None);
    assert_eq!(version("1.x.3"), None);
}

#[test]
fn a_world_released_as_one_archive_reads_its_minimum_yalain_with_or_without_it() {
    let m = archive_manifest("v0.46.0", "AB12", Some("0.10.0"));
    let layer = m.layer("").unwrap();
    assert_eq!(layer.id, "base");
    let pack = layer.pack.as_ref().unwrap();
    assert_eq!(pack.asset, "yalain-world-v0.46.0.zip");
    assert_eq!(pack.sha256, "ab12");
    assert_eq!(pack.min_yalain.as_deref(), Some("0.10.0"));
    assert_eq!(pack.min_empyrean, None);
    assert_eq!(Server::Yalain("0.9.2").least(pack), Some("0.10.0"));
    assert_eq!(Server::Empyrean("0.9.2").least(pack), None);
    // Before releases named one, and in an Empyrean world's manifest, there is none.
    let m = archive_manifest("v0.45.0", "cd34", None);
    assert_eq!(m.layers[0].pack.as_ref().unwrap().min_yalain, None);
    let empyrean = manifest(
        "v0.2.0",
        "2026-12-emergence",
        "d1",
        Some("aa"),
        Some("0.3.20"),
        None,
    );
    let pack = empyrean.layer("").unwrap().pack.as_ref().unwrap();
    assert_eq!(pack.min_yalain, None);
    assert_eq!(Server::Yalain("0.1.0").least(pack), None);
    assert_eq!(Server::Empyrean("0.1.0").least(pack), Some("0.3.20"));
}

#[test]
fn an_archive_that_needs_a_newer_yalain_waits_for_the_servers_update() {
    let was = archive_manifest("v0.45.0", "aa", None);
    let served = serving(&was);
    let now = archive_manifest("v0.46.0", "bb", Some("0.10.0"));
    assert_eq!(
        step(&now, &yalain(&served, "0.9.2")),
        Ok(Step::WaitsForServer {
            release: "v0.46.0".into(),
            needs: "0.10.0".into()
        })
    );
    for version in ["0.10.0", "0.10.1", "1.0.0"] {
        let Ok(Step::Swap(swap)) = step(&now, &yalain(&served, version)) else {
            panic!("swapped on {version}");
        };
        assert!(matches!(&swap.fetch, Some(Fetch::Pack(p)) if p.sha256 == "bb"));
        assert_eq!(swap.to.release, "v0.46.0");
    }
    // A Yalain whose version doesn't read is taken for one too old.
    assert!(matches!(
        step(&now, &yalain(&served, "")),
        Ok(Step::WaitsForServer { .. })
    ));
    // Only the host's own server's minimum counts.
    assert!(matches!(
        step(&now, &host(&served, "0.1.0", None)),
        Ok(Step::Swap(_))
    ));
    let mut empyrean_only = now.clone();
    let pack = empyrean_only.layers[0].pack.as_mut().unwrap();
    pack.min_yalain = None;
    pack.min_empyrean = Some("9.0.0".into());
    assert!(matches!(
        step(&empyrean_only, &yalain(&served, "0.9.2")),
        Ok(Step::Swap(_))
    ));
    // A minimum that isn't a version is refused, naming the server.
    let bad = archive_manifest("v0.46.0", "bb", Some("0.10"));
    let e = step(&bad, &yalain(&served, "0.9.2")).unwrap_err();
    assert!(e.contains("minimum Yalain"), "{e}");
}

#[test]
fn a_server_is_named_by_its_game_and_says_what_it_is_too_old_for() {
    let m = archive_manifest("v0.46.0", "bb", Some("0.10.0-rc.1"));
    let pack = m.layers[0].pack.as_ref().unwrap();
    assert_eq!(Server::Yalain("0.9.2").name(), "Yalain");
    assert_eq!(Server::Empyrean("0.9.2").name(), "Empyrean");
    assert_eq!(Server::Yalain("0.9.2").version(), "0.9.2");
    assert_eq!(
        Server::Yalain("0.9.2").too_old_for(pack),
        Ok(Some("0.10.0-rc.1"))
    );
    assert_eq!(
        Server::Yalain("0.10.0-dev").too_old_for(pack),
        Ok(Some("0.10.0-rc.1"))
    );
    assert_eq!(Server::Yalain("0.10.0-rc.1").too_old_for(pack), Ok(None));
    assert_eq!(Server::Yalain("0.10.0").too_old_for(pack), Ok(None));
    assert_eq!(Server::Empyrean("0.1.0").too_old_for(pack), Ok(None));
}

/// `m` with its written layer's month restored by the recipe named `digest`.
fn restored(mut m: Manifest, digest: &str) -> Manifest {
    m.layers[1].restore = Some(Restore {
        digest: digest.into(),
        recipe: serde_json::json!({ "cell": { "base": 1593, "steps": [{ "adds": "cell-2000-02-29" }] } }),
    });
    m
}

/// A layer's restore is read from its manifest, and a restore added, changed or taken away is a
/// swap that says so and carries the new recipe; the same restore is no change.
#[test]
fn a_restore_that_changes_is_a_swap_and_the_same_one_is_none() {
    let text = serde_json::json!({
        "format": 2, "world": "test-world", "release": "v0.1.0", "version": "0.1.0",
        "layers": [{ "id": "base", "dataset_id": "00", "era": "launch", "written": true,
            "digest": "d0", "pack": null,
            "restore": { "digest": "ABC", "recipe": { "portal": { "base": 2112, "steps": [{ "whole": "portal-1999-10-09", "removes": false }] } } } }],
    })
    .to_string();
    let m = Manifest::parse(&text).expect("reads");
    let r = m.layers[0].restore.as_ref().expect("its restore");
    assert_eq!(r.digest, "abc");
    assert_eq!(r.recipe["portal"]["base"], 2112);
    assert_eq!(Served::of(&m, &m.layers[0]).restore.as_deref(), Some("abc"));

    let plain = manifest("v0.2.0", "layer", "d1", Some("aa"), None, None);
    let served = Served::of(&restored(plain.clone(), "r1"), &plain.layers[1]);
    let served = Served {
        restore: Some("r1".into()),
        ..served
    };
    // The same restore: nothing to swap.
    let same = restored(plain.clone(), "r1");
    assert!(matches!(
        step(&same, &host(&served, "9.9.9", None)).expect("a step"),
        Step::Current | Step::Record(_)
    ));
    // Another restore, or none: a swap of the month's files, the world the one served.
    for (newest, recipe) in [
        (restored(plain.clone(), "r2"), true),
        (plain.clone(), false),
    ] {
        let Step::Swap(s) = step(&newest, &host(&served, "9.9.9", None)).expect("a step") else {
            panic!("a swap");
        };
        assert!(s.restore && s.fetch.is_none() && !s.land, "{s:?}");
        assert_eq!(s.recipe.is_some(), recipe);
    }
}
