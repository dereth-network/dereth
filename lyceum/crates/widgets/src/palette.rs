//! Everything the program can do, in one list: found by typing, or by its keys.
//!
//! The program names what it can do once, as [`Command`]s. [`Palette::show`] opens the list with
//! Ctrl+K and answers which one the person chose there, or pressed the keys of.

use std::borrow::Cow;

use egui::{
    pos2, vec2, Align2, Area, Context, Frame, Id, Key, KeyboardShortcut, Modifiers, Order, Sense,
    UiBuilder,
};
use serde::{Deserialize, Serialize};

use crate::chip::Chip;
use crate::find::Words;
use crate::list::{finder, Entry, List, ListState};
use crate::press::give_back;
use crate::text::nothing_to_undo;
use crate::theme::ROW;

/// The keys that open the list.
pub const KEYS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::K);
/// How many of the last ones are remembered.
const LAST: usize = 6;
/// How much farther down one is that is found by the other words for it, and one that few want.
const ALSO: u32 = 1 << 14;
const LATE: u32 = 1 << 16;
/// The height of an entry.
const EACH: f32 = ROW + 6.0;

/// Something the program can do.
#[derive(Clone, Debug)]
pub struct Command<'a> {
    name: Cow<'a, str>,
    words: Cow<'a, str>,
    group: Cow<'a, str>,
    also: Cow<'a, str>,
    late: bool,
    keys: Option<KeyboardShortcut>,
    tip: Option<Cow<'a, str>>,
    not_now: Option<Cow<'a, str>>,
}

impl<'a> Command<'a> {
    /// A command in the words the person knows it by. Its name is the program's own, and what it
    /// is remembered under.
    pub fn new(name: impl Into<Cow<'a, str>>, words: impl Into<Cow<'a, str>>) -> Self {
        Self {
            name: name.into(),
            words: words.into(),
            group: "".into(),
            also: "".into(),
            late: false,
            keys: None,
            tip: None,
            not_now: None,
        }
    }

    /// What it is about: `Weapon`, `Month`.
    #[must_use]
    pub fn group(mut self, group: impl Into<Cow<'a, str>>) -> Self {
        self.group = group.into();
        self
    }

    /// Other words a person may look for it by: `delete` for *Take out*. It is found by them after
    /// those that say them.
    #[must_use]
    pub fn also(mut self, words: impl Into<Cow<'a, str>>) -> Self {
        self.also = words.into();
        self
    }

    /// Few want it: it is found after all others that fit, unless it is called just as was typed.
    #[must_use]
    pub fn late(mut self) -> Self {
        self.late = true;
        self
    }

    /// The keys that do it without the list.
    #[must_use]
    pub fn keys(mut self, modifiers: Modifiers, key: Key) -> Self {
        self.keys = Some(KeyboardShortcut::new(modifiers, key));
        self
    }

    /// More of what it does, read where the pointer rests on it.
    #[must_use]
    pub fn tip(mut self, words: impl Into<Cow<'a, str>>) -> Self {
        self.tip = Some(words.into());
        self
    }

    /// It can't be done now, and why.
    #[must_use]
    pub fn not_now(mut self, why: impl Into<Cow<'a, str>>) -> Self {
        self.not_now = Some(why.into());
        self
    }

    /// The program's name for it.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its keys in words: `Ctrl+Shift+S`.
    #[must_use]
    pub fn keys_words(&self) -> Option<String> {
        self.keys.map(|k| key_words(&k))
    }
}

/// Keys in words: `Ctrl+Shift+S`.
#[must_use]
pub fn key_words(keys: &KeyboardShortcut) -> String {
    let m = keys.modifiers;
    let mac = cfg!(target_os = "macos");
    let mut words = String::new();
    for (held, name) in [
        (m.command && mac, "Cmd+"),
        (m.ctrl || (m.command && !mac), "Ctrl+"),
        (m.alt, if mac { "Option+" } else { "Alt+" }),
        (m.shift, "Shift+"),
    ] {
        if held {
            words.push_str(name);
        }
    }
    words.push_str(match keys.logical_key {
        Key::PageUp => "Page Up",
        Key::PageDown => "Page Down",
        Key::Minus => "-",
        Key::Plus => "+",
        Key::Equals => "=",
        Key::Comma => ",",
        Key::Period => ".",
        k => k.name(),
    });
    words
}

/// Whether the list is open, and what was done last. Worth keeping between starts.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PaletteState {
    /// The names of the last commands, the newest first.
    last: Vec<String>,
    #[serde(skip)]
    open: Option<Open>,
    /// A command whose keys were pressed while a text was typed, and who has the keyboard again
    /// after it: it is done when the text is taken.
    #[serde(skip)]
    waits: Option<(String, Option<Id>)>,
    /// Why nothing came of the keys that were pressed.
    #[serde(skip)]
    refused: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct Open {
    /// Who had the keyboard before.
    had: Option<Id>,
    typed: String,
    /// The commands that fit, the nearest first, and what was typed for them.
    order: Vec<usize>,
    found: Option<String>,
    list: ListState,
}

impl PaletteState {
    /// Opens the list: for a button that says so.
    pub fn open(&mut self) {
        self.open.get_or_insert_default();
    }

    /// What was asked for by its keys and can't be done now, and why: said once, for the program
    /// to tell.
    pub fn refused(&mut self) -> Option<String> {
        self.refused.take()
    }

    /// The list is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// The list of all commands.
#[must_use = "the list is drawn by `show`"]
#[derive(Clone, Copy, Debug)]
pub struct Palette<'a> {
    commands: &'a [Command<'a>],
    asks: &'a str,
}

impl<'a> Palette<'a> {
    /// The list of these commands.
    pub fn new(commands: &'a [Command<'a>]) -> Self {
        Self {
            commands,
            asks: "Search commands",
        }
    }

    /// What the list asks while nothing is typed.
    pub fn asks(mut self, asks: &'a str) -> Self {
        self.asks = asks;
        self
    }

    /// Hears Ctrl+K and the commands' keys, draws the list while it is open, and answers the
    /// command to do, by its place among them.
    ///
    /// Called after everything else in the window: a table or a field that has the keyboard hears
    /// its own keys first. What is being typed when a command's keys are pressed is taken before
    /// the command is answered. The keyboard is then again where it was, unless the program gives
    /// it to something else.
    pub fn show(self, ctx: &Context, state: &mut PaletteState) -> Option<usize> {
        let mut away = false;
        if ctx.input_mut(|i| i.consume_shortcut(&KEYS)) {
            away = state.open.is_some();
            state.open();
        }
        let chosen = if state.open.is_some() {
            self.list(ctx, state, away)
        } else {
            self.pressed(ctx, state)
        }?;
        let name = self.commands[chosen].name.to_string();
        state.last.retain(|n| *n != name);
        state.last.insert(0, name);
        state.last.truncate(LAST);
        ctx.request_repaint();
        Some(chosen)
    }

    /// The command whose keys were pressed.
    fn pressed(self, ctx: &Context, state: &mut PaletteState) -> Option<usize> {
        if let Some((name, had)) = state.waits.take() {
            give_back(ctx, had);
            return self.commands.iter().position(|c| *c.name == *name);
        }
        let typing = ctx.text_edit_focused();
        // The ones with more keys held first: Ctrl+S is part of Ctrl+Shift+S.
        let mut order: Vec<usize> = (0..self.commands.len()).collect();
        order.sort_by_key(|i| {
            let m = self.commands[*i].keys.map(|k| k.modifiers);
            std::cmp::Reverse(m.map_or(0, |m| u8::from(m.shift) + u8::from(m.alt)))
        });
        let pressed = order.into_iter().find(|i| {
            self.commands[*i].keys.is_some_and(|k| {
                !(typing && of_text(ctx, &k)) && ctx.input_mut(|i| i.consume_shortcut(&k))
            })
        })?;
        let c = &self.commands[pressed];
        if let Some(why) = &c.not_now {
            let mut why = why.chars();
            let first = why.next().into_iter().flat_map(char::to_lowercase);
            let why: String = first.chain(why).collect();
            state.refused = Some(format!("{}: {why}", c.words));
            return None;
        }
        if typing {
            // What is typed is taken as if the person had left the field.
            let had = ctx.memory(|m| m.focused());
            if let Some(id) = had {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
            state.waits = Some((self.commands[pressed].name.to_string(), had));
            ctx.request_repaint();
            return None;
        }
        Some(pressed)
    }

    /// The open list, which goes `away` or stays.
    fn list(self, ctx: &Context, state: &mut PaletteState, mut away: bool) -> Option<usize> {
        let open = state.open.as_mut()?;
        let first = open.found.is_none();
        if first {
            open.had = ctx.memory(|m| m.focused());
        }
        if open.found.as_ref() != Some(&open.typed) {
            open.order = self.order(&open.typed, &state.last);
            open.found = Some(open.typed.clone());
            open.list.go_to(0);
        }
        let words = Words::new(&open.typed);
        away |= ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let screen = ctx.content_rect();
        let width = (screen.width() - 40.0).min(620.0);
        let top = screen.min.y + (screen.height() * 0.12).min(110.0);
        let shown = Area::new(Id::new("palette"))
            .order(Order::Foreground)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(pos2(screen.center().x, top))
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.y = 6.0;
                        let field = finder(ui, "find", &mut open.typed, self.asks, &mut open.list);
                        if first {
                            field.request_focus();
                        }
                        let list = List::new("commands", open.order.len())
                            .each(EACH)
                            .options(true)
                            .words(&words)
                            .empty("No results");
                        let most = (screen.height() - top - 90.0).clamp(EACH, 13.0 * EACH);
                        // There is room to say that nothing is found.
                        let high = list.height().min(most).max(3.0 * ROW);
                        let size = vec2(width, high);
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
                        let order = &open.order;
                        let answer = list.show(&mut child, &mut open.list, |row| {
                            self.commands[order[row]].entry()
                        });
                        if answer.response.has_focus() {
                            field.request_focus();
                        }
                        let clicked = answer.response.clicked().then(|| open.list.cursor());
                        (clicked.or(answer.opened), field.id)
                    })
                    .inner
            });
        let (row, field) = shown.inner;
        let chosen = row
            .and_then(|row| open.order.get(row).copied())
            .filter(|i| self.commands[*i].not_now.is_none());
        away |= !first
            && ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !shown.response.rect.contains(p))
            });
        if away || chosen.is_some() {
            ctx.memory_mut(|m| m.surrender_focus(field));
            give_back(ctx, open.had);
            state.open = None;
            ctx.request_repaint();
        }
        chosen
    }

    /// The commands that fit what was typed, the nearest first; without a word all of them, the
    /// last ones done before the others.
    fn order(self, typed: &str, last: &[String]) -> Vec<usize> {
        let words = Words::new(typed);
        if words.is_empty() {
            let place = |i: usize| last.iter().position(|n| *n == self.commands[i].name);
            let mut all: Vec<usize> = (0..self.commands.len()).collect();
            all.sort_by_key(|i| place(*i).unwrap_or(LAST));
            return all;
        }
        let just = typed.trim().to_lowercase();
        let mut near: Vec<(u32, usize)> = self
            .commands
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                if c.words.to_lowercase() == just {
                    return Some((0, i));
                }
                // The words of what it is about help to find it, a little farther down.
                let own = words.distance(&c.words);
                let with = || words.distance(&format!("{} {} {}", c.words, c.group, c.also));
                // Of those the program's order says who comes first, not how much they say.
                let far = own.or_else(|| with().map(|d| (d & !0xff) + ALSO))?;
                Some((far + if c.late { LATE } else { 0 }, i))
            })
            .collect();
        near.sort_unstable();
        near.into_iter().map(|(_, i)| i).collect()
    }
}

impl Command<'_> {
    fn entry(&self) -> Entry<'_> {
        let mut entry = Entry::new(&*self.words);
        if let Some(tip) = &self.tip {
            entry = entry.tip(&**tip);
        }
        if let Some(why) = &self.not_now {
            return entry.weak().note(&**why);
        }
        if !self.group.is_empty() {
            entry = entry.note(&*self.group);
        }
        if let Some(keys) = self.keys_words() {
            entry = entry.chip(Chip::new(keys));
        }
        entry
    }
}

/// Keys a text being typed has a use for itself.
fn of_text(ctx: &Context, keys: &KeyboardShortcut) -> bool {
    let m = keys.modifiers;
    let ctrl = m.command || m.ctrl;
    match keys.logical_key {
        Key::Z | Key::Y => ctrl && !m.alt && !nothing_to_undo(ctx),
        Key::A | Key::C | Key::X | Key::V => ctrl && !m.alt,
        Key::ArrowLeft
        | Key::ArrowRight
        | Key::ArrowUp
        | Key::ArrowDown
        | Key::Home
        | Key::End
        | Key::Backspace
        | Key::Delete
        | Key::Insert
        | Key::Enter
        | Key::Space => true,
        // With Ctrl it goes to the next tab of the window, wherever the keyboard is.
        Key::Tab => !ctrl,
        // The keys above the digits type nothing.
        k => !ctrl && !m.alt && !(Key::F1..=Key::F35).contains(&k),
    }
}
