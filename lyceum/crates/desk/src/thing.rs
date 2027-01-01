//! One thing as a person looks at it from a month: what it reads there, since when and until when,
//! and what it was before.

use lyceum_annals::timeline::Seen;
use lyceum_annals::words::{Spot, Word};
use lyceum_annals::{ItemId, NameId, Read, State, Timeline, Turn, Val, ValueId, View};

use crate::doer::Picture;
use crate::panel::Now;
use crate::trip::can_carry;

/// A thing as it stands in a month, with all that ever happens to it.
#[derive(Clone, Debug)]
pub struct Thing {
    pub item: ItemId,
    /// Its own name, as a world's files have it: `weenie 273`.
    pub own: String,
    /// What it is, by its place among the world's kinds of row.
    pub kind: u8,
    /// What a person calls it.
    pub title: String,
    pub seen: Seen,
    /// Whether the month it is looked at from is one of the world this one starts from, which is
    /// only looked at here.
    pub others: bool,
    /// The month it is read in: the one it is looked at from while the world has it then, else
    /// where it comes, or the last that had it.
    pub month: usize,
    pub state: State,
    pub life: Timeline,
    /// Whether the person's changes say something of it.
    pub yours: bool,
    /// Whether it is something that stands somewhere in the world, or that others there are one
    /// of.
    pub stands: bool,
    /// Whether a character can carry it, as it is then.
    pub carries: bool,
    /// Whether it can have to do with recipes: it is one, says what one is used on, or is something
    /// that can be used or made.
    pub crafts: bool,
}

/// How a field of a thing came to read as it does, and how long it does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Story {
    /// The month that made it so.
    pub from: usize,
    /// What it was until then, when that is the month looked at and the thing was there before:
    /// `Some(None)` where there was nothing.
    pub was: Option<Option<ValueId>>,
    /// The next month that makes it something else, and what.
    pub until: Option<(usize, Option<ValueId>)>,
    /// The number of the person's change that made it so.
    pub yours: Option<usize>,
}

impl Story {
    /// That of what tells `thing` from others, its field `name`: it is as old as the thing,
    /// though every row of the thing says it again.
    pub(crate) fn of_key(self, thing: &Thing, name: NameId) -> Self {
        let steps = thing.life.fields.get(&name);
        let first = steps.and_then(|s| s.first()).map(|s| usize::from(s.layer));
        let from = first.unwrap_or(self.from);
        Self {
            from,
            was: None,
            yours: self.yours.filter(|_| from == self.from),
            ..self
        }
    }
}

impl Thing {
    /// `item` seen from the month at `at`; `None` when no world, nor the changes, ever has it.
    #[must_use]
    pub fn of(picture: &Picture, item: ItemId, at: usize) -> Option<Self> {
        let view = picture.view();
        if !view.knows(item) {
            return None;
        }
        let kind = view.kind_of(item);
        let schema = &picture.world.annals.schema;
        let life = Timeline::of(&view, item, picture.world.last());
        let mut seen = life.standing(at);
        let mut month = seen.stands(at).unwrap_or(at);
        let mut state = view.state(item, month);
        let mut title = picture.words.title(&view, item, month);
        // What the month itself brings and the changes take out is taken out there, whatever a
        // later month does; it reads as the month has it on file.
        let annals = &picture.world.annals;
        if matches!(seen, Seen::Later(_) | Seen::Gone(_) | Seen::Never) && annals.knows(item) {
            let file = annals.state(item, at);
            if file.present {
                (seen, month, state) = (Seen::Removed, at, file);
                title = annals.words().title(annals, item, at);
            }
        }
        let crafts = schema.crafts.as_ref().is_some_and(|c| {
            let row = kind == c.recipe || kind == c.pair.kind;
            row || schema.classes() == Some(kind)
        });
        let carries = can_carry(&view, kind, &state);
        Some(Self {
            carries,
            crafts,
            item,
            own: view.item_name(item).to_owned(),
            kind,
            title,
            seen,
            others: annals.layers[at].others,
            month,
            state,
            life,
            yours: view.draft.spots_of(item).next().is_some(),
            stands: schema.stands(kind).is_some() || schema.classes() == Some(kind),
        })
    }

    /// Whether the world has it in the month it is looked at from.
    #[must_use]
    pub fn is_here(&self) -> bool {
        matches!(self.seen, Seen::New | Seen::Changed | Seen::Earlier(_))
    }

    /// Whether its fields can be changed in that month: the world has it then, and the month is one
    /// of the world's own.
    #[must_use]
    pub fn can_edit(&self) -> bool {
        self.is_here() && !self.others
    }

    /// The next month that hasn't got it, after the one it is read in.
    #[must_use]
    pub fn ends(&self) -> Option<usize> {
        let after = |l: u16| usize::from(l) > self.month;
        let gone = self.life.present.iter().find(|(l, p)| after(*l) && !p);
        gone.map(|(l, _)| usize::from(*l))
    }

    /// How its field `name` came to read as it does.
    #[must_use]
    pub fn story(&self, picture: &Picture, name: NameId) -> Option<Story> {
        let view = picture.view();
        let stands = self.state.get(name)?;
        let steps = self.life.fields.get(&name).map_or(&[][..], Vec::as_slice);
        let before = steps.iter().rfind(|s| s.layer < stands.layer);
        let here = usize::from(stands.layer) == self.month && self.seen == Seen::Changed;
        let same = |a: Option<ValueId>, b: Option<ValueId>| match (a, b) {
            (Some(a), Some(b)) => view.same(a, b) || view.tells_same(a, b),
            (a, b) => a == b,
        };
        let mut later = steps.iter().filter(|s| usize::from(s.layer) > self.month);
        let until = later.find(|s| !same(s.value, Some(stands.value)));
        Some(Story {
            from: usize::from(stands.layer),
            // A row may say again what was so already.
            was: here
                .then(|| before.and_then(|b| b.value))
                .filter(|was| !same(*was, Some(stands.value))),
            until: until.map(|s| (usize::from(s.layer), s.value)),
            yours: (picture.work).act_of(self.item, usize::from(stands.layer), Some(name)),
        })
    }

    /// What its field `name` was, where the month it is read in took it away.
    #[must_use]
    pub fn gone(&self, name: NameId) -> Option<ValueId> {
        if self.seen != Seen::Changed {
            return None;
        }
        let steps = self.life.fields.get(&name)?;
        let here = steps
            .iter()
            .position(|s| usize::from(s.layer) == self.month)?;
        // The last the month says of it.
        let last = steps[here..]
            .iter()
            .take_while(|s| usize::from(s.layer) == self.month);
        if last.last()?.value.is_some() {
            return None;
        }
        steps[..here].last()?.value
    }

    /// Its fields that the month took away from it, each with what it was.
    #[must_use]
    pub fn lost(&self, at: usize) -> Vec<(NameId, ValueId)> {
        if self.seen != Seen::Changed {
            return Vec::new();
        }
        let gone = self.life.changed(at).into_iter();
        gone.filter_map(|(name, was, now)| Some((name, was.filter(|_| now.is_none())?)))
            .collect()
    }
}

/// The number, or the name, a thing's own name has after its kind.
pub(crate) fn number_of(own: &str) -> &str {
    own.split_once(' ').map_or(own, |o| o.1)
}

/// The class with the number `class`.
pub(crate) fn item_of(now: &Now<'_>, class: u32) -> Option<ItemId> {
    let schema = now.schema();
    let kind = &schema.kinds[usize::from(schema.classes()?)];
    let first = kind.item.split(' ').next().unwrap_or(&kind.name);
    now.view().item(&format!("{first} {class}"))
}

/// The value of the field `name` in `state`.
pub(crate) fn value<'v>(view: &'v View<'_>, state: &State, name: &str) -> Option<Val<'v>> {
    Some(view.value(state.get(view.name_id(name)?)?.value))
}

impl Picture {
    /// What a person reads for the value `v` of the field `name` of a thing of `kind` that stands
    /// as `state` has it in the month at `at`.
    pub(crate) fn read<'v>(
        &self,
        view: &'v View<'_>,
        (kind, state, at): (u8, &State, usize),
        name: &str,
        v: Val<'v>,
    ) -> Word {
        let row = |f: &str| value(view, state, f);
        self.words.shown(view, Spot::whole(kind, name), v, &row, at)
    }

    /// What a person reads in the field `name` of `thing`; nothing where it has none.
    #[must_use]
    pub fn shown(&self, thing: &Thing, name: &str) -> Option<Word> {
        let view = self.view();
        let v = value(&view, &thing.state, name)?;
        Some(self.read(&view, (thing.kind, &thing.state, thing.month), name, v))
    }

    /// What a person reads for the value `v` the field `name` of `thing` has in the month at `then`,
    /// where that may be another than the one it is looked at in.
    #[must_use]
    pub fn shown_as(&self, thing: &Thing, name: &str, v: ValueId, then: usize) -> Word {
        let view = self.view();
        // What a creature's health comes to hangs on what else it was then.
        let score = view.annals.schema.score(thing.kind, name);
        let hangs = then != thing.month && score.is_some_and(|s| s.from().is_some());
        let state = hangs.then(|| view.state(thing.item, then));
        let state = state.as_ref().filter(|s| s.present).unwrap_or(&thing.state);
        let at = (thing.kind, state, thing.month);
        self.read(&view, at, name, view.value(v))
    }

    /// What is typed for the field `name` of `thing` as it reads: no text where it has none.
    #[must_use]
    pub fn plain(&self, thing: &Thing, name: &str) -> String {
        let view = self.view();
        let row = |f: &str| value(&view, &thing.state, f);
        let v = value(&view, &thing.state, name);
        let spot = Spot::whole(thing.kind, name);
        v.map_or_else(String::new, |v| self.words.plain(&view, spot, v, &row))
    }

    /// The value a person means by `text` in the field `name` of `thing`; no text is no field.
    ///
    /// # Errors
    /// Text that is no value there, as a sentence.
    pub fn typed(
        &self,
        thing: &Thing,
        name: &str,
        text: &str,
    ) -> Result<Option<toml::Value>, String> {
        let view = self.view();
        let row = |f: &str| value(&view, &thing.state, f);
        let spot = Spot::whole(thing.kind, name);
        self.words.typed(&view, spot, text, &row, thing.month)
    }

    /// The field `name` of `thing` turned to `now`; `None` when it reads so already.
    #[must_use]
    pub fn turn(&self, thing: &Thing, name: &str, now: Option<toml::Value>) -> Option<Turn> {
        let view = self.view();
        let v = value(&view, &thing.state, name);
        let row = |f: &str| value(&view, &thing.state, f);
        let score = view.annals.schema.score(thing.kind, name);
        // A number said for a table that is one to a person.
        let is = score.and_then(|s| s.of(v?, &row)).map(toml::Value::Integer);
        let was = v.map(Val::to_toml);
        (was != now && (is.is_none() || is != now)).then(|| Turn {
            field: name.to_owned(),
            was,
            now,
            since: None,
        })
    }
}
