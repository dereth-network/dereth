//! What one frame is told of all that came in.
//!
//! Egui takes a frame's events together: a press is where the pointer is at the end of them, with
//! the keys that are held then, and what is typed goes to the one who has the keyboard then. While a
//! frame takes long a person does several things, and a value typed before a click would land
//! where the click leads. So a frame is told only as much as can't be mistaken, and the next one
//! the rest.

use egui::{Event, Key};

/// Leaves in `events` what the next frame is told, and answers what waits for the one after.
pub(crate) fn rest(events: &mut Vec<Event>) -> Vec<Event> {
    let mut typed = false;
    for (i, event) in events.iter().enumerate() {
        if leads_on(event) {
            // What was typed before it is still for the one who has the keyboard now.
            return events.split_off(if typed { i } else { i + 1 });
        }
        typed |= matches!(
            event,
            Event::Key { pressed: true, .. }
                | Event::Text(_)
                | Event::Ime(_)
                | Event::Copy
                | Event::Cut
                | Event::Paste(_)
        );
    }
    Vec::new()
}

/// After it the pointer may be elsewhere, or the keyboard. A key that is held down doesn't count:
/// its strokes would come faster than slow frames, and go on after it is let go of.
fn leads_on(event: &Event) -> bool {
    match event {
        Event::PointerButton { .. } => true,
        Event::Key {
            key,
            pressed: true,
            repeat: false,
            modifiers: m,
            ..
        } => {
            let shortcut = m.ctrl || m.alt || m.command;
            shortcut || matches!(key, Key::Tab | Key::Enter | Key::Escape) || is_function(*key)
        }
        _ => false,
    }
}

/// One of the keys above the digits: programs have them do something.
fn is_function(key: Key) -> bool {
    (Key::F1..=Key::F35).contains(&key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, Modifiers, PointerButton};

    fn key(key: Key, modifiers: Modifiers, repeat: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers,
        }
    }

    fn text(t: &str) -> Event {
        Event::Text(t.to_owned())
    }

    fn button(pressed: bool) -> Event {
        Event::PointerButton {
            pos: pos2(1.0, 1.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    /// How many events each frame is told of.
    fn frames(mut events: Vec<Event>) -> Vec<usize> {
        let mut told = Vec::new();
        while !events.is_empty() {
            let rest = rest(&mut events);
            told.push(events.len());
            events = rest;
        }
        told
    }

    #[test]
    fn a_press_ends_a_frame_and_what_was_typed_comes_before_it() {
        let moved = || Event::PointerMoved(pos2(2.0, 2.0));
        assert_eq!(frames(vec![moved(), moved()]), [2]);
        assert_eq!(
            frames(vec![moved(), button(true), moved(), button(false)]),
            [2, 2]
        );
        assert_eq!(frames(vec![text("5"), moved(), button(true)]), [2, 1]);
    }

    #[test]
    fn letters_come_together_and_a_key_that_leads_on_alone() {
        let plain = |k| key(k, Modifiers::NONE, false);
        assert_eq!(
            frames(vec![
                plain(Key::Num5),
                text("5"),
                plain(Key::Num6),
                text("6")
            ]),
            [4]
        );
        assert_eq!(
            frames(vec![text("5"), plain(Key::Tab), text("6")]),
            [1, 1, 1]
        );
        assert_eq!(
            frames(vec![plain(Key::F5), key(Key::S, Modifiers::CTRL, false)]),
            [1, 1]
        );
        assert_eq!(
            frames(vec![plain(Key::ArrowDown), plain(Key::ArrowDown)]),
            [2]
        );
    }

    #[test]
    fn a_key_that_is_held_down_never_falls_behind() {
        let mut events = vec![key(Key::Enter, Modifiers::NONE, false)];
        events.extend((0..30).map(|_| key(Key::Enter, Modifiers::NONE, true)));
        assert_eq!(frames(events), [1, 30]);
    }
}
