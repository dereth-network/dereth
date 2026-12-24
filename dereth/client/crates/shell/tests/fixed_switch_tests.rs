//! The modern interface's windows as fixed panels: chosen and left while playing, with the chat
//! the player has read and the floating windows' own places kept.

use super::*;
use crate::{app::CoreApp, platform::host::NullHost};
use dereth_client_contract::options::{
    interface::{Interface, INTERFACE},
    store,
};
use dereth_client_contract::PrefValue;
use dereth_ui_screens::screens::gameplay::{window, GamePlayScreen};

struct Client {
    app: CoreApp<NullHost>,
    shell: ClientShell<NullHost>,
}

impl Client {
    /// The client before the world, started in `interface`.
    fn new(state: &std::path::Path, interface: Interface) -> Self {
        let cfg = dereth_client_runtime::config::Config {
            headless: true,
            connect: false,
            sound: false,
            world: false,
            width: 800,
            height: 600,
            dat_dir: dereth_dat::testing::dat_dir(),
            preferences_file: state.join("prefs.ini"),
            new_player_interface: Some(interface),
            ..Default::default()
        };
        let mut app = CoreApp::<NullHost>::bring_up_with_store(
            cfg,
            None,
            |_| Ok(dereth_client_runtime::app::Platform::headless(800, 600)),
            |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(800, 600))),
        )
        .expect("real tables and a device-free presentation");
        let mut shell =
            ClientShell::with_window_events(app.window.raw_handle(), Default::default());
        app.start_shell(&mut shell).expect("real input and UI");
        let mut c = Self { app, shell };
        c.frames(2);
        c
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            assert!(self.app.frame(&mut self.shell));
        }
    }

    fn enter_the_world(&mut self) {
        let ui = self.shell.modern.ui.as_mut().expect("UI");
        ui.queue(dereth_ui::framework::mode::GAME_PLAY);
        self.frames(6);
    }

    fn choose(&mut self, interface: Interface) {
        store::set_value(INTERFACE, PrefValue::Int(interface.value()));
        self.frames(4);
        assert_eq!(self.shell.shown_interface(), interface);
    }

    fn say(&mut self, line: &str) {
        self.app.ui_context().add_scroll_line(line, 0);
        self.frames(2);
    }

    fn screen(&mut self) -> &mut GamePlayScreen {
        let shell = self.shell.modern.ui.as_mut().expect("UI");
        let screen = crate::hud_drive::game_screen(&mut shell.flow).expect("gameplay");
        let any: &mut dyn std::any::Any = screen;
        any.downcast_mut::<GamePlayScreen>().expect("gameplay type")
    }

    /// How many times the main chat holds `line`.
    fn heard(&mut self, line: &str) -> usize {
        let log = self.screen().chat_windows[0].log.expect("the chat log");
        let ui = &mut self.shell.modern.ui.as_mut().expect("UI").ui;
        let text = ui
            .text_element_mut(log)
            .expect("text")
            .glyphs
            .inq_text(false);
        text.matches(line).count()
    }

    /// Where the floating windows are.
    fn windows(&mut self) -> Vec<(dereth_ui::ElementId, dereth_ui::Box2D)> {
        let root = self.screen().root().expect("the screen");
        let ui = &self.shell.modern.ui.as_ref().expect("UI").ui;
        [
            window::MAIN_CHAT,
            window::TOOLBAR,
            window::RADAR,
            window::PANEL_STACK,
            window::SMART_BOX,
            window::EXAMINATION,
        ]
        .into_iter()
        .map(|w| {
            let h = ui.get_child_recursive(root, w).expect("the window");
            (w, ui.screen_box(h))
        })
        .collect()
    }

    fn finish(self, state: &std::path::Path) {
        let Self { app, mut shell } = self;
        app.shutdown(&mut shell);
        let _ = std::fs::remove_dir_all(state);
    }
}

fn state(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("dereth-fixed-{name}-{}", std::process::id()))
}

/// Behaviour: panels.fixed.chosen-and-left-while-playing
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail interface data")]
fn the_fixed_panels_are_shown_and_left_live_with_the_chat_and_the_windows_places_kept() {
    let state = state("live");
    let mut c = Client::new(&state, Interface::Modern);
    c.enter_the_world();
    assert_eq!(c.shell.shown_interface(), Interface::Modern);
    assert!(c.screen().fixed.is_none());
    let floating = c.windows();
    c.say("said under the floating windows");
    let camera = |c: &Client| dereth_client_runtime::shell::Shell::camera_distance(&c.shell);
    assert!((camera(&c) - 1.1).abs() < 1e-6);

    c.choose(Interface::Fixed);
    assert!(c.screen().fixed.is_some());
    let (_, view) = c.windows()[4];
    assert_eq!(
        (view.x0, view.y0, view.width(), view.height()),
        (0, 28, 800, 472)
    );
    assert_eq!(c.heard("said under the floating windows"), 1);
    c.say("said under the fixed panels");
    assert_eq!(c.heard("said under the fixed panels"), 1);
    // The view beside the open side panel brings the camera closer.
    let shell = c.shell.modern.ui.as_mut().expect("UI");
    let screen = crate::hud_drive::game_screen(&mut shell.flow).expect("gameplay");
    let any: &mut dyn std::any::Any = screen;
    any.downcast_mut::<GamePlayScreen>()
        .expect("gameplay type")
        .recv_set_panel_visibility(&mut shell.ui, 7, true);
    assert!((camera(&c) - 1.0).abs() < 1e-6);

    c.choose(Interface::Modern);
    assert!(c.screen().fixed.is_none());
    assert_eq!(c.windows(), floating);
    assert_eq!(c.heard("said under the floating windows"), 1);
    assert_eq!(c.heard("said under the fixed panels"), 1);
    c.finish(&state);
}

/// Behaviour: panels.fixed.chosen-and-left-while-playing
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail interface data")]
fn a_player_who_starts_with_the_fixed_panels_enters_the_world_in_them() {
    let state = state("start");
    let mut c = Client::new(&state, Interface::Fixed);
    assert_eq!(c.shell.shown_interface(), Interface::Fixed);
    c.enter_the_world();
    assert!(c.screen().fixed.is_some());
    c.finish(&state);
}
