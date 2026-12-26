//! The drawn world map: whether a map page shows the world drawn from its land in place of the
//! game's own map.
//!
//! This is this client's own option, not a retail one: [`USE_ORIGINAL_MAP`] is a boolean in the
//! option value store ([`crate::options::store::init`]), on at first, saved in the profile like any
//! other, and the drawn map shows while it is off. The pages of the modern, fixed and classic
//! interfaces have it; Horizon's map is always the drawn one. A page shows the drawn map once it is
//! ready, and the game's until then.

use crate::view::PrefValue;

/// `[UI] UseOriginalMap`: whether the map page shows the game's own map.
pub const USE_ORIGINAL_MAP: &str = crate::options::names::USE_ORIGINAL_MAP;

/// The option's caption, literal text: no string table has one.
pub const CAPTION: &str = "Use Original Map";

/// What the option does, where a page explains it.
pub const NOTE: &str = "Turn this off for a sharper map drawn from the world's land. The \
                        mouse wheel zooms that one, and dragging moves it.";

/// Register the option in the option value store, on.
pub fn register() -> usize {
    usize::from(super::store::register_preference(
        USE_ORIGINAL_MAP,
        PrefValue::Bool(true),
        super::store::DataType::Bool,
    ))
}

/// Whether the store says the map pages show the drawn map.
#[must_use]
pub fn chosen() -> bool {
    matches!(
        super::store::inq_value(USE_ORIGINAL_MAP),
        Some(PrefValue::Bool(false))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::interface::Interface;
    use crate::options::{sheet, store};

    /// The modern, fixed and classic interfaces' Client Options pages have the box under Display,
    /// checked at first and after Defaults; Horizon's, whose map is always the drawn one, does not.
    ///
    /// Behaviour: map.drawn.shows-when-use-original-map-is-unchecked
    #[test]
    fn the_box_is_on_the_pages_of_the_interfaces_with_the_game_s_map_and_checked_at_first() {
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
                .any(|r| r.preference() == Some(USE_ORIGINAL_MAP));
            assert_eq!(shown, face != Interface::Horizon, "{face:?}");
            assert_eq!(
                sheet::defaults(sheet::PageId::Client, face)
                    .contains(&(USE_ORIGINAL_MAP, Bool(true))),
                shown,
                "{face:?}"
            );
        }
        assert!(store::set_value(USE_ORIGINAL_MAP, PrefValue::Bool(false)));
        assert!(chosen());
        let text = store::save().to_text();
        assert!(text.contains("UseOriginalMap=False\r\n"), "{text}");
        store::clear();
    }
}
