//! A rule: one change said once for every thing it is about. *Every bow, crossbow and thrown
//! weapon needs Missile Weapons now; the shop's price is half; "Sword" in a name is "Heavy
//! Weapon".*
//!
//! A rule is a question ([`Ask`]), what to do to each thing that answers it ([`Deed`]), and the
//! things it leaves alone; the question can be asked of some things only. It is kept as it was
//! said, so it can be read, changed and done again: over what a later layer brought, or over a
//! world that has moved on. [`crate::lines`] has what it does in words.
//!
//! Everything a rule does to a thing it reads off the thing as it was before the rule: two deeds
//! never see each other's work, so their order doesn't matter, and a field can take what another
//! had while that other changes.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;

use crate::ask::Ask;
use crate::draft::View;
use crate::find::Fields;
use crate::meaning::folds_to;
use crate::run::{Read, State};
use crate::scores::settle;
use crate::store::{ItemId, NameId};
use crate::value::{encode, same_text, Val};

/// One change for everything a question is about.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rule {
    /// What it is about, as a question.
    pub of: String,
    /// The things the question is asked of, by name; of all when it has none.
    pub only: BTreeSet<String>,
    pub deeds: Vec<Deed>,
    /// The things it leaves alone, by name.
    pub but: BTreeSet<String>,
}

/// One thing a rule does to each thing it is about.
///
/// A field is named as a question names it: by its whole name or its last part, and on into its
/// value (`skill.Sword.init_level`, `create_list.shade`, there in every entry).
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// The field reads so; `None`, it has none.
    Set {
        field: String,
        to: Option<toml::Value>,
    },
    /// The number there is multiplied, then added to, and kept between two others. A whole number
    /// stays whole.
    Reckon {
        field: String,
        times: f64,
        plus: f64,
        least: Option<f64>,
        most: Option<f64>,
    },
    /// The field reads as another does.
    Copy { field: String, from: String },
    /// The field, or each of the table `field`, reads as it does at another layer, where the thing
    /// is there then.
    As { field: String, month: String },
    /// The field reads as a list of old and new says of the value it had, or of the value of the
    /// field `by`; of a value the list doesn't have, it stays. Where the old values are of an enum
    /// (`sense`) only beside what other fields say, one that isn't there stays too.
    Trade {
        field: String,
        by: Option<String>,
        sense: Option<String>,
        list: Vec<(toml::Value, toml::Value)>,
    },
    /// Entries of a table go by other names; where several come to one, the one whose part `best`
    /// is highest stays.
    Rename {
        table: String,
        list: Vec<(String, String)>,
        best: String,
    },
    /// Words of a text are other words.
    Words {
        field: String,
        old: String,
        new: String,
    },
    /// Entries are put into a list, at its end unless it has them, and taken out of it: each that
    /// has all the parts one to take has.
    Entries {
        field: String,
        put: Vec<toml::Value>,
        take: Vec<toml::Value>,
    },
    /// Entries of a list get other parts: each that has all the parts one of the first has gets
    /// those of the second beside it, and keeps the rest. One that the list has already then goes.
    Swap {
        field: String,
        list: Vec<(toml::Value, toml::Value)>,
    },
    /// The thing is taken out.
    TakeOut,
    /// The thing, which first comes at a later layer, comes at this one.
    Bring,
}

/// A rule that writes more text than this, over all it is about, isn't done: one that puts a long text
/// into everything there is would take all the memory there is.
const MOST_TEXT: usize = 500_000_000;

/// How long the texts in `v` are together.
pub(crate) fn letters(v: &toml::Value) -> usize {
    match v {
        toml::Value::String(s) => s.len(),
        toml::Value::Array(a) => a.iter().map(letters).sum(),
        toml::Value::Table(t) => t.iter().map(|(k, v)| k.len() + letters(v)).sum(),
        _ => 0,
    }
}

/// What a rule would do to one thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Would {
    pub item: ItemId,
    pub what: Fate,
}

/// What becomes of a thing.
#[derive(Clone, Debug, PartialEq)]
pub enum Fate {
    /// These fields read otherwise: each, and what it reads then.
    Reads(Vec<(String, Option<toml::Value>)>),
    /// It is taken out.
    Out,
    /// It comes already.
    Comes,
}

/// What a rule would do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub changes: Vec<Would>,
    /// The things it is about that read so already.
    pub so_already: Vec<ItemId>,
    /// The things it is about that it leaves alone.
    pub left: Vec<ItemId>,
}

/// How long a rule may make a text, in bytes: many times what anybody writes in one.
const LONGEST: usize = 16 << 10;

/// A deed with its fields looked up.
struct Ready<'a> {
    deed: &'a Deed,
    /// The fields it changes.
    field: Fields,
    /// Those of them that nobody named: texts inside of what was named.
    inside: BTreeSet<(NameId, Vec<String>)>,
    /// The fields it reads.
    from: Fields,
    /// The layer it reads them at.
    at: usize,
}

impl Rule {
    /// What the rule would do to the world of `view` at layer `at`.
    ///
    /// # Errors
    /// A question that doesn't read, a deed on a field nothing has, or one that looks at a layer
    /// there isn't.
    pub fn plan(&self, view: &View<'_>, at: usize) -> Result<Plan, String> {
        self.plan_within(view, at, MOST_TEXT)
    }

    /// [`Self::plan`], where no more than `most` letters are written.
    ///
    /// # Errors
    /// As [`Self::plan`].
    #[doc(hidden)]
    pub fn plan_within(&self, view: &View<'_>, at: usize, most: usize) -> Result<Plan, String> {
        let ask = Ask::read(&self.of, &view.annals.schema)?;
        let deeds: Vec<Ready<'_>> = self
            .deeds
            .iter()
            .map(|d| Ready::new(d, view, at))
            .collect::<Result<_, _>>()?;
        let mut found = ask.find(view, at);
        if !self.only.is_empty() {
            found.retain(|i| self.only.contains(view.item_name(*i)));
        }
        let (left, about): (Vec<ItemId>, Vec<ItemId>) = found
            .into_iter()
            .partition(|i| self.but.contains(view.item_name(*i)));
        let text = AtomicUsize::new(0);
        let done: Vec<Result<Option<Would>, String>> = about
            .par_chunks(256)
            .map(|run| {
                let mut state = State::default();
                run.iter()
                    .map(|item| {
                        view.fold_item(*item, at, &mut state, &mut |_| {});
                        if text.load(Ordering::Relaxed) > most {
                            return Err(format!(
                                "it writes more than {} letters",
                                crate::tell::number(most)
                            ));
                        }
                        let w = would(view, *item, &state, &deeds)?;
                        if let Some(Fate::Reads(fields)) = w.as_ref().map(|w| &w.what) {
                            let all = fields.iter().filter_map(|(_, v)| v.as_ref());
                            text.fetch_add(all.map(letters).sum(), Ordering::Relaxed);
                        }
                        Ok(w)
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<Vec<_>>>()
            .into_iter()
            .flatten()
            .collect();
        let mut out = Plan {
            left,
            ..Plan::default()
        };
        for (item, w) in about.into_iter().zip(done) {
            match w? {
                Some(w) => out.changes.push(w),
                None => out.so_already.push(item),
            }
        }
        Ok(out)
    }
}

impl<'a> Ready<'a> {
    fn new(deed: &'a Deed, view: &View<'_>, at: usize) -> Result<Self, String> {
        let schema = &view.annals.schema;
        let none = |said: &str| format!("there's no field called {said}");
        let look = |said: &str| {
            let n = Fields::called(view, said);
            (!n.is_empty()).then_some(n).ok_or_else(|| none(said))
        };
        // A field nothing has yet can be set where the schema has it.
        let new = |said: &str| {
            let n = Fields::called(view, said);
            let mut kinds = (0..schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
            let can = !n.is_empty() || kinds.any(|k| schema.field_of(k, said).is_some());
            can.then_some(n).ok_or_else(|| none(said))
        };
        let mut at = at;
        let mut inside = BTreeSet::new();
        let (field, from) = match deed {
            Deed::Set { field, .. } => (new(field)?, Fields::default()),
            Deed::Copy { field, from } => (new(field)?, look(from)?),
            Deed::As { field, month } => {
                at = view
                    .annals
                    .layer(month)
                    .ok_or_else(|| format!("the world has no month {month}"))?;
                let whole = Fields::of_table(view, field);
                let of = if whole.is_empty() {
                    look(field)?
                } else {
                    whole
                };
                (of, Fields::default())
            }
            Deed::Trade { field, by, .. } => (
                look(field)?,
                by.as_deref().map(look).transpose()?.unwrap_or_default(),
            ),
            Deed::Words { field, .. } => {
                let named = look(field)?;
                let all = texts(view, &named);
                let new = all.all.iter().filter(|f| !named.all.contains(f));
                inside = new.cloned().collect();
                (all, Fields::default())
            }
            Deed::Reckon { field, .. } | Deed::Entries { field, .. } | Deed::Swap { field, .. } => {
                (look(field)?, Fields::default())
            }
            Deed::Rename { .. } | Deed::TakeOut | Deed::Bring => <_>::default(),
        };
        Ok(Self {
            deed,
            field,
            inside,
            from,
            at,
        })
    }
}

/// `fields`, with every text in them in the place of one that isn't a text itself, such as a list
/// of what someone says and does.
fn texts(view: &View<'_>, fields: &Fields) -> Fields {
    let schema = &view.annals.schema;
    let kinds = 0..u8::try_from(schema.kinds.len()).unwrap_or(u8::MAX);
    let inside = |(n, path): &(NameId, Vec<String>)| {
        let of = |k| schema.texts_in(k, view.name(*n), path);
        let all: BTreeSet<Vec<String>> = kinds.clone().flat_map(of).collect();
        all.into_iter().map(|way| (*n, way)).collect::<Vec<_>>()
    };
    Fields {
        all: fields.all.iter().flat_map(inside).collect(),
        ..fields.clone()
    }
}

/// What `deeds` do to `item` as `state` has it; `None` when it is so already.
fn would(
    view: &View<'_>,
    item: ItemId,
    state: &State,
    deeds: &[Ready<'_>],
) -> Result<Option<Would>, String> {
    let mut fields: BTreeMap<String, Option<toml::Value>> = BTreeMap::new();
    for d in deeds {
        let what = match d.deed {
            Deed::Bring if !state.present => Fate::Comes,
            Deed::TakeOut if state.present => Fate::Out,
            _ => continue,
        };
        return Ok(Some(Would { item, what }));
    }
    if !state.present {
        return Ok(None);
    }
    for d in deeds {
        match d.deed {
            Deed::Rename { table, list, best } => {
                rename(view, state, table, list, best, &mut fields);
            }
            Deed::As { .. } => {
                let then = view.state(item, d.at);
                if then.present {
                    for (n, _) in d
                        .field
                        .of(view.kind_of(item))
                        .filter(|(_, path)| path.is_empty())
                    {
                        let v = then.get(*n).map(|s| view.value(s.value).to_toml());
                        fields.insert(view.name(*n).to_owned(), v);
                    }
                }
            }
            _ => done(view, item, state, d, &mut fields)?,
        }
    }
    let said = fields.iter_mut().map(|(f, v)| (f.as_str(), v));
    settle(
        view,
        view.kind_of(item),
        state,
        &mut said.collect::<Vec<_>>(),
    );
    // What reads so already isn't a change.
    let mut b = Vec::new();
    fields.retain(|name, now| {
        let was = view
            .name_id(name)
            .and_then(|n| state.get(n))
            .map(|s| view.value(s.value));
        match (was, now) {
            (None, None) => false,
            (Some(w), Some(n)) => {
                b.clear();
                encode(n, &mut b);
                !w.same(Val::read(&b))
            }
            _ => true,
        }
    });
    Ok((!fields.is_empty()).then(|| Would {
        item,
        what: Fate::Reads(fields.into_iter().collect()),
    }))
}

/// One deed on the fields it names, put in `fields`.
fn done(
    view: &View<'_>,
    item: ItemId,
    state: &State,
    d: &Ready<'_>,
    fields: &mut BTreeMap<String, Option<toml::Value>>,
) -> Result<(), String> {
    let (schema, kind) = (&view.annals.schema, view.kind_of(item));
    let row = |f: &str| Some(view.value(state.get(view.name_id(f)?)?.value));
    // What a table that is one number to a person is to a deed.
    let score = |name: &str, path: &[String], v: Val<'_>| {
        let score = schema.score(kind, name).filter(|_| path.is_empty())?;
        score.of(v, &row).map(toml::Value::Integer)
    };
    let read = |from: &Fields| {
        from.of(kind).find_map(|(n, path)| {
            let mut first = score(view.name(*n), path, view.value(state.get(*n)?.value));
            if first.is_some() {
                return first;
            }
            crate::find::walk(view.value(state.get(*n)?.value), path, &mut |v| {
                first.get_or_insert_with(|| v.to_toml());
            });
            first
        })
    };
    if let Deed::Trade {
        sense: Some(sense),
        by,
        ..
    } = d.deed
    {
        let old = if by.is_some() { &d.from } else { &d.field };
        if !in_sense(view, item, state, old, sense) {
            return Ok(());
        }
    }
    // The value a field takes whatever it had, for a deed that gives one.
    let given: Option<Option<toml::Value>> = match d.deed {
        Deed::Set { to, .. } => Some(to.clone()),
        Deed::Copy { .. } => Some(read(&d.from)),
        Deed::Trade {
            by: Some(_), list, ..
        } => match read(&d.from).and_then(|was| traded(&was, list)) {
            Some(v) => Some(Some(v)),
            None => return Ok(()),
        },
        _ => None,
    };
    if let Some(given) = given {
        let here = d.field.of(kind).find(|(n, _)| state.get(*n).is_some());
        // A field it hasn't got yet: the one its kind of thing can have.
        let target = here.or_else(|| {
            d.field
                .of(kind)
                .find(|(n, path)| path.is_empty() && schema.can_have(kind, view.name(*n)))
        });
        let (name, path): (String, &[String]) = match (target, d.deed) {
            (Some((n, path)), _) => (view.name(*n).to_owned(), path),
            (None, Deed::Set { field, .. } | Deed::Copy { field, .. }) => {
                match schema.field_of(kind, field) {
                    Some(whole) => (whole, &[]),
                    None => return Ok(()),
                }
            }
            _ => return Ok(()),
        };
        if path.is_empty() {
            fields.insert(name, given);
        } else if let Some(v) = given {
            let was = current(view, state, fields, &name);
            if let Some(mut whole) = was {
                within(&mut whole, path, &mut |leaf| *leaf = v.clone());
                fields.insert(name, Some(whole));
            }
        }
        return Ok(());
    }
    for way in d.field.of(kind) {
        let (n, path) = way;
        if state.get(*n).is_none() {
            continue;
        }
        let name = view.name(*n).to_owned();
        let Some(mut whole) = current(view, state, fields, &name) else {
            continue;
        };
        if schema.score(kind, &name).is_some() {
            let mut b = Vec::new();
            encode(&whole, &mut b);
            whole = score(&name, path, Val::read(&b)).unwrap_or(whole);
        }
        let mut names = match d.inside.contains(way) {
            true => names_in(view, (kind, &name), &whole, path, &row),
            false => Vec::new(),
        }
        .into_iter();
        let mut wrong = None;
        within(&mut whole, path, &mut |leaf| {
            if !names.next().unwrap_or(false) {
                let done = changed(d.deed, leaf);
                wrong = wrong.take().or(done.err());
            }
        });
        if let Some(why) = wrong {
            return Err(format!("{}: {why}", view.item_name(item)));
        }
        fields.insert(name, Some(whole));
    }
    Ok(())
}

/// Of each value `path` leads to in `whole`, which a thing of `kind` whose row has the fields `row`
/// gives has in its field `name`: whether it says something of the world, such as which quest is
/// meant, and nothing to anyone who reads it.
fn names_in<'r>(
    view: &View<'_>,
    (kind, name): (u8, &str),
    whole: &toml::Value,
    path: &[String],
    row: &dyn Fn(&str) -> Option<Val<'r>>,
) -> Vec<bool> {
    fn walk(
        v: &toml::Value,
        beside: Option<&toml::Table>,
        path: &[String],
        see: &mut impl FnMut(&toml::Value, Option<&toml::Table>),
    ) {
        let Some((first, rest)) = path.split_first() else {
            return see(v, beside);
        };
        match v {
            toml::Value::Array(a) => a.iter().for_each(|v| walk(v, beside, path, see)),
            toml::Value::Table(t) => {
                let named = t.iter().filter(|(k, _)| folds_to(k, first));
                named.for_each(|(_, v)| walk(v, Some(t), rest, see));
            }
            _ => {}
        }
    }
    let mut places = view.annals.schema.meaning.places(kind, name);
    let Some(place) = places.find(|p| !p.key && p.leads(path)) else {
        return Vec::new();
    };
    let kept = |v: toml::Value| {
        let mut b = Vec::new();
        encode(&v, &mut b);
        b
    };
    let mut out = Vec::new();
    walk(whole, None, path, &mut |v, beside| {
        let (v, beside) = (
            kept(v.clone()),
            beside.map(|t| kept(toml::Value::Table(t.clone()))),
        );
        let beside = beside.as_ref().and_then(|b| Val::read(b).table());
        let says = place.said(Val::read(&v), beside, row, &|_| false);
        out.push(says.is_some());
    });
    out
}

/// Whether the field of `fields` that `item` has is a value of the enum called `sense` there.
fn in_sense(view: &View<'_>, item: ItemId, state: &State, fields: &Fields, sense: &str) -> bool {
    let meaning = &view.annals.schema.meaning;
    let row = |f: &str| Some(view.value(state.get(view.name_id(f)?)?.value));
    let whole = fields.of(view.kind_of(item));
    let mut whole = whole.filter(|(_, path)| path.is_empty());
    whole.any(|(n, _)| {
        let of = (view.kind_of(item), view.name(*n));
        let v = state.get(*n).map(|s| view.value(s.value));
        v.is_some_and(|v| meaning.is_in_sense(of, v, &row, sense))
    })
}

/// The field `name` as the deeds before have left it. Two deeds on parts of one field both count.
fn current(
    view: &View<'_>,
    state: &State,
    fields: &BTreeMap<String, Option<toml::Value>>,
    name: &str,
) -> Option<toml::Value> {
    if let Some(v) = fields.get(name) {
        return v.clone();
    }
    Some(view.value(state.get(view.name_id(name)?)?.value).to_toml())
}

/// What the list of old and new makes of `v`.
fn traded(v: &toml::Value, list: &[(toml::Value, toml::Value)]) -> Option<toml::Value> {
    let is = |a: &toml::Value| match (a, v) {
        (toml::Value::String(a), toml::Value::String(b)) => same_text(a, b),
        (a, b) => a == b,
    };
    list.iter().find(|(old, _)| is(old)).map(|(_, n)| n.clone())
}

/// Every value `path` leads to in `v` changed by `f`.
fn within(v: &mut toml::Value, path: &[String], f: &mut impl FnMut(&mut toml::Value)) {
    let Some((first, rest)) = path.split_first() else {
        return f(v);
    };
    match v {
        toml::Value::Array(a) => a.iter_mut().for_each(|v| within(v, path, f)),
        toml::Value::Table(t) => {
            for (k, v) in t.iter_mut() {
                if folds_to(k, first) {
                    within(v, rest, f);
                }
            }
        }
        _ => {}
    }
}

/// `v` as a deed that changes what is there leaves it.
fn changed(deed: &Deed, v: &mut toml::Value) -> Result<(), String> {
    match deed {
        Deed::Reckon {
            times,
            plus,
            least,
            most,
            ..
        } => {
            let bounds = |n: f64| {
                let n = least.map_or(n, |l| n.max(l));
                most.map_or(n, |m| n.min(m))
            };
            match v {
                toml::Value::Integer(i) => {
                    // Whole numbers of the game are far below where this is inexact.
                    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
                    let n = bounds(*i as f64 * times + plus).round() as i64;
                    *i = n;
                }
                toml::Value::Float(f) => *f = bounds(*f * times + plus),
                _ => {}
            }
        }
        Deed::Trade { list, .. } => {
            if let Some(n) = traded(v, list) {
                *v = n;
            }
        }
        Deed::Words { old, new, .. } => {
            if let toml::Value::String(s) = v {
                let times = match old.as_str() {
                    "" => 0,
                    old => s.matches(old).count(),
                };
                let long = (s.len() - times * old.len()).saturating_add(times * new.len());
                if long > LONGEST.max(s.len()) {
                    let most = crate::tell::number(LONGEST);
                    return Err(format!("the text would be longer than {most} characters"));
                }
                if times > 0 {
                    *s = s.replace(old.as_str(), new);
                }
            }
        }
        Deed::Entries { put, take, .. } => {
            if let toml::Value::Array(a) = v {
                a.retain(|e| !take.iter().any(|t| has_all(e, t)));
                for p in put {
                    if !a.contains(p) {
                        a.push(p.clone());
                    }
                }
            }
        }
        Deed::Swap { list, .. } => {
            if let toml::Value::Array(a) = v {
                *a = swapped(a, list);
            }
        }
        _ => {}
    }
    Ok(())
}

/// The entries `all` with those `list` has first as it has them second, all of them at once, so
/// that two can change places. One that comes to be what another is already isn't there twice; as
/// many as were alike before are alike after.
fn swapped(all: &[toml::Value], list: &[(toml::Value, toml::Value)]) -> Vec<toml::Value> {
    let becomes = |e: &toml::Value| {
        let (_, new) = list.iter().find(|(old, _)| has_all(e, old))?;
        let mut is = e.clone();
        match (&mut is, new) {
            (toml::Value::Table(is), toml::Value::Table(new)) => {
                is.extend(new.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
            (is, new) => *is = new.clone(),
        }
        (is != *e).then_some(is)
    };
    let all: Vec<_> = all.iter().map(|e| (e, becomes(e))).collect();
    let is_there = |n: usize, new: &toml::Value| {
        let (was, _) = all[n];
        let stays = all.iter().any(|(e, b)| b.is_none() && *e == new);
        let mut before = all[..n].iter();
        stays || before.any(|(e, b)| b.as_ref() == Some(new) && *e != was)
    };
    let kept = all
        .iter()
        .enumerate()
        .filter_map(|(n, (e, new))| match new {
            None => Some((*e).clone()),
            Some(new) => (!is_there(n, new)).then(|| new.clone()),
        });
    kept.collect()
}

/// Whether the entry `e` has every part `t` has, and the same.
fn has_all(e: &toml::Value, t: &toml::Value) -> bool {
    match (e, t) {
        (toml::Value::Table(e), toml::Value::Table(t)) => t
            .iter()
            .all(|(k, v)| e.get(k).is_some_and(|e| has_all(e, v))),
        (e, t) => e == t,
    }
}

/// The entries of `table` under the names `list` gives them, all of them at once: where several
/// come to one name, the one whose part `best` is highest stays, one that has the name already and
/// keeps it among them.
fn rename(
    view: &View<'_>,
    state: &State,
    table: &str,
    list: &[(String, String)],
    best: &str,
    fields: &mut BTreeMap<String, Option<toml::Value>>,
) {
    let mut come: BTreeMap<&str, toml::Value> = BTreeMap::new();
    let rank = |v: &toml::Value| -> f64 {
        let v = v.get(best).unwrap_or(v);
        #[allow(clippy::cast_precision_loss)] // only which is higher matters
        v.as_float()
            .or_else(|| v.as_integer().map(|i| i as f64))
            .unwrap_or(f64::MIN)
    };
    let entry = |name: &str| {
        state
            .fields
            .iter()
            .find(|f| {
                view.name(f.name)
                    .split_once('.')
                    .is_some_and(|(t, k)| same_text(t, table) && same_text(k, name))
            })
            .map(|f| (view.name(f.name).to_owned(), view.value(f.value).to_toml()))
    };
    for (old, new) in list {
        let Some((name, v)) = entry(old) else {
            continue;
        };
        fields.insert(name, None);
        let has = come.get(new.as_str()).cloned();
        let keeps = || {
            !list
                .iter()
                .any(|(old, to)| same_text(old, new) && old != to)
        };
        let has = has.or_else(|| keeps().then(|| entry(new)).flatten().map(|e| e.1));
        let stays = match has {
            Some(h) if rank(&h) >= rank(&v) => h,
            _ => v,
        };
        come.insert(new, stays);
    }
    for (new, v) in come {
        let name = entry(new).map_or_else(|| format!("{table}.{new}"), |e| e.0);
        fields.insert(name, Some(v));
    }
}
