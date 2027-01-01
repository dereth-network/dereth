//! One line of what someone sent, looked at closely: what it says and why the sender did it, and
//! its things in a table, each value as it was and as they made it. What is chosen in the table is
//! what is decided; when nothing is, all of the line.

use std::cell::RefCell;
use std::collections::HashMap;

use egui::{vec2, Align, Label, Layout, Rect, RichText, ScrollArea, Ui};
use lyceum_annals::patterns::{shape, Alike, Changed};
use lyceum_annals::shapes::Sayer;
use lyceum_annals::tell::{called, count, number};
use lyceum_annals::typing::tells_alike;
use lyceum_annals::{Act, How, ItemId, NameId, Read, Say, State, Val, ValueId};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::table::{Cell, Chosen, Column, Table, TableState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::{menu as menus, Chip, Mark};

use super::art;
use super::change::put;
use super::changes::when;
use super::reading::{place, word_of, Line, Part, Reading, Row, Shows};
use super::review::{chip, sayable, word, Asked, Stands};
use super::{Among, Page};
use crate::doer::Picture;
use crate::draw;
use crate::judged::Standing;
use crate::panel::{Now, Wish};

/// So many are shown when some are to be looked at at random.
const TEN: usize = 10;
/// How much of a table's width its columns can't have: the marks before them, the bar after.
const SIDES: f32 = 38.0;

/// The line that is looked at, and where the person is in it.
#[derive(Debug, Default)]
pub(crate) struct Pane {
    form: FormState,
    table: TableState,
    /// The table, once it was shown.
    id: Option<egui::Id>,
    laid: Option<Laid>,
    /// What is chosen in the table is what is decided, not the line.
    cells: bool,
    /// How often some at random were asked for; none, all are shown.
    ten: usize,
    /// The word to what was just decided so gets the keyboard.
    word: Option<Say>,
    /// The table gets the keyboard.
    takes: bool,
    /// It went to another thing by itself, which is to be shown at the right.
    went: bool,
}

/// The things of a line as the table has them.
#[derive(Debug)]
struct Laid {
    line: usize,
    ten: usize,
    /// How many there are, of which these are shown.
    all: usize,
    rows: Vec<Row>,
    columns: Vec<Col>,
    /// What the cells say that were looked at, in the picture with this number.
    revision: u64,
    texts: RefCell<HashMap<(usize, usize), Text>>,
    /// What is chosen, and the parts that is.
    chosen: RefCell<Option<(Vec<Chosen>, Vec<Part>)>>,
}

/// What a column shows of a thing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Of {
    Name,
    /// What is said of it.
    Said,
    /// What was done to it, in words.
    Did,
    /// This field, as it was; and this, as it is.
    Field(NameId, NameId),
    /// A field that someone else has changed: for the sender, as they sent it, and by now.
    Was,
    Sent,
    Here,
    /// What is wrong of it, and when.
    Wrong,
    When,
    /// What it is.
    What,
    /// What it names of all that is changed.
    Names,
}

#[derive(Clone, Debug)]
struct Col {
    of: Of,
    title: String,
    /// How wide it is; when it `grows`, at least, and more by its part of what is left.
    width: f32,
    grows: bool,
    hint: String,
}

/// What a cell says.
#[derive(Clone, Debug, Default)]
struct Text {
    words: String,
    /// What it reads now, when whoever keeps the world made it something else.
    now: Option<String>,
}

impl Pane {
    /// The person goes to another line.
    pub fn leave(&mut self) {
        (self.cells, self.ten, self.word) = (false, 0, None);
        self.went = false;
    }

    /// The table, for whom the keys are.
    pub fn table(&self) -> Option<egui::Id> {
        self.id
    }

    pub fn is_typing(&self) -> bool {
        self.form.is_typing()
    }

    /// The word to what was just decided so is next.
    pub fn word(&mut self, say: Say) {
        self.word = Some(say);
    }

    /// The next thing of the table.
    pub fn next(&mut self) {
        let rows = self.laid.as_ref().map_or(0, |l| l.rows.len());
        let (row, _) = self.table.cursor();
        let one = matches!(self.table.chosen_rows()[..], [(a, b)] if a == b);
        if one && row + 1 < rows {
            self.table.go_to_row(row + 1);
            self.went = true;
        }
        self.takes = true;
    }

    /// Shows a few of the things of the line `at` at random, and others when it is asked again.
    pub fn ten(&mut self, reading: &Reading, at: usize) {
        let all = self.laid.as_ref().filter(|l| l.line == at);
        let all = all.map_or_else(|| reading.rows(&reading.lines[at]).len(), |l| l.all);
        if all > TEN {
            self.ten += 1;
            self.cells = false;
        }
    }

    /// The parts that are chosen in the table; `None`, the line is meant.
    pub fn chosen(&self, _: &Reading) -> Option<Vec<Part>> {
        let laid = self.laid.as_ref().filter(|_| self.cells)?;
        let chosen = laid.chosen.borrow();
        chosen.as_ref().map(|c| c.1.clone())
    }

    /// Shows the first of what the line `at` is about elsewhere in the window.
    pub fn looks(&self, now: &Now<'_>, reading: &Reading, at: usize) {
        if let Some(first) = reading.rows(&reading.lines[at]).first() {
            choose(now, reading, *first);
        }
    }

    /// Lays out the things of the line `at`, unless they are.
    fn lay(&mut self, now: &Now<'_>, reading: &Reading, at: usize) {
        let is = |l: &Laid| (l.line, l.ten) == (at, self.ten);
        if !self.laid.as_ref().is_some_and(is) {
            let line = &reading.lines[at];
            let mut rows = reading.rows(line);
            let all = rows.len();
            if self.ten > 0 {
                rows = some(&rows, self.ten);
            }
            let new = self.laid.as_ref().is_none_or(|l| l.line != at);
            self.laid = Some(Laid {
                line: at,
                ten: self.ten,
                all,
                columns: columns(reading, line, &rows),
                rows,
                revision: now.picture.revision,
                texts: RefCell::default(),
                chosen: RefCell::default(),
            });
            if new {
                self.table = TableState::default();
            } else {
                self.table.go_to_row(0);
            }
        }
        if let Some(l) = self.laid.as_mut() {
            if l.revision != now.picture.revision {
                l.revision = now.picture.revision;
                l.texts.get_mut().clear();
            }
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        reading: &Reading,
        (at, moved): (usize, Option<&str>),
        stands: &Stands,
        asked: &mut Option<Asked>,
    ) {
        let look = Look::of(ui);
        let line = &reading.lines[at];
        if line.head {
            let mut ui = draw::area(ui, ui.max_rect().shrink2(vec2(PAD + 4.0, 9.0)));
            ui.spacing_mut().item_spacing.y = 6.0;
            draw::say(&mut ui, &line.words, theme::title(), look.text);
            wrapped(&mut ui, &line.about, look.weak);
            return;
        }
        self.lay(now, reading, at);
        self.choose(reading);
        let chosen = self.chosen(reading);
        let whole;
        let s = match &chosen {
            Some(parts) => {
                whole = reading.standing(now.judged, parts);
                &whole
            }
            None => {
                whole = stands.of(reading, now.judged, at);
                &whole
            }
        };
        let (top, rest) = draw::cut(ui.max_rect(), 36.0);
        let long = self.top(ui, top, now, reading, at, s, asked);
        let wide = (rest.width() * 0.32).clamp(250.0, 440.0);
        let (left, right) = rest.split_left_right_at_x(rest.min.x + wide);
        let mut left = draw::area(ui, left.shrink2(vec2(4.0, 2.0)));
        let parts = chosen.as_deref().unwrap_or(&line.parts);
        ScrollArea::vertical()
            .id_salt("what it says")
            .auto_shrink(false)
            .show(&mut left, |ui| {
                self.words(ui, now, reading, (at, parts), s, asked);
                told(ui, now, reading, (line, moved), long || chosen.is_some());
                ui.add_space(8.0);
            });
        let mut right = draw::area(ui, right);
        self.things(&mut right, now, reading, asked, s);
    }

    /// Takes in what is chosen in the table.
    fn choose(&mut self, reading: &Reading) {
        let Some(laid) = self.laid.as_ref().filter(|_| self.cells) else {
            return;
        };
        let now = self.table.chosen();
        let mut chosen = laid.chosen.borrow_mut();
        if chosen.as_ref().is_some_and(|c| c.0 == now) {
            return;
        }
        let parts = laid.parts(reading, &now);
        *chosen = Some((now, parts));
    }

    /// What is decided here, and the buttons that do it. Whether it is too long for its place.
    #[allow(clippy::too_many_arguments)] // all of it is what one line shows
    fn top(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        now: &Now<'_>,
        reading: &Reading,
        at: usize,
        s: &Standing,
        asked: &mut Option<Asked>,
    ) -> bool {
        let look = Look::of(ui);
        let mut long = false;
        let line = &reading.lines[at];
        let mut ui = draw::line(ui, rect.shrink2(vec2(PAD + 4.0, 5.0)));
        let can = s.all() > 0;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let more = ui.button("More");
            menus::under(&more, |ui| menu(ui, now, reading, at, s, asked));
            ui.add_space(6.0);
            for (say, words, _, hint) in sayable(now).iter().rev() {
                let on = s.whole() == Some(*say);
                let may = can && !(line.refused && *say == Say::Take);
                let r = says(ui, words, on.then(|| word(*say).1), may);
                if r.on_hover_text(*hint).clicked() && may {
                    *asked = Some(Asked::Say(*say, ui.input(|i| i.modifiers.shift)));
                }
            }
            ui.add_space(6.0);
            if let Some(chip) = chip(s).filter(|_| s.whole().is_none()) {
                ui.add(chip);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if self.cells {
                    let back = draw::link(ui, "Clear Selection");
                    if back
                        .on_hover_text("Go back to deciding the whole line")
                        .clicked()
                    {
                        self.cells = false;
                    }
                }
                let words = self.said(reading, line);
                let words = lyceum_widgets::one_line(
                    ui.painter(),
                    &words,
                    theme::title(),
                    look.text,
                    ui.available_width(),
                );
                long = words.elided;
                ui.add(Label::new(words).selectable(false));
            });
        });
        long
    }

    /// What is decided: the line, or what is chosen of it.
    fn said(&self, reading: &Reading, line: &Line) -> String {
        let Some(laid) = self.laid.as_ref().filter(|_| self.cells) else {
            return line.words.clone();
        };
        let chosen = self.table.chosen();
        let mut rows: Vec<usize> = self
            .table
            .chosen_rows()
            .into_iter()
            .flat_map(|(a, b)| a..=b)
            .collect();
        rows.dedup();
        let mut columns: Vec<usize> = chosen.iter().flat_map(|c| c.columns.clone()).collect();
        columns.sort_unstable();
        columns.dedup();
        let who = match rows[..] {
            [one] => laid.rows.get(one).map_or_else(String::new, |r| {
                let base = &reading.base;
                called(&base.view(), &base.words, r.item, r.at)
            }),
            _ => count(rows.len(), "entry"),
        };
        let mut fields = columns.iter().filter_map(|c| laid.columns.get(*c));
        let whole = fields.clone().any(|c| !matches!(c.of, Of::Field(..)));
        match (whole, fields.next(), columns.len()) {
            (false, Some(c), 1) => format!("{} of {who}", c.title),
            (false, Some(_), n) => format!("{} fields of {who}", number(n)),
            _ => who,
        }
    }

    /// The word to what is left or asked, to be typed into.
    fn words(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        reading: &Reading,
        (at, parts): (usize, &[Part]),
        s: &Standing,
        asked: &mut Option<Asked>,
    ) {
        let form = &mut self.form;
        form.about((at, parts.len(), parts.first().and_then(|p| p.which.clone())));
        (form.names, form.from) = (96.0, 0.0);
        let enter = |ui: &Ui| ui.input(|i| i.key_pressed(egui::Key::Enter));
        let pressed = enter(ui);
        let mut set = None;
        for (say, name, hint) in [
            (
                Say::Leave,
                "Reason",
                if now.picture.is_own() {
                    "A note for yourself"
                } else {
                    "The author sees this in your review."
                },
            ),
            (
                Say::Ask,
                "Question",
                "The author sees this in your review, and can answer when they send their changes \
                 again.",
            ),
        ] {
            if s.said[place(say)] == 0 {
                continue;
            }
            let why = reading.why(now.judged, parts, say);
            let nothing = if why.is_none() {
                "Multiple texts"
            } else {
                "Type here"
            };
            let mut field = Field::new(say.word(), name)
                .hint(hint)
                .nothing(nothing)
                .optional();
            if self.word == Some(say) {
                field = field.focus();
                self.word = None;
            }
            let before = why.unwrap_or_default();
            let a = field.text(ui, form, &before);
            let mut next = before.clone();
            put(&mut next, a.set, a.emptied);
            if next != before {
                set = Some((say, next));
            }
        }
        // The line that was typed in has heard it, whether it had another word before or this one.
        let next = pressed && !enter(ui) && !form.is_typing();
        if next || set.is_some() {
            *asked = Some(Asked::Word { set, next });
        }
        // It wasn't left or asked after all.
        if s.said[1] + s.said[2] > 0 {
            self.word = None;
            ui.add_space(4.0);
        }
    }

    /// The things of the line.
    fn things(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        reading: &Reading,
        asked: &mut Option<Asked>,
        s: &Standing,
    ) {
        let Some(laid) = &self.laid else { return };
        let mut rest = ui.max_rect();
        if self.ten > 0 {
            let (bar, below) = draw::cut(rest, 26.0);
            rest = below;
            let mut bar = draw::line(ui, bar.shrink2(vec2(PAD, 1.0)));
            bar.spacing_mut().item_spacing.x = 10.0;
            draw::weak(
                &mut bar,
                format!("Random {TEN} of {}", count(laid.all, "entry")),
            );
            if draw::link(&mut bar, "Shuffle").on_hover_text("S").clicked() {
                self.ten += 1;
            }
            if draw::link(&mut bar, "Show All").clicked() {
                self.ten = 0;
            }
        }
        let taken: f32 = laid.columns.iter().map(|c| c.width).sum();
        let grow = laid.columns.iter().filter(|c| c.grows).count().max(1);
        #[allow(clippy::cast_precision_loss)] // a handful of columns
        let more = ((rest.width() - taken - SIDES) / grow as f32).max(0.0);
        let columns: Vec<Column<'_>> = laid
            .columns
            .iter()
            .enumerate()
            .map(|(i, c)| {
                // Longer words end in a "…", and are whole where the pointer rests.
                let wide = if c.grows { c.width + more } else { c.width };
                let out = Column::new(format!("{i}"), c.title.as_str()).width(wide);
                let out = out.unsorted();
                if c.hint.is_empty() {
                    out
                } else {
                    out.hint(c.hint.as_str())
                }
            })
            .collect();
        let marks = |row: usize| laid.rows.get(row).and_then(|r| laid.mark(reading, r));
        let mut below = draw::area(ui, rest);
        if laid.rows.is_empty() {
            let parts = reading.lines[laid.line].parts.iter();
            let acts: Vec<&Act> = parts.filter_map(|p| reading.base.work.act(p.act)).collect();
            let artwork = art::of(now, &acts);
            if !artwork.is_empty() {
                return art::show(&mut below, now, &artwork);
            }
        }
        let answer = Table::new("the things of a line", &columns, laid.rows.len())
            .stuck(1)
            .marks(&marks)
            .empty("No entries to show")
            .show(&mut below, &mut self.table, |row, column| {
                laid.cell(now, reading, row, column)
            });
        self.id = Some(answer.response.id);
        if std::mem::take(&mut self.takes) {
            answer.response.request_focus();
            below.ctx().request_repaint();
        }
        let went = std::mem::take(&mut self.went);
        if went || answer.response.clicked() || answer.moved || answer.opened.is_some() {
            self.cells = true;
            self.word = None;
            if let Some(r) = laid.rows.get(self.table.cursor().0) {
                choose(now, reading, *r);
            }
            below.ctx().request_repaint();
        }
        let line = &reading.lines[laid.line];
        menus::on(&answer.response, |ui| {
            let can = |say: Say| !(line.refused && say == Say::Take) && s.all() > 0;
            for &(say, words, ..) in sayable(now) {
                if ui.add_enabled(can(say), egui::Button::new(words)).clicked() {
                    *asked = Some(Asked::Say(say, true));
                }
            }
            if ui.button("Decide Later").clicked() {
                *asked = Some(Asked::Later);
            }
        });
    }
}

/// What `line` says in full, its name as well when that is too `long` for its place, and what
/// whoever sent it says for it; first of all what it does otherwise now than it was sent (`moved`).
fn told(
    ui: &mut Ui,
    now: &Now<'_>,
    reading: &Reading,
    (line, moved): (&Line, Option<&str>),
    long: bool,
) {
    let look = Look::of(ui);
    let inner = ui.max_rect().shrink2(vec2(PAD, 0.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(
        egui::pos2(inner.min.x, ui.cursor().min.y),
        inner.max,
    )));
    ui.spacing_mut().item_spacing.y = 5.0;
    let whole = std::ptr::eq(line, &reading.lines[0]);
    if long {
        wrapped(&mut ui, &line.words, look.text);
    }
    if let Some(moved) = moved {
        let words = format!("Because of your other decisions, {moved}.");
        wrapped(&mut ui, &words, look.ask.ink);
    }
    let before = line.before.as_ref().map(|b| &b.words);
    if let Some(before) = before.filter(|b| **b != line.more) {
        wrapped(&mut ui, before, look.ask.ink);
    }
    if !line.more.is_empty() {
        wrapped(&mut ui, &line.more, look.weak);
    }
    if !line.about.is_empty() {
        wrapped(&mut ui, &line.about, look.text);
    }
    if let Some(why) = reading.reason(line).filter(|_| !line.parts.is_empty()) {
        ui.add_space(3.0);
        let text = why.text.trim();
        if text.is_empty() && why.links.is_empty() && why.how == How::Unsaid {
            if !now.picture.is_own() {
                wrapped(&mut ui, "No reason given.", look.ask.ink);
            }
        } else {
            draw::say(&mut ui, "Reason", theme::bold(), look.text);
            if !text.is_empty() {
                wrapped(&mut ui, &format!("“{text}”"), look.text);
            }
            let how = match why.how {
                How::Unsaid => "",
                How::Documented => "Source: documentation",
                How::Measured => "Source: measurement",
                How::Remembered => "Source: memory",
                How::Estimate => "Source: best guess",
            };
            if !how.is_empty() {
                wrapped(&mut ui, how, look.weak);
            }
            for l in &why.links {
                let page = l.starts_with("https://") || l.starts_with("http://");
                if !page {
                    wrapped(&mut ui, l, look.weak);
                } else if draw::long_link(&mut ui, l)
                    .on_hover_text(format!("Opens in your browser:\n{l}"))
                    .clicked()
                {
                    now.wish(Wish::Browse(l.clone()));
                }
            }
        }
    }
    if whole && !now.picture.is_own() {
        let about = &reading.base.about;
        ui.add_space(3.0);
        let said = match (about.credit.trim(), about.account.trim()) {
            ("", "") => "No author given.".to_owned(),
            (name, "") => format!("Credit: {name}."),
            ("", at) => {
                format!(
                    "The author wants to stay anonymous. The file was sent by the account \
                         {at}."
                )
            }
            (name, at) => {
                format!("Credit: {name}. The file was sent by the account {at}.")
            }
        };
        wrapped(
            &mut ui,
            &format!("{said} Names in the file can't be verified."),
            look.weak,
        );
        let terms = about.terms.as_ref();
        let terms = terms.map_or_else(
            || "The author hasn't agreed to the contribution terms: this is a draft.".to_owned(),
            |t| format!("The author agreed to this on {}: “{}”", t.agreed, t.text),
        );
        let ink = if about.terms.is_some() {
            look.weak
        } else {
            look.ask.ink
        };
        wrapped(&mut ui, &terms, ink);
        if !about.made_with.is_empty() {
            wrapped(
                &mut ui,
                &format!("Made with {}.", about.made_with),
                look.weak,
            );
        }
    }
}

fn wrapped(ui: &mut Ui, words: &str, ink: egui::Color32) {
    let words = RichText::new(words).font(theme::text()).color(ink);
    ui.add(Label::new(words).wrap().selectable(true));
}

/// One of the things a person can say: with the look of `is` when it is what is said.
fn says(ui: &mut Ui, words: &str, is: Option<Mark>, can: bool) -> egui::Response {
    let look = Look::of(ui);
    let text = RichText::new(words);
    let button = match is {
        Some(mark) => {
            let tone = look.tone(mark);
            let text = text.font(theme::bold()).color(tone.ink);
            egui::Button::new(text)
                .fill(tone.wash)
                .stroke(egui::Stroke::new(1.0, tone.ink))
        }
        None => egui::Button::new(text.font(theme::bold())),
    };
    ui.add_enabled(can, button.min_size(vec2(58.0, 0.0)))
}

/// What there is to do with the line `at`.
pub(crate) fn menu(
    ui: &mut Ui,
    now: &Now<'_>,
    reading: &Reading,
    at: usize,
    s: &Standing,
    asked: &mut Option<Asked>,
) {
    let line = &reading.lines[at];
    let rows = reading.rows(line);
    if s.all() > 0 {
        for (say, words) in [
            (Say::Take, "Accept All"),
            (Say::Leave, "Reject All"),
            (Say::Ask, "Ask About All"),
        ]
        .into_iter()
        .take(sayable(now).len())
        {
            let can = !(line.refused && say == Say::Take);
            let button = egui::Button::new(words).shortcut_text(match say {
                Say::Take => "Shift+A",
                Say::Leave => "Shift+R",
                Say::Ask => "Shift+Q",
            });
            if ui.add_enabled(can, button).clicked() {
                *asked = Some(Asked::Say(say, true));
            }
        }
        let later = egui::Button::new("Decide Later").shortcut_text("Delete");
        if ui.add_enabled(s.unsaid < s.all(), later).clicked() {
            *asked = Some(Asked::Later);
        }
        ui.separator();
    }
    if rows.is_empty() {
        return;
    }
    if ui.button("Show in List").clicked() {
        list(now, reading, line);
    }
    if ui.button("Show on Map").clicked() {
        let among = among(now, reading, line, &rows);
        go(now, rows[0]);
        now.wish(Wish::Map(among));
    }
}

/// Goes to the things of `line` in a list of their own, the fields first that the line is about.
pub(crate) fn list(now: &Now<'_>, reading: &Reading, line: &Line) {
    let rows = reading.rows(line);
    if let Some(first) = rows.first() {
        go(now, *first);
        now.wish(Wish::Open(Page::of(among(now, reading, line, &rows))));
    }
}

fn among(now: &Now<'_>, reading: &Reading, line: &Line, rows: &[Row]) -> Among {
    let mut items: Vec<ItemId> = rows
        .iter()
        .filter_map(|r| here(now.picture, reading, r.item))
        .collect();
    items.sort_unstable();
    items.dedup();
    Among {
        title: line.words.clone(),
        items,
        fields: reading.fields(line),
        ..Among::default()
    }
}

/// Shows the month `row` is in.
fn go(now: &Now<'_>, row: Row) {
    if row.at != now.at {
        now.wish(Wish::See(row.at));
    }
}

/// Shows the thing of `row` at the right, in its month.
fn choose(now: &Now<'_>, reading: &Reading, row: Row) {
    if let Some(item) = here(now.picture, reading, row.item) {
        go(now, row);
        if now.thing != Some(item) {
            now.wish(Wish::Choose(item));
        }
    }
}

/// What `item` of what was sent is in `picture`: a thing that was made there may not be here, when
/// it is left, or be another in the row of those that were.
fn here(picture: &Picture, reading: &Reading, item: ItemId) -> Option<ItemId> {
    let base = &reading.base;
    if base.world.annals.knows(item) {
        return Some(item);
    }
    picture.view().item(base.view().item_name(item))
}

/// `TEN` of `rows`, in their order; others for each `turn`.
fn some<T: Copy>(rows: &[T], turn: usize) -> Vec<T> {
    // The same line and the same turn give the same ones: what a person saw they find again.
    let mut seed = turn as u64 ^ ((rows.len() as u64) << 32);
    let mut next = |below: usize| {
        seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        usize::try_from((z ^ (z >> 31)) % below as u64).unwrap_or(0)
    };
    let n = rows.len();
    let mut places: Vec<usize> = (0..n).collect();
    for i in 0..TEN.min(n) {
        let j = i + next(n - i);
        places.swap(i, j);
    }
    places.truncate(TEN);
    places.sort_unstable();
    places.into_iter().map(|p| rows[p]).collect()
}

/// The columns for the things of `line`.
fn columns(reading: &Reading, line: &Line, rows: &[Row]) -> Vec<Col> {
    let base = &reading.base;
    let view = base.view();
    let col = |of: Of, title: &str, width: f32| Col {
        of,
        title: title.to_owned(),
        width,
        // The first two say what every table has.
        grows: !matches!(of, Of::Name | Of::Said | Of::When),
        hint: String::new(),
    };
    let mut out = vec![col(Of::Name, "Name", 215.0)];
    if !line.parts.is_empty() {
        out.push(col(Of::Said, "Decision", 86.0));
    }
    let kind = rows.first().map(|r| (view.kind_of(r.item), r.at));
    let say = sayer(base, &view);
    let field = |f: NameId| kind.map_or_else(String::new, |(k, at)| say.field(k, f, at));
    match &line.shows {
        Shows::Words => out.push(col(Of::Did, "Change", 240.0)),
        Shows::Fields(all) => {
            out.extend(all.iter().map(|(a, b)| {
                let title = match (field(*a), field(*b)) {
                    (a, b) if a == b => b,
                    (a, b) => format!("{a} → {b}"),
                };
                Col {
                    of: Of::Field(*a, *b),
                    title,
                    width: 135.0,
                    grows: true,
                    hint: view.name(*b).to_owned(),
                }
            }));
        }
        Shows::Since(_) => out.extend([
            col(Of::Was, "Original", 90.0),
            col(Of::Sent, "Author's", 90.0),
            col(Of::Here, "Current", 110.0),
        ]),
        Shows::Fault(_) => out.extend([
            col(Of::Wrong, "Problem", 280.0),
            col(Of::When, "Status", 180.0),
        ]),
        Shows::Names => out.extend([
            col(Of::Names, "Refers to", 170.0),
            col(Of::What, "Kind", 110.0),
        ]),
        Shows::What => out.push(col(Of::What, "Kind", 110.0)),
    }
    out
}

fn sayer<'a>(base: &'a Picture, view: &'a lyceum_annals::View<'a>) -> Sayer<'a> {
    Sayer {
        view,
        words: &base.words,
        marked: false,
    }
}

impl Laid {
    fn mark(&self, reading: &Reading, row: &Row) -> Option<Mark> {
        Some(match reading.changed(row.share?).there {
            (false, _) => Mark::New,
            (true, false) => Mark::Gone,
            (true, true) => Mark::Changed,
        })
    }

    /// The parts that are the cells of `chosen`.
    fn parts(&self, reading: &Reading, chosen: &[Chosen]) -> Vec<Part> {
        let line = &reading.lines[self.line];
        let mut by: std::collections::BTreeMap<(usize, Option<NameId>), Vec<usize>> =
            std::collections::BTreeMap::new();
        for c in chosen {
            let of = c.columns.iter().filter_map(|c| self.columns.get(*c));
            let mut fields: Vec<Option<NameId>> = Vec::new();
            for col in of {
                match col.of {
                    Of::Field(a, b) => fields.extend([Some(a), Some(b)]),
                    _ => fields = vec![None],
                }
                if fields.last() == Some(&None) {
                    break;
                }
            }
            fields.sort_unstable();
            fields.dedup();
            for r in self.rows.iter().take(c.rows.1 + 1).skip(c.rows.0) {
                let Some((act, n)) = r.share else { continue };
                for f in &fields {
                    by.entry((act, f.or(r.field))).or_default().push(n);
                }
            }
        }
        let part = |((act, field), mut which): (_, Vec<usize>)| {
            which.sort_unstable();
            which.dedup();
            Part {
                act,
                which: Some(which),
                field,
                own: matches!(line.shows, Shows::Since(_)),
            }
        };
        by.into_iter().map(part).collect()
    }

    fn cell(&self, now: &Now<'_>, reading: &Reading, row: usize, column: usize) -> Cell<'static> {
        let (Some(r), Some(col)) = (self.rows.get(row), self.columns.get(column)) else {
            return Cell::new("").locked();
        };
        let name = reading.base.view().item_name(r.item).to_owned();
        let verdict = |field: Option<NameId>| {
            let of = now.judged.act(r.share?.0)?;
            let view = reading.base.view();
            of.of(&name, field.map(|f| view.name(f)))
        };
        if col.of == Of::Said {
            let Some(v) = verdict(r.field) else {
                return Cell::new("").locked();
            };
            let (words, mark, icon) = word(v.say);
            let cell = Cell::new("").chip(Chip::new(words).mark(mark).shape(icon));
            let cell = cell.locked();
            return if v.why.is_empty() {
                cell
            } else {
                cell.note(v.why.clone())
            };
        }
        let mut texts = self.texts.borrow_mut();
        let text = texts.entry((row, column));
        let text = text.or_insert_with(|| self.text(now, reading, r, col));
        let shown = text.now.as_ref().unwrap_or(&text.words);
        let cell = Cell::new(shown.clone()).locked();
        let field = match col.of {
            Of::Field(_, f) => Some(f),
            Of::Sent => r.field,
            _ => return cell,
        };
        let said = verdict(field).map(|v| v.say);
        if let Some(Say::Leave | Say::Ask) = said {
            let cell = Cell::new(text.words.clone()).locked().weak();
            if said == verdict(r.field).map(|v| v.say) {
                return cell;
            }
            let (words, mark, icon) = word(said.unwrap_or_default());
            return cell.chip(Chip::new(words).mark(mark).shape(icon));
        }
        match &text.now {
            Some(_) => cell.bold().mark(Mark::Changed).note(format!(
                "Accepted with edits. The author sent {}",
                text.words
            )),
            None => cell,
        }
    }

    fn text(&self, now: &Now<'_>, reading: &Reading, r: &Row, col: &Col) -> Text {
        let base = &reading.base;
        let view = base.view();
        let of = |words: String| Text {
            words: lyceum_annals::parcel::prose(&words).replace('\n', " "),
            now: None,
        };
        let since = || r.field.and_then(|f| reading.since.get(&(r.item, f)));
        let reads = |v: &Option<toml::Value>| {
            let name = r.field.map_or("", |f| view.name(f));
            base.words.reads(&view, r.item, r.at, name, v.as_ref())
        };
        match col.of {
            Of::Name => of(called(&view, &base.words, r.item, r.at)),
            Of::Said => Text::default(),
            Of::Was => of(since()
                .and_then(|t| t.since.as_ref())
                .map_or_else(String::new, |s| reads(&s.was))),
            Of::Sent => of(since().map_or_else(String::new, |t| reads(&t.now))),
            Of::Here => of(since().map_or_else(String::new, |t| reads(&t.was))),
            Of::Wrong | Of::When => {
                let Shows::Fault(i) = reading.lines[self.line].shows else {
                    return Text::default();
                };
                let fault = &reading.faults[i][r.n];
                of(if col.of == Of::Wrong {
                    fault.say(&view, base.refs(), &base.words)
                } else {
                    when(&base.world, &fault.months)
                })
            }
            Of::Names => {
                let all = base.refs().names(&view, &base.words, r.item, r.at);
                let changed = |i: ItemId| reading.touches(i);
                let mut names: Vec<String> = all
                    .into_iter()
                    .filter(|n| n.item.is_some_and(changed))
                    .map(|n| n.title)
                    .collect();
                names.sort_unstable();
                names.dedup();
                let more = names.len().saturating_sub(6);
                names.truncate(6);
                let more = if more > 0 {
                    format!(" and {} more", number(more))
                } else {
                    String::new()
                };
                of(format!("{}{more}", names.join(", ")))
            }
            Of::What => {
                let name = view.name_id("type");
                let kind = view.kind_of(r.item);
                let state = view.state(r.item, r.at);
                let state = if state.present {
                    state
                } else {
                    view.annals.state(r.item, r.at)
                };
                let word = word_of(&view, kind, &state, name);
                of(word.unwrap_or_else(|| draw::kind_word(&view.annals.schema, kind)))
            }
            Of::Did => {
                if let Some(words) = reading.made.get(&r.item) {
                    return of(words.clone());
                }
                let Some(share) = r.share else {
                    return Text::default();
                };
                of(brief(base, reading.changed(share)))
            }
            Of::Field(a, b) => {
                let Some(share) = r.share else {
                    return Text::default();
                };
                let words = turned(base, reading.changed(share), a, b);
                Text {
                    now: taken_as(now, base, r, b, &words),
                    ..of(words)
                }
            }
        }
    }
}

/// How the thing that changed as `c` says did, in a few words.
fn brief(base: &Picture, c: &Changed) -> String {
    let view = base.view();
    let states = [view.annals.state(c.item, c.at), view.state(c.item, c.at)];
    let a = Alike {
        kind: view.kind_of(c.item),
        at: c.at,
        shape: shape(&view, c),
        which: vec![0],
    };
    let (did, values) = sayer(base, &view).brief(&a, std::slice::from_ref(c), &states);
    match (values.is_empty(), did) {
        (true, did) => draw::capital(&did),
        (false, _) => values,
    }
}

/// The field `a` of the thing that changed as `c` says as it was, and `b` as it is.
fn turned(base: &Picture, c: &Changed, a: NameId, b: NameId) -> String {
    let view = base.view();
    let of = |f: NameId| c.fields.iter().find(|x| x.0 == f);
    let (was, now) = (of(a).and_then(|f| f.1), of(b).and_then(|f| f.2));
    let list = |v: Option<ValueId>| {
        v.is_some_and(|v| matches!(view.value(v), Val::List(_) | Val::Table(_)))
    };
    if list(was) && list(now) {
        // Of a list what became of its entries is told.
        let fields = c.fields.iter().filter(|f| f.0 == a || f.0 == b);
        let one = Changed {
            fields: fields.copied().collect(),
            ..c.clone()
        };
        let said = brief(base, &one);
        let kind = view.kind_of(c.item);
        let name = sayer(base, &view).field(kind, b, c.at);
        let own = said.strip_prefix(&format!("{name}: "));
        return draw::capital(own.unwrap_or(&said));
    }
    let states = [view.annals.state(c.item, c.at), view.state(c.item, c.at)];
    let reads = |f: NameId, v: ValueId, state: &State| {
        let place = (view.kind_of(c.item), state, c.at);
        base.read(&view, place, view.name(f), view.value(v)).text
    };
    match (was, now) {
        (Some(was), Some(now)) => {
            let (was, now) = (reads(a, was, &states[0]), reads(b, now, &states[1]));
            if was == now {
                format!("{was}{DIFFERENT}")
            } else {
                format!("{was} → {now}")
            }
        }
        (Some(was), None) => format!("{} → none", reads(a, was, &states[0])),
        (None, Some(now)) => format!("none → {}", reads(b, now, &states[1])),
        (None, None) => String::new(),
    }
}

/// What follows a value that reads as before and is written in another way.
const DIFFERENT: &str = ", different format";

/// What the field `f` of the thing of `r` was taken as, when that is something else than was sent
/// (`words`).
fn taken_as(now: &Now<'_>, base: &Picture, r: &Row, f: NameId, words: &str) -> Option<String> {
    let (sent, view) = (base.view(), now.picture.view());
    let item = view.item(sent.item_name(r.item))?;
    let state = view.state(item, r.at);
    if !state.present {
        return None;
    }
    let here = view.name_id(sent.name(f));
    let is = here.and_then(|f| state.get(f)).map(|s| view.value(s.value));
    let was = sent.state(r.item, r.at);
    let was = was.get(f).map(|s| sent.value(s.value));
    let same = match (is, was) {
        (Some(a), Some(b)) => tells_alike(now.schema(), a, b),
        (a, b) => a.is_none() && b.is_none(),
    };
    if same {
        return None;
    }
    let place = (view.kind_of(item), &state, r.at);
    let is = is.map_or_else(
        || "none".to_owned(),
        |v| now.picture.read(&view, place, sent.name(f), v).text,
    );
    let before = words
        .split_once(" → ")
        .or_else(|| words.split_once(DIFFERENT));
    Some(format!("{} → {is}", before.map_or("", |w| w.0)))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (which things of a line are shown to whoever looks at some of them)
    use super::*;

    #[test]
    fn some_at_random_are_the_same_ones_until_others_are_asked_for() {
        let all: Vec<usize> = (0..1000).collect();
        let first = some(&all, 1);
        assert_eq!(first.len(), TEN);
        assert!(first.is_sorted_by(|a, b| a < b), "{first:?}");
        assert_eq!(some(&all, 1), first);
        assert_ne!(some(&all, 2), first);
        assert_eq!(some(&all[..4], 1), [0, 1, 2, 3]);
    }
}
