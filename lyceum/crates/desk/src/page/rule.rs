//! Many things changed at once: a question that finds them, a line for each thing done to them,
//! and what would come of it, looked at before it is done.

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::{Key, Modifiers, Rect, Ui};
use lyceum_annals::tell::count;
use lyceum_annals::value::encode;
use lyceum_annals::words::Spot;
use lyceum_annals::{Ask, Deed, Fate, ItemId, Lines, Read, Rule, Turn, Val, What};
use lyceum_widgets::lines::Lines as LinesBox;
use lyceum_widgets::question::{Question, QuestionState};
use lyceum_widgets::table::{Cell, Column, Table, TableState};
use lyceum_widgets::theme::{self, Look, PAD, ROW};
use lyceum_widgets::{menu, Mark};
use rayon::prelude::*;

use super::{Among, Page};
use crate::doer::{Order, Picture};
use crate::draw;
use crate::job::Slot;
use crate::offers::{made, of_line, of_question};
use crate::panel::{Now, Wish};
use crate::thing::{number_of, value, Thing};
use crate::verbs;

/// How long a value is in a table of what becomes what.
const LETTERS: usize = 60;
/// How many things are looked at to see how wide a table's columns are.
const LOOKED: usize = 200;
/// The room for the names of the question and the lines.
const NAMES: f32 = 96.0;
/// What is read where no line is written yet.
const LINES: &str = "Weapon Skill: Axe, Mace -> Light Weapons; Sword -> Heavy Weapons\n\
                     Damage × 1.1, at most 90\n\
                     remove Icon";

/// Many things changed at once, as a person writes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Many {
    /// The question that finds them ([`lyceum_annals::ask`]).
    pub of: String,
    /// What is done to each, a line for each thing ([`lyceum_annals::lines`]).
    pub lines: String,
    /// The things the question is asked of, by name, and what they are together; else all.
    pub only: Option<Arc<(String, BTreeSet<String>)>>,
    /// The things that are left alone, by name.
    pub but: BTreeSet<String>,
    /// The number of the change of the person's it is, when it is done already.
    pub act: Option<usize>,
}

impl Many {
    /// The change with the number `n` of the person's, when that is a rule.
    #[must_use]
    pub fn of_act(picture: &Picture, n: usize) -> Option<Self> {
        let act = picture.work.act(n)?;
        let What::Rule(rule) = &act.what else {
            return None;
        };
        let before = picture.work.before(n);
        let view = before.over(&picture.world.annals);
        let words = picture.world.annals.words().with(&view);
        let ask = Ask::read(&rule.of, &view.annals.schema).unwrap_or_default();
        let at = view.annals.layer(&act.month).unwrap_or_default();
        let lines = Lines::new(&view, &words, &ask, at);
        let said: Vec<String> = rule.deeds.iter().map(|d| lines.said(d)).collect();
        let only = (!rule.only.is_empty())
            .then(|| Arc::new((count(rule.only.len(), "selected entry"), rule.only.clone())));
        Some(Self {
            of: rule.of.clone(),
            lines: said.join("\n"),
            only,
            but: rule.but.clone(),
            act: Some(n),
        })
    }
}

/// What the page works out: what it is asked for, in which month of which picture.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asking {
    many: Many,
    at: usize,
    of: u64,
}

/// What would come of it.
#[derive(Debug, Default)]
struct Outcome {
    /// The rule, when all of it could be read.
    rule: Option<Rule>,
    /// What couldn't: the line it is in, counted from nought, and why; of the question without one.
    wrong: Vec<(Option<usize>, String)>,
    /// The things that would change, each with what becomes of it, by name.
    changes: Vec<(ItemId, Fate)>,
    /// Those that stay as they are, and those that are left alone.
    stay: Vec<ItemId>,
    left: Vec<ItemId>,
    /// The fields that change, those of the most things first, of how many, and how many letters
    /// what is said of them has at most.
    fields: Vec<(String, usize, usize)>,
}

/// Which of the things are looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Side {
    #[default]
    Change,
    Stay,
    Left,
}

/// The page, and where a person stands in it.
#[derive(Debug, Default)]
pub(crate) struct Ruling {
    pub many: Many,
    outcome: Slot<Asking, Outcome>,
    /// The world with the person's changes, but for the change this is and those after it.
    before: Option<(u64, usize, Arc<Picture>)>,
    side: Side,
    table: TableState,
    asks: QuestionState,
    says: QuestionState,
    /// The rule was asked to be done when there were so many changes.
    asked: Option<(usize, Rule)>,
    /// What it was when it was done last.
    done: Option<Rule>,
    /// The box for the question has the keyboard from the next frame on.
    fresh: bool,
}

impl Ruling {
    pub fn new(many: Many) -> Self {
        Self {
            fresh: true,
            many,
            ..Self::default()
        }
    }

    /// What its tab says.
    pub fn title(&self) -> String {
        match self.many.act {
            Some(n) => format!("Bulk Edit {}", n + 1),
            None => "Bulk Edit".to_owned(),
        }
    }

    /// Learns what became of the rule it asked to be done, and whether its change is still there.
    fn follow(&mut self, now: &Now<'_>) {
        let work = &now.picture.work;
        let is = |n: usize, r: &Rule| matches!(work.act(n).map(|a| &a.what), Some(What::Rule(w)) if w == r);
        if let Some((n, rule)) = self.asked.take() {
            if is(n, &rule) {
                self.many.act = Some(n);
                self.done = Some(rule);
            } else {
                self.asked = Some((n, rule));
            }
        }
        if let Some(n) = self.many.act {
            let there = match &self.done {
                Some(r) => is(n, r),
                None => {
                    self.done = match work.act(n).map(|a| &a.what) {
                        Some(What::Rule(r)) => Some(r.clone()),
                        _ => None,
                    };
                    self.done.is_some()
                }
            };
            if !there {
                // It has another number by now, or it was taken back.
                let again = self.done.as_ref().and_then(|r| {
                    let all = 0..work.acts().len();
                    all.into_iter().find(|n| is(*n, r))
                });
                self.many.act = again;
                if again.is_none() {
                    self.done = None;
                }
            }
        }
    }

    /// The world the rule is looked at in: without itself, when it is done already.
    fn world(&mut self, now: &Now<'_>) -> Arc<Picture> {
        let Some(n) = self.many.act else {
            return Arc::clone(now.picture);
        };
        let of = now.picture.revision;
        match &self.before {
            Some((r, m, p)) if (*r, *m) == (of, n) => Arc::clone(p),
            _ => {
                let p = Arc::new(now.picture.before(n));
                self.before = Some((of, n, Arc::clone(&p)));
                p
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        // One that is among the changes stays in its own month.
        if self.many.act.is_none() && now.is_others() {
            let room = ui.max_rect().shrink2(egui::vec2(PAD + 4.0, 5.0));
            let mut ui = draw::area(ui, room);
            let ink = Look::of(&ui).text;
            draw::say(&mut ui, "Bulk Edit", theme::title(), ink);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                now.says_whose(ui);
            });
            return;
        }
        self.follow(now);
        let picture = self.world(now);
        let key = Asking {
            many: self.many.clone(),
            at: now.at,
            of: now.picture.revision,
        };
        let (p, k) = (Arc::clone(&picture), key.clone());
        self.outcome
            .want(now.jobs, &key, move || Outcome::of(&p, &k.many, k.at));
        let (head, rest) = draw::cut(ui.max_rect(), 40.0);
        let room = rest.shrink2(egui::vec2(PAD + 4.0, 0.0));
        let (_, room) = room.split_left_right_at_x(room.min.x + NAMES);
        let tall = lines_box().height(&draw::area(ui, room), &self.many.lines);
        let (write, rest) = draw::cut(rest, ROW + 4.0 + 6.0 + tall + 10.0);
        let (said, rest) = draw::cut(rest, 30.0);
        let keys = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
        let press = self.head(ui, head, now);
        self.write(ui, write, tall, now, &picture);
        self.sides(ui, said);
        let mut below = draw::area(ui, rest);
        self.table(&mut below, now, &picture);
        if (keys || press) && self.outcome.has(&key) {
            self.does(now);
        }
    }

    /// Does the rule, or puts it in the place of the change it is.
    fn does(&mut self, now: &Now<'_>) {
        let Some(o) = self.outcome.get() else { return };
        let (Some(rule), false) = (o.rule.clone(), o.changes.is_empty()) else {
            return;
        };
        if self.done.as_ref() == Some(&rule) {
            return;
        }
        let what = What::Rule(rule.clone());
        let work = &now.picture.work;
        match self.many.act.and_then(|n| Some((n, work.act(n)?))) {
            Some((n, act)) => {
                let act = lyceum_annals::Act {
                    what,
                    ..act.clone()
                };
                now.order(Order::Change(n, act), true);
                self.asked = Some((n, rule));
            }
            None => {
                now.act(what, true);
                self.asked = Some((work.acts().len(), rule));
            }
        }
    }

    /// The line at the top: what this is, and the button that does it.
    fn head(&mut self, ui: &mut Ui, rect: Rect, now: &Now<'_>) -> bool {
        let look = Look::of(ui);
        let mut ui = draw::line(ui, rect.shrink2(egui::vec2(PAD + 4.0, 5.0)));
        ui.spacing_mut().item_spacing.x = 8.0;
        draw::say(&mut ui, "Bulk Edit", theme::title(), look.text);
        if let Some(only) = self.many.only.clone() {
            let words = format!("Only in {}", only.0);
            draw::weak(&mut ui, words);
            if draw::link(&mut ui, "Search the Whole World").clicked() {
                self.many.only = None;
            }
        }
        let mut press = false;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let o = self.outcome.get();
            let n = o.map_or(0, |o| o.changes.len());
            let same = o.is_some_and(|o| o.rule.is_some() && o.rule == self.done);
            if same {
                if draw::link(ui, "Undo").clicked() {
                    if let Some(n) = self.many.act {
                        now.order(Order::Drop(vec![n]), false);
                    }
                }
                draw::weak(ui, "Added to your changes.");
                return;
            }
            let words = match (self.many.act.is_some(), n) {
                (false, 0) => "Change".to_owned(),
                (false, n) => format!("Change {}", count(n, "entry")),
                (true, _) => format!("Update {}", count(n, "entry")),
            };
            let on = n > 0 && o.is_some_and(|o| o.rule.is_some());
            press = draw::main_button(ui, &words, on).clicked();
            if on {
                draw::weak(ui, "Ctrl+Enter");
            }
        });
        press
    }

    /// The question, and the lines.
    fn write(&mut self, ui: &mut Ui, rect: Rect, tall: f32, now: &Now<'_>, before: &Picture) {
        let mut ui = draw::area(ui, rect.shrink2(egui::vec2(PAD + 4.0, 0.0)));
        ui.spacing_mut().item_spacing.y = 6.0;
        let row = |ui: &mut Ui, words: &str, height: f32, add: &mut dyn FnMut(&mut Ui)| {
            let (_, r) = ui.allocate_space(egui::vec2(ui.available_width(), height));
            let (left, right) = r.split_left_right_at_x(r.min.x + NAMES);
            let mut l = draw::area(ui, left);
            l.add_space(5.0);
            draw::weak(&mut l, words);
            add(&mut draw::area(ui, right));
        };
        let fresh = std::mem::take(&mut self.fresh);
        let mut next = false;
        let made = made(now);
        let (many, asks) = (&mut self.many, &mut self.asks);
        // Of things that are named already, what becomes of them is what there is to say.
        let known = !many.of.is_empty() || many.only.is_some();
        row(&mut ui, "Find", ROW + 4.0, &mut |ui| {
            let hint = "Search for what to change, such as  kind:weenie Weapon skill = Axe, Mace";
            let offers = |text: &str, at: usize| of_question(now, text, at, false);
            let line = Question::new("many of").hint(hint).offers(&offers);
            let answer = line.of(made).show(ui, &mut many.of, asks);
            if fresh && !known {
                answer.response.request_focus();
            }
            // What is asked for is said: next is what becomes of it.
            next = answer.asked;
        });
        let wrong = self.outcome.get().map_or(&[][..], |o| &o.wrong);
        let wrong = wrong
            .iter()
            .filter_map(|(n, why)| Some((*n.as_ref()?, &**why)));
        let wrong: Vec<(usize, &str)> = wrong.collect();
        let says = &mut self.says;
        row(&mut ui, "Change", tall, &mut |ui| {
            let offers = |text: &str, to: usize| of_line(now, before, &many.of, text, to);
            let lines = lines_box().offers(&offers).of(made).wrong(&wrong);
            let answer = lines.show(ui, &mut many.lines, says);
            if next || (fresh && known) {
                answer.response.request_focus();
            }
        });
    }

    /// What is wrong with it, or how many things would change, stay, and are left alone.
    fn sides(&mut self, ui: &mut Ui, rect: Rect) {
        let look = Look::of(ui);
        let mut ui = draw::line(ui, rect.shrink2(egui::vec2(PAD, 2.0)));
        ui.spacing_mut().item_spacing.x = 4.0;
        let Some(o) = self.outcome.get() else {
            draw::weak(&mut ui, "Loading…");
            return;
        };
        if let Some((_, why)) = o.wrong.iter().find(|w| w.0.is_none()) {
            draw::say(&mut ui, draw::capital(why), theme::text(), look.ask.ink);
            return;
        }
        if !o.wrong.is_empty() {
            let words = format!(
                "{} to fix. Problems are shown beside the text.",
                count(o.wrong.len(), "line")
            );
            draw::weak(&mut ui, words);
            return;
        }
        if o.rule.is_none() {
            draw::weak(
                &mut ui,
                "Enter a search, then what to change, one change per line.",
            );
            return;
        }
        for (side, words, n, mark) in [
            (
                Side::Change,
                "Will change",
                o.changes.len(),
                Some(Mark::Changed),
            ),
            (Side::Stay, "Unaffected", o.stay.len(), None),
            (Side::Left, "Excluded", o.left.len(), None),
        ] {
            if side == Side::Left && n == 0 && self.side != Side::Left {
                continue;
            }
            if draw::choice(&mut ui, words, n, self.side == side, mark).clicked() {
                self.side = side;
                self.table = TableState::default();
            }
        }
    }

    fn table(&mut self, ui: &mut Ui, now: &Now<'_>, before: &Arc<Picture>) {
        let Some(o) = self.outcome.get().filter(|o| o.rule.is_some()) else {
            return;
        };
        let schema = now.schema();
        let side = self.side;
        let rows: Vec<ItemId> = match side {
            Side::Change => o.changes.iter().map(|c| c.0).collect(),
            Side::Stay => o.stay.clone(),
            Side::Left => o.left.clone(),
        };
        let mut columns = vec![
            Column::new(":name", "Name").width(230.0),
            Column::new(":number", "ID").width(74.0),
        ];
        let fields: Vec<&str> = o.fields.iter().map(|f| f.0.as_str()).collect();
        let view = before.view();
        let kinds: BTreeSet<u8> = rows.iter().map(|i| view.kind_of(*i)).collect();
        let named = fields.iter();
        let named = named.map(|f| schema.word_among(kinds.iter().copied(), f));
        let named: Vec<String> = named.collect();
        for ((f, _, letters), title) in o.fields.iter().zip(&named) {
            #[allow(clippy::cast_precision_loss)] // some letters
            let wide = (*letters as f32).mul_add(6.9, 26.0).clamp(110.0, 460.0);
            columns.push(Column::new(&**f, title.as_str()).hint(&**f).width(wide));
        }
        let look = |item: ItemId| Thing::of(before, item, now.at);
        let empty = match side {
            Side::Change => "Nothing will change",
            Side::Stay => "No unaffected results",
            Side::Left => "Nothing is excluded",
        };
        let answer = Table::new("many", &columns, rows.len())
            .stuck(1)
            .empty(empty)
            .show(ui, &mut self.table, |row, column| {
                let Some(t) = rows.get(row).and_then(|i| look(*i)) else {
                    return Cell::new("").locked();
                };
                match column {
                    0 => Cell::new(t.title.clone()).locked(),
                    1 => Cell::new(number_of(&t.own).to_owned()).weak().locked(),
                    c => {
                        let fate = (side == Side::Change).then(|| &o.changes[row].1);
                        let (words, mark) = would(before, &view, &t, fields[c - 2], fate);
                        let cell = Cell::new(words).locked();
                        match mark {
                            Some(m) => cell.mark(m),
                            None => cell.weak(),
                        }
                    }
                }
            });
        let runs = self.table.chosen_rows().into_iter();
        let chosen: Vec<ItemId> = runs
            .flat_map(|(a, b)| a..=b)
            .filter_map(|r| rows.get(r).copied())
            .collect();
        let cursor = rows.get(self.table.cursor().0).copied();
        if answer.moved || answer.response.clicked() || answer.opened.is_some() {
            if let Some(item) = cursor.filter(|i| now.thing != Some(*i)) {
                now.wish(Wish::Choose(item));
            }
        }
        let names = |all: &[ItemId]| -> Vec<String> {
            let view = now.view();
            all.iter().map(|i| view.item_name(*i).to_owned()).collect()
        };
        let mut turn = false;
        let turns = if side == Side::Left {
            "Include"
        } else {
            "Exclude"
        };
        menu::on(&answer.response, |ui| {
            ui.weak(count(chosen.len(), "entry"));
            if ui.button(turns).clicked() {
                turn = true;
            }
            if ui.button("Show in List").clicked() {
                now.wish(Wish::Beside(Page::of(Among {
                    title: format!("{}: {}", self.title(), count(rows.len(), "entry")),
                    items: rows.clone(),
                    fields: fields.iter().map(|f| (*f).to_owned()).collect(),
                    ..Among::default()
                })));
            }
            ui.separator();
            verbs::menu(ui, now, &chosen);
        });
        let has = answer.response.has_focus();
        if has && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete)) {
            turn = true;
        }
        if turn {
            let names = names(&chosen);
            if side == Side::Left {
                self.many.but.retain(|n| !names.contains(n));
            } else {
                self.many.but.extend(names);
            }
        }
    }
}

/// The box the lines are written in.
fn lines_box<'a>() -> LinesBox<'a> {
    LinesBox::new("many lines").hint(LINES)
}

/// What the field `field` of `t` reads and what it would read, and which sort of change that is.
fn would(
    before: &Picture,
    view: &lyceum_annals::View<'_>,
    t: &Thing,
    field: &str,
    fate: Option<&Fate>,
) -> (String, Option<Mark>) {
    let was = before.shown(t, field).map(|w| short(&w.text));
    let reads = match fate {
        Some(Fate::Reads(all)) => all.iter().find(|f| f.0 == field).map(|f| &f.1),
        _ => None,
    };
    let Some(to) = reads else {
        return (was.unwrap_or_default(), None);
    };
    let to = to.as_ref().map(|v| {
        let mut kept = Vec::new();
        encode(v, &mut kept);
        let at = (t.kind, &t.state, t.month);
        short(&before.read(view, at, field, Val::read(&kept)).text)
    });
    match (was, to) {
        (Some(was), Some(to)) if was == to => {
            (format!("{to}, different format"), Some(Mark::Changed))
        }
        (Some(was), Some(to)) => (format!("{was} → {to}"), Some(Mark::Changed)),
        (None, Some(to)) => (to, Some(Mark::New)),
        (Some(was), None) => (was, Some(Mark::Gone)),
        (None, None) => (String::new(), None),
    }
}

fn short(text: &str) -> String {
    let line = text.replace(['\n', '\r'], " ");
    if line.chars().count() <= LETTERS {
        return line;
    }
    let kept: String = line.chars().take(LETTERS - 1).collect();
    format!("{kept}…")
}

impl Outcome {
    fn of(picture: &Picture, many: &Many, at: usize) -> Self {
        let view = picture.view();
        let schema = &view.annals.schema;
        let mut out = Self::default();
        let ask = match Ask::read(&many.of, schema) {
            Ok(ask) => ask,
            Err(why) => {
                out.wrong.push((None, why));
                return out;
            }
        };
        let mut deeds = Vec::new();
        for (n, line) in Lines::new(&view, &picture.words, &ask, at).read(&many.lines) {
            match line {
                Ok(all) => deeds.extend(all),
                Err(why) => out.wrong.push((Some(n), why)),
            }
        }
        // Nothing asked for is every thing there is: that is never meant.
        let asks = !ask.terms.is_empty() || many.only.is_some();
        if !out.wrong.is_empty() || deeds.is_empty() || !asks {
            return out;
        }
        if let Some(slip) = ask.slips(&view, at).into_iter().next() {
            out.wrong.push((None, slip));
            return out;
        }
        let rule = Rule {
            of: many.of.clone(),
            only: many.only.as_ref().map(|o| o.1.clone()).unwrap_or_default(),
            but: many.but.clone(),
            deeds,
        };
        let plan = match rule.plan(&view, at) {
            Ok(plan) => plan,
            Err(why) => {
                out.wrong.push((None, why));
                return out;
            }
        };
        let named = |items: Vec<ItemId>| -> Vec<ItemId> {
            let mut all: Vec<(String, ItemId)> = items
                .into_par_iter()
                .map(|i| (picture.words.title(&view, i, at), i))
                .collect();
            all.par_sort_unstable_by(|a, b| {
                lyceum_annals::value::caseless(&a.0, &b.0).then_with(|| a.1.cmp(&b.1))
            });
            all.into_iter().map(|a| a.1).collect()
        };
        let mut fates: std::collections::HashMap<ItemId, Fate> =
            plan.changes.into_iter().map(|w| (w.item, w.what)).collect();
        for fate in fates.values() {
            if let Fate::Reads(all) = fate {
                for (f, _) in all {
                    match out.fields.iter_mut().find(|o| o.0 == *f) {
                        Some(o) => o.1 += 1,
                        None => out.fields.push((f.clone(), 1, 0)),
                    }
                }
            }
        }
        out.fields
            .sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let order = named(fates.keys().copied().collect());
        out.changes = order
            .into_iter()
            .filter_map(|i| Some((i, fates.remove(&i)?)))
            .collect();
        for (item, fate) in out.changes.iter().take(LOOKED) {
            let Some(t) = Thing::of(picture, *item, at) else {
                continue;
            };
            for (f, _, letters) in &mut out.fields {
                let (words, _) = would(picture, &view, &t, f, Some(fate));
                *letters = (*letters).max(words.chars().count());
            }
        }
        out.stay = named(plan.so_already);
        out.left = named(plan.left);
        out.rule = Some(rule);
        out
    }
}

/// What the change with the number `n` did to one thing, for all that were as that one was: of its
/// kind and its type, and with the same in the field it turned.
pub(crate) fn like(picture: &Picture, n: usize) -> Option<Many> {
    let act = picture.work.act(n)?;
    let What::Set { item, fields } = &act.what else {
        return None;
    };
    let view = picture.view();
    let schema = &view.annals.schema;
    let at = view.annals.layer(&act.month)?;
    let item = view.item(item)?;
    let kind = view.kind_of(item);
    let state = view.state(item, at);
    // What a question says for `v` in `field`: nothing for one it can't ask after.
    let word = |field: &str, v: &toml::Value| -> Option<String> {
        if v.is_array() || v.is_table() {
            return None;
        }
        let mut kept = Vec::new();
        encode(v, &mut kept);
        let row = |f: &str| value(&view, &state, f);
        let spot = Spot::whole(kind, field);
        let text = (picture.words).plain(&view, spot, Val::read(&kept), &row);
        let bare = !text.is_empty() && text.chars().all(char::is_alphanumeric);
        match (bare, text.contains(['"', '\\', '\n'])) {
            (true, _) => Some(text),
            (false, false) => Some(format!("\"{text}\"")),
            (false, true) => None,
        }
    };
    let mut of = vec![format!("kind:{}", schema.kinds[usize::from(kind)].name)];
    let own = value(&view, &state, "type").map(Val::to_toml);
    if let Some(own) = own.and_then(|v| word("type", &v)) {
        of.push(format!("Type = {own}"));
    }
    let first = fields.first()?;
    let whole = &first.field;
    // By the words a person has for it, where they mean this field and no other.
    let called = schema.word_in(kind, whole);
    let all = schema.fields_called(&called);
    let mut mine = all.iter().filter(|(f, _)| f.kind == kind);
    let only = mine.all(|(f, path)| f.name == *whole && path.is_empty());
    let field = if only { &called } else { whole };
    of.push(match &first.was {
        None => format!("no:\"{field}\""),
        Some(was) => match word(whole, was) {
            Some(was) => format!("{field} = {was}"),
            None => format!("has:\"{field}\""),
        },
    });
    let of = of.join(" ");
    let ask = Ask::read(&of, schema).ok()?;
    let lines = Lines::new(&view, &picture.words, &ask, at);
    let said = fields.iter().map(|t| lines.said(&turned(t)));
    Some(Many {
        lines: said.collect::<Vec<_>>().join("\n"),
        of,
        ..Many::default()
    })
}

/// The turn `t` of one thing's field as something done to many: a list gets and loses the same
/// entries, whatever else is in it, and anything else reads the same.
fn turned(t: &Turn) -> Deed {
    let field = t.field.clone();
    let of = |v: &Option<toml::Value>| v.as_ref().and_then(toml::Value::as_array).cloned();
    if let (Some(was), Some(now)) = (of(&t.was), of(&t.now)) {
        let less = |a: &[toml::Value], b: &[toml::Value]| -> Vec<toml::Value> {
            a.iter().filter(|v| !b.contains(v)).cloned().collect()
        };
        let (put, take) = (less(&now, &was), less(&was, &now));
        if !put.is_empty() || !take.is_empty() {
            return Deed::Entries { field, put, take };
        }
    }
    let to = t.now.clone();
    Deed::Set { field, to }
}

/// The question a list was asked, for a rule about the same things.
pub(crate) fn about(now: &Now<'_>, text: &str, among: Option<&Among>) -> Many {
    let view = now.view();
    let only = among.map(|a| {
        let names: BTreeSet<String> = (a.items.iter())
            .map(|i| view.item_name(*i).to_owned())
            .collect();
        let title = if a.title.is_empty() {
            count(names.len(), "entry")
        } else {
            a.title.clone()
        };
        Arc::new((title, names))
    });
    Many {
        of: text.to_owned(),
        only,
        ..Many::default()
    }
}
