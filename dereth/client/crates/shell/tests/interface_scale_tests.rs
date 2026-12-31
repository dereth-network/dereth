//! The interface drawn larger than its own size, through the whole client on a window of 3840 by
//! 2160: the pointer lands on what it points at in every interface, the camera turns as far for
//! the same movement of the mouse, and the modern interface's windows have places of their own at
//! each step, on the screen, with the ones the player left at 100% there when they come back.
//! Fixture: the retail dats, with no server, at the gameplay screen, on a presentation that draws
//! nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::*;
use crate::{
    app::CoreApp,
    platform::{host::NullHost, keys::MouseButton, window::HostEvent},
};
use dereth_client_contract::options::{
    interface::{Interface, INTERFACE},
    interface_scale::INTERFACE_SCALE,
    store,
};
use dereth_client_contract::PrefValue;
use dereth_protocol::property::{
    BaseProperty, BasePropertyValue, PackObjPropertyCollection, PropertyCollection,
};
use dereth_ui::{Box2D, ElementId};
use dereth_ui_screens::hud::floaty::GAMEPLAY_WINDOWS;
use dereth_ui_screens::screens::gameplay::{window, GamePlayScreen};

const WINDOW: (u32, u32) = (3840, 2160);

/// The names of a character's record of its windows, and of one window's place in it.
mod placement {
    pub const ARRAY: u32 = 0x1000_008C;
    pub const X: u32 = 0x1000_0086;
    pub const Y: u32 = 0x1000_0087;
    pub const WIDTH: u32 = 0x1000_0088;
    pub const HEIGHT: u32 = 0x1000_0089;
}

type Places = BTreeMap<ElementId, Box2D>;

struct Client {
    app: CoreApp<NullHost>,
    shell: ClientShell<NullHost>,
}

impl Client {
    /// The client before the world in `interface`, its settings in `folder`, with the interface
    /// scale those settings hold.
    fn new(folder: &Path, interface: Interface) -> Self {
        Self::drawing(folder, interface, |w, h| {
            Box::new(crate::present::NullPresentation::new(w, h))
        })
    }

    /// [`Self::new`], drawing with what `make` makes.
    fn drawing(
        folder: &Path,
        interface: Interface,
        make: fn(u32, u32) -> Box<dyn crate::present::ClientPresentation>,
    ) -> Self {
        let cfg = dereth_client_runtime::config::Config {
            headless: true,
            connect: false,
            sound: false,
            world: false,
            width: WINDOW.0,
            height: WINDOW.1,
            dat_dir: dereth_dat::testing::dat_dir(),
            preferences_file: folder.join("UserPreferences.ini"),
            new_player_interface: Some(interface),
            ..Default::default()
        };
        let mut app = CoreApp::<NullHost>::bring_up_with_store(
            cfg,
            None,
            |_| {
                Ok(dereth_client_runtime::app::Platform::headless(
                    WINDOW.0, WINDOW.1,
                ))
            },
            move |_, _, _, _| Ok(make(WINDOW.0, WINDOW.1)),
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

    /// Into the world as Kupo of Frostfell, whose record of windows is `record`.
    fn enter(&mut self, record: &[(u32, Box2D)]) {
        let host = self.app.probe_mut().host_state_mut();
        host.entered_character = Some("Kupo".to_owned());
        host.world_name = Some("Frostfell".to_owned());
        let description = dereth_protocol::login::LoginPlayerDescription {
            player_module: module(record),
            ..Default::default()
        };
        self.app.apply_hud_events(
            &mut self.shell,
            &[
                dereth_client_net::client_session::SessionEvent::PlayerDescription(Box::new(
                    description,
                )),
            ],
        );
        self.app.note_player_description();
        self.ui().queue(dereth_ui::framework::mode::GAME_PLAY);
        self.frames(6);
        assert!(!self.app.auto_layout_pending(), "the layout was looked for");
    }

    fn ui(&mut self) -> &mut crate::ui::UiShell {
        self.shell.modern.ui.as_mut().expect("UI")
    }

    fn screen(&mut self) -> &mut GamePlayScreen {
        let shell = self.shell.modern.ui.as_mut().expect("UI");
        let screen = crate::hud_drive::game_screen(&mut shell.flow).expect("gameplay");
        let any: &mut dyn std::any::Any = screen;
        any.downcast_mut::<GamePlayScreen>().expect("gameplay type")
    }

    fn handle(&mut self, w: ElementId) -> dereth_ui::ElemHandle {
        let root = self.screen().root().expect("the screen");
        let ui = &self.ui().ui;
        ui.get_child_recursive(root, w).expect("the window")
    }

    /// The number `w` has in a character's record.
    fn number(&mut self, w: ElementId) -> u32 {
        self.screen().window_id_of(w)
    }

    /// Where every movable window the interface has is.
    fn places(&mut self) -> Places {
        let root = self.screen().root().expect("the screen");
        let ui = &self.ui().ui;
        GAMEPLAY_WINDOWS
            .iter()
            .filter_map(|w| {
                let h = ui.get_child_recursive(root, w.element)?;
                Some((w.element, ui.screen_box(h)))
            })
            .collect()
    }

    fn put(&mut self, w: ElementId, x: i32, y: i32, size: Option<(i32, i32)>) {
        let h = self.handle(w);
        let ui = &mut self.ui().ui;
        if let Some((width, height)) = size {
            ui.resize_to(h, width, height);
        }
        ui.move_to(h, x, y);
        self.frames(2);
    }

    fn scale(&mut self, percent: i32) {
        store::set_value(INTERFACE_SCALE, PrefValue::Int(percent));
        self.frames(2);
        let step = u32::try_from(percent / 100).expect("a step");
        assert_eq!(self.app.present.interface_scale(), step);
        assert_eq!(
            self.app.present.size(),
            (WINDOW.0 / step, WINDOW.1 / step),
            "the size the interface is laid out at"
        );
    }

    /// The window has a size of `w` by `h` from here on, in which the interface is drawn `step`
    /// times its own size, with every window of it on its screen.
    #[track_caller]
    fn resize(&mut self, (w, h): (u32, u32), step: u32) {
        let resized = dereth_client_runtime::platform::window::HostEvent::Resized {
            width: w,
            height: h,
        };
        self.app.handle_window_event(&mut self.shell, &resized, 0);
        self.frames(2);
        assert_eq!(self.app.present.interface_scale(), step, "in {w} by {h}");
        all_inside(&self.places(), self.app.present.size());
    }

    fn choose(&mut self, interface: Interface) {
        store::set_value(INTERFACE, PrefValue::Int(interface.value()));
        self.frames(4);
        assert_eq!(self.shell.shown_interface(), interface);
    }

    /// The classic interface shown, over the early portal its tests read.
    fn classic(&mut self, folder: &Path) {
        struct Fonts;
        impl dereth_classic_dat::fonts::FontSource for Fonts {
            fn rasterize(
                &self,
                _: &dereth_classic_dat::fonts::FontSpec,
            ) -> Result<dereth_classic_dat::fonts::FontAtlas, String> {
                Ok(Default::default())
            }
        }
        let portal =
            PathBuf::from(std::env::var_os("DERETH_CLASSIC_PORTAL").expect("classic portal"));
        let art = std::sync::Arc::new(
            dereth_classic_ui::art::ClassicArt::new(
                dereth_classic_dat::ClassicPortal::open(&portal).unwrap(),
                &Fonts,
            )
            .unwrap(),
        );
        let mut ui = dereth_classic_ui::runtime::ClassicUi::new(
            dereth_classic_ui::resources::Resources::new(
                art,
                Err("World creation tables unavailable".into()),
                None,
            ),
            dereth_classic_ui::art::ClassicPaths {
                state: folder.join("classic"),
            },
            dereth_classic_ui::panels::factory,
            WINDOW,
        );
        ui.start(&mut self.app.ui_context())
            .expect("the classic interface starts");
        self.shell.classic.ui = Some(ui);
        self.choose(Interface::Classic);
    }

    /// The character's record of its windows, as the client holds it to send.
    fn record(&self) -> dereth_ui_screens::hud::floaty::WindowPlacements {
        self.app.hud.placements.clone()
    }

    fn send(&mut self, event: HostEvent) {
        self.shell.queue_window_event(event);
        self.frames(1);
    }

    /// The pointer to the middle of `w` as the window shows it.
    fn point_at(&mut self, w: ElementId) {
        let h = self.handle(w);
        let b = self.ui().ui.screen_box(h);
        let k = self.app.present.pointer_scale();
        self.send(HostEvent::CursorMoved {
            x: f64::from(b.x0 + b.x1 + 1) / 2.0 * k.0,
            y: f64::from(b.y0 + b.y1 + 1) / 2.0 * k.1,
        });
    }

    fn click(&mut self) {
        for pressed in [true, false] {
            self.send(HostEvent::MouseInput {
                button: MouseButton::Left,
                pressed,
            });
        }
        self.frames(2);
    }

    fn shows(&mut self, w: ElementId) -> bool {
        let h = self.handle(w);
        self.ui().ui.is_visible(h)
    }

    fn finish(self) {
        let Self { app, mut shell } = self;
        app.shutdown(&mut shell);
        store::clear();
    }
}

/// A character's options whose record of windows places each numbered window at its box.
fn module(record: &[(u32, Box2D)]) -> dereth_protocol::login::PlayerModule {
    let property = |name, value| {
        let value = Some(value);
        (name, BaseProperty { name, value })
    };
    let rows = (1..=record.iter().map(|(n, _)| *n).max().unwrap_or(0))
        .map(|n| {
            let mut fields = PropertyCollection::default();
            if let Some((_, b)) = record.iter().find(|(id, _)| *id == n) {
                for (name, v) in [
                    (placement::X, b.x0),
                    (placement::Y, b.y0),
                    (placement::WIDTH, b.width()),
                    (placement::HEIGHT, b.height()),
                ] {
                    let v = BasePropertyValue::Integer(v);
                    fields.entries.push(property(name, v));
                }
            }
            property(placement::ARRAY, BasePropertyValue::Struct(fields)).1
        })
        .collect();
    let mut properties = PropertyCollection::default();
    let rows = BasePropertyValue::Array(rows);
    properties.entries.push(property(placement::ARRAY, rows));
    dereth_protocol::login::PlayerModule {
        option_flags: dereth_protocol::login::player_module_flags::GAMEPLAY_OPTIONS,
        gameplay_options: Some(PackObjPropertyCollection {
            version: PackObjPropertyCollection::CORE_VERSION,
            properties,
        }),
        ..Default::default()
    }
}

/// A new folder for the settings of the test `name`, with the interface scale in them.
fn folder(name: &str, percent: i32) -> PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "dereth-interface-scale-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a scratch folder");
    keep(&folder, percent);
    folder
}

/// The profile in `folder` holds `percent` from here on.
fn keep(folder: &Path, percent: i32) {
    let text = format!("[Display]\r\nInterfaceScale={percent}\r\n");
    std::fs::write(folder.join("UserPreferences.ini"), text).expect("a profile");
}

/// Every window is wholly on the screen the interface is laid out at `percent`.
#[track_caller]
fn all_on_the_screen(places: &Places, percent: i32) {
    let step = u32::try_from(percent / 100).expect("a step");
    all_inside(places, (WINDOW.0 / step, WINDOW.1 / step));
}

/// Every window is wholly on a screen of `size`.
#[track_caller]
fn all_inside(places: &Places, size: (u32, u32)) {
    let side = |v: u32| i32::try_from(v).expect("a side");
    let (w, h) = (side(size.0), side(size.1));
    for (id, b) in places {
        assert!(
            b.x0 >= 0 && b.y0 >= 0 && b.x1 < w && b.y1 < h,
            "{id:?} is at {b:?} on a screen of {w} by {h}"
        );
    }
}

/// Behaviour: window.interface-scale.saved-windows-stay-on-the-screen
///
/// A player who has spread their windows over the large screen chooses 200% and 300%: every
/// window is on the smaller screens, the character's record of them is as it was, and 100% again
/// has every one of them exactly where it was. What the player moves at 200% is there when they
/// come back to 200%, and changes nothing at 100%.
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail interface data")]
fn windows_placed_at_one_scale_are_on_the_screen_at_the_others_and_back_exactly() {
    let folder = folder("live", 100);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&[]);
    c.put(window::TOOLBAR, 3400, 1980, None);
    c.put(window::RADAR, 3690, 1200, None);
    c.put(window::MAIN_CHAT, 2500, 1500, Some((1100, 420)));
    c.put(window::SIDE_VITALS, 3600, 40, None);
    c.put(window::PANEL_STACK, 3500, 700, None);
    c.put(ElementId(0x1000_0505), 3000, 1700, Some((500, 300)));
    let whole = c.places();
    let record = c.record();
    assert!(
        !record.rows.is_empty(),
        "the toolbar's move is on the record"
    );

    for percent in [200, 300] {
        c.scale(percent);
        all_on_the_screen(&c.places(), percent);
        assert_eq!(c.record(), record, "{percent}%: the record is as it was");
        c.scale(100);
        assert_eq!(c.places(), whole, "back from {percent}%");
        assert_eq!(c.record(), record);
    }
    let files = std::fs::read_dir(&folder).expect("the folder");
    let mut names = files.map(|f| f.expect("a file").file_name());
    assert!(
        names.all(|n| !n.to_string_lossy().starts_with("UI-")),
        "nothing was moved at a larger scale, so nothing is kept for one"
    );

    c.scale(200);
    c.put(window::TOOLBAR, 40, 30, None);
    c.put(window::MAIN_CHAT, 300, 400, Some((400, 200)));
    let half = c.places();
    assert_eq!(c.record(), record, "moved at 200%, the record is as it was");
    c.scale(300);
    c.scale(100);
    assert_eq!(c.places(), whole);
    c.put(window::RADAR, 5, 5, None);
    assert_ne!(c.record(), record, "at 100% a move is on the record again");
    c.scale(200);
    assert_eq!(c.places(), half, "as they were left at 200%");
    c.finish();
    let _ = std::fs::remove_dir_all(folder);
}

/// Behaviour: window.interface-scale.saved-windows-stay-on-the-screen
/// Behaviour: window.interface-scale.a-window-too-small-for-the-choice-keeps-it
///
/// The window shrinks under a player at 300% until the interface is at its own size in it, and
/// shrinks once more. Every window is on the screen at each size, the character's record is as it
/// was, and in the large window 300% and 100% each have their windows exactly where they were,
/// but for the one the player moved in the small window.
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail interface data")]
fn a_window_that_was_small_for_a_while_gives_every_window_its_place_back() {
    let folder = folder("shrunk", 100);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&[]);
    c.put(window::RADAR, 2900, 680, None);
    c.put(window::MAIN_CHAT, 200, 700, Some((1700, 900)));
    c.put(window::TOOLBAR, 3400, 1980, None);
    let whole = c.places();
    let record = c.record();
    c.scale(300);
    c.put(window::RADAR, 500, 300, None);
    let large = c.places();

    for (size, step) in [((2560, 1440), 2), ((1600, 900), 1), ((1500, 800), 1)] {
        c.resize(size, step);
        assert_eq!(c.record(), record, "in {size:?}");
    }
    c.resize(WINDOW, 3);
    assert_eq!(c.places(), large);
    c.resize((3840, 1950), 3);
    c.resize(WINDOW, 3);
    assert_eq!(c.places(), large, "after another size at the same step");
    c.scale(100);
    assert_eq!(c.places(), whole);
    assert_eq!(c.record(), record);

    c.scale(300);
    c.resize((1600, 900), 1);
    let toolbar = c.places()[&window::TOOLBAR];
    c.put(window::TOOLBAR, 10, 20, None);
    c.resize(WINDOW, 3);
    c.scale(100);
    let mut moved = whole.clone();
    let (w, h) = (toolbar.width(), toolbar.height());
    moved.insert(window::TOOLBAR, Box2D::from_xywh(10, 20, w, h));
    assert_eq!(c.places(), moved);
    c.finish();
    let _ = std::fs::remove_dir_all(folder);
}

/// Behaviour: window.interface-scale.saved-windows-stay-on-the-screen
///
/// A character whose record places windows at the far corner of the large screen enters the world
/// at 200%: they are on the screen, and the record is not written. A window moved then is there
/// the next time the character enters at 200%, and at 100% the record's places are used exactly.
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail interface data")]
fn a_character_enters_at_a_larger_scale_with_its_windows_on_the_screen_and_its_record_kept() {
    let folder = folder("entry", 100);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&[]);
    let own = c.places();
    let numbers = [window::TOOLBAR, window::RADAR].map(|w| c.number(w));
    c.finish();
    let at = |w, x, y| {
        let b: Box2D = own[&w];
        Box2D::from_xywh(x, y, b.width(), b.height())
    };
    let (toolbar, radar) = (
        at(window::TOOLBAR, 3400, 1980),
        at(window::RADAR, 3650, 1900),
    );
    let record = [(numbers[0], toolbar), (numbers[1], radar)];

    // At 100% the record's places are used: what a client with no such option does.
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&record);
    let whole = c.places();
    assert_eq!(
        (whole[&window::TOOLBAR], whole[&window::RADAR]),
        (toolbar, radar)
    );
    c.finish();

    keep(&folder, 200);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&record);
    assert_eq!(c.app.present.size(), (1920, 1080));
    let first = c.places();
    all_on_the_screen(&first, 200);
    let written = c.record();
    let b = first[&window::TOOLBAR];
    assert_eq!(
        (1920 - 1 - b.x1, 1080 - 1 - b.y1),
        (3840 - 1 - toolbar.x1, 2160 - 1 - toolbar.y1),
        "as far from the corner as it was"
    );
    c.put(window::TOOLBAR, 60, 70, None);
    let moved = c.places();
    assert_eq!(c.record(), written, "the record is not written");
    // At its own size for the first time since it entered: as an entry at 100% has them.
    c.scale(100);
    assert_eq!(c.places(), whole);
    c.finish();

    keep(&folder, 200);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&record);
    assert_eq!(c.places(), moved, "the next time at 200%");
    c.finish();
    keep(&folder, 100);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&record);
    assert_eq!(c.places(), whole, "the next time at 100%");
    c.finish();
    let _ = std::fs::remove_dir_all(folder);
}

/// Behaviour: window.interface-scale.saved-windows-stay-on-the-screen
///
/// A layout the player saved at 100%, for their screen or by name, is carried to the screen of a
/// larger scale; one saved at that scale is that scale's own, and the first file is not written.
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail interface data")]
fn a_layout_saved_at_one_scale_loads_on_the_screen_at_another() {
    use dereth_client_runtime::interaction::UiLayoutCommand as Command;
    let folder = folder("files", 100);
    let profile = folder.join("UserPreferences.ini");
    let run = |c: &mut Client, command| {
        let modern = &mut c.shell.modern;
        <ModernFrontEnd as FrontEnd<NullHost>>::run_ui_layout_commands(
            modern,
            &profile,
            "Kupo",
            "Frostfell",
            vec![command],
        );
        c.frames(1);
    };
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&[]);
    c.put(window::MAIN_CHAT, 3300, 1900, Some((520, 240)));
    c.put(window::STACKED_VITALS, 3400, 20, None);
    let whole = c.places();
    run(&mut c, Command::Save("#auto".into()));
    run(&mut c, Command::Save("mine".into()));
    c.finish();
    let auto = folder.join("UI-Kupo-Frostfell-2160-3840.txt");
    let saved = std::fs::read(&auto).expect("the automatic file");
    let named = std::fs::read(folder.join("mine.txt")).expect("the named file");

    keep(&folder, 200);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&[]);
    let carried = c.places();
    all_on_the_screen(&carried, 200);
    assert_eq!(
        carried[&window::MAIN_CHAT],
        Box2D::from_xywh(1920 - (3840 - 3300), 1080 - (2160 - 1900), 520, 240)
    );
    c.put(window::MAIN_CHAT, 10, 10, None);
    run(&mut c, Command::Load("mine".into()));
    assert_eq!(c.places(), carried, "by name");
    c.put(window::MAIN_CHAT, 20, 30, None);
    let own = c.places();
    run(&mut c, Command::Save("mine".into()));
    run(&mut c, Command::Save("#auto".into()));
    c.put(window::MAIN_CHAT, 500, 500, None);
    run(&mut c, Command::Load("mine".into()));
    assert_eq!(c.places(), own, "this scale's own");
    c.scale(100);
    assert_eq!(c.places(), whole);
    c.finish();
    assert_eq!(std::fs::read(&auto).expect("still there"), saved);
    let still = std::fs::read(folder.join("mine.txt")).expect("still there");
    assert_eq!(still, named);

    keep(&folder, 200);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&[]);
    assert_eq!(c.places(), own, "the automatic file saved at 200%");
    c.finish();
    let _ = std::fs::remove_dir_all(folder);
}

/// Behaviour: window.interface-scale.saved-windows-stay-on-the-screen
///
/// The fixed panels fill the smaller screen as they fill any, their floating chats on it, and
/// an interface chosen while playing finds its windows as they should be at the scale it is at.
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail interface data")]
fn fixed_panels_and_a_change_of_interface_keep_the_windows_on_the_screen() {
    let folder = folder("fixed", 100);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&[]);
    let chat = ElementId(0x1000_0505);
    c.put(chat, 3000, 1700, Some((500, 300)));
    c.put(window::TOOLBAR, 3400, 1980, None);
    let floating = c.places();
    c.choose(Interface::Fixed);
    let whole = c.places();
    c.scale(200);
    let there = c.places();
    let view = there[&window::SMART_BOX];
    assert_eq!((view.x0, view.width()), (0, 1920), "as wide as the screen");
    assert!(there[&chat].x1 < 1920 && there[&chat].y1 < 1080);
    c.scale(100);
    assert_eq!(c.places(), whole);
    c.scale(200);
    c.choose(Interface::Modern);
    all_on_the_screen(&c.places(), 200);
    c.scale(100);
    assert_eq!(
        c.places()[&window::TOOLBAR],
        floating[&window::TOOLBAR],
        "where the record has it"
    );
    c.finish();
    let _ = std::fs::remove_dir_all(folder);
}

/// Behaviour: window.interface-scale.the-pointer-lands-where-it-points
///
/// A click where the window shows the inventory button opens the inventory in the modern
/// interface and in the fixed panels, at every step; and a window dragged by its frame goes where
/// the pointer does.
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail interface data")]
fn a_click_lands_on_what_the_window_shows_under_the_pointer_at_every_step() {
    let folder = folder("click", 100);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&[]);
    for interface in [Interface::Modern, Interface::Fixed] {
        if c.shell.shown_interface() != interface {
            c.choose(interface);
        }
        for percent in [100, 200, 300] {
            c.scale(percent);
            for open in [true, false] {
                c.point_at(dereth_ui_screens::toolbar::INVENTORY_BUTTON);
                c.click();
                assert_eq!(
                    c.shows(window::INVENTORY_PAGE),
                    open,
                    "{interface:?} at {percent}%"
                );
            }
        }
    }
    c.finish();
    let _ = std::fs::remove_dir_all(folder);
}

/// Behaviour: window.interface-scale.the-pointer-lands-where-it-points
///
/// Turning the camera with the mouse turns it as far at 200% and 300% as at 100% for the same
/// movement of the pointer in the window.
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail interface data")]
fn the_camera_turns_as_far_for_a_movement_of_the_mouse_at_every_step() {
    let folder = folder("look", 100);
    let mut c = Client::drawing(&folder, Interface::Modern, |w, h| {
        Box::new(dereth_client_runtime::sim_present::SimPresentation::new(
            w, h,
        ))
    });
    c.enter(&[]);
    let store = std::sync::Arc::clone(c.app.probe().dat_store());
    let cfg = dereth_client_runtime::scene::SceneConfig {
        land_radius: 0,
        scenery_radius: 0,
        ..Default::default()
    };
    c.app
        .probe_mut()
        .load_world(&store, cfg)
        .expect("a world with a body");
    c.app.orbit = Some(dereth_client_runtime::orbit::OrbitSettings::default());
    c.frames(2);
    let mut turns = Vec::new();
    for percent in [100, 200, 300] {
        c.scale(percent);
        c.app.mouse_look_button(true);
        let k = c.app.present.pointer_scale();
        let mut yaws = [1200.0, 1260.0].map(|x| {
            let mut cx = c.app.ui_context();
            cx.cursor_moved(x / k.0, 900.0 / k.1);
            cx.orbit_camera().expect("a body").yaw
        });
        c.app.mouse_look_button(false);
        c.frames(1);
        yaws.sort_by(f32::total_cmp);
        turns.push(yaws[1] - yaws[0]);
    }
    assert!(turns[0] > 0.01, "the camera turned");
    for turned in &turns[1..] {
        assert!((turned - turns[0]).abs() < 1e-5, "{turns:?}");
    }
    c.finish();
    let _ = std::fs::remove_dir_all(folder);
}

/// Behaviour: window.interface-scale.the-option-is-on-every-interface-of-a-fixed-size
///
/// Horizon, which sizes itself, is laid out over the whole window whatever the option holds, and
/// the modern interface comes back from it at the player's scale with its windows as they were.
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail interface data")]
fn horizon_is_drawn_at_its_own_size_whatever_the_option_holds() {
    let folder = folder("horizon", 200);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&[]);
    c.put(window::MAIN_CHAT, 700, 300, None);
    let half = c.places();
    c.choose(Interface::Horizon);
    c.frames(2);
    assert_eq!(c.app.present.size(), WINDOW);
    assert_eq!(c.app.present.interface_scale(), 1);
    c.choose(Interface::Modern);
    c.frames(2);
    assert_eq!(c.app.present.size(), (1920, 1080));
    assert_eq!(c.places(), half);
    c.finish();
    let _ = std::fs::remove_dir_all(folder);
}

/// Behaviour: window.interface-scale.the-pointer-lands-where-it-points
/// Behaviour: window.interface-scale.a-choice-applies-at-once-and-the-world-keeps-its-pixels
///
/// The classic interface lays itself out over the smaller screen of the step the frame it is
/// chosen, with the pointer where the window has it.
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail interface data")]
fn the_classic_interface_lays_itself_out_and_is_pointed_at_on_the_smaller_screen() {
    let folder = folder("classic", 100);
    let mut c = Client::new(&folder, Interface::Modern);
    c.enter(&[]);
    c.classic(&folder);
    for percent in [100_u32, 200, 300, 100] {
        c.scale(i32::try_from(percent).expect("a step"));
        let ui = c.shell.classic.ui.as_ref().expect("the classic interface");
        let size = (WINDOW.0 * 100 / percent, WINDOW.1 * 100 / percent);
        assert_eq!(ui.desktop.layout().size, size, "{percent}%");
        c.send(HostEvent::CursorMoved {
            x: 3000.0,
            y: 1800.0,
        });
        let input = c.shell.shared.input.as_ref().expect("device input");
        let at = [3000, 1800].map(|v| v * 100 / i32::try_from(percent).expect("a step"));
        assert_eq!(input.mouse_pos(), (at[0], at[1]), "{percent}%");
    }
    c.finish();
    let _ = std::fs::remove_dir_all(folder);
}
