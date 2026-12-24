//! Saved positions use matching rooms when the layout still exists. A landing
//! gives a group of removed rooms one place to rejoin the world.

use super::Held;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
enum Adjustment {
    Shift([i16; 3]),
    At([i16; 3]),
}

/// An inclusive range of interior cells in one block. A source has no
/// adjustment. A destination either translates coordinates or replaces them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Rooms {
    first: u32,
    last: u32,
    adjustment: Adjustment,
}

impl Rooms {
    pub(super) fn parse(text: &str) -> Option<Self> {
        fn cell(text: &str) -> Option<u32> {
            if text.len() != 8 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            u32::from_str_radix(text, 16).ok()
        }

        let mut fields = text.split_whitespace();
        let range = fields.next()?;
        let (start, end) = range.split_once('-').unwrap_or((range, range));
        let adjustment = match fields.next() {
            None => Adjustment::Shift([0; 3]),
            Some(mode) => {
                let mut meters = || fields.next()?.parse::<i16>().ok();
                let xyz = [meters()?, meters()?, meters()?];
                match mode {
                    "shift" => Adjustment::Shift(xyz),
                    "at" => Adjustment::At(xyz),
                    _ => return None,
                }
            }
        };
        let rooms = Self {
            first: cell(start)?,
            last: cell(end)?,
            adjustment,
        };
        (fields.next().is_none() && rooms.valid()).then_some(rooms)
    }

    fn valid(self) -> bool {
        self.first <= self.last
            && self.first >> 16 == self.last >> 16
            && self.first & 0xffff >= 0x100
            && self.last & 0xffff < 0xfffe
    }

    pub(super) fn check_target(self, other: Self) -> Result<(), String> {
        if !self.valid()
            || !other.valid()
            || self == other
            || self.adjustment != Adjustment::Shift([0; 3])
        {
            return Err("expected a range of rooms and a different destination".into());
        }
        match other.adjustment {
            Adjustment::At(_) if other.first != other.last => {
                Err("a landing is in one room".into())
            }
            Adjustment::Shift(_) if self.last - self.first != other.last - other.first => {
                Err("a move needs an equal number of rooms".into())
            }
            _ => Ok(()),
        }
    }

    /// All cells that a position could move to in this range.
    pub fn cells(self) -> std::ops::RangeInclusive<u32> {
        self.first..=self.last
    }

    /// Map one position between two checked ranges. Entries outside this
    /// source range, including outdoor positions, have no destination here.
    #[must_use]
    pub fn relocate(self, to: Self, cell: u32, point: [f32; 3]) -> Option<(u32, [f32; 3])> {
        if !self.cells().contains(&cell) {
            return None;
        }
        match to.adjustment {
            Adjustment::Shift(delta) => {
                let cell = to.first.checked_add(cell - self.first)?;
                Some((
                    cell,
                    std::array::from_fn(|n| point[n] + f32::from(delta[n])),
                ))
            }
            Adjustment::At(at) => Some((to.first, at.map(f32::from))),
        }
    }
}

impl std::fmt::Display for Rooms {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "rooms {:08X}", self.first)?;
        if self.last != self.first {
            write!(f, "-{:08X}", self.last)?;
        }
        match self.adjustment {
            Adjustment::Shift([0, 0, 0]) => Ok(()),
            Adjustment::Shift([x, y, z]) => write!(f, " shift {x} {y} {z}"),
            Adjustment::At([x, y, z]) => write!(f, " at {x} {y} {z}"),
        }
    }
}

/// A saved position can match at most one move in its layer.
///
/// # Errors
/// Two source ranges overlap.
pub fn check_room_sources(items: impl IntoIterator<Item = Held>) -> Result<(), String> {
    let mut ranges: Vec<_> = items
        .into_iter()
        .filter_map(|v| match v {
            Held::Rooms(rooms) => Some(rooms),
            _ => None,
        })
        .collect();
    ranges.sort_unstable();
    for pair in ranges.windows(2) {
        if pair[0].last >= pair[1].first {
            return Err(format!("{} and {} overlap", pair[0], pair[1]));
        }
    }
    Ok(())
}
