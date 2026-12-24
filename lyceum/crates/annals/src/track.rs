//! An item's fields over the months: how long each value of one stands.

use crate::months::Months;
use crate::run::{Event, Read, State};
use crate::store::{layer_place, ItemId, NameId, ValueId};

/// A value a field holds, from its first layer to before its last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Held {
    pub name: NameId,
    pub from: u16,
    pub until: u16,
    pub value: ValueId,
}

/// One item through every layer; used for one after another, it keeps its room.
#[derive(Debug, Default)]
pub(crate) struct Track {
    /// What the fields asked for hold, each field's values side by side in the order of the layers.
    pub held: Vec<Held>,
    /// The runs of layers the world has the item in, each to before its last.
    pub there: Vec<(u16, u16)>,
    state: State,
}

impl Track {
    /// `item` as `read` has it, of its fields those `want` asks for.
    pub fn of<R: Read>(&mut self, read: &R, item: ItemId, want: impl Fn(NameId) -> bool) {
        const OPEN: u16 = u16::MAX;
        let Self { held, there, state } = self;
        held.clear();
        there.clear();
        let layers = read.annals().layers.len();
        let close = |held: &mut Vec<Held>, name: Option<NameId>, at: u16| {
            let mut empty = false;
            for h in held.iter_mut().rev().filter(|h| h.until == OPEN) {
                if name.is_none_or(|n| n == h.name) {
                    h.until = at;
                    empty |= h.from == at;
                }
            }
            // What a layer sets twice stands as it last says.
            if empty {
                held.retain(|h| h.from < h.until);
            }
        };
        read.fold_item(item, layers.saturating_sub(1), state, &mut |e| match e {
            Event::Set { was, now } if want(now.name) => {
                if was.is_some_and(|w| w.value == now.value) {
                    return;
                }
                if was.is_some() {
                    close(held, Some(now.name), now.layer);
                }
                held.push(Held {
                    name: now.name,
                    from: now.layer,
                    until: OPEN,
                    value: now.value,
                });
            }
            Event::Unset {
                name,
                was: Some(_),
                layer,
                ..
            } if want(name) => close(held, Some(name), layer),
            Event::Removed { layer, .. } => {
                close(held, None, layer);
                if let Some(run) = there.last_mut() {
                    run.1 = layer;
                }
                there.retain(|r| r.0 < r.1);
            }
            Event::Made { layer } => match there.last_mut() {
                Some(run) if run.1 == layer => run.1 = OPEN,
                _ => there.push((layer, OPEN)),
            },
            _ => {}
        });
        let end = layer_place(layers);
        held.iter_mut()
            .filter(|h| h.until == OPEN)
            .for_each(|h| h.until = end);
        there
            .iter_mut()
            .filter(|r| r.1 == OPEN)
            .for_each(|r| r.1 = end);
        held.sort_unstable_by_key(|h| (h.name, h.from));
    }

    /// `item` as it stands at layer `at` alone, as if no other were.
    pub fn at_layer<R: Read>(
        &mut self,
        read: &R,
        item: ItemId,
        at: usize,
        want: impl Fn(NameId) -> bool,
    ) {
        self.held.clear();
        self.there.clear();
        read.fold_item(item, at, &mut self.state, &mut |_| {});
        if !self.state.present {
            return;
        }
        let from = layer_place(at);
        self.there.push((from, from + 1));
        let fields = self.state.fields.iter().filter(|f| want(f.name));
        self.held.extend(fields.map(|f| Held {
            name: f.name,
            from,
            until: from + 1,
            value: f.value,
        }));
    }

    /// The months the item is there.
    pub fn months(&self) -> Months {
        let mut out = Months::default();
        self.there.iter().for_each(|r| out.add(r.0, r.1));
        out
    }

    /// What the field `name` holds at layer `at`.
    pub fn at(&self, name: NameId, at: u16) -> Option<ValueId> {
        self.held
            .iter()
            .find(|h| h.name == name && h.from <= at && at < h.until)
            .map(|h| h.value)
    }
}
