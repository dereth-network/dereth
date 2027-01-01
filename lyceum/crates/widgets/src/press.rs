//! Going on to another thing while a text is still being typed elsewhere.
//!
//! What is typed in a form or a table is taken when the keyboard leaves it, and that must happen
//! before the program shows another thing there, or the value would land in the wrong one. So a
//! widget that leads to another thing (a list, a table, the strip of months) takes the keyboard at
//! once and does its work a frame later.
//!
//! And a double click, whose second press comes when what the first one was on is [gone](Second).

use egui::{
    Context, Event, Id, LayerId, Modifiers, Order, Plugin, PointerButton, Pos2, RawInput, Rect,
    Response, Ui,
};

/// A press on a widget that leads the program to another thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Press {
    pub at: Pos2,
    pub modifiers: Modifiers,
    pub second: bool,
}

impl Press {
    /// The press to act on in this frame, if there is one: a new one on the widget `id` (`down`),
    /// or the one that `waits` since the last frame.
    pub fn next(ui: &Ui, id: Id, down: bool, waits: &mut Option<Press>) -> Option<Press> {
        if let Some(press) = waits.take() {
            return Some(press);
        }
        if !down {
            return None;
        }
        let press = ui.input(|i| {
            let second = i.pointer.secondary_pressed();
            // Where it was made: the pointer may have gone on since.
            (second || i.pointer.primary_pressed())
                .then(|| i.pointer.press_origin().or(i.pointer.interact_pos()))
                .flatten()
                .map(|at| Press {
                    at,
                    modifiers: i.modifiers,
                    second,
                })
        })?;
        if !others_are_done(ui, id) {
            *waits = Some(press);
            return None;
        }
        ui.memory_mut(|m| m.request_focus(id));
        Some(press)
    }
}

/// Nothing is typed in any widget but `id`. When something is, `id` takes the keyboard from it,
/// and there will be another frame.
pub(crate) fn others_are_done(ui: &Ui, id: Id) -> bool {
    if !ui.ctx().text_edit_focused() || ui.memory(|m| m.has_focus(id)) {
        return true;
    }
    ui.memory_mut(|m| m.request_focus(id));
    ui.ctx().request_repaint();
    false
}

/// Egui takes the keyboard from a widget when anything else is pressed. Called when all of `id`
/// is drawn, in `rect`, and if it `had` the keyboard: a press in there leaves it with it (a scroll
/// bar or a title of its own is something else to egui), and so does one on a button anywhere. A
/// person who chose from a menu or undid something goes on where they were. What the press opened
/// may have it by now.
pub(crate) fn keep(ui: &Ui, id: Id, rect: Rect, had: bool) {
    let taken = ui.input(|i| i.pointer.any_pressed() || i.pointer.any_click());
    if had && taken && (ui.rect_contains_pointer(rect) || on_a_button(ui.ctx())) {
        give_back(ui.ctx(), Some(id));
    }
}

/// The pointer is on something that has no use for the keyboard: a button, a border.
fn on_a_button(ctx: &Context) -> bool {
    let under = ctx.interaction_snapshot(|i| i.hovered.clone());
    let mut senses = under.into_iter().filter_map(|id| ctx.read_response(id));
    senses.any(|r| r.sense.interactive() && !(r.sense.senses_drag() && r.sense.is_focusable()))
}

/// Something that lay over the window is gone: the keyboard is again with the one who `had` it,
/// unless another has it by now.
pub(crate) fn give_back(ctx: &Context, had: Option<Id>) {
    ctx.memory_mut(|m| {
        if let (None, Some(id)) = (m.focused(), had) {
            m.request_focus(id);
        }
    });
}

/// It was clicked twice. Egui counts a click on something else just before as one of three, and a
/// person who chooses one row and then opens another at once means two.
pub(crate) fn twice(response: &Response) -> bool {
    response.double_clicked() || response.triple_clicked()
}

/// What is pressed or clicked in this frame is so for the second time at one place. A person who
/// clicks twice where once is enough means one thing by it: whatever can't be done twice without
/// harm leaves the second alone.
#[must_use]
pub fn second_press(ctx: &Context) -> bool {
    ctx.with_plugin(|s: &mut Second| s.again) == Some(true)
        && ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_click())
}

/// Keeps the second press of a double click from what it isn't meant for. It is meant for what the
/// first one was on, and when that lay over the window and is gone since (a line of a menu, an
/// offer that was taken), for nothing: what lies below would be opened by it.
///
/// What stays where it was gets both presses. Where doing a thing brings up the next of its kind in
/// its place, the second would do that too: such a one asks for [`second_press`].
#[derive(Debug, Default)]
pub(crate) struct Second {
    /// Where the button was let go of last, and when.
    before: Option<(Pos2, f64)>,
    /// The press now is the second at one place.
    again: bool,
    /// What lay over the window and was pressed last, where, and when it was let go of.
    last: Option<(LayerId, Pos2, f64)>,
    /// The button is down for nothing.
    lost: bool,
}

impl Plugin for Second {
    fn debug_name(&self) -> &'static str {
        "the second press of a double click"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let now = input.time.unwrap_or_else(|| ctx.input(|i| i.time));
        let (near, soon) = ctx.options(|o| {
            let o = &o.input_options;
            (o.max_click_dist, o.max_double_click_delay)
        });
        input.events.retain(|e| {
            let Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                ..
            } = *e
            else {
                return true;
            };
            if pressed {
                self.again = (self.before)
                    .is_some_and(|(at, when)| at.distance(pos) < near && now - when < soon);
                let on = ctx.layer_id_at(pos);
                self.lost = self.last.is_some_and(|(was, at, when)| {
                    on != Some(was) && at.distance(pos) < near && now - when < soon
                });
                if !self.lost {
                    let over = on.filter(|l| l.order != Order::Background);
                    self.last = over.map(|l| (l, pos, now));
                }
            } else {
                self.before = Some((pos, now));
                if let Some((.., when)) = &mut self.last {
                    *when = now;
                }
            }
            let lost = self.lost;
            self.lost &= pressed;
            !lost
        });
    }
}
