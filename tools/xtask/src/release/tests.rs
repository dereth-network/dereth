//! Behaviour: none (tooling: the release command's preconditions and its push commands).

use super::*;

fn clean(current: &str) -> RepoState {
    RepoState {
        branch: "main".to_owned(),
        uncommitted: Vec::new(),
        current: current.to_owned(),
        local_tags: vec!["empyrean-v0.0.9".to_owned()],
        remote_tags: Some(vec!["empyrean-v0.0.9".to_owned()]),
    }
}

/// A new version on a clean main is released, bumping the crates first.
#[test]
fn a_new_version_on_a_clean_main_is_bumped_and_tagged() {
    assert_eq!(
        preconditions("0.2.0", &clean("0.1.0")),
        Ok(Plan {
            bump: true,
            tag: "empyrean-v0.2.0".to_owned()
        })
    );
}

/// The version the crates already carry, never tagged, is released without a bump: the first
/// release of the version the tree was written at.
#[test]
fn the_carried_version_never_tagged_is_released_without_a_bump() {
    assert_eq!(
        preconditions("0.1.0", &clean("0.1.0")),
        Ok(Plan {
            bump: false,
            tag: "empyrean-v0.1.0".to_owned()
        })
    );
}

/// A tag that exists here or on the remote, an older version, another branch, uncommitted
/// changes and a version that is not three numbers are each refused, and every reason is given.
#[test]
fn every_unmet_precondition_is_refused_and_named() {
    let mut tagged = clean("0.1.0");
    tagged.local_tags.push("empyrean-v0.1.0".to_owned());
    let e = preconditions("0.1.0", &tagged).expect_err("tagged here");
    assert!(e.iter().any(|p| p.contains("already exists here")), "{e:?}");

    let mut remote = clean("0.1.0");
    remote.remote_tags = Some(vec!["empyrean-v0.1.0".to_owned()]);
    let e = preconditions("0.1.0", &remote).expect_err("tagged there");
    assert!(e.iter().any(|p| p.contains("on the remote")), "{e:?}");

    let e = preconditions("0.0.9", &clean("0.1.0")).expect_err("older");
    assert!(e.iter().any(|p| p.contains("older")), "{e:?}");

    let mut elsewhere = clean("0.1.0");
    elsewhere.branch = "empyrean-release".to_owned();
    elsewhere.uncommitted = vec![" M empyrean/README.md".to_owned()];
    let e = preconditions("0.2.0", &elsewhere).expect_err("two reasons");
    assert_eq!(e.len(), 2, "{e:?}");
    assert!(
        e[0].contains("`main`") && e[1].contains("empyrean/README.md"),
        "{e:?}"
    );

    assert!(
        preconditions("0.2.0-rc.1", &clean("0.1.0")).is_ok(),
        "a release candidate is a release"
    );
    for bad in ["0.2", "0.2.0+b", "v0.2.0"] {
        assert!(preconditions(bad, &clean("0.1.0")).is_err(), "{bad}");
    }
}

/// With no answer from the remote, the local tags still decide.
#[test]
fn without_the_remote_the_local_tags_still_decide() {
    let mut offline = clean("0.1.0");
    offline.remote_tags = None;
    assert!(preconditions("0.2.0", &offline).is_ok());
    offline.local_tags.push("empyrean-v0.2.0".to_owned());
    assert!(preconditions("0.2.0", &offline).is_err());
}

/// Tag names are read from both `git tag` and `git ls-remote` output, peeled or not.
#[test]
fn tag_names_are_read_from_local_and_remote_listings() {
    assert_eq!(
        tag_names("empyrean-v0.1.0\nempyrean-v0.2.0\n"),
        ["empyrean-v0.1.0", "empyrean-v0.2.0"]
    );
    assert_eq!(
        tag_names("abc\trefs/tags/empyrean-v0.1.0\ndef\trefs/tags/empyrean-v0.1.0^{}\n"),
        ["empyrean-v0.1.0", "empyrean-v0.1.0"]
    );
}

/// The push publishes main and the tag together, in one atomic push to the named remote.
#[test]
fn the_push_publishes_main_and_the_tag_in_one_atomic_push() {
    assert_eq!(
        push_command("forgejo", "empyrean-v0.2.0"),
        [
            "git",
            "push",
            "--atomic",
            "forgejo",
            "main",
            "empyrean-v0.2.0"
        ]
    );
}

/// An Empyrean release's upgrade fixture is kept under its numeric version, a pre-release under
/// the release it leads to, where the store's upgrade harness looks for it.
#[test]
fn the_upgrade_fixture_folder_is_named_by_the_numeric_version() {
    assert_eq!(
        upgrade_fixture_dir("0.1.1"),
        "empyrean/crates/store/tests/fixtures/upgrade/0.1.1"
    );
    assert_eq!(
        upgrade_fixture_dir("0.2.0-rc.1"),
        "empyrean/crates/store/tests/fixtures/upgrade/0.2.0"
    );
}

/// A pre-release leaves the product's highlights file's Unreleased section as it is, for the final
/// release to take; a final release stamps its own product's file and not the other's.
#[test]
fn a_final_release_stamps_its_own_highlights() {
    let ws = std::env::temp_dir().join(format!("xtask-stamp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(ws.join("dereth")).expect("scratch dir");
    std::fs::create_dir_all(ws.join("empyrean")).expect("scratch dir");
    let text = "# Changes\n\n## Unreleased\n\n- A thing\n";
    for product in [Product::Dereth, Product::Empyrean] {
        std::fs::write(changes_path(&ws, product), text).expect("write");
    }
    let read = |product| std::fs::read_to_string(changes_path(&ws, product)).expect("read");

    assert_eq!(
        stamp_changes(&ws, Product::Dereth, "0.2.0-rc.1", false, None),
        Ok(None)
    );
    assert_eq!(
        stamp_changes(&ws, Product::Empyrean, "0.2.0-rc.1", false, None),
        Ok(None)
    );
    assert_eq!(read(Product::Dereth), text);
    assert_eq!(read(Product::Empyrean), text);
    assert_eq!(
        stamp_changes(&ws, Product::Empyrean, "0.2.0", false, None),
        Ok(Some(notes::EMPYREAN_CHANGES.to_owned()))
    );
    assert_eq!(
        notes::section(&read(Product::Empyrean), "0.2.0").as_deref(),
        Some("- A thing")
    );
    assert_eq!(read(Product::Dereth), text);
    assert_eq!(
        stamp_changes(&ws, Product::Dereth, "0.2.0", false, None),
        Ok(Some(notes::CHANGES.to_owned()))
    );
    assert_eq!(
        notes::section(&read(Product::Dereth), "0.2.0").as_deref(),
        Some("- A thing")
    );
    let _ = std::fs::remove_dir_all(&ws);
}

/// Lyceum's release follows the same rules on its own tag: the version its crates carry, never
/// tagged, is released without a bump, and a new one is bumped first.
#[test]
fn a_lyceum_release_is_tagged_with_its_own_prefix() {
    let mut state = clean("0.1.0");
    state.local_tags = vec!["dereth-v0.1.0".to_owned()];
    state.remote_tags = Some(vec!["empyrean-v0.1.0".to_owned()]);
    assert_eq!(
        preconditions_for(Product::Lyceum, "0.1.0", &state),
        Ok(Plan {
            bump: false,
            tag: "lyceum-v0.1.0".to_owned()
        })
    );
    assert_eq!(
        preconditions_for(Product::Lyceum, "0.2.0", &state),
        Ok(Plan {
            bump: true,
            tag: "lyceum-v0.2.0".to_owned()
        })
    );
    state.local_tags.push("lyceum-v0.1.0".to_owned());
    assert!(preconditions_for(Product::Lyceum, "0.1.0", &state).is_err());
}

/// A Lyceum release needs highlights: its own section's, or the Unreleased section's that it
/// takes. An empty one, or none at all, is refused and says where to write them.
#[test]
fn a_lyceum_release_without_highlights_is_refused() {
    let file = notes::LYCEUM_CHANGES;
    let ready = "# Lyceum changes\n\n## Unreleased\n\n- A world builder\n";
    assert_eq!(check_highlights(file, ready, None, "0.1.0"), Ok(()));
    assert_eq!(check_highlights(file, ready, None, "0.1.0-rc.1"), Ok(()));
    let stamped = notes::stamp(ready, "0.1.0", "2026-10-19").expect("stamps");
    assert_eq!(check_highlights(file, &stamped, None, "0.1.0"), Ok(()));
    for empty in [
        "# Lyceum changes\n\n## Unreleased\n",
        "# Lyceum changes\n\n## Unreleased\n\n## 0.1.0 (2026-10-19)\n",
        "# Lyceum changes\n",
    ] {
        let e = check_highlights(file, empty, None, "0.1.0").expect_err(empty);
        assert!(e.contains(file) && e.contains("## Unreleased"), "{e}");
    }
}

/// A final Lyceum release stamps Lyceum's own highlights file, and a pre-release leaves it.
#[test]
fn a_final_lyceum_release_stamps_lyceum_changes() {
    let ws = std::env::temp_dir().join(format!("xtask-stamp-lyceum-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(ws.join("lyceum")).expect("scratch dir");
    let text = "# Lyceum changes\n\n## Unreleased\n\n- A world builder\n";
    std::fs::write(changes_path(&ws, Product::Lyceum), text).expect("write");
    let read = || std::fs::read_to_string(changes_path(&ws, Product::Lyceum)).expect("read");
    assert_eq!(
        stamp_changes(&ws, Product::Lyceum, "0.1.0-rc.1", false, None),
        Ok(None)
    );
    assert_eq!(read(), text);
    assert_eq!(
        stamp_changes(&ws, Product::Lyceum, "0.1.0", false, None),
        Ok(Some(notes::LYCEUM_CHANGES.to_owned()))
    );
    assert_eq!(
        notes::section(&read(), "0.1.0").as_deref(),
        Some("- A world builder")
    );
    assert_eq!(
        notes::section(&read(), notes::UNRELEASED).as_deref(),
        Some("")
    );
    let _ = std::fs::remove_dir_all(&ws);
}

/// A Lyceum release only of the crates it is built from, with nothing under Unreleased, says so in
/// its highlights: a pre-release's Unreleased section takes the line (and the file is committed), a
/// final release's section carries it; highlights someone wrote are kept as they are.
#[test]
fn a_release_only_of_the_crates_it_is_built_from_says_so_in_its_highlights() {
    let ws = std::env::temp_dir().join(format!("xtask-stamp-shared-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(ws.join("lyceum")).expect("scratch dir");
    let empty = "# Lyceum changes\n\n## Unreleased\n\n## 0.1.0 (2026-10-01)\n- A world builder\n";
    let path = changes_path(&ws, Product::Lyceum);
    std::fs::write(&path, empty).expect("write");
    let read = || std::fs::read_to_string(changes_path(&ws, Product::Lyceum)).expect("read");
    let line = format!("- {DEPENDENCY_ONLY}");
    assert_eq!(
        stamp_changes(&ws, Product::Lyceum, "0.1.1-rc.1", true, Some("0.1.0")),
        Ok(Some(notes::LYCEUM_CHANGES.to_owned()))
    );
    assert_eq!(
        notes::section(&read(), notes::UNRELEASED),
        Some(line.clone())
    );

    std::fs::write(&path, empty).expect("write");
    assert_eq!(
        stamp_changes(&ws, Product::Lyceum, "0.1.1", true, Some("0.1.0")),
        Ok(Some(notes::LYCEUM_CHANGES.to_owned()))
    );
    assert_eq!(notes::section(&read(), "0.1.1"), Some(line));
    assert_eq!(
        notes::section(&read(), notes::UNRELEASED).as_deref(),
        Some("")
    );

    let written = "# Lyceum changes\n\n## Unreleased\n- A start screen\n";
    std::fs::write(&path, written).expect("write");
    stamp_changes(&ws, Product::Lyceum, "0.1.1", true, Some("0.1.0")).expect("stamped");
    assert_eq!(
        notes::section(&read(), "0.1.1").as_deref(),
        Some("- A start screen")
    );
    let _ = std::fs::remove_dir_all(&ws);
}

/// `cargo xtask release lyceum`, and `ship` cutting a Lyceum release in its own process, name the
/// product the same way.
#[test]
fn lyceum_is_released_by_its_command_name() {
    assert_eq!(
        Releasable::from_command_name("lyceum"),
        Some(Releasable::Product(Product::Lyceum))
    );
    assert!(USAGE.contains("lyceum"), "{USAGE}");
}

/// Asheron's Call 2's three products are released on tags of their own, need highlights as
/// Lyceum's do, stamp their own change logs, and are named on the command line by their names.
#[test]
fn each_of_asheron_s_call_2_s_products_is_released_on_its_own_tag_with_its_own_highlights() {
    for (product, file) in [
        (Product::Auberean, notes::AUBEREAN_CHANGES),
        (Product::Yalain, notes::YALAIN_CHANGES),
        (Product::Athenaeum, notes::ATHENAEUM_CHANGES),
    ] {
        let name = product.command_name();
        let mut state = clean("0.1.0");
        state.local_tags = vec!["lyceum-v0.1.0".to_owned(), "dereth-v0.1.0".to_owned()];
        assert_eq!(
            preconditions_for(product, "0.1.0", &state),
            Ok(Plan {
                bump: false,
                tag: format!("{name}-v0.1.0")
            })
        );
        state.remote_tags = Some(vec![format!("{name}-v0.1.0")]);
        assert!(preconditions_for(product, "0.1.0", &state).is_err());
        assert!(needs_highlights(product));
        assert_eq!(notes::changes_file(product), file);
        assert!(file.starts_with(&format!("{name}/")), "{file}");
        let e = check_highlights(file, "# Changes\n\n## Unreleased\n", None, "0.1.0")
            .expect_err("none");
        assert!(e.contains(file), "{e}");
        assert_eq!(
            Releasable::from_command_name(name),
            Some(Releasable::Product(product))
        );
        assert!(USAGE.contains(name), "{USAGE}");
        assert_eq!(locks(product), [("", "Cargo.lock")]);
    }
    assert!(!needs_highlights(Product::Dereth) && !needs_highlights(Product::Empyrean));
}

/// A game's release needs the launcher version in the tree released first, and the launcher
/// unchanged since then: both refusals say what to cut.
#[test]
fn a_games_release_is_refused_until_the_launcher_it_holds_is_released() {
    let tag = "launcher-v0.5.0";
    let why = launcher_refusal(tag, false, &[]).expect("no tag");
    assert!(why.contains("cargo xtask release launcher 0.5.0"), "{why}");
    let changed = ["launcher/src/main.rs".to_owned()];
    let why = launcher_refusal(tag, true, &changed).expect("changed");
    assert!(why.contains("launcher/src/main.rs"), "{why}");
    assert!(why.contains("cargo xtask release launcher"), "{why}");
    assert_eq!(launcher_refusal(tag, true, &[]), None);
    // The tree's version before its first release, which `ship` makes 0.5.0.
    let why = launcher_refusal("launcher-v0.5.0-rc.0", false, &[]).expect("no tag");
    assert!(why.contains("cargo xtask release launcher 0.5.0`"), "{why}");
}

/// A product's test kit is its tests too: a release whose only change of its own is a row in its
/// behavior registry is one from the crates it is built from, as Auberean 0.1.13's was.
#[test]
fn a_change_to_a_products_test_kit_alone_is_not_its_own() {
    let files = |f: &[&str]| f.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let auberean = own_folder(Product::Auberean).expect("Auberean has one");
    assert!(!changes_its_own(
        auberean,
        &files(&["auberean/testkit/src/behaviours/server.rs"])
    ));
    assert!(changes_its_own(
        auberean,
        &files(&[
            "auberean/testkit/src/behaviours/server.rs",
            "auberean/client/src/main.rs",
        ])
    ));
    let yalain = own_folder(Product::Yalain).expect("Yalain has one");
    assert!(!changes_its_own(
        yalain,
        &files(&["yalain/testkit/src/lib.rs", "yalain/RELEASING.md"])
    ));
    // A crate merely named like one is the product's own.
    assert!(changes_its_own(
        yalain,
        &files(&["yalain/crates/testkitchen/src/lib.rs"])
    ));
}

/// Only a product's own files, its tests aside, make its release one that needs highlights
/// written by hand; a release from the crates it is built from alone does not.
#[test]
fn a_products_own_change_is_its_folder_less_its_tests() {
    let folder = own_folder(Product::Athenaeum).expect("Athenaeum has one");
    let files = |f: &[&str]| f.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert!(changes_its_own(folder, &files(&["athenaeum/FORMAT.md"])));
    assert!(changes_its_own(
        folder,
        &files(&["athenaeum/editor/src/main.rs"])
    ));
    assert!(!changes_its_own(
        folder,
        &files(&[
            "athenaeum/crates/foundry/tests/cpu/format.rs",
            "athenaeum/editor/src/play/tests.rs",
            "athenaeum/RELEASING.md",
            "yalain/crates/content/src/lib.rs",
            "core/terrain/src/lib.rs",
        ])
    ));
    assert!(!changes_its_own(folder, &[]));
    assert_eq!(own_folder(Product::Lyceum), Some("lyceum/"));
    assert_eq!(own_folder(Product::Dereth), None);
}

/// Lyceum's highlights after abandoned releases: the lines of every version never published since
/// the last one players got count, as those versions' sections are this release's. Counted from
/// the abandoned version instead, an empty Unreleased section has none.
#[test]
fn the_lines_of_releases_never_published_count_as_highlights() {
    let file = notes::LYCEUM_CHANGES;
    let folded_by_hand = "# Lyceum changes\n\n## Unreleased\n\n## 0.3.2 (2026-12-03)\n- Play As \
                          stays logged in.\n\n## 0.2.9 (2026-11-28)\n- New worlds.\n";
    assert_eq!(
        check_highlights(file, folded_by_hand, Some("0.2.9"), "0.3.3"),
        Ok(())
    );
    let e = check_highlights(file, folded_by_hand, Some("0.3.2"), "0.3.3").expect_err("none");
    assert!(e.contains("## Unreleased"), "{e}");
}

/// A final release after abandoned ones folds their sections into its own and commits the file; a
/// pre-release leaves the file as it is.
#[test]
fn a_final_release_after_abandoned_ones_folds_their_highlights_into_its_own() {
    let ws = std::env::temp_dir().join(format!("xtask-fold-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(ws.join("athenaeum")).expect("scratch dir");
    let text = "# Athenaeum changes\n\n## Unreleased\n\n## 0.1.13 (2026-12-01)\n- Camps can be \
                placed.\n\n## 0.1.12 (2026-11-28)\n- Old.\n";
    let path = changes_path(&ws, Product::Athenaeum);
    std::fs::write(&path, text).expect("write");
    let read = || std::fs::read_to_string(&path).expect("read");
    assert_eq!(
        stamp_changes(
            &ws,
            Product::Athenaeum,
            "0.1.14-rc.1",
            false,
            Some("0.1.12")
        ),
        Ok(None)
    );
    assert_eq!(read(), text);
    assert_eq!(
        stamp_changes(&ws, Product::Athenaeum, "0.1.14", false, Some("0.1.12")),
        Ok(Some(notes::ATHENAEUM_CHANGES.to_owned()))
    );
    assert_eq!(
        notes::section(&read(), "0.1.14").as_deref(),
        Some("- Camps can be placed.")
    );
    assert_eq!(notes::section(&read(), "0.1.13"), None);
    assert_eq!(notes::section(&read(), "0.1.12").as_deref(), Some("- Old."));
    let _ = std::fs::remove_dir_all(&ws);
}

/// The release command takes the tag to count from with --since.
#[test]
fn the_release_command_takes_the_release_to_count_from() {
    let args: Vec<String> = ["lyceum", "0.3.3", "--since", "lyceum-v0.2.9"]
        .map(str::to_owned)
        .into();
    assert_eq!(
        parse(&args),
        Ok(Args {
            what: Releasable::Product(Product::Lyceum),
            requested: "0.3.3".to_owned(),
            push: false,
            remote: "origin".to_owned(),
            since: Some("lyceum-v0.2.9".to_owned()),
        })
    );
    assert!(USAGE.contains("--since"), "{USAGE}");
}
