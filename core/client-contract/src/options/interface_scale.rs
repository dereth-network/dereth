//! The interface scale: how much larger than its own size the Classic, Fixed or Modern interface
//! is drawn, in whole steps, while the world keeps the screen's own pixels.
//!
//! It is this client's own option, not a retail one: those interfaces have one size, which is
//! small on a screen of many pixels. Horizon sizes itself and has a scale of its own, so its pages
//! leave the row out. Only a host whose window goes by its screen's own pixels offers the option:
//! it registers it as the client starts ([`register`]), and on a host that does not, the options
//! pages leave the row out too ([`super::sheet::Row::hosted`]) and the interface has its own size.
//!
//! A larger step leaves the interface a smaller screen to lay itself out on, so a window offers
//! only the steps that leave it [`SMALLEST`] ([`fits`]). A window too small for the player's step
//! draws the largest that fits ([`in_effect`]) and keeps the choice for when it fits again; the
//! page then lists the kept choice too, so it shows what the player chose. The client says what
//! its window's size is ([`set_window`]) and reads the choice every frame ([`chosen`]), so a
//! change applies at once.

use super::store::Choice;
use crate::view::PrefValue;

/// `[Display] InterfaceScale`: how large the interface is drawn, in percent of its own size.
pub const INTERFACE_SCALE: &str = crate::options::names::DISPLAY_INTERFACE_SCALE;

/// The option's caption, literal text: no string table has one.
pub const CAPTION: &str = "Interface Scale";

/// The steps, as how many times its own size the interface is drawn.
pub const STEPS: [u32; 3] = [1, 2, 3];

/// The screen a step must leave the interface, in the interface's own pixels: 1280 by 720, less
/// the tenth of its height that a maximized window gives to its title bar and the task bar. So a
/// 2560 by 1440 screen offers 200% and a 3840 by 2160 one 300%, maximized as well as full screen.
pub const SMALLEST: (u32, u32) = (1280, 648);

std::thread_local! {
    /// The client's window, in its own pixels; `None` before the client has said.
    static WINDOW: std::cell::Cell<Option<(u32, u32)>> = const { std::cell::Cell::new(None) };
}

/// A step in percent, as the store and the profile hold it.
fn percent(step: u32) -> i32 {
    i32::try_from(step.saturating_mul(100)).unwrap_or(100)
}

/// The step `percent` names, if it is one.
fn step(percent: i32) -> Option<u32> {
    STEPS.into_iter().find(|s| self::percent(*s) == percent)
}

/// Register the option in the option value store at 100%: what a host that offers it does as the
/// client starts, before the profile is read. A store that already has it keeps what it holds.
pub fn register() -> usize {
    usize::from(super::store::register_preference(
        INTERFACE_SCALE,
        PrefValue::Int(percent(1)),
        super::store::DataType::UInt,
    ))
}

/// Whether the host offers the option: whether it registered it.
#[must_use]
pub fn offered() -> bool {
    super::store::is_registered(INTERFACE_SCALE)
}

/// The step the player chose, whether or not the window has room for it: 1 until they choose, and
/// where the host does not offer the option.
#[must_use]
pub fn chosen() -> u32 {
    match super::store::inq_value(INTERFACE_SCALE) {
        Some(PrefValue::Int(v)) => step(v).unwrap_or(1),
        _ => 1,
    }
}

/// Whether a window `window` pixels across and down leaves the interface room at `step`: at its
/// own size, every window does.
#[must_use]
pub fn fits(step: u32, window: (u32, u32)) -> bool {
    step <= 1 || (window.0 / step >= SMALLEST.0 && window.1 / step >= SMALLEST.1)
}

/// The step drawn in a window of `window` pixels when the player chose `chosen`: the largest up
/// to it that fits.
#[must_use]
pub fn in_effect(chosen: u32, window: (u32, u32)) -> u32 {
    STEPS
        .into_iter()
        .filter(|s| *s <= chosen && fits(*s, window))
        .max()
        .unwrap_or(1)
}

/// Say what the client's window is, in its own pixels, for the steps a page offers.
pub fn set_window(window: (u32, u32)) {
    WINDOW.set(Some(window));
}

/// The value a word stands for: one of the steps in percent, with or without its sign. `None` for
/// another name or another word, which leaves the option as it was.
#[must_use]
pub fn parse_value(name: &str, raw: &str) -> Option<i32> {
    if !name.eq_ignore_ascii_case(INTERFACE_SCALE) {
        return None;
    }
    let percent: i32 = raw.trim().trim_end_matches('%').trim_end().parse().ok()?;
    step(percent).map(|_| percent)
}

/// The words for a value: the step in percent. `None` for any other name.
#[must_use]
pub fn convert_to_string(name: &str, v: &PrefValue) -> Option<String> {
    if !name.eq_ignore_ascii_case(INTERFACE_SCALE) {
        return None;
    }
    match v {
        PrefValue::Int(i) => Some(format!("{i}%")),
        _ => None,
    }
}

/// The steps a page offers: those the window has room for, and the player's own while it has not.
/// `None` for any other name.
#[must_use]
pub fn choice_rows(name: &str) -> Option<Vec<Choice>> {
    if !name.eq_ignore_ascii_case(INTERFACE_SCALE) {
        return None;
    }
    let (window, chosen) = (WINDOW.get(), chosen());
    Some(
        STEPS
            .into_iter()
            .filter(|s| *s == chosen || window.is_none_or(|w| fits(*s, w)))
            .map(|s| Choice {
                label: format!("{}%", percent(s)),
                value: percent(s),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::interface::Interface;
    use crate::options::{sheet, store};

    /// The Client Options page of `face`, as the preferences of its rows in order.
    fn client_page(face: Interface) -> Vec<&'static str> {
        sheet::rows_for(sheet::PageId::Client, face)
            .filter_map(sheet::Row::preference)
            .collect()
    }

    /// The words of the steps the page offers now.
    fn words() -> Vec<String> {
        store::choice_rows(INTERFACE_SCALE)
            .expect("the option is registered")
            .into_iter()
            .map(|c| c.label)
            .collect()
    }

    /// A host that offers the option has its row on the Classic, Fixed and Modern Client Options
    /// pages, Interface Scale, right after the interface's own row, at 100% until the player
    /// chooses and again after Defaults; Horizon's page, which has a scale of its own, never has
    /// it. A host that does not offer it has the row on no page and draws the interface at its
    /// own size.
    ///
    /// Behaviour: window.interface-scale.the-option-is-on-every-interface-of-a-fixed-size
    #[test]
    fn a_host_that_offers_the_scale_has_its_row_on_every_page_but_horizon_s() {
        store::init();
        assert!(!offered());
        assert_eq!(chosen(), 1);
        for face in Interface::ALL {
            assert!(!client_page(face).contains(&INTERFACE_SCALE), "{face:?}");
        }

        assert_eq!(register(), 1);
        assert_eq!(chosen(), 1);
        for face in Interface::ALL {
            let page = client_page(face);
            let restored = sheet::defaults(sheet::PageId::Client, face);
            let row = (
                INTERFACE_SCALE,
                crate::options::config::PrefValueConst::Int(100),
            );
            if face == Interface::Horizon {
                assert!(!page.contains(&INTERFACE_SCALE), "{page:?}");
                assert!(!restored.contains(&row));
                continue;
            }
            let at = page.iter().position(|p| *p == INTERFACE_SCALE);
            let interface = page
                .iter()
                .position(|p| *p == crate::options::interface::INTERFACE);
            assert_eq!(at, interface.map(|i| i + 1), "{face:?}: {page:?}");
            assert!(restored.contains(&row), "{face:?}");
        }
        let row = sheet::row_of_preference(sheet::PageId::Client, INTERFACE_SCALE).unwrap();
        assert_eq!(row.caption, "Interface Scale");
        assert_eq!(row.value, sheet::Value::Menu(INTERFACE_SCALE));
        store::clear();
    }

    /// The steps each screen has room for, full screen and maximized under a title bar and a task
    /// bar: 100% on every window, 200% from 2560 by 1440 and 300% from 3840 by 2160.
    ///
    /// Behaviour: window.interface-scale.a-window-offers-the-steps-it-has-room-for
    #[test]
    fn a_window_offers_the_steps_that_leave_the_interface_its_room() {
        store::init();
        register();
        for (window, offers) in [
            ((800, 600), &["100%"][..]),
            ((1920, 1080), &["100%"][..]),
            ((2559, 1440), &["100%"][..]),
            ((2560, 1440), &["100%", "200%"][..]),
            ((2560, 1361), &["100%", "200%"][..]),
            ((2560, 1200), &["100%"][..]),
            ((3440, 1440), &["100%", "200%"][..]),
            ((3840, 2160), &["100%", "200%", "300%"][..]),
            ((3840, 2004), &["100%", "200%", "300%"][..]),
        ] {
            set_window(window);
            assert_eq!(words(), offers, "{window:?}");
        }
        store::clear();
    }

    /// A window too small for the player's step draws the largest step it has room for, keeps the
    /// choice and still lists it, and draws the choice again once it has the room.
    ///
    /// Behaviour: window.interface-scale.a-window-too-small-for-the-choice-keeps-it
    #[test]
    fn a_smaller_window_draws_a_smaller_step_and_keeps_the_choice() {
        store::init();
        register();
        assert!(store::set_value(INTERFACE_SCALE, PrefValue::Int(300)));
        for (window, drawn, offers) in [
            ((3840, 2160), 3, &["100%", "200%", "300%"][..]),
            ((2560, 1440), 2, &["100%", "200%", "300%"][..]),
            ((1920, 1080), 1, &["100%", "300%"][..]),
            ((3840, 2160), 3, &["100%", "200%", "300%"][..]),
        ] {
            set_window(window);
            assert_eq!(in_effect(chosen(), window), drawn, "{window:?}");
            assert_eq!(chosen(), 3, "{window:?}");
            assert_eq!(words(), offers, "{window:?}");
        }
        assert_eq!(in_effect(2, (3840, 2160)), 2, "never more than the choice");
        store::clear();
    }

    /// The profile keeps the choice, written as its percent.
    ///
    /// Behaviour: window.interface-scale.the-option-is-on-every-interface-of-a-fixed-size
    #[test]
    fn the_profile_keeps_the_choice() {
        store::init();
        register();
        let ini = crate::persist::preferences::UserPreferences::parse(
            "[Display]\r\nInterfaceScale=200%\r\n",
        )
        .unwrap();
        store::load(&ini);
        assert_eq!(chosen(), 2);
        let text = store::save().to_text();
        assert!(text.contains("InterfaceScale=200%"), "{text}");
        store::clear();
    }

    /// The words the option reads and writes are its three steps in percent.
    ///
    /// Behaviour: none (the option's own spelling).
    #[test]
    fn a_step_reads_and_writes_as_its_percent() {
        assert_eq!(parse_value(INTERFACE_SCALE, "200"), Some(200));
        assert_eq!(parse_value(INTERFACE_SCALE, " 300 % "), Some(300));
        assert_eq!(parse_value(INTERFACE_SCALE, "150"), None);
        assert_eq!(parse_value(INTERFACE_SCALE, "large"), None);
        assert_eq!(parse_value("Display.RenderScale", "200"), None);
        assert_eq!(
            convert_to_string(INTERFACE_SCALE, &PrefValue::Int(300)).as_deref(),
            Some("300%")
        );
        assert_eq!(convert_to_string("Other.Name", &PrefValue::Int(300)), None);
    }
}
