//! The open cell: a text field in the cell's place, for as long as its value is typed.

use egui::text_edit::TextEditState;
use egui::{Context, EventFilter, Id};

use super::picked::Spot;
use crate::offer::Offered;
use crate::text;

/// A cell that is being typed in.
#[derive(Clone, Debug)]
pub(super) struct Open {
    /// Where it is, as shown.
    pub at: Spot,
    /// What is typed so far.
    pub text: String,
    /// What the cell held.
    pub before: String,
    /// The typing took the cell's place, rather than opening it with what it holds.
    pub over: bool,
    /// A text that wasn't a value for it, and why.
    pub refused: Option<(String, String)>,
    /// What the person may mean by the text.
    pub offered: Offered,
}

impl Open {
    /// Opens the cell at `at`, which holds `before`. With `over` the typing takes its place;
    /// otherwise its text is there to change, all of it chosen when `whole`.
    pub fn new(ctx: &Context, id: Id, at: Spot, before: String, over: bool, whole: bool) -> Self {
        let text = if over { String::new() } else { before.clone() };
        let open = Self {
            at,
            text,
            before,
            over,
            refused: None,
            offered: Offered::default(),
        };
        open.choose(ctx, id, whole);
        open
    }

    /// Chooses the whole text, or puts the text cursor behind it.
    pub fn choose(&self, ctx: &Context, id: Id, whole: bool) {
        let end = self.text.chars().count();
        // Nothing that was typed in the cell before can be undone in this one.
        TextEditState::default().store(ctx, id);
        text::choose(ctx, id, if whole { 0 } else { end }, end);
    }

    /// Why the text as it is now can't be taken, if it was tried.
    pub fn why(&self) -> Option<&str> {
        self.refused
            .as_ref()
            .filter(|(text, _)| *text == self.text)
            .map(|(_, why)| why.as_str())
    }
}

/// The table's keys are its own: none of them leads to another widget.
pub(super) fn all_keys() -> EventFilter {
    EventFilter {
        tab: true,
        horizontal_arrows: true,
        vertical_arrows: true,
        escape: true,
    }
}
