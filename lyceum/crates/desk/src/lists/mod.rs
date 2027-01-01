//! The lists inside a thing: what a merchant sells, what somebody says and does.
//!
//! No list of a game is known here. The annals say which fields are lists and tell their entries
//! ([`lyceum_annals::entries`]); here they are lines a person puts in, takes out and moves
//! ([`lyceum_widgets::outline`]), each with its parts as a small form. In the form of a thing a
//! list shows its beginning; whole it is a page of its own: a sheet, an entry a row and a part a
//! column ([`sheet`]), or, where its entries have lists in them, all of them as a script.
//!
//! What a person does to a list is always done to the list as it is by then: while something they
//! asked for isn't done yet, what they do next waits for it.

mod edit;
mod lay;
mod odds;
mod parts;
mod sheet;

use std::cell::Cell;

use egui::{Context, Ui};
use lyceum_annals::amend::At;
use lyceum_annals::entries::Likely;
use lyceum_annals::{Entries, ItemId, ListOf, Schema, Val};
use lyceum_widgets::field::FormState;
use lyceum_widgets::outline::{Ask, Gap, Outline, OutlineState};
use lyceum_widgets::question::Offers;
use lyceum_widgets::Offer;

use self::edit::{entry_at, Edit, Hand};
use self::lay::{lay, Laid, Much, Told};
use self::parts::{Made, Parts};
pub(crate) use self::sheet::Sheet;
use crate::draw::capital;
use crate::page::{Inside, Page};
use crate::panel::{Now, Wish};
use crate::thing::{value, Thing};

/// So many entries are offered for what is typed.
const OFFERED: usize = 12;

/// Whether the entries of the list `field` of things of `kind` have lists in them.
pub(crate) fn is_nested(schema: &Schema, kind: u8, field: &str) -> bool {
    !ListOf::new(kind, field).lists(schema).is_empty()
}

/// Whether the entries of the list `field` of things of `kind` say something by themselves: they
/// are about something, or have lists in them.
pub(crate) fn is_told(now: &Now<'_>, kind: u8, field: &str) -> bool {
    let habit = now.world.annals.habits();
    let habit = habit.like(&ListOf::new(kind, field));
    !habit.of(None).main.is_empty() || is_nested(now.schema(), kind, field)
}

/// Whether the field `field` of things of `kind` is a list whose entries have parts.
pub(crate) fn is_list(schema: &Schema, kind: u8, field: &str) -> bool {
    ListOf::new(kind, field).parts(schema).is_some()
}

/// A list of a thing, and where a person is in it.
#[derive(Debug)]
pub(crate) struct Lines {
    much: Much,
    state: OutlineState,
    form: FormState,
    parts: Parts,
    laid: Option<Laid>,
    /// What is read where a line can be added, and where a heading.
    hints: (String, String),
    hand: Hand,
}

impl Lines {
    /// For a list that is shown whole; or for its beginning, which leads to the page with the rest.
    pub fn new(whole: bool) -> Self {
        Self {
            much: if whole { Much::Whole } else { Much::Beginning },
            state: OutlineState::default(),
            form: FormState::default(),
            parts: Parts::default(),
            laid: None,
            hints: Default::default(),
            hand: Hand::default(),
        }
    }

    /// How many entries it has, and how many lines there are in these.
    pub fn len(&self) -> (usize, usize) {
        self.laid.as_ref().map_or((0, 0), |l| (l.entries, l.within))
    }

    /// Lets the person type a new line at the end.
    pub fn add(&mut self) {
        self.state.add(true);
    }

    /// Goes to the entry `entry`.
    pub fn go_to(&mut self, entry: usize) {
        self.hand.go_to(entry);
    }

    /// Reads the list again when it may read otherwise.
    pub fn read(&mut self, now: &Now<'_>, thing: &Thing, field: &str) {
        let key = (thing.item, now.picture.revision, now.at);
        let same = |l: &Laid| l.key == key && l.of.field == field;
        if self.laid.as_ref().is_some_and(same) {
            return;
        }
        let laid = lay(now, thing, field, self.much);
        if self.laid.as_ref().is_none_or(|l| l.of != laid.of) {
            self.hints = hints(now, thing, &laid);
        }
        // The person stays with the entry they are on, wherever its line is by now.
        let on = self
            .laid
            .as_ref()
            .filter(|l| l.key.0 == thing.item && !self.hand.goes());
        let on = on.and_then(|l| l.rows.get(self.state.cursor()));
        let line = on.and_then(|r| laid.line_of(&r.at()));
        if let Some(line) = line.filter(|n| *n != self.state.cursor()) {
            self.state.go_to(line);
        }
        self.laid = Some(laid);
    }

    /// Draws the list in the field `field` of `thing`.
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>, thing: &Thing, field: &str) {
        self.read(now, thing, field);
        self.go_on(now);
        let Some(laid) = &self.laid else { return };
        let view = now.view();
        let row = |f: &str| value(&view, &thing.state, f);
        let list = row(field);
        let entry = |at: &At| entry_at(list, at).map(Val::to_toml);

        let set: Cell<Option<Edit>> = Cell::new(None);
        let offers = |gap: &Gap, text: &str, at: usize| offered(now, thing, laid, gap, text, at);
        let mut outline = Outline::new((field, "list"), &laid.lines)
            .busy(now.is_busy())
            .empty("This list is empty.");
        if thing.can_edit() {
            outline = outline.adds(&self.hints.0, &offers);
        } else {
            outline = outline.locked();
        }
        if self.much == Much::Whole {
            outline = outline.wrapped();
        }
        if laid.is_script() {
            outline = outline.heads(&self.hints.1);
        }
        let (form, parts) = (&mut self.form, &mut self.parts);
        let answer = outline.show(ui, &mut self.state, |ui, n, comes| {
            let Some(Told::Here { at, was, .. }) = laid.rows.get(n) else {
                return;
            };
            let Some(entry) = entry(at) else { return };
            let of = match &at.inside {
                None => laid.of.clone(),
                Some((part, _)) => laid.of.within(part),
            };
            let who = (now, thing);
            let likely = laid.was_likely(at.entry, was.as_ref().unwrap_or(&entry));
            let drawn = laid.drawn(at).map(|(odds, d)| (odds, d, likely));
            let entry_was = (&entry, was.as_ref());
            let made = parts.show(ui, form, who, (&of, at), entry_was, (drawn, comes));
            set.set(made.map(|made| {
                let (parts, chance) = match made {
                    Made::Part(part) => (vec![part], None),
                    Made::Chance(chance) => (Vec::new(), Some(chance)),
                };
                Edit::Set {
                    at: at.clone(),
                    entry,
                    parts,
                    chance,
                }
            }));
        });
        if self.much == Much::Whole {
            now.hands.first_typed(answer.response.id);
        }
        self.hand.did(set.take(), false);
        if let Some(ask) = answer.ask {
            let laid = self.laid.as_ref().expect("it was just shown");
            let mut asked = Asked {
                now,
                thing,
                laid,
                list,
                state: &mut self.state,
            };
            let (edit, typed) = asked.edit(ui, ask);
            self.hand.did(edit, typed);
        }
        self.hand.act(now, thing, field);
    }

    /// Puts the cursor where the person goes on, once the list reads as they made it.
    fn go_on(&mut self, now: &Now<'_>) {
        let Some(laid) = &self.laid else { return };
        let Some(then) = self.hand.done(now) else {
            return;
        };
        if let Some(at) = then.at.first().filter(|_| then.typed && laid.is_nested()) {
            if !laid.is_script() {
                // What is in the new one is typed where the whole list is.
                self.state = OutlineState::default();
                now.wish(Wish::Open(page(laid.key.0, &laid.of.field, Some(at.entry))));
                return;
            }
        }
        let lines = then.at.iter().filter_map(|at| laid.line_of(at));
        let lines: Vec<usize> = lines.collect();
        match (lines.first(), lines.last()) {
            (Some(line), _) if then.typed => self.state.added(*line),
            (Some(first), Some(last)) => self.state.choose(*first, *last),
            _ => {}
        }
        let new = then.at.first().filter(|_| then.comes());
        if new.is_some_and(|at| laid.is_script() && laid.lines_in(at.entry) == 0) {
            // Whoever comes to an entry with nothing in it goes on with that.
            self.state.add(false);
        }
    }
}

/// The entries of the list `at` is in.
fn entries_of<'v>(list: Option<Val<'v>>, at: &At) -> Vec<Val<'v>> {
    let list = match &at.inside {
        None => list,
        Some((part, _)) => entry_at(list, &At::whole(at.entry))
            .and_then(Val::table)
            .and_then(|t| t.get(part)),
    };
    let list = list.and_then(Val::list);
    list.map(|l| l.iter().collect()).unwrap_or_default()
}

/// The places a line typed in `gap` can come to, the likeliest first: of several lists in an entry
/// the one with the line before it, and the ends of the others.
fn places(laid: &Laid, list: Option<Val<'_>>, gap: &Gap) -> Vec<At> {
    let line = gap.after.and_then(|n| laid.rows.get(n));
    let head = !laid.is_script() || gap.head;
    if head {
        let end = At::whole(laid.entries);
        return vec![match line {
            Some(Told::Here { at, .. }) if !gap.last => At::whole(at.entry + 1),
            Some(Told::Gone { at, .. }) if !gap.last => At::whole(at.entry),
            Some(Told::More(n) | Told::Rest(n)) if !gap.last => At::whole(*n),
            None if !gap.last => At::whole(0),
            _ => end,
        }];
    }
    let (entry, near) = match line {
        Some(Told::Here { at, .. }) => match &at.inside {
            None => (at.entry, None),
            Some((part, n)) => (at.entry, Some((part.clone(), n + 1))),
        },
        Some(Told::Gone { at, .. }) => match &at.inside {
            // What is typed under a set that is gone is in the one before it.
            None => (at.entry.saturating_sub(1), None),
            Some((part, n)) => (at.entry, Some((part.clone(), *n))),
        },
        _ => return Vec::new(),
    };
    let mut parts: Vec<&String> = laid.inner.iter().collect();
    if let Some((near, _)) = &near {
        parts.sort_by_key(|p| *p != near);
    }
    let place = |part: &String| match &near {
        Some((near, n)) if near == part => At::within(entry, part, *n),
        // Right under its heading it is the first; of another list it is the last.
        None if parts.len() == 1 => At::within(entry, part, 0),
        _ => {
            let at = At::within(entry, part, 0);
            At::within(entry, part, entries_of(list, &at).len())
        }
    };
    parts.iter().map(|p| place(p)).collect()
}

/// The list the entry `at` is in.
fn list_of(laid: &Laid, at: &At) -> ListOf {
    match &at.inside {
        None => laid.of.clone(),
        Some((part, _)) => laid.of.within(part),
    }
}

/// What may be meant by `text`, typed up to the byte `to` for a line in `gap`.
fn offered(
    now: &Now<'_>,
    thing: &Thing,
    laid: &Laid,
    gap: &Gap,
    text: &str,
    to: usize,
) -> Offers<'static> {
    let view = now.view();
    let row = |f: &str| value(&view, &thing.state, f);
    let list = row(&laid.of.field);
    let mut out: Offers<'static> = Offers::default();
    for at in places(laid, list, gap) {
        let of = list_of(laid, &at);
        let entries = Entries::new(&view, &now.picture.words, thing.month, &of);
        let near = entries_of(list, &at);
        let (range, all) = entries.offers(text, to, (&near, at.place()), &row, OFFERED);
        if all.is_empty() || (!out.list.is_empty() && out.range != range) {
            continue;
        }
        out.range = range;
        for o in all.into_iter().map(offer) {
            if out.list.len() < OFFERED && !out.list.contains(&o) {
                out.list.push(o);
            }
        }
    }
    out
}

fn offer(o: Likely) -> Offer<'static> {
    let offer = Offer::new(o.text).value(o.plain).note(o.note);
    if o.whole {
        offer.whole()
    } else {
        offer
    }
}

/// What is read where a line can be added to `laid`, and where a heading.
fn hints(now: &Now<'_>, thing: &Thing, laid: &Laid) -> (String, String) {
    let hint = |of: &ListOf| {
        let view = now.view();
        let entries = Entries::new(&view, &now.picture.words, thing.month, of);
        let words = entries.sorts_said(3);
        match entries.are_things() {
            _ if entries.habit().first && !words.is_empty() => {
                format!("Add: {}…", words.join(", "))
            }
            true => "Add: type a name".to_owned(),
            false => "Add another".to_owned(),
        }
    };
    if !laid.is_script() {
        return (hint(&laid.of), String::new());
    }
    let lines = laid.inner.first().map(|part| hint(&laid.of.within(part)));
    let heads = hint(&laid.of);
    (lines.unwrap_or_default(), heads)
}

/// A frame's list, and something asked of it.
struct Asked<'a, 'v> {
    now: &'a Now<'a>,
    thing: &'a Thing,
    laid: &'a Laid,
    list: Option<Val<'v>>,
    state: &'a mut OutlineState,
}

impl Asked<'_, '_> {
    fn at(&self, rows: &[usize]) -> Vec<At> {
        let here = |n: &usize| match self.laid.rows.get(*n)? {
            Told::Here { at, .. } => Some(at.clone()),
            _ => None,
        };
        rows.iter().filter_map(here).collect()
    }

    /// What `ask` does to the list, and whether it was typed as a line.
    fn edit(&mut self, ui: &Ui, ask: Ask) -> (Vec<Edit>, bool) {
        let now = self.now;
        let mut out = Vec::new();
        let mut typed = false;
        match ask {
            Ask::Add(gap, text) => match self.typed(&gap, &text) {
                Ok(edit) => (out, typed) = (vec![edit], true),
                Err(why) => self.state.refuse(capital(&why)),
            },
            Ask::Paste(gap, text) => match self.pasted(ui.ctx(), &gap, &text) {
                Ok(edits) => out = edits,
                Err(why) => now.wish(Wish::Warn(capital(&why))),
            },
            Ask::Take(rows) => out.push(Edit::Take(self.at(&rows))),
            Ask::Again(rows) => out.extend(self.again(&self.at(&rows))),
            Ask::Move(rows, down) => out.push(Edit::Move(self.at(&rows), down)),
            Ask::PutBack(rows) => {
                // The later ones first: the places of the others hold.
                for n in rows.into_iter().rev() {
                    if let Some(Told::Gone { at, entry }) = self.laid.rows.get(n) {
                        out.push(Edit::Put(at.clone(), vec![entry.clone()]));
                    }
                }
            }
            Ask::Copy(rows) => ui.copy_text(self.copied(&rows)),
            Ask::Cut(rows) => {
                ui.copy_text(self.copied(&rows));
                out.push(Edit::Take(self.at(&rows)));
            }
            Ask::Go(n) => self.go_on_to(n, 0),
            Ask::GoTo(n, way) => self.go_on_to(n, way),
            Ask::Through(n) => {
                if let Some(row) = self.laid.rows.get(n) {
                    let field = &self.laid.of.field;
                    now.wish(Wish::Open(page(
                        self.thing.item,
                        field,
                        Some(row.at().entry),
                    )));
                }
            }
        }
        (out, typed)
    }

    /// Goes where the line `n` leads by this `way`: to the thing it is about first, then to each of
    /// the entries it leads on to.
    fn go_on_to(&mut self, n: usize, way: usize) {
        let Some(Told::Here { item, to, .. }) = self.laid.rows.get(n) else {
            return;
        };
        match (item, way) {
            (Some(item), 0) => self.now.wish(Wish::Choose(*item)),
            _ => {
                let to = to.get(way - usize::from(item.is_some()));
                let line = to.and_then(|to| self.laid.line_of(&At::whole(*to)));
                if let Some(line) = line {
                    self.state.go_to(line);
                }
            }
        }
    }

    /// The entry a person typed for a line in `gap`.
    fn typed(&self, gap: &Gap, text: &str) -> Result<Edit, String> {
        let (view, thing) = (self.now.view(), self.thing);
        let row = |f: &str| value(&view, &thing.state, f);
        let mut wrong = None;
        for at in places(self.laid, self.list, gap) {
            let of = list_of(self.laid, &at);
            let entries = Entries::new(&view, &self.now.picture.words, thing.month, &of);
            let list = row(&self.laid.of.field);
            match entries.typed(text, &entries_of(list, &at), at.place(), &row) {
                Ok(entry) => return Ok(Edit::Put(at, vec![entry])),
                Err(e) => wrong = wrong.or(Some(e)),
            }
        }
        Err(wrong.unwrap_or_else(|| "that can't go here".to_owned()))
    }

    /// The entries `text` has, put in at `gap`: such as were copied here or stand in a world's
    /// file, or typed ones, each on a line of its own.
    fn pasted(&self, ctx: &Context, gap: &Gap, text: &str) -> Result<Vec<Edit>, String> {
        let schema = self.now.schema();
        let Some(all) = edit::copied(ctx, text) else {
            let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
            let mut put: Option<(At, Vec<toml::Value>)> = None;
            for line in lines {
                let Edit::Put(at, new) = self.typed(gap, line)? else {
                    continue;
                };
                match &mut put {
                    Some((first, all)) if first.beside(0) == at.beside(0) => all.extend(new),
                    Some(_) => return Err(format!("{line} belongs in a different list")),
                    None => put = Some((at, new)),
                }
            }
            let (at, all) = put.ok_or("there's nothing to paste")?;
            return Ok(vec![Edit::Put(at, all)]);
        };
        // They may be whole sets of lines, or lines for the set the person is in.
        let sets = Gap { head: true, ..*gap };
        let mut to = places(self.laid, self.list, gap);
        if self.laid.is_script() && !gap.head {
            to.extend(places(self.laid, self.list, &sets));
        }
        let mut wrong = None;
        for at in to {
            match edit::fits(schema, &list_of(self.laid, &at), all.clone()) {
                Ok(all) => return Ok(vec![Edit::Put(at, all)]),
                Err(e) => wrong = wrong.or(Some(e)),
            }
        }
        Err(wrong.unwrap_or_else(|| "that can't go here".to_owned()))
    }

    /// Others like those at `all`, right after the last of them.
    fn again(&self, all: &[At]) -> Option<Edit> {
        // With a set go its own lines.
        let sets = all.iter().any(|a| a.inside.is_none());
        let of = all.iter().filter(|a| a.inside.is_none() == sets);
        let last = of.clone().next_back()?;
        let entries = of.filter_map(|a| Some(entry_at(self.list, a)?.to_toml()));
        Some(Edit::Put(last.beside(last.place() + 1), entries.collect()))
    }

    /// The lines `rows` as text: whole sets where one of them is chosen, with the chosen ones of
    /// the lines of others.
    fn copied(&self, rows: &[usize]) -> String {
        let mut all: Vec<(At, toml::Value)> = Vec::new();
        for n in rows {
            match self.laid.rows.get(*n) {
                Some(Told::Here { at, .. }) => {
                    let entry = entry_at(self.list, at).map(Val::to_toml);
                    all.extend(entry.map(|e| (at.clone(), e)));
                }
                Some(Told::Gone { at, entry }) => all.push((at.clone(), entry.clone())),
                _ => {}
            }
        }
        if !all.iter().any(|(at, _)| at.inside.is_none()) || !self.laid.is_nested() {
            let all: Vec<_> = all.into_iter().map(|a| a.1).collect();
            return edit::text_of(&all);
        }
        let mut sets: Vec<(usize, bool, toml::Value)> = Vec::new();
        for (at, entry) in all {
            let last = sets.last().map(|s| (s.0, s.1));
            match &at.inside {
                None => sets.push((at.entry, true, entry)),
                // It is in there with its set.
                Some(_) if last == Some((at.entry, true)) => {}
                Some((part, _)) => {
                    if last != Some((at.entry, false)) {
                        let set = entry_at(self.list, &At::whole(at.entry));
                        let set = set.and_then(Val::table).into_iter().flat_map(|t| t.iter());
                        let own =
                            set.filter(|(name, _)| !self.laid.inner.iter().any(|i| i == name));
                        let own: toml::Table = own
                            .map(|(name, v)| (name.to_owned(), v.to_toml()))
                            .collect();
                        sets.push((at.entry, false, toml::Value::Table(own)));
                    }
                    let set = sets.last_mut().and_then(|s| s.2.as_table_mut());
                    if let Some(set) = set {
                        let none = || toml::Value::Array(Vec::new());
                        let list = set.entry(part.clone()).or_insert_with(none);
                        if let Some(list) = list.as_array_mut() {
                            list.push(entry);
                        }
                    }
                }
            }
        }
        let sets: Vec<_> = sets.into_iter().map(|s| s.2).collect();
        edit::text_of(&sets)
    }
}

/// The page that shows the list `field` of `item` whole, from the entry `entry` on.
pub(crate) fn page(item: ItemId, field: &str, entry: Option<usize>) -> Page {
    Page::Inside(Inside {
        item,
        field: field.to_owned(),
        entry,
    })
}
