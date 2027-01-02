//! How an edit is said in the world's rows.
//!
//! **Where.** In a world whose packs people write, in the row that says the field already, or
//! where the layer keeps such rows. In a world programs wrote packs of, a row of theirs changed by
//! hand would be written over the next time they run: there an edit goes in a pack of the layer's
//! own for what people change, called as the layer is and ending in [`EDITS`], and that pack is
//! said to win over the others ([`View::wins`]).
//!
//! **In the fewest words.** Asked to make a field read a value, the draft works out what the layer
//! says of it as its files have it, and without what people wrote in it. When the files' own words
//! make it so they stand; when it is so without people, they have nothing to say of it; else they
//! say it. So undoing a change by hand leaves no trace of it, and a month never repeats the one
//! before.
//!
//! **Then it is looked at.** The world is read with the edit in, and an edit that doesn't come out
//! as it was meant, because the world's files say another pack wins, is refused.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use dereth_pack::conflict::{covers, Override, Scope};
use dereth_pack::records::naming;

use crate::compile::{Does, NONE};
use crate::draft::{Draft, Hand, Held, Refused, Spot, View, Why, ROW};
use crate::new_pack;
use crate::run::{fold_rows, named, Event, Read, State};
use crate::store::{layer_place, nowhere, Annals, ItemId, NameId, Pack, Row, RowId, ValueId};
use crate::work::Turn;

/// How the name of a pack ends that holds what people change of a layer whose other packs programs
/// write.
pub const EDITS: &str = "-edits";

/// What a pack of a layer says of an item.
#[derive(Clone, Debug, PartialEq)]
struct Saying {
    fields: BTreeMap<u16, u32>,
    why: BTreeMap<u16, Why>,
    prov: u32,
    removes: bool,
}

impl Default for Saying {
    fn default() -> Self {
        Self {
            fields: BTreeMap::new(),
            why: BTreeMap::new(),
            prov: NONE,
            removes: false,
        }
    }
}

impl Saying {
    /// Whether both say the same, whatever for.
    fn same(&self, other: &Self) -> bool {
        self.fields == other.fields && self.removes == other.removes
    }

    fn held(self, spot: Spot, does: Does) -> Held {
        let fields = if does == Does::Removes {
            BTreeMap::new()
        } else {
            self.fields
        };
        Held {
            row: Row {
                first: 0,
                file: NONE,
                line: 0,
                prov: self.prov,
                count: u16::try_from(fields.len()).unwrap_or(u16::MAX),
                pack: spot.pack,
                layer: spot.layer,
                does,
            },
            why: self
                .why
                .into_iter()
                .filter(|(n, _)| *n == ROW || fields.contains_key(n))
                .collect(),
            names: fields.keys().copied().collect(),
            values: fields.values().copied().collect(),
        }
    }
}

/// A pack the draft says wins an item over another of its layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Win {
    pub pack: u16,
    pub over: u16,
    /// Whether it wins all both say: a pack of what people change does.
    pub all: bool,
}

/// An item at one layer, as an edit finds it.
struct Found {
    /// It, but for what takes it out there.
    now: State,
    /// And but for what people say of it there.
    without: State,
    /// And with what the files have people say of it there; `None` when that is nothing.
    filed: Option<State>,
    /// What that is: each such pack's word on each field; one that only takes it out has none.
    words: BTreeMap<u16, BTreeMap<u16, u32>>,
    /// Whose word stands on each field the layer says.
    stands: BTreeMap<u16, u16>,
    /// What each pack people write in says of it.
    says: BTreeMap<u16, Saying>,
}

/// What makes a field read as it is wanted to before anything is said of it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Already {
    /// What people wrote of it in the files.
    Filed,
    /// The layer without people.
    Without,
    Not,
}

impl Draft {
    // ---- a field ---------------------------------------------------------------------------------

    /// Make `item`'s `fields` read as given from layer `at` on (`None`: it has no such field), an
    /// item the layer below hasn't made with them.
    ///
    /// # Errors
    /// A new item whose name says too little to make a row of; or a world whose files say another
    /// pack wins over the one people write in.
    pub fn set(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        fields: &[(&str, Option<toml::Value>)],
        hand: Hand,
    ) -> Result<(), Refused> {
        let mut want = Vec::with_capacity(fields.len());
        for (name, v) in fields {
            let v = v.as_ref().map(|v| self.value(annals, v));
            want.push((self.name(annals, name)?, v));
        }
        self.set_ids(annals, item, at, &want, hand)
    }

    /// [`Draft::set`], of names and values the annals or the draft hold.
    ///
    /// # Errors
    /// As [`Draft::set`].
    pub fn set_ids(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        want: &[(NameId, Option<ValueId>)],
        hand: Hand,
    ) -> Result<(), Refused> {
        self.step("an edit", |d| {
            let mut want = want.to_vec();
            if !(View { annals, draft: d }).state(item, at).present {
                d.naming(annals, item, at, &mut want)?;
            }
            d.stand(annals, item, at, &want, hand)?;
            d.ask(annals, item);
            Ok(())
        })
    }

    /// The fields that name `item` put in `want`, read out of its name, where neither `want` nor
    /// the layer below `at` says them.
    fn naming(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        want: &mut Vec<(NameId, Option<ValueId>)>,
    ) -> Result<(), Refused> {
        let view = View {
            annals,
            draft: self,
        };
        let below = view.below(item, at);
        let kind = &annals.schema.kinds[usize::from(view.kind_of(item))];
        let said = naming(&kind.item, view.item_name(item)).unwrap_or_default();
        for (k, v) in said.iter().filter(|(k, _)| kind.keys.contains(k)) {
            let id = self.name(annals, k)?;
            if below.get(id).is_none() && !want.iter().any(|(n, v)| *n == id && v.is_some()) {
                let v = self.value(annals, v);
                want.push((id, Some(v)));
            }
        }
        Ok(())
    }

    /// Make `item` read at layer `at` as it does there but for `want`; one that is taken out there,
    /// as it would if it weren't. A step is open.
    fn stand(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        want: &[(NameId, Option<ValueId>)],
        hand: Hand,
    ) -> Result<(), Refused> {
        let layer = layer_place(at);
        let view = View {
            annals,
            draft: self,
        };
        let found = view.find_at(item, at, hand.pack);
        let mut goal: BTreeMap<NameId, ValueId> =
            found.now.fields.iter().map(|f| (f.name, f.value)).collect();
        for (n, v) in want {
            match v {
                Some(v) => goal.insert(*n, *v),
                None => goal.remove(n),
            };
        }
        // Each row names its item.
        let keys = view.keys(item, &goal)?;
        let is_key = |n: u16| keys.iter().any(|(k, _)| *k == n);
        // And says the cell it stands in, which is no change where it stands there without.
        let cell = view.cell(item, &goal);
        let stands = cell.is_some_and(|(n, v)| {
            let without = found.without.get(NameId(n)).map(|s| s.value);
            view.alike(Some(ValueId(v)), without)
        });
        let is_said = |n: u16| is_key(n) || (stands && cell.is_some_and(|(c, _)| c == n));
        // Of each field wanted, what makes it so already.
        let names: BTreeSet<NameId> = want.iter().map(|w| w.0).collect();
        let said: Vec<(NameId, Option<ValueId>, Already)> = names
            .into_iter()
            .filter(|n| !is_key(n.0))
            .map(|n| {
                let v = goal.get(&n).copied();
                let reads = |s: &State| view.alike(v, s.get(n).map(|s| s.value));
                let already = if found.filed.as_ref().is_some_and(reads) {
                    Already::Filed
                } else if reads(&found.without) {
                    Already::Without
                } else {
                    Already::Not
                };
                (n, v, already)
            })
            .collect();
        let was = found.says;
        let mut says = was.clone();
        let mut desk = hand
            .pack
            .or_else(|| was.keys().next_back().copied())
            .or_else(|| view.home(item, at));
        for (name, value, already) in said {
            if already == Already::Filed {
                for pack in found.words.keys() {
                    says.entry(*pack).or_default();
                }
            }
            if already != Already::Not {
                for (pack, s) in &mut says {
                    s.fields.remove(&name.0);
                    s.why.remove(&name.0);
                    let word = found.words.get(pack).and_then(|w| w.get(&name.0));
                    if let Some(v) = word.filter(|_| already == Already::Filed) {
                        s.fields.insert(name.0, *v);
                    }
                }
                continue;
            }
            let theirs = found.stands.get(&name.0).filter(|p| was.contains_key(p));
            let pack = match theirs {
                Some(p) => *p,
                None => self.desk(annals, at, &mut desk)?,
            };
            let s = says.entry(pack).or_default();
            let value = value.map_or(NONE, |v| v.0);
            if s.fields.insert(name.0, value) != Some(value) {
                s.why.insert(name.0, hand.why);
            }
        }
        let words = |w: &BTreeMap<u16, u32>| -> Vec<(u16, u32)> {
            let all = w.iter().map(|(n, v)| (*n, *v));
            all.filter(|(n, _)| !is_said(*n)).collect()
        };
        for (pack, mut s) in says {
            let spot = Spot { item, layer, pack };
            let says = words(&s.fields);
            if found.words.get(&pack).is_some_and(|w| words(w) == says) {
                // What the files have there, all of it.
                self.put(spot, None);
                continue;
            }
            s.removes = false;
            s.fields.extend(cell.filter(|_| !says.is_empty()));
            let mine = was.get(&pack);
            if !mine.is_some_and(|w| w.same(&s)) {
                let row = (!says.is_empty()).then_some((mine.is_none(), s));
                self.row(annals, spot, &keys, row, hand);
            }
        }
        // The world is read with it in. What doesn't read as it was meant to is said outright: by
        // each pack people write in that says anything of it, and by the one at hand.
        for _ in 0..4 {
            let view = View {
                annals,
                draft: self,
            };
            let now = view.state(item, at);
            let mut wrong: BTreeSet<NameId> = goal.keys().copied().collect();
            wrong.extend(now.fields.iter().map(|f| f.name));
            wrong.retain(|n| {
                let v = now.get(*n).map(|s| s.value);
                !view.alike(goal.get(n).copied(), v)
            });
            if !now.present {
                // Once it is there, its fields are looked at.
                wrong.clear();
            } else if wrong.is_empty() {
                self.settle(annals, item, layer);
                return Ok(());
            }
            let mut says = view.find_at(item, at, hand.pack).says;
            let at_hand = self.desk(annals, at, &mut desk)?;
            // One that isn't there at all has nothing that makes it, or something takes it out.
            let new = !says.contains_key(&at_hand) || !now.present;
            says.entry(at_hand).or_default();
            for (pack, mut s) in says {
                let mine = pack == at_hand;
                // What takes it out goes.
                let mut moved = mine || (!now.present && s.removes);
                s.removes = false;
                for n in &wrong {
                    if mine || s.fields.contains_key(&n.0) {
                        let v = goal.get(n).map_or(NONE, |v| v.0);
                        moved |= s.fields.insert(n.0, v) != Some(v);
                        s.why.insert(n.0, hand.why);
                    }
                }
                if moved {
                    s.fields.extend(cell);
                    let row = (mine || !words(&s.fields).is_empty()).then_some((mine && new, s));
                    self.row(annals, Spot { item, layer, pack }, &keys, row, hand);
                }
            }
        }
        let view = View {
            annals,
            draft: self,
        };
        Err(format!(
            "{} can't be changed in {}: another pack has priority there",
            view.item_name(item),
            crate::words::month(&annals.layers[at])
        ))
    }

    /// Make `spot` a row that says `says` and names its item with `keys`, or none; `new`, one that
    /// is the draft's own.
    fn row(
        &mut self,
        annals: &Annals,
        spot: Spot,
        keys: &[(u16, u32)],
        says: Option<(bool, Saying)>,
        hand: Hand,
    ) {
        let Some((new, mut s)) = says else {
            self.put(spot, Some(None));
            return;
        };
        s.fields.extend(keys.iter().copied());
        // The base's known world has no field to unset below it.
        let whole = spot.layer == 0 && spot.pack == annals.base_pack();
        if whole {
            s.fields.retain(|_, v| *v != NONE);
        }
        if new {
            s.why.insert(ROW, hand.why);
            s.why.extend(keys.iter().map(|(k, _)| (*k, hand.why)));
        }
        let does = if whole { Does::Snapshot } else { Does::Edits };
        self.put(spot, Some(Some(s.held(spot, does))));
    }

    /// The pack `at` hand to write in; one more for the layer when it has none that people write.
    fn desk(&mut self, annals: &Annals, at: usize, desk: &mut Option<u16>) -> Result<u16, Refused> {
        if let Some(p) = desk {
            return Ok(*p);
        }
        let p = self.new_pack(annals, at)?;
        *desk = Some(p);
        Ok(p)
    }

    /// A pack for what people write in layer `at`, called as the layer is without its date, by whoever
    /// the world is of ([`Annals::author`]), under its base's license.
    pub(crate) fn new_pack(&mut self, annals: &Annals, at: usize) -> Result<u16, Refused> {
        let view = View {
            annals,
            draft: self,
        };
        let layer = &annals.layers[at];
        let name = view.next_pack(at);
        let base = &annals.packs[usize::from(annals.base_pack())];
        let title = if layer.title.is_empty() {
            &layer.id
        } else {
            &layer.title
        };
        let said = if annals.apart {
            format!("{title}: manual changes.")
        } else {
            title.clone()
        };
        let header = new_pack::header(&name, &base.header, annals.author.as_deref(), &said);
        // The base's packs are beside its world file, a patch's in a folder of its own.
        let dir = if at == 0 {
            layer.dir.join(&name)
        } else {
            layer.dir.join(dereth_pack::lineage::PACKS).join(&name)
        };
        self.add_pack(
            annals,
            Pack {
                name,
                dir,
                layer: at,
                header,
            },
        )
    }

    // ---- a whole thing ---------------------------------------------------------------------------

    /// Take `item` out at layer `at`: what people say of it there goes, and where that isn't
    /// enough, a row takes it out.
    ///
    /// # Errors
    /// As [`Draft::set`].
    pub fn remove(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        hand: Hand,
    ) -> Result<(), Refused> {
        self.step("a removal", |d| {
            d.remove_in(annals, item, at, hand)?;
            d.ask(annals, item);
            Ok(())
        })
    }

    fn remove_in(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        hand: Hand,
    ) -> Result<(), Refused> {
        let layer = layer_place(at);
        let there = |d: &Self| View { annals, draft: d }.state(item, at).present;
        if !there(self) {
            return Ok(());
        }
        let view = View {
            annals,
            draft: self,
        };
        // The base's known world has nothing below it to take a thing out of.
        let base = (at == 0).then_some(annals.base_pack());
        let says = view.find_at(item, at, hand.pack).says;
        let mut desk = hand
            .pack
            .or_else(|| says.keys().next_back().copied())
            .filter(|p| Some(*p) != base)
            .or_else(|| view.home(item, at).filter(|p| Some(*p) != base));
        for pack in says.keys() {
            let pack = *pack;
            self.put(Spot { item, layer, pack }, Some(None));
        }
        if there(self) {
            let pack = self.desk(annals, at, &mut desk)?;
            let spot = Spot { item, layer, pack };
            let s = Saying {
                removes: true,
                why: BTreeMap::from([(ROW, hand.why)]),
                ..Saying::default()
            };
            self.put(spot, Some(Some(s.held(spot, Does::Removes))));
            if there(self) {
                let view = View {
                    annals,
                    draft: self,
                };
                return Err(format!(
                    "{} can't be removed in {}: another pack has priority there",
                    view.item_name(item),
                    crate::words::month(&annals.layers[at])
                ));
            }
        }
        self.settle(annals, item, layer);
        Ok(())
    }

    /// Make layer `at` change nothing of `item`: it is as the layer below has it.
    ///
    /// # Errors
    /// As [`Draft::set`].
    pub fn put_back(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        hand: Hand,
    ) -> Result<(), Refused> {
        self.step("put back", |d| {
            let layer = layer_place(at);
            let view = View { annals, draft: d };
            let below = view.below(item, at);
            let base = (at == 0).then_some(annals.base_pack());
            let says = view.find_at(item, at, hand.pack).says;
            for pack in says.keys().copied().filter(|p| Some(*p) != base) {
                d.put(Spot { item, layer, pack }, Some(None));
            }
            let view = View { annals, draft: d };
            let there = view.state(item, at).present;
            let now = view.find_at(item, at, hand.pack).now;
            let mut names: BTreeSet<NameId> = below.fields.iter().map(|f| f.name).collect();
            names.extend(now.fields.iter().map(|f| f.name));
            let value = |s: &State, n: NameId| s.get(n).map(|s| s.value);
            let want: Vec<(NameId, Option<ValueId>)> = names
                .into_iter()
                .filter(|n| !view.alike(value(&below, *n), value(&now, *n)))
                .map(|n| (n, value(&below, n)))
                .collect();
            if !below.present {
                d.remove_in(annals, item, at, hand)?;
            } else if !there || !want.is_empty() {
                d.stand(annals, item, at, &want, hand)?;
            }
            d.settle(annals, item, layer);
            d.ask(annals, item);
            Ok(())
        })
    }

    /// Forget what the draft changes of `item` at layer `at`: its rows there are the files'.
    pub fn forget(&mut self, annals: &Annals, item: ItemId, at: usize) {
        let _ = self.step("put back", |d| {
            let layer = layer_place(at);
            let spots: Vec<Spot> = d.spots_of(item).filter(|s| s.layer == layer).collect();
            for s in spots {
                d.put(s, None);
            }
            d.ask(annals, item);
            Ok(())
        });
    }

    /// Spots of `item` at `layer` that have come to say what the files say are the files' again,
    /// where that changes nothing.
    fn settle(&mut self, annals: &Annals, item: ItemId, layer: u16) {
        let spots: Vec<(Spot, Option<u32>)> = self
            .spots_of(item)
            .filter(|s| s.layer == layer)
            .map(|s| (s, self.spots[&s]))
            .collect();
        for (spot, h) in spots {
            let mut theirs = annals
                .rows_of(item)
                .iter()
                .filter(|r| r.layer == layer && r.pack == spot.pack);
            let alike = match (theirs.next(), theirs.next(), h) {
                (None, _, None) => true,
                (Some(r), None, Some(h)) => {
                    let h = &self.held[h as usize];
                    let (names, values) = annals.fields(r, RowId(0));
                    r.does == h.row.does && names == h.names && values == h.values
                }
                _ => false,
            };
            if !alike {
                continue;
            }
            let reads = |d: &Self| -> (bool, Vec<(NameId, ValueId)>) {
                let s = View { annals, draft: d }.state(item, usize::from(layer));
                (
                    s.present,
                    s.fields.iter().map(|f| (f.name, f.value)).collect(),
                )
            };
            let was = reads(self);
            self.put(spot, None);
            if reads(self) != was {
                // It says what the file does, and is said to win.
                self.point(spot, Some(h));
            }
        }
    }
}

impl View<'_> {
    /// Whether people write in the pack at `pack`: in any pack of a world of theirs; in one of a
    /// world programs wrote packs of, when it is one of those kept for that ([`EDITS`]).
    #[must_use]
    pub fn by_hand(&self, pack: u16) -> bool {
        self.annals.by_hand(self.pack(pack))
    }

    /// The pack of layer `at` that people write a new row of `item` in: of theirs, where most of
    /// its kind are, else the last. `None`: the layer has none of theirs yet.
    #[must_use]
    pub fn home(&self, item: ItemId, at: usize) -> Option<u16> {
        let most = self.annals.home(self.kind_of(item), at);
        most.or_else(|| self.last_home(at))
    }

    /// What a pack for what people write in layer `at` is called when it has none yet.
    #[must_use]
    pub fn next_pack(&self, at: usize) -> String {
        let annals = self.annals;
        let layer = &annals.layers[at];
        let end = if annals.apart { EDITS } else { "" };
        let taken: BTreeSet<&str> = annals
            .packs
            .iter()
            .chain(self.draft.packs(annals).map(|p| p.1))
            .map(|p| p.name.as_str())
            .collect();
        new_pack::name(&layer.id, end, &|n| taken.contains(n))
    }

    /// The last pack of layer `at` that people write in; `None` when it has none yet.
    #[must_use]
    pub fn last_home(&self, at: usize) -> Option<u16> {
        let mine = self.draft.packs(self.annals);
        let theirs = self.annals.layers.get(at)?.packs.clone();
        let theirs = theirs.filter_map(|p| u16::try_from(p).ok());
        mine.filter(|(_, p)| p.layer == at)
            .map(|p| p.0)
            .last()
            .or_else(|| theirs.rev().find(|p| self.by_hand(*p)))
    }

    /// The first number of `among` that nothing of the kind at `kind` has, had or will have, in any
    /// layer, any known world or the draft; for a kind whose things are named by one number.
    #[must_use]
    pub fn free_number(&self, kind: u8, among: RangeInclusive<i64>) -> Option<i64> {
        let schema = &self.annals.schema;
        let [_] = &schema.kinds.get(usize::from(kind))?.keys[..] else {
            return None;
        };
        among.into_iter().find(|n| {
            let Some(name) = schema.numbered(kind, *n) else {
                return false;
            };
            self.annals.item(&name).is_none()
                && self
                    .item(&name)
                    .is_none_or(|i| self.draft.spots_of(i).next().is_none())
        })
    }

    /// A number for a new thing of the kind at `kind`, that nothing ever has: after the last one
    /// the draft gave its things of the kind, so that they stay together; for the first of them one
    /// anywhere among the world's own numbers, or in a kind that has none of its own after those
    /// there are. So two people who begin with the same world seldom take the same. `None` for a
    /// kind whose things aren't named by one number.
    #[must_use]
    pub fn new_number(&self, kind: u8) -> Option<i64> {
        /// How many numbers beside each other are wanted free, and how often a place is tried.
        const RUN: i64 = 64;
        const TRIES: u64 = 256;
        let k = self.annals.schema.kinds.get(usize::from(kind))?;
        let [_] = &k.keys[..] else { return None };
        let of = |i: ItemId| {
            let own = self.item_name(i).split_once(' ')?.1;
            crate::ask::whole(own)
        };
        let is_class = self.annals.schema.classes() == Some(kind);
        let own = is_class.then(|| crate::repository::own_classes(&self.annals.world));
        let own = own.flatten().or_else(|| {
            let last = self.annals.of_kind(kind).iter().filter_map(|i| of(*i));
            let last = last.max()?;
            Some(last.checked_add(1)?..=last.checked_add(100_000)?)
        })?;
        let mut mine = self.draft.made(self.annals);
        let mine: Vec<i64> = std::iter::from_fn(|| mine.next())
            .filter(|i| self.kind_of(*i) == kind && self.draft.spots_of(*i).next().is_some())
            .filter_map(of)
            .filter(|n| own.contains(n))
            .collect();
        if let Some(last) = mine.into_iter().max() {
            if let Some(n) = self.free_number(kind, last + 1..=*own.end()) {
                return Some(n);
            }
        }
        let room = u64::try_from(own.end().checked_sub(*own.start())?).ok()? + 1;
        // Seeded by the system anew.
        let dice = std::hash::RandomState::new();
        for n in 0..TRIES {
            let place = std::hash::BuildHasher::hash_one(&dice, n) % room;
            let from = own.start() + i64::try_from(place).ok()?;
            let run = from..=from.saturating_add(RUN - 1).min(*own.end());
            if run.clone().all(|n| self.free_number(kind, n..=n).is_some()) {
                return Some(from);
            }
        }
        self.free_number(kind, own)
    }

    /// `fields` of the new thing `item`, which is made in the month at `at` and is `like` another
    /// in what it doesn't say; with a name of its own for the game to find it by, where its kind
    /// has one: `bogstalker-1881922`, of what it is called and its number. As a copy of the other
    /// it would have that one's, and the game would take one of the two for both.
    #[must_use]
    pub fn named_apart(
        &self,
        item: &str,
        like: Option<&str>,
        at: usize,
        mut fields: Vec<Turn>,
    ) -> Vec<Turn> {
        let schema = &self.annals.schema;
        let (word, number) = item.split_once(' ').unwrap_or((item, ""));
        let kind = schema.kind_said(word);
        let own = kind.and_then(|k| schema.meaning.kind(k)?.own_name.as_deref());
        let (Some(kind), Some(own)) = (kind, own) else {
            return fields;
        };
        if fields.iter().any(|t| t.field == own) {
            return fields;
        }
        let called = schema.names_by(kind);
        let said = fields.iter().find(|t| Some(t.field.as_str()) == called);
        let said = said.and_then(|t| t.now.as_ref()?.as_str().map(str::to_owned));
        let title = said.or_else(|| {
            let (like, name) = (self.item(like?)?, self.find_name(called?)?);
            // As the copy is made: as the other stands there, or stood last.
            let mut months = (0..=at).rev().map(|k| self.state(like, k));
            let value = months.find(|s| s.present)?.get(name)?.value;
            self.value(value).str().map(str::to_owned)
        });
        let plain = |text: &str| -> String {
            let all = text.chars().filter(char::is_ascii_alphanumeric);
            all.map(|c| c.to_ascii_lowercase()).collect()
        };
        let title = title.map(|t| plain(&t)).filter(|t| !t.is_empty());
        let title = title.unwrap_or_else(|| plain(word));
        fields.push(Turn {
            field: own.to_owned(),
            now: Some(format!("{title}-{}", plain(number)).into()),
            ..Turn::default()
        });
        fields
    }

    /// Whether two values, or none, are alike.
    pub(crate) fn alike(&self, a: Option<ValueId>, b: Option<ValueId>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => self.same(a, b),
            (a, b) => a == b,
        }
    }

    /// `item` at layer `at` as an edit there finds it, where people write in `hand` too.
    fn find_at(&self, item: ItemId, at: usize, hand: Option<u16>) -> Found {
        let layer = layer_place(at);
        let mut rows = Vec::new();
        self.rows_into(item, &mut rows);
        let mine = |r: &Row| {
            r.layer == layer
                // The base's known world is a pack of files like any other; a checkpoint's isn't.
                && (r.does != Does::Snapshot || at == 0)
                && (hand == Some(r.pack) || self.by_hand(r.pack))
        };
        let mut says: BTreeMap<u16, Saying> = BTreeMap::new();
        for (r, id) in rows.iter().filter(|(r, _)| mine(r)) {
            self.saying(says.entry(r.pack).or_default(), r, *id);
        }
        rows.retain(|(r, _)| r.layer != layer || r.does != Does::Removes);
        let (mut now, mut stands) = (State::default(), BTreeMap::new());
        fold_rows(self, item, &rows, at, &mut now, &mut |e| match e {
            Event::Set { now, .. } if now.layer == layer => {
                stands.insert(now.name.0, now.row);
            }
            Event::Unset {
                name,
                layer: l,
                row,
                ..
            } if l == layer => {
                stands.insert(name.0, row);
            }
            _ => {}
        });
        rows.retain(|(r, _)| !mine(r));
        let mut without = State::default();
        fold_rows(self, item, &rows, at, &mut without, &mut |_| {});
        let mut words: BTreeMap<u16, BTreeMap<u16, u32>> = BTreeMap::new();
        let first = self.annals.first_row(item);
        for (r, i) in self.annals.rows_of(item).iter().zip(first..) {
            if !mine(r) {
                continue;
            }
            let of = words.entry(r.pack).or_default();
            if r.does != Does::Removes {
                rows.push((*r, RowId(i)));
                let (names, values) = self.annals.fields(r, RowId(i));
                for (n, v) in names.iter().zip(values) {
                    of.entry(*n).or_insert(*v);
                }
            }
        }
        let filed = (!words.is_empty()).then(|| {
            rows.sort_by_key(|(r, _)| (r.layer, r.does != Does::Snapshot, r.pack));
            let mut state = State::default();
            fold_rows(self, item, &rows, at, &mut state, &mut |_| {});
            state
        });
        Found {
            now,
            without,
            filed,
            words,
            stands: stands
                .into_iter()
                .map(|(n, r)| (n, self.row(r).0.pack))
                .collect(),
            says,
        }
    }

    /// What the row `r` says of its item, put with what its pack's other rows do.
    fn saying(&self, s: &mut Saying, r: &Row, id: RowId) {
        if r.does == Does::Removes {
            s.removes = true;
        } else {
            let (names, values) = self.fields(r, id);
            for (n, v) in names.iter().zip(values) {
                // Of two rows of one pack, the first stands.
                s.fields.entry(*n).or_insert(*v);
            }
            s.prov = r.prov;
        }
        if let Some(h) = self.draft.held_at(self.annals, id) {
            s.why.extend(h.why.iter().map(|(n, w)| (*n, *w)));
        }
    }

    /// The fields that name `item`, which every row of it sets, as `goal` has them.
    fn keys(
        &self,
        item: ItemId,
        goal: &BTreeMap<NameId, ValueId>,
    ) -> Result<Vec<(u16, u32)>, Refused> {
        let kind = &self.annals.schema.kinds[usize::from(self.kind_of(item))];
        kind.keys
            .iter()
            .map(|k| {
                self.name_id(k)
                    .and_then(|id| Some((id.0, goal.get(&id)?.0)))
                    .ok_or_else(|| format!("{} is missing its {k}", self.item_name(item)))
            })
            .collect()
    }

    /// The cell `item` stands in as `goal` has it, for a kind whose every row says it
    /// ([`Kind::cell`](crate::schema::Kind::cell)).
    fn cell(&self, item: ItemId, goal: &BTreeMap<NameId, ValueId>) -> Option<(u16, u32)> {
        let kind = &self.annals.schema.kinds[usize::from(self.kind_of(item))];
        let id = self.name_id(kind.cell()?)?;
        Some((id.0, goal.get(&id)?.0))
    }

    /// Which packs of layer `n` the draft makes win `item` over which others, where the world's
    /// files say nothing of the two: one it wrote in, over each that says otherwise or takes the
    /// item out.
    #[must_use]
    pub fn wins(&self, item: ItemId, n: u16) -> Vec<Win> {
        let held: Vec<&Held> = self
            .draft
            .spots_of(item)
            .filter(|s| s.layer == n)
            .filter_map(|s| self.draft.spots.get(&s).copied().flatten())
            .map(|h| &self.draft.held[h as usize])
            .filter(|h| h.row.does == Does::Edits)
            .collect();
        if held.is_empty() {
            return Vec::new();
        }
        let mut rows = Vec::new();
        self.rows_into(item, &mut rows);
        rows.retain(|(r, _)| r.layer == n && r.does != Does::Snapshot);
        let said = self.annals.overrides(n, self.item_name(item));
        let named = named(self, item, &rows);
        let name = |p: u16| self.pack(p).name.as_str();
        let mut out = BTreeSet::new();
        for h in held {
            let pack = h.row.pack;
            for (r, id) in rows.iter().filter(|(r, _)| r.pack != pack) {
                let clash = r.does == Does::Removes || {
                    let (names, values) = self.fields(r, *id);
                    names.iter().zip(values).any(|(n, v)| {
                        let mine = h.names.binary_search(n);
                        h.why.contains_key(n) && mine.is_ok_and(|i| h.values[i] != *v)
                    })
                };
                let of = |a, b| covers(&said, name(a), name(b), &named).is_some();
                if clash && !of(pack, r.pack) && !of(r.pack, pack) {
                    out.insert(Win {
                        pack,
                        over: r.pack,
                        all: name(pack).ends_with(EDITS),
                    });
                }
            }
        }
        out.into_iter().collect()
    }

    /// The overrides the draft adds for `item` at layer `n`.
    pub(crate) fn overrides_added(&self, item: &str, n: u16) -> Vec<Override> {
        let Some(id) = self.item(item) else {
            return Vec::new();
        };
        self.wins(id, n)
            .into_iter()
            .map(|w| Override {
                pack: self.pack(w.pack).name.clone(),
                over: self.pack(w.over).name.clone(),
                items: (!w.all).then(|| vec![Scope::Item(item.to_owned())]),
                at: nowhere(),
            })
            .collect()
    }
}
