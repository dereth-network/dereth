//! A list for as many entries as there are: one line or two to an entry, a picture or a shape
//! before it, a chip behind it, and the words that were looked for standing out.
//!
//! The program says how many entries there are and answers for one at a time; only the ones in
//! view are asked for.
//!
//! | Keys | What they do |
//! |---|---|
//! | Up, Down, Page Up and Down, Home, End | the cursor goes; with Shift the entries on the way are chosen too |
//! | Enter, a double click | the entry opens |
//! | Ctrl+A | everything is chosen, where several can be |
//!
//! There a press with Shift chooses all up to that entry, and one with Ctrl chooses it beside the
//! others or takes it out.
//!
//! An entry can be a [heading](Entry::head) for the ones below it: the cursor passes over it.
//!
//! [`finder`] is a field above a list to find something in it by typing: the arrows and Enter go
//! to the list while the person types.

use std::borrow::Cow;

use egui::accesskit::{Node, Role};
use egui::emath::GuiRounding as _;
use egui::{
    pos2, vec2, Align2, CornerRadius, Event, EventFilter, Id, Key, Painter, Popup, Rect, Response,
    Sense, Stroke, Ui,
};

use crate::chip::Chip;
use crate::find::Words;
use crate::icon::Icon;
use crate::image::Image;
use crate::menu;
use crate::parts::Parts;
use crate::press::{self, Press};
use crate::scroll::{self, Place, BAR};
use crate::table::picked::{step, Picked, Spot, Step};
use crate::text::{self, one_line_with};
use crate::theme::{self, Look, Mark, PAD, ROW};
use crate::tick;

/// The height of an entry of two lines.
pub const TWO: f32 = 38.0;
/// How far in an entry begins for each step it is [deep](Entry::deep).
const STEP: f32 = 22.0;

/// What an entry shows.
#[derive(Clone, Debug, Default)]
pub struct Entry<'a> {
    text: Cow<'a, str>,
    second: Option<Cow<'a, str>>,
    icon: Option<Icon>,
    picture: Option<Image>,
    ticked: Option<bool>,
    mark: Option<Mark>,
    chip: Option<Chip<'a>>,
    note: Option<Cow<'a, str>>,
    tip: Option<Cow<'a, str>>,
    weak: bool,
    head: bool,
    deep: u8,
}

impl<'a> Entry<'a> {
    /// An entry with this text.
    pub fn new(text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// Its second line, in a list [of two](List::two_lines).
    #[must_use]
    pub fn second(mut self, text: impl Into<Cow<'a, str>>) -> Self {
        self.second = Some(text.into());
        self
    }

    /// A shape before it.
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A picture before it.
    #[must_use]
    pub fn picture(mut self, picture: impl Into<Image>) -> Self {
        self.picture = Some(picture.into());
        self
    }

    /// A box before it, ticked or not: where a press on an entry adds it to the others or takes
    /// it out.
    #[must_use]
    pub fn ticked(mut self, on: bool) -> Self {
        self.ticked = Some(on);
        self
    }

    /// A mark at its right end.
    #[must_use]
    pub fn mark(mut self, mark: Mark) -> Self {
        self.mark = Some(mark);
        self
    }

    /// A chip at its right end.
    #[must_use]
    pub fn chip(mut self, chip: Chip<'a>) -> Self {
        self.chip = Some(chip);
        self
    }

    /// A few words at its right side: a number, a shortcut.
    #[must_use]
    pub fn note(mut self, note: impl Into<Cow<'a, str>>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// More to say of it, read where the pointer rests on it.
    #[must_use]
    pub fn tip(mut self, tip: impl Into<Cow<'a, str>>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    /// Beside the point, or not to be had now.
    #[must_use]
    pub fn weak(mut self) -> Self {
        self.weak = true;
        self
    }

    /// It is a part of the entry above that is less deep: it begins so many steps further in.
    #[must_use]
    pub fn deep(mut self, steps: u8) -> Self {
        self.deep = steps;
        self
    }

    /// Only a heading for the ones below it: the cursor passes over it, and a press on it does
    /// nothing. All it shows is its text and its [note](Entry::note).
    #[must_use]
    pub fn head(mut self) -> Self {
        self.head = true;
        self
    }

    /// What it is called where it is read out: by its text, its note is what it says, and its chip
    /// what is said of it.
    fn name(&self, node: &mut Node) {
        node.set_label(self.text.to_string());
        if let Some(note) = &self.note {
            node.set_value(note.to_string());
        }
        if let Some(chip) = &self.chip {
            node.set_description(chip.words().to_owned());
        }
    }

    /// The room that shows its one line whole, whatever stands out in it.
    pub(crate) fn width(&self, painter: &Painter) -> f32 {
        let wide = |text: &str, font| {
            let words = painter.layout_no_wrap(text.to_owned(), font, egui::Color32::PLACEHOLDER);
            words.size().x
        };
        let note = self.note.as_ref().map(|n| wide(n, theme::small()) + 10.0);
        let chip = self.chip.as_ref().map(|c| c.width(painter) + 8.0);
        let mark = self.mark.map(|_| 20.0);
        let beside: f32 = [note, chip, mark].into_iter().flatten().sum();
        (wide(&self.text, theme::bold()) + beside + 2.0 * (PAD + 2.0)).ceil()
    }
}

/// Where a list stands: kept by the program from frame to frame, one for each list.
#[derive(Clone, Debug, Default)]
pub struct ListState {
    picked: Picked,
    top: Place,
    reveal: bool,
    /// What a finder's keys ask of it, for its next frame.
    asked: Vec<Ask>,
    /// A finder has the keyboard, and the list's cursor with it.
    led: bool,
    waits: Option<Press>,
    /// The pointer that goes on over the entries chooses them.
    draws: bool,
}

impl ListState {
    /// The entry the cursor is on. A list without entries has it on the first one all the same,
    /// and so has one of nothing but headings.
    #[must_use]
    pub fn cursor(&self) -> usize {
        self.picked.cursor.row
    }

    /// Puts the cursor on this entry, or on the one below if it is a heading, and brings it into
    /// view.
    pub fn go_to(&mut self, row: usize) {
        self.picked.put(Spot { row, column: 0 });
        self.reveal = true;
    }

    /// As [`go_to`](Self::go_to), with what follows in view: the entry is at the top, below its
    /// heading if it has one.
    pub fn start_at(&mut self, row: usize) {
        self.go_to(row);
        // Shown from below its end, it goes back no further than to where the entry shows.
        self.top.0 = f64::INFINITY;
    }

    /// The chosen entries, as runs of first and last. The headings between them are in the runs.
    #[must_use]
    pub fn chosen(&self) -> Vec<(usize, usize)> {
        self.picked.rows()
    }

    /// This entry is chosen.
    #[must_use]
    pub fn is_chosen(&self, row: usize) -> bool {
        self.picked.blocks().any(|b| b.has(Spot { row, column: 0 }))
    }
}

/// What a person did with a list this frame.
#[derive(Debug)]
pub struct ListAnswer {
    /// Of all the entries: for a menu of the program's own ([`menu::on`]), and
    /// to give the list the keyboard ([`Response::request_focus`]).
    pub response: Response,
    /// The cursor is on another entry than it was.
    pub moved: bool,
    /// This entry was opened, with Enter or a double click.
    pub opened: Option<usize>,
}

/// What a key asks of a list.
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// The cursor goes, or more is chosen.
    Go(Step, bool),
    /// By a view's height, down or up.
    Page(bool, bool),
    All,
    Open,
}

/// What `event` asks of a list. While a person types in a finder, only what a line of text has no
/// use for.
fn ask(event: &Event, typing: bool) -> Option<Ask> {
    let Event::Key {
        key,
        pressed: true,
        modifiers: m,
        ..
    } = event
    else {
        return None;
    };
    let ctrl = m.command || m.ctrl;
    if m.alt || (typing && m.shift) {
        return None;
    }
    Some(match key {
        Key::ArrowUp if !ctrl => Ask::Go(Step::Rows(-1), m.shift),
        Key::ArrowDown if !ctrl => Ask::Go(Step::Rows(1), m.shift),
        Key::PageUp if !ctrl => Ask::Page(false, m.shift),
        Key::PageDown if !ctrl => Ask::Page(true, m.shift),
        Key::Home if ctrl || !typing => Ask::Go(Step::RowEnd(false), m.shift),
        Key::End if ctrl || !typing => Ask::Go(Step::RowEnd(true), m.shift),
        Key::Enter if m.is_none() => Ask::Open,
        Key::A if ctrl && !typing => Ask::All,
        _ => return None,
    })
}

/// A list of entries.
///
/// ```
/// # let ctx = egui::Context::default();
/// # lyceum_widgets::theme::put_on(&ctx);
/// use lyceum_widgets::list::{Entry, List, ListState};
///
/// let creatures = ["Marsh Boar", "Lantern Moth"];
/// let mut state = ListState::default();
/// # let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
/// let answer = List::new("creatures", creatures.len()).show(ui, &mut state, |row| Entry::new(creatures[row]));
/// if answer.moved {
///     println!("{}", creatures[state.cursor()]);
/// }
/// # }).drop_without_applying_deltas();
/// ```
#[must_use = "a list is drawn by `show`"]
#[derive(Clone, Debug)]
pub struct List<'a> {
    id: Id,
    rows: usize,
    each: f32,
    two: bool,
    icons: bool,
    many: bool,
    /// To choose one of, in a list that lies over the window for that: whether one is chosen.
    options: Option<bool>,
    /// To go to one of, and the one where one is.
    places: bool,
    here: Option<usize>,
    words: Option<&'a Words>,
    empty: &'a str,
}

impl<'a> List<'a> {
    /// A list of `rows` entries, told from others in the same place by `id`.
    pub fn new(id: impl egui::AsIdSalt, rows: usize) -> Self {
        Self {
            id: Id::new(id),
            rows,
            each: ROW,
            two: false,
            icons: false,
            many: false,
            options: None,
            places: false,
            here: None,
            words: None,
            empty: "Nothing here",
        }
    }

    /// Every entry has room for a second line.
    pub fn two_lines(mut self) -> Self {
        self.two = true;
        self.each = TWO;
        self
    }

    /// Every entry is this high.
    pub fn each(mut self, height: f32) -> Self {
        self.each = height;
        self
    }

    /// Every entry has room for a shape, a picture or a box before it.
    pub fn icons(mut self) -> Self {
        self.icons = true;
        self
    }

    /// Several entries can be chosen: with Shift and Ctrl, or by drawing over them.
    pub fn many(mut self) -> Self {
        self.many = true;
        self
    }

    /// Its entries are there to choose one of, in a list that lies over the window for that. The
    /// cursor's is only seen when one is `chosen`.
    pub(crate) fn options(mut self, chosen: bool) -> Self {
        self.options = Some(chosen);
        self
    }

    /// Its entries are places to go to, and this is the one where one is, if it is among them. It
    /// is the one that is lit, wherever the cursor is.
    pub fn places(mut self, here: Option<usize>) -> Self {
        self.places = true;
        self.here = here;
        self
    }

    /// What was looked for stands out in the entries.
    pub fn words(mut self, words: &'a Words) -> Self {
        self.words = Some(words);
        self
    }

    /// What it says when it has no entries.
    pub fn empty(mut self, words: &'a str) -> Self {
        self.empty = words;
        self
    }

    /// How high its entries are together: for a list that is only as high as they need.
    #[must_use]
    pub fn height(&self) -> f32 {
        #[allow(clippy::cast_precision_loss)] // the long ones are higher than any window
        let rows = self.rows.max(1) as f32;
        rows * self.each
    }

    /// Draws the list in all the room there is and answers what was done with it. `entry` says
    /// what one shows.
    pub fn show<'e>(
        self,
        ui: &mut Ui,
        state: &mut ListState,
        entry: impl Fn(usize) -> Entry<'e>,
    ) -> ListAnswer {
        let id = ui.make_persistent_id(self.id);
        let ppp = ui.pixels_per_point();
        let rect = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(rect);
        let look = Look::of(ui);
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, look.paper);

        let each = f64::from(self.each);
        let tall = self.tall();
        let high = f64::from(rect.height());
        let bar = if tall > high { BAR } else { 0.0 };
        let body = Rect::from_min_max(rect.min, pos2(rect.max.x - bar, rect.max.y));
        state.picked.keep(self.rows, 1);
        state.top.keep(tall, high);
        let head = |row: usize| row < self.rows && entry(row).head;
        if let Some(to) = self.beside(state.cursor(), true, &head) {
            if to.row != state.cursor() {
                state.picked.put(to);
            }
        }
        let was = state.cursor();

        let had = ui.memory(|m| m.has_focus(id));
        let response = ui.interact(body, id, Sense::click_and_drag());
        let mut opened = None;
        self.pointer(ui, state, body, &response, &head, &mut opened);
        self.keys(ui, id, state, high, &head, &mut opened);

        state.top.0 -= f64::from(scroll::wheel(ui, rect).y);
        if std::mem::take(&mut state.reveal) {
            let row = state.cursor();
            // The first entry below a heading is seen with it.
            if let Some(above) = (0..row).rev().take_while(|r| head(*r)).last() {
                self.bring(state, above, high);
            }
            self.bring(state, row, high);
        }
        let side = Rect::from_min_max(pos2(body.max.x, rect.min.y), rect.max);
        scroll::bar(ui, id.with("bar"), side, true, &mut state.top, tall);
        state.top.keep(tall, high);
        press::keep(ui, id, rect, had);

        // The entries in view.
        let painter = ui.painter_at(body);
        let first = crate::table::whole(state.top.0 / each);
        let last = crate::table::whole(((state.top.0 + high) / each).ceil()).min(self.rows);
        let any = self.options != Some(false);
        let led = std::mem::take(&mut state.led) || self.options.is_some();
        let active = any && (led || response.has_focus());
        let over = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|_| response.contains_pointer())
            .and_then(|p| self.row_at(state, body, p.y));
        let (all, one) = match self.options {
            Some(_) => (Role::ListBox, Role::ListBoxOption),
            None => (Role::List, Role::ListItem),
        };
        let mut parts = Parts::of(ui, id, |n| n.set_role(all));
        let (mut cut, mut tip) = (false, None);
        for row in first..last {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            // a place on the screen
            let y = (row as f64 * each - state.top.0) as f32;
            let place = Rect::from_min_size(
                pos2(body.min.x, (body.min.y + y).round_to_pixels(ppp)),
                vec2(body.width(), self.each),
            );
            let e = entry(row);
            if e.head {
                let seen = place.intersect(body);
                let id = id.with(("head", row));
                heading(ui, &painter, look, id, place, seen, &e);
                parts.tell(id, seen, |n| {
                    n.set_role(Role::Heading);
                    e.name(n);
                });
                continue;
            }
            let chosen = if self.places {
                self.here == Some(row)
            } else {
                any && state.is_chosen(row)
            };
            if chosen || over == Some(row) {
                let ground = if chosen { look.select } else { look.hover };
                painter.rect_filled(place, CornerRadius::ZERO, ground);
            }
            if active && row == state.cursor() {
                let edge = Rect::from_min_size(place.min, vec2(3.0, place.height()));
                painter.rect_filled(edge, CornerRadius::ZERO, look.accent);
                menu::stands_at(ui.ctx(), id, place);
            }
            let elided = self.draw(&painter, look, place, &e);
            if over == Some(row) {
                (cut, tip) = (elided, e.tip.clone());
            }
            parts.tell(id.with(("entry", row)), place.intersect(body), |n| {
                n.set_role(one);
                e.name(n);
                n.set_selected(chosen);
                if let Some(second) = &e.second {
                    n.set_description(second.to_string());
                }
                if let Some(on) = e.ticked {
                    n.set_toggled(on.into());
                }
            });
        }
        if self.rows == 0 {
            parts.tell(id.with("none"), body, |n| {
                n.set_role(Role::Label);
                n.set_label(self.empty);
            });
        }
        parts.done();
        if self.rows == 0 {
            let words = painter.layout(
                self.empty.to_owned(),
                theme::text(),
                look.weak,
                body.width() - 2.0 * PAD,
            );
            let room = Rect::from_min_size(body.min, vec2(body.width(), 3.0 * ROW));
            let at = Align2::CENTER_CENTER.align_size_within_rect(words.size(), room);
            painter.galley(at.min, words, look.weak);
        }
        // What has no room is read when the pointer rests on it, and what there is to say of it.
        if cut || tip.is_some() {
            let whole = over.filter(|_| cut).map(&entry);
            response.clone().on_hover_ui_at_pointer(|ui| {
                if let Some(e) = &whole {
                    ui.label(&*e.text);
                    if let Some(second) = &e.second {
                        ui.weak(&**second);
                    }
                }
                if let Some(tip) = &tip {
                    ui.label(&**tip);
                }
            });
        }
        ListAnswer {
            moved: state.cursor() != was,
            response,
            opened,
        }
    }

    fn tall(&self) -> f64 {
        #[allow(clippy::cast_precision_loss)] // far fewer than a double counts
        let rows = self.rows as f64;
        rows * f64::from(self.each)
    }

    /// Moves the view as little as shows this entry, in a list so `high`.
    fn bring(&self, state: &mut ListState, row: usize, high: f64) {
        let each = f64::from(self.each);
        #[allow(clippy::cast_precision_loss)] // far fewer than a double counts
        let y = row as f64 * each;
        state.top.show(y, y + each, high);
    }

    fn row_at(&self, state: &ListState, body: Rect, y: f32) -> Option<usize> {
        let row =
            crate::table::whole((f64::from(y - body.min.y) + state.top.0) / f64::from(self.each));
        (row < self.rows).then_some(row)
    }

    fn pointer(
        &self,
        ui: &Ui,
        state: &mut ListState,
        body: Rect,
        response: &Response,
        head: &dyn Fn(usize) -> bool,
        opened: &mut Option<usize>,
    ) {
        let down = response.is_pointer_button_down_on();
        if let Some(press) = Press::next(ui, response.id, down, &mut state.waits) {
            state.draws = false;
            let row = self.row_at(state, body, press.at.y);
            let Some(row) = row.filter(|row| !head(*row)) else {
                return;
            };
            let (s, m) = (Spot { row, column: 0 }, press.modifiers);
            state.draws = self.many && !press.second;
            if press.second {
                if !state.is_chosen(row) {
                    state.picked.put(s);
                }
            } else if self.many && m.shift {
                state.picked.stretch(s);
            } else if self.many && (m.command || m.ctrl) {
                state.draws = state.picked.toggle(s, s);
            } else {
                state.picked.put(s);
            }
            // The cursor is elsewhere when an entry was taken out, and the view stays.
            if state.cursor() == row {
                self.bring(state, row, f64::from(body.height()));
            }
            return;
        }
        if press::twice(response) {
            let at = response.interact_pointer_pos();
            let on = at.and_then(|p| self.row_at(state, body, p.y));
            *opened = on.filter(|row| *row == state.cursor() && !head(*row));
        }
        let held = down && state.draws && state.waits.is_none();
        let Some(p) = response.interact_pointer_pos().filter(|_| held) else {
            return;
        };
        let y = p.y.min(body.max.y - 1.0).max(body.min.y);
        if let Some(row) = self.row_at(state, body, y) {
            let s = Spot { row, column: 0 };
            if ui.input(|i| i.pointer.primary_down()) && s != state.picked.head() {
                state.picked.stretch(s);
            }
        }
        // Past the edge the entries come along.
        if state.top.draw(ui, p.y, body.y_range(), self.tall()) {
            ui.ctx().request_repaint();
        }
    }

    /// The entry at `row`; where that is a heading, the nearest one that is none, below it first
    /// or above it.
    fn beside(&self, row: usize, below: bool, head: &dyn Fn(usize) -> bool) -> Option<Spot> {
        let after = || (row..self.rows).find(|r| !head(*r));
        let before = || (0..=row).rev().find(|r| !head(*r));
        let found = if below {
            after().or_else(before)
        } else {
            before().or_else(after)
        };
        found.map(|row| Spot { row, column: 0 })
    }

    fn keys(
        &self,
        ui: &Ui,
        id: Id,
        state: &mut ListState,
        high: f64,
        head: &dyn Fn(usize) -> bool,
        opened: &mut Option<usize>,
    ) {
        let mut asks = std::mem::take(&mut state.asked);
        // While a menu is open they are the menu's.
        if ui.memory(|m| m.has_focus(id)) && !Popup::is_any_open(ui.ctx()) {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    EventFilter {
                        // Those that do nothing here lead nowhere else either.
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..EventFilter::default()
                    },
                );
            });
            ui.input_mut(|i| {
                i.events.retain(|e| match ask(e, false) {
                    Some(a) => {
                        asks.push(a);
                        false
                    }
                    None => true,
                });
            });
        }
        if self.rows == 0 {
            return;
        }
        let page = crate::table::whole(high / f64::from(self.each))
            .saturating_sub(1)
            .max(1);
        let page = isize::try_from(page).unwrap_or(isize::MAX);
        for a in asks {
            let (by, grow) = match a {
                Ask::Go(by, grow) => (by, grow),
                Ask::Page(down, grow) => (Step::Rows(if down { page } else { -page }), grow),
                Ask::Open => {
                    *opened = Some(state.cursor()).filter(|row| !head(*row));
                    continue;
                }
                Ask::All => {
                    if self.many {
                        let last = Spot {
                            row: self.rows - 1,
                            column: 0,
                        };
                        let cursor = state.picked.cursor;
                        state.picked.set(Spot::default(), last);
                        state.picked.more.clear();
                        state.picked.cursor = cursor;
                    }
                    continue;
                }
            };
            let grow = grow && self.many;
            let from = if grow {
                state.picked.head()
            } else {
                state.picked.cursor
            };
            let to = step(from, by, self.rows, 1).row;
            let Some(to) = self.beside(to, to > from.row, head) else {
                continue;
            };
            if grow {
                state.picked.stretch(to);
            } else {
                state.picked.put(to);
            }
            state.reveal = true;
        }
    }

    /// Draws one entry. Says whether its text had no room.
    fn draw(&self, painter: &Painter, look: &Look, place: Rect, e: &Entry<'_>) -> bool {
        let ink = if e.weak || matches!(e.mark, Some(Mark::Gone | Mark::Later)) {
            look.weak
        } else {
            look.text
        };
        let mut room = place.shrink2(vec2(PAD + 2.0, 0.0));
        room.min.x += f32::from(e.deep) * STEP;
        if self.icons {
            let size = if self.two { 28.0 } else { 16.0 };
            let at = Rect::from_center_size(
                pos2(room.min.x + size / 2.0, place.center().y),
                egui::Vec2::splat(size),
            );
            if let Some(picture) = e.picture {
                picture.paint(painter, at);
            } else if let Some(on) = e.ticked {
                tick::paint(painter, look, at.center(), on, tick::How::Still);
            } else if let Some(icon) = e.icon {
                icon.paint(painter, at.center(), 14.0, look.weak);
            }
            room.min.x += size + 7.0;
        }
        if let Some(mark) = e.mark {
            let at = pos2(room.max.x - 6.0, place.center().y);
            Icon::of(mark).paint(painter, at, 12.0, look.tone(mark).ink);
            room.max.x -= 20.0;
        }
        if let Some(chip) = &e.chip {
            let width = chip.width(painter).min(room.width());
            let at = Rect::from_min_max(pos2(room.max.x - width, room.min.y), room.max);
            chip.paint(painter, look, at, false);
            room.max.x -= width + 8.0;
        }
        if let Some(note) = &e.note {
            let words = painter.layout_no_wrap(note.to_string(), theme::small(), look.weak);
            let at = Align2::RIGHT_CENTER.align_size_within_rect(words.size(), room);
            room.max.x = at.min.x - 10.0;
            painter.galley(at.min, words, look.weak);
        }
        let line = |text: &str, small: bool, ink, room: Rect| {
            let (font, bold) = if small {
                (theme::small(), theme::small_bold())
            } else {
                (theme::text(), theme::bold())
            };
            let spots = self.words.map(|w| w.spots(text)).unwrap_or_default();
            let words = one_line_with(
                painter,
                text,
                &spots,
                font,
                bold,
                ink,
                look.accent,
                room.width(),
            );
            let at = Align2::LEFT_CENTER.align_size_within_rect(words.size(), room);
            let elided = words.elided;
            let (to, middle) = (at.max.x, at.center().y);
            painter.galley(at.min, words, ink);
            if e.mark == Some(Mark::Gone) && !small {
                painter.hline(at.min.x..=to, middle + 0.5, Stroke::new(1.0, look.gone.ink));
            }
            elided
        };
        if room.width() < 4.0 {
            return true;
        }
        match &e.second {
            Some(second) if self.two => {
                let half = place.center().y;
                let upper = Rect::from_min_max(pos2(room.min.x, place.min.y + 3.0), {
                    pos2(room.max.x, half + 1.0)
                });
                let lower =
                    Rect::from_min_max(pos2(room.min.x, half), pos2(room.max.x, place.max.y - 3.0));
                let cut = line(&e.text, false, ink, upper);
                line(second, true, look.weak, lower) || cut
            }
            _ => line(&e.text, false, ink, room),
        }
    }
}

/// Draws a heading in `place`, of which this is `seen`. It is on top of the list, so that a press
/// on it is none on the list.
fn heading(
    ui: &Ui,
    painter: &Painter,
    look: &Look,
    id: Id,
    place: Rect,
    seen: Rect,
    e: &Entry<'_>,
) {
    let press = ui.interact(seen, id, Sense::CLICK | Sense::DRAG);
    // Nearer to what is below it than to what is above.
    let foot = place.max.y - 4.0;
    let (left, mut right) = (place.min.x + PAD + 2.0, place.max.x - PAD - 2.0);
    if let Some(note) = &e.note {
        let words = painter.layout_no_wrap(note.to_string(), theme::small(), look.weak);
        let at = pos2(right - words.size().x, foot - words.size().y);
        right = at.x - 10.0;
        painter.galley(at, words, look.weak);
    }
    let font = theme::small_bold();
    let words = text::one_line(painter, &e.text, font, look.weak, right - left);
    let cut = words.elided;
    painter.galley(pos2(left, foot - words.size().y), words, look.weak);
    if cut {
        press.on_hover_text(&*e.text);
    }
}

/// A field to find something in a list by typing: `typed` changes with every letter, the arrows
/// and Enter go to the list of `state`, which is drawn after it. Escape empties it.
pub fn finder(
    ui: &mut Ui,
    id: impl egui::AsIdSalt,
    typed: &mut String,
    hint: &str,
    state: &mut ListState,
) -> Response {
    let id = ui.make_persistent_id(id);
    state.led |= ui.memory(|m| m.has_focus(id));
    finds(ui, id, typed, hint, |e| match ask(e, true) {
        Some(a) => {
            state.asked.push(a);
            true
        }
        None => false,
    })
}

/// The field `id` to find something by typing; what of the keyboard is for what is found in, `takes`
/// takes. Escape empties it.
pub(crate) fn finds(
    ui: &mut Ui,
    id: Id,
    typed: &mut String,
    hint: &str,
    mut takes: impl FnMut(&Event) -> bool,
) -> Response {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), text::FIND));
    let focused = ui.memory(|m| m.has_focus(id));
    let mut emptied = false;
    if focused {
        ui.input_mut(|i| {
            i.events.retain(|e| !takes(e));
            if !typed.is_empty() && i.consume_key(egui::Modifiers::NONE, Key::Escape) {
                typed.clear();
                emptied = true;
            }
        });
    }
    let shown = text::find_box(ui, id, rect, typed, hint, Icon::Find);
    let mut response = shown.response.response;
    if emptied {
        response.mark_changed();
    }
    // The first Escape empties it, the next one leaves it.
    text::hold(ui, id, false, !typed.is_empty());
    press::keep(ui, id, Rect::NOTHING, focused);
    response
}
