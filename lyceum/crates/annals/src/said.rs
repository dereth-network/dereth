//! What an item's values say, month by month: each value asked after, read as the schema says
//! ([`crate::meaning`]) with what the rest of its row and the world's rules make of it, and the
//! months it says so in.

use std::borrow::Cow;

use crate::meaning::{Hop, Meaning, Place, Saying, What};
use crate::run::Read;
use crate::store::{Annals, ItemId, NameId};
use crate::systems::Rules;
use crate::track::{Held, Track};
use crate::value::Val;

/// What is asked after: the values that may say one of these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    /// The name of an item, or one that things share.
    Names,
    /// A value of an enum whose values the game hasn't always had.
    Dated,
    /// A value of the enum called so.
    Of(String),
}

impl Pick {
    fn takes(&self, meaning: &Meaning, place: &Place) -> bool {
        place.may(meaning, &|what| match (self, what) {
            (Self::Names, What::Names(_)) => true,
            (Self::Dated, What::Enum(e)) => meaning.is_dated(e),
            (Self::Of(of), What::Enum(e)) => e == of,
            _ => false,
        })
    }
}

/// The places of a world's fields whose values are asked after.
#[derive(Clone, Debug)]
pub(crate) struct Asked {
    pick: Pick,
    /// By kind of row, by the place of a field's name.
    fields: Vec<Vec<Field>>,
    /// The tests of a rule of the world that what any value says may hang on.
    rules: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
struct Field {
    /// The places in it that are asked after, by their numbers.
    places: Vec<u16>,
    /// Whether what a value elsewhere in its row says hangs on it.
    tested: bool,
}

/// A value and what it says, for a run of months.
#[derive(Debug)]
pub(crate) struct Said<'r, 'h> {
    pub field: NameId,
    pub place: &'r Place,
    pub saying: &'r Saying,
    pub value: Val<'r>,
    /// The steps that led to it from its field.
    pub hops: &'h [Hop<'r>],
    pub from: u16,
    pub until: u16,
}

impl Said<'_, '_> {
    /// The way to the value: `create_list[3].weenie_class_id`.
    pub fn path<R: Read>(&self, read: &R) -> String {
        self.place.path(read.name(self.field), self.hops)
    }
}

impl Asked {
    /// Those of the world of `annals` whose values may say what `pick` is.
    pub fn of(annals: &Annals, pick: Pick) -> Self {
        let meaning = &annals.schema.meaning;
        let kinds = (0..annals.schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
        let names = || (0..annals.names()).filter_map(|n| u16::try_from(n).ok().map(NameId));
        let mut rules: Vec<usize> = kinds
            .clone()
            .flat_map(|k| meaning.all_places(k))
            .flat_map(Place::asks_rules)
            .collect();
        rules.sort_unstable();
        rules.dedup();
        let fields = kinds.map(|kind| {
            let mut out: Vec<Field> = names()
                .map(|n| Field {
                    places: picked(meaning, &pick, kind, annals.name(n)),
                    tested: false,
                })
                .collect();
            let all = out.iter().flat_map(|f| &f.places);
            let mut tested: Vec<NameId> = all
                .filter_map(|p| meaning.place(kind, *p))
                .flat_map(Place::asks_row)
                .filter_map(|f| annals.name_id(f))
                .collect();
            tested.sort_unstable();
            tested.dedup();
            for n in tested {
                out[usize::from(n.0)].tested = true;
            }
            out
        });
        Self {
            fields: fields.collect(),
            pick,
            rules,
        }
    }

    fn field(&self, kind: u8, name: NameId) -> Option<&Field> {
        self.fields.get(usize::from(kind))?.get(usize::from(name.0))
    }

    /// Whether the field `name` of an item of the kind at `kind` is looked at. One only a draft
    /// says may be.
    pub fn wants(&self, kind: u8, name: NameId) -> bool {
        self.field(kind, name)
            .is_none_or(|f| f.tested || !f.places.is_empty())
    }

    /// The items of the kinds that say something asked after.
    pub fn asking(&self, annals: &Annals) -> Vec<ItemId> {
        self.of_kinds(annals, |_| true)
    }

    /// The items of the kinds that say something asked after that hangs on the world's rules.
    pub fn hanging(&self, annals: &Annals) -> Vec<ItemId> {
        self.of_kinds(annals, |p| {
            p.is_property() || p.asks_rules().next().is_some()
        })
    }

    fn of_kinds(&self, annals: &Annals, is: impl Fn(&Place) -> bool) -> Vec<ItemId> {
        let kinds = (0_u8..).zip(&self.fields).filter(|(kind, fields)| {
            let places = fields.iter().flat_map(|f| &f.places);
            let mut places = places.filter_map(|p| annals.schema.meaning.place(*kind, *p));
            places.any(&is)
        });
        kinds
            .flat_map(|(k, _)| annals.of_kind(k))
            .copied()
            .collect()
    }

    /// Each value asked after of `item`, whose fields `track` has as `read` does, with what it
    /// says and for how long: a value that says nothing, or isn't there, isn't told of. Of one
    /// field alone when `only` names it.
    pub fn each<'r, R: Read>(
        &self,
        read: &'r R,
        rules: &Rules,
        item: ItemId,
        track: &Track,
        only: Option<NameId>,
        see: &mut impl FnMut(&Said<'r, '_>),
    ) {
        let meaning = &read.annals().schema.meaning;
        let kind = read.kind_of(item);
        let mut cuts: Vec<u16> = Vec::new();
        let asked = |h: &&Held| only.is_none_or(|n| n == h.name);
        for h in track.held.iter().filter(asked) {
            let places = match self.field(kind, h.name) {
                Some(f) => Cow::Borrowed(&f.places),
                None => Cow::Owned(picked(meaning, &self.pick, kind, read.name(h.name))),
            };
            for at in places.iter().copied() {
                let Some(place) = meaning.place(kind, at) else {
                    continue;
                };
                self.cut(read, rules, track, place, h, &mut cuts);
                let own = read.name(h.name).split_once('.').map(|(_, key)| key);
                place.each(read.value(h.value), &mut |v, beside, hops| {
                    let v = match (place.key, hops.last()) {
                        (true, Some(Hop::Under(key))) => keyed(key),
                        (true, _) => keyed(own.unwrap_or_default()),
                        _ => v,
                    };
                    let says = |at: u16| {
                        let row = |f: &str| {
                            let v = track.at(read.find_name(f)?, at)?;
                            Some(read.value(v))
                        };
                        let rule = |t: usize| rules.months(t).has(usize::from(at));
                        let saying = place.said(v, beside, &row, &rule)?;
                        meaning.comes_to(saying, v, beside, &row, &rule)
                    };
                    let mut tell = |saying, from, until| {
                        see(&Said {
                            field: h.name,
                            place,
                            saying,
                            value: v,
                            hops,
                            from,
                            until,
                        });
                    };
                    // Runs that say the same are one.
                    let mut now: Option<(&Saying, u16)> = None;
                    for cut in cuts.iter().copied() {
                        let next = says(cut);
                        if now.map(|n| std::ptr::from_ref(n.0)) == next.map(std::ptr::from_ref) {
                            continue;
                        }
                        if let Some((saying, from)) = now {
                            tell(saying, from, cut);
                        }
                        now = next.map(|s| (s, cut));
                    }
                    if let Some((saying, from)) = now {
                        tell(saying, from, h.until);
                    }
                });
            }
        }
    }

    /// The layers from which on what a value at `place` in the field `h` says may be something
    /// else, put in `out`: its first, and those another field or a rule it hangs on changes at.
    fn cut<R: Read>(
        &self,
        read: &R,
        rules: &Rules,
        track: &Track,
        place: &Place,
        h: &Held,
        out: &mut Vec<u16>,
    ) {
        out.clear();
        for name in place.asks_row().filter_map(|f| read.find_name(f)) {
            let of = track.held.iter().filter(|o| o.name == name);
            out.extend(of.flat_map(|o| [o.from, o.until]));
        }
        let mut rule = |t: usize| {
            out.extend(rules.months(t).runs().flat_map(|r| [r.0, r.1]));
        };
        if place.is_property() {
            // The property's own values may hang on any.
            self.rules.iter().copied().for_each(&mut rule);
        } else {
            place.asks_rules().for_each(&mut rule);
        }
        out.retain(|l| h.from < *l && *l < h.until);
        out.push(h.from);
        out.sort_unstable();
        out.dedup();
    }
}

/// The places of the field `name` of the kind at `kind` that `pick` takes, by their numbers.
fn picked(meaning: &Meaning, pick: &Pick, kind: u8, name: &str) -> Vec<u16> {
    meaning
        .places_at(kind, name)
        .filter_map(|p| u16::try_from(p).ok())
        .filter(|p| {
            meaning
                .place(kind, *p)
                .is_some_and(|p| pick.takes(meaning, p))
        })
        .collect()
}

/// A table's key as a value: a number, where it is one.
fn keyed(key: &str) -> Val<'_> {
    key.parse().map_or(Val::Text(key), Val::Int)
}
