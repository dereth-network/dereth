//! The drawn world map: whether a map page shows the world drawn from its land in place of the
//! game's own map.
//!
//! This is this client's own option, not a retail one: [`DRAWN_MAP`] is a boolean in the option
//! value store ([`crate::options::store::init`]), off at first, saved in the profile like any
//! other. The pages of the modern, fixed and classic interfaces have it; Horizon's map is always
//! the drawn one. A page shows the drawn map once it is ready, and the game's until then.

use crate::view::PrefValue;

/// `[UI] DrawnMap`: whether the map page shows the drawn map.
pub const DRAWN_MAP: &str = crate::options::names::DRAWN_MAP;

/// The option's caption, literal text: no string table has one.
pub const CAPTION: &str = "Drawn World Map";

/// What the option does, where a page explains it.
pub const NOTE: &str = "Shows a map drawn from the world's land instead of the game's own. \
                        The wheel zooms it, and dragging moves it.";

/// Register the option in the option value store, off.
pub fn register() -> usize {
    usize::from(super::store::register_preference(
        DRAWN_MAP,
        PrefValue::Bool(false),
        super::store::DataType::Bool,
    ))
}

/// Whether the store says the map pages show the drawn map.
#[must_use]
pub fn chosen() -> bool {
    matches!(
        super::store::inq_value(DRAWN_MAP),
        Some(PrefValue::Bool(true))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::interface::Interface;
    use crate::options::{sheet, store};

    /// The modern, fixed and classic interfaces' Client Options pages have the box under Display,
    /// off at first and after Defaults; Horizon's, whose map is always the drawn one, does not.
    ///
    /// Behaviour: map.drawn.is-chosen-on-the-options-page-and-off-at-first
    #[test]
    fn the_box_is_on_the_pages_of_the_interfaces_with_the_game_s_map_and_off_at_first() {
        use crate::options::config::PrefValueConst::Bool;
        store::clear();
        assert!(!chosen(), "a store without the option");
        store::init();
        assert!(!chosen());
        for face in Interface::ALL {
            let shown = sheet::headings_for(sheet::PageId::Client, face)
                .find(|(h, _)| h.title == "Display")
                .expect("the Display heading")
                .1
                .iter()
                .any(|r| r.preference() == Some(DRAWN_MAP));
            assert_eq!(shown, face != Interface::Horizon, "{face:?}");
            assert_eq!(
                sheet::defaults(sheet::PageId::Client, face).contains(&(DRAWN_MAP, Bool(false))),
                shown,
                "{face:?}"
            );
        }
        assert!(store::set_value(DRAWN_MAP, PrefValue::Bool(true)));
        assert!(chosen());
        let text = store::save().to_text();
        assert!(text.contains("DrawnMap=True\r\n"), "{text}");
        store::clear();
    }
}
