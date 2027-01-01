//! What leads into the dungeon that is shown, and where one gets to from it: each a press away.

use egui::{Pos2, Ui, UiBuilder};
use lyceum_annals::stands::Point;
use lyceum_annals::tell::{count, number};
use lyceum_annals::{Atlas, ItemId, Read as _};

use super::over::{chip, said, BETWEEN, LINE};
use super::Scene;
use crate::draw::kind_word;
use crate::page::{Among, Page};
use crate::panel::Wish;
use crate::pick::{choices, Pick};
use crate::stands::called;

/// The room one of them may take, and that for whatever is at the picture's right side.
const WIDE: f32 = 280.0;
const SIDE: f32 = 60.0;

/// One of them: several that a person calls the same are one.
#[derive(Clone, Debug, PartialEq)]
struct Way {
    /// Where it is, or where it leads.
    name: String,
    /// What it is called itself.
    title: String,
    to: To,
}

/// Where a press leads.
#[derive(Clone, Debug, PartialEq)]
enum To {
    /// To these, which lead in.
    Things(Vec<ItemId>),
    /// To what leads in, though nothing stands as one of it.
    Class(ItemId),
    /// To what is used to get in: a spell, or several called the same; with what one is.
    Used(String, Vec<ItemId>),
    /// To where it leads.
    Spot(Point),
}

impl Way {
    fn words(&self) -> String {
        match &self.to {
            To::Things(all) if all.len() > 1 => {
                format!("{} ({})", self.name, number(all.len()))
            }
            To::Used(word, all) => match all.len() {
                1 => format!("{} ({word})", self.title),
                n => format!("{} ({})", self.title, count(n, word)),
            },
            _ => self.name.clone(),
        }
    }

    fn hint(&self) -> String {
        let then = match self.to {
            To::Things(_) => "Click to show on map.",
            To::Class(_) => "It has no placement of its own. Click to view it.",
            To::Used(..) => "Teleports its target here. Click to view it.",
            To::Spot(_) => "Click to go there.",
        };
        format!("{}. {then}", self.title)
    }

    fn wish(&self) -> Wish {
        let among = |title: &String, all: &[ItemId]| Among {
            title: title.clone(),
            items: all.to_vec(),
            ..Among::default()
        };
        match &self.to {
            To::Things(all) => Wish::Map(among(&self.name, all)),
            To::Used(_, all) if all.len() > 1 => Wish::Open(Page::of(among(&self.title, all))),
            To::Used(_, all) => Wish::Choose(all[0]),
            To::Class(item) => Wish::Choose(*item),
            To::Spot(point) => Wish::Spot(*point, self.name.clone()),
        }
    }
}

/// What leads into the rooms of `block`, by where it stands: after that what is used to get there,
/// and last what stands nowhere. `word` is what a person calls a thing.
fn into(atlas: &Atlas, block: u16, word: impl Fn(ItemId) -> String) -> Vec<Way> {
    let (mut out, mut used, mut nowhere) = (Vec::<Way>::new(), Vec::<Way>::new(), Vec::new());
    for p in atlas.ways_in(block) {
        let title = p.title.clone();
        if p.used {
            // Those called the same follow each other.
            match used.last_mut() {
                Some(Way {
                    title: last,
                    to: To::Used(_, all),
                    ..
                }) if *last == title => all.push(p.by),
                _ => used.push(Way {
                    name: title.clone(),
                    title,
                    to: To::Used(word(p.by), vec![p.by]),
                }),
            }
            continue;
        }
        if p.from.is_empty() {
            nowhere.push(Way {
                name: format!("{title} (not placed)"),
                title: title.clone(),
                to: To::Class(p.by),
            });
        }
        let within = |at: &Point| at.is_inside() && at.block() == block;
        for (item, at) in p.from.iter().filter(|f| !within(&f.1)) {
            let name = called(Some(atlas), *at);
            match out.iter_mut().find(|w| w.name == name) {
                Some(Way {
                    to: To::Things(all),
                    ..
                }) => all.push(*item),
                _ => out.push(Way {
                    name,
                    title: title.clone(),
                    to: To::Things(vec![*item]),
                }),
            }
        }
    }
    sort(&mut out);
    out.append(&mut used);
    out.append(&mut nowhere);
    out
}

/// Those that have a name first, by that, and then those that only have a place on the land.
fn sort(ways: &mut [Way]) {
    let key = |w: &Way| {
        (
            w.name.starts_with(|c: char| c.is_ascii_digit()),
            w.name.clone(),
        )
    };
    ways.sort_by_cached_key(key);
}

/// Where one gets to from the rooms of `block`, by what that is called.
fn out_of(atlas: &Atlas, block: u16) -> Vec<Way> {
    let mut out = Vec::<Way>::new();
    for (p, _) in atlas.ways_out(block) {
        let name = called(Some(atlas), p.to);
        if !out.iter().any(|w| w.name == name) {
            out.push(Way {
                name,
                title: p.title.clone(),
                to: To::Spot(p.to),
            });
        }
    }
    sort(&mut out);
    out
}

/// Says over the picture, from `at` on, what leads into the rooms of `block` and where one gets to
/// from there, once that is known. How many lines it takes, and whether one was pressed.
pub(super) fn show(ui: &mut Ui, scene: &Scene<'_>, block: u16, at: Pos2) -> (f32, bool) {
    let Some(atlas) = scene.names else {
        return (0.0, false);
    };
    let view = scene.now.view();
    let word = |item| kind_word(&view.annals.schema, view.kind_of(item)).to_lowercase();
    let (ins, outs) = (into(atlas, block, word), out_of(atlas, block));
    let below = at + egui::vec2(0.0, LINE + BETWEEN);
    let mut pressed = false;
    if ins.is_empty() {
        said(ui, at, "No known entrances");
    } else {
        pressed |= line(ui, scene, at, ("Entrances:", "Select an entrance"), &ins);
    }
    if outs.is_empty() {
        return (1.0, pressed);
    }
    pressed |= line(ui, scene, below, ("Exits:", "Select an exit"), &outs);
    (2.0, pressed)
}

/// One line of them: as many as there is room for, and the others to choose from.
fn line(
    ui: &mut Ui,
    scene: &Scene<'_>,
    at: Pos2,
    (words, asks): (&str, &'static str),
    all: &[Way],
) -> bool {
    // What is in both lines is another thing to press in each.
    let ui = &ui.new_child(UiBuilder::new().id_salt(words));
    let mut next = said(ui, at, words);
    let end = scene.rect.max.x - SIDE;
    for (i, way) in all.iter().enumerate() {
        let rest = all.len() - i;
        let needs = if rest > 1 { 1.4 * WIDE } else { WIDE };
        if next.x + needs > end {
            let words = match i {
                0 => count(rest, "place"),
                _ => format!("{} more", number(rest)),
            };
            let pressed = chip(ui, next, &words, None, None).0.clicked();
            if pressed {
                let of: Vec<Way> = all[i..].to_vec();
                scene.now.wish(Wish::Pick(Pick {
                    asks,
                    all: choices(of.iter().map(|w| (w.words(), w.title.clone()))),
                    then: Box::new(move |i| of[i].wish()),
                }));
            }
            return pressed;
        }
        let (r, after) = chip(ui, next, &way.words(), None, None);
        next = after;
        if r.on_hover_text(way.hint()).clicked() {
            scene.now.wish(way.wish());
            return true;
        }
    }
    false
}
