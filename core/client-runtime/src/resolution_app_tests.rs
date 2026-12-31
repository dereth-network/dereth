//! The real display-request consumer and host resize callback, without a graphics device.
use super::*;
use dereth_client_contract::resolution::{
    ResolutionAction, ResolutionPolicy, ResolutionPromptKind,
};
use dereth_client_contract::{options::store, PrefValue, UiRequest};
use std::cell::Cell;
use std::rc::Rc;

struct Window {
    granted: Rc<Cell<(u32, u32)>>,
    requests: Rc<Cell<u32>>,
    /// The size asked for last.
    asked: Rc<Cell<Option<(u32, u32)>>>,
    /// Whether the player sizes it; the client's own window on macOS, and no other.
    player_sizes: bool,
    /// Whether the window system has made it full screen by itself.
    full_screen_of_its_own: Rc<Cell<bool>>,
}
impl crate::platform::window::WindowHost for Window {
    fn has_window(&self) -> bool {
        true
    }
    fn screen_metrics(
        &self,
        _frame: (i32, i32, i32),
    ) -> dereth_client_contract::window_proc::ScreenMetrics {
        crate::platform::window::headless_screen_metrics()
    }
    fn client_size(&self) -> (u32, u32) {
        self.granted.get()
    }
    fn request_inner_size(&self, w: u32, h: u32) -> (u32, u32) {
        self.asked.set(Some((w, h)));
        self.requests.set(self.requests.get() + 1);
        self.granted.get()
    }
    fn player_sizes_window(&self) -> bool {
        self.player_sizes
    }
    fn full_screen_of_its_own(&self) -> bool {
        self.full_screen_of_its_own.get()
    }
}
fn app() -> App<NullShell> {
    store::init();
    let cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        ui: false,
        width: 800,
        height: 600,
        dat_dir: dereth_dat::testing::dat_dir(),
        ..Config::default()
    };
    let mut a = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(std::sync::Arc::new(
            dereth_dat::testing::open_store().expect("retail data"),
        )),
        |_| Ok(Platform::headless(800, 600)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(800, 600))),
    )
    .unwrap();
    a.use_forced_resolution = false;
    a.applied_resolution = (800, 600);
    a.cfg.width = 800;
    a.cfg.height = 600;
    store::set_value("Display.Resolution", PrefValue::Int((800 << 16) | 600));
    a
}
fn dispatch(a: &mut App<NullShell>, r: ResolutionAction, now: f64) {
    a.timer.cur_time = now;
    assert!(a
        .apply_display_preference_requests(&NullShell, vec![UiRequest::Resolution(r)])
        .is_empty());
    a.apply_changed_display_presentation(&mut NullShell);
}
fn begin(policy: ResolutionPolicy) -> ResolutionAction {
    ResolutionAction::Begin {
        size: (1024, 768),
        policy,
        persist: true,
    }
}
fn pref() -> Option<PrefValue> {
    store::inq_value("Display.Resolution")
}

fn resized(a: &mut App<NullShell>, width: u32, height: u32) {
    a.handle_window_event(&mut NullShell, &HostEvent::Resized { width, height }, 0);
}

/// Behaviour: presentation.window.only-a-window-the-player-sizes-keeps-its-size
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail data: --features retail-dats"
)]
fn a_window_the_player_does_not_size_keeps_no_size_for_the_next_start() {
    let mut a = app();
    a.window = Box::new(Window {
        granted: Rc::new(Cell::new((800, 600))),
        requests: Rc::default(),
        asked: Rc::default(),
        player_sizes: false,
        full_screen_of_its_own: Rc::default(),
    });
    resized(&mut a, 1000, 700);
    assert_eq!(a.windowed_size, None);
    let mut ini = dereth_client_contract::persist::preferences::UserPreferences::default();
    a.save_window_size(&mut ini);
    assert_eq!(ini.get(crate::config::DISPLAY_WINDOW_SIZE), None);
}

/// A window closed while the character plays on, and another opened on the game: it is asked for the
/// size the player had given the last one, and not while the picture is held at the login size.
///
/// Behaviour: presentation.window.the-window-opens-at-the-size-it-closed-at
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail data: --features retail-dats"
)]
fn a_window_opened_on_a_game_again_is_asked_for_the_size_the_last_one_had() {
    let mut a = app();
    let window = |size| {
        Box::new(Window {
            granted: Rc::new(Cell::new(size)),
            requests: Rc::default(),
            asked: Rc::default(),
            player_sizes: true,
            full_screen_of_its_own: Rc::default(),
        })
    };
    a.window = window((1000, 700));
    resized(&mut a, 1000, 700);
    a.give_up_window(&mut NullShell);
    let again = window((800, 600));
    let asked = again.asked.clone();
    a.take_window(&mut NullShell, again);
    assert_eq!(asked.get(), Some((1000, 700)));
    assert_eq!(a.windowed_size, Some((1000, 700)));
    a.give_up_window(&mut NullShell);
    a.use_forced_resolution = true;
    let at_login = window((800, 600));
    let asked = at_login.asked.clone();
    a.take_window(&mut NullShell, at_login);
    assert_eq!(asked.get(), None);
}

/// Behaviour: presentation.window.the-green-button-does-not-change-the-size-it-reopens-at
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail data: --features retail-dats"
)]
fn a_full_screen_the_window_system_made_is_not_the_size_it_reopens_at() {
    let mut a = app();
    let of_its_own = Rc::new(Cell::new(false));
    a.window = Box::new(Window {
        granted: Rc::new(Cell::new((1000, 700))),
        requests: Rc::default(),
        asked: Rc::default(),
        player_sizes: true,
        full_screen_of_its_own: of_its_own.clone(),
    });
    resized(&mut a, 1000, 700);
    assert_eq!(a.windowed_size, Some((1000, 700)));
    // The green button: the picture follows the window, and the size to reopen at stays.
    of_its_own.set(true);
    resized(&mut a, 1512, 982);
    assert_eq!(a.present.size(), (1512, 982));
    assert_eq!(a.windowed_size, Some((1000, 700)));
    // Back out, and dragged again.
    of_its_own.set(false);
    resized(&mut a, 1000, 700);
    resized(&mut a, 1100, 750);
    assert_eq!(a.windowed_size, Some((1100, 750)));
    let mut ini = dereth_client_contract::persist::preferences::UserPreferences::default();
    a.save_window_size(&mut ini);
    assert_eq!(
        ini.get(crate::config::DISPLAY_WINDOW_SIZE),
        Some("1100x750")
    );
}

/// A window still at the size it opened at says nothing of the size another client's window closed
/// at, which stays; a window sized here is the one to keep.
///
/// Behaviour: options.preferences-file.a-client-saves-only-what-changed-in-it
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail data: --features retail-dats"
)]
fn a_window_not_resized_here_leaves_the_size_another_client_saved() {
    let mut a = app();
    a.window = Box::new(Window {
        granted: Rc::new(Cell::new((1000, 700))),
        requests: Rc::default(),
        asked: Rc::default(),
        player_sizes: true,
        full_screen_of_its_own: Rc::default(),
    });
    a.started_window_size = (1000, 700);
    let mut ini = dereth_client_contract::persist::preferences::UserPreferences::parse(
        "[Display]\nWindowSize=1300x900\n",
    )
    .unwrap();
    resized(&mut a, 1000, 700);
    a.save_window_size(&mut ini);
    let size = crate::config::DISPLAY_WINDOW_SIZE;
    assert_eq!(ini.get(size), Some("1300x900"));
    resized(&mut a, 1100, 750);
    a.save_window_size(&mut ini);
    assert_eq!(ini.get(size), Some("1100x750"));
}

/// A window that goes by points and a picture that goes by pixels: the size it reopens at is the
/// window's own, not the picture's.
///
/// Behaviour: presentation.window.a-mac-window-counts-its-size-in-points
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_window_drawn_at_its_own_pixels_reopens_at_its_points() {
    struct TwicePoints(Window);
    impl crate::platform::window::WindowHost for TwicePoints {
        fn client_size(&self) -> (u32, u32) {
            self.0.client_size()
        }
        fn screen_metrics(
            &self,
            frame: (i32, i32, i32),
        ) -> dereth_client_contract::window::ScreenMetrics {
            self.0.screen_metrics(frame)
        }
        fn player_sizes_window(&self) -> bool {
            self.0.player_sizes_window()
        }
        fn full_screen_of_its_own(&self) -> bool {
            self.0.full_screen_of_its_own()
        }
        fn window_size_of(&self, (width, height): (u32, u32)) -> (u32, u32) {
            (width / 2, height / 2)
        }
    }
    let mut a = app();
    a.window = Box::new(TwicePoints(Window {
        granted: Rc::new(Cell::new((1000, 700))),
        requests: Rc::default(),
        asked: Rc::default(),
        player_sizes: true,
        full_screen_of_its_own: Rc::default(),
    }));
    resized(&mut a, 2200, 1500);
    assert_eq!(
        a.present.size(),
        (2200, 1500),
        "the picture follows the pixels"
    );
    assert_eq!(
        a.windowed_size,
        Some((1100, 750)),
        "the window keeps its points"
    );
}

/// Behaviour: presentation.window.a-dragged-size-lasts-the-run
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail data: --features retail-dats"
)]
fn a_dragged_size_survives_full_screen_and_the_saved_resolution_can_still_be_chosen() {
    let mut a = app();
    let granted = Rc::new(Cell::new((1000, 700)));
    let requests = Rc::new(Cell::new(0));
    a.window = Box::new(Window {
        granted: granted.clone(),
        requests: requests.clone(),
        asked: Rc::default(),
        player_sizes: true,
        full_screen_of_its_own: Rc::default(),
    });
    a.handle_window_event(
        &mut NullShell,
        &HostEvent::Resized {
            width: 1000,
            height: 700,
        },
        0,
    );
    a.apply_changed_display_presentation(&mut NullShell);
    assert_eq!(a.present.size(), (1000, 700));
    assert_eq!(requests.get(), 0, "the drag is not undone");

    // The saved resolution is still 800x600: choosing it asks the window for it.
    dispatch(
        &mut a,
        ResolutionAction::Begin {
            size: (800, 600),
            policy: ResolutionPolicy::Modern,
            persist: false,
        },
        1.0,
    );
    assert_eq!(requests.get(), 1, "the size the window left is asked for");
    a.resolution.cancel();

    a.handle_window_event(
        &mut NullShell,
        &HostEvent::Resized {
            width: 1000,
            height: 700,
        },
        0,
    );
    a.pump.state.full_screen = true;
    granted.set((1920, 1080));
    a.apply_changed_display_presentation(&mut NullShell);
    assert_eq!(a.present.size(), (1920, 1080));
    a.pump.state.full_screen = false;
    granted.set((1000, 700));
    a.apply_changed_display_presentation(&mut NullShell);
    assert_eq!((a.cfg.width, a.cfg.height), (1000, 700));
    assert_eq!(a.present.size(), (1000, 700));
    assert_eq!(
        pref(),
        Some(PrefValue::Int((800 << 16) | 600)),
        "a drag is not the saved resolution"
    );
}

/// Behaviour: presentation.resolution.shared-transaction
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail data: --features retail-dats"
)]
fn display_requests_wait_for_actual_host_size_and_rearm_each_revert() {
    let mut a = app();
    let granted = Rc::new(Cell::new((800, 600)));
    let requests = Rc::new(Cell::new(0));
    a.window = Box::new(Window {
        granted: granted.clone(),
        requests: requests.clone(),
        asked: Rc::default(),
        player_sizes: false,
        full_screen_of_its_own: Rc::default(),
    });
    store::set_value("Render.ScreenBrightness", PrefValue::Float(0.4));
    dispatch(&mut a, begin(ResolutionPolicy::Modern), 1.0);
    assert_eq!(requests.get(), 1);
    assert_eq!(a.present.size(), (800, 600));
    assert!(
        a.resolution.prompt().is_none(),
        "queueing and the old host extent are not success"
    );
    a.resolution_host_result(true, (900, 700));
    assert!(
        a.resolution.pending(),
        "an unrelated failed size report cannot fail the awaited request"
    );
    a.timer.cur_time = 1.5;
    a.handle_window_event(
        &mut NullShell,
        &HostEvent::Resized {
            width: 1024,
            height: 768,
        },
        0,
    );
    assert_eq!(a.present.size(), (1024, 768));
    a.tick_resolution(&mut NullShell, 1.6);
    assert!(a.resolution.prompt().is_none());
    a.tick_resolution(&mut NullShell, 1.7);
    let p = a.resolution.prompt().unwrap();
    assert_eq!(p.deadline, Some(11.7));
    store::set_value("UI.Interface", PrefValue::Int(1));
    a.tick_resolution(&mut NullShell, 2.0);
    assert_eq!(a.resolution.prompt().unwrap().deadline, Some(11.7));
    dispatch(
        &mut a,
        ResolutionAction::Answer {
            token: p.token,
            yes: true,
        },
        2.1,
    );
    assert!(a.resolution.pending(), "old presenter's answer is stale");
    // The host refuses the restore by continuing to report the tested size.
    granted.set((1024, 768));
    let token = a.resolution.prompt().unwrap().token;
    dispatch(&mut a, ResolutionAction::Answer { token, yes: false }, 3.0);
    assert_eq!(requests.get(), 2);
    a.tick_resolution(&mut NullShell, 4.999);
    assert!(a.resolution.prompt().is_none());
    a.tick_resolution(&mut NullShell, 5.0);
    assert_eq!(
        a.resolution.prompt().unwrap().kind,
        ResolutionPromptKind::RevertFailed
    );
    assert_eq!(pref(), Some(PrefValue::Int((1024 << 16) | 768)));
    assert_eq!(
        store::inq_value("Render.ScreenBrightness"),
        Some(PrefValue::Float(0.4))
    );
    a.apply_changed_display_presentation(&mut NullShell);
    assert_eq!(
        requests.get(),
        2,
        "failure reconciliation does not issue another resize"
    );
}

/// Behaviour: presentation.resolution.shared-transaction
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail data: --features retail-dats"
)]
fn classic_acceptance_and_noninteractive_display_paths_keep_their_save_policy() {
    let mut a = app();
    dispatch(&mut a, begin(ResolutionPolicy::Classic), 10.0);
    assert_eq!(a.present.size(), (800, 600));
    let token = a.resolution.prompt().unwrap().token;
    dispatch(&mut a, ResolutionAction::Answer { token, yes: true }, 11.0);
    assert_eq!(a.present.size(), (1024, 768));
    assert_eq!(
        pref(),
        Some(PrefValue::Int((800 << 16) | 600)),
        "Classic test not yet saved"
    );
    assert_eq!(a.resolution.prompt().unwrap().deadline, Some(26.0));
    let token = a.resolution.prompt().unwrap().token;
    dispatch(&mut a, ResolutionAction::Answer { token, yes: true }, 12.0);
    assert_eq!(pref(), Some(PrefValue::Int((1024 << 16) | 768)));
    let r = UiRequest::SetPreference("Display.Resolution", PrefValue::Int((800 << 16) | 600));
    store::set_value("Display.Resolution", PrefValue::Int((800 << 16) | 600));
    a.apply_display_preference_requests(&NullShell, vec![r]);
    a.apply_changed_display_presentation(&mut NullShell);
    assert!(!a.resolution.pending());
    assert_eq!(a.present.size(), (800, 600));
    a.pump.state.full_screen = true;
    dispatch(&mut a, begin(ResolutionPolicy::Modern), 20.0);
    assert!(
        !a.resolution.pending(),
        "fullscreen stores the later windowed size without a test"
    );
    a.pump.state.full_screen = false;
    a.use_forced_resolution = true;
    a.forced_resolution = (800, 600);
    dispatch(&mut a, begin(ResolutionPolicy::Modern), 21.0);
    assert!(!a.resolution.pending());
    assert_eq!(a.present.size(), (800, 600));
    dispatch(
        &mut a,
        ResolutionAction::Begin {
            size: (640, 480),
            policy: ResolutionPolicy::Modern,
            persist: false,
        },
        22.0,
    );
    assert_eq!(pref(), Some(PrefValue::Int((640 << 16) | 480)));
    assert_eq!(a.present.size(), (800, 600));
}

/// A size chosen for a window that goes by points, and is drawn at twice as many pixels: the
/// window comes to the points chosen, so the choice is offered to keep, and the pixels are never
/// taken for the size to ask the window for.
///
/// Behaviour: presentation.window.a-mac-window-counts-its-size-in-points
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_size_chosen_in_points_is_offered_to_keep_once_the_window_has_it() {
    struct TwicePoints {
        drawn: Rc<Cell<(u32, u32)>>,
        asked: Rc<Cell<Vec<(u32, u32)>>>,
    }
    impl crate::platform::window::WindowHost for TwicePoints {
        fn has_window(&self) -> bool {
            true
        }
        fn screen_metrics(
            &self,
            frame: (i32, i32, i32),
        ) -> dereth_client_contract::window_proc::ScreenMetrics {
            let _ = frame;
            crate::platform::window::headless_screen_metrics()
        }
        fn client_size(&self) -> (u32, u32) {
            self.drawn.get()
        }
        fn request_inner_size(&self, w: u32, h: u32) -> (u32, u32) {
            let mut asked = self.asked.take();
            asked.push((w, h));
            self.asked.set(asked);
            self.drawn.set((w * 2, h * 2));
            self.drawn.get()
        }
        fn player_sizes_window(&self) -> bool {
            true
        }
        fn window_size_of(&self, (width, height): (u32, u32)) -> (u32, u32) {
            (width / 2, height / 2)
        }
    }
    let mut a = app();
    let asked = Rc::new(Cell::new(Vec::new()));
    a.window = Box::new(TwicePoints {
        drawn: Rc::new(Cell::new((1600, 1200))),
        asked: asked.clone(),
    });
    resized(&mut a, 1600, 1200);
    dispatch(&mut a, begin(ResolutionPolicy::Modern), 1.0);
    assert_eq!(
        a.present.size(),
        (2048, 1536),
        "the picture follows the pixels"
    );
    for now in [1.1, 1.2, 3.5, 3.6] {
        a.tick_resolution(&mut NullShell, now);
    }
    let prompt = a.resolution.prompt().expect("the size is offered to keep");
    assert_eq!(prompt.kind, ResolutionPromptKind::Accept);
    dispatch(
        &mut a,
        ResolutionAction::Answer {
            token: prompt.token,
            yes: true,
        },
        4.0,
    );
    a.apply_changed_display_presentation(&mut NullShell);
    assert_eq!(pref(), Some(PrefValue::Int((1024 << 16) | 768)));
    assert_eq!(
        asked.take(),
        vec![(1024, 768)],
        "the window is asked for the points chosen, and only for them"
    );
    assert_eq!(a.present.size(), (2048, 1536));
}

/// A saved resolution larger than the screen the window opens on, as a client that took pixels
/// for points could save: a window the player sizes opens no larger than the screen holds.
///
/// Behaviour: presentation.window.a-saved-size-is-cut-to-the-monitor-it-opens-on
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_saved_resolution_larger_than_the_screen_opens_no_larger_than_it() {
    struct OnAScreen;
    impl crate::platform::window::WindowHost for OnAScreen {
        fn has_window(&self) -> bool {
            true
        }
        fn screen_metrics(
            &self,
            _frame: (i32, i32, i32),
        ) -> dereth_client_contract::window_proc::ScreenMetrics {
            crate::platform::window::headless_screen_metrics()
        }
        fn client_size(&self) -> (u32, u32) {
            (800, 600)
        }
        fn player_sizes_window(&self) -> bool {
            true
        }
        fn largest_client_size(&self) -> Option<(u32, u32)> {
            Some((3360, 1380))
        }
    }
    store::init();
    let mut cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        ui: false,
        width: 6720,
        height: 1292,
        dat_dir: dereth_dat::testing::dat_dir(),
        ..Config::default()
    };
    cfg.display.resolution = (6720 << 16) | 1292;
    let a = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(std::sync::Arc::new(
            dereth_dat::testing::open_store().expect("retail data"),
        )),
        |_| {
            let mut p = Platform::headless(800, 600);
            p.window = Box::new(OnAScreen);
            Ok(p)
        },
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(800, 600))),
    )
    .unwrap();
    assert_eq!(a.unforced_resolution, (3360, 1292));
}
