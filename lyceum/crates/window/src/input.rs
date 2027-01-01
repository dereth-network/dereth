//! From the keys to egui's events: the same for a window and for a script.

use egui::{Event, Key, Modifiers};

use crate::clipboard::Clipboard;

/// A key that went down or up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Press<'a> {
    /// What the keyboard's layout makes of it.
    pub key: Option<Key>,
    /// What is printed there on an American keyboard: shortcuts work by it where the layout has
    /// other letters.
    pub place: Option<Key>,
    /// What it types.
    pub text: Option<&'a str>,
    pub modifiers: Modifiers,
    pub down: bool,
    /// It is held, and this is one more of it.
    pub repeat: bool,
}

/// The modifiers as egui has them: its `command` is the key shortcuts are made with.
pub(crate) fn modifiers(ctrl: bool, shift: bool, alt: bool, logo: bool) -> Modifiers {
    let mac = cfg!(target_os = "macos");
    Modifiers {
        alt,
        ctrl,
        shift,
        mac_cmd: mac && logo,
        command: if mac { logo } else { ctrl },
    }
}

/// What a key means to egui: a copy, a cut or a paste, or the key and what it types.
pub(crate) fn press(p: &Press<'_>, clipboard: &Clipboard, events: &mut Vec<Event>) {
    let m = p.modifiers;
    let key = p.key.or(p.place);
    if p.down {
        match key.and_then(|k| shortcut(k, m)) {
            Some(Key::Paste) => {
                events.extend(clipboard.get().map(Event::Paste));
                return;
            }
            Some(Key::Cut) => return events.push(Event::Cut),
            Some(_) => return events.push(Event::Copy),
            None => {}
        }
    }
    if let Some(key) = key {
        events.push(Event::Key {
            key,
            physical_key: p.place,
            pressed: p.down,
            repeat: p.repeat,
            modifiers: m,
        });
    }
    // A key held with Ctrl is a shortcut and types nothing; with Alt only a Mac types with it.
    let types = !m.command && !m.ctrl && (!m.alt || cfg!(target_os = "macos"));
    if let Some(text) = p.text.filter(|_| p.down && types) {
        if !text.is_empty() && text.chars().all(printable) {
            events.push(Event::Text(text.to_owned()));
        }
    }
}

/// Which of copy, cut and paste a key is, if any. With Shift beside Ctrl it is free for the
/// program.
fn shortcut(key: Key, m: Modifiers) -> Option<Key> {
    let plain = !m.alt && !m.shift;
    let old = !cfg!(target_os = "macos");
    match key {
        Key::Copy | Key::Cut | Key::Paste => Some(key),
        Key::C if m.command && plain => Some(Key::Copy),
        Key::X if m.command && plain => Some(Key::Cut),
        Key::V if m.command && plain => Some(Key::Paste),
        Key::Insert if old && m.command && plain => Some(Key::Copy),
        Key::Delete if old && m == Modifiers::SHIFT => Some(Key::Cut),
        Key::Insert if old && m == Modifiers::SHIFT => Some(Key::Paste),
        _ => None,
    }
}

/// Neither a control character nor one of those some systems send for keys without a letter.
fn printable(c: char) -> bool {
    let private = matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{10ffff}');
    !private && !c.is_control()
}
