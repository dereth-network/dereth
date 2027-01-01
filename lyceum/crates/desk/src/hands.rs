//! Where keys and typed letters go.
//!
//! There is one rule for the whole window: **they go where the person went last by hand.**
//!
//! - A press goes to what is pressed, when that has a use for keys: the list of where to go, a
//!   table, a line of the form, the map. A tab has none, and gives them to its page.
//! - A key goes where it leads: Ctrl+F and a new tab to the box a question is typed in; Enter there,
//!   and every command that shows a page, to that page; F4 to the form and from it back to the page.
//! - Whoever makes a thing goes on with its name, whoever adds a field with that field.
//! - Arrows go about in the part that has them, and never lead out of it.
//! - What comes by itself never takes them: an answer, a picture that is done, a message.
//! - When what had them is gone (a page that was left, a field that was let go of with Escape) they
//!   are with the page. A page that is typed into takes no letters then, until an arrow, Enter or a
//!   press leads into it.
//!
//! It is seen: the part of the window that has them has a line in the accent's color at its top.
//! And the form shows what is chosen there: each page keeps the thing that was looked at in it, and
//! a list that has the keys shows the one its cursor is on.
//!
//! What is typed on the way is held back until it is there ([`lyceum_widgets::strokes`]).

use std::cell::Cell;

use egui::{
    vec2, Context, CornerRadius, Event, EventFilter, FocusDirection, Id, InputState, Key,
    Modifiers, Popup, Rect, Response, Sense, Ui, WidgetInfo, WidgetRect, WidgetType,
};
use lyceum_widgets::strokes;
use lyceum_widgets::theme::Look;

/// How high the line is over the part that has the keys.
const LINE: f32 = 2.0;

/// A part of the window that can have the keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Part {
    /// The strip of the months.
    Months,
    /// The list of where to go.
    Where,
    /// The box a question is typed in.
    Find,
    #[default]
    Page,
    /// The form of the thing.
    Thing,
}

/// What of a page takes the keys first.
#[derive(Clone, Copy, Debug, Default)]
enum First {
    /// Nothing that is known here.
    #[default]
    None,
    /// It isn't there yet, but will be soon.
    Comes,
    /// This one; `typed`: letters change something in it, so that it only gets them by hand.
    Is { id: Id, typed: bool },
}

/// Who has the keys, and who gets them.
#[derive(Debug, Default)]
pub(crate) struct Hands {
    /// The part that has them, or had them before something that lies over the window.
    at: Cell<Part>,
    /// The part that gets them, and whether it had a frame to take them in.
    to: Cell<Option<(Part, bool)>>,
    /// They stay where they are, whatever is opened in this frame.
    stay: Cell<bool>,
    /// Of the page that is shown.
    first: Cell<First>,
    /// Whether the last frame's page had one.
    knew: Cell<bool>,
    /// The box a question is typed in.
    find: Cell<Option<Id>>,
    /// Who had them when the last frame ended, and who while it was laid out: nobody counts that
    /// lay over the window.
    had: Cell<Option<Id>>,
    used: Cell<Option<Id>>,
    /// Whether a press took them from there.
    pressed: Cell<bool>,
    /// Where the part is that has them.
    rect: Cell<Option<Rect>>,
    /// Who had them when an arrow was pressed in the last frame, and where that part was.
    arrow: Cell<Option<(Id, Rect)>>,
    /// Whether something lay over the window in the last frame.
    under: Cell<bool>,
}

impl Hands {
    /// The part that has the keys.
    pub fn at(&self) -> Part {
        self.at.get()
    }

    /// Gives them to `part`.
    pub fn go(&self, part: Part) {
        if !self.stay.get() {
            self.to.set(Some((part, false)));
        }
    }

    /// Leaves them where they are, whatever is opened in this frame.
    pub fn stay(&self) {
        self.stay.set(true);
    }

    /// Whether they are on their way to `part`.
    pub fn go_to(&self, part: Part) -> bool {
        self.to.get().is_some_and(|t| t.0 == part)
    }

    /// They got where they were to go.
    pub fn are_there(&self) {
        self.to.set(None);
    }

    /// `id` takes them first on the page that is shown: a list, a picture.
    pub fn first(&self, id: Id) {
        self.is_first(First::Is { id, typed: false });
    }

    /// The same of a table, in which letters are typed over a cell.
    pub fn first_typed(&self, id: Id) {
        self.is_first(First::Is { id, typed: true });
    }

    /// What takes them first isn't there yet: what is typed waits for it.
    pub fn first_comes(&self) {
        self.is_first(First::Comes);
    }

    fn is_first(&self, first: First) {
        // Of several the one that is drawn first.
        if matches!(self.first.get(), First::None) {
            self.first.set(first);
        }
    }

    /// `response` is of the box a question is typed in: it gets the keys when they are for it.
    /// Answers whether it did.
    pub fn find(&self, response: &Response) -> bool {
        self.find.set(Some(response.id));
        let gets = self.go_to(Part::Find);
        if gets {
            response.request_focus();
            self.are_there();
        }
        gets
    }

    /// Whether they came to `response` since the last frame.
    pub fn came(&self, response: &Response) -> bool {
        response.has_focus() && self.used.get() != Some(response.id)
    }

    /// The frame begins. An arrow gives the keyboard to whatever lies that way when who had it has
    /// no use for arrows: where that is in another part, it is given back.
    pub fn begin(&self, ctx: &Context) {
        let Some((had, part)) = self.arrow.take() else {
            return;
        };
        let has = ctx.memory(|m| m.focused()).filter(|has| *has != had);
        let drawn = |id| ctx.viewport(|v| v.prev_pass.widgets.get(id).copied());
        if has
            .and_then(drawn)
            .is_some_and(|w| !part.contains(w.rect.center()))
        {
            ctx.memory_mut(|m| m.request_focus(had));
        }
    }

    /// Draws `part` in all the room there is with `add`, and a line at its top when it has the
    /// keys.
    pub fn show<R>(&self, ui: &mut Ui, part: Part, add: impl FnOnce(&mut Ui) -> R) -> R {
        let (rect, layer) = (ui.max_rect(), ui.layer_id());
        if part == Part::Page && self.go_to(part) {
            self.to.set(Some((part, true)));
        }
        let out = add(ui);
        let has = ui.memory(|m| m.focused());
        let drawn = |id| ui.ctx().viewport(|v| v.this_pass.widgets.get(id).copied());
        // A line may be scrolled out of the part's sight.
        let is_in =
            |w: &WidgetRect| w.layer_id == layer && rect.x_range().contains(w.rect.center().x);
        if has.and_then(drawn).is_some_and(|w| is_in(&w)) {
            let finds = part == Part::Page && has == self.find.get();
            self.at.set(if finds { Part::Find } else { part });
            self.rect.set(Some(rect));
        }
        if self.at() == part {
            let line = Rect::from_min_size(rect.min, vec2(rect.width(), LINE));
            let accent = Look::of(ui).accent;
            ui.painter().rect_filled(line, CornerRadius::ZERO, accent);
        }
        out
    }

    /// The page as a whole, in `rect`, drawn before all that is on it: for as long as it has the
    /// keys and nothing on it has, an arrow or Enter leads to what takes them first, and Tab to
    /// its first button.
    pub fn whole(&self, ui: &Ui, rect: Rect) {
        let id = whole();
        if !ui.memory(|m| m.has_focus(id)) {
            return;
        }
        let into = [
            Key::ArrowDown,
            Key::ArrowUp,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::Enter,
        ];
        if ui.input_mut(|i| into.iter().any(|k| i.consume_key(Modifiers::NONE, *k))) {
            match self.knew.get() {
                true => self.go(Part::Page),
                false => ui.memory_mut(|m| m.move_focus(FocusDirection::Next)),
            }
        }
        let r = ui.interact(rect, id, Sense::focusable_noninteractive());
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "the page"));
        let arrows = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
    }

    /// The frame is laid out: gives the keys to the page when they are for it, or when nobody has
    /// them any more. `over`: something that lies over the window has them.
    pub fn settle(&self, ctx: &Context, over: bool) {
        let first = self.first.take();
        self.stay.set(false);
        self.knew.set(matches!(first, First::Is { .. }));
        let over = over || Popup::is_any_open(ctx);
        let was_over = self.under.replace(over);
        if !over {
            let has = ctx.memory(|m| m.focused());
            self.used.set(has);
            let to = match self.to.get() {
                Some(to) => self.on_their_way(to, first, has),
                None => self.at_rest(ctx, first, has),
            };
            if let Some(to) = to {
                self.are_there();
                self.at.set(Part::Page);
                if has != Some(to) {
                    ctx.memory_mut(|m| m.request_focus(to));
                    // The arrows are its own from its next frame on.
                    ctx.request_repaint();
                }
            }
            self.had.set(ctx.memory(|m| m.focused()));
            if ctx.input(arrows) {
                self.arrow.set(self.had.get().zip(self.rect.get()));
            }
        }
        if self.to.get().is_none() {
            return;
        }
        // What lies over the window has them until it is gone, and hears what is typed. A menu
        // whose owner is gone is itself gone only in the next frame.
        if !over {
            strokes::hold(ctx);
        }
        // What isn't there yet has the window wake when it is.
        if !matches!(first, First::Comes) && !(over && was_over) {
            ctx.request_repaint();
        }
    }

    /// Who gets them of the page now that they are for `part`, which had a frame to take them in
    /// or not.
    fn on_their_way(&self, to: (Part, bool), first: First, has: Option<Id>) -> Option<Id> {
        match (to, first) {
            // Something on the page took them already.
            ((Part::Page, true), _) if has.is_some() && has != self.had.get() => {
                self.are_there();
                None
            }
            ((Part::Page, true), First::None) => Some(whole()),
            ((Part::Page, true), First::Is { id, .. }) => Some(id),
            ((Part::Page, _), _) => None,
            // There may be nothing in the form, or no form.
            ((part, had), _) => {
                self.to.set(Some(match had {
                    true => (Part::Page, false),
                    false => (part, true),
                }));
                None
            }
        }
    }

    /// Who gets them of the page now that they are for nobody else.
    fn at_rest(&self, ctx: &Context, first: First, has: Option<Id>) -> Option<Id> {
        if has.is_some() && has != Some(whole()) {
            return None;
        }
        if has.is_none() && self.had.get().is_some() {
            // What was pressed may take them in its next frame.
            let pressed = ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_click());
            self.pressed.set(pressed);
            strokes::hold(ctx);
            ctx.request_repaint();
            return None;
        }
        match first {
            First::Is { id, typed: false } => Some(id),
            // Escape in the form leads back to the table, and in the table itself out of it.
            First::Is { id, .. } if self.at() != Part::Page && !self.pressed.get() => Some(id),
            _ => Some(whole()),
        }
    }
}

/// Whether an arrow was pressed, whoever heard of it.
fn arrows(input: &InputState) -> bool {
    let arrow = |k| (Key::ArrowDown..=Key::ArrowUp).contains(k);
    let events = &input.raw.events;
    (events.iter()).any(|e| matches!(e, Event::Key { key, pressed: true, .. } if arrow(key)))
}

/// What has the keys when nothing on the page has.
fn whole() -> Id {
    Id::new("the page as a whole")
}
