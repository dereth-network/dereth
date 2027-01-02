//! The month a person works in, in the real game: who plays it, what comes along, one button, and
//! then how far it is and what can be done while it is played.

use std::time::Duration;

use egui::{
    vec2, Align, Button, CornerRadius, Frame, Label, Layout, RichText, ScrollArea, Stroke, Ui,
};
use lyceum_annals::stands::Point;
use lyceum_annals::tell::{count, number};
use lyceum_annals::Atlas;
use lyceum_play::who::{kinds, Kind, MOST};
use lyceum_play::{Stage, Who};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD, ROW};
use lyceum_widgets::tick::tick;
use lyceum_widgets::value::Whole;
use lyceum_widgets::{Chip, Icon};

use super::cast::Cast;
use super::send::note;
use super::Page;
use crate::cast as own;
use crate::draw;
use crate::files::lacks_land;
use crate::panel::{Now, Wish};
use crate::pick::{choices, Pick};
use crate::playing::{Ask, Glance, Played};
use crate::stands::{called, place, Stand};
use crate::verbs::Verb;

/// The steps from a month to the game, and what is said while each is done.
pub(super) const STEPS: [(Stage, &str); 5] = [
    (Stage::Writing, "Exporting the month"),
    (Stage::Making, "Preparing game files"),
    (Stage::Serving, "Starting the server"),
    (Stage::Meeting, "Creating your character"),
    (Stage::Joining, "Starting the game"),
];

/// What is said while the game that was closed is still in the world.
const LEAVES: &str = "Waiting for the last game to close";

/// The kinds of player that every month has the skills of, by their ids: they are offered first.
const EVERYWHERE: [&str; 3] = ["melee-heavy", "archer", "war-mage"];

/// So many things are told one by one.
const LINES: usize = 120;

/// The page a month is played from.
#[derive(Debug)]
pub(crate) struct Play {
    form: FormState,
    /// The person's own characters.
    cast: Cast,
    /// The kinds of player there are.
    kinds: Vec<Kind>,
}

impl Default for Play {
    fn default() -> Self {
        let mut kinds = kinds();
        let first = |id: &str| EVERYWHERE.iter().position(|e| *e == id);
        kinds.sort_by_key(|k| first(&k.id).unwrap_or(EVERYWHERE.len()));
        Self {
            form: FormState::default(),
            cast: Cast::default(),
            kinds,
        }
    }
}

/// How long something took or takes: `2.4 s`, `48 s`, `1 min 5 s`.
pub(super) fn lasting(time: Duration, exact: bool) -> String {
    let s = time.as_secs();
    match s {
        0..10 if exact => format!("{:.1} s", time.as_secs_f64()),
        0..60 => format!("{s} s"),
        _ => format!("{} min {} s", s / 60, s % 60),
    }
}

/// Has the window look again when the seconds of `time`, which goes on, are another number.
pub(super) fn tick_on(ui: &Ui, time: Duration) {
    let left = Duration::from_secs(1) - Duration::from_nanos(u64::from(time.subsec_nanos()));
    ui.ctx().request_repaint_after(left);
}

/// What the window's first line says of the game: a press plays the month, or leads to where all
/// of it is seen.
pub(crate) fn mark(ui: &mut Ui, glance: &Glance, month: &str) -> Vec<Wish> {
    let look = Look::of(ui);
    let name = glance.of.as_ref().map_or("", |p| p.month.as_str());
    let since = match glance.since {
        0 => String::new(),
        n => format!(", {} not included", count(n, "change")),
    };
    let (icon, words, ink) = match &glance.seen.stage {
        Stage::Idle => (Icon::Ahead, "Play".to_owned(), look.text),
        Stage::Playing => (Icon::Ahead, format!("Playing {name}{since}"), look.accent),
        Stage::Left => (Icon::Ring, "Game closed".to_owned(), look.weak),
        Stage::Missing(_) => (Icon::Ask, "Missing files".to_owned(), look.ask.ink),
        Stage::Failed(_) => (Icon::Ask, format!("Couldn't play {name}"), look.ask.ink),
        busy => {
            let time = glance.takes().unwrap_or_default();
            tick_on(ui, time);
            let what = match busy {
                Stage::Joining => "Starting the game",
                Stage::Leaving => LEAVES,
                _ => "Preparing",
            };
            let words = format!("{what}, {}", lasting(time, false));
            (Icon::Ring, words, look.accent)
        }
    };
    let idle = glance.seen.stage == Stage::Idle;
    let press = draw::icon_button(ui, icon, &words, ink);
    let hint = if idle {
        format!("Play {month} in the real game, changes included (Ctrl+P)")
    } else {
        "Show status and options".to_owned()
    };
    if !press.on_hover_text(hint).clicked() {
        return Vec::new();
    }
    let mut out = vec![Wish::Open(Page::Play)];
    out.extend(idle.then_some(Wish::Play(Ask::Month { fetch: false })));
    out
}

/// Lets the person choose a place that has a name, to have their character at.
fn places(atlas: &Atlas) -> Pick {
    let all = atlas.sites().iter().map(|s| {
        let point = Point {
            cell: s.cell,
            at: s.at,
        };
        let place = place(point);
        let group = if s.is_inside() {
            "Dungeons"
        } else {
            "Outdoors"
        };
        let said = called(Some(atlas), point);
        let name = s.title();
        // One near a greater one is told by itself.
        let words = if said.starts_with(&name) {
            said
        } else {
            name.clone()
        };
        (Stand { place, name }, (words, group.to_owned()))
    });
    let (stands, all): (Vec<Stand>, Vec<_>) = all.unzip();
    Pick {
        asks: "Where do you want to go?",
        all: choices(all),
        then: Box::new(move |i| Wish::Play(Ask::At(stands[i].clone()))),
    }
}

/// A button that lets the person choose a place, once they are known.
fn somewhere(ui: &mut Ui, now: &Now<'_>, words: &str) {
    let mut sight = now.sight.borrow_mut();
    let atlas = sight.atlas(now);
    let button = ui.add_enabled(atlas.is_some(), Button::new(words));
    if let Some(atlas) = atlas.filter(|_| button.clicked()) {
        now.wish(Wish::Pick(places(atlas)));
    }
}

/// A line with a shape before it.
pub(super) fn line(ui: &mut Ui, (icon, tone): (Icon, egui::Color32), words: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (_, at) = ui.allocate_space(vec2(14.0, ROW - 4.0));
        icon.paint(ui.painter(), at.center(), 12.0, tone);
        let ink = Look::of(ui).text;
        let words = RichText::new(words).font(theme::text()).color(ink);
        ui.add(Label::new(words).wrap());
    });
}

impl Play {
    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let Some(glance) = now.play else { return };
        let inner = ui.max_rect().shrink2(vec2(PAD + 4.0, 0.0));
        let mut ui = draw::area(ui, inner);
        ScrollArea::vertical()
            .id_salt("play")
            .auto_shrink(false)
            .show(&mut ui, |ui| {
                ui.set_max_width(ui.available_width().min(620.0));
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.add_space(8.0);
                head(ui, now, glance);
                if let Some(played) = &glance.of {
                    ui.add_space(4.0);
                    card(ui, now, glance, played, &self.kinds);
                }
                self.button(ui, now, glance);
                ui.add_space(10.0);
                self.who(ui, now, glance);
                ui.add_space(10.0);
                along(ui, now, glance);
                ui.add_space(12.0);
            });
    }

    /// What plays the month as it is by now, unless it is played so.
    fn button(&self, ui: &mut Ui, now: &Now<'_>, glance: &Glance) {
        let month = now.month(now.at);
        let on = glance.is_on();
        let here = glance.is_here(now.at);
        if here && matches!(glance.seen.stage, Stage::Missing(_)) {
            // That is said with the files.
            return;
        }
        let who = glance.trip.as_ref().zip(now.along);
        let own = || own::who(now, glance.cast.as_deref().map(Vec::as_slice));
        let who = who.map(|(trip, along)| trip.who(&own(), along));
        let other = |p: &Played| who.as_ref().is_some_and(|w| !w.is_still(&p.who));
        let another = glance.of.as_ref().is_some_and(|p| other(p));
        let words = match (on, here, glance.since) {
            (false, ..) if glance.of.is_some() => format!("Play {month} Again"),
            (false, ..) => format!("Play {month}"),
            (true, false, _) => format!("Play {month} Instead"),
            (true, true, 0) if another => "Restart with New Settings".to_owned(),
            (true, true, 0) => return,
            (true, true, 1) => "Restart with 1 New Change".to_owned(),
            (true, true, n) => format!("Restart with {} New Changes", number(n)),
        };
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if draw::main_button(ui, &words, true).clicked() {
                now.wish(Wish::Play(Ask::Month { fetch: false }));
            }
            if !(on && here) {
                somewhere(ui, now, "Start at a Location…");
            }
        });
    }

    /// The character it is played with.
    fn who(&mut self, ui: &mut Ui, now: &Now<'_>, glance: &Glance) {
        let look = Look::of(ui);
        draw::say(ui, "Test character", theme::bold(), look.text);
        if let Some(all) = &glance.cast {
            if let Some(one) = self.cast.list(ui, now, all, &self.kinds) {
                self.cast.one(ui, now, glance, one, &self.kinds);
                return;
            }
        }
        let who = &now.taste.who;
        let mut next = who.clone();
        let form = &mut self.form;
        form.about("who plays");
        (form.names, form.from) = (200.0, 0.0);
        let picked = profession(ui, form, now, &self.kinds, &who.kind);
        if let Some(kind) = picked.set {
            next.kind = kind;
        }
        let lacks = picked.lacks;
        let highest = glance.trip.as_ref().map(|t| t.highest);
        let level = highest.map_or(who.level, |h| who.level.min(h));
        let limits = 1..=i64::from(highest.unwrap_or(who.level).max(1));
        let hint = highest.map_or_else(String::new, |h| {
            format!("Up to {h} in {}", now.month(now.at))
        });
        let set = Field::new("level", "Level").short().hint(hint).whole(
            ui,
            form,
            i64::from(level),
            &Whole::new().within(limits),
        );
        if let Some(level) = set.set.and_then(|l| u32::try_from(l).ok()) {
            next.level = level;
        }
        let set = Field::new("unseen", "Ignored by monsters")
            .hint("Monsters don't notice your character, so you can look around safely.")
            .yes_no(ui, form, who.unseen);
        if let Some(unseen) = set.set {
            next.unseen = unseen;
        }
        if next != *who {
            now.wish(Wish::Who(next));
        }
        ui.add_space(3.0);
        if lacks {
            let words = format!(
                "This profession uses skills that don't exist in {}. Select another.",
                now.month(now.at)
            );
            line(ui, (Icon::Ask, look.ask.ink), &words);
        } else {
            note(
                ui,
                "The character gets skills and gear that fit this level.",
            );
        }
        if glance.usual {
            self.cast.usual(ui, now);
        }
    }
}

/// What comes of a line for the profession.
pub(super) struct Picked {
    /// The one the person chose, by its id.
    pub set: Option<String>,
    /// Whether the month lacks the skills of the one that is chosen.
    pub lacks: bool,
}

/// The line for the profession `is`, one of `kinds`: those the month has the skills of are offered,
/// and the one that is chosen.
pub(super) fn profession(
    ui: &mut Ui,
    form: &mut FormState,
    now: &Now<'_>,
    kinds: &[Kind],
    is: &str,
) -> Picked {
    let there: Vec<(&Kind, String)> = (kinds.iter())
        .filter_map(|k| match calls(now, k, now.at) {
            Some(name) => Some((k, name)),
            None if k.id == is => Some((k, k.called(|_| true)?)),
            None => None,
        })
        .collect();
    let names: Vec<&str> = there.iter().map(|k| k.1.as_str()).collect();
    let at = there.iter().position(|k| k.0.id == is);
    let kind = Field::new("kind", "Profession").hint(format!(
        "Professions whose skills exist in {}",
        now.month(now.at)
    ));
    let set = kind.one_of(ui, form, at, &names).set;
    Picked {
        set: set.map(|i| there[i].0.id.clone()),
        lacks: at.is_some_and(|i| calls(now, there[i].0, now.at).is_none()),
    }
}

/// What the month at `at` calls `kind`; `None` when that month lacks its skills.
pub(super) fn calls(now: &Now<'_>, kind: &Kind, at: usize) -> Option<String> {
    let (refs, meaning) = (now.picture.refs(), &now.world.annals.schema.meaning);
    kind.called(|skill| refs.game_has(meaning, "Skill", skill, at))
}

/// Which month it is, and what of the person's is in it.
fn head(ui: &mut Ui, now: &Now<'_>, glance: &Glance) {
    let look = Look::of(ui);
    let month = now.month(now.at);
    draw::say(ui, format!("Play {month}"), theme::title(), look.text);
    let whose = match now.picture.theirs {
        Some(_) if now.picture.is_own() => "from your older copy",
        Some(_) => "under review",
        None => "you made",
    };
    let (n, later) = glance
        .trip
        .as_ref()
        .map_or((None, 0), |t| (Some(t.changes), t.later));
    let with = match n {
        None => String::new(),
        Some(0) if now.picture.theirs.is_some() => " It includes no changes yet.".to_owned(),
        // What was saved before is in it all the same.
        Some(0) => String::new(),
        Some(1) => format!(" It includes the change {whose}."),
        Some(n) => format!(" It includes the {} changes {whose}.", number(n)),
    };
    note(
        ui,
        &format!("Play this month in the real game, on a private server on your computer.{with}"),
    );
    if later > 0 {
        let are = if later == 1 { "is" } else { "are" };
        let words = format!(
            "{} in later months {are} not included.",
            count(later, "change")
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            draw::weak(ui, words);
            if draw::link(ui, "View Changes").clicked() {
                now.wish(Wish::Open(Page::Changes));
            }
        });
    }
}

/// How far what is played is, and what can be done to it.
fn card(ui: &mut Ui, now: &Now<'_>, glance: &Glance, played: &Played, kinds: &[Kind]) {
    let look = Look::of(ui);
    let (stage, month) = (&glance.seen.stage, &played.month);
    let title = match stage {
        Stage::Idle => return,
        Stage::Playing => format!("Playing {month}"),
        Stage::Left | Stage::Leaving => "Game closed".to_owned(),
        Stage::Missing(_) => format!("Missing files for {month}"),
        Stage::Failed(_) => format!("Couldn't play {month}"),
        _ => format!("Preparing {month}"),
    };
    Frame::new()
        .fill(look.paper)
        .stroke(Stroke::new(1.0, look.edge))
        .corner_radius(CornerRadius::same(theme::ROUND))
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal(|ui| {
                draw::say(ui, title, theme::bold(), look.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let words = if glance.is_on() { "Stop" } else { "Close" };
                    if ui.button(words).clicked() {
                        now.wish(Wish::Play(Ask::Stop));
                    }
                });
            });
            match stage {
                Stage::Playing => plays(ui, now, glance, played, kinds),
                Stage::Left => {
                    note(ui, "The server is still running, so rejoining is quick.");
                    ui.add_space(4.0);
                    if draw::main_button(ui, "Reopen Game", true).clicked() {
                        now.wish(Wish::Play(Ask::Again));
                    }
                }
                Stage::Missing(all) => missing(ui, now, all),
                Stage::Failed(why) => failed(ui, now, glance, why),
                Stage::Leaving => {
                    let time = glance.seen.since.elapsed();
                    tick_on(ui, time);
                    note(ui, &format!("{LEAVES}… {}", lasting(time, false)));
                }
                _ => steps(ui, glance),
            }
        });
}

/// What is done until a month is played, with how long each step took.
fn steps(ui: &mut Ui, glance: &Glance) {
    let look = Look::of(ui);
    let seen = &glance.seen;
    let at = STEPS.iter().position(|s| s.0 == seen.stage);
    for (i, (stage, words)) in STEPS.iter().enumerate() {
        let took = seen.took.iter().find(|t| t.0 == *stage).map(|t| t.1);
        let (icon, tone, font, ink, time) = if at == Some(i) {
            let time = seen.since.elapsed();
            tick_on(ui, time);
            let ink = look.text;
            (
                Icon::Ahead,
                look.accent,
                theme::bold(),
                ink,
                Some(lasting(time, false)),
            )
        } else if let Some(took) = took {
            let time = Some(lasting(took, true));
            (Icon::Check, look.new.ink, theme::text(), look.text, time)
        } else {
            (Icon::Ring, look.faint, theme::text(), look.weak, None)
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (_, box_) = ui.allocate_space(vec2(14.0, ROW - 2.0));
            icon.paint(ui.painter(), box_.center(), 12.0, tone);
            let left = ui.cursor().min.x;
            draw::say(ui, *words, font, ink);
            if let Some(time) = time {
                ui.add_space((left + 270.0 - ui.cursor().min.x).max(0.0));
                draw::weak(ui, time);
            }
        });
    }
    if seen.stage == Stage::Making {
        ui.add_space(2.0);
        if seen.got > 0 {
            note(ui, &format!("Downloaded {} MB.", seen.got / 1_000_000));
        }
        note(
            ui,
            "The first time you play a month, its files have to be built, which takes about a \
             minute. After that it only takes seconds.",
        );
    }
}

/// What there is to know and to do while the game is on.
fn plays(ui: &mut Ui, now: &Now<'_>, glance: &Glance, played: &Played, kinds: &[Kind]) {
    let look = Look::of(ui);
    let Who {
        kind,
        level,
        unseen,
        ..
    } = &played.who;
    let kind = kinds
        .iter()
        .find(|k| k.id == *kind)
        .and_then(|k| calls(now, k, played.at).or_else(|| k.called(|_| true)))
        .unwrap_or_default();
    let name = glance.seen.made.as_ref().map_or("", |m| m.name.as_str());
    let alone = if *unseen { ", no aggro" } else { "" };
    note(
        ui,
        &format!("Your character: {name}, {kind}, level {level}{alone}."),
    );
    let goes_on = played.who.own.as_ref().is_some_and(|o| o.goes_on);
    if goes_on && !glance.seen.left.is_empty() {
        let names = glance.seen.left.iter().map(|class| played.called(*class));
        let names: Vec<String> = names.collect();
        let words = format!(
            "Not in {name}'s inventory: {}. Reset {name} to include them.",
            names.join(", ")
        );
        note(ui, &words);
    } else if !glance.seen.left.is_empty() {
        let names = glance.seen.left.iter().map(|class| played.called(*class));
        let names: Vec<String> = names.collect();
        let words = format!("Couldn't add to your inventory: {}", names.join(", "));
        line(ui, (Icon::Ask, look.ask.ink), &words);
    }
    if let Some(why) = &glance.seen.refused {
        let words = format!("That didn't work: {why}");
        line(ui, (Icon::Ask, look.ask.ink), &words);
    }
    if !glance.is_here(now.at) {
        return;
    }
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        somewhere(ui, now, "Teleport…");
        let thing = now.thing.and_then(|i| now.look(i));
        let thing = thing.filter(|t| Verb::See.can(t) && !t.carries && glance.since == 0);
        if let Some(t) = thing {
            let words = format!("Go to {}", t.title);
            if ui.button(words).clicked() {
                now.wish(Wish::Play(Ask::See(t.item)));
            }
        }
    });
}

/// The files that aren't here, and the way to have them.
fn missing(ui: &mut Ui, now: &Now<'_>, all: &[String]) {
    let look = Look::of(ui);
    for what in all {
        line(ui, (Icon::Ask, look.ask.ink), what);
    }
    ui.add_space(4.0);
    // What a world's own land lacks is made on this computer, and nothing is played before.
    if lacks_land(now) {
        if draw::main_button(ui, "Check Again", true).clicked() {
            now.wish(Wish::Play(Ask::Month { fetch: false }));
        }
        return;
    }
    note(
        ui,
        "They can be downloaded. This is only needed once and takes a few minutes.",
    );
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let ask = |fetch: bool| now.wish(Wish::Play(Ask::Month { fetch }));
        if draw::main_button(ui, "Download and Play", true).clicked() {
            ask(true);
        }
        let again = ui.button("Check Again");
        let hint = "Starts the game if you've put the files in place";
        if again.on_hover_text(hint).clicked() {
            ask(false);
        }
    });
}

/// Why it can't be played, and where more is said of it.
fn failed(ui: &mut Ui, now: &Now<'_>, glance: &Glance, why: &str) {
    let look = Look::of(ui);
    line(ui, (Icon::Ask, look.ask.ink), &draw::capital(why));
    let Some(log) = &glance.log else { return };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(22.0);
        let name = log.file_name().unwrap_or_default().to_string_lossy();
        draw::weak(ui, format!("Details are in {name}.")).on_hover_text(log.to_string_lossy());
        if now.sent.reveals && draw::link(ui, "Show in Folder").clicked() {
            now.wish(Wish::Reveal(log.clone()));
        }
    });
}

/// The things a character has with it.
fn along(ui: &mut Ui, now: &Now<'_>, glance: &Glance) {
    let look = Look::of(ui);
    let (Some(trip), Some(choice)) = (&glance.trip, now.along) else {
        return;
    };
    let n = trip.along(choice).count();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        draw::say(ui, "Starting inventory", theme::bold(), look.text);
        if n > 0 {
            draw::weak(ui, count(n, "item"));
        }
    });
    let mut room = MOST;
    for c in trip.things.iter().take(LINES) {
        let out = choice.is_out(&c.own);
        if !out && room == 0 {
            continue;
        }
        room -= usize::from(!out);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mut on = !out;
            if tick(ui, &mut on, &c.title).changed() {
                now.wish(Wish::Leave(c.own.clone(), !on));
            }
            if let Some(mark) = c.mark {
                ui.add(Chip::of(mark));
            }
        });
    }
    let more = trip
        .things
        .iter()
        .filter(|c| !choice.is_out(&c.own))
        .count()
        - n;
    if more > 0 {
        let words = format!(
            "{} more can't be included. A character can start with at most {MOST} items. Clear \
             some checkboxes to make room.",
            number(more)
        );
        note(ui, &words);
    }
    ui.add_space(3.0);
    let words = if trip.things.is_empty() {
        "Items that you add or change in this month are included automatically. To include \
         another item, right-click it and select “Add to Starting Inventory”."
    } else {
        "To include another item, right-click it and select “Add to Starting Inventory”."
    };
    note(ui, words);
}
