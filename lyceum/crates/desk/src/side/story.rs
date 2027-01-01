//! What a month was about, as its notes tell it: what stands at the right while nothing is chosen.

use egui::{vec2, ScrollArea, Ui};
use lyceum_widgets::theme::{self, Look, PAD};

use crate::center::examples;
use crate::draw;
use crate::job::Slot;
use crate::notes::{self, Block, How};
use crate::page::{Making, Page};
use crate::panel::{Now, Wish};

/// The notes of the month that is shown.
#[derive(Debug, Default)]
pub(super) struct Story {
    notes: Slot<usize, Vec<Block>>,
}

impl Story {
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let folder = now.world.annals.layers[now.at].dir.clone();
        let of = now.at;
        self.notes.want(now.jobs, &of, move || notes::of(&folder));
        let all = self.notes.get().filter(|_| self.notes.has(&of));
        let look = Look::of(ui);
        let mut ui = draw::area(ui, ui.max_rect().shrink(PAD * 2.0));
        let all = all.map_or(&[][..], Vec::as_slice);
        let month = &now.world.months[now.at];
        let title = if month.title.is_empty() {
            &month.name
        } else {
            &month.title
        };
        ScrollArea::vertical()
            .id_salt(("story", of))
            .auto_shrink(false)
            .show(&mut ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                // Lines of text as far apart as they are within a paragraph, the first as well.
                ui.spacing_mut().interact_size.y = 0.0;
                draw::say(ui, draw::capital(title), theme::title(), look.text);
                begin(ui, now);
                for b in all {
                    block(ui, now, b);
                }
                ui.add_space(6.0);
                draw::weak(ui, "Select a placement / weenie to see details here.");
            });
    }
}

/// What a person may have come for, a press away.
fn begin(ui: &mut Ui, now: &Now<'_>) {
    let classes = now.schema().classes();
    let make = Page::Make(Making {
        kind: classes,
        like: None,
    });
    let guesses = Page::list("is:added,changed,removed why:guess");
    let ways = [
        ("Find Content", Wish::Find),
        ("Create Content", Wish::Open(make)),
        ("Search Syntax Help", Wish::Pick(examples())),
        ("Show Guessed Content", Wish::Open(guesses)),
    ];
    // Only the game's own months are partly guessed: what a world of its own has is as it was meant.
    let shown = ways.len() - usize::from(now.world.annals.own_land);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(14.0, 6.0);
        for (words, wish) in ways.into_iter().take(shown) {
            if draw::link(ui, words).clicked() {
                now.wish(wish);
            }
        }
    });
    ui.add_space(4.0);
}

fn block(ui: &mut Ui, now: &Now<'_>, b: &Block) {
    let look = Look::of(ui);
    let font = match b.how {
        How::Title => theme::bold(),
        How::Kept => theme::small(),
        How::Plain | How::Each => theme::text(),
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if b.how == How::Each {
            draw::weak(ui, "·  ");
        }
        draw::phrases(ui, now, &b.words, &font, look.text);
    });
}
