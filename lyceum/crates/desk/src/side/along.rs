//! What a thing that a change has come earlier is without: what gave it where it came from, and
//! what it needs, offered to be brought with it by one press.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{Label, RichText, Ui};
use lyceum_annals::along::Along;
use lyceum_annals::tell::{count, count_of};
use lyceum_annals::work::Act;
use lyceum_annals::{ItemId, Read, What};
use lyceum_widgets::theme::{self, Look, PAD};

use crate::doer::{Order, Picture};
use crate::draw;
use crate::job::Slot;
use crate::page::{Among, Page};
use crate::panel::{Now, Wish};
use crate::thing::Thing;

/// So many sorts of things are told by their numbers, and the rest together.
const SORTS: usize = 3;

/// What is pressed to have it come.
const COME_TOO: &str = "Move Related Content Too";

/// What a thing is without.
#[derive(Debug, Default)]
pub(crate) struct Offer {
    found: Slot<(ItemId, u64, usize), Option<Without>>,
}

/// What some things that come earlier are without.
#[derive(Debug)]
struct Without {
    /// The change that brought them, where it is known.
    by: Option<usize>,
    /// The month the world has the thing from.
    from: usize,
    /// What it is, in words.
    words: String,
    items: Vec<ItemId>,
    acts: Vec<What>,
}

impl Offer {
    /// What `item` is without, once that is known.
    fn of(&mut self, now: &Now<'_>, item: ItemId) -> Option<&Without> {
        // The world's own months have it all.
        if now.world.annals.refs().there_by_itself(item).has(now.at) {
            return None;
        }
        let (picture, at) = (Arc::clone(now.picture), now.at);
        let key = (item, picture.revision, at);
        let job = move || without(&picture, item, at);
        self.found.want(now.jobs, &key, job);
        let found = self.found.get().filter(|_| self.found.has(&key));
        found?.as_ref()
    }

    /// The button that has it all come too, over a list of what `item` is without.
    pub fn button(&mut self, ui: &mut Ui, now: &Now<'_>, item: ItemId) {
        if !now.view().state(item, now.at).present {
            return;
        }
        let Some(w) = self.of(now, item) else { return };
        let r = draw::quiet_button(ui, COME_TOO, true);
        if r.on_hover_text(format!("Includes {}", w.words)).clicked() {
            w.bring(now);
        }
    }

    /// Says it of `thing`, and does as the person wants.
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>, thing: &Thing) {
        if !thing.can_edit() {
            return;
        }
        let Some(w) = self.of(now, thing.item) else {
            return;
        };
        let look = Look::of(ui);
        let words = format!(
            "Related content still in {}: {}.",
            now.month(w.from),
            w.words
        );
        let words = RichText::new(words)
            .font(theme::text())
            .color(look.later.ink);
        ui.horizontal(|ui| {
            ui.add_space(PAD);
            ui.add(Label::new(words).wrap());
        });
        ui.horizontal(|ui| {
            ui.add_space(PAD);
            ui.spacing_mut().item_spacing.x = 10.0;
            if draw::link(ui, COME_TOO).clicked() {
                w.bring(now);
            }
            if draw::link(ui, "View Related Content").clicked() {
                let among = Among {
                    title: format!("Related to {}", thing.title),
                    items: w.items.clone(),
                    fields: Vec::new(),
                    come_with: Some(thing.item),
                };
                now.wish(Wish::Open(Page::of(among)));
            }
        });
    }
}

impl Without {
    /// Has all of it come too: with the change that brought the thing, as one.
    fn bring(&self, now: &Now<'_>) {
        let work = &now.picture.work;
        let Some((n, act)) = self.by.and_then(|n| Some((n, work.act(n)?))) else {
            now.act(What::Several(self.acts.clone()), true);
            return;
        };
        let mut all = match &act.what {
            What::Several(all) => all.clone(),
            one => vec![one.clone()],
        };
        all.extend(self.acts.iter().cloned());
        let act = Act {
            what: What::Several(all),
            ..act.clone()
        };
        now.order(Order::Change(n, act), true);
    }
}

/// The things `what` has come.
fn brought(what: &What, out: &mut Vec<String>) {
    match what {
        What::Bring { item } => out.push(item.clone()),
        What::Several(all) => all.iter().for_each(|w| brought(w, out)),
        _ => {}
    }
}

/// What `item`, and what came with it by the same change, is without in the month at `at`.
fn without(picture: &Picture, item: ItemId, at: usize) -> Option<Without> {
    let (view, refs) = (picture.view(), picture.refs());
    let from = refs.there_by_itself(item).first().map(usize::from);
    let from = from.filter(|f| *f > at)?;
    let mut names = Vec::new();
    let by = picture.work.act_of(item, at, None).filter(|n| {
        names.clear();
        let act = picture.work.act(*n);
        act.into_iter().for_each(|a| brought(&a.what, &mut names));
        names.iter().any(|n| n == view.item_name(item))
    });
    let mut all: Vec<ItemId> = names.iter().filter_map(|n| view.item(n)).collect();
    if by.is_none() {
        all = vec![item];
    }
    let along = Along::of(&view, refs, &all, at);
    if along.is_empty() {
        return None;
    }
    Some(Without {
        by,
        from,
        words: words(picture, &along, from),
        items: along.items(),
        acts: along.acts(&view),
    })
}

/// How many of what sort `along` is: *3 portals, 2 placements and a line in 1 other list*.
fn words(picture: &Picture, along: &Along, from: usize) -> String {
    let view = picture.view();
    let mut sorts: BTreeMap<(u8, Option<String>), usize> = BTreeMap::new();
    let sort = view.name_id("type");
    for item in &along.things {
        let (kind, state) = (view.kind_of(*item), view.state(*item, from));
        let of = sort.and_then(|n| state.get(n)).map(|s| {
            let of = (kind, &state, from);
            picture.read(&view, of, "type", view.value(s.value)).text
        });
        *sorts.entry((kind, of)).or_default() += 1;
    }
    let mut sorts: Vec<_> = sorts.into_iter().collect();
    // The most first; of as many, as they are named.
    sorts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let schema = &view.annals.schema;
    let told = if sorts.len() == SORTS + 1 {
        SORTS + 1
    } else {
        SORTS
    };
    let mut out: Vec<String> = (sorts.iter().take(told))
        .map(|((kind, of), n)| count_of(schema, *n, *kind, of.as_deref()))
        .collect();
    let rest: usize = sorts.iter().skip(told).map(|s| s.1).sum();
    if rest > 0 {
        out.push(count(rest, "other entry"));
    }
    match along.lists.len() {
        0 => {}
        1 => out.push(format!(
            "an entry in {}",
            picture.words.title(&view, along.lists[0].item, from)
        )),
        n => out.push(format!("entries in {}", count(n, "list"))),
    }
    let last = out.pop().unwrap_or_default();
    if out.is_empty() {
        return last;
    }
    format!("{} and {last}", out.join(", "))
}
