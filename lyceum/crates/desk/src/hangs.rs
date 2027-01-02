//! What hangs over the ground, or sinks into it, since an update of the world's own changed the land
//! under it. A placement says how high it is, and keeps to that.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use lyceum_annals::stands::own;
use lyceum_annals::{ItemId, Read as _, Timeline, Turn, Val, View, What};
use lyceum_dats::{Months, State};
use lyceum_stage::{buildings_at, Heights};
use rayon::prelude::*;
use toml::Value;

use crate::doer::Picture;
use crate::files::{with_last, Of};
use crate::job::Slot;
use crate::own_land::is_own;
use crate::panel::Now;
use crate::thing::value;

/// How far from the ground something may be and still stand on it, in meters: nearly nothing is on
/// it to the hair, and what is farther away stands on something else, or flies.
const ON: f64 = 0.5;
/// How much higher or lower the ground has to be for anyone to see it.
const SEEN: f64 = 0.1;

/// Something that doesn't stand on the ground any more.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hang {
    pub item: ItemId,
    /// How far it is above where it would stand, in meters; below, when that is less than nought.
    pub by: f64,
    /// How high it would stand.
    to: f64,
    /// The update that changed the ground there last.
    pub since: usize,
}

/// Which placements stood on the ground when it was looked at last, by what they are called and their
/// month: where each was, and how far from the ground. What is put on a hill that is then made lower,
/// all in one update, is known by nothing else. It is kept as long as the window is open.
#[derive(Clone, Debug, Default)]
pub(crate) struct Stood(Arc<Mutex<Seen>>);

/// Where each was and how far from the ground, by its name and the month.
type Seen = HashMap<(String, String), ([f64; 3], f64)>;

/// The question: the picture, the month, and which land the months have, and how many were made.
type Key = (u64, usize, u64, usize);

/// Those of the month that is worked in, looked up when they are asked for.
#[derive(Debug, Default)]
pub(crate) struct Hangs {
    all: RefCell<Slot<Key, Arc<Vec<Hang>>>>,
    stood: Stood,
}

impl Hangs {
    /// With what is known of before the world was read again.
    pub fn new(stood: &Stood) -> Self {
        Self {
            stood: stood.clone(),
            ..Self::default()
        }
    }

    /// Looks where everything stands, when there are files that tell it: as the land is now is how
    /// it is known later that it changed.
    pub fn look(&self, now: &Now<'_>) {
        if now.files.there().is_some() {
            let _ = self.get(now);
        }
    }

    /// All of them in the month that is worked in: nothing until that is known, or where no land is
    /// the world's own. Those of before the last change, until it is taken in.
    pub fn get(&self, now: &Now<'_>) -> Option<Arc<Vec<Hang>>> {
        if !is_own(&now.world.annals, now.at) {
            return None;
        }
        let months = now.files.months(now)?;
        let laid = now.files.lay(now);
        let key = (now.picture.revision, now.at, laid, months.made());
        let (picture, stood) = (Arc::clone(now.picture), self.stood.clone());
        let mut all = self.all.borrow_mut();
        all.want(now.jobs, &key, move || {
            Arc::new(of(&picture, &months, key.1, &stood).unwrap_or_default())
        });
        let there = all.key().is_some_and(|k| k.1 == now.at);
        all.get().filter(|_| there).cloned()
    }

    /// Those of `items` that don't stand on the ground any more.
    pub fn among(&self, now: &Now<'_>, items: &[ItemId]) -> Vec<ItemId> {
        let all = self.get(now).unwrap_or_default();
        let all = all.iter().map(|h| h.item);
        all.filter(|i| items.contains(i)).collect()
    }

    /// Stands those of `items` on the ground that don't any more, each as far from it as it was.
    pub fn put(&self, now: &Now<'_>, items: &[ItemId]) {
        let Some(all) = self.get(now) else { return };
        let all = all.iter().filter(|h| items.contains(&h.item));
        let view = now.view();
        let mut all: Vec<What> = all.filter_map(|h| act(&view, h, now.at)).collect();
        match all.len() {
            0 => {}
            1 => now.act(all.remove(0), true),
            _ => now.act(What::Several(all), true),
        }
    }
}

/// What stands `hang` on the ground in the month at `at`.
fn act(view: &View<'_>, hang: &Hang, at: usize) -> Option<What> {
    let [_, point, _] = view.annals.schema.stands(view.kind_of(hang.item))?;
    let state = view.state(hang.item, at);
    let was = value(view, &state, point)?;
    let mut to: Vec<Value> = was.list()?.iter().map(Val::to_toml).collect();
    *to.get_mut(2)? = Value::Float((hang.to * 1e3).round() / 1e3 + 0.0);
    Some(What::Set {
        item: view.item_name(hang.item).to_owned(),
        fields: vec![Turn {
            field: point.to_owned(),
            was: Some(was.to_toml()),
            now: Some(Value::Array(to)),
            since: None,
        }],
    })
}

/// How high the ground is somewhere, from a month on.
type Run = (usize, f64);

/// Those in the month at `at`; nothing while files are missing that tell it. No question for a frame.
fn of(picture: &Picture, months: &Months, at: usize, stood: &Stood) -> Option<Vec<Hang>> {
    let known = stood.0.lock().map(|all| all.clone()).unwrap_or_default();
    let view = picture.view();
    let annals = view.annals;
    let first = annals.layers.iter().rposition(|l| l.others)?;
    let mut blocks: BTreeSet<u16> = BTreeSet::new();
    let mut changes = vec![first];
    for month in first + 1..=at {
        let all = annals.landblocks(month);
        if !all.is_empty() {
            changes.push(month);
        }
        // A corner belongs to all landblocks that meet there.
        blocks.extend(all.iter().flat_map(|l| around(l.block)));
    }
    if changes.len() == 1 {
        return Some(Vec::new());
    }
    // Nobody else asks for the files of the months between.
    let lacks = changes.iter().filter(|m| months.state(**m) != State::Own);
    let lacks: Vec<usize> = lacks.copied().collect();
    if !lacks.is_empty() {
        months.want(&[with_last(at), lacks].concat());
        return None;
    }
    let blocks: Vec<u16> = blocks.into_iter().collect();
    let read = |month: &usize| {
        let files = Of(months.own(*month).ok()??);
        let heights = Heights::of(&files, &blocks)?;
        Some((*month, heights, files))
    };
    let grounds: Vec<(usize, Heights, Of)> = changes.iter().map(read).collect::<Option<_>>()?;
    let month = annals.layers.get(at)?.id.clone();
    let kinds = (0..annals.schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
    let kinds = kinds.filter(|k| annals.schema.stands(*k).is_some());
    let mut items: Vec<ItemId> = kinds.flat_map(|k| annals.of_kind(k)).copied().collect();
    let made = view.draft.made(annals);
    items.extend(made.filter(|i| annals.schema.stands(view.kind_of(*i)).is_some()));
    let one = |item: &ItemId| {
        let point = own(&view, *item, at).filter(|p| !p.is_inside())?;
        let block = point.block();
        blocks.binary_search(&block).ok()?;
        // LINT-OK: places are floats of this size in the game.
        #[allow(clippy::cast_possible_truncation)]
        let [x, y] = [point.at[0], point.at[1]].map(|v| v as f32);
        let mut runs: Vec<Run> = Vec::new();
        for (month, heights, _) in &grounds {
            let z = f64::from(heights.at(block, x, y)?);
            if runs.last().is_none_or(|r| (r.1 - z).abs() > 1e-3) {
                runs.push((*month, z));
            }
        }
        let (since, now) = *runs.last()?;
        let name = (view.item_name(*item).to_owned(), month.clone());
        let stood = known.get(&name).filter(|k| k.0 == point.at).map(|k| k.1);
        let [_, field, _] = annals.schema.stands(view.kind_of(*item))?;
        let life = Timeline::of(&view, *item, at);
        let put = usize::from(life.at(view.name_id(field)?, at)?.layer);
        let z = point.at[2];
        let off = match stood {
            Some(off) => Some(off).filter(|off| (z - now - off).abs() > SEEN),
            None => {
                let before = put.checked_sub(1).and_then(|m| own(&view, *item, m));
                let before = before.filter(|b| b.at[..2] == point.at[..2]);
                hangs(&runs, put, z, before.map(|b| b.at[2]))
            }
        };
        // A door stays in its doorway: what is at a building goes with that, and it stands where it
        // did.
        let stays = |_: &f64| {
            let k = grounds.iter().position(|g| g.0 == since).unwrap_or(0);
            let (Some(before), Some(last)) = (k.checked_sub(1), grounds.last()) else {
                return false;
            };
            // LINT-OK: as above.
            #[allow(clippy::cast_possible_truncation)]
            let at = [x, y, z as f32];
            let now = buildings_at(&last.2, block, at);
            let was = || buildings_at(&grounds[before].2, block, at);
            !now.is_empty() && was().iter().any(|b| now.iter().any(|n| n.is(b)))
        };
        let off = off.filter(|off| !stays(off));
        let hang = off.map(|off| Hang {
            item: *item,
            by: z - now - off,
            to: now + off,
            since,
        });
        let off = stood.or(Some(z - now).filter(|off| hang.is_none() && off.abs() <= ON));
        Some((hang, off.map(|off| (name, (point.at, off)))))
    };
    let all: Vec<_> = items.par_iter().filter_map(one).collect();
    let (hang, on): (Vec<_>, Vec<_>) = all.into_iter().unzip();
    if let Ok(mut all) = stood.0.lock() {
        all.retain(|name, _| name.1 != month);
        all.extend(on.into_iter().flatten());
    }
    Some(hang.into_iter().flatten().collect())
}

/// The landblock `block` and those beside it.
fn around(block: u16) -> impl Iterator<Item = u16> {
    let [x, y] = block.to_be_bytes();
    let run = |v: u8| v.saturating_sub(1)..=v.saturating_add(1);
    run(x).flat_map(move |x| run(y).map(move |y| u16::from_be_bytes([x, y])))
}

/// How far what is at the height `z` since the month `put` was from the ground when it stood there,
/// which was as high as `runs` say: nothing when it stands on the ground as it is now too, or never
/// did. Before `put` it was `before` high on the same spot, if it was there.
fn hangs(runs: &[Run], put: usize, z: f64, before: Option<f64>) -> Option<f64> {
    let ((since, now), earlier) = runs.split_last()?;
    let nearest = |all: &[Run], z: f64| {
        let off = all.iter().map(|r| z - r.1).filter(|off| off.abs() <= ON);
        off.min_by(|a, b| a.abs().total_cmp(&b.abs()))
    };
    // The ground it was put on, or in an update that changed it then, maybe the one before.
    let from = earlier.iter().rposition(|r| r.0 < put).unwrap_or(0);
    let off = nearest(&earlier[from..], z);
    let (off, seen) = match put.cmp(since) {
        Ordering::Less => (off, SEEN),
        // What was put there in the same update may have been put on the new ground already, which
        // is to be seen only roughly. What was on the ground and is only higher or lower since was
        // put on it as it was for a while.
        Ordering::Equal => {
            let was = before.and_then(|z| nearest(&earlier[from..], z));
            (off.or(was), ON + SEEN)
        }
        // What was put there later was put on this one.
        Ordering::Greater => return None,
    };
    let off = off.filter(|_| (z - now).abs() > seen)?;
    ((z - now - off).abs() > SEEN).then_some(off)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what the editor says hangs over changed ground)
    use super::hangs;

    /// How far it is from where it would stand, in centimeters, when it was `before` high before.
    fn since(runs: &[(usize, f64)], put: usize, z: f64, before: Option<f64>) -> Option<i64> {
        let now = runs.last().expect("there is ground").1;
        // LINT-OK: some meters.
        #[allow(clippy::cast_possible_truncation)]
        let cm = |v: f64| (v * 100.0).round() as i64;
        hangs(runs, put, z, before).map(|off| cm(z - now - off))
    }

    fn by(runs: &[(usize, f64)], put: usize, z: f64) -> Option<i64> {
        since(runs, put, z, None)
    }

    #[test]
    fn what_stood_on_the_ground_hangs_or_sinks_where_an_update_moved_it() {
        let lowered = [(3, 20.0), (4, 17.0)];
        let raised = [(3, 20.0), (4, 23.0)];
        assert_eq!(by(&lowered, 1, 20.0), Some(300));
        assert_eq!(by(&raised, 1, 20.3), Some(-300));
        // It would be as far from the new ground as it was from the old.
        let off = hangs(&raised, 1, 20.3, None).expect("it sinks");
        assert!((off - 0.3).abs() < 1e-9);
        // What stood on a roof, or flew, still does; and where the ground is as it was, all do.
        assert_eq!(by(&lowered, 1, 25.0), None);
        assert_eq!(by(&[(3, 20.0)], 1, 20.0), None);
        // A change nobody sees is none.
        assert_eq!(by(&[(3, 20.0), (4, 20.05)], 1, 20.0), None);
    }

    #[test]
    fn what_was_put_on_the_new_ground_stands_there() {
        let all = [(3, 20.0), (4, 20.4), (6, 15.0)];
        assert_eq!(by(&all, 7, 15.0), None);
        // In the update that changed it, before it did and after.
        assert_eq!(by(&all, 6, 20.4), Some(540));
        assert_eq!(by(&all, 6, 15.3), None);
        // A later one lowered it once more.
        assert_eq!(by(&all, 4, 20.4), Some(540));
        assert_eq!(by(&all[..2], 4, 20.4), None);
        assert_eq!(by(&all[..2], 1, 20.0), Some(-40));
    }

    #[test]
    fn what_was_put_on_ground_that_the_same_update_changed_again_hangs() {
        let all = [(3, 20.0), (4, 18.0)];
        // It was on the ground before, and was put on this one when that was at twenty-four.
        assert_eq!(since(&all, 4, 24.0, Some(20.0)), Some(600));
        assert_eq!(since(&all, 4, 18.0, Some(20.0)), None);
        // What was on a roof is somewhere else now, and nobody knows on what.
        assert_eq!(since(&all, 4, 24.0, Some(27.0)), None);
        assert_eq!(since(&all, 4, 24.0, None), None);
    }
}
