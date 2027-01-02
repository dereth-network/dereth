//! A person's changes, as the acts that made them: an edit, a thing made, taken out or moved to
//! another month, a rule over a thousand things, each at a layer, and each with its reason.
//!
//! The acts are what is kept. The draft, the rows they make of a world, is worked out from them,
//! so an act can be changed or dropped long after it was done and what came after it is done again
//! over the new one ([`Work::change_act`]); and the same acts can be done over a world that has
//! moved on since ([`Work::read`]), which tells what of it they no longer find as it was.
//!
//! An act that changes a field remembers what it read before. Done again where it reads something
//! else, a list keeps what else has become of it, with what the act did to it done to that; of
//! anything else the act's word stands.
//!
//! A person edits a thing field by field, and has changed one thing: what goes on with the thing
//! the last act edited or made is part of that act ([`Act::with`]), and is taken back by itself all
//! the same. Acts that are one idea can be made one ([`Work::join`]).
//!
//! The first acts of a piece of work can be someone else's ([`Work::receive`]): what they sent, to
//! whoever keeps the world. Those stay as they came, each with what is said of it
//! ([`Work::judge`]), and what is left or asked of them isn't done.
//!
//! What a world has by itself as an act makes it, because the change was taken in before, is done
//! already: an act done again leaves that alone, and does the rest ([`Work::there`]).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use dereth_pack::borrowed::{Borrowed, BORROWED};
use dereth_pack::lineage::Take;
use rayon::prelude::*;

use crate::already;
use crate::brought::{is_digest, Borrows, Brought, Numbers, Place, Says};
use crate::change::Came;
use crate::compile::{kind_of, Does, NONE};
use crate::draft::{Draft, Hand, How, Question, Reason, Refused, View, Why};
use crate::intern::small;
use crate::lists::{carry, Entry};
use crate::outcome::Outcome;
use crate::renumbered::Moves;
use crate::rule::{Deed, Fate, Rule};
use crate::run::{Read, State};
use crate::scores::settle;
use crate::store::{layer_place, Annals, ItemId, NameId, Row, RowId, ValueId};
use crate::timeline::Timeline;
use crate::value::{encode, Val};
use crate::verdict::{Say, Verdict, Verdicts};

/// Which act of a piece of work it is, whatever becomes of its place there and of what it says.
/// Two acts that do the same are equal, whichever they are.
#[derive(Clone, Copy, Debug, Default)]
pub struct Id(u64);

impl PartialEq for Id {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Id {
    /// One no act of this program has had.
    fn new() -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        Self(LAST.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

/// One thing a person did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Act {
    /// Which it is; given when it is done.
    pub id: Id,
    /// The layer it was done at.
    pub month: String,
    /// The layer it ends before: from there on what it touched is as it would be without it.
    pub until: Option<String>,
    /// What it does holds past the worlds on file after its layer, to the next that says
    /// something else; without, a world on file that has it otherwise stands.
    pub stays: bool,
    /// What it is called in a list; empty, what it does is said instead.
    pub title: String,
    /// Why; empty, for the reason of the whole work.
    pub why: Reason,
    /// The pack its rows go in; `None`, where the thing's rows are, else the layer's last.
    pub pack: Option<String>,
    pub what: What,
    /// What is said of it, when it is someone else's.
    pub verdicts: Verdicts,
}

/// What an act does.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Fields of a thing that is there read so from here on.
    Set {
        item: String,
        fields: Vec<Turn>,
    },
    /// A new thing comes: as another stands here, or stood last, when it is like one, and then
    /// with these fields.
    Make {
        item: String,
        like: Option<String>,
        fields: Vec<Turn>,
    },
    /// The thing is taken out from here on.
    TakeOut {
        item: String,
    },
    /// The layer says nothing of the thing.
    PutBack {
        item: String,
    },
    /// The thing first comes at this layer.
    Bring {
        item: String,
    },
    /// What the thing is here (a field of it, or `None`, that it is there or isn't) holds past the
    /// worlds on file.
    Hold {
        item: String,
        field: Option<String>,
    },
    /// The world on file at this layer stands after all.
    Yield {
        item: String,
        field: Option<String>,
    },
    /// The file `path` that a pack brings besides its rows reads `now` from here on; `None`, there
    /// is none. What is in it has the `numbers`.
    File {
        path: String,
        /// What it was when the act was done.
        was: Option<Says>,
        now: Option<Says>,
        numbers: Numbers,
        /// Where what it borrows from other months is.
        borrowed: Borrows,
    },
    Rule(Rule),
    /// Several things done as one.
    Several(Vec<What>),
}

impl Default for What {
    fn default() -> Self {
        Self::Several(Vec::new())
    }
}

/// A field that turns from one value to another; `None`, there is none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Turn {
    pub field: String,
    /// What it was when the act was done.
    pub was: Option<toml::Value>,
    pub now: Option<toml::Value>,
    /// Someone else has made it what it was since the act was first done, and nobody has said yet
    /// which of the two stands.
    pub since: Option<Since>,
}

/// What a field was when an act first set it, before someone else changed it too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Since {
    pub was: Option<toml::Value>,
}

/// A field an act sets that no longer read as it did when the act was first done, nor as the act
/// makes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub act: usize,
    pub item: String,
    pub turn: Turn,
    /// What it reads in this world.
    pub theirs: Option<toml::Value>,
    /// Whether both changes are in: the list as it is now, with the act's change done to it.
    pub both: bool,
}

/// A step a person can take back.
#[derive(Clone, Debug, PartialEq)]
enum Move {
    Did(Box<Act>),
    /// The acts from `n` on, before and after.
    Again {
        n: usize,
        was: Vec<Act>,
        now: Vec<Act>,
    },
    /// What acts are called and why they were done, each by its place, before and after.
    Said {
        was: Vec<(usize, String, Reason)>,
        now: Vec<(usize, String, Reason)>,
    },
    /// What is said of acts, before and after.
    Judged {
        was: Vec<(usize, Verdicts)>,
        now: Vec<(usize, Verdicts)>,
    },
}

/// An act, and what came of doing it.
#[derive(Clone, Debug, PartialEq)]
struct Done {
    act: Act,
    /// Whether it changed anything: then it is a step of the draft.
    step: bool,
    refused: Option<Refused>,
}

/// A person's changes.
#[derive(Clone, Debug, Default)]
pub struct Work {
    draft: Draft,
    acts: Vec<Done>,
    /// How many of the first acts someone else sent, and what is said back to all of it.
    received: usize,
    reply: String,
    /// What came of the first acts, so many of them, for whoever sent them.
    came: Arc<Outcome>,
    sent: usize,
    moves: Vec<Move>,
    back: Vec<Move>,
}

/// Told of each field an act sets: its thing, the field, and what it reads before the act; and
/// whether the thing is one the act was to make, and the world has it by itself.
type Looks<'a> = &'a mut dyn FnMut(&str, &mut Turn, Option<&toml::Value>, bool);

/// The place of act `n`'s reason in the draft: after the whole work's own.
fn why_of(n: usize) -> Result<Why, Refused> {
    u16::try_from(n + 1)
        .ok()
        .filter(|w| *w < u16::MAX)
        .map(Why)
        .ok_or_else(|| "there are too many changes for one change set".to_owned())
}

/// The layer called `id`, which a change is made in.
fn month(annals: &Annals, id: &str) -> Result<usize, Refused> {
    let at = annals
        .layer(id)
        .ok_or_else(|| format!("the world has no month {id}"))?;
    let of = |n: usize| {
        let l = &annals.layers[n];
        let when = crate::words::month(l);
        match l.title.as_str() {
            "" => when,
            title => format!("{title} ({when})"),
        }
    };
    let Some(begun) = annals.begun.as_ref().filter(|_| annals.layers[at].others) else {
        return Ok(at);
    };
    let own = annals.layers.iter().position(|l| !l.others);
    let instead = own.map_or_else(String::new, |n| format!(". Make the change in {}", of(n)));
    Err(format!("{} belongs to {}{instead}", of(at), begun.title))
}

/// Whether two values, or none, are the same.
pub(crate) fn alike(a: Option<&toml::Value>, b: Option<&toml::Value>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            let (mut x, mut y) = (Vec::new(), Vec::new());
            encode(a, &mut x);
            encode(b, &mut y);
            Val::read(&x).same(Val::read(&y))
        }
        (a, b) => a.is_none() && b.is_none(),
    }
}

impl What {
    /// The thing it is about; `None` when that may be any.
    #[must_use]
    pub fn item(&self) -> Option<&str> {
        match self {
            Self::Set { item, .. }
            | Self::Make { item, .. }
            | Self::TakeOut { item }
            | Self::PutBack { item }
            | Self::Bring { item }
            | Self::Hold { item, .. }
            | Self::Yield { item, .. } => Some(item),
            Self::File { .. } | Self::Rule(_) | Self::Several(_) => None,
        }
    }

    /// The files that a pack brings besides its rows and that it changes, by their paths there.
    #[must_use]
    pub fn paths(&self) -> Vec<&str> {
        match self {
            Self::File { path, .. } => vec![path],
            Self::Several(all) => all.iter().flat_map(Self::paths).collect(),
            _ => Vec::new(),
        }
    }

    /// Whether it changes a file that a pack brings besides its rows, `path` or, for `None`, any.
    #[must_use]
    pub fn files(&self, path: Option<&str>) -> bool {
        match self {
            Self::File { path: p, .. } => path.is_none_or(|path| path == p),
            Self::Several(all) => all.iter().any(|w| w.files(path)),
            _ => false,
        }
    }

    /// The things it names, and the files, each with `true`.
    fn names<'a>(&'a self, out: &mut BTreeSet<(bool, &'a str)>) {
        match self {
            Self::Set { item, .. }
            | Self::Make { item, .. }
            | Self::TakeOut { item }
            | Self::PutBack { item }
            | Self::Bring { item }
            | Self::Hold { item, .. }
            | Self::Yield { item, .. } => {
                out.insert((false, item));
            }
            Self::File { path, .. } => {
                out.insert((true, path));
            }
            // It looks for its things itself, whenever it is done.
            Self::Rule(_) => {}
            Self::Several(all) => all.iter().for_each(|w| w.names(out)),
        }
    }

    fn borrows(&self) -> bool {
        match self {
            Self::File { borrowed, .. } => !borrowed.is_empty(),
            Self::Several(all) => all.iter().any(Self::borrows),
            _ => false,
        }
    }

    /// It with the file that `next` changes as that leaves it, when it changes that itself;
    /// `Some(None)` when nothing is left of it.
    #[allow(clippy::option_option)] // not one with it, nothing any more, or this
    fn with_file(&self, next: &Self) -> Option<Option<Self>> {
        match (self, next) {
            (
                Self::File {
                    path,
                    was,
                    numbers: had,
                    borrowed: lent,
                    ..
                },
                Self::File {
                    path: p,
                    now,
                    numbers,
                    borrowed,
                    ..
                },
            ) if path == p => {
                let mut lent = lent.clone();
                lent.extend(borrowed.clone());
                let mut all = had.clone();
                for (kind, more) in numbers {
                    all.entry(kind.clone()).or_default().extend(more.clone());
                }
                Some((was != now).then(|| Self::File {
                    path: path.clone(),
                    was: was.clone(),
                    now: now.clone(),
                    numbers: all,
                    borrowed: lent,
                }))
            }
            (Self::Several(all), Self::File { .. }) => {
                let k = all.iter().rposition(|w| w.with_file(next).is_some())?;
                let mut all = all.clone();
                match all[k].with_file(next)? {
                    Some(w) => all[k] = w,
                    None => drop(all.remove(k)),
                }
                Some((!all.is_empty()).then_some(Self::Several(all)))
            }
            _ => None,
        }
    }

    /// It with `next` done right after, when that goes on with the one thing it edits or makes;
    /// `Some(None)` when it leaves the thing as it was then.
    #[allow(clippy::option_option)] // not one with it, nothing any more, or this
    fn with(&self, next: &Self) -> Option<Option<Self>> {
        let Self::Set {
            item: of,
            fields: more,
        } = next
        else {
            return self.with_file(next);
        };
        let turned = |fields: &[Turn]| {
            let mut out = fields.to_vec();
            for t in more {
                match out.iter_mut().find(|o| o.field == t.field) {
                    Some(o) => {
                        o.now.clone_from(&t.now);
                        // Whoever types it again has said which stands.
                        o.since = None;
                    }
                    None => out.push(t.clone()),
                }
            }
            out
        };
        match self {
            Self::Set { item, fields } if item == of => {
                let mut fields = turned(fields);
                fields.retain(|t| !alike(t.was.as_ref(), t.now.as_ref()));
                let item = item.clone();
                Some((!fields.is_empty()).then_some(Self::Set { item, fields }))
            }
            Self::Make { item, like, fields } if item == of => Some(Some(Self::Make {
                item: item.clone(),
                like: like.clone(),
                fields: turned(fields),
            })),
            _ => None,
        }
    }

    /// The things it makes, by name.
    fn makes(&self) -> Box<dyn Iterator<Item = &str> + '_> {
        match self {
            Self::Make { item, .. } => Box::new(std::iter::once(item.as_str())),
            Self::Several(all) => Box::new(all.iter().flat_map(Self::makes)),
            _ => Box::new(std::iter::empty()),
        }
    }

    /// Every one of `all`, those that go on with a thing another edits or makes as one with it.
    fn one(all: impl IntoIterator<Item = Self>) -> Self {
        let mut out: Vec<Self> = Vec::new();
        for next in all {
            // Only past what is about other things: a rule, or the thing put back, stays between
            // what was done before it and after.
            let near = out
                .iter()
                .rposition(|w| w.item().is_none() || w.item() == next.item());
            match near.and_then(|k| Some((k, out[k].with(&next)?))) {
                Some((k, Some(joined))) => out[k] = joined,
                Some((k, None)) => drop(out.remove(k)),
                None => out.push(next),
            }
        }
        match out.len() {
            1 => out.remove(0),
            _ => Self::Several(out),
        }
    }
}

impl Act {
    /// The act with `next` as a part of it, when that goes on with the one thing this one edits or
    /// makes, in the same month, and has nothing to say for itself; `Some(None)` when the thing is
    /// as it was before both. What goes on with an act that stays does too.
    #[must_use]
    #[allow(clippy::option_option)] // not one with it, nothing any more, or this
    pub fn with(&self, next: &Self) -> Option<Option<Self>> {
        let place = |a: &Self| (a.month.clone(), a.until.clone(), a.pack.clone());
        let mute = next.title.is_empty() && next.why == Reason::default();
        if !mute || place(self) != place(next) || (next.stays && !self.stays) {
            return None;
        }
        let what = self.what.with(&next.what)?;
        Some(what.map(|what| Self {
            what,
            ..self.clone()
        }))
    }

    /// Whether it does what `other` does, wherever each of them found the world.
    pub(crate) fn does_as(&self, other: &Self) -> bool {
        fn turns(a: &[Turn], b: &[Turn]) -> bool {
            let same = |(a, b): (&Turn, &Turn)| (&a.field, &a.now) == (&b.field, &b.now);
            a.len() == b.len() && a.iter().zip(b).all(same)
        }
        fn alike(a: &What, b: &What) -> bool {
            match (a, b) {
                (What::Set { item, fields }, What::Set { item: i, fields: f }) => {
                    item == i && turns(fields, f)
                }
                (
                    What::Make { item, like, fields },
                    What::Make {
                        item: i,
                        like: l,
                        fields: f,
                    },
                ) => (item, like) == (i, l) && turns(fields, f),
                (
                    What::File {
                        path,
                        now,
                        numbers,
                        borrowed,
                        ..
                    },
                    What::File {
                        path: p,
                        now: n,
                        numbers: m,
                        borrowed: b,
                        ..
                    },
                ) => (path, now, numbers, borrowed) == (p, n, m, b),
                (What::Several(all), What::Several(a)) => {
                    all.len() == a.len() && all.iter().zip(a).all(|(a, b)| alike(a, b))
                }
                (a, b) => a == b,
            }
        }
        fn place(a: &Act) -> (&str, Option<&str>, Option<&str>, bool) {
            (&a.month, a.until.as_deref(), a.pack.as_deref(), a.stays)
        }
        place(self) == place(other) && alike(&self.what, &other.what)
    }

    /// The act once it is said which stands of a field of `item` that someone else has changed too:
    /// what it says, when `mine`, else theirs; then it says nothing of the field any more. `None`
    /// when that was all it did.
    #[must_use]
    pub fn settled(&self, item: &str, field: &str, mine: bool) -> Option<Self> {
        fn walk(what: &What, item: &str, field: &str, mine: bool) -> Option<What> {
            let settled = |fields: &[Turn]| -> Vec<Turn> {
                let is = |t: &&Turn| t.field != field || mine;
                let mut fields: Vec<Turn> = fields.iter().filter(is).cloned().collect();
                for t in fields.iter_mut().filter(|t| t.field == field) {
                    t.since = None;
                }
                fields
            };
            match what {
                What::Set { item: i, fields } if i == item => {
                    let (item, fields) = (i.clone(), settled(fields));
                    (!fields.is_empty()).then_some(What::Set { item, fields })
                }
                What::Make {
                    item: i,
                    like,
                    fields,
                } if i == item => Some(What::Make {
                    item: i.clone(),
                    like: like.clone(),
                    fields: settled(fields),
                }),
                What::Several(all) => {
                    let left = all.iter().filter_map(|w| walk(w, item, field, mine));
                    let left: Vec<What> = left.collect();
                    (!left.is_empty()).then_some(What::Several(left))
                }
                other => Some(other.clone()),
            }
        }
        let what = walk(&self.what, item, field, mine)?;
        Some(Self {
            what,
            ..self.clone()
        })
    }
}

impl Work {
    /// Changes by the person called `by`.
    #[must_use]
    pub fn by(by: &str) -> Self {
        let mut out = Self::default();
        out.draft.by = by.to_owned();
        out
    }

    /// Names the person whose changes they are: whom the rows they make are said to be by.
    pub fn sign(&mut self, by: &str) {
        by.clone_into(&mut self.draft.by);
    }

    /// The rows the acts make.
    #[must_use]
    pub fn draft(&self) -> &Draft {
        &self.draft
    }

    /// The world with the changes in.
    #[must_use]
    pub fn over<'a>(&'a self, annals: &'a Annals) -> View<'a> {
        View {
            annals,
            draft: &self.draft,
        }
    }

    /// Its acts that did something, each by its place, with the layer they did it at.
    pub(crate) fn steps(&self, annals: &Annals) -> Vec<(usize, usize)> {
        let acts = self.acts.iter().enumerate().filter(|(_, d)| d.step);
        acts.filter_map(|(n, d)| Some((n, annals.layer(&d.act.month)?)))
            .collect()
    }

    /// The reason of every act that gives none of its own.
    #[must_use]
    pub fn reason(&self) -> Reason {
        self.draft.reason(Why(0))
    }

    /// Give every act that says none of its own this reason.
    pub fn say(&mut self, reason: Reason) {
        self.draft.say(Why(0), reason);
    }

    /// All of it so far is what someone else sent, and nothing of that is undone.
    pub fn receive(&mut self) {
        self.moves.clear();
        self.back.clear();
        self.received = self.acts.len();
        self.draft.theirs = Some(small(self.received));
    }

    /// How many of the first acts someone else sent.
    #[must_use]
    pub fn received(&self) -> usize {
        self.received
    }

    /// What whoever keeps the world says to all of what someone sent.
    #[must_use]
    pub fn reply(&self) -> &str {
        &self.reply
    }

    /// Says `text` to all of what someone sent.
    pub fn say_back(&mut self, text: &str) {
        text.trim().clone_into(&mut self.reply);
    }

    /// The acts, in the order they are done.
    pub fn acts(&self) -> impl DoubleEndedIterator<Item = &Act> + ExactSizeIterator + '_ {
        self.acts.iter().map(|d| &d.act)
    }

    #[must_use]
    pub fn act(&self, n: usize) -> Option<&Act> {
        self.acts.get(n).map(|d| &d.act)
    }

    /// The number `act` has now, when it is still there and does what it did then.
    #[must_use]
    pub fn number_of(&self, act: &Act) -> Option<usize> {
        let mut acts = self.acts.iter();
        let n = acts.position(|d| d.act.id.0 == act.id.0)?;
        self.acts[n].act.does_as(act).then_some(n)
    }

    /// How many acts make the layer `at` another than `then` did, which were the acts of the same
    /// piece of work once: those done since, those that do something else by now, and those that
    /// are there no more.
    #[must_use]
    pub fn since(&self, annals: &Annals, then: &[Act], at: usize) -> usize {
        let reaches = |a: &&Act| annals.layer(&a.month).is_some_and(|l| l <= at);
        let same = |a: &Act, b: &Act| a.verdicts.leaves_as(&b.verdicts) && a.does_as(b);
        let now: Vec<&Act> = self.acts().filter(reaches).collect();
        let was: Vec<&Act> = then.iter().filter(reaches).collect();
        // What a person does comes after what they did: nearly all is as it was.
        let begin = now.iter().zip(&was).take_while(|(a, b)| same(a, b)).count();
        let mut left: HashMap<(&str, Option<&str>), Vec<&Act>> = HashMap::new();
        for a in &was[begin..] {
            left.entry((&a.month, a.what.item())).or_default().push(a);
        }
        let mut news: Vec<&Act> = Vec::new();
        for a in &now[begin..] {
            let alike = left.get_mut(&(&a.month, a.what.item()));
            let there = alike.and_then(|all| {
                let i = all.iter().position(|b| same(a, b))?;
                Some(all.swap_remove(i))
            });
            if there.is_none() {
                news.push(a);
            }
        }
        // One that does something else is still the one it was.
        let ids: HashSet<u64> = news.iter().map(|a| a.id.0).collect();
        let gone = left.into_values().flatten();
        news.len() + gone.filter(|a| !ids.contains(&a.id.0)).count()
    }

    /// Why act `n` couldn't be done, when it couldn't.
    #[must_use]
    pub fn refused(&self, n: usize) -> Option<&str> {
        self.acts.get(n)?.refused.as_deref()
    }

    /// The act that made the field `name` of `item` what the changes have it at layer `at`, or
    /// (`None`) made the thing or took it out there.
    #[must_use]
    pub fn act_of(&self, item: ItemId, at: usize, name: Option<NameId>) -> Option<usize> {
        Self::of_why(self.draft.why(item, at, name)?)
    }

    /// The act whose reason `why` is; `None` when it is the whole change's own.
    pub(crate) fn of_why(why: Why) -> Option<usize> {
        usize::from(why.0).checked_sub(1)
    }

    /// The last act that did something to `item` at layer `at`; without a layer, at any.
    pub(crate) fn last_on(&self, item: ItemId, at: Option<usize>) -> Option<usize> {
        let step = self.draft.last_step_on(item, at)?;
        let acts = self.acts.iter().enumerate();
        acts.filter(|(_, d)| d.step).nth(step).map(|(n, _)| n)
    }

    /// The things act `n` was to do something to and that the world has by itself as it makes them:
    /// it was taken in before, or somebody else has made it.
    #[must_use]
    pub fn there(&self, annals: &Annals, n: usize) -> BTreeSet<ItemId> {
        let Some(act) = self.act(n) else {
            return BTreeSet::new();
        };
        let none = Outcome::default();
        let came = self.outcome(n).unwrap_or(&none);
        already::there(&self.over(annals), n, act, came)
    }

    /// What came of act `n` for whoever sent it, when someone did and says so.
    fn outcome(&self, n: usize) -> Option<&Outcome> {
        outcome(&self.came, self.sent, n)
    }

    /// The things act `n` changed.
    #[must_use]
    pub fn items_of(&self, n: usize) -> Vec<ItemId> {
        if !self.acts.get(n).is_some_and(|d| d.step) {
            return Vec::new();
        }
        let step = self.acts[..n].iter().filter(|d| d.step).count();
        self.draft.items_of_step(step)
    }

    // ---- doing -----------------------------------------------------------------------------------

    /// Do `act` after the others; whether it changed anything. One that doesn't isn't kept, and one
    /// that goes on with the thing the last edited or made is a part of that from here on.
    ///
    /// # Errors
    /// A layer or a pack the world hasn't got, or what the act does refused: nothing is done.
    pub fn act_on(&mut self, annals: &Annals, act: Act) -> Result<bool, Refused> {
        let mut act = Act {
            id: Id::new(),
            ..act
        };
        let n = self.acts.len();
        self.look(annals, (n, false), &mut act, &mut |_, _, _, _| {})?;
        // What is done to a file goes on with whatever changed that last: a person makes a look, and
        // has made one thing when they come back to it after another.
        let path = match &act.what {
            What::File { path, .. } => Some(path.as_str()),
            _ => None,
        };
        let own = self.acts.get(self.received..).unwrap_or_default();
        let last = match path {
            Some(p) => own.iter().rposition(|d| d.act.what.files(Some(p))),
            None => None,
        };
        let last = last.map_or(n.saturating_sub(1), |k| self.received + k);
        let own = self.acts.get(last).filter(|_| last >= self.received);
        let before = own.filter(|d| d.refused.is_none());
        if let Some(joined) = before.and_then(|d| d.act.with(&act)) {
            if let What::Set { fields, .. } = &act.what {
                let same = |t: &Turn| alike(t.was.as_ref(), t.now.as_ref());
                if fields.iter().all(same) {
                    return Ok(false);
                }
            }
            match joined {
                Some(joined) => self.change_act(annals, last, joined)?,
                None => self.drop_act(annals, last),
            }
            return Ok(true);
        }
        if !self.perform(annals, (n, false), &act)? {
            return Ok(false);
        }
        self.moves.push(Move::Did(Box::new(act.clone())));
        self.back.clear();
        self.acts.push(Done {
            act,
            step: true,
            refused: None,
        });
        Ok(true)
    }

    /// Do `act` in the place of the last one done, as one step with it: a hand still moving.
    /// Whether it changed anything; one that doesn't isn't kept, and neither is the last.
    ///
    /// # Errors
    /// As [`Work::act_on`]; then the last act stands as it was.
    pub fn act_again(&mut self, annals: &Annals, act: Act) -> Result<bool, Refused> {
        let end = self.acts.len();
        match self.moves.last().cloned() {
            Some(Move::Did(last)) => {
                self.moves.pop();
                self.take_last();
                let out = self.act_on(annals, act);
                if out.is_err() {
                    let _ = self.act_on(annals, *last);
                }
                out
            }
            // The last one became a part of the act before it.
            Some(Move::Again { n, was, now })
                if n + now.len() == end && (was.len() == 1 || act.what.files(None)) =>
            {
                self.moves.pop();
                self.put_tail(annals, n, &was);
                let out = self.act_on(annals, act);
                if out.is_err() {
                    self.put_tail(annals, n, &now);
                    self.moves.push(Move::Again { n, was, now });
                }
                out
            }
            _ => self.act_on(annals, act),
        }
    }

    /// Put `act` in the place of act `n`, and do those after it again. An act that can't be done
    /// any more stays in the list, refused.
    ///
    /// # Errors
    /// The act itself refused: then nothing is changed.
    pub fn change_act(&mut self, annals: &Annals, n: usize, act: Act) -> Result<(), Refused> {
        if n >= self.acts.len() {
            return Err("that change doesn't exist".to_owned());
        }
        let was = self.tail(n);
        let mut act = Act {
            id: was[0].id,
            ..act
        };
        self.cut(n);
        // One that makes the thing it made before is that one, done again.
        let again = act
            .what
            .makes()
            .all(|i| was[0].what.makes().any(|w| w == i));
        let looked = self.look(annals, (n, again), &mut act, &mut |_, _, _, _| {});
        match looked.and_then(|()| self.perform(annals, (n, again), &act)) {
            Ok(step) => self.acts.push(Done {
                act,
                step,
                refused: None,
            }),
            Err(e) => {
                self.again(annals, was);
                return Err(e);
            }
        }
        self.again(annals, was[1..].to_vec());
        self.moved(n, was);
        Ok(())
    }

    /// Leave act `n` out, and do those after it again.
    pub fn drop_act(&mut self, annals: &Annals, n: usize) {
        self.drop_acts(annals, &[n]);
    }

    /// Leave these acts out, and do those after the first of them again; the things that may read
    /// otherwise. What someone else sent stays in the list, and is said to be left.
    pub fn drop_acts(&mut self, annals: &Annals, all: &[usize]) -> Vec<ItemId> {
        let left = Verdict {
            say: Say::Leave,
            ..Verdict::default()
        };
        let sent = all.iter().filter(|n| **n < self.received);
        let sent: Vec<_> = sent.map(|n| (*n, left.clone())).collect();
        let mut touched = self.judge(annals, &sent);
        let received = self.received;
        let own = all.iter().copied().filter(|n| *n >= received);
        touched.extend(self.sift(annals, own, &|n, act| {
            (!all.contains(&n)).then(|| act.clone())
        }));
        touched
    }

    /// Say these verdicts of acts someone else sent, each by its act: what is left or asked of an
    /// act isn't done any more, and what is taken is. The things that may read otherwise.
    pub fn judge(&mut self, annals: &Annals, all: &[(usize, Verdict)]) -> Vec<ItemId> {
        self.judge_each(annals, &[all])
    }

    /// [`Work::judge`] for several said one after the other: each is taken back by itself, and what
    /// is to be done again for them is done once.
    pub fn judge_each(&mut self, annals: &Annals, steps: &[&[(usize, Verdict)]]) -> Vec<ItemId> {
        self.rejudge(annals, steps, Verdicts::say)
    }

    /// Say nothing any more of these: things of acts (none: the whole act), or a field of them. As
    /// [`Work::judge`].
    pub fn unjudge(&mut self, annals: &Annals, all: &[(usize, Verdict)]) -> Vec<ItemId> {
        self.rejudge(annals, &[all], |verdicts, v| {
            verdicts.unsay(&v.things, v.field.as_deref());
        })
    }

    /// Every verdict of each of `steps` given to those of its act by `change`.
    fn rejudge(
        &mut self,
        annals: &Annals,
        steps: &[&[(usize, Verdict)]],
        change: impl Fn(&mut Verdicts, Verdict),
    ) -> Vec<ItemId> {
        let mut said: BTreeMap<usize, Verdicts> = BTreeMap::new();
        let mut any = false;
        for step in steps {
            let sent = step.iter().filter(|v| v.0 < self.received);
            let acts: BTreeSet<usize> = sent.clone().map(|v| v.0).collect();
            for n in &acts {
                let of = || self.acts[*n].act.verdicts.clone();
                said.entry(*n).or_insert_with(of);
            }
            let of = |said: &BTreeMap<usize, Verdicts>| -> Vec<(usize, Verdicts)> {
                acts.iter().map(|n| (*n, said[n].clone())).collect()
            };
            let was = of(&said);
            for (n, v) in sent {
                if let Some(verdicts) = said.get_mut(n) {
                    change(verdicts, v.clone());
                }
            }
            let now = of(&said);
            if was != now {
                self.moves.push(Move::Judged { was, now });
                any = true;
            }
        }
        if !any {
            return Vec::new();
        }
        self.back.clear();
        let said: Vec<_> = said.into_iter().collect();
        self.judged(annals, &said)
    }

    /// These verdicts are what is said of their acts; from the first that does something else for
    /// it on, all are done again.
    fn judged(&mut self, annals: &Annals, all: &[(usize, Verdicts)]) -> Vec<ItemId> {
        let does_else = |(n, v): &&(usize, Verdicts)| !self.acts[*n].act.verdicts.leaves_as(v);
        let first = all.iter().filter(does_else).map(|v| v.0).min();
        let tail = first.map(|n| (n, self.tail(n)));
        for (n, v) in all {
            self.acts[*n].act.verdicts.clone_from(v);
        }
        let Some((n, mut tail)) = tail else {
            return Vec::new();
        };
        for (k, v) in all.iter().filter(|v| v.0 >= n) {
            tail[k - n].verdicts.clone_from(v);
        }
        self.put_tail(annals, n, &tail)
    }

    /// Make these acts one, in the place of the first: with the first title and the first reason any
    /// of them gives. The things they are about, all of which read as they did.
    ///
    /// # Errors
    /// Acts of several months, a change of the same things between them, or one that would do
    /// something else once they are before it.
    pub fn join(&mut self, annals: &Annals, all: &[usize]) -> Result<Vec<ItemId>, Refused> {
        let mut all: Vec<usize> = all.to_vec();
        all.retain(|n| *n < self.acts.len());
        all.sort_unstable();
        all.dedup();
        let [first, rest @ ..] = &all[..] else {
            return Ok(Vec::new());
        };
        if rest.is_empty() {
            return Ok(Vec::new());
        }
        if *first < self.received {
            return Err("changes that someone sent you can't be combined".to_owned());
        }
        let chosen: Vec<&Act> = all.iter().map(|n| &self.acts[*n].act).collect();
        let place = |a: &Act| (a.month.clone(), a.until.clone(), a.pack.clone());
        if !chosen.iter().all(|a| place(a) == place(chosen[0])) {
            return Err(
                "only changes with the same month and end month can be combined".to_owned(),
            );
        }
        if !chosen.iter().all(|a| a.stays == chosen[0].stays) {
            return Err(
                "changes can only be combined if “Keep in reference worlds too” is on for all \
                 of them or none"
                    .to_owned(),
            );
        }
        if all.iter().any(|n| self.acts[*n].refused.is_some()) {
            return Err("changes that can't be applied can't be combined".to_owned());
        }
        let last = rest[rest.len() - 1];
        let between = (first + 1..last).filter(|n| !all.contains(n));
        let others: BTreeSet<ItemId> = between.flat_map(|n| self.items_of(n)).collect();
        if rest
            .iter()
            .any(|n| self.items_of(*n).iter().any(|i| others.contains(i)))
        {
            return Err(
                "can't combine these: another change between them affects the same content"
                    .to_owned(),
            );
        }
        let title = chosen.iter().find(|a| !a.title.is_empty());
        let why = chosen.iter().find(|a| a.why != Reason::default());
        let whats = chosen.iter().flat_map(|a| match &a.what {
            What::Several(all) => all.clone(),
            one => vec![one.clone()],
        });
        let joined = Act {
            title: title.map_or_else(String::new, |a| a.title.clone()),
            why: why.map_or_else(Reason::default, |a| a.why.clone()),
            what: What::one(whats),
            ..chosen[0].clone()
        };
        let first = *first;
        let was = self.clone();
        let touched = self.sift(annals, all.iter().copied(), &|n, act| match n {
            n if n == first => Some(joined.clone()),
            n if all.contains(&n) => None,
            _ => Some(act.clone()),
        });
        // A rule between them may find another thing to change now, or the last of them another
        // thing to change with.
        let end = annals.layers.len().saturating_sub(1);
        let (before, after) = (was.over(annals), self.over(annals));
        let same = |i: &ItemId| {
            let [a, b] = [&before, &after].map(|v| Timeline::of(v, *i, end));
            a.reads_as(&b)
        };
        if !touched.par_iter().all(same) {
            *self = was;
            return Err(
                "can't combine these: another change between them would have a different \
                        result"
                    .to_owned(),
            );
        }
        Ok(touched)
    }

    /// Say which stands of fields someone else has changed too, each by its act, its thing and its
    /// name: what the acts say, when `mine`, else what is there; the things that may read
    /// otherwise.
    pub fn settle(
        &mut self,
        annals: &Annals,
        all: &[(usize, String, String)],
        mine: bool,
    ) -> Vec<ItemId> {
        let sent = all.iter().filter(|a| a.0 < self.received);
        let sent = sent.map(|(n, item, field)| {
            let verdict = Verdict {
                say: if mine { Say::Take } else { Say::Leave },
                things: BTreeSet::from([item.clone()]),
                field: Some(field.clone()),
                ..Verdict::default()
            };
            (*n, verdict)
        });
        let sent: Vec<_> = sent.collect();
        let mut touched = self.judge(annals, &sent);
        let received = self.received;
        let own = all.iter().map(|a| a.0).filter(|n| *n >= received);
        touched.extend(self.sift(annals, own, &|n, act| {
            let mut own = all.iter().filter(|a| a.0 == n);
            own.try_fold(act.clone(), |act, (_, item, field)| {
                act.settled(item, field, mine)
            })
        }));
        touched
    }

    /// From the first of `which` on, every act as `each` has it, told its number, or left out.
    fn sift(
        &mut self,
        annals: &Annals,
        which: impl Iterator<Item = usize>,
        each: &dyn Fn(usize, &Act) -> Option<Act>,
    ) -> Vec<ItemId> {
        let there = which.filter(|n| *n < self.acts.len());
        let Some(n) = there.min() else {
            return Vec::new();
        };
        let was = self.tail(n);
        let acts = was.iter().enumerate();
        let now: Vec<Act> = acts.filter_map(|(k, act)| each(n + k, act)).collect();
        let touched = self.put_tail(annals, n, &now);
        self.moved(n, was);
        touched
    }

    /// Call act `n` `title`, and give it the reason `why`.
    pub fn explain(&mut self, n: usize, title: &str, why: &Reason) {
        self.explain_all(&[(n, title.to_owned(), why.clone())]);
    }

    /// Call each of these acts so, and give it this reason: one step, whatever how many they are.
    pub fn explain_all(&mut self, all: &[(usize, String, Reason)]) {
        let (mut was, mut now) = (Vec::new(), Vec::new());
        for one in all {
            let Some(act) = self.act(one.0) else { continue };
            let is = (one.0, act.title.clone(), act.why.clone());
            if is != *one {
                was.push(is);
                now.push(one.clone());
            }
        }
        if !now.is_empty() {
            self.said(&now);
            self.moves.push(Move::Said { was, now });
            self.back.clear();
        }
    }

    /// The things of the acts that are called so now, and have these reasons.
    fn said(&mut self, all: &[(usize, String, Reason)]) -> Vec<ItemId> {
        let mut touched = Vec::new();
        for (n, title, why) in all {
            let act = &mut self.acts[*n].act;
            act.title.clone_from(title);
            act.why.clone_from(why);
            if let Ok(w) = why_of(*n) {
                self.draft.say(w, why.clone());
            }
            touched.extend(self.items_of(*n));
        }
        touched
    }

    /// Take back the last thing done; the things that may read otherwise.
    pub fn undo(&mut self, annals: &Annals) -> Option<Vec<ItemId>> {
        let m = self.moves.pop()?;
        let touched = match &m {
            Move::Did(_) => {
                let touched = self.items_of(self.acts.len() - 1);
                self.take_last();
                touched
            }
            Move::Again { n, was, .. } => self.put_tail(annals, *n, was),
            Move::Said { was, .. } => self.said(was),
            Move::Judged { was, .. } => self.judged(annals, was),
        };
        self.back.push(m);
        Some(touched)
    }

    /// Do again the last thing taken back; the things that may read otherwise.
    pub fn redo(&mut self, annals: &Annals) -> Option<Vec<ItemId>> {
        let m = self.back.pop()?;
        let touched = match &m {
            Move::Did(act) => {
                self.again(annals, vec![(**act).clone()]);
                self.items_of(self.acts.len() - 1)
            }
            Move::Again { n, now, .. } => self.put_tail(annals, *n, now),
            Move::Said { now, .. } => self.said(now),
            Move::Judged { now, .. } => self.judged(annals, now),
        };
        self.moves.push(m);
        Some(touched)
    }

    /// Takes over what can be taken back and done again in `was`, the same work over the world
    /// `before`, which was read anew as `annals`; whether it did. It doesn't where someone else has
    /// changed what one of those steps is about: they know that thing only as it was.
    pub fn go_on(&mut self, annals: &Annals, (before, was): (&Annals, &Self)) -> bool {
        if (self.acts.len(), self.received) != (was.acts.len(), was.received) {
            return false;
        }
        let mut all = BTreeSet::new();
        for m in was.moves.iter().chain(&was.back) {
            match m {
                Move::Did(act) => act.what.names(&mut all),
                Move::Again { was, now, .. } => {
                    was.iter().chain(now).for_each(|a| a.what.names(&mut all));
                }
                Move::Said { .. } | Move::Judged { .. } => {}
            }
        }
        let same = |(is_file, name): (bool, &str)| match is_file {
            true => before.file_stood(name) == annals.file_stood(name),
            false => written(before, name) == written(annals, name),
        };
        let goes_on = all.into_par_iter().all(same);
        if goes_on {
            self.moves.clone_from(&was.moves);
            self.back.clone_from(&was.back);
        }
        goes_on
    }

    /// Whether there is something to take back, and something to do again.
    #[must_use]
    pub fn can(&self) -> (bool, bool) {
        (!self.moves.is_empty(), !self.back.is_empty())
    }

    /// The acts from `n` on.
    fn tail(&self, n: usize) -> Vec<Act> {
        self.acts[n..].iter().map(|d| d.act.clone()).collect()
    }

    /// Take the last act away.
    fn take_last(&mut self) {
        if self.acts.pop().is_some_and(|d| d.step) {
            self.draft.undo();
            // Doing it again is the work's own business.
            self.draft.forget_undone();
        }
    }

    /// The work as it was before act `n`: that and those after it left out.
    #[must_use]
    pub fn before(&self, n: usize) -> Self {
        let mut out = self.clone();
        out.cut(n);
        out
    }

    /// The work with nothing done in it, which still knows the things this one made by the same
    /// places.
    #[must_use]
    pub fn emptied(&self) -> Self {
        Self {
            draft: self.draft.emptied(),
            ..Self::default()
        }
    }

    /// Take the acts from `n` on away.
    fn cut(&mut self, n: usize) {
        while self.acts.len() > n {
            self.take_last();
        }
    }

    /// Do `acts` after the others, as they find the world now.
    fn again(&mut self, annals: &Annals, acts: Vec<Act>) {
        for act in acts {
            self.act_kept(annals, act, None);
        }
    }

    /// The acts from `n` on are `acts`; the things either touched.
    fn put_tail(&mut self, annals: &Annals, n: usize, acts: &[Act]) -> Vec<ItemId> {
        let touched = |w: &Self| -> BTreeSet<ItemId> {
            (n..w.acts.len()).flat_map(|k| w.items_of(k)).collect()
        };
        let mut all = touched(self);
        self.cut(n);
        self.again(annals, acts.to_vec());
        all.extend(touched(self));
        all.into_iter().collect()
    }

    /// The acts from `n` on, which were `was`, are others now.
    fn moved(&mut self, n: usize, was: Vec<Act>) {
        let now = self.tail(n);
        self.moves.push(Move::Again { n, was, now });
        self.back.clear();
    }

    /// Do `act` after the others and keep it whatever comes of it. What it finds otherwise than it
    /// did, someone else has changed, when there is a list to say so in; else the person has.
    fn act_kept(&mut self, annals: &Annals, act: Act, moved: Option<&mut Vec<Moved>>) {
        let n = self.acts.len();
        let mut now = act.clone();
        let mut found = Vec::new();
        let others = moved.is_some();
        let looked = self.look(
            annals,
            (n, true),
            &mut now,
            &mut |item, turn, theirs, made| {
                let kind = kind_of(&annals.schema, item);
                let whole = kind.is_some_and(|k| annals.schema.is_one(k, &turn.field));
                let both = (!whole).then(|| rebased(turn, theirs)).flatten();
                // Of a list that came with the thing, an entry somebody has taken out of it since isn't
                // one that was never in.
                let both = both.filter(|b| !made || alike(b.as_ref(), theirs));
                let is = |v: &Option<toml::Value>| alike(v.as_ref(), theirs);
                let more = made && both.is_some();
                if others && !is(&turn.was) && !is(&turn.now) && !more {
                    found.push(Moved {
                        act: n,
                        item: item.to_owned(),
                        turn: turn.clone(),
                        theirs: theirs.cloned(),
                        both: both.is_some(),
                    });
                    if both.is_none() && turn.since.is_none() {
                        turn.since = Some(Since {
                            was: turn.was.clone(),
                        });
                    }
                }
                // As it was at first again, or as the person has it: there is nothing to settle.
                if is(&turn.now) || turn.since.as_ref().is_some_and(|s| is(&s.was)) {
                    turn.since = None;
                }
                if let Some(list) = both {
                    turn.now = list;
                }
            },
        );
        let done = looked.and_then(|()| self.perform(annals, (n, true), &now));
        let (act, step, refused) = match done {
            Ok(step) => {
                if let Some(moved) = moved {
                    moved.append(&mut found);
                }
                (now, step, None)
            }
            // It wasn't done: it says what it said.
            Err(why) => (act, false, Some(why)),
        };
        self.acts.push(Done { act, step, refused });
    }

    /// `act` done to the draft as act `n`, `again` or for the first time; whether it changed
    /// anything.
    fn perform(
        &mut self,
        annals: &Annals,
        (n, again): (usize, bool),
        act: &Act,
    ) -> Result<bool, Refused> {
        if act.verdicts.leaves_all() {
            return Ok(false);
        }
        let at = month(annals, &act.month)?;
        let until = match &act.until {
            None => None,
            Some(id) => match month(annals, id)? {
                k if k > at => Some(k),
                k => {
                    let called = |at: usize| crate::words::month(&annals.layers[at]);
                    return Err(format!(
                        "{} is too early: the change must end after {}",
                        called(k),
                        called(at)
                    ));
                }
            },
        };
        let pack = match &act.pack {
            None => None,
            Some(name) => Some(self.pack(annals, at, name)?),
        };
        let why = why_of(n)?;
        self.draft.say(why, act.why.clone());
        let before = self.draft.steps().count();
        let hand = Hand { pack, why };
        let doing = Doing {
            annals,
            n,
            at,
            hand,
            stays: act.stays,
            verdicts: &act.verdicts,
            left: &|item| leaves(&self.acts, item),
            again,
            came: outcome(&self.came, self.sent, n),
        };
        self.draft.step(&act.title, |d| {
            perform(d, &doing, &act.what)?;
            until.map_or(Ok(()), |to| d.end_before(annals, to, hand))
        })?;
        Ok(self.draft.steps().count() > before)
    }

    /// The place of layer `at`'s pack called `name`.
    fn pack(&self, annals: &Annals, at: usize, name: &str) -> Result<u16, Refused> {
        let mut theirs = annals.layers[at].packs.clone();
        let theirs = theirs.find(|p| annals.packs[*p].name == name);
        let mut mine = self.draft.packs(annals);
        theirs
            .and_then(|p| u16::try_from(p).ok())
            .or_else(|| {
                mine.find(|(_, p)| p.layer == at && p.name == name)
                    .map(|p| p.0)
            })
            .ok_or_else(|| {
                let month = crate::words::month(&annals.layers[at]);
                format!("{month} has no pack called {name}")
            })
    }

    /// Each field `act` sets shown to `each`, and what it reads before the act put in it; and the
    /// numbers said for scores made the tables they are there. A part of an act finds what the parts
    /// before it did.
    fn look(
        &self,
        annals: &Annals,
        (n, again): (usize, bool),
        act: &mut Act,
        each: Looks<'_>,
    ) -> Result<(), Refused> {
        /// Whether something in it is shown.
        fn shows(what: &What) -> bool {
            match what {
                What::Set { .. } | What::Make { .. } | What::File { .. } => true,
                What::Several(all) => all.iter().any(shows),
                _ => false,
            }
        }
        fn said(fields: &mut [Turn]) -> Vec<(&str, &mut Option<toml::Value>)> {
            let each = fields.iter_mut();
            each.map(|t| (t.field.as_str(), &mut t.now)).collect()
        }
        /// Each of `fields` that is done shown to `each`, as `state` has the thing.
        fn find(
            doing: &Doing<'_>,
            view: &View<'_>,
            item: &str,
            fields: &mut [Turn],
            state: Option<&State>,
            (each, made): (Looks<'_>, bool),
        ) {
            // What isn't done has nothing to find otherwise, and what was done neither.
            let no_more = view.item(item).map(|i| doing.does_no_more(view, i));
            let no_more = |f: &str| no_more.as_ref().is_some_and(|done| done(f));
            let done =
                |t: &&mut Turn| !doing.verdicts.leaves(item, Some(&t.field)) && !no_more(&t.field);
            for t in fields.iter_mut().filter(done) {
                let theirs = state
                    .and_then(|s| s.get(view.name_id(&t.field)?))
                    .map(|s| view.value(s.value).to_toml());
                each(item, t, theirs.as_ref(), made);
                t.was = theirs;
            }
        }
        fn walk(
            draft: &mut Cow<'_, Draft>,
            doing: &Doing<'_>,
            what: &mut What,
            each: Looks<'_>,
        ) -> Result<(), Refused> {
            match what {
                What::Set { item, fields } => {
                    let annals = doing.annals;
                    let view = View { annals, draft };
                    let state: Option<State> = view.item(item).map(|i| view.state(i, doing.at));
                    if let (Some(state), Some(i)) = (&state, view.item(item)) {
                        settle(&view, view.kind_of(i), state, &mut said(fields));
                    }
                    find(doing, &view, item, fields, state.as_ref(), (each, false));
                }
                What::Make { like, fields, item } => {
                    let annals = doing.annals;
                    let view = View { annals, draft };
                    let like = like.as_ref().and_then(|l| view.item(l));
                    let state = like.and_then(|i| {
                        let mut last = (0..=doing.at).rev().map(|k| view.state(i, k));
                        last.find(|s| s.present)
                    });
                    if let Some(kind) = kind_of(&annals.schema, item) {
                        settle(&view, kind, &state.unwrap_or_default(), &mut said(fields));
                    }
                    match doing.made(&view, item, fields) {
                        // The world has it: what of it is as the act makes it, and what isn't?
                        Some(more) => {
                            fields.extend(more);
                            let state = view.item(item).map(|i| view.state(i, doing.at));
                            find(doing, &view, item, fields, state.as_ref(), (each, true));
                        }
                        None => fields.iter_mut().for_each(|t| t.since = None),
                    }
                }
                What::File { path, was, .. } if !doing.again => {
                    let annals = doing.annals;
                    let view = View { annals, draft };
                    let pack = doing.hand.pack.or_else(|| view.last_home(doing.at));
                    let place = pack.map(|pack| Place {
                        layer: layer_place(doing.at),
                        pack,
                        path: path.clone(),
                    });
                    *was = place.map_or(Ok(None), |p| view.brought(&p))?;
                }
                What::Several(all) => {
                    let last = all.iter().rposition(shows);
                    for (k, w) in all.iter_mut().enumerate().take(last.map_or(0, |l| l + 1)) {
                        if goes_without(draft, doing, w) {
                            continue;
                        }
                        walk(draft, doing, w, each)?;
                        if Some(k) < last && !matches!(w, What::Several(_)) {
                            draft.to_mut().step("", |d| perform(d, doing, w))?;
                        }
                    }
                }
                _ => {}
            }
            Ok(())
        }
        if act.verdicts.leaves_all() {
            return Ok(());
        }
        let doing = Doing {
            annals,
            n,
            at: month(annals, &act.month)?,
            hand: Hand::default(),
            stays: act.stays,
            verdicts: &act.verdicts,
            left: &|item| leaves(&self.acts, item),
            again,
            came: self.outcome(n),
        };
        let mut draft = Cow::Borrowed(&self.draft);
        walk(&mut draft, &doing, &mut act.what, each)
    }

    // ---- kept ------------------------------------------------------------------------------------

    /// Whether it changes files that packs bring besides their rows.
    #[must_use]
    pub fn has_files(&self) -> bool {
        self.acts().any(|a| a.what.files(None))
    }

    /// Whether it borrows something from another month that the world doesn't yet.
    fn borrows(&self) -> bool {
        self.acts().any(|a| a.what.borrows())
    }

    /// The work as text, to be read again ([`Work::read`]).
    #[must_use]
    pub fn text(&self) -> String {
        self.table().to_string()
    }

    /// The work as a table: who did it and why, and its acts.
    #[must_use]
    pub fn table(&self) -> toml::Table {
        let mut out = toml::Table::new();
        // What an older program can read stays as it writes it itself.
        out.insert(
            "format".into(),
            match self.has_files() {
                true if self.borrows() => FORMAT,
                true => FILES,
                false => 1,
            }
            .into(),
        );
        if !self.draft.by.is_empty() {
            out.insert("by".into(), self.draft.by.as_str().into());
        }
        reason_to(&self.reason(), &mut out);
        if self.received > 0 {
            let n = i64::try_from(self.received).unwrap_or(i64::MAX);
            out.insert("received".into(), n.into());
            if !self.reply.is_empty() {
                out.insert("reply".into(), self.reply.as_str().into());
            }
        }
        let acts: Vec<toml::Value> = self.acts().map(|a| act_to(a).into()).collect();
        if !acts.is_empty() {
            out.insert("act".into(), toml::Value::Array(acts));
        }
        out
    }

    /// The work `text` is, done over the world of `annals` ([`Work::of`]).
    ///
    /// # Errors
    /// Text that isn't a piece of work, or one of a newer kind.
    pub fn read(annals: &Annals, text: &str) -> Result<(Self, Vec<Moved>), String> {
        Self::of(annals, &text.parse().map_err(|e| format!("{e}"))?)
    }

    /// The work the table `t` is, done over the world of `annals`; and what of this world its acts
    /// find otherwise than when they were first done. One that can't be done here is refused
    /// ([`Work::refused`]). There is nothing to undo in it yet.
    ///
    /// # Errors
    /// A table that isn't a piece of work, or one of a newer kind.
    pub fn of(annals: &Annals, t: &toml::Table) -> Result<(Self, Vec<Moved>), String> {
        Self::of_sent(annals, t, &Arc::default(), 0)
    }

    /// [`Work::of`], of a piece of work whose first acts, `sent` of them, are those of a change that
    /// was sent, of which `came` came then: what of that the world has already isn't done again.
    ///
    /// # Errors
    /// As [`Work::of`].
    pub fn of_sent(
        annals: &Annals,
        t: &toml::Table,
        came: &Arc<Outcome>,
        sent: usize,
    ) -> Result<(Self, Vec<Moved>), String> {
        Self::within(annals, t, (came, sent), usize::MAX)
    }

    /// [`Work::of_sent`], refused when its acts change more than `most` things, each counted for
    /// every act that does, or say more than anybody has room for.
    pub(crate) fn within(
        annals: &Annals,
        t: &toml::Table,
        (came, sent): (&Arc<Outcome>, usize),
        most: usize,
    ) -> Result<(Self, Vec<Moved>), String> {
        match t.get("format").and_then(toml::Value::as_integer) {
            Some(1..=FORMAT) => {}
            Some(n) if n > FORMAT => {
                return Err("it was made by a newer version of Lyceum".to_owned())
            }
            _ => return Err("it isn't a change set".to_owned()),
        }
        only(
            t,
            "a change set",
            &[
                "format", "by", "why", "how", "links", "received", "reply", "act",
            ],
        )?;
        let mut out = Self::by(t.get("by").and_then(toml::Value::as_str).unwrap_or(""));
        let received = t.get("received").and_then(toml::Value::as_integer);
        out.received = received.and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
        let reply = t.get("reply").and_then(toml::Value::as_str);
        out.say_back(reply.unwrap_or_default());
        out.draft.theirs = (out.received > 0).then_some(small(out.received));
        out.say(reason_of(t)?);
        (out.came, out.sent) = (Arc::clone(came), sent);
        let mut moved = Vec::new();
        let mut things = 0;
        let moves = Moves::of(annals, t);
        let acts = t.get("act").and_then(toml::Value::as_array);
        for (n, a) in acts.into_iter().flatten().enumerate() {
            let act = a
                .as_table()
                .ok_or_else(|| "it isn't a table".to_owned())
                .and_then(|a| {
                    if moves.is_empty() {
                        return read_act(a);
                    }
                    let mut a = a.clone();
                    moves.put(&mut a);
                    read_act(&a)
                })
                .map_err(|e| format!("change {}: {e}", n + 1))?;
            let act = Act {
                id: Id::new(),
                ..act
            };
            out.act_kept(annals, act, Some(&mut moved));
            if out.acts.last().is_some_and(|d| d.step) {
                let step = out.draft.steps().count() - 1;
                things += out.draft.items_of_step(step).len();
            }
            if things > most {
                let most = crate::tell::number(most);
                return Err(format!("it changes more than {most} entries"));
            }
            if most < usize::MAX && out.draft.size() > ROOM {
                return Err("it's too large".to_owned());
            }
        }
        out.received = out.received.min(out.acts.len());
        Ok((out, moved))
    }
}

/// What `turn` makes of a list that has become `theirs` since: the same done to that. `None` for
/// anything but a list, and for one that is as it was.
fn rebased(turn: &Turn, theirs: Option<&toml::Value>) -> Option<Option<toml::Value>> {
    let sides = [turn.was.as_ref(), turn.now.as_ref(), theirs];
    // A list that isn't there is an empty one.
    let list = |v: &Option<&toml::Value>| v.is_none_or(toml::Value::is_array);
    if alike(sides[0], theirs) || !sides.iter().all(list) {
        return None;
    }
    let kept = sides.map(|v| -> Vec<Vec<u8>> {
        let all = v.and_then(toml::Value::as_array).into_iter().flatten();
        all.map(|e| {
            let mut b = Vec::new();
            encode(e, &mut b);
            b
        })
        .collect()
    });
    let [was, now, theirs] = kept
        .each_ref()
        .map(|l| -> Vec<Entry<'_>> { l.iter().map(Vec::as_slice).collect() });
    let out: Vec<toml::Value> = carry(&was, &now, &theirs)
        .list
        .iter()
        .map(|e| Val::read(e).to_toml())
        .collect();
    let there = !out.is_empty() || turn.now.is_some();
    Some(there.then_some(toml::Value::Array(out)))
}

/// What `came` of act `n` for whoever sent it, when it is one of the first `sent`.
fn outcome(came: &Arc<Outcome>, sent: usize, n: usize) -> Option<&Outcome> {
    (n < sent).then_some(&**came)
}

/// A row as it is written: its layer, its pack, what it does and the fields it sets.
type Written = (String, String, Does, Vec<(String, toml::Value)>);

/// What the files of the world say of the thing called `name`.
fn written(annals: &Annals, name: &str) -> Vec<Written> {
    let mut rows = Vec::new();
    if let Some(item) = annals.item(name) {
        annals.rows_into(item, &mut rows);
    }
    let row = |(row, id): &(Row, RowId)| {
        let (names, values) = annals.fields(row, *id);
        let fields = names.iter().zip(values).map(|(n, v)| {
            let value = match *v {
                NONE => toml::Value::Boolean(false),
                v => toml::Value::Array(vec![annals.value(ValueId(v)).to_toml()]),
            };
            (annals.name(NameId(*n)).to_owned(), value)
        });
        let layer = annals.layers[usize::from(row.layer)].id.clone();
        (
            layer,
            annals.row(*id).1.to_owned(),
            row.does,
            fields.collect(),
        )
    };
    rows.iter().map(row).collect()
}

/// Whether one of `acts` was to do something to the thing called `item`, and that is left.
fn leaves(acts: &[Done], item: &str) -> bool {
    acts.iter().any(|d| d.act.verdicts.leaves(item, None))
}

/// How an act is done.
struct Doing<'a> {
    annals: &'a Annals,
    /// The number of the act.
    n: usize,
    /// The layer it is done at.
    at: usize,
    hand: Hand,
    /// Whether what it does is held past the worlds on file.
    stays: bool,
    verdicts: &'a Verdicts,
    /// Whether an act before it was to do something to the thing called this, and that is left.
    left: &'a dyn Fn(&str) -> bool,
    /// Whether it was done before, here or by whoever sent it: then what the world has by itself
    /// as the act makes it is done.
    again: bool,
    /// What came of it for whoever sent it.
    came: Option<&'a Outcome>,
}

impl Doing<'_> {
    /// What came of the thing called `item` for whoever sent the act.
    fn came(&self, item: &str) -> Option<&Came> {
        self.came?.came(self.annals, item, self.at)
    }

    /// What the world of `view` has otherwise of the thing `item` the act is to make, when it has
    /// that by itself ([`already::made`]).
    fn made(&self, view: &View<'_>, item: &str, fields: &[Turn]) -> Option<Vec<Turn>> {
        self.again
            .then(|| already::made(view, (self.n, self.at), item, fields, self.came))?
    }

    /// Whether a field of `item` is as the act left it in the world by itself, or as one after it
    /// did, and none before it in `view` has made something else of that: there is nothing to do.
    fn does_no_more<'v>(
        &self,
        view: &View<'v>,
        item: ItemId,
    ) -> impl Fn(&str) -> bool + use<'_, 'v> {
        let (place, view) = ((item, self.at), *view);
        let name = view.item_name(item).to_owned();
        let knows = |c: &&Outcome| self.again && view.annals.knows(item) && c.knows(place, &name);
        let came = self.came.filter(knows);
        let states = came.map(|c| {
            (
                c,
                view.annals.state(item, self.at),
                view.state(item, self.at),
            )
        });
        move |field| {
            states.as_ref().is_some_and(|(came, own, now)| {
                let value = |s: &State| Some(s.get(view.name_id(field)?)?.value);
                let has = || came.has(view.annals, place, self.n, field, own);
                let settled = || came.is_settled(self.n, &name, Some(field));
                now.present && value(own) == value(now) && (settled() || has())
            })
        }
    }

    /// Whether the act is to do nothing to the thing called `item`, of which `field` is said, as a
    /// whole: it did what it does to it in an earlier time, and nothing in `view` has done anything
    /// to it since.
    fn is_settled(&self, view: &View<'_>, item: &str, field: Option<&str>) -> bool {
        let came = self.came.filter(|_| self.again);
        let own = || {
            view.annals
                .item(item)
                .is_some_and(|i| view.annals.state(i, self.at).present)
        };
        let now = || {
            view.item(item)
                .is_some_and(|i| view.state(i, self.at).present)
        };
        came.is_some_and(|c| c.is_settled(self.n, item, field)) && own() == now()
    }
}

/// `what` done to `d`.
fn perform(d: &mut Draft, doing: &Doing<'_>, what: &What) -> Result<(), Refused> {
    let Doing {
        annals,
        at,
        hand,
        stays,
        verdicts,
        ..
    } = *doing;
    if what.item().is_some_and(|i| skips(d, doing, what, i)) {
        return Ok(());
    }
    let settled = {
        let view = View { annals, draft: d };
        let there = |i: &str| view.item(i).is_some_and(|i| view.state(i, at).present);
        match what {
            // Of what is there, each field is looked at.
            What::Set { .. } | What::File { .. } | What::Rule(_) | What::Several(_) => false,
            What::Make { item, .. } => !there(item) && doing.is_settled(&view, item, None),
            What::Hold { item, field } | What::Yield { item, field } => {
                doing.is_settled(&view, item, field.as_deref())
            }
            What::TakeOut { item } | What::PutBack { item } | What::Bring { item } => {
                doing.is_settled(&view, item, None)
            }
        }
    };
    if settled {
        return Ok(());
    }
    let stay = |d: &mut Draft, i: ItemId| match stays {
        true => d.hold(annals, i, at, None, hand),
        false => Ok(()),
    };
    let reads = |d: &mut Draft, i: ItemId, want: &[(NameId, Option<ValueId>)]| {
        d.change(annals, i, at, want, hand)?;
        let fields: Vec<_> = want.iter().map(|(f, _)| Some(*f)).collect();
        match stays {
            true => d.hold_all(annals, i, at, &fields, hand),
            false => Ok(()),
        }
    };
    let field =
        |d: &mut Draft, f: &Option<String>| f.as_ref().map(|f| d.name(annals, f)).transpose();
    let turns = |d: &mut Draft, fields: &[Turn]| {
        fields
            .iter()
            .map(|t| {
                let v = t.now.as_ref().map(|v| d.value(annals, v));
                Ok((d.name(annals, &t.field)?, v))
            })
            .collect::<Result<Vec<(NameId, Option<ValueId>)>, Refused>>()
    };
    let taken = |d: &Draft, item: &str, fields: &[Turn]| -> Vec<Turn> {
        let view = View { annals, draft: d };
        let done = view.item(item).map(|i| doing.does_no_more(&view, i));
        let done = |f: &str| done.as_ref().is_some_and(|done| done(f));
        let all = fields.iter();
        let all = all.filter(|t| !verdicts.leaves(item, Some(&t.field)) && !done(&t.field));
        all.cloned().collect()
    };
    match what {
        What::Set { item, fields } => {
            let fields = taken(d, item, fields);
            if fields.is_empty() {
                return Ok(());
            }
            let i = there(d, annals, item, at)?;
            let want = turns(d, &fields)?;
            reads(d, i, &want)
        }
        What::Make { item, fields, .. }
            if doing
                .made(&View { annals, draft: d }, item, fields)
                .is_some() =>
        {
            let i = there(d, annals, item, at)?;
            let fields = taken(d, item, fields);
            let want = turns(d, &fields)?;
            reads(d, i, &want)
        }
        What::Make { item, like, fields } => {
            let i = d.item(annals, item)?;
            let like = like.as_ref().map(|l| d.item(annals, l)).transpose()?;
            let fields = taken(d, item, fields);
            let want = turns(d, &fields)?;
            d.make(annals, i, at, like, &want, hand)?;
            stay(d, i)
        }
        What::TakeOut { item }
            if doing.again
                && already::out(&View { annals, draft: d }, at, item, doing.came(item)) =>
        {
            Ok(())
        }
        What::TakeOut { item } => {
            let i = there(d, annals, item, at)?;
            d.take_out(annals, i, at, hand)?;
            stay(d, i)
        }
        What::PutBack { item } => {
            let i = d.item(annals, item)?;
            d.put_back(annals, i, at, hand)
        }
        What::Bring { item } => {
            let i = d.item(annals, item)?;
            d.bring(annals, i, at, hand)?;
            stay(d, i)
        }
        What::Hold { item, field: f } => {
            let i = d.item(annals, item)?;
            let f = field(d, f)?;
            d.hold(annals, i, at, f, hand)
        }
        What::Yield { item, field: f } => {
            let question = Question {
                layer: layer_place(at),
                item: d.item(annals, item)?,
                field: field(d, f)?,
            };
            d.answer(annals, question, Some(Take::Snapshot));
            Ok(())
        }
        What::File {
            path,
            was,
            now,
            numbers,
            borrowed,
        } => {
            let now = Brought {
                says: now.clone(),
                numbers: numbers.clone(),
                borrowed: borrowed.clone(),
            };
            d.set_file(annals, at, (path, was.as_ref()), now, hand)
        }
        What::Rule(rule) => {
            let view = View { annals, draft: d };
            let mut plan = rule.plan(&view, at)?;
            if !verdicts.is_empty() || doing.came.is_some() {
                plan.changes.retain_mut(|w| {
                    let item = view.item_name(w.item);
                    let made = |c: &Outcome| {
                        let knows = doing.again && annals.knows(w.item);
                        knows && c.made_after((w.item, at), doing.n)
                    };
                    if doing.came.is_some_and(made) && annals.state(w.item, at).present {
                        // Whoever sent it made this only after the rule was done.
                        return false;
                    }
                    if let Fate::Reads(fields) = &mut w.what {
                        // What it reckons once more of what it has reckoned already is another
                        // change than the one that was sent.
                        let done = doing.does_no_more(&view, w.item);
                        fields.retain(|(f, _)| !verdicts.leaves(item, Some(f)) && !done(f));
                        return !fields.is_empty();
                    }
                    !verdicts.leaves(item, None) && !doing.is_settled(&view, item, None)
                });
            }
            d.each(
                annals,
                &plan.changes,
                |w| w.item,
                |d, w| match &w.what {
                    Fate::Out => {
                        d.take_out(annals, w.item, at, hand)?;
                        stay(d, w.item)
                    }
                    Fate::Comes => {
                        d.bring(annals, w.item, at, hand)?;
                        stay(d, w.item)
                    }
                    Fate::Reads(fields) => {
                        let mut want = Vec::with_capacity(fields.len());
                        for (f, v) in fields {
                            let v = v.as_ref().map(|v| d.value(annals, v));
                            want.push((d.name(annals, f)?, v));
                        }
                        reads(d, w.item, &want)
                    }
                },
            )
        }
        What::Several(all) => all.iter().try_for_each(|w| match w {
            _ if goes_without(d, doing, w) => Ok(()),
            _ => perform(d, doing, w),
        }),
    }
}

/// Whether nothing is done to `item`, the thing `what` is about: it is left; or it isn't there, for
/// what was to make it is.
fn skips(d: &Draft, doing: &Doing<'_>, what: &What, item: &str) -> bool {
    let own = match what {
        // Of its fields, each has a verdict.
        What::Set { .. } => false,
        What::Hold { field, .. } | What::Yield { field, .. } => {
            doing.verdicts.leaves(item, field.as_deref())
        }
        _ => doing.verdicts.leaves(item, None),
    };
    let nowhere = || match what {
        What::Make { .. } => false,
        What::Bring { .. } => doing.annals.item(item).is_none(),
        _ => there(d, doing.annals, item, doing.at).is_err(),
    };
    own || (doing.left)(item) && nowhere()
}

/// Whether `part` of several things done as one is about a thing this world hasn't got, and did
/// something to it for whoever sent the act: what came of the act for them tells of that
/// ([`crate::change::Otherwise`]), and it is no reason to leave the others.
fn goes_without(d: &Draft, doing: &Doing<'_>, part: &What) -> bool {
    let What::Set { item, .. } = part else {
        return false;
    };
    let did = |c: &Came| c.act == Some(doing.n) || c.by.values().any(|n| *n == doing.n);
    doing.came(item).is_some_and(did) && there(d, doing.annals, item, doing.at).is_err()
}

/// The thing called `name`, which is there at layer `at`.
fn there(d: &Draft, annals: &Annals, name: &str, at: usize) -> Result<ItemId, Refused> {
    let view = View { annals, draft: d };
    view.item(name)
        .filter(|i| view.state(*i, at).present)
        .ok_or_else(|| {
            let month = crate::words::month(&annals.layers[at]);
            format!("{name} doesn't exist in {month}")
        })
}

// ---- acts as text --------------------------------------------------------------------------------

fn reason_to(r: &Reason, out: &mut toml::Table) {
    if !r.text.is_empty() {
        out.insert("why".into(), r.text.as_str().into());
    }
    if r.how != How::Unsaid {
        out.insert("how".into(), r.how.word().into());
    }
    if !r.links.is_empty() {
        out.insert("links".into(), texts(&r.links));
    }
}

fn reason_of(t: &toml::Table) -> Result<Reason, String> {
    let text = |k: &str| t.get(k).and_then(toml::Value::as_str).unwrap_or("");
    let how = How::of(text("how")).ok_or_else(|| {
        let all: Vec<&str> = How::ALL[1..].iter().map(|h| h.word()).collect();
        format!("`how` must be one of {}", all.join(", "))
    })?;
    Ok(Reason {
        text: text("why").to_owned(),
        how,
        links: strings(t.get("links")),
    })
}

fn texts<'a>(all: impl IntoIterator<Item = &'a String>) -> toml::Value {
    toml::Value::Array(all.into_iter().map(|s| s.as_str().into()).collect())
}

fn strings(v: Option<&toml::Value>) -> Vec<String> {
    v.and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

fn act_to(a: &Act) -> toml::Table {
    let mut t = toml::Table::new();
    t.insert("month".into(), a.month.as_str().into());
    if let Some(u) = &a.until {
        t.insert("until".into(), u.as_str().into());
    }
    if a.stays {
        t.insert("stays".into(), true.into());
    }
    if !a.title.is_empty() {
        t.insert("title".into(), a.title.as_str().into());
    }
    reason_to(&a.why, &mut t);
    if let Some(p) = &a.pack {
        t.insert("pack".into(), p.as_str().into());
    }
    if !a.verdicts.is_empty() {
        t.insert("verdict".into(), a.verdicts.table());
    }
    t.extend(what_to(&a.what));
    t
}

/// What an act can say of itself, and what it can do.
/// How many bytes what a stranger's acts say may take.
const ROOM: usize = 256 << 20;

const OF_AN_ACT: [&str; 9] = [
    "month", "until", "stays", "title", "why", "how", "links", "pack", "verdict",
];
const DOES: [&str; 10] = [
    "set", "make", "take_out", "put_back", "bring", "hold", "yield", "file", "rule", "several",
];

/// The first format of a piece of work that says files packs bring.
const FILES: i64 = 2;
/// The newest there is: the first that says where what is borrowed from another month is.
pub(crate) const FORMAT: i64 = 3;

/// How many entries a list an act sets may have: many times those of the longest there is.
const ENTRIES: usize = 20_000;

/// The acts of the piece of work `t`, up to one that can't be read.
pub(crate) fn acts_of(t: &toml::Table) -> Vec<Act> {
    let acts = t.get("act").and_then(toml::Value::as_array);
    let acts = acts.into_iter().flatten();
    acts.map_while(|a| read_act(a.as_table()?).ok()).collect()
}

fn read_act(t: &toml::Table) -> Result<Act, String> {
    only(t, "a change", &[&OF_AN_ACT[..], &DOES[..]].concat())?;
    let text = |k: &str| t.get(k).and_then(toml::Value::as_str).map(str::to_owned);
    Ok(Act {
        id: Id::default(),
        month: text("month").ok_or("no month is given")?,
        until: text("until"),
        stays: match t.get("stays") {
            None => false,
            Some(v) => v.as_bool().ok_or("`stays` must be true or left out")?,
        },
        title: text("title").unwrap_or_default(),
        why: reason_of(t)?,
        pack: text("pack"),
        what: read_what(t)?,
        verdicts: t
            .get("verdict")
            .map_or_else(|| Ok(Verdicts::default()), Verdicts::read)?,
    })
}

fn turns_to(fields: &[Turn]) -> toml::Value {
    let turn = |f: &Turn| {
        let mut t = toml::Table::new();
        t.insert("field".into(), f.field.as_str().into());
        for (k, v) in [("was", &f.was), ("now", &f.now)] {
            if let Some(v) = v {
                t.insert(k.into(), v.clone());
            }
        }
        if let Some(s) = &f.since {
            let was = s.was.iter().map(|v| ("was".to_owned(), v.clone()));
            t.insert("since".into(), toml::Table::from_iter(was).into());
        }
        toml::Value::Table(t)
    };
    toml::Value::Array(fields.iter().map(turn).collect())
}

/// What a file says: its text, or what its bytes are told by.
fn says_to(says: &Says) -> toml::Value {
    match says {
        Says::Text(t) => t.as_str().into(),
        Says::Bytes(sha256) => {
            let of = ("sha256".to_owned(), sha256.as_str().into());
            toml::Table::from_iter([of]).into()
        }
    }
}

fn read_says(v: &toml::Value) -> Result<Says, String> {
    let digest = v.get("sha256").and_then(toml::Value::as_str);
    match (v.as_str(), digest.filter(|d| is_digest(d))) {
        (Some(text), _) => Ok(Says::Text(text.to_owned())),
        (None, Some(d)) => Ok(Says::Bytes(d.to_owned())),
        (None, None) => Err("a file must have its text or its `sha256`".to_owned()),
    }
}

/// `what` as one member of a table, named by what it is.
fn what_to(what: &What) -> toml::Table {
    let one = |item: &str, more: Vec<(&str, Option<toml::Value>)>| {
        let mut t = toml::Table::new();
        t.insert("item".into(), item.into());
        for (k, v) in more {
            if let Some(v) = v {
                t.insert(k.to_owned(), v);
            }
        }
        toml::Value::Table(t)
    };
    let text = |s: &Option<String>| s.as_deref().map(toml::Value::from);
    let (name, v) = match what {
        What::Set { item, fields } => ("set", one(item, vec![("fields", Some(turns_to(fields)))])),
        What::Make { item, like, fields } => {
            let fields = (!fields.is_empty()).then(|| turns_to(fields));
            let more = vec![("like", text(like)), ("fields", fields)];
            ("make", one(item, more))
        }
        What::TakeOut { item } => ("take_out", item.as_str().into()),
        What::PutBack { item } => ("put_back", item.as_str().into()),
        What::Bring { item } => ("bring", item.as_str().into()),
        What::Hold { item, field } => ("hold", one(item, vec![("field", text(field))])),
        What::Yield { item, field } => ("yield", one(item, vec![("field", text(field))])),
        What::File {
            path,
            was,
            now,
            numbers,
            borrowed,
        } => {
            let mut t = toml::Table::new();
            t.insert("path".into(), path.as_str().into());
            for (k, says) in [("was", was), ("now", now)] {
                if let Some(says) = says {
                    t.insert(k.into(), says_to(says));
                }
            }
            if !numbers.is_empty() {
                let numbers = toml::Table::try_from(numbers).unwrap_or_default();
                t.insert("numbers".into(), numbers.into());
            }
            let part = |(name, at): (&String, &Borrowed)| {
                let mut part = at.part(name).parse::<toml::Table>().ok()?;
                let all = part.get_mut(BORROWED)?.as_table_mut()?;
                Some((name.clone(), all.remove(name)?))
            };
            let borrowed: toml::Table = borrowed.iter().filter_map(part).collect();
            if !borrowed.is_empty() {
                t.insert(BORROWED.into(), borrowed.into());
            }
            ("file", t.into())
        }
        What::Rule(r) => ("rule", rule_to(r).into()),
        What::Several(all) => {
            let all = all.iter().map(|w| what_to(w).into()).collect();
            ("several", toml::Value::Array(all))
        }
    };
    toml::Table::from_iter([(name.to_owned(), v)])
}

fn read_what(t: &toml::Table) -> Result<What, String> {
    if t.keys().filter(|k| DOES.contains(&k.as_str())).count() > 1 {
        return Err("it has more than one action. Use `several` for a list of actions.".to_owned());
    }
    // What it does it to, and what more it can say.
    for (what, known) in [
        ("set", &["item", "fields"][..]),
        ("make", &["item", "like", "fields"]),
        ("hold", &["item", "field"]),
        ("yield", &["item", "field"]),
        ("file", &["path", "was", "now", "numbers", BORROWED]),
    ] {
        if let Some(v) = t.get(what).and_then(toml::Value::as_table) {
            only(v, &format!("`{what}`"), known)?;
        }
    }
    let text = |v: &toml::Value, k: &str| v.get(k).and_then(toml::Value::as_str).map(str::to_owned);
    let item = |v: &toml::Value| {
        v.as_str()
            .map(str::to_owned)
            .or_else(|| text(v, "item"))
            .ok_or_else(|| "no item is given".to_owned())
    };
    let turns = |v: &toml::Value| {
        v.get("fields")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .map(|f| {
                if let Some(t) = f.as_table() {
                    only(t, "a field change", &["field", "was", "now", "since"])?;
                }
                let since = f.get("since").and_then(toml::Value::as_table);
                since.map_or(Ok(()), |t| only(t, "`since`", &["was"]))?;
                let sides = [f.get("was"), f.get("now"), since.and_then(|t| t.get("was"))];
                let mut lists = sides
                    .into_iter()
                    .flatten()
                    .filter_map(toml::Value::as_array);
                if lists.any(|l| l.len() > ENTRIES) {
                    return Err(format!("a list has more than {ENTRIES} entries"));
                }
                Ok(Turn {
                    field: text(f, "field").ok_or("no field is given")?,
                    was: f.get("was").cloned(),
                    now: f.get("now").cloned(),
                    since: since.map(|t| Since {
                        was: t.get("was").cloned(),
                    }),
                })
            })
            .collect::<Result<_, String>>()
    };
    let has = |k: &str| t.get(k);
    if let Some(v) = has("file") {
        let says = |k: &str| v.get(k).map(read_says).transpose();
        let numbers = v.get("numbers").cloned();
        let path = text(v, "path").ok_or("no file is given")?;
        crate::brought::path_of(&path)?;
        let borrowed = match v.get(BORROWED) {
            None => toml::Table::new(),
            Some(all) => all.as_table().ok_or("`borrowed` isn't a table")?.clone(),
        };
        let of = |(name, v): (String, _)| Ok((name.clone(), Borrowed::of_value(&name, v)?));
        return Ok(What::File {
            was: says("was")?,
            now: says("now")?,
            numbers: match numbers {
                None => Numbers::new(),
                Some(n) => n.try_into().map_err(|_| "`numbers` must be numbers")?,
            },
            borrowed: borrowed
                .into_iter()
                .map(of)
                .collect::<Result<_, String>>()?,
            path,
        });
    }
    if let Some(v) = has("set") {
        return Ok(What::Set {
            item: item(v)?,
            fields: turns(v)?,
        });
    }
    if let Some(v) = has("make") {
        return Ok(What::Make {
            item: item(v)?,
            like: text(v, "like"),
            fields: turns(v)?,
        });
    }
    if let Some(v) = has("take_out") {
        return Ok(What::TakeOut { item: item(v)? });
    }
    if let Some(v) = has("put_back") {
        return Ok(What::PutBack { item: item(v)? });
    }
    if let Some(v) = has("bring") {
        return Ok(What::Bring { item: item(v)? });
    }
    if let Some(v) = has("hold") {
        return Ok(What::Hold {
            item: item(v)?,
            field: text(v, "field"),
        });
    }
    if let Some(v) = has("yield") {
        return Ok(What::Yield {
            item: item(v)?,
            field: text(v, "field"),
        });
    }
    if let Some(v) = has("rule") {
        return Ok(What::Rule(read_rule(
            v.as_table().ok_or("`rule` isn't a table")?,
        )?));
    }
    if let Some(v) = has("several") {
        let all = v.as_array().into_iter().flatten();
        return Ok(What::Several(
            all.map(|w| read_what(w.as_table().ok_or("it isn't a table")?))
                .collect::<Result<_, String>>()?,
        ));
    }
    Err("it has no action".to_owned())
}

/// A rule as a table: `of`, `only`, `but`, and its deeds under `do`, each named by what it is.
#[must_use]
pub fn rule_to(r: &Rule) -> toml::Table {
    let mut t = toml::Table::new();
    t.insert("of".into(), r.of.as_str().into());
    if !r.only.is_empty() {
        t.insert("only".into(), texts(&r.only));
    }
    if !r.but.is_empty() {
        t.insert("but".into(), texts(&r.but));
    }
    let deeds = r.deeds.iter().map(|d| deed_to(d).into()).collect();
    t.insert("do".into(), toml::Value::Array(deeds));
    t
}

/// Refuses a table that says something it has no place for: what a person mistyped must not go
/// by unheard.
fn only(t: &toml::Table, what: &str, known: &[&str]) -> Result<(), String> {
    match t.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(format!(
            "{what} can't have `{k}`. Allowed: {}",
            known.join(", ")
        )),
        None => Ok(()),
    }
}

/// The rule the table `t` is.
///
/// # Errors
/// A table that isn't one, as a sentence.
pub fn read_rule(t: &toml::Table) -> Result<Rule, String> {
    only(t, "a rule", &["of", "only", "but", "do"])?;
    let deeds = t.get("do").and_then(toml::Value::as_array);
    Ok(Rule {
        of: t
            .get("of")
            .and_then(toml::Value::as_str)
            .ok_or("the rule has no search (`of`)")?
            .to_owned(),
        only: strings(t.get("only")).into_iter().collect(),
        but: strings(t.get("but")).into_iter().collect(),
        deeds: deeds
            .into_iter()
            .flatten()
            .map(|d| read_deed(d.as_table().ok_or("an action isn't a table")?))
            .collect::<Result<_, String>>()?,
    })
}

fn deed_to(d: &Deed) -> toml::Table {
    let pairs = |all: &[(toml::Value, toml::Value)]| {
        let pair =
            |(a, b): &(toml::Value, toml::Value)| toml::Value::Array(vec![a.clone(), b.clone()]);
        toml::Value::Array(all.iter().map(pair).collect())
    };
    let all: Vec<(&str, Option<toml::Value>)> = match d {
        Deed::Set { field, to } => vec![("set", Some(field.as_str().into())), ("to", to.clone())],
        Deed::Reckon {
            field,
            times,
            plus,
            least,
            most,
        } => {
            let unless = |v: f64, plain: f64| (v.to_bits() != plain.to_bits()).then(|| v.into());
            vec![
                ("reckon", Some(field.as_str().into())),
                ("times", unless(*times, 1.0)),
                ("plus", unless(*plus, 0.0)),
                ("least", least.map(Into::into)),
                ("most", most.map(Into::into)),
            ]
        }
        Deed::Copy { field, from } => vec![
            ("copy", Some(from.as_str().into())),
            ("to", Some(field.as_str().into())),
        ],
        Deed::As { field, month } => vec![
            ("as", Some(field.as_str().into())),
            ("in", Some(month.as_str().into())),
        ],
        Deed::Trade {
            field,
            by,
            sense,
            list,
        } => vec![
            ("trade", Some(field.as_str().into())),
            ("by", by.as_deref().map(Into::into)),
            ("sense", sense.as_deref().map(Into::into)),
            ("list", Some(pairs(list))),
        ],
        Deed::Rename { table, list, best } => {
            let list: Vec<(toml::Value, toml::Value)> = list
                .iter()
                .map(|(a, b)| (a.as_str().into(), b.as_str().into()))
                .collect();
            vec![
                ("rename", Some(table.as_str().into())),
                ("list", Some(pairs(&list))),
                ("best", Some(best.as_str().into())),
            ]
        }
        Deed::Words { field, old, new } => vec![
            ("words", Some(field.as_str().into())),
            ("old", Some(old.as_str().into())),
            ("new", Some(new.as_str().into())),
        ],
        Deed::Entries { field, put, take } => {
            let some =
                |v: &Vec<toml::Value>| (!v.is_empty()).then(|| toml::Value::Array(v.clone()));
            vec![
                ("entries", Some(field.as_str().into())),
                ("put", some(put)),
                ("take", some(take)),
            ]
        }
        Deed::Swap { field, list } => vec![
            ("swap", Some(field.as_str().into())),
            ("list", Some(pairs(list))),
        ],
        Deed::TakeOut => vec![("take_out", Some(true.into()))],
        Deed::Bring => vec![("bring", Some(true.into()))],
    };
    all.into_iter()
        .filter_map(|(k, v)| Some((k.to_owned(), v?)))
        .collect()
}

/// What a deed can be, each by the word that says it, with the others it takes.
const DEEDS: [&[&str]; 11] = [
    &["set", "to"],
    &["reckon", "times", "plus", "least", "most"],
    &["copy", "to"],
    &["as", "in"],
    &["trade", "by", "sense", "list"],
    &["rename", "list", "best"],
    &["words", "old", "new"],
    &["entries", "put", "take"],
    &["swap", "list"],
    &["take_out"],
    &["bring"],
];

fn read_deed(t: &toml::Table) -> Result<Deed, String> {
    let known = DEEDS
        .into_iter()
        .find(|d| t.contains_key(d[0]))
        .ok_or_else(|| {
            let all: Vec<&str> = DEEDS.iter().map(|d| d[0]).collect();
            format!("an action must have one of {}", all.join(", "))
        })?;
    only(t, &format!("an action with `{}`", known[0]), known)?;
    let has = |k: &str| t.get(k).and_then(toml::Value::as_str).map(str::to_owned);
    let need = |k: &str| has(k).ok_or_else(|| format!("an action is missing its `{k}`"));
    let number = |k: &str| {
        let v = t.get(k)?;
        #[allow(clippy::cast_precision_loss)]
        v.as_float().or_else(|| v.as_integer().map(|i| i as f64))
    };
    let all = |k: &str| {
        let v = t.get(k).and_then(toml::Value::as_array);
        v.cloned().unwrap_or_default()
    };
    let pairs = || {
        all("list")
            .into_iter()
            .map(|p| match p.as_array().map(Vec::as_slice) {
                Some([a, b]) => Ok((a.clone(), b.clone())),
                _ => Err("a `list` needs pairs of old and new".to_owned()),
            })
            .collect::<Result<Vec<(toml::Value, toml::Value)>, String>>()
    };
    if let Some(field) = has("set") {
        return Ok(Deed::Set {
            field,
            to: t.get("to").cloned(),
        });
    }
    if let Some(field) = has("reckon") {
        return Ok(Deed::Reckon {
            field,
            times: number("times").unwrap_or(1.0),
            plus: number("plus").unwrap_or(0.0),
            least: number("least"),
            most: number("most"),
        });
    }
    if let Some(from) = has("copy") {
        let field = need("to")?;
        return Ok(Deed::Copy { field, from });
    }
    if let Some(field) = has("as") {
        let month = need("in")?;
        return Ok(Deed::As { field, month });
    }
    if let Some(field) = has("trade") {
        return Ok(Deed::Trade {
            field,
            by: has("by"),
            sense: has("sense"),
            list: pairs()?,
        });
    }
    if let Some(table) = has("rename") {
        let text = |v: &toml::Value| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| "entries to rename must be given by name".to_owned())
        };
        let list = pairs()?;
        return Ok(Deed::Rename {
            table,
            list: list
                .iter()
                .map(|(a, b)| Ok((text(a)?, text(b)?)))
                .collect::<Result<_, String>>()?,
            best: has("best").unwrap_or_default(),
        });
    }
    if let Some(field) = has("words") {
        return Ok(Deed::Words {
            field,
            old: need("old")?,
            new: need("new")?,
        });
    }
    if let Some(field) = has("swap") {
        let list = pairs()?;
        return Ok(Deed::Swap { field, list });
    }
    if let Some(field) = has("entries") {
        return Ok(Deed::Entries {
            field,
            put: all("put"),
            take: all("take"),
        });
    }
    Ok(if known[0] == "bring" {
        Deed::Bring
    } else {
        Deed::TakeOut
    })
}
