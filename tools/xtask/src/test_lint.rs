//! `cargo xtask test-lint`: tests are named for what they prove and say which claim they prove.
//!
//! It reads sources only (no build) and applies four groups of rules:
//!
//! * **names**: test modules, functions and helpers are named for their purpose, and a tier
//!   binary with more than twelve modules keeps them in area directories;
//! * **anchors**: every `/// Behaviour: <id>` names a row of the behaviour registry, every registry
//!   row's `station` names a live test or scenario (a row marked `private_oracle` names one the
//!   workspace does not carry; see [`check_stations`]), a client crate's integration test module
//!   anchors at least one of its tests to a behaviour (or says `//! Behaviour: none` when it
//!   makes no behaviour claim), a server test module carries an `ACE:`, `Vectors:` or
//!   `Divergence:` anchor (one that names divergences by id names each well: `V` and a number,
//!   or `V-` and a lowercase name, [`divergence_ids_are_well_formed`]), and every test of a network crate names the page of the network's
//!   specification it proves (`/// Spec: <page>: <claim>`, [`NETWORK_SPEC_PAGES`]);
//! * **comments**: the rules of `comment-lint`, applied to test code (the part that lint leaves
//!   out), plus one for `cargo test --test <name>` commands whose target no longer exists;
//! * **ignores**: an `#[ignore]` says why;
//! * **Asheron's Call 2** ([`ac2_findings`]): its tests (the `auberean-*`, `yalain` and
//!   `athenaeum-*` packages) name rows of their own registry ([`AC2_REGISTRY_DIR`]); every one of
//!   them carries a `/// Behaviour:` line or sits in a file that says `//! Behaviour: none (why)`;
//!   each of that registry's rows is a test that carries the row's id; and its test code neither
//!   sleeps nor reads the wall clock ([`AC2_TIMING`]) nor names a planning step ([`AC2_PLANNING`]).
//!
//! ## Every finding fails
//!
//! There is no allowlist: the one it was seeded with at the start of the test reorganisation
//! (every finding the tree had then) was emptied by the batches and deleted at their close-out.
//! A finding is fixed by renaming the test, rewriting the comment or adding the anchor.
//!
//! `--list [path-prefix]` prints every finding; `--strict` is accepted and changes nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use regex::Regex;

use crate::comment_lint::{self, Scope};
use crate::testsrc::{self, behaviour_id, close_of, Ignore, Inventory, TokKind};
use crate::util::{print_table, workspace_root, Outcome, Report};

/// A test module file named after a piece of work (the test standard's rule 1).
const MODULE_NAME: &str =
    r"^([a-z]{1,2}\d+[a-z]?(_\d+[a-z]?)*|astra|fable|integration_[a-z]\d+|[a-z]\d+_sweep)(_|$)";

/// A `#[test]` fn named after a piece of work, or carrying a `gap_`/`test_` prefix (rule 2).
const FN_NAME: &str = r"^([a-z]{1,2}\d+[a-z]?(_\d+[a-z]?)*|astra|fable|rule3|gap|test)_";

/// Work labels on helpers and constants; ordinary `test_` helpers remain valid.
const ITEM_NAME: &str = r"(?i)^(?:[ophr]\d+[a-z]?(?:_\d+[a-z]?)*_|(?:astra|fable|rule3)(?:_|$))";

/// Where the behaviour registry's rows are, relative to the workspace root.
const REGISTRY_DIR: &str = "dereth/testkit/src/behaviours";

/// Where Asheron's Call 2's behaviour registry is: its tests' claims, apart from the first game's.
pub const AC2_REGISTRY_DIR: &str = "auberean/testkit/src/behaviours";

/// The test binaries of servers on loopback (the `live` tier, a server; the `network` tier, the
/// Dereth Network's hub and worlds of both games; the `soak` tier, a server under load): they talk
/// to server processes over real sockets on the real clock, so the timing rule does not hold for
/// them; their waits only guard against a hang, or pace players and samples.
pub const AC2_LOOPBACK_TARGETS: &[&str] = &["live", "network", "soak"];

/// What Asheron's Call 2's test code must not call: its tests never depend on timing.
pub const AC2_TIMING: &[&str] = &[
    "thread::sleep",
    "Instant::now",
    "SystemTime::now",
    "std::time::SystemTime",
];

/// Planning words Asheron's Call 2's test files must not hold.
pub const AC2_PLANNING: &[&str] = &[
    "phase 0",
    "phase 1",
    "phase 2",
    "phase 3",
    "phase 4",
    "owner reports",
    "the brief",
];

/// Whether a package is one of Asheron's Call 2's: its client's and core's (`auberean-*`), its
/// server's (`yalain`, `yalain-*`) or its world builder's (`athenaeum-*`).
#[must_use]
pub fn is_ac2_package(name: &str) -> bool {
    name.starts_with("auberean-")
        || name == "yalain"
        || name.starts_with("yalain-")
        || name.starts_with("athenaeum-")
}

/// Whether a file's text says `//! Behaviour: none (<why>)`: `Some(true)` with a reason,
/// `Some(false)` without one, `None` when it does not say it.
fn marked_none(text: &str) -> Option<bool> {
    text.lines().map(str::trim).find_map(|t| {
        t.strip_prefix("//! Behaviour: none").map(|rest| {
            let rest = rest.trim();
            rest.starts_with('(') && rest.ends_with(')') && rest.len() > 2
        })
    })
}

/// The code of a file (comments blanked) that is test code: all of an integration test's, and
/// from the first `#[cfg(test)]` on in any other.
fn test_code(text: &str, integration: bool) -> String {
    let code: String = text
        .lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    if integration {
        code
    } else {
        code.find("#[cfg(test)]")
            .map_or(String::new(), |i| code[i..].to_owned())
    }
}

/// The Asheron's Call 2 rules over the inventory: anchors, live and carrying their rows, timing
/// and planning words.
fn ac2_findings(ws: &Path, inv: &Inventory, rows: &[Row]) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    let mut text_of = |file: &str| -> String {
        texts
            .entry(file.to_owned())
            .or_insert_with(|| std::fs::read_to_string(ws.join(file)).unwrap_or_default())
            .clone()
    };
    for t in inv.tests.iter().filter(|t| is_ac2_package(&t.package)) {
        let anchored = t.docs.iter().any(|d| behaviour_id(d).is_some());
        if !anchored {
            match marked_none(&text_of(&t.file)) {
                Some(true) => {}
                Some(false) => out.push(Finding {
                    path: t.file.clone(),
                    rule: "no behaviour anchor".into(),
                    line: 1,
                    what: "`Behaviour: none` without a reason in parentheses".into(),
                }),
                None => out.push(Finding {
                    path: t.file.clone(),
                    rule: "no behaviour anchor".into(),
                    line: t.line,
                    what: format!(
                        "{}: no Behaviour line, and its file is not marked none",
                        t.name
                    ),
                }),
            }
        }
    }
    let live: BTreeMap<String, &testsrc::TestFn> =
        inv.tests.iter().map(|t| (t.durable(), t)).collect();
    for r in rows {
        if let Some(t) = live.get(&r.station) {
            if !t
                .docs
                .iter()
                .any(|d| behaviour_id(d) == Some(r.id.as_str()))
            {
                out.push(Finding {
                    path: r.file.clone(),
                    rule: "station does not resolve".into(),
                    line: r.line,
                    what: format!("{}: {} does not carry this row's id", r.id, r.station),
                });
            }
        }
    }
    let mut seen = BTreeSet::new();
    for f in inv.files.iter().filter(|f| is_ac2_package(&f.package)) {
        if !seen.insert(f.file.as_str()) || f.file.starts_with("tools/xtask/") {
            continue;
        }
        let text = text_of(&f.file);
        let code = test_code(&text, is_integration(&f.target));
        let timing = if AC2_LOOPBACK_TARGETS.contains(&f.target.as_str()) {
            &[][..]
        } else {
            AC2_TIMING
        };
        for bad in timing {
            if code.contains(bad) {
                out.push(Finding {
                    path: f.file.clone(),
                    rule: "test depends on timing".into(),
                    line: 1,
                    what: (*bad).to_owned(),
                });
            }
        }
        if is_integration(&f.target) {
            let lower = text.to_lowercase();
            for w in AC2_PLANNING {
                if lower.contains(w) {
                    out.push(Finding {
                        path: f.file.clone(),
                        rule: "planning word".into(),
                        line: 1,
                        what: (*w).to_owned(),
                    });
                }
            }
        }
    }
    out
}

/// The crates whose integration tests prove client behaviour, so that each test module anchors
/// what it proves to a registry row.
const BEHAVIOUR_CRATES: &[&str] = &[
    "dereth-client",
    "dereth-client-model",
    "dereth-client-net",
    "dereth-client-runtime",
    "dereth-input",
    "dereth-ui",
    "dereth-ui-screens",
];

/// The words a network test's `/// Spec: <page>: <claim>` line may name, and the page of the
/// network's specification each stands for.
pub const NETWORK_SPEC_PAGES: &[(&str, &str)] = &[
    ("addresses", "docs/network/01-addresses-and-settings.md"),
    ("settings", "docs/network/01-addresses-and-settings.md"),
    ("stand-in ids", "docs/network/01-addresses-and-settings.md"),
    ("federation", "docs/network/01-addresses-and-settings.md"),
    ("link protocol", "docs/network/02-link-protocol.md"),
    ("link messages", "docs/network/02-link-protocol.md"),
    ("rate limits", "docs/network/02-link-protocol.md"),
    ("world behaviour", "docs/network/03-world-behaviour.md"),
    ("text rules", "docs/network/04-text-rules.md"),
    ("hub", "docs/network/05-hub.md"),
    ("registry", "docs/network/05-hub.md"),
    ("conformance", "docs/network/06-conformance.md"),
];

/// The prefix of the network's crates.
const NETWORK_PREFIX: &str = "dereth-network-";

/// Whether a network test's docs name a page of the network's specification that exists.
fn names_a_spec_page(ws: &Path, docs: &[String]) -> bool {
    docs.iter().any(|d| {
        d.trim()
            .strip_prefix("Spec:")
            .and_then(|rest| rest.trim().split_once(':'))
            .and_then(|(page, claim)| {
                (!claim.trim().is_empty())
                    .then(|| NETWORK_SPEC_PAGES.iter().find(|(w, _)| *w == page.trim()))
                    .flatten()
            })
            .is_some_and(|(_, file)| ws.join(file).is_file())
    })
}

/// The crate whose scenario files are named for the registry's subjects.
const SCENARIO_PACKAGE: &str = "dereth-testkit";

/// A tier binary with more than this many modules groups them in area directories (rule 6).
const AREA_THRESHOLD: usize = 12;

/// Module directories that hold fixtures or instruments rather than a feature's tests.
const NOT_AREAS: &[&str] = &["common", "instruments"];

/// The rules, in report order, with the group each belongs to.
pub const RULES: &[(&str, &str)] = &[
    ("work-unit module name", "names"),
    ("work-unit test name", "names"),
    ("work-unit declaration name", "names"),
    ("module outside an area", "names"),
    ("unknown behaviour id", "anchors"),
    ("station does not resolve", "anchors"),
    ("private-oracle station is in the workspace", "anchors"),
    ("no behaviour anchor", "anchors"),
    ("no ACE anchor", "anchors"),
    ("malformed divergence id", "anchors"),
    ("ignore without a reason", "ignores"),
    ("test depends on timing", "names"),
];

/// One finding.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub path: String,
    pub rule: String,
    pub line: usize,
    pub what: String,
}

fn declaration_findings(inv: &Inventory) -> Vec<Finding> {
    let item_re = Regex::new(ITEM_NAME).expect("item name rule");
    let module_re = Regex::new(MODULE_NAME).expect("module name rule");
    inv.declarations
        .iter()
        .filter_map(|d| {
            let matches = if d.module {
                module_re.is_match(d.name.trim_start_matches("r#"))
            } else {
                item_re.is_match(d.name.trim_start_matches("r#"))
            };
            if !matches {
                return None;
            }
            let is_test = inv
                .tests
                .iter()
                .any(|t| t.file == d.file && t.name == d.name && t.line == d.line);
            (!is_test).then(|| Finding {
                path: d.file.clone(),
                rule: if d.module {
                    "work-unit module name"
                } else {
                    "work-unit declaration name"
                }
                .into(),
                line: d.line,
                what: d.name.clone(),
            })
        })
        .collect()
}

/// A registry row, as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub station: String,
    /// The row says `private_oracle: true`: its station is a test the workspace does not carry.
    pub private_oracle: bool,
    pub file: String,
    pub line: usize,
}

/// Every row of the registry under `dir` (relative paths are reported from `ws`).
pub fn registry(ws: &Path, dir: &Path) -> Vec<Row> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "rs"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        let rel = rel(ws, &f);
        out.extend(registry_rows(&text, &rel));
    }
    out
}

/// The registry's subjects: the stems of the files under `dir`, `mod.rs` aside.
pub fn registry_subjects(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let p = e.path();
                    let stem = p.file_stem()?.to_str()?.to_owned();
                    (p.extension().is_some_and(|x| x == "rs") && stem != "mod").then_some(stem)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The `behaviour! { id: .., station: .., }` rows in one file.
pub fn registry_rows(text: &str, file: &str) -> Vec<Row> {
    let toks = testsrc::lex(text);
    let mut out = Vec::new();
    let mut k = 0;
    while k + 2 < toks.len() {
        if toks[k].kind == TokKind::Ident
            && toks[k].text == "behaviour"
            && toks[k + 1].text == "!"
            && toks[k + 2].text == "{"
        {
            let close = close_of(&toks, k + 2);
            let field = |name: &str| {
                toks[k + 2..close]
                    .windows(3)
                    .find(|w| {
                        w[0].kind == TokKind::Ident
                            && w[0].text == name
                            && w[1].text == ":"
                            && w[2].kind == TokKind::Str
                    })
                    .map(|w| unquote(&w[2].text))
            };
            let private_oracle = toks[k + 2..close].windows(3).any(|w| {
                w[0].kind == TokKind::Ident
                    && w[0].text == "private_oracle"
                    && w[1].text == ":"
                    && w[2].text == "true"
            });
            if let (Some(id), Some(station)) = (field("id"), field("station")) {
                out.push(Row {
                    id,
                    station,
                    private_oracle,
                    file: file.to_owned(),
                    line: toks[k].line,
                });
            }
            k = close;
        }
        k += 1;
    }
    out
}

fn unquote(s: &str) -> String {
    s.strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .unwrap_or(s)
        .to_owned()
}

fn rel(ws: &Path, p: &Path) -> String {
    p.strip_prefix(ws)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// The scenario names each scenario module declares in its `ALL` table, as durable paths
/// `<package>::<target>::<module>::<name>`, each with the file that declares it.
fn scenarios(inv: &Inventory) -> BTreeMap<String, String> {
    inv.scenarios.iter().cloned().collect()
}

/// The stem a module file is named by: its file stem, or its directory's name for a `mod.rs`.
fn module_stem(file: &str) -> &str {
    let mut parts = file.rsplit('/');
    let last = parts.next().unwrap_or(file);
    let stem = last.strip_suffix(".rs").unwrap_or(last);
    if stem == "mod" {
        parts.next().unwrap_or(stem)
    } else {
        stem
    }
}

/// Whether a `Divergence:` anchor's text (after the colon) names its divergences well. An anchor
/// that starts with an id (`V` then a digit or a hyphen) lists ids, joined by `, `: each is `V`
/// and a number, or `V-` and lowercase words of letters and digits joined by single hyphens,
/// beginning with a letter, and what follows the list is a space, a period, a parenthesis or
/// nothing. An anchor that starts with words names its divergence in words, and passes.
fn divergence_ids_are_well_formed(text: &str) -> bool {
    let mut rest = text.trim_start();
    let starts_id = |s: &str| {
        let mut c = s.chars();
        c.next() == Some('V') && c.next().is_some_and(|n| n.is_ascii_digit() || n == '-')
    };
    if !starts_id(rest) {
        return true;
    }
    loop {
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(rest.len());
        let (id, after) = rest.split_at(end);
        if !(is_numbered_divergence(id) || is_named_divergence(id)) {
            return false;
        }
        match after.strip_prefix(", ") {
            Some(next) if starts_id(next) => rest = next,
            _ => return after.is_empty() || after.starts_with([' ', '.', '(', ',', ';']),
        }
    }
}

/// `V` and a number.
fn is_numbered_divergence(id: &str) -> bool {
    id.strip_prefix('V')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// `V-` and lowercase words of letters and digits joined by single hyphens, beginning with a
/// letter.
fn is_named_divergence(id: &str) -> bool {
    id.strip_prefix("V-").is_some_and(|name| {
        name.starts_with(|c: char| c.is_ascii_lowercase())
            && name.split('-').all(|word| {
                !word.is_empty()
                    && word
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            })
    })
}

fn is_integration(target: &str) -> bool {
    target != "lib" && !target.starts_with("bin.")
}

/// Whether a module file sits in a fixture or instrument directory of its tier.
fn in_fixture_dir(file: &str) -> bool {
    file.split('/').any(|d| NOT_AREAS.contains(&d))
}

/// Check each registry row's station against the live tests (durable path -> file), and its
/// `private_oracle` mark against the workspace.
///
/// An unmarked station is a live test. A marked one is absent: its test compares against a
/// recording the workspace does not carry, so it lives outside it, and a marked row whose test is
/// in the workspace is a mark nobody took off.
pub fn check_stations(rows: &[Row], live: &BTreeMap<String, String>) -> Vec<Finding> {
    let mut out = Vec::new();
    for r in rows {
        match live.get(&r.station) {
            None if r.private_oracle => {}
            None => out.push(Finding {
                path: r.file.clone(),
                rule: "station does not resolve".into(),
                line: r.line,
                what: format!("{} -> {}", r.id, r.station),
            }),
            Some(file) if r.private_oracle => out.push(Finding {
                path: r.file.clone(),
                rule: PRIVATE_STATION.into(),
                line: r.line,
                what: format!(
                    "{}: the row is marked private_oracle, and {file} is in the workspace",
                    r.id
                ),
            }),
            Some(_) => {}
        }
    }
    out
}

/// The rule a marked station that is in the workspace breaks.
const PRIVATE_STATION: &str = "private-oracle station is in the workspace";

/// Every finding in the workspace at `ws`.
#[allow(clippy::too_many_lines)]
pub fn scan(ws: &Path) -> Result<Vec<Finding>, String> {
    let targets = testsrc::targets(ws)?;
    let inv = testsrc::read(ws, &targets);
    let mut out: BTreeSet<Finding> = BTreeSet::new();
    let module_re = Regex::new(MODULE_NAME).map_err(|e| e.to_string())?;
    let fn_re = Regex::new(FN_NAME).map_err(|e| e.to_string())?;
    out.extend(declaration_findings(&inv));
    out.extend(
        inv.scenario_errors
            .iter()
            .map(|(file, line, error)| Finding {
                path: file.clone(),
                line: *line,
                rule: "invalid scenario declaration".into(),
                what: error.clone(),
            }),
    );

    // Names: module files of integration tests.
    for f in &inv.files {
        if f.root || !is_integration(&f.target) || !comment_lint::is_test_path(&f.file) {
            continue;
        }
        let stem = module_stem(&f.file);
        if module_re.is_match(stem) {
            out.insert(Finding {
                path: f.file.clone(),
                rule: "work-unit module name".into(),
                line: 1,
                what: stem.to_owned(),
            });
        }
    }
    // Names: every test fn.
    for t in &inv.tests {
        if fn_re.is_match(t.name.trim_start_matches("r#")) {
            out.insert(Finding {
                path: t.file.clone(),
                rule: "work-unit test name".into(),
                line: t.line,
                what: t.name.clone(),
            });
        }
    }
    // Areas: a tier root with more than the threshold of modules keeps them in directories. The
    // scenario crate's modules named for a registry subject are that subject's area already.
    let subjects = registry_subjects(&ws.join(REGISTRY_DIR));
    let is_subject_module =
        |package: &str, name: &str| package == SCENARIO_PACKAGE && subjects.contains(name);
    let mut modules_per_target: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let with_tests: BTreeSet<&str> = inv.tests.iter().map(|t| t.file.as_str()).collect();
    for f in &inv.files {
        if !f.root
            && is_integration(&f.target)
            && !in_fixture_dir(&f.file)
            && with_tests.contains(f.file.as_str())
            && !f
                .module
                .first()
                .is_some_and(|name| is_subject_module(&f.package, name))
        {
            *modules_per_target
                .entry((&f.package, &f.target))
                .or_default() += 1;
        }
    }
    for f in inv
        .files
        .iter()
        .filter(|f| f.root && is_integration(&f.target))
    {
        let n = modules_per_target
            .get(&(f.package.as_str(), f.target.as_str()))
            .copied()
            .unwrap_or(0);
        if n <= AREA_THRESHOLD {
            continue;
        }
        for (name, line, file) in &f.decls {
            let is_dir = file.as_deref().is_some_and(|p| p.ends_with("/mod.rs"));
            if !is_dir
                && !NOT_AREAS.contains(&name.as_str())
                && !is_subject_module(&f.package, name)
            {
                out.insert(Finding {
                    path: f.file.clone(),
                    rule: "module outside an area".into(),
                    line: *line,
                    what: name.clone(),
                });
            }
        }
    }

    // Anchors: behaviour ids and registry stations. An Asheron's Call 2 test names a row of its
    // own registry, any other test one of the first game's.
    let rows = registry(ws, &ws.join(REGISTRY_DIR));
    let ac2_rows = registry(ws, &ws.join(AC2_REGISTRY_DIR));
    let ids: BTreeSet<&str> = rows.iter().map(|r| r.id.as_str()).collect();
    let ac2_ids: BTreeSet<&str> = ac2_rows.iter().map(|r| r.id.as_str()).collect();
    for t in &inv.tests {
        let ids = if is_ac2_package(&t.package) {
            &ac2_ids
        } else {
            &ids
        };
        for d in &t.docs {
            if let Some(id) = behaviour_id(d) {
                if id != "none" && !ids.contains(id) {
                    out.insert(Finding {
                        path: t.file.clone(),
                        rule: "unknown behaviour id".into(),
                        line: t.line,
                        what: id.to_owned(),
                    });
                }
            }
        }
    }
    let live: BTreeMap<String, String> = inv
        .tests
        .iter()
        .map(|t| (t.durable(), t.file.clone()))
        .chain(scenarios(&inv))
        .collect();
    out.extend(check_stations(&rows, &live));
    out.extend(check_stations(&ac2_rows, &live));
    out.extend(ac2_findings(ws, &inv, &ac2_rows));
    // Anchors: every network test names the page of the specification it proves.
    for t in &inv.tests {
        if t.package.starts_with(NETWORK_PREFIX) && !names_a_spec_page(ws, &t.docs) {
            out.insert(Finding {
                path: t.file.clone(),
                rule: "no network spec anchor".into(),
                line: t.line,
                what: t.name.clone(),
            });
        }
    }
    // Anchors: per module file of an integration test.
    let mut by_file: BTreeMap<&str, Vec<&testsrc::TestFn>> = BTreeMap::new();
    for t in &inv.tests {
        by_file.entry(t.file.as_str()).or_default().push(t);
    }
    let mut seen_files = BTreeSet::new();
    for f in &inv.files {
        if !is_integration(&f.target)
            || in_fixture_dir(&f.file)
            || !seen_files.insert(f.file.as_str())
        {
            continue;
        }
        let Some(tests) = by_file.get(f.file.as_str()) else {
            continue;
        };
        let docs = || {
            f.inner_docs
                .iter()
                .chain(tests.iter().flat_map(|t| t.docs.iter()))
        };
        if BEHAVIOUR_CRATES.contains(&f.package.as_str())
            && !docs().any(|d| behaviour_id(d).is_some())
        {
            out.insert(Finding {
                path: f.file.clone(),
                rule: "no behaviour anchor".into(),
                line: 1,
                what: format!("{} test(s), none anchored", tests.len()),
            });
        }
        if f.package.starts_with("empyrean-")
            && !docs().any(|d| {
                let d = d.trim();
                d.starts_with("ACE:") || d.starts_with("Vectors:") || d.starts_with("Divergence:")
            })
        {
            out.insert(Finding {
                path: f.file.clone(),
                rule: "no ACE anchor".into(),
                line: 1,
                what: format!("{} test(s)", tests.len()),
            });
        }
        if f.package.starts_with("empyrean-") {
            for d in docs() {
                if let Some(ids) = d.trim().strip_prefix("Divergence:") {
                    if !divergence_ids_are_well_formed(ids) {
                        out.insert(Finding {
                            path: f.file.clone(),
                            rule: "malformed divergence id".into(),
                            line: 1,
                            what: d.trim().to_owned(),
                        });
                    }
                }
            }
        }
    }

    // Ignores.
    for t in &inv.tests {
        if matches!(&t.ignore, Ignore::Always(None) | Ignore::Conditional(None))
            || matches!(&t.ignore, Ignore::Always(Some(r)) | Ignore::Conditional(Some(r)) if r.trim().is_empty() || r.trim() == "...")
        {
            out.insert(Finding {
                path: t.file.clone(),
                rule: "ignore without a reason".into(),
                line: t.line,
                what: t.name.clone(),
            });
        }
    }

    // Comments and messages in test code.
    let mut names: BTreeSet<String> = targets
        .iter()
        .filter(|t| is_integration(&t.name))
        .map(|t| t.name.clone())
        .collect();
    names.extend(["cpu", "dat", "gpu", "all", "local"].map(str::to_owned));
    let (comments, _) = comment_lint::scan_workspace(ws, Scope::Test, &names);
    for c in comments {
        out.insert(Finding {
            path: c.path,
            rule: c.rule.to_owned(),
            line: c.line,
            what: c.matched,
        });
    }
    Ok(out.into_iter().collect())
}

/// `cargo xtask test-lint [--strict | --list [prefix]]`.
///
/// Every finding fails. `--strict` is accepted and means the same (it was the form the lint took
/// once its seed allowlist was empty; the allowlist is gone). `--list [path-prefix]` prints every
/// finding and does not judge.
pub fn test_lint(args: &[String]) -> i32 {
    let ws = workspace_root();
    let findings = match scan(&ws) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("test-lint: {e}");
            return 2;
        }
    };
    let private_stations = registry(&ws, &ws.join(REGISTRY_DIR))
        .iter()
        .filter(|r| r.private_oracle)
        .count();
    if let Some(k) = args.iter().position(|a| a == "--list") {
        let prefix = args.get(k + 1).map_or("", String::as_str);
        for f in findings.iter().filter(|f| f.path.starts_with(prefix)) {
            println!("{}:{}: {}: {}", f.path, f.line, f.rule, f.what);
        }
        return 0;
    }
    if let Some(bad) = args.iter().find(|a| a.as_str() != "--strict") {
        eprintln!(
            "test-lint: unknown argument `{bad}`; usage: test-lint [--strict | --list [prefix]]"
        );
        return 2;
    }
    for f in &findings {
        println!("{}:{}: {}: {}", f.path, f.line, f.rule, f.what);
    }
    let groups = ["names", "anchors", "ignores", "comments"];
    let group_of = |rule: &str| {
        RULES
            .iter()
            .find(|(r, _)| *r == rule)
            .map_or("comments", |(_, g)| *g)
    };
    let mut reports = Vec::new();
    for g in groups {
        let n = findings.iter().filter(|f| group_of(&f.rule) == g).count();
        reports.push(Report::new(
            match g {
                "names" => "tests are named for what they prove",
                "anchors" => "tests name the claim they prove",
                "ignores" => "an ignored test says why",
                _ => "test comments describe behaviour",
            },
            if n == 0 { Outcome::Pass } else { Outcome::Fail },
            format!("{n} finding(s)"),
        ));
    }
    reports.push(Report::new(
        "private-oracle tests stay out of the workspace",
        Outcome::Pass,
        format!("{private_stations} registry row(s) marked private_oracle"),
    ));
    print_table("xtask test-lint", &reports)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A `Divergence:` anchor names numbered and named divergences alike**, in a list or with
    /// words after it; an id that is neither, or a list left hanging, is a finding. An anchor in
    /// words names no id and passes.
    #[test]
    fn a_divergence_anchor_names_numbered_or_named_ids() {
        for ok in [
            " V336",
            " V453, V459",
            " V-portal-storms",
            " V12, V-x2-loot, V40",
            " V522 (the admin channel is this server's own; ACE has none).",
            " V601, the status ping's live facts.",
            " V-chess.",
            " the WebSocket endpoint is Empyrean's own; ACE speaks UDP only.",
        ] {
            assert!(divergence_ids_are_well_formed(ok), "{ok:?}");
        }
        for bad in [
            " V-Portal-storms",
            " V-portal_storms",
            " V-portal--storms",
            " V-2x-loot",
            " V-",
            " V12a",
            " V12, V-Bad",
            " V12-",
            " V12/V13",
        ] {
            assert!(!divergence_ids_are_well_formed(bad), "{bad:?}");
        }
    }

    /// **Asheron's Call 2's packages are told by name**, and nothing of the first game's is one.
    #[test]
    fn the_ac2_packages_are_told_by_name() {
        for p in [
            "auberean-dat",
            "auberean-headless",
            "yalain",
            "yalain-world",
            "athenaeum-cli",
        ] {
            assert!(is_ac2_package(p), "{p}");
        }
        for p in [
            "dereth-dat",
            "empyrean-world",
            "lyceum-cli",
            "xtask",
            "yalainx",
        ] {
            assert!(!is_ac2_package(p), "{p}");
        }
    }

    /// **A file is marked none only with a reason**, and test code is an integration test's whole
    /// file or what follows `#[cfg(test)]`, comments left out.
    #[test]
    fn a_none_mark_needs_a_reason_and_test_code_starts_at_the_test_module() {
        assert_eq!(
            marked_none("//! Behaviour: none (test support)\n"),
            Some(true)
        );
        assert_eq!(marked_none("//! Behaviour: none\n"), Some(false));
        assert_eq!(marked_none("//! Something else.\n"), None);
        let src = "fn a() { Instant::now(); }\n#[cfg(test)]\nmod tests { // thread::sleep\n}\n";
        assert!(!test_code(src, false).contains("Instant::now"));
        assert!(
            !test_code(src, false).contains("thread::sleep"),
            "a comment is not code"
        );
        assert!(test_code(src, true).contains("Instant::now"));
    }

    #[test]
    fn helper_names_reject_private_labels_and_preserve_public_numeric_names() {
        let names = [
            concat!("O", "422_COUNT"),
            concat!("p", "1_41_press"),
            concat!("rule", "3_roundtrip"),
            concat!("r#o", "422_setup"),
            "F7",
            "F750",
            "u32_at",
            "D0",
            "T0",
            "P1",
            "p16",
            "test_client",
            "contract7",
        ];
        let inv = Inventory {
            declarations: names
                .iter()
                .enumerate()
                .map(|(line, name)| testsrc::Declaration {
                    file: "sample.rs".into(),
                    line,
                    name: (*name).into(),
                    module: false,
                })
                .collect(),
            ..Inventory::default()
        };
        let findings = declaration_findings(&inv);
        assert_eq!(
            findings.iter().map(|f| f.what.as_str()).collect::<Vec<_>>(),
            &names[..4]
        );
    }

    #[test]
    fn the_standards_name_rules_catch_work_unit_names_and_pass_claims() {
        let m = Regex::new(MODULE_NAME).expect("module rule");
        for bad in [
            concat!("o", "89_contain"),
            concat!("p", "1_70b_things"),
            concat!("p", "1_164_example_module"),
            concat!("r", "2_1_x"),
            concat!("a", "stra_old_samplers"),
            concat!("f", "able_door_collision"),
            "integration_q1",
            "z8_sweep",
            "g25",
        ] {
            assert!(m.is_match(bad), "{bad} passed the module rule");
        }
        for good in [
            "death_animation",
            "keyboard_selection",
            "d3d12_device",
            "corpus",
            "degrade",
        ] {
            assert!(!m.is_match(good), "{good} failed the module rule");
        }
        let f = Regex::new(FN_NAME).expect("fn rule");
        for bad in [
            concat!("p", "1_164_an_example_claim"),
            "gap_something",
            "test_parse",
            concat!("a", "stra_bc2_mips"),
            concat!("o", "12_x"),
        ] {
            assert!(f.is_match(bad), "{bad} passed the fn rule");
        }
        for good in [
            "a_selected_spell_outranks_the_wand",
            "testing_is_fine",
            "gapless_playback",
            "m1",
        ] {
            assert!(!f.is_match(good), "{good} failed the fn rule");
        }
    }

    #[test]
    fn registry_rows_are_read_from_their_macro_calls() {
        let rows = registry_rows(
            "pub static ROWS: &[Behaviour] = &[\n    behaviour! {\n        id: \"a.b.c\",\n        says: \"x\",\n        since: RETAIL,\n        evidence: Evidence::Private(\"AC-EVID-X\"),\n        station: \"dereth-client::gpu::objects::death::falls_once\",\n        tier: Tier::Dat,\n    },\n];\n",
            "behaviours/objects.rs",
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "a.b.c");
        assert!(!rows[0].private_oracle);
        let marked = registry_rows(
            "behaviour! {\n    id: \"a.b.d\",\n    station: \"x::gpu::y::z\",\n    private_oracle: true,\n    tier: Tier::Gpu,\n}\n",
            "behaviours/objects.rs",
        );
        assert!(marked[0].private_oracle);
        assert_eq!(
            rows[0].station,
            "dereth-client::gpu::objects::death::falls_once"
        );
        assert_eq!(rows[0].line, 2);
    }

    fn row(id: &str, station: &str, private_oracle: bool) -> Row {
        Row {
            id: id.into(),
            station: station.into(),
            private_oracle,
            file: "behaviours/x.rs".into(),
            line: 1,
        }
    }

    #[test]
    fn a_private_oracle_mark_is_held_to_the_workspace() {
        let live = BTreeMap::from([(
            "a::gpu::public::t".to_owned(),
            "a/tests/gpu/public.rs".to_owned(),
        )]);
        let rules = |rows: &[Row]| {
            check_stations(rows, &live)
                .into_iter()
                .map(|f| f.rule)
                .collect::<Vec<_>>()
        };
        let gone = "station does not resolve";
        // A marked station is absent, an unmarked one live.
        assert!(rules(&[row("r", "a::gpu::gone::t", true)]).is_empty());
        assert!(rules(&[row("q", "a::gpu::public::t", false)]).is_empty());
        assert_eq!(rules(&[row("r", "a::gpu::gone::t", false)]), [gone]);
        assert_eq!(
            rules(&[row("q", "a::gpu::public::t", true)]),
            [PRIVATE_STATION]
        );
    }

    #[test]
    fn a_scenario_declaration_is_a_station() {
        let dir = crate::scratch::Scratch::new("xtask-test-lint-scenarios");
        let root = dir.join("main.rs");
        std::fs::write(&root, "mod chat;\n").expect("write");
        std::fs::write(
            dir.join("chat.rs"),
            r#"dereth_testkit::scenarios! {
                scenario_a_line_is_drawn => a_line_is_drawn ["chat.x.y"],
                scenario_another => another ["chat.x.z"],
            }"#,
        )
        .expect("write");
        let inv = testsrc::read(
            &dir,
            &[testsrc::Target {
                package: "dereth-testkit".into(),
                name: "cpu".into(),
                root,
            }],
        );
        let got = scenarios(&inv);
        assert!(got.contains_key("dereth-testkit::cpu::chat::a_line_is_drawn"));
        assert!(got.contains_key("dereth-testkit::cpu::chat::another"));
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn the_registry_subjects_are_its_file_stems_without_mod() {
        let dir = crate::scratch::Scratch::new("xtask-test-lint-subjects");
        for f in ["mod.rs", "chat.rs", "rendering.rs", "notes.txt"] {
            std::fs::write(dir.join(f), "").expect("write");
        }
        let got = registry_subjects(&dir);
        assert_eq!(
            got,
            BTreeSet::from(["chat".to_owned(), "rendering".to_owned()])
        );
    }

    #[test]
    fn subject_descendants_do_not_turn_other_root_modules_into_areas() {
        let dir = crate::scratch::Scratch::new("xtask-test-lint-subject-descendants");
        let subjects = dir.join(REGISTRY_DIR);
        let tier = dir.join("tests/cpu");
        std::fs::create_dir_all(&subjects).expect("registry directory");
        std::fs::create_dir_all(tier.join("chat")).expect("subject directory");
        std::fs::write(subjects.join("chat.rs"), "").expect("registered subject");
        let manifest = |package: &str| {
            format!(
                "[package]\nname = \"{package}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\
                 [[test]]\nname = \"cpu\"\npath = \"tests/cpu/main.rs\"\n"
            )
        };
        std::fs::write(dir.join("Cargo.toml"), manifest(SCENARIO_PACKAGE)).expect("manifest");
        std::fs::write(tier.join("main.rs"), "mod chat;\nmod checks;\n").expect("tier root");
        let test = "//! Behaviour: none (area layout fixture)\n#[test]\nfn a_line_is_drawn() {}\n";
        std::fs::write(tier.join("checks.rs"), test).expect("ordinary root module");
        let mut children = String::new();
        for index in 0..=AREA_THRESHOLD {
            let name = format!("messages_{index}");
            children.push_str(&format!("mod {name};\n"));
            std::fs::write(tier.join("chat").join(format!("{name}.rs")), test)
                .expect("subject child");
        }
        std::fs::write(tier.join("chat.rs"), children).expect("subject parent");
        let area_findings = || {
            scan(&dir)
                .expect("scan fixture")
                .into_iter()
                .filter(|finding| finding.rule == "module outside an area")
                .map(|finding| finding.what)
                .collect::<Vec<_>>()
        };
        assert!(
            area_findings().is_empty(),
            "children remain in their subject"
        );
        std::fs::remove_file(subjects.join("chat.rs")).expect("remove subject registration");
        assert!(area_findings().contains(&"checks".to_owned()));
        std::fs::write(subjects.join("chat.rs"), "").expect("restore subject registration");
        std::fs::write(dir.join("Cargo.toml"), manifest("ordinary-tests")).expect("other package");
        assert!(area_findings().contains(&"checks".to_owned()));
    }

    #[test]
    fn a_mod_rs_is_named_by_its_directory() {
        assert_eq!(module_stem("x/tests/gpu/rendering/mod.rs"), "rendering");
        assert_eq!(module_stem("x/tests/gpu/rendering.rs"), "rendering");
    }
}
