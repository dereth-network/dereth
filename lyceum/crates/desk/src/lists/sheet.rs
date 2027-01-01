//! A list inside a thing as a sheet: an entry a row and a part a column, typed, filled, copied and
//! pasted as things are in theirs. Its order is the list's own.

use std::cell::OnceCell;
use std::collections::BTreeMap;

use egui::{Button, Event, OutputCommand, Ui};
use lyceum_annals::amend::At;
use lyceum_annals::odds::Chance;
use lyceum_annals::tell::count;
use lyceum_annals::typing::{Row, Sort};
use lyceum_annals::{Entries, Read, Type, Val};
use lyceum_widgets::table::{Cell, Column, Edit as Typed, Edits, Rows, Table, TableState};
use lyceum_widgets::{menu, Mark, Offer};

use super::edit::{self, Edit, Hand, Set};
use super::lay::{lay, Laid, Much, Told};
use super::odds;
use super::parts::{kept, table, whole};
use super::{entries_of, hints};
use crate::draw::{self, capital};
use crate::offers::of_spot;
use crate::panel::{Now, Wish};
use crate::thing::{number_of, value, Thing};

/// So many of the first entries say how wide a column is.
const SAMPLE: usize = 64;
/// A list of so many entries has its own ways, whatever others have.
const OWN: usize = 8;
/// So many entries that were taken out are offered to be put back one by one.
const GONE: usize = 24;

/// A list whose entries have no lists in them, and where a person is in it.
#[derive(Debug, Default)]
pub(crate) struct Sheet {
    state: TableState,
    grid: Option<Grid>,
    hand: Hand,
    /// Whether the table was drawn, and whether it had the keyboard then.
    was: Option<bool>,
}

/// The list as it reads: worked out when it reads otherwise, a cell when it comes into view.
#[derive(Debug)]
struct Grid {
    laid: Laid,
    hint: String,
    rows: Vec<Entry>,
    /// The parts, by their names, that the columns show.
    parts: Vec<String>,
    columns: Vec<Column<'static>>,
    cells: Vec<OnceCell<Cell<'static>>>,
}

/// A row.
#[derive(Debug)]
struct Entry {
    /// Its place among what is told of the list.
    told: usize,
    is: toml::Value,
    /// Its parts, by their names also where it is written as one alone.
    parts: toml::Table,
    /// What these were.
    was: Option<toml::Table>,
}

impl Sheet {
    /// How many entries it has.
    pub fn len(&self) -> usize {
        self.grid.as_ref().map_or(0, |g| g.rows.len())
    }

    /// Goes to the entry `entry`.
    pub fn go_to(&mut self, entry: usize) {
        self.hand.go_to(entry);
    }

    /// Reads the list again when it may read otherwise.
    pub fn read(&mut self, now: &Now<'_>, thing: &Thing, field: &str) {
        let key = (thing.item, now.picture.revision, now.at);
        if self.grid.as_ref().is_some_and(|g| g.laid.key == key) {
            return;
        }
        let laid = lay(now, thing, field, Much::Whole);
        self.grid = Some(Grid::of(now, thing, laid, self.grid.take()));
    }

    /// Draws the list in the field `field` of `thing` in all the room there is.
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>, thing: &Thing, field: &str) {
        self.read(now, thing, field);
        if let Some(then) = self.hand.done(now) {
            // Whoever typed in a cell is where the table brought them.
            match (then.at.first(), then.at.last()) {
                (Some(at), _) if then.comes() => self.state.go_to_row(at.entry),
                (Some(a), Some(b)) if !then.typed => self.state.choose_rows(a.entry, b.entry),
                _ => {}
            }
        }
        let pasted = self.pasted(ui, now, thing);
        self.hand.did(pasted, false);
        let Some(grid) = &self.grid else { return };

        let view = now.view();
        let of = |f: &str| value(&view, &thing.state, f);
        let entries = Entries::new(&view, &now.picture.words, thing.month, &grid.laid.of);
        let near = entries_of(of(field), &At::whole(0));
        let marks = |row: usize| grid.told(row).and_then(|t| t.0);
        let mine = |row: usize| grid.told(row).is_some_and(|t| t.1);
        let check = |row: usize, column: usize, text: &str| {
            let part = &grid.parts[column];
            match grid.rows.get(row) {
                Some(_) if part == odds::CHANCE => grid.can_be(row, text),
                Some(e) => entries.value(&e.parts, part, text, &of).map(drop),
                None => {
                    let made = grid.begun(&entries, &near, row, &[(part, text)], &of);
                    made.map(drop)
                }
            }
        };
        let offers = |row: usize, column: usize, text: &str| {
            if grid.is_drawn(column) {
                return Vec::<Offer>::new();
            }
            let start = || entries.start(None, &near);
            let parts = grid.rows.get(row).map_or_else(start, |e| e.parts.clone());
            let kept = kept(&parts);
            table(&kept).map_or_else(Vec::new, |t| {
                of_spot(now, thing, entries.spot(t, &grid.parts[column]), text)
            })
        };
        let mut sheet = Table::new(("sheet", field), &grid.columns, grid.rows.len())
            .stuck(1)
            .marks(&marks)
            .washed(&mine)
            .check(&check)
            .offers(&offers)
            .busy(now.is_busy())
            .empty("This list is empty.");
        if thing.can_edit() {
            sheet = sheet.grows(&grid.hint);
        }
        let copies = ui.output(|o| o.commands.len());
        let answer = sheet.show(ui, &mut self.state, |row, column| {
            let i = row * grid.columns.len() + column;
            let cell = || grid.cell(now, thing, &entries, &of, (row, column));
            grid.cells[i].get_or_init(cell).clone()
        });
        now.hands.first_typed(answer.response.id);
        self.was = Some(answer.response.has_focus());

        let copied = ui.output(|o| match o.commands.get(copies..)?.first()? {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        });
        if let Some(text) = copied {
            let whole = self.state.whole_rows();
            let whole = whole.into_iter().filter_map(|n| grid.rows.get(n));
            let whole: Vec<toml::Value> = whole.map(|e| e.is.clone()).collect();
            if !whole.is_empty() {
                edit::remember(ui.ctx(), text, whole);
            }
        }
        if let Some(item) = answer.opened.and_then(|n| grid.about(n)) {
            now.wish(Wish::Choose(item));
        }
        let mut did = Vec::new();
        if let Some(edits) = answer.edits {
            let edits = grid.typed(now, &entries, &near, edits, &of);
            self.hand.did(edits, true);
        }
        if let Some(rows) = answer.rows {
            did.extend(grid.does(rows));
        }
        let state = &self.state;
        menu::on(&answer.response, |ui| {
            did.extend(grid.menu(ui, now, thing, state));
        });
        self.hand.did(did, false);
        self.hand.act(now, thing, field);
    }

    /// What was taken out, as a word that opens a menu to put it back with.
    pub fn gone(&mut self, ui: &mut Ui, thing: &Thing) {
        let Some(grid) = &self.grid else { return };
        let gone = grid.laid.rows.iter().zip(&grid.laid.lines);
        let gone = gone.filter_map(|(told, line)| match told {
            Told::Gone { at, entry } => Some((at, entry, line)),
            _ => None,
        });
        let gone: Vec<_> = gone.collect();
        if gone.is_empty() {
            return;
        }
        let words = format!("{} removed", gone.len());
        let button = draw::link(ui, &words);
        let mut back = Vec::new();
        menu::under(&button, |ui| {
            let put = |at: &At, entry: &toml::Value| Edit::Put(at.clone(), vec![entry.clone()]);
            for (at, entry, line) in gone.iter().take(GONE) {
                let words = format!("Restore {}", line.name());
                if ui
                    .add_enabled(thing.can_edit(), Button::new(words))
                    .clicked()
                {
                    back.push(put(at, entry));
                }
            }
            if gone.len() > 1 {
                ui.separator();
                let all = Button::new("Restore All");
                if ui.add_enabled(thing.can_edit(), all).clicked() {
                    // The later ones first: the places of the others hold.
                    back.extend(gone.iter().rev().map(|(at, entry, _)| put(at, entry)));
                }
            }
        });
        self.hand.did(back, false);
    }

    /// Takes whole entries that are pasted from this frame: they are put in after the row the
    /// person is in, where values of a spreadsheet would go into its cells.
    fn pasted(&self, ui: &Ui, now: &Now<'_>, thing: &Thing) -> Option<Edit> {
        let grid = self.grid.as_ref()?;
        if self.was != Some(true) || self.state.is_typing() || !thing.can_edit() {
            return None;
        }
        let text = ui.input(|i| {
            let all = i.events.iter();
            all.filter_map(|e| match e {
                Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
            .next()
        })?;
        let all = edit::copied(ui.ctx(), &text)?;
        ui.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Paste(_))));
        match edit::fits(now.schema(), &grid.laid.of, all) {
            Ok(all) => {
                let after = self.state.cursor().0 + 1;
                Some(Edit::Put(At::whole(after.min(grid.rows.len())), all))
            }
            Err(why) => {
                now.wish(Wish::Warn(capital(&why)));
                None
            }
        }
    }
}

impl Grid {
    /// `last` is the one before it, whose columns stay as wide as they were.
    fn of(now: &Now<'_>, thing: &Thing, laid: Laid, last: Option<Self>) -> Self {
        let view = now.view();
        let of = |f: &str| value(&view, &thing.state, f);
        let list_of = laid.of.clone();
        let entries = Entries::new(&view, &now.picture.words, thing.month, &list_of);
        let one = entries.one();
        let list = entries_of(of(&laid.of.field), &At::whole(0));
        let told = laid.rows.iter().enumerate();
        let rows = told.filter_map(|(i, t)| match t {
            Told::Here { at, was, .. } => {
                let is = list.get(at.entry)?.to_toml();
                Some(Entry {
                    told: i,
                    parts: whole(&is, one),
                    was: was.as_ref().map(|w| whole(w, one)),
                    is,
                })
            }
            _ => None,
        });
        let rows: Vec<Entry> = rows.collect();
        let mut out = Self {
            hint: match &last {
                Some(l) => l.hint.clone(),
                None => hints(now, thing, &laid).0,
            },
            laid,
            rows,
            parts: Vec::new(),
            columns: Vec::new(),
            cells: Vec::new(),
        };
        out.lay(now, &entries, &of, last.as_ref());
        out
    }

    /// Chooses the columns: what an entry is about first, what sort it is of, and its other parts,
    /// those aside that no entry here says anything with and that are rare elsewhere, or here.
    fn lay<'v, R: Read>(
        &mut self,
        now: &Now<'_>,
        entries: &Entries<'_, R>,
        of: Row<'_, 'v>,
        last: Option<&Self>,
    ) {
        let (view, habit) = (now.view(), entries.habit());
        let mut every = entries.every();
        if let [sort, main, ..] = &mut every[..] {
            let is_main = habit.of(None).main.first() == Some(&main.name);
            if is_main && !habit.first && habit.sort.as_ref() == Some(&sort.name) {
                std::mem::swap(sort, main);
            }
        }
        let own: Vec<Vec<u8>> = self.rows.iter().map(|e| kept(&e.parts)).collect();
        let own: Vec<_> = own.iter().filter_map(|k| table(k)).collect();
        // Read beside these, which live no longer than this.
        let of = |f: &str| of(f);
        let none = kept(&toml::Table::new());
        let none = table(&none);
        let types = self.laid.of.parts(now.schema()).unwrap_or_default();
        let odds = self.laid.odds.clone();
        let odds = odds.as_ref();
        let says = odds.is_some_and(|o| self.rows.iter().all(|e| o.0.says(&e.is)));
        for p in every {
            let of_part = types.iter().find(|t| t.0 == p.name).map(|t| t.1);
            let spot = none.map(|t| entries.spot(t, &p.name));
            let sort = spot.map(|s| now.picture.words.sort(&view, s, &of));
            let numbers = matches!(of_part, Some(Type::Whole | Type::Real))
                && matches!(sort, Some(Sort::Value));
            let before = last.and_then(|l| {
                let i = l.parts.iter().position(|n| *n == p.name)?;
                Some(l.columns[i].clone())
            });
            let mut column = before.unwrap_or_else(|| {
                let texts = own.iter().take(SAMPLE).filter_map(|t| {
                    let text = entries.shown(*t, &p.name, t.get(&p.name)?, &of).text;
                    Some(text.chars().count())
                });
                let title = p.word.chars().count() + 2;
                // What is typed next can be longer than what is there.
                let (least, most) = if self.parts.is_empty() {
                    (32, 44)
                } else {
                    (0, 28)
                };
                let wide = texts.max().unwrap_or(0).max(title).clamp(least, most);
                #[allow(clippy::cast_precision_loss)] // letters of a word
                let width = (wide as f32).mul_add(7.0, 16.0).max(58.0);
                let column = Column::new(p.name.clone(), p.word.clone());
                let column = column.width(width).hint(p.name.clone()).unsorted();
                if numbers {
                    column.numbers()
                } else {
                    column
                }
            });
            let is_said = || own.iter().any(|t| entries.is_said(*t, &p.name));
            let is_there = || own.iter().any(|t| t.get(&p.name).is_some());
            let with = odds.is_some_and(|o| o.0.with.contains(&p.name));
            let usual = with || (p.shown && (own.len() < OWN || is_there()));
            let about = self.parts.is_empty() || habit.of(None).main.contains(&p.name);
            // What says how likely an entry is stands there in percent.
            let drawn = odds.is_some_and(|o| o.0.part == p.name);
            if (drawn && says) || (!usual && !about && !is_said()) {
                column = column.aside();
            }
            self.parts.push(p.name);
            self.columns.push(column);
        }
        self.lay_drawn();
        let cells = self.rows.len() * self.columns.len();
        self.cells = std::iter::repeat_with(OnceCell::new).take(cells).collect();
    }

    /// Puts how likely an entry is behind what it is about, with the set it is drawn in, and after
    /// these the parts that are read with it.
    fn lay_drawn(&mut self) {
        let Some((odds, draws)) = &self.laid.odds else {
            return;
        };
        let mut at = 1.min(self.parts.len());
        let mut put = |parts: &mut Vec<String>, columns: &mut Vec<_>, part, column| {
            parts.insert(at, part);
            columns.insert(at, column);
            at += 1;
        };
        let hint = match odds.has_always() {
            true => "How likely this row is, in percent. Type a percentage, or Always.",
            false => "How likely this row is, in percent. Type a percentage.",
        };
        let chance = Column::new(odds::CHANCE, "Chance").width(76.0).numbers();
        let mut chance = chance.hint(hint).unsorted();
        // A list with nothing left to chance has nothing to say of it.
        if odds.has_sets() && !self.rows.iter().any(|e| odds.says(&e.is)) {
            chance = chance.aside();
        }
        put(
            &mut self.parts,
            &mut self.columns,
            odds::CHANCE.to_owned(),
            chance,
        );
        if draws.entries.iter().any(|d| d.set.is_some()) {
            let hint = match odds.has_sets() {
                true => {
                    "Each set gives at most one of its rows. If the rows add up to less than \
                     100%, the rest is the chance of nothing."
                }
                false => "All sets are rolled together. The stored totals start again at each set.",
            };
            let set = Column::new(odds::SET, "Set").width(118.0).hint(hint);
            let set = set.unsorted();
            put(
                &mut self.parts,
                &mut self.columns,
                odds::SET.to_owned(),
                set,
            );
        }
        for part in &odds.with {
            if let Some(i) = self.parts.iter().position(|p| p == part) {
                let (part, column) = (self.parts.remove(i), self.columns.remove(i));
                put(&mut self.parts, &mut self.columns, part, column);
            }
        }
    }

    /// Whether the column `column` is no part of an entry, but how it is drawn.
    fn is_drawn(&self, column: usize) -> bool {
        matches!(self.parts[column].as_str(), odds::CHANCE | odds::SET)
    }

    /// Whether the row `row` can be as likely as `text` says.
    fn can_be(&self, row: usize, text: &str) -> Result<(), String> {
        let chance = Chance::read(text)?;
        let mut all: Vec<toml::Value> = self.rows.iter().map(|e| e.is.clone()).collect();
        match &self.laid.odds {
            Some((odds, _)) => odds.set(&mut all, row, chance),
            None => Ok(()),
        }
    }

    /// How likely the row `row` was before, when that was another.
    fn was_likely(&self, row: usize) -> Option<Chance> {
        let e = self.rows.get(row)?;
        let was = match self.laid.rows.get(e.told)? {
            Told::Here { was: Some(was), .. } => was,
            _ => &e.is,
        };
        self.laid.was_likely(row, was)
    }

    /// How the row `row` is drawn.
    fn drawn(&self, row: usize, column: usize) -> Cell<'static> {
        let draws = self.laid.odds.as_ref().map(|o| &o.1);
        let own = draws.and_then(|d| Some((d, d.entries.get(row)?)));
        let Some((draws, own)) = own else {
            return Cell::new("").locked();
        };
        if self.parts[column] == odds::SET {
            return Cell::new(odds::set_said(draws, row)).locked();
        }
        let said = own.chance.map_or_else(String::new, |c| c.to_string());
        let mut cell = Cell::new(said.clone()).value(said);
        if let Some(was) = self.was_likely(row) {
            cell = cell.mark(Mark::Changed).note(format!("Was {was}"));
        }
        match (own.nothing, own.chance) {
            (_, None) | (true, _) => cell.locked(),
            (_, Some(Chance::Always)) => cell.weak(),
            _ => cell,
        }
    }

    /// What the row `row` is in the month, and whether the person made it so.
    fn told(&self, row: usize) -> Option<(Option<Mark>, bool)> {
        match self.laid.rows.get(self.rows.get(row)?.told)? {
            Told::Here { mark, yours, .. } => Some((*mark, *yours)),
            _ => None,
        }
    }

    /// The thing the row `row` is about.
    fn about(&self, row: usize) -> Option<lyceum_annals::ItemId> {
        match self.laid.rows.get(self.rows.get(row)?.told)? {
            Told::Here { item, .. } => *item,
            _ => None,
        }
    }

    fn cell<'v, R: Read>(
        &self,
        now: &Now<'_>,
        thing: &Thing,
        entries: &Entries<'_, R>,
        of: Row<'_, 'v>,
        (row, column): (usize, usize),
    ) -> Cell<'static> {
        let (entry, part) = (&self.rows[row], self.parts[column].as_str());
        if self.is_drawn(column) {
            let cell = self.drawn(row, column);
            return if thing.can_edit() {
                cell
            } else {
                cell.locked()
            };
        }
        let own = kept(&entry.parts);
        let Some(t) = table(&own) else {
            return Cell::new("").locked();
        };
        // Read beside the entry, which lives no longer than this.
        let of = |f: &str| of(f);
        let v = t.get(part);
        let mut out = match v {
            Some(v) => {
                let (view, words) = (now.view(), &now.picture.words);
                let said = entries.shown(t, part, v, &of);
                let plain = match said.item {
                    // A thing is copied by its name too, for whoever reads it elsewhere.
                    Some(i) => format!("{} ({})", said.text, number_of(view.item_name(i))),
                    None => words.plain(&view, entries.spot(t, part), v, &of),
                };
                Cell::new(said.text).value(plain)
            }
            None => {
                // An entry that doesn't say its sort is of one all the same.
                let habit = entries.habit();
                let is_sort = habit.sort.as_deref() == Some(part);
                let sort = habit.unsaid.as_deref().filter(|_| is_sort).map(Val::read);
                let sort = sort.map(|v| entries.shown(t, part, v, &of).text);
                let nothing = (self.laid.drawn(&At::whole(row))).is_some_and(|d| d.1.nothing);
                let main = habit.of(None).main.first().map(String::as_str) == Some(part);
                let nothing = (nothing && main).then(|| "Nothing".to_owned());
                Cell::new(sort.or(nothing).unwrap_or_default())
                    .value("")
                    .weak()
            }
        };
        if let Some(was) = &entry.was {
            let was = kept(was);
            let before = table(&was).and_then(|w| Some((w, w.get(part)?)));
            let same = match (&before, v) {
                (Some((_, a)), Some(b)) => a.same(b),
                (a, b) => a.is_none() && b.is_none(),
            };
            if !same {
                let was = before.map_or_else(
                    || "none".to_owned(),
                    |(w, v)| entries.shown(w, part, v, &of).text,
                );
                out = out.mark(Mark::Changed).note(format!("Was {was}"));
            }
        }
        if thing.can_edit() {
            out
        } else {
            out.locked()
        }
    }

    /// A new entry, for the row `row`, that begins with the parts `said`.
    ///
    /// It has to say what it is about: one about nothing isn't begun.
    fn begun<'v, R: Read>(
        &self,
        entries: &Entries<'_, R>,
        near: &[Val<'v>],
        row: usize,
        said: &[(&str, &str)],
        of: Row<'_, 'v>,
    ) -> Result<toml::Value, String> {
        let habit = entries.habit();
        let main = habit.of(None).main.first();
        let first = habit.sort.as_ref().filter(|_| habit.first).or(main);
        let is_said = |f: &&String| said.iter().any(|s| s.0 == **f && !s.1.trim().is_empty());
        if let Some(first) = first.filter(|f| !is_said(f)) {
            let column = self.parts.iter().position(|p| p == first);
            let title = column.map_or(first.as_str(), |i| self.columns[i].title());
            return Err(format!(
                "a new row must start with its {}",
                title.to_lowercase()
            ));
        }
        entries.made_of(said, near, row, of)
    }

    /// What was typed, pasted, filled or emptied, as it is done to the list.
    fn typed<'v, R: Read>(
        &self,
        now: &Now<'_>,
        entries: &Entries<'_, R>,
        near: &[Val<'v>],
        edits: Edits,
        of: Row<'_, 'v>,
    ) -> Vec<Edit> {
        // What a value may be can be up to another of its row that comes with it, so those that
        // found no place are tried again, each when the ones before it are in.
        let mut rows: BTreeMap<usize, Vec<Typed>> = BTreeMap::new();
        let mut wrong: Vec<String> = Vec::new();
        let again = edits.refused.into_iter().filter_map(|r| {
            let is = r.edit.column < self.parts.len();
            if !is {
                wrong.push(r.why);
            }
            is.then_some(r.edit)
        });
        for e in edits.cells.into_iter().chain(again) {
            rows.entry(e.row).or_default().push(e);
        }
        let habit = entries.habit();
        let main = &habit.of(None).main;
        let first = |e: &Typed| {
            let part = &self.parts[e.column];
            let about = main.iter().position(|m| m == part);
            match about {
                _ if habit.sort.as_ref() == Some(part) => 0,
                Some(n) => 1 + n,
                None => 1 + main.len() + e.column,
            }
        };
        let (mut out, mut new, mut likely) = (Vec::new(), Vec::new(), Vec::new());
        for (row, mut said) in rows {
            said.sort_by_key(first);
            let part = |e: &Typed| self.parts[e.column].clone();
            let old = self.rows.get(row);
            let mut parts = old.map(|e| e.parts.clone()).unwrap_or_default();
            if old.is_none() {
                let begins: Vec<Typed> = said.extract_if(.., |e| first(e) <= main.len()).collect();
                let begins: Vec<(&str, &str)> = begins
                    .iter()
                    .map(|e| (self.parts[e.column].as_str(), e.text.as_str()))
                    .collect();
                match self.begun(entries, near, row, &begins, of) {
                    Ok(e) => {
                        parts = whole(&e, entries.one());
                        new.push(e);
                    }
                    Err(why) => {
                        wrong.push(why);
                        continue;
                    }
                }
            }
            let mut set: Vec<Set> = Vec::new();
            let mut chance = None;
            for e in &said {
                if self.is_drawn(e.column) {
                    match Chance::read(&e.text) {
                        _ if self.parts[e.column] == odds::SET => {}
                        Ok(c) => chance = Some(c),
                        Err(why) => wrong.push(why),
                    }
                    continue;
                }
                match entries.value(&parts, &part(e), &e.text, of) {
                    Ok(v) => {
                        match v.clone() {
                            Some(v) => drop(parts.insert(part(e), v)),
                            None => drop(parts.remove(&part(e))),
                        }
                        set.push((part(e), v));
                    }
                    Err(why) => wrong.push(why),
                }
            }
            match (old, new.last_mut()) {
                (Some(old), _) if !set.is_empty() || chance.is_some() => out.push(Edit::Set {
                    at: At::whole(row),
                    entry: old.is.clone(),
                    parts: set,
                    chance,
                }),
                (None, Some(e)) => {
                    if !set.is_empty() {
                        *e = toml::Value::Table(parts);
                    }
                    if let Some(chance) = chance {
                        let at = At::whole(self.rows.len() + new.len() - 1);
                        likely.push((at, new.len() - 1, chance));
                    }
                }
                _ => {}
            }
        }
        if !new.is_empty() {
            let of = |n: usize| new[n].clone();
            let likely: Vec<Edit> = (likely.into_iter())
                .map(|(at, n, chance)| Edit::Set {
                    at,
                    entry: of(n),
                    parts: Vec::new(),
                    chance: Some(chance),
                })
                .collect();
            out.push(Edit::Put(At::whole(self.rows.len()), new));
            out.extend(likely);
        }
        if let Some(why) = wrong.first() {
            let values = count(wrong.len(), "value");
            now.wish(Wish::Warn(format!("{values} couldn't be set: {why}")));
        }
        out
    }

    /// What was done to whole rows.
    fn does(&self, rows: Rows) -> Option<Edit> {
        let at = |rows: Vec<usize>| -> Vec<At> { rows.into_iter().map(At::whole).collect() };
        Some(match rows {
            Rows::Take(rows) => Edit::Take(at(rows)),
            Rows::Move(rows, down) => Edit::Move(at(rows), down),
            Rows::Again(rows) => {
                let after = rows.last()? + 1;
                let all = rows
                    .iter()
                    .filter_map(|n| Some(self.rows.get(*n)?.is.clone()));
                Edit::Put(At::whole(after), all.collect())
            }
        })
    }

    /// The menu of the chosen rows.
    fn menu(&self, ui: &mut Ui, now: &Now<'_>, thing: &Thing, state: &TableState) -> Vec<Edit> {
        let runs = state.chosen_rows().into_iter();
        let rows = runs.flat_map(|(first, last)| first..=last);
        let rows: Vec<usize> = rows.filter(|n| *n < self.rows.len()).collect();
        let mut out = Vec::new();
        let Some(first) = rows.first() else {
            ui.weak("Type here to add a row");
            return out;
        };
        let item = self.about(*first).filter(|_| rows.len() == 1);
        if let Some(other) = item.and_then(|i| now.look(i)) {
            if ui.button(format!("Go to {}", other.title)).clicked() {
                now.wish(Wish::Choose(other.item));
            }
            ui.separator();
        }
        if !thing.can_edit() {
            return out;
        }
        let line = |ui: &mut Ui, words: &str, keys: &str| {
            let line = Button::new(words);
            let line = match keys {
                "" => line,
                _ => line.shortcut_text(keys),
            };
            ui.add(line).clicked()
        };
        if line(ui, "Duplicate", "Ctrl+D") {
            out.extend(self.does(Rows::Again(rows.clone())));
        }
        if line(ui, "Move Up", "Alt+Up") {
            out.extend(self.does(Rows::Move(rows.clone(), false)));
        }
        if line(ui, "Move Down", "Alt+Down") {
            out.extend(self.does(Rows::Move(rows.clone(), true)));
        }
        ui.separator();
        let back = rows.iter().filter_map(|n| self.back(*n));
        let back: Vec<Edit> = back.collect();
        if !back.is_empty() && line(ui, "Revert", "") {
            out.extend(back);
        }
        if line(ui, "Remove", "") {
            out.extend(self.does(Rows::Take(rows)));
        }
        out
    }

    /// Has the entry `row` read as it did before it was changed.
    fn back(&self, row: usize) -> Option<Edit> {
        let e = self.rows.get(row)?;
        let was = e.was.as_ref()?;
        let gone = e.parts.keys().filter(|name| !was.contains_key(*name));
        let gone = gone.map(|name| (name.clone(), None));
        let had = was.iter().filter(|(name, v)| e.parts.get(*name) != Some(v));
        let had = had.map(|(name, v)| (name.clone(), Some(v.clone())));
        Some(Edit::Set {
            at: At::whole(row),
            entry: e.is.clone(),
            parts: had.chain(gone).collect(),
            chance: None,
        })
    }
}
