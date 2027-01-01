//! A change being made to a world: rows of its layers set, changed and taken away, over the annals
//! they were read from. Nothing is written until the change is; the world with the change in is
//! read ([`View`]) as the world without it is.
//!
//! What rows an edit makes is worked out in [`crate::edit`].
//!
//! **A row is replaced, never changed.** Each edit makes a new row and points the draft at it, so
//! a step is undone by pointing back, whatever it did and however many items it did it to.
//!
//! **A change says why once.** Each field an edit sets points at a [`Reason`], and a reason covers
//! as many rows as it is the reason of; rewording it rewords them all. Written, a row says where
//! it came from as before, and of the fields the draft sets, the reason.
//!
//! **Where a checkpoint disagrees, the draft can answer** ([`Draft::answer`]): whether the known
//! world stands from there on, or the change does.

use std::collections::{BTreeMap, BTreeSet};

use dereth_pack::conflict::Override;
use dereth_pack::error::Loc;
use dereth_pack::lineage::Take;
use dereth_pack::records::RowKinds;
use rayon::prelude::*;

use crate::brought::{Brought, Place, Says};
use crate::compile::{Does, NONE};
use crate::intern::{small, Interned};
use crate::run::{By, Event, Read, Settles, State};
use crate::store::{
    layer_place, nowhere, with_key, Annals, ItemId, NameId, Pack, Row, RowId, ValueId,
};
use crate::value::{encode, Val};

/// One place a row can be: an item in a pack of a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Spot {
    pub item: ItemId,
    pub layer: u16,
    pub pack: u16,
}

/// Something a checkpoint asks: which side stands where its known world and the folded one disagree
/// on a field of an item, or (`field: None`) on having it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Question {
    // First, so all that is asked of one item is side by side.
    pub item: ItemId,
    pub layer: u16,
    pub field: Option<NameId>,
}

/// Why something was changed, said once for all it is the reason of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reason {
    pub text: String,
    pub how: How,
    /// Pages that say so.
    pub links: Vec<String>,
}

/// How a person knows what a reason says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum How {
    /// They haven't said.
    #[default]
    Unsaid,
    /// A page or a record says so.
    Documented,
    Measured,
    Remembered,
    /// Their best guess.
    Estimate,
}

impl How {
    pub const ALL: [Self; 5] = [
        Self::Unsaid,
        Self::Documented,
        Self::Measured,
        Self::Remembered,
        Self::Estimate,
    ];

    /// How a file writes it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Unsaid => "",
            Self::Documented => "documented",
            Self::Measured => "measured",
            Self::Remembered => "remembered",
            Self::Estimate => "estimate",
        }
    }

    /// As a file writes it.
    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|h| h.word() == word)
    }
}

/// A reason, by its place in the draft; the first is the whole change's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Why(pub(crate) u16);

/// The name a row's own reason is kept under: why it is there, or takes its item away.
pub(crate) const ROW: u16 = u16::MAX;

/// A row the draft holds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Held {
    pub row: Row,
    /// Its fields, in the order of their names' places; [`NONE`] for one it unsets.
    pub names: Vec<u16>,
    pub values: Vec<u32>,
    /// Why the draft set each field that it did ([`ROW`]: the row).
    pub why: BTreeMap<u16, Why>,
}

/// One thing the person did, as undo takes it back: what stood at each place before it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Step {
    said: String,
    /// How many rows the draft held before it.
    from: usize,
    /// `None`: the files' own row stood there.
    rows: BTreeMap<Spot, Option<Option<u32>>>,
    answers: BTreeMap<Question, Option<Answer>>,
    brought: BTreeMap<Place, Option<Brought>>,
}

/// What a draft answers a checkpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Answer {
    take: Take,
    /// Whether the person said it, rather than the draft for them.
    given: bool,
}

/// Rows changed over a world's.
#[derive(Clone, Debug, Default)]
pub struct Draft {
    /// Who makes the change. Its rows say so where their pack names no author of its own.
    pub by: String,
    /// So many of the first reasons are what whoever `by` names did; `None`, all are.
    pub(crate) theirs: Option<u32>,
    reasons: Vec<Reason>,
    /// Items, names and values the annals don't have, their places after the annals'.
    items: Interned,
    names: Interned,
    values: Interned,
    pub(crate) held: Vec<Held>,
    /// What stands at each spot the draft changes: a row of `held`, or (`None`) nothing.
    pub(crate) spots: BTreeMap<Spot, Option<u32>>,
    answers: BTreeMap<Question, Answer>,
    /// Packs the draft adds, their places after the annals'.
    packs: Vec<Pack>,
    /// The files it changes that packs bring besides their rows.
    pub(crate) brought: BTreeMap<Place, Brought>,
    done: Vec<Step>,
    undone: Vec<Step>,
    open: Option<Step>,
}

/// Why an edit can't be made, as a sentence.
pub type Refused = String;

/// Where an edit is written when no row says the field yet, and why it is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hand {
    /// The pack, by its place; `None` for the one people write such rows in.
    pub pack: Option<u16>,
    pub why: Why,
}

/// The world with a draft in.
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    pub annals: &'a Annals,
    pub draft: &'a Draft,
}

impl Read for View<'_> {
    fn annals(&self) -> &Annals {
        self.annals
    }

    fn find_item(&self, kind: u8, name: &str) -> Option<ItemId> {
        self.annals.item_of(kind, name).or_else(|| {
            let i = with_key(kind, name, |b| self.draft.items.find(b))?;
            Some(ItemId(small(self.annals.items.len()) + i))
        })
    }

    fn find_name(&self, name: &str) -> Option<NameId> {
        self.name_id(name)
    }

    fn rows_into(&self, item: ItemId, out: &mut Vec<(Row, RowId)>) {
        let from = Spot {
            item,
            layer: 0,
            pack: 0,
        };
        let to = Spot {
            item,
            layer: u16::MAX,
            pack: u16::MAX,
        };
        let mut changed = self.draft.spots.range(from..=to).peekable();
        if changed.peek().is_none() {
            return self.annals.rows_into(item, out);
        }
        let changed: Vec<(&Spot, &Option<u32>)> = changed.collect();
        let first = small(self.annals.rows.len());
        let theirs = self.annals.first_row(item);
        out.extend(
            self.annals
                .rows_of(item)
                .iter()
                .zip(theirs..)
                .filter(|(r, _)| {
                    !changed
                        .iter()
                        .any(|(s, _)| s.layer == r.layer && s.pack == r.pack)
                })
                .map(|(r, i)| (*r, RowId(i))),
        );
        out.extend(changed.iter().filter_map(|(_, h)| {
            let h = (**h)?;
            Some((self.draft.held[h as usize].row, RowId(first + h)))
        }));
        // By layer, a known world before the layer's own rows, and those as their packs load.
        out.sort_by_key(|(r, _)| (r.layer, r.does != Does::Snapshot, r.pack));
    }

    fn fields(&self, row: &Row, id: RowId) -> (&[u16], &[u32]) {
        match self.draft.held_at(self.annals, id) {
            Some(h) => (&h.names, &h.values),
            None => self.annals.fields(row, id),
        }
    }

    fn value(&self, v: ValueId) -> Val<'_> {
        match v.0.checked_sub(small(self.annals.values.len())) {
            Some(i) => Val::read(self.draft.values.get(i)),
            None => self.annals.value(v),
        }
    }

    fn names(&self) -> usize {
        self.annals.names.len() + self.draft.names.len()
    }

    fn name(&self, n: NameId) -> &str {
        match usize::from(n.0).checked_sub(self.annals.names.len()) {
            Some(i) => self.draft.names.text(small(i)),
            None => self.annals.name(n),
        }
    }

    fn knows(&self, item: ItemId) -> bool {
        (item.0 as usize) < self.annals.items.len() + self.draft.items.len()
    }

    fn item_name(&self, item: ItemId) -> &str {
        match item.0.checked_sub(small(self.annals.items.len())) {
            Some(i) => std::str::from_utf8(&self.draft.items.get(i)[1..]).unwrap_or_default(),
            None => self.annals.item_name(item),
        }
    }

    fn kind_of(&self, item: ItemId) -> u8 {
        match item.0.checked_sub(small(self.annals.items.len())) {
            Some(i) => self.draft.items.get(i)[0],
            None => self.annals.kind_of(item),
        }
    }

    fn row(&self, id: RowId) -> (Row, &str) {
        match self.draft.held_at(self.annals, id) {
            Some(h) => (h.row, &self.pack(h.row.pack).name),
            None => self.annals.row(id),
        }
    }

    fn place_of(&self, id: RowId) -> Loc {
        match self.draft.held_at(self.annals, id) {
            Some(_) => nowhere(),
            None => self.annals.place_of(id),
        }
    }

    fn overrides(&self, n: u16, item: &str) -> Vec<Override> {
        let mut out = self.annals.overrides(n, item);
        out.extend(self.overrides_added(item, n));
        out
    }

    fn settles(
        &self,
        n: u16,
        item: ItemId,
        field: Option<NameId>,
        causes: &[RowId],
    ) -> Option<Settles> {
        let answer = |field| {
            let q = Question {
                layer: n,
                item,
                field,
            };
            self.draft.answers.get(&q)
        };
        let causes: Vec<(u16, u16)> = causes
            .iter()
            .map(|r| {
                let row = self.row(*r).0;
                (row.layer, row.pack)
            })
            .collect();
        let named: Vec<(u16, &str)> = causes
            .iter()
            .map(|(l, p)| (*l, self.pack(*p).name.as_str()))
            .collect();
        let acks = &self.annals.layers[usize::from(n)].acks;
        let filed = acks
            .of(self.item_name(item), field.map(|f| self.name(f)), &named)
            .map(|a| Settles {
                take: acks.all[a].take,
                by: By::Ack(a),
            });
        let gives = || {
            let mut packs = causes.iter().map(|c| c.1);
            packs.find(|p| self.gives_way(*p)).map(|p| Settles {
                take: Take::Snapshot,
                by: By::Pack(p),
            })
        };
        let settled = filed.or_else(gives);
        match answer(field).or_else(|| answer(None)) {
            Some(a)
                if !settled.is_some_and(|s| matches!(s.by, By::Pack(_)) && s.take == a.take) =>
            {
                Some(Settles {
                    take: a.take,
                    by: By::Answer,
                })
            }
            _ => settled,
        }
    }
}

impl View<'_> {
    /// The pack at the place `pack`: the world's, or one the draft adds.
    #[must_use]
    pub fn pack(&self, pack: u16) -> &Pack {
        let i = usize::from(pack);
        match i.checked_sub(self.annals.packs.len()) {
            Some(i) => &self.draft.packs[i],
            None => &self.annals.packs[i],
        }
    }

    /// Whether what `pack` says gives way to a checkpoint's known world where nothing says
    /// otherwise, all of it by one line of the checkpoint's ([`View::files`]): a pack that holds
    /// nothing but what people changed does.
    pub(crate) fn gives_way(&self, pack: u16) -> bool {
        self.annals.apart && self.by_hand(pack)
    }
}

impl Draft {
    pub(crate) fn held_at(&self, annals: &Annals, id: RowId) -> Option<&Held> {
        let i = id.0.checked_sub(small(annals.rows.len()))?;
        self.held.get(i as usize)
    }

    /// Whether the draft changes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.spots.is_empty() && self.answers.is_empty() && self.brought.is_empty()
    }

    /// Every spot the draft changes, in order.
    pub fn spots(&self) -> impl Iterator<Item = Spot> + '_ {
        self.spots.keys().copied()
    }

    /// The spots of `item` the draft changes, by layer.
    pub fn spots_of(&self, item: ItemId) -> impl Iterator<Item = Spot> + '_ {
        let from = Spot {
            item,
            layer: 0,
            pack: 0,
        };
        let to = Spot {
            layer: u16::MAX,
            pack: u16::MAX,
            ..from
        };
        self.spots.range(from..=to).map(|(s, _)| *s)
    }

    /// The items the draft changes a row of or answers a checkpoint about, each once.
    #[must_use]
    pub fn items(&self) -> Vec<ItemId> {
        let rows = self.spots.keys().map(|s| s.item);
        let mut out: Vec<ItemId> = rows.chain(self.answers.keys().map(|q| q.item)).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The items the draft names that no layer of the world has ever had.
    pub fn made<'a>(&'a self, annals: &'a Annals) -> impl Iterator<Item = ItemId> + 'a {
        let first = small(annals.items.len());
        (0..small(self.items.len())).map(move |i| ItemId(first + i))
    }

    /// What the draft has at `spot`, as a row of its pack's file (`Ok(None)`: no row); `Err` when
    /// the draft leaves the files' row there.
    ///
    /// # Errors
    /// The draft doesn't change the spot.
    #[allow(clippy::result_unit_err)] // there is nothing to say: the files say it
    pub fn at(&self, view: &View<'_>, spot: Spot) -> Result<Option<Written>, ()> {
        let Some(h) = self.spots.get(&spot) else {
            return Err(());
        };
        Ok(h.map(|h| {
            let h = &self.held[h as usize];
            let mut out = Written {
                removes: h.row.does == Does::Removes,
                prov: self.prov_of(view, spot, h),
                ..Written::default()
            };
            for (n, v) in h.names.iter().zip(&h.values) {
                let name = view.name(NameId(*n)).to_owned();
                if *v == NONE {
                    out.unset.push(name);
                } else {
                    out.set.insert(name, view.value(ValueId(*v)).to_toml());
                }
            }
            out
        }))
    }

    /// Why the draft set the field `name` of `item` at layer `at`, when it did; or (`None`) why its
    /// row is there, or takes the item away.
    #[must_use]
    pub fn why(&self, item: ItemId, at: usize, name: Option<NameId>) -> Option<Why> {
        let layer = layer_place(at);
        self.spots_of(item)
            .filter(|s| s.layer == layer)
            .filter_map(|s| self.spots.get(&s).copied().flatten())
            .find_map(|h| {
                self.held[h as usize]
                    .why
                    .get(&name.map_or(ROW, |n| n.0))
                    .copied()
            })
    }

    /// Why the draft says something of `item` at layer `at`, whatever it is.
    pub(crate) fn why_any(&self, item: ItemId, at: usize) -> Option<Why> {
        let layer = layer_place(at);
        self.spots_of(item)
            .filter(|s| s.layer == layer)
            .filter_map(|s| self.spots.get(&s).copied().flatten())
            .find_map(|h| self.held[h as usize].why.values().max().copied())
    }

    // ---- reasons -------------------------------------------------------------------------------

    /// The reasons given, by their places: the first is the whole change's own.
    #[must_use]
    pub fn reasons(&self) -> &[Reason] {
        &self.reasons
    }

    /// The reason at `why`; one that says nothing when none is given yet.
    #[must_use]
    pub fn reason(&self, why: Why) -> Reason {
        self.reasons
            .get(usize::from(why.0))
            .cloned()
            .unwrap_or_default()
    }

    /// Make the reason at `why` `reason`: of everything it is the reason of already.
    pub fn say(&mut self, why: Why, reason: Reason) {
        let i = usize::from(why.0);
        if self.reasons.len() <= i {
            self.reasons.resize(i + 1, Reason::default());
        }
        self.reasons[i] = reason;
    }

    /// A reason of its own for something the change does; one that says the same is the same.
    pub fn because(&mut self, reason: Reason) -> Why {
        if self.reasons.is_empty() {
            self.reasons.push(Reason::default());
        }
        let i = self
            .reasons
            .iter()
            .position(|r| *r == reason)
            .unwrap_or_else(|| {
                self.reasons.push(reason);
                self.reasons.len() - 1
            });
        Why(u16::try_from(i).unwrap_or(0))
    }

    /// Give everything the draft does to `items` the reason `why`.
    pub fn explain(&mut self, items: &BTreeSet<ItemId>, why: Why) {
        for (_, h) in self.spots.iter().filter(|(s, _)| items.contains(&s.item)) {
            if let Some(h) = h {
                self.held[*h as usize]
                    .why
                    .values_mut()
                    .for_each(|w| *w = why);
            }
        }
    }

    /// Where a reason says a row or a field in `pack` comes from, as rows write it: by the world's
    /// own author, when the pack names one, else by the person.
    fn said(&self, why: Why, pack: &Pack) -> toml::Table {
        let mut r = self.reason(why);
        if r == Reason::default() {
            // What gives no reason of its own has the whole change's.
            r = self.reason(Why(0));
        }
        let mut out = toml::Table::new();
        out.insert("from".into(), "authored".into());
        let theirs = self.theirs.is_none_or(|n| u32::from(why.0) <= n);
        let by = if theirs { self.by.as_str() } else { "" };
        let by = pack.author().unwrap_or(by);
        if !by.is_empty() {
            out.insert("by".into(), by.into());
        }
        let mut note = r.text.trim().to_owned();
        if !r.how.word().is_empty() {
            note = format!("{}: {note}", r.how.word());
        }
        for l in &r.links {
            if !note.is_empty() && !note.ends_with(' ') {
                note.push(' ');
            }
            note.push_str(l);
        }
        if !note.trim().is_empty() {
            out.insert("note".into(), note.trim().into());
        }
        out
    }

    /// Where the row `h` at `spot` comes from: where the files' row did, but of the fields the draft
    /// sets the reason; all of a row that is the draft's own.
    fn prov_of(&self, view: &View<'_>, spot: Spot, h: &Held) -> Option<toml::Value> {
        if h.why.is_empty() {
            return (h.row.prov != NONE).then(|| view.value(ValueId(h.row.prov)).to_toml());
        }
        let theirs = view
            .annals
            .rows_of(spot.item)
            .iter()
            .any(|r| r.layer == spot.layer && r.pack == spot.pack && r.does != Does::Removes);
        let pack = view.pack(spot.pack);
        let ours = |n: &u16| h.why.contains_key(n);
        let row = if theirs && !h.names.iter().all(ours) {
            // The row stays what it was, and says of its fields which aren't.
            if h.row.prov == NONE {
                pack.source().cloned()
            } else {
                view.value(ValueId(h.row.prov))
                    .to_toml()
                    .as_table()
                    .cloned()
            }
        } else {
            let mut count: BTreeMap<Why, usize> = BTreeMap::new();
            for w in h.why.values() {
                *count.entry(*w).or_default() += 1;
            }
            let most = count
                .iter()
                .max_by_key(|(w, n)| (**n, std::cmp::Reverse(**w)));
            Some(self.said(most.map_or(Why(0), |m| *m.0), pack))
        };
        let mut row = row.unwrap_or_else(|| self.said(Why(0), pack));
        let mut fields = match row.remove("fields") {
            Some(toml::Value::Table(t)) => t,
            _ => toml::Table::new(),
        };
        let mut plain = row.clone();
        plain.remove("fields");
        for (n, w) in h.why.iter().filter(|(n, _)| **n != ROW) {
            let name = view.name(NameId(*n)).to_owned();
            let said = self.said(*w, pack);
            if said == plain {
                fields.remove(&name);
            } else {
                fields.insert(name, toml::Value::Table(said));
            }
        }
        // Of a field the row has no more, there is nothing to say.
        let has: BTreeSet<&str> = h.names.iter().map(|n| view.name(NameId(*n))).collect();
        fields.retain(|n, _| has.contains::<str>(n));
        if !fields.is_empty() {
            row.insert("fields".into(), toml::Value::Table(fields));
        }
        Some(toml::Value::Table(row))
    }

    // ---- names ---------------------------------------------------------------------------------

    /// The place of the field name `name`, new if need be.
    ///
    /// # Errors
    /// More names than the annals can hold.
    pub fn name(&mut self, annals: &Annals, name: &str) -> Result<NameId, Refused> {
        let n = match annals.names.find(name.as_bytes()) {
            Some(n) => n as usize,
            None => annals.names.len() + self.names.intern(name.as_bytes()) as usize,
        };
        u16::try_from(n)
            .ok()
            .filter(|n| *n != ROW)
            .map(NameId)
            .ok_or_else(|| "the world has too many field names".to_owned())
    }

    /// The place of `value`, new if need be.
    pub fn value(&mut self, annals: &Annals, value: &toml::Value) -> ValueId {
        let mut b = Vec::new();
        encode(value, &mut b);
        self.value_kept(annals, &b)
    }

    /// The place of the value kept as `b` ([`encode`]), new if need be.
    pub fn value_kept(&mut self, annals: &Annals, b: &[u8]) -> ValueId {
        ValueId(match annals.values.find(b) {
            Some(v) => v,
            None => small(annals.values.len()) + self.values.intern(b),
        })
    }

    /// The item called `name`, in any form, made if no layer has it.
    ///
    /// # Errors
    /// Text that names no item.
    pub fn item(&mut self, annals: &Annals, name: &str) -> Result<ItemId, Refused> {
        let name = annals.schema.removal(name)?;
        if let Some(i) = annals.item(&name) {
            return Ok(i);
        }
        let kind = crate::compile::kind_of(&annals.schema, &name)
            .ok_or_else(|| format!("{name:?} isn't a valid item name"))?;
        let mut b = vec![kind];
        b.extend(name.as_bytes());
        Ok(ItemId(small(annals.items.len()) + self.items.intern(&b)))
    }

    /// A pack for the layer `layer`, added after its own; its place.
    ///
    /// # Errors
    /// A pack of that name there already, or too many.
    pub fn add_pack(&mut self, annals: &Annals, pack: Pack) -> Result<u16, Refused> {
        // A pack's name is its own across the world.
        if annals
            .packs
            .iter()
            .chain(&self.packs)
            .any(|p| p.name == pack.name)
        {
            return Err(format!("the world already has a pack called {}", pack.name));
        }
        self.packs.push(pack);
        u16::try_from(annals.packs.len() + self.packs.len() - 1)
            .map_err(|_| "the world has too many packs".to_owned())
    }

    /// The packs the draft adds, each with its place.
    pub fn packs<'a>(&'a self, annals: &'a Annals) -> impl Iterator<Item = (u16, &'a Pack)> + 'a {
        let first = annals.packs.len();
        self.packs
            .iter()
            .enumerate()
            .filter_map(move |(i, p)| Some((u16::try_from(first + i).ok()?, p)))
    }

    // ---- steps ---------------------------------------------------------------------------------

    /// Everything until [`Draft::end`] is one step, called `said`.
    pub fn begin(&mut self, said: &str) {
        self.end();
        self.open = Some(Step {
            said: said.to_owned(),
            from: self.held.len(),
            ..Step::default()
        });
    }

    /// The step begun is done: undo takes back all of it at once.
    pub fn end(&mut self) {
        if let Some(s) = self.open.take() {
            let moved = s
                .rows
                .iter()
                .any(|(k, was)| self.spots.get(k) != was.as_ref())
                || s.answers
                    .iter()
                    .any(|(k, was)| self.answers.get(k) != was.as_ref())
                || s.brought
                    .iter()
                    .any(|(k, was)| self.brought.get(k) != was.as_ref());
            if moved {
                self.done.push(s);
                self.undone.clear();
            }
        }
    }

    /// The step begun is taken back, as if it had never been.
    pub fn abandon(&mut self) {
        if let Some(s) = self.open.take() {
            let from = s.from;
            self.turn(s);
            self.held.truncate(from);
        }
    }

    /// `edit` as one step called `said`, or as part of the one that is open; nothing of it stands
    /// when it is refused.
    ///
    /// # Errors
    /// As `edit`.
    pub fn step<T>(
        &mut self,
        said: &str,
        edit: impl FnOnce(&mut Self) -> Result<T, Refused>,
    ) -> Result<T, Refused> {
        if self.open.is_some() {
            return edit(self);
        }
        self.begin(said);
        let out = edit(self);
        if out.is_ok() {
            self.end();
        } else {
            self.abandon();
        }
        out
    }

    /// What stood at each place of `s` put back; the step that puts it back again.
    fn turn(&mut self, s: Step) -> Step {
        let mut back = Step {
            said: s.said,
            from: s.from,
            ..Step::default()
        };
        for (spot, was) in s.rows {
            let now = match was {
                Some(h) => self.spots.insert(spot, h),
                None => self.spots.remove(&spot),
            };
            back.rows.insert(spot, now);
        }
        for (q, was) in s.answers {
            let now = match was {
                Some(t) => self.answers.insert(q, t),
                None => self.answers.remove(&q),
            };
            back.answers.insert(q, now);
        }
        for (place, was) in s.brought {
            let now = match was {
                Some(b) => self.brought.insert(place.clone(), b),
                None => self.brought.remove(&place),
            };
            back.brought.insert(place, now);
        }
        back
    }

    /// Take back the last step; what it was called and the items it had changed.
    pub fn undo(&mut self) -> Option<(String, Vec<ItemId>)> {
        self.end();
        let s = self.done.pop()?;
        let back = self.turn(s);
        let out = (back.said.clone(), items_of(&back));
        self.undone.push(back);
        Some(out)
    }

    /// Do again the last step taken back; what it was called and the items it changes.
    pub fn redo(&mut self) -> Option<(String, Vec<ItemId>)> {
        self.end();
        let s = self.undone.pop()?;
        let back = self.turn(s);
        let out = (back.said.clone(), items_of(&back));
        self.done.push(back);
        Some(out)
    }

    /// A draft that changes nothing and still knows each item, name and value this one made, by
    /// the same place: what the world is without the changes, asked of a thing they made, is that
    /// it has no such thing.
    #[must_use]
    pub(crate) fn emptied(&self) -> Self {
        Self {
            by: self.by.clone(),
            items: self.items.clone(),
            names: self.names.clone(),
            values: self.values.clone(),
            ..Self::default()
        }
    }

    /// What undo would take back, and what redo would do again.
    #[must_use]
    pub fn next(&self) -> (Option<&str>, Option<&str>) {
        (
            self.done.last().map(|s| s.said.as_str()),
            self.undone.last().map(|s| s.said.as_str()),
        )
    }

    /// How many bytes what it says takes that the world didn't say.
    pub(crate) fn size(&self) -> usize {
        let says = self.brought.values().filter_map(|b| b.says.as_ref());
        let texts = says.map(|s| match s {
            Says::Text(t) | Says::Bytes(t) => t.len(),
        });
        self.items.size() + self.names.size() + self.values.size() + texts.sum::<usize>()
    }

    /// Every step done, the first first.
    pub fn steps(&self) -> impl Iterator<Item = &str> + '_ {
        self.done.iter().map(|s| s.said.as_str())
    }

    /// The items step `n` changed ([`Draft::steps`]).
    #[must_use]
    pub fn items_of_step(&self, n: usize) -> Vec<ItemId> {
        self.done.get(n).map(items_of).unwrap_or_default()
    }

    /// The last step that did something to `item` at layer `at`: took a row of it away there, say,
    /// or answered for it. Without a layer, at any.
    pub(crate) fn last_step_on(&self, item: ItemId, at: Option<usize>) -> Option<usize> {
        let (from, to) = at.map_or((0, u16::MAX), |at| (layer_place(at), layer_place(at)));
        let spot = |layer, pack| Spot { item, layer, pack };
        let question = |layer, field| Question { item, layer, field };
        let last = Some(NameId(u16::MAX));
        self.done.iter().rposition(|s| {
            let mut rows = s.rows.range(spot(from, 0)..=spot(to, u16::MAX));
            let mut answers = s.answers.range(question(from, None)..=question(to, last));
            rows.next().is_some() || answers.next().is_some()
        })
    }

    /// What was taken back just now can't be done again, and leaves nothing behind: a hand that
    /// moves a thing for a minute does and takes back thousands of steps.
    pub(crate) fn forget_undone(&mut self) {
        let from = self.undone.drain(..).map(|s| s.from).min();
        if let Some(from) = from.filter(|_| self.open.is_none()) {
            self.held.truncate(from);
        }
    }

    /// What the open step does ends before layer `to`: from there on all it touched is as it was
    /// before the step.
    ///
    /// # Errors
    /// As [`Draft::set_ids`].
    pub(crate) fn end_before(
        &mut self,
        annals: &Annals,
        to: usize,
        hand: Hand,
    ) -> Result<(), Refused> {
        let Some(open) = self.open.take() else {
            return Ok(());
        };
        let items = items_of(&open);
        let layer = layer_place(to);
        let rows: Vec<_> = open
            .rows
            .iter()
            .filter(|(s, _)| s.layer >= layer)
            .map(|(s, was)| (*s, *was))
            .collect();
        let answers: Vec<_> = open
            .answers
            .iter()
            .filter(|(q, _)| q.layer >= layer)
            .map(|(q, was)| (*q, *was))
            .collect();
        // How each stood before the step.
        let back = self.turn(open);
        let was: Vec<State> = items
            .iter()
            .map(|i| {
                View {
                    annals,
                    draft: self,
                }
                .state(*i, to)
            })
            .collect();
        self.open = Some(self.turn(back));
        for (spot, was) in rows {
            match was {
                Some(h) => self.spots.insert(spot, h),
                None => self.spots.remove(&spot),
            };
        }
        for (q, was) in answers {
            self.put_answer(q, was);
        }
        for (item, was) in items.into_iter().zip(was) {
            // What the edit makes a checkpoint ask is settled before its rows are looked at.
            self.ask(annals, item);
            let view = View {
                annals,
                draft: self,
            };
            let now = view.state(item, to);
            if was.present {
                let reads = |s: &State, n| s.get(n).map(|f| f.value);
                let whole = was.fields.iter().map(|f| (f.name, Some(f.value)));
                let new = now.fields.iter().filter(|f| was.get(f.name).is_none());
                let want: Vec<_> = whole
                    .chain(new.map(|f| (f.name, None)))
                    .filter(|(n, v)| match (reads(&now, *n), v) {
                        (Some(a), Some(b)) => !view.same(a, *b),
                        (a, b) => a != *b,
                    })
                    .collect();
                if !want.is_empty() || !now.present {
                    let hand = Hand { pack: None, ..hand };
                    self.set_ids(annals, item, to, &want, hand)?;
                }
            } else if now.present {
                self.remove(annals, item, to, hand)?;
            }
        }
        Ok(())
    }

    /// Make `spot` hold `row`: a row, nothing, or (`None`) what the files have there. A step is
    /// open.
    pub(crate) fn put(&mut self, spot: Spot, row: Option<Option<Held>>) {
        let row = row.map(|h| {
            h.map(|h| {
                self.held.push(h);
                small(self.held.len() - 1)
            })
        });
        self.point(spot, row);
    }

    /// [`Draft::put`], of a row the draft holds already.
    pub(crate) fn point(&mut self, spot: Spot, row: Option<Option<u32>>) {
        let was = match row {
            None => self.spots.remove(&spot),
            Some(h) => self.spots.insert(spot, h),
        };
        if let Some(s) = &mut self.open {
            s.rows.entry(spot).or_insert(was);
        }
    }

    // ---- what packs bring ----------------------------------------------------------------------

    /// The files the draft changes that packs bring besides their rows, and what it makes of each.
    pub fn brought(&self) -> impl Iterator<Item = (&Place, &Brought)> + '_ {
        self.brought.iter()
    }

    /// Makes the file at `place` what `now` is. A step is open.
    pub(crate) fn bring_file(&mut self, place: Place, now: Brought) {
        let was = self.brought.insert(place.clone(), now);
        if let Some(s) = &mut self.open {
            s.brought.entry(place).or_insert(was);
        }
    }

    // ---- many things at once -------------------------------------------------------------------

    /// `edit` done to each of `all`, each of them of another thing (`of`): many at once, and as if
    /// one after the other. A step is open.
    ///
    /// # Errors
    /// As `edit`; then some may be done, and the step is to be abandoned.
    pub(crate) fn each<T: Sync>(
        &mut self,
        annals: &Annals,
        all: &[T],
        of: impl Fn(&T) -> ItemId + Sync,
        edit: impl Fn(&mut Self, &T) -> Result<(), Refused> + Sync,
    ) -> Result<(), Refused> {
        /// How many one thread does at a time: the same on any machine.
        const RUN: usize = 256;
        if all.len() < RUN / 4 {
            return all.iter().try_for_each(|t| edit(self, t));
        }
        let parts: Vec<Self> = all
            .par_chunks(RUN)
            .map(|run| {
                let mut part = self.part(run.iter().map(&of));
                run.iter().try_for_each(|t| edit(&mut part, t))?;
                Ok(part)
            })
            .collect::<Result<_, Refused>>()?;
        let held = [self.items.len(), self.names.len(), self.values.len()];
        let packs = self.packs.len();
        for p in parts {
            self.join(annals, p, held, packs)?;
        }
        Ok(())
    }

    /// A draft of what this one says of `items` alone, with a step open.
    fn part(&self, items: impl Iterator<Item = ItemId>) -> Self {
        let mut out = Self {
            items: self.items.clone(),
            names: self.names.clone(),
            values: self.values.clone(),
            packs: self.packs.clone(),
            open: Some(Step::default()),
            ..Self::default()
        };
        for item in items {
            for spot in self.spots_of(item) {
                let h = self.spots[&spot].map(|h| {
                    out.held.push(self.held[h as usize].clone());
                    small(out.held.len() - 1)
                });
                out.spots.insert(spot, h);
            }
            out.answers.extend(self.answers_of(item));
        }
        out
    }

    /// What the step open in `part` ([`Draft::part`]) did, done here. `held`: how many items, names
    /// and values of the draft's own both began with, and `packs`.
    fn join(
        &mut self,
        annals: &Annals,
        part: Self,
        held: [usize; 3],
        packs: usize,
    ) -> Result<(), Refused> {
        let [items, names, values] = held;
        let items = self.items.absorb_after(&part.items, items);
        let names = self.names.absorb_after(&part.names, names);
        let values = self.values.absorb_after(&part.values, values);
        let mine = |to: &[u32], first: usize, i: u32| match i.checked_sub(small(first)) {
            Some(n) if i != NONE => small(first) + to[n as usize],
            _ => i,
        };
        let item = |i: ItemId| ItemId(mine(&items, annals.items.len(), i.0));
        let name = |n: u16| -> Result<u16, Refused> {
            if n == ROW {
                return Ok(n);
            }
            u16::try_from(mine(&names, annals.names.len(), n.into()))
                .ok()
                .filter(|n| *n != ROW)
                .ok_or_else(|| "the world has too many field names".to_owned())
        };
        let value = |v: u32| mine(&values, annals.values.len(), v);
        // A layer the part had to add a pack to has one here by now, or gets one.
        let mut to: Vec<u16> = Vec::new();
        for p in &part.packs[packs..] {
            let here = self.packs(annals).find(|(_, q)| q.layer == p.layer);
            to.push(match here.map(|q| q.0) {
                Some(n) => n,
                None => self.new_pack(annals, p.layer)?,
            });
        }
        let first = annals.packs.len() + packs;
        let pack = |p: u16| usize::from(p).checked_sub(first).map_or(p, |n| to[n]);
        let step = part.open.unwrap_or_default();
        for spot in step.rows.keys() {
            let row = match part.spots.get(spot) {
                None => None,
                Some(None) => Some(None),
                Some(Some(h)) => {
                    let h = &part.held[*h as usize];
                    let mut fields: Vec<(u16, u32)> = Vec::with_capacity(h.names.len());
                    for (n, v) in h.names.iter().zip(&h.values) {
                        fields.push((name(*n)?, value(*v)));
                    }
                    fields.sort_unstable();
                    let mut why = BTreeMap::new();
                    for (n, w) in &h.why {
                        why.insert(name(*n)?, *w);
                    }
                    Some(Some(Held {
                        row: Row {
                            pack: pack(h.row.pack),
                            prov: value(h.row.prov),
                            ..h.row
                        },
                        names: fields.iter().map(|f| f.0).collect(),
                        values: fields.iter().map(|f| f.1).collect(),
                        why,
                    }))
                }
            };
            let spot = Spot {
                item: item(spot.item),
                pack: pack(spot.pack),
                ..*spot
            };
            self.put(spot, row);
        }
        for q in step.answers.keys() {
            let answer = part.answers.get(q).copied();
            let field = q.field.map(|f| name(f.0)).transpose()?.map(NameId);
            let q = Question {
                item: item(q.item),
                field,
                ..*q
            };
            self.put_answer(q, answer);
        }
        Ok(())
    }

    // ---- answers -------------------------------------------------------------------------------

    /// What the draft answers checkpoints, in order.
    pub fn answers(&self) -> impl Iterator<Item = (Question, Take)> + '_ {
        self.answers.iter().map(|(q, a)| (*q, a.take))
    }

    /// Answer `question`: `take` is the side that stands from there on; `None`, the known world.
    /// An answer to nothing the draft makes a question isn't kept.
    pub fn answer(&mut self, annals: &Annals, question: Question, take: Option<Take>) {
        let _ = self.step("an answer", |d| {
            d.put_answer(question, take.map(|take| Answer { take, given: true }));
            d.ask(annals, question.item);
            Ok(())
        });
    }

    /// What the draft answers of `item`.
    fn answers_of(&self, item: ItemId) -> impl Iterator<Item = (Question, Answer)> + '_ {
        let from = Question {
            item,
            layer: 0,
            field: None,
        };
        let to = Question {
            item,
            layer: u16::MAX,
            field: Some(NameId(u16::MAX)),
        };
        self.answers.range(from..=to).map(|(q, a)| (*q, *a))
    }

    /// Make `answer` what the draft answers `question`, or (`None`) that it answers nothing. A step
    /// is open.
    fn put_answer(&mut self, question: Question, answer: Option<Answer>) {
        let was = match answer {
            Some(a) => self.answers.insert(question, a),
            None => self.answers.remove(&question),
        };
        if let Some(s) = &mut self.open {
            s.answers.entry(question).or_insert(was);
        }
    }

    /// Where a checkpoint's known world disagrees with `item` as the draft has it and nothing says
    /// which stands, the known world does; an answer to nothing that is asked any more goes. Where
    /// they disagree just as without the draft, what stands without it does, whichever rows say it
    /// now; and what the world leaves open without the draft stays open, or is so again. A step is
    /// open.
    pub(crate) fn ask(&mut self, annals: &Annals, item: ItemId) {
        let theirs = drifts(annals, item);
        // What was answered for the person is answered anew: what it was for may be gone.
        let mine = self.answers_of(item).filter(|(_, a)| !a.given);
        for q in mine.map(|(q, _)| q).collect::<Vec<_>>() {
            self.put_answer(q, None);
        }
        // One checkpoint's answer changes what the next finds.
        for _ in 0..=annals.checkpoints.len() {
            let view = View {
                annals,
                draft: self,
            };
            let mine = drifts(&view, item);
            let asked: Vec<(Question, Take)> = mine
                .iter()
                .filter(|(_, d)| d.settled.is_none_or(|s| s.by != By::Answer))
                .filter_map(|(q, d)| {
                    let same = theirs.get(q).filter(|t| match (t.folded, d.folded) {
                        (Some(a), Some(b)) => view.same(a, b),
                        (a, b) => a == b,
                    });
                    let now = d.settled.map(|s| s.take);
                    match same.map(|t| t.settled.map(|s| s.take)) {
                        // Left open, the folded world stands.
                        Some(was) if was != now => Some(was.unwrap_or(Take::Keep)),
                        None if now.is_none() => Some(Take::Snapshot),
                        _ => None,
                    }
                    .map(|take| (*q, take))
                })
                .collect();
            // An answer for the whole item settles what no answer of its own does.
            let used: BTreeSet<Question> = mine
                .iter()
                .filter(|(_, d)| d.settled.is_some_and(|s| s.by == By::Answer))
                .map(|(q, _)| {
                    if self.answers.contains_key(q) {
                        *q
                    } else {
                        Question { field: None, ..*q }
                    }
                })
                .collect();
            let stale: Vec<Question> = self
                .answers_of(item)
                .map(|(q, _)| q)
                .filter(|q| !used.contains(q))
                .collect();
            if asked.is_empty() && stale.is_empty() {
                return;
            }
            for q in stale {
                self.put_answer(q, None);
            }
            for (q, take) in asked {
                self.put_answer(q, Some(Answer { take, given: false }));
            }
        }
    }
}

/// Where a checkpoint's known world disagrees with an item as it is folded.
struct Drifted {
    /// What the folded item has there; that it is there, when the question is of the whole item.
    folded: Option<ValueId>,
    /// What says which side stands, when anything does.
    settled: Option<Settles>,
}

/// The questions checkpoints ask of `item`, and what answers each.
fn drifts<R: Read>(read: &R, item: ItemId) -> BTreeMap<Question, Drifted> {
    let mut out = BTreeMap::new();
    let to = read.annals().layers.len().saturating_sub(1);
    read.fold_item(item, to, &mut State::default(), &mut |e| {
        if let Event::Drift {
            layer,
            name: field,
            folded,
            settled,
            ..
        } = e
        {
            out.insert(Question { layer, item, field }, Drifted { folded, settled });
        }
    });
    out
}

fn items_of(s: &Step) -> Vec<ItemId> {
    let rows = s.rows.keys().map(|s| s.item);
    let out: BTreeSet<ItemId> = rows.chain(s.answers.keys().map(|q| q.item)).collect();
    out.into_iter().collect()
}

/// A row as its pack's file holds it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Written {
    /// It takes the item away, and says nothing else.
    pub removes: bool,
    pub set: BTreeMap<String, toml::Value>,
    pub unset: Vec<String>,
    pub prov: Option<toml::Value>,
}

impl View<'_> {
    /// The field name `name`, when a row or the draft has ever said it.
    #[must_use]
    pub fn name_id(&self, name: &str) -> Option<NameId> {
        self.annals.name_id(name).or_else(|| {
            let i = self.draft.names.find(name.as_bytes())? as usize;
            u16::try_from(self.annals.names.len() + i).ok().map(NameId)
        })
    }

    /// The place of `value`, when a row or the draft has ever said it.
    pub(crate) fn value_id(&self, value: &toml::Value) -> Option<ValueId> {
        let mut b = Vec::new();
        encode(value, &mut b);
        let own = || Some(small(self.annals.values.len()) + self.draft.values.find(&b)?);
        self.annals.values.find(&b).or_else(own).map(ValueId)
    }

    /// The item called `name`, in its one form, when a layer or the draft has ever named it.
    #[must_use]
    pub fn item(&self, name: &str) -> Option<ItemId> {
        self.find_item(crate::compile::kind_of(&self.annals.schema, name)?, name)
    }
}
