//! How the lists inside a world's things are made, counted in the world itself: which part of an
//! entry says what sort it is of, which parts entries of that sort have, and what those mostly are.
//!
//! A schema says what an entry can have, and that may be forty parts. Of all the entries of one
//! sort a world holds nearly all have the same three or four, and some of those always the same
//! value: so that is what a new one starts with, what a person is asked for, and what needn't be
//! said of one that has it ([`crate::entries`]).

use std::collections::{BTreeMap, HashMap};

use rayon::prelude::*;

use crate::meaning::{fold, Beside, Place, Saying, Test, What};
use crate::run::Read;
use crate::schema::{Schema, Type};
use crate::store::{NameId, ValueId};
use crate::value::{encode, List, Table, Val};

/// A list that things of a kind have: a field of theirs, or a list in each entry of that.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ListOf {
    /// The kind, by its place in the schema.
    pub kind: u8,
    /// The field, by its whole name.
    pub field: String,
    /// The part of that field's entries it is, when it isn't the field itself.
    pub inside: Option<String>,
}

impl ListOf {
    #[must_use]
    pub fn new(kind: u8, field: impl Into<String>) -> Self {
        Self {
            kind,
            field: field.into(),
            inside: None,
        }
    }

    /// The list in the part `name` of this one's entries.
    #[must_use]
    pub fn within(&self, name: &str) -> Self {
        Self {
            inside: Some(name.to_owned()),
            ..self.clone()
        }
    }

    /// The names, as [`fold`] has them, that lead from the field's value to the part `part` of an
    /// entry; to the entry itself without one.
    #[must_use]
    pub fn path(&self, part: Option<&str>) -> Vec<String> {
        let names = self.inside.as_deref().into_iter().chain(part);
        names.map(fold).collect()
    }

    /// The parts its entries can have, each with its type, in the order of their names; `None` when
    /// it is no list whose entries have parts.
    #[must_use]
    pub fn parts<'s>(&self, schema: &'s Schema) -> Option<Vec<(&'s str, Type<'s>)>> {
        entry(schema.type_of(self.kind, &self.field, &self.path(None))?)
            .map(|t| t.parts().collect())
    }

    /// Those of its entries' parts that are such lists themselves.
    #[must_use]
    pub fn lists<'s>(&self, schema: &'s Schema) -> Vec<&'s str> {
        if self.inside.is_some() {
            return Vec::new();
        }
        let parts = self.parts(schema).unwrap_or_default().into_iter();
        let lists = parts.filter(|(_, t)| entry(*t).is_some());
        lists.map(|(name, _)| name).collect()
    }
}

/// The type of the entries of a list of the type `list`, when they have parts: one entry may be
/// written as its one part alone.
fn entry(list: Type<'_>) -> Option<Type<'_>> {
    if !matches!(list, Type::List(_, None)) {
        return None;
    }
    match list.each()? {
        each @ Type::Table(_) => Some(each),
        Type::Either(all) => {
            let mut all = all.iter().filter_map(Type::read);
            all.find(|t| matches!(t, Type::Table(_)))
        }
        _ => None,
    }
}

/// How the lists of a world are made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Habits {
    of: HashMap<ListOf, Habit>,
    /// Of a list no thing has.
    none: Habit,
}

/// How the entries of one list are made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Habit {
    /// The part that says what sort of entry one is.
    pub sort: Option<String>,
    /// Whether what the other parts are is up to the sort, so that nothing can be said without it.
    pub first: bool,
    /// The part that says which entry it is, counted from 0.
    pub counts: Option<String>,
    /// Whether most are written as their one part alone.
    pub bare: bool,
    /// The sort of one that doesn't say its own, as it is kept: of a number, 0.
    pub unsaid: Option<Vec<u8>>,
    all: Usual,
    /// By the sort's value, as it is kept.
    by: BTreeMap<Vec<u8>, Usual>,
}

/// What entries mostly have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usual {
    /// How many there are.
    pub entries: usize,
    /// Their parts, those the most have first.
    pub parts: Vec<Had>,
    /// The part that says what one is about, and those that only say how much of that it is: a
    /// property, and its value. None where no part says more than the others.
    pub main: Vec<String>,
}

/// A part some entries have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Had {
    pub name: String,
    /// How many entries have it.
    pub entries: usize,
    /// The value most of these have, as it is kept, and how many do.
    pub most: Vec<u8>,
    pub alike: usize,
}

impl Had {
    /// Whether so many in a hundred of those that have it have the same value.
    #[must_use]
    pub const fn is_same_in(&self, hundredths: usize) -> bool {
        self.alike * 100 >= self.entries * hundredths
    }
}

impl Usual {
    /// The part called so, when any has it.
    #[must_use]
    pub fn part(&self, name: &str) -> Option<&Had> {
        self.parts.iter().find(|p| p.name == name)
    }

    /// How many in a hundred have the part `name`.
    #[must_use]
    pub fn hundredths(&self, name: &str) -> usize {
        let had = self.part(name).map_or(0, |p| p.entries);
        had * 100 / self.entries.max(1)
    }
}

impl Habit {
    /// What entries of the sort `sort`, the value of [`Habit::sort`] as it is kept, mostly have;
    /// what all have without one, and nothing when the world has none of that sort.
    #[must_use]
    pub fn of(&self, sort: Option<&[u8]>) -> &Usual {
        static NONE: Usual = Usual {
            entries: 0,
            parts: Vec::new(),
            main: Vec::new(),
        };
        match sort {
            None => &self.all,
            Some(v) => self.by.get(v).unwrap_or(&NONE),
        }
    }

    /// What entries such as `t` mostly have.
    #[must_use]
    pub fn like(&self, t: Table<'_>) -> &Usual {
        self.of(self.sort_of(t))
    }

    /// The sort of `t`, as it is kept.
    #[must_use]
    pub fn sort_of<'t>(&'t self, t: Table<'t>) -> Option<&'t [u8]> {
        let sort = self.sort.as_deref()?;
        let own = t.parts().find(|(name, _)| *name == sort).map(|(_, v)| v);
        own.or(self.unsaid.as_deref())
    }

    /// The sorts the world has, as they are kept, the most frequent first.
    #[must_use]
    pub fn sorts(&self) -> Vec<&[u8]> {
        let mut all: Vec<_> = self.by.iter().collect();
        all.sort_by_key(|(_, u)| std::cmp::Reverse(u.entries));
        all.into_iter().map(|(v, _)| v.as_slice()).collect()
    }
}

/// So few entries say nothing of what others are like.
pub const FEW: usize = 8;
/// A value nearly all have: so many in a hundred.
pub const NEARLY: usize = 97;
/// A part that says a sort is one so many in a hundred have: a number may be left out for 0.
const SORTED: usize = 75;
/// Text of more bytes than these is never two entries' habit.
const LONG: usize = 48;
/// A part whose texts are as long as this on the whole is what an entry is about.
const SPEECH: usize = 20;

impl Habits {
    /// Counted in all the world has at layer `at`.
    #[must_use]
    pub fn of<R: Read>(read: &R, at: usize) -> Self {
        let schema = &read.annals().schema;
        let kinds = (0..schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
        let mut found: Vec<(ListOf, Vec<ValueId>)> = Vec::new();
        for kind in kinds {
            let fields = schema.fields_of(kind).into_iter();
            let own: Vec<(ListOf, NameId)> = fields
                .map(|f| ListOf::new(kind, f))
                .filter(|of| of.parts(schema).is_some())
                .filter_map(|of| read.find_name(&of.field).map(|n| (of, n)))
                .collect();
            if own.is_empty() {
                continue;
            }
            let things = read.at(read.annals().of_kind(kind), at, |_, state| {
                let has = |n: NameId| Some(state.get(n)?.value);
                let all: Vec<_> = own.iter().map(|(_, n)| has(*n)).collect();
                all.iter().any(Option::is_some).then_some(all)
            });
            found.extend(own.into_iter().enumerate().map(|(i, (of, _))| {
                let values = things.iter().filter_map(|t| t[i]).collect();
                (of, values)
            }));
        }
        let all = found.par_iter().flat_map_iter(|(of, values)| {
            let whole = values.iter().filter_map(|v| read.value(*v).list());
            let whole: Vec<List<'_>> = whole.collect();
            let inner = of.lists(schema).into_iter().map(|name| {
                let entries = whole.iter().flat_map(|l| l.iter());
                let lists = entries.filter_map(|e| e.table()?.get(name)?.list());
                (of.within(name), lists.collect::<Vec<_>>())
            });
            let mut all: Vec<_> = inner.collect();
            all.push((of.clone(), whole));
            all.into_iter().map(|(of, lists)| {
                let habit = count(schema, &of, &lists);
                (of, habit)
            })
        });
        Self {
            of: all.collect(),
            none: Habit::default(),
        }
    }

    /// How the entries of the list `of` are made.
    #[must_use]
    pub fn like(&self, of: &ListOf) -> &Habit {
        self.of.get(of).unwrap_or(&self.none)
    }

    /// The lists some thing has, with how each is made.
    pub fn iter(&self) -> impl Iterator<Item = (&ListOf, &Habit)> {
        self.of.iter()
    }
}

/// Whether `v` says nothing: 0, no text, no entries.
pub(crate) fn is_nothing(v: Val<'_>) -> bool {
    match v {
        Val::Int(i) => i == 0,
        Val::Float(f) => f == 0.0,
        Val::Text(t) => t.is_empty(),
        Val::Bool(b) => !b,
        Val::List(l) => l.is_empty(),
        Val::Table(t) => t.is_empty(),
        Val::Time(_) => false,
    }
}

/// So many lists are counted at a time, on each core.
const SOME: usize = 256;

/// Entries while they are counted.
#[derive(Default)]
struct Tally<'v> {
    entries: usize,
    parts: Vec<(&'v str, Counted<'v>)>,
}

#[derive(Default)]
struct Counted<'v> {
    entries: usize,
    /// How many of these have something there.
    some: usize,
    /// The letters of those that are text.
    letters: usize,
    values: HashMap<&'v [u8], usize>,
    /// The first that says something, and the entry it is in.
    first: Option<(Val<'v>, Table<'v>)>,
}

impl<'v> Tally<'v> {
    /// The entries of `lists`.
    fn of(lists: &[List<'v>]) -> Self {
        let some = lists.par_chunks(SOME).map(|some| {
            let mut all = Self::default();
            for t in tables(some) {
                all.add(t);
            }
            all
        });
        some.reduce(Self::default, Self::and)
    }

    /// The entries of `lists`, by the value of their part `sort`; `unsaid` is that of one without.
    fn by(lists: &[List<'v>], sort: &str, unsaid: Option<&'v [u8]>) -> BTreeMap<&'v [u8], Self> {
        let some = lists.par_chunks(SOME).map(|some| {
            let mut by: BTreeMap<&[u8], Self> = BTreeMap::new();
            for t in tables(some) {
                let own = t.parts().find(|(name, _)| *name == sort).map(|(_, v)| v);
                if let Some(v) = own.or(unsaid) {
                    by.entry(v).or_default().add(t);
                }
            }
            by
        });
        some.reduce(BTreeMap::new, |mut all, more| {
            for (v, tally) in more {
                let had = all.remove(v).unwrap_or_default();
                all.insert(v, had.and(tally));
            }
            all
        })
    }

    fn add(&mut self, t: Table<'v>) {
        self.entries += 1;
        for (name, kept) in t.parts() {
            let part = self.named(name);
            part.entries += 1;
            let v = Val::read(kept);
            part.letters += v.str().map_or(0, str::len);
            if !is_nothing(v) {
                part.some += 1;
                part.first = part.first.or(Some((v, t)));
            }
            if kept.len() <= LONG {
                *part.values.entry(kept).or_default() += 1;
            }
        }
    }

    /// These and those of `more`, which come after them.
    fn and(mut self, more: Self) -> Self {
        self.entries += more.entries;
        for (name, p) in more.parts {
            let part = self.named(name);
            part.entries += p.entries;
            part.some += p.some;
            part.letters += p.letters;
            part.first = part.first.or(p.first);
            if part.values.is_empty() {
                part.values = p.values;
                continue;
            }
            for (v, n) in p.values {
                *part.values.entry(v).or_default() += n;
            }
        }
        self
    }

    fn named(&mut self, name: &'v str) -> &mut Counted<'v> {
        let at = self.parts.iter().position(|p| p.0 == name);
        let at = at.unwrap_or_else(|| {
            self.parts.push((name, Counted::default()));
            self.parts.len() - 1
        });
        &mut self.parts[at].1
    }

    fn part(&self, name: &str) -> Option<&Counted<'v>> {
        self.parts.iter().find(|p| p.0 == name).map(|p| &p.1)
    }
}

/// The entries of `lists` that have parts.
fn tables<'l, 'v: 'l>(lists: &'l [List<'v>]) -> impl Iterator<Item = Table<'v>> + 'l {
    lists.iter().flat_map(|l| l.iter()).filter_map(Val::table)
}

impl Counted<'_> {
    /// The value the most have, and how many do; of several, the one that comes first.
    fn most(&self) -> (&[u8], usize) {
        let all = self.values.iter().map(|(v, n)| (*v, *n));
        all.max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
            .unwrap_or((&[], 0))
    }
}

/// What a part of an entry says to a person.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Says {
    Thing,
    Property,
    /// A value of the property in that part.
    ValueOf(String),
    Word,
    /// Text of so many letters on the whole.
    Text(usize),
    Number,
    Other,
}

/// A list whose entries are counted, and what the schema says of their parts.
struct Counting<'s> {
    schema: &'s Schema,
    of: &'s ListOf,
    parts: Vec<(&'s str, Type<'s>)>,
}

impl Counting<'_> {
    /// What the schema says of the part `name`, and how far down what it says of the list.
    fn place(&self, name: &str) -> Option<(usize, &Place)> {
        let path = self.of.path(Some(name));
        let places = self.schema.meaning.places(self.of.kind, &self.of.field);
        (places.enumerate()).find(|(_, p)| !p.key && p.leads(&path))
    }

    /// What values of the part `name` may say.
    fn sayings(&self, name: &str) -> &[Saying] {
        self.place(name).map_or(&[], |(_, p)| &p.says)
    }

    fn type_of(&self, name: &str) -> Option<Type<'_>> {
        self.parts.iter().find(|p| p.0 == name).map(|p| p.1)
    }

    /// What the part `name` says, by one entry that has something there.
    fn says(&self, name: &str, part: &Counted<'_>) -> Says {
        let Some((v, t)) = part.first else {
            return Says::Other;
        };
        let holds = |s: &&Saying| {
            let mut when = s.when.iter();
            s.takes(v) && when.all(|w| w.holds(Some(t), &|_| None, &|_| false))
        };
        match self.sayings(name).iter().find(holds).map(|s| &s.what) {
            Some(What::Names(n)) => match n.kinds().next() {
                Some((form, _)) if n.is_whole(form) => return Says::Thing,
                // A number that says more than a thing's name is no name.
                Some(_) => return Says::Other,
                // A name that is shared, and nothing's own.
                None => {}
            },
            Some(What::Property(_)) => return Says::Property,
            Some(What::ValueOf {
                at: Beside::Here(at),
                ..
            }) => return Says::ValueOf(at.clone()),
            Some(What::Enum(_)) => return Says::Word,
            Some(What::ValueOf { .. }) | None => {}
        }
        match (self.type_of(name), v) {
            (Some(Type::Name(_)), _) => Says::Word,
            (_, Val::Text(_)) => Says::Text(part.letters / part.some.max(1)),
            (Some(Type::Whole | Type::Hex | Type::Real), _) => Says::Number,
            _ => Says::Other,
        }
    }

    /// Whether anybody reads the part for what it says.
    fn is_told(&self, name: &str) -> bool {
        is_told(self.schema, name, self.type_of(name))
    }

    /// The parts the entries of `tally` are about, but for those in `not`; `all` are the entries
    /// of every sort when they are of one.
    fn main(&self, tally: &Tally<'_>, not: &[&str], all: Option<&Tally<'_>>) -> Vec<String> {
        let told = |name: &&str| !not.contains(name) && self.is_told(name);
        let mut parts: Vec<(&str, &Counted<'_>, Says)> = (tally.parts.iter())
            .filter(|(name, p)| told(name) && p.some * 2 >= tally.entries)
            .map(|(name, p)| (*name, p, self.says(name, p)))
            .collect();
        parts.sort_by_key(|p| std::cmp::Reverse(p.1.some));
        let varied = |p: &Counted<'_>| p.entries < FEW || p.most().1 * 100 < p.entries * NEARLY;
        let find = |is: &dyn Fn(&Says) -> bool| parts.iter().find(|p| is(&p.2)).map(|p| p.0);
        if let Some(thing) = find(&|s| *s == Says::Thing) {
            return vec![thing.to_owned()];
        }
        if let Some(property) = find(&|s| *s == Says::Property) {
            let own = |s: &Says| matches!(s, Says::ValueOf(at) if at == property);
            let mut out = vec![property.to_owned()];
            // A value may be 0 as well as anything, and may be left out then: what most of all
            // sorts have this one can have too.
            let values = [Some(tally), all].into_iter().flatten().flat_map(|of| {
                let most = of.parts.iter().filter(|(_, p)| p.entries * 2 >= of.entries);
                most.filter(|(name, p)| own(&self.says(name, p)))
            });
            let mut values: Vec<&str> = values.map(|(name, _)| *name).collect();
            // As the schema tells of them: the least before the most.
            values.sort_by_key(|name| (self.place(name).map(|p| p.0), *name));
            values.dedup();
            out.extend(values.into_iter().map(str::to_owned));
            return out;
        }
        parts.retain(|p| varied(p.1));
        let text = |least: usize| {
            let long = parts.iter().filter_map(|p| match p.2 {
                Says::Text(letters) if letters >= least => Some((letters, p.0)),
                _ => None,
            });
            long.max().map(|t| t.1)
        };
        let word = || {
            let words = parts.iter().filter(|p| p.2 == Says::Word);
            words.max_by_key(|p| p.1.values.len()).map(|p| p.0)
        };
        // A number says what it is of only where no other sort has the like.
        let rare = |name: &str| {
            let had = |all: &Tally<'_>| all.part(name).map_or(0, |p| p.entries) * 10 < all.entries;
            all.is_some_and(had)
        };
        let number = || {
            let mut own = parts.iter().filter(|p| p.2 == Says::Number && rare(p.0));
            own.next().filter(|_| own.next().is_none()).map(|p| p.0)
        };
        let one = text(SPEECH)
            .or_else(word)
            .or_else(|| text(0))
            .or_else(number);
        one.map(|n| vec![n.to_owned()]).unwrap_or_default()
    }

    /// The part that says what sort of entry one of `all` is, and whether the others are up to it.
    fn sort(&self, all: &Tally<'_>) -> Option<(String, bool)> {
        let of_all = |name: &str| {
            let part = all.part(name);
            part.filter(|p| p.entries * 100 >= all.entries * SORTED && p.first.is_some())
        };
        let mut words: Vec<(usize, usize, &str)> = Vec::new();
        for (name, of) in &self.parts {
            let Some(part) = of_all(name) else { continue };
            let is_name = matches!(of, Type::Name(_));
            if !is_name && self.says(name, part) != Says::Word {
                continue;
            }
            let on = |t: &Test| matches!(t, Test::Field(Beside::Here(f), _) if f == name);
            let hang = self.parts.iter().filter(|(other, _)| {
                let mut says = self.sayings(other).iter();
                says.any(|s| s.when.iter().any(on))
            });
            words.push((hang.count(), part.values.len(), name));
        }
        let (hang, _, name) = words.into_iter().max()?;
        let is_name = matches!(self.type_of(name), Some(Type::Name(_)));
        if hang == 0 {
            // One that says the same of all of them, or that is all there is to one, is no sort.
            let part = all.part(name)?;
            let same = part.entries >= FEW && part.most().1 * 100 >= part.entries * NEARLY;
            if same || self.main(all, &[name], None).is_empty() {
                return None;
            }
        }
        Some((name.to_owned(), is_name && hang > 0))
    }

    /// The part that is its entry's place in nearly every one of `lists`.
    fn counts(&self, lists: &[List<'_>]) -> Option<String> {
        let mut found: Vec<(&str, usize)> = (self.parts.iter())
            .filter(|(name, t)| *t == Type::Whole && self.sayings(name).is_empty())
            .map(|(name, _)| (*name, 0))
            .collect();
        let mut several = 0;
        for l in lists {
            let n = l.len();
            if n < 2 {
                continue;
            }
            several += 1;
            for (name, yes) in &mut found {
                *yes += usize::from(is_counted(l.iter().map(Val::table), name));
            }
        }
        let nearly = |yes: usize| several >= FEW && yes * 100 >= several * NEARLY;
        let found = found.into_iter().find(|(_, yes)| nearly(*yes));
        found.map(|(name, _)| name.to_owned())
    }

    /// The part one is written as that is written as one part alone, by what the schema says of
    /// both: they are of one type, and name the same things.
    fn alone(&self) -> Option<&str> {
        let own = self.of.path(None);
        let list = self.schema.type_of(self.of.kind, &self.of.field, &own)?;
        let Type::Either(all) = list.each()? else {
            return None;
        };
        let all: Vec<Type<'_>> = all.iter().filter_map(Type::read).collect();
        let kinds = |says: &[Saying]| -> Vec<u8> {
            let all = says.iter().filter_map(Saying::naming);
            all.flat_map(|n| n.kinds().map(|k| k.1)).collect()
        };
        let mut places = self.schema.meaning.places(self.of.kind, &self.of.field);
        let whole = places.find(|p| !p.key && p.leads(&own));
        let named = whole.map_or_else(Vec::new, |p| kinds(&p.says));
        let mut parts = self.parts.iter().filter(|(_, t)| all.contains(t));
        let part = parts.find(|(name, _)| kinds(self.sayings(name)) == named);
        part.map(|p| p.0)
    }

    fn usual(&self, tally: &Tally<'_>, not: &[&str], all: Option<&Tally<'_>>) -> Usual {
        let mut parts: Vec<Had> = (tally.parts.iter())
            .map(|(name, p)| {
                let (most, alike) = p.most();
                Had {
                    name: (*name).to_owned(),
                    entries: p.entries,
                    most: most.to_vec(),
                    alike,
                }
            })
            .collect();
        parts.sort_by_key(|p| std::cmp::Reverse(p.entries));
        Usual {
            entries: tally.entries,
            parts,
            main: self.main(tally, not, all),
        }
    }
}

/// Whether anybody reads the part `name`, of the type `of`, for what it says: not one that notes
/// when something was, or that the game keeps for itself.
pub(crate) fn is_told(schema: &Schema, name: &str, of: Option<Type<'_>>) -> bool {
    !schema.is_noted(name) && of != Some(Type::Time)
}

/// Whether the part `name` of each of `entries` is its place, from 0; one left out is 0.
pub(crate) fn is_counted<'v>(entries: impl Iterator<Item = Option<Table<'v>>>, name: &str) -> bool {
    let mut entries = entries.enumerate();
    entries.all(|(i, t)| {
        let v = t.and_then(|t| t.get(name));
        v.map_or(Some(0), Val::int) == i64::try_from(i).ok()
    })
}

/// How the entries of `lists`, each the list `of` of some thing, are made.
fn count(schema: &Schema, of: &ListOf, lists: &[List<'_>]) -> Habit {
    let counting = Counting {
        schema,
        of,
        parts: of.parts(schema).unwrap_or_default(),
    };
    let all = Tally::of(lists);
    let entries: usize = lists.iter().map(|l| l.len()).sum();
    let counts = counting.counts(lists);
    let sort = counting.sort(&all);
    let nought = {
        let mut kept = Vec::new();
        encode(&toml::Value::Integer(0), &mut kept);
        kept
    };
    let is_number = |s: &str| matches!(counting.type_of(s), Some(Type::Whole | Type::Hex));
    let unsaid = sort
        .as_ref()
        .filter(|s| is_number(&s.0))
        .map(|_| &nought[..]);
    let by = sort
        .as_ref()
        .map(|(sort, _)| Tally::by(lists, sort, unsaid));
    let not: Vec<&str> = [counts.as_deref(), sort.as_ref().map(|s| s.0.as_str())]
        .into_iter()
        .flatten()
        .chain(of.lists(schema))
        .collect();
    let by = by.into_iter().flatten();
    let by = by.map(|(v, tally)| (v.to_vec(), counting.usual(&tally, &not, Some(&all))));
    let bare = entries > all.entries * 2;
    let mut usual = counting.usual(&all, &not, None);
    if bare && usual.main.is_empty() {
        usual.main = counting.alone().map(str::to_owned).into_iter().collect();
    }
    Habit {
        bare,
        unsaid: unsaid.map(<[u8]>::to_vec),
        by: by.collect(),
        all: usual,
        first: sort.as_ref().is_some_and(|s| s.1),
        sort: sort.as_ref().map(|s| s.0.clone()),
        counts: counts.clone(),
    }
}
