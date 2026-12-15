//! `cargo xtask plugin-docs`: the plugin spec documents every call, event, capability and action
//! the plugin API defines, each with the API version that added it, and nothing the API lacks.
//!
//! What it reads, against the API's schema (`dereth-plugin-api`):
//!
//! * `docs/plugins/reference/operations.md`: each host operation's section (`` ### `name` ``) and
//!   its `- Added in:` line;
//! * `docs/plugins/reference/capabilities.md` and `docs/plugins/reference/actions.md`: each
//!   capability's and each action's row, its last cell the version;
//! * the event tables of `docs/plugins/events.md` (Dereth's) and `docs/plugins/auberean.md`
//!   (Auberean's): each event's row, its last cell the version;
//! * the spec's own pages (`docs/plugins/*.md`): each action named there in full, where its
//!   behavior is described.
//!
//! An item the schema has and a page lacks, one a page has and the schema lacks, and a version
//! that differs are each a finding. The pages are generated, so a finding means a page wasn't
//! regenerated (`DERETH_TEST_GOLDEN=1`, as each page's header says) or a hand-written page lacks
//! an action. It takes well under a second, so `check` and `ci tier0` run it with the other
//! whole-repository rules.

use std::collections::BTreeMap;
use std::path::Path;

use dereth_plugin_api::schema::{self, events};
use dereth_plugin_api::{ApiVersion, HostCapability};

/// The spec's folder, from the workspace root.
const SPEC: &str = "docs/plugins";

/// What one page says: each item's name and the version text it gives.
type Said = BTreeMap<String, String>;

/// Each operation section's name and its `- Added in:` text.
fn operations_said(text: &str) -> Said {
    let mut out = Said::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("### `") {
            current = rest.split('`').next().map(str::to_owned);
        } else if line.starts_with("## ") {
            current = None;
        } else if let (Some(name), Some(v)) = (&current, line.strip_prefix("- Added in: ")) {
            out.insert(name.clone(), v.trim().to_owned());
            current = None;
        }
    }
    out
}

/// Each table row whose first cell is a name in backticks and whose last cell is a version
/// (`API …`): the name, and the version text.
fn rows_said(text: &str) -> Said {
    let mut out = Said::new();
    for line in text.lines() {
        let Some(row) = line.strip_prefix("| `") else {
            continue;
        };
        let Some(name) = row.split('`').next() else {
            continue;
        };
        let cells: Vec<&str> = line.trim().trim_end_matches('|').split(" | ").collect();
        let last = cells.last().map_or("", |c| c.trim());
        if last.starts_with("API ") {
            out.insert(name.to_owned(), last.to_owned());
        }
    }
    out
}

/// What `page` should say of `items` and what it does: each item it lacks, each it has that
/// isn't one, and each version that differs.
fn compare(page: &str, kind: &str, want: &[(String, ApiVersion)], said: &Said) -> Vec<String> {
    let mut out = Vec::new();
    let wanted: BTreeMap<&str, String> = want
        .iter()
        .map(|(n, v)| (n.as_str(), v.added_in()))
        .collect();
    for (name, v) in &wanted {
        match said.get(*name) {
            None => out.push(format!("{page}: the {kind} `{name}` ({v}) is not listed")),
            Some(s) if s != v => out.push(format!(
                "{page}: the {kind} `{name}` says {s}; the schema says {v}"
            )),
            Some(_) => {}
        }
    }
    for name in said.keys().filter(|n| !wanted.contains_key(n.as_str())) {
        out.push(format!(
            "{page}: `{name}` is listed, and the API has no such {kind}"
        ));
    }
    out
}

/// The actions no page of the spec's own (`pages`, by name) names in full.
fn unnamed_actions(pages: &[(String, String)]) -> Vec<String> {
    schema::ACTIONS
        .iter()
        .filter(|(a, _)| {
            let named = format!("`{a}");
            !pages.iter().any(|(_, text)| text.contains(&named))
        })
        .map(|(a, _)| {
            format!("{SPEC}: no page of the spec names the action `{a}` where it says what it does")
        })
        .collect()
}

fn named<'a>(items: impl Iterator<Item = (&'a str, ApiVersion)>) -> Vec<(String, ApiVersion)> {
    items.map(|(n, v)| (n.to_owned(), v)).collect()
}

/// Every finding over the spec at `root` (the workspace root).
///
/// # Errors
/// A page that can't be read.
pub fn findings(root: &Path) -> Result<Vec<String>, String> {
    let dir = root.join(SPEC);
    let read = |rel: &str| {
        std::fs::read_to_string(dir.join(rel)).map_err(|e| format!("{SPEC}/{rel}: {e}"))
    };
    let mut out = Vec::new();
    out.extend(compare(
        "reference/operations.md",
        "operation",
        &named(schema::OPS.iter().map(|o| (o.name, o.since))),
        &operations_said(&read("reference/operations.md")?),
    ));
    out.extend(compare(
        "reference/capabilities.md",
        "capability",
        &named(HostCapability::ALL.iter().map(|c| (c.name(), c.since()))),
        &rows_said(&read("reference/capabilities.md")?),
    ));
    out.extend(compare(
        "reference/actions.md",
        "action",
        &named(schema::ACTIONS.iter().copied()),
        &rows_said(&read("reference/actions.md")?),
    ));
    out.extend(compare(
        "events.md",
        "event",
        &named(
            events::EVENTS
                .iter()
                .chain(events::INTERNAL)
                .chain(events::STREAM)
                .map(|e| (e.name, e.since)),
        ),
        &rows_said(&read("events.md")?),
    ));
    out.extend(compare(
        "auberean.md",
        "event",
        &named(
            events::auberean::SHARED
                .iter()
                .chain(events::auberean::OWN)
                .chain(events::auberean::NOTICES)
                .map(|e| (e.name, e.since)),
        ),
        &rows_said(&read("auberean.md")?),
    ));
    let mut pages = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| format!("{SPEC}: {e}"))? {
        let path = entry.map_err(|e| format!("{SPEC}: {e}"))?.path();
        if path.extension().is_some_and(|e| e == "md") {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            pages.push((name, text));
        }
    }
    out.extend(unnamed_actions(&pages));
    Ok(out)
}

/// `cargo xtask plugin-docs`: 0 when the spec documents the API exactly.
pub fn plugin_docs() -> i32 {
    match findings(&crate::util::workspace_root()) {
        Ok(f) if f.is_empty() => {
            println!(
                "plugin-docs: the spec documents every operation, event, capability and action"
            );
            0
        }
        Ok(f) => {
            for line in &f {
                println!("  {line}");
            }
            println!(
                "plugin-docs: {} finding(s); regenerate the generated pages with DERETH_TEST_GOLDEN=1 (each page's header names its test)",
                f.len()
            );
            1
        }
        Err(e) => {
            eprintln!("plugin-docs: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the plugin spec against the API's schema)

    use super::*;

    #[test]
    fn an_operations_section_and_a_rows_last_cell_are_what_the_page_says() {
        let ops = "## `chat`\n\n### `chat.print`\n\ntext\n\n- Added in: API 0.7 or earlier\n\n### `chat.send`\n\n- Added in: API 0.9\n";
        assert_eq!(
            operations_said(ops),
            Said::from([
                ("chat.print".into(), "API 0.7 or earlier".into()),
                ("chat.send".into(), "API 0.9".into()),
            ])
        );
        let table = "| event | data | added in |\n|---|---|---|\n| `chat.line` | `text` (a \\| b) | API 0.10 |\n| `x` | no version |\n";
        assert_eq!(
            rows_said(table),
            Said::from([("chat.line".into(), "API 0.10".into())])
        );
    }

    #[test]
    fn a_missing_item_one_the_api_lacks_and_another_version_are_each_found() {
        let want = vec![
            ("a.one".to_owned(), ApiVersion::new(0, 9)),
            ("a.two".to_owned(), ApiVersion::FIRST_RELEASED),
            ("a.three".to_owned(), ApiVersion::new(0, 10)),
        ];
        let said = Said::from([
            ("a.one".into(), "API 0.9".into()),
            ("a.three".into(), "API 0.9".into()),
            ("a.gone".into(), "API 0.8".into()),
        ]);
        assert_eq!(
            compare("p.md", "event", &want, &said),
            [
                "p.md: the event `a.three` says API 0.9; the schema says API 0.10",
                "p.md: the event `a.two` (API 0.7 or earlier) is not listed",
                "p.md: `a.gone` is listed, and the API has no such event",
            ]
        );
    }

    #[test]
    fn an_action_no_page_names_in_full_is_found() {
        let all: String = schema::ACTIONS
            .iter()
            .map(|(a, _)| format!("`{a}()` "))
            .collect();
        assert!(unnamed_actions(&[("a.md".into(), all.clone())]).is_empty());
        let short = all.replace("`trade.close()`", "`close()`");
        assert_eq!(
            unnamed_actions(&[("a.md".into(), short)]),
            ["docs/plugins: no page of the spec names the action `trade.close` where it says what it does"]
        );
    }

    #[test]
    fn the_spec_documents_the_api_exactly() {
        let f = findings(&crate::util::workspace_root()).expect("the spec reads");
        assert!(f.is_empty(), "{f:#?}");
    }
}
