//! The words the interface shows are spelled the American way, as the game's own are.
//!
//! Behaviour: none (this client's own interface, not a behaviour of the retail client)

use std::path::Path;

/// The British spellings a label could carry, in lower case.
const BRITISH: [&str; 9] = [
    "colour",
    "armour",
    "centre",
    "recentre",
    "specialise",
    "grey",
    "honour",
    "favour",
    "defence",
];

/// The texts in a line of source that start with a capital letter, as a label does and a
/// setting's or a picture's name does not.
fn labels(line: &str) -> impl Iterator<Item = &str> {
    let code = if line.trim_start().starts_with("//") {
        ""
    } else {
        line
    };
    code.split('"')
        .skip(1)
        .step_by(2)
        .filter(|t| t.starts_with(|c: char| c.is_ascii_uppercase()))
}

fn british(dir: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("the interface's source") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            british(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let source = std::fs::read_to_string(&path).expect("a source file");
            // A file's own tests say what they like when they fail.
            let shown = source.split("#[cfg(test)]").next().unwrap_or_default();
            for label in shown.lines().flat_map(labels) {
                let low = label.to_lowercase();
                if BRITISH.iter().any(|b| low.contains(b)) {
                    found.push(format!("{}: {label:?}", path.display()));
                }
            }
        }
    }
}

#[test]
fn every_label_is_spelled_the_american_way() {
    let mut found = Vec::new();
    british(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(found.is_empty(), "spelled the British way: {found:#?}");
}
