//! Behaviour: none (tooling: which commits a release's notes keep, under which heading, and
//! how the highlights file is read and stamped).

use super::*;

fn commit(subject: &str, paths: &[&str]) -> Commit {
    Commit {
        subject: subject.to_owned(),
        paths: paths.iter().map(|p| (*p).to_owned()).collect(),
        comment_only: false,
    }
}

/// A commit that changes only Empyrean, CI, the build tools, tests or documents is left out, as
/// is a release's own version commit; one that changes the client, the shared core or the
/// launcher is kept.
#[test]
fn only_commits_that_change_what_the_client_ships_are_kept() {
    let left_out = [
        commit(
            "The server answers a portal use",
            &["empyrean/crates/world/src/portal.rs"],
        ),
        commit("CI runs on branch pushes", &[".github/workflows/ci.yml"]),
        commit(
            "xtask release makes the fixture",
            &["tools/xtask/src/release.rs", "empyrean/RELEASING.md"],
        ),
        commit(
            "render: the Vulkan tests skip without a driver",
            &[
                "dereth/client/tests/gpu/rendering/mips.rs",
                "dereth/testkit/src/behaviours/rendering.rs",
                "core/physics/src/tests.rs",
                "launcher/src/update_tests.rs",
            ],
        ),
        commit(
            "The launcher's release notes",
            &["launcher/RELEASING.md", "dereth/CHANGES.md"],
        ),
        commit(
            "Dereth 0.1.1",
            &["dereth/client/Cargo.toml", "launcher/Cargo.toml"],
        ),
        commit(
            "Empyrean 0.2.0-rc.1: its upgrade fixture",
            &["core/dat/src/lib.rs"],
        ),
    ];
    for c in &left_out {
        assert_eq!(group(Product::Dereth, c), None, "{c:?}");
    }
    let kept = [
        commit("Walking uphill is slower", &["core/physics/src/walk.rs"]),
        commit(
            "A body is drawn whole",
            &[
                "dereth/client/crates/scene/src/world_scene.rs",
                "dereth/client/tests/gpu/rendering/cells.rs",
            ],
        ),
        commit(
            "The web relay keeps the socket open",
            &["tools/web-relay/src/main.rs"],
        ),
        commit(
            "The relay reads a 1999 book",
            &["empyrean/relay/src/books.rs"],
        ),
    ];
    for c in &kept {
        assert!(group(Product::Dereth, c).is_some(), "{c:?}");
    }
}

/// A launcher-only commit is the launcher's whatever its words; a subject that says it fixes
/// something is a fix; otherwise the one heading the subject's words name wins.
#[test]
fn a_commit_is_grouped_by_the_launcher_then_a_fix_then_its_words() {
    let cases = [
        (
            "The client no longer stops when a texture is missing",
            &["dereth/client/crates/render/src/texture.rs"][..],
            Group::Fixes,
        ),
        (
            "Fix the chat window's scroll",
            &["dereth/client/crates/ui/src/chat.rs"][..],
            Group::Fixes,
        ),
        (
            "An object's particles are drawn at the object in every landblock",
            &[
                "core/animation/src/particles/emitter.rs",
                "dereth/client/crates/scene/src/particles.rs",
            ][..],
            Group::GraphicsSound,
        ),
        (
            "In-world keys do nothing before the player is in the world",
            &["dereth/client/crates/shell/src/input.rs"][..],
            Group::Interface,
        ),
        (
            "A spell's cast is refused while the caster moves",
            &["core/client-runtime/src/world_step.rs"][..],
            Group::Gameplay,
        ),
    ];
    for (subject, paths, want) in cases {
        assert_eq!(
            group(Product::Dereth, &commit(subject, paths)),
            Some(want),
            "{subject}"
        );
    }
    let launcher = commit(
        "launcher: the window remembers its size",
        &["launcher/src/window.rs"],
    );
    assert_eq!(group(Product::Launcher, &launcher), Some(Group::Launcher));
    assert_eq!(group(Product::Dereth, &launcher), None);
}

/// When the words name several headings, the commit's folders choose among them; when the words
/// name none, the folders choose alone; when neither settles one heading, the commit goes under
/// "Other changes" rather than a guess.
#[test]
fn folders_settle_what_the_words_leave_open_and_the_rest_is_other() {
    // Interface (click) and Gameplay (buy) by words; the vendor panel's folder is the interface's.
    let both = commit(
        "A double-click on a shopkeeper's stock row buys it",
        &["dereth/client/crates/ui-screens/src/panels/vendor.rs"],
    );
    assert_eq!(group(Product::Dereth, &both), Some(Group::Interface));
    // No heading by words; the renderer's folder.
    let folder = commit(
        "The frame is presented once per refresh",
        &["dereth/client/crates/render/src/present.rs"],
    );
    assert_eq!(group(Product::Dereth, &folder), Some(Group::GraphicsSound));
    // No heading by words, and folders that imply none.
    let neither = commit(
        "The session keeps its sequence numbers across a reconnect",
        &["core/client-net/src/session.rs"],
    );
    assert_eq!(group(Product::Dereth, &neither), Some(Group::Other));
    // Words name two headings and the folders imply neither of them.
    let split = commit(
        "Sounds of the chat window",
        &["core/client-runtime/src/world_objects.rs"],
    );
    assert_eq!(group(Product::Dereth, &split), Some(Group::Other));
}

/// Empyrean's notes keep a commit that changes the server, or a shared crate the server is built
/// from when nothing only the client ships changes with it; they leave out the client's commits
/// (shared-crate changes made for the client among them), the server's tests and documents, the
/// tools, the client-only crates and the version commits.
#[test]
fn only_commits_that_change_what_the_server_ships_are_kept() {
    let left_out = [
        commit(
            "An object's particles are drawn at the object in every landblock",
            &[
                "core/animation/src/particles/emitter.rs",
                "core/client-runtime/src/world_step.rs",
                "dereth/client/crates/scene/src/particles.rs",
            ],
        ),
        commit("Keys work", &["dereth/client/crates/input/src/a.rs"]),
        commit(
            "The session keeps its sequence numbers",
            &["core/client-net/src/session.rs"],
        ),
        commit(
            "The swap test covers a bow",
            &[
                "empyrean/testkit/tests/all/combat/combat_mode_swap.rs",
                "empyrean/crates/store/tests/fixtures/upgrade/0.1.1/shard.db",
                "empyrean/DIVERGENCES.md",
            ],
        ),
        commit(
            "xtask release empyrean makes the fixture",
            &["tools/xtask/src/release.rs", "empyrean/RELEASING.md"],
        ),
        commit(
            "Empyrean 0.1.2",
            &["empyrean/server/Cargo.toml", "Cargo.lock"],
        ),
    ];
    for c in &left_out {
        assert_eq!(group(Product::Empyrean, c), None, "{c:?}");
    }
    let kept = [
        commit(
            "Swapping weapons in combat leaves the new weapon's combat mode",
            &[
                "empyrean/crates/world/src/world_objects/player_combat.rs",
                "empyrean/testkit/tests/all/combat/combat_mode_swap.rs",
            ],
        ),
        commit(
            "A protocol field is read as the server writes it",
            &["core/protocol/src/messages.rs"],
        ),
        commit(
            "Both sides agree on the message",
            &[
                "core/protocol/src/messages.rs",
                "core/client-net/src/session.rs",
                "empyrean/crates/net/src/send.rs",
            ],
        ),
    ];
    for c in &kept {
        assert!(group(Product::Empyrean, c).is_some(), "{c:?}");
    }
    // The client's notes keep the client's side and leave out the server-only commit.
    assert!(group(Product::Dereth, &left_out[0]).is_some());
    assert_eq!(group(Product::Dereth, &kept[0]), None);
}

/// A commit to the updater or the WebSocket endpoint both game servers run reaches both servers'
/// notes, and no client's.
#[test]
fn the_game_servers_shared_crates_count_for_both_servers() {
    for path in [
        "core/server-updater/src/running.rs",
        "core/server-websocket/src/endpoint.rs",
    ] {
        let c = commit("The update check retries after a failed download", &[path]);
        assert!(group(Product::Empyrean, &c).is_some(), "{path}");
        assert!(group(Product::Yalain, &c).is_some(), "{path}");
        assert_eq!(group(Product::Dereth, &c), None, "{path}");
        assert_eq!(group(Product::Auberean, &c), None, "{path}");
    }
}

/// A server commit goes under Gameplay, World and content, Operations, Fixes or Other changes:
/// a fix by its words first, then the one heading its words name, then its folders.
#[test]
fn a_server_commit_is_grouped_by_a_fix_then_its_words_then_its_folders() {
    let cases = [
        (
            "Swapping weapons in combat leaves the new weapon's combat mode, not peace",
            &["empyrean/crates/world/src/world_objects/player_combat.rs"][..],
            Group::Gameplay,
        ),
        (
            "A generator spawns its creatures when the landblock wakes",
            &["empyrean/crates/world/src/managers/landblock.rs"][..],
            Group::World,
        ),
        (
            "The server updates itself from the newest release",
            &["empyrean/server/src/update/release.rs"][..],
            Group::Operations,
        ),
        (
            "The shard database no longer locks during a save",
            &["empyrean/crates/store/src/shard.rs"][..],
            Group::Fixes,
        ),
        // No heading by words: the folders choose.
        (
            "A pack built by an older version is read as before",
            &["empyrean/crates/content/src/pack/read.rs"][..],
            Group::World,
        ),
        (
            "Values written as before",
            &["empyrean/server/src/config_file.rs"][..],
            Group::Operations,
        ),
        // No heading by words, and folders that imply none.
        (
            "Sequence numbers wrap as before",
            &["empyrean/crates/net/src/sequence.rs"][..],
            Group::Other,
        ),
    ];
    for (subject, paths, want) in cases {
        assert_eq!(
            group(Product::Empyrean, &commit(subject, paths)),
            Some(want),
            "{subject}"
        );
    }
    let groups = grouped(
        Product::Empyrean,
        &[
            commit("Config keys", &["empyrean/server/src/config_file.rs"]),
            commit("Combat swaps", &["empyrean/crates/world/src/a.rs"]),
            commit("Keys work", &["dereth/client/crates/input/src/a.rs"]),
        ],
    );
    assert_eq!(
        groups,
        [
            (Group::Gameplay, vec!["Combat swaps".to_owned()]),
            (Group::Operations, vec!["Config keys".to_owned()]),
        ]
    );
    assert_eq!(
        render(Product::Empyrean, None, &[], "empyrean-v0.1.1", None),
        "## All changes\n\nNo change to the server since empyrean-v0.1.1.\n\n"
    );
    assert_eq!(changes_file(Product::Empyrean), "empyrean/CHANGES.md");
}

/// A subject's area label is dropped and its first letter capitalised; a subject without one is
/// kept as written.
#[test]
fn a_subject_loses_its_area_label_and_starts_with_a_capital() {
    assert_eq!(
        display_subject("client: winit 0.30, and the game's own cursors"),
        "Winit 0.30, and the game's own cursors"
    );
    assert_eq!(
        display_subject("empyrean-server tests: a timeout counts"),
        "A timeout counts"
    );
    assert_eq!(
        display_subject("Doors play their sounds: open and close"),
        "Doors play their sounds: open and close"
    );
}

/// The notes list each heading that has lines, in the fixed order, the lines oldest first, after
/// the highlights and before one compare link; with no highlights there is no Highlights section.
#[test]
fn the_notes_are_highlights_then_grouped_changes_then_one_compare_link() {
    let commits = [
        commit(
            "Second graphics change: draws",
            &["dereth/client/crates/render/src/a.rs"],
        ),
        commit("Keys work", &["dereth/client/crates/input/src/a.rs"]),
        commit("Server only", &["empyrean/server/src/main.rs"]),
        commit(
            "Third: drawn too",
            &["dereth/client/crates/render/src/b.rs"],
        ),
    ];
    let groups = grouped(Product::Dereth, &commits);
    let text = render(
        Product::Dereth,
        Some("- Fire stays at its campfire\n"),
        &groups,
        "dereth-v0.1.1",
        Some("https://example.invalid/compare/dereth-v0.1.1...dereth-v0.2.0"),
    );
    assert_eq!(
        text,
        "## Highlights\n\n- Fire stays at its campfire\n\n## All changes\n\n\
         ### Graphics & sound\n\n- Second graphics change: draws\n- Third: drawn too\n\n\
         ### Interface\n\n- Keys work\n\n\
         **Full changes:** https://example.invalid/compare/dereth-v0.1.1...dereth-v0.2.0\n"
    );
    let bare = render(Product::Dereth, Some("  \n"), &[], "dereth-v0.1.1", None);
    assert_eq!(
        bare,
        "## All changes\n\nNo change to the client since dereth-v0.1.1.\n\n"
    );
}

/// A highlight wrapped over several lines becomes one line, since GitHub shows every line break;
/// list items, headings and blank lines stay where they are.
#[test]
fn a_wrapped_highlight_is_one_line_in_the_notes() {
    assert_eq!(
        unwrap_lines("- Fire stays\n  at its campfire.\n- Keys\n\n### Later\n1. One\n   more\n"),
        "- Fire stays at its campfire.\n- Keys\n\n### Later\n1. One more"
    );
}

const CHANGES_MD: &str = "# Dereth changes\n\nIntro.\n\n## Unreleased\n\n- New thing\n- Other \
                          thing\n\n## 0.1.1 (2026-09-01)\n\n- Old thing\n";

/// A section is read by its name, a version section by the version before its date; a section
/// that is not there reads as none.
#[test]
fn a_changes_section_is_read_by_its_name() {
    assert_eq!(
        section(CHANGES_MD, UNRELEASED).as_deref(),
        Some("- New thing\n- Other thing")
    );
    assert_eq!(section(CHANGES_MD, "0.1.1").as_deref(), Some("- Old thing"));
    assert_eq!(section(CHANGES_MD, "0.1.0"), None);
}

/// Stamping turns the Unreleased section into the release's, dated, under a new empty Unreleased
/// section, and leaves the rest of the file as it was; a version already stamped, or a file with no
/// Unreleased section, is refused.
#[test]
fn stamping_dates_the_unreleased_section_and_opens_a_new_one() {
    let stamped = stamp(CHANGES_MD, "0.2.0", "2026-09-30").expect("stamps");
    assert_eq!(
        stamped,
        "# Dereth changes\n\nIntro.\n\n## Unreleased\n\n## 0.2.0 (2026-09-30)\n\n- New thing\n\
         - Other thing\n\n## 0.1.1 (2026-09-01)\n\n- Old thing\n"
    );
    assert_eq!(section(&stamped, UNRELEASED).as_deref(), Some(""));
    assert_eq!(
        section(&stamped, "0.2.0").as_deref(),
        Some("- New thing\n- Other thing")
    );
    assert!(stamp(&stamped, "0.2.0", "2026-10-01")
        .expect_err("twice")
        .contains("already"));
    assert!(stamp("# Dereth changes\n", "0.2.0", "2026-09-30")
        .expect_err("no section")
        .contains("no `## Unreleased`"));
}

/// The stamp's date is the civil date of the day count.
#[test]
fn a_day_count_is_its_civil_date() {
    assert_eq!(date_of_day(0), "1970-01-01");
    assert_eq!(date_of_day(19_723), "2024-01-01");
    assert_eq!(date_of_day(19_723 + 59), "2024-02-29");
    assert_eq!(date_of_day(20_726), "2026-09-30");
}

/// The command takes either product and its three options, and refuses anything else.
#[test]
fn the_command_takes_a_product_and_its_options() {
    let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        parse(&args(&[
            "dereth",
            "--since",
            "dereth-v0.1.0",
            "--version",
            "0.2.0",
            "--out",
            "n.md"
        ])),
        Ok((
            Product::Dereth,
            Request {
                since: Some("dereth-v0.1.0".to_owned()),
                version: Some("0.2.0".to_owned()),
                out: Some(PathBuf::from("n.md")),
                source_url: None,
            }
        ))
    );
    assert_eq!(
        parse(&args(&["dereth"])),
        Ok((Product::Dereth, Request::default()))
    );
    assert_eq!(
        parse(&args(&["empyrean", "--version", "0.1.2"])),
        Ok((
            Product::Empyrean,
            Request {
                version: Some("0.1.2".to_owned()),
                ..Request::default()
            }
        ))
    );
    assert!(parse(&args(&["server"])).is_err());
    assert!(parse(&args(&[])).is_err());
    assert!(parse(&args(&["dereth", "--bogus"])).is_err());
    assert!(parse(&args(&["dereth", "--since"])).is_err());
}

/// A diff that changes only `//`, `///` or `//!` lines and blank lines of Rust files is
/// comment-only; a code line, a change to another kind of file, a binary file or a diff with no
/// changed line is not.
#[test]
fn a_diff_of_only_comments_and_blank_lines_is_comment_only() {
    let header = "diff --git a/core/x/src/a.rs b/core/x/src/a.rs\n--- a/core/x/src/a.rs\n\
                  +++ b/core/x/src/a.rs\n@@ -1 +1,2 @@\n";
    let comments =
        format!("{header}-/// Old words.\n+/// New words.\n+\n+    //! Module.\n+// x\n");
    assert!(comment_only(&comments));
    let code = format!("{header}-/// Old.\n+/// New.\n+fn f() {{}}\n");
    assert!(!comment_only(&code));
    let toml = "diff --git a/core/x/Cargo.toml b/core/x/Cargo.toml\n--- a/core/x/Cargo.toml\n\
                +++ b/core/x/Cargo.toml\n@@ -1 +1 @@\n-# a\n+# b\n";
    assert!(!comment_only(&format!("{comments}{toml}")));
    let binary = "diff --git a/core/x/a.png b/core/x/a.png\nBinary files a/core/x/a.png and \
                  b/core/x/a.png differ\n";
    assert!(!comment_only(binary));
    assert!(!comment_only(""));
}

/// A commit whose shipped files change only in comments is left out of the notes.
#[test]
fn a_comment_only_commit_is_left_out() {
    let mut c = commit(
        "client: the window module's doc links name their items by full path",
        &["dereth/client/src/platform/window.rs"],
    );
    assert!(group(Product::Dereth, &c).is_some());
    c.comment_only = true;
    assert_eq!(group(Product::Dereth, &c), None);
}

/// A scratch git repository in the temporary directory, removed when dropped.
struct ScratchRepo(PathBuf);

impl ScratchRepo {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("xtask-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dereth")).expect("scratch dir");
        let repo = Self(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        repo
    }

    fn git(&self, args: &[&str]) {
        let mut all = vec![
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "tag.gpgsign=false",
        ];
        all.extend_from_slice(args);
        git(&self.0, &all).expect("git");
    }

    /// Commits `subject`, writing `content` to `path` (relative to the repository).
    fn commit(&self, subject: &str, path: &str, content: &str) {
        let file = self.0.join(path);
        std::fs::create_dir_all(file.parent().expect("parent")).expect("dirs");
        std::fs::write(&file, content).expect("write");
        self.git(&["add", "--", path]);
        self.git(&["commit", "-q", "-m", subject]);
    }
}

impl Drop for ScratchRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// GitHub's list of releases, as a fake: each of `tags` published, a pre-release when its version
/// says so.
fn published(tags: &[&str]) -> published::Fixed {
    listed(tags, &[])
}

/// GitHub's list: `tags` published (pre-releases by their versions), `drafts` drafts.
fn listed(tags: &[&str], drafts: &[&str]) -> published::Fixed {
    let one = |(i, t, draft): (usize, &&str, bool)| published::Listed {
        id: 100 + i as u64,
        tag: (*t).to_owned(),
        draft,
        prerelease: t.contains("-rc"),
    };
    published::Fixed(Ok(tags
        .iter()
        .map(|t| (t, false))
        .chain(drafts.iter().map(|t| (t, true)))
        .enumerate()
        .map(|(i, (t, d))| one((i, t, d)))
        .collect()))
}

/// A final release's notes cover every change since the previous final release, passing over a
/// pre-release tag between them in the range and the compare link; a pre-release's notes show the
/// Unreleased highlights as its tag has them.
#[test]
fn a_final_release_covers_everything_since_the_previous_final_one() {
    let repo = ScratchRepo::new("final");
    let changes = "# Dereth changes\n\n## Unreleased\n\n- Fire stays at its campfire\n";
    repo.commit("First", CHANGES, changes);
    repo.git(&["tag", "dereth-v0.1.0"]);
    repo.commit(
        "Particles are drawn",
        "core/animation/src/a.rs",
        "fn a() {}\n",
    );
    repo.git(&["tag", "dereth-v0.2.0-rc.1"]);
    repo.commit(
        "Keys work",
        "dereth/client/crates/input/src/a.rs",
        "fn b() {}\n",
    );
    repo.commit(
        "Comments only",
        "dereth/client/crates/input/src/a.rs",
        "/// B.\nfn b() {}\n",
    );
    let stamped = stamp(changes, "0.2.0", "2026-09-30").expect("stamps");
    repo.commit("Dereth 0.2.0", CHANGES, &stamped);
    repo.git(&["tag", "dereth-v0.2.0"]);

    let request = |v: &str| Request {
        version: Some(v.to_owned()),
        ..Request::default()
    };
    let mut github = published(&["dereth-v0.1.0", "dereth-v0.2.0-rc.1"]);
    let final_notes =
        notes(&repo.0, Product::Dereth, &request("0.2.0"), &mut github).expect("final notes");
    assert!(final_notes.starts_with("## Highlights\n\n- Fire stays at its campfire\n"));
    assert!(
        final_notes.contains("- Particles are drawn\n"),
        "{final_notes}"
    );
    assert!(final_notes.contains("- Keys work\n"), "{final_notes}");
    assert!(!final_notes.contains("Comments only"), "{final_notes}");
    assert!(!final_notes.contains("Dereth 0.2.0"), "{final_notes}");
    assert!(
        final_notes.contains("/compare/dereth-v0.1.0...dereth-v0.2.0"),
        "{final_notes}"
    );

    let rc_notes = notes(
        &repo.0,
        Product::Dereth,
        &request("0.2.0-rc.1"),
        &mut github,
    )
    .expect("rc notes");
    assert!(rc_notes.starts_with("## Highlights\n\n- Fire stays at its campfire\n"));
    assert!(rc_notes.contains("- Particles are drawn\n"), "{rc_notes}");
    assert!(!rc_notes.contains("Keys work"), "{rc_notes}");
    assert!(
        rc_notes.contains("/compare/dereth-v0.1.0...dereth-v0.2.0-rc.1"),
        "{rc_notes}"
    );
}

/// A commit that only restructures the code (shares, moves, splits or merges it, removes dead
/// code, or renames and documents it) is left out; one whose subject says what the product now
/// does is kept, even when it starts with a verb.
#[test]
fn a_commit_that_only_restructures_the_code_is_left_out() {
    let client = ["dereth/client/src/app.rs"];
    for subject in [
        "Share trade acceptance controls between interfaces",
        "Split the gameplay screen into modules by concern",
        "Move collision tests into a dedicated module",
        "Remove unused model convenience APIs",
        "Remove the unused rendering exception filter",
        "Use owning crates throughout client consumers",
        "Limit product dependencies to runtime ownership",
        "Use consistent interface and format vocabulary",
        "Refresh behavioral documentation and guard source citations",
        "Dispatch registered commands through typed handler meanings",
        "Allow headless desktop input replay",
        "Route classic casting and shortcut creation through shared rules",
    ] {
        assert_eq!(
            group(Product::Dereth, &commit(subject, &client)),
            None,
            "{subject}"
        );
    }
    for subject in [
        "Use Mouse Turning Settings sets the mouse-turning preset",
        "Use the selected classic pack as the pickup destination",
        "Correct Classic drag feedback and adaptive panel layout",
        "The classic doll takes trinkets and aetheria",
        "Remove unsupported local chat clearing",
    ] {
        assert!(
            group(Product::Dereth, &commit(subject, &client)).is_some(),
            "{subject}"
        );
    }
}

/// Lyceum's notes keep the commits that change its editor, its command or the Foundry; the sample
/// world, its tests and documents, the client it draws with, the server and its own version
/// commits are left out.
#[test]
fn only_commits_that_change_what_lyceum_ships_are_kept() {
    for (subject, path) in [
        ("A brush that smooths", "lyceum/editor/src/gizmo.rs"),
        ("Packs bake faster", "lyceum/crates/foundry/src/bake.rs"),
        ("lyceum: a validate switch", "lyceum/cli/src/main.rs"),
    ] {
        assert!(
            group(Product::Lyceum, &commit(subject, &[path])).is_some(),
            "{subject}"
        );
    }
    for (subject, path) in [
        ("A hill in the sample", "lyceum/sample/world.toml"),
        ("More checks", "lyceum/crates/foundry/tests/cpu/content.rs"),
        ("Explain packs", "lyceum/README.md"),
        (
            "Particles are drawn",
            "dereth/client/crates/render/src/a.rs",
        ),
        ("Server only", "empyrean/server/src/main.rs"),
        ("Lyceum 0.2.0", "lyceum/editor/Cargo.toml"),
    ] {
        assert_eq!(
            group(Product::Lyceum, &commit(subject, &[path])),
            None,
            "{subject}"
        );
    }
    assert!(is_release_commit("Lyceum 0.2.0: its changes"));
    assert!(!lyceum_ships("lyceum/sample/holtburg/pack.toml"));
    // And the world builder's commits are not the client's or the server's.
    let editor = commit("A brush that smooths", &["lyceum/editor/src/gizmo.rs"]);
    assert_eq!(group(Product::Dereth, &editor), None);
    assert_eq!(group(Product::Empyrean, &editor), None);
}

/// A Lyceum commit is a fix when it says so, then goes where its words say, then where its folders
/// say; a commit across the editor and the Foundry whose words do not settle it is "Other".
#[test]
fn a_lyceum_commit_is_grouped_by_a_fix_then_its_words_then_its_folders() {
    let editor = ["lyceum/editor/src/panels.rs"];
    let foundry = ["lyceum/crates/foundry/src/compile.rs"];
    let both = [editor[0], foundry[0]];
    let g = |subject: &str, paths: &[&str]| group(Product::Lyceum, &commit(subject, paths));
    assert_eq!(
        g("Fix a crash when a pack is empty", &both),
        Some(Group::Fixes)
    );
    assert_eq!(
        g("The camera follows the ground", &both),
        Some(Group::Editor)
    );
    assert_eq!(g("Overlays keep their order", &both), Some(Group::Foundry));
    assert_eq!(g("Statics snap to the grid", &editor), Some(Group::Editor));
    let desk = ["lyceum/crates/desk/src/panel.rs"];
    assert_eq!(g("Months stand in a line", &desk), Some(Group::Editor));
    assert_eq!(
        g("Statics snap to the grid", &foundry),
        Some(Group::Foundry)
    );
    assert_eq!(g("Statics snap to the grid", &both), Some(Group::Other));
    let text = render(
        Product::Lyceum,
        None,
        &grouped(
            Product::Lyceum,
            &[commit("lyceum: statics snap to the grid", &editor)],
        ),
        "lyceum-v0.1.0",
        None,
    );
    assert_eq!(
        text,
        "## All changes\n\n### Editor\n\n- Statics snap to the grid\n\n"
    );
    assert_eq!(
        render(Product::Lyceum, None, &[], "lyceum-v0.1.0", None),
        "## All changes\n\nNo change to the editor or the lyceum command since lyceum-v0.1.0.\n\n"
    );
}

/// A product's first release, with no earlier release of its own to count from, has its
/// highlights alone; the next release lists the changes since the first, under its headings.
#[test]
fn a_first_release_has_its_highlights_alone_and_the_next_counts_from_it() {
    let repo = ScratchRepo::new("lyceum-first");
    let changes = "# Lyceum changes\n\n## Unreleased\n\n- Build worlds\n  in a window.\n";
    repo.commit("Earlier work", "lyceum/editor/src/a.rs", "fn a() {}\n");
    repo.git(&["tag", "dereth-v0.1.0"]);
    repo.commit("Highlights", LYCEUM_CHANGES, changes);
    let stamped = stamp(changes, "0.1.0", "2026-10-19").expect("stamps");
    repo.commit("Lyceum 0.1.0", LYCEUM_CHANGES, &stamped);
    repo.git(&["tag", "lyceum-v0.1.0"]);
    let request = |v: &str| Request {
        version: Some(v.to_owned()),
        ..Request::default()
    };
    let mut github = published(&["dereth-v0.1.0", "lyceum-v0.1.0"]);
    let first =
        notes(&repo.0, Product::Lyceum, &request("0.1.0"), &mut github).expect("first notes");
    assert_eq!(
        first,
        "## Highlights\n\n- Build worlds in a window.\n\n## All changes\n\nThe first Lyceum \
         release.\n"
    );

    repo.commit(
        "Statics snap to the grid",
        "lyceum/editor/src/b.rs",
        "fn b() {}\n",
    );
    let next =
        notes(&repo.0, Product::Lyceum, &Request::default(), &mut github).expect("next notes");
    assert!(
        next.contains("### Editor\n\n- Statics snap to the grid\n"),
        "{next}"
    );
    assert!(!next.contains("Earlier work"), "{next}");
    assert!(next.contains("/compare/lyceum-v0.1.0...main"), "{next}");
}

/// A release whose product's last published release is one its history does not reach is refused,
/// and told to name one with --since; so is one whose product GitHub lists no published release
/// of while one is tagged here: only a product with no release at all is a first.
#[test]
fn an_unreachable_earlier_release_is_refused_not_taken_for_a_first() {
    let repo = ScratchRepo::new("lyceum-unreachable");
    repo.commit("Start", "lyceum/editor/src/a.rs", "fn a() {}\n");
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.commit("Elsewhere", "lyceum/editor/src/b.rs", "fn b() {}\n");
    repo.git(&["tag", "lyceum-v0.1.0"]);
    repo.git(&["checkout", "-q", "main"]);
    repo.commit("Here", "lyceum/editor/src/c.rs", "fn c() {}\n");
    repo.commit(
        "Highlights",
        LYCEUM_CHANGES,
        "# Lyceum changes\n\n## Unreleased\n\n- More\n",
    );
    let e = notes(
        &repo.0,
        Product::Lyceum,
        &Request::default(),
        &mut published(&["lyceum-v0.1.0"]),
    )
    .expect_err("unreachable");
    assert!(e.contains("--since"), "{e}");
    let e = notes(
        &repo.0,
        Product::Lyceum,
        &Request::default(),
        &mut published(&["dereth-v0.1.0"]),
    )
    .expect_err("tagged here, never published there");
    assert!(e.contains("--since") && e.contains("lyceum-v0.1.0"), "{e}");
}

/// Each of Asheron's Call 2's products keeps the commits that change what it ships: the client its
/// folder and the core crates under `core/auberean-*`, the server its folder and the core crates it
/// is built from, the world builder its folder. Their test kits, the world viewer, documents and
/// their own version commits are left out, and Dereth's notes do not count their core crates.
#[test]
fn only_commits_that_change_what_each_asheron_s_call_2_product_ships_are_kept() {
    let kept = |product: Product, subject: &str, paths: &[&str]| {
        group(product, &commit(subject, paths)).is_some()
    };
    assert!(kept(
        Product::Auberean,
        "Doors open",
        &["auberean/client/src/main.rs"]
    ));
    assert!(kept(
        Product::Auberean,
        "Hills cast shadows",
        &["core/auberean-world/src/sky.rs"]
    ));
    assert!(kept(
        Product::Yalain,
        "Camps respawn",
        &["yalain/crates/world/src/camp.rs"]
    ));
    assert!(kept(
        Product::Yalain,
        "Portals read their records",
        &["core/auberean-dat/src/lib.rs"]
    ));
    assert!(kept(
        Product::Athenaeum,
        "Camps can be placed",
        &["athenaeum/editor/src/app.rs"]
    ));
    for (product, path) in [
        (Product::Auberean, "auberean/testkit/src/behaviours.rs"),
        (Product::Auberean, "auberean/viewer/src/main.rs"),
        (Product::Auberean, "auberean/README.md"),
        (Product::Yalain, "yalain/testkit/src/lib.rs"),
        (Product::Yalain, "auberean/client/src/main.rs"),
        (Product::Athenaeum, "yalain/server/src/main.rs"),
        (Product::Dereth, "core/auberean-world/src/sky.rs"),
        (Product::Empyrean, "yalain/server/src/main.rs"),
        (Product::Lyceum, "athenaeum/editor/src/app.rs"),
    ] {
        assert!(!kept(product, "A change", &[path]), "{product:?} {path}");
    }
    // A core crate both are built from is the server's too, unless the commit changes something
    // only the client ships.
    let both = [
        "core/auberean-world/src/sky.rs",
        "auberean/client/crates/gpu/src/sky.rs",
    ];
    assert!(kept(Product::Auberean, "The sky is drawn", &both));
    assert!(!kept(Product::Yalain, "The sky is drawn", &both));
    for subject in [
        "Auberean 0.1.0",
        "Yalain 0.2.0: its changes",
        "Athenaeum 0.1.1",
    ] {
        assert!(is_release_commit(subject), "{subject}");
    }
    assert!(!kept(
        Product::Auberean,
        "Auberean 0.1.0",
        &["auberean/client/Cargo.toml"]
    ));
}

/// Athenaeum's notes group as Lyceum's do, with its own command named under the Foundry's heading;
/// the server's group as Empyrean's, and the client's as Dereth's.
#[test]
fn asheron_s_call_2_s_products_group_their_commits_under_their_own_headings() {
    let g =
        |product: Product, subject: &str, paths: &[&str]| group(product, &commit(subject, paths));
    assert_eq!(
        g(
            Product::Athenaeum,
            "Worlds validate faster",
            &["athenaeum/cli/src/main.rs"]
        ),
        Some(Group::Foundry)
    );
    assert_eq!(
        g(
            Product::Athenaeum,
            "Markers follow the ground",
            &["athenaeum/editor/src/view.rs"]
        ),
        Some(Group::Editor)
    );
    assert_eq!(
        g(
            Product::Yalain,
            "Loot drops from creatures",
            &["yalain/crates/world/src/loot.rs"]
        ),
        Some(Group::World)
    );
    assert_eq!(
        g(
            Product::Auberean,
            "Fix a crash at login",
            &["auberean/client/src/main.rs"]
        ),
        Some(Group::Fixes)
    );
    let text = render(
        Product::Athenaeum,
        None,
        &grouped(
            Product::Athenaeum,
            &[commit(
                "athenaeum: worlds validate faster",
                &["athenaeum/cli/src/main.rs"],
            )],
        ),
        "athenaeum-v0.1.0",
        None,
    );
    assert!(
        text.contains("### Foundry and the athenaeum command\n"),
        "{text}"
    );
    assert_eq!(
        render(Product::Auberean, None, &[], "auberean-v0.1.0", None),
        "## All changes\n\nNo change to the client since auberean-v0.1.0.\n\n"
    );
    assert!(render_first(Product::Yalain, Some("- A server")).contains("The first Yalain release."));
}

/// A release only of the crates a product is built from is given the line saying so, under an
/// empty Unreleased section; a section with highlights, or a file without one, is left alone.
#[test]
fn an_empty_unreleased_section_is_filled_with_the_line_and_a_written_one_is_kept() {
    let empty =
        "# Athenaeum changes\n\nIntro.\n\n## Unreleased\n\n## 0.1.9 (2026-11-20)\n- Old thing\n";
    let filled = fill_unreleased(empty, "Nothing of its own.").expect("filled");
    assert_eq!(
        filled,
        "# Athenaeum changes\n\nIntro.\n\n## Unreleased\n- Nothing of its own.\n\n## 0.1.9 (2026-11-20)\n- Old thing\n"
    );
    assert_eq!(
        section(&filled, UNRELEASED).as_deref(),
        Some("- Nothing of its own.")
    );
    assert_eq!(section(&filled, "0.1.9").as_deref(), Some("- Old thing"));
    // Stamped afterwards, the line is the release's.
    let stamped = stamp(&filled, "0.1.10", "2026-11-21").expect("stamps");
    assert_eq!(
        section(&stamped, "0.1.10").as_deref(),
        Some("- Nothing of its own.")
    );
    assert_eq!(fill_unreleased(CHANGES_MD, "Nothing of its own."), None);
    assert_eq!(
        fill_unreleased("# Athenaeum changes\n", "Nothing of its own."),
        None
    );
}

/// A change log after three abandoned releases: Dereth's on 2026-12-02, shortened.
const ABANDONED: &str = "# Dereth changes\n\nIntro.\n\n## Unreleased\n- Fixed portals going \
                         missing.\n- Smoother frames.\n\n## 0.5.1 (2026-12-02)\n- Smoother \
                         frames.\n- Towns appear sooner\n  after a portal.\n\n## 0.5.0 \
                         (2026-11-30)\n- No changes of its own; built with the latest shared \
                         code.\n\n## 0.4.25 (2026-11-29)\n- Character creation shows a \
                         world's own map.\n\n## 0.4.24 (2026-11-28)\n- XP Meter: kills per \
                         hour.\n";

/// A final release folds the section of every version after the last published one, oldest
/// first, then the Unreleased section, into its own, dated, and their headings go: a line written
/// again word for word is dropped, and so is the line saying a release had no changes of its own,
/// since others say what changed. Every other line, and the rest of the file, is as it was.
#[test]
fn a_final_release_folds_every_section_since_the_last_published_release_into_its_own() {
    let (folded, versions) = fold(ABANDONED, Some("0.4.24"), "0.5.2", "2026-12-03").expect("folds");
    assert_eq!(
        folded,
        "# Dereth changes\n\nIntro.\n\n## Unreleased\n\n## 0.5.2 (2026-12-03)\n- Character \
         creation shows a world's own map.\n- Smoother frames.\n- Towns appear sooner\n  after a \
         portal.\n- Fixed portals going missing.\n\n## 0.4.24 (2026-11-28)\n- XP Meter: kills per \
         hour.\n"
    );
    assert_eq!(versions, ["0.4.25", "0.5.0", "0.5.1"]);
    assert_eq!(
        folded_said(&versions, "0.5.2").as_deref(),
        Some("0.4.25, 0.5.0 and 0.5.1 were never published; their notes go into 0.5.2.")
    );
    assert_eq!(
        folded_said(&["0.1.13".to_owned()], "0.1.14").as_deref(),
        Some("0.1.13 was never published; its notes go into 0.1.14.")
    );
    assert_eq!(folded_said(&[], "0.1.14"), None);
    // Folded once, there is nothing left to fold, and the section is not made twice.
    assert!(fold(&folded, Some("0.4.24"), "0.5.2", "2026-12-04")
        .expect_err("twice")
        .contains("already"));
    let (again, none) = fold(&folded, Some("0.5.2"), "0.5.3", "2026-12-04").expect("next");
    assert!(none.is_empty());
    assert_eq!(section(&again, "0.5.3").as_deref(), Some(""));
}

/// With nothing abandoned, a final release only stamps the Unreleased section, as it always did;
/// a single abandoned release folds alone; a file with no Unreleased section is refused.
#[test]
fn with_nothing_abandoned_a_release_stamps_the_unreleased_section_alone() {
    assert_eq!(
        fold(CHANGES_MD, Some("0.1.1"), "0.2.0", "2026-09-30"),
        stamp(CHANGES_MD, "0.2.0", "2026-09-30").map(|t| (t, Vec::new()))
    );
    let one = "# C\n\n## Unreleased\n\n## 0.1.13 (2026-12-01)\n- Camps can be placed.\n\n\
               ## 0.1.12 (2026-11-28)\n- Old.\n";
    let (folded, versions) = fold(one, Some("0.1.12"), "0.1.14", "2026-12-03").expect("folds");
    assert_eq!(versions, ["0.1.13"]);
    assert_eq!(
        folded,
        "# C\n\n## Unreleased\n\n## 0.1.14 (2026-12-03)\n- Camps can be placed.\n\n## 0.1.12 \
         (2026-11-28)\n- Old.\n"
    );
    assert!(
        fold("# C\n\n## 0.1.13 (x)\n- A\n", Some("0.1.12"), "0.1.14", "d")
            .expect_err("no Unreleased")
            .contains("Unreleased")
    );
}

/// A release's highlights are what its fold would write: for a version with its own section, the
/// sections since the last published release up to it; for a pre-release or the next release, up
/// to the Unreleased section. Counted from the release before, a version's own section alone.
#[test]
fn the_highlights_are_every_section_since_the_last_published_release() {
    let next = highlights(ABANDONED, Some("0.4.24"), None).expect("some");
    assert_eq!(
        next,
        "- Character creation shows a world's own map.\n- Smoother frames.\n- Towns appear \
         sooner\n  after a portal.\n- Fixed portals going missing."
    );
    assert_eq!(
        highlights(ABANDONED, Some("0.4.24"), Some("0.5.2-rc.1")).as_deref(),
        Some(next.as_str())
    );
    let (folded, _) = fold(ABANDONED, Some("0.4.24"), "0.5.2", "2026-12-03").expect("folds");
    assert_eq!(
        highlights(&folded, Some("0.4.24"), Some("0.5.2")).as_deref(),
        Some(next.as_str())
    );
    // Notes of an old release: its section and the abandoned ones before it, not the later ones;
    // its "no changes of its own" line gives way to the line that says what changed.
    assert_eq!(
        highlights(ABANDONED, Some("0.4.24"), Some("0.5.0")).as_deref(),
        Some("- Character creation shows a world's own map.")
    );
    assert_eq!(
        highlights(ABANDONED, Some("0.4.25"), Some("0.5.0")).as_deref(),
        Some("- No changes of its own; built with the latest shared code.")
    );
    assert_eq!(highlights("# C\n", Some("0.1.0"), None), None);
}

/// A release after abandoned ones lists every commit since the last published release, and its
/// highlights hold the abandoned releases' lines; the same notes come from `--since` without asking
/// GitHub, and with GitHub not answering and no `--since` they are refused.
#[test]
fn a_release_after_abandoned_ones_counts_from_the_last_published_release() {
    let repo = ScratchRepo::new("abandoned");
    let changes = "# Dereth changes\n\n## Unreleased\n- Fire stays at its campfire\n";
    repo.commit("First", CHANGES, changes);
    repo.git(&["tag", "dereth-v0.1.0"]);
    repo.commit(
        "Keys work",
        "dereth/client/crates/input/src/a.rs",
        "fn b() {}\n",
    );
    let (stamped, _) = fold(changes, None, "0.1.1", "2026-12-01").expect("stamps");
    let abandoned = stamped.replace("## Unreleased\n", "## Unreleased\n- Doors open\n");
    repo.commit("Dereth 0.1.1", CHANGES, &stamped);
    repo.git(&["tag", "dereth-v0.1.1"]);
    repo.commit(
        "Particles are drawn",
        "core/animation/src/a.rs",
        "fn a() {}\n",
    );
    let (folded, versions) = fold(&abandoned, Some("0.1.0"), "0.1.2", "2026-12-03").expect("folds");
    assert_eq!(versions, ["0.1.1"]);
    repo.commit("Dereth 0.1.2", CHANGES, &folded);
    repo.git(&["tag", "dereth-v0.1.2"]);

    let request = Request {
        version: Some("0.1.2".to_owned()),
        ..Request::default()
    };
    let mut github = listed(&["dereth-v0.1.0"], &["dereth-v0.1.1"]);
    let text = notes(&repo.0, Product::Dereth, &request, &mut github).expect("notes");
    assert!(
        text.starts_with(
            "## Highlights\n\n- Fire stays at its campfire\n- Doors open\n\n## All changes"
        ),
        "{text}"
    );
    assert!(text.contains("- Keys work\n"), "{text}");
    assert!(text.contains("- Particles are drawn\n"), "{text}");
    assert!(
        text.contains("/compare/dereth-v0.1.0...dereth-v0.1.2"),
        "{text}"
    );

    let mut down = published::Fixed(Err("GitHub answered 503".to_owned()));
    let e = notes(&repo.0, Product::Dereth, &request, &mut down).expect_err("refused");
    assert!(e.contains("--since"), "{e}");
    let since = Request {
        since: Some("dereth-v0.1.0".to_owned()),
        ..request
    };
    assert_eq!(
        notes(&repo.0, Product::Dereth, &since, &mut down).as_deref(),
        Ok(text.as_str())
    );
}

/// Dereth's notes name the land its art tool makes by the tool's own constants, in the words the
/// launcher reads back; a source without them is refused rather than left out.
#[test]
fn dereth_notes_name_the_land_the_art_tool_makes() {
    let source = "/// The land format.\npub const LAND_FORMAT: u32 = 1;\n\n\
                  /// The revision.\npub const LAND_REVISION: u32 = 5;\n";
    assert_eq!(
        land_line(source).unwrap(),
        "New Dereth land revision 5 (land format 1).\n"
    );
    assert!(land_line("pub const LAND_FORMAT: u32 = 1;\n").is_err());
    // The tree's own source says both.
    let ws = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tree = std::fs::read_to_string(ws.join(CONVERTER_SOURCE)).unwrap();
    assert!(land_line(&tree)
        .unwrap()
        .starts_with("New Dereth land revision "));
}
