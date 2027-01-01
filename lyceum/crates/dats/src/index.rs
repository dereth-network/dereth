//! What each month of a world changed in the data files: the numbers of the records it was the first
//! to have, had otherwise, or had no more. Nothing of the records themselves, so the index of a
//! world is small, and whoever has it needs no data file to say when a thing first came.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use dereth_primitives::DataId;

use crate::month::Month;
use crate::packed::{self, Reader, Writer};
use crate::pair::File;

const MAGIC: [u8; 8] = *b"ly-indx2";

/// Records by their numbers, in runs of numbers that follow each other.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Numbers {
    /// The first and the last of each run.
    runs: Vec<(u32, u32)>,
}

impl Numbers {
    /// Whether `id` is among them.
    #[must_use]
    pub fn has(&self, id: DataId) -> bool {
        let after = self.runs.partition_point(|r| r.0 <= id.raw());
        after > 0 && id.raw() <= self.runs[after - 1].1
    }

    /// All of them, in order.
    pub fn iter(&self) -> impl Iterator<Item = DataId> + '_ {
        self.runs.iter().flat_map(|r| r.0..=r.1).map(DataId)
    }

    /// How many of them are from `first` to `last`.
    #[must_use]
    pub fn within(&self, first: u32, last: u32) -> usize {
        let from = self.runs.partition_point(|r| r.1 < first);
        let runs = self.runs[from..].iter().take_while(|r| r.0 <= last);
        runs.map(|r| (r.1.min(last) - r.0.max(first)) as usize + 1)
            .sum()
    }

    /// How many there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.runs.iter().map(|r| (r.1 - r.0) as usize + 1).sum()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    fn write(&self, w: &mut Writer) {
        w.column(self.runs.iter().map(|r| r.0));
        w.column(self.runs.iter().map(|r| r.1 - r.0));
    }

    fn read(r: &mut Reader) -> Option<Self> {
        let (first, more) = (r.column()?, r.column()?);
        let runs = first.iter().zip(&more);
        let runs: Vec<(u32, u32)> = runs
            .map(|(&first, &more)| Some((first, first.checked_add(more)?)))
            .collect::<Option<_>>()?;
        let sound = first.len() == more.len() && runs.is_sorted_by(|a, b| a.1 < b.0);
        sound.then_some(Self { runs })
    }
}

impl FromIterator<DataId> for Numbers {
    /// Of numbers in order.
    fn from_iter<I: IntoIterator<Item = DataId>>(all: I) -> Self {
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for id in all {
            match runs.last_mut() {
                Some(run) if id.raw() - run.1 <= 1 => run.1 = id.raw(),
                _ => runs.push((id.raw(), id.raw())),
            }
        }
        Self { runs }
    }
}

/// What a month changed in one of its files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Did {
    pub new: Numbers,
    pub changed: Numbers,
    pub gone: Numbers,
}

impl Did {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.new.is_empty() && self.changed.is_empty() && self.gone.is_empty()
    }
}

/// What a month changed in its files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    files: [Did; 3],
    /// Whether its files are of another layout than those of the month before: nearly every record
    /// is written anew then, and only landblocks, which are written alike in both, are told to have
    /// changed.
    pub anew: bool,
}

impl Changes {
    #[must_use]
    pub const fn of(&self, file: File) -> &Did {
        &self.files[file as usize]
    }

    /// What `now` has otherwise than `before`, the month before it; all it has when it is the first.
    #[must_use]
    pub fn between(before: Option<&Month>, now: &Month) -> Self {
        let Some(before) = before else {
            return Self {
                files: File::ALL.map(|file| Did {
                    new: now.all(file).collect(),
                    ..Did::default()
                }),
                anew: false,
            };
        };
        if let Some(differ) = before.differs(now) {
            let of = |file: File, ids: &[DataId]| {
                let such = |had: bool, has: bool| -> Numbers {
                    let is =
                        |id: &DataId| before.has(file, *id) == had && now.has(file, *id) == has;
                    ids.iter().copied().filter(is).collect()
                };
                Did {
                    new: such(false, true),
                    changed: such(true, true),
                    gone: such(true, false),
                }
            };
            return Self {
                files: [
                    of(File::Portal, &differ.portal),
                    of(File::Cell, &differ.cell),
                    of(File::Local, &differ.local),
                ],
                anew: false,
            };
        }
        let of = |file: File| {
            let land = |id: &DataId| file == File::Cell && id.raw() & 0xFFFF == 0xFFFF;
            Did {
                new: now.all(file).filter(|id| !before.has(file, *id)).collect(),
                changed: now
                    .all(file)
                    .filter(|id| land(id) && before.has(file, *id))
                    .filter(|id| before.read(file, *id) != now.read(file, *id))
                    .collect(),
                gone: before.all(file).filter(|id| !now.has(file, *id)).collect(),
            }
        };
        Self {
            files: File::ALL.map(of),
            anew: true,
        }
    }
}

/// What every month of a world changed in its files, as far as it is known.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    /// For each month the digest of what its files are made from, and what it changed: nothing
    /// where that isn't known. A month whose files nobody can make has no digest: it is passed
    /// over, and what it changed is told of the next that has one.
    months: Vec<(String, Option<Changes>)>,
    /// The records the world brings of its own, each with the first month that has it. They are of
    /// no file of the game, and are never saved.
    brought: Arc<BTreeMap<u32, usize>>,
    /// How often what the world brings was given.
    given: usize,
}

impl Index {
    /// Of months whose files are known by these digests, in order, each with what it changed when
    /// that is known.
    #[must_use]
    pub fn new(months: Vec<(String, Option<Changes>)>) -> Self {
        Self {
            months,
            ..Self::default()
        }
    }

    /// What the month at `at` changed, when that is known.
    #[must_use]
    pub fn month(&self, at: usize) -> Option<&Changes> {
        self.months.get(at)?.1.as_ref()
    }

    /// Takes in what the month at `at` changed.
    pub(crate) fn learn(&mut self, at: usize, did: Changes) {
        if let Some(month) = self.months.get_mut(at) {
            month.1 = Some(did);
        }
    }

    /// How many months it knows.
    #[must_use]
    pub fn known(&self) -> usize {
        self.months.iter().filter(|m| m.1.is_some()).count()
    }

    /// Another whenever it may answer otherwise than before.
    #[must_use]
    pub fn version(&self) -> (usize, usize) {
        (self.known(), self.given)
    }

    /// Takes in which records the world brings of its own.
    pub(crate) fn bring(&mut self, brought: BTreeMap<u32, usize>) {
        self.brought = Arc::new(brought);
        self.given += 1;
    }

    /// The runs of months whose files had the record `id` of `file`, each from its first month to
    /// before its last; nothing unless it is known of every month what it changed. One whose files
    /// nobody can make is taken to have had what the month before it had; of a world all of whose
    /// months are such, nothing is known.
    #[must_use]
    pub fn had(&self, file: File, id: DataId) -> Option<Vec<(usize, usize)>> {
        if let (File::Portal, Some(&first)) = (file, self.brought.get(&id.raw())) {
            return Some(vec![(first, self.months.len())]);
        }
        let mut runs = Vec::new();
        let mut since = None;
        let made = self
            .months
            .iter()
            .enumerate()
            .filter(|m| !m.1 .0.is_empty());
        made.clone().next()?;
        for (at, (_, did)) in made {
            let did = did.as_ref()?.of(file);
            if did.new.has(id) {
                since = Some(at);
            } else if did.gone.has(id) {
                runs.extend(since.take().map(|from| (from, at)));
            }
        }
        runs.extend(since.map(|from| (from, self.months.len())));
        Some(runs)
    }

    /// The index in the file at `path`, for months whose files are now known by `digests`: what a
    /// month changed is known only while it and the last before it are made as they were.
    #[must_use]
    pub fn open(path: &Path, digests: &[String]) -> Option<Self> {
        let mut r = Reader::open(path, MAGIC)?;
        let count = r.number()? as usize;
        // A month and the last before it, by which what it changed is known.
        let both = |before: &mut String, digest: &str| {
            let last = before.clone();
            if !digest.is_empty() {
                digest.clone_into(before);
            }
            (last, digest.to_owned())
        };
        let mut before = String::new();
        let mut known = std::collections::HashMap::new();
        for _ in 0..count.min(1 << 16) {
            let digest = r.text()?;
            let did = match r.number()? {
                0 => None,
                how => {
                    let mut one = || {
                        Some(Did {
                            new: Numbers::read(&mut r)?,
                            changed: Numbers::read(&mut r)?,
                            gone: Numbers::read(&mut r)?,
                        })
                    };
                    Some(Changes {
                        files: [one()?, one()?, one()?],
                        anew: how == 2,
                    })
                }
            };
            known.insert(both(&mut before, &digest), did);
        }
        let mut before = String::new();
        let months = digests.iter().map(|digest| {
            let did = known.remove(&both(&mut before, digest)).flatten();
            (digest.clone(), did.filter(|_| !digest.is_empty()))
        });
        Some(Self::new(months.collect()))
    }

    /// Writes it into the file at `path`, whose folder is made when it isn't there.
    ///
    /// # Errors
    /// A file that can't be written.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut w = Writer::new();
        w.number(u32::try_from(self.months.len()).unwrap_or(0));
        for (digest, did) in &self.months {
            w.text(digest);
            let Some(did) = did else {
                w.number(0);
                continue;
            };
            w.number(1 + u32::from(did.anew));
            for file in &did.files {
                file.new.write(&mut w);
                file.changed.write(&mut w);
                file.gone.write(&mut w);
            }
        }
        packed::put(path, &w.finish(MAGIC)?)
    }

    /// What it knows, and beside it what `other` knows, of the same months.
    #[must_use]
    pub fn with(mut self, other: Self) -> Self {
        for (mine, theirs) in self.months.iter_mut().zip(other.months) {
            if mine.1.is_none() && mine.0 == theirs.0 {
                mine.1 = theirs.1;
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what the editor knows of each month's data files)
    use dereth_dat::testing::ScratchDir;

    use super::*;

    fn numbers(all: &[u32]) -> Numbers {
        all.iter().copied().map(DataId).collect()
    }

    fn brings(all: &[u32]) -> Option<Changes> {
        let mut out = Changes::default();
        out.files[File::Portal as usize].new = numbers(all);
        Some(out)
    }

    #[test]
    fn numbers_know_who_is_among_them() {
        let n = numbers(&[3, 4, 5, 9, 11, 12]);
        assert_eq!((n.len(), n.runs.len()), (6, 3));
        let all: Vec<u32> = n.iter().map(DataId::raw).collect();
        assert_eq!(all, [3, 4, 5, 9, 11, 12]);
        for id in 0..15 {
            assert_eq!(n.has(DataId(id)), all.contains(&id), "{id}");
        }
        assert!(!Numbers::default().has(DataId(0)));
        for (first, last) in [(0, 2), (4, 11), (5, 9), (6, 8), (12, 20), (0, 99)] {
            let some = all.iter().filter(|a| (first..=last).contains(*a)).count();
            assert_eq!(n.within(first, last), some, "{first} to {last}");
        }
    }

    #[test]
    fn a_record_comes_with_a_month_and_goes_with_another() {
        let mut goes = brings(&[]).unwrap();
        goes.files[0].gone = numbers(&[7]);
        let months = vec![brings(&[1, 2]), brings(&[7]), Some(goes), brings(&[7, 9])];
        let digests = ["a", "b", "c", "d"].map(str::to_owned);
        let index = Index::new(digests.iter().cloned().zip(months).collect());
        let had = |id| index.had(File::Portal, DataId(id)).unwrap();
        assert_eq!(had(1), [(0, 4)]);
        assert_eq!(had(7), [(1, 2), (3, 4)]);
        assert_eq!((had(9), had(8)), (vec![(3, 4)], vec![]));
        assert_eq!(index.had(File::Cell, DataId(7)), Some(vec![]));

        let dir = ScratchDir::new("dats-index").unwrap();
        let path = dir.path().join("index");
        index.save(&path).unwrap();
        assert_eq!(Index::open(&path, &digests).as_ref(), Some(&index));
        // Another recipe for one month: what it did isn't known, nor what the next did to it.
        let other = ["a", "b2", "c", "d"].map(str::to_owned);
        let read = Index::open(&path, &other).unwrap();
        let known: Vec<bool> = (0..4).map(|m| read.month(m).is_some()).collect();
        assert_eq!(known, [true, false, false, true]);
        // And so it isn't known which months had a record.
        assert_eq!(read.had(File::Portal, DataId(1)), None);
        // A month whose files nobody can make any more is passed over: the next is told against
        // the last before it, and is known when it was.
        let gap = ["a", "", "c", "d"].map(str::to_owned);
        let mut told = Index::open(&path, &gap).unwrap();
        assert_eq!(told.known(), 2);
        told.learn(2, brings(&[8]).unwrap());
        told.save(&path).unwrap();
        let told = Index::open(&path, &gap).unwrap();
        assert_eq!(told.known(), 3);
        assert_eq!(told.had(File::Portal, DataId(1)), Some(vec![(0, 4)]));
        assert_eq!(told.had(File::Portal, DataId(8)), Some(vec![(2, 4)]));
        // Where nobody can make any month's, it isn't said that they never had a record.
        let none = Index::new(vec![(String::new(), None); 4]);
        assert_eq!(none.had(File::Portal, DataId(1)), None);
        // What is learned beside it fills the gaps.
        let mut whole = other.map(|d| (d, None)).to_vec();
        whole[1].1 = brings(&[7]);
        assert_eq!(read.with(Index::new(whole)).known(), 3);
        assert!(Index::open(&dir.path().join("none"), &digests).is_none());
    }
}
