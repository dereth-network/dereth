//! A person's changes as one file to send: what they did and why, to which world, what came of it,
//! who did it and on what terms.
//!
//! The file is a zip of one text, `change.toml`, and of the pictures and models the change adds, each
//! in `art/` under its SHA-256. Whoever gets it does its acts again over the
//! world as it is by then ([`Change::over`]), so nothing in it has to fit a file or a line of the
//! repository; what came of them for the sender is in it too ([`Came`]), so that a difference is
//! seen and never taken for granted, and so that a program that knows none of this can read what
//! changed.
//!
//! It comes from strangers: it is data, never a program, and reading it stops at limits
//! ([`crate::parcel`]), as doing it does ([`Change::over`]).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rayon::prelude::*;

use crate::brought::{Place, Says, Store};
use crate::carried::Carried;
use crate::draft::View;
use crate::lists::{difference, entries};
use crate::ops::{Outlook, Until};
use crate::outcome::Outcome;
use crate::parcel;
use crate::patterns::Changed;
use crate::renumbered::{all_own, Moves};
use crate::reply::Reply;
use crate::repository::Home;
use crate::rule::letters;
use crate::run::{Read, State};
use crate::stood::Stood;
use crate::store::{layer_place, Annals, ItemId, NameId, ValueId};
use crate::tell::number;
use crate::value::{encode, Val};
use crate::words::Words;
use crate::work::{acts_of, Act, Moved, What, Work, FORMAT};

/// The file's one text.
const TEXT: &str = "change.toml";

/// A change of more things than this isn't read, nor done.
const MOST: usize = 200_000;

/// Nor is one of more acts than this, or of more rules, each of which asks the whole world.
const ACTS: usize = 20_000;
const RULES: usize = 300;

/// Nor one with a rule of more text than this, or with a longer list: each is gone through for every
/// thing the rule is about.
const RULE_TEXT: usize = 1_000_000;
const RULE_LIST: usize = 5_000;

/// The longest title or name, reason and link of one, in letters, and how many links a reason has.
const TITLE: usize = 300;
const REASON: usize = 20_000;
const LINK: usize = 2_000;
const LINKS: usize = 50;
/// How many questions it answers.
const REPLIES: usize = 2_000;

/// Who and what a change is of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    /// Its own name, given with the first act and kept.
    pub id: String,
    /// Goes up each time it is sent.
    pub revision: u32,
    pub title: String,
    /// The program that made it.
    pub made_with: String,
    /// The world it was done to, by its key, and which state of it: a release's version, a commit.
    pub world: String,
    pub release: String,
    pub commit: String,
    /// How the person wants to be named; and their account, a claim until that account sends it.
    pub credit: String,
    pub account: String,
    pub terms: Option<Terms>,
    /// What the person says to what was asked of it when it was sent before.
    pub replies: Vec<Reply>,
}

impl About {
    /// It as it goes out from the world `home` is of, once more than before.
    #[must_use]
    pub fn sent(&self, home: &Home) -> Self {
        Self {
            id: if self.id.is_empty() {
                new_id()
            } else {
                self.id.clone()
            },
            revision: self.revision.saturating_add(1),
            made_with: format!("Lyceum {}", env!("CARGO_PKG_VERSION")),
            world: home.key.clone(),
            commit: home.commit.clone().unwrap_or_default(),
            ..self.clone()
        }
    }

    /// What its file is called: its title in plain letters, and which revision it is.
    #[must_use]
    pub fn file_name(&self) -> String {
        format!("{}.world-change.zip", self.file_stem())
    }

    /// What a file about it is called, before what kind of file it is.
    pub(crate) fn file_stem(&self) -> String {
        const LETTERS: usize = 60;
        let plain = |text: &str| {
            let letter = |c: char| match c.to_ascii_lowercase() {
                c if c.is_ascii_alphanumeric() => c,
                _ => '-',
            };
            let plain: String = text.chars().map(letter).collect();
            let mut name = String::new();
            for word in plain.split('-').filter(|w| !w.is_empty()) {
                if name.len() + word.len() > LETTERS {
                    break;
                }
                if !name.is_empty() {
                    name.push('-');
                }
                name.push_str(word);
            }
            name
        };
        // What stands in a word is no end of it: `The bow's string`.
        let mut names = [self.title.replace(['\'', '’'], ""), self.id.clone()].into_iter();
        let mut name = names.by_ref().map(|t| plain(&t)).find(|n| !n.is_empty());
        let mut name = name.take().unwrap_or_else(|| "change".to_owned());
        if self.revision > 1 {
            name.push_str(&format!("-{}", self.revision));
        }
        name
    }
}

/// What the person agreed to.
#[derive(Clone, Debug, PartialEq)]
pub struct Terms {
    /// The license, by its short name.
    pub license: String,
    /// The sentence they were shown.
    pub text: String,
    /// The day, `YYYY-MM-DD`.
    pub agreed: String,
}

impl Terms {
    /// What whoever hands in a change of the world `home` is of agrees to, by the day that is
    /// today.
    #[must_use]
    pub fn of(home: &Home) -> Self {
        let license = home.license.as_ref();
        Self {
            license: license.map_or_else(String::new, |l| l.id.clone()),
            text: match license {
                Some(l) => format!(
                    "I have the right to contribute these changes, and I license them under this \
                     world's license, {}.",
                    l.name
                ),
                None => "I have the right to contribute these changes to this world.".to_owned(),
            },
            agreed: today(),
        }
    }
}

/// The day, `YYYY-MM-DD`, where the sun is over Greenwich.
fn today() -> String {
    day(std::time::SystemTime::now())
}

/// The day it was at `when`, in the same way.
#[must_use]
pub fn day(when: std::time::SystemTime) -> String {
    let since = when.duration_since(std::time::UNIX_EPOCH);
    let days = since.map_or(0, |d| d.as_secs() / 86_400);
    let (year, month, day) = date(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The year, the month and the day that is so many `days` after the first of 1970.
const fn date(days: u64) -> (u64, u64, u64) {
    // Counted from a first of March, a leap day is the last of its year; four hundred years are
    // always as long.
    let days = days + 719_468;
    let (ages, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let after = month >= 10;
    let month = if after { month - 9 } else { month + 3 };
    (ages * 400 + year + after as u64, month, day)
}

/// What came of a change for one thing at one layer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Came {
    pub item: String,
    pub month: String,
    /// What a person calls it; never read back.
    pub name: String,
    /// The act that did it, by its place.
    pub act: Option<usize>,
    /// The act that did what is said of a field, where that is another.
    pub by: BTreeMap<String, usize>,
    /// Whether it is there before and after.
    pub there: (bool, bool),
    /// The fields that read otherwise, as they were and as they are; all of a new thing's, and of
    /// one taken out.
    pub was: toml::Table,
    pub now: toml::Table,
    /// Entries put into lists, and taken out of them.
    pub put: toml::Table,
    pub took: toml::Table,
    /// Later layers that had the old value again and have the new one now.
    pub kept: Vec<String>,
    /// The layer that says something else, and whether it is the world on file there that does;
    /// `None`: it holds to the end.
    pub until: Option<(String, bool)>,
}

impl Came {
    /// Whether the world of `annals` says by itself what this says came of the thing.
    pub(crate) fn landed(&self, annals: &Annals) -> bool {
        self.stands(annals, annals.item(&self.item))
    }

    /// Whether `item`, the thing it is of, stands in the world of `read` as this says it came out.
    fn stands<R: Read>(&self, read: &R, item: Option<ItemId>) -> bool {
        let Some(at) = read.annals().layer(&self.month) else {
            return false;
        };
        let Some(item) = item else {
            return !self.there.1;
        };
        let state = read.state(item, at);
        if !state.present || !self.there.1 {
            return state.present == self.there.1;
        }
        let mut fields = self.fields(read, read.kind_of(item));
        fields.all(|f| self.reads(read, &state, f))
    }

    /// The act that did what it says of `field`.
    pub(crate) fn behind(&self, field: &str) -> Option<usize> {
        self.by.get(field).copied().or(self.act)
    }

    /// Whether it says anything of any field.
    pub(crate) fn says_any(&self) -> bool {
        let mut all = [&self.now, &self.was, &self.put, &self.took].into_iter();
        all.any(|t| !t.is_empty())
    }

    /// Says nothing any more of the fields that `keep` doesn't want.
    pub(crate) fn keep(&mut self, keep: impl Fn(&Self, &str) -> bool) {
        let tables = [&self.now, &self.was, &self.put, &self.took];
        let all: BTreeSet<&String> = tables.into_iter().flat_map(toml::Table::keys).collect();
        let gone: Vec<String> = all
            .into_iter()
            .filter(|f| !keep(self, f))
            .cloned()
            .collect();
        for f in &gone {
            for t in [&mut self.now, &mut self.was, &mut self.put, &mut self.took] {
                t.remove(f);
            }
        }
    }

    /// Whether a thing that reads as it says of `field` must be one it was done to: not when the
    /// entries of a list only changed places, for they are there either way.
    pub(crate) fn tells_of(&self, field: &str) -> bool {
        let list = |t: &toml::Table| t.get(field).and_then(toml::Value::as_array).cloned();
        match (list(&self.put), list(&self.took)) {
            (Some(put), Some(took)) => {
                put.iter().any(|e| !took.contains(e)) || took.iter().any(|e| !put.contains(e))
            }
            _ => self.says(field),
        }
    }

    /// Whether it says anything of `field`.
    pub(crate) fn says(&self, field: &str) -> bool {
        let mut all = [&self.now, &self.was, &self.put, &self.took].into_iter();
        all.any(|t| t.contains_key(field))
    }

    /// The fields of a thing of the kind `kind` it says something of. When a row was written is
    /// nothing about the thing.
    pub(crate) fn fields<'a, R: Read>(
        &'a self,
        read: &'a R,
        kind: u8,
    ) -> impl Iterator<Item = &'a str> {
        let schema = &read.annals().schema;
        let all = [&self.now, &self.was, &self.put, &self.took].into_iter();
        let all: BTreeSet<&str> = all.flat_map(|t| t.keys().map(String::as_str)).collect();
        all.into_iter().filter(move |f| !schema.is_stamp(kind, f))
    }

    /// Whether `field`, of which it says something, reads as this says it came out, of the thing
    /// that is as `state` has it in the world of `read`.
    pub(crate) fn reads<R: Read>(&self, read: &R, state: &State, field: &str) -> bool {
        let value = || Some(read.value(state.get(read.find_name(field)?)?.value));
        let kept = |v: &toml::Value| {
            let mut out = Vec::new();
            encode(v, &mut out);
            out
        };
        if let Some(now) = self.now.get(field) {
            let now = kept(now);
            return value().is_some_and(|v| Val::read(&now).same(v));
        }
        if self.was.contains_key(field) {
            return value().is_none();
        }
        let there = value().map(entries).unwrap_or_default();
        let has = |e: &toml::Value| {
            let e = kept(e);
            there.iter().any(|h| Val::read(&e).same(Val::read(h)))
        };
        let list = |t: &'_ toml::Table| -> Vec<toml::Value> {
            let list = t.get(field).and_then(toml::Value::as_array);
            list.cloned().unwrap_or_default()
        };
        let (put, took) = (list(&self.put), list(&self.took));
        // What only moved in its list was taken out of it and put into it.
        put.iter().all(has) && took.iter().all(|e| put.contains(e) || !has(e))
    }
}

/// A change, as its file says it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    pub about: About,
    /// The acts, as [`Work::table`] says them.
    pub work: toml::Table,
    pub came: Vec<Came>,
    /// What one of its acts made of a thing where a later one made something else of that: whoever
    /// takes the one and leaves the other has it so. What was as before the change is no part of it.
    pub passed: Vec<Came>,
    /// The pictures and models its acts add, when it is one that is sent: what is kept as text
    /// alone ([`Change::text`]) has them beside it ([`crate::brought::Store`]).
    pub carried: Carried,
}

/// Something that came out otherwise here than it did for the sender. What the world says by itself
/// by now is nothing of that.
#[derive(Clone, Debug, PartialEq)]
pub struct Otherwise {
    pub item: String,
    pub month: String,
    pub theirs: Option<Came>,
    pub here: Option<Came>,
}

/// A change done again over another state of the world.
#[derive(Clone, Debug, Default)]
pub struct Over {
    pub work: Work,
    /// The fields someone else has changed since.
    pub moved: Vec<Moved>,
    pub otherwise: Vec<Otherwise>,
}

impl Change {
    /// The change `work` makes of the world of `annals`. It is by whomever `about` credits, and
    /// names nobody else.
    #[must_use]
    pub fn of(annals: &Annals, work: &Work, about: About) -> Self {
        let mut table = work.table();
        if about.credit.is_empty() {
            table.remove("by");
        } else {
            table.insert("by".into(), about.credit.as_str().into());
        }
        let mut came = came(annals, work);
        let stood = Stood::of(annals, work);
        stood.tell(&work.over(annals), &mut came);
        Self {
            about,
            work: table,
            came,
            passed: stood.passed,
            carried: Carried::default(),
        }
    }

    /// It with the pictures and models its acts add, whose bytes are in `store`.
    ///
    /// # Errors
    /// One that isn't there.
    pub fn with_art(mut self, store: &Store) -> Result<Self, String> {
        self.carried = Carried::of(&self.each(), store)?;
        Ok(self)
    }

    /// It with the numbers of the records it adds as they are, or can be, in the world of `annals`:
    /// somebody may have added others there.
    fn numbered<'a>(&'a self, annals: &Annals) -> Cow<'a, Self> {
        let moves = Moves::of(annals, &self.work);
        if moves.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut out = self.clone();
        moves.put(&mut out.work);
        for c in out.came.iter_mut().chain(&mut out.passed) {
            [&mut c.was, &mut c.now, &mut c.put, &mut c.took]
                .into_iter()
                .for_each(|t| moves.put(t));
        }
        Cow::Owned(out)
    }

    /// It as someone sent it: whatever it says of who has looked at it already isn't theirs to say.
    #[must_use]
    pub fn as_sent(mut self) -> Self {
        self.work.remove("received");
        self.work.remove("reply");
        if let Some(toml::Value::Array(acts)) = self.work.get_mut("act") {
            let acts = acts.iter_mut().filter_map(toml::Value::as_table_mut);
            acts.for_each(|a| drop(a.remove("verdict")));
        }
        self
    }

    /// Its acts, up to one that can't be read, with what was said of each.
    #[must_use]
    pub fn each(&self) -> Vec<Act> {
        acts_of(&self.work)
    }

    /// How many of its acts it says itself are left or asked about, in all or in part.
    #[must_use]
    pub fn judged(&self) -> usize {
        let not_taken =
            |v: &toml::Value| v.get("say").and_then(toml::Value::as_str) != Some("taken");
        let judged = |a: &&toml::Value| {
            let all = a.get("verdict").and_then(toml::Value::as_array);
            all.is_some_and(|all| all.iter().any(not_taken))
        };
        let acts = self.work.get("act").and_then(toml::Value::as_array);
        acts.into_iter().flatten().filter(judged).count()
    }

    /// Whether it is the piece of work that `came`, which someone sent, became for whoever keeps
    /// the world.
    #[must_use]
    pub fn is_of(&self, came: &Self) -> bool {
        let received = self.work.get("received").and_then(toml::Value::as_integer);
        let received = received.and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
        let about = |c: &Self| (c.about.id.clone(), c.about.revision);
        received > 0 && received == came.acts() && about(self) == about(came)
    }

    /// It as a piece of work of whoever keeps the world, who hasn't said anything of it yet
    /// ([`Work::receive`]).
    #[must_use]
    pub fn received(self) -> Self {
        let mut out = self.as_sent();
        let n = i64::try_from(out.acts()).unwrap_or(i64::MAX);
        out.work.insert("received".into(), n.into());
        out.came.clear();
        out.passed.clear();
        out
    }

    /// How many acts it has.
    #[must_use]
    pub fn acts(&self) -> usize {
        let acts = self.work.get("act").and_then(toml::Value::as_array);
        acts.map_or(0, Vec::len)
    }

    /// What came of it, held against the world of `annals`.
    #[must_use]
    pub fn outcome(&self, annals: &Annals) -> Outcome {
        let own = self.numbered(annals).into_owned();
        Outcome::of(annals, own.came, own.passed)
    }

    /// The change done over the world of `annals`, and what is otherwise there.
    ///
    /// # Errors
    /// Acts that don't read, or that change more here than anyone looks at.
    pub fn over(&self, annals: &Annals) -> Result<Over, String> {
        self.over_all(annals, &Arc::new(self.outcome(annals)))
    }

    /// [`Change::over`], when it is known what of what `came` of it the world has already.
    ///
    /// # Errors
    /// As [`Change::over`].
    pub fn over_all(&self, annals: &Annals, outcome: &Arc<Outcome>) -> Result<Over, String> {
        let sent = (outcome, self.acts());
        let own = self.numbered(annals);
        let (work, moved) = Work::within(annals, &own.work, sent, MOST)?;
        let key = |c: &Came| (c.item.clone(), c.month.clone());
        let mut here: BTreeMap<_, Came> = came(annals, &work)
            .into_iter()
            .map(|c| (key(&c), c))
            .collect();
        let view = work.over(annals);
        let mut otherwise = Vec::new();
        for theirs in &own.came {
            let mine = here.remove(&key(theirs));
            let same = mine.as_ref().is_some_and(|m| {
                m.there.1 == theirs.there.1
                    && alike(&m.now, &theirs.now)
                    && alike(&m.put, &theirs.put)
                    && alike(&m.took, &theirs.took)
            });
            if !same && !theirs.stands(&view, view.item(&theirs.item)) {
                otherwise.push(Otherwise {
                    item: theirs.item.clone(),
                    month: theirs.month.clone(),
                    theirs: Some(theirs.clone()),
                    here: mine,
                });
            }
        }
        otherwise.extend(here.into_values().map(|c| Otherwise {
            item: c.item.clone(),
            month: c.month.clone(),
            theirs: None,
            here: Some(c),
        }));
        Ok(Over {
            work,
            moved,
            otherwise,
        })
    }

    /// How many of the things that came of the change, and of the files it changes, the world of
    /// `annals` says by itself, and how many there are: as many when it was taken in.
    #[must_use]
    pub fn landed(&self, annals: &Annals) -> (usize, usize) {
        let own = self.numbered(annals);
        let landed = own.came.par_iter().filter(|c| c.landed(annals)).count();
        let none = Work::default();
        let view = none.over(annals);
        let files = files_after(&own.each());
        let is = |((month, path), says): &((String, String), Option<Says>)| {
            let place = annals.layer(month).and_then(|at| {
                Some(Place {
                    layer: layer_place(at),
                    pack: view.last_home(at)?,
                    path: path.clone(),
                })
            });
            place.is_some_and(|p| view.brought(&p).is_ok_and(|has| has == *says))
        };
        let of = own.came.len() + files.len();
        (landed + files.iter().filter(|f| is(f)).count(), of)
    }

    // ---- the file --------------------------------------------------------------------------------

    /// The change as its text.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = toml::Table::new();
        let a = &self.about;
        // It is as new as the work in it.
        let format = self.work.get("format").and_then(toml::Value::as_integer);
        out.insert("format".into(), format.unwrap_or(1).into());
        text_to(&mut out, "id", &a.id);
        out.insert("revision".into(), toml::Value::Integer(a.revision.into()));
        text_to(&mut out, "title", &a.title);
        text_to(&mut out, "made_with", &a.made_with);
        let mut table = |name: &str, fields: &[(&str, &String)]| {
            let mut t = toml::Table::new();
            for (k, v) in fields {
                text_to(&mut t, k, v);
            }
            if !t.is_empty() {
                out.insert(name.into(), t.into());
            }
        };
        table(
            "world",
            &[
                ("key", &a.world),
                ("release", &a.release),
                ("commit", &a.commit),
            ],
        );
        table("credit", &[("name", &a.credit), ("account", &a.account)]);
        if let Some(t) = &a.terms {
            table(
                "license",
                &[("id", &t.license), ("text", &t.text), ("agreed", &t.agreed)],
            );
        }
        if !a.replies.is_empty() {
            let all = a.replies.iter().map(|r| r.table().into()).collect();
            out.insert("reply".into(), toml::Value::Array(all));
        }
        out.insert("work".into(), self.work.clone().into());
        for (name, all) in [("came", &self.came), ("passed", &self.passed)] {
            if !all.is_empty() {
                let all = all.iter().map(|c| came_to(c).into()).collect();
                out.insert(name.into(), toml::Value::Array(all));
            }
        }
        out.to_string()
    }

    /// The change `text` is, or the one a piece of work ([`Work::text`]) would be: one's own, taken
    /// at its word.
    ///
    /// # Errors
    /// Text that isn't a change, or one of a newer kind.
    pub fn of_text(text: &str) -> Result<Self, String> {
        let t = parcel::table(text)?;
        // A piece of work kept by itself is a change nobody has sent yet.
        if t.contains_key("act") {
            return Ok(Self {
                work: t,
                ..Self::default()
            });
        }
        match t.get("format").and_then(toml::Value::as_integer) {
            Some(1..=FORMAT) => {}
            Some(n) if n > FORMAT => {
                return Err("it was made by a newer version of Lyceum".to_owned())
            }
            _ => return Err("it isn't a change file".to_owned()),
        }
        let none = toml::Table::new();
        let table = |k: &str| t.get(k).and_then(toml::Value::as_table).unwrap_or(&none);
        let (world, credit) = (table("world"), table("credit"));
        let replies = t.get("reply").and_then(toml::Value::as_array);
        let replies = replies.into_iter().flatten();
        let about = About {
            id: text_of(&t, "id"),
            revision: t
                .get("revision")
                .and_then(toml::Value::as_integer)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0),
            title: text_of(&t, "title"),
            made_with: text_of(&t, "made_with"),
            world: text_of(world, "key"),
            release: text_of(world, "release"),
            commit: text_of(world, "commit"),
            credit: text_of(credit, "name"),
            account: text_of(credit, "account"),
            terms: t
                .get("license")
                .and_then(toml::Value::as_table)
                .map(|l| Terms {
                    license: text_of(l, "id"),
                    text: text_of(l, "text"),
                    agreed: text_of(l, "agreed"),
                }),
            replies: replies.filter_map(|r| Reply::read(r.as_table()?)).collect(),
        };
        let came = |k: &str| {
            let all = t.get(k).and_then(toml::Value::as_array);
            let all = all.map_or(&[][..], Vec::as_slice).iter();
            all.filter_map(toml::Value::as_table)
                .map(read_came)
                .collect()
        };
        Ok(Self {
            about,
            work: table("work").clone(),
            came: came("came"),
            passed: came("passed"),
            carried: Carried::default(),
        })
    }

    /// Whether it is within what is read of a stranger's.
    ///
    /// # Errors
    /// What isn't, as a sentence.
    fn bounded(&self) -> Result<(), String> {
        let within = |what: &str, text: &str, most: usize| {
            if text.chars().nth(most).is_some() {
                let most = number(most);
                return Err(format!("{what} is longer than {most} characters"));
            }
            Ok(())
        };
        if self.came.len().max(self.passed.len()) > MOST {
            return Err(format!("it changes more than {} entries", number(MOST)));
        }
        all_own(&self.each())?;
        let a = &self.about;
        for (what, text) in [
            ("its ID", &a.id),
            ("its name", &a.title),
            ("the name of the program that made it", &a.made_with),
            ("its world's name", &a.world),
            ("the name of the release it's based on", &a.release),
            ("the ID of the commit it's based on", &a.commit),
            ("its author's name", &a.credit),
            ("the author's account name", &a.account),
        ] {
            within(what, text, TITLE)?;
        }
        if let Some(t) = &a.terms {
            within("the text of its contribution terms", &t.text, REASON)?;
        }
        if a.replies.len() > REPLIES {
            let most = number(REPLIES);
            return Err(format!("it answers more than {most} questions"));
        }
        for r in &a.replies {
            within("a question in it", &r.asked, REASON)?;
            within("an answer in it", &r.text, REASON)?;
        }
        let because = |of: &str, t: &toml::Table| {
            within(&format!("the name of {of}"), &text_of(t, "title"), TITLE)?;
            within(&format!("the reason for {of}"), &text_of(t, "why"), REASON)?;
            let links = t.get("links").and_then(toml::Value::as_array);
            let links = links.map_or(&[][..], Vec::as_slice);
            if links.len() > LINKS {
                return Err(format!("{of} has more than {LINKS} links"));
            }
            let mut links = links.iter().filter_map(toml::Value::as_str);
            links.try_for_each(|l| within(&format!("a link in {of}"), l, LINK))
        };
        because("the change set", &self.work)?;
        let acts = self.work.get("act").and_then(toml::Value::as_array);
        let acts = acts.map_or(&[][..], Vec::as_slice);
        if acts.len() > ACTS {
            return Err(format!("it contains more than {} changes", number(ACTS)));
        }
        let mut rules = 0;
        for (n, act) in acts.iter().enumerate() {
            if let Some(t) = act.as_table() {
                because(&format!("change {}", n + 1), t)?;
                rules += rules_in(t);
            }
        }
        let large = |act: &toml::Value| act.as_table().is_some_and(has_large_rule);
        if acts.iter().any(large) {
            return Err(format!(
                "a bulk edit in it has more than {} letters or {} values to replace",
                number(RULE_TEXT),
                number(RULE_LIST)
            ));
        }
        if rules > RULES {
            return Err(format!("it has more than {RULES} bulk edits"));
        }
        Ok(())
    }

    /// The file to send.
    ///
    /// # Errors
    /// One so large that nobody would read it ([`Change::read`]), or without a picture or a model it
    /// adds ([`Change::with_art`]).
    pub fn file(&self) -> Result<Vec<u8>, String> {
        self.bounded()?;
        self.carried.has_all(&self.each())?;
        parcel::pack(&[(TEXT, &self.text())], self.carried.files())
    }

    /// The change the file `bytes` holds, whoever it is from: a zip of one, or its text alone, which
    /// has no pictures with it. Its titles and names are one line each, and nothing of its words is
    /// hidden.
    ///
    /// # Errors
    /// What isn't one, or is past the limits.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let mut out = Self::of_text(&parcel::unpack(bytes, TEXT)?)?;
        out.clean();
        out.bounded()?;
        if parcel::is_zip(bytes) {
            out.carried = Carried::sent(&out.each(), bytes)?;
        }
        Ok(out)
    }

    /// Its words without what nobody sees of them.
    fn clean(&mut self) {
        let line = |s: &mut String| *s = parcel::line(s);
        let a = &mut self.about;
        let about = [
            &mut a.id,
            &mut a.title,
            &mut a.made_with,
            &mut a.world,
            &mut a.release,
            &mut a.commit,
            &mut a.credit,
            &mut a.account,
        ];
        about.into_iter().for_each(line);
        if let Some(t) = &mut a.terms {
            [&mut t.license, &mut t.text, &mut t.agreed]
                .into_iter()
                .for_each(line);
        }
        for r in &mut self.about.replies {
            (r.asked, r.text) = (parcel::prose(&r.asked), parcel::prose(&r.text));
        }
        for c in self.came.iter_mut().chain(&mut self.passed) {
            [&mut c.item, &mut c.month, &mut c.name]
                .into_iter()
                .for_each(line);
            c.kept.iter_mut().for_each(line);
            c.until.iter_mut().for_each(|u| line(&mut u.0));
        }
        clean(&mut self.work);
    }
}

/// What a stranger's acts say in words, without what nobody sees of it.
fn clean(work: &mut toml::Table) {
    let of = |t: &mut toml::Table| {
        for (k, v) in t.iter_mut() {
            match (k.as_str(), v) {
                ("title" | "by", toml::Value::String(s)) => *s = parcel::line(s),
                ("why", toml::Value::String(s)) => *s = parcel::prose(s),
                ("links", toml::Value::Array(all)) => {
                    for l in all {
                        if let toml::Value::String(s) = l {
                            *s = parcel::line(s);
                        }
                    }
                }
                _ => {}
            }
        }
    };
    of(work);
    if let Some(toml::Value::Array(acts)) = work.get_mut("act") {
        acts.iter_mut()
            .filter_map(toml::Value::as_table_mut)
            .for_each(of);
    }
}

/// How many rules what `t` does has.
fn rules_in(t: &toml::Table) -> usize {
    let several = t.get("several").and_then(toml::Value::as_array);
    let several = several.into_iter().flatten();
    let inside: usize = several.filter_map(|w| Some(rules_in(w.as_table()?))).sum();
    usize::from(t.contains_key("rule")) + inside
}

/// Whether a rule in the act `t` is larger than what is read of a stranger's.
fn has_large_rule(t: &toml::Table) -> bool {
    fn longest(v: &toml::Value) -> usize {
        match v {
            toml::Value::Array(a) => a.iter().map(longest).fold(a.len(), usize::max),
            toml::Value::Table(t) => {
                let all = t.iter().map(|(_, v)| longest(v));
                all.fold(t.len(), usize::max)
            }
            _ => 0,
        }
    }
    let several = t.get("several").and_then(toml::Value::as_array);
    let mut several = several.into_iter().flatten();
    let large = |r: &toml::Value| letters(r) > RULE_TEXT || longest(r) > RULE_LIST;
    t.get("rule").is_some_and(large) || several.any(|w| w.as_table().is_some_and(has_large_rule))
}

/// Whether two tables say the same.
fn alike(a: &toml::Table, b: &toml::Table) -> bool {
    let kept = |t: &toml::Table| {
        let mut out = Vec::new();
        encode(&toml::Value::Table(t.clone()), &mut out);
        out
    };
    let (a, b) = (kept(a), kept(b));
    Val::read(&a).same(Val::read(&b))
}

/// What the files that `acts` change say after them all, by their months and paths; not those that
/// say after all what they said before.
fn files_after(acts: &[Act]) -> Vec<((String, String), Option<Says>)> {
    type Turned = (Option<Says>, Option<Says>);
    fn of(month: &str, what: &What, out: &mut BTreeMap<(String, String), Turned>) {
        match what {
            What::File { path, was, now, .. } => {
                let turned = out.entry((month.to_owned(), path.clone()));
                turned.or_insert((was.clone(), None)).1 = now.clone();
            }
            What::Several(all) => all.iter().for_each(|w| of(month, w, out)),
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    for a in acts {
        of(&a.month, &a.what, &mut out);
    }
    let turned = out.into_iter().filter(|(_, (was, now))| was != now);
    turned.map(|(path, (_, now))| (path, now)).collect()
}

fn text_to(t: &mut toml::Table, k: &str, v: &str) {
    if !v.is_empty() {
        t.insert(k.to_owned(), v.into());
    }
}

fn text_of(t: &toml::Table, k: &str) -> String {
    let v = t.get(k).and_then(toml::Value::as_str);
    v.unwrap_or_default().to_owned()
}

fn came_to(c: &Came) -> toml::Table {
    let mut t = toml::Table::new();
    text_to(&mut t, "item", &c.item);
    text_to(&mut t, "month", &c.month);
    text_to(&mut t, "name", &c.name);
    if let Some(n) = c.act.and_then(|n| i64::try_from(n + 1).ok()) {
        t.insert("act".into(), n.into());
    }
    if !c.by.is_empty() {
        let by = c.by.iter().filter_map(|(f, n)| {
            let n = i64::try_from(n + 1).ok()?;
            Some((f.clone(), n.into()))
        });
        t.insert("by".into(), toml::Table::from_iter(by).into());
    }
    match c.there {
        (false, true) => text_to(&mut t, "what", "new"),
        (true, false) => text_to(&mut t, "what", "taken out"),
        _ => {}
    }
    for (k, v) in [
        ("was", &c.was),
        ("now", &c.now),
        ("put", &c.put),
        ("took", &c.took),
    ] {
        if !v.is_empty() {
            t.insert(k.to_owned(), v.clone().into());
        }
    }
    if !c.kept.is_empty() {
        let kept = c.kept.iter().map(|k| k.as_str().into()).collect();
        t.insert("kept".into(), toml::Value::Array(kept));
    }
    if let Some((month, file)) = &c.until {
        text_to(&mut t, if *file { "until_on_file" } else { "until" }, month);
    }
    t
}

fn read_came(t: &toml::Table) -> Came {
    let table = |k: &str| {
        let t = t.get(k).and_then(toml::Value::as_table);
        t.cloned().unwrap_or_default()
    };
    let until = |k: &str, file| Some((t.get(k)?.as_str()?.to_owned(), file));
    let act = |v: &toml::Value| usize::try_from(v.as_integer()?).ok()?.checked_sub(1);
    let by = t.get("by").and_then(toml::Value::as_table);
    let by = by.into_iter().flatten();
    Came {
        item: text_of(t, "item"),
        month: text_of(t, "month"),
        name: text_of(t, "name"),
        act: t.get("act").and_then(act),
        by: by.filter_map(|(f, v)| Some((f.clone(), act(v)?))).collect(),
        there: match text_of(t, "what").as_str() {
            "new" => (false, true),
            "taken out" => (true, false),
            _ => (true, true),
        },
        was: table("was"),
        now: table("now"),
        put: table("put"),
        took: table("took"),
        kept: t
            .get("kept")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        until: until("until", false).or_else(|| until("until_on_file", true)),
    }
}

// ---- what came of it -----------------------------------------------------------------------------

/// What a draft makes of one thing from one layer on, and what becomes of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Did {
    pub changed: Changed,
    pub outlook: Vec<Outlook>,
}

/// Everything the draft of `view` does, by layer and then by thing.
#[must_use]
pub fn did(view: &View<'_>) -> Vec<Did> {
    let items = view.draft.items();
    let mut out: Vec<Did> = items
        .par_iter()
        .flat_map_iter(|item| did_to(view, *item))
        .collect();
    out.sort_by_key(|d| (d.changed.at, d.changed.item));
    out
}

/// What the draft of `view` does to `item`, by layer.
#[must_use]
pub fn did_to(view: &View<'_>, item: ItemId) -> Vec<Did> {
    let each = view.outlook(item).into_iter();
    each.map(|(layer, outlook)| {
        let at = usize::from(layer);
        let there = if outlook.iter().any(|o| o.field.is_none()) {
            let has = view.state(item, at).present;
            (!has, has)
        } else {
            (true, true)
        };
        let fields = outlook
            .iter()
            .filter_map(|o| Some((o.field?, o.was, o.now)))
            .collect();
        Did {
            changed: Changed {
                item,
                at,
                there,
                fields,
            },
            outlook,
        }
    })
    .collect()
}

/// The act of `work` behind what `c` says of `field` (`None`: that the thing comes or goes): the
/// one that says it there; else the last that did something to the thing there, taking back what
/// the layer said of it, say; and of what only follows from one, the last before that said
/// something of the thing.
#[must_use]
pub fn act_behind(
    view: &View<'_>,
    work: &Work,
    c: &Changed,
    field: Option<NameId>,
) -> Option<usize> {
    let before = || {
        (0..=c.at).rev().find_map(|at| {
            let said = work.act_of(c.item, at, field);
            said.or_else(|| Work::of_why(view.draft.why_any(c.item, at)?))
        })
    };
    let own = work.act_of(c.item, c.at, field);
    own.or_else(|| work.last_on(c.item, Some(c.at)))
        .or_else(before)
        .or_else(|| work.last_on(c.item, None))
}

/// A name for a change, as no other has it.
#[must_use]
pub fn new_id() -> String {
    use std::hash::BuildHasher as _;
    const LETTERS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
    // Seeded by the system anew for each.
    let mut n = std::hash::RandomState::new().hash_one(std::process::id());
    let mut out = "wc-".to_owned();
    for _ in 0..12 {
        out.push(char::from(LETTERS[(n % 32) as usize]));
        n /= 32;
    }
    out
}

/// What `work` does to each thing, said by name.
#[must_use]
pub fn came(annals: &Annals, work: &Work) -> Vec<Came> {
    let view = work.over(annals);
    let words = annals.words().with(&view);
    did(&view)
        .par_iter()
        .map(|d| said(&view, &words, work, d))
        .collect()
}

fn said(view: &View<'_>, words: &Words, work: &Work, d: &Did) -> Came {
    let (item, at) = (d.changed.item, d.changed.at);
    let layer = |l: u16| view.annals.layers[usize::from(l)].id.clone();
    let value = |v: ValueId| view.value(v).to_toml();
    let first = d.changed.fields.first().map(|f| f.0);
    let mut c = Came {
        item: view.item_name(item).to_owned(),
        month: layer(layer_place(at)),
        act: act_behind(view, work, &d.changed, first),
        there: d.changed.there,
        // The soonest end of what it does.
        until: d
            .outlook
            .iter()
            .filter_map(|o| match o.until {
                Until::End | Until::Same(_) => None,
                Until::Layer(l, _) | Until::Gone(l) => Some((l, false)),
                Until::File(l, _) => Some((l, true)),
            })
            .min()
            .map(|(l, file)| (layer(l), file)),
        ..Came::default()
    };
    let kept: BTreeSet<u16> = d.outlook.iter().flat_map(|o| o.kept.clone()).collect();
    c.kept = kept.into_iter().map(layer).collect();
    let whole = |s: &crate::State| -> toml::Table {
        s.fields
            .iter()
            .map(|f| (view.name(f.name).to_owned(), value(f.value)))
            .collect()
    };
    let (was, now) = (view.annals.state(item, at), view.state(item, at));
    c.name = words.title(view, item, at);
    match c.there {
        (false, true) => c.now = whole(&now),
        (true, false) => c.was = whole(&was),
        _ => {
            for (id, ..) in &d.changed.fields {
                let act = act_behind(view, work, &d.changed, Some(*id));
                if let Some(act) = act.filter(|a| Some(*a) != c.act) {
                    c.by.insert(view.name(*id).to_owned(), act);
                }
            }
            tell_fields(view, item, &d.changed.fields, &mut c);
        }
    }
    c
}

/// Says in `c` how each of `fields` of `item` reads, as it was and as it is: of a list, what was
/// put in and taken out.
pub(crate) fn tell_fields(
    view: &View<'_>,
    item: ItemId,
    fields: &[(NameId, Option<ValueId>, Option<ValueId>)],
    c: &mut Came,
) {
    let kind = view.kind_of(item);
    let value = |v: &ValueId| view.value(*v).to_toml();
    for (id, was, now) in fields {
        let name = view.name(*id).to_owned();
        let whole = view.annals.schema.is_one(kind, &name);
        let list = |v: &Option<ValueId>| {
            v.map(|v| view.value(v))
                .filter(|v| matches!(v, Val::List(_)) && !whole)
                .map(entries)
        };
        let (a, b) = (list(was), list(now));
        if (a.is_some() || b.is_some()) && (a.is_some() || was.is_none()) {
            let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
            let (mut put, mut took) = (Vec::new(), Vec::new());
            for h in difference(&a, &b) {
                let (gone, come) = (&a[h.from..h.from + h.took], &b[h.to..h.to + h.gave]);
                took.extend(gone.iter().map(|e| Val::read(e).to_toml()));
                put.extend(come.iter().map(|e| Val::read(e).to_toml()));
            }
            for (to, all) in [(&mut c.put, put), (&mut c.took, took)] {
                if !all.is_empty() {
                    to.insert(name.clone(), toml::Value::Array(all));
                }
            }
            continue;
        }
        if let Some(v) = was {
            c.was.insert(name.clone(), value(v));
        }
        if let Some(v) = now {
            c.now.insert(name, value(v));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_counted_from_the_first_of_1970() {
        let all = [
            0, 58, 59, 789, 11_016, 11_017, 16_617, 20_809, 47_540, 47_541,
        ];
        let said = all.map(date);
        let want = [
            (1970, 1, 1),
            (1970, 2, 28),
            (1970, 3, 1),
            (1972, 2, 29),
            (2000, 2, 29),
            (2000, 3, 1),
            (2015, 7, 1),
            (2026, 12, 22),
            (2100, 2, 28),
            (2100, 3, 1),
        ];
        assert_eq!(said, want);
    }

    #[test]
    fn a_file_is_called_after_what_it_holds() {
        let called = |title: &str, revision| {
            let about = About {
                id: "wc-1".to_owned(),
                title: title.to_owned(),
                revision,
                ..About::default()
            };
            about.file_name()
        };
        assert_eq!(
            called("The academies' creatures: lighter, faster!", 1),
            "the-academies-creatures-lighter-faster.world-change.zip"
        );
        assert_eq!(called("Bows", 3), "bows-3.world-change.zip");
        // Nothing in plain letters, and nothing at all.
        assert_eq!(called("弓", 1), "wc-1.world-change.zip");
        assert_eq!(called("../..", 0), "wc-1.world-change.zip");
        // Long ones end after a word.
        let long = called(&"another word ".repeat(20), 1);
        assert!(long.len() <= 60 + ".world-change.zip".len(), "{long}");
        assert!(
            long.contains("-word.") || long.contains("-another."),
            "{long}"
        );
    }
}
