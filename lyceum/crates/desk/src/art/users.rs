//! What uses each of the artwork of a world's own: the things of its months that name it, and the
//! other artwork that is made with it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use dereth_artwork::records::{Located, NewRecord, RecordRef, Target};
use dereth_artwork::symbol::Kind;
use lyceum_annals::brought::Place;
use lyceum_annals::{ItemId, Read as _};

use super::{symbol, Own, Sort};
use crate::doer::Picture;
use crate::page::records;

/// What uses one of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Users {
    /// The things that name it in some month, and the fields they do it in.
    pub things: BTreeSet<ItemId>,
    pub fields: BTreeSet<String>,
    /// The other artwork that names it.
    pub art: Vec<Own>,
    /// The files that name it with what is none of that, by their paths in their packs.
    pub files: BTreeSet<String>,
}

impl Users {
    pub fn is_empty(&self) -> bool {
        self.things.is_empty() && self.art.is_empty() && self.files.is_empty()
    }
}

/// Which one of them it is: the file it is in, and its name there among those of its sort.
pub(crate) type Which = (Place, Sort, String);

/// All of it, by what is used.
pub(crate) type Used = HashMap<Which, Users>;

/// What one of them is for the game: its own record, and those that only it is made with.
struct Made {
    records: BTreeSet<usize>,
    symbols: BTreeSet<(Kind, String)>,
    ids: BTreeSet<u32>,
}

/// What a new record is called in the whole world.
fn called(r: &Located<NewRecord>) -> Option<(Kind, String)> {
    match r.item.target() {
        Target::New(symbol) => Some((r.item.kind(), symbol.clone())),
        Target::Replace(_) => None,
    }
}

/// What uses each of the artwork that `picture` has. Every month is looked at from the first that has
/// any, so it is no question for a frame.
pub(crate) fn of(picture: &Picture) -> Used {
    let view = picture.view();
    let all = &picture.art().all;
    let laid = picture.own();
    let records: Vec<&Located<NewRecord>> = laid.own.records().collect();
    let mut by_name: BTreeMap<(Kind, String), Vec<usize>> = BTreeMap::new();
    for (i, r) in records.iter().enumerate() {
        if let Some(called) = called(r) {
            by_name.entry(called).or_default().push(i);
        }
    }
    let file = |o: &Own| view.pack(o.place.pack).dir.join(&o.place.path);
    let begins = |o: &Own| {
        let kind = Kind::parse(o.sort.row().1)?;
        let symbol = symbol(&view.pack(o.place.pack).name, &o.name);
        let found = by_name.get(&(kind, symbol))?;
        let file = file(o);
        found.iter().copied().find(|i| records[*i].at.file == file)
    };
    let first: Vec<Option<usize>> = all.iter().map(begins).collect();
    let tops: HashSet<usize> = first.iter().flatten().copied().collect();
    let numbers = view.numbers();
    let made = |first: usize| {
        let at = &records[first].at;
        // One row can make many: the parts of a model, and what is on them.
        let mut its: BTreeSet<usize> = (0..records.len())
            .filter(|i| records[*i].at == *at)
            .collect();
        let mut open: Vec<usize> = its.iter().copied().collect();
        while let Some(i) = open.pop() {
            for (kind, name) in records[i].item.references() {
                let RecordRef::Symbol(name) = name else {
                    continue;
                };
                for more in by_name.get(&(kind, name.clone())).into_iter().flatten() {
                    let helps = records[*more].at.file == at.file && !tops.contains(more);
                    if helps && its.insert(*more) {
                        open.push(*more);
                    }
                }
            }
        }
        let symbols: BTreeSet<(Kind, String)> =
            its.iter().filter_map(|i| called(records[*i])).collect();
        let id = |(kind, name): &(Kind, String)| numbers.get(kind.name())?.get(name).copied();
        let ids = symbols.iter().filter_map(id).collect();
        Made {
            records: its,
            symbols,
            ids,
        }
    };
    // What is borrowed is made of no rows here: it is the records its row names.
    let lent = |o: &Own| {
        let (lent, pack) = (o.lent.as_ref()?, &view.pack(o.place.pack).name);
        let name = |kind: &Kind| (*kind, symbol(pack, &o.name));
        Some(Made {
            records: BTreeSet::new(),
            symbols: lent.ids.keys().map(name).collect(),
            ids: lent.ids.values().copied().collect(),
        })
    };
    let made: Vec<Option<Made>> = (first.iter().zip(all))
        .map(|(f, o)| f.map(made).or_else(|| lent(o)))
        .collect();
    let mut out: Vec<Users> = all.iter().map(|_| Users::default()).collect();
    for (n, m) in made.iter().enumerate() {
        let Some(m) = m else { continue };
        let names = |r: &NewRecord| {
            let like = r.like().is_some_and(|id| m.ids.contains(&id.raw()));
            like || r.references().into_iter().any(|(kind, name)| match name {
                RecordRef::Symbol(name) => m.symbols.contains(&(kind, name.clone())),
                RecordRef::Id(id) => m.ids.contains(&id.raw()),
            })
        };
        for (i, r) in records.iter().enumerate() {
            if m.records.contains(&i) || !names(&r.item) {
                continue;
            }
            let has = |of: &Option<Made>| of.as_ref().is_some_and(|o| o.records.contains(&i));
            let mut owners = (0..all.len())
                .filter(|o| *o != n && has(&made[*o]))
                .peekable();
            if owners.peek().is_none() {
                let name = r.at.file.file_name().unwrap_or_default();
                out[n].files.insert(name.to_string_lossy().into_owned());
            }
            for o in owners {
                if !out[n].art.contains(&all[o]) {
                    out[n].art.push(all[o].clone());
                }
            }
        }
    }
    let mut by_id: HashMap<u32, Vec<usize>> = HashMap::new();
    for (n, m) in made.iter().enumerate() {
        for id in m.iter().flat_map(|m| &m.ids) {
            by_id.entry(*id).or_default().push(n);
        }
    }
    let since = all.iter().map(|o| usize::from(o.place.layer)).min();
    for at in since.into_iter().flat_map(|s| s..=picture.world.last()) {
        for (id, by) in records::users(picture, at, &|id| by_id.contains_key(&id)) {
            for n in &by_id[&id] {
                for (item, field) in &by {
                    out[*n].things.insert(*item);
                    out[*n].fields.insert(view.name(*field).to_owned());
                }
            }
        }
    }
    let which = |o: &Own| (o.place.clone(), o.sort, o.name.clone());
    all.iter().map(which).zip(out).collect()
}
