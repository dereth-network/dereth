//! The loop of a window: when a frame is run, when it is painted, and when nothing is done.
//!
//! A window sleeps until a frame is due: something came in, a thread of the program rang, or egui
//! asked for one. Then the display is waited for first and the frame is run after, so that it
//! knows of everything the person did meanwhile and the pointer isn't a frame behind. A frame that
//! looks like the last isn't painted.
//!
//! What a window is shown on is a [`Screen`]: the real one, or a picture for tests, which go
//! through the same loop.

use egui::{Event, OutputCommand, PlatformOutput, ViewportCommand};

use crate::app::App;
use crate::browse::{self, Answer, Browse};
use crate::clipboard::Clipboard;
use crate::core::{Asks, Core};
use crate::gpu::Gpu;

/// How long a frame is seen on most displays, in seconds.
pub(crate) const FRAME: f64 = 1.0 / 60.0;
/// How many frames may follow each other without a pause when they show nothing new. Egui wants
/// two of them after everything a person does; what goes on for longer keeps a display's pace.
const QUIET: u32 = 3;
/// How long a display that takes no frame is left alone, in seconds.
const PAUSE: f64 = 0.25;
/// How many devices may be lost within a [`SPELL`] before it is said that something is wrong.
const LOSSES: usize = 3;
/// In seconds.
const SPELL: f64 = 60.0;
/// How often another device is looked for, a second apart: a driver that is just being replaced
/// has none for a while.
const TRIES: u32 = 15;

/// What a window is shown on: a display, or a picture that is looked at later.
pub(crate) trait Screen {
    /// Its size in pixels; nought when nothing of it is seen.
    fn size(&self) -> [u32; 2];
    /// How many pixels the system makes of a point there.
    fn scale(&self) -> f32;
    /// Waits until the last frame was shown and gets the texture for the next. Says whether there
    /// is one.
    fn ready(&mut self) -> bool;
    /// Has the texture painted and shows it.
    fn show(&mut self, paint: impl FnOnce(&wgpu::TextureView));
    /// Why the device is gone, once, when it is.
    fn lost(&mut self) -> Option<String>;
    /// Goes on with another device. The last time this is tried, one that is imitated by the
    /// processor will do.
    fn renew(&mut self, last: bool) -> Result<(Gpu, wgpu::TextureFormat), String>;
    /// Gives the pointer its shape and tells the system where a text is typed.
    fn heed(&mut self, output: &mut PlatformOutput, zoom: f32);
    /// Opens a link.
    fn open(&mut self, link: &str);
    /// Has the person choose files or a folder.
    fn browse(&mut self, what: Browse, answer: Answer);
    /// Changes the window: its title, its size and the like.
    fn command(&mut self, command: ViewportCommand, zoom: f32);
    /// Brings the window before the person: it has a question.
    fn raise(&mut self);
}

/// When the loop is to turn again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Next {
    Now,
    /// At this time by the window's clock, unless something comes in before.
    At(f64),
    /// When something comes in.
    Never,
}

/// A program, its frames, and what they are shown on.
pub(crate) struct Shell<A, S> {
    pub core: Core,
    pub app: A,
    pub screen: S,
    pub clipboard: Clipboard,
    /// How the window ended, when it has.
    pub over: Option<Result<(), String>>,
    /// The size it was last seen in.
    size: [u32; 2],
    /// The display takes a frame.
    ready: bool,
    /// Frames in a row that showed nothing new.
    quiet: u32,
    /// Nothing is done before this time.
    rest: f64,
    /// When devices were lost.
    losses: Vec<f64>,
    /// The device is gone: why, and how often another was looked for.
    gone: Option<(String, u32)>,
    /// The program wants the window closed as a person would close it.
    closes: bool,
}

impl<A: App, S: Screen> Shell<A, S> {
    pub fn new(core: Core, app: A, screen: S, clipboard: Clipboard) -> Self {
        Self {
            size: screen.size(),
            core,
            app,
            screen,
            clipboard,
            over: None,
            ready: false,
            quiet: 0,
            rest: 0.0,
            losses: Vec::new(),
            gone: None,
            closes: false,
        }
    }

    /// When there is something to do. A window that isn't seen has nothing to do.
    pub fn next(&self) -> Next {
        let seen = !self.screen.size().contains(&0);
        let due = self
            .core
            .waker
            .due()
            .filter(|_| seen && self.over.is_none());
        match due.map(|due| due.max(self.rest)) {
            None => Next::Never,
            Some(at) if at <= self.core.waker.now() => Next::Now,
            Some(at) => Next::At(at),
        }
    }

    /// Does the next thing: waits for the display, or runs a frame when that was done. What came
    /// in during the wait is to be handed in before the next turn.
    pub fn turn(&mut self) {
        if let Some(why) = self.screen.lost() {
            self.lose(why);
        }
        if self.over.is_some() {
            return;
        }
        if self.gone.is_some() {
            self.renew();
        } else if self.ready {
            self.frame();
            if std::mem::take(&mut self.closes) {
                self.close();
            }
        } else {
            self.ready = self.screen.ready();
            if !self.ready {
                self.rest = self.core.waker.now() + PAUSE;
            }
        }
    }

    /// The next turn runs a frame: the display was waited for.
    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// Something for the interface.
    pub fn send(&mut self, event: Event) {
        self.core.input.events.push(event);
        self.core.waker.wake();
    }

    /// The window has another size, or is seen again. It is painted at once: until then the
    /// system shows the last picture stretched.
    pub fn resized(&mut self) {
        self.ready = false;
        self.core.repaint();
        if self.gone.is_none() {
            self.rest = 0.0;
        }
        for _ in 0..2 {
            if self.next() == Next::Now {
                self.turn();
            }
        }
    }

    /// The person closes the window. What they did before that is told first, and what they are
    /// typing is taken, as it is when they go to another field; then the program is asked.
    pub fn close(&mut self) {
        // A frame is told of one thing at least, and what a key leads to may take another.
        for _ in 0..2 * self.core.input.events.len() {
            if !self.core.input.events.is_empty() || self.core.ctx.has_requested_repaint() {
                self.frame();
            }
        }
        self.core.let_go();
        for _ in 0..2 {
            self.frame();
        }
        self.closes = false;
        if self.over.is_some() {
            return;
        }
        if self.app.closing() {
            self.over = Some(Ok(()));
        } else {
            self.screen.raise();
            self.core.waker.wake();
        }
    }

    fn frame(&mut self) {
        let size = self.screen.size();
        if !size.contains(&0) {
            self.size = size;
        }
        let asks = self.core.run(&mut self.app, self.size, self.screen.scale());
        if !self.core.is_new() {
            self.quiet += 1;
            if self.quiet >= QUIET {
                self.rest = self.core.waker.now() + FRAME;
            }
        } else if self.ready {
            let core = &mut self.core;
            self.screen.show(|view| core.paint(view));
            self.ready = false;
            self.quiet = 0;
        }
        self.answer(asks);
    }

    /// Does what a frame asks of its window.
    fn answer(&mut self, mut asks: Asks) {
        let zoom = self.core.ctx.zoom_factor();
        self.screen.heed(&mut asks.platform, zoom);
        for command in asks.platform.commands {
            match command {
                OutputCommand::CopyText(text) => self.clipboard.set(text),
                OutputCommand::OpenUrl(link) => self.screen.open(&link.url),
                OutputCommand::CopyImage(_) => {
                    tracing::warn!("a picture was to be copied, which this window can't");
                }
            }
        }
        for command in asks.commands {
            match command {
                ViewportCommand::Close => self.closes = true,
                ViewportCommand::RequestCopy => self.send(Event::Copy),
                ViewportCommand::RequestCut => self.send(Event::Cut),
                ViewportCommand::RequestPaste => {
                    if let Some(text) = self.clipboard.get() {
                        self.send(Event::Paste(text));
                    }
                }
                other => self.screen.command(other, zoom),
            }
        }
        if let Some((what, answer)) = browse::asked(&self.core.ctx) {
            self.screen.browse(what, answer);
        }
        if asks.close {
            self.over = Some(Ok(()));
        }
    }

    fn lose(&mut self, why: String) {
        tracing::warn!(why, "the graphics device is lost");
        let now = self.core.waker.now();
        self.losses.retain(|t| now - t < SPELL);
        self.losses.push(now);
        if self.losses.len() > LOSSES {
            self.over = Some(Err(format!(
                "The graphics card stopped working {} times in a minute. Last error: {why}",
                self.losses.len()
            )));
        }
        self.ready = false;
        self.gone = Some((why, 0));
    }

    fn renew(&mut self) {
        let Some((why, tries)) = &mut self.gone else {
            return;
        };
        *tries += 1;
        let last = *tries == TRIES;
        match self.screen.renew(last) {
            Ok((gpu, format)) => {
                self.gone = None;
                self.core.renew(&gpu, format, &mut self.app);
            }
            Err(e) if last => {
                self.over = Some(Err(format!(
                    "The graphics card stopped working ({why}). {e}"
                )));
            }
            Err(_) => self.rest = self.core.waker.now() + 1.0,
        }
    }
}
