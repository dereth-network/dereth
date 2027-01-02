//! The land a map is drawn over: the month's own data files, or the nearest there are until they
//! are made, and what there is to say of them.

use std::sync::Arc;

use dereth_primitives::asset::ContainerEra;
use dereth_primitives::DataId;
use lyceum_dats::{Differ, File, Month, Months, State, Whose};
use lyceum_stage::{Changed as Others, Files, Stage};

use super::changed::Changed;
use crate::draw;
use crate::files::{
    self, both_here, both_of, here, lack, lack_borrowed, with_last, Laid, Of, Said,
};
use crate::job::Slot;
use crate::own_land;
use crate::panel::Now;

/// The land of the map.
#[derive(Debug, Default)]
pub(super) struct Ground {
    /// The month that is worked in, and the one whose land is shown.
    works: Option<usize>,
    at: usize,
    /// The files for a month, and what was here when they were asked for.
    given: Slot<Laid, Given>,
    shown: Option<Arc<Month>>,
    /// The land a month changed, by whether it was known what it did, and whether its files and
    /// those of the month before are here to tell more.
    changed: Slot<(usize, bool, bool, u64), Changed>,
    /// Those that are marked: a month's, or none.
    marked: Option<usize>,
    /// How many rooms a dungeon says it has, and how many of them the files that are shown lack.
    rooms: Slot<(u16, Laid), (u32, u32)>,
    /// The same of a landblock of which it isn't known yet whether it is a dungeon.
    may_be: Slot<(u16, Laid), (u32, u32)>,
}

/// The files a month is shown with.
#[derive(Debug)]
struct Given {
    files: Result<(Arc<Month>, Whose), String>,
    /// The ones that were shown when these were asked for, and what these have otherwise.
    than: Option<(Arc<Month>, Others)>,
}

impl Given {
    fn of(months: &Months, at: usize, shown: Option<Arc<Month>>) -> Self {
        let mut out = Self {
            files: months.nearest(at),
            than: None,
        };
        if let (Ok((new, _)), Some(shown)) = (&mut out.files, shown) {
            let differ = shown.differs(new);
            if differ.as_ref().is_some_and(Differ::is_empty) {
                *new = shown;
            } else if let Some(Differ { portal, cell, .. }) = differ {
                out.than = Some((shown, Others { portal, cell }));
            }
        }
        out
    }
}

/// The view of the world begins with no land.
pub(super) fn none() -> Arc<dyn Files> {
    Arc::new(Nothing)
}

impl Ground {
    /// The world is put on the graphics card anew, and knows no land yet.
    pub fn renew(&mut self) {
        (self.shown, self.marked) = (None, None);
    }

    /// Has `stage` stand on the land of the month that is worked in: its own when that is here,
    /// which is made otherwise if it can be, and the nearest there is until then. With `before`
    /// it is that of the month before, when that is here.
    pub fn follow(&mut self, now: &Now<'_>, before: bool, stage: &mut Stage) {
        let Some(months) = now.files.months(now) else {
            return;
        };
        let last = now.at.checked_sub(1);
        if self.works.replace(now.at) != Some(now.at) {
            months.want(&with_last(now.at));
        }
        let last = last.filter(|at| before && months.state(*at) == State::Own);
        let at = last.unwrap_or(now.at);
        self.at = at;
        let key = (here(&months, at), now.files.lay(now));
        let (its, shown) = (Arc::clone(&months), self.shown.clone());
        self.given
            .want(now.jobs, &key, move || Given::of(&its, at, shown));
        if !self.given.has(&key) {
            return;
        }
        let Some(Given {
            files: Ok((new, _)),
            than,
        }) = self.given.get()
        else {
            return;
        };
        let is = |other: &Arc<Month>| Arc::ptr_eq(other, new);
        if self.shown.as_ref().is_some_and(is) {
            return;
        }
        let files = Arc::new(Of(Arc::clone(new)));
        let same = |t: &&(Arc<Month>, Others)| {
            (self.shown.as_ref()).is_some_and(|shown| Arc::ptr_eq(&t.0, shown))
        };
        match than.as_ref().filter(same) {
            Some((_, changed)) => stage.change(files, changed),
            None => stage.read(files),
        }
        self.shown = Some(Arc::clone(new));
    }

    /// The land the month worked in changed in the files; nothing until that is known.
    pub fn changed(&mut self, now: &Now<'_>) -> Option<&Changed> {
        // The first month is where the files begin, and no change of any.
        let months = now.files.months(now).filter(|_| now.at > 0)?;
        let index = months.index();
        let own = own_land::is_own(&now.world.annals, now.at);
        let is_known = own || index.month(now.at).is_some();
        let _ = now.files.lay(now);
        let here = both_here(&months, now.at);
        let key = (now.at, is_known, here, now.files.land());
        let world = Arc::clone(&now.picture.world);
        let new = self.changed.want(now.jobs, &key, move || {
            if own {
                return own_land::changed(&world.annals, &months, key.0).0;
            }
            let Some(did) = index.month(key.0) else {
                return Changed::default();
            };
            let both = both_of(&months, key.0);
            let both = both.as_ref().map(|(b, n)| (&**b, &**n));
            Changed::of(did.of(File::Cell), both)
        });
        if new {
            self.marked = None;
        }
        let known = self.changed.key().is_some_and(|k| k.0 == now.at && k.1);
        self.changed.get().filter(|_| known)
    }

    /// Marks the landblocks the month changed, or none.
    pub fn mark(&mut self, now: &Now<'_>, on: bool, stage: &mut Stage) {
        let which = (on && self.changed(now).is_some()).then_some(now.at);
        if self.marked == which {
            return;
        }
        let blocks = self.changed.get().filter(|_| which.is_some());
        stage.mark_land(blocks.into_iter().flat_map(|c| c.blocks.iter().copied()));
        self.marked = which;
    }

    /// How many rooms the dungeon `block` says it has, and how many of them are missing from the
    /// files that are shown.
    pub fn rooms(&mut self, now: &Now<'_>, block: u16) -> Option<(u32, u32)> {
        let month = Arc::clone(self.shown.as_ref()?);
        let key = (block, *self.given.key()?);
        self.rooms.want(now.jobs, &key, move || month.rooms(block));
        self.rooms.get().copied().filter(|_| self.rooms.has(&key))
    }

    /// Whether the landblock `block` has rooms that aren't a house's on its land, by the files that
    /// are shown; nothing until that is known.
    pub fn is_dungeon(&mut self, now: &Now<'_>, stage: &Stage, block: u16) -> Option<bool> {
        let Some(month) = self.shown.clone() else {
            let there = now.files.there();
            let waits = now.files.are_given() && (there.is_none() || self.is_behind(now.files));
            return (!waits).then_some(false);
        };
        let key = (block, *self.given.key()?);
        self.may_be.want(now.jobs, &key, move || month.rooms(block));
        let (says, _) = self.may_be.get().filter(|_| self.may_be.has(&key))?;
        // Which rooms are a house's isn't known before all is read.
        let first = u32::from(block) << 16 | 0x100;
        (!stage.busy()).then(|| *says > 0 && !stage.is_housed(first))
    }

    /// Whether there is something to do before the land is what it is to be.
    pub fn is_behind(&self, files: &files::Files) -> bool {
        let Some(months) = files.there() else {
            return false;
        };
        let key = (here(&months, self.at), files.laid());
        self.works.is_some() && !self.given.has(&key) && !self.given.is_broken(&key)
    }

    /// Whose land it is and how the month's own is to be had, when this isn't its own.
    pub fn says(&self, now: &Now<'_>) -> Option<Said> {
        const NONE: &str = "No terrain available, so only placements are shown";
        let only = |words: String| Some(Said { words, act: None });
        if !now.files.are_given() {
            return only(NONE.to_owned());
        }
        let months = now.files.there()?;
        if matches!(months.state(now.at), State::NoLand | State::Never(_)) && months.is_own_land() {
            let said = lack(&months, now.at, now.month(now.at))?;
            let words = draw::capital(&said.words);
            return Some(Said { words, ..said });
        }
        let given = self.given.get()?;
        if self.at != now.at {
            return only(format!("Terrain as of {}", now.month(self.at)));
        }
        let of = match &given.files {
            Ok((_, Whose::Own)) => return lack_borrowed(&months, now.at, now.month(now.at)),
            Ok((_, Whose::Month(at))) => format!("Showing the terrain of {}", now.month(*at)),
            Ok((_, Whose::Pair(ContainerEra::Classic))) => {
                "Showing the last terrain before Throne of Destiny".to_owned()
            }
            Ok((_, Whose::Pair(ContainerEra::Modern))) => {
                "Showing the final retail terrain".to_owned()
            }
            Err(why) => format!("{NONE}. Error: {why}"),
        };
        let of = match (&given.files, months.state(now.at)) {
            (Err(_), State::NoPair { .. }) => NONE.to_owned(),
            _ => of,
        };
        let Some(lack) = lack(&months, now.at, now.month(now.at)) else {
            return only(of);
        };
        let words = match months.state(now.at) {
            State::Making { .. } => format!("{of}. {}", lack.words),
            _ => format!("{of}. {}", draw::capital(&lack.words)),
        };
        let act = lack.act;
        Some(Said { words, act })
    }
}

/// Data files with nothing in them.
struct Nothing;

impl Files for Nothing {
    fn portal(&self, _: DataId) -> Option<Vec<u8>> {
        None
    }

    fn cell(&self, _: DataId) -> Option<Vec<u8>> {
        None
    }

    fn era(&self, _: DataId) -> ContainerEra {
        ContainerEra::Modern
    }

    fn cell_era(&self) -> ContainerEra {
        ContainerEra::Modern
    }
}
