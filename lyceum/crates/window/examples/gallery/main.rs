//! Every widget of the editor in one window, with the things of a small world made up for it.
//!
//! Without a word it opens the window. With `--pictures <folder>` it opens none, and writes what
//! would be seen in it, light and dark, on displays of scale 1 and 2.

mod asking;
mod data;
mod lines;
mod pictures;
mod rule;
mod stock;

use asking::Asked;
use data::{kinds_of, Creature, Weapon, KINDS, MATERIALS, TRAITS};
use egui::{pos2, vec2, Align, Key, Layout, Modifiers, Rect, TextureHandle};
use lyceum_widgets::field::{Answer, Field, FormState};
use lyceum_widgets::find::Words;
use lyceum_widgets::list::{finder, Entry, List, ListState};
use lyceum_widgets::menu;
use lyceum_widgets::months::{self, Month, Months, MonthsState};
use lyceum_widgets::palette::{Command, Palette, PaletteState};
use lyceum_widgets::question::{Question, QuestionState};
use lyceum_widgets::split::{Panes, Split};
use lyceum_widgets::table::{Cell, Edits, How, Table, TableState};
use lyceum_widgets::tick::tick;
use lyceum_widgets::toast::Toasts;
use lyceum_widgets::value::Whole;
use lyceum_widgets::{theme, Chip, Look, Mark, Offer};
use lyceum_window::{run, App, Frame, Options, Setup};

/// The weapons an act changed, as they were before each change.
type Before = Vec<(usize, Weapon)>;

/// A line of the creatures.
#[derive(Clone, Copy)]
enum Line {
    /// The kind of the ones below, and how many they are.
    Kind(&'static str, usize),
    Creature(usize),
}

/// What is chosen in the menu of a weapon.
enum Chosen {
    Mark(Option<Mark>),
    PutBack,
    GoTo(usize),
}

/// What is in the middle of the window.
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Weapons,
    Talk,
    Stock,
    Rule,
}

struct Gallery {
    page: Page,
    talk: lines::Talk,
    stock: stock::Stock,
    rule: rule::Rule,
    smithy: lines::Smithy,
    months: Vec<Month<'static>>,
    month: MonthsState,
    creatures: Vec<Creature>,
    pictures: Vec<TextureHandle>,
    typed: String,
    lines: Vec<Line>,
    list: ListState,
    question: String,
    asking: QuestionState,
    /// The question is given the keyboard.
    find: bool,
    weapons: Vec<Weapon>,
    /// The weapons the question was for, in the order they are shown in.
    order: Vec<usize>,
    table: TableState,
    form: FormState,
    panes: Panes,
    palette: PaletteState,
    toasts: Toasts,
    /// What was done, the last at the end, and the message that offers to undo it.
    done: Vec<(Option<u64>, Before)>,
}

impl Gallery {
    #[allow(clippy::unnecessary_wraps)] // what a window is opened with
    fn new(setup: &mut Setup<'_>) -> Result<Self, String> {
        theme::put_on(setup.ctx);
        let creatures = data::creatures();
        let pictures = creatures.iter().map(|c| picture(setup.ctx, c)).collect();
        Ok(Self {
            page: Page::Weapons,
            talk: lines::Talk::new(),
            stock: stock::Stock::new(),
            rule: rule::Rule::new(),
            smithy: lines::Smithy::new(),
            months: data::months(),
            month: MonthsState::at(42),
            lines: by_kind(&creatures),
            creatures,
            pictures,
            typed: String::new(),
            list: ListState::default(),
            question: String::new(),
            asking: QuestionState::default(),
            find: false,
            weapons: data::weapons(400_000),
            order: (0..400_000).collect(),
            table: TableState::default(),
            form: FormState::default(),
            panes: Panes::default(),
            palette: PaletteState::default(),
            toasts: Toasts::default(),
            done: Vec::new(),
        })
    }

    fn title(&mut self, ui: &mut egui::Ui) {
        let look = Look::of(ui);
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.label(egui::RichText::new("The Shattered Coast").font(theme::title()));
        let (_, room) = ui.allocate_space(vec2(440.0, 26.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(room));
        let answer = Question::new("question")
            .hint("Find weapons: a word, a kind, a mark")
            .offers(&asking::offers)
            .show(&mut child, &mut self.question, &mut self.asking);
        if answer.asked || (answer.response.changed() && self.question.is_empty()) {
            self.arrange();
        }
        if std::mem::take(&mut self.find) {
            answer.response.request_focus();
            ui.ctx().request_repaint();
        }
        let (found, all) = (grouped(self.order.len()), grouped(self.weapons.len()));
        let count = match self.order.len() == self.weapons.len() {
            true => format!("{all} weapons"),
            false => format!("{found} of {all} weapons"),
        };
        ui.label(egui::RichText::new(count).color(look.weak));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let send = egui::RichText::new("Send for Review")
                .font(theme::bold())
                .color(look.on_accent);
            ui.add(egui::Button::new(send).fill(look.accent));
            let _ = ui.button("Your changes (14)");
            if ui.button("Find a command").clicked() {
                self.palette.open();
            }
        });
    }

    fn creatures(&mut self, ui: &mut egui::Ui) {
        let inner = ui.max_rect().shrink2(vec2(8.0, 8.0));
        let mut top = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        let changed = finder(
            &mut top,
            "find",
            &mut self.typed,
            "Find a creature",
            &mut self.list,
        )
        .changed();
        let words = Words::new(&self.typed);
        if changed {
            let near = words.among(self.creatures.iter().map(|c| c.name));
            self.lines = if words.is_empty() {
                by_kind(&self.creatures)
            } else {
                near.into_iter().map(Line::Creature).collect()
            };
            self.list.go_to(0);
        }
        let rest = Rect::from_min_max(
            pos2(ui.max_rect().min.x, inner.min.y + 34.0),
            ui.max_rect().max,
        );
        let mut below = ui.new_child(egui::UiBuilder::new().max_rect(rest));
        List::new("creatures", self.lines.len())
            .two_lines()
            .icons()
            .many()
            .words(&words)
            .empty("No creature has these letters")
            .show(&mut below, &mut self.list, |row| {
                let i = match self.lines[row] {
                    Line::Kind(kind, n) => {
                        return Entry::new(kinds_of(kind)).note(n.to_string()).head();
                    }
                    Line::Creature(i) => i,
                };
                let c = &self.creatures[i];
                let entry = Entry::new(c.name)
                    .second(c.about.as_str())
                    .picture(self.pictures[i].id());
                match c.mark {
                    Some(m) => entry.mark(m),
                    None => entry,
                }
            });
    }

    fn page(&mut self, ui: &mut egui::Ui) {
        let whole = ui.max_rect();
        let top = Rect::from_min_size(whole.min, vec2(whole.width(), 32.0));
        let mut bar = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(top.shrink2(vec2(10.0, 4.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        for (page, words) in [
            (Page::Weapons, "Weapons"),
            (Page::Talk, "What the Gate Warden says"),
            (Page::Stock, "What is sold at the gate"),
            (Page::Rule, "A rule"),
        ] {
            bar.selectable_value(&mut self.page, page, words);
        }
        let mut rest = Rect::from_min_max(top.left_bottom(), whole.max);
        if self.page != Page::Weapons {
            rest = rest.shrink2(vec2(12.0, 6.0));
        }
        let mut below = ui.new_child(egui::UiBuilder::new().max_rect(rest));
        match self.page {
            Page::Weapons => self.table(&mut below),
            Page::Talk => {
                let area = egui::ScrollArea::vertical().auto_shrink(false);
                area.show(&mut below, |ui| self.talk.show(ui));
            }
            Page::Stock => self.stock.show(&mut below),
            Page::Rule => self.rule.show(&mut below),
        }
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        let columns = data::columns();
        let (weapons, order) = (&self.weapons, &self.order);
        let marks = |row: usize| weapons[order[row]].mark;
        let yours = |row: usize| weapons[order[row]].yours;
        let check = |_: usize, column: usize, typed: &str| match column {
            0 if typed.is_empty() => Err("a weapon needs a name".to_owned()),
            2 => data::place(&KINDS, typed)
                .map(|_| ())
                .ok_or_else(|| "no kind of weapon has this name".to_owned()),
            11 => data::place(&MATERIALS, typed)
                .map(|_| ())
                .ok_or_else(|| "no material has this name".to_owned()),
            _ => Weapon::numbers_of(column).map_or(Ok(()), |n| n.read(typed).map(|_| ())),
        };
        let offers = |_: usize, column: usize, typed: &str| {
            let names = match column {
                2 => asking::named(&KINDS, typed),
                11 => asking::named(&MATERIALS, typed),
                _ => Vec::new(),
            };
            names.into_iter().map(Offer::new).collect()
        };
        let answer = Table::new("weapons", &columns, order.len())
            .editable()
            .stuck(1)
            .marks(&marks)
            .washed(&yours)
            .check(&check)
            .offers(&offers)
            .empty("No weapon is what you asked for")
            .show(ui, &mut self.table, |row, column| {
                cell(&weapons[order[row]], order[row], column)
            });
        let Some(&row) = self.order.get(self.table.cursor().0) else {
            return;
        };
        let chosen = menu::on(&answer.response, |ui| {
            let mut chosen = None;
            let w = &self.weapons[row];
            let changed = w.first.is_some();
            for (words, mark) in [
                ("Removed this month", Mark::Gone),
                ("Added later", Mark::Later),
            ] {
                let mut on = w.mark == Some(mark);
                if tick(ui, &mut on, words).changed() {
                    chosen = Some(Chosen::Mark(on.then_some(mark)));
                }
            }
            ui.separator();
            let back = egui::Button::new("Revert Its Values");
            if ui.add_enabled(changed, back).clicked() {
                chosen = Some(Chosen::PutBack);
            }
            menu::submenu(ui, "Go to", |ui| {
                for (words, keys, row) in [
                    ("The first weapon", "Ctrl+Home", 0),
                    ("The last weapon", "Ctrl+End", self.order.len() - 1),
                ] {
                    let line = egui::Button::new(words).shortcut_text(keys);
                    if ui.add(line).clicked() {
                        chosen = Some(Chosen::GoTo(row));
                    }
                }
            });
            chosen
        });
        let before = self.weapons[row].clone();
        match chosen.flatten() {
            Some(Chosen::Mark(mark)) => self.weapons[row].mark = mark,
            Some(Chosen::PutBack) => self.weapons[row].put_back(),
            Some(Chosen::GoTo(row)) => self.table.go_to_row(row),
            None => {}
        }
        self.keep(row, before);
        if answer.sorted {
            self.arrange();
        }
        if let Some(edits) = answer.edits {
            self.take(edits);
        }
    }

    /// Finds the weapons that are asked for, and puts them in the order that is.
    fn arrange(&mut self) {
        let weapons = &self.weapons;
        let asked = Asked::new(&self.question);
        let all = 0..weapons.len();
        self.order = all.filter(|i| asked.is_for(&weapons[*i])).collect();
        let Some(sort) = &self.table.sort else { return };
        let columns = data::columns();
        let Some(column) = columns.iter().position(|c| c.key() == sort.key) else {
            return;
        };
        self.order.sort_by(|a, b| {
            let (x, y) = (&weapons[*a], &weapons[*b]);
            let by = match column {
                0 => x.name.cmp(&y.name),
                1 => a.cmp(b),
                2 => KINDS[x.kind].cmp(KINDS[y.kind]),
                3..=10 => x.numbers[column - 3].cmp(&y.numbers[column - 3]),
                11 => MATERIALS[x.material].cmp(MATERIALS[y.material]),
                _ => x.since.cmp(y.since),
            };
            if sort.down {
                by.reverse()
            } else {
                by
            }
        });
    }

    /// Takes what was typed into the table, and offers to undo it.
    fn take(&mut self, edits: Edits) {
        let mut before = Before::new();
        for e in &edits.cells {
            let row = self.order[e.row];
            before.push((row, self.weapons[row].clone()));
            self.weapons[row].set(e.column, &e.text);
        }
        let n = edits.cells.len();
        if !edits.refused.is_empty() {
            let why = &edits.refused[0].why;
            self.toasts.warn(format!(
                "{} values found no place: {why}",
                edits.refused.len()
            ));
        }
        if n > 0 {
            let how = match edits.how {
                How::Typed => "changed",
                How::Pasted => "pasted",
                How::Filled => "filled down",
                How::Emptied => "emptied",
            };
            // One value is seen where it was typed: nothing more is said of it.
            let toast = (n > 1).then(|| self.toasts.undoable(format!("{n} values {how}")));
            self.done.push((toast, before));
        }
    }

    /// Remembers what a weapon was, when it is another now.
    fn keep(&mut self, row: usize, before: Weapon) {
        if self.weapons[row] != before {
            self.done.push((None, vec![(row, before)]));
        }
    }

    fn form(&mut self, ui: &mut egui::Ui) {
        let look = Look::of(ui);
        let Some(&row) = self.order.get(self.table.cursor().0) else {
            return;
        };
        let before = self.weapons[row].clone();
        let w = &self.weapons[row];
        self.form.about((row, self.month.now));
        let inner = ui.max_rect().shrink2(vec2(6.0, 10.0));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.spacing_mut().interact_size.y = 0.0;
        ui.horizontal(|ui| {
            ui.add_space(theme::PAD);
            ui.label(egui::RichText::new(&w.name).font(theme::title()));
            if let Some(mark) = w.mark {
                ui.add(Chip::of(mark));
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(theme::PAD);
            let words = format!(
                "{} {}, as it stands in {}",
                KINDS[w.kind],
                Weapon::number(row),
                self.months[self.month.now].name()
            );
            ui.label(egui::RichText::new(words).color(look.weak));
        });
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .id_salt(("form", row))
            .auto_shrink(false)
            .show(&mut ui, |ui| self.lines_of(ui, row));
        self.keep(row, before);
    }

    /// All there is to say of a weapon, line by line.
    fn lines_of(&mut self, ui: &mut egui::Ui, row: usize) {
        let w = &mut self.weapons[row];
        let form = &mut self.form;
        part(
            w,
            Field::new("name", "Name"),
            |w| &mut w.name,
            String::clone,
            |field, name| field.text(ui, form, name),
        );
        part(
            w,
            Field::new("kind", "Kind"),
            |w| &mut w.kind,
            |kind| KINDS[*kind].to_owned(),
            |field, kind| field.one_of(ui, form, *kind, &KINDS),
        );
        part(
            w,
            Field::new("material", "Material").hint("What it is made of. Smiths ask for it."),
            |w| &mut w.material,
            |material| MATERIALS[*material].to_owned(),
            |field, material| field.one_of(ui, form, *material, &MATERIALS),
        );
        let creatures = &self.creatures;
        let offers = |typed: &str| {
            let near = Words::new(typed).among(creatures.iter().map(|c| c.name));
            let offer = |i: usize| Offer::new(creatures[i].name).note(creatures[i].kind);
            near.into_iter().map(offer).collect()
        };
        let place = |typed: &str| {
            let same = |c: &Creature| c.name.eq_ignore_ascii_case(typed.trim());
            creatures.iter().position(same)
        };
        let check = |typed: &str| match place(typed) {
            Some(_) => Ok(()),
            None => Err("no creature has this name".to_owned()),
        };
        let mut go = None;
        part(
            w,
            Field::new("carrier", "Carried by"),
            |w| &mut w.carrier,
            |carrier| creatures[*carrier].name.to_owned(),
            |field, carrier| {
                let field = field.offers(&offers).check(&check);
                let a = field.thing(ui, form, creatures[*carrier].name);
                go = a.go.then_some(*carrier);
                Answer {
                    set: a.set.as_deref().and_then(place),
                    response: a.response,
                    emptied: a.emptied,
                    put_back: a.put_back,
                    asked: a.asked,
                    go: a.go,
                    pictures: a.pictures,
                    here: a.here,
                    room: a.room,
                }
            },
        );
        if let Some(carrier) = go {
            self.typed.clear();
            self.lines = by_kind(creatures);
            let is_it = |l: &Line| matches!(l, Line::Creature(i) if *i == carrier);
            self.list
                .go_to(self.lines.iter().position(is_it).unwrap_or(0));
        }
        for column in 3..=10 {
            let columns = data::columns();
            let Some(kind) = Weapon::numbers_of(column) else {
                continue;
            };
            part(
                w,
                Field::new(columns[column].key(), columns[column].title()),
                |w| &mut w.numbers[column - 3],
                |number| kind.show(*number),
                |field, number| {
                    let until = Chip::new("Until Feb 2005, then 300").mark(Mark::Later);
                    let field = match column {
                        8 => field.from(until),
                        _ => field,
                    };
                    field.whole(ui, form, *number, &kind)
                },
            );
        }
        part(
            w,
            Field::new("traits", "Traits"),
            |w| &mut w.traits,
            |traits| {
                let has = TRAITS.iter().filter(|t| traits & t.1 != 0).map(|t| t.0);
                has.collect::<Vec<_>>().join(", ")
            },
            |field, traits| field.flags(ui, form, *traits, &TRAITS),
        );
        part(
            w,
            Field::new("sold", "Sold in shops"),
            |w| &mut w.sold,
            |sold| if *sold { "Yes" } else { "No" }.to_owned(),
            |field, sold| field.yes_no(ui, form, *sold),
        );
        Field::new("picture", "Picture")
            .from(Chip::new(format!("From {}", w.since)))
            .whole(
                ui,
                form,
                0x0600_104E + i64::try_from(row).unwrap_or(0),
                &Whole::new().hex(),
            );
        Field::new("number", "Number").locked().whole(
            ui,
            form,
            i64::try_from(Weapon::number(row)).unwrap_or(0),
            &Whole::new(),
        );
        part(
            w,
            Field::new("words", "Text"),
            |w| &mut w.words,
            String::clone,
            |field, words| field.long_text(ui, form, words),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let look = Look::of(ui);
            ui.add_space(theme::PAD);
            ui.label(egui::RichText::new("Made from").color(look.weak));
            let many = self.smithy.len().to_string();
            ui.label(egui::RichText::new(many).color(look.faint));
        });
        self.smithy.show(ui);
    }

    fn commands(&mut self, ctx: &egui::Context) {
        let ctrl = Modifiers::COMMAND;
        let mut commands = vec![
            Command::new("save", "Save Your Changes")
                .group("Your Changes")
                .keys(ctrl, Key::S),
            Command::new("undo", "Undo")
                .group("Your Changes")
                .keys(ctrl, Key::Z),
            Command::new("send", "Send for Review").group("Your Changes"),
            Command::new("find", "Find Weapons")
                .group("World")
                .keys(ctrl, Key::F),
            Command::new("next", "Next Month")
                .group("Month")
                .keys(ctrl, Key::PageDown),
            Command::new("last", "Previous Month")
                .group("Month")
                .keys(ctrl, Key::PageUp),
            Command::new("ahead", "Look Ahead to a Later Month").group("Month"),
            Command::new("back", "Revert Field").group("Weapon"),
            Command::new("out", "Remove Weapon")
                .group("Weapon")
                .keys(ctrl, Key::Delete),
            Command::new("copy", "Duplicate Weapon").group("Weapon"),
            Command::new("light", "Switch Light / Dark Theme")
                .group("Window")
                .keys(ctrl | Modifiers::SHIFT, Key::L),
            Command::new("columns", "Reset Columns").group("Window"),
            Command::new("launch", "Play This Month")
                .group("World")
                .keys(Modifiers::NONE, Key::F5),
        ];
        if self.done.is_empty() {
            commands[1] = commands[1].clone().not_now("Nothing to undo");
        }
        let chosen = Palette::new(&commands).show(ctx, &mut self.palette);
        match chosen.map(|i| commands[i].name().to_owned()).as_deref() {
            Some("undo") => {
                if let Some((_, before)) = self.done.pop() {
                    self.undo(before);
                }
            }
            Some("find") => {
                self.find = true;
                ctx.request_repaint();
            }
            Some("next") => self.month.now = (self.month.now + 1).min(self.months.len() - 1),
            Some("last") => self.month.now = self.month.now.saturating_sub(1),
            Some("light") => {
                let dark = ctx.theme() == egui::Theme::Dark;
                ctx.set_theme(if dark {
                    egui::Theme::Light
                } else {
                    egui::Theme::Dark
                });
            }
            Some(other) => self
                .toasts
                .say(format!("The gallery only shows \u{201c}{other}\u{201d}")),
            None => {}
        }
    }

    fn undo(&mut self, before: Before) {
        for (row, weapon) in before.into_iter().rev() {
            self.weapons[row] = weapon;
        }
    }
}

impl App for Gallery {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut Frame<'_>) {
        let whole = ui.max_rect();
        let look = Look::of(ui);
        ui.painter().rect_filled(whole, 0.0, look.panel);
        let top =
            Rect::from_min_size(whole.min, vec2(whole.width(), 40.0)).shrink2(vec2(12.0, 6.0));
        let mut bar = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(top)
                .layout(Layout::left_to_right(Align::Center)),
        );
        self.title(&mut bar);
        let strip = Rect::from_min_size(
            pos2(whole.min.x + 12.0, whole.min.y + 40.0),
            vec2(whole.width() - 24.0, months::HEIGHT + 4.0),
        );
        let mut line = ui.new_child(egui::UiBuilder::new().max_rect(strip));
        Months::new("months", &self.months).show(&mut line, &mut self.month);

        let rest = Rect::from_min_max(pos2(whole.min.x, strip.max.y), whole.max);
        let mut below = ui.new_child(egui::UiBuilder::new().max_rect(rest));
        let mut panes = std::mem::take(&mut self.panes);
        Split::across()
            .pane("creatures", 268.0)
            .rest("page")
            .pane("form", 430.0)
            .show(&mut below, &mut panes, |ui, name| match name {
                "creatures" => self.creatures(ui),
                "page" => self.page(ui),
                _ => self.form(ui),
            });
        self.panes = panes;

        let ctx = ui.ctx().clone();
        self.commands(&ctx);
        if let Some(id) = self.toasts.show(&ctx) {
            if let Some(at) = self.done.iter().position(|(t, _)| *t == Some(id)) {
                let (_, before) = self.done.remove(at);
                self.undo(before);
            }
        }
    }
}

/// A number with its digits in groups of three.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// The creatures under their kinds.
fn by_kind(creatures: &[Creature]) -> Vec<Line> {
    let mut kinds: Vec<&'static str> = creatures.iter().map(|c| c.kind).collect();
    kinds.sort_unstable();
    kinds.dedup();
    let mut lines = Vec::new();
    for kind in kinds {
        let these = (0..creatures.len()).filter(|i| creatures[*i].kind == kind);
        let these: Vec<Line> = these.map(Line::Creature).collect();
        lines.push(Line::Kind(kind, these.len()));
        lines.extend(these);
    }
    lines
}

/// The line of one part of a weapon, which `show` draws and `words` tells: it says where the value
/// is from, or what it was before the month.
fn part<'a, T: Clone + PartialEq>(
    w: &mut Weapon,
    field: Field<'a>,
    part: impl Fn(&mut Weapon) -> &mut T,
    words: impl Fn(&T) -> String,
    show: impl FnOnce(Field<'a>, &T) -> Answer<T>,
) {
    let now = part(w).clone();
    let first = w.first.as_mut().map(|f| part(f).clone());
    let was = first.filter(|f| *f != now);
    let field = match &was {
        Some(was) => field.was(words(was)).from(Chip::brief(Mark::Changed)),
        None => field.from(Chip::new(format!("From {}", w.since))),
    };
    let answer = show(field, &now);
    if let Some(new) = was.filter(|_| answer.put_back).or(answer.set) {
        w.change(|w| *part(w) = new);
    }
}

fn cell(w: &Weapon, row: usize, column: usize) -> Cell<'_> {
    let number = |v: i64, unit: &str| {
        let shown = if unit.is_empty() {
            v.to_string()
        } else {
            format!("{v} {unit}")
        };
        let cell = Cell::new(shown).value(v.to_string());
        match w.was(|w| w.numbers[column - 3]) {
            Some(before) => cell
                .mark(Mark::Changed)
                .note(format!("{before} from {}", w.since)),
            None => cell,
        }
    };
    let changed = |other: fn(&Weapon, &Weapon) -> bool| {
        let first = w.first.as_deref();
        first.is_some_and(|f| other(f, w)).then_some(Mark::Changed)
    };
    let word = |word, mark: Option<Mark>| match mark {
        Some(mark) => Cell::new(word).mark(mark),
        None => Cell::new(word),
    };
    match column {
        0 => word(w.name.as_str(), changed(|a, b| a.name != b.name)),
        1 => Cell::new(Weapon::number(row).to_string()).weak().locked(),
        2 => word(KINDS[w.kind], changed(|a, b| a.kind != b.kind)),
        3..=10 => number(
            w.numbers[column - 3],
            match column {
                4 => "%",
                7 => "lb",
                _ => "",
            },
        ),
        11 => word(
            MATERIALS[w.material],
            changed(|a, b| a.material != b.material),
        ),
        _ => {
            let chip = match w.mark {
                Some(m) => Chip::brief(m),
                None if w.first.is_some() => Chip::brief(Mark::Changed),
                None => return Cell::new(format!("From {}", w.since)).weak().locked(),
            };
            Cell::new("").chip(chip).locked()
        }
    }
}

/// A picture for a creature: a disc in its color on a darker ground.
fn picture(ctx: &egui::Context, c: &Creature) -> TextureHandle {
    let side = 32;
    let pixels = (0..side * side)
        .map(|i| {
            let (x, y) = ((i % side) as f32 - 15.5, (i / side) as f32 - 15.5);
            let disc = (12.0 - (x * x + y * y).sqrt()).clamp(0.0, 1.0);
            let light = 0.45 + 0.55 * disc * (1.0 - (x + y) / 50.0);
            #[allow(clippy::cast_possible_truncation)] // no brighter than the color
            let [r, g, b] = c.color.map(|v| (f32::from(v) * light) as u8);
            egui::Color32::from_rgb(r, g, b)
        })
        .collect();
    ctx.load_texture(
        c.name,
        egui::ColorImage::new([side, side], pixels),
        egui::TextureOptions::LINEAR,
    )
}

fn main() -> Result<(), String> {
    let mut words = std::env::args().skip(1);
    match (words.next().as_deref(), words.next()) {
        (None, _) => run(
            Options {
                title: "The Shattered Coast".to_owned(),
                size: [1600.0, 900.0],
                ..Options::default()
            },
            Gallery::new,
        ),
        (Some("--pictures"), Some(folder)) => pictures::all(std::path::Path::new(&folder)),
        _ => Err("give nothing, or --pictures and a folder".to_owned()),
    }
}
