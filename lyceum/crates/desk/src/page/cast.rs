//! The test characters on the page a month is played from: the one everybody has, a person's own,
//! and what each of those is.

use dereth_progression::augmentations::table;
use dereth_progression::normalized;
use egui::{Button, Ui};
use lyceum_annals::tell::number;
use lyceum_play::recipe::{GearChoice, Gender};
use lyceum_play::who::{Kind, NAME};
use lyceum_play::{cast, kits, Recipe};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look};
use lyceum_widgets::value::Whole;
use lyceum_widgets::Icon;

use super::play::{calls, line, profession};
use super::send::note;
use crate::cast::{self as own, Do, Fit, Member};
use crate::draw;
use crate::job::Slot;
use crate::panel::{Now, Wish};
use crate::pick::{choices, Pick};
use crate::playing::{Ask, Glance};

/// How a skill can be had, as a person chooses it.
const HAD: [&str; 3] = ["Specialized", "Trained", "Not trained"];

/// The gear a character is made with, as a person chooses it.
const GEAR: [(GearChoice, &str); 3] = [
    (GearChoice::Starter, "What a new character starts with"),
    (GearChoice::Level, "Fits the level"),
    (GearChoice::Better, "Better than the level"),
];

/// The most times a quest is said to be done.
const TIMES: i64 = 100_000;

/// A title: its number, and what it says.
type Title = (u32, String);

/// What the page remembers of the characters while it is shown.
#[derive(Debug, Default)]
pub(super) struct Cast {
    form: FormState,
    /// The line for the name of another.
    another: FormState,
    /// Whether all of the chosen one is shown.
    more: bool,
    /// The one the person is asked about before it is made anew.
    asks: Option<String>,
    /// The one that was deleted last, which can be put back.
    gone: Option<String>,
    /// The titles somebody gives in a month.
    titles: Slot<(u64, usize), Vec<Title>>,
}

fn wish(now: &Now<'_>, what: Do) {
    now.wish(Wish::Cast(what));
}

/// Keeps `recipe`, changed by `change`, as the character `name`.
fn keep(name: &str, recipe: &Recipe, change: impl FnOnce(&mut Recipe)) -> Wish {
    let mut next = Box::new(recipe.clone());
    change(&mut next);
    Wish::Cast(Do::Keep(name.to_owned(), next))
}

impl Cast {
    /// The characters there are, one of them chosen, and a way to have another; which of the
    /// person's own is chosen.
    pub fn list<'a>(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        all: &'a [Member],
        kinds: &[Kind],
    ) -> Option<&'a Member> {
        let chosen = own::chosen(now, Some(all));
        let kind = |id: &str| {
            let kind = kinds.iter().find(|k| k.id == id);
            kind.and_then(|k| calls(now, k, now.at).or_else(|| k.called(|_| true)))
                .unwrap_or_else(|| id.to_owned())
        };
        let mut row = |name: &str, on: bool, says: String, then: Option<String>| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let left = ui.cursor().left();
                if draw::choice(ui, name, None, on, None).clicked() && !on {
                    wish(now, Do::Play(then));
                }
                // As far in as what is in the lines below.
                ui.add_space((left + 200.0 - ui.cursor().left()).max(0.0));
                draw::weak(ui, says);
            });
        };
        let who = &now.taste.who;
        let says = format!("{}, level {}", kind(&who.kind), who.level);
        row(NAME, chosen.is_none(), says, None);
        for m in all {
            let says = match &m.recipe {
                Ok(r) => format!("{}, level {}", kind(&r.archetype), r.level),
                Err(why) => format!("Can't be opened: {why}"),
            };
            let on = chosen.is_some_and(|c| c.name == m.name);
            row(&m.name, on, says, Some(m.name.clone()));
        }
        if let Some(name) = self.gone.clone() {
            // Another one of its name takes its place.
            if all.iter().any(|m| m.name.eq_ignore_ascii_case(&name)) {
                self.gone = None;
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    draw::weak(ui, format!("{name} was deleted."));
                    if draw::link(ui, "Restore").clicked() {
                        wish(now, Do::Back(name));
                    }
                });
            }
        }
        (self.another.names, self.another.from) = (200.0, 0.0);
        let check = |name: &str| match name.trim() {
            "" => Ok(()),
            name if all.iter().any(|m| m.name.eq_ignore_ascii_case(name)) => {
                Err(format!("There is already a character called {name}."))
            }
            name => cast::check(name),
        };
        let another = Field::new("another", "New character")
            .hint("It starts with the profession and level of the one that is selected.")
            .nothing("Name")
            .check(&check)
            .text(ui, &mut self.another, "");
        let name = another.set.map(|n| n.trim().to_owned());
        if let Some(name) = name.filter(|n| !n.is_empty()) {
            let like = chosen.and_then(|m| m.recipe.as_ref().ok());
            let (kind, level) = like.map_or((&who.kind, who.level), |r| (&r.archetype, r.level));
            let recipe = Recipe {
                level,
                archetype: kind.clone(),
                ..Recipe::default()
            };
            wish(now, Do::Make(name, Box::new(recipe)));
        }
        ui.add_space(6.0);
        chosen
    }

    /// All that `member` is, for the person to change, and what becomes of it.
    pub fn one(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        glance: &Glance,
        member: &Member,
        kinds: &[Kind],
    ) {
        let (look, name) = (Look::of(ui), member.name.as_str());
        let month = now.month(now.at);
        draw::say(ui, name, theme::bold(), look.text);
        let recipe = match &member.recipe {
            Ok(recipe) => recipe,
            Err(why) => {
                let words = format!("{name} can't be opened: {why}. {NAME} is played instead.");
                line(ui, (Icon::Ask, look.ask.ink), &words);
                self.ways(ui, now, member);
                return;
            }
        };
        self.form.about(("own", name));
        (self.form.names, self.form.from) = (200.0, 0.0);
        let set = |change: &dyn Fn(&mut Recipe)| now.wish(keep(name, recipe, change));
        let form = &mut self.form;
        let picked = profession(ui, form, now, kinds, &recipe.archetype);
        if let Some(kind) = picked.set {
            set(&|r| {
                r.archetype.clone_from(&kind);
                // Its skills are the profession's.
                r.reset_plan();
            });
        }
        let highest = glance.trip.as_ref().map(|t| t.highest);
        let limits = 1..=i64::from(highest.unwrap_or(recipe.level).max(1));
        let hint = highest.map_or_else(String::new, |h| format!("Up to {h} in {month}"));
        let level = Field::new("level", "Level").short().hint(hint).whole(
            ui,
            form,
            i64::from(highest.map_or(recipe.level, |h| recipe.level.min(h))),
            &Whole::new().within(limits),
        );
        if let Some(level) = level.set.and_then(|l| u32::try_from(l).ok()) {
            set(&|r| r.level = level);
        }
        let unseen = Field::new("unseen", "Ignored by monsters")
            .hint("Monsters don't notice your character, so you can look around safely.")
            .yes_no(ui, form, recipe.admin);
        if let Some(unseen) = unseen.set {
            set(&|r| r.admin = unseen);
        }
        ui.add_space(3.0);
        let words = if self.more { "Less" } else { "More" };
        let link = draw::link(ui, words);
        let hint = "Race, gear, skills, augmentations, titles and quests";
        if link.on_hover_text(hint).clicked() {
            self.more = !self.more;
        }
        if self.more {
            self.rest(ui, now, name, recipe);
        }
        ui.add_space(3.0);
        if picked.lacks {
            let words =
                format!("This profession uses skills that don't exist in {month}. Select another.");
            line(ui, (Icon::Ask, look.ask.ink), &words);
        }
        let lacks = Fit::of(now, recipe).lacks;
        if !lacks.is_empty() {
            let words = format!("Not in {month}, so left out there: {}.", lacks.join(", "));
            line(ui, (Icon::Ask, look.ask.ink), &words);
        }
        let words = match &member.made {
            None => format!("{name} is created when you first play {month}."),
            Some(made) if made.hash == recipe.hash() => {
                format!("{name} continues where you left off in {month}.")
            }
            Some(_) => format!(
                "{name} continues where you left off in {month}. Reset {name} to use what you \
                 changed here."
            ),
        };
        note(ui, &words);
        self.ways(ui, now, member);
    }

    /// What can be done with the one everybody has, which was made in the month.
    pub fn usual(&mut self, ui: &mut Ui, now: &Now<'_>) {
        ui.add_space(3.0);
        if !self.resets(ui, now, NAME) && ui.button("Reset…").clicked() {
            self.asks = Some(NAME.to_owned());
        }
    }

    /// Asks once more before `name` is made anew; whether it does, as somebody wants that.
    fn resets(&mut self, ui: &mut Ui, now: &Now<'_>, name: &str) -> bool {
        let month = now.month(now.at);
        let asks = self.asks.as_deref() == Some(name);
        if asks {
            let look = Look::of(ui);
            let words = format!(
                "Reset {name} in {month}? Everything {name} gained there is lost. This can't be \
                 undone."
            );
            line(ui, (Icon::Ask, look.ask.ink), &words);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let reset = ui.button(format!("Reset {name}")).clicked();
                if reset {
                    now.wish(Wish::Play(Ask::Reset(name.to_owned())));
                }
                if ui.button("Cancel").clicked() || reset {
                    self.asks = None;
                }
            });
        }
        asks
    }

    /// What can be done with `member` as a whole.
    fn ways(&mut self, ui: &mut Ui, now: &Now<'_>, member: &Member) {
        let name = &member.name;
        ui.add_space(3.0);
        if member.made.is_some() && self.resets(ui, now, name) {
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let made = member.made.is_some() && member.recipe.is_ok();
            if ui.add_enabled(made, Button::new("Reset…")).clicked() {
                self.asks = Some(name.clone());
            }
            if ui.button("Delete").clicked() {
                self.gone = Some(name.clone());
                wish(now, Do::Delete(name.clone()));
            }
        });
    }

    /// What of `recipe` most people leave as it is.
    fn rest(&mut self, ui: &mut Ui, now: &Now<'_>, name: &str, recipe: &Recipe) {
        let set = |change: &dyn Fn(&mut Recipe)| now.wish(keep(name, recipe, change));
        let form = &mut self.form;
        let races = own::heritages(now);
        let words: Vec<&str> = races.iter().map(|r| r.1.as_str()).collect();
        let is = recipe.heritage.as_deref().unwrap_or("Aluvian");
        let at = races.iter().position(|r| r.0 == is);
        if let Some(i) = Field::new("race", "Race").one_of(ui, form, at, &words).set {
            set(&|r| r.heritage = Some(races[i].0.to_owned()));
        }
        let at = usize::from(recipe.gender == Gender::Female);
        let gender = Field::new("gender", "Gender").one_of(ui, form, at, &["Male", "Female"]);
        if let Some(i) = gender.set {
            set(&|r| r.gender = [Gender::Male, Gender::Female][i]);
        }
        let mut gear: Vec<(GearChoice, String)> =
            GEAR.iter().map(|g| (g.0, g.1.to_owned())).collect();
        // Whatever else was chosen elsewhere stays to be seen.
        match recipe.gear {
            GearChoice::None => gear.push((GearChoice::None, "None".to_owned())),
            GearChoice::Tier => {
                let words = format!("Tier {}", recipe.tier.unwrap_or(1));
                gear.push((GearChoice::Tier, words));
            }
            _ => {}
        }
        let words: Vec<&str> = gear.iter().map(|g| g.1.as_str()).collect();
        let at = gear.iter().position(|g| g.0 == recipe.gear);
        if let Some(i) = Field::new("gear", "Gear").one_of(ui, form, at, &words).set {
            set(&|r| r.gear = gear[i].0);
        }
        let has = recipe.kit.as_deref() != Some(kits::NONE);
        let supplies = Field::new("supplies", "Supplies")
            .hint("Healing kits, potions, food, money, and what the profession uses up.")
            .yes_no(ui, form, has);
        if let Some(has) = supplies.set {
            set(&|r| r.kit = (!has).then(|| kits::NONE.to_owned()));
        }
        ui.add_space(6.0);
        self.skills(ui, now, name, recipe);
        ui.add_space(6.0);
        self.augmentations(ui, now, name, recipe);
        ui.add_space(6.0);
        self.titles(ui, now, name, recipe);
        ui.add_space(6.0);
        self.quests(ui, now, name, recipe);
        ui.add_space(6.0);
    }

    fn skills(&mut self, ui: &mut Ui, now: &Now<'_>, name: &str, recipe: &Recipe) {
        let look = Look::of(ui);
        draw::say(ui, "Skills", theme::bold(), look.text);
        let Ok(plan) = recipe.plan() else { return };
        let had = |all: &[String], how: usize| -> Vec<(String, usize)> {
            let there = all.iter().filter_map(|s| own::skill(now, s));
            there.map(|s| (s.to_owned(), how)).collect()
        };
        let mut all = had(&plan.specialized, 0);
        all.extend(had(&plan.trained, 1));
        for (skill, how) in &all {
            let set = Field::new(format!("skill {skill}"), own::skill_word(now, skill)).one_of(
                ui,
                &mut self.form,
                *how,
                &HAD,
            );
            if let Some(how) = set.set {
                now.wish(keep(name, recipe, |r| have(r, skill, how)));
            }
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if ui.button("Add a Skill…").clicked() {
                let is = |s: &str| all.iter().any(|a| normalized(&a.0) == normalized(s));
                let there = own::skills(now).into_iter().filter(|s| !is(&s.0));
                let (names, words): (Vec<_>, Vec<_>) = there.unzip();
                let (name, recipe) = (name.to_owned(), recipe.clone());
                now.wish(Wish::Pick(Pick {
                    asks: "Which skill?",
                    all: choices(words.into_iter().map(|w| (w, String::new()))),
                    then: Box::new(move |i| keep(&name, &recipe, |r| have(r, &names[i], 1))),
                }));
            }
            if !recipe.plan_is_archetypes() && draw::link(ui, "Use the Profession's").clicked() {
                now.wish(keep(name, recipe, Recipe::reset_plan));
            }
        });
        note(
            ui,
            "A level has only so many skill credits. The skills at the end of the list stay \
             untrained when they run out.",
        );
    }

    fn augmentations(&mut self, ui: &mut Ui, now: &Now<'_>, name: &str, recipe: &Recipe) {
        let there: Vec<_> = (table().augmentation.iter())
            .filter(|a| own::has_augmentation(now, a))
            .collect();
        if there.is_empty() {
            return;
        }
        let look = Look::of(ui);
        draw::say(ui, "Augmentations", theme::bold(), look.text);
        let count = |id: &str| recipe.augmentations.get(id).copied().unwrap_or(0);
        for a in there.iter().filter(|a| count(&a.id) > 0) {
            let set = Field::new(format!("augmentation {}", a.id), a.name.as_str())
                .short()
                .hint(format!(
                    "Up to {}. 0 takes it away.",
                    number(a.max as usize)
                ))
                .whole(
                    ui,
                    &mut self.form,
                    i64::from(count(&a.id)),
                    &Whole::new().within(0..=i64::from(a.max)),
                );
            if let Some(n) = set.set.and_then(|n| u32::try_from(n).ok()) {
                now.wish(keep(name, recipe, |r| {
                    match n {
                        0 => r.augmentations.remove(&a.id),
                        n => r.augmentations.insert(a.id.clone(), n),
                    };
                }));
            }
        }
        if ui.button("Add an Augmentation…").clicked() {
            let others = there.iter().filter(|a| count(&a.id) == 0);
            let (ids, names): (Vec<String>, Vec<String>) =
                others.map(|a| (a.id.clone(), a.name.clone())).unzip();
            let (name, recipe) = (name.to_owned(), recipe.clone());
            now.wish(Wish::Pick(Pick {
                asks: "Which augmentation?",
                all: choices(names.into_iter().map(|w| (w, String::new()))),
                then: Box::new(move |i| {
                    keep(&name, &recipe, |r| {
                        r.augmentations.insert(ids[i].clone(), 1);
                    })
                }),
            }));
        }
    }

    fn titles(&mut self, ui: &mut Ui, now: &Now<'_>, name: &str, recipe: &Recipe) {
        let key = (now.picture.revision, now.at);
        let (picture, at) = (std::sync::Arc::clone(now.picture), now.at);
        self.titles
            .want(now.jobs, &key, move || given(&picture, at));
        let there = self.titles.get().filter(|_| self.titles.has(&key));
        let is_empty = there.is_none_or(Vec::is_empty);
        if is_empty && recipe.titles.is_empty() {
            return;
        }
        let look = Look::of(ui);
        draw::say(ui, "Titles", theme::bold(), look.text);
        let all = now.schema().meaning.named("CharacterTitle");
        for (n, title) in recipe.titles.iter().enumerate() {
            let words = all.map_or_else(|| title.to_string(), |e| e.word(i64::from(*title)));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                draw::say(ui, words, theme::text(), look.text);
                if draw::link(ui, "Remove").clicked() {
                    now.wish(keep(name, recipe, |r| {
                        r.titles.remove(n);
                    }));
                }
            });
        }
        if ui
            .add_enabled(!is_empty, Button::new("Add a Title…"))
            .clicked()
        {
            let others = there.into_iter().flatten();
            let others = others.filter(|t| !recipe.titles.contains(&t.0)).cloned();
            let (ids, words): (Vec<u32>, Vec<String>) = others.unzip();
            let (name, recipe) = (name.to_owned(), recipe.clone());
            now.wish(Wish::Pick(Pick {
                asks: "Which title?",
                all: choices(words.into_iter().map(|w| (w, String::new()))),
                then: Box::new(move |i| keep(&name, &recipe, |r| r.titles.push(ids[i]))),
            }));
        }
    }

    fn quests(&mut self, ui: &mut Ui, now: &Now<'_>, name: &str, recipe: &Recipe) {
        let any = own::quests_kind(now).is_some();
        if !any && recipe.quests.is_empty() {
            return;
        }
        let look = Look::of(ui);
        draw::say(ui, "Finished quests", theme::bold(), look.text);
        for (quest, times) in &recipe.quests {
            let set = Field::new(format!("quest {quest}"), quest.as_str())
                .short()
                .hint("How many times it was finished. 0 takes it away.")
                .whole(
                    ui,
                    &mut self.form,
                    i64::from(*times),
                    &Whole::new().unit("times").within(0..=TIMES),
                );
            if let Some(n) = set.set.and_then(|n| u32::try_from(n).ok()) {
                now.wish(keep(name, recipe, |r| {
                    match n {
                        0 => r.quests.remove(quest),
                        n => r.quests.insert(quest.clone(), n),
                    };
                }));
            }
        }
        if any && ui.button("Add a Quest…").clicked() {
            let mut all = own::quests(now);
            all.retain(|q| !recipe.quests.contains_key(q));
            let words = all.clone();
            let (name, recipe) = (name.to_owned(), recipe.clone());
            now.wish(Wish::Pick(Pick {
                asks: "Which quest?",
                all: choices(words.into_iter().map(|w| (w, String::new()))),
                then: Box::new(move |i| {
                    keep(&name, &recipe, |r| {
                        r.quests.insert(all[i].clone(), 1);
                    })
                }),
            }));
        }
    }
}

/// Has `recipe` have `skill` as `how` of [`HAD`] says, after the others it has so.
fn have(recipe: &mut Recipe, skill: &str, how: usize) {
    let is = |token: &String| {
        let mut any = token.split('|');
        any.any(|t| normalized(t) == normalized(skill))
    };
    // A profession that there isn't has no skills to change.
    let _ = recipe.edit_plan(|p| {
        p.specialized.retain(|t| !is(t));
        p.trained.retain(|t| !is(t));
        match how {
            0 => p.specialized.push(skill.to_owned()),
            1 => p.trained.push(skill.to_owned()),
            _ => {}
        }
    });
}

/// The titles that something gives in the month at `at` of `picture`, by their words.
fn given(picture: &crate::doer::Picture, at: usize) -> Vec<Title> {
    let view = picture.view();
    let meaning = &picture.world.annals.schema.meaning;
    let all = meaning.named("CharacterTitle");
    let all = all.into_iter().flat_map(|e| e.iter());
    let refs = picture.refs();
    let there =
        all.filter(|(n, ..)| *n > 0 && !refs.saying(&view, "CharacterTitle", *n, at).is_empty());
    let mut out: Vec<Title> = there
        .filter_map(|(n, _, word)| Some((u32::try_from(n).ok()?, word.to_owned())))
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}
