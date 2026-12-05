//! What a world shows its players that an install lacks. A host serves only the records its own
//! install holds, so a row whose text, picture or room the install lacks still runs, but its
//! players see a blank line, a missing picture or a spawn without its room.
//!
//! The rows are read as the world serves them (merged), each walked as it is written:
//! - every string reference (`{ table, string }`) is text the language file must write;
//! - a `picture`, `music` or `voice` is a record of the portal file;
//! - a `cell` (and a `[[place]]`'s `holds`) is a room's own record of the cell file, or for an
//!   outdoor cell its landblock's.
//!
//! Each quest the world runs adds its name, description and journal entries, as the compile reads
//! them from the install's definitions. A name the install can't write is said in the quest's own
//! words, so it is no lack.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use yalain_content::quests::QuestDef;
use yalain_content::Words;

use crate::merge::Merged;
use crate::rows::{header_lines, parse, Row};
use crate::Files;

/// What a player is shown that comes from the install's files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Need {
    /// A string of the language file, by its table and its token.
    Text { table: u32, string: u32 },
    /// A record of the portal file: a picture, music or a voice.
    Record(u32),
    /// A record of the cell file: a room, or a landblock.
    Cell(u32),
}

impl fmt::Display for Need {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text { table, string } => write!(f, "text {table:08X}:{string:08X}"),
            Self::Record(id) => write!(f, "record {id:08X}"),
            Self::Cell(id) => write!(f, "cell {id:08X}"),
        }
    }
}

/// The cell file's record a cell is drawn from: a room's own (its index from `0x100`), else its
/// landblock's.
#[must_use]
pub fn cell_record(cell: u32) -> u32 {
    if cell & 0xFFFF >= 0x100 {
        cell
    } else {
        cell | 0xFFFF
    }
}

/// What an install holds.
pub trait Holds {
    /// Whether the language file writes the string as the client does.
    fn writes(&self, table: u32, string: u32) -> bool;
    /// Whether the portal file holds the record.
    fn record(&self, id: u32) -> bool;
    /// Whether the cell file holds the record.
    fn cell(&self, id: u32) -> bool;
}

/// A need the install lacks, and the row that names it: its file and line (the file empty for a
/// quest no row defines, a subquest the install's definitions name) and what names it there.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Lack {
    pub need: Need,
    pub file: String,
    pub line: usize,
    pub what: String,
}

impl fmt::Display for Lack {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.file.is_empty() {
            write!(f, "{}\t{}", self.need, self.what)
        } else {
            write!(
                f,
                "{}\t{}:{}: {}",
                self.need, self.file, self.line, self.what
            )
        }
    }
}

/// Every need of the world's rows and quests the install lacks, sorted by need. `quests` are the
/// compiled quests' definitions.
#[must_use]
pub fn lacks(
    merged: &Merged,
    files: &Files,
    quests: &[QuestDef],
    install: &dyn Holds,
) -> Vec<Lack> {
    let mut found = BTreeSet::new();
    let mut tables: BTreeMap<&str, BTreeMap<usize, toml::Value>> = BTreeMap::new();
    for l in &merged.rows {
        if matches!(l.row, Row::Remove(_)) {
            continue;
        }
        let rows = tables
            .entry(l.file.as_str())
            .or_insert_with(|| rows_by_line(files, &l.file));
        let Some(table) = rows.get(&l.line) else {
            continue;
        };
        let kind = l.row.kind();
        let mut named = Vec::new();
        walk(kind, "", None, table, &mut named);
        for (field, need) in named {
            found.insert(Lack {
                need,
                file: l.file.clone(),
                line: l.line,
                what: format!("[[{kind}]] {field}"),
            });
        }
    }
    for q in quests {
        let (file, line) = merged
            .rows
            .iter()
            .find(|l| matches!(&l.row, Row::Quest(r) if r.id == q.id))
            .map_or((String::new(), 0), |l| (l.file.clone(), l.line));
        let name = match q.name {
            Words::Ref(string, table) => Some((string, table)),
            Words::Literal(_) => None,
        };
        let texts = name
            .map(|n| ("name".to_string(), n))
            .into_iter()
            .chain(std::iter::once(("description".to_string(), q.description)))
            .chain(
                q.journals
                    .iter()
                    .enumerate()
                    .map(|(i, j)| (format!("journal entry {}", i + 1), *j)),
            );
        for (field, (string, table)) in texts {
            if table == 0 {
                continue;
            }
            found.insert(Lack {
                need: Need::Text { table, string },
                file: file.clone(),
                line,
                what: format!("quest {:#010x} {field}", q.id),
            });
        }
    }
    found
        .into_iter()
        .filter(|l| !holds(install, l.need))
        .collect()
}

fn holds(install: &dyn Holds, need: Need) -> bool {
    match need {
        Need::Text { table, string } => install.writes(table, string),
        Need::Record(id) => install.record(id),
        Need::Cell(id) => install.cell(id),
    }
}

/// A file's rows as written, by the line of their `[[kind]]` header (the line a read row is
/// located at). None when the file does not read: the check has said so.
fn rows_by_line(files: &Files, file: &str) -> BTreeMap<usize, toml::Value> {
    let mut out = BTreeMap::new();
    let Some(text) = files.get(file) else {
        return out;
    };
    let Ok(t) = parse(file, text) else {
        return out;
    };
    let lines = header_lines(text);
    for (kind, v) in t {
        let (Some(items), Some(at)) = (v.as_array(), lines.get(&kind)) else {
            continue;
        };
        for (item, line) in items.iter().zip(at) {
            out.insert(*line, item.clone());
        }
    }
    out
}

/// The needs a row's value names, each with the field it is written in.
fn walk(kind: &str, path: &str, key: Option<&str>, v: &toml::Value, out: &mut Vec<(String, Need)>) {
    let id = |v: &toml::Value| v.as_integer().and_then(|i| u32::try_from(i).ok());
    match v {
        toml::Value::Table(t) => {
            if let (2, Some(table), Some(string)) = (
                t.len(),
                t.get("table").and_then(id),
                t.get("string").and_then(id),
            ) {
                out.push((path.to_string(), Need::Text { table, string }));
                return;
            }
            for (k, x) in t {
                if k == "prov" {
                    continue;
                }
                let at = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                walk(kind, &at, Some(k), x, out);
            }
        }
        toml::Value::Array(a) => {
            for x in a {
                walk(kind, path, key, x, out);
            }
        }
        _ => {
            let Some(n) = id(v) else { return };
            match key {
                Some("picture" | "music" | "voice") => {
                    out.push((path.to_string(), Need::Record(n)));
                }
                Some("cell") => out.push((path.to_string(), Need::Cell(cell_record(n)))),
                Some("holds") if kind == "place" => {
                    out.push((path.to_string(), Need::Cell(cell_record(n))));
                }
                _ => {}
            }
        }
    }
}
