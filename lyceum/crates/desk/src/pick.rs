//! One of many things to choose, found by a few letters: a field to add, a column to show.

use std::fmt;

use egui::Context;
use lyceum_widgets::palette::{Command, Palette, PaletteState};

use crate::panel::Wish;

/// What a person chooses from, and what comes of it.
pub struct Pick {
    /// What the person is asked: `Which field?`
    pub asks: &'static str,
    /// What there is, each a command of any name.
    pub all: Vec<Command<'static>>,
    /// What to do for the one that is chosen, by its place.
    pub then: Box<dyn Fn(usize) -> Wish>,
}

/// What a person chooses from by words alone, each with what it is one of.
pub(crate) fn choices(all: impl IntoIterator<Item = (String, String)>) -> Vec<Command<'static>> {
    let all = all.into_iter();
    all.map(|(words, group)| Command::new("", words).group(group))
        .collect()
}

impl fmt::Debug for Pick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pick")
            .field("all", &self.all.len())
            .finish_non_exhaustive()
    }
}

/// A list to choose from that is open.
#[derive(Debug)]
pub(crate) struct Open {
    pick: Pick,
    state: PaletteState,
}

impl Open {
    pub fn new(pick: Pick) -> Self {
        let mut state = PaletteState::default();
        state.open();
        Self { pick, state }
    }

    /// Shows the list: what comes of the one that is chosen, and whether the list stays open.
    pub fn show(&mut self, ctx: &Context) -> (Option<Wish>, bool) {
        let list = Palette::new(&self.pick.all).asks(self.pick.asks);
        let chosen = list.show(ctx, &mut self.state);
        let wish = chosen.map(|i| (self.pick.then)(i));
        (wish, self.state.is_open() && chosen.is_none())
    }
}
