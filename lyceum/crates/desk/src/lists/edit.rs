//! What a person does to a list, and the text its entries are copied as.

use egui::{Context, Id};
use lyceum_annals::amend::{Amended, At};
use lyceum_annals::odds::{Chance, Odds};
use lyceum_annals::{ListOf, Schema, Val, What};
use toml::Value;

use super::odds;
use crate::draw::capital;
use crate::panel::{Now, Wish};
use crate::thing::{value, Thing};

/// What a person makes of a part: its name and what it reads; nothing, that it has none.
pub(super) type Set = (String, Option<Value>);

/// Something done to a list.
#[derive(Clone, Debug)]
pub(super) enum Edit {
    /// These parts of the entry `at`, which is `entry`, read so; or it hasn't got them. After that
    /// it is as likely as `chance`, where the list is drawn.
    Set {
        at: At,
        entry: Value,
        parts: Vec<Set>,
        chance: Option<Chance>,
    },
    /// These are put in at `at`, one after the other.
    Put(At, Vec<Value>),
    Take(Vec<At>),
    /// These go one place down, or up.
    Move(Vec<At>, bool),
}

/// What a person did to a list that isn't done yet, and where they go on when it is.
///
/// It is always done to the list as it is by then: while the world is about to be another
/// ([`Now::is_busy`]) it waits.
#[derive(Debug, Default)]
pub(super) struct Hand {
    waits: Vec<Edit>,
    then: Option<Then>,
}

/// Where a person goes on when the list reads as they made it.
#[derive(Debug)]
pub(super) struct Then {
    /// It does in the picture after this one; without one in any.
    after: Option<u64>,
    pub at: Vec<At>,
    /// It was typed as a line of its own: the next can be typed.
    pub typed: bool,
}

impl Then {
    /// Whether nothing was changed: the person only comes here.
    pub fn comes(&self) -> bool {
        self.after.is_none()
    }
}

impl Hand {
    /// Goes to the entry `entry`.
    pub fn go_to(&mut self, entry: usize) {
        self.then = Some(Then {
            after: None,
            at: vec![At::whole(entry)],
            typed: false,
        });
    }

    /// The person did these; `typed`: the one of them as a line of its own.
    pub fn did(&mut self, edits: impl IntoIterator<Item = Edit>, typed: bool) {
        self.waits.extend(edits);
        if typed {
            self.then = Some(Then {
                after: None,
                at: Vec::new(),
                typed,
            });
        }
    }

    /// Does to the list `field` of `thing` what was done, if it can be done now.
    pub fn act(&mut self, now: &Now<'_>, thing: &Thing, field: &str) {
        if self.waits.is_empty() || now.is_busy() {
            return;
        }
        let view = now.view();
        let habits = now.world.annals.habits();
        let of = ListOf::new(thing.kind, field);
        let one = habits.like(&of).of(None).main.first().map(String::as_str);
        let was = value(&view, &thing.state, field).map(Val::to_toml);
        let mut list = Amended::new(habits, &of, was);
        let odds = odds::of(now, thing, &of);
        let (mut at, mut wrong) = (Vec::new(), None);
        for edit in self.waits.drain(..) {
            match does(&mut list, edit, one, odds) {
                Ok(on) if on.is_empty() => {}
                Ok(on) => at = on,
                Err(why) => wrong = wrong.or(Some(why)),
            }
        }
        if let Some(why) = wrong {
            now.wish(Wish::Warn(capital(&why)));
        }
        let typed = self.then.take().is_some_and(|t| t.typed);
        if let Some(turn) = now.picture.turn(thing, field, list.done()) {
            self.then = Some(Then {
                after: Some(now.picture.revision),
                at,
                typed,
            });
            let item = thing.own.clone();
            let fields = vec![turn];
            now.act(What::Set { item, fields }, false);
        }
    }

    /// Where the person goes on, once: when the list reads as they made it.
    pub fn done(&mut self, now: &Now<'_>) -> Option<Then> {
        if now.is_busy() || !self.waits.is_empty() {
            return None;
        }
        // Where nothing came of it the window says why, and they stay where they are.
        let then = self.then.take()?;
        (then.after != Some(now.picture.revision)).then_some(then)
    }

    /// Whether they go on somewhere else than where they are.
    pub fn goes(&self) -> bool {
        self.then.as_ref().is_some_and(|t| !t.at.is_empty())
    }
}

/// The entry `at` of `list`.
pub(super) fn entry_at<'v>(list: Option<Val<'v>>, at: &At) -> Option<Val<'v>> {
    let entry = list?.list()?.get(at.entry)?;
    match &at.inside {
        None => Some(entry),
        Some((part, n)) => entry.table()?.get(part)?.list()?.get(*n),
    }
}

/// The place `at` has in `list` by now, when it is `entry` still: something else may have been put
/// in before it since. Where `odds` are drawn, what says how likely it is can be another by then: it
/// is up to the others.
pub(super) fn place_of(
    list: &Amended<'_>,
    at: At,
    entry: &Value,
    odds: Option<&Odds>,
) -> Option<At> {
    let is = |a: &At| match (list.get(a), odds) {
        (Some(e), Some(odds)) => odds.same(e, entry),
        (e, _) => e == Some(entry),
    };
    if is(&at) {
        return Some(at);
    }
    let places = (0..list.len(&at)).map(|n| at.beside(n)).filter(is);
    places.min_by_key(|a| a.place().abs_diff(at.place()))
}

/// Does `edit` to `list`; the entries the person goes on with, when those are others. `one` is the
/// part an entry of the field's own list is written as when it has no other; `odds`, how its entries
/// are drawn.
///
/// # Errors
/// When an entry can't be as likely as it is to be, or can't go there: why not.
fn does(
    list: &mut Amended<'_>,
    edit: Edit,
    one: Option<&str>,
    odds: Option<&Odds>,
) -> Result<Vec<At>, String> {
    // Of what is in an entry nothing is drawn.
    let drawn = |at: &At| odds.filter(|_| at.inside.is_none());
    Ok(match edit {
        Edit::Set {
            at,
            entry,
            parts,
            chance,
        } => {
            let odds = drawn(&at);
            if let Some(at) = place_of(list, at, &entry, odds) {
                let one = one.filter(|_| at.inside.is_none());
                for (part, value) in parts {
                    list.set(&at, &part, value, one);
                }
                let nothing = |e: &Value| e.as_table().is_some_and(toml::Table::is_empty);
                if list.get(&at).is_some_and(nothing) {
                    // One without parts is no entry.
                    list.take(&at);
                } else if let (Some(odds), Some(chance)) = (odds, chance) {
                    list.rework(|all| odds.set(all, at.entry, chance))?;
                }
            }
            Vec::new()
        }
        Edit::Put(at, all) => match drawn(&at) {
            Some(odds) => odds::put(list, &at, odds, all),
            None => {
                let from = at.place().min(list.len(&at));
                let places: Vec<At> = (from..from + all.len()).map(|n| at.beside(n)).collect();
                for (at, entry) in places.iter().zip(all) {
                    list.put(at, entry);
                }
                places
            }
        },
        Edit::Take(mut all) => {
            all.sort();
            all.dedup();
            match all.first().and_then(drawn) {
                Some(odds) => odds::take(list, odds, &all),
                None => all.iter().rev().for_each(|at| drop(list.take(at))),
            }
            // The one that took the first one's place, or the last there is.
            let first = all.into_iter().next();
            let next = first.map(|at| {
                let place = at.place().min(list.len(&at).saturating_sub(1));
                at.beside(place)
            });
            next.into_iter().collect()
        }
        Edit::Move(all, down) => match all.first().and_then(drawn) {
            Some(odds) => odds::shift(list, odds, &all, down)?,
            None => list.shift(&all, down).unwrap_or(all),
        },
    })
}

/// The entries `all` as text: as the world's files write a list, each entry on a line of its own.
pub(super) fn text_of(all: &[Value]) -> String {
    let lines = all.iter().map(|e| format!("  {e},\n"));
    format!("[\n{}]\n", lines.collect::<String>())
}

/// Whole rows of a sheet that were copied: their text is what a spreadsheet takes.
#[derive(Clone)]
struct Copied {
    text: String,
    entries: Vec<Value>,
}

/// Remembers that `text`, which was copied, is these entries.
pub(super) fn remember(ctx: &Context, text: String, entries: Vec<Value>) {
    ctx.data_mut(|d| d.insert_temp(Id::NULL, Copied { text, entries }));
}

/// The entries `text` has, which was copied from a list or is written as a world's file has it.
pub(super) fn copied(ctx: &Context, text: &str) -> Option<Vec<Value>> {
    let last: Option<Copied> = ctx.data(|d| d.get_temp(Id::NULL));
    let same = |c: &Copied| c.text.lines().eq(text.lines());
    last.filter(same)
        .map(|c| c.entries)
        .or_else(|| of_text(text))
}

/// The entries `all`, when the list `of` can have them.
pub(super) fn fits(schema: &Schema, of: &ListOf, all: Vec<Value>) -> Result<Vec<Value>, String> {
    let of = schema.type_of(of.kind, &of.field, &of.path(None));
    match of.map(|t| t.takes(Value::Array(all))) {
        Some(Ok(Value::Array(all))) => Ok(all),
        Some(Err(why)) => Err(why),
        _ => Err("that can't go here".to_owned()),
    }
}

/// The entries `text` has when it is such a text: one of a file's own fields too.
fn of_text(text: &str) -> Option<Vec<Value>> {
    let t: toml::Table = (text.parse().ok()).or_else(|| format!("v = {text}").parse().ok())?;
    let mut all = t.into_iter();
    match (all.next(), all.next()) {
        (Some((_, Value::Array(all))), None) => Some(all),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_copied_is_read_again() {
        let list = "[{ good = 1, says = \"a, \\\"b\\\"\\nc\" }, { good = 2, does = [{ n = 1 }] }]";
        let all = of_text(list).expect("a list as a file writes one");
        assert_eq!(all.len(), 2);
        let text = text_of(&all);
        let begun = text.lines().filter(|l| l.starts_with("  {"));
        assert_eq!(begun.count(), 2, "{text}");
        assert_eq!(of_text(&text).as_ref(), Some(&all));
        assert_eq!(of_text(&format!("wares = {text}")), Some(all));
        for text in ["", "Broken Key", "a = 1", "[1", "a = [1]\nb = [2]"] {
            assert_eq!(of_text(text), None, "{text}");
        }
    }
}
