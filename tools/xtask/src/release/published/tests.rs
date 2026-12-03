//! Behaviour: none (tooling: which release a product's notes count from, which tags were never
//! published, and which drafts a release workflow deletes).

use super::*;

fn release(id: u64, tag: &str, draft: bool, prerelease: bool) -> Listed {
    Listed {
        id,
        tag: tag.to_owned(),
        draft,
        prerelease,
    }
}

fn tags(t: &[&str]) -> Vec<String> {
    t.iter().map(|s| (*s).to_owned()).collect()
}

/// Versions order as semantic versioning orders them: by their numbers, a pre-release below its
/// release, its identifiers numbers by value and below words; anything else does not order.
#[test]
fn versions_order_by_their_numbers_then_a_pre_release_below_its_release() {
    for (a, b) in [
        ("0.4.24", "0.4.25"),
        ("0.4.25", "0.5.0"),
        ("0.5.9", "0.5.11"),
        ("0.5.0-rc.1", "0.5.0"),
        ("0.5.0-rc.2", "0.5.0-rc.10"),
        ("0.5.0-rc.1", "0.5.0-rc.1.1"),
        ("0.5.0-1", "0.5.0-rc"),
        ("0.4.25", "0.5.0-rc.1"),
    ] {
        assert_eq!(compare(a, b), Some(Ordering::Less), "{a} < {b}");
        assert_eq!(compare(b, a), Some(Ordering::Greater), "{b} > {a}");
        assert!(older(a, b) && !older(b, a), "{a} {b}");
    }
    assert_eq!(compare("0.5.0", "0.5.0"), Some(Ordering::Equal));
    assert_eq!(compare("0.5", "0.5.0"), None);
    assert_eq!(compare("v0.5.0", "0.5.0"), None);
    assert_eq!(
        newest(["0.5.9", "0.5.11", "0.6.0-rc.1", "x"]),
        Some("0.6.0-rc.1")
    );
    assert_eq!(newest([]), None);
}

/// The release players got last is the newest published one of the product's own tag prefix,
/// never a draft, a pre-release, another product's (Dereth's web client's tags start like
/// Dereth's) or one at or past the version asked about.
#[test]
fn the_last_published_release_is_the_newest_final_one_of_the_products_own_prefix() {
    let list = [
        release(1, "dereth-v0.4.23", false, false),
        release(2, "dereth-v0.4.24", false, false),
        release(3, "dereth-v0.4.25", true, false),
        release(4, "dereth-v0.5.0-rc.1", false, true),
        release(5, "dereth-web-v0.5.0", false, false),
        release(6, "dereth-v0.5.1", true, false),
        release(7, "launcher-v0.5.11", false, false),
    ];
    assert_eq!(
        last_published(&list, "dereth-v", None).as_deref(),
        Some("0.4.24")
    );
    assert_eq!(
        last_published(&list, "dereth-web-v", None).as_deref(),
        Some("0.5.0")
    );
    assert_eq!(
        last_published(&list, "dereth-v", Some("0.4.24")).as_deref(),
        Some("0.4.23")
    );
    assert_eq!(
        last_published(&list, "dereth-v", Some("0.5.2")).as_deref(),
        Some("0.4.24")
    );
    assert_eq!(last_published(&list, "dereth-v", Some("0.4.23")), None);
    assert_eq!(last_published(&list, "lyceum-v", None), None);
}

/// Every version tagged after the last published release whose release was never published
/// (a draft, or none at all) is named, oldest first; a published pre-release is not one.
#[test]
fn the_versions_tagged_since_the_last_published_release_and_never_published_are_named() {
    let here = tags(&[
        "launcher-v0.5.10",
        "launcher-v0.5.11",
        "launcher-v0.5.14",
        "launcher-v0.5.12",
        "launcher-v0.5.13",
        "launcher-v0.5.15-rc.1",
        "launcher-v0.5.16-rc.1",
    ]);
    let list = [
        release(1, "launcher-v0.5.11", false, false),
        release(2, "launcher-v0.5.12", true, false),
        release(3, "launcher-v0.5.15-rc.1", false, true),
    ];
    assert_eq!(
        never_published(&here, &list, "launcher-v", Some("0.5.11")),
        tags(&["0.5.12", "0.5.13", "0.5.14", "0.5.16-rc.1"])
    );
    let all_published = [release(1, "launcher-v0.5.14", false, false)];
    assert!(never_published(&here[..3], &all_published, "launcher-v", Some("0.5.14")).is_empty());
}

/// A release counts from the tag `--since` names (one of the product's own, and GitHub is not
/// asked), else from the last published one older than it; with GitHub not answering it is
/// refused, as it is when GitHub lists no published release of a product that has tags here. A
/// product with no tags and none published is a first release.
#[test]
fn a_release_counts_from_since_or_the_last_published_and_refuses_to_guess() {
    let mut github = Fixed(Ok(vec![
        release(1, "dereth-v0.4.24", false, false),
        release(2, "dereth-v0.5.1", true, false),
    ]));
    let here = tags(&["dereth-v0.4.24", "dereth-v0.5.1"]);
    assert_eq!(
        base("dereth-v", None, Some("0.5.2"), &here, &mut github),
        Ok(Base {
            tag: Some("dereth-v0.4.24".to_owned()),
            version: Some("0.4.24".to_owned()),
        })
    );
    let mut down = Fixed(Err("GitHub answered 503".to_owned()));
    let e = base("dereth-v", None, Some("0.5.2"), &here, &mut down).expect_err("unreachable");
    assert!(e.contains("503") && e.contains("--since"), "{e}");
    assert_eq!(
        base(
            "dereth-v",
            Some("dereth-v0.5.0"),
            Some("0.5.2"),
            &here,
            &mut down
        ),
        Ok(Base {
            tag: Some("dereth-v0.5.0".to_owned()),
            version: Some("0.5.0".to_owned()),
        })
    );
    let e = base("dereth-v", Some("main"), None, &here, &mut down).expect_err("not a tag");
    assert!(e.contains("dereth-v<version>"), "{e}");
    let e = base(
        "lyceum-v",
        None,
        None,
        &tags(&["lyceum-v0.1.0"]),
        &mut github,
    )
    .expect_err("tagged, never published");
    assert!(e.contains("lyceum-v0.1.0") && e.contains("--since"), "{e}");
    assert_eq!(
        base(
            "lyceum-v",
            None,
            None,
            &tags(&["lyceum-v0.1.0-rc.1"]),
            &mut github
        ),
        Ok(Base {
            tag: None,
            version: None
        })
    );
}

/// The list reads as the API writes it: one page, several pages one after another (as
/// `gh api --paginate` writes them), or the releases one by one.
#[test]
fn the_list_of_releases_reads_one_page_or_several() {
    let page = |a: u64, b: u64| {
        format!(
            "[{{\"id\":{a},\"tag_name\":\"dereth-v0.1.{a}\",\"draft\":true,\"prerelease\":false,\
             \"name\":\"x\"}},{{\"id\":{b},\"tag_name\":\"dereth-v0.1.{b}\",\"draft\":false,\
             \"prerelease\":false}}]"
        )
    };
    let two = format!("{}{}\n", page(1, 2), page(3, 4));
    let list = parse_list(&two).expect("two pages");
    assert_eq!(
        list.iter().map(|r| r.id).collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(list[0], release(1, "dereth-v0.1.1", true, false));
    let one = parse_list(&page(5, 6)).expect("one page");
    assert_eq!(one.len(), 2);
    let lines = parse_list(
        "{\"id\":7,\"tag_name\":\"lyceum-v0.1.0\",\"draft\":true,\"prerelease\":false}\n\
         {\"id\":8,\"tag_name\":\"lyceum-v0.1.1\",\"draft\":false,\"prerelease\":true}\n",
    )
    .expect("lines");
    assert_eq!(lines[1], release(8, "lyceum-v0.1.1", false, true));
    assert_eq!(parse_list("").expect("none"), Vec::new());
    assert!(parse_list("[{\"id\":1}]").is_err());
    assert!(parse_list("[").is_err());
}

/// A release's workflow deletes its own product's older drafts, pre-releases among them, oldest
/// first: never a published release (a pre-release either), another product's draft whose tag
/// starts alike, its own draft, a newer draft, or a draft beside a published release of its tag.
#[test]
fn a_workflow_deletes_only_its_own_products_older_drafts() {
    let list = [
        release(1, "dereth-v0.4.24", false, false),
        release(2, "dereth-v0.5.0", true, false),
        release(3, "dereth-v0.4.25", true, false),
        release(4, "dereth-v0.5.1-rc.1", true, true),
        release(5, "dereth-v0.5.1-rc.2", false, true),
        release(6, "dereth-web-v0.5.0", true, false),
        release(7, "dereth-v0.5.2", true, false),
        release(8, "dereth-v0.5.3", true, false),
        release(9, "dereth-v0.4.20", true, false),
        release(10, "dereth-v0.4.20", false, false),
        release(11, "network-ace-v0.1.4", true, false),
        release(12, "network-hub-v0.3.10", true, false),
        release(13, "dereth-v0.5.1", true, false),
    ];
    let ids = |tag: &str| {
        stale_drafts(&list, tag)
            .expect("one of ours")
            .iter()
            .map(|r| r.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids("dereth-v0.5.2"), vec![3, 2, 4, 13]);
    assert_eq!(ids("dereth-web-v0.5.2"), vec![6]);
    assert_eq!(ids("dereth-web-v0.5.0"), Vec::<u64>::new());
    assert_eq!(ids("network-hub-v0.3.12"), vec![12]);
    assert_eq!(ids("network-ace-v0.1.6"), vec![11]);
    assert_eq!(ids("dereth-v0.4.25"), Vec::<u64>::new());
    // A pre-release's run deletes the drafts below it, and none of its release's.
    assert_eq!(ids("dereth-v0.5.1-rc.2"), vec![3, 2, 4]);
    assert_eq!(ids("lyceum-v0.3.3"), Vec::<u64>::new());
    assert!(stale_drafts(&list, "dereth-0.5.2").is_err());
    assert!(stale_drafts(&list, "something-v0.5.2").is_err());
}

/// Each release tag is its own product's, by the longest prefix it starts with that leaves a
/// version.
#[test]
fn a_release_tag_names_its_product_by_its_whole_prefix() {
    assert_eq!(product_of("dereth-v0.5.1"), Some(("dereth-v", "0.5.1")));
    assert_eq!(
        product_of("dereth-web-v0.5.1"),
        Some(("dereth-web-v", "0.5.1"))
    );
    assert_eq!(
        product_of("network-hub-v0.3.12-rc.1"),
        Some(("network-hub-v", "0.3.12-rc.1"))
    );
    assert_eq!(
        product_of("athenaeum-v0.1.14"),
        Some(("athenaeum-v", "0.1.14"))
    );
    assert_eq!(
        product_of("launcher-v0.5.15"),
        Some(("launcher-v", "0.5.15"))
    );
    assert_eq!(product_of("dereth-vx"), None);
    for prefix in [
        "empyrean-v",
        "lyceum-v",
        "auberean-v",
        "yalain-v",
        "network-ace-v",
    ] {
        assert!(tag_prefixes().contains(&prefix), "{prefix}");
    }
}

/// The command takes the tag and two options, and refuses anything else.
#[test]
fn the_stale_drafts_command_takes_a_tag_and_its_options() {
    let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        parse(&args(&[
            "dereth-v0.5.2",
            "--releases",
            "r.json",
            "--repo",
            "o/n"
        ])),
        Ok(Request {
            tag: "dereth-v0.5.2".to_owned(),
            releases: Some(PathBuf::from("r.json")),
            repo: Some("o/n".to_owned()),
        })
    );
    assert!(parse(&args(&[])).is_err());
    assert!(parse(&args(&["dereth-v0.5.2", "--bogus"])).is_err());
    assert!(parse(&args(&["dereth-v0.5.2", "--releases"])).is_err());
    assert!(parse(&args(&["dereth-v0.5.2", "dereth-v0.5.3"])).is_err());
}
