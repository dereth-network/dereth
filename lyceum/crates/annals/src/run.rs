//! One item folded through its layers, by the rules `dereth_pack::fold` folds a whole world by:
//! nothing one item's rows say changes another's, so each can be folded alone.

use dereth_pack::conflict::{covers, settle, Claim, Item, Override, Settled};
use dereth_pack::error::Loc;
use dereth_pack::lineage::Take;
use rayon::prelude::*;

use crate::compile::{Does, NONE};
use crate::store::{Annals, ItemId, NameId, Row, RowId, ValueId};
use crate::typing::but_noted;
use crate::value::Val;

/// A field as it stands: its value, and the row that set it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    pub name: NameId,
    /// The layer of `row`.
    pub layer: u16,
    pub value: ValueId,
    pub row: RowId,
}

/// Something a layer did to the item being folded.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The world has the item from here on.
    Made { layer: u16 },
    /// A field was set: to what it was already when the two values are the same.
    Set {
        was: Option<Standing>,
        now: Standing,
    },
    /// A field was unset, or (`was: None`) wasn't there to unset.
    Unset {
        name: NameId,
        was: Option<Standing>,
        layer: u16,
        row: RowId,
    },
    /// The item was taken away, with the fields it had; `row` is none's when a known world lacks
    /// it.
    Removed {
        layer: u16,
        row: Option<RowId>,
        had: Vec<Standing>,
    },
    /// A removal of an item that isn't there: never was, or not since a row of the layer `since`
    /// took it away.
    StaleRemoval {
        layer: u16,
        row: RowId,
        since: Option<u16>,
    },
    /// One pack sets the item twice; the first row stands.
    SetTwice { row: RowId, first: RowId },
    /// Packs of a layer set a field differently: settled by the layer's overrides, or not.
    Clash {
        layer: u16,
        name: NameId,
        /// Each row that sets it, in load order.
        rows: Vec<RowId>,
        winner: RowId,
        settled: bool,
    },
    /// The folded world and a checkpoint's known world disagree on a field, or (`name: None`) on
    /// having the item: then the side that has it holds a value that is none.
    Drift {
        layer: u16,
        name: Option<NameId>,
        folded: Option<ValueId>,
        known: Option<ValueId>,
        /// What settles it, when something does.
        settled: Option<Settles>,
    },
}

/// What settles a drift between the folded world and a checkpoint's known one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settles {
    /// The side that stands.
    pub take: Take,
    pub by: By,
}

/// Who says which side of a drift stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// The checkpoint's list, at this place of it.
    Ack(usize),
    /// An answer of a draft's.
    Answer,
    /// Nobody in so many words: a draft's row in this pack of people's edits made the drift, and
    /// where nothing says otherwise such a pack gives way to a known world.
    Pack(u16),
}

/// An item as it stands while it is folded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Whether the world has it.
    pub present: bool,
    /// Its fields, in the order of their names' places.
    pub fields: Vec<Standing>,
    next: Vec<Standing>,
    /// What rows took away and nothing has set since: the item, and fields of it, each with the
    /// layer and the row that did.
    gone: Option<(u16, RowId)>,
    gone_fields: Vec<(NameId, RowId)>,
    /// The rows of the item last folded.
    rows: Vec<(Row, RowId)>,
}

impl State {
    /// The field `name`.
    #[must_use]
    pub fn get(&self, name: NameId) -> Option<&Standing> {
        self.fields
            .binary_search_by_key(&name, |s| s.name)
            .ok()
            .map(|i| &self.fields[i])
    }

    pub(crate) fn clear(&mut self) {
        self.present = false;
        self.fields.clear();
        self.gone = None;
        self.gone_fields.clear();
    }

    /// The layer something last changed the item in, while the world has it.
    #[must_use]
    pub fn last(&self) -> Option<u16> {
        self.fields.iter().map(|s| s.layer).max()
    }
}

/// What folding reads: the world's own rows ([`Annals`]), or those with a change tried over them
/// ([`crate::View`]). What the world is at any layer is asked of either alike.
pub trait Read: Sync {
    fn annals(&self) -> &Annals;
    /// The item of the kind at `kind` called `name`, in its one form.
    fn find_item(&self, kind: u8, name: &str) -> Option<ItemId> {
        self.annals().item_of(kind, name)
    }
    /// The field name `name`, when a row says it.
    fn find_name(&self, name: &str) -> Option<NameId> {
        self.annals().name_id(name)
    }
    /// The rows of `item`, each with its place, in the order they fold in, put in `out`.
    fn rows_into(&self, item: ItemId, out: &mut Vec<(Row, RowId)>);
    /// The fields `row` sets, in the order of their names' places.
    fn fields(&self, row: &Row, id: RowId) -> (&[u16], &[u32]);
    fn value(&self, v: ValueId) -> Val<'_>;
    /// How many field names there are: each a [`NameId`] below it.
    fn names(&self) -> usize;
    fn name(&self, n: NameId) -> &str;
    /// Whether `item` is one of the world's: one only a draft names is none of the annals'.
    fn knows(&self, item: ItemId) -> bool;
    fn item_name(&self, item: ItemId) -> &str;
    /// The kind of `item`, by its place in the schema.
    fn kind_of(&self, item: ItemId) -> u8;
    /// The row named `id`, and its pack's name.
    fn row(&self, id: RowId) -> (Row, &str);
    /// Whether the row named `id` is a known world's.
    fn is_known(&self, id: RowId) -> bool {
        self.row(id).0.does == Does::Snapshot
    }
    /// Where the row named `id` is written.
    fn place_of(&self, id: RowId) -> Loc;
    /// The overrides of layer `n` that may say something of the item called `item`.
    fn overrides(&self, n: u16, item: &str) -> Vec<Override> {
        self.annals().layers[usize::from(n)].overrides.of(item)
    }
    /// What settles a drift of `item` at checkpoint `n` (one `field` of it, or the item itself)
    /// that the rows `causes` made.
    fn settles(
        &self,
        n: u16,
        item: ItemId,
        field: Option<NameId>,
        causes: &[RowId],
    ) -> Option<Settles> {
        let acks = &self.annals().layers[usize::from(n)].acks;
        if acks.all.is_empty() {
            return None;
        }
        let causes: Vec<(u16, &str)> = causes
            .iter()
            .map(|r| {
                let (row, pack) = self.row(*r);
                (row.layer, pack)
            })
            .collect();
        let ack = acks.of(self.item_name(item), field.map(|f| self.name(f)), &causes)?;
        Some(Settles {
            take: acks.all[ack].take,
            by: By::Ack(ack),
        })
    }

    /// Whether two values are equal, as the fold compares them.
    fn same(&self, a: ValueId, b: ValueId) -> bool {
        let odd = &self.annals().odd;
        if odd.is_empty() || (odd.binary_search(&a.0).is_err() && odd.binary_search(&b.0).is_err())
        {
            return a == b;
        }
        self.value(a).same(self.value(b))
    }

    /// Whether nobody who reads two values finds that one became the other: they differ at most in
    /// what the game notes there for itself.
    fn tells_same(&self, a: ValueId, b: ValueId) -> bool {
        a == b || but_noted(&self.annals().schema, self.value(a), self.value(b))
    }

    /// `item` folded through layer `to` and left as it stands there in `state`, `tell` told what
    /// each layer did to it.
    fn fold_item(&self, item: ItemId, to: usize, state: &mut State, tell: &mut impl FnMut(Event))
    where
        Self: Sized,
    {
        let mut rows = std::mem::take(&mut state.rows);
        rows.clear();
        self.rows_into(item, &mut rows);
        run(self, item, &rows, to, false, state, tell);
        state.rows = rows;
    }

    /// `item` as layer `at`'s own rows find it: the world below, and at a checkpoint the known
    /// world taken in.
    fn below(&self, item: ItemId, at: usize) -> State
    where
        Self: Sized,
    {
        let mut state = State::default();
        let mut rows = Vec::new();
        self.rows_into(item, &mut rows);
        run(self, item, &rows, at, true, &mut state, &mut |_| {});
        state
    }

    /// `item` as it stands at layer `at` before the pack at the place `pack` says anything of it:
    /// what a row of that pack changes.
    fn under(&self, item: ItemId, at: usize, pack: u16) -> State
    where
        Self: Sized,
    {
        let mut state = State::default();
        let mut rows = Vec::new();
        self.rows_into(item, &mut rows);
        rows.retain(|(r, _)| r.pack < pack);
        run(self, item, &rows, at, false, &mut state, &mut |_| {});
        state
    }

    /// `item` as it stands at layer `at`.
    fn state(&self, item: ItemId, at: usize) -> State
    where
        Self: Sized,
    {
        let mut state = State::default();
        self.fold_item(item, at, &mut state, &mut |_| {});
        state
    }

    /// Every item of `items` the world has at layer `at`, shown to `each` as it stands there; what
    /// it says of each, in the order of `items`.
    fn at<T: Send>(
        &self,
        items: &[ItemId],
        at: usize,
        each: impl Fn(ItemId, &State) -> Option<T> + Sync,
    ) -> Vec<T>
    where
        Self: Sized,
    {
        items
            .par_chunks(1024)
            .map(|run| {
                let mut state = State::default();
                run.iter()
                    .filter_map(|i| {
                        self.fold_item(*i, at, &mut state, &mut |_| {});
                        state.present.then(|| each(*i, &state)).flatten()
                    })
                    .collect::<Vec<T>>()
            })
            .collect::<Vec<Vec<T>>>()
            .into_iter()
            .flatten()
            .collect()
    }
}

/// What one layer's rows together set and unset of the item, in the order of the names' places.
type Merged = Vec<(NameId, u32, RowId)>;

/// `item` as `rows` make it through layer `at`, left in `state`; `tell` told as in
/// [`Read::fold_item`].
pub(crate) fn fold_rows<S: Read>(
    src: &S,
    item: ItemId,
    rows: &[(Row, RowId)],
    at: usize,
    state: &mut State,
    tell: &mut impl FnMut(Event),
) {
    run(src, item, rows, at, false, state, tell);
}

/// Fold `item`'s `rows` (each with its place) through layer `to` (`short`: but not that layer's own
/// rows), leaving it as it stands there in `state`; `tell` is told what each layer did.
fn run<S: Read>(
    src: &S,
    item: ItemId,
    rows: &[(Row, RowId)],
    to: usize,
    short: bool,
    state: &mut State,
    tell: &mut impl FnMut(Event),
) {
    state.clear();
    let mut merged = Merged::new();
    let mut checkpoints = src.annals().checkpoints.iter().copied().peekable();
    let mut known_before: Option<(Row, RowId)> = None;
    let mut rest = rows;
    loop {
        let next = rest.first().map(|(r, _)| r.layer);
        let n = match (next, checkpoints.peek().copied()) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => break,
        };
        if usize::from(n) > to {
            break;
        }
        let count = rest.iter().take_while(|(r, _)| r.layer == n).count();
        let (mut here, after) = rest.split_at(count);
        rest = after;
        if checkpoints.next_if_eq(&n).is_some() {
            let known = here.first().filter(|(r, _)| r.does == Does::Snapshot);
            if let Some(k) = known {
                here = &here[1..];
                checkpoint(src, item, n, known_before.as_ref(), Some(k), state, tell);
            } else {
                checkpoint(src, item, n, known_before.as_ref(), None, state, tell);
            }
            known_before = known.copied();
        }
        if short && usize::from(n) == to {
            break;
        }
        delta(src, item, n, here, state, &mut merged, tell);
    }
}

/// A layer's own rows of the item: what they set together, then what takes it away.
fn delta<S: Read>(
    src: &S,
    item: ItemId,
    n: u16,
    here: &[(Row, RowId)],
    state: &mut State,
    merged: &mut Merged,
    tell: &mut impl FnMut(Event),
) {
    if here.is_empty() {
        return;
    }
    let edits = here.iter().filter(|(r, _)| r.does == Does::Edits).count();
    if edits > 0 {
        if !state.present {
            state.present = true;
            tell(Event::Made { layer: n });
        }
        merged.clear();
        if edits == 1 {
            if let Some((r, id)) = here.iter().find(|(r, _)| r.does == Does::Edits) {
                let (names, values) = src.fields(r, *id);
                merged.extend(
                    names
                        .iter()
                        .zip(values)
                        .map(|(name, v)| (NameId(*name), *v, *id)),
                );
            }
        } else {
            merge(src, item, n, here, merged, tell);
        }
        apply(n, merged, true, state, tell);
    }
    let mut taken = false;
    for (r, id) in here.iter().filter(|(r, _)| r.does == Does::Removes) {
        if edits > 0 && kept(src, item, n, here, r.pack) {
            continue;
        }
        if state.present {
            remove(n, Some(*id), state, tell);
            taken = true;
        } else if !taken && edits == 0 {
            tell(Event::StaleRemoval {
                layer: n,
                row: *id,
                since: state.gone.map(|(l, _)| l),
            });
        }
    }
}

/// Whether a pack that sets `item` in layer `n` is said to win over `pack`, which takes it away.
fn kept<S: Read>(src: &S, item: ItemId, n: u16, here: &[(Row, RowId)], pack: u16) -> bool {
    let said = src.overrides(n, src.item_name(item));
    if said.is_empty() {
        return false;
    }
    let named = named(src, item, here);
    let name = |p: u16| {
        let of = here.iter().find(|(r, _)| r.pack == p);
        of.map_or("", |(_, id)| src.row(*id).1)
    };
    let loser = name(pack);
    here.iter()
        .filter(|(r, _)| r.does == Does::Edits)
        .any(|(r, _)| covers(&said, name(r.pack), loser, &named).is_some())
}

/// `item` as overrides know it: by its name, and the landblocks a layer's rows of it say it stands
/// in.
pub(crate) fn named<S: Read>(src: &S, item: ItemId, here: &[(Row, RowId)]) -> Item {
    let mut named = Item::new(src.item_name(item));
    named.landblocks = here
        .iter()
        .filter(|(r, _)| r.does == Does::Edits)
        .filter_map(|(r, id)| land(src, item, r, *id))
        .collect();
    named
}

/// Several rows of one layer put together field by field, as `dereth_pack::fold::merge_layer` does.
fn merge<S: Read>(
    src: &S,
    item: ItemId,
    n: u16,
    here: &[(Row, RowId)],
    merged: &mut Merged,
    tell: &mut impl FnMut(Event),
) {
    // Each pack's first row; another of the same pack is that pack's mistake.
    let mut packs: Vec<(u16, RowId)> = Vec::new();
    let mut all: Vec<(u16, usize, u32, RowId)> = Vec::new();
    for (order, (r, id)) in here.iter().enumerate() {
        if r.does != Does::Edits {
            continue;
        }
        if let Some((_, first)) = packs.iter().find(|(p, _)| *p == r.pack) {
            tell(Event::SetTwice {
                row: *id,
                first: *first,
            });
            continue;
        }
        packs.push((r.pack, *id));
        let (names, values) = src.fields(r, *id);
        all.extend(
            names
                .iter()
                .zip(values)
                .map(|(name, v)| (*name, order, *v, *id)),
        );
    }
    all.sort_unstable_by_key(|(name, order, ..)| (*name, *order));
    for claims in all.chunk_by(|a, b| a.0 == b.0) {
        let last = claims[claims.len() - 1];
        let mut won = last;
        // Claims are compared as they are written, so 0.0 and -0.0 differ here.
        if claims.iter().any(|c| c.2 != last.2) {
            let (winner, settled) = clash(src, item, n, here, claims);
            won = claims[winner];
            tell(Event::Clash {
                layer: n,
                name: NameId(last.0),
                rows: claims.iter().map(|c| c.3).collect(),
                winner: won.3,
                settled,
            });
        }
        merged.push((NameId(won.0), won.2, won.3));
    }
}

/// Which of the claims on one field stands, and whether the layer's overrides said so.
fn clash<S: Read>(
    src: &S,
    item: ItemId,
    n: u16,
    here: &[(Row, RowId)],
    claims: &[(u16, usize, u32, RowId)],
) -> (usize, bool) {
    let name = src.item_name(item);
    let named = named(src, item, here);
    let list: Vec<Claim> = claims
        .iter()
        .map(|(_, order, v, _)| {
            Claim::new(
                src.row(here[*order].1).1,
                &Loc::new(std::path::Path::new(""), 0),
                "",
                v.to_string(),
            )
        })
        .collect();
    let mut out = Settled::default();
    let w = settle(&src.overrides(n, name), &named, &list, &mut out);
    (w, out.conflicts.is_empty())
}

/// The landblock a row says its item stands in.
fn land<S: Read>(src: &S, item: ItemId, r: &Row, id: RowId) -> Option<u16> {
    let kind = src.kind_of(item);
    let (field, shift) = src.annals().schema.land(kind)?;
    let (names, values) = src.fields(r, id);
    let at = names
        .iter()
        .position(|n| src.name(NameId(*n)) == field)
        .filter(|i| values[*i] != NONE)?;
    let v = src.value(ValueId(values[at])).int()?;
    u16::try_from(v >> shift & 0xFFFF).ok()
}

/// What `merged` sets and unsets, done at layer `n`; `rows` when a layer's rows say it rather than
/// a known world.
fn apply(n: u16, merged: &Merged, rows: bool, state: &mut State, tell: &mut impl FnMut(Event)) {
    if merged.iter().any(|(_, v, _)| *v != NONE) {
        // Something sets the item again: it isn't gone any more.
        state.gone = None;
    }
    let old = std::mem::take(&mut state.fields);
    let mut out = std::mem::take(&mut state.next);
    out.clear();
    let mut have = old.iter().copied().peekable();
    for (name, v, row) in merged {
        while let Some(s) = have.next_if(|s| s.name < *name) {
            out.push(s);
        }
        let was = have.next_if(|s| s.name == *name);
        if *v == NONE {
            if rows && was.is_some() {
                state.gone_fields.retain(|(f, _)| f != name);
                state.gone_fields.push((*name, *row));
            }
            tell(Event::Unset {
                name: *name,
                was,
                layer: n,
                row: *row,
            });
        } else {
            if !state.gone_fields.is_empty() {
                state.gone_fields.retain(|(f, _)| f != name);
            }
            let now = Standing {
                name: *name,
                layer: n,
                value: ValueId(*v),
                row: *row,
            };
            out.push(now);
            tell(Event::Set { was, now });
        }
    }
    out.extend(have);
    debug_assert!(out.windows(2).all(|w| w[0].name < w[1].name));
    state.fields = out;
    state.next = old;
}

/// The item taken away at layer `n`, by a row or by a known world that lacks it.
fn remove(n: u16, row: Option<RowId>, state: &mut State, tell: &mut impl FnMut(Event)) {
    state.present = false;
    if let Some(row) = row {
        state.gone = Some((n, row));
    }
    tell(Event::Removed {
        layer: n,
        row,
        had: std::mem::take(&mut state.fields),
    });
}

/// The known world of checkpoint `n` taken in: what it changed since the one before it, then
/// where the folded item and the known one still disagree, settled as the checkpoint says.
fn checkpoint<S: Read>(
    src: &S,
    item: ItemId,
    n: u16,
    before: Option<&(Row, RowId)>,
    known: Option<&(Row, RowId)>,
    state: &mut State,
    tell: &mut impl FnMut(Event),
) {
    let fields = |k: Option<&(Row, RowId)>| -> Vec<(NameId, u32)> {
        k.map(|(r, id)| {
            let (names, values) = src.fields(r, *id);
            names
                .iter()
                .zip(values)
                .map(|(n, v)| (NameId(*n), *v))
                .collect()
        })
        .unwrap_or_default()
    };
    let now = fields(known);
    match (before, known) {
        (None, Some((_, id))) => {
            if !state.present {
                state.present = true;
                tell(Event::Made { layer: n });
            }
            let all: Merged = now.iter().map(|(f, v)| (*f, *v, *id)).collect();
            apply(n, &all, false, state, tell);
        }
        (Some(_), Some((_, id))) => {
            // An item the world has lost stays lost, unless a known world makes it new.
            if state.present {
                let was = fields(before);
                let mut changed: Merged = now
                    .iter()
                    .filter(|(f, v)| {
                        was.binary_search_by_key(f, |w| w.0)
                            .map_or(true, |i| !src.same(ValueId(was[i].1), ValueId(*v)))
                    })
                    .map(|(f, v)| (*f, *v, *id))
                    .collect();
                changed.extend(
                    was.iter()
                        .filter(|(f, _)| now.binary_search_by_key(f, |w| w.0).is_err())
                        .filter(|(f, _)| state.get(*f).is_some())
                        .map(|(f, _)| (*f, NONE, *id)),
                );
                changed.sort_unstable_by_key(|c| c.0);
                apply(n, &changed, false, state, tell);
            }
        }
        (Some(_), None) => {
            if state.present {
                remove(n, None, state, tell);
            }
        }
        (None, None) => {}
    }
    drift(src, item, n, known.map(|k| k.1), &now, state, tell);
}

/// The fields where the folded item and checkpoint `n`'s known one disagree, each acknowledged and
/// settled so, or told as it is.
fn drift<S: Read>(
    src: &S,
    item: ItemId,
    n: u16,
    known: Option<RowId>,
    now: &[(NameId, u32)],
    state: &mut State,
    tell: &mut impl FnMut(Event),
) {
    let theirs = |s: Option<Settles>| s.is_some_and(|s| s.take == Take::Snapshot);
    let by_rows = |s: &Standing| !src.is_known(s.row);
    match (state.present, known) {
        (false, None) => {}
        (true, None) => {
            let mut causes: Vec<RowId> = state
                .fields
                .iter()
                .filter(|s| by_rows(s))
                .map(|s| s.row)
                .collect();
            causes.sort_unstable();
            causes.dedup();
            let settled = src.settles(n, item, None, &causes);
            tell(Event::Drift {
                layer: n,
                name: None,
                folded: Some(ValueId(NONE)),
                known: None,
                settled,
            });
            if theirs(settled) {
                remove(n, None, state, tell);
            }
        }
        (false, Some(id)) => {
            let causes: Vec<RowId> = state.gone.map(|(_, r)| r).into_iter().collect();
            let settled = src.settles(n, item, None, &causes);
            tell(Event::Drift {
                layer: n,
                name: None,
                folded: None,
                known: Some(ValueId(NONE)),
                settled,
            });
            if theirs(settled) {
                state.present = true;
                tell(Event::Made { layer: n });
                let all: Merged = now.iter().map(|(f, v)| (*f, *v, id)).collect();
                apply(n, &all, false, state, tell);
            }
        }
        (true, Some(id)) => {
            // Both lists are in the order of their names' places: walked side by side.
            let mut give: Merged = Vec::new();
            let mut drifts = Vec::new();
            let mut have = state.fields.iter().peekable();
            let mut want = now.iter().peekable();
            loop {
                let (a, b) = match (have.peek(), want.peek()) {
                    (None, None) => break,
                    (Some(_), None) => (have.next(), None),
                    (None, Some(_)) => (None, want.next()),
                    (Some(a), Some(b)) if a.name < b.0 => (have.next(), None),
                    (Some(a), Some(b)) if a.name > b.0 => (None, want.next()),
                    _ => (have.next(), want.next()),
                };
                let alike = match (a, b) {
                    (Some(a), Some(b)) => src.same(a.value, ValueId(b.1)),
                    _ => false,
                };
                if !alike {
                    drifts.push((a.copied(), b.copied()));
                }
            }
            for (a, b) in drifts {
                let name = a.map_or_else(|| b.map_or(NameId(0), |b| b.0), |a| a.name);
                let causes: Vec<RowId> = match a {
                    Some(a) => by_rows(&a).then_some(a.row).into_iter().collect(),
                    None => state
                        .gone_fields
                        .iter()
                        .filter(|(f, _)| *f == name)
                        .map(|(_, r)| *r)
                        .collect(),
                };
                let settled = src.settles(n, item, Some(name), &causes);
                tell(Event::Drift {
                    layer: n,
                    name: Some(name),
                    folded: a.map(|a| a.value),
                    known: b.map(|b| ValueId(b.1)),
                    settled,
                });
                if theirs(settled) {
                    give.push((name, b.map_or(NONE, |b| b.1), id));
                }
            }
            give.sort_unstable_by_key(|g| g.0);
            if !give.is_empty() {
                apply(n, &give, false, state, tell);
            }
        }
    }
}
