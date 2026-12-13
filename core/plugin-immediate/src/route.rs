//! The player's input on the plugins' windows of their own drawing: which window the pointer, the
//! keys and typed text go to, and whether the game still sees them.
//!
//! The windows are read as the plugins last drew them, back to front. The pointer goes to the
//! frontmost window drawn under it that takes the pointer; a window that does not, and any part of
//! a window that draws nothing or nothing but what is wholly transparent, is passed through. A
//! press gives its window the focus, brings its plugin's windows to the front, and holds the
//! pointer for that window until the last button is let go, wherever the pointer goes. Keys go to
//! the focused window while it takes the keyboard, and typed and pasted text while it takes text.
//! Escape goes to a focused window that takes the keyboard once; a second Escape takes the focus
//! back to the game. A press anywhere else takes the focus away. Whatever a window takes, the game
//! does not see.
//!
//! Everything is in the plugins' logical pixels.

use dereth_plugin_api::{Event, Value};

use crate::frame::{Cursor, Frame, Rect, Window};
use crate::textures::Textures;

/// The event each input arrives as.
pub const INPUT_EVENT: &str = "ui.immediate.input";

/// A mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    fn bit(self) -> u8 {
        match self {
            Self::Left => 1,
            Self::Right => 2,
            Self::Middle => 4,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Middle => "middle",
        }
    }
}

/// The modifiers held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// One window of one plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub plugin: String,
    pub window: u32,
}

/// What a plugin hears of the player's input on one of its windows.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// The pointer moved over the window, or anywhere while the window holds it.
    Move { x: f32, y: f32 },
    /// A button went down or came up.
    Button {
        x: f32,
        y: f32,
        button: Button,
        down: bool,
    },
    /// The wheel turned, in notches, up positive.
    Wheel { x: f32, y: f32, notches: f32 },
    /// The pointer left the window.
    Left,
    /// A key went down or came up, by its name.
    Key { key: String, down: bool, mods: Mods },
    /// Text the player typed.
    Text(String),
    /// Text the player pasted.
    Paste(String),
    /// The window gained or lost the focus.
    Focus(bool),
}

impl Input {
    /// The event a plugin hears for this input on `window`.
    #[must_use]
    pub fn event(&self, window: u32) -> Event {
        let v = Value::map().with("window", i64::from(window));
        let round = |n: f32| (f64::from(n) * 1000.0).round() / 1000.0;
        let v = match self {
            Self::Move { x, y } => v
                .with("kind", "move")
                .with("x", round(*x))
                .with("y", round(*y)),
            Self::Button { x, y, button, down } => v
                .with("kind", if *down { "down" } else { "up" })
                .with("x", round(*x))
                .with("y", round(*y))
                .with("button", button.name()),
            Self::Wheel { x, y, notches } => v
                .with("kind", "wheel")
                .with("x", round(*x))
                .with("y", round(*y))
                .with("wheel", round(*notches)),
            Self::Left => v.with("kind", "left"),
            Self::Key { key, down, mods } => v
                .with("kind", "key")
                .with("key", key.as_str())
                .with("down", *down)
                .with("ctrl", mods.ctrl)
                .with("shift", mods.shift)
                .with("alt", mods.alt),
            Self::Text(t) => v.with("kind", "text").with("text", t.as_str()),
            Self::Paste(t) => v.with("kind", "paste").with("text", t.as_str()),
            Self::Focus(on) => v.with("kind", if *on { "focus" } else { "blur" }),
        };
        Event::new(INPUT_EVENT, v)
    }
}

/// One plugin's windows as they are drawn: its last frame, and the textures it draws them with.
pub type Drawn<'a> = (&'a Frame, &'a Textures);

/// Every plugin's windows, back to front: `(plugin id, its windows as drawn)`.
pub type Stack<'a> = [(String, Drawn<'a>)];

/// Where the player's input goes among the plugins' windows, from one input to the next.
#[derive(Debug, Clone, Default)]
pub struct Router {
    at: (f32, f32),
    hover: Option<Target>,
    /// The window a press holds the pointer for, and the buttons down.
    held: Option<(Target, u8)>,
    focus: Option<Target>,
    /// The focused window has had one Escape.
    escaped: bool,
    /// The plugins whose windows a press brought to the front, the frontmost last.
    order: Vec<String>,
}

/// What the router heard: each input to tell, with its plugin, and whether the game is kept from it.
pub type Routed = (Vec<(String, Event)>, bool);

fn find<'a>(stack: &'a Stack<'_>, t: &Target) -> Option<&'a Window> {
    stack
        .iter()
        .filter(|(p, _)| *p == t.plugin)
        .flat_map(|(_, (f, _))| f.windows.iter())
        .find(|w| w.id == t.window)
}

impl Router {
    /// `frames` in the order they are drawn: plugins a press brought forward in front of the rest,
    /// the frontmost last; the others keep their order.
    pub fn order<T>(&self, frames: &mut [(String, T)]) {
        frames.sort_by_key(|(p, _)| self.order.iter().position(|o| o == p).map_or(0, |i| i + 1));
    }

    /// The frontmost window drawn at `(x, y)` that takes the pointer.
    fn hit(stack: &Stack<'_>, x: f32, y: f32) -> Option<Target> {
        stack.iter().rev().find_map(|(p, (f, textures))| {
            f.windows
                .iter()
                .rev()
                .find(|w| w.captures.pointer && w.drawn_at(x, y, textures))
                .map(|w| Target {
                    plugin: p.clone(),
                    window: w.id,
                })
        })
    }

    fn tell(out: &mut Vec<(String, Event)>, t: &Target, input: &Input) {
        out.push((t.plugin.clone(), input.event(t.window)));
    }

    /// The focused window, while it is still drawn.
    fn focused<'a>(&self, stack: &'a Stack<'_>) -> Option<(&Target, &'a Window)> {
        let t = self.focus.as_ref()?;
        find(stack, t).map(|w| (t, w))
    }

    fn set_focus(&mut self, to: Option<Target>, out: &mut Vec<(String, Event)>) {
        if self.focus == to {
            return;
        }
        if let Some(old) = self.focus.take() {
            Self::tell(out, &old, &Input::Focus(false));
        }
        if let Some(new) = &to {
            Self::tell(out, new, &Input::Focus(true));
        }
        self.focus = to;
        self.escaped = false;
    }

    /// The window a press holds the pointer for, while a button is down.
    #[must_use]
    pub fn held(&self) -> Option<&Target> {
        self.held.as_ref().map(|(t, _)| t)
    }

    /// The frontmost window drawn at `(x, y)` (logical pixels) that takes the pointer, if any.
    #[must_use]
    pub fn window_at(stack: &Stack<'_>, x: f32, y: f32) -> Option<Target> {
        Self::hit(stack, x, y)
    }

    /// The pointer moved to `(x, y)`.
    pub fn moved(&mut self, stack: &Stack<'_>, x: f32, y: f32) -> Routed {
        self.at = (x, y);
        let mut out = Vec::new();
        if let Some((t, _)) = &self.held {
            Self::tell(&mut out, t, &Input::Move { x, y });
            return (out, true);
        }
        let hit = Self::hit(stack, x, y);
        if hit != self.hover {
            if let Some(old) = self.hover.take() {
                Self::tell(&mut out, &old, &Input::Left);
            }
            self.hover.clone_from(&hit);
        }
        match &hit {
            Some(t) => {
                Self::tell(&mut out, t, &Input::Move { x, y });
                (out, true)
            }
            None => (out, false),
        }
    }

    /// The pointer left the game's window.
    pub fn left(&mut self) -> Routed {
        let mut out = Vec::new();
        if self.held.is_none() {
            if let Some(old) = self.hover.take() {
                Self::tell(&mut out, &old, &Input::Left);
            }
        }
        (out, false)
    }

    /// A button went down or came up where the pointer is.
    pub fn button(&mut self, stack: &Stack<'_>, button: Button, down: bool) -> Routed {
        let (x, y) = self.at;
        let mut out = Vec::new();
        let input = Input::Button { x, y, button, down };
        if let Some((t, buttons)) = self.held.take() {
            let buttons = if down {
                buttons | button.bit()
            } else {
                buttons & !button.bit()
            };
            Self::tell(&mut out, &t, &input);
            if buttons != 0 {
                self.held = Some((t, buttons));
            }
            return (out, true);
        }
        if !down {
            return (out, false);
        }
        match Self::hit(stack, x, y) {
            Some(t) => {
                self.set_focus(Some(t.clone()), &mut out);
                self.order.retain(|p| *p != t.plugin);
                self.order.push(t.plugin.clone());
                self.held = Some((t.clone(), button.bit()));
                Self::tell(&mut out, &t, &input);
                (out, true)
            }
            None => {
                self.set_focus(None, &mut out);
                (out, false)
            }
        }
    }

    /// The wheel turned `notches` where the pointer is.
    pub fn wheel(&mut self, stack: &Stack<'_>, notches: f32) -> Routed {
        let (x, y) = self.at;
        let mut out = Vec::new();
        let target = match &self.held {
            Some((t, _)) => Some(t.clone()),
            None => Self::hit(stack, x, y),
        };
        match target {
            Some(t) => {
                Self::tell(&mut out, &t, &Input::Wheel { x, y, notches });
                (out, true)
            }
            None => (out, false),
        }
    }

    /// Key `key` (by its name) went down or came up.
    pub fn key(&mut self, stack: &Stack<'_>, key: &str, down: bool, mods: Mods) -> Routed {
        let mut out = Vec::new();
        let Some((t, w)) = self.focused(stack) else {
            return (out, false);
        };
        if !w.captures.keyboard {
            return (out, false);
        }
        let t = t.clone();
        if down && key == "escape" {
            if self.escaped {
                self.set_focus(None, &mut out);
                return (out, true);
            }
            self.escaped = true;
        } else if down {
            self.escaped = false;
        }
        let input = Input::Key {
            key: key.to_owned(),
            down,
            mods,
        };
        Self::tell(&mut out, &t, &input);
        (out, true)
    }

    /// The focused window, while it takes text: where an input method's box goes, if it says.
    #[must_use]
    pub fn text_wanted(&self, stack: &Stack<'_>) -> Option<Option<Rect>> {
        self.focused(stack)
            .filter(|(_, w)| w.captures.text)
            .map(|(_, w)| w.text_rect)
    }

    fn text_input(&mut self, stack: &Stack<'_>, input: Input) -> Routed {
        let mut out = Vec::new();
        match self.focused(stack) {
            Some((t, w)) if w.captures.text => {
                let t = t.clone();
                Self::tell(&mut out, &t, &input);
                (out, true)
            }
            _ => (out, false),
        }
    }

    /// The player typed `text`. Control characters are left out; nothing is told of none left.
    pub fn text(&mut self, stack: &Stack<'_>, text: &str) -> Routed {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if text.is_empty() {
            return (Vec::new(), self.text_wanted(stack).is_some());
        }
        self.text_input(stack, Input::Text(text))
    }

    /// The player pasted `text`, read from the clipboard on their own keystroke while a window
    /// takes text.
    pub fn paste(&mut self, stack: &Stack<'_>, text: &str) -> Routed {
        self.text_input(stack, Input::Paste(text.to_owned()))
    }

    /// The pointer's shape: the holding window's, or the window's under it.
    #[must_use]
    pub fn cursor(&self, stack: &Stack<'_>) -> Option<Cursor> {
        let t = match &self.held {
            Some((t, _)) => t.clone(),
            None => self.hover.clone()?,
        };
        find(stack, &t).map(|w| w.cursor)
    }

    /// The plugin that has the focus, if any.
    #[must_use]
    pub fn focus(&self) -> Option<&Target> {
        self.focus.as_ref()
    }

    /// Forget `plugin`, as when it goes: it is told nothing more.
    pub fn forget(&mut self, plugin: &str) {
        let gone = |t: &Option<Target>| t.as_ref().is_some_and(|t| t.plugin == plugin);
        if gone(&self.focus) {
            self.focus = None;
            self.escaped = false;
        }
        if gone(&self.hover) {
            self.hover = None;
        }
        if self.held.as_ref().is_some_and(|(t, _)| t.plugin == plugin) {
            self.held = None;
        }
        self.order.retain(|p| p != plugin);
    }

    /// The game's window lost the focus: nothing is held any more.
    pub fn unfocused(&mut self) {
        self.held = None;
    }
}
