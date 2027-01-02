//! A recipe on one page: what is used on what, how likely it works for whom, and what comes of it
//! when it does and when it doesn't. A game's rows say this in many places: the recipe in one, and
//! each two things that are used for it in another.
//!
//! What fields these are the schema says ([`Crafts`]).

use std::collections::{BTreeSet, HashMap};

use egui::{vec2, Rect, ScrollArea, Sense, Ui, UiBuilder};
use lyceum_annals::crafts::{End, Pair, Try, Used};
use lyceum_annals::tell::{count, ended, number};
use lyceum_annals::timeline::Seen;
use lyceum_annals::words::Spot;
use lyceum_annals::{Crafts, ItemId, Read, What};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD, ROW};
use lyceum_widgets::value::Whole;
use lyceum_widgets::{menu, Chip};

use super::{Among, Page};
use crate::draw;
use crate::hands::Part;
use crate::lists::Lines;
use crate::offers::of_text;
use crate::panel::{Now, Wish};
use crate::side::form::{self, Line};
use crate::thing::{number_of, value, Thing};
use crate::typed::about;
use crate::verbs;

/// How wide the page gets, and from where on its two halves stand side by side.
const WIDE: f32 = 980.0;
const BESIDE: f32 = 640.0;
/// How wide the names of the fields are.
const NAMES: f32 = 92.0;
/// How wide it is told since when a field is as it is.
const FROM: f32 = 112.0;
/// So many pairs are seen at once, and from so many on they can be looked through.
const PAIRS: usize = 10;
/// How often a recipe works, for which it is said what skill that takes.
const OFTEN: [f64; 5] = [0.25, 0.5, 0.75, 0.9, 0.99];

/// Which recipe a page is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recipe {
    Of(ItemId),
    /// One that is to be made, with this used in it.
    New(Option<ItemId>),
}

/// The page of a recipe.
#[derive(Debug)]
pub(crate) struct Recipes {
    pub of: Recipe,
    laid: Option<Laid>,
    /// Of the tries, of what works, of what fails.
    forms: [FormState; 3],
    lists: HashMap<String, Lines>,
    /// The lists the person asked for that the recipe hasn't got.
    asked: BTreeSet<String>,
    /// The words the pairs are looked through for.
    seek: String,
    /// The skill somebody has.
    skill: Option<i64>,
    adds: Adds,
}

/// What is typed to be used on what.
#[derive(Debug, Default)]
struct Adds {
    form: FormState,
    with: String,
    on: String,
    makes: String,
    /// The recipe that was just made, by its name: it is shown once it is there.
    made: Option<String>,
}

/// What the page shows of a recipe, worked out when the recipe or the picture is another.
#[derive(Debug)]
struct Laid {
    of: (ItemId, u64, usize),
    pairs: Vec<Two>,
    tried: Try,
    tries: Vec<Line>,
    works: Half,
    fails: Half,
    /// What is said of it in a sentence.
    says: String,
}

/// Two things of which one is used on the other.
#[derive(Debug)]
struct Two {
    pair: Pair,
    with: (Option<ItemId>, String),
    on: (Option<ItemId>, String),
    /// How the pair itself stands in the month.
    seen: Seen,
}

/// The fields of one end: what it makes, and what becomes of the two things.
#[derive(Debug)]
struct Half {
    makes: Vec<Line>,
    with: Vec<Line>,
    on: Vec<Line>,
}

impl Recipes {
    pub fn new(of: Recipe) -> Self {
        Self {
            of,
            laid: None,
            forms: Default::default(),
            lists: HashMap::new(),
            asked: BTreeSet::new(),
            seek: String::new(),
            skill: None,
            adds: Adds::default(),
        }
    }

    /// What its tab says.
    pub fn title(&self, now: &Now<'_>) -> String {
        match self.of {
            Recipe::New(_) => "New Recipe".to_owned(),
            Recipe::Of(item) => match now.look(item) {
                Some(thing) => format!("Recipe: {}", thing.title),
                None => "Not Found".to_owned(),
            },
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let rect = ui.max_rect();
        let mut inner = draw::area(ui, rect.shrink2(vec2(PAD + 4.0, 0.0)));
        // Only a recipe has this page, and only a game with recipes has one.
        let Some(crafts) = &now.schema().crafts else {
            draw::weak(&mut inner, "This world has no recipes.");
            return;
        };
        ScrollArea::vertical()
            .id_salt(("recipe", self.item()))
            .auto_shrink(false)
            .show(&mut inner, |ui| {
                ui.set_max_width(WIDE.min(ui.available_width()));
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add_space(8.0);
                match self.of {
                    Recipe::New(with) => self.adds.invent(ui, now, crafts, with),
                    Recipe::Of(item) => self.recipe(ui, now, crafts, item),
                }
                ui.add_space(40.0);
            });
    }

    fn item(&self) -> Option<ItemId> {
        match self.of {
            Recipe::Of(item) => Some(item),
            Recipe::New(_) => None,
        }
    }

    fn recipe(&mut self, ui: &mut Ui, now: &Now<'_>, crafts: &Crafts, item: ItemId) {
        let Some(thing) = now.look(item) else {
            draw::weak(ui, "This entry no longer exists.");
            return;
        };
        let of = (item, now.picture.revision, now.at);
        if self.laid.as_ref().is_none_or(|l| l.of != of) {
            self.laid = Some(lay(now, crafts, &thing));
        }
        let Some(laid) = &self.laid else { return };
        head(ui, now, &thing, &laid.says);
        let mut comes = now.hands.go_to(Part::Page);
        if comes {
            now.hands.are_there();
        }
        let mut put: Vec<(String, Option<toml::Value>)> = Vec::new();
        pairs(ui, now, (&thing, laid), &mut self.seek);
        if thing.can_edit() {
            self.adds.pair(ui, now, crafts, &thing);
        }
        section(ui, "Success chance");
        let [tries, works, fails] = &mut self.forms;
        ready(tries, now, (item, "tries", now.at));
        for l in &laid.tries {
            field(ui, now, &thing, tries, (l, &mut comes), &mut put);
        }
        chance(ui, tries, crafts, laid.tried, &mut self.skill);
        ui.add_space(8.0);
        let names = |used: usize| used_called(&laid.pairs, used);
        let mut half = |ui: &mut Ui, form: &mut FormState, title: &str, half: &Half| {
            ready(form, now, (item, title, now.at));
            section(ui, title);
            for l in &half.makes {
                field(ui, now, &thing, form, (l, &mut comes), &mut put);
            }
            for (lines, name) in [(&half.with, names(0)), (&half.on, names(1))] {
                ui.add_space(4.0);
                draw::weak(ui, format!("Consume {name}"));
                for l in lines {
                    field(ui, now, &thing, form, (l, &mut comes), &mut put);
                }
            }
        };
        const WORKS: &str = "On success";
        const FAILS: &str = "On failure";
        if ui.available_width() >= BESIDE {
            ui.columns(2, |two| {
                half(&mut two[0], works, WORKS, &laid.works);
                half(&mut two[1], fails, FAILS, &laid.fails);
            });
        } else {
            half(ui, works, WORKS, &laid.works);
            half(ui, fails, FAILS, &laid.fails);
        }
        self.told(ui, now, crafts, &thing);
        let fields: Vec<_> = put
            .into_iter()
            .filter_map(|(f, v)| now.picture.turn(&thing, &f, v))
            .collect();
        if !fields.is_empty() {
            let item = thing.own.clone();
            now.act(What::Set { item, fields }, false);
        }
    }

    /// The lists of what it is refused for, and of what else it does: those it has, and a way to
    /// the others.
    fn told(&mut self, ui: &mut Ui, now: &Now<'_>, crafts: &Crafts, thing: &Thing) {
        let view = now.view();
        let has = |f: &str| value(&view, &thing.state, f).is_some();
        let called = |f: &str| (now.picture.words).field(&view, thing.kind, f, thing.month);
        let refused: Vec<&str> = crafts.refused.iter().map(String::as_str).collect();
        let does: Vec<&str> = crafts.does.iter().map(String::as_str).collect();
        for (title, fields, none) in [
            (
                "Can't be used if",
                &refused,
                "No conditions. Anyone with both items can try this recipe.",
            ),
            ("Other effects", &does, "None."),
        ] {
            if fields.is_empty() {
                continue;
            }
            section(ui, title);
            let (there, more): (Vec<&str>, Vec<&str>) = fields
                .iter()
                .partition(|f| has(f) || self.asked.contains(**f));
            if there.is_empty() {
                draw::weak(ui, none);
            }
            for f in &there {
                if there.len() > 1 || refused.len() > 1 && *fields == refused {
                    draw::weak(ui, called(f));
                }
                let new = !self.lists.contains_key(*f) && !has(f);
                let lines = self.lists.entry((*f).to_owned());
                let lines = lines.or_insert_with(|| Lines::new(false));
                if new {
                    lines.add();
                }
                ui.push_id(*f, |ui| lines.show(ui, now, thing, f));
            }
            if more.is_empty() || !thing.can_edit() {
                continue;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                draw::weak(ui, "Add:");
                for f in more {
                    if draw::link(ui, &called(f)).clicked() {
                        self.asked.insert(f.to_owned());
                    }
                }
            });
        }
    }
}

/// A line over what follows.
fn section(ui: &mut Ui, title: &str) {
    ui.add_space(10.0);
    let ink = Look::of(ui).text;
    draw::say(ui, title, theme::bold(), ink);
}

fn ready(form: &mut FormState, now: &Now<'_>, of: impl std::hash::Hash + std::fmt::Debug) {
    (form.names, form.from) = (NAMES, FROM);
    about(form, now, of);
}

/// Draws the field `l`, to which the keys come when they do; what it shall be goes into `put`.
fn field(
    ui: &mut Ui,
    now: &Now<'_>,
    thing: &Thing,
    form: &mut FormState,
    (l, comes): (&Line, &mut bool),
    put: &mut Vec<(String, Option<toml::Value>)>,
) {
    let comes = std::mem::take(comes);
    if let Some(v) = form::line(ui, form, now, (thing, l), (&mut None, comes)) {
        put.push((l.field().to_owned(), v));
    }
}

/// What the recipe makes, and what is told of it in a sentence.
fn head(ui: &mut Ui, now: &Now<'_>, thing: &Thing, says: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let title = draw::title(ui, &thing.title);
        menu::on(&title, |ui| verbs::menu(ui, now, &[thing.item]));
        if let Some(mark) = draw::mark(thing.seen) {
            ui.add(Chip::of(mark));
        }
        let kind = draw::kind_word(now.schema(), thing.kind);
        if draw::link(ui, &format!("{kind} {}", number_of(&thing.own))).clicked() {
            now.wish(Wish::Choose(thing.item));
        }
    });
    ui.add(
        egui::Label::new(
            egui::RichText::new(says)
                .font(theme::text())
                .color(Look::of(ui).weak),
        )
        .wrap(),
    );
}

/// What the first or the second of the two things is called: its name where it is always the same
/// one.
fn used_called(pairs: &[Two], which: usize) -> String {
    let of = |t: &Two| match which {
        0 => t.with.1.clone(),
        _ => t.on.1.clone(),
    };
    let first = pairs.first().map(of);
    match first {
        Some(name) if pairs.iter().all(|t| of(t) == name) => name,
        _ if which == 0 => "the source item".to_owned(),
        _ => "the target item".to_owned(),
    }
}

/// The two things of each pair, a line for each: a press on one of them leads to it.
fn pairs(ui: &mut Ui, now: &Now<'_>, (thing, laid): (&Thing, &Laid), seek: &mut String) {
    let look = Look::of(ui);
    let n = laid.pairs.len();
    section(
        ui,
        &match n {
            0 | 1 => "Ingredients".to_owned(),
            n => format!("Ingredient pairs ({})", number(n)),
        },
    );
    if n == 0 {
        draw::weak(ui, "No ingredients yet, so nobody can use this recipe.");
        return;
    }
    if n > PAIRS {
        let hint = "Search by name";
        let seeks = egui::TextEdit::singleline(seek).hint_text(hint);
        ui.add(seeks.desired_width(260.0).font(theme::text()));
    } else {
        seek.clear();
    }
    let sought = seek.trim().to_lowercase();
    let is = |t: &&Two| {
        let has = |name: &str| name.to_lowercase().contains(&sought);
        sought.is_empty() || has(&t.with.1) || has(&t.on.1)
    };
    let shown: Vec<&Two> = laid.pairs.iter().filter(is).collect();
    if shown.is_empty() {
        draw::weak(ui, "No results");
        return;
    }
    #[allow(clippy::cast_precision_loss)] // a few lines
    let high = shown.len().min(PAIRS) as f32 * (ROW + ui.spacing().item_spacing.y);
    ScrollArea::vertical()
        .id_salt("pairs")
        .max_height(high)
        .auto_shrink([false, true])
        .show_rows(ui, ROW, shown.len(), |ui, rows| {
            for t in &shown[rows] {
                let room = vec2(ui.available_width(), ROW);
                let (rect, _) = ui.allocate_exact_size(room, Sense::hover());
                let row = UiBuilder::new().max_rect(rect).id_salt(t.pair.item);
                two(&mut ui.new_child(row), now, thing, t, rect, look);
            }
        });
}

/// The line of one pair.
fn two(ui: &mut Ui, now: &Now<'_>, thing: &Thing, t: &Two, rect: Rect, look: &Look) {
    let mut line = draw::line(ui, rect);
    line.spacing_mut().item_spacing.x = 6.0;
    let named = |ui: &mut Ui, (item, name): &(Option<ItemId>, String)| match item {
        Some(item) => {
            if draw::link(ui, name).clicked() {
                now.wish(Wish::Choose(*item));
            }
        }
        // The world hasn't got it.
        None => drop(draw::say(ui, name.as_str(), theme::text(), look.ask.ink)),
    };
    named(&mut line, &t.with);
    draw::weak(&mut line, "on");
    named(&mut line, &t.on);
    if let Some(mark) = draw::mark(t.seen).filter(|_| t.seen != thing.seen) {
        line.add(Chip::of(mark));
    }
    if thing.can_edit() {
        line.add_space(6.0);
        let r = draw::link(&mut line, "Remove");
        if r.on_hover_text("Remove this pair from the recipe")
            .clicked()
        {
            verbs::Verb::TakeOut.does(now, &[t.pair.item]);
        }
    }
}

/// How likely it works: for which skill, and for the one somebody has.
fn chance(ui: &mut Ui, form: &mut FormState, crafts: &Crafts, tried: Try, skill: &mut Option<i64>) {
    let hard = match tried {
        Try::Sure => {
            draw::weak(
                ui,
                "Always succeeds, because its skill or difficulty isn't set.",
            );
            return;
        }
        Try::Reckoned => {
            let words = "The difficulty depends on the two items, so there's no single success \
                         chance.";
            draw::weak(ui, words);
            return;
        }
        Try::Hard(hard) => hard,
    };
    let all = OFTEN.map(|often| {
        (
            percent(often),
            number_of_skill(crafts.skill_for(often, hard)),
        )
    });
    let [(often, least), more @ ..] = &all;
    let more = more.iter().map(|(often, s)| format!(", {often} at {s}"));
    let more: String = more.collect();
    draw::weak(ui, format!("{often} at skill {least}{more}."));
    let f = Field::new("somebody's skill", "At skill")
        .nothing("Number")
        .short();
    let kind = Whole::new().within(0..=9999);
    if let Some(s) = f.whole(ui, form, *skill, &kind).set {
        *skill = Some(s);
    }
    if let Some(s) = *skill {
        let often = percent(crafts.chance(s, hard));
        let words = format!("{often} at skill {}.", number_of_skill(s));
        draw::weak(ui, words);
    }
}

fn number_of_skill(skill: i64) -> String {
    usize::try_from(skill).map_or_else(|_| skill.to_string(), number)
}

/// A chance as a person says it. One that isn't sure is never said to be.
fn percent(chance: f64) -> String {
    let hundred = chance * 100.0;
    if chance < 1.0 && hundred >= 99.95 {
        return "over 99.9%".to_owned();
    }
    let text = format!("{hundred:.1}");
    format!("{}%", text.strip_suffix(".0").unwrap_or(&text))
}

/// The recipe `thing` as the page shows it.
fn lay(now: &Now<'_>, crafts: &Crafts, thing: &Thing) -> Laid {
    let (view, schema) = (now.view(), now.schema());
    let refs = now.picture.refs();
    let class = |field: &str, n: i64| {
        let spot = Spot::whole(crafts.pair.kind, field);
        let v = lyceum_annals::Val::Int(n);
        let word = (now.picture.words).shown(&view, spot, v, &|_| None, thing.month);
        (word.item, word.text)
    };
    let of = crafts.pairs(&view, refs, thing.item, thing.month);
    let pairs: Vec<Two> = of
        .into_iter()
        .map(|pair| Two {
            with: class(&crafts.pair.with, pair.with),
            on: class(&crafts.pair.on, pair.on),
            seen: now.look(pair.item).map_or(Seen::Never, |t| t.seen),
            pair,
        })
        .collect();
    let line = |field: &str, title: &str| {
        schema
            .can_have(thing.kind, field)
            .then(|| form::one(now, thing, field, title))
    };
    let used = |u: &Used| {
        let all = [
            line(&u.chance, "Chance"),
            line(&u.many, "Amount"),
            line(&u.says, "Message"),
        ];
        all.into_iter().flatten().collect()
    };
    let half = |e: &End| Half {
        makes: [
            line(&e.makes, "Makes"),
            line(&e.many, "Amount"),
            line(&e.says, "Message"),
        ]
        .into_iter()
        .flatten()
        .collect(),
        with: used(&e.with),
        on: used(&e.on),
    };
    let own = |f: &str| now.picture.words.field(&view, thing.kind, f, thing.month);
    let tries = [
        Some(&crafts.skill),
        Some(&crafts.difficulty),
        crafts.reckons.as_ref(),
    ];
    let tries = tries.into_iter().flatten().filter_map(|f| line(f, &own(f)));
    Laid {
        of: (thing.item, now.picture.revision, now.at),
        tried: crafts.tried(&view, &thing.state),
        tries: tries.collect(),
        works: half(&crafts.works),
        fails: half(&crafts.fails),
        says: says(now, crafts, thing, &pairs),
        pairs,
    }
}

/// What becomes of the two things and what is made of them, in a sentence.
fn says(now: &Now<'_>, crafts: &Crafts, thing: &Thing, pairs: &[Two]) -> String {
    let view = now.view();
    let v = |f: &str| value(&view, &thing.state, f);
    let int = |f: &str| v(f).and_then(lyceum_annals::Val::int).unwrap_or(0);
    let names = [used_called(pairs, 0), used_called(pairs, 1)];
    let end = |e: &End| {
        let made = match now.picture.shown(thing, &e.makes) {
            Some(w) if int(&e.makes) > 0 => match int(&e.many) {
                0 | 1 => format!("makes {}", w.text),
                n => format!("makes {n} {}", w.text),
            },
            _ => "makes no new item".to_owned(),
        };
        let chance = |u: &Used| v(&u.chance).and_then(lyceum_annals::Val::number);
        let chances = [&e.with, &e.on].map(|u| chance(u).unwrap_or(0.0));
        let goes: Vec<String> = names
            .iter()
            .zip(chances)
            .filter(|(_, c)| *c > 0.0)
            .map(|(name, c)| match c {
                c if c >= 1.0 => name.clone(),
                c => format!("{name} ({} of the time)", percent(c)),
            })
            .collect();
        match goes.is_empty() {
            true => format!("{made} and consumes neither item"),
            false => format!("{made} and consumes {}", goes.join(" and ")),
        }
    };
    let used = match pairs.len() {
        0 => "it".to_owned(),
        1 => format!("{} on {}", names[0], names[1]),
        n => format!("each of {} pairs", number(n)),
    };
    let works = format!("{} {}", draw::capital(&used), end(&crafts.works));
    let mut out = ended(&works);
    if crafts.tried(&view, &thing.state) != Try::Sure {
        out += &ended(&format!(" On failure, it {}", end(&crafts.fails)));
    }
    out
}

impl Adds {
    /// The line in which a thing is named in the field `field` of a row of `kind`, as `title`: the
    /// number it has by what is typed, if any.
    fn named(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        (kind, field, title): (u8, &str, &str),
        typed: impl Fn(&mut Self) -> &mut String,
    ) -> Option<i64> {
        let (view, words) = (now.view(), &now.picture.words);
        let spot = Spot::whole(kind, field);
        let read = |text: &str| match words.typed(&view, spot, text, &|_| None, now.at)? {
            Some(toml::Value::Integer(n)) => Ok(Some(n)),
            Some(_) => Err("not a valid name or ID".to_owned()),
            None => Ok(None),
        };
        let check = |text: &str| read(text).map(|_| ());
        let offers = |text: &str| of_text(now, spot, text, &|_| None, now.at);
        let f = Field::new(field, title)
            .nothing("Name or ID")
            .check(&check)
            .offers(&offers);
        let shown = typed(self).clone();
        if let Some(text) = f.text(ui, &mut self.form, &shown).set {
            *typed(self) = text;
        }
        read(typed(self)).ok().flatten()
    }

    /// The two things a person wants used on each other.
    fn both(&mut self, ui: &mut Ui, now: &Now<'_>, crafts: &Crafts) -> Option<(i64, i64)> {
        let p = &crafts.pair;
        let with = self.named(ui, now, (p.kind, &p.with, "Use"), |a| &mut a.with);
        let on = self.named(ui, now, (p.kind, &p.on, "On"), |a| &mut a.on);
        with.zip(on)
    }

    /// Two more things for the recipe `thing`.
    fn pair(&mut self, ui: &mut Ui, now: &Now<'_>, crafts: &Crafts, thing: &Thing) {
        ui.add_space(4.0);
        ready(&mut self.form, now, (thing.item, "adds", now.at));
        let both = self.both(ui, now, crafts);
        let there = both.and_then(|both| there(now, crafts, both));
        said(ui, now, there);
        let number = number_of(&thing.own).parse::<i64>().ok();
        let what = both.zip(number).filter(|_| there.is_none());
        let what = what.and_then(|((with, on), n)| crafts.add(now.schema(), n, with, on).ok());
        if draw::main_button(ui, "Add Pair", what.is_some()).clicked() {
            if let Some(what) = what {
                now.act(what, true);
                // The next is mostly the same thing, used on another.
                self.on.clear();
            }
        }
    }

    /// A recipe that isn't there yet.
    fn invent(&mut self, ui: &mut Ui, now: &Now<'_>, crafts: &Crafts, with: Option<ItemId>) {
        let made = self.made.as_ref().filter(|_| !now.is_busy());
        if let Some(item) = made.and_then(|name| now.view().item(name)) {
            self.made = None;
            now.wish(Wish::Open(Page::Recipe(Recipe::Of(item))));
            return;
        }
        let ink = Look::of(ui).text;
        draw::say(ui, "New Recipe", theme::title(), ink);
        if now.is_others() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                now.says_whose(ui);
            });
            return;
        }
        let month = now.month(now.at);
        let words = format!(
            "Exists from {month} onward. It always succeeds and consumes both items until you \
             change that."
        );
        draw::weak(ui, words);
        ui.add_space(4.0);
        ready(&mut self.form, now, ("a new recipe", with, now.at));
        if let Some(with) = with.filter(|_| self.with.is_empty()) {
            number_of(now.view().item_name(with)).clone_into(&mut self.with);
        }
        ui.set_max_width(ui.available_width().min(560.0));
        let both = self.both(ui, now, crafts);
        let to = (crafts.recipe, crafts.works.makes.as_str(), "Makes");
        let makes = self.named(ui, now, to, |a| &mut a.makes);
        let there = both.and_then(|both| there(now, crafts, both));
        said(ui, now, there);
        ui.add_space(4.0);
        let new = both.zip(makes).filter(|_| there.is_none());
        let can = new.is_some() && self.made.is_none() && !now.is_busy();
        if draw::main_button(ui, "Create", can).clicked() {
            let Some((both, makes)) = new else { return };
            match crafts.invent(&now.view(), both, makes) {
                Ok((what, number)) => {
                    self.made = now.schema().numbered(crafts.recipe, number);
                    now.act(what, true);
                }
                Err(why) => now.wish(Wish::Warn(why)),
            }
        }
    }
}

/// The recipe that the two things are already.
fn there(now: &Now<'_>, crafts: &Crafts, (with, on): (i64, i64)) -> Option<ItemId> {
    let view = now.view();
    let class = now.schema().classes()?;
    let with_item = view.item(&now.schema().numbered(class, with)?)?;
    let uses = now
        .picture
        .refs()
        .uses(&view, with_item, now.at)
        .into_iter();
    let mut pairs = uses.filter(|u| view.kind_of(u.item) == crafts.pair.kind);
    let same = |p: Pair| (p.with, p.on) == (with, on);
    let pair = pairs.find(|u| crafts.pair_of(&view, u.item, now.at).is_some_and(same))?;
    crafts.recipe_of(&view, pair.item, now.at)
}

/// Says that two things are a recipe already.
fn said(ui: &mut Ui, now: &Now<'_>, there: Option<ItemId>) {
    let Some(recipe) = there.and_then(|i| now.look(i)) else {
        return;
    };
    let ink = Look::of(ui).ask.ink;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let words = format!("These two already have a recipe: {}", recipe.title);
        draw::say(ui, words, theme::text(), ink);
        if draw::link(ui, "View").clicked() {
            now.wish(Wish::Open(Page::Recipe(Recipe::Of(recipe.item))));
        }
    });
}

/// Goes to the recipes `thing` has to do with: the only one, a list of what is used on what, or a
/// new one where there is none.
pub(crate) fn go(now: &Now<'_>, thing: &Thing) {
    let Some(crafts) = &now.schema().crafts else {
        return;
    };
    let view = now.view();
    if let Some(recipe) = crafts.recipe_of(&view, thing.item, thing.month) {
        return now.wish(Wish::Open(Page::Recipe(Recipe::Of(recipe))));
    }
    let pairs = crafts.about(&view, now.picture.refs(), thing.item, now.at);
    let recipes = pairs
        .iter()
        .filter_map(|p| crafts.recipe_of(&view, *p, now.at));
    let recipes: BTreeSet<ItemId> = recipes.collect();
    let page = match (recipes.len(), recipes.first()) {
        (0, _) | (_, None) => {
            now.wish(Wish::Say(format!(
                "No recipe uses or makes {} yet.",
                thing.title
            )));
            Page::Recipe(Recipe::New(Some(thing.item)))
        }
        (1, Some(one)) => Page::Recipe(Recipe::Of(*one)),
        _ => Page::of(Among {
            title: format!("{} with {}", count(recipes.len(), "recipe"), thing.title),
            items: pairs,
            fields: vec![
                crafts.pair.with.clone(),
                crafts.pair.on.clone(),
                crafts.pair.recipe.clone(),
            ],
            come_with: None,
        }),
    };
    now.wish(Wish::Open(page));
}
