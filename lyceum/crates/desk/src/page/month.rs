//! What a month did: every thing it brought, changed or took out, those that changed alike told as
//! one.

use std::sync::Arc;

use egui::Ui;
use lyceum_annals::patterns::Changed;
use lyceum_annals::tell::number;
use lyceum_annals::timeline::Seen;
use lyceum_annals::{laws, ItemId, NameId, Timeline, ValueId, View};
use lyceum_widgets::list::{List, ListState};
use lyceum_widgets::theme::{self, Look, PAD};
use rayon::prelude::*;

use super::groups::{Groups, Than};
use super::records::Held;
use super::{Page, Rules};
use crate::doer::Picture;
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};

/// The page of a month.
#[derive(Debug, Default)]
pub(crate) struct Overview {
    digest: Slot<(usize, u64), Digest>,
    /// The month and the picture it was worked out of.
    of: Option<(usize, u64)>,
    list: ListState,
    held: Held,
}

/// All a month did.
#[derive(Debug)]
struct Digest {
    things: Groups,
    /// How many of the rules of the game it made something else.
    rules: usize,
}

impl Overview {
    pub fn ask_again(&mut self) {
        self.of = None;
        self.held.ask_again();
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let of = match self.of {
            Some(of) if of.0 == now.at => of,
            _ => (now.at, now.picture.revision),
        };
        self.of = Some(of);
        let (picture, at) = (Arc::clone(now.picture), now.at);
        if self
            .digest
            .want(now.jobs, &of, move || digest(&picture, at))
        {
            self.list = ListState::default();
        }
        self.held.ask(now);
        let files = self.held.count(now.at);
        let look = Look::of(ui);
        let (head, rest) = draw::cut(ui.max_rect(), 52.0);
        let month = &now.world.months[now.at];
        let mut top = draw::area(ui, head.shrink2(egui::vec2(PAD + 4.0, 5.0)));
        top.spacing_mut().item_spacing.y = 1.0;
        let title = if month.title.is_empty() {
            month.name.clone()
        } else {
            format!("{} · {}", month.name, month.title)
        };
        draw::say(&mut top, title, theme::title(), look.text);
        let there = self.digest.key().is_some_and(|k| k.0 == now.at);
        let digest = self.digest.get().filter(|_| there);
        let words = match digest {
            None => "Loading this month's changes…".to_owned(),
            Some(d) => {
                let [new, changed, gone] = d.things.counts.map(number);
                let file = if month.on_file {
                    " This is a reference world (complete data)."
                } else {
                    ""
                };
                format!("{new} added, {changed} changed, {gone} removed.{file}")
            }
        };
        let rules = digest.map_or(0, |d| d.rules);
        let old = self.of.is_some_and(|(_, r)| r != now.picture.revision);
        let (mut again, mut to_files) = (false, false);
        top.horizontal(|ui| {
            draw::weak(ui, words);
            if rules > 0 {
                let words = match rules {
                    1 => "1 era feature / rule changed".to_owned(),
                    n => format!("{} era features / rules changed", number(n)),
                };
                let r = draw::link(ui, &words);
                let r = r.on_hover_text("Game systems, formulas and character creation");
                if r.clicked() {
                    now.wish(Wish::Open(Page::Game(Rules::Changed)));
                }
            }
            if files > 0 {
                let (words, hint) = match self.held.is_own(now.at) {
                    true => ("Land changed", "Terrain, buildings, objects and dungeons"),
                    false => (
                        "DAT files changed",
                        "Terrain, rooms, models, textures and sounds",
                    ),
                };
                let r = draw::link(ui, words);
                to_files = r.on_hover_text(hint).clicked();
            }
            let off = now.hangs.get(now).map_or(0, |h| h.len());
            if off > 0 {
                let words = match off {
                    1 => "1 placement off the ground".to_owned(),
                    n => format!("{} placements off the ground", number(n)),
                };
                let r = draw::link(ui, &words);
                let hint = "Above or below ground that was changed";
                if r.on_hover_text(hint).clicked() {
                    now.wish(Wish::OffGround);
                }
            }
            if old {
                let r = draw::link(ui, "Refresh");
                again = r
                    .on_hover_text("Out of date. Press F5 to refresh.")
                    .clicked();
            }
        });
        if again {
            self.of = None;
            self.held.ask_again();
            ui.ctx().request_repaint();
        }
        let Some(d) = digest else { return };
        let mut below = draw::area(ui, rest);
        let (things, held, at) = (d.things.len(), &self.held, now.at);
        if to_files {
            self.list.start_at(things + 1);
        }
        let answer = List::new("month", things + held.len(at))
            .two_lines()
            .icons()
            .empty("No changes this month")
            .show(&mut below, &mut self.list, |i| {
                match i.checked_sub(things) {
                    None => d.things.entry(i),
                    Some(i) => held.entry(at, i),
                }
            });
        now.hands.first(answer.response.id);
        if answer.response.clicked() || answer.opened.is_some() {
            let i = self.list.cursor();
            match i.checked_sub(things) {
                None => d.things.press(&below, now, i),
                Some(i) => held.press(&below, now, i),
            }
        }
    }
}

/// All the month at `at` did.
fn digest(picture: &Arc<Picture>, at: usize) -> Digest {
    let view = picture.view();
    let annals = view.annals;
    let here = u16::try_from(at).unwrap_or(u16::MAX);
    let kinds = (0..annals.schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
    let mut items: Vec<ItemId> = kinds.flat_map(|k| annals.of_kind(k)).copied().collect();
    items.extend(view.draft.made(annals));
    // Only a world on file says something of a thing without a row of it.
    let any = annals.layers.get(at).is_some_and(|l| l.checkpoint);
    let kind_of = view.name_id("type");
    let all: Vec<(Changed, Option<ValueId>)> = items
        .par_chunks(1024)
        .flat_map_iter(|run| {
            let touched = run.iter().filter(|i| {
                any || annals.rows_of(**i).iter().any(|r| r.layer == here)
                    || view.draft.spots_of(**i).any(|s| s.layer == here)
            });
            touched
                .filter_map(|i| changed(&view, *i, at, kind_of))
                .collect::<Vec<_>>()
        })
        .collect();
    let rules = laws::all(&view);
    Digest {
        things: Groups::new(picture, at, Than::Before, all, Vec::new()),
        rules: rules.iter().filter(|l| l.was(at).is_some()).count(),
    }
}

/// What the month at `at` does to `item`, when it does something, with what the field `of` of it
/// reads then, or read before it was taken out.
fn changed(
    view: &View<'_>,
    item: ItemId,
    at: usize,
    of: Option<NameId>,
) -> Option<(Changed, Option<ValueId>)> {
    let life = Timeline::of(view, item, at);
    let there = match life.standing(at) {
        Seen::New => (false, true),
        Seen::Changed => (true, true),
        Seen::Removed => (true, false),
        _ => return None,
    };
    let steps = of.and_then(|n| life.fields.get(&n));
    let reads = steps.and_then(|s| s.iter().rev().find_map(|s| s.value));
    let did = Changed {
        item,
        at,
        there,
        fields: life.changed(at),
    };
    Some((did, reads))
}
