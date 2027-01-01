//! What a month did to a landblock: how much of its ground lies or is otherwise, and what stands on
//! it by the files alone, by the records of the month and of the one before it.

use dereth_assets::{CellLandblock, Decode, LandblockInfo};
use dereth_primitives::DataId;

use crate::index::Did;
use crate::month::Month;
use crate::pair::File;

/// How many of something are new, otherwise and gone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub new: usize,
    pub changed: usize,
    pub gone: usize,
}

impl Tally {
    /// How many there are in all.
    #[must_use]
    pub const fn all(self) -> usize {
        self.new + self.changed + self.gone
    }

    /// Of what stood `before` and stands `now`. What no longer stands as it did, where something
    /// else does, was changed.
    fn between<T: PartialEq>(before: &[T], now: &[T]) -> Self {
        let mut left: Vec<&T> = now.iter().collect();
        let mut gone = 0;
        for one in before {
            match left.iter().position(|n| *n == one) {
                Some(i) => {
                    left.swap_remove(i);
                }
                None => gone += 1,
            }
        }
        let changed = gone.min(left.len());
        Self {
            new: left.len() - changed,
            changed,
            gone: gone - changed,
        }
    }

    fn add(&mut self, other: Self) {
        self.new += other.new;
        self.changed += other.changed;
        self.gone += other.gone;
    }
}

/// What a month did to a landblock, or to several.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LandDid {
    /// Of how many corners of its ground the height, the kind of ground, the road and what grows
    /// there are others.
    pub heights: usize,
    pub kinds: usize,
    pub roads: usize,
    pub growth: usize,
    /// The buildings, and the other things the files stand on its land.
    pub buildings: Tally,
    pub objects: Tally,
    pub rooms: Tally,
    /// Its ground, or what stands on it, is written otherwise, and how isn't known here.
    pub ground: bool,
    pub stands: bool,
}

impl LandDid {
    /// Whether its ground is another.
    #[must_use]
    pub const fn is_ground(&self) -> bool {
        self.ground || self.heights + self.kinds + self.roads + self.growth > 0
    }

    /// Whether something else stands on its land.
    #[must_use]
    pub const fn is_stands(&self) -> bool {
        self.stands || self.buildings.all() + self.objects.all() > 0
    }

    /// Whether anything of it is on the land; its rooms aren't.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.is_ground() || self.is_stands()
    }

    /// Whether nothing is another. Many a record is written otherwise and says the same: a
    /// landblock got a list of what stands on it, with nothing in it.
    #[must_use]
    pub const fn is_nothing(&self) -> bool {
        !self.is_open() && self.rooms.all() == 0
    }

    /// Takes in what was done to another landblock.
    pub fn add(&mut self, other: &Self) {
        self.heights += other.heights;
        self.kinds += other.kinds;
        self.roads += other.roads;
        self.growth += other.growth;
        self.buildings.add(other.buildings);
        self.objects.add(other.objects);
        self.rooms.add(other.rooms);
        self.ground |= other.ground;
        self.stands |= other.stands;
    }

    /// What `did`, of the file of the land, says of the landblock `block`; told from the files of
    /// the month `now` and of the one `before` it, as far as those are here.
    #[must_use]
    pub fn of(did: &Did, block: u16, months: Option<(&Month, &Month)>) -> Self {
        let first = u32::from(block) << 16;
        let within = |all: &crate::Numbers| all.within(first | 0x100, first | 0xFFFD);
        let has = |id: u32| {
            let all = [&did.new, &did.changed, &did.gone];
            all.iter().any(|n| n.has(DataId(id)))
        };
        let mut out = Self {
            rooms: Tally {
                new: within(&did.new),
                changed: within(&did.changed),
                gone: within(&did.gone),
            },
            ..Self::default()
        };
        let (land, info) = (first | 0xFFFF, first | 0xFFFE);
        if has(land) {
            match months.and_then(|(b, n)| Some((read(b, land)?, read(n, land)?))) {
                Some((b, n)) => out.ground(&b, &n),
                None => out.ground = true,
            }
        }
        if has(info) {
            // A landblock nothing stands on has no such record.
            let stood = |m: &Month| match read::<LandblockInfo>(m, info) {
                Some(i) => Some((i.buildings, i.objects)),
                None => (!m.has(File::Cell, DataId(info))).then(Default::default),
            };
            match months.and_then(|(b, n)| Some((stood(b)?, stood(n)?))) {
                Some((b, n)) => {
                    out.buildings = Tally::between(&b.0, &n.0);
                    out.objects = Tally::between(&b.1, &n.1);
                }
                None => out.stands = true,
            }
        }
        out
    }

    /// Counts the corners that are others in `now` than in `before`.
    fn ground(&mut self, before: &CellLandblock, now: &CellLandblock) {
        for x in 0..9 {
            for y in 0..9 {
                let i = x * 9 + y;
                self.heights += usize::from(before.height[i] != now.height[i]);
                self.roads += usize::from(before.road(x, y) != now.road(x, y));
                let kinds = (before.terrain_type(x, y), now.terrain_type(x, y));
                self.kinds += usize::from(kinds.0 != kinds.1);
                let growth = (before.scene_type(x, y), now.scene_type(x, y));
                self.growth += usize::from(growth.0 != growth.1);
            }
        }
        // A finer ground may be another between its corners.
        self.ground |= before.dense != now.dense;
    }
}

/// The record `id` of the land in the files of `month`.
fn read<T: Decode>(month: &Month, id: u32) -> Option<T> {
    let bytes = month.read(File::Cell, DataId(id))?;
    T::decode_payload_in(month.era(), DataId(id), &bytes).ok()
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what the editor says a month did to the land)
    use super::*;

    #[test]
    fn what_stands_elsewhere_was_changed_and_the_rest_is_new_or_gone() {
        let between = |b: &[u8], n: &[u8]| {
            let s = Tally::between(b, n);
            [s.new, s.changed, s.gone]
        };
        assert_eq!(between(b"abc", b"cab"), [0, 0, 0]);
        assert_eq!(between(b"abc", b"abd"), [0, 1, 0]);
        assert_eq!(between(b"ab", b"abcd"), [2, 0, 0]);
        assert_eq!(between(b"aab", b"a"), [0, 0, 2]);
        assert_eq!(between(b"aab", b"cd"), [0, 2, 1]);
    }

    #[test]
    fn a_landblock_is_told_by_its_records_alone_where_the_files_arent_here() {
        let all = |ids: &[u32]| ids.iter().copied().map(DataId).collect();
        let did = Did {
            new: all(&[0x0102_0100, 0x0102_0101, 0x0103_0100]),
            changed: all(&[0x0102_FFFF, 0x0103_FFFE]),
            gone: all(&[0x0102_0150]),
        };
        let of = |block| LandDid::of(&did, block, None);
        let one = of(0x0102);
        assert_eq!((one.rooms.new, one.rooms.gone), (2, 1));
        assert!(one.ground && !one.stands && one.is_open());
        let other = of(0x0103);
        assert!(!other.ground && other.stands && other.rooms.all() == 1);
        assert_eq!(of(0x0104), LandDid::default());
        assert!(!of(0x0104).is_open());
        let mut both = one;
        both.add(&other);
        assert_eq!(both.rooms.new, 3);
        assert!(both.ground && both.stands);
    }
}
