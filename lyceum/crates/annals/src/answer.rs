//! What whoever keeps a world says back of a change they were sent: of each of its acts what they
//! took, left, changed and ask, thing by thing, as a file its sender can open, and a text anyone
//! can read.
//!
//! The file says only what isn't as it was sent: an act that was taken is one line, and so is a
//! thing of it that wasn't. Whoever sent the change has the rest.
//!
//! What was *taken as something else* is not what anyone says it is: it is what the world reads
//! with the change as it was sent held against what it reads with what came of it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use rayon::prelude::*;

use crate::change::About;
use crate::draft::View;
use crate::parcel;
use crate::patterns::Changed;
use crate::repository::Home;
use crate::run::Read;
use crate::schema::Schema;
use crate::store::ItemId;
use crate::sum::Sum;
use crate::tell::{called, count, number, said, some, FEW};
use crate::typing::tells_alike;
use crate::value::{encode, Val};
use crate::verdict::{Say, Verdict};
use crate::words::Words;
use crate::work::Work;

/// The file's text for a program, and the one for a person.
const TEXT: &str = "answer.toml";
const TOLD: &str = "answer.md";

/// How many things of one sort are told by name to who looks for theirs among them.
const MANY: usize = 40;

/// Things by their names, each with what a person calls it.
pub type Called = BTreeMap<String, String>;

/// An answer to a change that was sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    /// The change it answers, by its name, its revision and its title; and the program that made
    /// the answer, and the world as it was answered over.
    pub about: About,
    /// What whoever keeps the world says to all of it.
    pub text: String,
    /// What became of each act of the change, in their order.
    pub acts: Vec<Answered>,
    /// What came to be otherwise than it was sent.
    pub otherwise: Vec<Otherwise>,
    /// What else whoever keeps the world changed with it.
    pub also: Called,
}

/// What became of an act that was sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answered {
    /// What it is called, and the month it was done in, so that the answer can be read by itself.
    pub title: String,
    pub month: String,
    /// How many things it changes.
    pub things: usize,
    /// What is said of it as a whole; `None`, nobody has said anything of it yet.
    pub say: Option<Say>,
    pub why: String,
    /// What is said of some of it alone.
    pub but: Vec<Of>,
}

/// What is said of some things of an act, or of a field of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Of {
    pub say: Say,
    pub why: String,
    pub field: Option<String>,
    /// What a person calls the field.
    pub called: String,
    pub things: Called,
}

/// A value that was taken as another.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Otherwise {
    pub month: String,
    /// The field; `None`, that the things are there or aren't.
    pub field: Option<String>,
    /// What it was sent as, and what it is now; `None`, nothing.
    pub sent: Option<toml::Value>,
    pub now: Option<toml::Value>,
    /// All that in words: *Skill: Axe, sent as Bow*.
    pub said: String,
    pub things: Called,
}

/// A change as it was sent, with what it comes to.
#[derive(Clone, Copy, Debug)]
pub struct Sent<'a> {
    pub about: &'a About,
    /// It done over the world as it was sent.
    pub view: &'a View<'a>,
    pub words: &'a Words,
    pub work: &'a Work,
    pub sum: &'a Sum,
}

impl Answer {
    /// What became of what was `sent`; `view` is the world with `work` in, which is what whoever
    /// keeps it made of it, and `home` whose world it is.
    #[must_use]
    pub fn of(sent: Sent<'_>, view: &View<'_>, work: &Work, home: &Home) -> Self {
        let acts = work.acts().take(work.received()).enumerate();
        let acts = acts.map(|(n, act)| {
            let parts = sent.sum.acts.get(n).map_or(&[][..], Vec::as_slice);
            let at = |i: ItemId| {
                let own = parts.iter().find(|p| p.changed.item == i);
                let month = || view.annals.layer(&act.month).unwrap_or(0);
                own.map_or_else(month, |p| p.changed.at)
            };
            let one = |name: &String| {
                let known = sent.view.item(name);
                let is = known.map(|i| title(sent.view, sent.words, i, at(i)));
                (name.clone(), is.unwrap_or_default())
            };
            let called = |v: &Verdict| {
                let item = v.things.first().and_then(|t| sent.view.item(t))?;
                let kind = sent.view.kind_of(item);
                let field = v.field.as_ref()?;
                Some(sent.words.field(sent.view, kind, field, at(item)))
            };
            let of = |v: &Verdict| Of {
                say: v.say,
                why: v.why.clone(),
                field: v.field.clone(),
                called: called(v).unwrap_or_default(),
                things: v.things.iter().map(one).collect(),
            };
            let whole = act.verdicts.whole();
            let things: BTreeSet<ItemId> = parts.iter().map(|p| p.changed.item).collect();
            // A part of it that is taken as all of it is, is nothing to tell.
            let other = |v: &Verdict| whole.is_none_or(|w| w.say != v.say) || !v.why.is_empty();
            let tells = |v: &&Verdict| !v.is_whole() && other(v);
            let all = sent.work.act(n).unwrap_or(act);
            Answered {
                title: said(sent.view, sent.words, all),
                month: act.month.clone(),
                things: things.len(),
                say: whole.map(|v| v.say),
                why: whole.map(|v| v.why.clone()).unwrap_or_default(),
                but: act.verdicts.iter().filter(tells).map(of).collect(),
            }
        });
        let otherwise = otherwise(sent, view, work);
        Self {
            acts: acts.collect(),
            about: About {
                made_with: format!("Lyceum {}", env!("CARGO_PKG_VERSION")),
                commit: home.commit.clone().unwrap_or_default(),
                world: home.key.clone(),
                credit: String::new(),
                account: String::new(),
                terms: None,
                ..sent.about.clone()
            },
            text: work.reply().to_owned(),
            also: also(&otherwise, view, work),
            otherwise,
        }
    }

    /// What it says of each act of the change, as verdicts to be said of them
    /// ([`Work::judge`]): so an answer can be written by hand, and done.
    #[must_use]
    pub fn verdicts(&self) -> Vec<(usize, Verdict)> {
        let of = |(n, a): (usize, &Answered)| {
            let whole = a.say.map(|say| Verdict {
                say,
                why: a.why.clone(),
                ..Verdict::default()
            });
            let but = a
                .but
                .iter()
                .filter(|o| !o.things.is_empty())
                .map(|o| Verdict {
                    say: o.say,
                    why: o.why.clone(),
                    things: o.things.keys().cloned().collect(),
                    field: o.field.clone(),
                });
            let all = whole.into_iter().chain(but);
            all.map(|v| (n, v)).collect::<Vec<_>>()
        };
        self.acts.iter().enumerate().flat_map(of).collect()
    }

    /// How much of it was taken, left and asked. A thing counts for every act that changes it.
    #[must_use]
    pub fn counts(&self) -> Counts {
        let mut out = Counts::default();
        for a in &self.acts {
            // What is said of a thing says more than what is said of a field of it.
            let mut whole: BTreeMap<&String, Say> = BTreeMap::new();
            let mut parts: BTreeSet<&String> = BTreeSet::new();
            for v in &a.but {
                match v.field {
                    None => whole.extend(v.things.keys().map(|t| (t, v.say))),
                    Some(_) => parts.extend(v.things.keys()),
                }
            }
            parts.retain(|t| !whole.contains_key(t));
            let mut things = Each {
                part: parts.len(),
                ..Each::default()
            };
            for s in whole.values() {
                *things.of(Some(*s)) += 1;
            }
            let rest = a.things.saturating_sub(whole.len() + parts.len());
            *things.of(a.say) += rest;
            if a.but.iter().all(|o| Some(o.say) == a.say) {
                *out.acts.of(a.say) += 1;
            } else {
                out.acts.part += 1;
                out.of_part.left += things.left;
                out.of_part.asked += things.asked;
                out.of_part.part += things.part;
            }
            out.open += usize::from(things.unsaid > 0);
            out.things.add(things);
        }
        let otherwise = self.otherwise.iter().flat_map(|o| o.things.keys());
        out.otherwise = otherwise.collect::<BTreeSet<_>>().len();
        out
    }

    /// What of it isn't over when the rest goes in: what waits for whoever sent it, and what went in
    /// as something else. A line for each, for a commit to say.
    #[must_use]
    pub fn follow_ups(&self) -> Vec<String> {
        const MOST: usize = 12;
        let mut waits: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for a in &self.acts {
            if a.say == Some(Say::Ask) {
                waits.entry(&a.why).or_default().push(a.title.clone());
            }
            for o in a.but.iter().filter(|o| o.say == Say::Ask) {
                let who = who(&o.things, FEW);
                waits.entry(&o.why).or_default().push(who + &o.part());
            }
        }
        let waits = waits
            .into_iter()
            .map(|(why, who)| format!("{} waits{}", some(&who, FEW), because(why)));
        let otherwise = self.otherwise.iter();
        let otherwise = otherwise.map(|o| format!("{}, {}", who(&o.things, FEW), o.said));
        let mut out: Vec<String> = waits.chain(otherwise).collect();
        if out.len() > MOST {
            let more = number(out.len() - MOST);
            out.truncate(MOST);
            out.push(format!("{more} more"));
        }
        out
    }

    // ---- as text ---------------------------------------------------------------------------------

    /// It for a person to read, as Markdown.
    #[must_use]
    pub fn markdown(&self) -> String {
        let mut out = String::new();
        let title = match self.about.title.as_str() {
            "" => "your change",
            t => t,
        };
        let _ = writeln!(out, "# Answer: {title}\n");
        let counts = self.counts().said();
        let _ = writeln!(out, "To revision {}: {counts}.", self.about.revision.max(1));
        if !self.text.is_empty() {
            let _ = writeln!(out, "\n{}", self.text);
        }
        for (n, a) in self.acts.iter().enumerate() {
            let _ = writeln!(out, "\n## {}. {}\n", n + 1, a.title);
            let whole = match a.say {
                Some(s) => capital(s.word()),
                None => "Not looked at yet".to_owned(),
            };
            let things = count(a.things, "thing");
            let _ = writeln!(out, "{whole} ({things} in {}){}", a.month, because(&a.why));
            for o in &a.but {
                let (who, why) = (who(&o.things, MANY), because(&o.why));
                let _ = writeln!(out, "- {}: {who}{}{why}", o.say.word(), o.part());
            }
        }
        if !self.otherwise.is_empty() {
            let _ = writeln!(out, "\n## Taken as something else\n");
            for o in &self.otherwise {
                let _ = writeln!(out, "- {}, {} ({})", who(&o.things, MANY), o.said, o.month);
            }
        }
        if !self.also.is_empty() {
            let _ = writeln!(out, "\nAlso changed with it: {}.", who(&self.also, MANY));
        }
        parcel::prose(&out)
    }

    /// The answer as its text for a program.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = toml::Table::new();
        out.insert("format".into(), 1.into());
        put(&mut out, "id", &self.about.id);
        out.insert("revision".into(), self.about.revision.into());
        put(&mut out, "title", &self.about.title);
        put(&mut out, "made_with", &self.about.made_with);
        put(&mut out, "text", &self.text);
        let mut world = toml::Table::new();
        put(&mut world, "key", &self.about.world);
        put(&mut world, "commit", &self.about.commit);
        if !world.is_empty() {
            out.insert("world".into(), world.into());
        }
        let list = |all: Vec<toml::Table>| {
            toml::Value::Array(all.into_iter().map(toml::Value::Table).collect())
        };
        let acts = self.acts.iter().map(|a| {
            let mut t = toml::Table::new();
            put(&mut t, "title", &a.title);
            put(&mut t, "month", &a.month);
            t.insert("things".into(), whole(a.things));
            put(&mut t, "say", a.say.map_or("", Say::word));
            put(&mut t, "why", &a.why);
            let but = a.but.iter().map(|o| {
                let mut t = toml::Table::new();
                put(&mut t, "say", o.say.word());
                put(&mut t, "why", &o.why);
                put(&mut t, "field", o.field.as_deref().unwrap_or_default());
                put(&mut t, "called", &o.called);
                t.insert("things".into(), things_to(&o.things));
                t
            });
            if !a.but.is_empty() {
                t.insert("but".into(), list(but.collect()));
            }
            t
        });
        out.insert("change".into(), list(acts.collect()));
        let otherwise = self.otherwise.iter().map(|o| {
            let mut t = toml::Table::new();
            put(&mut t, "month", &o.month);
            put(&mut t, "field", o.field.as_deref().unwrap_or_default());
            for (k, v) in [("sent", &o.sent), ("now", &o.now)] {
                if let Some(v) = v {
                    t.insert(k.into(), v.clone());
                }
            }
            put(&mut t, "said", &o.said);
            t.insert("things".into(), things_to(&o.things));
            t
        });
        if !self.otherwise.is_empty() {
            out.insert("otherwise".into(), list(otherwise.collect()));
        }
        if !self.also.is_empty() {
            out.insert("also".into(), things_to(&self.also));
        }
        out.to_string()
    }

    /// The file to send back.
    ///
    /// # Errors
    /// One too large to be read.
    pub fn file(&self) -> Result<Vec<u8>, String> {
        parcel::pack(&[(TEXT, &self.text()), (TOLD, &self.markdown())])
    }

    /// What the file is called.
    #[must_use]
    pub fn file_name(&self) -> String {
        format!("{}.world-answer.zip", self.about.file_stem())
    }

    /// Whether the file `bytes` is an answer, rather than a change, by what is in it.
    #[must_use]
    pub fn is_in(bytes: &[u8]) -> bool {
        if parcel::is_zip(bytes) {
            return parcel::has(bytes, TEXT);
        }
        let text = std::str::from_utf8(bytes).unwrap_or_default();
        text.lines().any(|l| l.trim_end() == "[[change]]")
    }

    /// The answer the file `bytes` holds, whoever it is from.
    ///
    /// # Errors
    /// What isn't one, or is past the limits.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let t = parcel::table(&parcel::unpack(bytes, TEXT)?)?;
        match t.get("format").and_then(toml::Value::as_integer) {
            Some(1) => {}
            Some(n) if n > 1 => return Err("it was made by a newer Lyceum".to_owned()),
            _ => return Err("it isn't an answer to a change".to_owned()),
        }
        let none = toml::Table::new();
        let world = t.get("world").and_then(toml::Value::as_table);
        let world = world.unwrap_or(&none);
        let tables = |t: &toml::Table, k: &str| -> Vec<toml::Table> {
            let all = t.get(k).and_then(toml::Value::as_array);
            let all = all.into_iter().flatten().filter_map(toml::Value::as_table);
            all.cloned().collect()
        };
        let integer = |t: &toml::Table, k: &str| t.get(k).and_then(toml::Value::as_integer);
        let say = |t: &toml::Table| Say::of(&text_of(t, "say"));
        Ok(Self {
            about: About {
                id: text_of(&t, "id"),
                revision: integer(&t, "revision")
                    .and_then(|n| u32::try_from(n).ok())
                    .unwrap_or(0),
                title: text_of(&t, "title"),
                made_with: text_of(&t, "made_with"),
                world: text_of(world, "key"),
                commit: text_of(world, "commit"),
                ..About::default()
            },
            text: prose_of(&t, "text"),
            acts: tables(&t, "change")
                .iter()
                .map(|a| Answered {
                    title: text_of(a, "title"),
                    month: text_of(a, "month"),
                    things: integer(a, "things")
                        .and_then(|n| usize::try_from(n).ok())
                        .unwrap_or(0),
                    say: say(a),
                    why: prose_of(a, "why"),
                    but: tables(a, "but")
                        .iter()
                        .filter_map(|o| {
                            Some(Of {
                                say: say(o)?,
                                why: prose_of(o, "why"),
                                field: field_of(o),
                                called: text_of(o, "called"),
                                things: things_of(o.get("things")),
                            })
                        })
                        .collect(),
                })
                .collect(),
            otherwise: tables(&t, "otherwise")
                .iter()
                .map(|o| Otherwise {
                    month: text_of(o, "month"),
                    field: field_of(o),
                    sent: o.get("sent").cloned(),
                    now: o.get("now").cloned(),
                    said: text_of(o, "said"),
                    things: things_of(o.get("things")),
                })
                .collect(),
            also: things_of(t.get("also")),
        })
    }
}

impl Of {
    /// The field it is of, after the names of the things: `, Power`.
    fn part(&self) -> String {
        match (self.called.as_str(), &self.field) {
            (_, None) => String::new(),
            ("", Some(f)) => format!(", {f}"),
            (called, _) => format!(", {called}"),
        }
    }
}

/// How many became what.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Each {
    pub taken: usize,
    pub left: usize,
    pub asked: usize,
    /// Those nobody has said anything of.
    pub unsaid: usize,
    /// Those of which one part or another has a verdict of its own.
    pub part: usize,
}

/// How much became what: of the acts, and of the things they change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub acts: Each,
    pub things: Each,
    /// The things of the acts that are only taken in part.
    pub of_part: Each,
    /// Of the things that were taken, how many came to be something else.
    pub otherwise: usize,
    /// How many acts have something that nothing is said of.
    pub open: usize,
}

impl Each {
    /// How many it says that of.
    fn of(&mut self, say: Option<Say>) -> &mut usize {
        match say {
            Some(Say::Take) => &mut self.taken,
            Some(Say::Leave) => &mut self.left,
            Some(Say::Ask) => &mut self.asked,
            None => &mut self.unsaid,
        }
    }

    fn add(&mut self, other: Self) {
        self.taken += other.taken;
        self.left += other.left;
        self.asked += other.asked;
        self.unsaid += other.unsaid;
        self.part += other.part;
    }

    fn all(self) -> usize {
        self.taken + self.left + self.asked + self.unsaid + self.part
    }

    /// Them in words, each of them called `one`: *6 things taken, 3 left, 1 in part*.
    fn said(self, one: &str) -> String {
        let all = [
            (self.taken, "taken"),
            (self.left, "left"),
            (self.asked, "asked"),
            (self.unsaid, "not looked at yet"),
            (self.part, "in part"),
        ];
        let all = all.into_iter().filter(|a| a.0 > 0).enumerate();
        let said = all.map(|(i, (n, what))| match i {
            0 => format!("{} {what}", count(n, one)),
            _ => format!("{} {what}", number(n)),
        });
        said.collect::<Vec<_>>().join(", ")
    }
}

impl Counts {
    /// Whether nothing waits: all of it was looked at, and nothing is asked.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.things.unsaid == 0 && self.things.asked == 0
    }

    /// It in words, by its acts when there are several: *24 changes taken, 1 left, 2 in part (3
    /// things left, 1 asked), 2 things taken as something else*.
    #[must_use]
    pub fn said(&self) -> String {
        let mut out = if self.acts.all() == 1 {
            self.things.said("thing")
        } else {
            self.acts.said("change")
        };
        let of_part = self.of_part.said("thing");
        if self.acts.all() > 1 && !of_part.is_empty() {
            let _ = write!(out, " ({of_part})");
        }
        if self.otherwise > 0 {
            let things = count(self.otherwise, "thing");
            let _ = write!(out, ", {things} taken as something else");
        }
        out
    }
}

/// What of what was sent and is taken came to be otherwise in the world of `view`.
fn otherwise(sent: Sent<'_>, view: &View<'_>, work: &Work) -> Vec<Otherwise> {
    /// A field and a layer, and what is kept there of what was sent and of what is now.
    type Differs = (usize, Option<String>, [Option<Vec<u8>>; 2]);
    let mut by: BTreeMap<Differs, Called> = BTreeMap::new();
    let parts = sent.sum.acts.iter().enumerate();
    let parts: Vec<(usize, &Changed)> = parts
        .flat_map(|(n, all)| all.iter().map(move |p| (n, &p.changed)))
        .collect();
    let found = parts.par_iter().flat_map_iter(|(n, c)| {
        let name = sent.view.item_name(c.item);
        let left = |f: Option<&str>| work.act(*n).is_some_and(|a| a.verdicts.leaves(name, f));
        let there = view.item(name).map(|i| view.state(i, c.at));
        let is = there.as_ref().is_some_and(|s| s.present);
        let mut out = Vec::new();
        if is != c.there.1 {
            if !left(None) {
                let word = |there: bool| there.then(|| kept(Val::Bool(true)));
                out.push((None, [word(c.there.1), word(is)]));
            }
        } else if is {
            let state = sent.view.state(c.item, c.at);
            let whole = c.there == (false, true);
            let fields: Vec<_> = if whole {
                state.fields.iter().map(|f| f.name).collect()
            } else {
                c.fields.iter().map(|f| f.0).collect()
            };
            for f in fields {
                let field = sent.view.name(f);
                if left(Some(field)) {
                    continue;
                }
                let was = state.get(f).map(|s| sent.view.value(s.value));
                let now = there.as_ref().and_then(|s| {
                    let f = view.name_id(field)?;
                    Some(view.value(s.get(f)?.value))
                });
                let same = match (was, now) {
                    (Some(a), Some(b)) => tells_alike(&view.annals.schema, a, b),
                    (a, b) => a.is_none() && b.is_none(),
                };
                if !same {
                    out.push((Some(field.to_owned()), [was.map(kept), now.map(kept)]));
                }
            }
        }
        let called = (name.to_owned(), title(sent.view, sent.words, c.item, c.at));
        out.into_iter()
            .map(move |(f, v)| ((c.at, f, v), called.clone()))
    });
    for (key, (name, title)) in found.collect::<Vec<_>>() {
        by.entry(key).or_default().insert(name, title);
    }
    let value = |v: &Option<Vec<u8>>| v.as_ref().map(|v| Val::read(v).to_toml());
    by.into_iter()
        .map(|((at, field, [was, now]), things)| {
            let (was, now) = (value(&was), value(&now));
            let said = || {
                let there = |v: &Option<toml::Value>| match v {
                    Some(_) => "there",
                    None => "not there",
                };
                let Some(field) = &field else {
                    return Some(format!("{}, sent as {}", there(&now), there(&was)));
                };
                let item = sent.view.item(things.keys().next()?)?;
                let kind = sent.view.kind_of(item);
                let called = sent.words.field(sent.view, kind, field, at);
                let reads = |v: &Option<toml::Value>| {
                    sent.words.reads(sent.view, item, at, field, v.as_ref())
                };
                let (is, came) = (reads(&now), reads(&was));
                Some(match (is == came, now.as_ref().zip(was.as_ref())) {
                    (true, Some((now, was))) => {
                        format!("{called}: {is}, {}", apart(&view.annals.schema, now, was))
                    }
                    _ => format!("{called}: {is}, sent as {came}"),
                })
            };
            Otherwise {
                month: view.annals.layers[at].id.clone(),
                said: parcel::line(&said().unwrap_or_default()),
                sent: was,
                now,
                field,
                things,
            }
        })
        .collect()
}

/// What is otherwise in `now` than in `was`, which read the same: the parts nobody is shown.
fn apart(schema: &Schema, now: &toml::Value, was: &toml::Value) -> String {
    let (Some(now), Some(was)) = (now.as_table(), was.as_table()) else {
        return "sent as another that reads the same".to_owned();
    };
    let names: BTreeSet<&String> = now.keys().chain(was.keys()).collect();
    let word =
        |v: Option<&toml::Value>| v.map_or_else(|| "nothing".to_owned(), ToString::to_string);
    let parts = names.into_iter().filter(|k| !schema.is_noted(k));
    let parts = parts.filter(|k| now.get(*k) != was.get(*k));
    let parts = parts.map(|k| {
        let (now, was) = (word(now.get(k)), word(was.get(k)));
        format!("its {k} {now}, sent as {was}")
    });
    parts.collect::<Vec<_>>().join("; ")
}

/// The things the acts of whoever keeps the world changed, but for those told already.
fn also(told: &[Otherwise], view: &View<'_>, work: &Work) -> Called {
    let own = work.acts().enumerate().skip(work.received());
    let mut out = Called::new();
    if own.len() == 0 {
        return out;
    }
    let words = view.annals.words().with(view);
    for (n, act) in own {
        let at = view.annals.layer(&act.month).unwrap_or(0);
        for i in work.items_of(n) {
            let name = view.item_name(i);
            if !told.iter().any(|o| o.things.contains_key(name)) {
                out.insert(name.to_owned(), title(view, &words, i, at));
            }
        }
    }
    out
}

/// What a person calls `item`; empty when that is its own name.
fn title(view: &View<'_>, words: &Words, item: ItemId, at: usize) -> String {
    let own = view.item_name(item);
    let called = called(view, words, item, at);
    match called.strip_suffix(&format!(" ({own})")) {
        Some(t) => parcel::line(t),
        None => String::new(),
    }
}

/// `v` as it is kept.
fn kept(v: Val<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    encode(&v.to_toml(), &mut out);
    out
}

/// `things` by name, so many of them at most.
fn who(things: &Called, most: usize) -> String {
    let one = |(name, title): (&String, &String)| match title.as_str() {
        "" => name.clone(),
        t => format!("{t} ({name})"),
    };
    let all: Vec<String> = things.iter().map(one).collect();
    some(&all, most)
}

fn because(why: &str) -> String {
    match why.trim() {
        "" => String::new(),
        why => format!(": {}", why.replace('\n', " ")),
    }
}

fn capital(word: &str) -> String {
    let mut all = word.chars();
    let first = all.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + all.as_str()
}

fn put(t: &mut toml::Table, k: &str, v: &str) {
    if !v.is_empty() {
        t.insert(k.to_owned(), v.into());
    }
}

fn whole(n: usize) -> toml::Value {
    i64::try_from(n).unwrap_or(i64::MAX).into()
}

fn things_to(all: &Called) -> toml::Value {
    let all = all.iter().map(|(k, v)| (k.clone(), v.as_str().into()));
    toml::Table::from_iter(all).into()
}

/// Things as a table of what each is called, or, by hand, as a list of their names.
fn things_of(v: Option<&toml::Value>) -> Called {
    if let Some(all) = v.and_then(toml::Value::as_array) {
        let all = all.iter().filter_map(toml::Value::as_str);
        return all.map(|t| (parcel::line(t), String::new())).collect();
    }
    let all = v.and_then(toml::Value::as_table).into_iter().flatten();
    let one = |(k, v): (&String, &toml::Value)| {
        (
            parcel::line(k),
            parcel::line(v.as_str().unwrap_or_default()),
        )
    };
    all.map(one).collect()
}

fn text_of(t: &toml::Table, k: &str) -> String {
    let v = t.get(k).and_then(toml::Value::as_str);
    parcel::line(v.unwrap_or_default())
}

fn prose_of(t: &toml::Table, k: &str) -> String {
    let v = t.get(k).and_then(toml::Value::as_str);
    parcel::prose(v.unwrap_or_default())
}

fn field_of(t: &toml::Table) -> Option<String> {
    Some(text_of(t, "field")).filter(|f| !f.is_empty())
}
