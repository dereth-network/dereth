//! Strokes one after the other, however many come at once.
//!
//! A person types ahead: what they type after a key that leads somewhere is meant for the place it
//! leads to. When a frame takes long, both come in the next one together, and the letters would
//! land where the keyboard still is. So a key that may lead elsewhere (Enter, Tab, Escape, the keys
//! above the digits, and any with Ctrl or Alt) is the last one its frame hears of, and it comes a
//! whole frame after the last letter before it: by then the program has laid out what that one did.
//! Whatever comes after it waits for the next, in the order it came. And where a key leads to something that isn't there yet, the
//! program has it all wait until it is: [`hold`]. Where what there is to go to is about to be
//! otherwise, only such a key waits: [`hold_steps`].

use std::collections::VecDeque;

use egui::{Context, Event, Key, Plugin, RawInput, Ui};

/// What a person does from here on waits until this isn't said any more: what it is for is on its
/// way. Said in each frame for which that is so.
pub fn hold(ctx: &Context) {
    ctx.with_plugin(|s: &mut Strokes| s.held = true);
}

/// The next key that may lead elsewhere waits until this isn't said any more, and all that comes
/// after it: what can be pressed isn't known yet. What is typed until then goes on. Said in each
/// frame for which that is so.
pub fn hold_steps(ctx: &Context) {
    ctx.with_plugin(|s: &mut Strokes| s.steps = true);
}

/// The next frame hears of one stroke alone: each does something to what is on the screen then.
pub(crate) fn one(ctx: &Context) {
    ctx.with_plugin(|s: &mut Strokes| s.one = true);
}

/// What came and wasn't heard of yet.
#[derive(Debug, Default)]
pub(crate) struct Strokes {
    wait: VecDeque<Event>,
    held: bool,
    /// The keys that may lead elsewhere are held.
    steps: bool,
    one: bool,
    /// The last frame heard of letters.
    typed: bool,
}

/// Whether what is typed after `event` may be for another place.
fn leads(event: &Event) -> bool {
    let Event::Key {
        key,
        pressed: true,
        modifiers: m,
        ..
    } = event
    else {
        return false;
    };
    let named = matches!(key, Key::Enter | Key::Tab | Key::Escape);
    named || (Key::F1..=Key::F35).contains(key) || m.ctrl || m.command || m.alt
}

impl Strokes {
    /// While the rest waits the pointer goes on all the same, until something is pressed.
    fn points(&mut self, input: &mut RawInput) {
        let presses = |e: &Event| matches!(e, Event::PointerButton { .. });
        if !self.wait.iter().any(presses) {
            let moves = |e: &Event| matches!(e, Event::PointerMoved(_) | Event::PointerGone);
            (input.events).extend(self.wait.iter().filter(|e| moves(e)).cloned());
            self.wait.retain(|e| !moves(e));
        }
    }
}

impl Plugin for Strokes {
    fn debug_name(&self) -> &'static str {
        "strokes one after the other"
    }

    fn input_hook(&mut self, _: &Context, input: &mut RawInput) {
        self.wait.extend(input.events.drain(..));
        // The program says so again for as long as it is so.
        let one = std::mem::take(&mut self.one);
        let steps = std::mem::take(&mut self.steps);
        let before = std::mem::take(&mut self.typed);
        if std::mem::take(&mut self.held) {
            self.points(input);
            return;
        }
        while let Some(event) = self.wait.pop_front() {
            let leads = leads(&event);
            if leads && (steps || before || self.typed) {
                self.wait.push_front(event);
                if steps {
                    self.points(input);
                }
                break;
            }
            self.typed |= matches!(event, Event::Text(_) | Event::Paste(_));
            let last = leads || (one && matches!(event, Event::Key { pressed: true, .. }));
            input.events.push(event);
            if last {
                break;
            }
        }
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let steps = self.steps && self.wait.front().is_some_and(leads);
        if !self.held && !steps && !self.wait.is_empty() {
            ui.ctx().request_repaint();
        }
    }
}
