//! A world's own experience table: `[[experience]]` rows (the highest level, and whole lists of
//! raise costs) and `[[level]]` rows (one level's experience and skill credits), applied over the
//! experience table ([`XpTable`], `0x0E000018`) the files hold. A world builder compiles a world's
//! rows into the table it writes, and a server lays the table it serves from the rows a world's
//! pack carries: both apply them here, so the two make the same table of the same rows.
//!
//! ```toml
//! [[experience]]
//! max_level = 50               # the highest level: the curve is cut there, or grows to it
//! attribute = [0, 110, 277]    # whole lists of raise costs: attribute, vital, trained, specialized
//!
//! [[level]]
//! level = 2
//! xp = 1000                    # the experience to reach it
//! credits = 1                  # the skill credits it gives
//! ```
//!
//! A level the cap adds needs a `[[level]]` row giving its experience, and no level may take less
//! experience than the one below it.

use std::collections::BTreeSet;

use crate::tables::XpTable;

/// The experience table's record.
pub const XP_TABLE: u32 = 0x0E00_0018;

/// The raise-cost lists an `[[experience]]` row can give whole, by their names.
pub const LISTS: [&str; 4] = ["attribute", "vital", "trained", "specialized"];

/// One `[[experience]]` row: the highest level, and whole lists of raise costs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExperienceRow {
    pub max_level: Option<u32>,
    /// Each of [`LISTS`] the row gives.
    pub lists: [Option<Vec<u32>>; 4],
}

/// One `[[level]]` row: a level's experience and the skill credits it gives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelRow {
    pub level: u32,
    pub xp: Option<u64>,
    pub credits: Option<u32>,
}

/// A row of the experience table: an `[[experience]]` or a `[[level]]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XpRow {
    Table(ExperienceRow),
    Level(LevelRow),
}

fn number<T: TryFrom<i64>>(v: &toml::Value) -> Option<T> {
    v.as_integer().and_then(|i| T::try_from(i).ok())
}

impl ExperienceRow {
    /// The row an `[[experience]]` table writes; its `prov` is not the table's.
    ///
    /// # Errors
    /// A key the table has no field for, or a value of the wrong kind.
    pub fn from_toml(t: &toml::Table) -> Result<Self, String> {
        let mut r = Self::default();
        for (k, v) in t {
            match k.as_str() {
                "max_level" => {
                    r.max_level = Some(number(v).ok_or("the max_level is a number")?);
                }
                "prov" => {}
                k => {
                    let i = LISTS
                        .iter()
                        .position(|l| *l == k)
                        .ok_or_else(|| format!("the experience table has no field {k:?}"))?;
                    r.lists[i] = Some(
                        v.as_array()
                            .and_then(|a| a.iter().map(number).collect())
                            .ok_or_else(|| format!("the {k} costs are a list of numbers"))?,
                    );
                }
            }
        }
        Ok(r)
    }
}

impl LevelRow {
    /// The row a `[[level]]` table writes; its `prov` is not the table's.
    ///
    /// # Errors
    /// A key a level has no field for, a value of the wrong kind, or no level.
    pub fn from_toml(t: &toml::Table) -> Result<Self, String> {
        let mut r = Self::default();
        let mut level = None;
        for (k, v) in t {
            match k.as_str() {
                "level" => level = Some(number(v).ok_or("a level is a number")?),
                "xp" => r.xp = Some(number(v).ok_or("a level's xp is a number")?),
                "credits" => r.credits = Some(number(v).ok_or("a level's credits are a number")?),
                "prov" => {}
                k => return Err(format!("a level has no field {k:?}")),
            }
        }
        r.level = level.ok_or("a level row names its level")?;
        if r.level == 0 {
            return Err("levels count from 1".into());
        }
        Ok(r)
    }
}

impl XpRow {
    /// The `[[experience]]` rows of a records file, then its `[[level]]` rows, each in the order
    /// it writes them; its other rows are other tables'.
    ///
    /// # Errors
    /// A file that is not TOML, or a row that does not read, said with its place among them.
    pub fn read_file(text: &str) -> Result<Vec<Self>, String> {
        let file: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        let mut out = Vec::new();
        for kind in ["experience", "level"] {
            let Some(rows) = file.get(kind) else {
                continue;
            };
            let rows = rows
                .as_array()
                .ok_or_else(|| format!("{kind} is a list of rows, [[{kind}]]"))?;
            for (n, r) in rows.iter().enumerate() {
                let t = r
                    .as_table()
                    .ok_or_else(|| format!("a [[{kind}]] row is a table"))?;
                let row = if kind == "experience" {
                    ExperienceRow::from_toml(t).map(Self::Table)
                } else {
                    LevelRow::from_toml(t).map(Self::Level)
                };
                out.push(row.map_err(|e| format!("{kind} row {}: {e}", n + 1))?);
            }
        }
        Ok(out)
    }
}

impl XpTable {
    /// The highest level.
    #[must_use]
    pub fn max_level(&self) -> usize {
        self.level_xp.len().saturating_sub(1)
    }

    /// Cut the curve at level `max`, or grow it to it, each new level's experience and credits 0
    /// until a level row gives them.
    pub fn set_max_level(&mut self, max: u32) {
        let n = usize::try_from(max).unwrap_or(usize::MAX).saturating_add(1);
        self.level_xp.resize(n, 0);
        self.level_credits.resize(n, 0);
    }

    /// Set list `name` ([`LISTS`]) to `costs`.
    pub fn set_costs(&mut self, name: &str, costs: &[u32]) {
        let list = match name {
            "attribute" => &mut self.attribute_xp,
            "vital" => &mut self.vital_xp,
            "trained" => &mut self.trained_xp,
            "specialized" => &mut self.specialized_xp,
            _ => return,
        };
        list.clone_from(&costs.to_vec());
    }

    /// Set level `level`'s experience, when `xp` is given, and its credits, when `credits` is.
    ///
    /// # Errors
    /// A level past the highest.
    pub fn set_level(
        &mut self,
        level: u32,
        xp: Option<u64>,
        credits: Option<u32>,
    ) -> Result<(), String> {
        let n = usize::try_from(level).unwrap_or(usize::MAX);
        if n >= self.level_xp.len() {
            return Err(format!(
                "level {level} is past the highest level, {}",
                self.max_level()
            ));
        }
        if let Some(xp) = xp {
            self.level_xp[n] = xp;
        }
        if let Some(c) = credits {
            self.level_credits[n] = c;
        }
        Ok(())
    }

    /// Whether the curve stands: every level from `old_len` up (those a cap added) was given its
    /// experience (`given`), and no level takes less experience than the one below it.
    ///
    /// # Errors
    /// The first level that doesn't, with what is wrong.
    pub fn check_curve(
        &self,
        old_len: usize,
        given: &BTreeSet<usize>,
    ) -> Result<(), (usize, String)> {
        for n in old_len..self.level_xp.len() {
            if !given.contains(&n) {
                return Err((
                    n,
                    format!("level {n} is new: a [[level]] row gives its experience"),
                ));
            }
        }
        for n in 2..self.level_xp.len() {
            if self.level_xp[n] < self.level_xp[n - 1] {
                return Err((
                    n,
                    format!(
                        "level {n} takes less experience ({}) than level {} ({})",
                        self.level_xp[n],
                        n - 1,
                        self.level_xp[n - 1]
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Apply `rows` as a world builder does when no two set one field otherwise: the highest
    /// level first (the last row's that names one), then each list and level in order; then the
    /// curve checked.
    ///
    /// # Errors
    /// A level past the highest, or a curve that doesn't stand.
    pub fn apply_xp_rows(&mut self, rows: &[XpRow]) -> Result<(), String> {
        let old_len = self.level_xp.len();
        if let Some(max) = rows.iter().rev().find_map(|r| match r {
            XpRow::Table(e) => e.max_level,
            XpRow::Level(_) => None,
        }) {
            self.set_max_level(max);
        }
        let mut given = BTreeSet::new();
        for r in rows {
            match r {
                XpRow::Table(e) => {
                    for (name, list) in LISTS.iter().zip(&e.lists) {
                        if let Some(costs) = list {
                            self.set_costs(name, costs);
                        }
                    }
                }
                XpRow::Level(l) => {
                    self.set_level(l.level, l.xp, l.credits)?;
                    if l.xp.is_some() {
                        given.insert(usize::try_from(l.level).unwrap_or(usize::MAX));
                    }
                }
            }
        }
        self.check_curve(old_len, &given).map_err(|(_, e)| e)
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the experience rows a world builder and a server share)
    use super::*;
    use dereth_primitives::DataId;

    fn table() -> XpTable {
        XpTable {
            id: DataId(XP_TABLE),
            attribute_xp: vec![0, 110, 277],
            vital_xp: vec![0, 70],
            trained_xp: vec![0, 50],
            specialized_xp: vec![0, 100],
            level_xp: vec![0, 0, 1000, 2500],
            level_credits: vec![0, 0, 1, 1],
        }
    }

    #[test]
    fn rows_cut_or_grow_the_curve_and_set_levels_and_lists() {
        let mut t = table();
        let rows = XpRow::read_file(
            "[[level]]\nlevel = 4\nxp = 5000\ncredits = 2\n\n[[experience]]\nmax_level = 4\nvital = [0, 60, 120]\n",
        )
        .expect("rows");
        t.apply_xp_rows(&rows).expect("they apply");
        assert_eq!(t.max_level(), 4);
        assert_eq!(t.level_xp, [0, 0, 1000, 2500, 5000]);
        assert_eq!(t.level_credits, [0, 0, 1, 1, 2]);
        assert_eq!(t.vital_xp, [0, 60, 120]);
        assert_eq!(t.attribute_xp, [0, 110, 277], "a list no row gives stands");

        let mut cut = table();
        cut.apply_xp_rows(&XpRow::read_file("[[experience]]\nmax_level = 2\n").unwrap())
            .expect("cut");
        assert_eq!(cut.level_xp, [0, 0, 1000]);
    }

    #[test]
    fn a_curve_that_does_not_stand_is_refused_and_says_why() {
        for (text, said) in [
            ("[[experience]]\nmax_level = 5\n", "level 4 is new"),
            (
                "[[level]]\nlevel = 3\nxp = 900\n",
                "level 3 takes less experience (900) than level 2",
            ),
            (
                "[[level]]\nlevel = 9\nxp = 1\n",
                "past the highest level, 3",
            ),
        ] {
            let e = table()
                .apply_xp_rows(&XpRow::read_file(text).expect(text))
                .expect_err(text);
            assert!(e.contains(said), "{e}");
        }
        for (text, said) in [
            ("[[level]]\nlevel = 0\nxp = 1\n", "count from 1"),
            ("[[level]]\nxp = 1\n", "names its level"),
            ("[[experience]]\nluck = [1]\n", "no field \"luck\""),
        ] {
            let e = XpRow::read_file(text).expect_err(text);
            assert!(e.contains(said), "{e}");
        }
    }
}
