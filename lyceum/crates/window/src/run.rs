//! The window on the person's desktop.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use egui::{
    CursorIcon, Event, PlatformOutput, Rect, SystemTheme, UserAttentionType, Vec2, ViewportCommand,
    ViewportId,
};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, Size};
use winit::event::{DeviceEvent, DeviceId, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, DeviceEvents, EventLoop, EventLoopProxy};
use winit::window::{
    CursorGrabMode, Fullscreen, Icon, ResizeDirection, Theme, UserAttentionType as Attention,
    Window, WindowId,
};

use crate::app::{App, Setup};
use crate::browse::{self, Answer, Browse};
use crate::clipboard::Clipboard;
use crate::core::Core;
use crate::gpu::{Gpu, Needs, OnLost};
use crate::hands::{shade, Hands};
use crate::lent::Lent;
use crate::offscreen::Picture;
use crate::place::{Area, Place};
use crate::shell::{Next, Screen, Shell};
use crate::waker::{Clock, Waker};

/// What a window is opened with.
#[derive(Clone, Debug)]
pub struct Options {
    /// Its title, until the program gives it another with [`egui::ViewportCommand::Title`].
    pub title: String,
    /// Its picture beside the title and on the task bar; [`Picture::read`] takes it from a PNG
    /// file.
    pub icon: Option<Picture>,
    /// Its size in points when it was never open before.
    pub size: [f32; 2],
    /// The smallest it gets, in points.
    pub least: [f32; 2],
    /// It isn't shown before the program asks for it with [`egui::ViewportCommand::Visible`]: one
    /// may have nothing to show yet. It is run meanwhile as if it were.
    pub hidden: bool,
    /// The folder where its place, its size and its zoom are kept between starts, as
    /// `window.json`. Without one every start is the first.
    pub folder: Option<PathBuf>,
    /// What the program's own drawing needs of the device.
    pub needs: Needs,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            title: String::new(),
            icon: None,
            size: [1440.0, 900.0],
            least: [640.0, 400.0],
            hidden: false,
            folder: None,
            needs: Needs::default(),
        }
    }
}

/// Opens a program's window and runs it until it is closed. Called once, on the main thread.
///
/// The loop sleeps. A frame is run for what the person does, for [`Waker::wake`], and when egui
/// was asked for one; it is painted when it looks different from the last, at the pace of the
/// display. A window that is put away on the task bar runs none until it is seen again.
///
/// Letters that the program's typefaces don't have, of Japanese or Korean say, are drawn with the
/// system's.
///
/// # Errors
/// When the program can't be made, when nothing here can show a window, or when the graphics card
/// is lost and there is no other.
pub fn run<A: App>(
    options: Options,
    make: impl FnOnce(&mut Setup<'_>) -> Result<A, String>,
) -> Result<(), String> {
    let events = EventLoop::new().map_err(|e| format!("Couldn't open a window: {e}"))?;
    events.set_control_flow(ControlFlow::Wait);
    let mut main = Main {
        proxy: events.create_proxy(),
        place: Place::first(options.size),
        kept: None,
        options,
        make: Some(make),
        shell: None,
        hands: Hands::default(),
        asked: false,
        moved: false,
        listens: None,
        result: Ok(()),
    };
    events.run_app(&mut main).map_err(|e| e.to_string())?;
    match main.shell.and_then(|s| s.over) {
        Some(Err(why)) => Err(why),
        _ => main.result,
    }
}

/// The program and its window, as the system's events come in.
struct Main<A, M> {
    options: Options,
    make: Option<M>,
    proxy: EventLoopProxy<()>,
    shell: Option<Shell<A, Display>>,
    hands: Hands,
    /// The system was asked to have the window drawn.
    asked: bool,
    /// The window was moved, or has another size.
    moved: bool,
    /// The system was told whether to pass on the mouse's own steps.
    listens: Option<bool>,
    place: Place,
    /// The place that was kept last.
    kept: Option<Place>,
    /// What went wrong before there was a window.
    result: Result<(), String>,
}

impl<A, M> Main<A, M>
where
    A: App,
    M: FnOnce(&mut Setup<'_>) -> Result<A, String>,
{
    fn open(&mut self, events: &ActiveEventLoop) -> Result<(), String> {
        let Some(make) = self.make.take() else {
            return Ok(());
        };
        let options = &self.options;
        self.kept = options.folder.as_deref().and_then(Place::read);
        self.place = self.kept.unwrap_or(self.place).on(&areas(events));
        let icon = options.icon.as_ref().and_then(|p| {
            let [width, height] = p.size;
            Icon::from_rgba(p.pixels.clone(), width, height).ok()
        });
        let [width, height] = self.place.size;
        let mut attributes = Window::default_attributes()
            .with_title(&options.title)
            .with_window_icon(icon)
            .with_inner_size(LogicalSize::new(width, height))
            .with_min_inner_size(size(options.least.into(), 1.0))
            // Not before there is something to see.
            .with_visible(false);
        if let Some([x, y]) = self.place.corner {
            attributes = attributes.with_position(PhysicalPosition::new(x, y));
        }
        let window = events
            .create_window(attributes)
            .map_err(|e| format!("Couldn't open a window: {e}"))?;

        let proxy = self.proxy.clone();
        let main = std::thread::current().id();
        let waker = Waker::new(Clock::Real(Instant::now()), move || {
            // This thread looks for itself what is due, after everything that happens.
            if std::thread::current().id() != main {
                let _ = proxy.send_event(());
            }
        });
        let display = Display::new(Arc::new(window), options.needs.clone(), &waker)?;
        let window = display.window.clone();
        let mut core = Core::new(&display.gpu, display.format, waker);
        // Not by `set_zoom_factor`, which holds from the second frame on.
        core.ctx.options_mut(|o| o.zoom_factor = self.place.zoom);
        core.input.system_theme = window.theme().map(shade);
        core.lent = Some(Lent::by_the_system());
        // It says so when it gets the keyboard.
        core.input.focused = false;
        let app = core.make(make)?;
        let mut shell = Shell::new(core, app, display, Clipboard::System);
        shell.screen.full = self.place.full;
        shell.resized();
        if !self.options.hidden {
            shell.screen.appear(true);
        }
        self.shell = Some(shell);
        Ok(())
    }

    /// After everything that happens: asks for the frame that is due, or sets the time of the
    /// next.
    fn follow(&mut self, events: &ActiveEventLoop) {
        let Some(shell) = &self.shell else { return };
        if shell.over.is_some() {
            events.exit();
            return;
        }
        // The mouse's own steps come wherever it is, and would wake the loop for nothing.
        let holds = shell.screen.holds;
        if self.listens.replace(holds) != Some(holds) {
            events.listen_device_events(if holds {
                DeviceEvents::WhenFocused
            } else {
                DeviceEvents::Never
            });
        }
        // The system forgets what it was asked before the window was hidden.
        self.asked &= shell.screen.shown;
        events.set_control_flow(match shell.next() {
            Next::Now if !shell.screen.shown => ControlFlow::Poll,
            Next::Now => {
                // The system draws a window after it has handed out what the person did.
                if !std::mem::replace(&mut self.asked, true) {
                    shell.screen.window.request_redraw();
                }
                ControlFlow::Wait
            }
            Next::At(at) => match shell.core.waker.moment(at) {
                Some(at) => ControlFlow::WaitUntil(at),
                None => ControlFlow::Wait,
            },
            Next::Never => ControlFlow::Wait,
        });
    }

    /// Looks where the window is now. One that fills its display keeps the place it had before,
    /// and one that is put away says nothing of either.
    fn look(&mut self) {
        let Some(shell) = &self.shell else { return };
        let window = &shell.screen.window;
        self.place.zoom = shell.core.ctx.zoom_factor();
        if window.is_minimized() == Some(true) || window.fullscreen().is_some() {
            return;
        }
        self.place.full = window.is_maximized() || shell.screen.full;
        if window.is_maximized() {
            return;
        }
        self.place.corner = window.outer_position().ok().map(|p| [p.x, p.y]);
        let size = window.inner_size().to_logical(window.scale_factor());
        self.place.size = [size.width, size.height];
    }

    fn keep(&mut self) {
        self.look();
        let Some(folder) = &self.options.folder else {
            return;
        };
        if self.kept != Some(self.place) {
            match self.place.write(folder) {
                Ok(()) => self.kept = Some(self.place),
                Err(e) => tracing::warn!(e, "the window's place couldn't be kept"),
            }
        }
    }
}

impl<A, M> ApplicationHandler for Main<A, M>
where
    A: App,
    M: FnOnce(&mut Setup<'_>) -> Result<A, String>,
{
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if let Err(e) = self.open(events) {
            self.result = Err(e);
            events.exit();
        }
        self.follow(events);
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(shell) = &mut self.shell else { return };
        match &event {
            WindowEvent::RedrawRequested => {
                if !std::mem::take(&mut self.asked) {
                    // The system wants it: what was there is gone.
                    shell.core.repaint();
                }
                if shell.next() == Next::Now {
                    shell.turn();
                }
            }
            WindowEvent::Resized(size) => {
                // A window that wasn't seen may never have been drawn as it was asked to be.
                (self.asked, self.moved) = (false, true);
                if shell.screen.resize((*size).into()) {
                    let window = &shell.screen.window;
                    let info = shell.core.input.viewports.entry(ViewportId::ROOT);
                    let info = info.or_default();
                    info.maximized = Some(window.is_maximized());
                    info.fullscreen = Some(window.fullscreen().is_some());
                    shell.resized();
                }
            }
            WindowEvent::Moved(_) => self.moved = true,
            WindowEvent::ScaleFactorChanged { .. } => shell.core.repaint(),
            WindowEvent::Occluded(covered) => {
                self.asked = false;
                if !covered {
                    shell.core.repaint();
                }
            }
            WindowEvent::CloseRequested => shell.close(),
            event => {
                let scale = shell.core.scale(shell.screen.scale());
                let input = &mut shell.core.input;
                if self.hands.take(event, scale, &shell.clipboard, input) {
                    shell.core.waker.wake();
                }
                if let WindowEvent::Focused(on) = event {
                    self.asked = false;
                    if !on {
                        self.keep();
                    }
                }
            }
        }
        self.follow(events);
    }

    /// The mouse's own steps, which matter only while the pointer is held: a person looks around
    /// with it.
    fn device_event(&mut self, events: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        let Some(shell) = &mut self.shell else { return };
        if let (true, DeviceEvent::MouseMotion { delta: (x, y) }) = (shell.screen.holds, event) {
            #[allow(clippy::cast_possible_truncation)] // a mouse's few steps
            shell.send(Event::MouseMoved(Vec2::new(x as f32, y as f32)));
            self.follow(events);
        }
    }

    /// A thread of the program rang.
    fn user_event(&mut self, events: &ActiveEventLoop, (): ()) {
        self.follow(events);
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        // Not while it is being moved: what the window says of itself is true only afterwards.
        if std::mem::take(&mut self.moved) {
            self.look();
        }
        // The system never has a hidden window drawn: its frame is run here, after everything else.
        if let Some(shell) = &mut self.shell {
            if !shell.screen.shown && shell.next() == Next::Now {
                shell.turn();
            }
        }
        self.follow(events);
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.keep();
        // Nobody handles what the system sends it from here on: it would stand there frozen.
        if let Some(shell) = &self.shell {
            shell.screen.window.set_visible(false);
        }
    }
}

/// The system's displays, its first one first.
fn areas(events: &ActiveEventLoop) -> Vec<Area> {
    let first = events.primary_monitor();
    let others = events
        .available_monitors()
        .filter(|m| Some(m) != first.as_ref());
    first
        .iter()
        .cloned()
        .chain(others)
        .map(|m| Area {
            corner: m.position().into(),
            size: m.size().into(),
            scale: m.scale_factor(),
        })
        .collect()
}

/// A window on a display, and the graphics device it is painted with.
struct Display {
    window: Arc<Window>,
    /// The window isn't hidden.
    shown: bool,
    /// It is to fill its display as soon as it is shown.
    full: bool,
    needs: Needs,
    on_lost: OnLost,
    /// Why the device was lost, until somebody asks.
    lost: Arc<Mutex<Option<String>>>,
    gpu: Gpu,
    /// What the display takes its pictures from: none while the device is gone.
    surface: Option<wgpu::Surface<'static>>,
    config: wgpu::SurfaceConfiguration,
    /// The format the pictures are painted in.
    format: wgpu::TextureFormat,
    /// The window's size, which is nought while it is put away.
    size: [u32; 2],
    /// The next picture. There is one at a time.
    held: Option<wgpu::SurfaceTexture>,
    /// The surface no longer fits the display and is to be made anew after this picture.
    stale: bool,
    cursor: CursorIcon,
    /// Where a text is typed, in the system's points.
    typing: Option<Rect>,
    /// The pointer is held, and the mouse's own steps go to the program.
    holds: bool,
}

/// A device for a window, its surface, and how that is set up.
type Opened = (
    Gpu,
    wgpu::Surface<'static>,
    wgpu::SurfaceConfiguration,
    wgpu::TextureFormat,
);

/// Finds a device for a window. One that is imitated by the processor is taken when it will do.
fn device(
    window: &Arc<Window>,
    needs: &Needs,
    on_lost: &OnLost,
    imitated: bool,
) -> Result<Opened, String> {
    let (gpu, surface) = Gpu::for_window(needs, on_lost, imitated, |instance| {
        instance
            .create_surface(window.clone())
            .map_err(|e| e.to_string())
    })?;
    let size = window.inner_size();
    let mut config = surface
        .get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
        .ok_or("The graphics card can't show anything on this display.")?;
    // The interface's colors are written as they are: no `Srgb`, where there is a choice.
    let plain = [
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Rgba8Unorm,
    ];
    let offered = surface.get_capabilities(&gpu.adapter).formats;
    if let Some(format) = plain.into_iter().find(|f| offered.contains(f)) {
        config.format = format;
    }
    let format = config.format.remove_srgb_suffix();
    if format != config.format {
        config.view_formats = vec![format];
    }
    // At the pace of the display, and one picture ahead of it at most: each more is a frame that
    // the pointer lags.
    config.present_mode = wgpu::PresentMode::Fifo;
    config.desired_maximum_frame_latency = 1;
    surface.configure(&gpu.device, &config);
    Ok((gpu, surface, config, format))
}

impl Display {
    fn new(window: Arc<Window>, needs: Needs, waker: &Waker) -> Result<Self, String> {
        let lost = Arc::new(Mutex::new(None));
        let (note, bell) = (lost.clone(), waker.clone());
        let on_lost: OnLost = Arc::new(move |why| {
            *note.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
            bell.wake();
        });
        let (gpu, surface, config, format) = device(&window, &needs, &on_lost, false)
            .or_else(|_| device(&window, &needs, &on_lost, true))?;
        Ok(Self {
            size: window.inner_size().into(),
            window,
            shown: false,
            full: false,
            needs,
            on_lost,
            lost,
            gpu,
            surface: Some(surface),
            config,
            format,
            held: None,
            stale: false,
            cursor: CursorIcon::Default,
            typing: None,
            holds: false,
        })
    }

    /// Takes the window's new size. Says whether it is another.
    fn resize(&mut self, size: [u32; 2]) -> bool {
        if size == self.size {
            return false;
        }
        self.size = size;
        if !size.contains(&0) && size != [self.config.width, self.config.height] {
            [self.config.width, self.config.height] = size;
            self.configure();
        }
        true
    }

    fn configure(&mut self) {
        // The picture held is of the size there was.
        self.held = None;
        self.stale = false;
        if let Some(surface) = &self.surface {
            surface.configure(&self.gpu.device, &self.config);
        }
    }

    /// Shows the window, or hides it.
    fn appear(&mut self, yes: bool) {
        self.shown = yes;
        self.window.set_visible(yes);
        if yes && std::mem::take(&mut self.full) {
            // Only now: this shows a window that is hidden, for a moment and empty.
            self.window.set_maximized(true);
        }
    }

    /// Holds the pointer where it is, or lets it go.
    fn hold(&mut self, grab: egui::viewport::CursorGrab) {
        use egui::viewport::CursorGrab;
        let modes: &[CursorGrabMode] = match grab {
            CursorGrab::None => &[CursorGrabMode::None],
            CursorGrab::Confined => &[CursorGrabMode::Confined, CursorGrabMode::Locked],
            CursorGrab::Locked => &[CursorGrabMode::Locked, CursorGrabMode::Confined],
        };
        self.holds = grab != CursorGrab::None;
        if !modes
            .iter()
            .any(|m| self.window.set_cursor_grab(*m).is_ok())
        {
            tracing::warn!(?grab, "the pointer can't be held here");
        }
    }
}

impl Screen for Display {
    fn size(&self) -> [u32; 2] {
        self.size
    }

    fn scale(&self) -> f32 {
        #[allow(clippy::cast_possible_truncation)] // a display's scale
        let scale = self.window.scale_factor() as f32;
        scale
    }

    fn ready(&mut self) -> bool {
        use wgpu::CurrentSurfaceTexture::{Lost, Outdated, Suboptimal, Success};
        // Once more after the surface was made anew.
        for _ in 0..2 {
            if self.held.is_some() {
                return true;
            }
            let Some(surface) = &self.surface else {
                return false;
            };
            match surface.get_current_texture() {
                Success(texture) => self.held = Some(texture),
                Suboptimal(texture) => {
                    self.stale = true;
                    self.held = Some(texture);
                }
                Outdated => self.configure(),
                Lost => {
                    (self.on_lost)("the connection to the window was lost".to_owned());
                    return false;
                }
                _ => return false,
            }
        }
        self.held.is_some()
    }

    fn show(&mut self, paint: impl FnOnce(&wgpu::TextureView)) {
        let Some(texture) = self.held.take() else {
            return;
        };
        paint(&texture.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.format),
            ..Default::default()
        }));
        self.window.pre_present_notify();
        self.gpu.queue.present(texture);
        if self.stale {
            self.configure();
        }
    }

    fn lost(&mut self) -> Option<String> {
        // One that was destroyed says so when it is asked, and only then.
        let _ = self.gpu.device.poll(wgpu::PollType::Poll);
        self.lost
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    fn renew(&mut self, last: bool) -> Result<(Gpu, wgpu::TextureFormat), String> {
        // A window has one surface at a time.
        self.held = None;
        self.surface = None;
        let (gpu, surface, config, format) =
            device(&self.window, &self.needs, &self.on_lost, last)?;
        self.gpu = gpu.clone();
        self.surface = Some(surface);
        (self.config, self.format) = (config, format);
        Ok((gpu, format))
    }

    fn heed(&mut self, output: &mut PlatformOutput, zoom: f32) {
        if output.cursor_icon != self.cursor {
            match shape(output.cursor_icon) {
                Some(shape) => {
                    self.window.set_cursor(shape);
                    if self.cursor == CursorIcon::None {
                        self.window.set_cursor_visible(true);
                    }
                }
                None => self.window.set_cursor_visible(false),
            }
            self.cursor = output.cursor_icon;
        }
        let typing = output.ime.map(|ime| ime.cursor_rect * zoom);
        if typing.is_some() != self.typing.is_some() {
            self.window.set_ime_allowed(typing.is_some());
        } else if output.ime.is_some_and(|i| i.should_interrupt_composition) {
            self.window.set_ime_allowed(false);
            self.window.set_ime_allowed(true);
        }
        if let Some(place) = typing.filter(|_| typing != self.typing) {
            self.window.set_ime_cursor_area(
                LogicalPosition::new(place.min.x, place.min.y),
                LogicalSize::new(place.width(), place.height()),
            );
        }
        self.typing = typing;
    }

    fn open(&mut self, link: &str) {
        if !leads_out(link) {
            tracing::warn!(link, "not a link to a page or an address: it isn't opened");
        } else if let Err(e) = open::that_detached(link) {
            tracing::warn!(link, %e, "the link couldn't be opened");
        }
    }

    fn browse(&mut self, what: Browse, answer: Answer) {
        browse::open(&self.window, what, answer);
    }

    fn command(&mut self, command: ViewportCommand, zoom: f32) {
        let window = &self.window;
        match command {
            ViewportCommand::Title(title) => window.set_title(&title),
            ViewportCommand::InnerSize(v) => {
                let _ = window.request_inner_size(size(v, zoom));
            }
            ViewportCommand::MinInnerSize(v) => window.set_min_inner_size(Some(size(v, zoom))),
            ViewportCommand::MaxInnerSize(v) => window.set_max_inner_size(Some(size(v, zoom))),
            ViewportCommand::OuterPosition(p) => {
                window.set_outer_position(LogicalPosition::new(p.x * zoom, p.y * zoom));
            }
            ViewportCommand::Minimized(yes) => window.set_minimized(yes),
            ViewportCommand::Maximized(yes) => window.set_maximized(yes),
            ViewportCommand::Fullscreen(yes) => {
                window.set_fullscreen(yes.then_some(Fullscreen::Borderless(None)));
            }
            ViewportCommand::Visible(yes) => self.appear(yes),
            ViewportCommand::Resizable(yes) => window.set_resizable(yes),
            ViewportCommand::Decorations(yes) => window.set_decorations(yes),
            ViewportCommand::Focus => window.focus_window(),
            ViewportCommand::RequestUserAttention(kind) => {
                window.request_user_attention(match kind {
                    UserAttentionType::Critical => Some(Attention::Critical),
                    UserAttentionType::Informational => Some(Attention::Informational),
                    UserAttentionType::Reset => None,
                });
            }
            ViewportCommand::SetTheme(theme) => window.set_theme(match theme {
                SystemTheme::SystemDefault => None,
                SystemTheme::Light => Some(Theme::Light),
                SystemTheme::Dark => Some(Theme::Dark),
            }),
            ViewportCommand::StartDrag => {
                let _ = window.drag_window();
            }
            ViewportCommand::BeginResize(way) => {
                let _ = window.drag_resize_window(side(way));
            }
            ViewportCommand::CursorVisible(yes) => window.set_cursor_visible(yes),
            ViewportCommand::CursorPosition(p) => {
                let _ = window.set_cursor_position(LogicalPosition::new(p.x * zoom, p.y * zoom));
            }
            ViewportCommand::CursorGrab(grab) => self.hold(grab),
            other => tracing::debug!(?other, "not something this window does"),
        }
    }

    fn raise(&mut self) {
        if !self.shown {
            return;
        }
        if self.window.is_minimized() == Some(true) {
            self.window.set_minimized(false);
        }
        self.window.focus_window();
    }
}

/// A size in points, for the system.
fn size(points: Vec2, zoom: f32) -> Size {
    LogicalSize::new(points.x * zoom, points.y * zoom).into()
}

/// A link that a browser or a mail program opens. Anything else could start a program on the
/// person's machine, and a link may stand in a text somebody else wrote.
fn leads_out(link: &str) -> bool {
    ["https://", "http://", "mailto:"].iter().any(|start| {
        link.get(..start.len())
            .is_some_and(|l| l.eq_ignore_ascii_case(start))
    })
}

fn side(way: egui::viewport::ResizeDirection) -> ResizeDirection {
    use egui::viewport::ResizeDirection as Way;
    match way {
        Way::North => ResizeDirection::North,
        Way::South => ResizeDirection::South,
        Way::East => ResizeDirection::East,
        Way::West => ResizeDirection::West,
        Way::NorthEast => ResizeDirection::NorthEast,
        Way::SouthEast => ResizeDirection::SouthEast,
        Way::NorthWest => ResizeDirection::NorthWest,
        Way::SouthWest => ResizeDirection::SouthWest,
    }
}

/// The system's name for a shape of the pointer; nothing for the one that isn't seen.
fn shape(icon: CursorIcon) -> Option<winit::window::CursorIcon> {
    use winit::window::CursorIcon as Shape;
    Some(match icon {
        CursorIcon::None => return None,
        CursorIcon::Default => Shape::Default,
        CursorIcon::ContextMenu => Shape::ContextMenu,
        CursorIcon::Help => Shape::Help,
        CursorIcon::PointingHand => Shape::Pointer,
        CursorIcon::Progress => Shape::Progress,
        CursorIcon::Wait => Shape::Wait,
        CursorIcon::Cell => Shape::Cell,
        CursorIcon::Crosshair => Shape::Crosshair,
        CursorIcon::Text => Shape::Text,
        CursorIcon::VerticalText => Shape::VerticalText,
        CursorIcon::Alias => Shape::Alias,
        CursorIcon::Copy => Shape::Copy,
        CursorIcon::Move => Shape::Move,
        CursorIcon::NoDrop => Shape::NoDrop,
        CursorIcon::NotAllowed => Shape::NotAllowed,
        CursorIcon::Grab => Shape::Grab,
        CursorIcon::Grabbing => Shape::Grabbing,
        CursorIcon::AllScroll => Shape::AllScroll,
        CursorIcon::ResizeHorizontal => Shape::EwResize,
        CursorIcon::ResizeNeSw => Shape::NeswResize,
        CursorIcon::ResizeNwSe => Shape::NwseResize,
        CursorIcon::ResizeVertical => Shape::NsResize,
        CursorIcon::ResizeEast => Shape::EResize,
        CursorIcon::ResizeSouthEast => Shape::SeResize,
        CursorIcon::ResizeSouth => Shape::SResize,
        CursorIcon::ResizeSouthWest => Shape::SwResize,
        CursorIcon::ResizeWest => Shape::WResize,
        CursorIcon::ResizeNorthWest => Shape::NwResize,
        CursorIcon::ResizeNorth => Shape::NResize,
        CursorIcon::ResizeNorthEast => Shape::NeResize,
        CursorIcon::ResizeColumn => Shape::ColResize,
        CursorIcon::ResizeRow => Shape::RowResize,
        CursorIcon::ZoomIn => Shape::ZoomIn,
        CursorIcon::ZoomOut => Shape::ZoomOut,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pages_and_addresses_are_opened() {
        for link in [
            "https://dereth.network/wiki",
            "HTTP://localhost:80",
            "mailto:someone@example.org",
        ] {
            assert!(leads_out(link), "{link}");
        }
        for link in [
            "file:///C:/Windows/System32/calc.exe",
            "C:\\tools\\run.bat",
            "ms-settings:display",
            "",
            "http",
        ] {
            assert!(!leads_out(link), "{link}");
        }
    }
}
