//! What the CI workflows must keep doing, checked by reading them, because none of it can be tried
//! until a workflow reaches its forge.

use crate::util::workspace_root;

fn read(path: &str) -> String {
    std::fs::read_to_string(workspace_root().join(path)).expect(path)
}

/// The text of the job called `name` in a workflow, up to the next job.
fn job<'a>(workflow: &'a str, name: &str) -> &'a str {
    let jobs = workflow.split_once("\njobs:\n").expect("a jobs table").1;
    let start = jobs
        .find(&format!("  {name}:\n"))
        .unwrap_or_else(|| panic!("no job {name}"));
    let body = &jobs[start + name.len() + 4..];
    let end = body
        .match_indices("\n  ")
        .find(|(at, _)| {
            let rest = &body[at + 3..];
            let line = rest.lines().next().unwrap_or_default();
            !rest.starts_with(' ') && !line.starts_with('#') && line.ends_with(':')
        })
        .map_or(body.len(), |(at, _)| at);
    &body[..end]
}

/// The tier 0 parts a job's steps name with `--only`, in order.
fn parts(job: &str) -> Vec<&str> {
    job.lines()
        .filter_map(|line| line.split_once("cargo xtask ci tier0 --only ").map(|l| l.1))
        .flat_map(|list| list.split(','))
        .map(str::trim)
        .collect()
}

/// The jobs of public CI that run parts of tier 0, each with its workflow.
const TIER0_JOBS: [(&str, &str); 2] = [
    (".github/workflows/tier0.yml", "tier0"),
    (".github/workflows/ci.yml", "rules"),
];

/// **Public CI runs every part of tier 0**: the build, the tests and clippy on every system, and the
/// rules and the docs once. Dropping a part from a job would pass silently otherwise.
#[test]
fn public_ci_runs_the_build_tests_and_clippy_everywhere_and_the_rules_and_docs_once() {
    let ci = read(".github/workflows/ci.yml");
    let shared = read(".github/workflows/tier0.yml");
    let steps = job(&shared, "tier0");
    assert_eq!(parts(steps), ["build", "test", "clippy"]);
    assert!(steps.contains("runs-on: ${{ inputs.os }}"));
    let calls = "\n    uses: ./.github/workflows/tier0.yml\n    with:\n      os: ";
    let tier0 = job(&ci, "tier0");
    assert!(tier0.contains("os: [windows-latest, ubuntu-latest]\n"));
    assert!(tier0.contains(&format!("{calls}${{{{ matrix.os }}}}\n")));
    let macos = read(".github/workflows/ci-macos.yml");
    assert!(job(&macos, "tier0").contains(&format!("{calls}macos-latest\n")));
    let rules = job(&ci, "rules");
    assert_eq!(parts(rules), ["rules", "docs"]);
    assert!(rules.contains("runs-on: ubuntu-latest"));
    assert!(!rules.contains("matrix"), "once, on one system");
}

/// **A step that fails does not hide the next one's failures**: every part after the first runs
/// whatever came before it, as tier 0's rows do.
#[test]
fn a_failed_part_of_public_ci_does_not_stop_the_parts_after_it() {
    for (file, name) in TIER0_JOBS {
        let workflow = read(file);
        let job = job(&workflow, name);
        let lines: Vec<&str> = job.lines().collect();
        let mut seen = 0;
        for (at, line) in lines.iter().enumerate() {
            if !line.contains("cargo xtask ci tier0 --only ") {
                continue;
            }
            seen += 1;
            if seen > 1 {
                assert!(
                    lines[at.saturating_sub(4)..at]
                        .iter()
                        .any(|l| l.contains("if: ${{ !cancelled() }}")),
                    "{name}: {line}"
                );
            }
        }
        assert!(seen >= 2, "{name}");
    }
}

/// **sccache can only make a build faster, never fail one**: its install may fail, and the compiler
/// is only wrapped by the step that saw its server start, never in a job's `env`.
#[test]
fn a_failure_of_sccache_or_its_cache_service_leaves_the_build_running_without_it() {
    for (file, name) in TIER0_JOBS {
        let workflow = read(file);
        let job = job(&workflow, name);
        let install = job.find("name: Install sccache").expect("the install");
        let use_it = job.find("name: Use sccache if it starts").expect("the use");
        let build = job.find("cargo xtask ci tier0 --only").expect("the build");
        assert!(install < use_it && use_it < build, "{name}");
        assert!(job[install..use_it].contains("continue-on-error: true"));
        let use_step = &job[use_it..build];
        assert!(use_step.contains("if: steps.sccache.outcome == 'success'"));
        assert!(use_step.contains("continue-on-error: true"));
        assert!(use_step.contains("sccache --start-server"));
        let started = use_step.find("$LASTEXITCODE -eq 0").expect("the check");
        let wrapped = use_step.find("RUSTC_WRAPPER=sccache").expect("the wrapper");
        assert!(started < wrapped, "{name}");
        assert_eq!(
            job.matches("RUSTC_WRAPPER=").count(),
            1,
            "{name}: only the step that saw it start"
        );
        assert!(
            job.contains("SCCACHE_IGNORE_SERVER_IO_ERROR: '1'"),
            "{name}"
        );
        assert!(job.contains("CARGO_INCREMENTAL: '0'"), "{name}");
    }
}

/// **Only a push that releases what CI passed skips public CI's jobs**: every job but the one that
/// decides waits for it and runs unless it said to skip, so a decision that failed or never came
/// runs them; the deciding job only reads, and tests its script before it decides.
#[test]
fn every_public_ci_job_runs_unless_the_release_only_job_said_to_skip() {
    let ci = read(".github/workflows/ci.yml");
    let jobs = ci.split_once("\njobs:\n").expect("a jobs table").1;
    let names: Vec<&str> = jobs
        .lines()
        .filter(|l| l.starts_with("  ") && !l.starts_with("   ") && !l.trim().starts_with('#'))
        .filter_map(|l| l.trim().strip_suffix(':'))
        .collect();
    assert_eq!(names, ["release-only", "tier0", "rules", "network", "web"]);
    for name in &names[1..] {
        let job = job(&ci, name);
        assert!(job.contains("\n    needs: release-only\n"), "{name}");
        assert!(
            job.contains(
                "\n    if: ${{ !cancelled() && needs.release-only.outputs.skip != 'true' }}\n"
            ),
            "{name}"
        );
    }
    let decide = job(&ci, "release-only");
    assert!(decide.contains("permissions:\n      contents: read\n      actions: read\n"));
    assert!(!decide.contains("write"));
    let tests = decide.find("test_release_only.py").expect("its tests");
    let run = decide
        .find("python3 -I -B .github/workflows/release-only.py")
        .expect("the decision");
    assert!(tests < run);
    assert!(decide.contains("skip: ${{ steps.decide.outputs.skip }}"));
}

/// **A Mac GitHub did not have is asked for again**: every workflow with a job on a Mac is one the
/// restart follows, and has that one Mac job alone, which is all it can start again; it runs its
/// script's tests first, and may only read and start jobs.
#[test]
fn every_workflow_with_a_mac_job_is_one_the_restart_follows() {
    let dir = workspace_root().join(".github/workflows");
    let mut with_a_mac = Vec::new();
    for entry in std::fs::read_dir(dir).expect("the workflows") {
        let name = entry.expect("a workflow").file_name();
        let file = name.to_string_lossy();
        if !file.ends_with(".yml") {
            continue;
        }
        let text = read(&format!(".github/workflows/{file}"));
        let macs = text
            .lines()
            .filter(|l| {
                !l.trim_start().starts_with('#')
                    && ["os: macos-", "runs-on: macos-"]
                        .iter()
                        .any(|on| l.contains(on))
            })
            .count();
        if macs > 0 {
            assert_eq!(macs, 1, "{file}");
            let title = text.lines().next().and_then(|l| l.strip_prefix("name: "));
            with_a_mac.push(title.expect("a name").to_owned());
        }
    }
    with_a_mac.sort();
    let restart = read(".github/workflows/restart-macs.yml");
    let followed: Vec<&str> = restart
        .split_once("    workflows:\n")
        .expect("the workflows it follows")
        .1
        .lines()
        .map_while(|l| l.strip_prefix("      - "))
        .collect();
    assert_eq!(followed, with_a_mac);
    assert!(with_a_mac.len() >= 9, "{with_a_mac:?}");
    let job = job(&restart, "restart");
    assert!(restart.contains("\npermissions: {}\n"));
    for may in ["contents: read", "checks: read", "actions: write"] {
        assert!(job.contains(&format!("\n      {may}\n")), "{may}");
    }
    assert_eq!(job.matches(": write").count(), 1);
    let tests = job.find("test_restart_macs.py").expect("its tests");
    let run = job
        .find("python3 -I -B .github/workflows/restart-macs.py")
        .expect("the restart");
    assert!(tests < run);
}

/// **No Mac for `main`**: the push that moves it starts the releases, which need every Mac there is.
#[test]
fn ci_on_macos_leaves_main_alone_and_no_other_ci_job_asks_for_a_mac() {
    let macos = read(".github/workflows/ci-macos.yml");
    assert!(macos.contains("\n    branches: ['**', '!main']\n"));
    assert!(!read(".github/workflows/ci.yml").contains("macos-latest"));
}

/// **The forge's own machines run all of it**: every part of tier 0 but the tests, which run as
/// `ci no-data`; the docs on every system, since public CI's cover only Linux; on `landed` alone.
#[test]
fn the_own_machines_run_every_part_on_landed_with_docs_on_every_system() {
    let landed = read(".forgejo/workflows/landed.yml");
    assert!(landed.contains("branches: [landed]"));
    assert!(landed.contains("os: [windows, macos, linux]"));
    assert!(landed.contains("runs-on: ${{ matrix.os }}"));
    assert_eq!(parts(&landed), ["build", "clippy", "docs", "rules"]);
    assert!(landed.contains("cargo xtask ci no-data"));
    assert!(
        !landed.contains("uses:"),
        "bash, git and cargo alone: no node on these machines"
    );
    let docs = landed.split_once("- name: Docs").expect("the docs").1;
    assert_eq!(
        docs.lines().nth(1).map(str::trim),
        Some("if: ${{ !cancelled() }}"),
        "no condition on the system"
    );
}

/// **No label a hosted runner has**: this forge also reads the GitHub workflows of a branch with no
/// `.forgejo` folder, and a runner answering to `ubuntu-latest` would run them, the release
/// workflows among them.
#[test]
fn the_own_machines_labels_are_none_of_a_hosted_runners() {
    for file in [
        ".forgejo/workflows/landed.yml",
        ".forgejo/workflows/landed-tier1.yml",
    ] {
        let text = read(file);
        assert!(!text.contains("-latest"), "{file}");
    }
}

/// **The tier that reads the game's data sends nothing of it to the log**: its output goes to a
/// file on the machine, and only its closing table and the names of failed tests are printed.
#[test]
fn tier_one_on_the_forge_keeps_its_output_on_the_machine() {
    let tier1 = read(".forgejo/workflows/landed-tier1.yml");
    assert_eq!(
        tier1.matches("cargo xtask ci tier1").count(),
        2,
        "the run and the description"
    );
    assert!(tier1.contains("cargo xtask ci tier1 > \"$log\" 2>&1 || status=$?"));
    let printed: Vec<&str> = tier1
        .lines()
        .map(str::trim)
        .filter(|l| l.contains("\"$log\""))
        .collect();
    assert_eq!(
        printed,
        [
            "cargo xtask ci tier1 > \"$log\" 2>&1 || status=$?",
            "sed -n '/^CI tier 1/,$p' \"$log\"",
            r#"grep -E '^test .+ \.\.\. FAILED$' "$log" || true"#,
        ]
    );
    assert!(tier1.contains("runs-on: retail-data"));
    assert!(tier1.contains("refs/heads/landed"));
    assert!(tier1.contains("schedule:") && tier1.contains("workflow_dispatch:"));
    assert!(!tier1.contains("push:"), "a batch, not a run per push");
}

/// **The table that goes to the log is the one tier 1 prints**, so the filter above finds it.
#[test]
fn the_filter_finds_tier_ones_table_by_its_title() {
    let main = read("tools/xtask/src/main.rs");
    assert!(main.contains("\"CI tier 1 -- the retail data{}\""));
}

/// **The clean between runs keeps the build, on Windows too**: Git Bash rewrites an argument that
/// starts with a slash into a Windows path, so `-e /target` would keep nothing and every run would
/// start cold.
#[test]
fn the_clean_between_runs_names_the_build_in_a_form_git_bash_leaves_alone() {
    for file in [
        ".forgejo/workflows/landed.yml",
        ".forgejo/workflows/landed-tier1.yml",
    ] {
        assert!(
            read(file).contains("git clean -q -ffdx -e target/\n"),
            "{file}"
        );
    }
}

/// **Dereth's release runs the relay it carries**, on every system, and holds it to Empyrean's
/// version, with its license and notice beside it.
#[test]
fn dereth_s_release_runs_the_relay_at_empyrean_s_version() {
    let workflow = read(".github/workflows/release-dereth.yml");
    let version = job(&workflow, "version");
    assert!(version.contains("relay=$(cargo xtask version empyrean)"));
    assert!(version.contains("relay: ${{ steps.version.outputs.relay }}"));
    let package = job(&workflow, "package");
    assert!(package.contains("RELAY: ${{ needs.version.outputs.relay }}"));
    for at in [
        "relay=\"smoke/dereth-$VERSION/empyrean-relay.exe\"",
        "relay=\"smoke/squashfs-root/usr/bin/empyrean-relay\"",
        "relay=\"smoke/Dereth.app/Contents/MacOS/empyrean-relay\"",
    ] {
        assert!(package.contains(at), "{at}");
    }
    assert!(package.contains("run \"$relay\" --version"));
    assert!(package.contains("grep -qx \"empyrean-relay $RELAY\" version-relay.txt"));
    assert!(package.contains("$relay_notices/LICENSE-empyrean-relay"));
    assert!(package.contains("$relay_notices/NOTICE-empyrean-relay.txt"));
}

/// **A game's release waits for the launcher's draft only at its last step**: each package job builds
/// first, alongside the job that waits for the draft, takes that job's files from this run once they
/// are there, and packages; only the job that reads the draft holds a token that can write.
#[test]
fn a_game_s_release_builds_before_it_waits_for_the_launcher_s_draft() {
    for (file, product) in [
        (".github/workflows/release-dereth.yml", "dereth"),
        (".github/workflows/release-auberean.yml", "auberean"),
    ] {
        let workflow = read(file);
        let launcher = job(&workflow, "launcher");
        assert!(launcher.contains("contents: write"), "{file}");
        assert!(
            launcher.contains("--fetch launcher-release --wait"),
            "{file}"
        );
        let package = job(&workflow, "package");
        assert!(
            package.contains("\n    needs: version\n"),
            "{file}: not after the launcher job"
        );
        assert!(!package.contains("write"), "{file}: read-only");
        assert!(package.contains("actions: read"), "{file}");
        let build = package
            .find(&format!(
                "cargo xtask package {product} --build-only --target"
            ))
            .unwrap_or_else(|| panic!("{file}: the build"));
        let wait = package
            .find("name: Wait for the launcher job's files")
            .unwrap_or_else(|| panic!("{file}: the wait"));
        let files = package
            .find(&format!("name: launcher-release-{product}"))
            .unwrap_or_else(|| panic!("{file}: the files"));
        let pack = package
            .find(&format!("run: cargo xtask package {product} --target"))
            .unwrap_or_else(|| panic!("{file}: the packaging"));
        assert!(build < wait && wait < files && files < pack, "{file}");
        let waiting = &package[wait..files];
        assert!(
            waiting.contains(&format!("ARTIFACT: launcher-release-{product}")),
            "{file}"
        );
        assert!(
            waiting.contains("JOB: the launcher release this tree names"),
            "{file}: the job it watches"
        );
        assert!(
            launcher.starts_with("    name: the launcher release this tree names\n"),
            "{file}"
        );
        assert!(
            waiting.contains("!= success"),
            "{file}: gives up when that job does"
        );
    }
}

/// **The build tools are downloaded, not compiled**: cargo-about and the Tauri CLI come from one
/// action, as their published programs at pinned versions, each checked against its SHA-256 before
/// it is used; no workflow builds either from source.
#[test]
fn the_build_tools_are_pinned_programs_checked_before_use() {
    let action = read(".github/actions/release-tools/action.yml");
    assert!(action.contains("CARGO_ABOUT_VERSION: 0.9.2"));
    assert!(action.contains("TAURI_CLI_VERSION: 2.12.0"));
    for system in ["Windows-X64)", "Linux-X64)", "Linux-ARM64)", "macOS-ARM64)"] {
        let arm = action
            .split_once(system)
            .unwrap_or_else(|| panic!("{system}"))
            .1;
        let arm = &arm[..arm.find(";;").unwrap()];
        let pins: Vec<&str> = arm
            .lines()
            .filter_map(|l| l.trim().split_once("_sha=").map(|p| p.1))
            .filter(|v| !v.is_empty())
            .collect();
        assert!(!pins.is_empty(), "{system}");
        for pin in pins {
            assert!(
                pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit()),
                "{system}: {pin}"
            );
        }
    }
    assert!(action.contains("echo \"$about_sha  $work/about.tar.gz\" | check"));
    assert!(action.contains("echo \"$tauri_sha  $work/$tauri\" | check"));
    let check = action.find("| check").unwrap();
    assert!(
        check < action.find("cp \"$work/$name/cargo-about").unwrap(),
        "checked before it is used"
    );
    let workflows = workspace_root().join(".github/workflows");
    let mut using = 0;
    for entry in std::fs::read_dir(&workflows).unwrap() {
        let path = entry.unwrap().path();
        // The workflows alone: the folder also holds a workflow's own scripts and their caches.
        if path.extension().is_none_or(|e| e != "yml") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let name = path.display().to_string();
        assert!(
            !text.contains("cargo install --locked \"cargo-about"),
            "{name}"
        );
        assert!(!text.contains("tauri-cli@"), "{name}");
        using += usize::from(text.contains("uses: ./.github/actions/release-tools"));
    }
    assert!(using >= 9, "{using}");
    let launcher = read(".github/workflows/release-launcher.yml");
    assert!(launcher
        .contains("uses: ./.github/actions/release-tools\n        with:\n          tauri: true"));
}

/// **The launcher's release is called Launcher**, at its version, on GitHub.
#[test]
fn the_launcher_s_release_is_titled_launcher() {
    let workflow = read(".github/workflows/release-launcher.yml");
    assert!(workflow.contains("--title \"Launcher $VERSION\""));
}

/// **The release and `cargo xtask dlss` take NVIDIA's DLSS files at one pin**: the release's step
/// reads the commit and the hashes from the file the xtask reads, holds no copy of its own, and
/// downloads the same two files from the same repository.
#[test]
fn the_release_and_the_xtask_fetch_dlss_at_the_same_pin() {
    use crate::dlss::pin;
    let workflow = read(".github/workflows/release-dereth.yml");
    let package = job(&workflow, "package");
    let step = package
        .split_once("- name: Fetch NVIDIA DLSS (Windows)")
        .expect("the DLSS step")
        .1
        .split("\n      - ")
        .next()
        .unwrap_or_default();
    assert!(step.contains(". dereth/client/dlss.env\n"), "{step}");
    assert_eq!(
        read("dereth/client/dlss.env"),
        pin::PIN_FILE,
        "the xtask reads the file the workflow sources"
    );
    let pinned = pin::Pin::pinned();
    for value in [
        &pinned.commit,
        &pinned.library_sha256,
        &pinned.license_sha256,
    ] {
        assert!(
            !workflow.contains(value.as_str()),
            "a second copy of {value}"
        );
    }
    assert!(step.contains("base=\"https://raw.githubusercontent.com/NVIDIA/DLSS/$DLSS_COMMIT\""));
    assert_eq!(
        pinned.url("x"),
        "https://raw.githubusercontent.com/NVIDIA/DLSS/".to_owned() + &pinned.commit + "/x"
    );
    for path in [pin::LIBRARY_PATH, pin::LICENSE_PATH] {
        assert!(step.contains(&format!("\"$base/{path}\"")), "{path}");
    }
    for (hash, file) in [
        ("$DLSS_DLL_SHA256", pin::LIBRARY),
        ("$DLSS_LICENSE_SHA256", pin::LICENSE),
    ] {
        assert!(
            step.contains(&format!("echo \"{hash}  $dir/{file}\" | sha256sum -c -")),
            "{file}"
        );
    }
}

/// **Announcing a release can neither fail it nor write to the repository**: the announce
/// workflow runs when a release is published (or by hand with a tag), reads the repository only,
/// is allowed to fail, and hands every announced product's channel variable and the bot's token to
/// `cargo xtask announce`, which reads them by those names.
#[test]
fn the_announce_workflow_reads_only_may_fail_and_names_every_products_channel() {
    use crate::release::announce;
    let workflow = read(".github/workflows/announce.yml");
    assert!(workflow.contains("  release:\n    types: [published]\n"));
    assert!(workflow.contains("  workflow_dispatch:\n"));
    assert!(workflow.contains("permissions:\n  contents: read\n"));
    assert!(!workflow.contains("write"), "no write permission");
    assert!(!workflow.contains("git push"));
    let job = job(&workflow, "announce");
    assert!(job.contains("    continue-on-error: true\n"));
    assert!(job.contains("persist-credentials: false"));
    assert!(job.contains(&format!(
        "{}: ${{{{ secrets.{} }}}}",
        announce::TOKEN_VAR,
        announce::TOKEN_VAR
    )));
    for product in announce::PRODUCTS {
        let var = announce::channel_var(product);
        assert!(
            job.contains(&format!("{var}: ${{{{ vars.{var} }}}}")),
            "{var}"
        );
    }
    assert!(job.contains("cargo xtask announce --tag \"$TAG\" --release-url \"$url\""));
}

/// Every product's release workflow.
const RELEASE_WORKFLOWS: [&str; 10] = [
    "athenaeum",
    "auberean",
    "dereth",
    "empyrean",
    "launcher",
    "lyceum",
    "network-ace",
    "network-hub",
    "web",
    "yalain",
];

/// **A release workflow deletes its product's older drafts once its own is made, and never a
/// tag**: a job after the draft job, the only other one that can write, lists the releases with
/// the token, has `cargo xtask stale-drafts` (built before any step holds the token) choose the
/// drafts, deletes each by its id, keeps every tag, and cannot fail the run.
#[test]
fn a_release_workflow_deletes_its_products_older_drafts_and_keeps_their_tags() {
    for name in RELEASE_WORKFLOWS {
        let file = format!(".github/workflows/release-{name}.yml");
        let workflow = read(&file);
        assert!(!workflow.contains("--cleanup-tag"), "{file}");
        assert!(!workflow.contains("gh release delete"), "{file}");
        let old = job(&workflow, "old-drafts");
        for needed in [
            "    if: github.ref_type == 'tag'\n",
            "    needs: draft\n",
            "    continue-on-error: true\n",
            "    permissions:\n      contents: write\n",
            "persist-credentials: false",
            "gh api --paginate \"repos/$GITHUB_REPOSITORY/releases?per_page=100\" > \
             \"$RUNNER_TEMP/releases.json\"",
            "cargo xtask stale-drafts \"$TAG\" --releases \"$RUNNER_TEMP/releases.json\" > \
             \"$RUNNER_TEMP/stale-drafts.txt\"",
            "gh api -X DELETE \"repos/$GITHUB_REPOSITORY/releases/$id\"",
            "done < \"$RUNNER_TEMP/stale-drafts.txt\"",
        ] {
            assert!(old.contains(needed), "{file}: {needed}");
        }
        let build = old.find("cargo build --locked -p xtask").expect("built");
        let token = old.find("GH_TOKEN").expect("the token");
        assert!(
            build < token,
            "{file}: built before any step holds the token"
        );
        let choose = old
            .split("- name: Choose this product's older drafts")
            .nth(1)
            .and_then(|s| s.split("\n      - ").next())
            .expect("the step that chooses");
        assert!(
            !choose.contains("TOKEN"),
            "{file}: chosen without the token"
        );
    }
}

/// **A release's notes count from the last release players got**: the workflows that write them
/// with `cargo xtask release-notes` give it the run's token to read GitHub's list of releases, and
/// the network's two find the last published release of their own in that list, never from the
/// tags alone.
#[test]
fn a_release_workflow_writes_notes_from_the_last_published_release() {
    for name in RELEASE_WORKFLOWS {
        let file = format!(".github/workflows/release-{name}.yml");
        let workflow = read(&file);
        assert!(!workflow.contains("git describe"), "{file}");
        let notes = workflow
            .split("- name: The release notes, from ")
            .nth(1)
            .and_then(|s| s.split("\n      - ").next())
            .or_else(|| {
                workflow
                    .split("- name: Stage, archive and checksum")
                    .nth(1)
                    .and_then(|s| s.split("\n      - ").next())
            })
            .unwrap_or_else(|| panic!("{file}: the notes step"));
        if name.starts_with("network-") {
            assert!(notes.contains("GH_TOKEN: ${{ github.token }}"), "{file}");
            assert!(
                notes.contains(&format!(
                    "select((.draft or .prerelease) | not) | .tag_name | \
                     select(startswith(\"{name}-v\"))"
                )),
                "{file}"
            );
        } else {
            assert!(notes.contains("cargo xtask release-notes"), "{file}");
            assert!(
                notes.contains("GITHUB_TOKEN: ${{ github.token }}"),
                "{file}"
            );
        }
    }
}

/// **A server release's upgrade declaration counts from the last release players got**: the step of
/// Empyrean's and Yalain's workflows that writes `release.json` gives `cargo xtask package --gather`
/// the run's token, read only, to read GitHub's list of releases.
#[test]
fn a_server_release_s_upgrade_declaration_is_written_with_github_s_list_of_releases() {
    for name in ["empyrean", "yalain"] {
        let file = format!(".github/workflows/release-{name}.yml");
        let workflow = read(&file);
        let gather = job(&workflow, "gather");
        let step = gather
            .split(&format!("- name: cargo xtask package {name} --gather\n"))
            .nth(1)
            .and_then(|s| s.split("\n      - ").next())
            .unwrap_or_else(|| panic!("{file}: the gather step"));
        assert!(
            step.contains(&format!("run: cargo xtask package {name} --gather dist")),
            "{file}"
        );
        assert!(step.contains("GITHUB_TOKEN: ${{ github.token }}"), "{file}");
        assert!(!gather.contains("contents: write"), "{file}: read only");
    }
}
