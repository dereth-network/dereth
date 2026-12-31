//! The player's interface scale, as the client's window takes it: the step drawn in the world and
//! before it, the size the interface is told, and what a window too small for it does.

use std::cell::Cell;
use std::rc::Rc;

use super::*;
use crate::platform::window::WindowHost;
use dereth_client_contract::options::interface_scale::{self, INTERFACE_SCALE};
use dereth_client_contract::options::store;
use dereth_client_contract::window_proc::{Rect, ScreenMetrics};
use dereth_client_contract::PrefValue;

/// What the client asked of the window, which it is given.
#[derive(Debug, Clone)]
struct Seen {
    size: Rc<Cell<(u32, u32)>>,
    at: Rc<Cell<(i32, i32)>>,
}

/// A window on a screen of `monitor` pixels, with a caption of 40 lines.
#[derive(Debug)]
struct Monitor {
    seen: Seen,
    monitor: (u32, u32),
    scales: bool,
}

const CAPTION: u32 = 40;

impl WindowHost for Monitor {
    fn has_window(&self) -> bool {
        true
    }
    fn client_size(&self) -> (u32, u32) {
        self.seen.size.get()
    }
    fn window_rect(&self) -> Option<Rect> {
        let ((x, y), (w, h)) = (self.seen.at.get(), self.seen.size.get());
        let side = |v: u32| i32::try_from(v).expect("a window's side");
        Some(Rect {
            left: x,
            top: y,
            right: x + side(w),
            bottom: y + side(h + CAPTION),
        })
    }
    fn screen_metrics(&self, _frame: (i32, i32, i32)) -> ScreenMetrics {
        let mut m = crate::platform::window::headless_screen_metrics();
        m.cx_screen = i32::try_from(self.monitor.0).expect("a screen's side");
        m.cy_screen = i32::try_from(self.monitor.1).expect("a screen's side");
        m.work_area = Some(Rect {
            left: 0,
            top: 0,
            right: m.cx_screen,
            bottom: m.cy_screen,
        });
        m
    }
    fn request_inner_size(&self, width: u32, height: u32) -> (u32, u32) {
        self.seen.size.set((width, height));
        (width, height)
    }
    fn set_outer_position(&self, x: i32, y: i32) {
        self.seen.at.set((x, y));
    }
    fn largest_client_size(&self) -> Option<(u32, u32)> {
        Some((self.monitor.0, self.monitor.1 - CAPTION))
    }
    fn scales_interface(&self) -> bool {
        self.scales
    }
}

/// A front end with one size of interface, or one that sizes itself, and what it was told.
#[derive(Debug, Default)]
struct Front {
    world: bool,
    sizes_itself: bool,
    step: u32,
    display: (i32, i32),
    told: usize,
}

impl Shell for Front {
    type Hud = crate::shell::PlainHud;
    type Present = dyn crate::present::Presentation;
    fn has_ui(&self) -> bool {
        true
    }
    fn in_gameplay(&self) -> bool {
        self.world
    }
    fn keeps_login_size(&self) -> bool {
        !self.sizes_itself
    }
    fn takes_interface_scale(&self) -> bool {
        !self.sizes_itself
    }
    fn set_interface_scale(&mut self, step: u32) {
        self.step = step;
    }
    fn set_display(&mut self, display: (i32, i32)) {
        self.display = display;
        self.told += 1;
    }
}

/// A client whose profile asks for a picture of `resolution`, on a screen of `monitor`.
fn client(monitor: (u32, u32), resolution: (u32, u32), scales: bool) -> (App<Front>, Seen) {
    store::clear();
    store::init();
    let data = std::sync::Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    let mut cfg = Config {
        headless: true,
        frames: None,
        connect: false,
        sound: false,
        dat_dir: std::path::PathBuf::from("a directory that does not exist"),
        width: resolution.0,
        height: resolution.1,
        ..Config::default()
    };
    cfg.display.resolution = (resolution.0 << 16) | resolution.1;
    let seen = Seen {
        size: Rc::new(Cell::new((800, 600))),
        at: Rc::new(Cell::new((1000, 400))),
    };
    let window = Monitor {
        seen: seen.clone(),
        monitor,
        scales,
    };
    let mut app = App::<Front>::bring_up_with_store(
        cfg,
        Some(data),
        move |_| {
            Ok(Platform {
                window: Box::new(window),
                ..Platform::headless(800, 600)
            })
        },
        |_, w, h, _| Ok(Box::new(crate::present::NullPresentation::new(w, h))),
    )
    .expect("bring-up");
    app.start_preferences();
    (app, seen)
}

fn choose(percent: i32) {
    store::set_value(INTERFACE_SCALE, PrefValue::Int(percent));
}

fn turn(app: &mut App<Front>, front: &mut Front) {
    let _ = app.do_event_loop(front);
}

/// The world shown, or the screens before it again.
fn enter(app: &mut App<Front>, front: &mut Front, world: bool) {
    front.world = world;
    app.follow_screen_forced_resolution(front);
    turn(app, front);
}

/// The window's own size, and the size the interface is laid out at in it.
fn sizes(app: &App<Front>) -> ((u32, u32), (u32, u32)) {
    (app.present.window_extent(), app.present.size())
}

/// Behaviour: window.interface-scale.a-choice-applies-at-once-and-the-world-keeps-its-pixels
///
/// In the world a step takes effect on the next turn of the loop, with the interface told the
/// smaller screen it has and the window as it was; and 100% again is the window's own size.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_step_chosen_in_the_world_gives_the_interface_a_smaller_screen_in_the_same_window() {
    let (mut app, seen) = client((3840, 2160), (3840, 2160), true);
    let mut front = Front::default();
    enter(&mut app, &mut front, true);
    assert_eq!(sizes(&app), ((3840, 2160), (3840, 2160)));
    for (percent, laid_out) in [(200, (1920, 1080)), (300, (1280, 720)), (100, (3840, 2160))] {
        choose(percent);
        turn(&mut app, &mut front);
        assert_eq!(sizes(&app), ((3840, 2160), laid_out), "{percent}%");
        let told = (laid_out.0 as i32, laid_out.1 as i32);
        assert_eq!((front.step as i32 * 100, front.display), (percent, told));
        assert_eq!(seen.size.get(), (3840, 2160), "the window is not touched");
        let before = front.told;
        turn(&mut app, &mut front);
        assert_eq!(front.told, before, "told once");
    }
    store::clear();
}

/// Behaviour: window.interface-scale.a-window-too-small-for-the-choice-keeps-it
///
/// A window made smaller draws the largest step it has room for, down to 100%; one made larger
/// again draws the player's, which the option held all along.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_window_made_smaller_draws_what_fits_and_the_choice_is_back_when_it_grows() {
    let (mut app, seen) = client((3840, 2160), (3840, 2160), true);
    let mut front = Front::default();
    enter(&mut app, &mut front, true);
    choose(300);
    for (window, step) in [
        ((3840, 2160), 3),
        ((2560, 1440), 2),
        ((1920, 1080), 1),
        ((2560, 1296), 2),
        ((2560, 1290), 1),
        ((3840, 2040), 3),
    ] {
        seen.size.set(window);
        let (width, height) = window;
        app.handle_window_event(&mut front, &HostEvent::Resized { width, height }, 0);
        turn(&mut app, &mut front);
        assert_eq!(
            sizes(&app),
            (window, (window.0 / step, window.1 / step)),
            "{window:?}"
        );
        assert_eq!(front.step, step);
        assert_eq!(interface_scale::chosen(), 3, "the choice stands");
    }
    store::clear();
}

/// Behaviour: window.interface-scale.the-screens-before-the-world-grow-with-their-window
///
/// The login window grows to its size times the step about its middle, the interface laid out at
/// the login size whatever the step, and on a screen without room for it stays smaller. The
/// world's window is the profile's size whatever the step.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_login_window_grows_with_the_step_as_far_as_the_screen_has_room() {
    for (monitor, percent, login) in [
        ((3840, 2160), 300, (2400, 1800)),
        ((2560, 1440), 200, (1600, 1200)),
        ((2560, 1440), 300, (1600, 1200)),
        ((1920, 1080), 200, (800, 600)),
    ] {
        let (mut app, seen) = client(monitor, monitor, true);
        let mut front = Front::default();
        choose(percent);
        turn(&mut app, &mut front);
        assert_eq!(seen.size.get(), login, "{percent}% on {monitor:?}");
        assert_eq!(sizes(&app), (login, (800, 600)));
        // The middle of the window is where it was, and its caption on the screen.
        let grown = |i: u32, was: u32| i32::try_from((i - was) / 2).expect("small");
        let at = (
            (1000 - grown(login.0, 800)).max(0),
            (400 - grown(login.1, 600)).max(0),
        );
        assert_eq!(seen.at.get(), at);

        enter(&mut app, &mut front, true);
        assert_eq!(sizes(&app).0, monitor, "the world's window");
        enter(&mut app, &mut front, false);
        assert_eq!(sizes(&app), (login, (800, 600)), "and back");
        choose(100);
        turn(&mut app, &mut front);
        assert_eq!(sizes(&app), ((800, 600), (800, 600)));
    }
    store::clear();
}

/// Behaviour: window.interface-scale.the-option-is-on-every-interface-of-a-fixed-size
///
/// An interface that sizes itself is drawn at its own size whatever the option holds; and where
/// the window does not offer the option, the profile's word for it does nothing.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn an_interface_that_sizes_itself_and_a_window_without_the_option_are_left_alone() {
    let (mut app, _) = client((3840, 2160), (3840, 2160), true);
    let mut front = Front::default();
    enter(&mut app, &mut front, true);
    choose(200);
    turn(&mut app, &mut front);
    assert_eq!(sizes(&app).1, (1920, 1080));
    front.sizes_itself = true;
    turn(&mut app, &mut front);
    assert_eq!(sizes(&app).1, (3840, 2160), "Horizon keeps its own size");
    front.sizes_itself = false;
    turn(&mut app, &mut front);
    assert_eq!(sizes(&app).1, (1920, 1080));

    let (mut app, _) = client((3840, 2160), (3840, 2160), false);
    let mut front = Front::default();
    enter(&mut app, &mut front, true);
    assert!(!interface_scale::offered());
    choose(200);
    turn(&mut app, &mut front);
    assert_eq!(sizes(&app).1, (3840, 2160));
    store::clear();
}

/// Behaviour: window.interface-scale.the-pointer-lands-where-it-points
///
/// The pointer's place on an interface drawn larger is the window's divided by the step, and the
/// camera turns by the window's own pixels: the same hand movement turns it as far at any step.
#[test]
fn a_pointer_step_across_a_larger_interface_is_the_windows_own_pixels() {
    use crate::present::{NullPresentation, Presentation};
    let mut p = NullPresentation::new(3840, 2160);
    for step in [1_u32, 2, 3] {
        p.set_interface_scale(step);
        let k = p.pointer_scale();
        // Sixty pixels of the window, as the interface is told of them.
        let moved = (60.0 / k.0, 30.0 / k.1);
        assert_eq!(moved, (60.0 / f64::from(step), 30.0 / f64::from(step)));
        assert_eq!((moved.0 * k.0, moved.1 * k.1), (60.0, 30.0));
    }
}
