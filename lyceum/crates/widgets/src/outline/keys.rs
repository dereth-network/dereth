//! What the pointer and the keys do in an outline.

use egui::{Event, Id, Key, Modifiers, Popup, Response, Ui};

use super::lay::Places;
use super::{row, Ask, Gap, Line, Outline, OutlineState};
use crate::press::{self, Press};
use crate::table::picked::{step, Step};
use crate::theme::ROW;

/// What came of a key.
enum Did {
    Nothing,
    Ask(Ask),
    /// The keyboard went elsewhere: what is typed next is for that.
    Left,
}

/// Lines and what is asked of them, if there are any.
fn ask(of: Vec<usize>, ask: fn(Vec<usize>) -> Ask) -> Did {
    if of.is_empty() {
        Did::Nothing
    } else {
        Did::Ask(ask(of))
    }
}

impl Outline<'_> {
    pub(super) fn pointer(
        &self,
        ui: &Ui,
        state: &mut OutlineState,
        places: &Places<'_>,
        response: &Response,
    ) -> Option<Ask> {
        let down = response.is_pointer_button_down_on();
        if let Some(press) = Press::next(ui, response.id, down, &mut state.press) {
            state.draws = false;
            if state.adding.as_ref().is_some_and(|a| a.text.is_empty()) {
                state.adding = None;
            }
            let n = places.at(press.at.y)?;
            let (s, m) = (row(n), press.modifiers);
            state.draws = !press.second;
            state.again = state.open == Some(n);
            if press.second {
                if !state.picked.blocks().any(|b| b.has(s)) {
                    state.picked.put(s);
                }
            } else if m.shift {
                state.picked.stretch(s);
            } else if m.command || m.ctrl {
                state.draws = state.picked.toggle(s, s);
            } else {
                state.picked.put(s);
            }
            return None;
        }
        let at = response.interact_pointer_pos();
        let on = at.and_then(|p| places.at(p.y));
        if !down && std::mem::take(&mut state.draws) && state.chosen().len() > 1 {
            // Whoever drew over several looks at them, not at the parts of one.
            state.open = None;
        }
        if let Some(n) = on.filter(|_| down && state.draws && state.press.is_none()) {
            let held = ui.input(|i| i.pointer.primary_down());
            if held && row(n) != state.picked.head() {
                state.picked.stretch(row(n));
            }
        }
        let n = state.cursor();
        if press::twice(response) {
            if on == Some(n) {
                return self.enter(state);
            }
        } else if response.clicked() && ui.input(|i| i.modifiers.is_none()) && on == Some(n) {
            if self.lines[n].door {
                return Some(Ask::Through(n));
            }
            state.open = (!state.again).then_some(n);
            state.reveal = !state.again;
        }
        None
    }

    /// Does what Enter does with the line the cursor is on.
    fn enter(&self, state: &mut OutlineState) -> Option<Ask> {
        let n = state.cursor();
        let line = self.lines.get(n)?;
        if line.is_gone() {
            return (!self.locked).then(|| Ask::PutBack(vec![n]));
        }
        if line.door {
            return Some(Ask::Through(n));
        }
        state.open(true);
        state.reveal = true;
        None
    }

    /// Does what the keys ask that were pressed, one after the other until the program has
    /// something to do. While it `has` already they wait.
    pub(super) fn keys(&self, ui: &Ui, id: Id, state: &mut OutlineState, has: bool) -> Option<Ask> {
        if !ui.memory(|m| m.has_focus(id)) {
            if state.adding.is_none() {
                state.waits.clear();
            }
            return None;
        }
        let rests = state.open.is_none() && state.waits.is_empty();
        if rests && Popup::is_any_open(ui.ctx()) {
            // They are the menu's.
            return None;
        }
        let mut events = std::mem::take(&mut state.waits);
        ui.input_mut(|i| {
            i.events.retain(|e| {
                let ours = self.is_ours(e, state.open.is_some());
                if ours {
                    events.push(e.clone());
                }
                !ours
            });
        });
        if self.busy || has {
            state.waits = events;
            return None;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few lines
        let page = (ui.clip_rect().height() / ROW).max(2.0) as usize - 1;
        let mut events = events.into_iter();
        while let Some(e) = events.next() {
            match self.key(state, &e, page) {
                Did::Nothing => {}
                Did::Ask(ask) => {
                    state.waits = events.collect();
                    if !state.waits.is_empty() {
                        ui.ctx().request_repaint();
                    }
                    return Some(ask);
                }
                Did::Left => {
                    // What comes behind it is typed there.
                    ui.input_mut(|i| i.events.splice(0..0, events).for_each(drop));
                    return None;
                }
            }
        }
        None
    }

    /// Whether the lines have a use for `event`.
    fn is_ours(&self, event: &Event, open: bool) -> bool {
        match event {
            Event::Copy => true,
            Event::Cut | Event::Paste(_) => !self.locked,
            Event::Text(t) => self.can_add() && !t.trim().is_empty(),
            Event::Key {
                key,
                pressed: true,
                modifiers: m,
                ..
            } => {
                let (none, ctrl) = (m.is_none(), m.command_only());
                match key {
                    Key::ArrowUp | Key::ArrowDown if m.alt => *m == Modifiers::ALT && !self.locked,
                    Key::ArrowUp
                    | Key::ArrowDown
                    | Key::PageUp
                    | Key::PageDown
                    | Key::Home
                    | Key::End => none || m.shift_only(),
                    Key::Enter => none || ctrl,
                    Key::Escape => none && open,
                    Key::Delete | Key::Backspace => none && !self.locked,
                    Key::Insert => none && self.can_add(),
                    Key::D => ctrl && !self.locked,
                    Key::A => ctrl,
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn key(&self, state: &mut OutlineState, event: &Event, page: usize) -> Did {
        let all = self.lines.len();
        let mut chosen = state.chosen();
        chosen.retain(|n| self.lines.get(*n).is_some_and(|l| !l.door));
        if matches!(event, Event::Copy) {
            return ask(chosen, Ask::Copy);
        }
        // Nothing else can be done with what isn't there any more.
        chosen.retain(|n| !self.lines[*n].is_gone());
        let (key, m) = match event {
            Event::Cut => return ask(chosen, Ask::Cut),
            Event::Paste(text) => {
                let gap = Gap {
                    after: state.chosen().last().copied(),
                    ..Gap::default()
                };
                return Did::Ask(Ask::Paste(gap, text.clone()));
            }
            Event::Text(t) => {
                // Under a heading it goes where the person is, in a plain list to the others that
                // were put in.
                state.add(self.heads.is_none() || all == 0);
                if let Some(a) = &mut state.adding {
                    t.trim_start().clone_into(&mut a.text);
                }
                return Did::Left;
            }
            Event::Key { key, modifiers, .. } => (*key, *modifiers),
            _ => return Did::Nothing,
        };
        let by = isize::try_from(page).unwrap_or(isize::MAX);
        let to = match key {
            Key::ArrowUp if m.alt => return ask(chosen, |of| Ask::Move(of, false)),
            Key::ArrowDown if m.alt => return ask(chosen, |of| Ask::Move(of, true)),
            Key::ArrowDown if m.is_none() && self.can_add() && state.cursor() + 1 >= all => {
                state.add(true);
                return Did::Left;
            }
            Key::ArrowUp => Step::Rows(-1),
            Key::ArrowDown => Step::Rows(1),
            Key::PageUp => Step::Rows(-by),
            Key::PageDown => Step::Rows(by),
            Key::Home => Step::RowEnd(false),
            Key::End => Step::RowEnd(true),
            Key::Enter if m.command => {
                let n = state.cursor();
                let leads = |l: &Line<'_>| l.leads && !l.is_gone();
                return match self.lines.get(n).filter(|l| leads(l)) {
                    Some(line) if line.forks() => {
                        state.forks = Some(n);
                        Did::Left
                    }
                    Some(_) => Did::Ask(Ask::Go(n)),
                    None => Did::Nothing,
                };
            }
            Key::Enter => {
                return match self.enter(state) {
                    Some(ask) => Did::Ask(ask),
                    None if state.enter => Did::Left,
                    None => Did::Nothing,
                };
            }
            Key::Escape => {
                state.open = None;
                return Did::Nothing;
            }
            Key::Delete | Key::Backspace => return ask(chosen, Ask::Take),
            Key::Insert => {
                state.add(all == 0);
                return Did::Left;
            }
            Key::D => return ask(chosen, Ask::Again),
            Key::A => {
                if all > 0 {
                    let cursor = state.picked.cursor;
                    state.picked.more.clear();
                    state.picked.set(row(0), row(all - 1));
                    state.picked.cursor = cursor;
                }
                return Did::Nothing;
            }
            _ => return Did::Nothing,
        };
        let from = if m.shift {
            state.picked.head()
        } else {
            state.picked.cursor
        };
        let to = step(from, to, all, 1);
        // Whoever goes through the lines wants to see them.
        state.open = None;
        if m.shift {
            state.picked.stretch(to);
        } else {
            state.picked.put(to);
        }
        state.reveal = true;
        Did::Nothing
    }
}
