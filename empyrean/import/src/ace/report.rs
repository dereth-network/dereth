//! What is found of an ACE server, told to the operator and, as JSON, to the program that asked.

use std::fmt::Write as _;

use serde::Serialize;
use serde_json::{json, Value};

/// The report.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    /// ACE's name of the world, when its `Config.js` was given.
    pub world_name: Option<String>,
    /// The port ACE listens on, when its `Config.js` was given.
    pub port: Option<u32>,
    pub counts: Counts,
    pub world: World,
    /// The settings the operator changed. They keep their values.
    pub settings: Vec<Setting>,
    /// The settings nobody changed whose default is another in Empyrean, which they follow.
    pub new_defaults: Vec<Setting>,
    pub stays_behind: StaysBehind,
    /// What needs the operator's yes before anything is made.
    pub needs: Vec<Need>,
    /// What won't work as it should, and didn't in ACE.
    pub warnings: Vec<String>,
    /// What was odd already, and loses nothing.
    pub loose_ends: Vec<String>,
    /// Each record of the world that isn't its release's.
    #[serde(skip)]
    pub changes: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Counts {
    pub accounts: u64,
    pub characters: u64,
    pub items: u64,
    pub houses: u64,
    pub allegiances: u64,
    /// Kept too, but in nobody's list.
    pub deleted_characters: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct World {
    /// The ACE-World release, such as `ACE-World v0.9.296`.
    pub release: Option<String>,
    /// How many of its records the operator changed, added or took away.
    pub changes: Option<u64>,
    /// Why that isn't known, when it isn't.
    pub changes_unknown: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Setting {
    pub name: String,
    pub value: Value,
    /// Empyrean's default.
    pub default: Value,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct StaysBehind {
    /// ACE's mods by name; none when they weren't looked for.
    pub mods: Option<Vec<String>>,
    /// Where they should have been, when that folder couldn't be read.
    pub mods_sought: Option<String>,
    /// Tables that aren't ACE's.
    pub tables: Vec<Table>,
    /// Everything else, a line each.
    pub other: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Table {
    pub name: String,
    pub rows: u64,
}

/// One thing that needs a yes.
#[derive(Debug, Clone, Serialize)]
pub struct Need {
    /// `account-name`, `character-name`, `house`, `no-account`, `left-out`, `cut-short` or
    /// `old-ace`.
    pub kind: &'static str,
    /// What is the matter.
    pub what: String,
    /// What happens to it after the yes.
    pub then: String,
    /// A name that changes: as it was, and as it will be.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is: Option<String>,
    /// Who loses it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
}

impl Need {
    pub fn new(kind: &'static str, what: String, then: String) -> Self {
        Self {
            kind,
            what,
            then,
            was: None,
            is: None,
            who: None,
        }
    }
}

/// `n` things: `1 house`, `2 houses`, and thousands apart.
pub fn many(n: u64, one: &str, more: &str) -> String {
    format!("{} {}", thousands(n), if n == 1 { one } else { more })
}

fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// A value on one line.
fn one_line(v: &Value) -> String {
    match v {
        Value::String(s) => format!("{s:?}"),
        v => v.to_string(),
    }
}

impl Report {
    /// The report as JSON; `text` is all of it, as a file for the operator has it.
    pub fn json(&self, folder: Option<&std::path::Path>) -> Value {
        let mut out = serde_json::to_value(self).expect("a report is JSON");
        out["folder"] = json!(folder.map(|f| f.display().to_string()));
        out["text"] = json!(self.text());
        out
    }

    /// The report for a person.
    pub fn text(&self) -> String {
        let mut o = self.summary();
        if !self.changes.is_empty() {
            let _ = write!(
                o,
                "\nChanges to the world, beside {}\n\n{}",
                self.world.release.as_deref().unwrap_or("its release"),
                self.changes
            );
            if !o.ends_with('\n') {
                o.push('\n');
            }
        }
        o
    }

    /// The report without each change to the world.
    pub fn summary(&self) -> String {
        let mut o = String::new();
        let name = self.world_name.as_deref();
        let _ = match name {
            Some(name) => writeln!(o, "{name:?} from ACE to Empyrean\n"),
            None => writeln!(o, "From ACE to Empyrean\n"),
        };
        let c = &self.counts;
        let _ = writeln!(o, "What moves");
        for line in [
            many(c.accounts, "account", "accounts"),
            many(c.characters, "character", "characters"),
            many(c.items, "item", "items"),
            many(c.houses, "house with an owner", "houses with an owner"),
            many(c.allegiances, "allegiance", "allegiances"),
        ] {
            let _ = writeln!(o, "  {line}");
        }
        if c.deleted_characters > 0 {
            let deleted = many(
                c.deleted_characters,
                "deleted character",
                "deleted characters",
            );
            let _ = writeln!(o, "  {deleted}, kept as they are");
        }

        let w = &self.world;
        let _ = writeln!(o, "\nThe world");
        let release = w.release.as_deref().unwrap_or("A world of its own");
        let _ = match (w.changes, &w.changes_unknown) {
            (Some(0), _) => writeln!(o, "  {release}, as it was published"),
            (Some(n), _) => writeln!(o, "  {release}, with your {}", many(n, "change", "changes")),
            (None, Some(why)) => {
                writeln!(
                    o,
                    "  {release}. Your changes to it move too, but weren't counted: {why}"
                )
            }
            (None, None) => writeln!(o, "  {release}"),
        };

        let _ = writeln!(o, "\nSettings you changed");
        if self.settings.is_empty() {
            let _ = writeln!(o, "  None");
        }
        for s in &self.settings {
            let (v, d) = (one_line(&s.value), one_line(&s.default));
            let _ = writeln!(o, "  {} = {v} (the default is {d})", s.name);
        }
        if !self.new_defaults.is_empty() {
            let _ = writeln!(o, "\nSettings with another default in Empyrean");
            for s in &self.new_defaults {
                let (v, d) = (one_line(&s.value), one_line(&s.default));
                let _ = writeln!(o, "  {} was {v} and is {d} now", s.name);
            }
        }

        let b = &self.stays_behind;
        let _ = writeln!(o, "\nWhat stays behind");
        let _ = match &b.mods {
            None if b.mods_sought.is_some() => writeln!(
                o,
                "  Mods weren't found: {} isn't here. Empyrean can't run ACE's mods",
                b.mods_sought.as_deref().unwrap_or_default()
            ),
            None => writeln!(
                o,
                "  Mods weren't looked for. Empyrean can't run ACE's mods"
            ),
            Some(m) if m.is_empty() => writeln!(o, "  No mods were found"),
            Some(m) => writeln!(
                o,
                "  {}: {}",
                many(m.len() as u64, "mod", "mods"),
                m.join(", ")
            ),
        };
        for t in &b.tables {
            let rows = many(t.rows, "row", "rows");
            let _ = writeln!(o, "  The table {}, which isn't ACE's: {rows}", t.name);
        }
        for line in &b.other {
            let _ = writeln!(o, "  {line}");
        }

        if !self.needs.is_empty() {
            let _ = writeln!(o, "\nWhat needs your yes");
            for n in &self.needs {
                let _ = writeln!(o, "  {}\n    {}", n.what, n.then);
            }
        }
        if !self.warnings.is_empty() {
            let _ = writeln!(o, "\nWarnings");
            for line in &self.warnings {
                let _ = writeln!(o, "  {line}");
            }
        }
        if !self.loose_ends.is_empty() {
            let _ = writeln!(o, "\nLoose ends, which lose nothing");
            for line in &self.loose_ends {
                let _ = writeln!(o, "  {line}");
            }
        }
        o
    }
}
