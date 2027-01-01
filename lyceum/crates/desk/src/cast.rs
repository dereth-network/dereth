//! The person's own test characters as a month can have them: what of each the month hasn't got,
//! what became of it there, and what is done with them all.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use dereth_progression::augmentations::{table, Augmentation};
use dereth_progression::heritage::ALUVIAN;
use dereth_progression::order::Made;
use lyceum_annals::ItemId;
use lyceum_play::recipe::HERITAGES;
use lyceum_play::who::NAME;
use lyceum_play::{cast, Own, Recipe, Stage, Who};

use crate::panel::Now;
use crate::thing::item_of;

/// Skills the game has a number for and nobody ever had.
const NEVER: [&str; 6] = [
    "None",
    "Sling",
    "Spellcraft",
    "Awareness",
    "ArmsAndArmorRepair",
    "Gearcraft",
];

/// Something to do with them.
#[derive(Clone, Debug)]
pub enum Do {
    /// Months are played as this one, or as the one everybody has.
    Play(Option<String>),
    /// There is one more, and months are played as it.
    Make(String, Box<Recipe>),
    /// This one is so from here on.
    Keep(String, Box<Recipe>),
    Delete(String),
    /// The one that was deleted is there again.
    Back(String),
}

/// One of them, as a month has it.
#[derive(Clone, Debug)]
pub(crate) struct Member {
    pub name: String,
    pub recipe: Result<Recipe, String>,
    /// What it was made as in the month, if it was.
    pub made: Option<Made>,
}

/// Where they are, and what is known of them.
#[derive(Debug)]
pub(crate) struct Cast {
    folder: Option<PathBuf>,
    /// The folder of the played months.
    played: PathBuf,
    /// Goes up whenever they are to be looked at again.
    turn: Cell<u64>,
    /// How far the game was when they were looked at last: it makes them.
    game: RefCell<(u64, Stage)>,
    known: RefCell<Option<Known>>,
    /// Whether the one everybody has was made in a month, and when that was looked at.
    usual: RefCell<Option<(u64, String, bool)>>,
}

/// All of them as they were looked at last.
#[derive(Debug)]
struct Known {
    turn: u64,
    /// The month they were looked at in.
    month: String,
    all: Rc<Vec<Member>>,
}

impl Cast {
    pub fn new(folder: Option<PathBuf>, played: PathBuf) -> Self {
        Self {
            folder,
            played,
            turn: Cell::new(0),
            game: RefCell::default(),
            known: RefCell::default(),
            usual: RefCell::default(),
        }
    }

    /// Something may have become of them.
    pub fn look_again(&self) {
        self.turn.set(self.turn.get() + 1);
    }

    /// The game is as far as `now` says.
    pub fn goes(&self, now: (u64, Stage)) {
        if *self.game.borrow() != now {
            *self.game.borrow_mut() = now;
            self.look_again();
        }
    }

    /// All of them, as the month called `month` in the world's files has them; nothing where a
    /// person can't have any.
    pub fn members(&self, month: &str) -> Option<Rc<Vec<Member>>> {
        let folder = self.folder.as_ref()?;
        let mut known = self.known.borrow_mut();
        if let Some(k) = &*known {
            if k.turn == self.turn.get() && k.month == month {
                return Some(Rc::clone(&k.all));
            }
        }
        let own = self.played.join(month);
        let all = cast::members(folder).into_iter().map(|m| Member {
            made: cast::made(&own, &m.name),
            name: m.name,
            recipe: m.recipe,
        });
        let all = Rc::new(all.collect());
        *known = Some(Known {
            turn: self.turn.get(),
            month: month.to_owned(),
            all: Rc::clone(&all),
        });
        Some(all)
    }

    /// Whether the one everybody has was made in the month `month`.
    pub fn has_usual(&self, month: &str) -> bool {
        let mut usual = self.usual.borrow_mut();
        let turn = self.turn.get();
        match &*usual {
            Some((t, m, is)) if *t == turn && m == month => *is,
            _ => {
                let is = cast::made(&self.played.join(month), NAME).is_some();
                *usual = Some((turn, month.to_owned(), is));
                is
            }
        }
    }

    /// Has `name` made anew when the month `month` is played next.
    pub fn reset(&self, month: &str, name: &str) -> Result<(), String> {
        self.look_again();
        cast::reset(&self.played.join(month), name)
    }

    /// Does `what`; which one months are played as from here on, when that is another.
    pub fn grant(&self, what: Do) -> Result<Option<Option<String>>, String> {
        self.look_again();
        let folder = self.folder.as_ref();
        let folder = folder.ok_or("there's no folder to keep characters in")?;
        match what {
            Do::Play(name) => return Ok(Some(name)),
            Do::Make(name, recipe) => {
                cast::add(folder, &self.played, &name, &recipe)?;
                return Ok(Some(Some(name)));
            }
            Do::Keep(name, recipe) => cast::keep(folder, &name, &recipe)?,
            Do::Delete(name) => cast::delete(folder, &name)?,
            Do::Back(name) => {
                cast::back(folder, &name)?;
                return Ok(Some(Some(name)));
            }
        }
        Ok(None)
    }
}

/// The one among `all` that months are played as.
pub(crate) fn chosen<'a>(now: &Now<'_>, all: Option<&'a [Member]>) -> Option<&'a Member> {
    let name = now.taste.plays.as_ref()?;
    all?.iter().find(|m| m.name == *name)
}

/// The character the month that is worked in is played with, one of `all` or the one everybody has.
pub(crate) fn who(now: &Now<'_>, all: Option<&[Member]>) -> Who {
    let own = chosen(now, all).and_then(|m| Some((m, m.recipe.as_ref().ok()?)));
    let Some((member, whole)) = own else {
        return now.taste.who.clone();
    };
    let Fit {
        recipe, heritage, ..
    } = Fit::of(now, whole);
    Who {
        kind: recipe.archetype.clone(),
        level: recipe.level,
        unseen: recipe.admin,
        things: Vec::new(),
        own: Some(Arc::new(Own {
            name: member.name.clone(),
            recipe,
            heritage,
            mark: whole.hash(),
            goes_on: member.made.is_some(),
        })),
    }
}

/// A character as the month that is worked in can have it.
#[derive(Debug)]
pub(crate) struct Fit {
    pub recipe: Recipe,
    /// Its heritage, by the creation table's id.
    pub heritage: u32,
    /// What it is or has that the month hasn't got, as a person reads it.
    pub lacks: Vec<String>,
}

impl Fit {
    pub fn of(now: &Now<'_>, whole: &Recipe) -> Self {
        let mut recipe = whole.clone();
        let mut lacks = Vec::new();
        for skills in [&mut recipe.specialized, &mut recipe.trained] {
            let Some(skills) = skills else { continue };
            skills.retain(|s| {
                let has = skill(now, s).is_some();
                if !has {
                    lacks.push(word(now, "Skill", s.split('|').next().unwrap_or(s)));
                }
                has
            });
        }
        let named = recipe.heritage.as_deref();
        let heritage = named.and_then(|n| HERITAGES.iter().find(|h| h.1 == n));
        let heritage = match (heritage, named) {
            (Some((id, _)), _) if has_heritage(now, *id) => *id,
            (_, Some(name)) => {
                lacks.push(heritage_word(now, heritage.map_or(0, |h| h.0), name));
                recipe.heritage = None;
                ALUVIAN
            }
            _ => ALUVIAN,
        };
        recipe.augmentations.retain(|id, n| {
            let of = table().augmentation(id);
            let has = of.is_some_and(|a| has_augmentation(now, a));
            if !has && *n > 0 {
                lacks.push(of.map_or_else(|| id.clone(), |a| a.name.clone()));
            }
            has
        });
        if recipe.luminance.is_some() && recipe.level < table().luminance.from_level {
            recipe.luminance = None;
        }
        let summoning = recipe.summoning_mastery.is_some();
        if summoning && skill(now, "Summoning").is_none() {
            recipe.summoning_mastery = None;
        }
        // A thing is said by its number, or by the name that the files it was made in have for it.
        let has = |weenie: &str| {
            let class = weenie.trim().parse().ok();
            class.is_some_and(|c| has_class(now, c))
        };
        recipe.items.retain(|i| {
            let has = has(&i.weenie);
            if !has {
                lacks.push(i.weenie.clone());
            }
            has
        });
        for slot in recipe.slots.values_mut() {
            if let Some(weenie) = slot.weenie.take_if(|w| !has(w)) {
                lacks.push(weenie);
            }
        }
        Self {
            recipe,
            heritage,
            lacks,
        }
    }
}

/// Whether the world has `item` in the month that is worked in.
fn has(now: &Now<'_>, item: Option<ItemId>) -> bool {
    item.is_some_and(|i| now.picture.refs().there(i).has(now.at))
}

fn has_class(now: &Now<'_>, class: u32) -> bool {
    has(now, item_of(now, class))
}

/// Whether the month's game has the value called `name` of the names `of`.
fn game_has(now: &Now<'_>, of: &str, name: &str) -> bool {
    let meaning = &now.schema().meaning;
    now.picture.refs().game_has(meaning, of, name, now.at)
}

/// What a person calls the value `name` of the names `of`.
fn word(now: &Now<'_>, of: &str, name: &str) -> String {
    let of = now.schema().meaning.named(of);
    let word = of.and_then(|e| Some(e.word(e.value(name)?)));
    word.unwrap_or_else(|| lyceum_annals::meaning::spaced(name))
}

/// Which skill of the month `token` says, as a recipe has it: the first of several that the month
/// has.
pub(crate) fn skill<'t>(now: &Now<'_>, token: &'t str) -> Option<&'t str> {
    token.split('|').find(|s| game_has(now, "Skill", s))
}

/// The skills of the month, each by its name and as a person reads it, in the order of those words.
pub(crate) fn skills(now: &Now<'_>) -> Vec<(String, String)> {
    let all = now.schema().meaning.named("Skill");
    let all = all.into_iter().flat_map(|e| e.iter());
    let there = all.filter(|(_, name, _)| !NEVER.contains(name) && game_has(now, "Skill", name));
    let mut out: Vec<_> = there
        .map(|(_, name, word)| (name.to_owned(), word.to_owned()))
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// What a person calls the skill `name`.
pub(crate) fn skill_word(now: &Now<'_>, name: &str) -> String {
    word(now, "Skill", name)
}

fn has_heritage(now: &Now<'_>, id: u32) -> bool {
    let all = now.schema().meaning.named("HeritageGroup");
    let name = all.and_then(|e| e.name(i64::from(id)));
    name.is_none_or(|name| game_has(now, "HeritageGroup", name))
}

fn heritage_word(now: &Now<'_>, id: u32, name: &str) -> String {
    let all = now.schema().meaning.named("HeritageGroup");
    all.filter(|e| e.name(i64::from(id)).is_some() && id > 0)
        .map_or_else(|| name.to_owned(), |e| e.word(i64::from(id)))
}

/// The heritages of the month, each by the name a recipe keeps and as a person reads it.
pub(crate) fn heritages(now: &Now<'_>) -> Vec<(&'static str, String)> {
    let there = HERITAGES.iter().filter(|(id, _)| has_heritage(now, *id));
    there
        .map(|(id, name)| (*name, heritage_word(now, *id, name)))
        .collect()
}

/// Whether the month has what `a` is bought with, or the quest it is had by.
pub(crate) fn has_augmentation(now: &Now<'_>, a: &Augmentation) -> bool {
    let by_quest = || {
        let quest = a.quest.as_ref()?;
        let kind = &now.schema().kinds[usize::from(quests_kind(now)?)];
        let first = kind.item.split(' ').next()?;
        now.view().item(&format!("{first} {quest}"))
    };
    match a.class {
        Some(class) => has_class(now, class),
        None => has(now, by_quest()),
    }
}

/// Which kind of thing the quests are; none when the server doesn't say.
pub(crate) fn quests_kind(now: &Now<'_>) -> Option<u8> {
    let schema = now.schema();
    schema.meaning.talks(schema.classes()?)?.quests
}

/// The names of the quests of the month.
pub(crate) fn quests(now: &Now<'_>) -> Vec<String> {
    let view = now.view();
    let kind = quests_kind(now);
    let all = kind.map_or(&[][..], |k| view.annals.of_kind(k));
    let there = all.iter().filter(|i| has(now, Some(**i)));
    let mut out: Vec<String> = there
        .map(|i| crate::thing::number_of(lyceum_annals::Read::item_name(&view, *i)).to_owned())
        .collect();
    out.sort();
    out
}
