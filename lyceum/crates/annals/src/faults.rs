//! What is wrong around a person's changes: a thing that names another the world hasn't got that
//! month, a skill used before the game has it, two of one creature on one spot, a scroll whose
//! name isn't its spell's, a link to something in another landblock, a thing nobody gives, a
//! creature without a model.
//!
//! An untouched world has many of these, and they aren't the person's business: each is looked for
//! in the world with the changes in and in the world without them, in every month, and only what
//! the changes add is told ([`Refs::check`]), with what they mend.

use std::collections::{BTreeMap, HashSet};

use rayon::prelude::*;

use crate::compile::{Does, NONE};
use crate::draft::View;
use crate::meaning::{fold, written, Echo, Meaning, Stands, Test};
use crate::months::Months;
use crate::records::Record;
use crate::refs::Refs;
use crate::run::Read;
use crate::schema::Schema;
use crate::store::{Annals, ItemId, NameId, Row, RowId, ValueId};
use crate::track::{Held, Track};
use crate::value::Val;
use crate::words::{month, Words};

/// Something wrong with an item, and the months it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub item: ItemId,
    /// The field it is in; `None` when it is the item itself.
    pub field: Option<NameId>,
    /// The way to the first value that is wrong so: `create_list[3].weenie_class_id`; empty when
    /// it is the item itself.
    pub path: String,
    pub wrong: Wrong,
    pub months: Months,
}

/// What can be wrong.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Wrong {
    /// The value names something the world hasn't got then; `refused`: the server refuses a world
    /// for that.
    NotThere { name: String, refused: bool },
    /// The value is one of the enum `of` that the game hasn't got then, such as a skill.
    NotInGame { of: String, value: i64 },
    /// The value links to something that stands in another landblock.
    Apart { to: ItemId },
    /// The text doesn't say the name of the thing it is called after.
    Misnamed { of: ItemId },
    /// Another of the same stands on the same spot.
    Twice { with: ItemId },
    /// The value names a record the client's files haven't got then; `has`: the months whose
    /// files have it. The annals can't know it by themselves ([`crate::records`]).
    NotInFiles { record: Record, has: Months },
    /// Nothing gives, sells, drops, makes or places it.
    Ungiven,
    /// It has no model, so the game can't show one anywhere.
    NoModel,
    /// It lacks something else one of its kind is only half made without: which, by its place
    /// among what the kind needs.
    Unfinished { need: usize },
}

impl Wrong {
    /// What kind of wrong it is, in a word.
    #[must_use]
    pub const fn word(&self) -> &'static str {
        match self {
            Self::NotThere { .. } => "missing",
            Self::NotInGame { .. } => "not-in-game",
            Self::Apart { .. } => "apart",
            Self::Misnamed { .. } => "misnamed",
            Self::Twice { .. } => "twice",
            Self::NotInFiles { .. } => "not-in-files",
            Self::Ungiven => "ungiven",
            Self::NoModel => "no-model",
            Self::Unfinished { .. } => "unfinished",
        }
    }

    /// Whether no server can be made of a world with this in it: its tool refuses the world.
    #[must_use]
    pub const fn is_refused(&self) -> bool {
        match self {
            Self::NotThere { refused, .. } => *refused,
            Self::Apart { .. } => true,
            _ => false,
        }
    }
}

impl Fault {
    /// Whether no server can be made of the world for this. One that begins with a world on file
    /// is taken as that world's own.
    #[must_use]
    pub fn is_refused(&self, annals: &Annals) -> bool {
        let known = |l: u16| annals.checkpoints.contains(&l);
        self.wrong.is_refused() && self.months.runs().any(|(from, _)| !known(from))
    }

    /// `all`, those that are the same thing wrong of the same field together, the most first.
    #[must_use]
    pub fn alike(all: Vec<Self>) -> Vec<Vec<Self>> {
        let mut by: BTreeMap<(Option<NameId>, Wrong), Vec<Self>> = BTreeMap::new();
        for f in all {
            by.entry((f.field, f.wrong.clone())).or_default().push(f);
        }
        let mut out: Vec<Vec<Self>> = by.into_values().collect();
        out.sort_by_key(|all| std::cmp::Reverse(all.len()));
        out
    }
}

/// What changes make wrong, and what they mend.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub new: Vec<Fault>,
    pub mended: Vec<Fault>,
}

/// How near one spot is the same as another, in meters. Things meant to stand side by side stand
/// farther apart, and one set down twice is on the very spot, or as far off as rounding puts it.
const NEAR: f64 = 0.25;

/// A world as it is looked through for faults.
#[derive(Clone, Copy)]
struct Side<'a, R> {
    read: &'a R,
    refs: &'a Refs,
    words: &'a Words,
}

impl Refs {
    /// What the changes of `view` make wrong around `items`, and what they mend, in every month:
    /// with the items themselves, with what names one that comes, goes or moves, and with what
    /// one gave. These refs and `words` are of the world with the changes in.
    #[must_use]
    pub fn check(&self, view: &View<'_>, words: &Words, items: &[ItemId]) -> Checked {
        let now = Side {
            read: view,
            refs: self,
            words,
        };
        let was = Side {
            read: view.annals,
            refs: &self.before(),
            words: &words.before(),
        };
        let around = around(&now, &was, items);
        let given = given(&now, &was, items);
        // Of two that stand on one spot, one says so.
        let looked: HashSet<ItemId> = around.iter().filter(|a| a.1).map(|a| a.0).collect();
        let once = |f: &Fault| match f.wrong {
            Wrong::Twice { with } => f.item < with || !looked.contains(&with),
            _ => true,
        };
        let told = |item: ItemId, now: &[Found], was: &[Found]| Checked {
            new: less(item, now, was).filter(once).collect(),
            mended: less(item, was, now).filter(once).collect(),
        };
        let own = around.par_iter().with_min_len(8);
        let own =
            own.map(|(i, stands)| told(*i, &now.faults(*i, *stands), &was.faults(*i, *stands)));
        let given = given.par_iter().with_min_len(8).map(|(i, lost)| {
            let mut out = told(*i, now.ungiven(*i).as_slice(), was.ungiven(*i).as_slice());
            out.new.retain(|_| *lost);
            out
        });
        let all: Vec<Checked> = own.chain(given).collect();
        let mut out = Checked::default();
        for c in all {
            out.new.extend(c.new);
            out.mended.extend(c.mended);
        }
        out
    }

    /// Everything wrong with `item` in any month of the world of `read`, whose refs and `words`
    /// these are.
    #[must_use]
    pub fn faults<R: Read>(&self, read: &R, words: &Words, item: ItemId) -> Vec<Fault> {
        let side = Side {
            read,
            refs: self,
            words,
        };
        let mut all = side.faults(item, true);
        all.extend(side.ungiven(item));
        less(item, &all, &[]).collect()
    }

    /// Everything wrong with the world of `read` in any month, by the things' order.
    #[must_use]
    pub fn all_faults<R: Read>(&self, read: &R, words: &Words) -> Vec<Fault> {
        let a = read.annals();
        let kinds = 0..u8::try_from(a.schema.kinds.len()).unwrap_or(u8::MAX);
        let mut all: Vec<ItemId> = kinds.flat_map(|k| a.of_kind(k)).copied().collect();
        // With those that only changes make.
        all.extend(words.columns.made());
        all.par_iter()
            .with_min_len(64)
            .flat_map_iter(|i| self.faults(read, words, *i))
            .collect()
    }
}

impl Annals {
    /// The layers `fault` is at whose known world has it as well: it says the same there, and what
    /// isn't there isn't in it either. One that is of the thing itself, a known world has with the
    /// thing. `at`: a month the fault is.
    #[must_use]
    pub fn on_file(&self, fault: &Fault, at: usize) -> Vec<usize> {
        let known = |item: ItemId, layer: u16| {
            let of = |r: &&Row| r.layer == layer && r.does == Does::Snapshot;
            self.rows_of(item).iter().position(|r| of(&r))
        };
        // What the field says in the world as it stands, at the place that is wrong.
        let state = fault.field.map(|_| self.state(fault.item, at));
        let said = fault.field.map(|f| {
            let v = state.as_ref().and_then(|s| s.get(f))?;
            let v = self.value(v.value);
            let way = fault.path.strip_prefix(self.name(f)).unwrap_or("");
            Some((v, reached(v, way)?, way))
        });
        let has = |layer: u16| {
            let Some(n) = known(fault.item, layer) else {
                return false;
            };
            if fault.wrong == Wrong::NoModel {
                let row = &self.rows_of(fault.item)[n];
                let place = u32::try_from(n).unwrap_or(0);
                let (names, values) = self.fields(row, RowId(self.first_row(fault.item) + place));
                let mut own = names.iter().zip(values);
                return !own.any(|(f, v)| {
                    Some(NameId(*f)) == fault.field && is_set(self.value(ValueId(*v)))
                });
            }
            if let Wrong::Unfinished { need } = fault.wrong {
                let kind = self.schema.meaning.kind(self.kind_of(fault.item));
                let Some(need) = kind.and_then(|k| k.needs.get(need)) else {
                    return false;
                };
                let row = &self.rows_of(fault.item)[n];
                let place = u32::try_from(n).unwrap_or(0);
                let (names, values) = self.fields(row, RowId(self.first_row(fault.item) + place));
                let own = |f: &str| {
                    let mut all = names.iter().zip(values);
                    let own = all.find(|(n, _)| self.name(NameId(**n)) == f)?;
                    Some(self.value(ValueId(*own.1)))
                };
                return need.is_lacked(&own, names.iter().map(|n| self.name(NameId(*n))));
            }
            let there = match (fault.field, &said) {
                (None, _) => true,
                (Some(_), Some(None) | None) => false,
                (Some(f), Some(Some((whole, wrong, way)))) => {
                    let row = &self.rows_of(fault.item)[n];
                    let place = u32::try_from(n).unwrap_or(0);
                    let (names, values) =
                        self.fields(row, RowId(self.first_row(fault.item) + place));
                    let own = names.iter().position(|x| NameId(*x) == f);
                    let own = own
                        .and_then(|i| values.get(i))
                        .map(|v| self.value(ValueId(*v)));
                    // What is wrong may be the field's own name, such as a skill's, and the entry
                    // may stand in another place of the list there.
                    let named = matches!(fault.wrong, Wrong::NotInGame { value, .. }
                        if whole.int() != Some(value) && way.is_empty());
                    own.is_some_and(|own| {
                        named
                            || own.same(*whole)
                            || reached(own, way).is_some_and(|v| v.same(*wrong))
                            || (way.starts_with('[') && anywhere(own, last(way), *wrong))
                    })
                }
            };
            there
                && match &fault.wrong {
                    Wrong::NotThere { name, .. } => {
                        let kinds = 0..u8::try_from(self.schema.kinds.len()).unwrap_or(u8::MAX);
                        let all = kinds.filter_map(|k| self.item_of(k, name));
                        !all.into_iter().any(|i| known(i, layer).is_some())
                    }
                    Wrong::Twice { with } => known(*with, layer).is_some(),
                    _ => true,
                }
        };
        let known = self.checkpoints.iter().copied();
        let known = known.filter(|l| fault.months.has(usize::from(*l)) && has(*l));
        known.map(usize::from).collect()
    }
}

/// What stands in `v` at `way`: `[3].weenie_class_id`, `.x`.
fn reached<'a>(v: Val<'a>, way: &str) -> Option<Val<'a>> {
    let mut v = v;
    for step in way.split(['.', '[']).filter(|s| !s.is_empty()) {
        v = match step.strip_suffix(']') {
            Some(n) => v.list()?.get(n.parse().ok()?)?,
            None => v.table()?.get(step)?,
        };
    }
    Some(v)
}

/// The name `way` ends in; empty when it ends in an entry.
fn last(way: &str) -> &str {
    let end = way.rsplit('.').next().unwrap_or("");
    if end.contains(['[', ']']) {
        ""
    } else {
        end
    }
}

/// Whether `v` says `wrong` anywhere under the name `last`.
fn anywhere(v: Val<'_>, last: &str, wrong: Val<'_>) -> bool {
    let all = |v: Val<'_>, under: &str| under == last && v.same(wrong);
    if let Some(l) = v.list() {
        l.iter().any(|v| all(v, "") || anywhere(v, last, wrong))
    } else if let Some(t) = v.table() {
        t.iter().any(|(n, v)| all(v, n) || anywhere(v, last, wrong))
    } else {
        false
    }
}

/// A fault as it is found: each way to a value that is wrong so, and the months it is.
#[derive(Debug)]
struct Found {
    field: Option<NameId>,
    wrong: Wrong,
    at: Vec<(String, Months)>,
}

impl Found {
    fn months(&self) -> Months {
        let all = self.at.iter();
        all.fold(Months::NONE, |all, (_, months)| all.or(months))
    }
}

/// The faults of `item` among `these`, in the months `those` haven't the same.
fn less<'a>(
    item: ItemId,
    these: &'a [Found],
    those: &'a [Found],
) -> impl Iterator<Item = Fault> + 'a {
    these.iter().filter_map(move |f| {
        let same = |o: &&Found| (o.field, &o.wrong) == (f.field, &f.wrong);
        let months = match those.iter().find(same) {
            Some(o) => f.months().less(&o.months()),
            None => f.months(),
        };
        let first = usize::from(months.first()?);
        let path = f.at.iter().find(|(_, months)| months.has(first));
        Some(Fault {
            item,
            field: f.field,
            path: path.map(|p| p.0.clone()).unwrap_or_default(),
            wrong: f.wrong.clone(),
            months,
        })
    })
}

/// What a change of `items` can put wrong, or right: those, and what names one that comes, goes,
/// moves or is called otherwise with it. With each, whether another of the same may stand where it
/// does and didn't: it changed itself, or what stands there is called otherwise.
fn around<R: Read, S: Read>(
    now: &Side<'_, R>,
    was: &Side<'_, S>,
    items: &[ItemId],
) -> Vec<(ItemId, bool)> {
    let (after, before) = (&now.words.columns, &was.words.columns);
    let moved = items.par_iter().with_min_len(64).filter_map(|item| {
        let kind = now.read.kind_of(*item);
        (!after.same(before, *item, kind)).then(|| (*item, !after.reads_as(before, *item, kind)))
    });
    let mut out: Vec<(ItemId, bool)> = moved
        .flat_map_iter(|(item, called)| {
            let mut all = now.refs.holders(now.read, item);
            all.extend(was.refs.holders(now.read, item));
            all.into_iter().map(move |i| (i, called))
        })
        .collect();
    out.extend(items.iter().map(|i| (*i, true)));
    if now.refs.rules() != was.refs.rules() {
        // The game has other things than it had.
        out.extend(
            now.refs
                .hanging(now.read.annals())
                .into_iter()
                .map(|i| (i, false)),
        );
    }
    out.par_sort_unstable_by_key(|(i, stands)| (*i, !stands));
    out.dedup_by_key(|a| a.0);
    out
}

/// The things a change of `items` may leave with nothing that gives them, or with something: those,
/// what one of them gives and didn't, and what one gave and gives no more. With each, whether it
/// lost anything: it didn't where another of its name is given in its place.
fn given<R: Read, S: Read>(
    now: &Side<'_, R>,
    was: &Side<'_, S>,
    items: &[ItemId],
) -> Vec<(ItemId, bool)> {
    let own = |item: &ItemId| {
        let (gives, gave) = (now.gives(*item), was.gives(*item));
        // The months one of these isn't among `others`.
        let left = |(to, months): &(ItemId, Months), others: &[(ItemId, Months)]| {
            let same = others.iter().find(|g| g.0 == *to);
            same.map_or_else(|| months.clone(), |g| months.less(&g.1))
        };
        let new = gives.iter().filter(|g| !left(g, &gave).is_empty());
        let mut out: Vec<(ItemId, bool)> = new.map(|g| (g.0, false)).collect();
        for g in &gave {
            let (to, left) = (g.0, left(g, &gives));
            let Some(from) = left.first() else {
                continue;
            };
            let title = |i| now.words.title(now.read, i, usize::from(from));
            let kind = now.read.kind_of(to);
            let stead = |g: &&(ItemId, Months)| {
                g.0 != to && now.read.kind_of(g.0) == kind && title(g.0) == title(to)
            };
            let stead = gives.iter().filter(stead);
            if !stead.fold(left, |left, g| left.less(&g.1)).is_empty() {
                out.push((to, true));
            }
        }
        out
    };
    let mut givers = items.to_vec();
    // One that gives the first the world has of several gives another when that comes or goes.
    let moved = items
        .par_iter()
        .filter(|i| now.refs.there(**i) != was.refs.there(**i));
    let either: Vec<ItemId> = moved
        .flat_map_iter(|i| now.refs.givers_of_either(now.read, *i))
        .collect();
    givers.extend(either);
    if now.refs.rules() != was.refs.rules() {
        // What some give hangs on the world's rules.
        givers.extend(now.refs.asked().0.hanging(now.read.annals()));
    }
    givers.sort_unstable();
    givers.dedup();
    let all = givers.par_iter().with_min_len(16).flat_map_iter(own);
    let mut out: Vec<(ItemId, bool)> = all.collect();
    out.extend(items.iter().map(|i| (*i, true)));
    out.par_sort_unstable_by_key(|(i, lost)| (*i, !lost));
    out.dedup_by_key(|g| g.0);
    out
}

/// One more value that is `wrong`, at `path` in `field`, in `months`.
fn add(
    out: &mut Vec<Found>,
    field: Option<NameId>,
    path: impl FnOnce() -> String,
    wrong: Wrong,
    months: Months,
) {
    if months.is_empty() {
        return;
    }
    let at = (path(), months);
    match out
        .iter_mut()
        .find(|f| f.field == field && f.wrong == wrong)
    {
        Some(f) => f.at.push(at),
        None => out.push(Found {
            field,
            wrong,
            at: vec![at],
        }),
    }
}

impl<R: Read> Side<'_, R> {
    fn meaning(&self) -> &Meaning {
        &self.read.annals().schema.meaning
    }

    /// The value `v` of a kept field, when the item sets it.
    fn value(&self, v: Option<&u32>) -> Option<Val<'_>> {
        v.filter(|v| **v != NONE)
            .map(|v| self.read.value(ValueId(*v)))
    }

    /// The kept field `f` of an item of `kind` whose kept values are `values`.
    fn kept(&self, kind: u8, values: &[u32], f: &str) -> Option<Val<'_>> {
        let fields = self.words.columns.fields(kind);
        self.value(values.get(fields.iter().position(|o| o == f)?))
    }

    /// What is wrong with what `item` says and, when `stands`, with where it stands.
    fn faults(&self, item: ItemId, stands: bool) -> Vec<Found> {
        let (read, refs) = (self.read, self.refs);
        let mut out = Vec::new();
        if !read.knows(item) {
            return out;
        }
        let kind = read.kind_of(item);
        let echoes = self.meaning().kind(kind).map_or(&[][..], |k| &k.echoes);
        let own = echoes.iter().flat_map(Echo::fields);
        let own: Vec<NameId> = own.filter_map(|f| read.find_name(f)).collect();
        let needs = self.meaning().kind(kind).and_then(|k| k.body.as_deref());
        let body = needs.and_then(|f| read.find_name(f));
        let half = self.meaning().kind(kind).map_or(&[][..], |k| &k.needs);
        let (names, dated) = refs.asked();
        let mut track = Track::default();
        track.of(read, item, |n| {
            names.wants(kind, n)
                || dated.wants(kind, n)
                || own.contains(&n)
                || Some(n) == body
                || half.iter().any(|h| h.asks(read.name(n)))
        });
        names.each(read, refs.rules(), item, &track, None, &mut |s| {
            let Some(naming) = s.saying.naming() else {
                return;
            };
            let run = Months::run(s.from, s.until);
            refs.named(
                read,
                naming,
                s.value,
                run,
                &mut |name, to, there, months| {
                    let field = Some(s.field);
                    match (there, &naming.alike, to) {
                        (true, Some(alike), Some(to)) => {
                            let apart = self.apart(item, to, alike).and(months);
                            add(&mut out, field, || s.path(read), Wrong::Apart { to }, apart);
                        }
                        (false, ..) if naming.needs(name) => {
                            let (name, refused) = (name.to_owned(), naming.refused);
                            let wrong = Wrong::NotThere { name, refused };
                            add(&mut out, field, || s.path(read), wrong, months.clone());
                        }
                        _ => {}
                    }
                },
            );
        });
        dated.each(read, refs.rules(), item, &track, None, &mut |s| {
            let Some((of, value)) = self.meaning().enum_value(s.saying, s.value) else {
                return;
            };
            if self.meaning().keeps(kind, read.name(s.field)) {
                return;
            }
            if let Some(has) = refs.in_game(self.meaning(), of, value) {
                let of = of.to_owned();
                let wrong = Wrong::NotInGame { of, value };
                let months = Months::run(s.from, s.until).less(has);
                add(&mut out, Some(s.field), || s.path(read), wrong, months);
            }
        });
        if let Some(needs) = needs {
            let has = |h: &&Held| Some(h.name) == body && is_set(read.value(h.value));
            let has = track.held.iter().filter(has);
            let without = has.fold(track.months(), |left, h| {
                left.less(&Months::run(h.from, h.until))
            });
            // By the world's own names: with the changes and without them it is the same field.
            let field = read.annals().find_name(needs);
            let path = || needs.to_owned();
            add(&mut out, field, path, Wrong::NoModel, without);
        }
        for (need, half) in half.iter().enumerate() {
            let without = when(&track, |at| {
                let held = track.held.iter().filter(|h| h.from <= at && at < h.until);
                let row = |f: &str| Some(read.value(track.at(read.find_name(f)?, at)?));
                half.is_lacked(&row, held.map(|h| read.name(h.name)))
            });
            let field = read.annals().find_name(&half.field);
            let path = || half.field.clone();
            add(&mut out, field, path, Wrong::Unfinished { need }, without);
        }
        for e in echoes {
            self.misnamed(kind, e, &track, &mut out);
        }
        let spot = self.meaning().kind(kind).and_then(|k| k.stands.as_ref());
        if let Some(spot) = spot.filter(|_| stands) {
            self.twice(item, kind, spot, &mut out);
        }
        out
    }

    /// The months `a` and `b` are both there and `pattern` is written otherwise of each.
    fn apart(&self, a: ItemId, b: ItemId, pattern: &str) -> Months {
        let says = |item: ItemId| {
            let kind = self.read.kind_of(item);
            let runs = self.words.columns.runs(item, kind);
            runs.map(move |(from, until, values)| {
                let says = written(pattern, &|f| self.kept(kind, values, f));
                (from, until, says)
            })
        };
        let theirs: Vec<_> = says(b).collect();
        let mut out = Months::default();
        for (from, until, own) in says(a) {
            for (f, u, _) in theirs.iter().filter(|t| t.2 != own) {
                out.add(from.max(*f), until.min(*u));
            }
        }
        out
    }

    /// The months `item` is called otherwise than the thing `echo` says it is called after.
    fn misnamed(&self, kind: u8, echo: &Echo, track: &Track, out: &mut Vec<Found>) {
        let read = self.read;
        let place = |f: &str| {
            let mut all = self.meaning().places(kind, f);
            all.find(|p| !p.key && p.is_whole())
        };
        let (Some(text), Some(of), Some(place)) = (
            read.find_name(&echo.field),
            read.find_name(&echo.of),
            place(&echo.of),
        ) else {
            return;
        };
        let asked = self.hold_in(track, &echo.when);
        if asked.is_empty() {
            return;
        }
        for h in track.held.iter().filter(|h| h.name == of) {
            let row = |f: &str| {
                let v = track.at(read.find_name(f)?, h.from)?;
                Some(read.value(v))
            };
            let v = read.value(h.value);
            let Some(naming) = place
                .said(v, None, &row, &|_| false)
                .and_then(|s| s.naming())
            else {
                continue;
            };
            let run = Months::run(h.from, h.until);
            self.refs
                .named(read, naming, v, run, &mut |_, to, there, months| {
                    let Some(to) = to.filter(|_| there) else {
                        return;
                    };
                    for t in track.held.iter().filter(|h| h.name == text) {
                        let own = read.value(t.value).str().unwrap_or_default();
                        let theirs = self.words.columns.runs(to, read.kind_of(to));
                        for (from, until, _) in theirs {
                            let title = self.words.title(read, to, usize::from(from));
                            if echo.says(own) != echo.says(&title) {
                                let run = Months::run(from.max(t.from), until.min(t.until));
                                let months = run.and(months).and(&asked);
                                let path = || echo.field.clone();
                                add(out, Some(text), path, Wrong::Misnamed { of: to }, months);
                            }
                        }
                    }
                });
        }
    }

    /// The months of `track` in which `tests` hold of the item it is of.
    fn hold_in(&self, track: &Track, tests: &[Test]) -> Months {
        let read = self.read;
        when(track, |at| {
            let row = |f: &str| {
                let v = track.at(read.find_name(f)?, at)?;
                Some(read.value(v))
            };
            tests.iter().all(|t| t.holds(None, &row, &|_| false))
        })
    }

    /// The months in which `tests`, of fields kept of the kind of `item`, hold of it: as it is
    /// then, next is, or last was.
    fn hold(&self, item: ItemId, tests: &[Test]) -> Months {
        let kind = self.read.kind_of(item);
        let mut out = Months::default();
        for (from, until, values) in self.words.columns.always(item, kind) {
            let row = |f: &str| self.kept(kind, values, f);
            if tests.iter().all(|t| t.holds(None, &row, &|_| false)) {
                out.add(from, until);
            }
        }
        out
    }

    /// The others of the same that stand where `item` does.
    fn twice(&self, item: ItemId, kind: u8, stands: &Stands, out: &mut Vec<Found>) {
        let columns = &self.words.columns;
        let at = |f: &str| columns.fields(kind).iter().position(|o| o == f);
        let (Some(cell), Some(spot), Some(what)) =
            (at(&stands.cell), at(&stands.at), at(&stands.what))
        else {
            return;
        };
        let thing =
            |values: &[u32]| self.first_named(kind, &stands.what, self.value(values.get(what))?);
        // The months a thing may share its spot.
        let shares =
            |thing: Option<ItemId>| thing.map_or(Months::NONE, |t| self.hold(t, &stands.unless));
        for (from, until, own) in columns.runs(item, kind) {
            let Some((_, mine)) = thing(own) else {
                continue;
            };
            let alone = Months::run(from, until).less(&shares(mine));
            if alone.is_empty() {
                continue;
            }
            let block = self.value(own.get(cell));
            let Some((block, _)) = block.and_then(|v| self.first_named(kind, &stands.cell, v))
            else {
                continue;
            };
            for by in self.refs.sharers(self.read, &block, kind, &stands.cell) {
                for (f, u, other) in columns.runs(by, kind) {
                    let (f, u) = (f.max(from), u.min(until));
                    if by == item || f >= u || other[cell] != own[cell] {
                        continue;
                    }
                    if own[spot] != other[spot]
                        && !near(self.value(own.get(spot)), self.value(other.get(spot)))
                    {
                        continue;
                    }
                    let mut months = Months::run(f, u).and(&alone);
                    if own[what] != other[what] {
                        // Two of one name are as good as one.
                        let theirs = thing(other).and_then(|t| t.1);
                        let (Some(a), Some(b)) = (mine, theirs) else {
                            continue;
                        };
                        months = months.and(&self.namesakes(a, b, (f, u)));
                        months = months.less(&shares(theirs));
                    }
                    add(out, None, String::new, Wrong::Twice { with: by }, months);
                }
            }
        }
    }

    /// The months of the run `run` in which `a` and `b` are called the same.
    fn namesakes(&self, a: ItemId, b: ItemId, (from, until): (u16, u16)) -> Months {
        let runs = [a, b].map(|i| self.words.columns.runs(i, self.read.kind_of(i)));
        let cuts = runs.into_iter().flatten().flat_map(|r| [r.0, r.1]);
        let mut cuts: Vec<u16> = cuts.filter(|c| from < *c && *c < until).collect();
        cuts.extend([from, until]);
        cuts.sort_unstable();
        cuts.dedup();
        let title = |i, at: u16| self.words.title(self.read, i, usize::from(at));
        let mut out = Months::default();
        for w in cuts.windows(2).filter(|w| title(a, w[0]) == title(b, w[0])) {
            out.add(w[0], w[1]);
        }
        out
    }

    /// The first name `v`, the value of `field` of a kind's rows, says, and the item called so.
    fn first_named(&self, kind: u8, field: &str, v: Val<'_>) -> Option<(String, Option<ItemId>)> {
        let mut all = self.meaning().places(kind, field);
        let place = all.find(|p| !p.key && p.is_whole())?;
        let naming = place.said(v, None, &|_| None, &|_| false)?.naming()?;
        let mut name = String::new();
        if !naming.name(0, v, &mut name) {
            return None;
        }
        let item = naming.forms[0].kind;
        let item = item.and_then(|k| self.read.find_item(k, &name));
        Some((name, item))
    }

    /// The items `item` gives, each with the months it does.
    fn gives(&self, item: ItemId) -> Vec<(ItemId, Months)> {
        let (read, refs) = (self.read, self.refs);
        let mut out: Vec<(ItemId, Months)> = Vec::new();
        if !read.knows(item) {
            return out;
        }
        let kind = read.kind_of(item);
        let (names, _) = refs.asked();
        let mut track = Track::default();
        track.of(read, item, |n| names.wants(kind, n));
        names.each(read, refs.rules(), item, &track, None, &mut |s| {
            let Some(naming) = s.saying.naming().filter(|n| n.gives) else {
                return;
            };
            let run = Months::run(s.from, s.until);
            refs.named(read, naming, s.value, run, &mut |_, to, there, months| {
                let Some(to) = to.filter(|t| there && *t != item) else {
                    return;
                };
                match out.iter_mut().find(|g| g.0 == to) {
                    Some(g) => g.1 = std::mem::take(&mut g.1).or(months),
                    None => out.push((to, months.clone())),
                }
            });
        });
        out
    }

    /// The months nothing gives `item`, if it is of a kind that must be given.
    fn ungiven(&self, item: ItemId) -> Option<Found> {
        let meaning = self.meaning();
        if !self.read.knows(item) {
            return None;
        }
        let tests = meaning.kind(self.read.kind_of(item))?.given.as_ref()?;
        if meaning.makes(self.read.item_name(item)) {
            return None;
        }
        let months = self.hold(item, tests).and(&self.refs.there(item));
        let months = self.refs.ungiven(self.read, item, months);
        Some(Found {
            field: None,
            wrong: Wrong::Ungiven,
            at: vec![(String::new(), months)],
        })
    }
}

/// The months of `track` in which `is` so, asked once for each run of them that are alike.
fn when(track: &Track, is: impl Fn(u16) -> bool) -> Months {
    let held = track.held.iter().flat_map(|h| [h.from, h.until]);
    let there = track.there.iter().flat_map(|r| [r.0, r.1]);
    let mut cuts: Vec<u16> = held.chain(there).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Months::default();
    for w in cuts.windows(2).filter(|w| is(w[0])) {
        out.add(w[0], w[1]);
    }
    out.and(&track.months())
}

/// What is said of a thing of the kind at `kind` that lacks what is at `need` of what its kind
/// needs, or of `several`, in the month at `at`.
pub(crate) fn unfinished<R: Read>(
    read: &R,
    words: &Words,
    (kind, at): (u8, usize),
    need: usize,
    several: bool,
) -> String {
    let says = read.annals().schema.meaning.kind(kind);
    let Some(need) = says.and_then(|k| k.needs.get(need)) else {
        return String::new();
    };
    let field = words.field(read, kind, &need.field, at);
    need.says[usize::from(several)].replace("{field}", &field)
}

/// Whether a field that says `v` names anything: the number 0 is none.
fn is_set(v: Val<'_>) -> bool {
    v.int() != Some(0)
}

/// What is said of a thing of the kind at `kind` without a model, or of `several`, in the month at
/// `at`: with what sets it, which no row of the world may have yet.
pub(crate) fn no_model<R: Read>(
    read: &R,
    words: &Words,
    (kind, at): (u8, usize),
    several: bool,
) -> String {
    let says = read.annals().schema.meaning.kind(kind);
    let field = says.and_then(|k| k.body.as_deref()).unwrap_or_default();
    let field = words.field(read, kind, field, at);
    match several {
        false => format!("no model, so it can't appear in the game until its {field} is set"),
        true => format!("no model, so they can't appear in the game until their {field} is set"),
    }
}

/// What is said of a thing of the kind at `kind` that nothing gives, or of `several`. What stands
/// somewhere needs nothing, unless it is one that only comes with another.
pub(crate) fn ungiven(schema: &Schema, kind: u8, several: bool) -> &'static str {
    match (schema.land(kind).is_some(), several) {
        (false, false) => "nothing gives, sells, drops, crafts or places it",
        (false, true) => "nothing gives, sells, drops, crafts or places them",
        (true, false) => "it only appears when something links to it, and nothing does",
        (true, true) => "they only appear when something links to them, and nothing does",
    }
}

/// Whether two points are the same spot.
fn near(a: Option<Val<'_>>, b: Option<Val<'_>>) -> bool {
    let (Some(a), Some(b)) = (a.and_then(Val::list), b.and_then(Val::list)) else {
        return false;
    };
    let apart = a.iter().zip(b.iter()).map(|(a, b)| {
        let (a, b) = (a.number().unwrap_or(0.0), b.number().unwrap_or(0.0));
        (a - b).powi(2)
    });
    a.len() == b.len() && apart.sum::<f64>() <= NEAR * NEAR
}

impl Echo {
    /// The fields it looks at.
    fn fields(&self) -> impl Iterator<Item = &str> {
        let asked = self.when.iter().filter_map(Test::field);
        [self.field.as_str(), self.of.as_str()]
            .into_iter()
            .chain(asked)
    }

    /// What `text` says, but for the words either may leave unsaid.
    fn says(&self, text: &str) -> String {
        let words = text.split_whitespace().map(fold);
        words.filter(|w| !self.apart.contains(w)).collect()
    }
}

impl Fault {
    /// The fault as a sentence; its months aside.
    #[must_use]
    pub fn say<R: Read>(&self, read: &R, refs: &Refs, words: &Words) -> String {
        let annals = read.annals();
        let from = self.months.first().unwrap_or(0);
        // How a person calls a thing: by its title, and by its number.
        let called = |item: ItemId| {
            let (title, name) = (
                words.title(read, item, usize::from(from)),
                read.item_name(item),
            );
            if title == name {
                title
            } else {
                format!("{title} ({name})")
            }
        };
        // The field by its words, and which of a list's entries it is.
        let of = self.field.map(|f| read.name(f));
        let of = of.map(|f| words.field(read, read.kind_of(self.item), f, usize::from(from)));
        let entry = self.path.split_once('[').and_then(|(_, rest)| {
            let n: usize = rest.split_once(']')?.0.parse().ok()?;
            Some(format!(", entry {},", n + 1))
        });
        let path = of.unwrap_or_default() + &entry.unwrap_or_default();
        // Why what is there in the months `has` isn't at the fault's first.
        let when = |has: &Months, never: &str, until: &str, since: &str| {
            let of = |at: u16| annals.layers.get(usize::from(at)).map(month);
            let next = has.runs().map(|r| r.0).find(|f| *f > from);
            let last = has.runs().map(|r| r.1).take_while(|u| *u <= from).last();
            match (next.and_then(of), last.and_then(of)) {
                (Some(m), _) => format!("{until} {m}"),
                (None, Some(m)) => format!("{since} {m}"),
                _ => never.to_owned(),
            }
        };
        match &self.wrong {
            Wrong::NotThere { name, .. } => {
                let kinds = 0..u8::try_from(annals.schema.kinds.len()).unwrap_or(u8::MAX);
                let item = kinds.filter_map(|k| read.find_item(k, name)).next();
                let has = item.map(|i| refs.there(i)).unwrap_or_default();
                let when = when(
                    &has,
                    "doesn't exist",
                    "doesn't exist until",
                    "was removed in",
                );
                let name = item.map_or_else(|| name.clone(), called);
                format!("{path} refers to {name}, which {when}")
            }
            Wrong::NotInGame { of, value } => {
                let meaning = &annals.schema.meaning;
                let word = meaning.named(of).map(|e| e.word(*value));
                let none = Months::NONE;
                let when = when(
                    refs.in_game(meaning, of, *value).unwrap_or(&none),
                    "isn't in the game",
                    "isn't in the game until",
                    "was removed from the game in",
                );
                let word = word.unwrap_or_else(|| value.to_string());
                // A field that is called as the value needs no other word for it.
                match path.strip_suffix(word.as_str()) {
                    Some(of) if of.ends_with(' ') => format!("{path} {when}"),
                    _ => format!("{path} is set to {word}, which {when}"),
                }
            }
            Wrong::Apart { to } => {
                format!(
                    "{path} links to {}, which is in another landblock",
                    called(*to)
                )
            }
            Wrong::Misnamed { of } => format!("{path} doesn't match the name of {}", called(*of)),
            Wrong::Twice { with } => format!("same position as {}", called(*with)),
            Wrong::NotInFiles { record, has } => {
                let when = when(
                    has,
                    "isn't in the DAT files",
                    "isn't in the DAT files until",
                    "was removed from the DAT files in",
                );
                format!("{path} is 0x{:08X}, which {when}", record.id())
            }
            Wrong::Ungiven => ungiven(&annals.schema, read.kind_of(self.item), false).to_owned(),
            Wrong::NoModel => {
                let of = (read.kind_of(self.item), usize::from(from));
                no_model(read, words, of, false)
            }
            Wrong::Unfinished { need } => {
                let of = (read.kind_of(self.item), usize::from(from));
                unfinished(read, words, of, *need, false)
            }
        }
    }
}
