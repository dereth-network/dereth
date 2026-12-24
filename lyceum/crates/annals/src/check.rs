//! What folding finds wrong, or worth knowing, said as `dereth_pack::fold` says it, but for one
//! item at a time, so a change is checked as it is made.

use std::collections::BTreeSet;

use dereth_pack::conflict::{Claim, Conflict};
use dereth_pack::fold::{Drift, Finding};
use rayon::prelude::*;

use crate::compile::NONE;
use crate::run::{By, Event, Read, Standing, State};
use crate::store::{Annals, ItemId, NameId, RowId, ValueId};

/// What the layers' folds found: each with the place of the layer it is reported at.
pub type Findings = Vec<(u16, Finding)>;

/// A value as a report says it.
fn said<S: Read>(src: &S, v: ValueId) -> String {
    src.value(v).to_toml().to_string()
}

/// Turn what happened to `item` into what the fold finds of it. `acks` is given each
/// acknowledgement of a checkpoint's that something needed.
pub(crate) fn find<S: Read>(
    src: &S,
    item: ItemId,
    e: &Event,
    out: &mut Findings,
    acks: &mut BTreeSet<(u16, usize)>,
) {
    let annals = src.annals();
    let name = || src.item_name(item).to_owned();
    let at = |row: RowId| src.place_of(row);
    let known = |row: RowId| src.is_known(row);
    let field = |n: NameId| src.name(n).to_owned();
    // An edit of a layer below that a later one changes again.
    let mut shadow = |was: &Standing, whole: bool, n: u16, by: Option<RowId>| {
        if was.layer < n && !known(was.row) {
            out.push((
                was.layer,
                Finding::Shadowed {
                    item: name(),
                    field: (!whole).then(|| field(was.name)),
                    at: at(was.row),
                    by: annals.layers[usize::from(n)].id.clone(),
                    by_at: by.filter(|r| !known(*r)).map(at),
                },
            ));
        }
    };
    match e {
        Event::Made { .. } => {}
        Event::Set { was: None, .. } => {}
        Event::Set {
            was: Some(was),
            now,
        } => {
            if src.same(was.value, now.value) {
                if !known(now.row) {
                    out.push((
                        now.layer,
                        Finding::NoOp {
                            item: name(),
                            field: field(now.name),
                            at: at(now.row),
                        },
                    ));
                }
            } else {
                shadow(was, false, now.layer, Some(now.row));
            }
        }
        Event::Unset {
            name: f,
            was,
            layer,
            row,
        } => match was {
            Some(was) => shadow(was, false, *layer, Some(*row)),
            None if known(*row) => {}
            None => out.push((
                *layer,
                Finding::NoOp {
                    item: name(),
                    field: field(*f),
                    at: at(*row),
                },
            )),
        },
        Event::Removed { layer, row, had } => {
            // One report for each layer below whose edits the removal takes away.
            let mut had: Vec<&Standing> = had.iter().collect();
            had.sort_by(|a, b| src.name(a.name).cmp(src.name(b.name)));
            let mut seen = BTreeSet::new();
            for was in had {
                if was.layer < *layer && !known(was.row) && seen.insert(was.layer) {
                    shadow(was, true, *layer, *row);
                }
            }
        }
        Event::StaleRemoval { layer, row, since } => out.push((
            *layer,
            match since {
                Some(l) => Finding::GoneAlready {
                    item: name(),
                    at: at(*row),
                    since: annals.layers[usize::from(*l)].id.clone(),
                },
                None => Finding::StaleRemoval {
                    item: name(),
                    at: at(*row),
                },
            },
        )),
        Event::SetTwice { row, first } => {
            let (r, pack) = src.row(*row);
            out.push((
                r.layer,
                Finding::SetTwice {
                    item: name(),
                    pack: pack.to_owned(),
                    at: at(*row),
                    first: at(*first),
                },
            ));
        }
        Event::Clash {
            layer,
            name: f,
            rows,
            settled,
            ..
        } => {
            if *settled {
                return;
            }
            let claims = rows
                .iter()
                .map(|r| {
                    let (row, pack) = src.row(*r);
                    let (names, values) = src.fields(&row, *r);
                    let v = names
                        .iter()
                        .position(|n| *n == f.0)
                        .map_or(NONE, |i| values[i]);
                    if v == NONE {
                        Claim::new(pack, &at(*r), format!("removes its {}", field(*f)), "unset")
                    } else {
                        let text = said(src, ValueId(v));
                        Claim::new(
                            pack,
                            &at(*r),
                            format!("sets its {} to {text}", field(*f)),
                            text,
                        )
                    }
                })
                .collect();
            out.push((
                *layer,
                Finding::Conflict(Conflict {
                    what: format!("{} {}", name(), field(*f)),
                    landblocks: BTreeSet::new(),
                    place: None,
                    claims,
                }),
            ));
        }
        Event::Drift {
            layer,
            name: f,
            folded,
            known,
            settled,
        } => {
            if let Some(s) = settled {
                if let By::Ack(a) = s.by {
                    acks.insert((*layer, a));
                }
                return;
            }
            let side = |v: &Option<ValueId>| v.map(|v| said(src, v));
            out.push((
                *layer,
                Finding::Drift(match f {
                    Some(f) => Drift {
                        item: name(),
                        field: Some(field(*f)),
                        folded: side(folded),
                        snapshot: side(known),
                    },
                    None => Drift {
                        item: name(),
                        field: None,
                        folded: folded.map(|_| "it".to_owned()),
                        snapshot: known.map(|_| "it".to_owned()),
                    },
                }),
            ));
        }
    }
}

impl Annals {
    /// What the fold finds of every item through layer `to`, item by item, and then each
    /// acknowledgement of drift there isn't.
    #[must_use]
    pub fn check(&self, to: usize) -> Findings {
        let items: Vec<ItemId> = (0..crate::intern::small(self.len())).map(ItemId).collect();
        let runs: Vec<(Findings, BTreeSet<(u16, usize)>)> = items
            .par_chunks(4096)
            .map(|run| {
                let (mut out, mut acks) = (Findings::new(), BTreeSet::new());
                let mut state = State::default();
                for i in run {
                    self.fold_item(*i, to, &mut state, &mut |e| {
                        find(self, *i, &e, &mut out, &mut acks);
                    });
                }
                (out, acks)
            })
            .collect();
        let mut used = BTreeSet::new();
        let mut out = Findings::new();
        for (found, acks) in runs {
            out.extend(found);
            used.extend(acks);
        }
        for n in self.checkpoints.iter().filter(|n| usize::from(**n) <= to) {
            for (i, a) in self.layers[usize::from(*n)].acks.all.iter().enumerate() {
                if !used.contains(&(*n, i)) {
                    out.push((
                        *n,
                        Finding::StaleAck {
                            item: a.item.clone(),
                            field: a.field.clone(),
                            at: a.at.clone(),
                        },
                    ));
                }
            }
        }
        out
    }
}
