//! What a file people share says of things, once it was read, and the change it makes in a month
//! ([`does`]). What the file says that can't be read is told line by line beside it, and never
//! guessed.

use std::collections::BTreeMap;

use crate::draft::View;
use crate::rows;
use crate::run::Read as _;
use crate::tell::{a_or_an, number};
use crate::work::{Turn, What};

/// A line of a file that a person is told of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remark {
    /// The line, counted from one; 0 where the file's lines say nothing to a person.
    pub line: usize,
    /// What it is about, as the file has it.
    pub what: String,
    pub why: String,
    /// It wasn't taken; otherwise it was, and is to be looked at.
    pub left: bool,
}

impl Remark {
    #[must_use]
    pub fn left(line: usize, what: impl Into<String>, why: impl Into<String>) -> Self {
        let (what, why, left) = (what.into(), why.into(), true);
        Self {
            line,
            what,
            why,
            left,
        }
    }

    #[must_use]
    pub fn look(line: usize, what: impl Into<String>, why: impl Into<String>) -> Self {
        let left = false;
        Self {
            left,
            ..Self::left(line, what, why)
        }
    }

    /// It in one line: `line 12, Tell: why`.
    #[must_use]
    pub fn say(&self) -> String {
        let at = match self.line {
            0 => String::new(),
            n => format!("line {n}, "),
        };
        format!("{at}{}: {}", self.what, self.why)
    }
}

/// One thing a file says something of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taken {
    /// Its kind of row.
    pub kind: String,
    /// The thing; `None` where the file doesn't say which.
    pub item: Option<String>,
    /// What it says of the thing, as a row does.
    pub row: toml::Table,
    /// It says all there is of the thing: what it leaves out, the thing hasn't got. Otherwise only
    /// the fields it has are said.
    pub whole: bool,
    /// The fields the file's form has no place for: a thing that is there keeps them, and a new one
    /// has this in them.
    pub unsaid: BTreeMap<String, Option<toml::Value>>,
    /// Names in it that whoever read it gave: they are others where the thing has them already.
    pub named: Vec<String>,
}

/// All that was read of a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub things: Vec<Taken>,
    pub remarks: Vec<Remark>,
}

/// The change that makes `taken` so in the month at `at`, of the thing it names or else of `into`;
/// `None` when all of it is so already. With `after`, a list that a file has without saying all of its
/// thing goes after what is in that; otherwise in its place.
///
/// # Errors
/// No thing is named, or one the world hasn't got then of which it doesn't say all.
pub fn does(
    view: &View<'_>,
    at: usize,
    taken: &Taken,
    into: Option<&str>,
    after: bool,
) -> Result<Option<What>, String> {
    let schema = &view.annals.schema;
    let kind = schema.kind(&taken.kind);
    let kind = kind.ok_or_else(|| format!("this world has no content of kind {}", taken.kind))?;
    let item = taken.item.as_deref().or(into);
    let item = item
        .ok_or("nothing is selected to import it into")?
        .to_owned();
    let mut now = rows::fields(schema, &taken.kind, &taken.row);
    // When it was written is the world's own to say.
    now.retain(|f, _| !schema.is_stamp(kind, f));
    let state = view.item(&item).map(|i| (i, view.state(i, at)));
    let Some((of, state)) = state.filter(|(_, s)| s.present) else {
        if !taken.whole {
            return Err(format!("{item} doesn't exist in this month"));
        }
        let unsaid = taken.unsaid.iter();
        now.extend(unsaid.filter_map(|(f, v)| Some((f.clone(), v.clone()?))));
        let fields = now.into_iter().map(|(f, v)| turn(f, None, Some(v)));
        let fields = fields.collect();
        return Ok(Some(What::Make {
            item,
            like: None,
            fields,
        }));
    };
    if view.kind_of(of) != kind {
        return Err(format!("{item} isn't {}", a_or_an(&taken.kind)));
    }
    let was = state.fields.iter();
    let was = was.map(|s| (view.name(s.name).to_owned(), view.value(s.value).to_toml()));
    let was: BTreeMap<String, toml::Value> =
        was.filter(|(f, _)| !schema.is_stamp(kind, f)).collect();
    if after && !taken.whole {
        for (f, v) in &mut now {
            if let (toml::Value::Array(v), Some(toml::Value::Array(first))) = (v, was.get(f)) {
                for name in &taken.named {
                    let others = |n: &String| !first.iter().any(|v| has(v, n));
                    let mut all = (1..).map(|n| match n {
                        1 => name.clone(),
                        n => format!("{name}~{n}"),
                    });
                    if let Some(new) = all.find(others).filter(|n| n != name) {
                        v.iter_mut().for_each(|v| call(v, name, &new));
                    }
                }
                v.splice(0..0, first.iter().cloned());
            }
        }
    }
    let mut fields = Vec::new();
    for (f, w) in &was {
        if taken.whole && !now.contains_key(f) && !taken.unsaid.contains_key(f) {
            fields.push(turn(f.clone(), Some(w.clone()), None));
        }
    }
    for (f, v) in now {
        let w = was.get(&f);
        if !crate::work::alike(w, Some(&v)) {
            fields.push(turn(f, w.cloned(), Some(v)));
        }
    }
    Ok((!fields.is_empty()).then_some(What::Set { item, fields }))
}

/// Whether `v` has the text `name` anywhere in it.
fn has(v: &toml::Value, name: &str) -> bool {
    match v {
        toml::Value::String(s) => s.eq_ignore_ascii_case(name),
        toml::Value::Array(a) => a.iter().any(|v| has(v, name)),
        toml::Value::Table(t) => t.iter().any(|(_, v)| has(v, name)),
        _ => false,
    }
}

/// Every text in `v` that is `name` made `new`.
fn call(v: &mut toml::Value, name: &str, new: &str) {
    match v {
        toml::Value::String(s) if s == name => new.clone_into(s),
        toml::Value::Array(a) => a.iter_mut().for_each(|v| call(v, name, new)),
        toml::Value::Table(t) => t.iter_mut().for_each(|(_, v)| call(v, name, new)),
        _ => {}
    }
}

fn turn(field: String, was: Option<toml::Value>, now: Option<toml::Value>) -> Turn {
    Turn {
        field,
        was,
        now,
        since: None,
    }
}

/// What becomes of one thing a file says something of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Becomes {
    /// It is new in the world.
    New,
    /// It is there, and so many of its fields change.
    Changes(usize),
    /// It is so already.
    Same,
    /// It can't be taken, and why.
    Not(String),
}

impl Becomes {
    /// It in a few words: `3 fields change`.
    #[must_use]
    pub fn say(&self) -> String {
        match self {
            Self::New => "new".to_owned(),
            Self::Changes(1) => "1 field changed".to_owned(),
            Self::Changes(n) => format!("{} fields changed", number(*n)),
            Self::Same => "no changes".to_owned(),
            Self::Not(why) => format!("can't be imported: {why}"),
        }
    }
}

/// One thing of a file, and what becomes of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct One {
    /// The file it is from, by its place among those given.
    pub file: usize,
    /// The thing; empty where none is named.
    pub item: String,
    pub becomes: Becomes,
}

/// What `files` do together in the month at `at`, as one change, and what becomes of each thing in
/// them. What a file says of no thing it names goes to `into`; `after` is as in [`does`].
#[must_use]
pub fn all(
    view: &View<'_>,
    at: usize,
    files: &[&File],
    into: Option<&str>,
    after: bool,
) -> (Option<What>, Vec<One>) {
    let (mut acts, mut out) = (Vec::new(), Vec::<One>::new());
    for (n, file) in files.iter().enumerate() {
        for t in &file.things {
            let item = t.item.as_deref().or(into).unwrap_or_default().to_owned();
            let is = |o: &&One| o.item == item && !matches!(o.becomes, Becomes::Not(_));
            let twice = out.iter().find(is).filter(|_| !item.is_empty());
            let becomes = match twice {
                Some(_) => Becomes::Not("another of these files changes it too".to_owned()),
                None => match does(view, at, t, into, after) {
                    Ok(Some(what)) => {
                        let is = match &what {
                            What::Set { fields, .. } => Becomes::Changes(fields.len()),
                            _ => Becomes::New,
                        };
                        acts.push(what);
                        is
                    }
                    Ok(None) => Becomes::Same,
                    Err(why) => Becomes::Not(why),
                },
            };
            out.push(One {
                file: n,
                item,
                becomes,
            });
        }
    }
    let what = match acts.len() {
        0 => None,
        1 => acts.pop(),
        _ => Some(What::Several(acts)),
    };
    (what, out)
}
