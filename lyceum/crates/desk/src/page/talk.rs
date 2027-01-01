//! A talk with a character, tried without the game: what the player does and who they are at the
//! left, what the character says and does at the right. A server of the month answers, and nothing
//! of it is kept. Once it was asked, whatever is chosen is tried at once.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use dereth_client_contract::chat::failure::handle_failure_event;
use dereth_progression::conversation::{Answered, Deed, Done, Ended, Heard as Words, How, Why};
use dereth_progression::order::Item;
use egui::{vec2, Label, RichText, ScrollArea, Ui};
use lyceum_annals::tell::{count, number};
use lyceum_annals::{Entries, ItemId, ListOf, Read};
use lyceum_play::{Stage, Talk};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::value::Whole;
use lyceum_widgets::{Icon, Offer};

use super::play::{lasting, line, tick_on, STEPS};
use super::send::note;
use super::{Inside, Page};
use crate::draw;
use crate::panel::{Now, Wish};
use crate::playing::Ask;
use crate::thing::{item_of, number_of, value, Thing};
use crate::trying::{Asked, Heard, Tryout};

/// How wide the player's side is.
const SIDE: f32 = 380.0;
/// How wide the names are of what is typed there, and those of quests and things.
const NAMES: f32 = 70.0;
const LONG: f32 = 236.0;
/// How wide what is said gets.
const WIDE: f32 = 720.0;
/// Where a line of a talk begins: before it stands when it was.
const TIMES: f32 = 54.0;
/// So many things are offered for what is typed.
const OFFERED: usize = 12;

/// How long ago a quest was done, as a person chooses it.
const AGO: [(u32, &str); 7] = [
    (0, "Just now"),
    (3600, "1 hour ago"),
    (12 * 3600, "12 hours ago"),
    (24 * 3600, "1 day ago"),
    (7 * 24 * 3600, "1 week ago"),
    (31 * 24 * 3600, "1 month ago"),
    (366 * 24 * 3600, "1 year ago"),
];

/// The page of one character.
#[derive(Debug)]
pub(crate) struct Talking {
    pub of: ItemId,
    does: Vec<Deed>,
    /// The quests and the things that are talked of, those the player has none of among them.
    quests: BTreeMap<String, Done>,
    carries: Vec<Item>,
    luck: u32,
    form: FormState,
    /// What the script names, for the picture and the month it was read in.
    asks: Option<((u64, usize), Asks)>,
    /// The last answer.
    told: Option<Told>,
}

/// What a script asks a player about.
#[derive(Clone, Debug, Default)]
struct Asks {
    quests: Vec<String>,
    /// By their classes.
    things: Vec<u32>,
}

/// An answer, with the lines of the script that ran in words.
#[derive(Debug)]
struct Told {
    asked: Rc<Asked>,
    answer: Arc<Answered>,
    /// Of each step the set its line is in, and the line itself.
    lines: Vec<Option<(String, String)>>,
}

/// The list in which `thing` says what it says and does to a player, when it does and that can be
/// tried.
pub(crate) fn script<'a>(now: &Now<'a>, thing: &Thing) -> Option<&'a str> {
    now.play?;
    let schema = now.schema();
    let talks = schema.meaning.talks(thing.kind)?;
    let is = schema.classes() == Some(thing.kind) && thing.is_here();
    is.then_some(talks.field.as_str())
}

/// What the class with the number `class` is called.
fn called(now: &Now<'_>, class: u32) -> String {
    let thing = item_of(now, class).and_then(|i| now.look(i));
    thing.map_or_else(|| format!("WCID {class}"), |t| t.title.clone())
}

impl Asks {
    fn of(now: &Now<'_>, thing: &Thing, field: &str) -> Self {
        let (view, schema) = (now.view(), now.schema());
        let mut out = Self::default();
        let quests = schema.meaning.talks(thing.kind).and_then(|t| t.quests);
        let quests = quests.map(|k| schema.kinds[usize::from(k)].item.as_str());
        let word = |form: &str| form.split(' ').next().map(str::to_owned);
        let quests = quests.and_then(word);
        let things = schema.classes().map(|k| &schema.kinds[usize::from(k)].item);
        let things = things.and_then(|f| word(f));
        let field = view.name_id(field);
        let refs = now.picture.refs();
        for n in refs.names(&view, &now.picture.words, thing.item, thing.month) {
            let Some((kind, name)) = n.name.split_once(' ') else {
                continue;
            };
            if Some(n.field) != field || n.gives {
                continue;
            }
            if Some(kind) == quests.as_deref() {
                if !out.quests.iter().any(|q| q == name) {
                    out.quests.push(name.to_owned());
                }
            } else if let (true, Ok(class)) = (Some(kind) == things.as_deref(), name.parse()) {
                if !out.things.contains(&class) {
                    out.things.push(class);
                }
            }
        }
        out
    }
}

impl Told {
    fn of(asked: &Rc<Asked>, answer: &Arc<Answered>) -> Self {
        Self {
            lines: words(asked, answer).unwrap_or_else(|| vec![None; answer.steps.len()]),
            asked: Rc::clone(asked),
            answer: Arc::clone(answer),
        }
    }
}

/// The lines that ran, in the words they are read in, of the character's own script.
fn words(asked: &Asked, answer: &Answered) -> Option<Vec<Option<(String, String)>>> {
    let picture = &asked.picture;
    let (view, schema) = (picture.view(), &picture.world.annals.schema);
    let thing = Thing::of(picture, asked.item, asked.at)?;
    let field = &schema.meaning.talks(thing.kind)?.field;
    let of = ListOf::new(thing.kind, field);
    let part = of.lists(schema).first().map(|p| (*p).to_owned())?;
    let within = of.within(&part);
    let row = |f: &str| value(&view, &thing.state, f);
    let sets = Entries::new(&view, &picture.words, thing.month, &of);
    let lines = Entries::new(&view, &picture.words, thing.month, &within);
    let list = row(field)?.list()?;
    let with = asked.talk()?.with;
    let say = |all: lyceum_annals::entries::Said| {
        let parts = [all.sort, all.main].into_iter().chain(all.rest);
        let parts: Vec<String> = parts.filter(|p| !p.is_empty()).collect();
        parts.join(", ")
    };
    let told = answer.steps.iter().map(|step| {
        let ran = step.line.as_ref().filter(|l| l.class == with)?;
        let set = list.get(ran.set?)?;
        let line = set.table()?.get(&part)?.list()?.get(ran.action)?;
        Some((say(sets.said(set, &row)), say(lines.said(line, &row))))
    });
    Some(told.collect())
}

/// The classes a person may mean by `text`, the likeliest first: each with its number and what it is
/// called.
fn found(now: &Now<'_>, text: &str) -> Vec<(String, String)> {
    let kind: Vec<u8> = now.schema().classes().into_iter().collect();
    let (view, words) = (now.view(), &now.picture.words);
    let found = words.find(&view, &kind, text, now.at, OFFERED);
    let one = |item: ItemId| {
        let number = number_of(view.item_name(item)).to_owned();
        (number, words.title(&view, item, now.at))
    };
    found.into_iter().map(one).collect()
}

fn offered(now: &Now<'_>, text: &str) -> Vec<Offer<'static>> {
    let one =
        |(number, title): (String, String)| Offer::new(title).value(number.clone()).note(number);
    found(now, text).into_iter().map(one).collect()
}

/// The class `text` names, by its number or by all of its name.
fn read(now: &Now<'_>, text: &str) -> Result<u32, String> {
    let text = text.trim();
    if let Ok(class) = text.parse() {
        return match item_of(now, class) {
            Some(_) => Ok(class),
            None => Err(format!("There's no weenie with WCID {class}.")),
        };
    }
    let mut found = found(now, text).into_iter();
    let first = found.find(|f| f.1.eq_ignore_ascii_case(text));
    let class = first.and_then(|f| f.0.parse().ok());
    class.ok_or_else(|| "Select an item from the list, or enter its WCID.".to_owned())
}

/// `3 Pyreals`, or only the name of one.
fn several(n: u32, name: &str) -> String {
    match n {
        1 => name.to_owned(),
        n => format!("{} × {name}", number(n as usize)),
    }
}

/// What the player does, as it is read.
fn deed_words(now: &Now<'_>, deed: &Deed, whom: &str) -> String {
    match deed {
        Deed::Uses => format!("Use {whom}"),
        Deed::Gives(i) => format!("Give {}", several(i.count, &called(now, i.class))),
        Deed::Says(text) => format!("Say “{text}”"),
        Deed::Tells(text) => format!("Tell {whom} “{text}”"),
        Deed::Answers(true) => "Answer yes".to_owned(),
        Deed::Answers(false) => "Answer no".to_owned(),
        Deed::Waits(s) => format!("Wait {s} s"),
        Deed::Kills => format!("Kill {whom}"),
    }
}

fn why_words(why: Why) -> &'static str {
    match why {
        Why::Gone => "It's no longer there.",
        Why::NotAsked => "There was no question to answer.",
        Why::NotHad => "You no longer have it.",
        Why::NotAlive => "It can't be killed.",
    }
}

/// What the player reads or hears.
fn heard_words(heard: &Words) -> String {
    let Words { how, who, text } = heard;
    let text = text.trim_end();
    match how {
        How::Says => format!("{who} says, “{text}”"),
        How::Tells => format!("{who} tells you, “{text}”"),
        How::Asks => format!("Yes/No question: {text}"),
        How::Shows => format!("Popup: {text}"),
        How::Acts | How::Writes => text.to_owned(),
        How::Refuses => {
            let (code, with) = text.split_once(' ').unwrap_or((text, ""));
            let said = code
                .parse()
                .ok()
                .and_then(|c| handle_failure_event(c, with));
            said.map_or_else(
                || format!("The server refused this (error {code})."),
                |m| m.body.trim_end().to_owned(),
            )
        }
    }
}

/// How far what was asked last is; whether the person has what is missing for it downloaded.
pub(super) fn step(ui: &mut Ui, heard: &Heard, stage: &Stage) -> bool {
    let look = Look::of(ui);
    match stage {
        Stage::Missing(all) => {
            for what in all {
                line(ui, (Icon::Ask, look.ask.ink), what);
            }
            return draw::main_button(ui, "Download and Run", true).clicked();
        }
        Stage::Failed(why) => line(ui, (Icon::Ask, look.ask.ink), &draw::capital(why)),
        // It is over in a moment.
        Stage::Idle | Stage::Meeting => {}
        stage => {
            let time = heard.tried.since.elapsed();
            tick_on(ui, time);
            let what = STEPS.iter().find(|s| s.0 == *stage).map_or("", |s| s.1);
            let words = format!("{what}, {}", lasting(time, false));
            line(ui, (Icon::Ring, look.accent), &words);
        }
    }
    false
}

impl Talking {
    pub fn new(of: ItemId) -> Self {
        Self {
            of,
            does: vec![Deed::Uses],
            quests: BTreeMap::new(),
            carries: Vec::new(),
            luck: 0,
            form: FormState::default(),
            asks: None,
            told: None,
        }
    }

    pub fn title(&self, now: &Now<'_>) -> String {
        let thing = now.look(self.of);
        thing.map_or_else(
            || "Not Found".to_owned(),
            |t| format!("Talk to {}", t.title),
        )
    }

    /// The talk as it is chosen.
    fn talk(&self, now: &Now<'_>, thing: &Thing) -> Option<Talk> {
        let mut who = now.taste.who.clone();
        who.things.clear();
        let quests = self.quests.iter().filter(|q| q.1.times > 0);
        let carries = self.carries.iter().filter(|i| i.count > 0);
        Some(Talk {
            with: number_of(&thing.own).parse().ok()?,
            who,
            quests: quests.map(|(name, done)| (name.clone(), *done)).collect(),
            carries: carries.cloned().collect(),
            does: self.does.clone(),
            luck: self.luck,
        })
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let rect = ui.max_rect().shrink2(vec2(PAD + 4.0, 0.0));
        let thing = now.look(self.of);
        let of = thing.as_ref().and_then(|t| Some((t, script(now, t)?)));
        let Some((thing, field)) = of else {
            let mut ui = draw::area(ui, rect.shrink2(vec2(0.0, PAD)));
            draw::weak(&mut ui, "This weenie doesn't exist in this month.");
            return;
        };
        let Some(heard) = now.play.map(|p| &p.heard) else {
            return;
        };
        let key = (now.picture.revision, now.at);
        if self.asks.as_ref().is_none_or(|a| a.0 != key) {
            self.asks = Some((key, Asks::of(now, thing, field)));
        }
        let last = heard.with(self.of, now.at);
        if let (Some(asked), Some(answer)) = (last, heard.tried.talk()) {
            let same = |t: &Told| Arc::ptr_eq(&t.answer, answer);
            if !self.told.as_ref().is_some_and(same) {
                self.told = Some(Told::of(asked, answer));
            }
        }
        let (mut left, mut right) = (rect, rect);
        left.max.x = (left.min.x + SIDE).min(rect.max.x);
        right.min.x = (left.max.x + 2.0 * PAD).min(rect.max.x);
        ScrollArea::vertical()
            .id_salt(("talk", self.of, "player"))
            .auto_shrink(false)
            .show(&mut draw::area(ui, left), |ui| {
                ui.set_max_width(SIDE - 14.0);
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.add_space(8.0);
                self.player(ui, now, thing);
                ui.add_space(16.0);
            });
        ScrollArea::vertical()
            .id_salt(("talk", self.of, "said"))
            .auto_shrink(false)
            .show(&mut draw::area(ui, right), |ui| {
                ui.set_max_width(WIDE.min(right.width() - 14.0));
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add_space(8.0);
                self.said(ui, now, (thing, field), heard);
                ui.add_space(24.0);
            });
        // Whatever is chosen is tried at once, as long as the month is as it was asked for.
        let went = last.filter(|_| {
            let stage = &heard.tried.stage;
            heard.since == 0 && matches!(stage, Stage::Idle | Stage::Serving | Stage::Meeting)
        });
        let talk = self.talk(now, thing);
        let was = went.and_then(|a| Some((a, a.talk()?.clone())));
        if let (Some((asked, mut was)), Some(talk)) = (was, talk) {
            // The month may have no level as high as the one that was chosen.
            was.who.level = asked.level;
            if was != talk && !now.is_busy() {
                self.ask(now, thing, false);
            }
        }
    }

    fn ask(&self, now: &Now<'_>, thing: &Thing, fetch: bool) {
        if let Some(talk) = self.talk(now, thing) {
            now.wish(Wish::Play(Ask::Talk(Box::new(Tryout {
                item: self.of,
                asks: lyceum_play::Ask::Talk(talk),
                fetch,
            }))));
        }
    }

    /// The player's side: what they do, and what they come with.
    fn player(&mut self, ui: &mut Ui, now: &Now<'_>, thing: &Thing) {
        let look = Look::of(ui);
        draw::say(ui, "Your actions", theme::bold(), look.text);
        let mut out = None;
        for (n, deed) in self.does.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                draw::weak(ui, format!("{}.", n + 1));
                draw::say(
                    ui,
                    deed_words(now, deed, &thing.title),
                    theme::text(),
                    look.text,
                );
                let hint = format!("Remove action {}", n + 1);
                if draw::icon_button(ui, Icon::Cross, "", look.weak)
                    .on_hover_text(hint)
                    .clicked()
                {
                    out = Some(n);
                }
            });
        }
        if let Some(n) = out {
            self.does.remove(n);
        }
        if self.does.is_empty() {
            draw::weak(ui, "No actions yet. Add one below, such as Use or Give.");
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (words, deed) in [
                ("Use", Deed::Uses),
                ("Yes", Deed::Answers(true)),
                ("No", Deed::Answers(false)),
                ("Wait 10 s", Deed::Waits(10)),
                ("Kill", Deed::Kills),
            ] {
                if ui.button(words).clicked() {
                    self.does.push(deed);
                }
            }
        });
        let form = &mut self.form;
        form.about(("talk", self.of));
        (form.names, form.from) = (NAMES, 0.0);
        let things = |text: &str| offered(now, text);
        let class = |text: &str| read(now, text);
        let give = Field::new("give", "Give")
            .hint("Part of an item's name, or its WCID")
            .nothing("Item")
            .offers(&things)
            .text_as(ui, form, "", class);
        self.does
            .extend(give.set.map(|class| Deed::Gives(Item { class, count: 1 })));
        for (key, words, deed) in [
            ("say", "Say", Deed::Says as fn(String) -> Deed),
            ("tell", "Tell", Deed::Tells),
        ] {
            let said = Field::new(key, words).nothing("Text");
            let said = said.text(ui, form, "").set;
            let said = said.filter(|t| !t.trim().is_empty());
            self.does.extend(said.map(|t| deed(t.trim().to_owned())));
        }
        ui.add_space(10.0);
        self.who(ui, now);
        ui.add_space(10.0);
        self.done(ui);
        ui.add_space(10.0);
        self.has(ui, now);
    }

    fn who(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let look = Look::of(ui);
        draw::say(ui, "Your character", theme::bold(), look.text);
        let who = &now.taste.who;
        let level = Field::new("level", "Level").short().whole(
            ui,
            &mut self.form,
            i64::from(who.level),
            &Whole::new().within(1..=i64::from(crate::trip::END)),
        );
        if let Some(level) = level.set.and_then(|l| u32::try_from(l).ok()) {
            now.wish(Wish::Who(lyceum_play::Who {
                level,
                ..who.clone()
            }));
        }
        if draw::link(ui, "Change Profession").clicked() {
            now.wish(Wish::Open(Page::Play));
        }
    }

    /// The quests the player has done: those the character asks about, and any other.
    fn done(&mut self, ui: &mut Ui) {
        let look = Look::of(ui);
        draw::say(ui, "Quest flags", theme::bold(), look.text);
        let asks = self.asks.as_ref().map(|a| &a.1.quests);
        let mut all: Vec<String> = asks.cloned().unwrap_or_default();
        let known: BTreeSet<&String> = all.iter().collect();
        let own = self.quests.keys().filter(|q| !known.contains(q));
        let own: Vec<String> = own.cloned().collect();
        all.extend(own);
        self.form.names = LONG;
        for name in all {
            let done = self.quests.get(&name).copied();
            let mut next = done.unwrap_or(Done { times: 0, ago: 0 });
            let times = Field::new(format!("quest {name}"), name.as_str())
                .short()
                .hint(format!("How many times you've completed {name}"))
                .whole(
                    ui,
                    &mut self.form,
                    i64::from(next.times),
                    &Whole::new().unit("times").within(0..=100_000),
                );
            if let Some(times) = times.set.and_then(|t| u32::try_from(t).ok()) {
                next.times = times;
            }
            if next.times > 0 {
                let names = AGO.map(|a| a.1);
                let at = AGO.iter().position(|a| a.0 == next.ago);
                let ago = Field::new(format!("ago {name}"), "Last time")
                    .hint(format!("When you last completed {name}"))
                    .one_of(ui, &mut self.form, at, &names);
                if let Some(n) = ago.set {
                    next.ago = AGO[n].0;
                }
            }
            if Some(next) != done && (next.times > 0 || done.is_some()) {
                self.quests.insert(name, next);
            }
        }
        self.form.names = NAMES;
        let other = Field::new("other quest", "Add quest flag").nothing("Quest flag name");
        let other = other.text(ui, &mut self.form, "").set;
        if let Some(name) = other.map(|t| t.trim().to_lowercase()) {
            if !name.is_empty() {
                let done = Done { times: 1, ago: 0 };
                self.quests.entry(name).or_insert(done);
            }
        }
    }

    /// What the player carries: what the character asks for, and any other thing.
    fn has(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let look = Look::of(ui);
        draw::say(ui, "Your inventory", theme::bold(), look.text);
        let asks = self.asks.as_ref().map(|a| &a.1.things);
        let mut all: Vec<u32> = asks.cloned().unwrap_or_default();
        for i in &self.carries {
            if !all.contains(&i.class) {
                all.push(i.class);
            }
        }
        self.form.names = LONG;
        for class in all {
            let had = self.carries.iter().position(|i| i.class == class);
            let count = had.map_or(0, |n| self.carries[n].count);
            let set = Field::new(format!("carry {class}"), called(now, class))
                .short()
                .hint(format!("How many you have (WCID {class})"))
                .whole(
                    ui,
                    &mut self.form,
                    i64::from(count),
                    &Whole::new().within(0..=100_000),
                );
            if let Some(count) = set.set.and_then(|c| u32::try_from(c).ok()) {
                match had {
                    Some(n) => self.carries[n].count = count,
                    None => self.carries.push(Item { class, count }),
                }
            }
        }
        let things = |text: &str| offered(now, text);
        let class = |text: &str| read(now, text);
        self.form.names = NAMES;
        let other = Field::new("other thing", "Add item")
            .hint("Part of an item's name, or its WCID")
            .nothing("Item")
            .offers(&things)
            .text_as(ui, &mut self.form, "", class);
        if let Some(class) = other.set {
            match self.carries.iter_mut().find(|i| i.class == class) {
                Some(i) => i.count = i.count.max(1),
                None => self.carries.push(Item { class, count: 1 }),
            }
        }
    }

    /// What comes of it.
    fn said(&mut self, ui: &mut Ui, now: &Now<'_>, of: (&Thing, &str), heard: &Heard) {
        let look = Look::of(ui);
        let (thing, field) = of;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            draw::say(ui, "Talk to", theme::title(), look.text);
            if draw::link(ui, &thing.title).clicked() {
                now.wish(Wish::Choose(thing.item));
            }
            draw::weak(ui, format!("in {}", now.month(now.at)));
        });
        let last = heard.with(self.of, now.at);
        let stage = last.map_or(&Stage::Idle, |_| &heard.tried.stage);
        let busy = stage.busy();
        if last.is_none() {
            note(
                ui,
                "Add your actions, then run the test to see the response. A real server runs it, \
                 and nothing is saved.",
            );
        }
        let since = if last.is_some() { heard.since } else { 0 };
        let words = match (last.is_some(), since) {
            (false, _) => Some("Run Test".to_owned()),
            (true, 0) if matches!(stage, Stage::Failed(_)) => Some("Try Again".to_owned()),
            (true, 0) => None,
            (true, 1) => Some("Run Again with 1 New Change".to_owned()),
            (true, n) => Some(format!("Run Again with {}", count(n, "change"))),
        };
        if let Some(words) = words.filter(|_| !busy && !matches!(stage, Stage::Missing(_))) {
            ui.add_space(4.0);
            if draw::main_button(ui, &words, !now.is_busy()).clicked() {
                self.ask(now, thing, false);
            }
        }
        if step(ui, heard, stage) {
            self.ask(now, thing, true);
        }
        // Of another month it says nothing.
        if last.is_none() || self.told.as_ref().is_some_and(|t| t.asked.at != now.at) {
            return;
        }
        let Some(told) = &self.told else { return };
        ui.add_space(6.0);
        let more = told.show(ui, now, (thing, field), since == 0);
        self.does.extend(more);
        ui.add_space(8.0);
        let hint = "Runs it again with new random results";
        if ui.button("Reroll").on_hover_text(hint).clicked() {
            self.luck = self.luck.wrapping_add(1);
        }
    }
}

impl Told {
    /// The talk, with the lines that ran as links to them while these are what they were. What
    /// the player answers to the question that is open.
    fn show(
        &self,
        ui: &mut Ui,
        now: &Now<'_>,
        (thing, field): (&Thing, &str),
        still: bool,
    ) -> Option<Deed> {
        let look = Look::of(ui);
        let answer = &self.answer;
        let talk = self.asked.talk()?;
        let does = &talk.does;
        let mut time = 0.0;
        for (n, deed) in does.iter().enumerate() {
            ui.add_space(5.0);
            let words = format!("You: {}", deed_words(now, deed, &answer.name));
            draw::say(ui, words, theme::bold(), look.text);
            let mut set = None;
            let steps = answer.steps.iter().zip(&self.lines);
            for (step, words) in steps.filter(|s| s.0.deed == n) {
                let ran = step.line.as_ref();
                let own = ran.filter(|_| words.is_some()).and_then(|l| l.set);
                if own != set {
                    set = own;
                    if let (Some(entry), Some((head, _))) = (own, words) {
                        ui.horizontal(|ui| {
                            ui.add_space(TIMES);
                            if !still {
                                draw::weak(ui, head.as_str());
                            } else if draw::link(ui, head).clicked() {
                                now.wish(Wish::Open(Page::Inside(Inside {
                                    item: thing.item,
                                    field: field.to_owned(),
                                    entry: Some(entry),
                                })));
                            }
                        });
                    }
                }
                let later = step.at - time >= 0.1;
                let at = later.then(|| format!("{:.1} s", step.at));
                time = time.max(step.at);
                let mut at = at.unwrap_or_default();
                if step.heard.is_empty() {
                    let other = ran.filter(|l| l.class != talk.with);
                    let quiet = match (words, other) {
                        (Some((_, line)), _) => line.clone(),
                        (None, Some(l)) => format!("{} does something", l.name),
                        (None, None) => continue,
                    };
                    row(ui, &std::mem::take(&mut at), &quiet, look.weak);
                }
                for heard in &step.heard {
                    let ink = match heard.how {
                        How::Refuses => look.ask.ink,
                        _ => look.text,
                    };
                    row(ui, &std::mem::take(&mut at), &heard_words(heard), ink);
                }
            }
            for u in answer.undone.iter().filter(|u| u.deed == n) {
                row(ui, "", why_words(u.why), look.ask.ink);
            }
        }
        ui.add_space(6.0);
        let mut out = None;
        match answer.ended {
            Ended::Asked => {
                ui.horizontal(|ui| {
                    ui.add_space(TIMES);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (words, yes) in [("Answer Yes", true), ("Answer No", false)] {
                        if draw::main_button(ui, words, true).clicked() {
                            out = Some(Deed::Answers(yes));
                        }
                    }
                });
            }
            Ended::Unfinished => row(
                ui,
                "",
                "There's more, but only the beginning is shown.",
                look.weak,
            ),
            Ended::Done if answer.steps.is_empty() && answer.undone.is_empty() => {
                row(ui, "", "No response.", look.weak);
            }
            Ended::Done => {}
        }
        let news = self.news();
        if !news.is_empty() {
            ui.add_space(8.0);
            draw::say(ui, "Changes to your character", theme::bold(), look.text);
            for one in news {
                row(ui, "", &one, look.text);
            }
        }
        out
    }

    /// What the player has or is afterward that they hadn't or weren't.
    fn news(&self) -> Vec<String> {
        let a = &self.answer;
        let times = |n: u32| match n {
            1 => "once".to_owned(),
            n => format!("{} times", number(n as usize)),
        };
        let quests = a.quests.iter().map(|q| match (q.before, q.after) {
            (_, None) => format!("Quest {} erased", q.name),
            (None | Some(0), Some(n)) => format!("Quest {} completed {}", q.name, times(n)),
            (Some(b), Some(n)) if b == n => format!("Quest {} completed again", q.name),
            (Some(b), Some(n)) => {
                format!("Quest {} completed {} (was {})", q.name, times(n), times(b))
            }
        });
        let signed = |n: i64| {
            let sign = if n < 0 { "−" } else { "+" };
            let n = usize::try_from(n.unsigned_abs()).unwrap_or(usize::MAX);
            format!("{sign}{}", number(n))
        };
        let items = a.items.iter();
        let items = items.map(|i| format!("{} {}", signed(i.change), i.name));
        let earned = [(a.experience, "experience"), (a.luminance, "luminance")];
        let earned = earned.into_iter().filter(|e| e.0 != 0);
        let earned = earned.map(|(n, what)| format!("{} {what}", signed(n)));
        let level =
            (a.level.0 != a.level.1).then(|| format!("Level {} (was {})", a.level.1, a.level.0));
        quests.chain(items).chain(earned).chain(level).collect()
    }
}

/// A line of a talk, with when it was before it.
fn row(ui: &mut Ui, at: &str, words: &str, ink: egui::Color32) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let left = ui.cursor().min.x;
        if !at.is_empty() {
            draw::weak(ui, at);
        }
        ui.add_space(left + TIMES - ui.cursor().min.x);
        let words = RichText::new(words).font(theme::text()).color(ink);
        ui.add(Label::new(words).wrap());
    });
}
