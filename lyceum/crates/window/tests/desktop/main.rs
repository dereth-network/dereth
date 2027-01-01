//! Behaviour: none (tooling: the world editor's window)
//! The system's own window and its loop, tried where nobody sees it: it is opened hidden, stays
//! hidden, and is closed after a few seconds.
//!
//! Fixture: a graphics card, and a desktop to open a window on. It runs with
//! `--features retail-dats`, as every test that needs a device. It has a `main` of its own because
//! a system has its windows on the main thread and gives a program one loop.

use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use egui::{Context, Ui, Vec2, ViewportCommand};
use lyceum_window::{run, App, Counts, Frame, Gpu, Options, Painter, Setup, Waker};

/// How long something is waited for before it is said that it never comes.
const LONG: Duration = Duration::from_secs(60);
/// The word a second window is started with, after the first is closed.
const AGAIN: &str = "--again";

/// Something the next frame does.
type Order = Box<dyn FnOnce(&Context, &Gpu) + Send>;

/// What the program saw, for the thread that has it do things.
#[derive(Default)]
struct Seen {
    orders: Vec<Order>,
    frames: u32,
    /// Its size in points, and how many pixels one is.
    size: Vec2,
    scale: f32,
    counts: Counts,
    /// Nothing more is to come of the last frame.
    rests: bool,
    /// How many devices it was given after the first.
    devices: u32,
    /// How often it was asked whether it may be closed.
    asked: u32,
    /// The window is closed.
    over: bool,
}

/// The program and the thread, each on its side.
#[derive(Clone, Default)]
struct Both(Arc<(Mutex<Seen>, Condvar)>);

impl Both {
    fn hold(&self) -> MutexGuard<'_, Seen> {
        self.0 .0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, change: impl FnOnce(&mut Seen)) {
        change(&mut self.hold());
        self.0 .1.notify_all();
    }

    /// Waits until `done`.
    fn wait(&self, what: &str, done: impl Fn(&Seen) -> bool) -> MutexGuard<'_, Seen> {
        let waited = self
            .0
             .1
            .wait_timeout_while(self.hold(), LONG, |s| !done(s));
        let (seen, late) = waited.unwrap_or_else(PoisonError::into_inner);
        assert!(!late.timed_out(), "it never comes to it: {what}");
        seen
    }
}

struct Program {
    both: Both,
}

impl App for Program {
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame<'_>) {
        let orders = {
            let mut seen = self.both.hold();
            seen.rests = false;
            std::mem::take(&mut seen.orders)
        };
        for order in orders {
            order(ui.ctx(), frame.gpu);
        }
        ui.label("The Shattered Coast");
        let (size, scale) = (ui.ctx().content_rect().size(), ui.ctx().pixels_per_point());
        let rests = !ui.ctx().has_requested_repaint();
        let counts = frame.painter.counts();
        self.both.tell(|s| {
            s.frames += 1;
            (s.size, s.scale, s.counts, s.rests) = (size, scale, counts, rests);
        });
    }

    fn device(&mut self, _: &Gpu, _: &mut Painter) {
        self.both.tell(|s| s.devices += 1);
    }

    /// It has a question the first time.
    fn closing(&mut self) -> bool {
        let mut asked = 0;
        self.both.tell(|s| {
            s.asked += 1;
            asked = s.asked;
        });
        asked > 1
    }
}

/// The thread's hold on the window.
struct Hands {
    both: Both,
    waker: Waker,
}

impl Hands {
    /// Has the next frame do `order`, and waits until nothing more is to come of it.
    fn does(&self, what: &str, order: impl FnOnce(&Context, &Gpu) + Send + 'static) {
        self.both.tell(|s| {
            s.orders.push(Box::new(order));
            s.rests = false;
        });
        self.waker.wake();
        drop(self.both.wait(what, |s| s.rests && s.orders.is_empty()));
    }

    /// Asks for a frame from this thread: what was seen by then.
    fn looks(&self) -> (u32, Vec2, f32, Counts) {
        self.does("a frame that this thread asks for", |_, _| {});
        let s = self.both.hold();
        (s.frames, s.size, s.scale, s.counts)
    }
}

fn options(folder: &Path) -> Options {
    Options {
        title: "Lyceum, tried unseen".to_owned(),
        size: [900.0, 600.0],
        hidden: true,
        folder: Some(folder.to_owned()),
        ..Options::default()
    }
}

/// Opens the window, has `hands` do their work from another thread, and closes it.
fn with_window(folder: &Path, hands: impl FnOnce(&Hands) + Send + 'static) {
    let both = Both::default();
    let theirs = both.clone();
    let mut thread = None;
    let result = run(options(folder), |setup: &mut Setup<'_>| {
        let hold = Hands {
            both: theirs.clone(),
            waker: setup.waker.clone(),
        };
        thread = Some(std::thread::spawn(move || {
            // A thread that breaks down leaves a window nobody would close.
            let worked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| hands(&hold)));
            if worked.is_err() {
                std::process::exit(1);
            }
        }));
        Ok(Program { both: theirs })
    });
    assert_eq!(result, Ok(()));
    both.tell(|s| s.over = true);
    thread.map(std::thread::JoinHandle::join);
}

/// All that is done to the first window.
fn first(hands: &Hands) {
    drop(hands.both.wait("the first frame", |s| s.rests));
    let (frames, size, scale, counts) = hands.looks();
    assert_eq!((size, scale), (Vec2::new(900.0, 600.0), 1.0));
    assert_eq!(counts.painted, 1, "one look, one picture: {counts:?}");
    println!("opened: {frames} frames run, {} painted", counts.painted);

    std::thread::sleep(Duration::from_millis(500));
    let idle = hands.looks();
    assert_eq!(idle.0 - frames, 1, "none but the one asked for here");
    assert_eq!(idle.3.painted, counts.painted);
    println!("asleep for half a second: no frame");

    hands.does("another size", |ctx, _| {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(700.0, 500.0)));
    });
    drop(
        hands
            .both
            .wait("another size", |s| s.size == Vec2::new(700.0, 500.0)),
    );
    let resized = hands.looks();
    assert_eq!(resized.3.painted, counts.painted + 1);
    println!("another size: painted once");

    hands.does("another scale", |ctx, _| ctx.set_zoom_factor(1.25));
    let scaled = hands.looks();
    assert_eq!((scaled.1, scaled.2), (Vec2::new(560.0, 400.0), 1.25));
    assert!(scaled.3.painted > resized.3.painted);
    println!("another scale: painted");

    hands.does("a device that goes away", |_, gpu| gpu.device.destroy());
    hands.looks();
    assert_eq!(hands.both.hold().devices, 1);
    let renewed = hands.looks();
    assert!(renewed.3.painted > scaled.3.painted);
    assert!(
        renewed.3.picture_bytes > scaled.3.picture_bytes,
        "the letters"
    );
    println!("another device: painted");

    hands.does("a window that is to be closed", |ctx, _| {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    });
    drop(hands.both.wait("the question", |s| s.asked == 1));
    hands.looks();
    assert!(!hands.both.hold().over, "it has a question and stays");
    println!("closed, with a question: it stays");

    hands.both.tell(|s| {
        let close = |ctx: &Context, _: &Gpu| ctx.send_viewport_cmd(ViewportCommand::Close);
        s.orders.push(Box::new(close));
    });
    hands.waker.wake();
    drop(hands.both.wait("the end", |s| s.over));
    assert_eq!(hands.both.hold().asked, 2);
}

/// What the second window is opened with: the place of the first.
fn second(hands: &Hands) {
    drop(hands.both.wait("the first frame", |s| s.rests));
    let (_, size, scale, counts) = hands.looks();
    assert_eq!((size, scale), (Vec2::new(560.0, 400.0), 1.25));
    assert_eq!(counts.painted, 1);
    println!("opened again: where it was, as large and as fine");
    hands.both.tell(|s| {
        s.asked = 1;
        let close = |ctx: &Context, _: &Gpu| ctx.send_viewport_cmd(ViewportCommand::Close);
        s.orders.push(Box::new(close));
    });
    hands.waker.wake();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--list") {
        return;
    }
    if let Some(at) = args.iter().position(|a| a == AGAIN) {
        with_window(Path::new(&args[at + 1]), second);
        return;
    }
    let name = format!("lyceum-window-desktop-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    with_window(&folder, first);
    let kept = folder.join("window.json");
    println!(
        "kept: {}",
        std::fs::read_to_string(kept).unwrap_or_default()
    );
    let again = std::process::Command::new(std::env::current_exe().expect("this program"))
        .arg(AGAIN)
        .arg(&folder)
        .status();
    let _ = std::fs::remove_dir_all(&folder);
    assert!(again.is_ok_and(|s| s.success()), "the second window");
}
