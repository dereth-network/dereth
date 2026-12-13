//! `cargo xtask release <product> <version> [--push] [--remote <name>] [--since <tag>]`: cut a
//! release of
//! Empyrean (`empyrean`), of the launcher (`launcher`), of Dereth (`dereth`: the client), of
//! Lyceum (`lyceum`: the world builder's editor and its command, one version), of one of
//! Asheron's Call 2's three products, Auberean (`auberean`: the client), Yalain (`yalain`: the
//! server) and Athenaeum (`athenaeum`: the world builder), or of one of the Dereth Network's two
//! products, its hub (`network-hub`) and its ACE mod (`network-ace`; [`network`]).
//!
//! On a clean `main` it sets the version of every crate that carries the product's version
//! (Empyrean: every `empyrean-*` crate; the launcher's own; Dereth: the client's; Lyceum: the editor,
//! the command and the Foundry; Auberean: the client and the headless client; Yalain: every
//! `yalain-*` crate; Athenaeum: the editor, the command and the Foundry) to `<version>` and commits
//! that with the lock files (skipped when the tree already carries it), runs `cargo xtask ci tier0`
//! (`cargo xtask ship` runs it once for all its releases instead), and for Asheron's Call 2's
//! products `cargo xtask ci tier1 --game auberean` too when its data is found, and packages the
//! host's own target as a smoke test, then makes the annotated tag `<product>-v<version>`
//! (`empyrean-v0.3.6`, `auberean-v0.1.0`). An Empyrean release also makes its
//! database upgrade fixture (`empyrean/crates/store/UPGRADES.md`) when the tree has none for that
//! release, and commits it with the version.
//!
//! A release counts from the last one players got: the product's newest published final release,
//! which it asks GitHub for before anything changes ([`published`]; `--since <tag>` names another,
//! and with neither it refuses). A final release turns the Unreleased section of the product's
//! `CHANGES.md` (`empyrean/CHANGES.md`, `dereth/CHANGES.md`, `lyceum/CHANGES.md`,
//! `auberean/CHANGES.md`, ...) into the release's own, dated, under a new empty Unreleased section,
//! with the section of every version tagged since the last published release folded in first,
//! oldest first, and their headings gone (players never got those versions), and says what it
//! folded; it commits that with the version. The section is the release notes' highlights
//! ([`notes`]). A Lyceum release, or one of Asheron's Call 2's, with no highlights (the folded
//! lines count) is refused before anything changes: its notes are mostly that section. It
//! prints the push command, which sends `main` and the tag in one atomic push, and runs it only
//! with `--push`: the product's release workflow
//! starts when the tag reaches the public repository, and builds, checks and drafts the release
//! from there, then deletes the product's older drafts, whose tags stay.
//!
//! The network's hub and ACE mod take the same steps with their own version files, their own
//! checks in place of tier 0 and a package, and their own tags (`network-hub-v<version>`,
//! `network-ace-v<version>`), and no change log: their workflows write the release notes from the
//! commits since the last published release of the same kind.

use std::path::Path;

use crate::package::version::Product;
use crate::package::{self, git, version};
use crate::util::{workspace_root, Profile};
use published::Releases;

pub mod announce;
pub mod network;
pub mod notes;
pub mod published;

/// What the release command reads from the repository before it changes anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoState {
    /// The checked-out branch (`HEAD` when detached).
    pub branch: String,
    /// Tracked files with uncommitted changes.
    pub uncommitted: Vec<String>,
    /// The version the tree carries now: the product's crates', or the network product's version
    /// files'.
    pub current: String,
    /// The product's release tags (`empyrean-v*`, `network-hub-v*`, ...) that exist here.
    pub local_tags: Vec<String>,
    /// The product's release tags on the remote, when it could be asked.
    pub remote_tags: Option<Vec<String>>,
}

/// What the release will do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The crates' version must be moved (and the move committed) first.
    pub bump: bool,
    pub tag: String,
}

/// Whether Empyrean `requested` may be released from `state`, and how; every reason it may not.
#[cfg(test)]
pub fn preconditions(requested: &str, state: &RepoState) -> Result<Plan, Vec<String>> {
    preconditions_for(Product::Empyrean, requested, state)
}

/// Whether `product`'s `requested` may be released from `state`, and how; every reason it may
/// not.
pub fn preconditions_for(
    product: Product,
    requested: &str,
    state: &RepoState,
) -> Result<Plan, Vec<String>> {
    preconditions_tagged(product.tag_for(requested), requested, state)
}

/// Whether `requested`, tagged `tag`, may be released from `state`, and how; every reason it may
/// not. The rules every product shares: a clean `main`, a release version not older than the one
/// the tree carries, and a tag that exists neither here nor on the remote.
pub fn preconditions_tagged(
    tag: String,
    requested: &str,
    state: &RepoState,
) -> Result<Plan, Vec<String>> {
    let mut problems = Vec::new();
    let wanted = version::parse_release_version(requested).map_err(|e| vec![e])?;
    if state.branch != "main" {
        problems.push(format!(
            "releases are cut from `main`; this checkout is on `{}`",
            state.branch
        ));
    }
    if !state.uncommitted.is_empty() {
        problems.push(format!(
            "the tree has uncommitted changes: {}",
            state.uncommitted.join("; ")
        ));
    }
    if state.local_tags.contains(&tag) {
        problems.push(format!("the tag {tag} already exists here"));
    }
    if state
        .remote_tags
        .as_ref()
        .is_some_and(|tags| tags.contains(&tag))
    {
        problems.push(format!("the tag {tag} already exists on the remote"));
    }
    let bump = match version::parse_release_version(&state.current) {
        Ok(current) if wanted < current => {
            problems.push(format!(
                "{requested} is older than the version the tree carries ({})",
                state.current
            ));
            false
        }
        Ok(_) => requested != state.current,
        Err(_) => true,
    };
    if problems.is_empty() {
        Ok(Plan { bump, tag })
    } else {
        Err(problems)
    }
}

/// The tags in `git tag -l` or `git ls-remote --tags` output.
pub fn tag_names(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|l| {
            let name = l.split_whitespace().last()?;
            let name = name.strip_prefix("refs/tags/").unwrap_or(name);
            let name = name.strip_suffix("^{}").unwrap_or(name);
            Some(name.to_owned())
        })
        .collect()
}

/// What a release does with its commit and tag once they are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Push {
    /// Pushes them (`--push`).
    Now,
    /// Prints the push for a person to run.
    Print,
    /// Leaves them to the caller, which pushes them with what it makes after (`cargo xtask ship`).
    Later,
}

/// The command that publishes a tagged release: `main` and the tag in one atomic push, so that
/// the remote takes both or neither, and a mirror of it carries them on in one sync.
pub fn push_command(remote: &str, tag: &str) -> Vec<String> {
    ["git", "push", "--atomic", remote, "main", tag]
        .map(str::to_owned)
        .to_vec()
}

const USAGE: &str = "usage: cargo xtask release \
                     empyrean|dereth|lyceum|auberean|yalain|athenaeum|network-hub|network-ace \
                     <MAJOR.MINOR.PATCH> [--push] [--remote <name>] [--since <tag>]";

/// What the command releases: Empyrean, Dereth, Lyceum or one of Asheron's Call 2's products, or
/// one of the Dereth Network's products.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Releasable {
    Product(Product),
    Network(network::Part),
}

impl Releasable {
    /// The product named on a command line.
    fn from_command_name(name: &str) -> Option<Self> {
        Product::from_command_name(name)
            .map(Self::Product)
            .or_else(|| network::Part::from_command_name(name).map(Self::Network))
    }
}

/// `cargo xtask release ...`.
pub fn release(args: &[String]) -> i32 {
    let Args {
        what,
        requested,
        push,
        remote,
        since,
    } = match parse(args) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let push = if push { Push::Now } else { Push::Print };
    let outcome = match what {
        Releasable::Product(product) => published::GitHubReleases::from_source_env(
            notes::source_env(product),
        )
        .and_then(|mut releases| {
            let counted = Counted {
                since: since.as_deref(),
                releases: &mut releases,
            };
            run(product, &requested, push, &remote, true, counted)
        }),
        Releasable::Network(part) => network::run(part, &requested, push, &remote),
    };
    match outcome {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("\nrelease: STOPPED\n{e}");
            1
        }
    }
}

/// Where a release counts from: the tag `--since` names, or else the newest published release as
/// `releases` lists them ([`published::base`]).
pub struct Counted<'a> {
    pub since: Option<&'a str>,
    pub releases: &'a mut dyn Releases,
}

impl std::fmt::Debug for Counted<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Counted")
            .field("since", &self.since)
            .finish_non_exhaustive()
    }
}

/// One release cut in this process: what `cargo xtask release <name> <requested> --push --remote
/// <remote>` does (`push` says what it does with the commit and tag it made), with `ace_dir` in
/// place of `DERETH_ACE_DIR` for the ACE mod's checks, and tier 0 left out when `tier0` is false; `releases` says which
/// releases were published. `cargo xtask ship` cuts its releases this way, never by starting
/// cargo, whose build of this program could not replace it while it runs, and runs tier 0 itself,
/// once, on the commit it ships.
///
/// # Errors
/// What the release command would stop with.
pub fn cut(
    name: &str,
    requested: &str,
    push: Push,
    remote: &str,
    ace_dir: Option<&Path>,
    tier0: bool,
    releases: &mut dyn Releases,
) -> Result<(), String> {
    match Releasable::from_command_name(name).ok_or(USAGE)? {
        Releasable::Product(product) => run(
            product,
            requested,
            push,
            remote,
            tier0,
            Counted {
                since: None,
                releases,
            },
        ),
        Releasable::Network(part) => network::run_with(
            part,
            requested,
            push,
            remote,
            ace_dir.map(|d| d.as_os_str().to_owned()),
            releases,
        ),
    }
}

/// What the release command was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Args {
    what: Releasable,
    requested: String,
    push: bool,
    remote: String,
    /// The tag of the release this one counts from, in place of the newest published one.
    since: Option<String>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut it = args.iter();
    let what = it
        .next()
        .and_then(|a| Releasable::from_command_name(a))
        .ok_or(USAGE)?;
    let mut requested = None;
    let mut push = false;
    let mut remote = "origin".to_owned();
    let mut since = None;
    while let Some(a) = it.next() {
        match a.as_str() {
            "--push" => push = true,
            "--remote" => remote = it.next().cloned().ok_or(USAGE)?,
            "--since" => since = Some(it.next().cloned().ok_or(USAGE)?),
            v if !v.starts_with("--") && requested.is_none() => requested = Some(v.to_owned()),
            other => return Err(format!("unexpected argument `{other}`\n{USAGE}")),
        }
    }
    if since.is_some() && matches!(what, Releasable::Network(_)) {
        return Err(format!(
            "--since is for the products with a change log; the network's notes are its \
             workflow's\n{USAGE}"
        ));
    }
    Ok(Args {
        what,
        requested: requested.ok_or(USAGE)?,
        push,
        remote,
        since,
    })
}

/// The repository's state for a product whose tags start `tag_prefix` and whose tree carries
/// `current`.
fn repo_state(
    ws: &Path,
    tag_prefix: &str,
    current: String,
    remote: &str,
) -> Result<RepoState, String> {
    let pattern = format!("{tag_prefix}*");
    let remote_pattern = format!("refs/tags/{pattern}");
    let remote_tags = match git(ws, &["ls-remote", "--tags", remote, &remote_pattern]) {
        Ok(out) => Some(tag_names(&out)),
        Err(e) => {
            println!("note: the remote `{remote}` could not be asked for its tags ({e}); only local tags are checked");
            None
        }
    };
    Ok(RepoState {
        branch: git(ws, &["rev-parse", "--abbrev-ref", "HEAD"])?,
        uncommitted: package::uncommitted(ws)?,
        current,
        local_tags: tag_names(&git(ws, &["tag", "--list", &pattern])?),
        remote_tags,
    })
}

fn state(ws: &Path, product: Product, remote: &str) -> Result<RepoState, String> {
    repo_state(ws, product.tag_prefix(), product.version(ws)?, remote)
}

/// The lock files a version change updates, as (the folder cargo runs in, the lock file),
/// relative to the workspace root.
fn locks(product: Product) -> &'static [(&'static str, &'static str)] {
    match product {
        Product::Empyrean
        | Product::Lyceum
        | Product::Auberean
        | Product::Yalain
        | Product::Athenaeum => &[("", "Cargo.lock")],
        Product::Dereth => version::DERETH_LOCKS,
        Product::Launcher => &[("launcher", "launcher/Cargo.lock")],
    }
}

/// Where Empyrean release `requested` keeps its database upgrade fixture, relative to the
/// workspace: one folder per release, named by its numeric version (`0.2.0-rc.1` is `0.2.0`), as
/// the store's upgrade harness reads them.
pub fn upgrade_fixture_dir(requested: &str) -> String {
    let core = requested.split('-').next().unwrap_or(requested);
    format!("empyrean/crates/store/tests/fixtures/upgrade/{core}")
}

/// For an Empyrean release whose fixture folder does not exist yet: make it with the store's
/// generator (after the version is set, so it is the new release's store that writes it) and stage
/// it. Returns the folder to commit, or `None` when there is nothing to make.
fn make_upgrade_fixture(
    ws: &Path,
    product: Product,
    requested: &str,
) -> Result<Option<String>, String> {
    if product != Product::Empyrean {
        return Ok(None);
    }
    let dir = upgrade_fixture_dir(requested);
    if ws.join(&dir).exists() {
        println!("=== the upgrade fixture {dir} is already there");
        return Ok(None);
    }
    println!("=== making the upgrade fixture {dir}");
    if !crate::util::run(
        ws,
        "cargo",
        &[
            "run",
            "-q",
            "--profile",
            "test-release",
            "-p",
            "empyrean-store",
            "--example",
            "upgrade_fixture",
            "--",
            &dir,
        ],
    ) {
        return Err(format!(
            "the upgrade fixture generator failed for {dir}; nothing is committed"
        ));
    }
    git(ws, &["add", "--", &dir])?;
    Ok(Some(dir))
}

/// `product`'s highlights file, as the release command reads and writes it.
fn changes_path(ws: &Path, product: Product) -> std::path::PathBuf {
    ws.join(notes::changes_file(product))
}

/// Whether a release of `product` is refused without highlights: Lyceum's and Asheron's Call 2's
/// products', whose notes are mostly that section (a first release's are only it). Dereth's and
/// Empyrean's say so and go on.
pub fn needs_highlights(product: Product) -> bool {
    product == Product::Lyceum || product.is_auberean_game()
}

/// The line a release's highlights get when the product's own folder is unchanged since its last
/// release and nobody wrote any: it is released only because crates it is built from changed.
pub const DEPENDENCY_ONLY: &str = "No changes of its own; built with the latest shared code.";

/// The folder of `product`'s own files, for the products whose releases need highlights.
#[must_use]
pub fn own_folder(product: Product) -> Option<&'static str> {
    match product {
        Product::Lyceum => Some("lyceum/"),
        Product::Auberean => Some("auberean/"),
        Product::Yalain => Some("yalain/"),
        Product::Athenaeum => Some("athenaeum/"),
        _ => None,
    }
}

/// Whether the changed files `changed` (paths from the repository's root) touch anything under
/// `folder` but its tests, its test kit (`<folder>testkit/`, which holds its behavior registry)
/// and its `RELEASING.md`, which no one using the product sees.
#[must_use]
pub fn changes_its_own(folder: &str, changed: &[String]) -> bool {
    changed.iter().any(|p| {
        let p = p.replace('\\', "/");
        p.starts_with(folder)
            && !p.contains("/tests/")
            && !p.ends_with("tests.rs")
            && !p.starts_with(&format!("{folder}testkit/"))
            && p != format!("{folder}RELEASING.md")
    })
}

/// Whether `product`'s own folder changed since its release `released` (its tag), tests aside:
/// the last release players got, so that a release whose draft was never published counts. A
/// product with no own folder, never released (`None`), or with no such tag here, counts as
/// changed.
///
/// # Errors
/// git failing on a tag that exists.
pub fn own_changed(ws: &Path, product: Product, released: Option<&str>) -> Result<bool, String> {
    let (Some(folder), Some(released)) = (own_folder(product), released) else {
        return Ok(true);
    };
    let tag = product.tag_for(released);
    if git(ws, &["tag", "--list", &tag])?.is_empty() {
        return Ok(true);
    }
    let changed: Vec<String> = git(
        ws,
        &["diff", "--name-only", &format!("{tag}..HEAD"), "--", folder],
    )?
    .lines()
    .map(str::to_owned)
    .collect();
    Ok(changes_its_own(folder, &changed))
}

/// Whether release `requested` has highlights in `changes` (its highlights file's text), counted
/// from the release players got last, `published` ([`notes::highlights`]): its own section when
/// the file has one, else the Unreleased section, which the release takes, and the sections of
/// every version between them that was never published. An error saying where to write them when
/// it has none.
pub fn check_highlights(
    file: &str,
    changes: &str,
    published: Option<&str>,
    requested: &str,
) -> Result<(), String> {
    match notes::highlights(changes, published, Some(requested)) {
        Some(h) if !h.is_empty() => Ok(()),
        _ => Err(format!(
            "{file} has no highlights for {requested}: write a few lines under `## {}` \
             saying what the release brings, and commit them",
            notes::UNRELEASED
        )),
    }
}

/// For a final release whose highlights file has no section for `requested` yet: fold every
/// section after the release players got last, `published` (each never-published version's, then
/// the Unreleased section) into one for `requested`, dated today, under a new empty Unreleased
/// section ([`notes::fold`]), say what was folded, and return the file to commit. `None` for a
/// pre-release (its notes show those sections, which stay for the final release), and when the
/// section is already there. A release `dependency_only` (its own folder unchanged) whose
/// Unreleased section is empty is first given [`DEPENDENCY_ONLY`] there, a pre-release's too.
fn stamp_changes(
    ws: &Path,
    product: Product,
    requested: &str,
    dependency_only: bool,
    published: Option<&str>,
) -> Result<Option<String>, String> {
    let file = notes::changes_file(product);
    let filled = if dependency_only {
        fill_dependency_only(ws, product)?
    } else {
        false
    };
    if version::is_prerelease(requested) {
        println!("=== {requested} is a pre-release: {file} keeps its Unreleased section");
        return Ok(filled.then(|| file.to_owned()));
    }
    let path = changes_path(ws, product);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("reading {file}: {e}"))?;
    if notes::section(&text, requested).is_some() {
        println!("=== {file} already has a section for {requested}");
        return Ok(filled.then(|| file.to_owned()));
    }
    if notes::highlights(&text, published, Some(requested)).is_none_or(|h| h.is_empty()) {
        println!(
            "note: {file} has nothing under Unreleased, nor under a version never published; the \
             release's notes will have no highlights"
        );
    }
    let (stamped, folded) = notes::fold(&text, published, requested, &notes::today())
        .map_err(|e| format!("{file}: {e}"))?;
    std::fs::write(&path, stamped).map_err(|e| format!("writing {file}: {e}"))?;
    match notes::folded_said(&folded, requested) {
        Some(said) => println!("=== {file}: {said}"),
        None => println!("=== {file}: Unreleased is now {requested}"),
    }
    Ok(Some(file.to_owned()))
}

/// `product`'s highlights file with [`DEPENDENCY_ONLY`] written under an empty Unreleased
/// section; whether it was.
fn fill_dependency_only(ws: &Path, product: Product) -> Result<bool, String> {
    let file = notes::changes_file(product);
    let path = changes_path(ws, product);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("reading {file}: {e}"))?;
    let Some(filled) = notes::fill_unreleased(&text, DEPENDENCY_ONLY) else {
        return Ok(false);
    };
    std::fs::write(&path, filled).map_err(|e| format!("writing {file}: {e}"))?;
    println!("=== {file}: its own folder is unchanged, so its highlights say so");
    Ok(true)
}

/// The launcher a game's smoke package holds: built here, for that smoke test alone, since its
/// release is only made once its tag is pushed. The folder its files are in.
fn smoke_launcher(ws: &Path, host: &str, version: &str) -> Result<std::path::PathBuf, String> {
    println!("\n=== the launcher {version}, for the smoke test");
    package::auberean::build_flavor(
        &package::launcher::FLAVOR,
        ws,
        version,
        version,
        &[host.to_owned()],
        None,
        false,
        None,
        None,
        None,
        None,
    )
}

/// A game's release holds the launcher version in the tree, so that must be released first, and
/// the launcher unchanged since. Whether a release is refused for it, and how to cut it.
fn launcher_is_released(ws: &Path, remote: &str, version: &str) -> Result<(), String> {
    let tag = Product::Launcher.tag_for(version);
    let here = git(ws, &["tag", "--list", &tag])?;
    let there = git(ws, &["ls-remote", "--tags", remote, &tag]).unwrap_or_default();
    let changed = if here.is_empty() {
        Vec::new()
    } else {
        git(
            ws,
            &[
                "diff",
                "--name-only",
                &tag,
                "HEAD",
                "--",
                "launcher",
                ":(exclude,glob)**/*.md",
            ],
        )?
        .lines()
        .map(str::to_owned)
        .collect()
    };
    launcher_refusal(&tag, !here.is_empty() || !there.is_empty(), &changed).map_or(Ok(()), Err)
}

/// Why a game's release can't go ahead, given whether the launcher's `tag` exists and the launcher
/// files `changed` since it.
pub(crate) fn launcher_refusal(tag: &str, exists: bool, changed: &[String]) -> Option<String> {
    let version = tag
        .strip_prefix(version::LAUNCHER_TAG_PREFIX)
        .unwrap_or(tag);
    if !exists {
        // A tree carrying a pre-release hasn't had the release itself yet.
        let release = version.split('-').next().unwrap_or(version);
        return Some(format!(
            "this release holds the launcher {version}, which has no tag {tag}: release it first, \
             with `cargo xtask release launcher {release}`"
        ));
    }
    if changed.is_empty() {
        return None;
    }
    Some(format!(
        "the launcher has changed since {tag} ({}): release it first, with \
         `cargo xtask release launcher <version>`",
        changed.join(", ")
    ))
}

fn run(
    product: Product,
    requested: &str,
    push: Push,
    remote: &str,
    tier0: bool,
    counted: Counted<'_>,
) -> Result<(), String> {
    let ws = workspace_root();
    let name = product.display_name();
    let state = state(&ws, product, remote)?;
    let plan = preconditions_for(product, requested, &state).map_err(|p| p.join("\n"))?;
    // The release players got last, which this one counts from: asked before anything changes, so
    // that GitHub not answering stops the release here.
    let base = published::base(
        product.tag_prefix(),
        counted.since,
        Some(requested),
        &state.local_tags,
        counted.releases,
    )?;
    match &base.tag {
        Some(tag) => println!("=== {name} counts from {tag}, the last release players got"),
        None => println!("=== {name} has never been published: this is its first release"),
    }
    // The upgrade declaration (`empyrean/releases.toml`, `yalain/releases.toml` and the code) is
    // checked before anything changes, counted from the same list of published releases: a patch
    // release that declares anything is refused here.
    match product {
        Product::Empyrean => {
            package::declaration::for_release(&ws, requested, &mut *counted.releases)?;
        }
        Product::Yalain => {
            package::yalain_declaration::for_release(&ws, requested, &mut *counted.releases)?;
        }
        _ => {}
    }
    // A Lyceum release's notes are mostly its highlights, and so are Asheron's Call 2's products',
    // so a release without them is refused here, before anything changes; Dereth's and Empyrean's
    // say so and go on.
    let launcher_version = Product::Launcher.version(&ws)?;
    if product.holds_launcher() {
        launcher_is_released(&ws, remote, &launcher_version)?;
    }
    // A release only of crates it is built from, its own folder unchanged, needs none: its
    // highlights say so.
    let dependency_only =
        needs_highlights(product) && !own_changed(&ws, product, base.version.as_deref())?;
    if needs_highlights(product) && !dependency_only {
        let file = notes::changes_file(product);
        let text = std::fs::read_to_string(changes_path(&ws, product))
            .map_err(|e| format!("reading {file}: {e}"))?;
        check_highlights(file, &text, base.version.as_deref(), requested)?;
    }

    if plan.bump {
        println!(
            "=== setting {name}'s crates to {requested} (from {})",
            state.current
        );
        let mut paths = Vec::new();
        for manifest in product.manifests(&ws)? {
            let text = std::fs::read_to_string(&manifest)
                .map_err(|e| format!("reading {}: {e}", manifest.display()))?;
            let edited = version::set_package_version(&text, requested)
                .map_err(|e| format!("{}: {e}", manifest.display()))?;
            std::fs::write(&manifest, edited)
                .map_err(|e| format!("writing {}: {e}", manifest.display()))?;
            paths.push(
                manifest
                    .strip_prefix(&ws)
                    .unwrap_or(&manifest)
                    .display()
                    .to_string()
                    .replace('\\', "/"),
            );
        }
        // Each lock file's entries for its workspace's own packages, and nothing else.
        for (dir, lock) in locks(product) {
            if !crate::util::run(
                &ws.join(dir),
                "cargo",
                &["update", "--workspace", "--offline"],
            ) {
                return Err(format!(
                    "`cargo update --workspace` failed for {lock}; the manifests are edited but \
                     nothing is committed"
                ));
            }
            paths.push((*lock).to_owned());
        }
        let now = product.version(&ws)?;
        if now != requested {
            return Err(format!(
                "after the edit the crates carry {now}, not {requested}"
            ));
        }
        if let Some(dir) = make_upgrade_fixture(&ws, product, requested)? {
            paths.push(dir);
        }
        if let Some(file) = stamp_changes(
            &ws,
            product,
            requested,
            dependency_only,
            base.version.as_deref(),
        )? {
            paths.push(file);
        }
        let message = format!("{name} {requested}");
        let mut args = vec!["commit", "-m", &message, "--"];
        args.extend(paths.iter().map(String::as_str));
        git(&ws, &args)?;
        println!("committed: {message}");
    } else {
        println!("=== the crates already carry {requested}; nothing to bump");
        let mut paths = Vec::new();
        if let Some(dir) = make_upgrade_fixture(&ws, product, requested)? {
            paths.push(dir);
        }
        if let Some(file) = stamp_changes(
            &ws,
            product,
            requested,
            dependency_only,
            base.version.as_deref(),
        )? {
            paths.push(file);
        }
        if !paths.is_empty() {
            let message = format!("{name} {requested}");
            let mut args = vec!["commit", "-m", &message, "--"];
            args.extend(paths.iter().map(String::as_str));
            git(&ws, &args)?;
            println!("committed: {message}");
        }
    }

    let head = git(&ws, &["rev-parse", "HEAD"])?;
    let undo = if plan.bump {
        "\nThe version commit stays; fix the failure and run this again (it will not bump twice), \
         or drop the commit with `git reset --hard HEAD~1`."
    } else {
        ""
    };
    if tier0 {
        println!("\n=== cargo xtask ci tier0 on {head}");
        if crate::tier0(Profile::TestRelease, crate::game::Game::All) != 0 {
            return Err(format!("tier 0 failed; no tag was made.{undo}"));
        }
    } else {
        println!("\n=== tier 0 is not run again: `cargo xtask ship` ran it on the commit it ships");
    }
    if product.is_auberean_game() {
        tier1_auberean(&head, undo)?;
    }
    println!("\n=== packaging the host's own target as a smoke test");
    let host = String::from_utf8_lossy(
        &std::process::Command::new("rustc")
            .arg("-vV")
            .output()
            .map_err(|e| format!("rustc: {e}"))?
            .stdout,
    )
    .lines()
    .find_map(|l| l.strip_prefix("host: ").map(str::to_owned))
    .ok_or("rustc -vV named no host")?;
    match product {
        Product::Empyrean => package::build_packages(&ws, &[host], None, false),
        // A macOS host needs MoltenVK for these, named as the package command takes it.
        Product::Dereth => {
            let launcher = smoke_launcher(&ws, &host, &launcher_version)?;
            package::dereth::build_packages(&ws, &[host], None, false, None, Some(&launcher))
        }
        Product::Lyceum => package::lyceum::build_packages(&ws, &[host], None, false, None),
        Product::Auberean => {
            let launcher = smoke_launcher(&ws, &host, &launcher_version)?;
            package::auberean::build_packages(&ws, &[host], None, false, Some(&launcher))
        }
        Product::Yalain => package::yalain::build_packages(&ws, &[host], None, false),
        Product::Launcher => package::auberean::build_flavor(
            &package::launcher::FLAVOR,
            &ws,
            requested,
            requested,
            &[host],
            None,
            false,
            None,
            None,
            None,
            None,
        ),
        Product::Athenaeum => {
            package::desktop::build_packages(&package::athenaeum::SPEC, &ws, &[host], None, false)
        }
    }
    .map_err(|e| format!("packaging failed; no tag was made.{undo}\n{e}"))?;

    let message = format!("{name} {requested}");
    git(&ws, &["tag", "-a", &plan.tag, "-m", &message, &head])?;
    println!("\ntagged {} at {head}", plan.tag);
    let request = notes::Request {
        version: Some(requested.to_owned()),
        since: base.tag.clone(),
        ..notes::Request::default()
    };
    match notes::notes(&ws, product, &request, counted.releases) {
        Ok(text) => {
            println!("\n=== the release notes the workflow will write from this tag\n\n{text}")
        }
        Err(e) => println!("note: the release notes could not be previewed: {e}"),
    }

    let command = push_command(remote, &plan.tag);
    match push {
        Push::Later => {}
        Push::Now => {
            let args: Vec<&str> = command[1..].iter().map(String::as_str).collect();
            if !crate::util::run(&ws, "git", &args) {
                return Err(format!(
                    "`{}` failed; run it again by hand",
                    command.join(" ")
                ));
            }
            println!(
                "\npushed. When the tag reaches GitHub, the release workflow builds every target \
                 and drafts the release; publish the draft after reviewing it (RELEASING.md)."
            );
        }
        Push::Print => {
            println!("\nNothing is pushed. To publish, run:");
            println!("    {}", command.join(" "));
            println!(
                "When the tag reaches GitHub, the release workflow builds every target and drafts \
                 the release (RELEASING.md). To undo instead: `git tag -d {}`{}.",
                plan.tag,
                if plan.bump {
                    " and `git reset --hard HEAD~1`"
                } else {
                    ""
                }
            );
        }
    }
    Ok(())
}

/// For a release of one of Asheron's Call 2's products: `cargo xtask ci tier1 --game auberean`
/// on `head`, when its data (the end-of-retail data files and the capture index) is found; a note
/// saying it was not run when it is not.
fn tier1_auberean(head: &str, undo: &str) -> Result<(), String> {
    use crate::gates::auberean::{shortfall, Data};
    let missing: Vec<String> = [Data::Installs, Data::Captures]
        .into_iter()
        .filter_map(shortfall)
        .collect();
    if !missing.is_empty() {
        println!(
            "\nnote: `cargo xtask ci tier1 --game auberean` is not run: {}",
            missing.join("; ")
        );
        return Ok(());
    }
    println!("\n=== cargo xtask ci tier1 --game auberean on {head}");
    if crate::tier1(&[], Profile::TestRelease, crate::game::Game::Auberean) != 0 {
        return Err(format!(
            "tier 1 of Asheron's Call 2 failed; no tag was made.{undo}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
