//! A list of things: what a question is about, in a table a person types into.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use egui::{Label, Rect, RichText, Ui};
use lyceum_annals::ask::{whole, Ask, Is, When};
use lyceum_annals::tell::{count, number};
use lyceum_annals::timeline::Seen;
use lyceum_annals::{
    Fields, ItemId, NameId, Read, Schema, State, Timeline, Type, ValueId, View, What,
};
use lyceum_widgets::palette::Command;
use lyceum_widgets::table::{Cell, Column, Edits, Rows, Table, TableState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::{menu, Chip, Image, Mark};
use rayon::prelude::*;

use super::nothing::Help;
use super::{rule, Among, Asked, Page};
use crate::doer::Picture;
use crate::draw;
use crate::icons::{have_icons, is_picture, Looks};
use crate::job::Slot;
use crate::offers::of_value;
use crate::panel::{Now, Wish};
use crate::pick::Pick;
use crate::side::along::Offer;
use crate::side::also::also;
use crate::taste::{self, Taste};
use crate::thing::{number_of, value, Thing};
use crate::verbs::{self, Verb};

/// How many things are looked at to choose the columns of a list.
const SAMPLE: usize = 256;
/// How many columns a list chooses by itself.
const CHOSEN: usize = 8;

/// What a column shows of a thing.
#[derive(Clone, Debug, PartialEq)]
enum Of {
    Name,
    Number,
    Kind,
    When,
    Field(String),
}

/// A column of a list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Col {
    of: Of,
    title: String,
    /// Whether its values are numbers that mean how much.
    numbers: bool,
    width: f32,
}

impl Col {
    /// What tells it from the others.
    fn key(&self) -> &str {
        match &self.of {
            Of::Name => ":name",
            Of::Number => ":number",
            Of::Kind => ":kind",
            Of::When => ":when",
            Of::Field(f) => f,
        }
    }

    /// The field it shows.
    fn field<'a>(&'a self, schema: &'a Schema, kind: u8) -> Option<&'a str> {
        match &self.of {
            Of::Name => schema.names_by(kind),
            Of::Field(f) => Some(f),
            _ => None,
        }
    }

    fn own(of: Of, title: &str, width: f32) -> Self {
        Self {
            of,
            title: title.to_owned(),
            numbers: false,
            width,
        }
    }
}

/// What is asked, of what, when, and in which order it is shown.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    ask: Arc<Ask>,
    among: Option<Arc<Among>>,
    /// What was made since, each with what it is like: it is shown there all the same.
    with: Vec<(ItemId, Option<ItemId>)>,
    at: usize,
    /// The picture it is asked of, by its number.
    of: u64,
    /// The column it is in the order of, and whether down.
    sort: Option<(String, bool)>,
    /// The columns the person chose.
    taste: Taste,
}

impl Key {
    /// Whether `other` finds the same things, whatever it says of when and of order.
    fn finds(&self, other: &Self) -> bool {
        let terms = |k: &Self| {
            let all = k.ask.terms.iter().filter(|t| !matches!(t.is, Is::When(_)));
            all.cloned().collect::<Vec<_>>()
        };
        (self.at, self.of) == (other.at, other.of)
            && match (&self.among, &other.among) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (a, b) => a.is_none() && b.is_none(),
            }
            && terms(self) == terms(other)
    }
}

/// Everything a question is about, whatever it says of when, in the order of the names.
#[derive(Debug)]
struct Found {
    key: Key,
    all: Vec<(ItemId, Seen, bool)>,
    /// How many of them stand so to the month, in the order of [`When::ALL`], and how many the
    /// world has in it.
    counts: [usize; 7],
    here: usize,
    /// What of the question can't be so of anything.
    slips: Vec<String>,
    /// What it leaves out without there being any.
    idle: Vec<String>,
}

/// What a list shows.
#[derive(Debug)]
struct Listed {
    found: Arc<Found>,
    rows: Vec<ItemId>,
    columns: Vec<Col>,
    /// What there is among the things.
    kinds: HashSet<u8>,
    /// What the columns a person chooses are kept under: the things are of one kind.
    sort: Option<String>,
    /// How many of a hundred of the things have a field, those most have first.
    has: Vec<(String, usize)>,
}

/// A list, and where a person stands in it.
#[derive(Debug, Default)]
pub(crate) struct Listing {
    pub asked: Asked,
    /// The question that was read last, and why it can't be one.
    read: Option<(String, Option<String>)>,
    /// Somebody is typing it: it needn't be one yet.
    pub typing: bool,
    /// The last question that could be.
    ask: Arc<Ask>,
    /// The month and the picture it was asked of.
    of: Option<(usize, u64)>,
    listed: Slot<Key, Listed>,
    /// The picture in which its things were last seen to be there.
    seen: Option<u64>,
    table: TableState,
    /// The thing the cursor is on.
    on: Option<ItemId>,
    /// What was made on this list since it was asked, and what each is like: they stand below
    /// that, whether the question finds them or not.
    with: Vec<(ItemId, Option<ItemId>)>,
    /// The thing the cursor is on is chosen as soon as the rows are those that are asked for:
    /// until then they are another question's.
    picks: bool,
    /// Whether they are.
    fresh: bool,
    help: Help,
    /// What the things are to come with is without.
    offer: Offer,
}

impl Listing {
    pub fn new(asked: Asked) -> Self {
        Self {
            asked,
            ..Self::default()
        }
    }

    /// What a person reads of what is asked.
    pub fn title(&self, now: &Now<'_>) -> String {
        let schema = now.schema();
        let mut said: Vec<String> = Vec::new();
        said.extend(self.asked.among.iter().map(|a| a.title.clone()));
        said.extend(Some(self.ask.said(schema)).filter(|s| !s.is_empty()));
        if said.is_empty() {
            return "Content List".to_owned();
        }
        draw::capital(&said.join(", "))
    }

    /// Asks the question again, of the world with the changes that were made since.
    pub fn ask_again(&mut self) {
        (self.of, self.with) = (None, Vec::new());
    }

    /// `item` was made here, `like` another: the person goes on with it.
    pub fn made(&mut self, item: ItemId, like: Option<ItemId>) {
        self.with.push((item, like));
        self.stand_on(item);
        self.of = None;
    }

    /// Goes to `item`, when it is one of its things.
    pub fn stand_on(&mut self, item: ItemId) {
        self.on = Some(item);
        let rows = self.listed.get().map_or(&[][..], |l| &l.rows);
        if let Some(row) = rows.iter().position(|r| *r == item) {
            self.table.go_to_row(row);
        }
    }

    /// Whether changes were made since it was asked.
    pub fn is_old(&self, now: &Now<'_>) -> bool {
        self.of.is_some_and(|(_, r)| r != now.picture.revision)
    }

    /// The things of the chosen rows, the one of the cursor first.
    pub fn chosen(&self) -> Vec<ItemId> {
        let Some(l) = self.listed.get() else {
            return Vec::new();
        };
        let cursor = self.table.cursor().0;
        let runs = self.table.chosen_rows().into_iter();
        let others = runs.flat_map(|(a, b)| a..=b).filter(|r| *r != cursor);
        std::iter::once(cursor)
            .chain(others)
            .filter_map(|r| l.rows.get(r).copied())
            .collect()
    }

    /// How many rows are chosen.
    pub fn many_chosen(&self) -> usize {
        let runs = self.table.chosen_rows();
        runs.iter().map(|(a, b)| b - a + 1).sum()
    }

    /// Many things changed at once: the chosen rows' when there are several, else all of the list's.
    pub fn many(&self, now: &Now<'_>) -> Page {
        let (chosen, all) = (self.chosen(), self.listed.get().map_or(0, |l| l.rows.len()));
        if chosen.len() < 2 || chosen.len() >= all {
            let (text, among) = (&self.asked.text, self.asked.among.as_deref());
            return Page::Rule(rule::about(now, text, among));
        }
        let among = Among {
            title: count(chosen.len(), "selected entry"),
            items: chosen,
            ..Among::default()
        };
        Page::Rule(rule::about(now, "", Some(&among)))
    }

    /// Reads the question when it is another, and asks it where there is no answer yet.
    fn follow(&mut self, now: &Now<'_>) {
        if self.read.as_ref().is_none_or(|r| r.0 != self.asked.text) {
            let why = match Ask::read(&self.asked.text, now.schema()) {
                Ok(ask) => {
                    self.ask = Arc::new(ask);
                    (self.of, self.with) = (None, Vec::new());
                    None
                }
                Err(why) => Some(why),
            };
            self.read = Some((self.asked.text.clone(), why));
            if self.typing {
                // Of what a person asks for they look at the first.
                self.on = None;
            }
        }
        self.lose(now);
        let of = match self.of {
            Some((at, of)) if at == now.at => of,
            other => {
                if other.is_some() {
                    self.with.clear();
                }
                now.picture.revision
            }
        };
        self.of = Some((now.at, of));
        if self.table.is_typing() {
            // The rows stay as they are while one of them is typed into.
            self.picks = false;
            return;
        }
        let sort = self.table.sort.as_ref();
        let key = Key {
            ask: Arc::clone(&self.ask),
            among: self.asked.among.clone(),
            with: self.with.clone(),
            at: now.at,
            of,
            sort: sort.map(|s| (s.key.clone(), s.down)),
            taste: now.taste.clone(),
        };
        let last = self.listed.get().map(|l| Arc::clone(&l.found));
        let (picture, k) = (Arc::clone(now.picture), key.clone());
        let job = move || Listed::of(&picture, k, last);
        if self.listed.want(now.jobs, &key, job) {
            // The cursor stays on its thing.
            let rows = self.listed.get().map_or(&[][..], |l| &l.rows);
            let on = self.on.and_then(|on| rows.iter().position(|r| *r == on));
            match on {
                Some(row) => self.table.go_to_row(row),
                None => {
                    self.on = None;
                    self.table.go_to_row(0);
                }
            }
        }
        self.fresh = self.listed.key() == Some(&key);
    }

    /// Lets go of what was made here and is no more. The cursor goes back to what it was like.
    fn lose(&mut self, now: &Now<'_>) {
        let view = now.view();
        // What an undone change made is still known by its number.
        let is_gone = |i: ItemId| {
            !view.annals.knows(i) && (!view.knows(i) || view.draft.spots_of(i).next().is_none())
        };
        let gone = |w: &(ItemId, Option<ItemId>)| is_gone(w.0);
        for (item, like) in self.with.iter().rev().filter(|w| gone(w)) {
            if self.on == Some(*item) {
                (self.on, self.picks) = (*like, true);
            }
        }
        if self.with.iter().any(gone) {
            self.with.retain(|w| !gone(w));
            self.of = None;
        }
        // One of its things may have been made elsewhere, and be no more: nothing is left to show.
        let of = now.picture.revision;
        if self.seen != Some(of) {
            self.seen = Some(of);
            let rows = self.listed.get().map_or(&[][..], |l| &l.rows);
            if rows.iter().any(|i| is_gone(*i)) {
                self.of = None;
                self.picks |= self.on.is_some_and(is_gone);
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        self.follow(now);
        let (bar, rest) = draw::cut(ui.max_rect(), 30.0);
        self.bar(ui, bar, now);
        let mut below = draw::area(ui, rest);
        if self.finds_nothing() {
            let page = rest.shrink(2.0 * PAD);
            let asks = self.help.show(&mut below, page, now, &self.asked);
            if let Some(text) = asks {
                self.asked.text = text;
            }
        } else {
            self.table(&mut below, now);
        }
    }

    /// Whether there is nothing of what is asked, and something is.
    fn finds_nothing(&self) -> bool {
        let is_one = self.read.as_ref().is_some_and(|r| r.1.is_none());
        let none = self.listed.get().is_some_and(|l| l.rows.is_empty());
        self.fresh && is_one && none && !self.ask.terms.is_empty()
    }

    /// The line over the table: how the things stand to the month, and how many there are.
    fn bar(&mut self, ui: &mut Ui, rect: Rect, now: &Now<'_>) {
        let look = Look::of(ui);
        let mut ui = draw::line(ui, rect.shrink2(egui::vec2(PAD, 2.0)));
        ui.spacing_mut().item_spacing.x = 4.0;
        let wrong = if self.typing { look.weak } else { look.ask.ink };
        if let Some((_, Some(why))) = &self.read {
            draw::say(&mut ui, draw::capital(why), theme::text(), wrong);
            return;
        }
        let Some(l) = self.listed.get() else {
            draw::weak(&mut ui, "Loading…");
            return;
        };
        if let Some(slip) = l.found.slips.first() {
            draw::say(&mut ui, draw::capital(slip), theme::text(), wrong);
            return;
        }
        let asks: Option<Vec<When>> = {
            let mut all = self.ask.terms.iter().filter(|t| !t.not);
            all.find_map(|t| match &t.is {
                Is::When(w) => Some(w.iter().copied().collect()),
                _ => None,
            })
        };
        let mut to = None;
        // Those of the month before aren't this one's.
        let is_here = l.found.key.at == now.at;
        let (here, n) = match self.asked.among {
            Some(_) => ("All".to_owned(), l.found.all.len()),
            None => (format!("In {}", now.month(now.at)), l.found.here),
        };
        let n = is_here.then_some(n);
        if draw::choice(&mut ui, &here, n, asks.is_none(), None).clicked() {
            to = Some(Vec::new());
        }
        for (when, n) in When::ALL.into_iter().zip(l.found.counts) {
            let on = asks.as_ref().is_some_and(|a| a.contains(&when));
            if when == When::Earlier || (n == 0 && !on) {
                continue;
            }
            let (words, mark) = when_words(when);
            let r = draw::choice(&mut ui, words, is_here.then_some(n), on, mark);
            if r.clicked() {
                // With Ctrl beside the others, as rows are chosen.
                let mut all = asks.clone().unwrap_or_default();
                if ui.input(|i| i.modifiers.command) {
                    match all.iter().position(|w| *w == when) {
                        Some(i) => drop(all.remove(i)),
                        None => all.push(when),
                    }
                } else {
                    all = if on && all.len() == 1 {
                        Vec::new()
                    } else {
                        vec![when]
                    };
                }
                to = Some(all);
            }
        }
        if let Some(text) = to.and_then(|w| Ask::with_when(&self.asked.text, now.schema(), &w)) {
            self.asked.text = text;
        }
        if let Some(what) = l.found.idle.first() {
            let words = format!("This filter has no effect: {}", draw::capital(what));
            ui.add_space(6.0);
            let ink = look.ask.ink;
            ui.add(Label::new(RichText::new(words).font(theme::text()).color(ink)).truncate());
        }
        let old = self.is_old(now);
        let shown = l.rows.len();
        let sort = l.sort.is_some();
        let chosen = {
            let runs = self.table.chosen_rows();
            runs.iter().map(|(a, b)| b - a + 1).sum::<usize>()
        };
        let (mut again, mut choose, mut many) = (false, false, false);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if sort {
                choose = draw::quiet_button(ui, "Columns", true)
                    .on_hover_text("Show or hide columns")
                    .clicked();
            }
            if shown > 0 && !now.is_others() {
                let (words, of) = match chosen {
                    n if n > 1 && n < shown => ("Edit Selected", "the selected entries"),
                    _ => ("Edit All", "every entry in this list"),
                };
                many = draw::quiet_button(ui, words, true)
                    .on_hover_text(format!("Bulk edit {of}"))
                    .clicked();
            }
            if let Some(item) = self.asked.among.as_ref().and_then(|a| a.come_with) {
                self.offer.button(ui, now, item);
            }
            if old {
                again = draw::quiet_button(ui, "Refresh", true)
                    .on_hover_text("Out of date. Press F5 to refresh.")
                    .clicked();
            }
            let said = match chosen {
                _ if !is_here => String::new(),
                0 | 1 => count(shown, "result"),
                n => format!("{} of {} selected", number(n), count(shown, "result")),
            };
            draw::weak(ui, said);
        });
        if again {
            self.ask_again();
        }
        if choose {
            self.choose(now);
        }
        if many {
            now.wish(Wish::Open(self.many(now)));
        }
    }

    /// Lets the person choose what columns lists of such things have.
    pub fn choose(&self, now: &Now<'_>) {
        let Some(l) = self.listed.get() else { return };
        let Some(sort) = l.sort.clone() else { return };
        let (schema, view) = (now.schema(), now.view());
        let kind = l.rows.first().map_or(0, |i| view.kind_of(*i));
        let called = |f: &str| now.picture.words.field(&view, kind, f, now.at);
        let shown: Vec<String> = (l.columns.iter())
            .filter_map(|c| match &c.of {
                Of::Field(f) => Some(f.clone()),
                _ => None,
            })
            .collect();
        let mut fields: Vec<Option<String>> = vec![None];
        let one = |words: String, group: &str| Command::new("", words).group(group.to_owned());
        let mut all = vec![one("Reset Columns".to_owned(), "Columns")];
        for f in &shown {
            all.push(one(format!("Hide {}", called(f)), "Columns"));
            fields.push(Some(f.clone()));
        }
        let mut more: Vec<(String, usize)> = l.has.clone();
        let rest = schema.fields_of(kind).into_iter();
        let rest = rest.filter(|f| !l.has.iter().any(|h| h.0 == *f) && !f.ends_with(".Undef"));
        more.extend(rest.map(|f| (f, 0)));
        for (f, of) in more {
            if shown.contains(&f) {
                continue;
            }
            let has = match of {
                0 => "Not set on any entry in this list".to_owned(),
                100 => "Set on every entry in this list".to_owned(),
                n => format!("Set on {n}% of this list"),
            };
            let field = one(format!("Show {}", called(&f)), &has).also(also(schema, kind, &f));
            all.push(if of == 0 { field.late() } else { field });
            fields.push(Some(f));
        }
        let then = move |i: usize| {
            let Some(f) = fields.get(i).cloned().flatten() else {
                return Wish::Columns(sort.clone(), None);
            };
            let mut now = shown.clone();
            match now.iter().position(|s| *s == f) {
                Some(i) => drop(now.remove(i)),
                None => now.insert(0, f),
            }
            Wish::Columns(sort.clone(), Some(now))
        };
        now.wish(Wish::Pick(Pick {
            asks: "Show or hide columns",
            all,
            then: Box::new(then),
        }));
    }

    fn table(&mut self, ui: &mut Ui, now: &Now<'_>) {
        if !self.fresh {
            // What is typed is for the rows that were asked for.
            now.hands.first_comes();
        }
        let Some(l) = self.listed.get() else { return };
        let schema = now.schema();
        let columns: Vec<Column<'_>> = l
            .columns
            .iter()
            .map(|c| {
                let out = Column::new(c.key(), &*c.title).width(c.width);
                let out = match &c.of {
                    Of::Field(f) => out.hint(f.as_str()),
                    _ => out,
                };
                if c.numbers {
                    out.numbers()
                } else {
                    out
                }
            })
            .collect();
        let look = |row: usize| l.rows.get(row).and_then(|i| now.look(*i));
        let marks = |row: usize| look(row).and_then(|t| draw::mark(t.seen));
        let check = |row: usize, column: usize, text: &str| {
            let (Some(t), col) = (look(row), &l.columns[column]) else {
                return Err("it no longer exists".to_owned());
            };
            let Some(field) = col.field(schema, t.kind) else {
                return Err("this can't be edited".to_owned());
            };
            now.picture.typed(&t, field, text).map(|_| ())
        };
        let offers = |row: usize, column: usize, text: &str| {
            let of = look(row).and_then(|t| {
                let field = l.columns[column].field(schema, t.kind)?;
                Some(of_value(now, &t, field, text))
            });
            of.unwrap_or_default()
        };
        // Where one of them has an icon every name leaves room for one.
        let icons = now.has_icons() && l.kinds.iter().any(|k| have_icons(now, *k));
        // What the person changed stands out.
        let mine = |row: usize| look(row).is_some_and(|t| t.yours);
        let answer = Table::new("list", &columns, l.rows.len())
            .editable()
            .takes_out()
            .stuck(1)
            .marks(&marks)
            .washed(&mine)
            .check(&check)
            .offers(&offers)
            .empty("No results")
            .show(ui, &mut self.table, |row, column| match look(row) {
                Some(t) => seen(now, &t, &l.columns[column], icons),
                None => Cell::new("").locked(),
            });
        let mut went = answer.moved;
        now.hands.first_typed(answer.response.id);
        // A list that has the keys shows the one its cursor is on.
        self.picks |= now.hands.came(&answer.response);
        if self.fresh && std::mem::take(&mut self.picks) {
            went = true;
        }
        let cursor = self.table.cursor().0;
        let on = l.rows.get(cursor).copied();
        if let Some(edits) = answer.edits {
            take(now, &l.rows, &l.columns, edits);
        }
        if let Some(Rows::Take(rows)) = answer.rows {
            let rows = rows.iter().filter_map(|r| l.rows.get(*r).copied());
            Verb::TakeOut.does(now, &rows.collect::<Vec<ItemId>>());
        }
        if let Some(item) = on {
            let press = answer.response.clicked() && on != now.thing;
            if went || press || answer.opened.is_some() {
                self.on = on;
                now.wish(Wish::Choose(item));
            }
        }
        menu::on(&answer.response, |ui| {
            verbs::menu(ui, now, &self.chosen());
        });
    }
}

/// How a button says when, and the mark of it.
fn when_words(when: When) -> (&'static str, Option<Mark>) {
    match when {
        When::New => ("Added", Some(Mark::New)),
        When::Changed => ("Changed", Some(Mark::Changed)),
        When::Out => ("Removed", Some(Mark::Gone)),
        When::Earlier => ("Unchanged", None),
        When::Later => ("Added later", Some(Mark::Later)),
        When::Gone => ("Removed earlier", None),
        When::Mine => ("Your changes", None),
    }
}

/// What the column `col` shows of `t`: beside its words the picture they are of. The names have room
/// for one in a list with `icons`.
fn seen<'c>(now: &Now<'_>, t: &Thing, col: &Col, icons: bool) -> Cell<'c> {
    let cell = cell(now, t, col);
    let key = match &col.of {
        Of::Name if icons => Looks::of(now, t),
        Of::Field(f) if is_picture(f) => Looks::of_field(now, t, f),
        _ => return cell,
    };
    match key.and_then(|key| now.icon(key)) {
        Some(icon) => cell.picture(icon),
        None if col.of == Of::Name => cell.picture(Image::default()),
        None => cell,
    }
}

/// What the column `col` says of `t`.
fn cell<'c>(now: &Now<'_>, t: &Thing, col: &Col) -> Cell<'c> {
    let schema = now.schema();
    // The world without the changes, while that is what is shown.
    let picture = now.shown;
    match &col.of {
        Of::Number => return Cell::new(number_of(&t.own).to_owned()).weak().locked(),
        Of::Kind => return Cell::new(draw::kind_word(schema, t.kind)).weak().locked(),
        Of::When => return when_cell(now, t).locked(),
        Of::Name | Of::Field(_) => {}
    }
    let field = col.field(schema, t.kind);
    let Some(field) = field.filter(|f| schema.can_have(t.kind, f)) else {
        let text = match col.of {
            Of::Name => t.title.clone(),
            _ => String::new(),
        };
        return Cell::new(text).locked();
    };
    let shown = match col.of {
        Of::Name => Some(t.title.clone()),
        _ => picture.shown(t, field).map(|w| w.text),
    };
    let mut out = Cell::new(shown.unwrap_or_default()).value(picture.plain(t, field));
    let view = picture.view();
    let name = view.name_id(field);
    let before = t.month.saturating_sub(1);
    if let Some(v) = name.and_then(|n| t.gone(n)) {
        let was = picture.shown_as(t, field, v, before).text;
        let note = format!("Removed in {}", now.month(t.month));
        let out = Cell::new(was).value("").weak();
        let out = out.mark(Mark::Gone).note(note);
        return if t.can_edit() { out } else { out.locked() };
    }
    let story = name.and_then(|name| t.story(picture, name));
    if let Some(s) = story {
        let words = |v: Option<ValueId>, then: usize| {
            v.map_or_else(
                || "none".to_owned(),
                |v| picture.shown_as(t, field, v, then).text,
            )
        };
        let mut note = Vec::new();
        if let Some(was) = s.was {
            out = out.mark(Mark::Changed);
            note.push(format!(
                "Was {} before {}",
                words(was, before),
                now.month(t.month)
            ));
        }
        if let Some((l, then)) = s.until {
            note.push(format!("Becomes {} in {}", words(then, l), now.month(l)));
        }
        if let Some(n) = s.yours {
            out = out.bold();
            let sent = n < picture.work.received();
            let who = if sent {
                "Changed by the author"
            } else {
                "Changed by you"
            };
            note.push(who.to_owned());
        }
        if !note.is_empty() {
            out = out.note(note.join("\n"));
        }
    }
    if t.can_edit() {
        out
    } else {
        out.locked()
    }
}

/// Since when it is so, or when it comes.
fn when_cell<'c>(now: &Now<'_>, t: &Thing) -> Cell<'c> {
    match t.seen {
        Seen::New => Cell::new("").chip(Chip::new("Added").mark(Mark::New)),
        Seen::Changed => Cell::new("").chip(Chip::new("Changed").mark(Mark::Changed)),
        Seen::Removed => Cell::new("").chip(Chip::new("Removed").mark(Mark::Gone)),
        Seen::Earlier(l) => Cell::new(format!("since {}", now.short(usize::from(l)))).weak(),
        Seen::Later(l) => Cell::new(format!("added {}", now.short(usize::from(l)))).weak(),
        Seen::Gone(l) => Cell::new(format!("removed {}", now.short(usize::from(l)))).weak(),
        Seen::Never => Cell::new("").weak(),
    }
}

/// Does what was typed, pasted, filled or emptied.
fn take(now: &Now<'_>, rows: &[ItemId], columns: &[Col], edits: Edits) {
    let mut all: Vec<(ItemId, String, Vec<lyceum_annals::Turn>)> = Vec::new();
    let mut places: HashMap<ItemId, usize> = HashMap::new();
    for e in &edits.cells {
        let Some(t) = rows.get(e.row).and_then(|i| now.look(*i)) else {
            continue;
        };
        let Some(field) = columns[e.column].field(now.schema(), t.kind) else {
            continue;
        };
        let Ok(value) = now.picture.typed(&t, field, &e.text) else {
            continue;
        };
        let Some(turn) = now.picture.turn(&t, field, value) else {
            continue;
        };
        let place = *places.entry(t.item).or_insert_with(|| {
            all.push((t.item, t.own.clone(), Vec::new()));
            all.len() - 1
        });
        all[place].2.push(turn);
    }
    if let Some(r) = edits.refused.first() {
        now.wish(Wish::Warn(format!(
            "{} couldn't be set: {}",
            count(edits.refused.len(), "value"),
            r.why
        )));
    }
    let mut acts: Vec<What> = all
        .into_iter()
        .map(|(_, item, fields)| What::Set { item, fields })
        .collect();
    match acts.len() {
        0 => {}
        1 => now.act(acts.remove(0), false),
        _ => now.act(What::Several(acts), true),
    }
}

/// Whether the question says how things stand to the month.
fn asks_when(ask: &Ask) -> bool {
    ask.terms.iter().any(|t| matches!(t.is, Is::When(_)))
}

impl Found {
    fn of(picture: &Picture, view: &View<'_>, key: Key) -> Self {
        let looked = match &key.among {
            None => key.ask.look(view, key.at),
            Some(a) => key.ask.look_among(view, key.at, &a.items),
        };
        let mine: HashSet<ItemId> = view.draft.items().into_iter().collect();
        let mut all: Vec<(String, ItemId, Seen)> = looked
            .into_par_iter()
            .map(|(item, seen)| {
                let at = seen.stands(key.at).unwrap_or(key.at);
                (picture.words.title(view, item, at), item, seen)
            })
            .collect();
        let own = |i: ItemId| whole(number_of(view.item_name(i)));
        all.par_sort_unstable_by(|a, b| {
            lyceum_annals::value::caseless(&a.0, &b.0)
                .then_with(|| own(a.1).cmp(&own(b.1)))
                .then_with(|| a.1.cmp(&b.1))
        });
        let mut counts = [0; 7];
        let mut here = 0;
        for (_, item, seen) in &all {
            let mine = mine.contains(item);
            for (n, w) in counts.iter_mut().zip(When::ALL) {
                *n += usize::from(When::of(*seen) == Some(w) || (mine && w == When::Mine));
            }
            here += usize::from(matches!(seen, Seen::New | Seen::Changed | Seen::Earlier(_)));
        }
        let slips = key.ask.slips(view, key.at);
        let among = key.among.as_ref().map(|a| &a.items[..]);
        let idle = key.ask.idle(view, key.at, among, all.len());
        let idle = idle.iter().map(|t| t.said(&view.annals.schema)).collect();
        Self {
            key,
            all: all
                .into_iter()
                .map(|(_, i, s)| (i, s, mine.contains(&i)))
                .collect(),
            counts,
            here,
            slips,
            idle,
        }
    }
}

impl Listed {
    fn of(picture: &Picture, key: Key, last: Option<Arc<Found>>) -> Self {
        let view = picture.view();
        let found = last
            .filter(|f| f.key.finds(&key))
            .unwrap_or_else(|| Arc::new(Found::of(picture, &view, key.clone())));
        // Of things that are named every one is shown, also those that come later.
        let whole = key.among.is_some() && !asks_when(&key.ask);
        let mut rows: Vec<(ItemId, Seen)> = found
            .all
            .iter()
            .filter(|(_, seen, mine)| whole || key.ask.when(*seen, *mine))
            .map(|(i, seen, _)| (*i, *seen))
            .collect();
        let sampled = Sample::of(&view, &key, &rows);
        let columns = sampled.columns(picture, &view, &key);
        if let Some((by, down)) = &key.sort {
            if let Some(col) = columns.iter().find(|c| c.key() == by) {
                order(picture, &view, key.at, &mut rows, col, *down);
            }
        }
        for (item, like) in &key.with {
            let place = |i: ItemId| rows.iter().position(|r| r.0 == i);
            if place(*item).is_none() {
                let below = like.and_then(place).map_or(0, |like| like + 1);
                let seen = Timeline::of(&view, *item, key.at).standing(key.at);
                rows.insert(below, (*item, seen));
            }
        }
        Self {
            found,
            rows: rows.into_iter().map(|r| r.0).collect(),
            columns,
            sort: sampled.sort(&view),
            has: sampled.has(&view),
            kinds: sampled.kinds,
        }
    }
}

/// What a thing is put in order by.
#[derive(PartialEq)]
enum Rank {
    Number(f64),
    Text(String),
}

impl Rank {
    fn order(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
            (Self::Number(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Number(_)) => Ordering::Greater,
        }
    }
}

/// Puts `rows` in the order of `col`, those that have nothing there last either way.
fn order(
    picture: &Picture,
    view: &View<'_>,
    at: usize,
    rows: &mut [(ItemId, Seen)],
    col: &Col,
    down: bool,
) {
    #[allow(clippy::cast_precision_loss)] // put in order only
    let rank = |item: ItemId, seen: Seen, state: &mut State| -> Option<Rank> {
        match &col.of {
            Of::Name => None,
            Of::Number => {
                let own = number_of(view.item_name(item));
                Some(whole(own).map_or_else(
                    || Rank::Text(own.to_lowercase()),
                    |n| Rank::Number(n as f64),
                ))
            }
            Of::Kind => Some(Rank::Number(f64::from(view.kind_of(item)))),
            Of::When => {
                let n = match seen {
                    Seen::New => 0,
                    Seen::Changed => 1,
                    Seen::Removed => 2,
                    Seen::Earlier(l) => 100_000 - u32::from(l),
                    Seen::Later(l) => 200_000 + u32::from(l),
                    Seen::Gone(l) => 300_000 + u32::from(l),
                    Seen::Never => 400_000,
                };
                Some(Rank::Number(f64::from(n)))
            }
            Of::Field(f) => {
                let stands = seen.stands(at)?;
                view.fold_item(item, stands, state, &mut |_| {});
                let v = value(view, state, f)?;
                if col.numbers {
                    if let Some(n) = v.number() {
                        return Some(Rank::Number(n));
                    }
                }
                let word = picture.read(view, (view.kind_of(item), state, stands), f, v);
                Some(
                    leading(&word.text)
                        .map_or_else(|| Rank::Text(word.text.to_lowercase()), Rank::Number),
                )
            }
        }
    };
    if col.of == Of::Name {
        if down {
            rows.reverse();
        }
        return;
    }
    let ranks: Vec<Option<Rank>> = rows
        .par_iter()
        .map_init(State::default, |state, (i, s)| rank(*i, *s, state))
        .collect();
    let mut places: Vec<usize> = (0..rows.len()).collect();
    places.par_sort_by(|a, b| match (&ranks[*a], &ranks[*b]) {
        (Some(a), Some(b)) if down => b.order(a),
        (Some(a), Some(b)) => a.order(b),
        (a, b) => a.is_none().cmp(&b.is_none()),
    });
    let sorted: Vec<(ItemId, Seen)> = places.into_iter().map(|p| rows[p]).collect();
    rows.copy_from_slice(&sorted);
}

/// The number `text` begins with, when it is a table's words: `250, trained`.
fn leading(text: &str) -> Option<f64> {
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(text.len());
    text[..end].parse().ok()
}

/// Some of the things of a list, looked at to say what columns it has.
struct Sample {
    all: Vec<(ItemId, usize, State)>,
    kinds: HashSet<u8>,
    /// Each field they have: of which kind, which value, and which of them.
    fields: HashMap<NameId, Vec<(u8, ValueId, usize)>>,
    /// The type of all of them, by its word, when they are of one kind and one type.
    of: Option<String>,
}

impl Sample {
    fn of(view: &View<'_>, key: &Key, rows: &[(ItemId, Seen)]) -> Self {
        let step = rows.len().div_ceil(SAMPLE).max(1);
        let all: Vec<(ItemId, usize, State)> = rows
            .iter()
            .step_by(step)
            .filter_map(|(i, s)| {
                let at = s.stands(key.at)?;
                Some((*i, at, view.state(*i, at)))
            })
            .collect();
        let kinds: HashSet<u8> = all.iter().map(|s| view.kind_of(s.0)).collect();
        let mut fields: HashMap<NameId, Vec<(u8, ValueId, usize)>> = HashMap::new();
        for (i, (item, _, state)) in all.iter().enumerate() {
            for f in &state.fields {
                let of = (view.kind_of(*item), f.value, i);
                fields.entry(f.name).or_default().push(of);
            }
        }
        let of = kinds.iter().next().filter(|_| kinds.len() == 1);
        let of = of.and_then(|kind| {
            let schema = &view.annals.schema;
            let Some(Type::Name(named)) = schema.type_of(*kind, "type", &[]) else {
                return None;
            };
            let said = fields.get(&view.name_id("type")?)?;
            let first = said.first()?.1;
            let one = said.len() == all.len() && said.iter().all(|s| view.same(s.1, first));
            let words = schema.meaning.named(named).filter(|_| one)?;
            let v = view.value(first);
            Some(words.word(v.int().or_else(|| words.value(v.str()?))?))
        });
        Self {
            all,
            kinds,
            fields,
            of,
        }
    }

    /// The one kind of the things.
    fn kind(&self) -> Option<u8> {
        self.kinds
            .iter()
            .next()
            .copied()
            .filter(|_| self.kinds.len() == 1)
    }

    fn sort(&self, view: &View<'_>) -> Option<String> {
        Some(taste::sort(
            &view.annals.schema,
            self.kind()?,
            self.of.as_deref(),
        ))
    }

    /// How many of a hundred of them have each field, those most have first.
    fn has(&self, view: &View<'_>) -> Vec<(String, usize)> {
        let schema = &view.annals.schema;
        let Some(kind) = self.kind() else {
            return Vec::new();
        };
        let mut out: Vec<(String, usize)> = (self.fields.iter())
            .map(|(n, of)| (view.name(*n).to_owned(), of.len()))
            .filter(|(n, _)| !schema.is_stamp(kind, n) && schema.names_by(kind) != Some(n))
            .collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for h in &mut out {
            h.1 = (h.1 * 100).div_ceil(self.all.len().max(1));
        }
        out
    }

    /// The columns: what a thing is, what is asked of it, and what tells the things apart.
    fn columns(&self, picture: &Picture, view: &View<'_>, key: &Key) -> Vec<Col> {
        let schema = &view.annals.schema;
        let mut out = vec![
            Col::own(Of::Name, "Name", 230.0),
            Col::own(Of::Number, "ID", 74.0),
        ];
        if self.kinds.len() > 1 {
            out.push(Col::own(Of::Kind, "Kind", 90.0));
        }
        out.push(Col::own(Of::When, "Status", 112.0));
        // What is asked of comes first, and what the things are shown for.
        let mut shown: Vec<NameId> = Vec::new();
        for f in key.ask.fields() {
            let all: Vec<NameId> = Fields::called(view, f).names().collect();
            // Of a name many fields have, those the things here have.
            let has = |n: &NameId| self.fields.contains_key(n);
            let some: Vec<NameId> = all.iter().copied().filter(has).collect();
            shown.extend(if some.is_empty() { all } else { some });
        }
        let about = key.among.iter().flat_map(|a| &a.fields);
        shown.extend(about.filter_map(|f| view.name_id(f)));
        if let Some((kind, sort)) = self.kind().zip(self.sort(view)) {
            let own = schema.names_by(kind);
            if let Some(chosen) = key.taste.columns(&sort) {
                // The person's own, and nothing beside it.
                shown.extend(chosen.iter().filter_map(|f| view.name_id(f)));
                let last = shown.len();
                return self.laid(picture, view, out, shown, own, last);
            }
            let first = taste::first(&schema.kinds[usize::from(kind)].name, self.of.as_deref());
            let first = first.iter().filter_map(|f| schema.field_of(kind, f));
            let first = first.filter_map(|f| view.name_id(&f));
            shown.extend(first.filter(|n| self.fields.contains_key(n)));
            let last = shown.len().max(CHOSEN);
            shown.extend(self.telling(view));
            return self.laid(picture, view, out, shown, own, last);
        }
        let last = shown.len().max(CHOSEN);
        shown.extend(self.telling(view));
        self.laid(picture, view, out, shown, None, last)
    }

    /// The columns `out` and those of the fields `shown`, each once, `most` of them at most, and
    /// none for the name the things have already.
    fn laid(
        &self,
        picture: &Picture,
        view: &View<'_>,
        mut out: Vec<Col>,
        shown: Vec<NameId>,
        own: Option<&str>,
        most: usize,
    ) -> Vec<Col> {
        let mut had = HashSet::new();
        let mut new = shown.into_iter().filter(|n| had.insert(*n));
        let mut new = std::iter::from_fn(|| new.find(|n| own != Some(view.name(*n))));
        for n in new.by_ref().take(most) {
            let of = self.fields.get(&n).map_or(&[][..], Vec::as_slice);
            out.push(col(picture, view, view.name(n), of, &self.all));
        }
        out
    }

    /// The fields that tell the things apart, the best first.
    fn telling(&self, view: &View<'_>) -> Vec<NameId> {
        let schema = &view.annals.schema;
        let mut best: Vec<(f64, NameId)> = (self.fields.iter())
            .filter_map(|(n, of)| Some((worth(schema, view.name(*n), of, self.all.len())?, *n)))
            .collect();
        best.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        best.into_iter().map(|b| b.1).collect()
    }
}

/// How much a field tells of the things that have it, by some of them; `None` when it is nothing
/// to show by itself.
fn worth(schema: &Schema, name: &str, of: &[(u8, ValueId, usize)], sample: usize) -> Option<f64> {
    let kind = of.first()?.0;
    if !taste::tells(schema, kind, name) {
        return None;
    }
    let mut values: HashMap<ValueId, usize> = HashMap::new();
    for (_, v, _) in of {
        *values.entry(*v).or_default() += 1;
    }
    #[allow(clippy::cast_precision_loss)] // a few hundred
    let (has, all, most) = (
        of.len() as f64,
        sample as f64,
        values.values().copied().max().unwrap_or(0) as f64,
    );
    if values.len() < 2 || has < 0.3 * all {
        return None;
    }
    // One that is nearly always the same tells little.
    let apart = 1.0 - most / has;
    let word = schema.values_called(name).is_empty();
    Some(has / all * (0.2 + 0.8 * apart) + if word { 0.0 } else { 0.25 })
}

/// The column of the field `name`, as wide as its values among `sample` want.
fn col(
    picture: &Picture,
    view: &View<'_>,
    name: &str,
    of: &[(u8, ValueId, usize)],
    sample: &[(ItemId, usize, State)],
) -> Col {
    let schema = &view.annals.schema;
    let numbers = of.first().is_some_and(|o| schema.is_amount(o.0, name));
    let longest = of.iter().take(64).map(|(k, v, i)| {
        let (_, at, state) = &sample[*i];
        let word = picture.read(view, (*k, state, *at), name, view.value(*v));
        word.text.chars().count()
    });
    let title = schema.word_among(of.iter().map(|o| o.0), name);
    let wide = longest.max().unwrap_or(0).max(title.chars().count() + 2);
    #[allow(clippy::cast_precision_loss)] // letters of a word
    let width = (wide.min(28) as f32).mul_add(7.0, 16.0).max(58.0);
    Col {
        of: Of::Field(name.to_owned()),
        title,
        numbers,
        width,
    }
}
