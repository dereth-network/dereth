//! Files people share of what they made for the game's servers, read as a world's rows:
//!
//! | file | what is read of it |
//! |---|---|
//! | `.es` | EmoteScript: what a creature or a thing says and does ([`script`]) |
//! | `.json` | a weenie, as Lifestoned and the server tools write one ([`weenie`]) |
//! | `.sql` | ACE's SQL of what the server's schema writes as SQL: weenies, quests and loot tables ([`table`]) |
//!
//! The names and types are the server's own ([`Schema`]). What a file says that can't be read is
//! told with its line ([`Remark`]) and left out; nothing is guessed.
//!
//! The meaning of the two formats is taken from files people share, from the descriptions written
//! for them, and from the world's own rows.

mod script;
mod table;
mod weenie;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lyceum_annals::taken::{File, Remark, Taken};
use lyceum_annals::{Read as _, View, Words};
use toml::Value as T;

use crate::content::Schema;
use crate::row_sql::RowSql;

/// The kind of row a weenie is.
const WEENIE: &str = "weenie";

/// What a file is read with.
pub struct Names<'a> {
    pub schema: &'a Schema,
    /// The number of the one spell that is called this in the world.
    pub spell: &'a dyn Fn(&str) -> Option<i64>,
}

impl std::fmt::Debug for Names<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Names").finish_non_exhaustive()
    }
}

/// The spells a world has in a month, by their names, for [`Names::spell`].
#[derive(Clone, Debug, Default)]
pub struct Spells(BTreeMap<String, Option<i64>>);

impl Spells {
    /// Those of the month at `at`. A name that ends in a Roman numeral is known with the number
    /// too: *Strength Other IV* is *StrengthOther4*.
    #[must_use]
    pub fn of(view: &View<'_>, words: &Words, at: usize) -> Self {
        let mut out = BTreeMap::new();
        let Some(kind) = view.annals.schema.kind("spell") else {
            return Self(out);
        };
        let all: Vec<_> = view.annals.of_kind(kind).to_vec();
        for (item, name) in all.iter().zip(words.titles(view, &all, at)) {
            let n = view.item_name(*item).rsplit(' ').next();
            let Some(n) = n.and_then(|n| n.parse::<i64>().ok()) else {
                continue;
            };
            let mut called = vec![script::plain(&name)];
            if let Some((first, last)) = name.rsplit_once(' ') {
                let level = ROMAN.iter().position(|r| *r == last);
                let level = level.map(|l| format!("{}{}", script::plain(first), l + 1));
                called.extend(level);
            }
            for name in called {
                let one = |is: &mut Option<i64>| *is = is.filter(|i| *i == n);
                out.entry(name).and_modify(one).or_insert(Some(n));
            }
        }
        Self(out)
    }

    /// The number of the one that is called `name`.
    #[must_use]
    pub fn called(&self, name: &str) -> Option<i64> {
        *self.0.get(&script::plain(name))?
    }
}

const ROMAN: [&str; 8] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII"];

/// So many bytes of files are read at once: what they say has to fit into one piece of work.
const MOST: u64 = 32 << 20;

/// The ends of the names of files that can be read.
pub const ENDS: [&str; 3] = ["es", "json", "sql"];

/// Whether the file at `path` is called as one that can be read.
#[must_use]
pub fn is_one(path: &Path) -> bool {
    let end = path.extension().map(|e| e.to_string_lossy());
    end.is_some_and(|e| ENDS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// The files at `paths`, and those inside the folders among them that can be read, by their names.
///
/// # Errors
/// A folder that can't be looked into.
pub fn files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut open: Vec<PathBuf> = paths.iter().rev().cloned().collect();
    while let Some(path) = open.pop() {
        if !path.is_dir() {
            out.push(path);
            continue;
        }
        let said = |e: std::io::Error| format!("{}: {e}", path.display());
        let inside = std::fs::read_dir(&path).map_err(said)?;
        let kind = |e: std::io::Result<std::fs::DirEntry>| e.map(|e| (e.file_type(), e.path()));
        let inside: Vec<_> = inside.map(kind).collect::<Result<_, _>>().map_err(said)?;
        // A link to a folder may lead back to where it is.
        let folder = |t: &std::io::Result<std::fs::FileType>| t.as_ref().is_ok_and(|t| t.is_dir());
        let wanted = |(t, p): &(_, PathBuf)| folder(t) || (is_one(p) && p.is_file());
        let inside = inside.into_iter().filter(wanted);
        let mut inside: Vec<PathBuf> = inside.map(|f| f.1).collect();
        inside.sort();
        open.extend(inside.into_iter().rev());
    }
    Ok(out)
}

/// What each of the files at `paths` says in the month at `at`, or why it can't be read; those in
/// the folders among them too ([`files`]).
///
/// # Errors
/// A folder that can't be looked into, or no file at all.
#[allow(clippy::type_complexity)] // a file and what became of it
pub fn read_all(
    schema: &Schema,
    view: &View<'_>,
    words: &Words,
    at: usize,
    paths: &[PathBuf],
) -> Result<Vec<(PathBuf, Result<File, String>)>, String> {
    let paths = files(paths)?;
    if paths.is_empty() {
        return Err("no .es, .json or .sql files found".to_owned());
    }
    let long = |p: &PathBuf| std::fs::metadata(p).map_or(0, |m| m.len());
    if paths.iter().map(long).sum::<u64>() > MOST {
        return Err(
            "these files are too large to import at once. Import fewer at a time.".to_owned(),
        );
    }
    let spells = Spells::of(view, words, at);
    let names = Names {
        schema,
        spell: &|name| spells.called(name),
    };
    let one = |path: PathBuf| {
        let bytes = std::fs::read(&path).map_err(|e| e.to_string());
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let said = bytes.and_then(|b| read(&names, &name, &b));
        (path, said)
    };
    Ok(paths.into_iter().map(one).collect())
}

/// What `bytes` say, the file called `name`.
///
/// # Errors
/// A file of another sort, or one with nothing in it that can be read.
pub fn read(names: &Names<'_>, name: &str, bytes: &[u8]) -> Result<File, String> {
    let text = text(bytes)?;
    let end = name.rsplit_once('.').map_or("", |(_, e)| e);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    let file = match end.to_ascii_lowercase().as_str() {
        "es" => {
            let read = script::read(names, &text);
            emotes(names.schema, stem, read)?
        }
        "json" => match serde_json::from_str(&text).map_err(|e| format!("not valid JSON: {e}"))? {
            serde_json::Value::Array(sets) => {
                let (sets, remarks) = weenie::emotes(names.schema, &sets)?;
                let read = script::Script {
                    sets,
                    remarks,
                    named: Vec::new(),
                };
                emotes(names.schema, stem, read)?
            }
            said => weenie::read(names.schema, &said)?,
        },
        "sql" => table::read(names.schema, &text)?,
        _ => return Err("not an .es, .json or .sql file".to_owned()),
    };
    if file.things.is_empty() {
        let first = file.remarks.first().map(Remark::say);
        return Err(
            first.unwrap_or_else(|| "the file contains nothing that can be imported".to_owned())
        );
    }
    Ok(file)
}

/// Emotes alone, as the row of the weenie whose number the file's name begins with.
fn emotes(schema: &Schema, stem: &str, read: script::Script) -> Result<File, String> {
    let (emotes, remarks) = (read.sets, read.remarks);
    if emotes.is_empty() {
        let things = Vec::new();
        return Ok(File { things, remarks });
    }
    let mut row = toml::Table::new();
    row.insert("class".into(), T::Integer(1));
    row.insert("emote".into(), T::Array(emotes));
    let row = in_form(schema, &row)?;
    let row = row.into_iter().filter(|(k, _)| k == "emote").collect();
    let digits = stem.trim_start().split(|c: char| !c.is_ascii_digit());
    let class = digits
        .into_iter()
        .next()
        .and_then(|d| d.parse::<u32>().ok());
    Ok(File {
        things: vec![Taken {
            kind: WEENIE.to_owned(),
            item: class.map(|c| format!("{WEENIE} {c}")),
            row,
            named: read.named,
            ..Taken::default()
        }],
        remarks,
    })
}

/// A weenie's row as the server writes one: its values of their types, its names for numbers, and
/// nothing said that is so anyway.
fn in_form(schema: &Schema, row: &toml::Table) -> Result<toml::Table, String> {
    let sql = RowSql::new(schema, WEENIE, None)?;
    sql.to_row(&sql.to_sql(row)?)
}

/// The text of a file: UTF-8, or UTF-16 with its mark, which Windows programs write.
fn text(bytes: &[u8]) -> Result<String, String> {
    let wide = |of: fn([u8; 2]) -> u16| {
        let all: Vec<u16> = bytes[2..].as_chunks().0.iter().map(|b| of(*b)).collect();
        String::from_utf16(&all).map_err(|_| "not a text file".to_owned())
    };
    let text = match bytes {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes)?,
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes)?,
        _ => {
            let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
            let text = String::from_utf8(bytes.to_vec());
            text.map_err(|_| "the text isn't UTF-8. Save the file as UTF-8.".to_owned())?
        }
    };
    if text.contains('\0') {
        return Err("not a text file".to_owned());
    }
    Ok(text)
}

/// `f` as it was written, if it is a number of 32 bits that was made longer: 2.02, not
/// 2.0199999809265137.
#[allow(clippy::cast_possible_truncation, clippy::float_cmp)] // whether nothing is lost is asked
fn short(f: f64) -> f64 {
    let less = f as f32;
    if f64::from(less) == f {
        less.to_string().parse().unwrap_or(f)
    } else {
        f
    }
}
