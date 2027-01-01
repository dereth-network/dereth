//! Pictures side by side to choose one of, as many as there are, in a sheet that lies over the
//! window while one is chosen.
//!
//! The program says how many there are, in groups with a title each, and answers for one at a time;
//! only the ones in view are asked for. What is typed over them is the program's to make sense of:
//! it gives others then, and while it doesn't know them yet it says so.
//!
//! | Keys | What they do |
//! |---|---|
//! | the arrows, Page Up and Down, Ctrl+Home and End | the cursor goes from picture to picture |
//! | Enter, a click | this one it is |
//! | Escape | what was typed is let go of; then the sheet is closed |
//!
//! Below them there can be a link to where others are to be had ([`Sheet::more`]).
//!
//! ```
//! # let ctx = egui::Context::default();
//! # lyceum_widgets::theme::put_on(&ctx);
//! use lyceum_widgets::sheet::{Group, Pictured, Sheet, SheetState};
//! use lyceum_widgets::Image;
//!
//! let mut state = SheetState::default();
//! state.open();
//! let groups = [Group::new("On weapons", 12), Group::new("On others", 340)];
//! # let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
//! let sheet = Sheet::new(&groups).asks("Which icon?");
//! let chosen = sheet.show(ui.ctx(), &mut state, |i| Pictured {
//!     image: Image::default(),
//!     name: format!("Picture {i}").into(),
//!     note: "".into(),
//! });
//! if let Some(i) = chosen {
//!     println!("{i} of those that {:?} finds", state.typed());
//! }
//! # }).drop_without_applying_deltas();
//! ```

use std::borrow::Cow;

use egui::accesskit::Role;
use egui::emath::GuiRounding as _;
use egui::{
    pos2, vec2, Align2, Area, Context, CornerRadius, Event, Frame, Id, Key, Link, Modifiers, Order,
    Painter, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::image::Image;
use crate::list::finds;
use crate::parts::Parts;
use crate::press::give_back;
use crate::scroll::{self, Place, BAR};
use crate::table::whole;
use crate::text::one_line;
use crate::theme::{self, Look, PAD, ROW};

/// The side of a picture, and of the room it has; and of a large one.
const PICTURE: f32 = 32.0;
const EACH: f32 = 40.0;
const LARGE: f32 = 72.0;
const EACH_LARGE: f32 = 80.0;
/// How high the title of a group is.
const HEAD: f32 = ROW + 4.0;
/// How wide the sheet is where there is room, and how high all its pictures are at most.
const WIDE: f32 = 14.0 * EACH + BAR;
const HIGH: f32 = 9.0 * EACH;

/// Some of the pictures, under a title of their own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group<'a> {
    title: Cow<'a, str>,
    count: usize,
}

impl<'a> Group<'a> {
    /// So many pictures under this title. A group without any isn't shown.
    pub fn new(title: impl Into<Cow<'a, str>>, count: usize) -> Self {
        Self {
            title: title.into(),
            count,
        }
    }
}

/// One of the pictures.
#[derive(Clone, Debug, Default)]
pub struct Pictured<'a> {
    pub image: Image,
    /// What it is told by, read below the pictures while the cursor is on it or the pointer.
    pub name: Cow<'a, str>,
    /// And what stands at the other end of that line: its number.
    pub note: Cow<'a, str>,
}

/// Whether the sheet is open, and where it stands. Kept by the program from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct SheetState {
    open: Option<Open>,
    more: bool,
}

#[derive(Clone, Debug, Default)]
struct Open {
    /// Who had the keyboard before.
    had: Option<Id>,
    /// It was drawn before.
    seen: bool,
    typed: String,
    /// What the pictures were found with that the cursor is in.
    found: Option<String>,
    cursor: usize,
    top: Place,
    /// Enter was pressed before it was known what what is typed finds.
    enter: bool,
    /// The link to others was pressed.
    more: bool,
}

impl SheetState {
    /// Opens the sheet, with nothing typed.
    pub fn open(&mut self) {
        self.open = Some(Open::default());
    }

    /// The sheet is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Whether the sheet was closed by the link to others since this was last asked.
    pub fn takes_more(&mut self) -> bool {
        std::mem::take(&mut self.more)
    }

    /// What is typed to find some of the pictures; nothing while none is looked for.
    #[must_use]
    pub fn typed(&self) -> &str {
        self.open.as_ref().map_or("", |o| o.typed.as_str())
    }
}

/// The sheet with its pictures.
#[must_use = "the sheet is drawn by `show`"]
#[derive(Clone, Copy, Debug)]
pub struct Sheet<'a> {
    groups: &'a [Group<'a>],
    asks: &'a str,
    empty: &'a str,
    now: Option<usize>,
    busy: bool,
    large: bool,
    more: Option<&'a str>,
}

/// Where the pictures are, when so many stand side by side.
struct Laid {
    across: usize,
    /// The side of the room a picture has.
    each: f32,
    /// Of each group that has any: its place among them, its first picture, how many it has, and
    /// how far down its title is.
    groups: Vec<(usize, usize, usize, f64)>,
    high: f64,
}

/// What a key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    By(isize),
    Rows(isize),
    Page(bool),
    End(bool),
    Take,
}

fn ask(event: &Event) -> Option<Ask> {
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
    if m.alt || m.shift {
        return None;
    }
    Some(match key {
        Key::ArrowLeft if !ctrl => Ask::By(-1),
        Key::ArrowRight if !ctrl => Ask::By(1),
        Key::ArrowUp if !ctrl => Ask::Rows(-1),
        Key::ArrowDown if !ctrl => Ask::Rows(1),
        Key::PageUp if !ctrl => Ask::Page(false),
        Key::PageDown if !ctrl => Ask::Page(true),
        Key::Home if ctrl => Ask::End(false),
        Key::End if ctrl => Ask::End(true),
        Key::Enter if m.is_none() => Ask::Take,
        _ => return None,
    })
}

/// How many `all` are, as far as a place on the screen needs it.
#[allow(clippy::cast_precision_loss)] // far fewer than a double counts
fn many(all: usize) -> f64 {
    all as f64
}

impl Laid {
    fn new(groups: &[Group<'_>], width: f32, each: f32) -> Self {
        let across = whole(f64::from(width / each)).max(1);
        let (mut first, mut y) = (0, 0.0);
        let mut out = Vec::new();
        for (i, g) in groups.iter().enumerate().filter(|(_, g)| g.count > 0) {
            out.push((i, first, g.count, y));
            first += g.count;
            y += f64::from(HEAD) + many(g.count.div_ceil(across)) * f64::from(each);
        }
        Self {
            across,
            each,
            groups: out,
            high: y,
        }
    }

    fn count(&self) -> usize {
        self.groups.last().map_or(0, |g| g.1 + g.2)
    }

    /// How far down the picture `i` is, and the how manieth it is in its row.
    fn place(&self, i: usize) -> Option<(f64, usize)> {
        let (_, first, _, y) = self.groups.iter().rfind(|g| g.1 <= i)?;
        let (row, column) = ((i - first) / self.across, (i - first) % self.across);
        let y = y + f64::from(HEAD) + many(row) * f64::from(self.each);
        Some((y, column))
    }

    /// The picture so far down and in this column; in a row that ends before it, the last.
    fn at(&self, y: f64, column: usize, near: bool) -> Option<usize> {
        let (_, first, count, top) = self.groups.iter().rfind(|g| g.3 <= y)?;
        let below = y - top - f64::from(HEAD);
        if below < 0.0 && !near {
            return None;
        }
        let row = whole(below.max(0.0) / f64::from(self.each));
        let i = row * self.across + column;
        if i < *count {
            return Some(first + i);
        }
        near.then(|| first + count - 1)
    }

    /// Where the cursor goes from `i`: `rows` of pictures up or down, whatever group they are in.
    fn by_rows(&self, i: usize, rows: isize) -> usize {
        let mut at = i;
        for _ in 0..rows.unsigned_abs() {
            let Some((y, column)) = self.place(at) else {
                return i;
            };
            let to = if rows < 0 {
                y - 1.0
            } else {
                y + f64::from(self.each) + 1.0
            };
            // Between two groups there is a title.
            let to = match self.groups.iter().rfind(|g| g.3 <= to) {
                Some(g) if rows < 0 && to < g.3 + f64::from(HEAD) => g.3 - 1.0,
                _ => to,
            };
            if to < 0.0 || to >= self.high {
                return at;
            }
            at = self.at(to, column, true).unwrap_or(at);
        }
        at
    }
}

impl<'a> Sheet<'a> {
    /// The sheet of these pictures.
    pub fn new(groups: &'a [Group<'a>]) -> Self {
        Self {
            groups,
            asks: "Select an icon",
            empty: "Nothing here",
            now: None,
            busy: false,
            large: false,
            more: None,
        }
    }

    /// Its pictures are of more than an icon, and more than twice as large.
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// The side of a picture, and of the room it has.
    const fn sides(&self) -> (f32, f32) {
        match self.large {
            true => (LARGE, EACH_LARGE),
            false => (PICTURE, EACH),
        }
    }

    /// What it asks while nothing is typed.
    pub fn asks(mut self, asks: &'a str) -> Self {
        self.asks = asks;
        self
    }

    /// What it says when there is no picture.
    pub fn empty(mut self, words: &'a str) -> Self {
        self.empty = words;
        self
    }

    /// A link below the pictures to where there are others. The sheet closes with it, and
    /// [`SheetState::takes_more`] says so.
    pub fn more(mut self, words: Option<&'a str>) -> Self {
        self.more = words;
        self
    }

    /// The one it is now. The cursor begins on it.
    pub fn now(mut self, now: Option<usize>) -> Self {
        self.now = now;
        self
    }

    /// The program doesn't know yet which pictures are found by what is typed: these are of before.
    /// Enter waits for them.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// Draws the sheet while it is open, and answers the picture that was chosen, by its place
    /// among all of them; `picture` says what one looks like. It is closed then, and the keyboard
    /// is again where it was.
    ///
    /// Called after everything else in the window, as it lies over that.
    pub fn show<'p>(
        self,
        ctx: &Context,
        state: &mut SheetState,
        picture: impl Fn(usize) -> Pictured<'p>,
    ) -> Option<usize> {
        let open = state.open.as_mut()?;
        let first = !std::mem::replace(&mut open.seen, true);
        if first {
            open.had = ctx.memory(|m| m.focused());
        }
        let nothing = open.typed.is_empty();
        let mut away =
            nothing && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) && !first;
        let screen = ctx.content_rect();
        let width = (screen.width() - 40.0).min(WIDE);
        let top = screen.min.y + (screen.height() * 0.1).min(90.0);
        let high = screen.max.y - top - 110.0;
        let shown = Area::new(Id::new("sheet"))
            .order(Order::Foreground)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(pos2(screen.center().x, top))
            .show(ctx, |ui| {
                let frame = Frame::popup(ui.style()).inner_margin(8.0);
                let inside = |ui: &mut Ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    self.inside(ui, open, first, high, &picture)
                };
                frame.show(ui, inside).inner
            });
        let chosen = shown.inner;
        let pressed =
            |i: &egui::InputState| i.pointer.any_pressed().then(|| i.pointer.interact_pos());
        let pressed = ctx.input(pressed).flatten();
        away |= !first && pressed.is_some_and(|p| !shown.response.rect.contains(p));
        away |= open.more;
        if away || chosen.is_some() {
            let had = open.had;
            state.more = open.more;
            state.open = None;
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
            give_back(ctx, had);
            ctx.request_repaint();
        }
        chosen
    }

    fn inside<'p>(
        &self,
        ui: &mut Ui,
        open: &mut Open,
        first: bool,
        high: f32,
        picture: &dyn Fn(usize) -> Pictured<'p>,
    ) -> Option<usize> {
        let mut asks = Vec::new();
        let find = ui.make_persistent_id("find");
        let field = finds(ui, find, &mut open.typed, self.asks, |e| {
            let ask = ask(e);
            asks.extend(ask);
            ask.is_some()
        });
        if first || !field.has_focus() {
            // Nothing else in here has a use for the keyboard.
            field.request_focus();
        }
        let (_, each) = self.sides();
        let laid = Laid::new(self.groups, ui.available_width() - BAR, each);
        // As high as all there are at first, so that it doesn't jump while something is typed.
        let most = (HIGH + HEAD).min(high).max(HEAD + each);
        if !self.busy && open.found.as_ref() != Some(&open.typed) {
            let begins = self.now.filter(|_| open.typed.is_empty());
            (open.cursor, open.top) = (begins.unwrap_or(0), Place::default());
            open.found = Some(open.typed.clone());
            self.bring(&laid, open, most);
        }
        let look = Look::of(ui);
        let size = vec2(ui.available_width(), most);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, look.paper);
        let chosen = self.pictures(ui, open, &laid, rect, &asks, picture);
        let told = chosen
            .1
            .or((open.cursor < laid.count()).then_some(open.cursor));
        self.foot(ui, told.map(picture));
        if let Some(words) = self.more {
            let words = RichText::new(words).font(theme::text());
            open.more = ui.add(Link::new(words)).clicked();
        }
        chosen.0
    }

    /// Draws the pictures in `rect` and does what was asked: the one that was chosen, and the one
    /// under the pointer.
    fn pictures<'p>(
        &self,
        ui: &mut Ui,
        open: &mut Open,
        laid: &Laid,
        rect: Rect,
        asks: &[Ask],
        picture: &dyn Fn(usize) -> Pictured<'p>,
    ) -> (Option<usize>, Option<usize>) {
        let look = Look::of(ui);
        let each = f64::from(laid.each);
        let id = ui.id().with("pictures");
        let (body, side) = rect.split_left_right_at_x(rect.max.x - BAR);
        let high = f64::from(body.height());
        let count = laid.count();
        open.cursor = open.cursor.min(count.saturating_sub(1));
        let mut chosen = None;
        for a in asks.iter().filter(|_| count > 0) {
            let page = isize::try_from(whole(high / each).max(1)).unwrap_or(1);
            open.cursor = match *a {
                Ask::By(by) => open.cursor.saturating_add_signed(by).min(count - 1),
                Ask::Rows(rows) => laid.by_rows(open.cursor, rows),
                Ask::Page(down) => laid.by_rows(open.cursor, if down { page } else { -page }),
                Ask::End(last) => (count - 1) * usize::from(last),
                Ask::Take => open.cursor,
            };
            self.bring(laid, open, body.height());
        }
        open.enter |= asks.contains(&Ask::Take);
        if !self.busy && std::mem::take(&mut open.enter) {
            chosen = Some(open.cursor).filter(|i| *i < count);
        }
        open.top.0 -= f64::from(scroll::wheel(ui, rect).y);
        open.top.keep(laid.high, high);
        scroll::bar(ui, id.with("bar"), side, true, &mut open.top, laid.high);
        let response: Response = ui.interact(body, id, Sense::CLICK);
        let left = each * many(laid.across);
        let on = |p: egui::Pos2| {
            let (x, y) = (f64::from(p.x - body.min.x), f64::from(p.y - body.min.y));
            let column = whole(x / each);
            let inside = body.contains(p) && x < left;
            laid.at(y + open.top.0, column, false).filter(|_| inside)
        };
        let over = ui.input(|i| i.pointer.hover_pos());
        let over = over.filter(|_| response.contains_pointer()).and_then(on);
        // What is on its way isn't what is seen: a click on what is found by less is one on that.
        if response.clicked() {
            chosen = response.interact_pointer_pos().and_then(on);
        }

        let painter = ui.painter_at(body);
        let mut parts = Parts::of(ui, id, |n| n.set_role(Role::ListBox));
        for (g, first, all, top) in &laid.groups {
            self.head(&painter, look, body, *top - open.top.0, &self.groups[*g]);
            let from = (open.top.0 - top - f64::from(HEAD)) / each;
            let rows = whole(from.max(0.0))..whole((from + high / each).max(0.0).ceil());
            let seen = rows.start * laid.across..(rows.end * laid.across).min(*all);
            for i in seen.map(|i| first + i) {
                let Some((y, column)) = laid.place(i) else {
                    continue;
                };
                #[allow(clippy::cast_possible_truncation)] // a place on the screen
                let at = vec2((many(column) * each) as f32, (y - open.top.0) as f32);
                let room = Rect::from_min_size(body.min + at, Vec2::splat(laid.each));
                let room = room.round_to_pixels(ui.pixels_per_point());
                let p = picture(i);
                self.one(&painter, look, room, i, (open.cursor, over), &p);
                parts.tell(id.with(i), room.intersect(body), |n| {
                    n.set_role(Role::ListBoxOption);
                    n.set_label(p.name.to_string());
                    n.set_value(p.note.to_string());
                    n.set_selected(i == open.cursor);
                });
            }
        }
        parts.done();
        if count == 0 {
            let words = if self.busy { "Loading…" } else { self.empty };
            let words = painter.layout_no_wrap(words.to_owned(), theme::text(), look.weak);
            let at = Align2::CENTER_CENTER.align_size_within_rect(words.size(), body);
            painter.galley(at.min, words, look.weak);
        }
        (chosen, over)
    }

    /// Draws one in its room.
    fn one(
        &self,
        painter: &Painter,
        look: &Look,
        room: Rect,
        i: usize,
        (cursor, over): (usize, Option<usize>),
        p: &Pictured<'_>,
    ) {
        let round = CornerRadius::same(theme::ROUND);
        let within = room.shrink(1.0);
        if i == cursor || over == Some(i) {
            let ground = if i == cursor { look.select } else { look.hover };
            painter.rect_filled(within, round, ground);
        }
        p.image.paint(
            painter,
            Rect::from_center_size(room.center(), Vec2::splat(self.sides().0)),
        );
        let edge = if i == cursor {
            Some(Stroke::new(2.0, look.accent))
        } else if self.now == Some(i) {
            Some(Stroke::new(1.0, look.weak))
        } else {
            None
        };
        if let Some(edge) = edge {
            painter.rect_stroke(within, round, edge, StrokeKind::Inside);
        }
    }

    /// Draws the title of a group, `y` below the top.
    fn head(&self, painter: &Painter, look: &Look, body: Rect, y: f64, group: &Group<'_>) {
        #[allow(clippy::cast_possible_truncation)] // a place on the screen
        let foot = body.min.y + y as f32 + HEAD - 4.0;
        if foot < body.min.y || foot > body.max.y + HEAD {
            return;
        }
        let font = theme::small_bold();
        let words = one_line(
            painter,
            &group.title,
            font,
            look.weak,
            body.width() - 2.0 * PAD,
        );
        let at = pos2(body.min.x + 4.0, foot - words.size().y);
        painter.galley(at, words, look.weak);
    }

    /// The line below the pictures, that says which one it is.
    fn foot(&self, ui: &mut Ui, told: Option<Pictured<'_>>) {
        let look = Look::of(ui);
        let (rect, line) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let Some(p) = told else { return };
        let painter = ui.painter();
        let note = painter.layout_no_wrap(p.note.to_string(), theme::text(), look.weak);
        let mut room = rect.shrink2(vec2(4.0, 0.0));
        let at = Align2::RIGHT_CENTER.align_size_within_rect(note.size(), room);
        room.max.x = at.min.x - 10.0;
        painter.galley(at.min, note, look.weak);
        let name = one_line(painter, &p.name, theme::text(), look.text, room.width());
        let at = Align2::LEFT_CENTER.align_size_within_rect(name.size(), room);
        let cut = name.elided;
        painter.galley(at.min, name, look.text);
        if cut {
            line.on_hover_text(&*p.name);
        }
    }

    /// Moves the view as little as shows the cursor, below its title where it is in the first row.
    fn bring(&self, laid: &Laid, open: &mut Open, high: f32) {
        let Some((y, _)) = laid.place(open.cursor) else {
            return;
        };
        let head = f64::from(HEAD);
        let of_first = laid.groups.iter().any(|g| g.3 + head == y);
        let from = if of_first { y - head } else { y };
        open.top
            .show(from, y + f64::from(laid.each), f64::from(high));
    }
}
