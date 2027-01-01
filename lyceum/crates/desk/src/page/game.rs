//! The rules the game is played by in a month: which of its systems are on, what its formulas do,
//! how its characters start, and the server's own properties. Each is told with who says so and
//! since when, and is changed where it reads.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{Rect, Ui};
use lyceum_annals::laws::{self, Law, Says, Sort};
use lyceum_annals::tell::count;
use lyceum_annals::typing::Around;
use lyceum_annals::words::Spot;
use lyceum_annals::{Act, Read, Val, View};
use lyceum_widgets::question::{Question, QuestionState};
use lyceum_widgets::table::{Cell, Column, Edits, Table, TableState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::{Mark, Offer};

use crate::doer::Picture;
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::starts;

/// So many of the steps of a rule are told.
const STEPS: usize = 12;
/// So many of the places characters start at are named, and how high a line that does is.
const NAMED: usize = 5;
const LINE: f32 = 22.0;
/// The column that reads what a rule is.
const VALUE: usize = 1;

/// Which rules are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Which {
    /// Those the world, its patches or its era say anything of.
    #[default]
    All,
    /// Those the month made something else.
    Changed,
    /// Those the person changed.
    Yours,
}

/// The page of the game's rules.
#[derive(Debug, Default)]
pub(crate) struct Game {
    pub which: Which,
    sort: Option<Sort>,
    /// What is looked for in their names and in what they are for.
    text: String,
    question: QuestionState,
    book: Slot<(usize, u64), Vec<Line>>,
    table: TableState,
    /// The rule the cursor is on.
    on: Option<String>,
}

/// A rule as it is told.
#[derive(Debug)]
struct Line {
    name: String,
    title: String,
    sort: Sort,
    shown: String,
    /// What is typed for it as it is.
    plain: String,
    /// What it was, and what it will be.
    note: String,
    since: String,
    /// All that ever happens to it.
    story: String,
    about: String,
    /// The world, a patch or the era says something of it.
    said: bool,
    changed: bool,
    yours: bool,
}

impl Game {
    pub fn new(which: Which) -> Self {
        Self {
            which,
            ..Self::default()
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let (picture, at) = (Arc::clone(now.picture), now.at);
        let key = (at, picture.revision);
        // The rows stay as they are while one of them is typed into.
        if !self.table.is_typing() || self.book.get().is_none() {
            self.book.want(now.jobs, &key, move || book(&picture, at));
        }
        let (bar, rest) = draw::cut(ui.max_rect(), 30.0);
        let there = self.book.key().is_some_and(|k| k.0 == at);
        let Some(all) = self.book.get().filter(|_| there) else {
            let mut ui = draw::line(ui, bar.shrink2(egui::vec2(PAD, 2.0)));
            draw::weak(&mut ui, "Loading…");
            return;
        };
        let shown = rows(all, self.which, self.sort, &self.text);
        let (which, sort) = head(
            ui,
            bar,
            now,
            all,
            (self.which, self.sort),
            (&mut self.text, &mut self.question),
        );
        if (which, sort) != (self.which, self.sort) {
            (self.which, self.sort) = (which, sort);
            ui.ctx().request_repaint();
        }
        // The cursor stays on its rule.
        let on = (self.on.as_ref()).and_then(|n| shown.iter().position(|l| l.name == *n));
        if let Some(row) = on.filter(|r| *r != self.table.cursor().0) {
            self.table.go_to_row(row);
        }
        // Of the one rule that is about places, they are told and shown.
        let is_start = self.on.as_deref() == Some(starts::RULE);
        let room = if is_start { 2.0 * LINE + PAD } else { 0.0 };
        let (rest, foot) = draw::cut(rest, rest.height() - room);
        if is_start {
            places(ui, now, foot);
        }
        let mut below = draw::area(ui, rest);
        let moved = table(&mut below, now, &shown, &mut self.table);
        if moved || self.on.is_none() {
            self.on = shown.get(self.table.cursor().0).map(|l| l.name.clone());
        }
    }
}

/// Says where characters start, and leads there.
fn places(ui: &mut Ui, now: &Now<'_>, rect: Rect) {
    let look = Look::of(ui);
    let edge = egui::Stroke::new(1.0, look.line);
    ui.painter().hline(rect.x_range(), rect.min.y + 0.5, edge);
    let (first, second) = draw::cut(rect.shrink2(egui::vec2(PAD + 2.0, PAD * 0.5)), LINE);
    let mut ui = draw::area(ui, rect);
    let mut line = draw::line(&mut ui, first);
    let mut sight = now.sight.borrow_mut();
    let starts = match sight.starts(now) {
        None => {
            draw::weak(&mut line, "Loading starting locations…");
            return;
        }
        Some(None) => {
            let words = "Starting locations come from the DAT files, which are missing.";
            draw::weak(&mut line, words);
            return;
        }
        Some(Some(starts)) => starts,
    };
    line.spacing_mut().item_spacing.x = 12.0;
    let words = format!("Starting locations: {}", starts.names(NAMED));
    let all = starts.names(usize::MAX);
    draw::say(&mut line, words, theme::text(), look.text).on_hover_text(all);
    if draw::link(&mut line, "Show on Map").clicked() {
        now.wish(Wish::Starts);
    }
    let mut line = draw::line(&mut ui, second);
    draw::weak(&mut line, starts.says(now));
}

/// Those of `all` that are asked for.
fn rows<'l>(all: &'l [Line], which: Which, sort: Option<Sort>, text: &str) -> Vec<&'l Line> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let is = |l: &&Line| {
        let asked = match which {
            // The server's own are many: they are there for who asks for them.
            Which::All => l.said || l.yours || sort == Some(Sort::Server) || !words.is_empty(),
            Which::Changed => l.changed,
            Which::Yours => l.yours,
        };
        let says = |w: &String| {
            let all = [&l.title, &l.name, &l.about, &l.shown];
            all.iter().any(|t| t.to_lowercase().contains(w))
        };
        asked && sort.is_none_or(|s| s == l.sort) && words.iter().all(says)
    };
    all.iter().filter(is).collect()
}

/// The line over the table: which rules are shown, and a place to look for one.
fn head(
    ui: &mut Ui,
    rect: Rect,
    now: &Now<'_>,
    all: &[Line],
    (mut which, mut sort): (Which, Option<Sort>),
    (text, question): (&mut String, &mut QuestionState),
) -> (Which, Option<Sort>) {
    let mut ui = draw::line(ui, rect.shrink2(egui::vec2(PAD, 2.0)));
    ui.spacing_mut().item_spacing.x = 4.0;
    let many = |which, sort| rows(all, which, sort, text).len();
    let here = format!("In {}", now.month(now.at));
    for (one, words, mark) in [
        (Which::All, here.as_str(), None),
        (Which::Changed, "Changed", Some(Mark::Changed)),
        (Which::Yours, "Your changes", None),
    ] {
        let n = many(one, sort);
        if n == 0 && one != Which::All && one != which {
            continue;
        }
        if draw::choice(&mut ui, words, n, one == which, mark).clicked() {
            which = one;
        }
    }
    ui.add_space(12.0);
    for one in Sort::ALL {
        let n = many(which, Some(one));
        if n == 0 && sort != Some(one) {
            continue;
        }
        let words = match one {
            Sort::Own => "Characters and loot",
            Sort::System => "Systems",
            Sort::Formula => "Formulas",
            Sort::Server => "Server",
        };
        if draw::choice(&mut ui, words, n, sort == Some(one), None).clicked() {
            sort = (sort != Some(one)).then_some(one);
        }
    }
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let width = ui.available_width().min(240.0);
        if width > 80.0 {
            ui.set_max_width(width);
            let find = Question::new("find a rule").hint("Search rules");
            find.show(ui, text, question);
        }
    });
    (which, sort)
}

/// The rules `lines` in a table a person types into. Whether the cursor went to another cell.
fn table(ui: &mut Ui, now: &Now<'_>, lines: &[&Line], state: &mut TableState) -> bool {
    let columns = [
        Column::new("rule", "Rule").width(270.0).unsorted(),
        Column::new("is", now.short(now.at)).width(230.0).unsorted(),
        Column::new("since", "Since").width(100.0).unsorted(),
        Column::new("about", "Description").width(900.0).unsorted(),
    ];
    let marks = |row: usize| lines[row].changed.then_some(Mark::Changed);
    let mine = |row: usize| lines[row].yours;
    let check = |row: usize, _: usize, text: &str| typed(now, &lines[row].name, text).map(|_| ());
    let offers = |row: usize, _: usize, text: &str| offers(now, &lines[row].name, text);
    let answer = Table::new("rules", &columns, lines.len())
        .editable()
        .stuck(1)
        .marks(&marks)
        .washed(&mine)
        .check(&check)
        .offers(&offers)
        .empty("No matching rules")
        .show(ui, state, |row, column| {
            let l = lines[row];
            match column {
                0 => Cell::new(&*l.title).note(&*l.about).locked(),
                VALUE => {
                    let cell = Cell::new(&*l.shown).value(&*l.plain);
                    let cell = if l.changed {
                        cell.mark(Mark::Changed)
                    } else {
                        cell
                    };
                    let cell = if l.yours { cell.bold() } else { cell };
                    let cell = if now.is_others() { cell.locked() } else { cell };
                    if l.note.is_empty() {
                        cell
                    } else {
                        cell.note(&*l.note)
                    }
                }
                2 => Cell::new(&*l.since).note(&*l.story).weak().locked(),
                _ => Cell::new(&*l.about).note(&*l.about).weak().locked(),
            }
        });
    now.hands.first_typed(answer.response.id);
    if let Some(edits) = answer.edits {
        take(now, lines, &edits);
    }
    answer.moved || answer.response.clicked()
}

/// Nothing of the row a rule is in says what another of its fields may be.
fn alone<'v>(_: &str) -> Option<Val<'v>> {
    None
}

/// The value a person means by `text` for the rule `name`.
fn typed(now: &Now<'_>, name: &str, text: &str) -> Result<Option<toml::Value>, String> {
    let view = now.view();
    let kind = laws::kind(view.annals).ok_or("this world has no era features or rules")?;
    let spot = Spot::whole(kind, name);
    (now.picture.words).typed(&view, spot, text, &alone, now.at)
}

/// What a person may mean by `text` for the rule `name`.
fn offers(now: &Now<'_>, name: &str, text: &str) -> Vec<Offer<'static>> {
    let view = now.view();
    let Some(kind) = laws::kind(view.annals) else {
        return Vec::new();
    };
    let around = Around {
        row: &alone,
        at: now.at,
        counts: None,
        most: 40,
    };
    let all = (now.picture.words).offers(&view, Spot::whole(kind, name), text, around);
    let one = |o: lyceum_annals::typing::Offer| Offer::new(o.text).value(o.plain);
    all.into_iter().map(one).collect()
}

/// Does what was typed, pasted, filled or emptied.
fn take(now: &Now<'_>, lines: &[&Line], edits: &Edits) {
    let view = now.view();
    if let Some(r) = edits.refused.first() {
        now.wish(Wish::Warn(format!(
            "{} couldn't be set: {}",
            count(edits.refused.len(), "value"),
            r.why
        )));
    }
    let turns = edits.cells.iter().filter_map(|e| {
        let name = &lines.get(e.row)?.name;
        let value = typed(now, name, &e.text).ok()?;
        laws::turn(&view, now.at, name, value)
    });
    if let Some(what) = laws::set(&view, now.at, turns.collect()) {
        now.act(what, false);
    }
}

/// Where the game itself makes the one rule `act` sets something else, and what: a patch, an era, or
/// the world's own rules. Nothing of an act that isn't about a rule, or where nothing ever does.
pub(crate) fn news(now: &Now<'_>, act: &Act) -> Option<(usize, String)> {
    let annals = &now.world.annals;
    let name = laws::only(annals, &act.what)?;
    let next = laws::called(annals, name).next(annals.layer(&act.month)?)?;
    let (at, kind) = (usize::from(next.from), laws::kind(annals)?);
    let spot = Spot::whole(kind, name);
    let view = now.view();
    let is = next.value.map(|v| {
        let words = &now.picture.words;
        words.shown(&view, spot, v, &alone, at).text
    });
    Some((at, is.unwrap_or_else(|| "none".to_owned())))
}

/// Every rule of the game as the month at `at` has it.
fn book(picture: &Picture, at: usize) -> Vec<Line> {
    let view = picture.view();
    let Some(kind) = laws::kind(view.annals) else {
        return Vec::new();
    };
    let item = laws::item(&view);
    let own = item.map(|i| (i, view.state(i, at)));
    let mut out: Vec<Line> = laws::all(&view)
        .into_iter()
        .map(|law| {
            let mine = own.as_ref().and_then(|(item, s)| {
                let name = view.name_id(&law.name)?;
                let stands = s.get(name).filter(|_| s.present)?;
                (picture.work).act_of(*item, usize::from(stands.layer), Some(name))
            });
            line(picture, &view, kind, &law, at, mine.is_some())
        })
        .collect();
    // Those of one name are told apart by their fields.
    let mut called: BTreeMap<String, usize> = BTreeMap::new();
    for l in &out {
        *called.entry(l.title.clone()).or_default() += 1;
    }
    for l in out.iter_mut().filter(|l| called[&l.title] > 1) {
        l.title = format!("{} ({})", l.title, l.name);
    }
    out.sort_by(|a, b| (a.sort, &a.title).cmp(&(b.sort, &b.title)));
    out
}

fn line(
    picture: &Picture,
    view: &View<'_>,
    kind: u8,
    law: &Law<'_>,
    at: usize,
    yours: bool,
) -> Line {
    let schema = &view.annals.schema;
    let spot = Spot::whole(kind, &law.name);
    let reads = |v: Option<Val<'_>>, at: usize| {
        let word = v.map(|v| picture.words.shown(view, spot, v, &alone, at).text);
        word.filter(|w| !w.is_empty())
            .unwrap_or_else(|| "none".to_owned())
    };
    let month = |at: usize| picture.world.months[at].name.as_str();
    let is = law.at(at);
    let mut note = Vec::new();
    if let Some(was) = law.was(at) {
        note.push(format!("Was {} before {}", reads(was.value, at), month(at)));
    }
    if let Some(next) = law.next(at) {
        let from = usize::from(next.from);
        note.push(format!(
            "Becomes {} in {}",
            draw::capital(&reads(next.value, from)),
            month(from)
        ));
    }
    if yours {
        note.push("Changed by you".to_owned());
    }
    let mut story: Vec<String> = law
        .steps
        .iter()
        .map(|s| {
            let from = usize::from(s.from);
            let who = match s.says {
                Says::Server => "server default",
                Says::Era => "era default",
                Says::Patch => "changed by the patch",
                Says::World => "set by this world",
            };
            let mut told = format!("{}: {}, {who}", month(from), reads(s.value, from));
            if let Some(k) = laws::known(view.annals, &law.name, s) {
                match k.sure.as_str() {
                    "" => {}
                    "dated" => told.push_str(", according to a web page from the time"),
                    sure => told.push_str(&format!(" ({sure})")),
                }
                if !k.notes.is_empty() {
                    told.push_str(&format!(". {}", k.notes));
                }
            }
            told
        })
        .collect();
    if story.len() > STEPS {
        let rest = story.split_off(STEPS - 1).len();
        story.push(format!("and {rest} more"));
    }
    let since = picture.world.months[law.since(at)].short.clone();
    // One of a numbered table is told by its table too.
    let title = match law.name.rsplit_once('.') {
        Some((table, n)) if n.parse::<u32>().is_ok() => format!("{} {n}", schema.word(table)),
        _ => schema.word(&law.name),
    };
    let table = law.name.split('.').next().unwrap_or_default();
    let about = schema
        .about(kind, &law.name)
        .or_else(|| schema.about(kind, table));
    let plain = is
        .value
        .map_or_else(String::new, |v| picture.words.plain(view, spot, v, &alone));
    Line {
        title,
        sort: Sort::of(&law.name),
        shown: is.value.map_or_else(String::new, |v| reads(Some(v), at)),
        plain,
        note: note.join("\n"),
        since,
        story: story.join("\n"),
        about: about.unwrap_or_default().to_owned(),
        said: law
            .steps
            .iter()
            .any(|s| s.says != Says::Server && s.value.is_some()),
        changed: law.was(at).is_some(),
        yours,
        name: law.name.clone(),
    }
}
