//! Comparing what a case produced with what it expects.

use serde_json::Value;

use crate::case::Case;
use crate::outcome::Outcome;

/// How near the character's place must be to the expected one, in map coordinates.
pub const PLACE_TOLERANCE: f64 = 0.01;

/// Compare what a case produced with its expectations: each difference, described. Empty where
/// it holds.
///
/// Every key of `[expect]` is optional, and each is compared exactly:
/// - `status`, and the line lists `console`, `printed` (the plugins' lines, not the host's),
///   `events`, `hidden`, `sent`, `moves`, `bar`, `copied`, `keys` and `played`, in order;
/// - `printed_naming`: for each list of words, some printed line, the plugins' or the host's,
///   holds them in order (a line's shape where its words are the host's own);
/// - `overlays`, `ui`, `layout` and `immediate`, as text, trailing space aside;
/// - `place`, to [`PLACE_TOLERANCE`].
#[must_use]
pub fn check(case: &Case, out: &Outcome) -> Vec<String> {
    let mut diffs = Vec::new();
    let e = &case.expect;
    let lines = |key: &str| -> Option<Vec<String>> {
        e.get(key).and_then(Value::as_array).map(|l| {
            l.iter()
                .map(|v| v.as_str().unwrap_or_default().to_owned())
                .collect()
        })
    };
    if let Some(s) = e.get("status").and_then(Value::as_str) {
        if out.status != s {
            diffs.push(format!(
                "status: expected {s:?}, got {:?} (console: {:?})",
                out.status, out.console
            ));
        }
    }
    let printed = out.printed_by_plugins();
    let events = out.event_lines();
    for (key, got) in [
        ("console", &out.console),
        ("printed", &printed),
        ("events", &events),
        ("hidden", &out.hidden),
        ("sent", &out.sent),
        ("moves", &out.moves),
        ("bar", &out.bar),
        ("copied", &out.copied),
        ("keys", &out.keys),
        ("played", &out.played),
    ] {
        if let Some(want) = lines(key) {
            if &want != got {
                diffs.push(format!("{key}:\n  expected {want:?}\n  got      {got:?}"));
            }
        }
    }
    let all_printed: Vec<&str> = out.printed.iter().map(|p| p.text.as_str()).collect();
    for want in e
        .get("printed_naming")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let words: Vec<&str> = want
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let names = |line: &str| {
            let mut rest = line;
            words.iter().all(|w| match rest.find(w) {
                Some(i) => {
                    rest = &rest[i + w.len()..];
                    true
                }
                None => false,
            })
        };
        if !all_printed.iter().any(|l| names(l)) {
            diffs.push(format!(
                "printed_naming: no line names {words:?}\n  got {all_printed:?}"
            ));
        }
    }
    for (key, got) in [
        ("overlays", &out.overlays),
        ("ui", &out.ui),
        ("immediate", &out.immediate),
        ("layout", &out.layout),
    ] {
        if let Some(want) = e.get(key).and_then(Value::as_str) {
            if want.trim_end() != got.trim_end() {
                diffs.push(format!("{key}:\n--- expected\n{want}\n--- got\n{got}"));
            }
        }
    }
    if let Some(want) = e.get("place").and_then(Value::as_array) {
        let want: Vec<f64> = want.iter().filter_map(Value::as_f64).collect();
        let near = out.place.is_some_and(|(ns, ew)| {
            want.len() == 2
                && (ns - want[0]).abs() < PLACE_TOLERANCE
                && (ew - want[1]).abs() < PLACE_TOLERANCE
        });
        if !near {
            diffs.push(format!("place: expected {want:?}, got {:?}", out.place));
        }
    }
    diffs
}
