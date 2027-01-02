//! What is wrong in the files of a world's own rows: a typing mistake keeps a file from being read,
//! and a person is told which file and line it is, as people change these files by hand too.

use std::path::{Path, PathBuf};

use lyceum_annals::Schema;
use lyceum_foundry::standing::stamps;
use toml::de::{DeTable, DeValue};

/// Something in a file that doesn't read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mistake {
    pub file: PathBuf,
    /// Counted from one; nothing where it isn't known.
    pub line: Option<usize>,
    pub why: String,
}

/// The files of the world in the folder `home` that don't read at all, each with the first thing
/// that is wrong in it.
#[must_use]
pub fn unread(home: &Path) -> Vec<Mistake> {
    let files = stamps(home).into_keys();
    files
        .filter_map(|file| {
            let text = match std::fs::read_to_string(&file) {
                Ok(text) => text,
                // It was there a moment ago: another program takes it away or writes it.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
                Err(e) => {
                    let why = e.to_string();
                    let line = None;
                    return Some(Mistake { file, line, why });
                }
            };
            let wrong = toml::from_str::<toml::Table>(&text).err()?;
            let at = wrong.span();
            let plain = at.clone().and_then(|at| plain(wrong.message(), &text, at));
            Some(Mistake {
                file,
                line: at.and_then(|at| line_of(&text, at.start)),
                why: plain.unwrap_or_else(|| one_line(wrong.message())),
            })
        })
        .collect()
}

/// The line `at` is on in `text`, counted from one.
fn line_of(text: &str, at: usize) -> Option<usize> {
    Some(text.get(..at)?.matches('\n').count() + 1)
}

/// What is wrong at `at` in `text` in a person's words, when it is one of the mistakes a person
/// makes by hand; `said` is how the reader puts it.
fn plain(said: &str, text: &str, at: std::ops::Range<usize>) -> Option<String> {
    let from = text.get(..at.start)?.rfind('\n').map_or(0, |n| n + 1);
    let line = text.get(from..)?.lines().next().unwrap_or("").trim();
    let it = text.get(at)?;
    let number = it.starts_with(|c: char| c.is_ascii_digit() || c == '-');
    let all = [
        ("invalid basic string", true, "a quote is missing"),
        ("invalid literal string", true, "a quote is missing"),
        ("missing opening quote", true, "a quote is missing"),
        (
            "string values must be quoted",
            it.is_empty(),
            "the value is missing",
        ),
        (
            "string values must be quoted",
            !number,
            "a quote is missing",
        ),
        ("unclosed", !said.contains("inline"), "a ] is missing"),
        ("unclosed inline table", true, "a } is missing"),
        (
            "missing comma between array elements",
            true,
            "a comma or a ] is missing, here or on the line above",
        ),
        (
            "missing comma between key-value pairs",
            true,
            "a comma or a } is missing, here or on the line above",
        ),
        ("key with no value", line.ends_with(']'), "a [ is missing"),
        ("key with no value", true, "the = is missing"),
    ];
    if said.starts_with("duplicate key") {
        return Some(format!("{it} is written twice"));
    }
    if said.starts_with("radix must be lowercase") {
        let small = it.to_ascii_lowercase();
        let letter = small.trim_start_matches('0');
        return Some(format!("write {small} with a small {letter}"));
    }
    let found = all.iter().find(|(s, is, _)| *is && said.starts_with(s));
    found.map(|(.., words)| (*words).to_owned())
}

/// The fields in the files of the world in the folder `home` that a row of their kind can't have:
/// the reader passes over them.
#[must_use]
pub fn fields(home: &Path, schema: &Schema) -> Vec<Mistake> {
    let mut out = Vec::new();
    for file in stamps(home).into_keys() {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let Ok(all) = DeTable::parse(&text) else {
            continue;
        };
        for (name, rows) in all.get_ref() {
            let Some(kind) = schema.kind(name.get_ref()) else {
                continue;
            };
            let rows = rows.get_ref().as_array().into_iter().flat_map(|a| a.iter());
            for field in rows.filter_map(|r| match r.get_ref() {
                DeValue::Table(t) => Some(t.keys()),
                _ => None,
            }) {
                out.extend(field.filter(|f| !has(schema, kind, f.get_ref())).map(|f| {
                    let why = format!("a {} has no field called {}", name.get_ref(), f.get_ref());
                    let line = line_of(&text, f.span().start);
                    let file = file.clone();
                    Mistake { file, line, why }
                }));
            }
        }
    }
    out
}

/// Whether a row of `kind` can have `field`. What the schema leaves open can have any.
fn has(schema: &Schema, kind: u8, field: &str) -> bool {
    let of = &schema.kinds[usize::from(kind)].described;
    matches!(field, "prov" | "remove_fields")
        || of.get("open").is_some()
        || of.get("fields").is_none()
        || schema.can_have(kind, field)
        || schema.can_have(kind, &format!("{field}.any"))
}

/// Those that `problems` tell of files in the folder `home`, each
/// `<the update>: <file>:<line>: <why>`, or without the line.
#[must_use]
pub fn of_rows(problems: &[String], home: &Path) -> Vec<Mistake> {
    let of = |p: &String| {
        let (_, p) = p.split_once(": ")?;
        let (file, rest) = p.split_once(".toml:")?;
        let file = PathBuf::from(format!("{file}.toml"));
        let numbered = rest.split_once(": ");
        let numbered = numbered.and_then(|(n, why)| Some((n.parse::<usize>().ok()?, why)));
        let (line, why) = numbered.map_or((None, rest), |(n, why)| (Some(n), why));
        let line = line.filter(|n| *n > 0);
        let why = one_line(why);
        file.starts_with(home)
            .then_some(Mistake { file, line, why })
    };
    problems.iter().filter_map(of).collect()
}

fn one_line(why: &str) -> String {
    let lines: Vec<&str> = why.lines().map(str::trim).collect();
    lines.join(" ")
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what is said of a file that doesn't read)
    use super::*;
    use dereth_dat::testing::ScratchDir;

    #[test]
    fn a_typing_mistake_in_a_worlds_rows_is_told_with_its_file_and_line() {
        let dir = ScratchDir::new("lyceum-mistake").unwrap();
        let pack = dir.path().join("patches/a/packs/mine");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join("pack.toml"), "name = \"mine\"\n").unwrap();
        let file = pack.join("rows.toml");
        let said = |text: &str| {
            std::fs::write(&file, text).unwrap();
            let all = unread(dir.path());
            assert!(all.iter().all(|m| m.file == file && !m.why.is_empty()));
            all.iter().map(|m| m.line).collect::<Vec<_>>()
        };
        assert_eq!(said("[[placement]]\nguid = 0x7A9B4900\n"), []);
        assert_eq!(said("[[placement]]\nguid = 0X7A9B4900\n"), [Some(2)]);
        assert_eq!(said("[[weenie]]\n\nname = \"Rat\nclass = 3\n"), [Some(3)]);
    }

    #[test]
    fn a_row_that_doesnt_read_is_told_when_it_is_the_worlds_own() {
        let home = Path::new("world").join("mine");
        let file = home.join("rows.toml");
        let said = |file: &Path| format!("2003-07-one: {}:7: `guid` is\n missing", file.display());
        let all = [
            said(&file),
            said(&Path::new("world").join("other.toml")),
            "the month has no file".to_owned(),
            format!(
                "2003-07-one: {}: weenie isn't a table: no rows",
                file.display()
            ),
        ];
        let is = |line, why: &str| Mistake {
            file: file.clone(),
            line,
            why: why.to_owned(),
        };
        let all_of = [
            is(Some(7), "`guid` is missing"),
            is(None, "weenie isn't a table: no rows"),
        ];
        assert_eq!(of_rows(&all, &home), all_of);
    }

    #[test]
    fn what_a_person_often_mistypes_is_told_in_plain_words() {
        let said = |text: &str| {
            let wrong = toml::from_str::<toml::Table>(text).expect_err(text);
            plain(wrong.message(), text, wrong.span().unwrap())
        };
        for (text, words) in [
            ("name = \"Rat\nclass = 3\n", "a quote is missing"),
            ("name = 'Rat\n", "a quote is missing"),
            ("name = Rat\"\n", "a quote is missing"),
            ("name = Rat\n", "a quote is missing"),
            ("class =\nname = \"Rat\"\n", "the value is missing"),
            ("class 3\n", "the = is missing"),
            ("[[weenie]\nclass = 3\n", "a ] is missing"),
            ("weenie]]\nclass = 3\n", "a [ is missing"),
            ("at = [1.0, 2.0\n", "a ] is missing"),
            (
                "at = [1.0, 2.0\nclass = 3\n",
                "a comma or a ] is missing, here or on the line above",
            ),
            ("class = 3\nclass = 4\n", "class is written twice"),
            ("[rules]\na = 1\n[rules]\n", "rules is written twice"),
            ("guid = 0X7A9B4900\n", "write 0x with a small x"),
        ] {
            assert_eq!(said(text).as_deref(), Some(words), "{text}");
        }
        // Anything else is as the reader puts it.
        assert_eq!(said("class = 01\n"), None);
        assert_eq!(said("at = [1 2]\n"), None);
    }
}
