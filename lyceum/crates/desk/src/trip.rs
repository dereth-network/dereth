//! What a person has with them in a month they play: how many of their changes are in it, and the
//! things that come along, which a character can carry. Those they made or changed in the month come
//! by themselves, and so do those a world of their own has in it; others are taken along from where
//! they are looked at.

use std::collections::{BTreeSet, HashMap, HashSet};

use lyceum_annals::{laws, ItemId, Read, State, Val, View};
use lyceum_play::who::MOST;
use lyceum_play::Who;
use lyceum_widgets::Mark;
use serde::{Deserialize, Serialize};

use crate::doer::Picture;
use crate::thing::{number_of, value};

/// The fields of a class that say what sort of thing one of it is, how heavy it is, and that it
/// stays where it stands.
const SORT: &str = "int.ItemType";
const WEIGHT: &str = "int.EncumbranceVal";
const FIXED: &str = "bool.Stuck";
/// The sorts nobody can take up though nothing says that they stay: a creature, a portal and a life
/// stone.
const STANDS: i64 = 0x10 | 0x1_0000 | 0x1000_0000;
/// The rule of the game that says how far a character gets, and how far without one: that is as much
/// as a character's experience is counted to.
pub(crate) const HIGHEST: &str = "max_level";
pub(crate) const END: u32 = 275;

/// Whether a character can carry one of the class of `kind` that stands as `state`. One that is of no
/// sort is a thing when it weighs something: a book, say, but not what brings creatures forth.
pub(crate) fn can_carry(view: &View<'_>, kind: u8, state: &State) -> bool {
    let of = |name: &str| value(view, state, name);
    let whole = |name: &str| of(name).and_then(Val::int);
    if view.annals.schema.classes() != Some(kind) || !state.present {
        return false;
    }
    let sort = whole(SORT).unwrap_or(0);
    let is_thing = match sort {
        0 => whole(WEIGHT).is_some(),
        sort => sort & STANDS == 0,
    };
    is_thing && of(FIXED) != Some(Val::Bool(true))
}

/// What the person said of what comes along, by the things' own names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choice {
    /// What they took along, the last first.
    added: Vec<String>,
    /// What stays here, though it would come.
    out: BTreeSet<String>,
}

impl Choice {
    /// Has `own` come along, whatever becomes of the others.
    pub fn add(&mut self, own: &str) {
        self.out.remove(own);
        self.added.retain(|a| a != own);
        self.added.insert(0, own.to_owned());
    }

    /// Has `own`, which would come along, stay here or not.
    pub fn leave(&mut self, own: &str, stays: bool) {
        if stays {
            self.out.insert(own.to_owned());
        } else {
            self.out.remove(own);
        }
    }

    /// Whether `own` stays here.
    pub fn is_out(&self, own: &str) -> bool {
        self.out.contains(own)
    }

    /// What the person took along, for a trip to be made with.
    pub fn added(&self) -> &[String] {
        &self.added
    }

    /// What is worth to be kept of it between starts: what was taken along and left again isn't.
    pub fn kept(&self) -> Self {
        let mut out = self.clone();
        out.added.retain(|a| !self.is_out(a));
        out
    }
}

/// Something that can come along.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Carried {
    pub item: ItemId,
    pub own: String,
    /// Its class, by its number.
    pub class: u32,
    pub title: String,
    /// What the person's changes made of it in the month.
    pub mark: Option<Mark>,
}

/// A month as it can be played with the changes in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Trip {
    /// What can come along: what the person took, what they made, and what they changed, the last
    /// of each first; then what the month of a world of their own has already.
    pub things: Vec<Carried>,
    /// How many of their changes are in the month, and how many are only in later ones.
    pub changes: usize,
    pub later: usize,
    /// The highest level a character has in it.
    pub highest: u32,
}

impl Trip {
    /// That into the month at `at` of `picture`, with the things `added` along.
    pub fn of(picture: &Picture, at: usize, added: &[String]) -> Self {
        let (view, annals) = (picture.view(), &picture.world.annals);
        let work = &picture.work;
        let made: HashSet<ItemId> = view.draft.made(annals).collect();
        let layer = u16::try_from(at).unwrap_or(u16::MAX);
        let here = |item: &ItemId| view.draft.spots_of(*item).any(|s| s.layer == layer);
        // By what was done last.
        let mut own: Vec<ItemId> = Vec::new();
        let mut known: HashSet<ItemId> = HashSet::new();
        for n in (0..work.acts().len()).rev() {
            let items = work.items_of(n).into_iter();
            own.extend(items.filter(|i| here(i) && known.insert(*i)));
        }
        let (new, changed): (Vec<_>, Vec<_>) = own.iter().partition(|i| made.contains(i));
        // A world that starts from a month of another one is the person's: what they saved in a
        // month of it is as much theirs as what they just changed.
        let begun = annals.layers.iter().any(|l| l.others);
        let month = annals.layers.get(at).filter(|l| begun && !l.others);
        let packs = month.into_iter().flat_map(|l| l.packs.clone());
        let packs = packs.filter_map(|p| u16::try_from(p).ok());
        let saved = packs.flat_map(|p| annals.items_in(p));
        let taken: Vec<ItemId> = added.iter().filter_map(|a| view.item(a)).collect();
        let mut put: HashSet<ItemId> = HashSet::new();
        let all = taken.into_iter().chain(new).chain(changed).chain(saved);
        let things = all.filter(|i| put.insert(*i)).filter_map(|item| {
            let kind = view.kind_of(item);
            if annals.schema.classes() != Some(kind)
                || !can_carry(&view, kind, &view.state(item, at))
            {
                return None;
            }
            let own = view.item_name(item);
            let mark = known.contains(&item).then(|| match made.contains(&item) {
                true => Mark::New,
                false => Mark::Changed,
            });
            Some(Carried {
                item,
                class: number_of(own).parse().ok()?,
                own: own.to_owned(),
                title: picture.words.title(&view, item, at),
                mark,
            })
        });
        let mut things: Vec<Carried> = things.collect();
        // Those that are called the same are told apart by their numbers.
        let mut called: HashMap<String, usize> = HashMap::new();
        for c in &things {
            *called.entry(c.title.clone()).or_default() += 1;
        }
        for c in things.iter_mut().filter(|c| called[&c.title] > 1) {
            c.title = format!("{} ({})", c.title, c.class);
        }
        let later = |month: &str| annals.layer(month).is_some_and(|l| l > at);
        let highest = laws::called(&view, HIGHEST).at(at).value;
        Self {
            things,
            changes: work.since(annals, &[], at),
            later: work.acts().filter(|a| later(&a.month)).count(),
            highest: highest
                .and_then(Val::int)
                .and_then(|n| n.try_into().ok())
                .unwrap_or(END),
        }
    }

    /// What of it comes along: as much as a character is given, but for what stays here.
    pub fn along<'a>(&'a self, choice: &'a Choice) -> impl Iterator<Item = &'a Carried> {
        let all = self.things.iter().filter(|c| !choice.is_out(&c.own));
        all.take(MOST)
    }

    /// The character the month is played with by who wants to be `who`: with all that comes along,
    /// and no level the month hasn't got.
    pub fn who(&self, who: &Who, choice: &Choice) -> Who {
        Who {
            level: who.level.min(self.highest),
            things: self.along(choice).map(|c| c.class).collect(),
            ..who.clone()
        }
    }
}
