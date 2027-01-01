//! Smooth Animation and Smooth Movement: bodies drawn between their animations' keyframes, and
//! moving objects drawn between the game's thirty steps a second, at any frame rate.
//!
//! These are this client's own options, not retail ones, and every interface has them, last under
//! Graphics Quality. Until the player chooses, each is as the interface that is shown has it: on
//! in Horizon, off in the others, which draw as the original client did ([`show_in`]). A choice
//! made in one interface holds in all of them, and only a choice is saved in the profile.

use super::interface::Interface;
use super::store;
use crate::view::PrefValue;

/// `[Display] SmoothAnimation`: whether bodies are drawn between their animations' keyframes.
pub const SMOOTH_ANIMATION: &str = super::names::DISPLAY_SMOOTH_ANIMATION;

/// `[Display] SmoothMovement`: whether moving objects are drawn between their physics ticks.
pub const SMOOTH_MOVEMENT: &str = super::names::DISPLAY_SMOOTH_MOVEMENT;

/// Both options, in the order the page has them.
pub const NAMES: [&str; 2] = [SMOOTH_ANIMATION, SMOOTH_MOVEMENT];

/// The first option's caption, literal text: no string table has one.
pub const ANIMATION_CAPTION: &str = "Smooth Animation";

/// What it does, for its tooltip.
pub const ANIMATION_NOTE: &str =
    "Draws every body between its animation's frames, at any frame rate, rather than stepping \
     from one frame to the next. Only the drawing changes.";

/// The second option's caption, literal text: no string table has one.
pub const MOVEMENT_CAPTION: &str = "Smooth Movement";

/// What it does, for its tooltip.
pub const MOVEMENT_NOTE: &str =
    "Draws characters, creatures and moving objects gliding between the game's thirty steps a \
     second, at any frame rate, rather than stepping from one to the next; anything put \
     somewhere, by a portal or a recall, is drawn there at once. Only the drawing changes.";

/// Whether `name` is one of the two.
#[must_use]
pub fn is(name: &str) -> bool {
    NAMES.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// Register both options in the option value store, off and not chosen.
pub fn register() -> usize {
    NAMES
        .iter()
        .filter(|n| store::register_until_chosen(n, PrefValue::Bool(false)))
        .count()
}

/// The interface `face` is shown: what the player hasn't chosen is as it has it.
pub fn show_in(face: Interface) {
    for name in NAMES {
        store::set_until_chosen(name, PrefValue::Bool(face == Interface::Horizon));
    }
}

/// The option `name` was turned off where an earlier version kept it: it stays off, unless the
/// player has chosen since.
pub fn was_turned_off(name: &str) {
    if store::awaits_choice(name) {
        store::set_value(name, PrefValue::Bool(false));
    }
}

/// Whether bodies are drawn between their animations' keyframes now.
#[must_use]
pub fn animation() -> bool {
    store::inq_value(SMOOTH_ANIMATION) == Some(PrefValue::Bool(true))
}

/// Whether moving objects are drawn between their physics ticks now.
#[must_use]
pub fn movement() -> bool {
    store::inq_value(SMOOTH_MOVEMENT) == Some(PrefValue::Bool(true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::{character_settings, sheet};
    use crate::persist::preferences::UserPreferences;

    const FACES: [Interface; 4] = [
        Interface::Modern,
        Interface::Classic,
        Interface::Fixed,
        Interface::Horizon,
    ];

    /// Every interface's Client page has the two boxes, last under Graphics Quality, and its
    /// Defaults button leaves both as they are.
    ///
    /// Behaviour: options.smooth-drawing.every-interface-has-both-boxes
    #[test]
    fn every_interface_has_both_boxes_last_under_graphics_quality() {
        for face in FACES {
            let (_, rows) = sheet::headings_for(sheet::PageId::Client, face)
                .find(|(h, _)| h.title == "Graphics Quality")
                .expect("the heading");
            let last: Vec<_> = rows[rows.len() - 2..]
                .iter()
                .map(|r| (r.caption, r.value, r.note.is_some()))
                .collect();
            assert_eq!(
                last,
                [
                    (
                        "Smooth Animation",
                        sheet::Value::Check(SMOOTH_ANIMATION),
                        true
                    ),
                    (
                        "Smooth Movement",
                        sheet::Value::Check(SMOOTH_MOVEMENT),
                        true
                    ),
                ],
                "{face:?}"
            );
            assert!(
                !sheet::defaults(sheet::PageId::Client, face)
                    .iter()
                    .any(|(n, _)| is(n)),
                "{face:?}"
            );
        }
    }

    /// Until the player chooses, both are on in Horizon and off in the others, and none of it is
    /// saved; a choice made in one interface holds in every other, leaves the second option as it
    /// was, and comes back with the profile.
    ///
    /// Behaviour: options.smooth-drawing.on-in-horizon-alone-until-a-choice-that-holds-in-all
    #[test]
    fn each_is_as_its_interface_has_it_until_a_choice_which_holds_in_all_of_them() {
        store::init();
        for face in FACES.into_iter().chain(FACES) {
            show_in(face);
            let on = face == Interface::Horizon;
            assert_eq!((animation(), movement()), (on, on), "{face:?}");
        }
        assert!(
            !store::save().to_text().contains("Smooth"),
            "what nobody chose isn't saved"
        );
        for (made_in, choice) in [
            (Interface::Modern, true),
            (Interface::Classic, true),
            (Interface::Horizon, false),
            (Interface::Horizon, true),
            (Interface::Fixed, false),
        ] {
            store::init();
            show_in(made_in);
            assert!(store::set_value(SMOOTH_MOVEMENT, PrefValue::Bool(choice)));
            for face in FACES {
                show_in(face);
                assert_eq!(movement(), choice, "{made_in:?}, then {face:?}");
                assert_eq!(animation(), face == Interface::Horizon, "{face:?}");
            }
            let text = store::save().to_text();
            let word = if choice { "True" } else { "False" };
            assert!(
                text.contains(&format!("SmoothMovement={word}\r\n")),
                "{text}"
            );
            assert!(!text.contains("SmoothAnimation"), "{text}");
            store::init();
            store::load(&UserPreferences::parse(&text).expect("the saved profile parses"));
            for face in FACES {
                show_in(face);
                assert_eq!(movement(), choice, "read back, {face:?}");
            }
        }
        store::clear();
    }

    /// One turned off where an earlier version kept it stays off in every interface and is saved
    /// so; one the player has chosen since stays as chosen.
    ///
    /// Behaviour: options.smooth-drawing.one-turned-off-in-horizon-before-stays-off
    #[test]
    fn one_turned_off_before_stays_off_unless_the_player_has_chosen_since() {
        store::init();
        show_in(Interface::Horizon);
        was_turned_off(SMOOTH_MOVEMENT);
        for face in FACES {
            show_in(face);
            assert!(!movement(), "{face:?}");
        }
        assert!(store::save().to_text().contains("SmoothMovement=False"));
        assert!(store::set_value(SMOOTH_MOVEMENT, PrefValue::Bool(true)));
        was_turned_off(SMOOTH_MOVEMENT);
        assert!(movement(), "the later choice");
        store::clear();
    }

    /// Both are the same for every character: one made while a character uses settings of its own
    /// is everyone's.
    ///
    /// Behaviour: none (which settings a character can have of its own)
    #[test]
    fn a_choice_is_never_one_character_s_alone() {
        store::init();
        show_in(Interface::Modern);
        character_settings::enter("World", "Ann", None);
        assert!(store::set_value(
            character_settings::USE_CHARACTER_SETTINGS,
            PrefValue::Bool(true)
        ));
        assert!(store::set_value(SMOOTH_ANIMATION, PrefValue::Bool(true)));
        character_settings::leave();
        assert!(animation());
        let text = store::save().to_text();
        assert_eq!(text.matches("SmoothAnimation").count(), 1, "{text}");
        store::clear();
    }
}
