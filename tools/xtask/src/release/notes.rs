//! A release's notes: the curated highlights of the product's `CHANGES.md`, then every commit
//! since the previous release that changed what the product ships, grouped under a few headings.
//!
//! **The previous release is the last one players got**: the product's newest published final
//! release, as GitHub lists them ([`published`]), never a draft or a pre-release. A version tagged
//! after it whose draft was never published brought players nothing, so its section of
//! `CHANGES.md` is this release's too ([`highlights`]; a final release folds those sections into
//! its own, [`fold`]) and its commits are listed again. When GitHub can't be asked, the notes are
//! refused unless `--since <tag>` names the release to count from.
//!
//! `main` gets one commit per finished piece of work and its subject says what the product now
//! does, so the subjects are the changelog. A commit counts when it changes something the release
//! ships, and is neither a test nor a document:
//!
//! - **Dereth** (the client): a file under `dereth/` or `core/` (but the game servers' own shared
//!   crates), the web client's relay, or the relay that comes beside the client.
//! - **Empyrean** (the server): a file under `empyrean/`, or under one of the shared `core/`
//!   crates the server is built from when the commit changes nothing that only the client ships
//!   (a client change that touches a shared crate on the way is the client's). The updater and
//!   the WebSocket endpoint both game servers run count for Empyrean and Yalain alike.
//! - **Lyceum** (the world builder): a file under `lyceum/` other than the sample world. The
//!   client's drawing it is built on is the client's, and is not listed again.
//! - **Auberean** (Asheron's Call 2's client): a file under `auberean/` other than its test kit
//!   and its world viewer, or under `core/auberean-*`. Dereth's do not count the latter.
//! - **Yalain** (Asheron's Call 2's server): a file under `yalain/` other than its test kit, or
//!   under one of the `core/auberean-*` crates the server is built from when the commit changes
//!   nothing that only the client ships, or under the game servers' own shared crates.
//! - **Athenaeum** (Asheron's Call 2's world builder): a file under `athenaeum/`. The client and
//!   the server it carries are theirs, and are not listed again.
//!
//! The other product's commits, CI's, the tools', test-only and documentation-only commits, the
//! releases' own version commits, and commits whose subject says they only restructure the code
//! ([`is_restructure`]) are left out. Each kept subject goes under one heading,
//! chosen from its words and then from where its files are; one the rules cannot place goes under
//! "Other changes" rather than a guess. A product's first release, with no earlier release to
//! count from, has its highlights alone.
//!
//! **Dereth's notes end by naming New Dereth's land** its art tool makes ([`land_line`]): the land
//! format and revision the tool's source says, from the same tree as the highlights (a tree
//! without the converter says none). The launcher reads that line from Dereth's newest release to
//! tell a player a newer land is there.
//!
//! `cargo xtask release-notes <product> [--since <tag>] [--version <v>] [--out <file>]`, for
//! `dereth`, `empyrean`, `lyceum`, `auberean`, `yalain` or `athenaeum`, prints the notes (or writes them to `<file>`); each product's
//! release workflow runs it on the tag and puts the file at the start of the release's
//! description.

use std::path::{Path, PathBuf};

use super::published::{self, Releases};
use crate::package::version::Product;
use crate::package::{self, git, version};

/// Dereth's curated highlights, relative to the workspace root.
pub const CHANGES: &str = "dereth/CHANGES.md";

/// Empyrean's curated highlights, relative to the workspace root.
pub const EMPYREAN_CHANGES: &str = "empyrean/CHANGES.md";

/// Lyceum's curated highlights, relative to the workspace root.
pub const LYCEUM_CHANGES: &str = "lyceum/CHANGES.md";

/// Auberean's curated highlights, relative to the workspace root.
pub const AUBEREAN_CHANGES: &str = "auberean/CHANGES.md";

/// Yalain's curated highlights, relative to the workspace root.
pub const YALAIN_CHANGES: &str = "yalain/CHANGES.md";

/// Athenaeum's curated highlights, relative to the workspace root.
pub const ATHENAEUM_CHANGES: &str = "athenaeum/CHANGES.md";

/// The launcher's curated highlights, relative to the workspace root.
pub const LAUNCHER_CHANGES: &str = "launcher/CHANGES.md";

/// `product`'s curated highlights, relative to the workspace root.
pub fn changes_file(product: Product) -> &'static str {
    match product {
        Product::Dereth => CHANGES,
        Product::Empyrean => EMPYREAN_CHANGES,
        Product::Lyceum => LYCEUM_CHANGES,
        Product::Auberean => AUBEREAN_CHANGES,
        Product::Yalain => YALAIN_CHANGES,
        Product::Athenaeum => ATHENAEUM_CHANGES,
        Product::Launcher => LAUNCHER_CHANGES,
    }
}

/// The heading of the section that collects highlights until the next release.
pub const UNRELEASED: &str = "Unreleased";

/// One commit: its subject and the paths it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub subject: String,
    pub paths: Vec<String>,
    /// Every change to its shipped files is a comment or a blank line ([`comment_only`]).
    pub comment_only: bool,
}

/// A heading of the notes' "All changes", in the order they are printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Gameplay,
    GraphicsSound,
    Interface,
    Launcher,
    /// Empyrean's: the world's content, its spawns and the data it is built from.
    World,
    /// Empyrean's: configuration, updates, the databases and the importer.
    Operations,
    /// Lyceum's: the editor.
    Editor,
    /// Lyceum's and Athenaeum's: the Foundry and the product's command.
    Foundry,
    Fixes,
    Other,
}

impl Group {
    pub const ALL: [Self; 10] = [
        Self::Gameplay,
        Self::GraphicsSound,
        Self::Interface,
        Self::Launcher,
        Self::World,
        Self::Operations,
        Self::Editor,
        Self::Foundry,
        Self::Fixes,
        Self::Other,
    ];

    /// The heading in `product`'s notes: the Foundry's names the product's own command.
    pub fn heading_for(self, product: Product) -> &'static str {
        match (self, product) {
            (Self::Foundry, Product::Athenaeum) => "Foundry and the athenaeum command",
            _ => self.heading(),
        }
    }

    pub fn heading(self) -> &'static str {
        match self {
            Self::Gameplay => "Gameplay",
            Self::GraphicsSound => "Graphics & sound",
            Self::Interface => "Interface",
            Self::Launcher => "Launcher",
            Self::World => "World and content",
            Self::Operations => "Operations",
            Self::Editor => "Editor",
            Self::Foundry => "Foundry and the lyceum command",
            Self::Fixes => "Fixes",
            Self::Other => "Other changes",
        }
    }
}

/// Paths outside these are not part of what a Dereth release ships.
const SHIPPED: &[&str] = &["dereth/", "core/", "tools/web-relay/", "empyrean/relay/"];

/// The core crates that are Asheron's Call 2's, not Dereth's, though they are under `core/`.
const AUBEREAN_CORE: &str = "core/auberean-";

/// The shared crates both game servers run, and no client: the updater and the WebSocket
/// endpoint. They count for Empyrean's notes and Yalain's, never Dereth's.
const SERVERS_CORE: &[&str] = &["core/server-updater/", "core/server-websocket/"];

/// The Asheron's Call 2 core crates Yalain is built from (its program's dependency tree); the rest
/// of `core/auberean-*` is the client's alone.
const YALAIN_CORE: &[&str] = &[
    "core/auberean-assets/",
    "core/auberean-dat/",
    "core/auberean-pack/",
    "core/auberean-physics/",
    "core/auberean-port/",
    "core/auberean-primitives/",
    "core/auberean-protocol/",
    "core/auberean-script/",
    "core/auberean-text/",
    "core/auberean-world/",
];

/// The shared crates Empyrean is built from (its binaries' dependency tree); the rest of `core/`
/// is the client's alone.
const SERVER_CORE: &[&str] = &[
    "core/animation/",
    "core/assets/",
    "core/dat/",
    "core/physics/",
    "core/primitives/",
    "core/protocol/",
    "core/rules/",
    "core/transport/",
    "core/world-data/",
];

/// Whether `path` is a test, a fixture, a test kit or a document.
fn test_or_document(path: &str) -> bool {
    path.starts_with("dereth/testkit/")
        || path.starts_with("empyrean/testkit/")
        || path.starts_with("auberean/testkit/")
        || path.starts_with("yalain/testkit/")
        || path.contains("/tests/")
        || path.contains("/benches/")
        || path.contains("/fixtures/")
        || path.ends_with("/tests.rs")
        || path.ends_with("_tests.rs")
        || path.ends_with(".md")
}

/// Whether `path` is part of the shipped client: under a shipped folder, and neither a
/// test, a fixture, the test kit nor a document.
pub fn ships(path: &str) -> bool {
    SHIPPED.iter().any(|p| path.starts_with(p))
        && !path.starts_with(AUBEREAN_CORE)
        && !SERVERS_CORE.iter().any(|p| path.starts_with(p))
        && !test_or_document(path)
}

/// Whether `path` is part of the shipped server: under `empyrean/` or a shared crate it is built
/// from, and neither a test, a fixture, the test kit nor a document.
pub fn server_ships(path: &str) -> bool {
    (path.starts_with("empyrean/")
        || SERVER_CORE.iter().any(|p| path.starts_with(p))
        || SERVERS_CORE.iter().any(|p| path.starts_with(p)))
        && !test_or_document(path)
}

/// Whether `path` is part of the shipped world builder: under `lyceum/`, and neither the sample
/// world, a test, a fixture nor a document.
pub fn lyceum_ships(path: &str) -> bool {
    path.starts_with("lyceum/") && !path.starts_with("lyceum/sample/") && !test_or_document(path)
}

/// Whether `path` is part of the shipped Asheron's Call 2 client: under `auberean/` (but not its
/// test kit or its world viewer) or `core/auberean-*`, and neither a test, a fixture nor a
/// document.
pub fn auberean_ships(path: &str) -> bool {
    ((path.starts_with("auberean/") && !path.starts_with("auberean/viewer/"))
        || path.starts_with(AUBEREAN_CORE))
        && !test_or_document(path)
}

/// Whether `path` is part of the shipped Asheron's Call 2 server: under `yalain/` or a core crate
/// it is built from, and neither a test, a fixture, the test kit nor a document.
pub fn yalain_ships(path: &str) -> bool {
    (path.starts_with("yalain/")
        || YALAIN_CORE.iter().any(|p| path.starts_with(p))
        || SERVERS_CORE.iter().any(|p| path.starts_with(p)))
        && !test_or_document(path)
}

/// Whether `path` is part of the shipped Asheron's Call 2 world builder: under `athenaeum/`, and
/// neither a test, a fixture nor a document.
pub fn athenaeum_ships(path: &str) -> bool {
    path.starts_with("athenaeum/") && !test_or_document(path)
}

/// Whether `path` is part of the shipped launcher: under `launcher/`, and neither a test, a fixture
/// nor a document.
pub fn launcher_ships(path: &str) -> bool {
    path.starts_with("launcher/") && !test_or_document(path)
}

/// Whether `path` is part of what `product` ships.
fn product_ships(product: Product, path: &str) -> bool {
    match product {
        Product::Dereth => ships(path),
        Product::Empyrean => server_ships(path),
        Product::Lyceum => lyceum_ships(path),
        Product::Auberean => auberean_ships(path),
        Product::Yalain => yalain_ships(path),
        Product::Athenaeum => athenaeum_ships(path),
        Product::Launcher => launcher_ships(path),
    }
}

/// The paths of `commit` that `product`'s release ships. For Empyrean, a commit that changes
/// something only the client ships counts only for what it changes under `empyrean/`: its
/// shared-crate changes serve the client.
fn shipped_paths(product: Product, commit: &Commit) -> Vec<&str> {
    let shipped: Vec<&str> = commit
        .paths
        .iter()
        .map(String::as_str)
        .filter(|p| product_ships(product, p))
        .collect();
    if product == Product::Empyrean
        && !shipped.iter().any(|p| p.starts_with("empyrean/"))
        && commit.paths.iter().any(|p| ships(p) && !server_ships(p))
    {
        return Vec::new();
    }
    if product == Product::Yalain
        && !shipped.iter().any(|p| p.starts_with("yalain/"))
        && commit
            .paths
            .iter()
            .any(|p| auberean_ships(p) && !yalain_ships(p))
    {
        return Vec::new();
    }
    shipped
}

/// The heading a path's folder implies for `product`, when it implies one.
fn path_group(product: Product, path: &str) -> Option<Group> {
    match product {
        Product::Dereth => client_path_group(path),
        Product::Empyrean => server_path_group(path),
        Product::Lyceum => lyceum_path_group(path),
        Product::Auberean => auberean_path_group(path),
        Product::Yalain => yalain_path_group(path),
        Product::Athenaeum => athenaeum_path_group(path),
        Product::Launcher => Some(Group::Launcher),
    }
}

/// The heading an Asheron's Call 2 client path's folder implies, when it implies one.
fn auberean_path_group(path: &str) -> Option<Group> {
    let under = |dirs: &[&str]| dirs.iter().any(|d| path.starts_with(d));
    if under(&[
        "auberean/client/crates/draw/",
        "auberean/client/crates/gpu/",
        "core/auberean-world/",
        "core/auberean-animation/",
    ]) {
        Some(Group::GraphicsSound)
    } else if under(&[
        "auberean/client/crates/ui/",
        "auberean/client/crates/ui-game/",
        "auberean/client/crates/options/",
        "auberean/client/crates/interface/",
        "core/auberean-text/",
    ]) {
        Some(Group::Interface)
    } else if under(&["core/auberean-physics/", "core/auberean-client-model/"]) {
        Some(Group::Gameplay)
    } else {
        None
    }
}

/// The heading an Asheron's Call 2 server path's folder implies, when it implies one.
fn yalain_path_group(path: &str) -> Option<Group> {
    let under = |dirs: &[&str]| dirs.iter().any(|d| path.starts_with(d));
    if under(&[
        "yalain/server/",
        "yalain/crates/store/",
        "yalain/crates/net/",
    ]) {
        Some(Group::Operations)
    } else if under(&[
        "yalain/crates/content/",
        "yalain/crates/world-db/",
        "core/auberean-dat/",
        "core/auberean-pack/",
    ]) {
        Some(Group::World)
    } else if under(&["yalain/crates/world/", "core/auberean-physics/"]) {
        Some(Group::Gameplay)
    } else {
        None
    }
}

/// The heading an Asheron's Call 2 world builder path's folder implies, when it implies one.
fn athenaeum_path_group(path: &str) -> Option<Group> {
    if path.starts_with("athenaeum/editor/") {
        Some(Group::Editor)
    } else if path.starts_with("athenaeum/crates/foundry/") || path.starts_with("athenaeum/cli/") {
        Some(Group::Foundry)
    } else {
        None
    }
}

/// The heading a world builder path's folder implies, when it implies one.
fn lyceum_path_group(path: &str) -> Option<Group> {
    let window = [
        "editor",
        "crates/desk",
        "crates/looks",
        "crates/stage",
        "crates/widgets",
        "crates/window",
    ];
    let is = |of: &&str| {
        path.strip_prefix("lyceum/")
            .is_some_and(|p| p.starts_with(*of))
    };
    if window.iter().any(is) {
        Some(Group::Editor)
    } else if path.starts_with("lyceum/crates/foundry/") || path.starts_with("lyceum/cli/") {
        Some(Group::Foundry)
    } else {
        None
    }
}

/// The heading a server path's folder implies, when it implies one.
fn server_path_group(path: &str) -> Option<Group> {
    let under = |dirs: &[&str]| dirs.iter().any(|d| path.starts_with(d));
    if under(&[
        "empyrean/server/",
        "empyrean/import/",
        "empyrean/crates/store/",
        "empyrean/releases.toml",
    ]) {
        Some(Group::Operations)
    } else if under(&[
        "empyrean/crates/content/",
        "empyrean/crates/dat/",
        "empyrean/crates/tables/",
        "core/dat/",
        "core/world-data/",
    ]) {
        Some(Group::World)
    } else if under(&[
        "empyrean/crates/world/",
        "empyrean/crates/entity/",
        "core/physics/",
        "core/rules/",
    ]) {
        Some(Group::Gameplay)
    } else {
        None
    }
}

/// The heading a client path's folder implies, when it implies one.
fn client_path_group(path: &str) -> Option<Group> {
    let under = |dirs: &[&str]| dirs.iter().any(|d| path.starts_with(d));
    if under(&["launcher/"]) {
        Some(Group::Launcher)
    } else if under(&[
        "dereth/client/crates/render/",
        "core/render-cpu/",
        "dereth/client/crates/world-render/",
        "core/audio/",
        "core/terrain/",
        "core/landscape/",
    ]) {
        Some(Group::GraphicsSound)
    } else if under(&[
        "dereth/client/crates/ui/",
        "dereth/client/crates/ui-screens/",
        "dereth/client/crates/input/",
        "dereth/client/crates/console/",
        "dereth/client/crates/clipboard/",
    ]) {
        Some(Group::Interface)
    } else if under(&["core/physics/", "core/rules/", "core/client-model/"]) {
        Some(Group::Gameplay)
    } else {
        None
    }
}

/// Word stems that place a subject under a heading. A stem of four letters or more matches any
/// word it begins; a shorter one matches the word itself or its plural.
const WORDS: &[(Group, &[&str])] = &[
    (
        Group::GraphicsSound,
        &[
            "draw", "drawn", "render", "particle", "light", "shadow", "texture", "mesh", "terrain",
            "sky", "water", "fog", "colour", "color", "sound", "audio", "music", "volume",
            "graphic", "shader", "mip", "sampler", "vulkan", "gpu", "pixel", "flame", "smoke",
        ],
    ),
    (
        Group::Interface,
        &[
            "key", "keyboard", "mouse", "cursor", "click", "window", "panel", "chat", "menu",
            "button", "ui", "tooltip", "hotkey", "quickbar", "slider", "font", "dialog", "toolbar",
            "radar", "screen",
        ],
    ),
    (
        Group::Gameplay,
        &[
            "combat",
            "attack",
            "spell",
            "magic",
            "melee",
            "missile",
            "move",
            "jump",
            "walk",
            "physics",
            "collision",
            "inventory",
            "item",
            "vendor",
            "shop",
            "buy",
            "sell",
            "trade",
            "quest",
            "fellowship",
            "allegiance",
            "skill",
            "vital",
            "health",
            "stamina",
            "corpse",
            "loot",
            "portal",
            "teleport",
            "emote",
        ],
    ),
    (Group::Launcher, &["launcher"]),
];

/// Word stems that place a server commit's subject under a heading, matched as [`WORDS`] are.
const SERVER_WORDS: &[(Group, &[&str])] = &[
    (
        Group::Gameplay,
        &[
            "combat",
            "attack",
            "weapon",
            "wield",
            "spell",
            "magic",
            "melee",
            "missile",
            "move",
            "jump",
            "physics",
            "collision",
            "inventory",
            "item",
            "vendor",
            "shop",
            "buy",
            "sell",
            "trade",
            "fellowship",
            "allegiance",
            "skill",
            "vital",
            "health",
            "stamina",
            "corpse",
            "portal",
            "teleport",
            "death",
        ],
    ),
    (
        Group::World,
        &[
            "landblock",
            "spawn",
            "generator",
            "monster",
            "creature",
            "npc",
            "weenie",
            "content",
            "dungeon",
            "dat",
            "quest",
            "recipe",
            "loot",
            "emote",
            "treasure",
        ],
    ),
    (
        Group::Operations,
        &[
            "config",
            "setting",
            "update",
            "upgrade",
            "database",
            "migration",
            "backup",
            "sqlite",
            "operator",
            "admin",
            "install",
            "setup",
            "release",
            "log",
            "websocket",
            "status",
            "shutdown",
            "restart",
            "startup",
            "importer",
            "fetch",
        ],
    ),
];

/// Word stems that place a world builder commit's subject under a heading, matched as [`WORDS`]
/// are.
const LYCEUM_WORDS: &[(Group, &[&str])] = &[
    (
        Group::Editor,
        &[
            "editor",
            "panel",
            "camera",
            "gizmo",
            "window",
            "browser",
            "thumbnail",
            "button",
            "click",
            "mouse",
            "keyboard",
            "key",
            "undo",
            "redo",
            "tooltip",
            "dock",
        ],
    ),
    (
        Group::Foundry,
        &[
            "foundry", "pack", "bake", "import", "overlay", "validate", "lockfile", "compile",
            "command", "cli",
        ],
    ),
];

/// Words that mark a subject as a fix whatever it is about.
const FIX_WORDS: &[&str] = &[
    "fix",
    "fixes",
    "fixed",
    "crash",
    "crashes",
    "regression",
    "hang",
];

/// The subject's words, lower-cased, split at anything that is not a letter or a digit.
fn words(subject: &str) -> Vec<String> {
    subject
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

fn stem_matches(stem: &str, word: &str) -> bool {
    if stem.len() >= 4 {
        word.starts_with(stem)
    } else {
        word == stem || word.strip_suffix('s') == Some(stem)
    }
}

/// The headings the subject's words name for `product`.
fn word_groups(product: Product, subject: &str) -> Vec<Group> {
    let words = words(subject);
    let table = match product {
        Product::Dereth | Product::Auberean | Product::Launcher => WORDS,
        Product::Empyrean | Product::Yalain => SERVER_WORDS,
        Product::Lyceum | Product::Athenaeum => LYCEUM_WORDS,
    };
    let mut out: Vec<Group> = table
        .iter()
        .filter(|(_, stems)| {
            words
                .iter()
                .any(|w| stems.iter().any(|s| stem_matches(s, w)))
        })
        .map(|(g, _)| *g)
        .collect();
    out.sort();
    out
}

fn is_fix(subject: &str) -> bool {
    let words = words(subject);
    words.iter().any(|w| FIX_WORDS.contains(&w.as_str()))
        || words.windows(2).any(|p| p == ["no", "longer"])
}

/// The first words of a subject that restructures the code without changing what it does: a
/// shared copy, a moved or split file, a merged duplicate.
const RESTRUCTURE_LEADS: &[&str] = &[
    "Share",
    "Move",
    "Separate",
    "Split",
    "Extract",
    "Consolidate",
    "Integrate",
    "Organize",
    "Organise",
    "Group",
    "Reuse",
    "Unify",
    "Refactor",
    "Rename",
];

/// Words that mark a subject about the code itself (its dependencies, documentation, citations
/// or naming) rather than about what the product does.
const RESTRUCTURE_WORDS: &[&str] = &[
    "dependencies",
    "documentation",
    "citations",
    "consistent",
    "consistently",
];

/// Phrases that mark a subject about the code's own plumbing or its test harness.
const RESTRUCTURE_PHRASES: &[&str] = &[
    "dispatch",
    "adapter",
    "headless",
    " lints",
    "with each instance",
    "through shared",
    "shared display",
    "protocol features",
    "dead-code",
    " panic ",
    "formatting after",
    "upgrade declaration",
];

/// Whether `subject` describes a change to the code alone: restructuring, removing dead code,
/// naming or documentation. Such a commit changes nothing a player or an operator sees, so the
/// notes leave it out; a subject that says what the product now does is kept.
pub fn is_restructure(subject: &str) -> bool {
    let first = subject.split_whitespace().next().unwrap_or("");
    if RESTRUCTURE_LEADS.contains(&first) {
        return true;
    }
    let lower = subject.to_ascii_lowercase();
    if [
        "remove unused ",
        "remove the unused ",
        "remove inert ",
        "use owning ",
    ]
    .iter()
    .any(|lead| lower.starts_with(lead))
    {
        return true;
    }
    words(subject)
        .iter()
        .any(|w| RESTRUCTURE_WORDS.contains(&w.as_str()))
        || RESTRUCTURE_PHRASES.iter().any(|p| lower.contains(p))
}

/// A release's own version commit: `Dereth 0.2.0`, `Empyrean 0.1.1`, `Lyceum 0.1.0`, `Auberean
/// 0.1.0`, or any product's followed by `: ...`.
pub fn is_release_commit(subject: &str) -> bool {
    let head = subject.split(':').next().unwrap_or(subject);
    let mut parts = head.split_whitespace();
    match (parts.next(), parts.next(), parts.next()) {
        (Some(name), Some(v), None) => {
            Product::ALL.iter().any(|p| p.display_name() == name)
                && version::parse_release_version(v).is_ok()
        }
        _ => false,
    }
}

/// The heading `commit` goes under in `product`'s notes, or `None` when it is left out of them.
///
/// A commit that changes only the launcher is the launcher's. Otherwise a subject that says it
/// fixes something is a fix; then the one heading the subject's words name; then, when the words
/// name none or several, the one heading the commit's folders imply (among the words' headings,
/// when there are any); and "Other changes" when there is still no single answer.
pub fn group(product: Product, commit: &Commit) -> Option<Group> {
    if is_release_commit(&commit.subject) || is_restructure(&commit.subject) {
        return None;
    }
    let shipped = shipped_paths(product, commit);
    if shipped.is_empty() || commit.comment_only {
        return None;
    }
    if shipped
        .iter()
        .all(|p| path_group(product, p) == Some(Group::Launcher))
    {
        return Some(Group::Launcher);
    }
    if is_fix(&commit.subject) {
        return Some(Group::Fixes);
    }
    let by_words = word_groups(product, &commit.subject);
    if let [only] = by_words.as_slice() {
        return Some(*only);
    }
    let mut by_paths: Vec<Group> = shipped
        .iter()
        .filter_map(|p| path_group(product, p))
        .filter(|g| by_words.is_empty() || by_words.contains(g))
        .collect();
    by_paths.sort();
    by_paths.dedup();
    Some(match by_paths.as_slice() {
        [only] => *only,
        _ => Group::Other,
    })
}

/// A subject as a line of the notes: a leading lower-case area label (`client: `, `render: `) is
/// dropped and the first letter capitalised.
pub fn display_subject(subject: &str) -> String {
    let s = subject.trim();
    let s = match s.split_once(": ") {
        Some((label, rest))
            if !rest.is_empty()
                && label.len() <= 30
                && label.starts_with(|c: char| c.is_ascii_lowercase())
                && label
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || " -_".contains(c)) =>
        {
            rest
        }
        _ => s,
    };
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The kept commits' lines under each heading that has any, headings in order and lines in the
/// order given (oldest first).
pub fn grouped(product: Product, commits: &[Commit]) -> Vec<(Group, Vec<String>)> {
    Group::ALL
        .iter()
        .filter_map(|&g| {
            let lines: Vec<String> = commits
                .iter()
                .filter(|c| group(product, c) == Some(g))
                .map(|c| display_subject(&c.subject))
                .collect();
            (!lines.is_empty()).then_some((g, lines))
        })
        .collect()
}

/// The text of a `## ` heading, when `line` is one.
fn heading(line: &str) -> Option<&str> {
    line.strip_prefix("## ").map(str::trim)
}

/// Whether a section heading names `name`: `Unreleased`, or a version followed by its date.
fn names(heading: &str, name: &str) -> bool {
    heading.split_whitespace().next() == Some(name)
}

/// The body of `CHANGES.md`'s section named `name` (trimmed), or `None` when it has none.
pub fn section(changes: &str, name: &str) -> Option<String> {
    let mut lines = changes.lines();
    lines.find(|l| heading(l).is_some_and(|h| names(h, name)))?;
    let body: Vec<&str> = lines.take_while(|l| heading(l).is_none()).collect();
    Some(body.join("\n").trim().to_owned())
}

/// `CHANGES.md` with `line` written as the only line of its Unreleased section, when that section
/// is there and empty; `None` otherwise.
#[must_use]
pub fn fill_unreleased(changes: &str, line: &str) -> Option<String> {
    if !section(changes, UNRELEASED)?.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(changes.len() + line.len() + 4);
    let mut filled = false;
    for l in changes.split_inclusive('\n') {
        out.push_str(l);
        if !filled && heading(l).is_some_and(|h| h == UNRELEASED) {
            if !l.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&format!("- {line}\n"));
            filled = true;
        }
    }
    Some(out)
}

/// One `## ` section of `CHANGES.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Section<'a> {
    /// The heading's first word: `Unreleased`, or a version.
    name: &'a str,
    /// The heading line and every line up to the next heading, as the file has them.
    text: String,
    /// The lines under the heading, trimmed.
    body: String,
}

/// `changes` as the text before its first section, and its sections in order.
fn sections(changes: &str) -> (String, Vec<Section<'_>>) {
    let mut before = String::new();
    let mut out: Vec<Section<'_>> = Vec::new();
    let mut bodies: Vec<String> = Vec::new();
    for line in changes.split_inclusive('\n') {
        if let Some(h) = heading(line.trim_end_matches(['\r', '\n'])) {
            out.push(Section {
                name: h.split_whitespace().next().unwrap_or_default(),
                text: line.to_owned(),
                body: String::new(),
            });
            bodies.push(String::new());
            continue;
        }
        match (out.last_mut(), bodies.last_mut()) {
            (Some(s), Some(b)) => {
                s.text.push_str(line);
                b.push_str(line);
            }
            _ => before.push_str(line),
        }
    }
    for (s, b) in out.iter_mut().zip(bodies) {
        s.body = b.trim().to_owned();
    }
    (before, out)
}

/// The sections of versions after `after` (every version when `None`: no release was published)
/// and not after `upto` (when given), oldest first.
fn sections_between<'s, 'a>(
    all: &'s [Section<'a>],
    after: Option<&str>,
    upto: Option<&str>,
) -> Vec<&'s Section<'a>> {
    use super::published::{compare, older};
    let mut out: Vec<&Section<'a>> = all
        .iter()
        .filter(|s| s.name != UNRELEASED && compare(s.name, s.name).is_some())
        .filter(|s| after.is_none_or(|a| older(a, s.name)))
        .filter(|s| upto.is_none_or(|u| !older(u, s.name)))
        .collect();
    out.sort_by(|a, b| compare(a.name, b.name).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Whether `line` starts a list item.
fn starts_item(line: &str) -> bool {
    line.starts_with("- ") || line.starts_with("* ")
}

/// Several sections' lines as one section's, in order: a list item (with the lines it wraps onto)
/// written again word for word is dropped, and so is the line a release with no changes of its own
/// gets ([`super::DEPENDENCY_ONLY`]) when other lines say what changed. Nothing else is changed. One
/// section's lines are its own, as they are.
fn merge(bodies: &[&str]) -> String {
    if let [one] = bodies {
        return one.trim().to_owned();
    }
    let mut entries: Vec<String> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for body in bodies {
        let lines: Vec<&str> = body.trim().lines().collect();
        let mut i = 0;
        while i < lines.len() {
            let start = i;
            i += 1;
            if starts_item(lines[start]) {
                while i < lines.len()
                    && !lines[i].trim().is_empty()
                    && !starts_item(lines[i])
                    && !lines[i].starts_with('#')
                {
                    i += 1;
                }
            }
            let entry = lines[start..i].join("\n");
            if entry.trim().is_empty() {
                entries.push(String::new());
            } else if !starts_item(lines[start]) || seen.insert(entry.clone()) {
                entries.push(entry);
            }
        }
    }
    let dependency_only = format!("- {}", super::DEPENDENCY_ONLY);
    if entries
        .iter()
        .any(|e| !e.is_empty() && *e != dependency_only)
    {
        entries.retain(|e| *e != dependency_only);
    }
    // No blank line at either end, nor two together.
    let mut out: Vec<String> = Vec::new();
    for e in entries {
        if e.is_empty() && out.last().is_none_or(String::is_empty) {
            continue;
        }
        out.push(e);
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out.join("\n")
}

/// The highlights of release `version` (the next release when `None`), counted from the release
/// players got last, `after` (`None` when none was ever published): every section between them,
/// oldest first, ending with `version`'s own when the file has one and with the Unreleased section
/// when it has not. `None` when none of those sections is there.
pub fn highlights(changes: &str, after: Option<&str>, version: Option<&str>) -> Option<String> {
    let (_, all) = sections(changes);
    let own = version.and_then(|v| all.iter().find(|s| s.name == v));
    let mut bodies: Vec<&str> = sections_between(&all, after, version)
        .into_iter()
        .map(|s| s.body.as_str())
        .collect();
    if own.is_none() {
        if let Some(u) = all.iter().find(|s| s.name == UNRELEASED) {
            bodies.push(&u.body);
        }
    }
    (!bodies.is_empty()).then(|| merge(&bodies))
}

/// `CHANGES.md` made ready for final release `version`, dated `date`, when the release players got
/// last is `after` (`None` when none was ever published): the section of every version after it,
/// none of which was published, oldest first, then the Unreleased section, become `version`'s, under
/// a new empty Unreleased section, and their headings go. With none to fold in, the Unreleased
/// section alone becomes `version`'s ([`stamp`]). Also answers the versions folded in, oldest first.
///
/// # Errors
/// When the file has a section for `version` already, or no Unreleased section.
pub fn fold(
    changes: &str,
    after: Option<&str>,
    version: &str,
    date: &str,
) -> Result<(String, Vec<String>), String> {
    let (before, all) = sections(changes);
    let dead: Vec<&Section<'_>> = sections_between(&all, after, Some(version))
        .into_iter()
        .filter(|s| s.name != version)
        .collect();
    if dead.is_empty() {
        return stamp(changes, version, date).map(|text| (text, Vec::new()));
    }
    if section(changes, version).is_some() {
        return Err(format!("CHANGES.md already has a section for {version}"));
    }
    let Some(unreleased) = all.iter().find(|s| s.name == UNRELEASED) else {
        return Err(format!("CHANGES.md has no `## {UNRELEASED}` section"));
    };
    let mut bodies: Vec<&str> = dead.iter().map(|s| s.body.as_str()).collect();
    bodies.push(&unreleased.body);
    let merged = merge(&bodies);
    let mut out = before;
    let mut stamped = false;
    for s in &all {
        if dead.iter().any(|d| std::ptr::eq(*d, s)) {
            continue;
        }
        if !stamped && s.name == UNRELEASED {
            out.push_str(&format!("## {UNRELEASED}\n\n## {version} ({date})\n"));
            if !merged.is_empty() {
                out.push_str(&merged);
                out.push('\n');
            }
            out.push('\n');
            stamped = true;
        } else {
            out.push_str(&s.text);
        }
    }
    let mut out = out.trim_end().to_owned();
    out.push('\n');
    Ok((out, dead.iter().map(|s| s.name.to_owned()).collect()))
}

/// What a release says of the versions `folded` into `version` ([`fold`]): `0.4.25, 0.5.0 and
/// 0.5.1 were never published; their notes go into 0.5.2.` `None` when there were none.
pub fn folded_said(folded: &[String], version: &str) -> Option<String> {
    match folded {
        [] => None,
        [one] => Some(format!(
            "{one} was never published; its notes go into {version}."
        )),
        [rest @ .., last] => Some(format!(
            "{} and {last} were never published; their notes go into {version}.",
            rest.join(", ")
        )),
    }
}

/// `CHANGES.md` with its Unreleased section turned into release `version`'s, dated `date`, and a
/// new empty Unreleased section above it.
pub fn stamp(changes: &str, version: &str, date: &str) -> Result<String, String> {
    if section(changes, version).is_some() {
        return Err(format!("CHANGES.md already has a section for {version}"));
    }
    let mut out = String::with_capacity(changes.len() + 32);
    let mut stamped = false;
    for line in changes.split_inclusive('\n') {
        if !stamped && heading(line).is_some_and(|h| h == UNRELEASED) {
            out.push_str(&format!("## {UNRELEASED}\n\n## {version} ({date})\n"));
            stamped = true;
        } else {
            out.push_str(line);
        }
    }
    if stamped {
        Ok(out)
    } else {
        Err(format!("CHANGES.md has no `## {UNRELEASED}` section"))
    }
}

/// Today's date (UTC) as `YYYY-MM-DD`.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    date_of_day(i64::try_from(secs / 86_400).unwrap_or(0))
}

/// The civil date `days` days after 1970-01-01, as `YYYY-MM-DD`.
pub fn date_of_day(days: i64) -> String {
    // Days since 0000-03-01, counted in 400-year eras of 146097 days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `text` with each wrapped paragraph or list item on one line: GitHub shows every line break of a
/// release's description, so a line wrapped in `CHANGES.md` would break mid-sentence there. A line
/// joins the one before it unless either is blank or it starts a list item or a heading.
pub fn unwrap_lines(text: &str) -> String {
    let starts_block = |l: &str| {
        let l = l.trim_start();
        l.starts_with("- ")
            || l.starts_with("* ")
            || l.starts_with('#')
            || l.split_once(". ")
                .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    };
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let joins = !line.trim().is_empty()
            && !starts_block(line)
            && out.last().is_some_and(|prev| !prev.trim().is_empty());
        match out.last_mut() {
            Some(prev) if joins => {
                prev.push(' ');
                prev.push_str(line.trim());
            }
            _ => out.push(line.trim_end().to_owned()),
        }
    }
    out.join("\n")
}

/// `product`'s notes: the highlights (when there are any), then all changes, then the compare
/// link.
pub fn render(
    product: Product,
    highlights: Option<&str>,
    groups: &[(Group, Vec<String>)],
    since: &str,
    compare: Option<&str>,
) -> String {
    let mut out = String::new();
    if let Some(h) = highlights.map(str::trim).filter(|h| !h.is_empty()) {
        out.push_str("## Highlights\n\n");
        out.push_str(&unwrap_lines(h));
        out.push_str("\n\n");
    }
    out.push_str("## All changes\n\n");
    if groups.is_empty() {
        let what = match product {
            Product::Dereth => "the client",
            Product::Empyrean | Product::Yalain => "the server",
            Product::Lyceum => "the editor or the lyceum command",
            Product::Auberean => "the client",
            Product::Athenaeum => "the editor or the athenaeum command",
            Product::Launcher => "the launcher",
        };
        out.push_str(&format!("No change to {what} since {since}.\n\n"));
    }
    for (g, lines) in groups {
        out.push_str(&format!("### {}\n\n", g.heading_for(product)));
        for l in lines {
            out.push_str(&format!("- {l}\n"));
        }
        out.push('\n');
    }
    if let Some(url) = compare {
        out.push_str(&format!("**Full changes:** {url}\n"));
    }
    out
}

/// The notes of `product`'s first release: its highlights, and no earlier release to list the
/// changes since.
pub fn render_first(product: Product, highlights: Option<&str>) -> String {
    let mut out = String::new();
    if let Some(h) = highlights.map(str::trim).filter(|h| !h.is_empty()) {
        out.push_str("## Highlights\n\n");
        out.push_str(&unwrap_lines(h));
        out.push_str("\n\n");
    }
    out.push_str(&format!(
        "## All changes\n\nThe first {} release.\n",
        product.display_name()
    ));
    out
}

/// `product`'s release tags here.
pub fn local_tags(ws: &Path, product: Product) -> Result<Vec<String>, String> {
    Ok(git(
        ws,
        &["tag", "--list", &format!("{}*", product.tag_prefix())],
    )?
    .lines()
    .map(str::trim)
    .filter(|t| !t.is_empty())
    .map(str::to_owned)
    .collect())
}

/// Whether a unified diff (`git show -U0`) changes nothing but comments: every added or removed
/// line of a Rust file is blank or a `//` comment (`//`, `///`, `//!`), and no other file
/// changes. A diff that changes no line at all (a rename, a binary file) is not comment-only.
pub fn comment_only(diff: &str) -> bool {
    let mut rust = false;
    let mut changed = false;
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("diff --git ") {
            rust = header.ends_with(".rs");
            continue;
        }
        if line.starts_with("Binary files ") {
            return false;
        }
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        let Some(body) = line.strip_prefix('+').or_else(|| line.strip_prefix('-')) else {
            continue;
        };
        if !rust {
            return false;
        }
        let body = body.trim();
        if !(body.is_empty() || body.starts_with("//")) {
            return false;
        }
        changed = true;
    }
    changed
}

/// The commits in `range` (oldest first), merges left out; whether each is comment-only is read
/// over the files `product` ships.
fn commits(ws: &Path, product: Product, range: &str) -> Result<Vec<Commit>, String> {
    let log = git(
        ws,
        &[
            "-c",
            "core.quotePath=false",
            "log",
            "--no-merges",
            "--reverse",
            "--format=%x1e%H%x1f%s",
            "--name-only",
            range,
        ],
    )?;
    log.split('\u{1e}')
        .filter(|c| !c.trim().is_empty())
        .map(|c| {
            let mut lines = c.lines();
            let (hash, subject) = lines
                .next()
                .unwrap_or_default()
                .split_once('\u{1f}')
                .unwrap_or_default();
            let paths: Vec<String> = lines
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect();
            let shipped: Vec<&str> = paths
                .iter()
                .map(String::as_str)
                .filter(|p| product_ships(product, p))
                .collect();
            let comment_only = if shipped.is_empty() {
                false
            } else {
                let mut args = vec![
                    "-c",
                    "core.quotePath=false",
                    "show",
                    "--format=",
                    "-U0",
                    hash,
                    "--",
                ];
                args.extend(shipped);
                comment_only(&git(ws, &args)?)
            };
            Ok(Commit {
                subject: subject.trim().to_owned(),
                paths,
                comment_only,
            })
        })
        .collect()
}

/// What `release-notes` was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Request {
    /// The tag of the release the notes count from; by default the product's newest published
    /// final release older than `version`, as GitHub lists them ([`published::base`]).
    pub since: Option<String>,
    /// The release the notes are for: when its tag exists, the tag ends the range and
    /// `CHANGES.md` is read as the tag has it. The highlights are every section after the release
    /// they count from, up to this release's own, or up to the Unreleased section when it has
    /// none ([`highlights`]).
    pub version: Option<String>,
    /// Where to write the notes instead of printing them.
    pub out: Option<PathBuf>,
    /// The repository the compare link names; by default the one the build environment names
    /// (`DERETH_BUILD_SOURCE_URL`, `EMPYREAN_BUILD_SOURCE_URL`, `LYCEUM_BUILD_SOURCE_URL`, and the
    /// like for Asheron's Call 2's products), else the public repository.
    pub source_url: Option<String>,
}

/// The variable naming the repository `product`'s release files come from, as its builds read it.
pub fn source_env(product: Product) -> &'static str {
    match product {
        Product::Dereth | Product::Launcher => package::dereth::SOURCE_URL_ENV,
        Product::Empyrean => "EMPYREAN_BUILD_SOURCE_URL",
        Product::Lyceum => package::lyceum::SOURCE_URL_ENV,
        Product::Auberean => package::auberean::SOURCE_URL_ENV,
        Product::Yalain => package::yalain::SOURCE_URL_ENV,
        Product::Athenaeum => package::athenaeum::SPEC.source_url_env,
    }
}

/// The art tool's source, whose constants say the land format and revision its New Dereth
/// converter makes.
pub const CONVERTER_SOURCE: &str = "tools/art/src/ac2_world/mod.rs";

/// The line Dereth's notes end with: the New Dereth land the release's art tool makes, as the
/// tool's source `source` says (its `LAND_FORMAT` and `LAND_REVISION`). The launcher reads it back
/// by these words.
///
/// # Errors
/// The source does not say both.
pub fn land_line(source: &str) -> Result<String, String> {
    let constant = |name: &str| {
        source.lines().find_map(|l| {
            l.trim()
                .strip_prefix(&format!("pub const {name}: u32 = "))?
                .strip_suffix(';')?
                .trim()
                .parse::<u32>()
                .ok()
        })
    };
    match (constant("LAND_FORMAT"), constant("LAND_REVISION")) {
        // The land format is the land's own (a world's `[land] land_format`), not a world's
        // source format, which is another number: it is named in full, after the revision.
        (Some(format), Some(revision)) => Ok(format!(
            "New Dereth land revision {revision} (land format {format}).\n"
        )),
        _ => Err(format!(
            "{CONVERTER_SOURCE} says no LAND_FORMAT and LAND_REVISION for the notes' land line"
        )),
    }
}

/// `product`'s notes for `request`, read from the repository at `ws`; `releases` says which
/// releases were published, unless `request.since` names the one to count from.
pub fn notes(
    ws: &Path,
    product: Product,
    request: &Request,
    releases: &mut dyn Releases,
) -> Result<String, String> {
    let changes_file = changes_file(product);
    let tag = request
        .version
        .as_deref()
        .map(|v| {
            version::parse_release_version(v)?;
            Ok::<_, String>(product.tag_for(v))
        })
        .transpose()?;
    let tagged = tag.as_deref().filter(|t| {
        git(
            ws,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/tags/{t}"),
            ],
        )
        .is_ok()
    });
    let end = tagged.unwrap_or("HEAD");
    let base = published::base(
        product.tag_prefix(),
        request.since.as_deref(),
        request.version.as_deref(),
        &local_tags(ws, product)?,
        releases,
    )?;
    // The release counted from is one the notes' end comes after: anything else (a tag on another
    // branch, or not here at all) would list the wrong commits.
    if let Some(since) = &base.tag {
        let reached = git(ws, &["merge-base", "--is-ancestor", since, end]).is_ok();
        if !reached {
            return Err(format!(
                "{since}, the release the notes count from, is not here or not before {end}: \
                 fetch the tags (`git fetch --tags`), or name another with --since"
            ));
        }
    }
    // A tagged release's highlights are the file as the tag has it (empty when it has none);
    // otherwise the working tree's.
    let changes = match tagged {
        Some(t) => git(ws, &["show", &format!("{t}:{changes_file}")]).unwrap_or_default(),
        None => std::fs::read_to_string(ws.join(changes_file))
            .map_err(|e| format!("reading {changes_file}: {e}"))?,
    };
    let highlights = highlights(
        &changes,
        base.version.as_deref(),
        request.version.as_deref(),
    );
    // Dereth's ends with the land its art tool makes, from the same tree as its highlights; a
    // tree without the converter makes none, and says none.
    let land = match product {
        Product::Dereth => {
            let source = match tagged {
                Some(t) => {
                    let at = format!("{t}:{CONVERTER_SOURCE}");
                    git(ws, &["cat-file", "-e", &at])
                        .is_ok()
                        .then(|| git(ws, &["show", &at]))
                        .transpose()?
                }
                None => {
                    let path = ws.join(CONVERTER_SOURCE);
                    path.is_file()
                        .then(|| std::fs::read_to_string(&path))
                        .transpose()
                        .map_err(|e| format!("reading {CONVERTER_SOURCE}: {e}"))?
                }
            };
            match source {
                Some(s) => format!("\n{}", land_line(&s)?),
                None => String::new(),
            }
        }
        _ => String::new(),
    };
    let Some(since) = base.tag else {
        return Ok(render_first(product, highlights.as_deref()) + &land);
    };
    let commits = commits(ws, product, &format!("{since}..{end}"))?;
    let source = request
        .source_url
        .clone()
        .or_else(|| std::env::var(source_env(product)).ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| package::DEFAULT_SOURCE_URL.to_owned());
    let compare = format!(
        "{}/compare/{since}...{}",
        source.trim_end_matches('/'),
        tag.as_deref().unwrap_or("main")
    );
    Ok(render(
        product,
        highlights.as_deref(),
        &grouped(product, &commits),
        &since,
        Some(&compare),
    ) + &land)
}

const USAGE: &str = "usage: cargo xtask release-notes \
                     dereth|empyrean|lyceum|auberean|yalain|athenaeum [--since <tag>] \
                     [--version <version>] [--out <file>]";

fn parse(args: &[String]) -> Result<(Product, Request), String> {
    let mut it = args.iter();
    let product = it
        .next()
        .and_then(|a| Product::from_command_name(a))
        .ok_or_else(|| USAGE.to_owned())?;
    let mut request = Request::default();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| USAGE.to_owned());
        match a.as_str() {
            "--since" => request.since = Some(value()?),
            "--version" => request.version = Some(value()?),
            "--out" => request.out = Some(PathBuf::from(value()?)),
            other => return Err(format!("unexpected argument `{other}`\n{USAGE}")),
        }
    }
    Ok((product, request))
}

/// `cargo xtask release-notes ...`.
pub fn release_notes(args: &[String]) -> i32 {
    let (product, request) = match parse(args) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let ws = crate::util::workspace_root();
    let text = match published::GitHubReleases::from_source_env(source_env(product))
        .and_then(|mut releases| notes(&ws, product, &request, &mut releases))
    {
        Ok(t) => t,
        Err(e) => {
            eprintln!("release-notes: {e}");
            return 1;
        }
    };
    match &request.out {
        Some(out) => {
            if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
                if let Err(e) = std::fs::create_dir_all(dir) {
                    eprintln!("release-notes: creating {}: {e}", dir.display());
                    return 1;
                }
            }
            if let Err(e) = std::fs::write(out, &text) {
                eprintln!("release-notes: writing {}: {e}", out.display());
                return 1;
            }
            println!("wrote {}", out.display());
        }
        None => print!("{text}"),
    }
    0
}

#[cfg(test)]
mod tests;
