//! A person's changes as one file to send: what they did and why, to which world, what came of it,
//! who did it and on what terms.
//!
//! The file is a zip of one text, `change.toml`. Whoever gets it does its acts again over the
//! world as it is by then ([`Change::over`]), so nothing in it has to fit a file or a line of the
//! repository; what came of them for the sender is in it too ([`Came`]), so that a difference is
//! seen and never taken for granted, and so that a program that knows none of this can read what
//! changed.
//!
//! It comes from strangers: it is data, never a program, and reading it stops at limits
//! ([`crate::parcel`]), as doing it does ([`Change::over`]).

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;

use crate::draft::View;
use crate::lists::{difference, entries};
use crate::ops::{Outlook, Until};
use crate::parcel;
use crate::patterns::Changed;
use crate::repository::Home;
use crate::run::Read;
use crate::store::{layer_place, Annals, ItemId, NameId, ValueId};
use crate::tell::number;
use crate::value::{encode, Val};
use crate::words::Words;
use crate::work::{Moved, Work};

/// The file's one text.
const TEXT: &str = "change.toml";

/// A change of more things than this isn't read, nor done.
const MOST: usize = 200_000;

/// Nor is one of more acts than this, or of more rules, each of which asks the whole world.
const ACTS: usize = 20_000;
const RULES: usize = 300;

/// The longest title or name, reason and link of one, in letters, and how many links a reason has.
const TITLE: usize = 300;
const REASON: usize = 20_000;
const LINK: usize = 2_000;
const LINKS: usize = 50;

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
                    "I may contribute this change, and I contribute it under this world's \
                     license, {}.",
                    l.name
                ),
                None => "I may contribute this change to this world.".to_owned(),
            },
            agreed: today(),
        }
    }
}

/// The day, `YYYY-MM-DD`, where the sun is over Greenwich.
fn today() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let days = now.map_or(0, |d| d.as_secs() / 86_400);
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
    fn landed(&self, annals: &Annals) -> bool {
        self.stands(annals, annals.item(&self.item))
    }

    /// Whether `item`, the thing it is of, stands in the world of `read` as this says it came out.
    fn stands<R: Read>(&self, read: &R, item: Option<ItemId>) -> bool {
        let annals = read.annals();
        let Some(at) = annals.layer(&self.month) else {
            return false;
        };
        let Some(item) = item else {
            return !self.there.1;
        };
        let state = read.state(item, at);
        if !state.present || !self.there.1 {
            return state.present == self.there.1;
        }
        let kind = read.kind_of(item);
        let reads = |field: &str| {
            let value = state.get(read.find_name(field)?)?.value;
            Some(read.value(value))
        };
        let same = |v: &toml::Value, b: Val<'_>| {
            let mut out = Vec::new();
            encode(v, &mut out);
            Val::read(&out).same(b)
        };
        // When it was written is nothing about the thing.
        let mut now = (self.now.iter()).filter(|(k, _)| !annals.schema.is_stamp(kind, k));
        let mut unset = self.was.keys().filter(|k| !self.now.contains_key(*k));
        let has = |field: &str, e: &toml::Value| {
            let list = reads(field).map(entries).unwrap_or_default();
            list.iter().any(|h| same(e, Val::read(h)))
        };
        let each = |all: &toml::Table, is: &dyn Fn(&str, &toml::Value) -> bool| {
            all.iter().all(|(field, list)| {
                let mut list = list.as_array().into_iter().flatten();
                list.all(|e| is(field, e))
            })
        };
        // What only moved in its list was taken out of it and put into it.
        let moved = |field: &str, e: &toml::Value| {
            let put = self.put.get(field).and_then(toml::Value::as_array);
            put.is_some_and(|all| all.contains(e))
        };
        now.all(|(k, v)| reads(k).is_some_and(|r| same(v, r)))
            && unset.all(|k| reads(k).is_none())
            && each(&self.put, &has)
            && each(&self.took, &|field, e| moved(field, e) || !has(field, e))
    }
}

/// A change, as its file says it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    pub about: About,
    /// The acts, as [`Work::table`] says them.
    pub work: toml::Table,
    pub came: Vec<Came>,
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
        Self {
            about,
            work: table,
            came: came(annals, work),
        }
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

    /// It as a piece of work of whoever keeps the world, who hasn't said anything of it yet
    /// ([`Work::receive`]).
    #[must_use]
    pub fn received(self) -> Self {
        let mut out = self.as_sent();
        let acts = out.work.get("act").and_then(toml::Value::as_array);
        let n = acts.map_or(0, Vec::len);
        let n = i64::try_from(n).unwrap_or(i64::MAX);
        out.work.insert("received".into(), n.into());
        out.came.clear();
        out
    }

    /// The change done over the world of `annals`, and what is otherwise there.
    ///
    /// # Errors
    /// Acts that don't read, or that change more here than anyone looks at.
    pub fn over(&self, annals: &Annals) -> Result<Over, String> {
        let (work, moved) = Work::within(annals, &self.work, MOST)?;
        let key = |c: &Came| (c.item.clone(), c.month.clone());
        let mut here: BTreeMap<_, Came> = came(annals, &work)
            .into_iter()
            .map(|c| (key(&c), c))
            .collect();
        let view = work.over(annals);
        let mut otherwise = Vec::new();
        for theirs in &self.came {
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

    /// How many of the things that came of the change the world of `annals` says by itself, and
    /// how many there are: as many when it was taken in.
    #[must_use]
    pub fn landed(&self, annals: &Annals) -> (usize, usize) {
        let landed = self.came.par_iter().filter(|c| c.landed(annals));
        (landed.count(), self.came.len())
    }

    // ---- the file --------------------------------------------------------------------------------

    /// The change as its text.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = toml::Table::new();
        let a = &self.about;
        out.insert("format".into(), toml::Value::Integer(1));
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
        out.insert("work".into(), self.work.clone().into());
        if !self.came.is_empty() {
            let came = self.came.iter().map(|c| came_to(c).into()).collect();
            out.insert("came".into(), toml::Value::Array(came));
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
            Some(1) => {}
            Some(n) if n > 1 => return Err("it was made by a newer Lyceum".to_owned()),
            _ => return Err("it isn't a change of a world".to_owned()),
        }
        let none = toml::Table::new();
        let table = |k: &str| t.get(k).and_then(toml::Value::as_table).unwrap_or(&none);
        let (world, credit) = (table("world"), table("credit"));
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
        };
        let came = t.get("came").and_then(toml::Value::as_array);
        let came = came.map_or(&[][..], Vec::as_slice);
        Ok(Self {
            about,
            work: table("work").clone(),
            came: came
                .iter()
                .filter_map(toml::Value::as_table)
                .map(read_came)
                .collect(),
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
                return Err(format!("{what} is longer than {most} letters"));
            }
            Ok(())
        };
        if self.came.len() > MOST {
            return Err(format!("it changes more than {} things", number(MOST)));
        }
        let a = &self.about;
        for (what, text) in [
            ("its name", &a.id),
            ("its title", &a.title),
            ("what made it", &a.made_with),
            ("the name of its world", &a.world),
            ("the release it was made on", &a.release),
            ("the commit it was made on", &a.commit),
            ("who made it", &a.credit),
            ("the account of who made it", &a.account),
        ] {
            within(what, text, TITLE)?;
        }
        if let Some(t) = &a.terms {
            within("its terms", &t.text, REASON)?;
        }
        let because = |of: &str, t: &toml::Table| {
            within(&format!("the title of {of}"), &text_of(t, "title"), TITLE)?;
            within(&format!("the reason of {of}"), &text_of(t, "why"), REASON)?;
            let links = t.get("links").and_then(toml::Value::as_array);
            let links = links.map_or(&[][..], Vec::as_slice);
            if links.len() > LINKS {
                return Err(format!("{of} has more than {LINKS} links"));
            }
            let mut links = links.iter().filter_map(toml::Value::as_str);
            links.try_for_each(|l| within(&format!("a link of {of}"), l, LINK))
        };
        because("the whole of it", &self.work)?;
        let acts = self.work.get("act").and_then(toml::Value::as_array);
        let acts = acts.map_or(&[][..], Vec::as_slice);
        if acts.len() > ACTS {
            return Err(format!("it is more than {} changes", number(ACTS)));
        }
        let mut rules = 0;
        for (n, act) in acts.iter().enumerate() {
            if let Some(t) = act.as_table() {
                because(&format!("change {}", n + 1), t)?;
                rules += rules_in(t);
            }
        }
        if rules > RULES {
            return Err(format!("it has more than {RULES} rules"));
        }
        Ok(())
    }

    /// The file to send.
    ///
    /// # Errors
    /// One so large that nobody would read it ([`Change::read`]).
    pub fn file(&self) -> Result<Vec<u8>, String> {
        self.bounded()?;
        parcel::pack(&[(TEXT, &self.text())])
    }

    /// The change the file `bytes` holds, whoever it is from: a zip of one, or its text alone. Its
    /// titles and names are one line each, and nothing of its words is hidden.
    ///
    /// # Errors
    /// What isn't one, or is past the limits.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let mut out = Self::of_text(&parcel::unpack(bytes, TEXT)?)?;
        out.clean();
        out.bounded()?;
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
        for c in &mut self.came {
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
    Came {
        item: text_of(t, "item"),
        month: text_of(t, "month"),
        name: text_of(t, "name"),
        act: t
            .get("act")
            .and_then(toml::Value::as_integer)
            .and_then(|n| usize::try_from(n).ok()?.checked_sub(1)),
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
            for (name, was, now) in &d.changed.fields {
                let name = view.name(*name).to_owned();
                let list = |v: &Option<ValueId>| {
                    v.map(|v| view.value(v))
                        .filter(|v| matches!(v, Val::List(_)))
                        .map(entries)
                };
                let (a, b) = (list(was), list(now));
                if (a.is_some() || b.is_some()) && (a.is_some() || was.is_none()) {
                    let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
                    let (mut put, mut took) = (Vec::new(), Vec::new());
                    for h in difference(&a, &b) {
                        took.extend(
                            a[h.from..h.from + h.took]
                                .iter()
                                .map(|e| Val::read(e).to_toml()),
                        );
                        put.extend(
                            b[h.to..h.to + h.gave]
                                .iter()
                                .map(|e| Val::read(e).to_toml()),
                        );
                    }
                    for (to, all) in [(&mut c.put, put), (&mut c.took, took)] {
                        if !all.is_empty() {
                            to.insert(name.clone(), toml::Value::Array(all));
                        }
                    }
                    continue;
                }
                if let Some(v) = was {
                    c.was.insert(name.clone(), value(*v));
                }
                if let Some(v) = now {
                    c.now.insert(name, value(*v));
                }
            }
        }
    }
    c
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
