//! A game played on without its window: what the interface reads again as it comes back, and what a
//! first window brings to a game that began without one.

use super::*;
use dereth_client_contract::options::character_settings::USE_CHARACTER_SETTINGS;
use dereth_client_contract::options::names::{AMBIENT_SOUND_VOLUME, SOUND_VOLUME};
use dereth_client_contract::options::store::{self, DisplayMode};
use dereth_client_contract::PrefValue;

/// The interface that comes back reads its options from the player's file. What the character set
/// of its own since it entered is there by then, and nothing another client saved in between is
/// put back.
///
/// Behaviour: options.client-page.a-character-has-settings-of-its-own
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "needs the retail dats (clients/00.00.11.6096): --features retail-dats"
)]
fn options_set_before_the_window_closed_are_there_when_another_opens() {
    let folder = std::env::temp_dir().join(format!("options-kept-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let dats = bulk_patch::retail_store();
    let mut app = bulk_patch::app(&dats, &folder, folder.join("overlay"), false);
    let profile = app.cfg.preferences_file.clone();
    let shared =
        |ambient: &str| format!("[Sound]\r\nSoundVolume=0.90\r\nAmbientSoundVolume={ambient}\r\n");
    std::fs::write(&profile, shared("0.80")).unwrap();
    store::init();
    app.start_preferences();
    app.settings_follow(Some("Asha".into()), "Frostfell");
    assert!(store::set_value(
        USE_CHARACTER_SETTINGS,
        PrefValue::Bool(true)
    ));
    assert!(store::set_value(SOUND_VOLUME, PrefValue::Float(0.3)));
    // Another client changes a setting everyone shares.
    std::fs::write(&profile, shared("0.40")).unwrap();
    assert!(app.save_options());
    store::init();
    app.start_preferences();
    app.settings_follow(Some("Asha".into()), "Frostfell");
    for (name, value) in [(SOUND_VOLUME, 0.3), (AMBIENT_SOUND_VOLUME, 0.4)] {
        assert_eq!(
            store::inq_value(name),
            Some(PrefValue::Float(value)),
            "{name}"
        );
    }
    app.cfg.preferences_file = std::path::PathBuf::new();
    assert!(
        !app.save_options(),
        "a run without a file keeps them itself"
    );
    store::clear();
    let _ = std::fs::remove_dir_all(&folder);
}

/// A window on a screen with one mode that no table of ours has.
#[derive(Debug)]
struct Wide;

impl crate::platform::window::WindowHost for Wide {
    fn has_window(&self) -> bool {
        true
    }
    fn client_size(&self) -> (u32, u32) {
        (3440, 1440)
    }
    fn screen_metrics(&self, _: (i32, i32, i32)) -> dereth_client_contract::window::ScreenMetrics {
        crate::platform::window::headless_screen_metrics()
    }
    fn display_modes(&self) -> Vec<DisplayMode> {
        vec![DisplayMode {
            width: 3440,
            height: 1440,
            refresh_rate: 0,
            bits_per_pixel: 32,
        }]
    }
}

/// A game that began without a window has the first one's screen sizes on its options page, at the
/// one the player saved.
///
/// Behaviour: options.classic.resolution-follows-the-live-display
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "needs the retail dats (clients/00.00.11.6096): --features retail-dats"
)]
fn the_first_window_of_a_game_brings_its_screens_sizes_and_the_saved_one() {
    let folder = std::env::temp_dir().join(format!("first-window-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let dats = bulk_patch::retail_store();
    let mut app = bulk_patch::app(&dats, &folder, folder.join("overlay"), false);
    std::fs::write(
        &app.cfg.preferences_file,
        "[Display]\r\nResolution=3440x1440\r\n",
    )
    .unwrap();
    store::init();
    app.start_preferences();
    let wide = (3440 << 16) | 1440;
    let offered = || {
        store::display_choices(store::DISPLAY_RESOLUTION)
            .iter()
            .any(|c| c.value == wide)
    };
    assert!(!offered());
    app.window = Box::new(Wide);
    app.offer_window_options();
    assert!(offered());
    assert_eq!(
        store::inq_value(store::DISPLAY_RESOLUTION),
        Some(PrefValue::Int(wide))
    );
    // A second window changes nothing the player has set since.
    let other = PrefValue::Int((800 << 16) | 600);
    assert!(store::set_value(store::DISPLAY_RESOLUTION, other.clone()));
    app.offer_window_options();
    assert_eq!(store::inq_value(store::DISPLAY_RESOLUTION), Some(other));
    store::clear();
    let _ = std::fs::remove_dir_all(&folder);
}

/// A window the player sizes, and the size it was asked for.
#[derive(Debug)]
struct Sized(std::rc::Rc<std::cell::Cell<Option<(u32, u32)>>>);

impl crate::platform::window::WindowHost for Sized {
    fn has_window(&self) -> bool {
        true
    }
    fn client_size(&self) -> (u32, u32) {
        (1024, 768)
    }
    fn screen_metrics(&self, _: (i32, i32, i32)) -> dereth_client_contract::window::ScreenMetrics {
        crate::platform::window::headless_screen_metrics()
    }
    fn player_sizes_window(&self) -> bool {
        true
    }
    fn largest_client_size(&self) -> Option<(u32, u32)> {
        Some((1920, 1000))
    }
    fn request_inner_size(&self, width: u32, height: u32) -> (u32, u32) {
        self.0.set(Some((width, height)));
        (width, height)
    }
}

/// A game that began without a window has its first one at the size the player's last one closed
/// at, cut to the screen it opens on.
///
/// Behaviour: presentation.window.the-window-opens-at-the-size-it-closed-at
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "needs the retail dats (clients/00.00.11.6096): --features retail-dats"
)]
fn the_first_window_of_a_game_opens_at_the_size_the_last_one_closed_at() {
    let folder = std::env::temp_dir().join(format!("first-size-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let dats = bulk_patch::retail_store();
    let mut app = bulk_patch::app(&dats, &folder, folder.join("overlay"), false);
    std::fs::write(
        &app.cfg.preferences_file,
        "[Display]\r\nWindowSize=1150x1100\r\n",
    )
    .unwrap();
    store::init();
    app.start_preferences();
    app.use_forced_resolution = false;
    let resolution = app.cfg.display.resolution;
    app.unforced_resolution = (resolution >> 16, resolution & 0xFFFF);
    let asked = std::rc::Rc::default();
    app.take_window(&mut NullShell, Box::new(Sized(std::rc::Rc::clone(&asked))));
    assert_eq!(asked.get(), Some((1150, 1000)));
    store::clear();
    let _ = std::fs::remove_dir_all(&folder);
}

/// A window that writes down what its title is changed to.
#[derive(Debug)]
struct Titled(std::rc::Rc<std::cell::RefCell<Vec<String>>>);

impl crate::platform::window::WindowHost for Titled {
    fn has_window(&self) -> bool {
        true
    }
    fn client_size(&self) -> (u32, u32) {
        (800, 600)
    }
    fn screen_metrics(&self, _: (i32, i32, i32)) -> dereth_client_contract::window::ScreenMetrics {
        crate::platform::window::headless_screen_metrics()
    }
    fn set_title(&self, title: &str) {
        self.0.borrow_mut().push(title.to_owned());
    }
}

/// A window keeps the title its program opened it with (the world builder's has its own) until
/// there is a character to name, or it only shows the session.
///
/// Behaviour: presentation.window.the-title-names-the-account-as-it-was-typed
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "needs the retail dats (clients/00.00.11.6096): --features retail-dats"
)]
fn a_window_keeps_its_programs_title_until_there_is_something_to_say() {
    let folder = std::env::temp_dir().join(format!("window-title-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let dats = bulk_patch::retail_store();
    let mut app = bulk_patch::app(&dats, &folder, folder.join("overlay"), false);
    let said = std::rc::Rc::default();
    app.window = Box::new(Titled(std::rc::Rc::clone(&said)));
    app.keep_title();
    assert_eq!(*said.borrow(), Vec::<String>::new());
    app.watching = true;
    app.keep_title();
    app.watching = false;
    app.keep_title();
    let plain = app.cfg.window_title();
    let shows = app.cfg.window_title_in_world("", true);
    assert_eq!(*said.borrow(), [shows, plain]);
    let _ = std::fs::remove_dir_all(&folder);
}
