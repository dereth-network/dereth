//! What things name of the client's data files, and the months whose files haven't got it: a model
//! that first comes in July 2005 is nothing a client of June 2003 can draw.
//!
//! The annals read no data file, and don't know which fields name a record of one. Whoever does
//! says so.

use rayon::prelude::*;

use crate::draft::View;
use crate::faults::{Fault, Wrong};
use crate::months::Months;
use crate::run::Read;
use crate::store::ItemId;
use crate::timeline::Timeline;
use crate::value::Val;

/// A record of the client's data files, by its number in the file it is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Record {
    Portal(u32),
    Cell(u32),
}

/// The record that a field, by its name, names with a value, and the months whose files have it;
/// nothing where it names none, or that isn't known.
pub type Had<'a> = &'a (dyn Fn(&str, Val<'_>) -> Option<(Record, Months)> + Sync);

impl Record {
    #[must_use]
    pub const fn id(self) -> u32 {
        match self {
            Self::Portal(id) | Self::Cell(id) => id,
        }
    }
}

/// The records `item` names in months whose files haven't got them, each as something wrong.
#[must_use]
pub fn missing<R: Read>(read: &R, item: ItemId, had: Had<'_>) -> Vec<Fault> {
    let layers = read.annals().layers.len();
    let until = u16::try_from(layers).unwrap_or(u16::MAX);
    let life = Timeline::of(read, item, layers.saturating_sub(1));
    let mut out: Vec<Fault> = Vec::new();
    for (name, steps) in &life.fields {
        let ends = steps.iter().skip(1).map(|s| s.layer).chain([until]);
        for (step, end) in steps.iter().zip(ends) {
            let value = step.value.map(|v| read.value(v));
            let Some((record, has)) = value.and_then(|v| had(read.name(*name), v)) else {
                continue;
            };
            let months = Months::run(step.layer, end).less(&has);
            if months.is_empty() {
                continue;
            }
            let wrong = Wrong::NotInFiles { record, has };
            let same = |f: &&mut Fault| f.field == Some(*name) && f.wrong == wrong;
            if let Some(fault) = out.iter_mut().find(same) {
                let all = std::mem::take(&mut fault.months);
                fault.months = all.or(&months);
                continue;
            }
            out.push(Fault {
                item,
                field: Some(*name),
                path: read.name(*name).to_owned(),
                wrong,
                months,
            });
        }
    }
    out
}

/// What is [`missing`] of `items` since the changes of `view`, and wasn't without them.
#[must_use]
pub fn missing_since(view: &View<'_>, items: &[ItemId], had: Had<'_>) -> Vec<Fault> {
    let since = items.par_iter().with_min_len(8).flat_map_iter(|item| {
        let was = missing(view.annals, *item, had);
        let now = missing(view, *item, had).into_iter();
        now.filter_map(move |mut f| {
            let same = |w: &&Fault| (w.field, &w.wrong) == (f.field, &f.wrong);
            if let Some(w) = was.iter().find(same) {
                f.months = f.months.less(&w.months);
            }
            (!f.months.is_empty()).then_some(f)
        })
    });
    since.collect()
}
