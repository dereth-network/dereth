//! `cargo xtask check`: the check to run while working, before each commit.
//!
//! It runs clippy and the tests of the crates this branch changed, not of the whole workspace,
//! and the whole-repository lints that take seconds. What "changed" means:
//!
//! * the files `git diff` reports against the merge base of `HEAD` and the base branch, staged,
//!   unstaged and untracked alike (so on the base branch itself it is the uncommitted work); when
//!   `HEAD` does not descend from the base (a fold, which rewrites the base from an early commit,
//!   leaves the merge base before every later commit), against the base's own tree instead, so only
//!   what differs from the base is checked;
//! * the base is `--base <ref>`, else `$XTASK_BASE`, else the nearest of the branches work is made
//!   from: `main` and `landed`, each local and on `origin`; the current branch's upstream when that
//!   is another branch than its own name on the remote (a branch made from a long-running one); and
//!   the names in `$XTASK_BASE_CANDIDATES`, separated by spaces. The nearest is the one `HEAD` has
//!   the fewest commits beyond, the first listed on a tie, so a branch made from `landed` is not
//!   tested again for everything `landed` holds beyond `main`; a clone with only `main` uses it;
//! * each file belongs to the workspace crate whose directory holds it (`cargo metadata`);
//! * `-p <crate>` (repeatable) names the crates instead, and nothing else is selected;
//! * `--game dereth|auberean` keeps one game's crates of either selection ([`crate::game`]).
//!
//! The changed crates are linted and tested. Their reverse dependents (every workspace crate that
//! depends on one of them, directly or not) are linted too -- clippy is a type check, so a caller
//! broken by the change fails here -- but not tested: their tests are `ci tier0`'s. Clippy takes in
//! the tests that need the game data too, which it only reads. A change to a workspace-level file
//! (`Cargo.toml`, `Cargo.lock`, `clippy.toml`, `.cargo/config.toml`) lints every crate for the
//! same reason.
//!
//! A crate's tests behind a feature of its own run too when they need no game data, graphics
//! device or server: [`TEST_FEATURES`] names those features. What the run did not check is said
//! after the table, and fails nothing: a changed crate with test targets none of whose tests ran,
//! and a base that is `HEAD` itself, with which nothing can differ.
//!
//! A few tests check one crate's files against another's: [`WATCHERS`] names them, and a change
//! to a crate or file one watches runs that one's tests too, though its own crate is only a
//! reverse dependent (or no crate at all holds the file); a crate named with `-p` runs them the
//! same. Athenaeum's format reference is checked so against the rows the server reads,
//! Empyrean's and Yalain's release declarations against the code and their `releases.toml`, the
//! server testkit's message decoding against the protocol's messages, and the server's divergence
//! register against its published list and the ids the server's code cites.
//!
//! The browser clients ([`BROWSER_PACKAGES`]) are linted for `wasm32-unknown-unknown` too, as CI's
//! web job lints them, when one of them or a crate their build takes in changed (or a
//! workspace-level file). That clippy runs in the environment the web client's developer runner
//! prints for building its plugin engine's C++, so it needs zig, as building the web client does.
//!
//! The launcher app ([`LAUNCHER`]) is a Cargo workspace of its own, which the main one doesn't
//! hold (only its `crates/launch` is a member of the main one), so its clippy and tests run
//! besides, in its folder, when the change reaches it: a file of its own changed (in `launcher/`,
//! outside `launcher/crates/`), or a crate it takes by path, or one those take in, changed (or a
//! crate named with `-p` is one). A workspace-level file of the main workspace doesn't reach it:
//! the launcher keeps its own lock file. A test whose oracle is the machine's own retail install
//! passes on a machine that has it whole or not at all.
//!
//! The tests on a graphics device are never run here: for each tested crate with a `gpu` test
//! binary, the command that runs it is printed after the table, to run on a machine with a
//! hardware device.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use crate::game::Game;
use crate::util::{print_table, run, workspace_root, Outcome, Profile, Report};

mod counted;

/// The long-lived branches work is made from, each tried as a local branch and on `origin` when
/// neither `--base` nor `$XTASK_BASE` names the base.
const BASE_BRANCHES: &[&str] = &["main", "landed"];

/// The remote whose copies of [`BASE_BRANCHES`] are candidates too.
const REMOTE: &str = "origin";

/// The browser clients' packages, which CI's web job lints for `wasm32-unknown-unknown`.
const BROWSER_PACKAGES: &[&str] = &["dereth-web", "dereth-web-front", "auberean-web"];

/// The launcher app's folder: a Cargo workspace of its own.
const LAUNCHER: &str = "launcher";

/// The browser's target.
const BROWSER_TARGET: &str = "wasm32-unknown-unknown";

/// The features that hold tests of their crate which need no game data, graphics device or server,
/// each with the crate. They are off by default, so `cargo test -p <crate>` leaves the tests out
/// without a word.
const TEST_FEATURES: &[(&str, &str)] = &[
    ("auberean-dat", "test-support"),
    ("dereth-client-contract", "fidelity"),
    ("dereth-client-runtime", "fidelity"),
    ("dereth-horizon", "fidelity"),
    ("dereth-physics", "trace"),
    ("dereth-render", "remaster"),
    ("dereth-scene", "remaster"),
    ("dereth-server-updater", "testing"),
    ("dereth-server-websocket", "endpoint"),
    ("empyrean-store", "real-sqlite"),
    ("yalain-store", "sqlite"),
];

/// Tests of a build without one of the [`TEST_FEATURES`], which turning it on leaves out: each
/// crate, its test target and the tests' path. They run in a second build of the crate, with its
/// default features, when the crate itself changed; a workspace-wide run never has the feature off.
const TESTS_WITHOUT_FEATURE: &[(&str, &str, &str)] = &[(
    "dereth-horizon",
    "cpu",
    "windows::settings::without_the_remaster_the_client_page_has_none_of_its_boxes",
)];

/// Workspace-root files that change how every crate builds or lints.
const WORKSPACE_FILES: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "clippy.toml",
    "rustfmt.toml",
    ".cargo/config.toml",
];

/// Tests in one crate that check what another crate, or a file outside every crate, holds.
struct Watcher {
    /// The crate whose tests these are.
    package: &'static str,
    /// The test target.
    test: Target,
    /// The target's module holding the tests, run by its path as a filter.
    module: &'static str,
    /// The crates whose change runs them.
    crates: &'static [&'static str],
    /// The files, relative to the workspace, whose change runs them.
    files: &'static [&'static str],
    /// The crate whose game (`--game`) the watcher runs for: what it checks, not where its tests
    /// live.
    game_of: &'static str,
}

/// A watcher's test target.
#[derive(Debug, Clone, Copy)]
enum Target {
    /// A folder of `tests/` with a `main.rs`.
    Tests(&'static str),
    /// A binary's own tests, its modules under `src/`.
    Bin(&'static str),
    /// The library's own tests, its modules under `src/`.
    Lib,
}

/// Every watcher. Athenaeum's format reference describes the world database's rows, kinds and
/// fields, and its tests check it names every one the server reads. Empyrean's release declaration
/// is read from its version, its databases' migrations, the world pack's format and schema, the
/// configuration's renamed keys and `empyrean/releases.toml`; Yalain's from its version, its
/// database's schema, the world database it pins and `yalain/releases.toml`. Their tests check
/// the release each tree ships as declares cleanly. The server testkit's decoder table registers
/// every server-to-client message the protocol crate knows, and its tests decode and re-encode
/// messages through it, so a change to a protocol message runs them. The server's divergence
/// register renders `empyrean/DIVERGENCES.md`, and its tests check the file is what it renders and
/// that every divergence id the server's crates cite is one of its rows, so a change to any of
/// those crates or to the file runs them. The plugin spec's generated pages (its reference, its
/// event tables, the WIT interface, the Luau definitions and the frames schema) are written from
/// the plugin API's code, and tests hold each page to it, so a change to the API or to a page
/// runs them.
const WATCHERS: &[Watcher] = &[
    Watcher {
        package: "athenaeum-foundry",
        test: Target::Tests("cpu"),
        module: "format",
        crates: &["yalain-world-db"],
        files: &["athenaeum/FORMAT.md"],
        game_of: "athenaeum-foundry",
    },
    Watcher {
        package: "xtask",
        test: Target::Bin("xtask"),
        module: "package::tests",
        crates: &[
            "empyrean-store",
            "empyrean-content",
            "empyrean-common",
            "empyrean-server",
        ],
        files: &["empyrean/releases.toml"],
        game_of: "empyrean-server",
    },
    Watcher {
        package: "xtask",
        test: Target::Bin("xtask"),
        module: "package::yalain_tests",
        crates: &["yalain-world-db", "yalain-store", "yalain"],
        files: &["yalain/releases.toml"],
        game_of: "yalain",
    },
    Watcher {
        package: "empyrean-testkit",
        test: Target::Lib,
        module: "decode",
        crates: &["dereth-protocol"],
        files: &[],
        game_of: "dereth-protocol",
    },
    Watcher {
        package: "empyrean-testkit",
        test: Target::Tests("all"),
        module: "harness::message_decoding",
        crates: &["dereth-protocol"],
        files: &[],
        game_of: "dereth-protocol",
    },
    Watcher {
        package: "dereth-testkit",
        test: Target::Tests("cpu"),
        module: "plugins",
        crates: &[
            "dereth-plugin-api",
            "dereth-plugin-host",
            "dereth-plugin-remote",
        ],
        files: &[
            "docs/plugins/events.md",
            "docs/plugins/dereth.d.luau",
            "docs/plugins/wit/dereth-plugin.wit",
            "docs/plugins/remote/frames.schema.json",
            "docs/plugins/reference/operations.md",
            "docs/plugins/reference/actions.md",
            "docs/plugins/reference/permissions.md",
            "docs/plugins/reference/capabilities.md",
            "docs/plugins/reference/ui-nodes.md",
            "docs/plugins/reference/limits.md",
        ],
        game_of: "dereth-testkit",
    },
    Watcher {
        package: "auberean-plugin-host",
        test: Target::Tests("cpu"),
        module: "api",
        crates: &["dereth-plugin-api"],
        files: &["docs/plugins/auberean.md"],
        game_of: "auberean-plugin-host",
    },
    Watcher {
        package: "empyrean-testkit",
        test: Target::Lib,
        module: "divergences",
        crates: EMPYREAN_CRATES,
        files: &["empyrean/DIVERGENCES.md"],
        game_of: "empyrean-server",
    },
];

/// The server's crates, every one under `empyrean/` but its testkit: the code whose divergence
/// citations the register's tests read.
const EMPYREAN_CRATES: &[&str] = &[
    "empyrean-command",
    "empyrean-common",
    "empyrean-content",
    "empyrean-dat",
    "empyrean-entity",
    "empyrean-import",
    "empyrean-net",
    "empyrean-relay",
    "empyrean-server",
    "empyrean-store",
    "empyrean-tables",
    "empyrean-world",
    "empyrean-world-db",
];

impl Watcher {
    /// `cargo test`'s arguments after the profile: the target and its module.
    fn test_args(&self) -> Vec<String> {
        let mut argv = vec!["-p".to_owned(), self.package.to_owned()];
        match self.test {
            Target::Tests(t) => argv.extend(["--test".to_owned(), t.to_owned()]),
            Target::Bin(b) => argv.extend(["--bin".to_owned(), b.to_owned()]),
            Target::Lib => argv.push("--lib".to_owned()),
        }
        argv.extend(["--".to_owned(), format!("{}::", self.module)]);
        argv
    }
}

/// The watchers a change runs: one watching a tested crate or a changed file (relative to the
/// workspace, normalised), for a game `game` covers, whose own crate is not tested whole already.
fn watching<'w>(
    watchers: &'w [Watcher],
    tested: &BTreeSet<String>,
    files: &[String],
    game: Game,
) -> Vec<&'w Watcher> {
    watchers
        .iter()
        .filter(|w| !tested.contains(w.package) && game.covers(w.game_of))
        .filter(|w| {
            w.crates.iter().any(|c| tested.contains(*c))
                || w.files.iter().any(|f| files.contains(&norm(f)))
        })
        .collect()
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// A path as a comparable string: forward slashes, and case-folded where the filesystem folds.
fn norm(p: &str) -> String {
    let p = p.replace('\\', "/");
    let p = p.trim_end_matches('/').to_owned();
    if cfg!(windows) {
        p.to_lowercase()
    } else {
        p
    }
}

/// The branches a base is chosen from, in order of preference on a tie: [`BASE_BRANCHES`], each
/// local then on [`REMOTE`]; then the current branch's upstream (`upstream`, given only when it is
/// another branch than the current one's own name on the remote); then the space-separated names
/// of `extra`. Each name is listed once.
fn base_candidates(upstream: Option<&str>, extra: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let named = BASE_BRANCHES
        .iter()
        .flat_map(|b| [(*b).to_owned(), format!("{REMOTE}/{b}")])
        .chain(upstream.map(str::to_owned))
        .chain(
            extra
                .into_iter()
                .flat_map(str::split_whitespace)
                .map(str::to_owned),
        );
    for name in named {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// The current branch's upstream (as `git rev-parse --abbrev-ref @{upstream}` names it), when it
/// tracks another branch than its own name: `merge` is the upstream's ref on the remote
/// (`branch.<name>.merge`). A branch pushed under its own name tracks itself, and is no base.
fn foreign_upstream(branch: &str, merge: &str, upstream: &str) -> Option<String> {
    (merge != format!("refs/heads/{branch}")).then(|| upstream.to_owned())
}

/// Of `candidates`, each with the commits `HEAD` has beyond it (`None`: no such branch), the
/// nearest: the fewest commits, the first listed on a tie.
fn nearest(measured: &[(String, Option<usize>)]) -> Option<(&str, usize)> {
    measured
        .iter()
        .filter_map(|(name, ahead)| Some((name.as_str(), (*ahead)?)))
        .min_by_key(|(_, ahead)| *ahead)
}

/// How the base was found: named (`--base` or `$XTASK_BASE`), or the nearest of the candidates,
/// each with the commits `HEAD` has beyond it (`None` where the branch does not exist).
enum Base {
    Named(String),
    Nearest {
        name: String,
        measured: Vec<(String, Option<usize>)>,
    },
}

impl Base {
    fn name(&self) -> &str {
        match self {
            Base::Named(n) | Base::Nearest { name: n, .. } => n,
        }
    }
}

/// The base ref: `--base`, else `$XTASK_BASE`, else the nearest candidate ([`base_candidates`],
/// [`nearest`]). The error lists the candidates tried.
fn base_ref(dir: &Path, explicit: Option<&str>) -> Result<Base, Vec<String>> {
    let env = std::env::var("XTASK_BASE").ok().filter(|v| !v.is_empty());
    if let Some(b) = explicit.map(str::to_owned).or(env) {
        return Ok(Base::Named(b));
    }
    let trimmed = |s: String| s.trim().to_owned();
    let upstream = git(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .map(trimmed)
        .and_then(|branch| {
            let merge = git(dir, &["config", "--get", &format!("branch.{branch}.merge")])?;
            let upstream = git(
                dir,
                &[
                    "rev-parse",
                    "--abbrev-ref",
                    "--symbolic-full-name",
                    "@{upstream}",
                ],
            )?;
            foreign_upstream(&branch, merge.trim(), upstream.trim())
        });
    let extra = std::env::var("XTASK_BASE_CANDIDATES").ok();
    let candidates = base_candidates(upstream.as_deref(), extra.as_deref());
    let measured: Vec<(String, Option<usize>)> = candidates
        .iter()
        .map(|c| {
            let ahead = git(
                dir,
                &["rev-list", "--count", &format!("{c}^{{commit}}..HEAD")],
            )
            .and_then(|n| n.trim().parse().ok());
            (c.clone(), ahead)
        })
        .collect();
    let Some((name, _)) = nearest(&measured) else {
        return Err(candidates);
    };
    Ok(Base::Nearest {
        name: name.to_owned(),
        measured,
    })
}

/// The workspace crates: name, directory (normalised), each one's workspace dependencies (all of
/// them, and those its build takes in: not its tests' alone), and the crates with each of the
/// features that switch a tier of data tests on.
struct Workspace {
    dirs: Vec<(String, String)>,
    deps: BTreeMap<String, BTreeSet<String>>,
    build_deps: BTreeMap<String, BTreeSet<String>>,
    tiers: DataTiers,
    test_targets: BTreeMap<String, Vec<TestTarget>>,
}

/// A test target of a crate's manifest, and the features it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TestTarget {
    name: String,
    features: Vec<String>,
}

/// The test targets of a package of `cargo metadata`.
fn test_targets(package: &serde_json::Value) -> Vec<TestTarget> {
    let words = |v: &serde_json::Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|w| w.as_str().map(str::to_owned))
            .collect()
    };
    package["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| words(&t["kind"]).iter().any(|k| k == "test"))
        .map(|t| TestTarget {
            name: t["name"].as_str().unwrap_or_default().to_owned(),
            features: words(&t["required-features"]),
        })
        .collect()
}

/// The crates that have each feature that switches a tier of data tests on.
#[derive(Default)]
struct DataTiers {
    /// `retail-dats`: the tests that read the retail dats.
    retail_dats: BTreeSet<String>,
    /// `retail-corpus`: those that read Asheron's Call 2's recorded sessions.
    retail_corpus: BTreeSet<String>,
    /// `real-content`: the server's, which read the retail dats and its world.
    real_content: BTreeSet<String>,
}

fn workspace(ws: &Path) -> Result<Workspace, String> {
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1"])
        .current_dir(ws)
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let meta: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    let members: BTreeSet<&str> = meta["workspace_members"]
        .as_array()
        .ok_or("cargo metadata: no workspace_members")?
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    let mut name_of = BTreeMap::new();
    let mut dirs = Vec::new();
    let mut tiers = DataTiers::default();
    let mut targets = BTreeMap::new();
    for p in meta["packages"]
        .as_array()
        .ok_or("cargo metadata: no packages")?
    {
        let (Some(id), Some(name), Some(manifest)) = (
            p["id"].as_str(),
            p["name"].as_str(),
            p["manifest_path"].as_str(),
        ) else {
            continue;
        };
        if !members.contains(id) {
            continue;
        }
        name_of.insert(id.to_owned(), name.to_owned());
        targets.insert(name.to_owned(), test_targets(p));
        for (feature, crates) in [
            ("retail-dats", &mut tiers.retail_dats),
            ("retail-corpus", &mut tiers.retail_corpus),
            ("real-content", &mut tiers.real_content),
        ] {
            if p["features"].get(feature).is_some() {
                crates.insert(name.to_owned());
            }
        }
        let dir = Path::new(manifest)
            .parent()
            .map(|d| norm(&d.to_string_lossy()))
            .unwrap_or_default();
        dirs.push((name.to_owned(), dir));
    }
    let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut build_deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for node in meta["resolve"]["nodes"].as_array().into_iter().flatten() {
        let Some(name) = node["id"].as_str().and_then(|id| name_of.get(id)) else {
            continue;
        };
        let set = deps.entry(name.clone()).or_default();
        let built = build_deps.entry(name.clone()).or_default();
        for d in node["deps"].as_array().into_iter().flatten() {
            if let Some(dep) = d["pkg"].as_str().and_then(|id| name_of.get(id)) {
                set.insert(dep.clone());
                if built_with(d) {
                    built.insert(dep.clone());
                }
            }
        }
    }
    Ok(Workspace {
        dirs,
        deps,
        build_deps,
        tiers,
        test_targets: targets,
    })
}

/// Whether a dependency of `cargo metadata`'s resolve graph is in the build, not only in the
/// tests': one of its kinds is normal (no kind) or a build script's. Without kinds it counts.
fn built_with(dep: &serde_json::Value) -> bool {
    dep["dep_kinds"]
        .as_array()
        .is_none_or(|ks| ks.iter().any(|k| k["kind"].as_str() != Some("dev")))
}

/// What a set of changed files selects.
#[derive(Debug, Default, PartialEq, Eq)]
struct Selection {
    /// Crates holding a changed file: linted and tested.
    changed: BTreeSet<String>,
    /// Whether a workspace-level file changed: every crate is linted.
    workspace_file: bool,
}

/// The crates the changed files (absolute, normalised) belong to. `dirs` is each crate's
/// normalised directory; the longest one that holds a file owns it, so a nested crate is not
/// mistaken for its parent's.
fn select(files: &[String], ws_dir: &str, dirs: &[(String, String)]) -> Selection {
    let mut sel = Selection::default();
    for f in files {
        let owner = dirs
            .iter()
            .filter(|(_, d)| f.starts_with(&format!("{d}/")))
            .max_by_key(|(_, d)| d.len());
        if let Some((name, _)) = owner {
            sel.changed.insert(name.clone());
        } else if let Some(rel) = f.strip_prefix(&format!("{ws_dir}/")) {
            if WORKSPACE_FILES.iter().any(|w| norm(w) == rel) {
                sel.workspace_file = true;
            }
        }
    }
    sel
}

/// Every crate that depends on one of `roots`, directly or through others, `roots` excluded.
fn reverse_dependents(
    roots: &BTreeSet<String>,
    deps: &BTreeMap<String, BTreeSet<String>>,
) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = roots.clone();
    loop {
        let more: Vec<String> = deps
            .iter()
            .filter(|(k, ds)| !found.contains(*k) && ds.iter().any(|d| found.contains(d)))
            .map(|(k, _)| k.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        found.extend(more);
    }
    found.difference(roots).cloned().collect()
}

/// What the changed files were taken against.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ChangedFrom {
    /// `HEAD` descends from the base: the merge base, which is the base itself.
    MergeBase(String),
    /// `HEAD` does not descend from the base (a fold rewrote it): the base's own tree, since the
    /// merge base would lie before every commit the rewrite replaced.
    BaseTree,
}

/// The changed files, absolute and normalised, and what they were taken against; or why they could
/// not be listed.
fn changed_files(ws: &Path, base: &str) -> Result<(ChangedFrom, Vec<String>), String> {
    let top = git(ws, &["rev-parse", "--show-toplevel"]).ok_or("not a git checkout")?;
    let top = norm(top.trim());
    let from = if git(ws, &["merge-base", "--is-ancestor", base, "HEAD"]).is_some() {
        let merge_base = git(ws, &["merge-base", "HEAD", base])
            .ok_or_else(|| format!("no merge base between HEAD and {base}"))?;
        ChangedFrom::MergeBase(merge_base.trim().to_owned())
    } else {
        git(
            ws,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{base}^{{commit}}"),
            ],
        )
        .ok_or_else(|| format!("{base} names no commit"))?;
        ChangedFrom::BaseTree
    };
    let against = match &from {
        ChangedFrom::MergeBase(c) => c.as_str(),
        ChangedFrom::BaseTree => base,
    };
    let mut rel: Vec<String> = Vec::new();
    for args in [
        &["diff", "--name-only", against][..],
        &["ls-files", "--others", "--exclude-standard", "--full-name"],
    ] {
        let out = git(ws, args).ok_or_else(|| format!("git {} failed", args.join(" ")))?;
        rel.extend(out.lines().filter(|l| !l.is_empty()).map(str::to_owned));
    }
    // `ls-files` lists paths relative to the directory it runs in unless `--full-name`; both
    // lists are relative to the top of the checkout.
    let files = rel
        .into_iter()
        .map(|r| norm(&format!("{top}/{r}")))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    Ok((from, files))
}

fn value_of<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

/// The `-p`/`--package` names on the command line.
fn packages(args: &[String]) -> Vec<String> {
    args.iter()
        .enumerate()
        .filter(|(_, a)| *a == "-p" || *a == "--package")
        .filter_map(|(i, _)| args.get(i + 1).cloned())
        .collect()
}

fn step(name: impl Into<String>, ok: bool, detail: impl Into<String>) -> Report {
    Report::new(name, if ok { Outcome::Pass } else { Outcome::Fail }, detail)
}

/// `-p a -p b ...` for cargo.
fn package_args(names: &BTreeSet<String>) -> Vec<&str> {
    names.iter().flat_map(|n| ["-p", n.as_str()]).collect()
}

/// The [`TEST_FEATURES`] of `crates`, as cargo names one crate's feature.
fn test_features(crates: &BTreeSet<String>) -> Vec<String> {
    TEST_FEATURES
        .iter()
        .filter(|(krate, _)| crates.contains(*krate))
        .map(|(krate, feature)| format!("{krate}/{feature}"))
        .collect()
}

/// `cargo test`'s arguments for `tested`, with `features` on ([`test_features`]).
fn test_args<'a>(
    profile: Profile,
    tested: &'a BTreeSet<String>,
    features: &'a str,
) -> Vec<&'a str> {
    let mut argv = profile.cargo_args().to_vec();
    if !features.is_empty() {
        argv.extend(["--features", features]);
    }
    argv.extend(package_args(tested));
    argv
}

/// Each of [`TESTS_WITHOUT_FEATURE`] whose crate is tested: the crate, and `cargo test`'s arguments.
fn without_feature_args(
    profile: Profile,
    tested: &BTreeSet<String>,
) -> Vec<(&'static str, Vec<&'static str>)> {
    TESTS_WITHOUT_FEATURE
        .iter()
        .filter(|(krate, _, _)| tested.contains(*krate))
        .map(|(krate, target, test)| {
            let mut argv = profile.cargo_args().to_vec();
            argv.extend(["-p", krate, "--test", target, "--", test]);
            (*krate, argv)
        })
        .collect()
}

/// A line for each of `tested` that has test targets and none of whose tests `ran`, naming the
/// targets and the features they need.
fn nothing_ran(
    tested: &BTreeSet<String>,
    targets: &BTreeMap<String, Vec<TestTarget>>,
    ran: &BTreeMap<String, u64>,
) -> Vec<String> {
    let none = |krate: &&String| ran.get(*krate).is_none_or(|n| *n == 0);
    tested
        .iter()
        .filter(none)
        .filter_map(|krate| Some((krate, targets.get(krate)?)))
        .filter(|(_, targets)| !targets.is_empty())
        .map(|(krate, targets)| {
            let targets: Vec<String> = targets
                .iter()
                .map(|t| match t.features.as_slice() {
                    [] => t.name.clone(),
                    needs => format!("{} (needs {})", t.name, needs.join(", ")),
                })
                .collect();
            format!(
                "0 tests ran in {krate}, which has test targets: {}",
                targets.join(", ")
            )
        })
        .collect()
}

/// The line for a base nothing differs from: `itself` when it is `HEAD`'s own commit.
fn nothing_changed(base: &str, itself: bool) -> String {
    if itself {
        format!("0 files changed: compared with itself ({base} is the commit checked out)")
    } else {
        format!("0 files changed since {base}")
    }
}

/// The features clippy turns on, so that the data tests are linted too: they only select targets,
/// so nothing needs the data. Each is on in every linted crate that has it (cargo refuses a feature
/// no selected crate has). The [`TEST_FEATURES`] are on with them.
fn clippy_features(linted: &BTreeSet<String>, tiers: &DataTiers) -> String {
    [
        ("retail-dats", &tiers.retail_dats),
        ("retail-corpus", &tiers.retail_corpus),
        ("real-content", &tiers.real_content),
    ]
    .into_iter()
    .filter(|(_, crates)| !linted.is_disjoint(crates))
    .map(|(feature, _)| feature.to_owned())
    .chain(test_features(linted))
    .collect::<Vec<_>>()
    .join(",")
}

/// Clippy's arguments for `linted`: every target, with `features` on ([`clippy_features`]).
fn clippy_args<'a>(linted: &'a BTreeSet<String>, features: &'a str) -> Vec<&'a str> {
    let mut argv = vec!["clippy", "--all-targets", "--no-deps"];
    if !features.is_empty() {
        argv.extend(["--features", features]);
    }
    argv.extend(package_args(linted));
    argv.extend(["--", "-D", "warnings"]);
    argv
}

/// The crates of `selected` that `game` covers, and the ones it leaves out.
fn keep_game(game: Game, selected: BTreeSet<String>) -> (BTreeSet<String>, BTreeSet<String>) {
    selected.into_iter().partition(|c| game.covers(c))
}

/// The browser clients linted for the browser: those `game` covers that are a tested crate or whose
/// build (`build_deps`, tests' dependencies left out) takes one in; every one when a
/// workspace-level file changed.
fn browser_lint(
    tested: &BTreeSet<String>,
    workspace_file: bool,
    build_deps: &BTreeMap<String, BTreeSet<String>>,
    game: Game,
) -> Vec<&'static str> {
    let reached = reverse_dependents(tested, build_deps);
    BROWSER_PACKAGES
        .iter()
        .copied()
        .filter(|p| game.covers(p))
        .filter(|p| workspace_file || tested.contains(*p) || reached.contains(*p))
        .collect()
}

/// The crates of the main workspace the launcher app takes by path, by name: each dependency of
/// its manifest `text` given as `<name> = { path = ... }`.
fn launcher_deps(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|l| {
            let (name, rest) = l.split_once('=')?;
            let name = name.trim();
            let plain = !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            (plain && rest.contains("path =")).then(|| name.to_owned())
        })
        .collect()
}

/// Whether the change reaches the launcher app: a file of its own changed (`relative`, from the
/// workspace's folder: in `launcher/` but not in `launcher/crates/`, whose crates are the main
/// workspace's), or one of the crates it takes (`deps`) is among `reached`, the crates the change
/// made or reached.
fn reaches_launcher(
    relative: &[String],
    reached: &BTreeSet<String>,
    deps: &BTreeSet<String>,
) -> bool {
    let own = format!("{LAUNCHER}/");
    let members = format!("{LAUNCHER}/crates/");
    relative
        .iter()
        .any(|f| f.starts_with(&own) && !f.starts_with(&members))
        || reached.iter().any(|c| deps.contains(c))
}

/// Clippy's arguments for the browser clients, as CI's web job runs it.
fn browser_clippy_args<'a>(packages: &[&'a str]) -> Vec<&'a str> {
    let mut argv = vec!["clippy", "--locked"];
    argv.extend(packages.iter().flat_map(|p| ["-p", *p]));
    argv.extend(["--target", BROWSER_TARGET, "--", "-D", "warnings"]);
    argv
}

/// `KEY=VALUE` lines as pairs; a line without `=` is not one.
fn env_pairs(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| !k.trim().is_empty())
        .map(|(k, v)| (k.trim().to_owned(), v.to_owned()))
        .collect()
}

/// Clippy over the browser clients `packages`, in the environment the web client's developer runner
/// prints for its plugin engine's C++, without a compiler cache: the C build would put one in front
/// of zig, which it cannot run.
fn browser_clippy(ws: &Path, profile: Profile, packages: &[&str]) -> Report {
    let name = "cargo clippy --target wasm32 -D warnings";
    let mut argv = vec!["run", "-q"];
    argv.extend_from_slice(profile.cargo_args());
    argv.extend(["-p", "dereth-web-dev", "--", "--print-env"]);
    println!("$ cargo {}", argv.join(" "));
    let env = match Command::new("cargo").args(&argv).current_dir(ws).output() {
        Ok(out) if out.status.success() => env_pairs(&String::from_utf8_lossy(&out.stdout)),
        Ok(out) => {
            return step(
                name,
                false,
                format!(
                    "the browser build's environment: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            )
        }
        Err(e) => return step(name, false, format!("cargo run dereth-web-dev: {e}")),
    };
    let argv = browser_clippy_args(packages);
    println!("$ cargo {}", argv.join(" "));
    let ok = Command::new("cargo")
        .args(&argv)
        .envs(env)
        .env_remove("RUSTC_WRAPPER")
        .current_dir(ws)
        .status()
        .is_ok_and(|s| s.success());
    step(name, ok, packages.join(", "))
}

/// The command that runs `pkg`'s `gpu` test binary on a hardware device: the sweep's sharded run
/// when the sweep finds the crate (`swept`), else cargo's, with the features the binary needs.
fn gpu_command(pkg: &str, swept: bool, features: &[String], profile: Profile) -> String {
    if swept {
        let debug = if profile == Profile::Dev {
            " --debug"
        } else {
            ""
        };
        return format!(
            "DERETH_TEST_GPU=hardware cargo xtask sweep --shard-binary {pkg}:gpu{debug}"
        );
    }
    let mut argv = vec!["cargo", "test"];
    argv.extend_from_slice(profile.cargo_args());
    argv.extend(["-p", pkg]);
    let features = features.join(",");
    if !features.is_empty() {
        argv.extend(["--features", &features]);
    }
    argv.extend(["--test", "gpu", "--", "--test-threads=1"]);
    argv.join(" ")
}

/// For each of `tested` with a `gpu` test binary, the command that runs it ([`gpu_command`]).
fn gpu_commands(
    ws: &Path,
    tested: &BTreeSet<String>,
    dirs: &[(String, String)],
    profile: Profile,
) -> Vec<String> {
    dirs.iter()
        .filter(|(name, _)| tested.contains(name))
        .filter(|(_, dir)| Path::new(dir).join("tests/gpu/main.rs").is_file())
        .map(|(name, dir)| {
            let swept = norm(&crate::sweep::crate_dir(ws, name).to_string_lossy()) == *dir;
            let features = crate::sweep::shard::tier_features(Path::new(dir), "gpu");
            gpu_command(name, swept, &features, profile)
        })
        .collect()
}

pub fn check(args: &[String]) -> i32 {
    let ws = workspace_root();
    let profile = Profile::from_args(args);
    let game = match Game::from_args(args) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("check: {e}");
            return 2;
        }
    };
    let meta = match workspace(&ws) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("check: {e}");
            return 2;
        }
    };
    let all: BTreeSet<String> = meta.dirs.iter().map(|(n, _)| n.clone()).collect();

    let named = packages(args);
    let mut relative: Vec<String> = Vec::new();
    let mut workspace_file = false;
    // What this run did not check, said after the table.
    let mut unchecked: Vec<String> = Vec::new();
    // The crates the change made or reached, as the launcher app takes them in.
    let reached: BTreeSet<String>;
    let (tested, linted) = if named.is_empty() {
        let base = match base_ref(&ws, value_of(args, "--base")) {
            Ok(b) => b,
            Err(tried) => {
                eprintln!(
                    "check: no base branch found (tried {}); name one with --base <ref> or \
                     XTASK_BASE, or name the crates with -p",
                    tried.join(", ")
                );
                return 2;
            }
        };
        if let Base::Nearest { name, measured } = &base {
            let found: Vec<String> = measured
                .iter()
                .filter_map(|(c, n)| Some(format!("{c} {}", (*n)?)))
                .collect();
            println!(
                "check: base {name}, the nearest of the branches work is made from (commits \
                 since each: {})",
                found.join(", ")
            );
        }
        let base = base.name().to_owned();
        let (from, files) = match changed_files(&ws, &base) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("check: {e}");
                return 2;
            }
        };
        match &from {
            ChangedFrom::MergeBase(c) => println!(
                "check: {} file(s) changed since {base} (merge base {})",
                files.len(),
                &c[..c.len().min(10)]
            ),
            ChangedFrom::BaseTree => println!(
                "check: {} file(s) differ from {base}'s tree (HEAD does not descend from it, as \
                 after a fold, so the two trees are compared)",
                files.len()
            ),
        }
        if files.is_empty() {
            let commit = |r: &str| git(&ws, &["rev-parse", &format!("{r}^{{commit}}")]);
            unchecked.push(nothing_changed(&base, commit(&base) == commit("HEAD")));
        }
        let ws_dir = norm(&ws.to_string_lossy());
        relative = files
            .iter()
            .filter_map(|f| f.strip_prefix(&format!("{ws_dir}/")))
            .map(str::to_owned)
            .collect();
        let sel = select(&files, &ws_dir, &meta.dirs);
        workspace_file = sel.workspace_file;
        reached = &sel.changed | &reverse_dependents(&sel.changed, &meta.deps);
        let mut linted = sel.changed.clone();
        if sel.workspace_file {
            println!("  a workspace-level file changed: clippy covers every crate");
            linted = all.clone();
        } else {
            let rdeps = reverse_dependents(&sel.changed, &meta.deps);
            if !rdeps.is_empty() {
                println!(
                    "  reverse dependents, linted but not tested ({}): {}",
                    rdeps.len(),
                    rdeps.iter().cloned().collect::<Vec<_>>().join(", ")
                );
            }
            linted.extend(rdeps);
        }
        (sel.changed, linted)
    } else {
        let unknown: Vec<&String> = named.iter().filter(|n| !all.contains(*n)).collect();
        if !unknown.is_empty() {
            eprintln!("check: not a workspace crate: {unknown:?}");
            return 2;
        }
        let set: BTreeSet<String> = named.into_iter().collect();
        reached = set.clone();
        (set.clone(), set)
    };
    let (tested, left_out) = keep_game(game, tested);
    let (linted, _) = keep_game(game, linted);
    if !left_out.is_empty() {
        println!(
            "  left out by {} {}: {}",
            crate::game::FLAG,
            if game.dereth() { "dereth" } else { "auberean" },
            left_out.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    if tested.is_empty() {
        println!("  no crate changed: clippy and the tests are not run, the lints are");
    } else {
        println!(
            "  changed, linted and tested ({}): {}",
            tested.len(),
            tested.iter().cloned().collect::<Vec<_>>().join(", ")
        );
    }

    let watchers = watching(WATCHERS, &tested, &relative, game);
    for w in &watchers {
        println!(
            "  also tested, for what it checks: {}'s {}::",
            w.package, w.module
        );
    }
    let browser = browser_lint(&tested, workspace_file, &meta.build_deps, game);
    if !browser.is_empty() {
        println!("  also linted for {BROWSER_TARGET}: {}", browser.join(", "));
    }
    let gpu = gpu_commands(&ws, &tested, &meta.dirs, profile);
    let launcher = ws.join(LAUNCHER);
    let launcher_reached = std::fs::read_to_string(launcher.join("Cargo.toml"))
        .is_ok_and(|text| reaches_launcher(&relative, &reached, &launcher_deps(&text)));
    if launcher_reached {
        println!(
            "  the launcher app, a workspace of its own, is reached: its clippy and tests run too"
        );
    }

    let mut reports = Vec::new();
    if !linted.is_empty() {
        let features = clippy_features(&linted, &meta.tiers);
        let argv = clippy_args(&linted, &features);
        reports.push(step(
            "cargo clippy -D warnings",
            run(&ws, "cargo", &argv),
            format!("{} crate(s)", linted.len()),
        ));
    }
    if !tested.is_empty() {
        let features = test_features(&tested).join(",");
        let argv = test_args(profile, &tested, &features);
        let done = counted::run(&ws, &argv, &meta.dirs);
        // A failure ends the run before the crates after it, and is reported as one.
        if done.ok {
            unchecked.extend(nothing_ran(&tested, &meta.test_targets, &done.ran));
        }
        reports.push(step(
            "cargo test",
            done.ok,
            format!(
                "{} crate(s), {} test(s), no data",
                tested.len(),
                done.ran.values().sum::<u64>()
            ),
        ));
    }
    for (krate, argv) in without_feature_args(profile, &tested) {
        let done = counted::run(&ws, &argv, &meta.dirs);
        let ran: u64 = done.ran.values().sum();
        let test = argv.last().copied().unwrap_or_default();
        if done.ok && ran == 0 {
            unchecked.push(format!("0 tests ran of {test}"));
        }
        reports.push(step(
            format!("cargo test {krate}, a feature off"),
            done.ok,
            format!("{ran} test(s)"),
        ));
    }
    for w in &watchers {
        let rest = w.test_args();
        let mut argv = profile.cargo_args().to_vec();
        argv.extend(rest.iter().map(String::as_str));
        let done = counted::run(&ws, &argv, &meta.dirs);
        let ran: u64 = done.ran.values().sum();
        if done.ok && ran == 0 {
            unchecked.push(format!("0 tests ran of {}'s {}::", w.package, w.module));
        }
        reports.push(step(
            format!("cargo test {} {}::", w.package, w.module),
            done.ok,
            format!("{ran} test(s); what it checks changed"),
        ));
    }
    if !browser.is_empty() {
        reports.push(browser_clippy(&ws, profile, &browser));
    }
    if launcher_reached {
        let mut argv = vec!["clippy"];
        argv.extend_from_slice(profile.cargo_args());
        argv.extend(["--all-targets", "--", "-D", "warnings"]);
        reports.push(step(
            "launcher: cargo clippy -D warnings",
            run(&launcher, "cargo", &argv),
            "its own workspace",
        ));
        let mut argv = vec!["test"];
        argv.extend_from_slice(profile.cargo_args());
        reports.push(step(
            "launcher: cargo test",
            run(&launcher, "cargo", &argv),
            "its own workspace",
        ));
    }
    reports.extend(crate::cheap_lints());
    let code = print_table("xtask check -- before each commit", &reports);
    if !gpu.is_empty() {
        println!(
            "\n  Not run here: the tests on a graphics device of the crates changed. On a machine \
             with a hardware device:"
        );
        for c in &gpu {
            println!("    {c}");
        }
    }
    if !unchecked.is_empty() {
        println!();
        for line in &unchecked {
            println!("  {line}");
        }
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs() -> Vec<(String, String)> {
        [
            ("dereth-client", "/w/dereth/client"),
            ("dereth-ui", "/w/dereth/client/crates/ui"),
            ("dereth-primitives", "/w/core/primitives"),
            ("empyrean-world", "/w/empyrean/crates/world"),
        ]
        .iter()
        .map(|(n, d)| ((*n).to_owned(), (*d).to_owned()))
        .collect()
    }

    fn files(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| norm(p)).collect()
    }

    /// **`--game` keeps one game's crates of a selection and names the rest**; with both games
    /// nothing is left out.
    #[test]
    fn the_game_filter_keeps_one_games_crates_and_names_the_rest() {
        let selected: BTreeSet<String> = [
            "dereth-dat",
            "empyrean-world",
            "xtask",
            "auberean-dat",
            "yalain",
            "athenaeum-cli",
        ]
        .map(str::to_owned)
        .into_iter()
        .collect();
        let names = |s: BTreeSet<String>| s.into_iter().collect::<Vec<_>>();
        let (kept, out) = keep_game(Game::Auberean, selected.clone());
        assert_eq!(names(kept), ["athenaeum-cli", "auberean-dat", "yalain"]);
        assert_eq!(names(out), ["dereth-dat", "empyrean-world", "xtask"]);
        let (kept, out) = keep_game(Game::Dereth, selected.clone());
        assert_eq!(names(kept), ["dereth-dat", "empyrean-world", "xtask"]);
        assert_eq!(names(out), ["athenaeum-cli", "auberean-dat", "yalain"]);
        // Negative control: the default keeps the selection whole.
        let (kept, out) = keep_game(Game::All, selected.clone());
        assert_eq!(kept, selected);
        assert!(out.is_empty());
    }

    /// **A file belongs to the innermost crate that holds it**, a file outside every crate
    /// selects none, and only the workspace-level files widen the lint to every crate.
    #[test]
    fn a_changed_file_selects_the_innermost_crate_that_holds_it() {
        let sel = select(
            &files(&[
                "/w/dereth/client/crates/ui/src/lib.rs",
                "/w/empyrean/crates/world/tests/cpu/main.rs",
            ]),
            "/w",
            &dirs(),
        );
        assert_eq!(
            sel.changed.into_iter().collect::<Vec<_>>(),
            ["dereth-ui", "empyrean-world"],
            "the client's nested crate, not the client"
        );
        assert!(!sel.workspace_file);

        let none = select(
            &files(&[
                "/w/README.md",
                "/elsewhere/notes.md",
                "/w/core/primitivesx/a.rs",
            ]),
            "/w",
            &dirs(),
        );
        assert_eq!(none, Selection::default(), "no crate holds these");

        let lock = select(&files(&["/w/Cargo.lock"]), "/w", &dirs());
        assert!(lock.workspace_file && lock.changed.is_empty());
        let nested_manifest = select(&files(&["/w/dereth/client/Cargo.toml"]), "/w", &dirs());
        assert!(
            !nested_manifest.workspace_file,
            "a crate's manifest is that crate's"
        );
        assert!(nested_manifest.changed.contains("dereth-client"));
    }

    /// Reverse dependents are found through intermediate crates and never include the roots.
    #[test]
    fn reverse_dependents_are_transitive_and_exclude_the_changed_crates() {
        let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut edge = |k: &str, d: &[&str]| {
            deps.insert(k.to_owned(), d.iter().map(|s| (*s).to_owned()).collect());
        };
        edge("primitives", &[]);
        edge("dat", &["primitives"]);
        edge("client", &["dat"]);
        edge("ui", &["primitives"]);
        edge("unrelated", &[]);
        let roots: BTreeSet<String> = ["dat".to_owned()].into();
        assert_eq!(
            reverse_dependents(&roots, &deps)
                .into_iter()
                .collect::<Vec<_>>(),
            ["client"]
        );
        let roots: BTreeSet<String> = ["primitives".to_owned()].into();
        assert_eq!(
            reverse_dependents(&roots, &deps)
                .into_iter()
                .collect::<Vec<_>>(),
            ["client", "dat", "ui"]
        );
        assert!(reverse_dependents(&BTreeSet::new(), &deps).is_empty());
    }

    /// The crates the launcher app takes by path are read from its manifest, its own crate and the
    /// main workspace's alike, and nothing else is: not a crate from the registry, not a key of
    /// another table.
    #[test]
    fn the_launchers_path_dependencies_are_read_from_its_manifest() {
        let text = "[package]\nname = \"dereth-launcher\"\n\n[dependencies]\n\
                    dereth-launch = { path = \"crates/launch\" }\n\
                    dereth-pack = { path = \"../core/pack\" }\n\
                    tauri = { version = \"2\", features = [] }\n\
                    # dereth-commented = { path = \"../x\" }\n\
                    [dev-dependencies]\n\
                    dereth-dat = { path = \"../core/dat\", features = [\"test-support\"] }\n";
        assert_eq!(
            launcher_deps(text).into_iter().collect::<Vec<_>>(),
            ["dereth-dat", "dereth-launch", "dereth-pack"]
        );
        // The real manifest names the crates the main workspace shares with it.
        let real = std::fs::read_to_string(workspace_root().join(LAUNCHER).join("Cargo.toml"))
            .expect("the launcher's manifest");
        let deps = launcher_deps(&real);
        for name in [
            "dereth-launch",
            "dereth-pack",
            "dereth-datfetch",
            "dereth-dat",
        ] {
            assert!(deps.contains(name), "{name} in {deps:?}");
        }
    }

    /// **The launcher app is checked when the change reaches it**: a file of its own, or a crate
    /// it takes in (changed, or reached through one that changed); not a file of its `crates/`
    /// alone (they are the main workspace's, and reach it as crates), nor an unrelated crate.
    #[test]
    fn a_change_reaches_the_launcher_through_its_own_files_or_the_crates_it_takes() {
        let deps: BTreeSet<String> = ["dereth-launch".to_owned(), "dereth-pack".to_owned()].into();
        let crates =
            |c: &[&str]| -> BTreeSet<String> { c.iter().map(|s| (*s).to_owned()).collect() };
        let rel = |p: &[&str]| -> Vec<String> { p.iter().map(|s| (*s).to_owned()).collect() };
        assert!(reaches_launcher(
            &rel(&["launcher/src/main.rs"]),
            &crates(&[]),
            &deps
        ));
        assert!(reaches_launcher(
            &rel(&["launcher/web/app.js"]),
            &crates(&[]),
            &deps
        ));
        assert!(reaches_launcher(
            &rel(&["launcher/Cargo.lock"]),
            &crates(&[]),
            &deps
        ));
        assert!(reaches_launcher(
            &rel(&[]),
            &crates(&["dereth-pack"]),
            &deps
        ));
        assert!(!reaches_launcher(
            &rel(&["launcher/crates/launch/src/lib.rs"]),
            &crates(&["empyrean-world"]),
            &deps
        ));
        assert!(!reaches_launcher(
            &rel(&["launchers.md", "core/pack/README.md"]),
            &crates(&["dereth-client"]),
            &deps
        ));
    }

    /// **Clippy lints the retail-dats tests of the crates that have them**: the feature is asked
    /// for when a linted crate has it, and not when none does, which cargo would refuse.
    #[test]
    fn clippy_turns_retail_dats_on_when_a_linted_crate_has_it() {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|s| (*s).to_owned()).collect()
        };
        let mut tiers = DataTiers {
            retail_dats: set(&["dereth-client", "dereth-scene"]),
            ..DataTiers::default()
        };
        let linted = set(&["dereth-client", "dereth-primitives"]);
        let features = clippy_features(&linted, &tiers);
        assert_eq!(
            clippy_args(&linted, &features),
            [
                "clippy",
                "--all-targets",
                "--no-deps",
                "--features",
                "retail-dats",
                "-p",
                "dereth-client",
                "-p",
                "dereth-primitives",
                "--",
                "-D",
                "warnings"
            ]
        );
        let without = set(&["dereth-primitives"]);
        let features = clippy_features(&without, &tiers);
        assert!(!clippy_args(&without, &features).contains(&"--features"));
        tiers.retail_corpus = set(&["dereth-client"]);
        assert_eq!(
            clippy_features(&linted, &tiers),
            "retail-dats,retail-corpus"
        );
        tiers.retail_dats = set(&[]);
        assert_eq!(clippy_features(&linted, &tiers), "retail-corpus");
    }

    /// **Clippy lints the server's data tests**, also when the crate that has them only depends on
    /// a changed one.
    #[test]
    fn clippy_turns_real_content_on_when_a_linted_crate_has_it() {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|s| (*s).to_owned()).collect()
        };
        let tiers = DataTiers {
            retail_dats: set(&["dereth-client"]),
            real_content: set(&["empyrean-command", "empyrean-world"]),
            ..DataTiers::default()
        };
        let features = |linted: &[&str]| clippy_features(&set(linted), &tiers);
        assert_eq!(
            features(&["dereth-rules", "empyrean-command"]),
            "real-content"
        );
        assert_eq!(
            features(&["dereth-client", "empyrean-world"]),
            "retail-dats,real-content"
        );
        assert_eq!(features(&["dereth-client"]), "retail-dats");
    }

    /// **A changed crate's tests behind a feature run and are linted**, the feature on in that crate
    /// alone; a run over crates without one names no feature.
    #[test]
    fn a_crates_tests_behind_a_feature_are_run_and_linted() {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|s| (*s).to_owned()).collect()
        };
        let tested = set(&["dereth-rules", "dereth-scene", "yalain-store"]);
        let features = test_features(&tested).join(",");
        assert_eq!(features, "dereth-scene/remaster,yalain-store/sqlite");
        let argv = test_args(Profile::Dev, &tested, &features);
        assert_eq!(
            argv[argv.len() - 8..],
            [
                "--features",
                "dereth-scene/remaster,yalain-store/sqlite",
                "-p",
                "dereth-rules",
                "-p",
                "dereth-scene",
                "-p",
                "yalain-store"
            ]
        );
        assert!(!test_args(Profile::Dev, &set(&["dereth-rules"]), "").contains(&"--features"));
        let tiers = DataTiers {
            retail_dats: set(&["dereth-scene"]),
            ..DataTiers::default()
        };
        assert_eq!(
            clippy_features(&tested, &tiers),
            "retail-dats,dereth-scene/remaster,yalain-store/sqlite"
        );
    }

    /// **A test of the build without a feature runs in a second build**, the feature off, when its
    /// own crate changed and not for another's change.
    #[test]
    fn a_test_of_the_build_without_a_feature_runs_when_its_crate_changed() {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|s| (*s).to_owned()).collect()
        };
        let runs = without_feature_args(Profile::Dev, &set(&["dereth-horizon", "dereth-ui"]));
        assert_eq!(
            runs,
            [(
                "dereth-horizon",
                vec![
                    "-p",
                    "dereth-horizon",
                    "--test",
                    "cpu",
                    "--",
                    "windows::settings::without_the_remaster_the_client_page_has_none_of_its_boxes"
                ]
            )]
        );
        assert!(without_feature_args(Profile::Dev, &set(&["dereth-client-contract"])).is_empty());
        for (krate, _, _) in TESTS_WITHOUT_FEATURE {
            assert!(!test_features(&set(&[krate])).is_empty(), "{krate}");
        }
    }

    /// **Every feature named for its tests is one its crate has**, so a rename can't fail every
    /// check of the crate.
    #[test]
    fn every_test_feature_is_one_its_crate_has() {
        let meta = Command::new("cargo")
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .current_dir(workspace_root())
            .output()
            .expect("cargo metadata");
        let meta: serde_json::Value = serde_json::from_slice(&meta.stdout).expect("json");
        let packages = meta["packages"].as_array().expect("packages");
        for (krate, feature) in TEST_FEATURES {
            let has = packages
                .iter()
                .any(|p| p["name"] == *krate && p["features"].get(feature).is_some());
            assert!(has, "{krate} has the feature {feature}");
        }
    }

    /// **A changed crate with test targets none of whose tests ran is named**, with what its
    /// targets need; one with tests that ran, or with no test target, is not.
    #[test]
    fn a_crate_with_test_targets_and_no_test_run_is_named() {
        let targets = |list: serde_json::Value| test_targets(&serde_json::json!({"targets": list}));
        let by_crate = BTreeMap::from([
            (
                "gated".to_owned(),
                targets(serde_json::json!([
                    {"name": "gated", "kind": ["lib"]},
                    {"name": "cpu", "kind": ["test"], "required-features": ["sqlite"]},
                    {"name": "all", "kind": ["test"]},
                ])),
            ),
            (
                "ran".to_owned(),
                targets(serde_json::json!([{"name": "cpu", "kind": ["test"]}])),
            ),
            (
                "bare".to_owned(),
                targets(serde_json::json!([{"name": "bare", "kind": ["lib"]}])),
            ),
        ]);
        let tested: BTreeSet<String> = by_crate.keys().cloned().collect();
        let ran = BTreeMap::from([("ran".to_owned(), 4), ("gated".to_owned(), 0)]);
        assert_eq!(
            nothing_ran(&tested, &by_crate, &ran),
            ["0 tests ran in gated, which has test targets: cpu (needs sqlite), all"]
        );
        assert_eq!(nothing_ran(&tested, &by_crate, &BTreeMap::new()).len(), 2);
    }

    /// **A base that is the commit checked out is said to be itself.**
    #[test]
    fn a_base_nothing_differs_from_is_said_to_be_the_branch_itself_when_it_is() {
        assert_eq!(
            nothing_changed("origin/x", true),
            "0 files changed: compared with itself (origin/x is the commit checked out)"
        );
        assert_eq!(nothing_changed("main", false), "0 files changed since main");
    }

    /// **A change to the world database's crate or to Athenaeum's format reference tests the
    /// format reference**, and a change elsewhere does not; nor does one whose crate is tested
    /// whole already, or one `--game` leaves the watcher out of.
    #[test]
    fn a_change_to_the_rows_athenaeum_describes_runs_its_format_tests() {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|s| (*s).to_owned()).collect()
        };
        let format_of = |ws: Vec<&'static Watcher>| -> Vec<&'static Watcher> {
            ws.into_iter()
                .filter(|w| w.package == "athenaeum-foundry")
                .collect()
        };
        let packages =
            |ws: Vec<&'static Watcher>| format_of(ws).iter().map(|w| w.package).collect::<Vec<_>>();
        let rows = set(&["yalain-world-db"]);
        assert_eq!(
            packages(watching(WATCHERS, &rows, &[], Game::All)),
            ["athenaeum-foundry"]
        );
        let reference = files(&["athenaeum/FORMAT.md"]);
        assert_eq!(
            packages(watching(WATCHERS, &set(&[]), &reference, Game::Auberean)),
            ["athenaeum-foundry"],
            "the reference is in no crate"
        );
        let format = format_of(watching(WATCHERS, &rows, &[], Game::All))[0];
        assert_eq!(
            format.test_args(),
            ["-p", "athenaeum-foundry", "--test", "cpu", "--", "format::"]
        );

        // Negative controls.
        let elsewhere = set(&["yalain-world", "dereth-dat"]);
        let notes = files(&["athenaeum/README.md", "yalain/CHANGES.md"]);
        assert!(packages(watching(WATCHERS, &elsewhere, &notes, Game::All)).is_empty());
        let whole = set(&["yalain-world-db", "athenaeum-foundry"]);
        assert!(
            packages(watching(WATCHERS, &whole, &[], Game::All)).is_empty(),
            "its crate's tests run whole"
        );
        assert!(watching(WATCHERS, &rows, &reference, Game::Dereth).is_empty());
    }

    /// **A change to what Yalain's release declaration reads (its version, database schema,
    /// pinned world database or `yalain/releases.toml`) runs xtask's Yalain packaging tests**,
    /// which a world database bump otherwise reaches through no crate it changes; a change
    /// elsewhere does not, nor does a check of the first game alone.
    #[test]
    fn a_change_to_what_yalains_declaration_reads_runs_its_tests() {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|s| (*s).to_owned()).collect()
        };
        let declaration = |tested: &BTreeSet<String>, changed: &[String], game: Game| {
            watching(WATCHERS, tested, changed, game)
                .into_iter()
                .filter(|w| w.module == "package::yalain_tests")
                .collect::<Vec<_>>()
        };
        // A world database bump: the pin's crate and the release entry change.
        let bump = files(&[
            "yalain/releases.toml",
            "yalain/crates/world-db/src/release.rs",
        ]);
        let ran = declaration(&set(&["yalain-world-db"]), &bump, Game::All);
        assert_eq!(ran.len(), 1);
        assert_eq!(
            ran[0].test_args(),
            [
                "-p",
                "xtask",
                "--bin",
                "xtask",
                "--",
                "package::yalain_tests::"
            ]
        );
        for tested in [&["yalain"][..], &["yalain-store"][..]] {
            assert_eq!(declaration(&set(tested), &[], Game::Auberean).len(), 1);
        }
        assert_eq!(
            declaration(&set(&[]), &files(&["yalain/releases.toml"]), Game::Auberean).len(),
            1,
            "the entries are in no crate"
        );

        // Negative controls.
        assert!(declaration(&set(&["yalain-world", "dereth-dat"]), &[], Game::All).is_empty());
        assert!(declaration(&set(&["yalain-world-db"]), &bump, Game::Dereth).is_empty());
        assert!(
            declaration(&set(&["yalain-world-db", "xtask"]), &bump, Game::All).is_empty(),
            "xtask's tests run whole"
        );
    }

    /// **A change to what Empyrean's release declaration reads (its version, migrations, world
    /// pack, renamed keys or `empyrean/releases.toml`) runs xtask's package tests**, and a change
    /// elsewhere, or a check of the second game alone, does not.
    #[test]
    fn a_change_to_what_empyreans_declaration_reads_runs_its_tests() {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|s| (*s).to_owned()).collect()
        };
        let declaration = |tested: &BTreeSet<String>, changed: &[String], game: Game| {
            watching(WATCHERS, tested, changed, game)
                .into_iter()
                .filter(|w| w.module == "package::tests")
                .collect::<Vec<_>>()
        };
        let pack = files(&[
            "empyrean/releases.toml",
            "empyrean/crates/content/src/pack/format.rs",
        ]);
        let ran = declaration(&set(&["empyrean-content"]), &pack, Game::All);
        assert_eq!(ran.len(), 1);
        assert_eq!(
            ran[0].test_args(),
            ["-p", "xtask", "--bin", "xtask", "--", "package::tests::"]
        );
        for tested in ["empyrean-store", "empyrean-common", "empyrean-server"] {
            assert_eq!(
                declaration(&set(&[tested]), &[], Game::Dereth).len(),
                1,
                "{tested}"
            );
        }
        assert_eq!(
            declaration(&set(&[]), &files(&["empyrean/releases.toml"]), Game::Dereth).len(),
            1,
            "the entries are in no crate"
        );

        // Negative controls.
        let notes = files(&["empyrean/CHANGES.md", "empyrean/DIVERGENCES.md"]);
        assert!(declaration(&set(&["empyrean-world", "dereth-dat"]), &notes, Game::All).is_empty());
        assert!(declaration(&set(&["empyrean-content"]), &pack, Game::Auberean).is_empty());
        assert!(
            declaration(&set(&["empyrean-content", "xtask"]), &pack, Game::All).is_empty(),
            "xtask's tests run whole"
        );
    }

    /// **Every watcher names crates, a test module and files that exist**, so a rename can't
    /// leave it running no tests.
    #[test]
    fn every_watcher_names_tests_and_files_that_exist() {
        let root = workspace_root();
        let workspace = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
        // A workspace crate's directory, from its line in the workspace's dependencies.
        let dir_of = |name: &str| -> Option<String> {
            let line = workspace
                .lines()
                .find(|l| l.starts_with(&format!("{name} = ")))?;
            Some(
                line.split("path = \"")
                    .nth(1)?
                    .split('"')
                    .next()?
                    .to_owned(),
            )
        };
        for w in WATCHERS {
            let dir =
                dir_of(w.package).unwrap_or_else(|| panic!("{} is a workspace crate", w.package));
            let path = w.module.replace("::", "/");
            let (folder, root_file) = match w.test {
                Target::Tests(t) => (root.join(&dir).join("tests").join(t), "main.rs"),
                Target::Bin(_) => (root.join(&dir).join("src"), "main.rs"),
                Target::Lib => (root.join(&dir).join("src"), "lib.rs"),
            };
            // A module is its own file, or a folder's `mod.rs`.
            let module_file = |p: &str| {
                let file = folder.join(format!("{p}.rs"));
                if file.is_file() {
                    file
                } else {
                    folder.join(p).join("mod.rs")
                }
            };
            let file = module_file(&path);
            assert!(
                file.is_file(),
                "{}'s {:?}: {}",
                w.package,
                w.test,
                file.display()
            );
            // The module is declared in its parent: the target's root file, or the module above
            // it.
            let (parent, name) = match path.rsplit_once('/') {
                Some((p, n)) => (module_file(p), n),
                None => (folder.join(root_file), path.as_str()),
            };
            let declares = std::fs::read_to_string(&parent)
                .unwrap_or_else(|e| panic!("{}: {e}", parent.display()));
            assert!(
                declares.contains(&format!("mod {name};")),
                "{} declares mod {name}",
                parent.display()
            );
            for f in w.files {
                assert!(root.join(f).is_file(), "{f}");
            }
            for c in w.crates {
                // A dependency line names a library; a binary (Yalain's server) has only its
                // members entry and its own manifest.
                let member = || {
                    workspace
                        .lines()
                        .filter_map(|l| l.trim().strip_prefix('"')?.strip_suffix("\","))
                        .any(|dir| {
                            std::fs::read_to_string(root.join(dir).join("Cargo.toml")).is_ok_and(
                                |m| m.lines().any(|l| l.trim() == format!("name = \"{c}\"")),
                            )
                        })
                };
                assert!(dir_of(c).is_some() || member(), "{c} is a workspace crate");
            }
        }
    }

    fn measured(pairs: &[(&str, Option<usize>)]) -> Vec<(String, Option<usize>)> {
        pairs.iter().map(|(n, c)| ((*n).to_owned(), *c)).collect()
    }

    /// **The base is the nearest branch work is made from**: a branch made from `landed` is
    /// compared with `landed`, not with `main` and everything `landed` holds beyond it; on a tie
    /// the first listed wins, and a branch that does not exist is passed over.
    #[test]
    fn the_base_is_the_nearest_branch_work_is_made_from() {
        let from_landed = measured(&[
            ("main", Some(57)),
            ("origin/main", Some(57)),
            ("landed", None),
            ("origin/landed", Some(1)),
        ]);
        assert_eq!(nearest(&from_landed), Some(("origin/landed", 1)));
        let tie = measured(&[
            ("main", Some(3)),
            ("origin/main", Some(3)),
            ("landed", Some(3)),
        ]);
        assert_eq!(nearest(&tie), Some(("main", 3)));
        let trunk = measured(&[
            ("main", Some(90)),
            ("origin/main", Some(90)),
            ("origin/landed", Some(40)),
            ("origin/trunk", Some(2)),
        ]);
        assert_eq!(nearest(&trunk), Some(("origin/trunk", 2)));
        // A clone of the public repository has only `main`.
        let clone = measured(&[
            ("main", None),
            ("origin/main", Some(4)),
            ("landed", None),
            ("origin/landed", None),
        ]);
        assert_eq!(nearest(&clone), Some(("origin/main", 4)));
        // Negative control: nothing exists, nothing is chosen.
        assert_eq!(
            nearest(&measured(&[("main", None), ("landed", None)])),
            None
        );
    }

    /// **The candidates are `main` and `landed`, local and on the remote, then a branch's upstream
    /// when it tracks another branch, then the names given**, each once; a branch tracking its own
    /// name on the remote adds nothing.
    #[test]
    fn the_base_candidates_are_main_landed_a_foreign_upstream_and_the_names_given() {
        assert_eq!(
            base_candidates(None, None),
            ["main", "origin/main", "landed", "origin/landed"]
        );
        assert_eq!(
            base_candidates(Some("origin/trunk"), Some(" topic  main\tother ")),
            [
                "main",
                "origin/main",
                "landed",
                "origin/landed",
                "origin/trunk",
                "topic",
                "other"
            ]
        );
        assert_eq!(
            foreign_upstream("work", "refs/heads/trunk", "origin/trunk"),
            Some("origin/trunk".to_owned())
        );
        // Negative control: a branch pushed under its own name is no base for itself.
        assert_eq!(
            foreign_upstream("work", "refs/heads/work", "origin/work"),
            None
        );
    }

    /// **A change to the protocol's messages runs the server testkit's message decoding tests**,
    /// its library's decoder table and its decoding scenarios; a change elsewhere does not, nor
    /// does a check of the second game alone, nor one that tests the testkit whole.
    #[test]
    fn a_change_to_the_protocol_runs_the_server_testkits_message_decoding_tests() {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|s| (*s).to_owned()).collect()
        };
        let decoding = |tested: &BTreeSet<String>, game: Game| {
            watching(WATCHERS, tested, &[], game)
                .into_iter()
                .filter(|w| w.package == "empyrean-testkit" && w.module != "divergences")
                .map(Watcher::test_args)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            decoding(&set(&["dereth-protocol"]), Game::All),
            [
                vec!["-p", "empyrean-testkit", "--lib", "--", "decode::"],
                vec![
                    "-p",
                    "empyrean-testkit",
                    "--test",
                    "all",
                    "--",
                    "harness::message_decoding::"
                ],
            ]
        );
        assert_eq!(decoding(&set(&["dereth-protocol"]), Game::Dereth).len(), 2);

        // Negative controls.
        assert!(decoding(&set(&["dereth-primitives", "empyrean-world"]), Game::All).is_empty());
        assert!(decoding(&set(&["dereth-protocol"]), Game::Auberean).is_empty());
        assert!(
            decoding(&set(&["dereth-protocol", "empyrean-testkit"]), Game::All).is_empty(),
            "the testkit's tests run whole"
        );
    }

    /// **A change to a server crate or to the published divergence list runs the divergence
    /// register's tests**, which check the list is what the register renders and that every id
    /// the server's code cites is a row; a change elsewhere does not, nor does a check of the second
    /// game alone, nor one that tests the testkit whole.
    #[test]
    fn a_change_to_the_server_or_its_divergence_list_runs_the_registers_tests() {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|s| (*s).to_owned()).collect()
        };
        let register = |tested: &BTreeSet<String>, changed: &[String], game: Game| {
            watching(WATCHERS, tested, changed, game)
                .into_iter()
                .filter(|w| w.module == "divergences")
                .map(Watcher::test_args)
                .collect::<Vec<_>>()
        };
        let ran = register(&set(&["empyrean-world"]), &[], Game::All);
        assert_eq!(
            ran,
            [vec![
                "-p",
                "empyrean-testkit",
                "--lib",
                "--",
                "divergences::"
            ]]
        );
        for tested in EMPYREAN_CRATES {
            assert_eq!(
                register(&set(&[tested]), &[], Game::Dereth).len(),
                1,
                "{tested}"
            );
        }
        // Every crate under `empyrean/` but the testkit is one it watches.
        let root = workspace_root();
        let workspace = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
        let under: BTreeSet<String> = workspace
            .lines()
            .filter_map(|l| l.trim().strip_prefix('"')?.strip_suffix("\","))
            .filter(|dir| dir.starts_with("empyrean/") && *dir != "empyrean/testkit")
            .map(|dir| {
                let manifest = std::fs::read_to_string(root.join(dir).join("Cargo.toml")).unwrap();
                manifest
                    .lines()
                    .find_map(|l| l.trim().strip_prefix("name = \""))
                    .and_then(|n| n.strip_suffix('"'))
                    .unwrap_or_else(|| panic!("{dir} names its package"))
                    .to_owned()
            })
            .collect();
        assert_eq!(under, set(EMPYREAN_CRATES), "the server's crates");
        let list = files(&["empyrean/DIVERGENCES.md"]);
        assert_eq!(
            register(&set(&[]), &list, Game::Dereth).len(),
            1,
            "the list is in no crate"
        );

        // Negative controls.
        let notes = files(&["empyrean/CHANGES.md", "empyrean/ACE-BUGS.md"]);
        assert!(register(&set(&["dereth-protocol", "dereth-dat"]), &notes, Game::All).is_empty());
        assert!(register(&set(&["empyrean-world"]), &list, Game::Auberean).is_empty());
        assert!(
            register(
                &set(&["empyrean-world", "empyrean-testkit"]),
                &list,
                Game::All
            )
            .is_empty(),
            "the testkit's tests run whole"
        );
    }

    /// **The browser clients are linted for the browser when a crate their build takes in
    /// changed**, each only for its own build, every one when a workspace-level file changed, and
    /// with CI's command; a crate only their tests use, or none of theirs, runs nothing.
    #[test]
    fn a_change_to_what_a_browser_client_builds_lints_it_for_the_browser() {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|s| (*s).to_owned()).collect()
        };
        let mut build: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        build.insert("dereth-web".into(), set(&["dereth-render"]));
        build.insert("dereth-render".into(), set(&["dereth-primitives"]));
        build.insert("dereth-web-front".into(), set(&["dereth-launch"]));
        build.insert(
            "auberean-web".into(),
            set(&["auberean-gpu", "dereth-primitives"]),
        );
        let lint = |tested: &[&str], ws_file: bool, game: Game| {
            browser_lint(&set(tested), ws_file, &build, game)
        };
        assert_eq!(
            lint(&["dereth-primitives"], false, Game::All),
            ["dereth-web", "auberean-web"]
        );
        assert_eq!(
            lint(&["dereth-launch"], false, Game::All),
            ["dereth-web-front"]
        );
        assert_eq!(lint(&["dereth-web"], false, Game::All), ["dereth-web"]);
        assert_eq!(
            lint(&[], true, Game::All),
            ["dereth-web", "dereth-web-front", "auberean-web"]
        );
        assert_eq!(
            lint(&["dereth-primitives"], false, Game::Auberean),
            ["auberean-web"]
        );
        assert_eq!(
            browser_clippy_args(&["dereth-web", "dereth-web-front", "auberean-web"]).join(" "),
            "clippy --locked -p dereth-web -p dereth-web-front -p auberean-web \
             --target wasm32-unknown-unknown -- -D warnings"
        );

        // Negative controls: a crate outside their builds, and a dependency of tests alone.
        assert!(lint(&["empyrean-world", "dereth-testkit"], false, Game::All).is_empty());
        let dev = serde_json::json!({"dep_kinds": [{"kind": "dev", "target": null}]});
        let normal = serde_json::json!({"dep_kinds": [{"kind": null, "target": null}]});
        let both = serde_json::json!({"dep_kinds": [{"kind": "dev"}, {"kind": "build"}]});
        assert!(!built_with(&dev));
        assert!(built_with(&normal) && built_with(&both));
    }

    /// The developer runner's environment lines are read as pairs, values kept whole.
    #[test]
    fn the_browser_builds_environment_is_read_from_its_lines() {
        assert_eq!(
            env_pairs("A=zig clang\nLUAU_INCLUDE_DIRS=C:\\z\\a;C:\\z\\b\n\nnot a pair\nB==x\n"),
            [
                ("A".to_owned(), "zig clang".to_owned()),
                (
                    "LUAU_INCLUDE_DIRS".to_owned(),
                    "C:\\z\\a;C:\\z\\b".to_owned()
                ),
                ("B".to_owned(), "=x".to_owned()),
            ]
        );
    }

    /// **A changed crate with tests on a graphics device gets the command that runs them, never a
    /// run**: the sweep's for a crate the sweep finds, cargo's with the binary's features
    /// otherwise, and nothing for a crate without such tests.
    #[test]
    fn a_changed_crate_with_gpu_tests_gets_the_command_that_runs_them() {
        let root = workspace_root();
        let dir = |p: &str| norm(&root.join(p).to_string_lossy());
        let dirs: Vec<(String, String)> = [
            ("dereth-render", "dereth/client/crates/render"),
            ("dereth-primitives", "core/primitives"),
            ("auberean-gpu", "auberean/client/crates/gpu"),
        ]
        .iter()
        .map(|(n, p)| ((*n).to_owned(), dir(p)))
        .collect();
        let tested: BTreeSet<String> = dirs.iter().map(|(n, _)| n.clone()).collect();
        assert_eq!(
            gpu_commands(&root, &tested, &dirs, Profile::TestRelease),
            [
                "DERETH_TEST_GPU=hardware cargo xtask sweep --shard-binary dereth-render:gpu",
                "cargo test --profile test-release -p auberean-gpu --features retail-dats --test gpu \
                 -- --test-threads=1",
            ]
        );
        assert_eq!(
            gpu_command("dereth-client", true, &[], Profile::Dev),
            "DERETH_TEST_GPU=hardware cargo xtask sweep --shard-binary dereth-client:gpu --debug"
        );
        // Negative control: a crate that is not tested gets no command.
        let untested: BTreeSet<String> = ["dereth-primitives".to_owned()].into();
        assert!(gpu_commands(&root, &untested, &dirs, Profile::TestRelease).is_empty());
    }

    /// **A fold's candidate is checked for what differs from its base, a descendant for what it
    /// adds.** The base holds three commits after the root, one file each. A fold rewrites the
    /// first of them and replays the other two, so it does not descend from the base and its merge
    /// base is the root: its changes are the one file that differs from the base's tree, with any
    /// uncommitted work, not the three since the root. A branch made on the base is taken against
    /// the merge base, the base itself, as before.
    #[test]
    fn a_rewritten_branch_is_compared_with_the_bases_tree_and_a_descendant_with_the_merge_base() {
        let dir = std::env::temp_dir().join(format!("xtask-check-fold-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let run = |args: &[&str]| {
            let out = Command::new("git")
                .args([
                    "-c",
                    "user.name=check",
                    "-c",
                    "user.email=check@example.invalid",
                ])
                .args([
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "init.defaultBranch=main",
                ])
                .args(args)
                .current_dir(&dir)
                .output()
                .expect("git runs");
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_owned()
        };
        let write = |name: &str, text: &str| {
            std::fs::write(dir.join(name), text).expect("a scratch file");
        };
        let commit = |name: &str, text: &str| {
            write(name, text);
            run(&["add", name]);
            run(&["commit", "-q", "-m", name]);
        };
        run(&["init", "-q"]);
        for f in ["a.txt", "b.txt", "c.txt"] {
            commit(f, "0");
        }
        let root = run(&["rev-parse", "HEAD"]);
        for f in ["a.txt", "b.txt", "c.txt"] {
            commit(f, "1");
        }
        run(&["branch", "base"]);
        let top = norm(&run(&["rev-parse", "--show-toplevel"]));
        let names = |files: Vec<String>| -> Vec<String> {
            files
                .iter()
                .map(|f| f.strip_prefix(&format!("{top}/")).unwrap_or(f).to_owned())
                .collect()
        };

        // The fold: the first of the three rewritten, the other two replayed.
        run(&["checkout", "-q", "-b", "fold", &root]);
        commit("a.txt", "2");
        commit("b.txt", "1");
        commit("c.txt", "1");
        let (from, files) = changed_files(&dir, "base").expect("listed");
        assert_eq!(from, ChangedFrom::BaseTree);
        assert_eq!(names(files), ["a.txt"]);
        // Uncommitted work and a new file count, as on any branch.
        write("b.txt", "3");
        write("d.txt", "0");
        let (_, files) = changed_files(&dir, "base").expect("listed");
        assert_eq!(names(files), ["a.txt", "b.txt", "d.txt"]);
        std::fs::remove_file(dir.join("d.txt")).expect("removed");

        // A branch made on the base: its own change, since the merge base.
        run(&["checkout", "-q", "-f", "-b", "after", "base"]);
        commit("c.txt", "2");
        let (from, files) = changed_files(&dir, "base").expect("listed");
        assert_eq!(from, ChangedFrom::MergeBase(run(&["rev-parse", "base"])));
        assert_eq!(names(files), ["c.txt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `-p` is read wherever it appears, in either spelling.
    #[test]
    fn named_crates_and_the_base_are_read_from_the_command_line() {
        let argv: Vec<String> = ["-p", "a", "--base", "main", "--package", "b", "--debug"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(packages(&argv), ["a", "b"]);
        assert_eq!(value_of(&argv, "--base"), Some("main"));
        assert_eq!(value_of(&argv, "--missing"), None);
    }
}
