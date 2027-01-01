//! What a loot table gives, drawn without the game: how likely each sort of thing is, in words, and
//! what came of drawing it 1, 10 or 100 times. A server of the month draws it, and makes nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use egui::{vec2, ScrollArea, Ui};
use lyceum_annals::meaning::{Gives, Rolls};
use lyceum_annals::odds::percent;
use lyceum_annals::tell::{count, number};
use lyceum_annals::{ItemId, Val};
use lyceum_play::{Draw, Stage};
use lyceum_widgets::theme::{self, Look, PAD};

use super::send::note;
use super::talk::step;
use super::Page;
use crate::draw;
use crate::icons::Looks;
use crate::panel::{Now, Wish};
use crate::playing::Ask;
use crate::thing::{item_of, number_of, value, Thing};
use crate::trying::{Heard, Tryout};

/// How often a table can be drawn at once.
const TIMES: [(u32, &str); 3] = [
    (1, "Roll Once"),
    (10, "Roll 10 Times"),
    (100, "Roll 100 Times"),
];
/// So many different things are shown.
const SHOWN: usize = 200;
/// How wide a thing's name gets, and how high its picture is.
const NAME: f32 = 320.0;
const PICTURE: f32 = 24.0;

/// The page of one loot table.
#[derive(Debug)]
pub(crate) struct Rolling {
    pub of: ItemId,
    /// What the last draws gave, summed up.
    told: Option<Told>,
}

/// What some draws of a table gave.
#[derive(Debug)]
struct Told {
    of: Arc<Vec<Draw>>,
    /// How many gave nothing.
    nothing: usize,
    made: Vec<Made>,
}

/// A thing they gave.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Made {
    class: u32,
    name: String,
    /// In how many draws, and how many in all.
    draws: usize,
    all: i64,
}

/// How `thing` is rolled, when it is a loot table of the month and that can be tried.
pub(crate) fn rolls<'a>(now: &Now<'a>, thing: &Thing) -> Option<&'a Rolls> {
    now.play?;
    let rolls = now.schema().meaning.rolls(thing.kind);
    rolls.filter(|_| thing.is_here())
}

/// What a loot table gives, in words: each sort of thing it can.
pub(crate) fn gives(now: &Now<'_>, thing: &Thing) -> Vec<String> {
    let rolls = now.schema().meaning.rolls(thing.kind);
    let view = now.view();
    let of = |f: &str| value(&view, &thing.state, f).and_then(Val::number);
    let all = rolls.into_iter().flat_map(|r| &r.gives);
    all.filter_map(|g| said(g, &of)).collect()
}

fn said(g: &Gives, of: &dyn Fn(&str) -> Option<f64>) -> Option<String> {
    let of = |f: &str| of(f).unwrap_or(0.0);
    let (chance, least, most) = (of(&g.chance).min(100.0), of(&g.least), of(&g.most));
    if chance <= 0.0 || most <= 0.0 {
        return None;
    }
    let what = &g.what[usize::from(most > 1.0)];
    let many = match least < most {
        true => format!("{least} to {most}"),
        false => most.to_string(),
    };
    Some(match chance >= 100.0 {
        true => format!("Always {many} {what}"),
        false => format!("{} chance of {many} {what}", percent(chance)),
    })
}

/// What is said of a loot table over its fields.
pub(crate) fn told(ui: &mut Ui, now: &Now<'_>, thing: &Thing) {
    let all = gives(now, thing);
    if all.is_empty() {
        return;
    }
    ui.scope(|ui| sentences(ui, all));
}

fn sentences(ui: &mut Ui, all: Vec<String>) {
    let ink = Look::of(ui).text;
    ui.add_space(3.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.spacing_mut().interact_size.y = 18.0;
    for one in all {
        ui.horizontal(|ui| {
            ui.add_space(PAD);
            draw::say(ui, one, theme::text(), ink);
        });
    }
}

impl Made {
    /// How often it came in so many draws, and how many of it when that is another number.
    fn said(&self, draws: usize) -> String {
        let all = number(usize::try_from(self.all).unwrap_or(0));
        let of = match draws {
            1 => String::new(),
            _ => format!("in {}", count(self.draws, "roll")),
        };
        match (of.is_empty(), usize::try_from(self.all) == Ok(self.draws)) {
            (_, true) => of,
            (true, false) => format!("× {all}"),
            (false, false) => format!("{of}, {all} in all"),
        }
    }
}

impl Told {
    fn of(draws: &Arc<Vec<Draw>>) -> Self {
        let mut made: BTreeMap<u32, Made> = BTreeMap::new();
        for draw in draws.iter() {
            let mut seen = BTreeSet::new();
            for (class, n, name) in draw {
                let one = made.entry(*class).or_insert_with(|| Made {
                    class: *class,
                    name: name.clone(),
                    draws: 0,
                    all: 0,
                });
                one.draws += usize::from(seen.insert(*class));
                one.all += i64::from(*n);
            }
        }
        let mut made: Vec<Made> = made.into_values().collect();
        made.sort_by(|a, b| b.draws.cmp(&a.draws).then_with(|| a.name.cmp(&b.name)));
        Self {
            of: Arc::clone(draws),
            nothing: draws.iter().filter(|d| d.is_empty()).count(),
            made,
        }
    }

    /// How much came of it, in a line.
    fn sum(&self) -> String {
        let times = self.of.len();
        let all: usize = self.of.iter().map(Vec::len).sum();
        match (times, self.nothing) {
            (1, 0) => format!("Rolled once: {}", count(all, "item")),
            (1, _) => "Rolled once: nothing".to_owned(),
            (_, 0) => format!("Rolled {} times: {}", number(times), count(all, "item")),
            (_, n) => {
                let all = count(all, "item");
                let nothing = match n {
                    1 => "once".to_owned(),
                    n => format!("{} times", number(n)),
                };
                format!(
                    "Rolled {} times: {all}, and nothing {nothing}",
                    number(times)
                )
            }
        }
    }

    fn show(&self, ui: &mut Ui, now: &Now<'_>) {
        let look = Look::of(ui);
        draw::say(ui, self.sum(), theme::bold(), look.text);
        ui.add_space(4.0);
        for made in self.made.iter().take(SHOWN) {
            let item = item_of(now, made.class).and_then(|i| now.look(i));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let from = ui.cursor().min.x;
                let icon = item.as_ref().and_then(|t| Looks::of(now, t));
                match icon.and_then(|key| now.icon(key)) {
                    Some(icon) => drop(icon.show(ui, PICTURE)),
                    None => drop(ui.allocate_space(vec2(PICTURE, PICTURE))),
                }
                match &item {
                    Some(t) if draw::link(ui, &made.name).clicked() => {
                        now.wish(Wish::Choose(t.item));
                    }
                    Some(_) => {}
                    None => drop(draw::weak(ui, made.name.as_str())),
                }
                ui.add_space((from + NAME - ui.cursor().min.x).max(0.0));
                let words = made.said(self.of.len());
                draw::weak(ui, words);
            });
        }
        if let Some(more) = self.made.len().checked_sub(SHOWN).filter(|n| *n > 0) {
            draw::weak(ui, format!("… {} more", number(more)));
        }
    }
}

impl Rolling {
    pub fn new(of: ItemId) -> Self {
        Self { of, told: None }
    }

    pub fn title(&self, now: &Now<'_>) -> String {
        let thing = now.look(self.of);
        thing.map_or_else(|| "Not Found".to_owned(), |t| format!("Roll {}", t.title))
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let rect = ui.max_rect().shrink2(vec2(PAD + 4.0, 0.0));
        let thing = now.look(self.of);
        let of = thing.as_ref().and_then(|t| Some((t, rolls(now, t)?)));
        let (Some((thing, rolls)), Some(play)) = (of, now.play) else {
            let mut ui = draw::area(ui, rect.shrink2(vec2(0.0, PAD)));
            draw::weak(&mut ui, "This loot table doesn't exist in this month.");
            return;
        };
        ScrollArea::vertical()
            .id_salt(("roll", self.of))
            .auto_shrink(false)
            .show(&mut draw::area(ui, rect), |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add_space(8.0);
                self.page(ui, now, (thing, rolls), &play.heard);
                ui.add_space(24.0);
            });
    }

    fn page(&mut self, ui: &mut Ui, now: &Now<'_>, of: (&Thing, &Rolls), heard: &Heard) {
        let look = Look::of(ui);
        let (thing, rolls) = of;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            draw::say(ui, "Roll", theme::title(), look.text);
            if draw::link(ui, &thing.title).clicked() {
                now.wish(Wish::Choose(thing.item));
            }
            draw::weak(ui, format!("in {}", now.month(now.at)));
        });
        for one in gives(now, thing) {
            draw::say(ui, one, theme::text(), look.text);
        }
        let own = number_of(&thing.own);
        let other = rolls.after.and_then(|kind| {
            let form = &now.schema().kinds[usize::from(kind)].item;
            let first = form.split(' ').next()?;
            let item = now.view().item(&format!("{first} {own}"))?;
            now.look(item).filter(|t| t.is_here())
        });
        if let Some(other) = other {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                draw::weak(ui, "This table can't be rolled:");
                if draw::link(ui, &other.title).clicked() {
                    now.wish(Wish::Open(Page::Roll(other.item)));
                }
                draw::weak(ui, "has the same number, and the server rolls that one.");
            });
            return;
        }
        let Ok(table) = own.parse() else { return };
        let last = heard.with(self.of, now.at);
        if last.is_none() {
            note(
                ui,
                "See what this table gives. A real server rolls it, and nothing is saved.",
            );
        }
        let stage = last.map_or(&Stage::Idle, |_| &heard.tried.stage);
        let ask = |times: u32, fetch: bool| {
            now.wish(Wish::Play(Ask::Talk(Box::new(Tryout {
                item: thing.item,
                asks: lyceum_play::Ask::Roll { table, times },
                fetch,
            }))));
        };
        ui.add_space(4.0);
        if !matches!(stage, Stage::Missing(_)) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let free = !stage.busy() && !now.is_busy();
                for (times, words) in TIMES {
                    if draw::main_button(ui, words, free).clicked() && free {
                        ask(times, false);
                    }
                }
            });
        }
        if step(ui, heard, stage) {
            let times = last.map_or(1, |a| match a.asks {
                lyceum_play::Ask::Roll { times, .. } => times,
                lyceum_play::Ask::Talk(_) => 1,
            });
            ask(times, true);
        }
        let Some(draws) = last.and_then(|_| heard.tried.rolled()) else {
            return;
        };
        if !self
            .told
            .as_ref()
            .is_some_and(|t| Arc::ptr_eq(&t.of, draws))
        {
            self.told = Some(Told::of(draws));
        }
        ui.add_space(6.0);
        if heard.since > 0 {
            let since = count(heard.since, "change");
            draw::weak(
                ui,
                format!("From before your last {since}. Roll again to include them."),
            );
        }
        if let Some(told) = &self.told {
            told.show(ui, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_table_gives_is_said_in_words() {
        let gives = Gives {
            chance: "c".into(),
            least: "l".into(),
            most: "m".into(),
            what: ["item".into(), "items".into()],
        };
        let said = |c: f64, l: f64, m: f64| {
            let of = move |f: &str| {
                Some(match f {
                    "c" => c,
                    "l" => l,
                    _ => m,
                })
            };
            said(&gives, &of)
        };
        assert_eq!(said(50.0, 1.0, 3.0).unwrap(), "50% chance of 1 to 3 items");
        assert_eq!(said(100.0, 1.0, 1.0).unwrap(), "Always 1 item");
        assert_eq!(said(0.0, 1.0, 3.0), None);
        assert_eq!(said(50.0, 0.0, 0.0), None);
    }

    #[test]
    fn the_commonest_comes_first_and_each_draw_counts_once() {
        let axe = |n: i32| (1, n, "Axe".to_owned());
        let coin = |n: i32| (273, n, "Pyreal".to_owned());
        let draws = vec![
            vec![axe(1), axe(1)],
            vec![],
            vec![coin(200), axe(1)],
            vec![coin(5)],
            vec![coin(1)],
        ];
        let told = Told::of(&Arc::new(draws));
        let made: Vec<_> = (told.made.iter())
            .map(|m| (m.name.as_str(), m.draws, m.all))
            .collect();
        assert_eq!(made, [("Pyreal", 3, 206), ("Axe", 2, 3)]);
        let said: Vec<_> = told.made.iter().map(|m| m.said(5)).collect();
        assert_eq!(said, ["in 3 rolls, 206 in all", "in 2 rolls, 3 in all"]);
        let once = Told::of(&Arc::new(vec![vec![axe(1), coin(5)]]));
        let said: Vec<_> = once.made.iter().map(|m| m.said(1)).collect();
        assert_eq!(said, ["", "× 5"]);
        assert_eq!(told.sum(), "Rolled 5 times: 6 items, and nothing once");
    }
}
