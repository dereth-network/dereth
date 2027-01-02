//! The server's steps in the CI tiers: its unit tier and its source hygiene (tier 0), and its
//! real-content tier (tier 1).
//!
//! The server's crates are `empyrean-*`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::util::{run, workspace_root, NotRun, Outcome, Profile, Report};

/// `-p empyrean-*`: every server crate (cargo expands the glob).
pub const SERVER_CRATES: &[&str] = &["-p", "empyrean-*"];

/// Time a command's run, streaming its output.
fn timed(dir: &Path, program: &str, args: &[&str]) -> (bool, f64) {
    let t0 = Instant::now();
    let ok = run(dir, program, args);
    (ok, t0.elapsed().as_secs_f64())
}

fn pass_fail(ok: bool) -> Outcome {
    if ok {
        Outcome::Pass
    } else {
        Outcome::Fail
    }
}

/// The server's unit tier: its tests built (`--no-run`), then run, so that the table shows the
/// run's own time. The time is never judged: a host's speed varies too much from run to run.
pub fn unit_tier(profile: Profile) -> Vec<Report> {
    let ws = workspace_root();
    let mut build = vec!["test"];
    build.extend_from_slice(profile.cargo_args());
    build.extend_from_slice(SERVER_CRATES);
    let mut test = build.clone();
    test.push("--no-fail-fast");
    build.push("--no-run");
    let (built, _) = timed(&ws, "cargo", &build);
    if !built {
        return vec![Report::new(
            "server unit tier (cargo test -p empyrean-*)",
            Outcome::Fail,
            "the tests did not build",
        )];
    }
    // The run alone, timed for the table.
    let (ok, secs) = timed(&ws, "cargo", &test);
    vec![Report::new(
        "server unit tier (cargo test -p empyrean-*)",
        pass_fail(ok),
        format!("{secs:.1}s"),
    )]
}

/// The source rules the server's code keeps, one finding per line.
///
/// No `todo!()` or `unimplemented!()` (an unported path says so with `not_ported!`), no path into
/// the pinned ACE checkout or the knowledge base (ACE is cited as `Source/...`), no attribution
/// trailer, and every file with `// ACE:` anchors opens with the port header, which names ACE and
/// the licence the port carries.
pub fn hygiene_findings(ws: &Path) -> Vec<String> {
    let rules: Vec<(regex::Regex, &str)> = [
        (r"\btodo!\s*\(", "todo!() - use not_ported!"),
        (
            r"\bunimplemented!\s*\(",
            "unimplemented!() - use not_ported!",
        ),
        (
            r"references/ACE",
            "cite ACE as Source/..., never references/...",
        ),
        (
            concat!("know", r"ledge/\d\d-"),
            "no knowledge-base paths in server code",
        ),
        (
            concat!("Co-Authored", "-By|Generated with \\[Claude"),
            "no attribution trailers",
        ),
    ]
    .into_iter()
    .map(|(rx, why)| (regex::Regex::new(rx).expect("a valid rule"), why))
    .collect();
    let anchor = regex::Regex::new(r"(?m)^\s*//\s*ACE:").expect("a valid rule");
    const HEADER: &str = "Ported from ACE (ACEmulator),";

    let mut files = crate::util::rust_sources(&ws.join("empyrean"));
    files.sort();
    let mut bad = Vec::new();
    for path in files {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let rel = path
            .strip_prefix(ws)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        for (rx, why) in &rules {
            for m in rx.find_iter(&text) {
                let line = text[..m.start()].matches('\n').count() + 1;
                bad.push(format!("{rel}:{line}: {why}"));
            }
        }
        let head = &text[..text.char_indices().nth(600).map_or(text.len(), |(i, _)| i)];
        if anchor.is_match(&text) && !head.contains(HEADER) {
            bad.push(format!(
                "{rel}:1: has `// ACE:` anchors but no '{HEADER}' header"
            ));
        }
    }
    bad
}

/// `cargo xtask server-hygiene`.
pub fn server_hygiene() -> i32 {
    let bad = hygiene_findings(&workspace_root());
    for b in &bad {
        println!("  {b}");
    }
    println!("server hygiene: {} finding(s)", bad.len());
    i32::from(!bad.is_empty())
}

/// `world.pack` as the real-content tests find it: `EMPYREAN_TEST_WORLD_PACK`, else `world.pack`
/// in this workspace, else in the main checkout's when this checkout is a linked git worktree.
pub fn world_pack() -> Option<PathBuf> {
    content_pack(WORLD_PACK_VAR, "world.pack")
}

/// The Infiltration-era pack as the real-content tests find it: `EMPYREAN_TEST_INFILTRATION_PACK`,
/// else `world.pack.infiltration` in this workspace or the main checkout's.
pub fn infiltration_pack() -> Option<PathBuf> {
    content_pack(INFILTRATION_PACK_VAR, "world.pack.infiltration")
}

const WORLD_PACK_VAR: &str = "EMPYREAN_TEST_WORLD_PACK";
const INFILTRATION_PACK_VAR: &str = "EMPYREAN_TEST_INFILTRATION_PACK";

/// `$var` when it is set (and then only if it names a file), else `name` in this workspace, else
/// in the main checkout's.
fn content_pack(var: &str, name: &str) -> Option<PathBuf> {
    if let Some(v) = std::env::var_os(var).filter(|v| !v.is_empty()) {
        let p = PathBuf::from(v);
        return p.is_file().then_some(p);
    }
    let mut bases = vec![workspace_root()];
    bases.extend(main_workspace());
    bases
        .into_iter()
        .map(|b| b.join(name))
        .find(|p| p.is_file())
}

/// The workspace of the main checkout when this checkout is a linked git worktree: the same
/// place below the main checkout as this workspace is below its own checkout.
fn main_workspace() -> Option<PathBuf> {
    let ws = workspace_root().canonicalize().ok()?;
    let rev_parse = |what: &str| -> Option<PathBuf> {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(&ws)
            .args(["rev-parse", "--path-format=absolute", what])
            .output()
            .ok()
            .filter(|o| o.status.success())?;
        PathBuf::from(String::from_utf8_lossy(&out.stdout).trim())
            .canonicalize()
            .ok()
    };
    let checkout = rev_parse("--show-toplevel")?;
    // The main checkout holds the common git directory; a linked worktree's own top differs.
    let main = rev_parse("--git-common-dir")?.parent()?.to_path_buf();
    if main == checkout {
        return None;
    }
    let below = ws.strip_prefix(&checkout).ok()?;
    Some(main.join(below))
}

/// The server's real-content tier (tier 1): the tests that read the retail dats, `world.pack` and
/// (for the February 2005 era's tests) the Infiltration pack, each input passed to cargo
/// explicitly. An absent input is an oracle nobody consulted, so every row that reads it reports
/// NO-ORACLE naming the variable, and nothing is built for that row.
pub fn real_content(profile: Profile, dats: Option<&Path>) -> Vec<Report> {
    // Each row: its name after the crate's, the crate, its features, its extra arguments, and
    // whether its tests read the Infiltration pack.
    const TIERS: &[(&str, &str, &str, &[&str], bool)] = &[
        ("", "empyrean-world", "real-content", &[], true),
        (
            "",
            "empyrean-testkit",
            "real-content",
            &["--test", "all"],
            true,
        ),
        (
            "",
            "empyrean-server",
            "real-content",
            &["--test", "all"],
            false,
        ),
        // The playtest character commands, whose gear is rolled from both eras' loot.
        (
            "",
            "empyrean-command",
            "real-content",
            &["--test", "all"],
            true,
        ),
        // Every recorded session replayed against the server, its stream checked against the
        // recording's invariants.
        (
            " (capture replay)",
            "empyrean-testkit",
            "real-content,captures",
            &["--test", "all", "replay::capture_replay"],
            false,
        ),
    ];
    let pack = world_pack();
    let infiltration = infiltration_pack();
    let ws = workspace_root();
    TIERS
        .iter()
        .map(|(suffix, krate, features, extra, needs_infiltration)| {
            let name = format!("server real content: {krate}{suffix}");
            let mut missing = Vec::new();
            if dats.is_none() {
                missing.push("the retail dats (set DERETH_TEST_DAT_DIR)");
            }
            if pack.is_none() {
                missing.push("world.pack (set EMPYREAN_TEST_WORLD_PACK)");
            }
            if *needs_infiltration && infiltration.is_none() {
                missing.push("world.pack.infiltration (set EMPYREAN_TEST_INFILTRATION_PACK)");
            }
            let (Some(dats), Some(pack)) = (dats, &pack) else {
                return no_oracle(name, &missing);
            };
            if !missing.is_empty() {
                return no_oracle(name, &missing);
            }
            let mut argv: Vec<&str> = vec!["test", "-q"];
            argv.extend_from_slice(profile.cargo_args());
            argv.extend_from_slice(&["-p", krate, "--features", features]);
            argv.extend_from_slice(extra);
            println!(
                "--- {name}: DERETH_TEST_DAT_DIR={} {WORLD_PACK_VAR}={}",
                dats.display(),
                pack.display()
            );
            println!("$ cargo {}", argv.join(" "));
            let t0 = Instant::now();
            let mut cmd = std::process::Command::new("cargo");
            cmd.args(&argv)
                .current_dir(&ws)
                .env("DERETH_TEST_DAT_DIR", dats)
                .env(WORLD_PACK_VAR, pack);
            if let Some(p) = &infiltration {
                cmd.env(INFILTRATION_PACK_VAR, p);
            }
            let ok = cmd.status().is_ok_and(|s| s.success());
            Report::new(
                name,
                pass_fail(ok),
                format!("{:.1}s", t0.elapsed().as_secs_f64()),
            )
        })
        .collect()
}

/// A row that could not run for want of `missing`.
fn no_oracle(name: String, missing: &[&str]) -> Report {
    Report::new(
        name,
        Outcome::NotRun(NotRun::OracleAbsent),
        format!("not found: {}", missing.join(", ")),
    )
}

/// The ACE-World release the server pins, read from the constant the importer's tests and its
/// `fetch` use (`PINNED_TAG` in `empyrean-common`'s `world_release.rs`).
fn pinned_world_tag() -> Option<String> {
    let src = std::fs::read_to_string(
        workspace_root().join("empyrean/crates/common/src/world_release.rs"),
    )
    .ok()?;
    let rest = src.split("pub const PINNED_TAG: &str = \"").nth(1)?;
    rest.split('"').next().map(str::to_owned)
}

/// The per-user folder `empyrean-import fetch` caches ACE-World's dumps in: `%LOCALAPPDATA%` on
/// Windows, `~/Library/Caches` on macOS, `$XDG_CACHE_HOME` or `~/.cache` elsewhere.
fn world_fetch_cache() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")?.join("Empyrean")
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Caches/Empyrean")
    } else {
        var("XDG_CACHE_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".cache")))?
            .join("empyrean")
    };
    Some(base.join("world-database"))
}

/// ACE's world-database dump as the importer's real-dump tests find it: `EMPYREAN_WORLD_SQL`,
/// else the pinned dump under `world-database/` in this workspace or the main checkout's, else
/// the pinned dump in `empyrean-import fetch`'s cache.
pub fn world_sql() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("EMPYREAN_WORLD_SQL").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(v);
        return p.is_file().then_some(p);
    }
    let name = format!("ACE-World-Database-{}.sql", pinned_world_tag()?);
    let mut places: Vec<PathBuf> = std::iter::once(workspace_root())
        .chain(main_workspace())
        .map(|b| b.join("world-database"))
        .collect();
    places.extend(world_fetch_cache());
    places
        .into_iter()
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
}

/// The importer's real-dump tests (tier 1): the pack built from ACE's real world dump. They read
/// the dump only, so they run whenever it is found; an absent dump is an oracle nobody
/// consulted, reported NO-ORACLE with the command that fetches it.
pub fn real_dump(profile: Profile) -> Report {
    const NAME: &str = "server real content: empyrean-import (real dump)";
    let Some(sql) = world_sql() else {
        return Report::new(
            NAME,
            Outcome::NotRun(NotRun::OracleAbsent),
            "not found: ACE's world dump (run `cargo run -p empyrean-import -- fetch`, or set EMPYREAN_WORLD_SQL)",
        );
    };
    println!(
        "--- server real content: EMPYREAN_WORLD_SQL={}",
        sql.display()
    );
    let mut argv: Vec<&str> = vec!["test", "-q"];
    argv.extend_from_slice(profile.cargo_args());
    argv.extend_from_slice(&[
        "-p",
        "empyrean-import",
        "--features",
        "real-content",
        "--test",
        "all",
        "import::real_dump::",
    ]);
    println!("$ cargo {}", argv.join(" "));
    let t0 = Instant::now();
    let ok = std::process::Command::new("cargo")
        .args(&argv)
        .current_dir(workspace_root())
        .env("EMPYREAN_WORLD_SQL", &sql)
        .status()
        .is_ok_and(|s| s.success());
    Report::new(
        NAME,
        pass_fail(ok),
        format!("{:.1}s", t0.elapsed().as_secs_f64()),
    )
}

const LAUNCH_FIXTURE_VAR: &str = "EMPYREAN_TEST_LAUNCH_FIXTURE";

/// The Launch world's fixture manifest (the 1999 dats and an ac1999 pack, each hash-pinned), when
/// `EMPYREAN_TEST_LAUNCH_FIXTURE` names a file.
pub fn launch_fixture() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os(LAUNCH_FIXTURE_VAR).filter(|v| !v.is_empty())?);
    p.is_file().then_some(p)
}

/// The Launch world's play tests (tier 1): creation, a portal, a kill, a vendor, recipes, a quest
/// chain and a save, on the 1999 dats and an ac1999 pack. Neither ships, so without the fixture
/// the row is an oracle nobody consulted, reported NO-ORACLE naming the variable.
pub fn launch_content(profile: Profile) -> Report {
    launch_fixture_row(
        "server real content: empyrean-world (Launch world)",
        profile,
        &[
            "-p",
            "empyrean-world",
            "--features",
            "launch-content",
            "--test",
            "all",
            "world::launch_content::",
            "--",
            "--test-threads=1",
        ],
    )
}

/// The gear of a playtest character of the Launch world (tier 1), drawn from the loot tables that
/// world carries. NO-ORACLE without the fixture, as the play tests are.
pub fn launch_gear(profile: Profile) -> Report {
    launch_fixture_row(
        "server real content: empyrean-command (Launch world)",
        profile,
        &[
            "-p",
            "empyrean-command",
            "--features",
            "launch-content",
            "--test",
            "all",
            "commands::playtest_gear::real::at_launch_",
            "--",
            "--test-threads=1",
        ],
    )
}

/// The Launch world as rows (tier 1): the pack's rows, written and read back, rebuild it with
/// every record the converter wrote. NO-ORACLE without the fixture, as the play tests are.
pub fn launch_rows(profile: Profile) -> Report {
    launch_fixture_row(
        "server real content: empyrean-world-db (Launch world as rows)",
        profile,
        &[
            "-p",
            "empyrean-world-db",
            "--features",
            "launch-content",
            "--lib",
            "tests::launch::",
            "--",
            "--test-threads=1",
        ],
    )
}

/// The Launch world as a world of layers (tier 1): its base checks and builds at every layer, and
/// its world SQL builds the converter's records back. NO-ORACLE without the fixture.
pub fn launch_world(profile: Profile) -> Report {
    launch_fixture_row(
        "server real content: empyrean-import (Launch world of layers)",
        profile,
        &[
            "-p",
            "empyrean-import",
            "--features",
            "launch-content",
            "--bin",
            "empyrean-import",
            "world::tests::launch::",
            "--",
            "--test-threads=1",
        ],
    )
}

/// The Classic interface's pictures against the Launch portal (tier 1): what it can draw on a Launch
/// world is there, is made from what is there, or belongs to a system that world lacks, so a new
/// picture the 1999 files don't have is noticed. Without the fixture the row is NO-ORACLE.
pub fn launch_art(profile: Profile) -> Report {
    launch_fixture_row(
        "client real content: Classic's pictures (Launch world)",
        profile,
        &[
            "-p",
            "dereth-classic-ui",
            "--lib",
            "launch_art_tests::",
            "--",
            "--ignored",
            "--test-threads=1",
        ],
    )
}

/// The Launch data overlay's checks (tier 1): what `empyrean-import ac1999 dat-overlay` makes of the
/// 1999 files. NO-ORACLE without the fixture, as the play tests are.
pub fn launch_overlay(profile: Profile) -> Report {
    launch_fixture_row(
        "server real content: empyrean-import (Launch data overlay)",
        profile,
        &[
            "-p",
            "empyrean-import",
            "--features",
            "launch-content",
            "--bin",
            "empyrean-import",
            "dat_overlay::tests::launch::",
            "--",
            "--test-threads=1",
        ],
    )
}

/// A row that runs `test_args` under the Launch fixture, or is NO-ORACLE naming the variable.
fn launch_fixture_row(name: &str, profile: Profile, test_args: &[&str]) -> Report {
    let Some(fixture) = launch_fixture() else {
        return no_oracle(
            name.to_owned(),
            &["the Launch world fixture (set EMPYREAN_TEST_LAUNCH_FIXTURE)"],
        );
    };
    let mut argv: Vec<&str> = vec!["test", "-q"];
    argv.extend_from_slice(profile.cargo_args());
    argv.extend_from_slice(test_args);
    println!("--- {name}: {LAUNCH_FIXTURE_VAR}={}", fixture.display());
    println!("$ cargo {}", argv.join(" "));
    let t0 = Instant::now();
    let ok = std::process::Command::new("cargo")
        .args(&argv)
        .current_dir(workspace_root())
        .env(LAUNCH_FIXTURE_VAR, &fixture)
        .status()
        .is_ok_and(|s| s.success());
    Report::new(
        name,
        pass_fail(ok),
        format!("{:.1}s", t0.elapsed().as_secs_f64()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The Launch art row's filter finds its tests.** A test run that matches nothing passes, so a
    /// moved module would otherwise leave the row green and checking nothing.
    #[test]
    fn the_launch_art_row_names_a_module_that_holds_ignored_tests() {
        let classic = workspace_root().join("dereth/client/crates/classic/src");
        let lib = std::fs::read_to_string(classic.join("lib.rs")).expect("the crate root");
        assert!(lib.contains("mod launch_art_tests;"));
        let tests =
            std::fs::read_to_string(classic.join("launch_art_tests.rs")).expect("the tests");
        assert!(tests.matches("#[ignore = ").count() >= 3);
    }

    /// **The real-dump row looks for the release the server pins.** The pin is read out of the
    /// constant's source, so a renamed or reshaped constant fails here instead of silently
    /// turning the row into a permanent NO-ORACLE.
    #[test]
    fn the_real_dump_row_reads_the_pinned_release() {
        let tag = pinned_world_tag().expect("PINNED_TAG in world_release.rs");
        let digits = tag.strip_prefix('v').expect("a v-tag");
        assert_eq!(digits.split('.').count(), 3, "{tag}");
        assert!(digits.split('.').all(|p| p.parse::<u32>().is_ok()), "{tag}");
    }

    /// **The hygiene rules find what they name and pass what they do not.** Planted in a scratch
    /// tree laid out like the workspace, so the calibration does not depend on the real server
    /// code being dirty or clean.
    #[test]
    fn hygiene_finds_each_planted_violation_and_passes_a_clean_file() {
        let ws = std::env::temp_dir().join(format!("xtask-hygiene-{}", std::process::id()));
        let dir = ws.join("empyrean").join("crates").join("probe").join("src");
        std::fs::create_dir_all(&dir).expect("a scratch tree");
        let todo = concat!("to", "do!()");
        let unimpl = concat!("unimple", "mented!()");
        let trailer = concat!("Co-Authored", "-By: someone");
        std::fs::write(
            dir.join("dirty.rs"),
            format!(
                "fn a() {{ {todo} }}\nfn b() {{ {unimpl} }}\n// see references/ACE/Source\n// {trailer}\n// ACE: Foo.cs\n"
            ),
        )
        .expect("write");
        std::fs::write(
            dir.join("clean.rs"),
            "//! Ported from ACE (ACEmulator), under its licence: Source/Foo.cs\n// ACE: Foo.cs\nfn c() {}\n",
        )
        .expect("write");
        let bad = hygiene_findings(&ws);
        std::fs::remove_dir_all(&ws).ok();
        assert_eq!(bad.len(), 5, "{bad:#?}");
        assert!(bad.iter().all(|b| b.contains("dirty.rs")), "{bad:#?}");
        assert!(bad.iter().any(|b| b.contains("header")), "{bad:#?}");
    }
}
