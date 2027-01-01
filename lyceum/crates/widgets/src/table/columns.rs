//! A table's columns as the person arranged them: their order, their widths, the hidden ones, and
//! the first few that stay in view.

use serde::{Deserialize, Serialize};

use super::Column;

/// How narrow a column gets.
pub(super) const NARROWEST: f32 = 24.0;
/// How wide a column gets when it is fitted to what is in it.
pub(super) const WIDEST: f32 = 480.0;

/// How a person arranged a table's columns. Kept between starts by the program; a column it
/// doesn't know yet, or no longer knows, does no harm.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Columns {
    /// Every column in the order it is shown in.
    list: Vec<Kept>,
    /// How many of the shown ones, from the left, stay in view.
    stuck: usize,
}

/// One column.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    key: String,
    width: f32,
    hidden: bool,
    /// Its place among the table's own columns.
    #[serde(skip)]
    index: usize,
}

impl Columns {
    /// Nothing arranged yet, with the first `stuck` columns staying in view.
    #[must_use]
    pub fn stuck(stuck: usize) -> Self {
        Self {
            list: Vec::new(),
            stuck,
        }
    }

    /// Made to agree with the table's columns: new ones take their place beside their neighbor,
    /// and ones it no longer has are forgotten.
    pub(super) fn agree(&mut self, columns: &[Column<'_>]) {
        let same = self.list.len() == columns.len()
            && self
                .list
                .iter()
                .all(|k| columns.get(k.index).is_some_and(|c| *c.key == *k.key));
        if same {
            return;
        }
        let place = |key: &str| columns.iter().position(|c| *c.key == *key);
        self.list.retain_mut(|k| match place(&k.key) {
            Some(i) => {
                k.index = i;
                true
            }
            None => false,
        });
        for (index, c) in columns.iter().enumerate() {
            if self.list.iter().any(|k| k.index == index) {
                continue;
            }
            let after = index
                .checked_sub(1)
                .and_then(|before| self.list.iter().position(|k| k.index == before));
            let at = after.map_or(if index == 0 { 0 } else { self.list.len() }, |i| i + 1);
            self.list.insert(
                at,
                Kept {
                    key: c.key.to_string(),
                    width: c.width,
                    hidden: c.aside,
                    index,
                },
            );
        }
        self.stuck = self.stuck.min(self.shown().count());
    }

    /// The shown columns in order: their place among the table's own, and their width.
    pub(super) fn shown(&self) -> impl Iterator<Item = (usize, f32)> + '_ {
        self.list
            .iter()
            .filter(|k| !k.hidden)
            .map(|k| (k.index, k.width.max(NARROWEST)))
    }

    /// Every column in order: its place among the table's own, and whether it is shown.
    pub(super) fn all(&self) -> impl Iterator<Item = (usize, bool)> + '_ {
        self.list.iter().map(|k| (k.index, !k.hidden))
    }

    /// How many of the shown ones stay in view.
    pub(super) fn stuck_now(&self) -> usize {
        self.stuck
    }

    /// The first `count` shown columns stay in view.
    pub(super) fn stick(&mut self, count: usize) {
        self.stuck = count.min(self.shown().count());
    }

    /// Makes a column this wide. Says whether it is another width than it had.
    pub(super) fn set_width(&mut self, index: usize, width: f32) -> bool {
        let Some(k) = self.list.iter_mut().find(|k| k.index == index) else {
            return false;
        };
        let was = std::mem::replace(&mut k.width, width.max(NARROWEST));
        k.width != was
    }

    /// Shows or hides a column. The last shown one stays.
    pub(super) fn show(&mut self, index: usize, show: bool) {
        if !show && self.shown().count() <= 1 {
            return;
        }
        let at = self.shown().position(|(i, _)| i == index);
        if at.is_some() == show {
            return;
        }
        if let Some(k) = self.list.iter_mut().find(|k| k.index == index) {
            k.hidden = !show;
        }
        match at {
            Some(at) if !show && at < self.stuck => self.stuck -= 1,
            _ => {}
        }
        if show {
            let now = self.shown().position(|(i, _)| i == index);
            if now.is_some_and(|n| n < self.stuck) {
                self.stuck += 1;
            }
        }
    }

    /// Moves the shown column `from` so that it stands before the shown column `to` (their
    /// number to stand last). One brought among those that stay in view stays too.
    pub(super) fn go(&mut self, from: usize, to: usize) {
        if to == from || to == from + 1 {
            return;
        }
        let spots: Vec<usize> = (0..self.list.len())
            .filter(|i| !self.list[*i].hidden)
            .collect();
        let Some(&at) = spots.get(from) else { return };
        let before = spots.get(to).map(|i| self.list[*i].index);
        let moved = self.list.remove(at);
        let place = before
            .and_then(|b| self.list.iter().position(|k| k.index == b))
            .unwrap_or(self.list.len());
        self.list.insert(place, moved);
        if from < self.stuck && to > self.stuck {
            self.stuck -= 1;
        } else if from >= self.stuck && to < self.stuck {
            self.stuck += 1;
        }
    }

    /// The columns as the table brings them.
    pub(super) fn put_back(&mut self, columns: &[Column<'_>], stuck: usize) {
        *self = Self::stuck(stuck);
        self.agree(columns);
    }

    /// Whether the person arranged anything.
    pub(super) fn is_arranged(&self, columns: &[Column<'_>], stuck: usize) -> bool {
        let mut plain = Self::default();
        plain.put_back(columns, stuck);
        *self != plain
    }
}
