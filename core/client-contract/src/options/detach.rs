//! Detach: closing a game's window and leaving its character playing.
//!
//! Only a game that the player can find again offers it, one on the list the launcher's Sessions
//! page shows. A world builder's playtest, which ends with its window, and the browser, whose
//! page is the game, don't: there the options pages leave the button out ([`super::sheet::Row`]'s
//! `hosted`) and the command says why.

std::thread_local! {
    /// Whether this thread's game can be found again.
    static OFFERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The button's caption, and its question's title.
pub const CAPTION: &str = "Detach";

/// What the button asks before the window closes.
pub const QUESTION: &str = "Your character will keep playing without a window. You can open it \
                            again from Sessions in the launcher.\n\nAre you sure?";

/// What the command answers where the game can't be left playing.
pub const REFUSAL: &str = "This game can't be left playing. It ends when its window closes.";

/// Say whether this game can be left playing.
pub fn offer(can: bool) {
    OFFERED.set(can);
}

/// Whether this game can be left playing.
#[must_use]
pub fn offered() -> bool {
    OFFERED.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::interface::Interface;
    use crate::options::sheet::{rows_for, Act, PageId, Value};

    /// Behaviour: options.detach.only-a-game-that-can-be-found-again-offers-it
    #[test]
    fn the_button_is_there_only_where_the_game_can_be_found_again() {
        let there = |face| {
            rows_for(PageId::GameSupport, face)
                .any(|r| matches!(r.value, Value::Action(Act::Detach)))
        };
        for face in [
            Interface::Classic,
            Interface::Fixed,
            Interface::Modern,
            Interface::Horizon,
        ] {
            offer(false);
            assert!(!there(face), "{face:?}");
            offer(true);
            assert!(there(face), "{face:?}");
        }
    }
}
