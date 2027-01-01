//! A program without a window: the same loop, the same frames and the same painter, driven by a
//! script and kept as pictures.
//!
//! ```no_run
//! # struct Editor;
//! # impl Editor { fn new(_: &mut lyceum_window::Setup<'_>) -> Result<Editor, String> { Ok(Editor) } }
//! # impl lyceum_window::App for Editor {
//! #     fn ui(&mut self, _: &mut egui::Ui, _: &mut lyceum_window::Frame<'_>) {}
//! # }
//! # fn main() -> Result<(), String> {
//! use egui::Key;
//! use lyceum_window::{Gpu, Needs, Offscreen};
//!
//! let gpu = Gpu::alone(&Needs::default())?;
//! let mut window = Offscreen::new(&gpu, [1920, 1080], 1.0, Editor::new)?;
//! window.click("Damage, row 3").type_text("24").key(Key::Enter);
//! window.picture()?.save("target/damage.png")?;
//! println!("{:?}", window.counts());
//! # Ok(())
//! # }
//! ```
//!
//! Time stands still but for the frames that are run and for [`Offscreen::wait`], so a script
//! does the same on every machine.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use egui::accesskit::{Node, NodeId, Role};
use egui::{
    pos2, Context, CursorIcon, Event, Key, LayerId, Modifiers, MouseWheelUnit, Order,
    PlatformOutput, PointerButton, Pos2, Rect, Vec2, ViewportCommand,
};

use crate::app::{App, Setup};
use crate::browse::{Answer, Browse};
use crate::clipboard::Clipboard;
use crate::core::Core;
use crate::gpu::Gpu;
use crate::hands::Dropped;
use crate::input::{self, Press};
use crate::painter::Counts;
use crate::shell::{Next, Screen, Shell, FRAME};
use crate::waker::{Clock, Waker};

/// How many turns of the loop in a row are more than anything needs to come to rest.
const RESTLESS: usize = 1200;
/// How many of them something goes on for while a button of the mouse is held.
const HELD: usize = 60;
/// How long a job of the program is waited for before it is said to hang.
const PATIENCE: Duration = Duration::from_secs(120);

/// Where a script points: a place, or a thing by what it is called.
#[derive(Clone, Debug)]
pub enum At {
    /// A point of the window.
    Point(Pos2),
    /// The middle of the thing with this name.
    Named {
        /// Its label, its text, or what it says about itself.
        name: String,
        /// Its kind, where others have the same name: a field and a column's title.
        role: Option<Role>,
        /// Which of them, counted from nought in the order of [`Offscreen::all`].
        which: usize,
    },
}

impl At {
    /// One of several things of the same name, counted from nought in the order of
    /// [`Offscreen::all`].
    pub fn nth(name: impl Into<String>, which: usize) -> Self {
        At::Named {
            name: name.into(),
            role: None,
            which,
        }
    }

    /// The thing of this kind and name: `At::role(Role::TextInput, "Damage")` is the field, not
    /// the column's title.
    pub fn role(role: Role, name: impl Into<String>) -> Self {
        At::Named {
            name: name.into(),
            role: Some(role),
            which: 0,
        }
    }
}

impl From<Pos2> for At {
    fn from(p: Pos2) -> Self {
        At::Point(p)
    }
}

impl From<(f32, f32)> for At {
    fn from((x, y): (f32, f32)) -> Self {
        At::Point(pos2(x, y))
    }
}

impl From<&str> for At {
    fn from(name: &str) -> Self {
        At::nth(name, 0)
    }
}

/// A program that runs without a window.
///
/// Every method that does something a person would do runs the frames it takes, until the program
/// is at rest again.
pub struct Offscreen<A> {
    shell: Shell<A, Paper>,
    held: Modifiers,
    pointer: Pos2,
    /// Where a button of the mouse was let go of last, and when.
    clicked: (Pos2, f64),
    /// No frame is run: what is done waits for the next one.
    busy: bool,
    rung: Arc<(Mutex<bool>, Condvar)>,
}

/// A thing with the name that was asked for.
struct Found {
    id: NodeId,
    /// The lower, the likelier it is the one that is meant.
    rank: u8,
    place: Rect,
    /// The list or the menu that is open over it.
    under: Option<LayerId>,
}

/// What a window without a display is shown on.
struct Paper {
    size: [u32; 2],
    scale: f32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// The device there is after this one is lost.
    next: Option<Gpu>,
    lost: Option<String>,
    nodes: Vec<(NodeId, Node)>,
    focus: Option<NodeId>,
    cursor: CursorIcon,
    links: Vec<String>,
    /// The dialogs that were opened, and what the next is answered with.
    browsed: Vec<Browse>,
    chosen: Vec<PathBuf>,
    title: String,
}

impl<A> std::fmt::Debug for Offscreen<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Offscreen")
            .field("size", &self.shell.screen.size)
            .field("scale", &self.shell.screen.scale)
            .field("counts", &self.shell.core.counts())
            .finish_non_exhaustive()
    }
}

impl<A: App> Offscreen<A> {
    /// Makes the program and runs it until it is at rest, in a window that would be `size` pixels
    /// on a display of this `scale`.
    ///
    /// # Errors
    /// When the program can't be made.
    pub fn new(
        gpu: &Gpu,
        size: [u32; 2],
        scale: f32,
        make: impl FnOnce(&mut Setup<'_>) -> Result<A, String>,
    ) -> Result<Self, String> {
        let rung = Arc::new((Mutex::new(false), Condvar::new()));
        let bell = rung.clone();
        let waker = Waker::new(Clock::Set(AtomicU64::new(0)), move || {
            *bell.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
            bell.1.notify_all();
        });
        let mut core = Core::new(gpu, wgpu::TextureFormat::Rgba8Unorm, waker);
        // What a script finds things by.
        core.ctx.enable_accesskit();
        let app = core.make(make)?;
        let (texture, view) = target(gpu, size);
        let paper = Paper {
            size,
            scale,
            texture,
            view,
            next: None,
            lost: None,
            nodes: Vec::new(),
            focus: None,
            cursor: CursorIcon::Default,
            links: Vec::new(),
            browsed: Vec::new(),
            chosen: Vec::new(),
            title: String::new(),
        };
        let mut window = Self {
            shell: Shell::new(core, app, paper, Clipboard::Own(String::new())),
            held: Modifiers::NONE,
            pointer: Pos2::ZERO,
            clicked: (Pos2::ZERO, f64::NEG_INFINITY),
            busy: false,
            rung,
        };
        window.settle();
        Ok(window)
    }

    /// The program.
    pub fn app(&self) -> &A {
        &self.shell.app
    }

    /// The program, to change something in it from outside. What it shows of that comes with the
    /// next frame: [`Offscreen::wake`] asks for one.
    pub fn app_mut(&mut self) -> &mut A {
        &mut self.shell.app
    }

    /// The interface: its look, its zoom.
    pub fn ctx(&self) -> &Context {
        &self.shell.core.ctx
    }

    /// What was run, painted and sent so far.
    pub fn counts(&self) -> Counts {
        self.shell.core.counts()
    }

    /// The window is closed.
    pub fn is_closed(&self) -> bool {
        self.shell.over.is_some()
    }

    /// What went wrong, when the window closed because of that.
    pub fn error(&self) -> Option<&str> {
        match &self.shell.over {
            Some(Err(why)) => Some(why),
            _ => None,
        }
    }

    /// The title the program gave its window.
    pub fn title(&self) -> &str {
        &self.shell.screen.title
    }

    /// The pointer's shape.
    pub fn cursor(&self) -> CursorIcon {
        self.shell.screen.cursor
    }

    /// The links that were opened, in order.
    pub fn links(&self) -> &[String] {
        &self.shell.screen.links
    }

    // The passing of time.

    /// Runs frames for as long as one is asked for. At rest it runs none. While a button of the
    /// mouse is held it runs them for a second: a table goes on under a block that is drawn past
    /// its edge, and [`Offscreen::wait`] holds it there for longer.
    ///
    /// # Panics
    /// When the program is never at rest: something in it asks for frames without an end.
    pub fn settle(&mut self) -> &mut Self {
        if self.busy {
            return self;
        }
        for turn in 0..RESTLESS {
            if !self.step(FRAME) || (turn == HELD && self.ctx().input(|i| i.pointer.any_down())) {
                return self;
            }
        }
        panic!(
            "after {RESTLESS} turns another frame is asked for, because of: {:?}",
            self.shell.core.ctx.repaint_causes()
        );
    }

    /// The person goes on while a frame of the program takes long: no other is run until `hands`
    /// has done all it does. Nothing of it may be lost, or end up elsewhere.
    ///
    /// `window.busy(|w| { w.type_text("24").click("Weight"); })` types and clicks before the
    /// program hears of either.
    pub fn busy(&mut self, hands: impl FnOnce(&mut Self)) -> &mut Self {
        self.busy = true;
        hands(self);
        self.busy = false;
        self.settle()
    }

    /// Asks for a frame as the program's threads do, and runs until it is at rest.
    pub fn wake(&mut self) -> &mut Self {
        self.shell.core.waker.wake();
        self.settle()
    }

    /// Runs one frame, whatever asks for another: for a look at what a person sees while the
    /// program's threads are at work. What they do since it began is seen in the next.
    pub fn once(&mut self) -> &mut Self {
        let was = self.counts().run;
        self.shell.core.waker.wake();
        while self.counts().run == was && self.step(FRAME) {}
        self
    }

    /// Lets time pass, running the frames that come due in it: a hint appears, a message goes.
    pub fn wait(&mut self, seconds: f64) -> &mut Self {
        let end = self.now() + seconds;
        while !self.busy && self.now() <= end && self.step(end - self.now()) {}
        self.shell.core.waker.set_now(end.max(self.now()));
        self
    }

    /// Waits until the program's own threads have brought it to where `done` says yes.
    ///
    /// # Panics
    /// When that never happens: `what` is what is said to hang.
    pub fn wait_for(&mut self, what: &str, done: impl Fn(&A) -> bool) -> &mut Self {
        let since = Instant::now();
        loop {
            self.settle();
            // What the threads did since the last frame is seen in the next, and not before. That
            // one is a little off when the last few had nothing new to show.
            if done(&self.shell.app) && self.due(FRAME).is_none() {
                return self;
            }
            let (rung, bell) = &*self.rung;
            let rung = rung.lock().unwrap_or_else(PoisonError::into_inner);
            let left = PATIENCE.saturating_sub(since.elapsed());
            assert!(!left.is_zero(), "{what} hangs");
            let (mut rung, _) = bell
                .wait_timeout_while(rung, left, |rung| !*rung)
                .unwrap_or_else(PoisonError::into_inner);
            *rung = false;
        }
    }

    fn now(&self) -> f64 {
        self.shell.core.waker.now()
    }

    /// When the loop is to be turned, when that is within this time.
    fn due(&self, within: f64) -> Option<f64> {
        let now = self.now();
        match self.shell.next() {
            Next::Now => Some(now),
            Next::At(at) => Some(at).filter(|at| *at <= now + within),
            Next::Never => None,
        }
    }

    /// Turns the loop once, when that is due within this time: a frame takes as long as on a
    /// display. Says whether it was.
    fn step(&mut self, within: f64) -> bool {
        let Some(at) = self.due(within) else {
            return false;
        };
        let took = if self.shell.is_ready() { FRAME } else { 0.0 };
        self.shell.core.waker.set_now(at.max(self.now() + took));
        self.shell.turn();
        true
    }

    /// One event, the frame it is seen in, and the frames that follow from it.
    fn send(&mut self, event: Event) {
        self.shell.send(event);
        self.settle();
    }

    // Finding things.

    /// Where the thing with this name is.
    pub fn find(&self, name: &str) -> Option<Rect> {
        self.all(name).into_iter().next()
    }

    /// There is something with this name.
    pub fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// Where the things with this name are: first what is in a list or a menu that is open, then
    /// what is in the window, and last what lies under something else. Of each, the ones it is the
    /// label of come before the ones that only hold it, and all of them from the top.
    pub fn all(&self, name: &str) -> Vec<Rect> {
        self.places(name, None)
            .into_iter()
            .map(|t| t.place)
            .collect()
    }

    fn places(&self, name: &str, role: Option<Role>) -> Vec<Found> {
        let nodes = &self.shell.screen.nodes;
        let wholes = wholes(nodes);
        let mut all: Vec<Found> = nodes
            .iter()
            .filter(|(_, n)| role.is_none_or(|r| n.role() == r) && names(n).any(|t| t == name))
            .filter_map(|(id, n)| {
                let place = place(n)?;
                let open = self.ctx().layer_id_at(place.center());
                let (rank, under) = match open.filter(|l| l.order != Order::Background) {
                    Some(open) if is_in(open, *id, &wholes) => (0, None),
                    Some(open) => (4, Some(open)),
                    None => (2, None),
                };
                Some(Found {
                    id: *id,
                    rank: rank + u8::from(n.label() != Some(name)),
                    place,
                    under,
                })
            })
            .collect();
        let key = |t: &Found| {
            (
                t.rank,
                t.place.min.y,
                t.place.min.x,
                t.place.size().length(),
            )
        };
        all.sort_by(|a, b| {
            key(a)
                .partial_cmp(&key(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        all.dedup_by(|a, b| (a.rank, a.place, a.under) == (b.rank, b.place, b.under));
        all
    }

    /// Everything that has a name, for a look at what a script can point at.
    pub fn names(&self) -> Vec<String> {
        self.names_of(|_| true)
    }

    /// What a thing reads besides its name: a line's value, how many a button counts.
    pub fn reads(&self, at: impl Into<At>) -> Option<&str> {
        let At::Named { name, role, which } = at.into() else {
            return None;
        };
        let found = self.places(&name, role).into_iter().nth(which)?;
        let nodes = &self.shell.screen.nodes;
        let (_, node) = nodes.iter().find(|(id, _)| *id == found.id)?;
        node.value()
    }

    /// The name of what has the keyboard.
    pub fn focused(&self) -> Option<&str> {
        let screen = &self.shell.screen;
        let is_it = |(id, _): &&(NodeId, Node)| Some(*id) == screen.focus;
        names(&screen.nodes.iter().find(is_it)?.1).next()
    }

    fn names_of(&self, which: impl Fn(NodeId) -> bool) -> Vec<String> {
        let nodes = self.shell.screen.nodes.iter();
        let mut all: Vec<String> = nodes
            .filter(|(id, n)| place(n).is_some() && which(*id))
            .flat_map(|(_, n)| names(n).map(str::to_owned).collect::<Vec<_>>())
            .collect();
        all.sort();
        all.dedup();
        all
    }

    fn point(&self, at: At) -> Pos2 {
        let (name, role, which) = match at {
            At::Point(p) => return p,
            At::Named { name, role, which } => (name, role, which),
        };
        let all = self.places(&name, role);
        let Some(found) = all.get(which) else {
            panic!(
                "{} things in view are called {name:?}, not {}. There are: {}",
                all.len(),
                which + 1,
                some(self.names(), &name)
            );
        };
        if let Some(open) = found.under {
            let wholes = wholes(&self.shell.screen.nodes);
            panic!(
                "{name:?} lies under something else that is open, with: {}",
                some(self.names_of(|id| is_in(open, id, &wholes)), &name)
            );
        }
        let shown = self.shown(found);
        assert!(
            shown.is_positive(),
            "{name:?} is out of sight at {:?}: it has to be scrolled to first",
            found.place
        );
        shown.center()
    }

    /// The part of `found` that is in the window and isn't cut off.
    fn shown(&self, found: &Found) -> Rect {
        let ctx = self.ctx();
        let part = ctx.viewport(|v| {
            let mut all = v.prev_pass.widgets.layers().flat_map(|(_, w)| w);
            let thing = all.find(|w| w.id.accesskit_id() == found.id);
            thing.map_or(Rect::EVERYTHING, |w| w.interact_rect)
        });
        found.place.intersect(part).intersect(ctx.content_rect())
    }

    // The pointer.

    /// Moves the pointer.
    ///
    /// # Panics
    /// When nothing has the name, or it is scrolled out of sight, or something else that is open
    /// lies over it, as no person could press it then. So does everything below that points at
    /// something.
    pub fn move_to(&mut self, at: impl Into<At>) -> &mut Self {
        self.pointer = self.point(at.into());
        self.send(Event::PointerMoved(self.pointer));
        self
    }

    /// Moves the pointer out of the window.
    pub fn leave(&mut self) -> &mut Self {
        self.send(Event::PointerGone);
        self
    }

    /// Presses a button of the mouse where the pointer is.
    pub fn press(&mut self, button: PointerButton) -> &mut Self {
        self.button(button, true)
    }

    /// Lets go of a button of the mouse.
    pub fn release(&mut self, button: PointerButton) -> &mut Self {
        self.button(button, false)
    }

    fn button(&mut self, button: PointerButton, pressed: bool) -> &mut Self {
        self.clicked = (self.pointer, self.now());
        self.send(Event::PointerButton {
            pos: self.pointer,
            button,
            pressed,
            modifiers: self.held,
        });
        self
    }

    /// Clicks: a click of its own, and never the second of two. It lets the time pass for that.
    pub fn click(&mut self, at: impl Into<At>) -> &mut Self {
        self.move_to(at);
        let (near, soon) = self.ctx().options(|o| {
            let o = &o.input_options;
            (o.max_click_dist, o.max_double_click_delay)
        });
        let (last, when) = self.clicked;
        if last.distance(self.pointer) < near {
            // Three clicks have twice the time of two.
            self.wait((when + 2.0 * soon - self.now()).max(0.0));
        }
        self.press(PointerButton::Primary)
            .release(PointerButton::Primary)
    }

    /// Clicks with the right button.
    pub fn right_click(&mut self, at: impl Into<At>) -> &mut Self {
        self.move_to(at)
            .press(PointerButton::Secondary)
            .release(PointerButton::Secondary)
    }

    /// Clicks twice.
    pub fn double_click(&mut self, at: impl Into<At>) -> &mut Self {
        self.click(at)
            .press(PointerButton::Primary)
            .release(PointerButton::Primary)
    }

    /// Presses at one place, goes to another and lets go there.
    pub fn drag(&mut self, from: impl Into<At>, to: impl Into<At>) -> &mut Self {
        self.move_to(from).press(PointerButton::Primary);
        let (from, to) = (self.pointer, self.point(to.into()));
        // A little way first: a drag is one from its first few points on.
        for part in [0.1, 0.5, 1.0] {
            self.move_to(from + (to - from) * part);
        }
        self.release(PointerButton::Primary)
    }

    /// Turns the wheel where the pointer is, by lines: up and to the left are more than nought.
    pub fn wheel(&mut self, lines: Vec2) -> &mut Self {
        self.send(Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: lines,
            phase: egui::TouchPhase::Move,
            modifiers: self.held,
        });
        self
    }

    // The keyboard.

    /// Holds these keys down, for the clicks and the keys to come. [`Modifiers::NONE`] lets go.
    pub fn hold(&mut self, keys: Modifiers) -> &mut Self {
        self.held = input::modifiers(
            keys.ctrl || (keys.command && !cfg!(target_os = "macos")),
            keys.shift,
            keys.alt,
            keys.mac_cmd || (keys.command && cfg!(target_os = "macos")),
        );
        self.send(Event::ModifiersChanged(self.held));
        self
    }

    /// Presses a key and lets it go.
    pub fn key(&mut self, key: Key) -> &mut Self {
        self.stroke(Some(key), None)
    }

    /// Presses a key while others are held: `key_with(Modifiers::COMMAND, Key::C)` copies.
    pub fn key_with(&mut self, keys: Modifiers, key: Key) -> &mut Self {
        let held = self.held;
        self.hold(held | keys);
        self.key(key);
        self.hold(held)
    }

    /// Types a text, key by key. A line's end is Enter, a tab is Tab.
    pub fn type_text(&mut self, text: &str) -> &mut Self {
        for c in text.chars() {
            match c {
                '\n' => self.key(Key::Enter),
                '\t' => self.key(Key::Tab),
                c => {
                    let text = c.to_string();
                    self.stroke(Key::from_name(&text), Some(&text))
                }
            };
        }
        self
    }

    /// Presses a key and keeps it down, or (`false`) lets it go.
    pub fn hold_key(&mut self, key: Key, down: bool) -> &mut Self {
        self.touch(Some(key), None, down)
    }

    fn stroke(&mut self, key: Option<Key>, text: Option<&str>) -> &mut Self {
        self.touch(key, text, true).touch(key, text, false)
    }

    fn touch(&mut self, key: Option<Key>, text: Option<&str>, down: bool) -> &mut Self {
        input::press(
            &Press {
                key,
                place: key,
                text,
                modifiers: self.held,
                down,
                repeat: false,
            },
            &self.shell.clipboard,
            &mut self.shell.core.input.events,
        );
        self.wake()
    }

    /// Puts a text on the clipboard and presses Ctrl+V. The clipboard is this window's own.
    pub fn paste(&mut self, text: &str) -> &mut Self {
        self.shell.clipboard.set(text.to_owned());
        self.key_with(Modifiers::COMMAND, Key::V)
    }

    /// What is on the clipboard, as it was copied.
    pub fn copied(&self) -> &str {
        match &self.shell.clipboard {
            Clipboard::Own(text) => text,
            Clipboard::System => "",
        }
    }

    // The window.

    /// The person was in another program's window and comes back to this one.
    pub fn come_back(&mut self) -> &mut Self {
        for on in [false, true] {
            self.shell.core.input.focused = on;
            self.send(Event::WindowFocused(on));
        }
        self
    }

    /// Chooses these in the next dialog for files or folders; without that, a person chooses
    /// nothing.
    pub fn choose(&mut self, paths: impl IntoIterator<Item = PathBuf>) -> &mut Self {
        self.shell.screen.chosen = paths.into_iter().collect();
        self
    }

    /// The dialogs for files and folders that were opened, in order.
    pub fn browsed(&self) -> &[Browse] {
        &self.shell.screen.browsed
    }

    /// Lets go of the file at `path` over the window.
    pub fn drop_file(&mut self, path: impl Into<PathBuf>) -> &mut Self {
        let file = Arc::new(Dropped(path.into()));
        self.shell.core.input.dropped_files.push(file);
        self.wake()
    }

    /// The window has another size in pixels, or is on a display of another scale. One of nought
    /// is put away on the task bar.
    pub fn resize(&mut self, size: [u32; 2], scale: f32) -> &mut Self {
        let paper = &mut self.shell.screen;
        if size != paper.size && !size.contains(&0) {
            (paper.texture, paper.view) = target(&self.shell.core.gpu, size);
        }
        (paper.size, paper.scale) = (size, scale);
        self.shell.resized();
        self.settle()
    }

    /// The graphics device is lost, and `next` is the one there is instead.
    pub fn lose_device(&mut self, next: &Gpu) -> &mut Self {
        let paper = &mut self.shell.screen;
        paper.lost = Some("this is a test".to_owned());
        paper.next = Some(next.clone());
        self.wake()
    }

    /// The person closes the window.
    pub fn close(&mut self) -> &mut Self {
        self.shell.close();
        self.settle()
    }

    /// What is on the screen now.
    ///
    /// # Errors
    /// When the graphics card doesn't give it back.
    pub fn picture(&self) -> Result<Picture, String> {
        Picture::of(&self.shell.core.gpu, &self.shell.screen.texture)
    }
}

impl Screen for Paper {
    fn size(&self) -> [u32; 2] {
        self.size
    }

    fn scale(&self) -> f32 {
        self.scale
    }

    fn ready(&mut self) -> bool {
        true
    }

    fn show(&mut self, paint: impl FnOnce(&wgpu::TextureView)) {
        paint(&self.view);
    }

    fn lost(&mut self) -> Option<String> {
        self.lost.take()
    }

    fn renew(&mut self, _: bool) -> Result<(Gpu, wgpu::TextureFormat), String> {
        let gpu = self.next.take().ok_or("a test gives one at a time")?;
        (self.texture, self.view) = target(&gpu, self.size);
        Ok((gpu, wgpu::TextureFormat::Rgba8Unorm))
    }

    fn heed(&mut self, output: &mut PlatformOutput, _: f32) {
        self.cursor = output.cursor_icon;
        if let Some(tree) = output.accesskit_update.take() {
            (self.nodes, self.focus) = (tree.nodes, Some(tree.focus));
        }
    }

    fn open(&mut self, link: &str) {
        self.links.push(link.to_owned());
    }

    fn browse(&mut self, what: Browse, answer: Answer) {
        self.browsed.push(what);
        answer(std::mem::take(&mut self.chosen));
    }

    fn command(&mut self, command: ViewportCommand, _: f32) {
        if let ViewportCommand::Title(title) = command {
            self.title = title;
        }
    }

    fn raise(&mut self) {}
}

fn target(gpu: &Gpu, [width, height]: [u32; 2]) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("window"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

/// What a thing is called.
fn names(n: &Node) -> impl Iterator<Item = &str> {
    [n.label(), n.value(), n.description(), n.placeholder()]
        .into_iter()
        .flatten()
        .filter(|name| !name.is_empty())
}

/// Some of these names, and those that have a word in common with `name` first.
fn some(mut all: Vec<String>, name: &str) -> String {
    const SOME: usize = 40;
    let name = name.to_lowercase();
    all.sort_by_cached_key(|other| {
        let other = other.to_lowercase();
        !name.split_whitespace().any(|word| other.contains(word))
    });
    let more = all.len().saturating_sub(SOME);
    all.truncate(SOME);
    let mut told = all.join(" | ");
    if more > 0 {
        told.push_str(&format!(" | and {more} more, which `names` tells"));
    }
    told
}

/// What each thing is a part of.
fn wholes(nodes: &[(NodeId, Node)]) -> HashMap<NodeId, NodeId> {
    nodes
        .iter()
        .flat_map(|(id, n)| n.children().iter().map(|c| (*c, *id)))
        .collect()
}

/// A thing is somewhere in what is drawn on this layer.
fn is_in(layer: LayerId, id: NodeId, wholes: &HashMap<NodeId, NodeId>) -> bool {
    let layer = layer.id.accesskit_id();
    std::iter::successors(Some(id), |i| wholes.get(i).copied()).any(|i| i == layer)
}

/// Where a thing is; nothing for one that isn't seen.
fn place(n: &Node) -> Option<Rect> {
    let b = n.bounds()?;
    #[allow(clippy::cast_possible_truncation)] // a place in the window
    let r = Rect::from_min_max(
        pos2(b.x0 as f32, b.y0 as f32),
        pos2(b.x1 as f32, b.y1 as f32),
    );
    (r.width() > 0.0 && r.height() > 0.0).then_some(r)
}

/// A picture: four bytes to a pixel, red, green, blue and how solid it is, row by row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Its width and height.
    pub size: [u32; 2],
    /// Its pixels.
    pub pixels: Vec<u8>,
}

impl Picture {
    /// Reads a texture of four bytes to a pixel back from the card.
    ///
    /// # Errors
    /// When the card doesn't give it back.
    pub fn of(gpu: &Gpu, texture: &wgpu::Texture) -> Result<Picture, String> {
        let size = [texture.width(), texture.height()];
        // Rows lie at multiples of 256 bytes.
        let row = (4 * size[0]).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("picture"),
            size: u64::from(row) * u64::from(size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        gpu.queue.submit([encoder.finish()]);
        let (tell, told) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tell.send(r);
        });
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        told.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let view = buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())?;
        let wide = (4 * size[0]) as usize;
        let pixels = view
            .chunks(row as usize)
            .flat_map(|r| &r[..wide])
            .copied()
            .collect();
        Ok(Picture { size, pixels })
    }

    /// Reads a PNG file, eight bits or fewer to a color.
    ///
    /// # Errors
    /// When it isn't one.
    pub fn read(file: &[u8]) -> Result<Picture, String> {
        let wrong = |e: png::DecodingError| e.to_string();
        let mut decoder = png::Decoder::new(std::io::Cursor::new(file));
        decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(wrong)?;
        let mut pixels = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut pixels).map_err(wrong)?;
        pixels.truncate(info.buffer_size());
        if info.color_type == png::ColorType::GrayscaleAlpha {
            let gray = pixels.chunks(2).flat_map(|p| [p[0], p[0], p[0], p[1]]);
            pixels = gray.collect();
        }
        Ok(Picture {
            size: [info.width, info.height],
            pixels,
        })
    }

    /// The color of a pixel.
    #[must_use]
    pub fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = 4 * (y * self.size[0] + x) as usize;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }

    /// Writes it as a PNG file, and the folder it goes in when there is none.
    ///
    /// # Errors
    /// When it can't be written.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), String> {
        let path = path.as_ref();
        let wrong = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| wrong(&e))?;
        }
        let file = std::fs::File::create(path).map_err(|e| wrong(&e))?;
        let mut encoder =
            png::Encoder::new(std::io::BufWriter::new(file), self.size[0], self.size[1]);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| wrong(&e))?;
        writer
            .write_image_data(&self.pixels)
            .map_err(|e| wrong(&e))?;
        writer.finish().map_err(|e| wrong(&e))
    }
}
