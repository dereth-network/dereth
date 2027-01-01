//! Edits as a person means them: *from this month on, until the world says something new*.
//!
//! A month is one of many, and what later months say was worked out from the world as it was
//! before the edit. So an edit is walked forward through them ([`Draft::change`]):
//!
//! - **A repeat follows.** A later month whose files say the old value again, or write a list out
//!   whole with its old entries in, says the new one. Nobody decided the old value there.
//! - **A real change wins.** A later month that says something else says it still, and the edit
//!   holds until then; so does what the person changed there before.
//! - **A checkpoint's known world wins** where it disagrees, until the person says otherwise
//!   ([`Draft::hold`]): it is evidence of what the game was.
//! - **What is taken out stays out** ([`Draft::take_out`]): a later month that only changes it would
//!   bring it back in pieces, so its rows go too.
//!
//! What became of an edit is read off the world it makes ([`View::outlook`]), so it is always
//! true, whatever else is done after it.

use std::collections::{BTreeMap, BTreeSet};

use dereth_pack::lineage::Take;

use crate::draft::{Draft, Hand, Question, Refused, Spot, View};
use crate::laws;
use crate::lists::{carry, entries};
use crate::run::{Read, State};
use crate::store::{layer_place, Annals, ItemId, NameId, ValueId};
use crate::timeline::{Ripple, Span, Step, Timeline};
use crate::value::{list_of, Val};
use crate::words::month;

/// How long what an edit says holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Until {
    /// To the last layer.
    End,
    /// Until a later layer gives it another value; `None`, until it is gone.
    Layer(u16, Option<ValueId>),
    /// Until a checkpoint whose known world has another value, or doesn't have it.
    File(u16, Option<ValueId>),
    /// Until a later layer, or its known world, says the same by itself.
    Same(u16),
    /// Until the item itself is gone.
    Gone(u16),
}

/// Something of an item that reads otherwise from a layer on, and what becomes of that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outlook {
    /// The field; `None` for the item itself, made or taken away.
    pub field: Option<NameId>,
    pub was: Option<ValueId>,
    pub now: Option<ValueId>,
    /// The later layers it was carried into.
    pub kept: Vec<u16>,
    pub until: Until,
}

impl Draft {
    /// Make `item`'s fields read as `want` from layer `at` on ([`Draft::set_ids`]), carried through
    /// what later layers repeat.
    ///
    /// # Errors
    /// As [`Draft::set_ids`].
    pub fn change(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        want: &[(NameId, Option<ValueId>)],
        hand: Hand,
    ) -> Result<(), Refused> {
        self.step("an edit", |d| {
            let view = View { annals, draft: d };
            let was = Timeline::of(&view, item, last(annals));
            d.set_ids(annals, item, at, want, hand)?;
            // Nothing later says anything of what is changed: there is nothing to carry it through.
            let later = want.iter().any(|(n, _)| {
                let steps = was.fields.get(n).into_iter().flatten();
                steps.into_iter().any(|s| usize::from(s.layer) > at)
            });
            if later && was.present_at(at) {
                let files = Timeline::of(annals, item, last(annals));
                for (name, value) in want {
                    d.carry_on(annals, item, at, (*name, *value), (&was, &files), hand)?;
                }
            }
            Ok(())
        })
    }

    /// Make the new thing `item` at layer `at`: as `like` stands there, or stood last, when it is
    /// given; and then with `want`.
    ///
    /// # Errors
    /// An item that is there, or comes in a later layer; a `like` the world has never had by then;
    /// or as [`Draft::set_ids`].
    pub fn make(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        like: Option<ItemId>,
        want: &[(NameId, Option<ValueId>)],
        hand: Hand,
    ) -> Result<(), Refused> {
        self.step("a new thing", |d| {
            let view = View { annals, draft: d };
            let name = view.item_name(item);
            let was = Timeline::of(&view, item, last(annals));
            if was.present_at(at) {
                return Err(format!("{name} already exists"));
            }
            let after = was.present.iter().find(|(l, p)| usize::from(*l) > at && *p);
            // The only one there can be of its kind is the same one whenever it comes.
            let kind = usize::from(view.kind_of(item));
            let only = annals.schema.kinds[kind].keys.is_empty();
            if let (Some((l, _)), true) = (after, like != Some(item) && !only) {
                let month = month(&annals.layers[usize::from(*l)]);
                return Err(format!("{name} is already added in {month}"));
            }
            let mut fields: Vec<(NameId, Option<ValueId>)> = Vec::new();
            if let Some(like) = like {
                let state = (0..=at)
                    .rev()
                    .map(|k| view.state(like, k))
                    .find(|s| s.present)
                    .ok_or_else(|| {
                        format!(
                            "{} doesn't exist in {}",
                            view.item_name(like),
                            month(&annals.layers[at])
                        )
                    })?;
                let kind = view.kind_of(like);
                let keys = &annals.schema.kinds[usize::from(kind)].keys;
                fields = state
                    .fields
                    .iter()
                    .map(|f| (f.name, Some(f.value)))
                    .filter(|(n, _)| {
                        let n = view.name(*n);
                        !annals.schema.is_stamp(kind, n) && !keys.iter().any(|k| k == n)
                    })
                    .filter(|(n, _)| !want.iter().any(|w| w.0 == *n))
                    .collect();
            }
            fields.extend(want.iter().filter(|w| w.1.is_some()));
            d.set_ids(annals, item, at, &fields, hand)
        })
    }

    /// One field's new value taken on through the later layers that repeat what it `was`, as the
    /// `files` have them do.
    fn carry_on(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        (name, mut new): (NameId, Option<ValueId>),
        (was, files): (&Timeline, &Timeline),
        hand: Hand,
    ) -> Result<(), Refused> {
        let mut old = was.at(name, at).and_then(|s| s.value);
        let later = was.fields.get(&name).into_iter().flatten();
        // What the files say again, layer by layer.
        let filed = files.fields.get(&name).map_or(&[][..], Vec::as_slice);
        let repeats = |layer: u16| {
            let n = filed.iter().position(|s| s.layer == layer);
            n.is_some_and(|n| {
                let before = n.checked_sub(1).and_then(|b| filed[b].value);
                match (before, filed[n].value) {
                    (Some(a), Some(b)) => annals.same(a, b),
                    (a, b) => a == b,
                }
            })
        };
        for step in later.filter(|s| usize::from(s.layer) > at) {
            let view = View {
                annals,
                draft: self,
            };
            // A known world's word isn't the lineage's to change.
            if step.row.is_none_or(|r| view.is_known(r)) {
                break;
            }
            let alike = |a: Option<ValueId>, b: Option<ValueId>| match (a, b) {
                (Some(a), Some(b)) => view.same(a, b),
                (a, b) => a == b,
            };
            if alike(old, new) || (alike(step.value, new) && !alike(step.value, old)) {
                break;
            }
            let list = step
                .value
                .is_some_and(|v| matches!(view.value(v), Val::List(_)));
            let next = if alike(step.value, old) && (list || repeats(step.layer)) {
                new
            } else {
                // Nothing stands at some of one place and some of another.
                let whole = annals.schema.is_one(view.kind_of(item), view.name(name));
                let lists = |v: Option<ValueId>| {
                    v.map(|v| view.value(v))
                        .filter(|v| matches!(v, Val::List(_)) && !whole)
                        .map(entries)
                };
                // A list that wasn't there, or is no more, is an empty one.
                let Some(theirs) = lists(step.value) else {
                    break;
                };
                let (Some(from), Some(to)) = (
                    old.map_or(Some(Vec::new()), |v| lists(Some(v))),
                    new.map_or(Some(Vec::new()), |v| lists(Some(v))),
                ) else {
                    break;
                };
                let carried = carry(&from, &to, &theirs).list;
                if carried == theirs {
                    break;
                }
                let kept = list_of(&carried);
                Some(self.value_kept(annals, &kept))
            };
            let k = usize::from(step.layer);
            let hand = Hand { pack: None, ..hand };
            self.set_ids(annals, item, k, &[(name, next)], hand)?;
            (old, new) = (step.value, next);
        }
        Ok(())
    }

    /// Take `item` out of the world from layer `at` on, with what later layers change of it; until
    /// one makes it anew.
    ///
    /// # Errors
    /// As [`Draft::remove`].
    pub fn take_out(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        hand: Hand,
    ) -> Result<(), Refused> {
        self.step("a removal", |d| {
            let was = Timeline::of(&View { annals, draft: d }, item, last(annals));
            d.remove(annals, item, at, hand)?;
            for k in was.said.iter().copied().filter(|k| usize::from(*k) > at) {
                let known = annals
                    .rows_of(item)
                    .iter()
                    .any(|r| r.layer == k && r.does == crate::Does::Snapshot);
                if known {
                    break;
                }
                let hand = Hand { pack: None, ..hand };
                d.put_back(annals, item, usize::from(k), hand)?;
                if !was.present_at(usize::from(k)) {
                    // The world lost it here anyway.
                    break;
                }
            }
            Ok(())
        })
    }

    /// Make `item` come in layer `to` rather than the one it first comes in: as it is then, when
    /// that is later; as it first was, when it is earlier. What other layers change of it stays
    /// theirs.
    ///
    /// # Errors
    /// An item the world never has, or has lost by then; or as [`Draft::set_ids`].
    pub fn bring(
        &mut self,
        annals: &Annals,
        item: ItemId,
        to: usize,
        hand: Hand,
    ) -> Result<(), Refused> {
        self.step("a move", |d| {
            let view = View { annals, draft: d };
            let was = Timeline::of(&view, item, last(annals));
            let from = was
                .first()
                .map(usize::from)
                .ok_or_else(|| format!("{} isn't in any month", view.item_name(item)))?;
            if from == to {
                return Ok(());
            }
            let whole = |s: &State| -> Vec<(NameId, Option<ValueId>)> {
                s.fields.iter().map(|f| (f.name, Some(f.value))).collect()
            };
            let as_it_is = view.state(item, from.max(to));
            if !as_it_is.present {
                return Err(format!(
                    "{} is removed again before {}",
                    view.item_name(item),
                    month(&annals.layers[to])
                ));
            }
            if from > to {
                let fields = whole(&as_it_is);
                d.set_ids(annals, item, to, &fields, hand)?;
                // The layer it came in now changes nothing of it, and its row says nothing any
                // more; unless a known world between the two hasn't got it.
                d.set_ids(annals, item, from, &fields, Hand { pack: None, ..hand })?;
            } else {
                for k in was.said.iter().map(|k| usize::from(*k)).filter(|k| *k < to) {
                    if k == 0 {
                        d.remove(annals, item, 0, hand)?;
                    } else {
                        d.put_back(annals, item, k, Hand { pack: None, ..hand })?;
                    }
                }
                d.set_ids(annals, item, to, &whole(&as_it_is), hand)?;
            }
            Ok(())
        })
    }

    /// Make what the draft says of `field` of `item` at layer `at` (`None`: that it is there, or
    /// isn't) hold past the checkpoints after it, to the end or the next layer that says otherwise
    /// itself. A thing that is gone from one on has no fields to hold; but the world's own rules are
    /// no thing, and where their row goes a rule that is held is said again.
    ///
    /// # Errors
    /// As [`Draft::set_ids`].
    pub fn hold(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        field: Option<NameId>,
        hand: Hand,
    ) -> Result<(), Refused> {
        self.hold_all(annals, item, at, &[field], hand)
    }

    /// [`Draft::hold`] of each of `fields`.
    pub(crate) fn hold_all(
        &mut self,
        annals: &Annals,
        item: ItemId,
        at: usize,
        fields: &[Option<NameId>],
        hand: Hand,
    ) -> Result<(), Refused> {
        let later = |k: &u16| usize::from(*k) > at;
        if !annals.checkpoints.iter().any(later) {
            return Ok(());
        }
        let end = last(annals);
        let rules = laws::item(&View {
            annals,
            draft: self,
        }) == Some(item);
        self.step("kept", |d| {
            let files = Timeline::of(annals, item, end);
            let mut now = Timeline::of(&View { annals, draft: d }, item, end);
            for field in fields {
                // The layer it has been held to, and what it reads there.
                let mut held = layer_place(at);
                let mut mine = field.and_then(|f| now.at(f, at)?.value);
                loop {
                    let v = View { annals, draft: d };
                    let Some(turn) = v.turns(&now, item, *field, held, mine) else {
                        let (true, Some(f), Some(m)) = (rules, field, mine) else {
                            break;
                        };
                        // Where the rules' row goes, unless the world itself has said the same
                        // before: from there on it is no word of the draft's.
                        let gone = v.turns(&now, item, None, held, None);
                        let steps = files.fields.get(f).into_iter().flatten();
                        let said = steps
                            .filter(|s| usize::from(s.layer) > at)
                            .find(|s| s.value.is_some_and(|w| v.same(w, m)));
                        let still = |g: &Turned| g.by_file && said.is_none_or(|s| s.layer > g.at);
                        let Some(gone) = gone.filter(still) else {
                            break;
                        };
                        held = gone.at;
                        let hand = Hand { pack: None, ..hand };
                        d.set_ids(annals, item, usize::from(held), &[(*f, mine)], hand)?;
                        now = Timeline::of(&View { annals, draft: d }, item, end);
                        continue;
                    };
                    let layer = usize::from(turn.at);
                    held = turn.at;
                    if !turn.by_file {
                        // A list written out whole again, with the change done to it too, is the
                        // same change still.
                        let v = View { annals, draft: d };
                        let was = |l: usize| files.at((*field)?, l)?.value;
                        if turn.value.is_some()
                            && v.carried([was(layer - 1), mine, was(layer), turn.value])
                        {
                            mine = turn.value;
                            continue;
                        }
                        break;
                    }
                    let question = Question {
                        layer: held,
                        item,
                        field: *field,
                    };
                    d.answer(annals, question, Some(Take::Keep));
                    let before = held - 1;
                    now = Timeline::of(&View { annals, draft: d }, item, end);
                    let still = (View { annals, draft: d }).turns(&now, item, *field, before, mine);
                    if still.is_none_or(|t| t.at != held) {
                        continue;
                    }
                    // The known world itself changes it here: the layer's own row says it again.
                    let hand = Hand { pack: None, ..hand };
                    match field {
                        Some(f) => d.set_ids(annals, item, layer, &[(*f, mine)], hand)?,
                        None if now.present_at(usize::from(before)) => {
                            let stood = View { annals, draft: d }.state(item, usize::from(before));
                            let stood = stood.fields.iter().map(|f| (f.name, Some(f.value)));
                            let all: Vec<_> = stood.collect();
                            d.set_ids(annals, item, layer, &all, hand)?;
                        }
                        None => d.remove(annals, item, layer, hand)?,
                    }
                    now = Timeline::of(&View { annals, draft: d }, item, end);
                }
            }
            Ok(())
        })
    }
}

/// Where something of an item comes to read otherwise.
struct Turned {
    at: u16,
    value: Option<ValueId>,
    /// A known world has it so, and no row of the layer's own.
    by_file: bool,
}

/// The last layer.
fn last(annals: &Annals) -> usize {
    annals.layers.len().saturating_sub(1)
}

impl View<'_> {
    /// All the draft makes read otherwise of `item`, by the layer each difference starts at, and
    /// what becomes of it later.
    #[must_use]
    pub fn outlook(&self, item: ItemId) -> BTreeMap<u16, Vec<Outlook>> {
        let end = last(self.annals);
        let mut was = Timeline::of(self.annals, item, end);
        let mut now = Timeline::of(self, item, end);
        if laws::item(self) == Some(item) {
            // The world's own rules are no thing that comes or goes: only what they say is.
            for t in [&mut was, &mut now] {
                t.present = vec![(0, true)];
            }
        }
        let ripple = Ripple::between(self, &was, &now, end);
        // The later layers the draft changes the item at.
        let mine: BTreeSet<u16> = self.draft.spots_of(item).map(|s: Spot| s.layer).collect();
        let within = |from: u16, to: u16| mine.range(from + 1..=to.max(from + 1)).copied();
        let until = |field: Option<NameId>, to: u16, now_is: Option<ValueId>| -> Until {
            let next = to + 1;
            if usize::from(next) > end {
                return Until::End;
            }
            let step = |t: &Timeline| -> Option<Step> {
                t.fields
                    .get(&field?)?
                    .iter()
                    .copied()
                    .find(|s| s.layer == next)
            };
            // The world with the change in says it there, or had it so all along.
            let file = match step(&now).or_else(|| step(&was)) {
                Some(s) => s.row.is_none_or(|r| self.is_known(r)),
                None => {
                    self.annals.checkpoints.binary_search(&next).is_ok()
                        && !self.says_presence(item, next)
                }
            };
            let value = now.at(field.unwrap_or(NameId(u16::MAX)), usize::from(next));
            let value = value.and_then(|s| s.value);
            let there = |l: u16| now.present_at(usize::from(l));
            if field.is_some() && there(to) && !there(next) {
                return Until::Gone(next);
            }
            let same = match (value, now_is) {
                _ if there(next) != there(to) => false,
                (Some(a), Some(b)) => self.same(a, b),
                (a, b) => a == b,
            };
            if same {
                Until::Same(next)
            } else if file {
                Until::File(next, value)
            } else {
                Until::Layer(next, value)
            }
        };
        let mut out: BTreeMap<u16, Vec<Outlook>> = BTreeMap::new();
        for (from, to, has) in ripple.present {
            out.entry(from).or_default().push(Outlook {
                field: None,
                was: None,
                now: None,
                kept: within(from, to).filter(|l| *l <= to && !has).collect(),
                until: until(None, to, None),
            });
            if !has {
                continue;
            }
            // Of a thing that is there only with the draft, all that changes it later.
            for l in now
                .said
                .iter()
                .copied()
                .filter(|l| (from + 1..=to).contains(l))
            {
                for (field, was, value) in now.changed(usize::from(l)) {
                    let steps = now.fields.get(&field).into_iter().flatten();
                    let next = steps.map(|s| s.layer).find(|k| *k > l);
                    out.entry(l).or_default().push(Outlook {
                        field: Some(field),
                        was,
                        now: value,
                        kept: Vec::new(),
                        until: until(Some(field), next.map_or(to, |n| (n - 1).min(to)), value),
                    });
                }
            }
        }
        let mut spans = ripple.spans.iter().peekable();
        while let Some(s) = spans.next() {
            // A list a later layer writes out whole again, with the change done to it too, is the
            // same change still.
            let (mut to, mut at) = (s.to, s);
            while let Some(n) =
                spans.next_if(|n| n.field == s.field && n.from == to + 1 && self.carries(at, n))
            {
                (to, at) = (n.to, n);
            }
            let says = |l: &u16| {
                let steps = was.fields.get(&s.field).into_iter().flatten();
                *l <= to && steps.into_iter().any(|s| s.layer == *l)
            };
            out.entry(s.from).or_default().push(Outlook {
                field: Some(s.field),
                was: s.was,
                now: s.now,
                kept: within(s.from, to).filter(says).collect(),
                until: until(Some(s.field), to, at.now),
            });
        }
        out
    }

    /// Whether what `next` is of a list is what `s` is of it, done to what the list was by then.
    fn carries(&self, s: &Span, next: &Span) -> bool {
        self.carried([s.was, s.now, next.was, next.now])
    }

    /// Whether the last of the lists `all` is the third with done to it what made the second of the
    /// first.
    fn carried(&self, all: [Option<ValueId>; 4]) -> bool {
        let list = |v: Option<ValueId>| v.map_or_else(Vec::new, |v| entries(self.value(v)));
        all.iter()
            .flatten()
            .all(|v| matches!(self.value(*v), Val::List(_)))
            && carry(&list(all[0]), &list(all[1]), &list(all[2])).list == list(all[3])
    }

    /// Where `field` of `item`, which reads `mine` at layer `after`, first reads otherwise after
    /// it, as `now` has it; `None` for the item's being there. Nothing where the item itself goes
    /// before that.
    fn turns(
        &self,
        now: &Timeline,
        item: ItemId,
        field: Option<NameId>,
        after: u16,
        mine: Option<ValueId>,
    ) -> Option<Turned> {
        let there = now.present_at(usize::from(after));
        let goes = now.present.iter().find(|(l, p)| *l > after && *p != there);
        let Some(field) = field else {
            let at = goes?.0;
            let known = self.annals.checkpoints.binary_search(&at).is_ok();
            return Some(Turned {
                at,
                value: None,
                by_file: known && !self.says_presence(item, at),
            });
        };
        let same = |v: Option<ValueId>| match (v, mine) {
            (Some(a), Some(b)) => self.same(a, b),
            (a, b) => a == b,
        };
        let steps = now.fields.get(&field)?;
        let s = steps.iter().find(|s| s.layer > after && !same(s.value))?;
        (there && goes.is_none_or(|g| g.0 > s.layer)).then(|| Turned {
            at: s.layer,
            value: s.value,
            by_file: s.row.is_none_or(|r| self.is_known(r)),
        })
    }

    /// Whether a row of layer `l`'s own makes `item` or takes it away there.
    #[must_use]
    pub fn says_presence(&self, item: ItemId, l: u16) -> bool {
        let below = self.below(item, usize::from(l)).present;
        self.state(item, usize::from(l)).present != below
    }
}
