//! A thing's list as lines: its entries in words, and what became of them.

use std::collections::HashMap;

use lyceum_annals::amend::{became, At, Became, Was};
use lyceum_annals::entries::Said;
use lyceum_annals::odds::{Chance, Drawn, Draws, Odds};
use lyceum_annals::tell::{count, number};
use lyceum_annals::typing::Row;
use lyceum_annals::{Entries, Habits, ItemId, ListOf, Read, Schema, Val, ValueId};
use lyceum_widgets::outline::Line;
use lyceum_widgets::Mark;

use super::odds;
use super::parts::kept;
use crate::panel::Now;
use crate::thing::{value, Thing};

/// So many entries of a long list are shown where it isn't alone.
const FIRST: usize = 8;
/// No fewer than these are left out at a time.
const LEAST: usize = 3;

/// A list as it reads in a month.
#[derive(Debug)]
pub(super) struct Laid {
    /// The thing, the picture it is seen in, and the month.
    pub key: (ItemId, u64, usize),
    pub of: ListOf,
    /// Those of its entries' parts that are lists themselves.
    pub inner: Vec<String>,
    much: Much,
    pub lines: Vec<Line<'static>>,
    /// What each line is.
    pub rows: Vec<Told>,
    /// How many entries it has, and how many lines are in these.
    pub entries: usize,
    pub within: usize,
    /// How likely each entry is, where they are drawn.
    pub odds: Option<(Odds, Draws)>,
    /// The entries the list had before, and how likely each was then.
    before: Option<(Vec<toml::Value>, Draws)>,
}

/// What a line is.
#[derive(Clone, Debug)]
pub(super) enum Told {
    /// An entry.
    Here {
        at: At,
        /// What it was before, when it is another now.
        was: Option<toml::Value>,
        /// The thing it is about.
        item: Option<ItemId>,
        /// The entries it leads on to.
        to: Vec<usize>,
        /// What it is in the month, and whether the person made it so.
        mark: Option<Mark>,
        yours: bool,
    },
    /// An entry that is no more, and where it would stand.
    Gone { at: At, entry: toml::Value },
    /// The list goes on, from this entry on.
    More(usize),
    /// The set the entry before this place is in makes nothing.
    Rest(usize),
}

impl Told {
    pub fn at(&self) -> At {
        match self {
            Self::Here { at, .. } | Self::Gone { at, .. } => at.clone(),
            Self::More(n) | Self::Rest(n) => At::whole(*n),
        }
    }
}

impl Laid {
    /// The line that shows the entry `at`.
    pub fn line_of(&self, at: &At) -> Option<usize> {
        let is = |r: &Told| matches!(r, Told::Here { at: a, .. } if a == at);
        self.rows.iter().position(is)
    }

    /// How the entry `at` is drawn, when it is.
    pub fn drawn(&self, at: &At) -> Option<(&Odds, &Drawn)> {
        let (odds, draws) = self.odds.as_ref().filter(|_| at.inside.is_none())?;
        Some((odds, draws.entries.get(at.entry)?))
    }

    /// How likely the entry `at`, which was `was`, was before, when that is told and was another.
    pub fn was_likely(&self, at: usize, was: &toml::Value) -> Option<Chance> {
        let (list, draws) = self.before.as_ref()?;
        let was = draws.entries.get(list.iter().position(|e| e == was)?)?;
        let now = self.odds.as_ref()?.1.entries.get(at)?;
        let read = |d: &Drawn| d.chance.map(|c| c.to_string());
        was.chance.filter(|_| read(was) != read(now))
    }

    /// Whether its entries have lists in them.
    pub fn is_nested(&self) -> bool {
        !self.inner.is_empty()
    }

    /// Whether what is in the lists of its entries is shown too, each entry being a heading.
    pub fn is_script(&self) -> bool {
        self.is_nested() && self.much == Much::Whole
    }

    /// How many lines the entry `entry` has in it, where these are shown.
    pub fn lines_in(&self, entry: usize) -> usize {
        let is = |r: &&Told| r.at().entry == entry && r.at().inside.is_some();
        self.rows.iter().filter(is).count()
    }
}

/// The sets of lines about each text, in small letters.
type Heads = HashMap<String, Vec<Set>>;

/// A set of lines that others lead to.
struct Set {
    at: usize,
    /// How its heading reads, and what else that says.
    head: String,
    rest: String,
}

impl Set {
    fn name(&self) -> String {
        match self.rest.is_empty() {
            true => self.head.clone(),
            false => format!("{}, {}", self.head, self.rest),
        }
    }
}

/// What a list was, to be compared with what it is.
#[derive(Clone, Copy, Debug, Default)]
struct Before<'v> {
    /// Before the month, when that changed it.
    month: Option<Val<'v>>,
    /// Without the person's changes, when there are any.
    own: Option<Val<'v>>,
}

/// A list no thing has: a value without entries.
const NONE: Val<'static> = Val::Bool(false);

/// The entries of a list, each with what became of it.
struct Level<'v> {
    now: Vec<(Val<'v>, Since<'v>)>,
    /// Those that are no more: before which one each would stand, and whether the person took it.
    gone: Vec<(usize, Val<'v>, bool)>,
}

/// What an entry is since the list was another.
#[derive(Clone, Copy)]
struct Since<'v> {
    mark: Option<Mark>,
    /// The person made it so.
    yours: bool,
    /// What it was.
    was: Option<Val<'v>>,
    /// The same for the lists in it.
    inner: Before<'v>,
}

impl<'v> Level<'v> {
    fn of(
        schema: &Schema,
        habits: &Habits,
        of: &ListOf,
        now: Option<Val<'v>>,
        was: Before<'v>,
    ) -> Self {
        let now = now.unwrap_or(NONE);
        let entry = |list: Val<'v>, n: usize| list.list().and_then(|l| l.get(n));
        let since = |was: Option<Val<'v>>| {
            was.map(|w| {
                let b: Became = became(schema, habits, of, w, now);
                (w, b)
            })
        };
        let (month, own) = (since(was.month), since(was.own));
        let then = |since: &Option<(Val<'v>, Became)>, n: usize| {
            let (w, b) = since.as_ref()?;
            Some((*w, *b.now.get(n)?))
        };
        let entries = now.list().into_iter().flat_map(|l| l.iter()).enumerate();
        let entries = entries.map(|(n, e)| {
            let (a, b) = (then(&month, n), then(&own, n));
            let other = |s: Option<(Val<'v>, Was)>| match s {
                Some((w, Was::Other(n))) => entry(w, n),
                _ => None,
            };
            let mark = match a.or(b) {
                Some((_, Was::New)) => Some(Mark::New),
                Some((_, Was::Other(_))) => Some(Mark::Changed),
                _ => None,
            };
            let since = Since {
                mark,
                yours: b.is_some_and(|b| b.1 != Was::Same),
                was: other(a).or(other(b)),
                inner: Before {
                    month: other(a),
                    own: other(b),
                },
            };
            (e, since)
        });
        let entries = entries.collect();
        let mut gone: Vec<(usize, Val<'v>, bool)> = Vec::new();
        for (since, yours) in [(&own, true), (&month, false)] {
            let Some((w, b)) = since else { continue };
            for (g, before) in &b.gone {
                let Some(e) = entry(*w, *g) else { continue };
                // What the person took out was there before the month too.
                if yours || !gone.iter().any(|(_, o, _)| o.same(e)) {
                    gone.push((*before, e, yours));
                }
            }
        }
        gone.sort_by_key(|g| g.0);
        Self { now: entries, gone }
    }
}

/// How much of a list is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Much {
    /// All of it.
    Whole,
    /// Its beginning and what changed, and of lists in lists only the entries: the rest is a page
    /// of its own.
    Beginning,
}

/// The list in the field `field` of `thing`, as it reads.
pub(super) fn lay(now: &Now<'_>, thing: &Thing, field: &str, much: Much) -> Laid {
    let (view, schema) = (now.view(), now.schema());
    let annals = &now.world.annals;
    let habits = annals.habits();
    let of = ListOf::new(thing.kind, field);
    let inner: Vec<String> = of.lists(schema).into_iter().map(str::to_owned).collect();
    let present = value(&view, &thing.state, field);
    let was = before(now, thing, field);
    let read = |v: ValueId| view.value(v);
    let was = Before {
        month: was.0.map(|v| v.map_or(NONE, read)),
        own: was.1.map(|v| v.map_or(NONE, read)),
    };
    let row = |f: &str| value(&view, &thing.state, f);
    let words = &now.picture.words;
    let entries = Entries::new(&view, words, thing.month, &of);
    let lists: Vec<ListOf> = inner.iter().map(|part| of.within(part)).collect();
    let within: Vec<_> = lists
        .iter()
        .map(|of| Entries::new(&view, words, thing.month, of))
        .collect();
    let level = Level::of(schema, habits, &of, present, was);
    let all: Vec<toml::Value> = level.now.iter().map(|e| e.0.to_toml()).collect();
    let odds = odds::of(now, thing, &of).map(|o| (o.clone(), o.draws(&all)));
    let drawn = |n: usize| {
        let (odds, draws) = odds.as_ref()?;
        let own = draws.entries.get(n)?;
        odds.says(&all[n]).then_some((odds, own))
    };
    // How likely it is stands behind it, in percent.
    let told = level.now.iter().enumerate();
    let told = told.map(|(n, e)| match drawn(n) {
        Some((odds, d)) => said_of(&entries, &all[n], &row, (odds, d)),
        None => entries.said(e.0, &row),
    });
    let mut said: Vec<Said> = told.collect();
    apart(&mut said);
    let mut out = Laid {
        key: (thing.item, now.picture.revision, now.at),
        entries: level.now.len(),
        within: 0,
        lines: Vec::new(),
        rows: Vec::new(),
        inner: inner.clone(),
        much,
        of: of.clone(),
        odds: odds.clone(),
        before: odds.as_ref().and_then(|(o, _)| {
            let list = was.month.or(was.own)?.list()?;
            let list: Vec<toml::Value> = list.iter().map(Val::to_toml).collect();
            let draws = o.draws(&list);
            Some((list, draws))
        }),
    };
    // Where sets of lines are about a text, another line that has it in any of its parts leads to
    // them: a question to each of its answers. The game reads it the same in small letters.
    let mut heads = Heads::new();
    for (n, said) in said.iter().enumerate() {
        if out.is_nested() && said.item.is_none() && !said.main.is_empty() {
            let way = line(said, || format!("set {}", number(n + 1)));
            let sets = heads.entry(said.main.to_lowercase()).or_default();
            sets.push(Set {
                at: n,
                head: way.name(),
                rest: said.rest.join(", "),
            });
        }
    }
    let called = |n: usize| {
        let of = words.field(&view, thing.kind, field, thing.month);
        format!("{of} {}", number(n + 1))
    };
    let shown = match much {
        Much::Whole => vec![true; level.now.len()],
        Much::Beginning => some(&level),
    };
    let mut gone = level.gone.iter().peekable();
    let mut hidden = 0;
    for n in 0..=level.now.len() {
        if hidden > 0 && shown.get(n).is_none_or(|s| *s) {
            let from = n - hidden;
            out.lines
                .push(Line::new(format!("… {} more", number(hidden))).door());
            out.rows.push(Told::More(from));
            hidden = 0;
        }
        while let Some((_, e, yours)) = gone.next_if(|g| g.0 == n) {
            let said = entries.said(*e, &row);
            let mut line = line(&said, || "entry".to_owned()).mark(Mark::Gone);
            if out.is_script() {
                line = line.head();
            }
            out.lines.push(if *yours { line.strong() } else { line });
            out.rows.push(Told::Gone {
                at: At::whole(n),
                entry: e.to_toml(),
            });
        }
        let Some((e, since)) = level.now.get(n) else {
            break;
        };
        let mine = inside(*e, &out.inner);
        out.within += mine.iter().map(Vec::len).sum::<usize>();
        if !shown[n] {
            hidden += 1;
            continue;
        }
        let mut head = line(&said[n], || called(n));
        if since.yours {
            head = head.strong();
        }
        if let Some(mark) = since.mark {
            // A set that has other lines now isn't another itself.
            let own = mark != Mark::Changed || much == Much::Beginning;
            if own || since.was.is_some_and(|w| differs(w, *e, &out.inner)) {
                head = head.mark(mark);
            }
        }
        if out.is_nested() && !out.is_script() {
            let lines = mine.iter().map(Vec::len).sum();
            out.lines.push(head.note(count(lines, "line")).door());
            out.rows.push(Told::More(n));
            continue;
        }
        if said[n].item.is_some() {
            head = head.leads();
        }
        if let Some(chance) = drawn(n).and_then(|(_, d)| d.chance) {
            head = head.note(chance.to_string());
        }
        out.lines
            .push(if out.is_script() { head.head() } else { head });
        out.rows.push(Told::Here {
            at: At::whole(n),
            was: since.was.map(Val::to_toml),
            item: said[n].item,
            to: Vec::new(),
            mark: since.mark,
            yours: since.yours,
        });
        if let Some(rest) = odds.as_ref().and_then(|o| odds::ends(&o.1, n)) {
            out.lines.push(Line::new("Nothing").note(rest));
            out.rows.push(Told::Rest(n + 1));
        }
        for (i, part) in inner.iter().enumerate() {
            let list = |v: Val<'_>| v.table().is_some_and(|t| t.get(part).is_some());
            let of = |v: Option<Val<'_>>| v.is_some_and(list);
            if mine[i].is_empty() && !of(since.inner.month) && !of(since.inner.own) {
                continue;
            }
            script(
                &mut out,
                &within[i],
                (n, part),
                (*e, since),
                &heads,
                now,
                &row,
            );
        }
    }
    out
}

/// What the list in the field `field` of `thing` was: before the month, and without the person's
/// changes; each only when it was another.
#[allow(clippy::option_option)] // a value, that there was none, or that it is as it was
fn before(
    now: &Now<'_>,
    thing: &Thing,
    field: &str,
) -> (Option<Option<ValueId>>, Option<Option<ValueId>>) {
    let view = now.view();
    let Some(name) = view.name_id(field) else {
        return (None, None);
    };
    let (month, yours) = match thing.story(now.picture, name) {
        Some(s) => (s.was, s.yours),
        None => {
            let work = &now.picture.work;
            let yours = work.act_of(thing.item, thing.month, Some(name));
            (thing.gone(name).map(Some), yours)
        }
    };
    let annals = &now.world.annals;
    let own = yours.filter(|_| annals.knows(thing.item)).map(|_| {
        let state = annals.state(thing.item, thing.month);
        state.get(name).map(|s| s.value)
    });
    (month, own)
}

/// The entries of the lists `inner` in the entry `e`.
fn inside<'v>(e: Val<'v>, inner: &[String]) -> Vec<Vec<Val<'v>>> {
    let of = |part: &String| {
        let list = e.table().and_then(|t| t.get(part)?.list());
        list.map(|l| l.iter().collect()).unwrap_or_default()
    };
    inner.iter().map(of).collect()
}

/// Whether `was` and `now` differ in a part that isn't one of `inner`.
fn differs(was: Val<'_>, now: Val<'_>, inner: &[String]) -> bool {
    let (Some(was), Some(now)) = (was.table(), now.table()) else {
        return !was.same(now);
    };
    let own = |name: &str| !inner.iter().any(|i| i == name);
    let same = |a: Option<Val<'_>>, b: Val<'_>| a.is_some_and(|a| a.same(b));
    let mut other = now.iter().filter(|(name, _)| own(name));
    let mut lost = was.iter().filter(|(name, _)| own(name));
    other.any(|(name, v)| !same(was.get(name), v)) || lost.any(|(name, _)| now.get(name).is_none())
}

/// Which entries are shown of a list that isn't shown whole.
fn some(level: &Level<'_>) -> Vec<bool> {
    let is = |(n, (_, since)): (usize, &(_, Since<'_>))| {
        n < FIRST || since.mark.is_some() || since.yours
    };
    let mut out: Vec<bool> = level.now.iter().enumerate().map(is).collect();
    let mut n = 0;
    while n < out.len() {
        let hidden = out[n..].iter().take_while(|s| !**s).count();
        if hidden < LEAST {
            out[n..n + hidden].fill(true);
        }
        n += hidden.max(1);
    }
    out
}

/// Puts first what tells the entries of a list apart: what all of them say comes last, where a
/// narrow line may cut it off.
fn apart(said: &mut [Said]) {
    let [first, others @ ..] = &*said else { return };
    if others.is_empty() {
        return;
    }
    let all = |r: &&String| others.iter().all(|s| s.rest.contains(r));
    let common: Vec<String> = first.rest.iter().filter(all).cloned().collect();
    if common.is_empty() {
        return;
    }
    for s in said {
        s.rest.sort_by_key(|r| common.contains(r));
    }
}

/// What is said of the entry `e` that is drawn as `d` says, but for how likely it is.
fn said_of<R: Read>(
    entries: &Entries<'_, R>,
    e: &toml::Value,
    row: Row<'_, '_>,
    (odds, d): (&Odds, &Drawn),
) -> Said {
    let mut parts = e.as_table().cloned().unwrap_or_default();
    parts.remove(&odds.part);
    let own = kept(&parts);
    // Read beside the entry, which lives no longer than this.
    let row = |f: &str| row(f);
    let mut said = entries.said(Val::read(&own), &row);
    if d.nothing {
        said.main = "Nothing".to_owned();
    }
    said
}

/// An entry as a line; `called` is what one is called that nothing is said of.
fn line(said: &Said, called: impl Fn() -> String) -> Line<'static> {
    let bare = said.sort.is_empty() && said.main.is_empty();
    let line = Line::new(match bare {
        true => called(),
        false => said.main.clone(),
    });
    line.label(said.sort.clone()).more(said.rest.join(", "))
}

/// Puts the lines of the list `part` in the entry `n`, which is `e`, into `out`.
fn script<'v, R: Read>(
    out: &mut Laid,
    entries: &Entries<'_, R>,
    (n, part): (usize, &str),
    (e, since): (Val<'v>, &Since<'v>),
    heads: &Heads,
    now: &Now<'_>,
    row: Row<'_, 'v>,
) {
    let list = |v: Val<'v>| v.table().and_then(|t| t.get(part));
    let was = |v: Option<Val<'v>>| v.map(|v| list(v).unwrap_or(NONE));
    let habits = now.world.annals.habits();
    let was = Before {
        month: was(since.inner.month),
        own: was(since.inner.own),
    };
    let level = Level::of(now.schema(), habits, &out.of.within(part), list(e), was);
    let mut gone = level.gone.iter().peekable();
    for i in 0..=level.now.len() {
        while let Some((_, e, yours)) = gone.next_if(|g| g.0 == i) {
            let said = entries.said(*e, row);
            let line = line(&said, || "line".to_owned()).mark(Mark::Gone);
            out.lines.push(if *yours { line.strong() } else { line });
            out.rows.push(Told::Gone {
                at: At::within(n, part, i),
                entry: e.to_toml(),
            });
        }
        let Some((e, mine)) = level.now.get(i) else {
            break;
        };
        let said = entries.said(*e, row);
        let texts = e.table().into_iter().flat_map(|t| t.iter());
        let texts = texts.filter_map(|(_, v)| heads.get(&v.str()?.to_lowercase()));
        let mut sets: Vec<&Set> = texts.flatten().filter(|s| s.at != n).collect();
        sets.sort_by_key(|s| s.at);
        sets.dedup_by_key(|s| s.at);
        let mut line = line(&said, || format!("line {}", number(i + 1)));
        if mine.yours || (since.yours && since.was.is_none()) {
            line = line.strong();
        }
        if let Some(mark) = mine.mark {
            line = line.mark(mark);
        }
        let item = said.item.map(|_| said.main.clone());
        line = line.leads_to(
            item.into_iter()
                .chain(sets.iter().map(|s| s.name()))
                .collect(),
        );
        out.lines.push(line);
        out.rows.push(Told::Here {
            at: At::within(n, part, i),
            was: mine.was.map(Val::to_toml),
            item: said.item,
            to: sets.iter().map(|s| s.at).collect(),
            mark: mine.mark,
            yours: mine.yours,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_tells_entries_apart_comes_first() {
        let told = |all: &[&[&str]]| {
            let mut said: Vec<Said> = (all.iter())
                .map(|rest| Said {
                    rest: rest.iter().map(|r| (*r).to_owned()).collect(),
                    ..Said::default()
                })
                .collect();
            apart(&mut said);
            let all = said.iter().map(|s| s.rest.join(", "));
            all.collect::<Vec<_>>()
        };
        assert_eq!(
            told(&[&["often", "few", "red"], &["often", "many"], &["often"]]),
            ["few, red, often", "many, often", "often"],
        );
        // Of one alone nothing is less worth reading than the rest.
        assert_eq!(told(&[&["often", "few"]]), ["often, few"]);
        assert_eq!(told(&[&["often"], &["few"]]), ["often", "few"]);
    }
}
