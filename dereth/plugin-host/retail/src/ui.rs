//! The plugins' windows over the retail client: the plugin host's windows, HUDs, bar and own
//! panel laid out and drawn by the widget kit in a layer over the whole client, as the desktop
//! client draws them over its classic interface, and the player's mouse and keys over them kept
//! from the client.
//!
//! - **Drawing** ([`Windows::frame`]), once a frame as the client shows it: what the player did
//!   on the windows last frame goes to the plugin host, the layer is drawn in the game's own
//!   window art ([`crate::skin`]), and its batches are drawn with the client's device, its state
//!   kept ([`crate::draw`]). The windows stand over everything the client drew, its own panels
//!   and the character list included.
//! - **Input** ([`Windows::route`]), as the client's window hears it: a move, press, release or
//!   turn of the wheel over one of the layer's surfaces is the layer's, and so is every move and
//!   the release of a press the layer took (a drag); anything else goes on to the client
//!   untouched. Keys are the layer's only while one of its lines or boxes has the keyboard, or
//!   while a choice's list or the host's question is up (Escape); a key's release always goes on,
//!   so nothing the client holds stays held. A press anywhere else lets go of the keyboard.
//! - **Under the interface** ([`Windows::under_frame`]), once a frame as the client starts drawing
//!   its interface over its finished view of the world: the plugins' arrow toward their target,
//!   which the client's own panels stand over. A test may ask for its depth probe there too
//!   ([`crate::draw::Painter::depth_probe`]), and hears in the host's log what depth buffer the
//!   world was drawn with.
//! - **A test** drives the same input ([`Windows::test_input`]): the test socket's clicks and drags
//!   become moves, presses and releases routed as the window's are, one step a frame. It may ask
//!   for a picture of a frame ([`Windows::screenshot`]), read back from the device once the
//!   windows are drawn on it, so it never depends on what the desktop shows.

use dereth_client_sdk::contract::panels::map::{MapButton, MapClick};
use std::collections::VecDeque;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};

use dereth_client_sdk::plugins::{PluginHost, UiInput};
use dereth_plugin_ui::{BarItem, BarPlace, Layer, Scene, Tier, WindowView};
use dereth_ui_kit::art::Art;
use dereth_ui_kit::colours::Colours;
use dereth_ui_kit::draw::{DrawList, Overlay};
use dereth_ui_kit::input::InputFrame;
use dereth_ui_kit::widgets::Ctx;
use serde_json::{json, Value};

use crate::draw::{Device, Painter};
use crate::hooks::{Client, Hooks};

/// The keys the layer's pictures are made under on the device, and those of what is drawn under
/// the interface.
const KEY_BASE: u64 = 0x524C_5900_0000_0000;
const UNDER_KEY_BASE: u64 = 0x524C_5A00_0000_0000;

/// Where the arrow stands: across the middle of the screen, this far down from its top.
const ARROW_DOWN: i32 = 64;

/// How often, in seconds, a test's depth probe looks again at what it did, besides when the depth
/// buffer changes and when the arrow comes or goes.
const PROBE_LOOK_EVERY: f64 = 5.0;

/// How long after what is drawn through the world comes a test looks at it again, seconds: once a
/// journey's way, which fades in over the trail's cross-fade, is at its full strength.
const LOOK_AFTER_FADE: f64 = dereth_client_sdk::plugins::trail::CROSS_FADE + 0.1;

/// Where each blip on the radar fell, a pixel or left out, as a test last looked at them.
type Placed = Vec<Option<(i32, i32)>>;

/// Where the plugin bar opens until the player moves it: along the top, clear of the client's
/// own row of panel buttons at the top left.
const BAR_AT: (f32, f32) = (170.0, 6.0);

/// Virtual keys never taken from the client: the Windows keys and the menu key.
const SYSTEM_KEYS: [u32; 3] = [0x5B, 0x5C, 0x5D];
const VK_ESCAPE: u32 = 0x1B;
const VK_SHIFT: [u32; 3] = [0x10, 0xA0, 0xA1];
const VK_CONTROL: [u32; 3] = [0x11, 0xA2, 0xA3];

/// How many moves a test's drag takes between its ends.
const DRAG_STEPS: u32 = 8;

/// One thing the client's window heard, as the layer reads it: places in the pixels the client
/// draws in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// The pointer moved to `(x, y)`.
    Move { x: f32, y: f32 },
    /// A button (0 left, 1 right, 2 middle) went down or came up.
    Button { button: usize, down: bool },
    /// The wheel turned, notches up positive.
    Wheel { notches: f32 },
    /// A key (its virtual key) went down or came up; Alt held is the system's, never the layer's.
    Key { key: u32, down: bool },
    /// A character typed.
    Char(char),
    /// The window lost the pointer or the keyboard: whatever the layer held is let go.
    Lost,
}

/// What became of one event: whether the layer kept it from the client, and whether the layer
/// holds a button now (the window keeps the pointer for it while it does).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Routed {
    pub kept: bool,
    pub holding: bool,
}

/// A test's input, in the pixels the client draws in.
#[derive(Debug, Clone, PartialEq)]
pub enum TestInput {
    /// A left click at a place.
    Click { x: f32, y: f32 },
    /// The left button pressed at one place, dragged to another and let go there.
    Drag { from: (f32, f32), to: (f32, f32) },
    /// The pointer moved to a place.
    Pointer { x: f32, y: f32 },
    /// A button (0 left, 1 right, 2 middle) pressed and let go at a place.
    Press { x: f32, y: f32, button: usize },
    /// A key (its virtual key) pressed and let go.
    Key(u32),
    /// Text typed, a character at a time.
    Text(String),
}

/// The window art, as it arrives.
#[derive(Debug)]
enum Skin {
    /// The plain skin, while nothing is being read.
    Plain(Arc<Art>),
    /// The plain skin while the game's art is read.
    Reading(Arc<Art>, Receiver<Result<Arc<Art>, String>>),
    /// The game's art.
    Retail(Arc<Art>),
    /// The plain skin, the game's art having failed to read.
    Failed(Arc<Art>, String),
}

impl Skin {
    fn art(&self) -> &Arc<Art> {
        match self {
            Self::Plain(a) | Self::Reading(a, _) | Self::Retail(a) | Self::Failed(a, _) => a,
        }
    }

    fn name(&self) -> String {
        match self {
            Self::Plain(_) => "plain".to_owned(),
            Self::Reading(..) => "reading".to_owned(),
            Self::Retail(_) => "retail".to_owned(),
            Self::Failed(_, why) => format!("plain: {why}"),
        }
    }
}

/// The plugin host's windows as the layer keeps them, each made again only when it changes.
#[derive(Debug, Default)]
struct Views(Vec<WindowView>);

impl Views {
    fn refresh(&mut self, host: &PluginHost) -> Vec<WindowView> {
        let mut kept = std::mem::take(&mut self.0);
        self.0 = host
            .windows()
            .into_iter()
            .map(|(plugin, window, w)| {
                let old = kept
                    .iter()
                    .position(|v| v.plugin == plugin && v.window == window)
                    .map(|i| kept.swap_remove(i))
                    .filter(|v| {
                        v.revision == w.revision
                            && v.open == w.open
                            && v.size == w.size
                            && v.by_player == w.by_player
                            && v.minimized == w.minimized
                    });
                old.unwrap_or_else(|| WindowView {
                    tier: if PluginHost::is_host_window(&plugin, &window) {
                        Tier::Host
                    } else {
                        Tier::Plugin
                    },
                    images: dereth_plugin_ui::image_sources(&w.tree)
                        .into_iter()
                        .filter_map(|src| {
                            let (bytes, hash) = host.image(&plugin, &src)?;
                            Some(dereth_plugin_ui::Picture {
                                src,
                                bytes: Arc::from(bytes),
                                hash,
                            })
                        })
                        .collect(),
                    tree: Arc::new(w.tree.clone()),
                    open: w.open,
                    revision: w.revision,
                    size: w.size,
                    by_player: w.by_player,
                    minimized: w.minimized,
                    plugin,
                    window,
                })
            })
            .collect();
        self.0.clone()
    }
}

/// A picture of a frame taken for a test: where it was written, and its size or why it was not.
#[derive(Debug, Clone)]
struct Shot {
    path: std::path::PathBuf,
    result: Result<(u32, u32), String>,
}

/// What the layer keeps from one frame to the next.
#[derive(Debug)]
pub struct Windows {
    layer: Layer,
    /// The layer's share of the player's input since the last frame.
    input: InputFrame,
    /// The buttons whose press the layer took, until each comes up.
    held: [bool; 3],
    /// The buttons the client saw go down and not yet up: a press of its own, its drag among them.
    client_down: [bool; 3],
    /// The window took the pointer's capture itself, for a press of the layer's.
    took_capture: bool,
    /// Frames left before the window's capture is looked at, after a test's posted messages.
    capture_check: u32,
    /// One of the plugins' own windows takes the pointer where the last move put it.
    immediate_takes_pointer: bool,
    /// A test's mouse messages being posted, one a frame, each request's in turn.
    posting: VecDeque<crate::posted::Posting>,
    /// A test's look at the client's own drag, as last told.
    drag_told: Option<bool>,
    views: Views,
    skin: Skin,
    /// The art the overlay's pictures were made from.
    made_from: Option<usize>,
    overlay: Overlay,
    /// What is drawn under the interface: the arrow.
    under: Overlay,
    /// The plugins' blips on the client's radar this frame, and a test's last account of them,
    /// when it last looked at them as drawn, and what it has to say.
    radar: Vec<dereth_plugin_ui::Glyph>,
    radar_blips: Vec<crate::radar_marks::Blip>,
    radar_told: Vec<String>,
    radar_looked: Option<(f64, Placed)>,
    radar_said: Vec<String>,
    /// With a test's depth probe, the main chat's bar's lines as last told.
    history_told: Option<String>,
    /// The modifier keys held (Ctrl, Shift, Alt), as the plugins' own windows hear keys with them.
    mods: (bool, bool, bool),
    /// The plugins' windows of their own drawing, and when a test last looked at them and how many
    /// there were.
    immediate: crate::immediate::Immediate,
    immediate_looked: Option<(f64, usize)>,
    /// The plugins' points and lines on the client's map this frame, what a test looks at of them,
    /// and when it last did.
    map: Vec<dereth_plugin_ui::Glyph>,
    /// The client's map as the last frame found it, while it is on the screen: where a press on
    /// it falls in the world (`map.clicks`).
    map_panel: Option<crate::map_marks::MapPanel>,
    map_looks: Vec<crate::map_marks::MapLook>,
    map_looked: Option<(f64, Placed)>,
    /// A test's depth probe under the interface, whether a test has stopped its drawing, and the
    /// depth buffer last told of.
    depth_probe: bool,
    probe_hidden: bool,
    depth_told: Option<String>,
    /// When a test last looked at the plugins' marks in the world, and how many it saw then; and
    /// the same of what is drawn through the world.
    marks_looked: Option<(f64, usize)>,
    bands_looked: Option<(f64, usize)>,
    /// When a test looks at them again, once what came has faded in.
    bands_again: Option<f64>,
    /// How long the last frame took, seconds: from the one before to it.
    last_dt: f64,
    /// The plugins' own pictures for their paths, by their hash: each one's width over its
    /// height, none for one that would not decode.
    pictures: std::collections::HashMap<u64, Option<f32>>,
    /// Whether the arrow was drawn under the interface at the last frame.
    arrow_drawn: Option<bool>,
    /// When the depth probe last looked at what it did.
    probe_looked: Option<f64>,
    painter: Painter,
    last_time: Option<f64>,
    /// A test's input still to route, one step a frame.
    steps: VecDeque<Vec<Event>>,
    /// Where a test asked for a picture of the next frame, and the last one taken.
    capture: Option<std::path::PathBuf>,
    shot: Option<Shot>,
    /// The size of what was drawn on last.
    screen: Option<(u32, u32)>,
    frames: u64,
    /// The drawing met a fault: the layer draws nothing more and takes nothing.
    broken: bool,
}

impl Default for Windows {
    fn default() -> Self {
        Self {
            layer: Layer::new(),
            input: InputFrame::default(),
            held: [false; 3],
            client_down: [false; 3],
            took_capture: false,
            capture_check: 0,
            immediate_takes_pointer: false,
            posting: VecDeque::new(),
            drag_told: Some(false),
            views: Views::default(),
            skin: Skin::Plain(Arc::new(crate::skin::plain())),
            made_from: None,
            overlay: Overlay::new(KEY_BASE),
            under: Overlay::new(UNDER_KEY_BASE),
            depth_probe: false,
            probe_hidden: false,
            marks_looked: None,
            bands_looked: None,
            bands_again: None,
            last_dt: 0.0,
            pictures: std::collections::HashMap::new(),
            radar: Vec::new(),
            radar_blips: Vec::new(),
            radar_told: Vec::new(),
            radar_looked: None,
            radar_said: Vec::new(),
            history_told: None,
            mods: (false, false, false),
            immediate: crate::immediate::Immediate::default(),
            immediate_looked: None,
            map: Vec::new(),
            map_panel: None,
            map_looks: Vec::new(),
            map_looked: None,
            depth_told: None,
            arrow_drawn: None,
            probe_looked: None,
            painter: Painter::default(),
            last_time: None,
            steps: VecDeque::new(),
            capture: None,
            shot: None,
            screen: None,
            frames: 0,
            broken: false,
        }
    }
}

impl Windows {
    /// Read the game's window art from the data files at `dir`, away from the client's thread;
    /// the windows are drawn plainly until it is in.
    pub fn read_art(&mut self, dir: std::path::PathBuf) {
        let plain = Arc::clone(self.skin.art());
        self.skin = Skin::Reading(plain, crate::skin::load_in_background(dir));
    }

    /// Draw in `art` from now on.
    pub fn use_art(&mut self, art: Art) {
        self.skin = Skin::Retail(Arc::new(art));
    }

    /// What has been drawn.
    #[must_use]
    pub fn painter(&self) -> &Painter {
        &self.painter
    }

    /// The layer: the windows, where each was drawn, and what was pressed.
    #[must_use]
    pub fn layer(&self) -> &Layer {
        &self.layer
    }

    /// Whether a test's input is still being routed.
    #[must_use]
    pub fn testing(&self) -> bool {
        !self.steps.is_empty()
    }

    /// A picture of the next frame the device draws, the plugins' windows over it, written to
    /// `path` as PNG; the snapshot says when it is written, or why it was not.
    pub fn screenshot(&mut self, path: std::path::PathBuf) {
        self.capture = Some(path);
    }

    /// A test's input, routed from the next frame on, a step a frame, as the window's own is.
    pub fn test_input(&mut self, input: TestInput) {
        let left = |down| Event::Button { button: 0, down };
        match input {
            TestInput::Click { x, y } => {
                self.steps.push_back(vec![Event::Move { x, y }]);
                self.steps.push_back(vec![left(true)]);
                self.steps.push_back(vec![left(false)]);
            }
            TestInput::Drag { from, to } => {
                self.steps.push_back(vec![Event::Move {
                    x: from.0,
                    y: from.1,
                }]);
                self.steps.push_back(vec![left(true)]);
                for i in 1..=DRAG_STEPS {
                    #[allow(clippy::cast_precision_loss)]
                    let t = i as f32 / DRAG_STEPS as f32;
                    self.steps.push_back(vec![Event::Move {
                        x: from.0 + (to.0 - from.0) * t,
                        y: from.1 + (to.1 - from.1) * t,
                    }]);
                }
                self.steps.push_back(vec![left(false)]);
            }
            TestInput::Pointer { x, y } => self.steps.push_back(vec![Event::Move { x, y }]),
            TestInput::Press { x, y, button } => {
                self.steps.push_back(vec![Event::Move { x, y }]);
                self.steps
                    .push_back(vec![Event::Button { button, down: true }]);
                self.steps.push_back(vec![Event::Button {
                    button,
                    down: false,
                }]);
            }
            TestInput::Key(key) => {
                self.steps.push_back(vec![
                    Event::Key { key, down: true },
                    Event::Key { key, down: false },
                ]);
            }
            TestInput::Text(text) => self
                .steps
                .push_back(text.chars().map(Event::Char).collect()),
        }
    }

    /// Whether the pointer, where the last move put it, is over a surface of the host's: one of the
    /// plugins' own windows drawn there that takes the pointer (as the plugin host answered the
    /// move), or a window of the layer's (a plugin's declared window, the host's own). The one
    /// place this is decided: the moves' routing and the drag's ending both ask it.
    fn pointer_over_surface(&self) -> bool {
        let (x, y) = self.input.mouse;
        self.immediate_takes_pointer || self.layer.hits(x, y)
    }

    /// What the client gets of `event`, which the layer routed as `routed`, and what becomes of the
    /// window's capture (see [`on_window_message`]).
    fn delivery(&mut self, event: Event, routed: Routed, window_captures: bool) -> Delivery {
        let client_holds = self.client_down.iter().any(|&d| d);
        let to_client = match event {
            _ if !routed.kept => Some(event),
            Event::Move { .. } if client_holds => Some(Event::Move {
                x: OFF_SCREEN,
                y: OFF_SCREEN,
            }),
            _ => None,
        };
        match to_client {
            Some(Event::Button { button, down }) if button < 3 => self.client_down[button] = down,
            // The window lost the keyboard or the pointer: the client lets go of what it held.
            Some(Event::Lost) => self.client_down = [false; 3],
            _ => {}
        }
        if !window_captures {
            self.took_capture = false;
        }
        let capture = if routed.kept && routed.holding && !window_captures {
            self.took_capture = true;
            Capture::Take
        } else if !routed.holding && self.took_capture && window_captures {
            self.took_capture = false;
            Capture::Release
        } else {
            Capture::Leave
        };
        Delivery { to_client, capture }
    }

    /// One event the client's window heard, at `time_ms` on the system's clock, offered first to
    /// the plugins' windows of their own drawing (as the plugin host routes it: the pointer to the
    /// frontmost one under it that takes it, keys and text to the one with the focus while it
    /// takes them), then to the declared windows: whether either keeps it from the client. A key
    /// let go reaches the client whatever kept it going down.
    pub fn route_with(&mut self, host: &mut PluginHost, event: Event, time_ms: u32) -> Routed {
        use dereth_plugin_immediate::{Button, Mods};
        if self.broken {
            return Routed::default();
        }
        let mods = |m: (bool, bool, bool)| Mods {
            ctrl: m.0,
            shift: m.1,
            alt: m.2,
        };
        let kept = match event {
            Event::Move { x, y } => {
                let taken = host.immediate_pointer_moved(x, y);
                self.immediate_takes_pointer = taken;
                taken
            }
            Event::Button { button, down } => {
                let b = match button {
                    0 => Some(Button::Left),
                    1 => Some(Button::Right),
                    2 => Some(Button::Middle),
                    _ => None,
                };
                b.is_some_and(|b| host.immediate_button(b, down))
            }
            Event::Wheel { notches } => host.immediate_wheel(notches),
            Event::Key { key, down } => {
                match key {
                    0x11 | 0xA2 | 0xA3 => self.mods.0 = down,
                    0x10 | 0xA0 | 0xA1 => self.mods.1 = down,
                    0x12 | 0xA4 | 0xA5 => self.mods.2 = down,
                    _ => {}
                }
                // The paste keystroke, while a plugin's window takes text: the clipboard's text is
                // its.
                if down && key == u32::from(b'V') && self.mods.0 && host.immediate_wants_paste() {
                    if let Some(text) = crate::immediate::clipboard() {
                        host.immediate_paste(&text);
                    }
                    return Routed {
                        kept: true,
                        holding: self.held.iter().any(|&h| h),
                    };
                }
                let taken = crate::immediate::key_name(key)
                    .is_some_and(|name| host.immediate_key(&name, down, mods(self.mods)));
                taken && down
            }
            Event::Char(c) => !c.is_control() && host.immediate_text(&c.to_string()),
            Event::Lost => {
                host.immediate_pointer_left();
                self.immediate_takes_pointer = false;
                host.immediate_unfocused();
                self.mods = (false, false, false);
                false
            }
        };
        // The declared windows hear what the plugins' own did not keep, and every move and every
        // button let go, so what they hold is let go.
        let carries = matches!(
            event,
            Event::Move { .. }
                | Event::Button { down: false, .. }
                | Event::Key { down: false, .. }
                | Event::Lost
        );
        if kept && !carries {
            return Routed {
                kept: true,
                holding: self.held.iter().any(|&h| h),
            };
        }
        let r = self.route(event, time_ms);
        // A press the game's map has (nothing of the plugins' over it): told to the plugins as
        // well as, never instead of, what the map does with it.
        if let (Event::Button { button, down: true }, false, false, Some(map)) =
            (event, kept, r.kept, self.map_panel)
        {
            let (x, y) = self.input.mouse;
            let place = crate::map_marks::map_place(
                &map,
                dereth_client_sdk::num::floor_to_i32(x),
                dereth_client_sdk::num::floor_to_i32(y),
            );
            let button = match button {
                0 => Some(MapButton::Left),
                1 => Some(MapButton::Right),
                2 => Some(MapButton::Middle),
                _ => None,
            };
            if let (Some((ns, ew)), Some(button)) = (place, button) {
                host.map_click(&MapClick {
                    ns,
                    ew,
                    button,
                    ctrl: self.mods.0,
                    shift: self.mods.1,
                    alt: self.mods.2,
                });
            }
        }
        Routed {
            kept: kept || r.kept,
            holding: r.holding,
        }
    }

    /// One event the client's window heard, at `time_ms` on the system's clock: whether the
    /// layer keeps it from the client.
    pub fn route(&mut self, event: Event, time_ms: u32) -> Routed {
        if self.broken {
            return Routed::default();
        }
        let kept = self.route_inner(event, time_ms);
        Routed {
            kept,
            holding: self.held.iter().any(|&h| h),
        }
    }

    fn route_inner(&mut self, event: Event, time_ms: u32) -> bool {
        let over = |me: &Self| me.pointer_over_surface();
        match event {
            Event::Move { x, y } => {
                self.input.mouse = (x, y);
                // Over one of the layer's surfaces, or dragging what the layer took: the client
                // does not see the pointer there, so nothing of its shows through.
                self.held.iter().any(|&h| h) || over(self)
            }
            Event::Button { button, down } => {
                let Some(i) = (button < 3).then_some(button) else {
                    return false;
                };
                let f = &mut self.input;
                if down {
                    if over(self) {
                        let f = &mut self.input;
                        f.down[i] = true;
                        f.pressed[i] = true;
                        if i == 0 {
                            f.note_left_press(time_ms);
                        }
                        self.held[i] = true;
                        return true;
                    }
                    // A press anywhere else lets go of the keyboard and any open choice.
                    self.layer.ui.let_go();
                    false
                } else {
                    f.down[i] = false;
                    if std::mem::take(&mut self.held[i]) {
                        self.input.released[i] = true;
                        return true;
                    }
                    false
                }
            }
            Event::Wheel { notches } => {
                if over(self) {
                    self.input.wheel += notches;
                    return true;
                }
                false
            }
            Event::Key { key, down } => {
                if VK_SHIFT.contains(&key) {
                    self.input.shift = down;
                }
                if VK_CONTROL.contains(&key) {
                    self.input.ctrl = down;
                }
                if !down || SYSTEM_KEYS.contains(&key) {
                    return false;
                }
                let escape = key == VK_ESCAPE && (self.layer.ui.choosing() || self.layer.asking());
                if self.layer.ui.typing() || escape {
                    self.input.keys.push(key as usize);
                    return true;
                }
                false
            }
            Event::Char(c) => {
                if !self.layer.ui.typing() {
                    return false;
                }
                if !c.is_control() {
                    self.input.chars.push(c);
                }
                true
            }
            Event::Lost => {
                for i in 0..3 {
                    if std::mem::take(&mut self.held[i]) {
                        self.input.down[i] = false;
                        self.input.released[i] = true;
                    }
                }
                self.input.shift = false;
                self.input.ctrl = false;
                false
            }
        }
    }

    /// One frame at `now` (seconds on the host's steady clock): the plugin host's windows drawn
    /// on `device`, and what the player did on them last frame handed to `host`. With no host
    /// (it stopped) or no device the layer is put away.
    pub fn frame(
        &mut self,
        mut host: Option<&mut PluginHost>,
        device: Option<&mut (dyn Device + '_)>,
        now: f64,
    ) {
        self.frames += 1;
        if self.broken {
            return;
        }
        // A step of a test's input, as the window would have heard it.
        if let Some(step) = self.steps.pop_front() {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let ms = (now * 1000.0) as u32;
            for e in step {
                let kept = match host.as_deref_mut() {
                    Some(h) => self.route_with(h, e, ms).kept,
                    None => self.route(e, ms).kept,
                };
                // With a test's depth probe, where each of its presses went.
                if let (true, Event::Button { button, down: true }) = (self.depth_probe, e) {
                    let (x, y) = self.input.mouse;
                    self.radar_said.push(format!(
                        "input: the test's press (button {button}) at {x},{y} {}",
                        if kept {
                            "kept by the plugins' windows"
                        } else {
                            "passed on to the game"
                        }
                    ));
                }
            }
        }
        if let Skin::Reading(plain, rx) = &self.skin {
            match rx.try_recv() {
                Ok(Ok(art)) => self.skin = Skin::Retail(art),
                Ok(Err(why)) => self.skin = Skin::Failed(Arc::clone(plain), why),
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.skin =
                        Skin::Failed(Arc::clone(plain), "the art was never read".to_owned());
                }
            }
        }
        let (Some(host), Some(device)) = (host, device) else {
            self.put_away();
            return;
        };
        let size = if device.ready() {
            device.target_size()
        } else {
            None
        };
        let Some(size) = size.filter(|s| s.0 > 0 && s.1 > 0) else {
            self.painter.stats.skipped += 1;
            self.input.next_frame();
            return;
        };
        self.screen = Some(size);
        let art = Arc::clone(self.skin.art());
        // Pictures made on another device, or from other art, are let go of and made again.
        let from = Arc::as_ptr(&art) as usize;
        if !self.painter.on(&*device) || self.made_from != Some(from) {
            self.overlay
                .release(&mut self.painter.sink(&mut *device, size));
            self.painter.adopt(&*device);
            self.made_from = Some(from);
        }
        for input in self.layer.take_inputs() {
            deliver(host, input);
        }
        if let Some(reply) = self.layer.take_reply() {
            let _ = host.reply(&reply);
        }
        self.remember_places(host);
        let views = self.views.refresh(host);
        let bar = bar_items(host);
        let bar_at = bar_at(host);
        // The key prompt says the keys are the install's, shared by every character on it.
        let question = host.question().map(crate::keys::retail_question);
        let colours = Colours::retail_plain();
        let dt = self.last_time.map_or(0.0, |t| (now - t).max(0.0));
        self.last_time = Some(now);
        self.last_dt = dt;
        #[allow(clippy::cast_precision_loss)]
        let screen = (size.0 as f32, size.1 as f32);
        let mut ctx = Ctx {
            time: now,
            dt,
            input: &mut self.input,
            colours: &colours,
            hot: false,
        };
        // The blips on the radar and the points and lines on the map.
        let marks: Vec<dereth_plugin_ui::Glyph> =
            self.radar.iter().chain(&self.map).cloned().collect();
        let drawn = self.layer.frame(
            &art,
            1.0,
            screen,
            &mut ctx,
            Scene {
                views: &views,
                bar: &bar,
                bar_at,
                marks: &marks,
                labels: &[],
                question: question.as_ref(),
                game_controls: &[],
                bar_look: dereth_plugin_ui::BarLook::Plain,
                huds_unlocked: host.huds_unlocked(),
            },
        );
        let mut list = DrawList::default();
        list.quads.extend_from_slice(&drawn.labels.quads);
        list.quads.extend_from_slice(&drawn.under.quads);
        for (_, _, w) in &drawn.windows {
            list.quads.extend_from_slice(&w.quads);
        }
        list.quads.extend_from_slice(&drawn.top.quads);
        self.overlay.compose(
            &mut self.painter.sink(&mut *device, size),
            &art,
            &list,
            None,
            &[],
        );
        self.painter.draw(device, self.overlay.items(), size);
        // The plugins' windows of their own drawing, over the declared ones.
        let lowered = self.immediate.frame(host, &mut self.painter, device, size);
        if lowered.is_empty() {
            self.immediate_looked = None;
        } else {
            // A test's look at them as drawn: when their number changes, and every few seconds.
            let look = self.depth_probe
                && self
                    .immediate_looked
                    .is_none_or(|(t, n)| n != lowered.len() || now - t >= PROBE_LOOK_EVERY);
            let before = look.then(|| device.read_target().ok()).flatten();
            let items: Vec<dereth_ui_overlay::OverlayItem> = lowered
                .iter()
                .flat_map(|l| l.items.iter().cloned())
                .collect();
            self.painter.draw(device, &items, size);
            if look {
                self.immediate_looked = Some((now, lowered.len()));
                self.radar_said.extend(immediate_seen(
                    &lowered,
                    before,
                    device.read_target().ok(),
                    size,
                ));
            }
        }
        // A test's look at the blips on the radar as drawn: when they come, whenever where they
        // fall changes, and every few seconds.
        if self.depth_probe && !self.radar_blips.is_empty() {
            let placed: Placed = self.radar_blips.iter().map(|b| b.at).collect();
            let due = self
                .radar_looked
                .as_ref()
                .is_none_or(|(t, p)| *p != placed || now - t >= PROBE_LOOK_EVERY);
            if due {
                self.radar_looked = Some((now, placed));
                match device.read_target() {
                    Ok(after) => self
                        .radar_said
                        .extend(crate::radar_marks::blips_seen(&self.radar_blips, &after)),
                    Err(why) => self.radar_said.push(format!(
                        "radar: look: the frame could not be read back: {why}"
                    )),
                }
            }
        } else {
            self.radar_looked = None;
        }
        // The same of the points and lines on the map.
        if self.depth_probe && !self.map_looks.is_empty() {
            let placed: Placed = self.map_looks.iter().map(|l| l.1).collect();
            let due = self
                .map_looked
                .as_ref()
                .is_none_or(|(t, p)| *p != placed || now - t >= PROBE_LOOK_EVERY);
            if due {
                self.map_looked = Some((now, placed));
                match device.read_target() {
                    Ok(after) => self
                        .radar_said
                        .extend(crate::map_marks::map_seen(&self.map_looks, &after)),
                    Err(why) => self.radar_said.push(format!(
                        "map: look: the frame could not be read back: {why}"
                    )),
                }
            }
        } else {
            self.map_looked = None;
        }
        if let Some(path) = self.capture.take() {
            let result = device.read_target().and_then(|(w, h, bgra)| {
                crate::capture::write_png(&path, w, h, &bgra).map(|()| (w, h))
            });
            self.shot = Some(Shot { path, result });
        }
        self.input.next_frame();
    }

    /// Nothing drawn stands or takes the pointer until the layer is drawn again.
    fn put_away(&mut self) {
        self.layer.put_away();
        self.input = InputFrame::default();
        self.held = [false; 3];
    }

    /// A test's depth probe drawn under the interface each frame, or not.
    pub fn probe_depth(&mut self, on: bool) {
        self.depth_probe = on;
        // It looks at what it did at its first frame.
        self.arrow_drawn = None;
        self.probe_looked = None;
    }

    /// The client's frame as the windows were last drawn on it, in its pixels.
    #[must_use]
    pub fn screen_size(&self) -> Option<(u32, u32)> {
        self.screen
    }

    /// Whether a test's depth probe was asked for: what the host's log tells a test of.
    #[must_use]
    pub fn probing(&self) -> bool {
        self.depth_probe
    }

    /// A test's depth probe drawn (where it was asked for), or not: not drawn, it draws nothing
    /// and looks at nothing; drawn again, it looks at once.
    pub fn probe_drawn(&mut self, drawn: bool) {
        if drawn && self.probe_hidden {
            self.arrow_drawn = None;
            self.probe_looked = None;
        }
        self.probe_hidden = !drawn;
    }

    /// What goes under the client's interface, as the client starts drawing it over its finished
    /// view of the world (the depth of the world still in place): the plugins' arrow, and a test's
    /// depth probe. Answers lines for the host's log: the depth buffer the world was drawn with,
    /// when it is first seen and whenever it changes (a new device, a reset); and, with the
    /// probe, what it found when it looked at what it did ([`crate::draw::Painter::depth_probe`]):
    /// at its first frame, when the depth buffer changes, whenever the arrow comes or goes, and
    /// every few seconds.
    pub fn under_frame(
        &mut self,
        host: Option<&mut PluginHost>,
        device: Option<&mut (dyn Device + '_)>,
        now: f64,
        view: Option<&crate::world_view::WorldView>,
        ground: &dyn Fn(&dereth_client_sdk::primitives::Position) -> Option<f32>,
    ) -> Vec<String> {
        let mut said = Vec::new();
        let (Some(device), false) = (device, self.broken) else {
            return said;
        };
        let size = if device.ready() {
            device.target_size()
        } else {
            None
        };
        let Some(size) = size else {
            return said;
        };
        let told = depth_line(device.depth_buffer(), size);
        let changed = self.depth_told.as_deref() != Some(told.as_str());
        if changed {
            said.push(told.clone());
        }
        self.depth_told = Some(told);
        // Pictures made on another device are let go of by the windows' own frame, which comes
        // at the end of this one; until then nothing is drawn here.
        if !self.painter.on(&*device) {
            return said;
        }
        let marks = match (&host, view) {
            (Some(h), Some(v)) => crate::world_marks::world_marks(h.overlays(), v),
            _ => crate::world_marks::WorldMarks::default(),
        };
        // The journey's way and end, the plugins' paths and batches, through the world.
        let started = std::time::Instant::now();
        let bands = match (&host, view) {
            (Some(h), Some(v)) => {
                self.path_pictures(h, device, size);
                let pictures = &self.pictures;
                let picture = |plugin: &str, name: &str| {
                    let (_, hash) = h.image(plugin, name)?;
                    let aspect = (*pictures.get(&hash)?)?;
                    Some((
                        dereth_ui_overlay::OverlayTexture {
                            space: dereth_ui_overlay::OverlaySpace::Local,
                            key: hash,
                        },
                        aspect,
                    ))
                };
                crate::world_bands::world_bands(h.overlays(), h.batches(), v, ground, &picture)
            }
            _ => Vec::new(),
        };
        let glyphs = host.map(|h| arrow_glyphs(h, size)).unwrap_or_default();
        let arrow = !glyphs.is_empty();
        let probe = self.depth_probe && !self.probe_hidden;
        let check = probe
            && (changed
                || self.arrow_drawn != Some(arrow)
                || self
                    .probe_looked
                    .is_none_or(|t| now - t >= PROBE_LOOK_EVERY));
        self.arrow_drawn = Some(arrow);
        if check {
            self.probe_looked = Some(now);
        }
        if arrow {
            let art = Arc::clone(self.skin.art());
            let mut list = DrawList::default();
            #[allow(clippy::cast_precision_loss)]
            let screen = (size.0 as f32, size.1 as f32);
            dereth_plugin_ui::layer::glyphs(
                &mut dereth_ui_kit::paint::Painter {
                    list: &mut list,
                    art: &art,
                    scale: 1.0,
                    screen,
                    fade: 1.0,
                },
                &glyphs,
            );
            self.under.compose(
                &mut self.painter.sink(&mut *device, size),
                &art,
                &list,
                None,
                &[],
            );
            self.painter.draw(device, self.under.items(), size);
        }
        // A test's look at the marks: when they first come, whenever their number changes, and
        // every few seconds.
        let look = self.depth_probe
            && !marks.dots.is_empty()
            && self
                .marks_looked
                .is_none_or(|(t, n)| n != marks.dots.len() || now - t >= PROBE_LOOK_EVERY);
        if marks.dots.is_empty() {
            self.marks_looked = None;
        }
        let before = look.then(|| device.read_target().ok()).flatten();
        if !bands.is_empty() {
            said.extend(self.world_bands(device, size, &bands, now, started));
        } else {
            self.bands_looked = None;
            self.bands_again = None;
        }
        if !marks.is_empty() {
            self.world_marks(device, size, &marks);
        }
        if look {
            self.marks_looked = Some((now, marks.dots.len()));
            said.extend(self.painter.marks_seen(device, size, before, &marks.dots));
        }
        if probe {
            said.extend(self.painter.depth_probe(device, size, check));
        }
        said
    }

    /// The plugins' own pictures for their paths, put on the device once each: decoded, and each
    /// one's width over its height kept (none for one that would not decode).
    fn path_pictures(&mut self, host: &PluginHost, device: &mut dyn Device, size: (u32, u32)) {
        use dereth_client_sdk::plugins::overlay::{Kind, ShapeKind};
        for m in &host.overlays().markers {
            let (Kind::Shape, Some(ShapeKind::Path), Some(style)) = (m.kind, m.shape, &m.style)
            else {
                continue;
            };
            let dereth_ui_overlay::PathLook::Image(name) = &style.look else {
                continue;
            };
            let Some((bytes, hash)) = host.image(&m.plugin, name) else {
                continue;
            };
            let key = dereth_ui_overlay::OverlayTexture {
                space: dereth_ui_overlay::OverlaySpace::Local,
                key: hash,
            };
            if self.pictures.contains_key(&hash) && self.painter.has(key) {
                continue;
            }
            let decoded = dereth_ui_kit::pieces::decode_png(bytes).ok();
            #[allow(clippy::cast_precision_loss)] // within 1,024
            let aspect = decoded
                .as_ref()
                .filter(|i| i.width > 0 && i.height > 0)
                .map(|i| i.width as f32 / i.height as f32);
            if let Some(i) = decoded.filter(|_| aspect.is_some()) {
                let data = dereth_client_sdk::primitives::TextureData {
                    width: i.width,
                    height: i.height,
                    format: dereth_client_sdk::primitives::TextureFormat::Bgra8,
                    levels: vec![i.bgra],
                };
                let _ = dereth_ui_kit::draw::TextureSink::upload(
                    &mut self.painter.sink(&mut *device, size),
                    key,
                    &data,
                );
            }
            self.pictures.insert(hash, aspect);
        }
    }

    /// The journey's way and end, the plugins' paths and batches, drawn through the world, the
    /// interface's own pictures for them put on the device first. With a test's depth probe, a
    /// look at what was drawn (when they come, whenever their number changes, and every few
    /// seconds): the frame read back before and after them at a few places of each, and how long
    /// they took, `started` when they began to be worked out.
    fn world_bands(
        &mut self,
        device: &mut dyn Device,
        size: (u32, u32),
        bands: &[crate::world_bands::BandDraw],
        now: f64,
        started: std::time::Instant,
    ) -> Vec<String> {
        use dereth_ui_kit::draw::TextureSink as _;
        if !self.painter.has(dereth_ui_kit::trail::WISP_TEXTURE) {
            let mut sink = self.painter.sink(&mut *device, size);
            for (key, picture) in dereth_ui_kit::trail::pictures() {
                sink.upload(key, &picture);
            }
        }
        // When they come or their number changes (a journey's way coming in, as faint as it
        // starts), once more when what came has faded in, and every few seconds.
        let changed = self.bands_looked.is_none_or(|(_, n)| n != bands.len());
        let faded_in = self.bands_again.is_some_and(|t| now >= t);
        let look = self.depth_probe
            && (changed
                || faded_in
                || self
                    .bands_looked
                    .is_some_and(|(t, _)| now - t >= PROBE_LOOK_EVERY));
        if changed {
            self.bands_again = Some(now + LOOK_AFTER_FADE);
        } else if faded_in {
            self.bands_again = None;
        }
        let before = look.then(|| device.read_target().ok()).flatten();
        let mut triangles = 0;
        for b in bands {
            if self
                .painter
                .world_triangles(device, size, b.texture, &b.vertices, b.depth)
            {
                triangles += b.vertices.len() / 3;
            }
        }
        if !look {
            return Vec::new();
        }
        self.bands_looked = Some((now, bands.len()));
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let mut said = vec![format!(
            "scene-drawn: bands: {} drawn, {triangles} triangles, worked out and drawn in {ms:.2} ms; \
             the last frame took {:.1} ms",
            bands.len(),
            self.last_dt * 1000.0
        )];
        // Each thing's places on the screen, and what the world's depth is at each.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a screen's pixels
        let placed: Vec<Vec<(u32, u32, f32)>> = bands
            .iter()
            .map(|b| {
                b.samples
                    .iter()
                    .filter(|(x, y, _)| *x >= 0.0 && *y >= 0.0)
                    .map(|&(x, y, z)| (x.round() as u32, y.round() as u32, z))
                    .filter(|&(x, y, _)| x < size.0 && y < size.1)
                    .collect()
            })
            .collect();
        let all: Vec<(u32, u32, f32)> = placed.iter().flatten().copied().collect();
        let Some(looks) = self.painter.depth_looks(device, size, before, &all) else {
            said.push("scene-drawn: bands: the frame could not be read back".to_owned());
            return said;
        };
        let mut looks = looks.into_iter();
        for (b, places) in bands.iter().zip(&placed) {
            let these: Vec<crate::draw::DepthLook> = looks.by_ref().take(places.len()).collect();
            // What is drawn over the world is seen wherever its pixel changed.
            let seen = these
                .iter()
                .filter(|l| if b.depth { l.in_front } else { l.changed })
                .count();
            let words: Vec<&str> = these.iter().map(|l| l.words.as_str()).collect();
            said.push(format!(
                "scene-drawn: {}: {} at {seen} of {} places ({})",
                b.what,
                if b.depth {
                    "in front of the world"
                } else {
                    "drawn over the world"
                },
                these.len(),
                words.join("; ")
            ));
        }
        said
    }

    /// The plugins' marks and shapes in the world: those tested against the world's depth, then
    /// those over it, then each label at its place's depth (or over the world).
    fn world_marks(
        &mut self,
        device: &mut dyn Device,
        size: (u32, u32),
        marks: &crate::world_marks::WorldMarks,
    ) {
        self.painter.shapes(device, size, &marks.tested, true);
        self.painter.shapes(device, size, &marks.on_top, false);
        let art = Arc::clone(self.skin.art());
        #[allow(clippy::cast_precision_loss)]
        let screen = (size.0 as f32, size.1 as f32);
        for l in &marks.labels {
            let mut list = DrawList::default();
            let glyph = dereth_plugin_ui::Glyph::Label {
                x: dereth_client_sdk::num::to_i32(l.x.round()),
                y: dereth_client_sdk::num::to_i32(l.y.round()),
                text: l.text.clone(),
                color: l.color,
            };
            dereth_plugin_ui::layer::glyphs(
                &mut dereth_ui_kit::paint::Painter {
                    list: &mut list,
                    art: &art,
                    scale: 1.0,
                    screen,
                    fade: 1.0,
                },
                std::slice::from_ref(&glyph),
            );
            self.under.compose(
                &mut self.painter.sink(&mut *device, size),
                &art,
                &list,
                None,
                &[],
            );
            let depth = (!l.on_top).then_some(l.z);
            self.painter
                .draw_at(device, self.under.items(), size, depth);
        }
    }

    /// The drawing met a fault: the layer is put away for good.
    pub fn break_down(&mut self) {
        self.put_away();
        self.broken = true;
    }

    /// Remember where the player left the windows and the bar, with the character, and hand the
    /// layer where each was left.
    fn remember_places(&mut self, host: &mut PluginHost) {
        let whole = |v: f32| i64::from(dereth_client_sdk::num::to_i32(v.round()));
        let place = |(x, y): (f32, f32)| {
            dereth_client_sdk::plugin_api::Value::map()
                .with("x", whole(x))
                .with("y", whole(y))
        };
        let sizes = self.layer.ui.sizes();
        for (key, at) in self.layer.ui.places() {
            let mut v = place(at);
            if let Some((_, (w, h))) = sizes.iter().find(|(k, _)| *k == key) {
                v = v.with("w", whole(*w)).with("h", whole(*h));
            }
            host.remember(&format!("at/{}/{}", key.0, key.1), v);
        }
        if let Some(bar) = self.layer.bar_place() {
            let mut v = place(bar.at);
            if let Some(w) = bar.width {
                v = v.with("w", whole(w));
            }
            host.remember("bar", v);
        }
        for (plugin, window, _) in host.windows() {
            let Some(v) = host.layout(&format!("at/{plugin}/{window}")) else {
                continue;
            };
            #[allow(clippy::cast_precision_loss)]
            if let (Some(x), Some(y)) = (v.get("x").as_i64(), v.get("y").as_i64()) {
                self.layer
                    .ui
                    .place_hint(&plugin, &window, x as f32, y as f32);
            }
            #[allow(clippy::cast_precision_loss)]
            if let (Some(w), Some(h)) = (v.get("w").as_i64(), v.get("h").as_i64()) {
                self.layer
                    .ui
                    .size_hint(&plugin, &window, w as f32, h as f32);
            }
        }
    }

    /// What the layer shows now, for a test: the screen, the art, each window open and where it
    /// was drawn (the host's own, the plugin panel, apart), the host's question and its buttons
    /// while one is up, the bar, the places a press acts on, and what the drawing has done.
    #[must_use]
    pub fn snapshot(&self) -> Value {
        let rect =
            |r: &dereth_ui_kit::draw::Rect| json!({ "x": r.x, "y": r.y, "w": r.w, "h": r.h });
        let drawn = self.layer.drawn();
        let windows: Vec<Value> = drawn
            .windows
            .iter()
            .map(|((plugin, window), r, _)| {
                let mut v = rect(r);
                v["plugin"] = json!(plugin);
                v["window"] = json!(window);
                v
            })
            .collect();
        // The host's own windows (the plugin panel), drawn over everything else.
        let host: Vec<Value> = self
            .views
            .0
            .iter()
            .filter(|v| v.open && v.tier == Tier::Host)
            .filter_map(|v| {
                let mut r = rect(&self.layer.host.ui.rect_of(&v.plugin, &v.window)?);
                r["plugin"] = json!(v.plugin);
                r["window"] = json!(v.window);
                Some(r)
            })
            .collect();
        let controls: Vec<Value> = self
            .input
            .nav
            .last
            .targets
            .iter()
            .map(|t| {
                let mut v = rect(&t.rect);
                v["kind"] = json!(match t.kind {
                    dereth_ui_kit::nav::Kind::Plain => "press",
                    dereth_ui_kit::nav::Kind::Slider { .. } => "slider",
                    dereth_ui_kit::nav::Kind::Text => "text",
                    dereth_ui_kit::nav::Kind::List => "list",
                });
                v
            })
            .collect();
        let s = &self.painter.stats;
        json!({
            "frames": self.frames,
            "drawn": s.frames,
            "skipped": s.skipped,
            "triangles": s.triangles,
            "textures": self.painter.textures(),
            "art": self.skin.name(),
            "screen": self.screen.map(|(w, h)| json!([w, h])),
            "windows": windows,
            "host_windows": host,
            "question": self.layer.host.asking.id().map(|_| {
                let drawn = &self.layer.host.asking.drawn;
                json!({
                    "frame": rect(&drawn.frame),
                    "buttons": drawn.buttons.iter().map(rect).collect::<Vec<_>>(),
                })
            }),
            "bar": self.layer.bar_rect().map(|r| rect(&r)),
            "controls": controls,
            "typing": self.layer.ui.typing(),
            "testing": self.testing(),
            "broken": self.broken,
            "screenshot": self.shot.as_ref().map(|s| match &s.result {
                Ok((w, h)) => json!({
                    "path": s.path.display().to_string(),
                    "ok": true,
                    "width": w,
                    "height": h,
                }),
                Err(why) => json!({
                    "path": s.path.display().to_string(),
                    "ok": false,
                    "error": why,
                }),
            }),
        })
    }
}

/// What the player did on a window or the bar, handed to the plugin host: it reaches the plugins
/// at the host's next step.
fn deliver(host: &mut PluginHost, input: dereth_plugin_ui::Input) {
    use dereth_plugin_ui::Input;
    let (plugin, window, input) = match input {
        Input::Map(click) => {
            host.map_click(&click);
            return;
        }
        Input::Bar { plugin } => {
            let _ = host.toggle_window(&plugin);
            return;
        }
        Input::Command { plugin, verb } => {
            let _ = host.run_command(&plugin, &verb);
            return;
        }
        Input::Resize {
            plugin,
            window,
            width,
            height,
        } => (plugin, window, UiInput::Resize { width, height }),
        Input::Click {
            plugin,
            window,
            node,
        } => (plugin, window, UiInput::Click { node }),
        Input::Toggle {
            plugin,
            window,
            node,
            value,
        } => (
            plugin,
            window,
            UiInput::Change {
                node,
                value: dereth_client_sdk::plugin_api::Value::Bool(value),
            },
        ),
        Input::Select {
            plugin,
            window,
            node,
            row,
            column,
        } => (
            plugin,
            window,
            UiInput::Select {
                node,
                rows: vec![row],
                column,
            },
        ),
        Input::Close { plugin, window } => (plugin, window, UiInput::Close),
        Input::Minimize {
            plugin,
            window,
            minimized,
        } => (
            plugin,
            window,
            if minimized {
                UiInput::Minimize
            } else {
                UiInput::Restore
            },
        ),
        Input::Canvas {
            plugin,
            window,
            node,
            x,
            y,
            wheel,
            dx,
            dy,
        } => (
            plugin,
            window,
            UiInput::Canvas {
                node,
                x,
                y,
                wheel,
                dx,
                dy,
            },
        ),
        Input::Set {
            plugin,
            window,
            node,
            value,
        } => (plugin, window, UiInput::Change { node, value }),
    };
    let _ = host.ui_input(&plugin, &window, input);
}

/// The plugin bar's buttons: the plugins active here that have a window.
fn bar_items(host: &PluginHost) -> Vec<BarItem> {
    host.bar()
        .into_iter()
        .filter(|e| e.window.is_some())
        .map(|e| BarItem {
            plugin: e.id,
            name: e.name,
            state: e.state,
            open: e.open,
        })
        .collect()
}

/// Where the plugin bar stands and how wide, as remembered for the character.
fn bar_at(host: &PluginHost) -> BarPlace {
    let v = host.layout("bar");
    #[allow(clippy::cast_precision_loss)]
    let at = v
        .and_then(|v| Some((v.get("x").as_i64()?, v.get("y").as_i64()?)))
        .map_or(BAR_AT, |(x, y)| (x as f32, y as f32));
    #[allow(clippy::cast_precision_loss)]
    let width = v
        .and_then(|v| v.get("w").as_i64())
        .map(|w| w.clamp(1, 100_000) as f32);
    BarPlace { at, width }
}

fn lock(hooks: &Mutex<Option<Hooks>>) -> std::sync::MutexGuard<'_, Option<Hooks>> {
    hooks.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The windows' frame, at `frame-presented` after the host's own: drawn on the client's device,
/// the test socket's input taken and what the layer shows handed back to it.
pub fn on_frame(hooks: &Mutex<Option<Hooks>>, client: &mut dyn Client, now: f64) {
    // A test's look at the pack's grid, for its socket.
    let testing = lock(hooks)
        .as_mut()
        .is_some_and(|h| h.windows().2.is_some());
    let pack = if testing { client.pack_slots() } else { None };
    let drag = if testing { client.client_drag() } else { None };
    let waiting = if testing {
        client.inventory_request()
    } else {
        None
    };
    // What the press picked up: the client selects the item a press on its slot takes.
    let picked = if testing { client.selected() } else { None };
    let radar = client.radar();
    let map = client.map();
    // With a test's depth probe, the lines the main chat's bar keeps to bring back.
    let probing = lock(hooks)
        .as_mut()
        .is_some_and(|h| h.windows().0.depth_probe);
    let history = probing.then(|| client.chat_history());
    let mut device = client.device();
    let mut held = lock(hooks);
    let Some(h) = held.as_mut() else {
        return;
    };
    let me = h.game().places_player();
    let (windows, host, socket) = h.windows();
    // The plugins' blips on the client's radar, where it is shown and the player stands; with a
    // test's depth probe, an account of them whenever it changes.
    let mut told = Vec::new();
    if probing {
        let line = match &history {
            Some(Ok(bar)) => {
                let newest = bar
                    .newest
                    .as_ref()
                    .map_or(String::new(), |n| format!(", the newest {n:?}"));
                format!(
                    "chat: the main chat's bar (element {:08X}) keeps {} lines to bring back{newest}",
                    bar.element, bar.count
                )
            }
            Some(Err(why)) => format!("chat: the main chat's bar was not found: {why}"),
            None => String::new(),
        };
        if windows.history_told.as_ref() != Some(&line) {
            told.push(line.clone());
            windows.history_told = Some(line);
        }
    }
    windows.radar_blips.clear();
    // The plugins' points and lines on the client's map, where it is shown; with a test's depth
    // probe, what is looked at of them.
    windows.map_looks.clear();
    windows.map_panel = map.filter(|m| m.shown);
    windows.map = match (&host, map) {
        (Some(host), Some(map)) if map.shown => {
            let overlays = host.plugins().overlays();
            let marks = crate::map_marks::map_marks(overlays);
            if windows.depth_probe {
                windows.map_looks = crate::map_marks::map_looks(overlays, &map);
            }
            crate::map_marks::map_glyphs(&marks, &map)
        }
        _ => Vec::new(),
    };
    windows.radar = match (&host, radar, me) {
        (Some(host), Some(radar), Some(me)) => {
            let overlays = host.plugins().overlays();
            if windows.depth_probe {
                let lines = crate::radar_marks::radar_lines(overlays, &me, &radar);
                if lines != windows.radar_told {
                    told.clone_from(&lines);
                    windows.radar_told = lines;
                }
                windows.radar_blips = crate::radar_marks::blips(overlays, &me, &radar);
            }
            crate::radar_marks::radar_glyphs(overlays, &me, &radar)
        }
        _ => Vec::new(),
    };
    let mut socket = socket;
    if let Some(s) = socket.as_deref_mut() {
        for input in s.take_test_input() {
            windows.test_input(input);
        }
        if let Some(path) = s.take_screenshot() {
            windows.screenshot(path);
        }
    }
    let drew = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        windows.frame(host.map(|h| h.plugins_mut()), device.as_deref_mut(), now);
    }));
    if drew.is_err() {
        windows.break_down();
    }
    let mut posting = Vec::new();
    if let Some(s) = socket {
        s.set_snapshot(windows.snapshot());
        s.set_pack(pack.map_or(serde_json::Value::Null, |slots| {
            serde_json::Value::Array(
                slots
                    .iter()
                    .map(|&(item, x, y, w, h)| {
                        serde_json::json!({ "item": item, "x": x, "y": y, "width": w, "height": h })
                    })
                    .collect(),
            )
        }));
        posting = s.take_posted();
    }
    told.append(&mut windows.radar_said);
    // A test's look at the client's own drag, told as it changes.
    if testing {
        let now_dragging = drag.map(|(started, icon)| started && icon != 0);
        if now_dragging != windows.drag_told {
            told.push(match drag {
                Some((true, icon)) if icon != 0 => {
                    format!(
                        "drag: the client is dragging {} (its icon at {icon:#x}); {}",
                        picked.map_or("what it can't tell".to_owned(), |p| format!("{p:#010x}")),
                        request_waiting(waiting)
                    )
                }
                Some(_) => "drag: the client is not dragging".to_owned(),
                None => "drag: the client's drag can't be told".to_owned(),
            });
            windows.drag_told = now_dragging;
        }
    }
    // A test's mouse messages, posted below once the host is let go; and the window's capture a
    // few frames after a press, which the client must have let go of.
    for plan in posting {
        if plan.continues {
            // Going on with the press held open, or told it has none to go on with.
            match windows.posting.back_mut() {
                Some(p) if p.waiting_to_go_on() => p.go_on(plan.messages),
                _ => told.push(
                    "post: a request going on with a held press found none held: not posted"
                        .to_owned(),
                ),
            }
        } else if plan.hold {
            windows
                .posting
                .push_back(crate::posted::Posting::held_open(plan.messages));
        } else {
            windows
                .posting
                .push_back(crate::posted::Posting::new(plan.messages));
        }
    }
    let check_capture = if windows.posting.is_empty() {
        windows.capture_check = windows.capture_check.saturating_sub(1);
        windows.capture_check == 1
    } else {
        windows.capture_check = CAPTURE_CHECK_FRAMES + 1;
        false
    };
    for line in told {
        h.tell(line);
    }
    drop(device);
    drop(held);
    let mut said = Vec::new();
    // One message a frame, the first request's first, posted with the host let go.
    let next = {
        let mut held = lock(hooks);
        held.as_mut()
            .and_then(|h| h.windows().0.posting.front_mut().map(std::mem::take))
    };
    if let Some(mut p) = next {
        said.extend(p.step(&mut |m, down| client.post_mouse(m, down), now));
        if let Some(h) = lock(hooks).as_mut() {
            let w = h.windows().0;
            if p.done() {
                w.posting.pop_front();
            } else if let Some(front) = w.posting.front_mut() {
                *front = p;
            }
        }
    }
    if check_capture {
        said.push(match client.window_captures() {
            Some(false) => {
                "post: the game window's capture after the posted messages: let go".to_owned()
            }
            Some(true) => {
                "post: the game window's capture after the posted messages: STILL HELD".to_owned()
            }
            None => "post: the game window's capture after the posted messages: can't be told"
                .to_owned(),
        });
    }
    if !said.is_empty() {
        if let Some(h) = lock(hooks).as_mut() {
            for line in said {
                h.tell(line);
            }
        }
    }
}

/// How many frames after a test's posted messages the game window's capture is looked at.
const CAPTURE_CHECK_FRAMES: u32 = 3;

/// What goes under the client's interface, at `scene-drawn`: drawn on the client's device, with
/// what the host has to say of the world's depth in its log.
pub fn on_scene_drawn(hooks: &Mutex<Option<Hooks>>, client: &mut dyn Client, now: f64) {
    let viewport = client.game_viewport();
    let mut device = client.device();
    let mut held = lock(hooks);
    let Some(h) = held.as_mut() else {
        return;
    };
    // The client's camera as it drew its world: its transforms, the world's part of the screen,
    // and the character it stands beside.
    let view = match (device.as_deref_mut(), viewport, h.game().places_player()) {
        (Some(d), Some(viewport), Some(near)) => d
            .transform(crate::draw::d3d::TS_VIEW)
            .zip(d.transform(crate::draw::d3d::TS_PROJECTION))
            .and_then(|(v, c)| crate::world_view::WorldView::new(v, c, viewport, &near)),
        _ => None,
    };
    // The land, for the ground under what is drawn through the world: read off the client's
    // thread, none where its landblock is not yet in.
    let data = h.game().game_data().and_then(Result::ok).cloned();
    let ground =
        |p: &dereth_client_sdk::primitives::Position| data.as_ref().and_then(|d| d.ground(p));
    let (windows, host, _) = h.windows();
    let drew = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        windows.under_frame(
            host.map(|h| h.plugins_mut()),
            device.as_deref_mut(),
            now,
            view.as_ref(),
            &ground,
        )
    }));
    let lines = drew.unwrap_or_else(|_| {
        windows.break_down();
        Vec::new()
    });
    for line in lines {
        h.tell(line);
    }
}

/// A test's look at the plugins' own windows as drawn, by the frame read back before them and
/// after: each window at the middle of its first triangle (its background), drawn where that pixel
/// changed, hidden where it did not.
fn immediate_seen(
    lowered: &[crate::immediate::Lowered],
    before: Option<(u32, u32, Vec<u8>)>,
    after: Option<(u32, u32, Vec<u8>)>,
    size: (u32, u32),
) -> Vec<String> {
    let (Some(before), Some(after)) = (before, after) else {
        return vec!["immediate: look: the frame could not be read back".to_owned()];
    };
    lowered
        .iter()
        .map(|l| {
            // The first triangle's box, cut to its batch's clip: its middle is surely drawn on.
            let first = l.items.iter().find_map(|i| match i {
                dereth_ui_overlay::OverlayItem::Triangles { vertices, clip, .. }
                    if vertices.len() >= 3 =>
                {
                    let t: Vec<_> = vertices[..3]
                        .iter()
                        .map(|v| crate::draw::on_screen(v, size))
                        .collect();
                    let (mut x0, mut y0, mut x1, mut y1) = (
                        t.iter().map(|v| v.x).fold(f32::MAX, f32::min),
                        t.iter().map(|v| v.y).fold(f32::MAX, f32::min),
                        t.iter().map(|v| v.x).fold(f32::MIN, f32::max),
                        t.iter().map(|v| v.y).fold(f32::MIN, f32::max),
                    );
                    if let Some(c) = clip {
                        #[allow(clippy::cast_precision_loss)] // a screen's pixels
                        let (cx0, cy0, cx1, cy1) = (
                            c.x as f32,
                            c.y as f32,
                            (c.x + c.width) as f32,
                            (c.y + c.height) as f32,
                        );
                        (x0, y0, x1, y1) = (x0.max(cx0), y0.max(cy0), x1.min(cx1), y1.min(cy1));
                    }
                    // The middle of the box's lower-left half, inside the triangle's corner.
                    Some((x0 + (x1 - x0) / 3.0, y0 + (y1 - y0) * 2.0 / 3.0))
                }
                _ => None,
            });
            let Some((fx, fy)) = first else {
                return format!(
                    "immediate: look: {} window {} drew nothing",
                    l.plugin, l.window
                );
            };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a screen's pixels
            let (x, y) = (fx.round().max(0.0) as u32, fy.round().max(0.0) as u32);
            let was = crate::draw::colours_at(&before, &[(x, y)])[0];
            let now = crate::draw::colours_at(&after, &[(x, y)])[0];
            format!(
                "immediate: look: {} window {} {} at {x},{y}",
                l.plugin,
                l.window,
                if was == now { "hidden" } else { "drawn" }
            )
        })
        .collect()
}

/// The plugins' arrow on a screen of `size`: each plugin's last arrow marker standing toward its
/// target, the last of them drawn, across the middle of the screen near its top.
fn arrow_glyphs(host: &PluginHost, size: (u32, u32)) -> Vec<dereth_plugin_ui::Glyph> {
    use dereth_client_sdk::plugins::overlay::Kind;
    let overlays = host.overlays();
    let Some(arrow) = overlays
        .markers
        .iter()
        .rev()
        .filter(|m| m.kind == Kind::Arrow)
        .find_map(|m| {
            let (turn, distance) = overlays.arrow_of(m)?;
            Some(dereth_plugin_ui::marks::ArrowMark {
                turn,
                distance,
                label: m.label.clone(),
                color: m.color,
            })
        })
    else {
        return Vec::new();
    };
    dereth_plugin_ui::marks::arrow_mark_glyphs(
        &arrow,
        i32::try_from(size.0 / 2).unwrap_or(0),
        ARROW_DOWN,
    )
}

/// What the host's log says of the depth buffer the world was drawn with, on a target of
/// `target` pixels: its size and format, and whether it covers the target.
fn depth_line(depth: Option<(u32, u32, u32)>, target: (u32, u32)) -> String {
    match depth {
        None => format!(
            "scene-drawn: no depth buffer under the interface, on a {}x{} frame",
            target.0, target.1
        ),
        Some((w, h, format)) => format!(
            "scene-drawn: the world's depth buffer is {w}x{h} (format {format}) on a {}x{} frame: {}",
            target.0,
            target.1,
            if w >= target.0 && h >= target.1 {
                "valid"
            } else {
                "smaller than the frame"
            }
        ),
    }
}

/// One event the client's window heard: whether the layer keeps it from the client. While the
/// host is busy on this thread (a frame of its own is under way) the event goes on to the client.
/// What the game window does with the pointer's capture after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capture {
    /// Take it (`SetCapture`).
    Take,
    /// Let it go (`ReleaseCapture`).
    Release,
    /// Leave it as it is.
    Leave,
}

/// What the game window does with one of its messages: what the client's own procedure gets of
/// it, if anything, and what becomes of the pointer's capture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Delivery {
    /// The event the client gets: the message as it came, or none.
    pub to_client: Option<Event>,
    pub capture: Capture,
}

/// Where the client is told the pointer is while it is over one of the layer's surfaces during a
/// press of the client's: off its screen, in the window's own pixels, so nothing of the client's
/// is under it and a release there drops on nothing.
pub const OFF_SCREEN: f32 = -1.0;

/// One of the game window's messages, read as `event` at `time_ms`, delivered: the layer first
/// ([`Windows::route_with`]), then the client whatever the layer did not keep. `window_captures`
/// is whether the game window has the pointer's capture now.
///
/// - **A press of the client's** (one the layer did not keep) is the client's until its release:
///   meanwhile every move reaches the client, one over a surface of the layer as a move to
///   [`OFF_SCREEN`], so that a drag the client carries is let go on nothing there (the client
///   drops where it last saw the pointer, and only a move tells it where that is); and the
///   release always reaches it.
/// - **The capture.** The window takes the pointer while the layer holds a button, and lets go
///   only of a capture it took itself, never the client's own for its press.
/// - With the layer busy (the host's frame under way), the message goes to the client as it came.
pub fn on_window_message(
    hooks: &Mutex<Option<Hooks>>,
    event: Event,
    time_ms: u32,
    window_captures: bool,
) -> Delivery {
    let passed = Delivery {
        to_client: Some(event),
        capture: Capture::Leave,
    };
    let mut held = match hooks.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return passed,
    };
    let Some(h) = held.as_mut() else {
        return passed;
    };
    // While the host's key prompt has every key, each key goes to the client, whose key path
    // brings it to the prompt, and typed characters reach nothing.
    if h.keys().catching() {
        match event {
            Event::Key { .. } => return passed,
            Event::Char(_) => {
                return Delivery {
                    to_client: None,
                    capture: Capture::Leave,
                }
            }
            _ => {}
        }
    }
    let (windows, host, _) = h.windows();
    let routed = match host {
        Some(host) => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            windows.route_with(host.plugins_mut(), event, time_ms)
        }))
        .unwrap_or_else(|_| {
            windows.break_down();
            Routed::default()
        }),
        None => Routed::default(),
    };
    windows.delivery(event, routed, window_captures)
}

/// The interface's drag is let go: whether the pointer is over a surface of the layer (a plugin's
/// window, the host's own), in which case the drag ends on nothing, whatever of the client's is
/// under the surface; told in the host's log. With the layer busy it can't tell, and says no.
pub fn on_drop(hooks: &Mutex<Option<Hooks>>) -> bool {
    let mut held = match hooks.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return false,
    };
    let Some(h) = held.as_mut() else {
        return false;
    };
    let (windows, _, _) = h.windows();
    let (x, y) = windows.input.mouse;
    if windows.broken || !windows.pointer_over_surface() {
        return false;
    }
    h.tell(format!(
        "drag: let go over a window of the plugins at {x:.0},{y:.0}: it ends on nothing"
    ));
    true
}

/// A test's account of the client's drag ending (`seen`), every one: where the client last saw
/// the pointer and what the release landed on; told only while a test looks (its socket open, or
/// its depth probe).
pub fn on_drop_seen(hooks: &Mutex<Option<Hooks>>, seen: &crate::hooks::DropSeen) {
    let mut held = match hooks.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    let Some(h) = held.as_mut() else {
        return;
    };
    let (windows, _, socket) = h.windows();
    if socket.is_none() && !windows.depth_probe {
        return;
    }
    let at = seen
        .client_at
        .map_or("somewhere it can't tell".to_owned(), |(x, y)| {
            format!("{x},{y}")
        });
    let on = match (seen.element, seen.slot) {
        (_, Some((k, item))) => {
            format!("slot {k} of the pack's grid (the slot that shows {item:#010x})")
        }
        (Some(n), None) => format!("element {n:#010x}"),
        (None, None) => "nothing".to_owned(),
    };
    let mark = seen
        .mark
        .map_or(String::new(), |m| format!(", its drag mark {m:#x}"));
    h.tell(format!(
        "drag: the client's drag ended with its pointer at {at}, let go on {on}{mark}; {}",
        request_waiting(seen.waiting)
    ));
}

/// The client's inventory request waiting on the server, in a test's words.
fn request_waiting(waiting: Option<(u32, u32)>) -> String {
    match waiting {
        None => "its inventory request can't be told".to_owned(),
        Some((0, _)) => "no inventory request waits".to_owned(),
        Some((kind, item)) => {
            format!("an inventory request of kind {kind} waits on the server for {item:#010x}")
        }
    }
}

pub fn on_event(hooks: &Mutex<Option<Hooks>>, event: Event, time_ms: u32) -> Routed {
    let mut held = match hooks.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return Routed::default(),
    };
    let Some(h) = held.as_mut() else {
        return Routed::default();
    };
    let (windows, host, _) = h.windows();
    let Some(host) = host else {
        return Routed::default();
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        windows.route_with(host.plugins_mut(), event, time_ms)
    }))
    .unwrap_or_else(|_| {
        windows.break_down();
        Routed::default()
    })
}
