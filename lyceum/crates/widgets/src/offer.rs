//! Offers: what a person may mean, in a short list under the text they type.
//!
//! The program answers what is typed so far with the [`Offer`]s it has for it, and is asked again
//! when the text is another. The same list opens under an open cell of a table
//! ([`Table::offers`](crate::table::Table::offers)), a line of a form
//! ([`Field::offers`](crate::field::Field::offers)), a question
//! ([`Question::offers`](crate::question::Question::offers)) and one of several lines
//! ([`Lines::offers`](crate::lines::Lines::offers)). A person goes through a few of them, not
//! through thousands: a program that has as many gives the nearest first and leaves out the rest.
//!
//! | Keys | What they do |
//! |---|---|
//! | Down, Up | through the offers, and past the last or the first back to what was typed |
//! | Page Down, Page Up | the same, a view of them at once |
//! | Enter, Tab | the chosen offer takes the text's place; then they do what they do without offers |
//! | a press elsewhere | the same, but for one of several the person didn't go to: that is only the likeliest |
//! | Escape | the offers are closed; the next one does what it does without them |
//!
//! One is chosen by itself when what was typed is exactly its text. And where the text is nothing
//! the program could take as it is, the first is: Enter means what is lit, wherever a person types.
//! A value that is typed to its end never becomes another, and where several are called just so
//! none is chosen before the person goes to it.

use std::borrow::Cow;

use egui::{
    pos2, vec2, Area, Context, Event, Frame, Id, Key, LayerId, Order, Painter, Rect, Sense, Ui,
    UiBuilder, Vec2, WidgetInfo, WidgetType,
};

use crate::chip::Chip;
use crate::find::Words;
use crate::icon::Icon;
use crate::image::Image;
use crate::list::{Entry, List, ListState};
use crate::press;
use crate::scroll::BAR;
use crate::theme::{self, Look, Mark, PAD, ROW};

/// How many are in view, and how far Page Down goes.
const VIEW: u8 = 10;
/// The room between the line that is typed and the list.
const GAP: f32 = 3.0;
/// The list's edge and the room inside of it.
const AROUND: f32 = 6.0;
/// How far to the right of the list's edge its texts begin.
pub(crate) const INSIDE: f32 = AROUND + PAD + 2.0;
/// How narrow and how wide the offers get, and how wide what is said above them makes the list.
const WIDTHS: (f32, f32) = (110.0, 480.0);
const SAID: f32 = 260.0;
/// How much room a picture before each of them takes.
const PICTURE: f32 = 23.0;
/// How many of them are measured for that.
const MEASURED: usize = 200;

/// What the offer looks like for which this is typed; `None`, like nothing.
pub(crate) type Looking<'a> = &'a dyn Fn(&str) -> Option<Image>;

/// Something a person may mean by what they typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer<'a> {
    text: Cow<'a, str>,
    value: Option<Cow<'a, str>>,
    note: Option<Cow<'a, str>>,
    mark: Option<Mark>,
    chip: Option<Chip<'a>>,
    whole: bool,
}

impl<'a> Offer<'a> {
    /// An offer with this text.
    pub fn new(text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// What is typed when it is taken, where it isn't the text shown: `273` for `Fen Hag`.
    #[must_use]
    pub fn value(mut self, value: impl Into<Cow<'a, str>>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// A few words at its right side: a number, a kind.
    #[must_use]
    pub fn note(mut self, note: impl Into<Cow<'a, str>>) -> Self {
        self.note = Some(note.into());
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

    /// Nothing need be typed after it: a question is asked when it is taken with Enter or a click.
    #[must_use]
    pub fn whole(mut self) -> Self {
        self.whole = true;
        self
    }

    /// What is typed when it is taken.
    pub(crate) fn typed(&self) -> &str {
        self.value.as_deref().unwrap_or(&self.text)
    }

    pub(crate) const fn is_whole(&self) -> bool {
        self.whole
    }

    /// The same, kept for the frames to come.
    fn kept(self) -> Offer<'static> {
        let own = |t: Cow<'a, str>| Cow::Owned(t.into_owned());
        Offer {
            text: own(self.text),
            value: self.value.map(own),
            note: self.note.map(own),
            mark: self.mark,
            chip: self.chip.map(Chip::kept),
            whole: self.whole,
        }
    }

    fn entry(&self) -> Entry<'_> {
        let mut entry = Entry::new(&*self.text);
        if let Some(note) = &self.note {
            entry = entry.note(&**note);
        }
        if let Some(chip) = &self.chip {
            entry = entry.chip(chip.clone());
        }
        match self.mark {
            Some(mark) => entry.mark(mark),
            None => entry,
        }
    }
}

impl<'a> From<&'a str> for Offer<'a> {
    fn from(text: &'a str) -> Self {
        Self::new(text)
    }
}

impl From<String> for Offer<'_> {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

/// What a key asks of offers that are open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Go {
    Down,
    Up,
    /// A view of them, down or up.
    Page(bool),
    /// They are closed.
    Away,
}

impl Go {
    /// What `event` asks, if it is one of their keys.
    pub fn of(event: &Event) -> Option<Self> {
        match event {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if modifiers.is_none() => Some(match key {
                Key::ArrowDown => Go::Down,
                Key::ArrowUp => Go::Up,
                Key::PageDown => Go::Page(true),
                Key::PageUp => Go::Page(false),
                Key::Escape => Go::Away,
                _ => return None,
            }),
            _ => None,
        }
    }
}

/// `event` changes the text it is typed in: there are other offers after it.
pub(crate) fn types(event: &Event) -> bool {
    match event {
        Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(_) => true,
        Event::Key {
            key, pressed: true, ..
        } => matches!(key, Key::Backspace | Key::Delete),
        _ => false,
    }
}

/// The one list there is: only one text has the keyboard.
fn layer() -> LayerId {
    LayerId::new(Order::Foreground, Id::new("offers"))
}

/// Something was pressed on the offers. Their text keeps the keyboard, and isn't taken for that.
pub(crate) fn are_pressed(ctx: &Context) -> bool {
    let pressed = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()));
    pressed
        .flatten()
        .is_some_and(|p| ctx.layer_id_at(p) == Some(layer()))
}

/// The offers under one text, kept with what is typed in it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Offered {
    /// The text they were asked for.
    asked: Option<String>,
    list: Vec<Offer<'static>>,
    open: bool,
    /// The chosen one, and whether the person went to it.
    chosen: Option<usize>,
    went: bool,
    /// The chosen one is only the likeliest of several.
    likely: bool,
    /// Several of them are called what was typed.
    alike: bool,
    /// What was typed of them: its letters stand out.
    words: Words,
    /// How much room the widest one needs.
    wide: f32,
    state: ListState,
}

impl Offered {
    /// Nothing is offered until something is typed: the program knows `text` as it is.
    pub fn resting(text: &str) -> Self {
        Self {
            asked: Some(text.to_owned()),
            ..Self::default()
        }
    }

    /// The program wasn't asked yet.
    pub fn are_new(&self) -> bool {
        self.asked.is_none()
    }

    /// They are the ones for this text.
    pub fn are_of(&self, text: &str) -> bool {
        self.asked.as_deref() == Some(text)
    }

    pub fn are_open(&self) -> bool {
        self.open
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Opens with the offers for `text`. The letters of `typed` stand out in them, and the one
    /// that is exactly `whole` is chosen: the part of the text they are for.
    pub fn open(
        &mut self,
        painter: &Painter,
        text: &str,
        typed: &str,
        whole: &str,
        offers: Vec<Offer<'_>>,
    ) {
        self.asked = Some(text.to_owned());
        self.list = offers.into_iter().map(Offer::kept).collect();
        self.open = !self.list.is_empty();
        self.words = Words::new(typed);
        let is_it = |o: &Offer<'_>| o.text == whole || o.typed() == whole;
        let mut same = (0..self.list.len()).filter(|i| is_it(&self.list[*i]));
        // Two that read the same can't be told apart by what was typed.
        let one = same.next();
        self.chosen = one.filter(|_| same.next().is_none());
        // Nobody thinks of capitals when they type a name.
        let low = whole.to_lowercase();
        let called = |o: &&Offer<'_>| o.text.to_lowercase() == low;
        self.alike = self.list.iter().filter(called).count() > 1;
        (self.went, self.likely) = (false, false);
        self.state.go_to(self.chosen.unwrap_or(0));
        let measured = self.list.iter().take(MEASURED);
        self.wide = measured
            .map(|o| o.entry().width(painter))
            .fold(0.0, f32::max);
    }

    /// The same for others the program has now for a text that is as it was: the one the person
    /// went to stays the chosen one.
    pub fn renew(&mut self, painter: &Painter, typed: &str, whole: &str, offers: Vec<Offer<'_>>) {
        let text = self.asked.clone().unwrap_or_default();
        let was = self.chosen.filter(|_| self.went);
        let was = was.map(|i| self.list[i].typed().to_owned());
        self.open(painter, &text, typed, whole, offers);
        let now = was.and_then(|was| self.list.iter().position(|o| o.typed() == was));
        if now.is_some() {
            (self.chosen, self.went) = (now, true);
            self.state.go_to(now.unwrap_or(0));
        }
    }

    /// The first is the chosen one, unless another is, or several are called what was typed.
    pub fn choose_first(&mut self) {
        if self.chosen.is_none() && !self.list.is_empty() && !self.alike {
            (self.chosen, self.likely) = (Some(0), self.list.len() > 1);
        }
    }

    /// The keys that are theirs, out of this frame's events: what they ask is done when the text
    /// is known that the frame leaves. Closed offers have a use for Down, which opens them.
    pub fn hear(&self, ui: &Ui) -> Vec<Go> {
        let mut asks = Vec::new();
        ui.input_mut(|i| {
            i.events.retain(|e| {
                if types(e) {
                    // The offers the person went through before are gone.
                    asks.clear();
                }
                match Go::of(e) {
                    Some(go) if self.open || go == Go::Down => {
                        asks.push(go);
                        false
                    }
                    _ => true,
                }
            });
        });
        asks
    }

    /// Does what a key asks of the open offers.
    pub fn go(&mut self, go: Go) {
        let (Some(last), page) = (self.list.len().checked_sub(1), usize::from(VIEW) - 1) else {
            return;
        };
        self.chosen = match (go, self.chosen) {
            (Go::Down | Go::Page(true), None) => Some(0),
            (Go::Up | Go::Page(false), None) => Some(last),
            (Go::Down, Some(i)) => (i < last).then_some(i + 1),
            (Go::Up, Some(i)) => i.checked_sub(1),
            (Go::Page(true), Some(i)) => Some((i + page).min(last)),
            (Go::Page(false), Some(i)) => Some(i.saturating_sub(page)),
            (Go::Away, _) => {
                self.close();
                return;
            }
        };
        self.went = true;
        if let Some(i) = self.chosen {
            self.state.go_to(i);
        }
    }

    /// The offer that takes the text's place now, if one is chosen. One that is chosen only for
    /// being the text counts where that was `typed`: what is opened and closed again is as it was.
    /// And the likeliest of several counts where the person `said` so, with Enter or Tab.
    pub fn chosen(&self, typed: bool, said: bool) -> Option<&Offer<'static>> {
        let counts = self.went || (typed && (said || !self.likely));
        let chosen = self.chosen.filter(|_| self.open && counts);
        chosen.map(|i| &self.list[i])
    }

    /// Draws them for the text `id`, which keeps the keyboard: below its `line`, or above it where
    /// that has more room, and never over it. They begin at `from`, are as wide as `least` at
    /// least, and say first `why` the text can't be taken as it is. What each `looks` like, by what
    /// is typed for it, is seen before it. Answers whether one was clicked: it is the chosen one
    /// then.
    pub fn show(
        &mut self,
        ui: &Ui,
        id: Id,
        line: Rect,
        (from, least): (f32, f32),
        why: Option<&str>,
        looks: Option<Looking<'_>>,
    ) -> bool {
        if !self.open {
            return false;
        }
        let (ctx, look) = (ui.ctx(), Look::of(ui));
        let window = ctx.content_rect();
        let list = List::new("offers", self.list.len())
            .options(self.chosen.is_some())
            .words(&self.words);
        let list = if looks.is_some() { list.icons() } else { list };
        let widest = window.width() - 2.0 * AROUND;
        let pictures = if looks.is_some() { PICTURE } else { 0.0 };
        let width = (self.wide + pictures).clamp(WIDTHS.0, WIDTHS.1);
        let why = why.map(|why| {
            let room = width.max(SAID).min(widest) - 26.0;
            ui.painter()
                .layout(why.to_owned(), theme::small(), look.ask.ink, room)
        });
        let said = why
            .as_ref()
            .map_or(Vec2::ZERO, |w| w.size() + vec2(26.0, 9.0));

        // The side is the same for one offer as for many: they don't jump while a person types.
        let around = GAP + 2.0 * AROUND + said.y;
        let below = window.max.y - line.max.y - around;
        let above = line.min.y - window.min.y - around;
        let view = f32::from(VIEW) * ROW;
        let down = below >= view.min(above);
        let room = if down { below } else { above };
        let rows = (room / ROW).floor().clamp(1.0, f32::from(VIEW));
        let high = list.height().min(rows * ROW);
        let bar = if high < list.height() { BAR } else { 0.0 };
        let line_wide = (least - 2.0 * AROUND).min(WIDTHS.1);
        let width = (width + bar).max(line_wide).max(said.x).min(widest);
        let size = vec2(width, said.y + high);
        let whole = size + Vec2::splat(2.0 * AROUND);
        let place = pos2(
            from.min(window.max.x - whole.x).max(window.min.x),
            if down {
                line.max.y + GAP
            } else {
                line.min.y - GAP - whole.y
            },
        );

        let layer = layer();
        ctx.memory_mut(|m| m.areas_mut().move_to_top(layer));
        let shown = Area::new(layer.id)
            .order(layer.order)
            .fixed_pos(place)
            .constrain(false)
            .show(ctx, |ui| {
                let frame = Frame::popup(ui.style()).fill(look.paper);
                let inner = frame.inner_margin(AROUND - 1.0).show(ui, |ui| {
                    let (rect, whole) = ui.allocate_exact_size(size, Sense::hover());
                    // What is wrong is said beside the line.
                    let (words, rows) = if down {
                        rect.split_top_bottom_at_y(rect.min.y + said.y)
                    } else {
                        let (rows, words) = rect.split_top_bottom_at_y(rect.min.y + high);
                        (words, rows)
                    };
                    if let Some(why) = why {
                        let told = || WidgetInfo::labeled(WidgetType::Label, true, why.text());
                        whole.widget_info(told);
                        let at = pos2(words.min.x + 20.0, words.center().y - why.size().y / 2.0);
                        let first = why.rows.first().map_or(6.0, |r| r.height() / 2.0);
                        let sign = pos2(words.min.x + 10.0, at.y + first);
                        Icon::Ask.paint(ui.painter(), sign, 11.0, look.ask.ink);
                        ui.painter().galley(at, why, look.ask.ink);
                    }
                    let mut child = ui.new_child(UiBuilder::new().max_rect(rows));
                    list.show(&mut child, &mut self.state, |row| {
                        let (offer, entry) = (&self.list[row], self.list[row].entry());
                        match looks.and_then(|l| l(offer.typed())) {
                            Some(picture) => entry.picture(picture),
                            None => entry,
                        }
                    })
                });
                inner.inner
            });
        let response = shown.inner.response;
        if response.has_focus() || are_pressed(ctx) {
            // The person goes on typing, whatever was pressed.
            ui.memory_mut(|m| m.request_focus(id));
        }
        // The second of two was meant for the one that was taken: these came in its place.
        let clicked = response.clicked() && !press::twice(&response);
        let on = self.state.cursor();
        if clicked {
            self.chosen = Some(on);
            self.went = true;
        } else if let Some(i) = self
            .chosen
            .filter(|i| *i != on && !response.is_pointer_button_down_on())
        {
            // A press that is let go of elsewhere chooses nothing.
            self.state.go_to(i);
            ctx.request_repaint();
        }
        clicked
    }
}
