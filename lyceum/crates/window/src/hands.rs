//! From the events of the system's window to egui's: the pointer, fingers, keys, input methods,
//! files that are dragged in, and the keyboard's coming and going.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{
    pos2, vec2, DroppedFile, Event, HoveredFile, ImeEvent, Key, Modifiers, MouseWheelUnit,
    PointerButton, Pos2, RawInput, TouchDeviceId, TouchId,
};
use winit::dpi::PhysicalPosition;
use winit::event::{
    ElementState, Ime, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent,
};
use winit::keyboard::{self, NamedKey, PhysicalKey};

use crate::clipboard::Clipboard;
use crate::input::{self, Press};

/// What a person's hands are doing, as far as the system tells it.
#[derive(Debug, Default)]
pub(crate) struct Hands {
    pointer: Pos2,
    /// The buttons that are down.
    down: Vec<PointerButton>,
    /// The pointer is outside of the window.
    out: bool,
    modifiers: Modifiers,
    /// The finger that is the pointer: the first of several.
    finger: Option<u64>,
}

impl Hands {
    /// Hands an event of the window to egui, `scale` pixels being a point. Says whether it was
    /// one for egui.
    pub fn take(
        &mut self,
        event: &WindowEvent,
        scale: f32,
        clipboard: &Clipboard,
        input: &mut RawInput,
    ) -> bool {
        let events = &mut input.events;
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = point(*position, scale);
                events.push(Event::PointerMoved(self.pointer));
            }
            WindowEvent::CursorEntered { .. } => {
                self.out = false;
                return false;
            }
            WindowEvent::CursorLeft { .. } => {
                self.out = true;
                // With a button down it is still the window's, wherever it goes.
                if !self.down.is_empty() {
                    return false;
                }
                events.push(Event::PointerGone);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    MouseButton::Left => PointerButton::Primary,
                    MouseButton::Right => PointerButton::Secondary,
                    MouseButton::Middle => PointerButton::Middle,
                    MouseButton::Back => PointerButton::Extra1,
                    MouseButton::Forward => PointerButton::Extra2,
                    MouseButton::Other(_) => return false,
                };
                self.button(button, *state == ElementState::Pressed, events);
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let (unit, delta) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (MouseWheelUnit::Line, vec2(*x, *y)),
                    MouseScrollDelta::PixelDelta(p) => {
                        (MouseWheelUnit::Point, point(*p, scale).to_vec2())
                    }
                };
                events.push(Event::MouseWheel {
                    unit,
                    delta,
                    phase: stage(*phase),
                    modifiers: self.modifiers,
                });
            }
            WindowEvent::PinchGesture { delta, .. } => {
                if !delta.is_finite() {
                    return false;
                }
                #[allow(clippy::cast_possible_truncation)] // a small share
                events.push(Event::Zoom(1.0 + *delta as f32));
            }
            WindowEvent::ModifiersChanged(m) => {
                let m = m.state();
                self.modifiers =
                    input::modifiers(m.control_key(), m.shift_key(), m.alt_key(), m.super_key());
                events.push(Event::ModifiersChanged(self.modifiers));
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let down = event.state == ElementState::Pressed;
                // One that was down when the window got the keyboard was pressed for another
                // window.
                if down && *is_synthetic {
                    return false;
                }
                let press = Press {
                    key: None,
                    place: None,
                    text: event.text.as_deref(),
                    modifiers: self.modifiers,
                    down,
                    repeat: event.repeat,
                };
                key(
                    &event.logical_key,
                    event.physical_key,
                    press,
                    clipboard,
                    events,
                );
            }
            WindowEvent::Ime(ime) => events.push(Event::Ime(match ime {
                Ime::Preedit(text, active) => ImeEvent::Preedit {
                    text: text.clone(),
                    active_range_chars: active.map(|(a, b)| letters(text, a)..letters(text, b)),
                },
                Ime::Commit(text) => ImeEvent::Commit(text.clone()),
                // What was half typed goes with the input method.
                Ime::Disabled => ImeEvent::Preedit {
                    text: String::new(),
                    active_range_chars: None,
                },
                Ime::Enabled => return false,
            })),
            WindowEvent::Focused(on) => {
                input.focused = *on;
                if !on {
                    // Nobody tells what is let go of while another window has the keyboard.
                    while let Some(button) = self.down.last().copied() {
                        self.button(button, false, events);
                    }
                    self.modifiers = Modifiers::NONE;
                    events.push(Event::ModifiersChanged(self.modifiers));
                }
                events.push(Event::WindowFocused(*on));
            }
            WindowEvent::Touch(touch) => self.touch(touch, scale, events),
            WindowEvent::HoveredFile(path) => input.hovered_files.push(HoveredFile {
                path: Some(path.clone()),
                ..HoveredFile::default()
            }),
            WindowEvent::HoveredFileCancelled => input.hovered_files.clear(),
            WindowEvent::DroppedFile(path) => {
                input.hovered_files.clear();
                input.dropped_files.push(Arc::new(Dropped(path.clone())));
            }
            WindowEvent::ThemeChanged(theme) => input.system_theme = Some(shade(*theme)),
            _ => return false,
        }
        true
    }

    fn button(&mut self, button: PointerButton, pressed: bool, events: &mut Vec<Event>) {
        self.down.retain(|b| *b != button);
        if pressed {
            self.down.push(button);
        }
        events.push(Event::PointerButton {
            pos: self.pointer,
            button,
            pressed,
            modifiers: self.modifiers,
        });
        if self.out && self.down.is_empty() {
            events.push(Event::PointerGone);
        }
    }

    /// Fingers are told apart, and the first is the pointer too.
    fn touch(&mut self, touch: &Touch, scale: f32, events: &mut Vec<Event>) {
        let pos = point(touch.location, scale);
        let mut device = DefaultHasher::new();
        touch.device_id.hash(&mut device);
        #[allow(clippy::cast_possible_truncation)] // between nought and one
        let force = touch.force.map(|f| f.normalized() as f32);
        events.push(Event::Touch {
            device_id: TouchDeviceId(device.finish()),
            id: TouchId(touch.id),
            phase: stage(touch.phase),
            pos,
            force,
        });
        let first = match (touch.phase, self.finger) {
            (TouchPhase::Started, None) => true,
            (_, finger) => finger == Some(touch.id),
        };
        if !first {
            return;
        }
        self.pointer = pos;
        self.out = false;
        events.push(Event::PointerMoved(pos));
        match touch.phase {
            TouchPhase::Started => {
                self.finger = Some(touch.id);
                self.button(PointerButton::Primary, true, events);
            }
            TouchPhase::Moved => {}
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.finger = None;
                self.button(PointerButton::Primary, false, events);
                events.push(Event::PointerGone);
            }
        }
    }
}

/// A key, by what the keyboard's layout makes of it and by its place.
fn key(
    logical: &keyboard::Key,
    place: PhysicalKey,
    press: Press<'_>,
    clipboard: &Clipboard,
    events: &mut Vec<Event>,
) {
    let key = match logical {
        // The input method has taken it.
        keyboard::Key::Named(NamedKey::Process) => return,
        keyboard::Key::Named(name) => Key::from_name(&format!("{name:?}")),
        keyboard::Key::Character(c) => Key::from_name(c),
        _ => None,
    };
    let place = match place {
        PhysicalKey::Code(code) => Key::from_name(&format!("{code:?}")),
        PhysicalKey::Unidentified(_) => None,
    };
    if *logical == keyboard::Key::Named(NamedKey::ContextMenu) {
        // Egui has no key of that name. To every program this is the same.
        let press = Press {
            key: Some(Key::F10),
            place,
            modifiers: press.modifiers | Modifiers::SHIFT,
            ..press
        };
        input::press(&press, clipboard, events);
        return;
    }
    input::press(
        &Press {
            key,
            place,
            ..press
        },
        clipboard,
        events,
    );
}

/// How many letters there are before this byte.
fn letters(text: &str, byte: usize) -> usize {
    text.char_indices().take_while(|(i, _)| *i < byte).count()
}

fn point(p: PhysicalPosition<f64>, scale: f32) -> Pos2 {
    #[allow(clippy::cast_possible_truncation)] // a place in the window
    let (x, y) = (p.x as f32, p.y as f32);
    pos2(x / scale, y / scale)
}

fn stage(phase: TouchPhase) -> egui::TouchPhase {
    match phase {
        TouchPhase::Started => egui::TouchPhase::Start,
        TouchPhase::Moved => egui::TouchPhase::Move,
        TouchPhase::Ended => egui::TouchPhase::End,
        TouchPhase::Cancelled => egui::TouchPhase::Cancel,
    }
}

/// Light or dark, as the system has it.
pub(crate) fn shade(theme: winit::window::Theme) -> egui::Theme {
    match theme {
        winit::window::Theme::Light => egui::Theme::Light,
        winit::window::Theme::Dark => egui::Theme::Dark,
    }
}

/// A file that was let go of over the window.
#[derive(Debug)]
pub(crate) struct Dropped(pub PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| format!("{}: {e}", self.0.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::event::DeviceId;
    use winit::keyboard::{KeyCode, NativeKeyCode, SmolStr};

    /// Hands, and what egui is told of them on a display of scale 2.
    #[derive(Default)]
    struct Told {
        hands: Hands,
        input: RawInput,
    }

    impl Told {
        fn of(events: impl IntoIterator<Item = WindowEvent>) -> Self {
            let mut told = Self::default();
            for e in events {
                told.add(&e);
            }
            told
        }

        fn add(&mut self, event: &WindowEvent) -> bool {
            let clipboard = Clipboard::Own("copied".to_owned());
            self.hands.take(event, 2.0, &clipboard, &mut self.input)
        }

        fn events(&mut self) -> Vec<Event> {
            std::mem::take(&mut self.input.events)
        }
    }

    fn moved(x: f64, y: f64) -> WindowEvent {
        WindowEvent::CursorMoved {
            device_id: DeviceId::dummy(),
            position: PhysicalPosition::new(x, y),
        }
    }

    fn button(state: ElementState) -> WindowEvent {
        WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state,
            button: MouseButton::Left,
        }
    }

    fn left() -> WindowEvent {
        WindowEvent::CursorLeft {
            device_id: DeviceId::dummy(),
        }
    }

    fn finger(id: u64, phase: TouchPhase, x: f64) -> WindowEvent {
        WindowEvent::Touch(Touch {
            device_id: DeviceId::dummy(),
            phase,
            location: PhysicalPosition::new(x, 0.0),
            force: None,
            id,
        })
    }

    fn typed(
        logical: &keyboard::Key,
        code: KeyCode,
        text: &str,
        modifiers: Modifiers,
    ) -> Vec<Event> {
        let press = Press {
            key: None,
            place: None,
            text: Some(text),
            modifiers,
            down: true,
            repeat: false,
        };
        let mut events = Vec::new();
        let clipboard = Clipboard::Own("copied".to_owned());
        key(
            logical,
            PhysicalKey::Code(code),
            press,
            &clipboard,
            &mut events,
        );
        events
    }

    fn letter(c: &str) -> keyboard::Key {
        keyboard::Key::Character(SmolStr::new(c))
    }

    fn pressed(events: &[Event]) -> Option<Key> {
        events.iter().find_map(|e| match e {
            Event::Key { key, .. } => Some(*key),
            _ => None,
        })
    }

    #[test]
    fn the_pointer_is_told_in_points() {
        let events = Told::of([moved(300.0, 50.0)]).events();
        assert_eq!(events, [Event::PointerMoved(pos2(150.0, 25.0))]);
    }

    #[test]
    fn a_drag_goes_on_outside_of_the_window_and_the_pointer_is_gone_after_it() {
        let mut told = Told::of([moved(10.0, 10.0), button(ElementState::Pressed)]);
        told.events();
        assert!(!told.add(&left()), "it is still being dragged");
        told.add(&moved(-40.0, 10.0));
        assert_eq!(told.events(), [Event::PointerMoved(pos2(-20.0, 5.0))]);
        told.add(&button(ElementState::Released));
        let events = told.events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[1], Event::PointerGone);
    }

    #[test]
    fn the_pointer_that_leaves_is_gone() {
        let events = Told::of([moved(10.0, 10.0), left()]).events();
        assert_eq!(events[1], Event::PointerGone);
    }

    #[test]
    fn what_is_held_is_let_go_when_another_window_gets_the_keyboard() {
        let mut told = Told::of([moved(10.0, 10.0), button(ElementState::Pressed)]);
        told.events();
        told.add(&WindowEvent::Focused(false));
        let events = told.events();
        assert!(matches!(
            events[0],
            Event::PointerButton { pressed: false, .. }
        ));
        assert_eq!(events[1], Event::ModifiersChanged(Modifiers::NONE));
        assert_eq!(events[2], Event::WindowFocused(false));
        assert!(!told.input.focused);
    }

    #[test]
    fn the_first_finger_is_the_pointer_and_the_second_is_not() {
        use TouchPhase::{Ended, Moved, Started};
        let mut told = Told::of([finger(7, Started, 20.0)]);
        let events = told.events();
        assert!(matches!(events[0], Event::Touch { .. }));
        assert_eq!(events[1], Event::PointerMoved(pos2(10.0, 0.0)));
        assert!(matches!(
            events[2],
            Event::PointerButton { pressed: true, .. }
        ));
        for other in [finger(8, Started, 90.0), finger(8, Moved, 80.0)] {
            told.add(&other);
            assert_eq!(told.events().len(), 1, "a finger and no pointer");
        }
        told.add(&finger(7, Ended, 20.0));
        assert_eq!(told.events().last(), Some(&Event::PointerGone));
        told.add(&finger(8, Moved, 70.0));
        assert_eq!(told.events().len(), 1, "it does not become the pointer");
    }

    #[test]
    fn an_input_method_says_where_it_is_in_letters() {
        let events = Told::of([WindowEvent::Ime(Ime::Preedit(
            "\u{304b}\u{306a}x".to_owned(),
            Some((3, 7)),
        ))])
        .events();
        assert_eq!(
            events,
            [Event::Ime(ImeEvent::Preedit {
                text: "\u{304b}\u{306a}x".to_owned(),
                active_range_chars: Some(1..3),
            })]
        );
    }

    #[test]
    fn a_file_let_go_of_is_there_to_read_and_no_longer_hovers() {
        let path = PathBuf::from("swords.tsv");
        let told = Told::of([
            WindowEvent::HoveredFile(path.clone()),
            WindowEvent::DroppedFile(path.clone()),
        ]);
        assert!(told.input.hovered_files.is_empty());
        assert_eq!(told.input.dropped_files[0].path(), path);
    }

    #[test]
    fn every_key_of_an_ordinary_keyboard_has_its_name() {
        for (i, c) in ('a'..='z').enumerate() {
            let upper = c.to_ascii_uppercase().to_string();
            let want = Key::from_name(&upper);
            assert!(want.is_some());
            for logical in [c.to_string(), upper.clone()] {
                let events = typed(&letter(&logical), KeyCode::F20, &logical, Modifiers::NONE);
                assert_eq!(pressed(&events), want, "{logical}");
                assert_eq!(events[1], Event::Text(logical));
            }
            let code = format!("Key{upper}");
            assert_eq!(Key::from_name(&code), want, "{code} is letter {i}");
        }
        for (name, want) in [
            (NamedKey::Enter, Key::Enter),
            (NamedKey::Tab, Key::Tab),
            (NamedKey::Space, Key::Space),
            (NamedKey::ArrowUp, Key::ArrowUp),
            (NamedKey::ArrowDown, Key::ArrowDown),
            (NamedKey::ArrowLeft, Key::ArrowLeft),
            (NamedKey::ArrowRight, Key::ArrowRight),
            (NamedKey::PageUp, Key::PageUp),
            (NamedKey::PageDown, Key::PageDown),
            (NamedKey::Home, Key::Home),
            (NamedKey::End, Key::End),
            (NamedKey::Insert, Key::Insert),
            (NamedKey::Delete, Key::Delete),
            (NamedKey::Backspace, Key::Backspace),
            (NamedKey::Escape, Key::Escape),
            (NamedKey::F1, Key::F1),
            (NamedKey::F11, Key::F11),
            (NamedKey::F24, Key::F24),
            (NamedKey::BrowserBack, Key::BrowserBack),
        ] {
            let events = typed(
                &keyboard::Key::Named(name),
                KeyCode::F20,
                "\r",
                Modifiers::NONE,
            );
            assert_eq!(pressed(&events), Some(want), "{name:?}");
            assert_eq!(events.len(), 1, "{name:?} types nothing");
        }
        for c in "0123456789-=[];'\\,./`+?|:".chars() {
            let events = typed(&letter(&c.to_string()), KeyCode::F20, "", Modifiers::NONE);
            assert_ne!(pressed(&events), Some(Key::F20), "{c}");
        }
        for code in [
            KeyCode::Digit1,
            KeyCode::Numpad7,
            KeyCode::NumpadEnter,
            KeyCode::NumpadAdd,
            KeyCode::NumpadSubtract,
            KeyCode::Minus,
            KeyCode::Equal,
            KeyCode::BracketLeft,
            KeyCode::BracketRight,
            KeyCode::Semicolon,
            KeyCode::Quote,
            KeyCode::Backslash,
            KeyCode::Comma,
            KeyCode::Period,
            KeyCode::Slash,
            KeyCode::Backquote,
            KeyCode::ArrowLeft,
            KeyCode::F5,
        ] {
            assert!(Key::from_name(&format!("{code:?}")).is_some(), "{code:?}");
        }
    }

    #[test]
    fn shortcuts_go_by_the_place_of_a_key_where_the_layout_has_other_letters() {
        let mac = cfg!(target_os = "macos");
        let ctrl = input::modifiers(!mac, false, false, mac);
        let russian = letter("\u{441}");
        assert_eq!(typed(&russian, KeyCode::KeyC, "", ctrl), [Event::Copy]);
        assert_eq!(
            typed(&russian, KeyCode::KeyV, "", ctrl),
            [Event::Paste("copied".to_owned())]
        );
        // The letter counts where there is one: on this layout Q is where A is on others.
        let events = typed(&letter("q"), KeyCode::KeyA, "", ctrl);
        assert_eq!(pressed(&events), Some(Key::Q));
    }

    #[test]
    fn the_menu_key_is_the_other_way_to_ask_for_a_menu() {
        let menu = keyboard::Key::Named(NamedKey::ContextMenu);
        let events = typed(&menu, KeyCode::ContextMenu, "", Modifiers::NONE);
        let [Event::Key { key, modifiers, .. }] = &events[..] else {
            panic!("{events:?}")
        };
        assert_eq!((*key, *modifiers), (Key::F10, Modifiers::SHIFT));
    }

    #[test]
    fn a_key_the_input_method_takes_is_not_told() {
        let taken = keyboard::Key::Named(NamedKey::Process);
        assert!(typed(&taken, KeyCode::KeyA, "a", Modifiers::NONE).is_empty());
        let unknown = PhysicalKey::Unidentified(NativeKeyCode::Unidentified);
        let mut events = Vec::new();
        let press = Press {
            key: None,
            place: None,
            text: Some("\u{e9}"),
            modifiers: Modifiers::NONE,
            down: true,
            repeat: false,
        };
        let clipboard = Clipboard::Own(String::new());
        key(&letter("\u{e9}"), unknown, press, &clipboard, &mut events);
        assert_eq!(events, [Event::Text("\u{e9}".to_owned())]);
    }
}
