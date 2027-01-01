//! What a world borrows from another month's data files, as its lockfile keeps it: for each thing
//! that is borrowed, the files its records are read from, which records those are, and their sum.
//!
//! ```toml
//! [borrowed."mypack:guard"]
//! from = "2010-06-shifting-gears"      # where the row says it is from
//! named = [0x02001234, 0x09000123]     # the records the row names
//! commands = "before-2014"             # how that month numbers motions, when it isn't as the last
//! effects = "before-july-2012"         # and its sounds and scripts
//!
//! [[borrowed."mypack:guard".file]]
//! capture = "portal-2010-06-09"        # by its id in the list of captures; or `set`, a whole set of files
//! sha256 = "..."
//! records = [0x01004A10, 0x02001234]   # all that is read from it
//! ```
//!
//! A month is put together from several files, and how may change with a release of the world that
//! tells. So the month alone wouldn't say which record was meant; the files do, and a world that
//! borrows makes the same records wherever those are read. Only a game that says so has this part
//! ([`crate::Dialect::BORROWS`]).

use std::fmt::Write as _;
use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Loc};

/// The name of the lockfile's part.
pub const BORROWED: &str = "borrowed";

/// Where the records of one borrowed thing are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Borrowed {
    /// What its row says it is from.
    pub from: String,
    /// The records its row names, in the row's order.
    pub named: Vec<u32>,
    /// The name of the numbering that files' motions have, when it isn't the last one.
    pub commands: Option<String>,
    /// The name of the numbering its sounds and scripts have, when it isn't the last one.
    pub effects: Option<String>,
    /// The files its records are in.
    pub files: Vec<PinnedFile>,
}

/// A data file, and what is read from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedFile {
    pub source: Source,
    /// The SHA-256 of those records as the file has them, in lowercase hex. It isn't the file's:
    /// each player's own copy of a game's last files is another file with the same records.
    pub sha256: String,
    /// The records, by their numbers in order.
    pub records: Vec<u32>,
}

/// What a data file is called.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// A single file somebody kept, by its id in the list of captures.
    Capture(String),
    /// The portal file of a whole set of files, by the set's id.
    Set(String),
}

impl Source {
    /// Its id, in whichever list it is.
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Capture(id) | Self::Set(id) => id,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    from: String,
    named: Vec<u32>,
    commands: Option<String>,
    effects: Option<String>,
    #[serde(default)]
    file: Vec<FileRow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileRow {
    capture: Option<String>,
    set: Option<String>,
    sha256: String,
    records: Vec<u32>,
}

/// A word, which stands in quotes as it is.
fn plain(s: &str) -> bool {
    !s.is_empty() && !s.contains(['"', '\\']) && !s.chars().any(char::is_control)
}

/// A file's id: it is looked for in a folder of that name, so it leads to no other place.
fn is_id(s: &str) -> bool {
    let of = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    !s.is_empty() && !s.starts_with('.') && s.chars().all(of)
}

impl Borrowed {
    /// Everything that is read, with its file.
    pub fn records(&self) -> impl Iterator<Item = (u32, &PinnedFile)> + '_ {
        let all = self.files.iter();
        all.flat_map(|f| f.records.iter().map(move |id| (*id, f)))
    }

    /// The part `value` of the lockfile `path` that says where `name` is.
    pub(crate) fn read(path: &Path, name: &str, value: toml::Value) -> Result<Self, Error> {
        let at = Loc::new(path, 0);
        let wrong = |why: String| Error::source(&at, format!("{BORROWED} {name:?}: {why}"));
        let row: Row = value.try_into().map_err(|e| wrong(e.to_string()))?;
        let mut files = Vec::new();
        for f in row.file {
            let source = match (f.capture, f.set) {
                (Some(id), None) => Source::Capture(id),
                (None, Some(id)) => Source::Set(id),
                _ => return Err(wrong("a file is a capture or a set".into())),
            };
            let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
            if !is_id(source.id()) || f.sha256.len() != 64 || !f.sha256.bytes().all(hex) {
                let why = format!("{} has no id or no SHA-256 in lowercase hex", source.id());
                return Err(wrong(why));
            }
            files.push(PinnedFile {
                source,
                sha256: f.sha256,
                records: f.records,
            });
        }
        let words = row.commands.iter().chain(&row.effects).chain([&row.from]);
        if !words.into_iter().all(|w| plain(w)) {
            return Err(wrong("from, commands or effects is no name".into()));
        }
        let out = Self {
            from: row.from,
            named: row.named,
            commands: row.commands,
            effects: row.effects,
            files,
        };
        let mut seen = std::collections::BTreeSet::new();
        if let Some((twice, _)) = out.records().find(|(id, _)| !seen.insert(*id)) {
            return Err(wrong(format!("{twice:#010X} is read from two files")));
        }
        Ok(out)
    }

    /// What a lockfile says of `name`, which this is, as TOML.
    #[must_use]
    pub fn part(&self, name: &str) -> String {
        let mut out = String::new();
        self.write(name, &mut out);
        out
    }

    /// Reads what [`Self::part`] says of `name`, from anywhere but a lockfile.
    ///
    /// # Errors
    /// What no lockfile may say.
    pub fn of_value(name: &str, value: toml::Value) -> Result<Self, String> {
        Self::read(Path::new("world.lock"), name, value).map_err(|e| match e {
            Error::Source { why, .. } => why,
            other => other.to_string(),
        })
    }

    pub(crate) fn write(&self, name: &str, out: &mut String) {
        let name = toml::Value::from(name);
        let _ = write!(
            out,
            "\n[{BORROWED}.{name}]\nfrom = \"{}\"\nnamed = {}\n",
            self.from,
            numbers(&self.named)
        );
        if let Some(c) = &self.commands {
            let _ = writeln!(out, "commands = \"{c}\"");
        }
        if let Some(e) = &self.effects {
            let _ = writeln!(out, "effects = \"{e}\"");
        }
        for f in &self.files {
            let (kind, id) = match &f.source {
                Source::Capture(id) => ("capture", id),
                Source::Set(id) => ("set", id),
            };
            let _ = write!(
                out,
                "\n[[{BORROWED}.{name}.file]]\n{kind} = \"{id}\"\nsha256 = \"{}\"\nrecords = {}\n",
                f.sha256,
                numbers(&f.records)
            );
        }
    }
}

/// Records as a list, eight to a line where there are more.
fn numbers(ids: &[u32]) -> String {
    const LINE: usize = 8;
    let line = |ids: &[u32]| {
        let all: Vec<String> = ids.iter().map(|id| format!("0x{id:08X}")).collect();
        all.join(", ")
    };
    if ids.len() <= LINE {
        return format!("[{}]", line(ids));
    }
    let lines = ids.chunks(LINE).map(|l| format!("  {},\n", line(l)));
    format!("[\n{}]", lines.collect::<String>())
}
