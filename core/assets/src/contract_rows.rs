//! A world's own contracts: `[[contract]]` rows, each setting fields of one contract of the
//! contract table ([`ContractTable`], `0x0E00001D`) or taking one out, applied over the table the
//! files hold. A world builder compiles a world's rows into the table it writes, and a server lays
//! the table it serves from the rows a world's pack carries: both read a row and apply it here, so
//! the two make the same table of the same rows.
//!
//! ```toml
//! [[contract]]
//! id = 2811                    # a contract by its number; a number the table lacks is a new one
//! name = "Beetles of Kehan"    # a new contract needs a name
//! description = "Orrin Dask pays for ten beetles killed in the fields."
//! progress = "%d of 10 beetles killed"
//! npc_start = "Orrin Dask"     # also npc_end
//! npc_start_at = { cell = 0x76970030, at = [84.0, 141.0, "ground"], heading = 90.0 }
//! started = "kill_beetle"      # the quest flags: stamped, started, finished, counter, timer, repeat
//! counter = "kill_beetle"
//! # also: npc_end_at, area_at; remove = true takes a contract out; prov is where it came from
//! ```
//!
//! A place is landblock meters in its cell, its height a number or `"ground"` (the terrain's, under
//! an outdoor cell), and a heading in degrees clockwise from north.

use dereth_primitives::{CellId, Frame, Position, Quat, Vec3};

use crate::tables::{Contract, ContractTable};

/// The contract table's record.
pub const CONTRACT_TABLE: u32 = 0x0E00_001D;

/// The strings of a contract by the names a world builder gives its fields, in the order the
/// record keeps them.
pub const STRING_FIELDS: [&str; 11] = [
    "name",
    "description",
    "progress",
    "npc-start",
    "npc-end",
    "stamped",
    "started",
    "finished",
    "counter",
    "timer",
    "repeat",
];

/// The places of a contract by the names a world builder gives its fields: who starts it, who
/// ends it, and where the quest is.
pub const PLACE_FIELDS: [&str; 3] = ["npc-start-at", "npc-end-at", "area-at"];

/// A row's key for each of [`STRING_FIELDS`].
const STRING_KEYS: [&str; 11] = [
    "name",
    "description",
    "progress",
    "npc_start",
    "npc_end",
    "stamped",
    "started",
    "finished",
    "counter",
    "timer",
    "repeat",
];

/// A row's key for each of [`PLACE_FIELDS`].
const PLACE_KEYS: [&str; 3] = ["npc_start_at", "npc_end_at", "area_at"];

/// A place's height: a number, or the ground's under an outdoor cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Height {
    At(f32),
    Ground,
}

/// A place a row names: a cell, landblock meters in it, a height and a heading in degrees
/// clockwise from north.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub cell: u32,
    pub x: f32,
    pub y: f32,
    pub z: Height,
    pub heading: f32,
}

/// A number of a row, whole or not.
fn number(v: &toml::Value) -> Option<f32> {
    match v {
        #[allow(clippy::cast_possible_truncation)]
        toml::Value::Float(f) => Some(*f as f32),
        #[allow(clippy::cast_precision_loss)]
        toml::Value::Integer(i) => Some(*i as f32),
        _ => None,
    }
}

impl Place {
    /// The place in cell `cell` at `at` (`[x, y, z]`, `z` a number or `"ground"`), facing
    /// `heading`.
    ///
    /// # Errors
    /// `at` that is not three numbers, the last of them `"ground"` or a number.
    pub fn new(cell: u32, at: &[toml::Value], heading: f32) -> Result<Self, String> {
        let [x, y, z] = at else {
            return Err("a place is [x, y, z]: landblock meters, z a height or \"ground\"".into());
        };
        let (Some(x), Some(y)) = (number(x), number(y)) else {
            return Err("a place's x and y are numbers".into());
        };
        let z = match z {
            toml::Value::String(s) if s == "ground" => Height::Ground,
            v => Height::At(
                number(v).ok_or_else(|| "a place's z is a number or \"ground\"".to_owned())?,
            ),
        };
        Ok(Self {
            cell,
            x,
            y,
            z,
            heading,
        })
    }

    /// The place as a row writes it: `{ cell = ..., at = [x, y, z], heading = ... }`.
    ///
    /// # Errors
    /// Anything but such a table.
    pub fn from_toml(v: &toml::Value) -> Result<Self, String> {
        let Some(t) = v.as_table() else {
            return Err("a place is { cell, at = [x, y, z], heading }".into());
        };
        if let Some(k) = t
            .keys()
            .find(|k| !["cell", "at", "heading"].contains(&k.as_str()))
        {
            return Err(format!("a place has no {k:?}"));
        }
        let cell = t
            .get("cell")
            .and_then(toml::Value::as_integer)
            .and_then(|c| u32::try_from(c).ok())
            .ok_or("a place's cell is a number")?;
        let at = t
            .get("at")
            .and_then(toml::Value::as_array)
            .ok_or("a place has at = [x, y, z]")?;
        let heading = match t.get("heading") {
            None => 0.0,
            Some(h) => number(h).ok_or("a place's heading is a number")?,
        };
        Self::new(cell, at, heading)
    }

    /// The place as a position, its height `"ground"` taken from `ground` (the cell, x and y; `None`
    /// where there is no ground).
    ///
    /// # Errors
    /// A place on no ground.
    pub fn position(
        &self,
        ground: &dyn Fn(u32, f32, f32) -> Option<f32>,
    ) -> Result<Position, String> {
        let z = match self.z {
            Height::At(z) => z,
            Height::Ground => ground(self.cell, self.x, self.y)
                .ok_or_else(|| format!("cell {:#010X} has no ground under it", self.cell))?,
        };
        Ok(Position::new(
            CellId(self.cell),
            Frame {
                origin: Vec3::new(self.x, self.y, z),
                rotation: Quat::from_heading(self.heading),
            },
        ))
    }
}

/// One `[[contract]]` row: the contract it is of, the fields it sets, and whether it takes the
/// contract out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContractRow {
    pub id: u32,
    /// Each of [`STRING_FIELDS`] the row sets.
    pub strings: [Option<String>; 11],
    /// Each of [`PLACE_FIELDS`] the row sets.
    pub places: [Option<Place>; 3],
    pub remove: bool,
}

impl ContractRow {
    /// The row a `[[contract]]` table writes. Its `prov`, where it came from, is not the table's.
    ///
    /// # Errors
    /// A key a contract has no field for, or a value of the wrong kind.
    pub fn from_toml(t: &toml::Table) -> Result<Self, String> {
        let mut row = Self::default();
        for (k, v) in t {
            let k = k.as_str();
            if let Some(i) = STRING_KEYS.iter().position(|s| *s == k) {
                row.strings[i] = Some(
                    v.as_str()
                        .ok_or_else(|| format!("a contract's {k} is text"))?
                        .to_owned(),
                );
            } else if let Some(i) = PLACE_KEYS.iter().position(|s| *s == k) {
                row.places[i] = Some(Place::from_toml(v).map_err(|e| format!("{k}: {e}"))?);
            } else {
                match k {
                    "id" => {
                        row.id = v
                            .as_integer()
                            .and_then(|i| u32::try_from(i).ok())
                            .ok_or("a contract's id is a number")?;
                    }
                    "remove" => {
                        row.remove = v.as_bool().ok_or("a contract's remove is true or false")?;
                    }
                    "prov" => {}
                    _ => return Err(format!("a contract has no field {k:?}")),
                }
            }
        }
        if !t.contains_key("id") {
            return Err("a contract names its id".into());
        }
        Ok(row)
    }

    /// The `[[contract]]` rows of a records file, in the order it writes them; its other rows are
    /// other tables'.
    ///
    /// # Errors
    /// A file that is not TOML, or a contract row that does not read, said with its place among
    /// them.
    pub fn read_file(text: &str) -> Result<Vec<Self>, String> {
        let file: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        let Some(rows) = file.get("contract") else {
            return Ok(Vec::new());
        };
        let rows = rows
            .as_array()
            .ok_or("contract is a list of rows, [[contract]]")?;
        rows.iter()
            .enumerate()
            .map(|(n, r)| {
                r.as_table()
                    .ok_or_else(|| "a [[contract]] row is a table".to_owned())
                    .and_then(Self::from_toml)
                    .map_err(|e| format!("contract row {}: {e}", n + 1))
            })
            .collect()
    }

    /// Whether the row applies over `table`: a number of 1 or more, a contract to take out that the
    /// table has, and a name for a contract it is new to.
    ///
    /// # Errors
    /// What does not apply, as a sentence.
    pub fn check(&self, table: &ContractTable) -> Result<(), String> {
        if self.id == 0 {
            return Err("a contract's number is 1 or more".into());
        }
        let known = table.contracts.contains_key(&self.id);
        if !known && self.remove {
            return Err(format!(
                "the files have no contract {} to take out",
                self.id
            ));
        }
        if !known
            && !self.remove
            && self.strings[0]
                .as_deref()
                .is_none_or(|n| n.trim().is_empty())
        {
            return Err(format!("contract {} is new: it needs a name", self.id));
        }
        Ok(())
    }
}

/// A contract a world adds before its row sets anything: empty strings, and no places.
#[must_use]
pub fn new_contract(id: u32) -> Contract {
    let nowhere = Position::new(CellId(0), Frame::default());
    Contract {
        version: 0,
        contract_id: id,
        strings: Default::default(),
        location_npc_start: nowhere,
        location_npc_end: nowhere,
        location_quest_area: nowhere,
    }
}

impl ContractTable {
    /// Apply `row`: take its contract out, or set each field it sets, the contract made new first
    /// when the table lacks it. A place's height `"ground"` is `ground`'s (the cell, x and y).
    /// What [`ContractRow::check`] refuses is not asked here.
    ///
    /// # Errors
    /// A place on no ground; the table is then as it was.
    pub fn apply(
        &mut self,
        row: &ContractRow,
        ground: &dyn Fn(u32, f32, f32) -> Option<f32>,
    ) -> Result<(), String> {
        if row.remove {
            self.contracts.remove(&row.id);
            return Ok(());
        }
        let mut places = [None; 3];
        for (to, p) in places.iter_mut().zip(&row.places) {
            if let Some(p) = p {
                *to = Some(p.position(ground)?);
            }
        }
        let c = self
            .contracts
            .entry(row.id)
            .or_insert_with(|| new_contract(row.id));
        for (to, s) in c.strings.iter_mut().zip(&row.strings) {
            if let Some(s) = s {
                to.clone_from(s);
            }
        }
        let [start, end, area] = places;
        if let Some(p) = start {
            c.location_npc_start = p;
        }
        if let Some(p) = end {
            c.location_npc_end = p;
        }
        if let Some(p) = area {
            c.location_quest_area = p;
        }
        Ok(())
    }

    /// Check and apply each of `rows` in order ([`ContractRow::check`], [`Self::apply`]).
    ///
    /// # Errors
    /// The first row that does not apply, by its contract; the rows before it stay applied.
    pub fn apply_all(
        &mut self,
        rows: &[ContractRow],
        ground: &dyn Fn(u32, f32, f32) -> Option<f32>,
    ) -> Result<(), String> {
        for r in rows {
            r.check(self)
                .and_then(|()| self.apply(r, ground))
                .map_err(|e| format!("contract {}: {e}", r.id))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the contract rows a world builder and a server share)
    use super::*;
    use dereth_primitives::DataId;

    fn table() -> ContractTable {
        let mut contracts = std::collections::BTreeMap::new();
        let mut kept = new_contract(7);
        kept.strings[0] = "Rat Hunt".into();
        kept.strings[1] = "Kill rats.".into();
        contracts.insert(7, kept);
        ContractTable {
            id: DataId(CONTRACT_TABLE),
            buckets: 32,
            contracts,
        }
    }

    fn rows(text: &str) -> Vec<ContractRow> {
        ContractRow::read_file(text).expect("rows")
    }

    #[test]
    fn rows_add_change_and_take_out_contracts_in_order() {
        let mut t = table();
        let added = rows(
            r#"
            [[contract]]
            id = 2701
            name = "The Arwic Obelisks"
            npc_start = "Selwen the Explorer"
            npc_start_at = { cell = 0x629A0031, at = [158.94, 3.725, 96.716] }
            area_at = { cell = 0x629A0031, at = [10, 20, "ground"], heading = 90 }
            started = "QuestObeliskSearchArwic"
            prov = { from = "authored", by = "an-author" }

            [[contract]]
            id = 7
            description = "Kill more rats."

            [[skill]]
            skill = "Axe"
            "#,
        );
        assert_eq!(added.len(), 2, "the skill row is another table's");
        t.apply_all(&added, &|cell, x, y| {
            (cell == 0x629A_0031).then_some(x + y + 0.5)
        })
        .expect("they apply");
        let c = &t.contracts[&2701];
        assert_eq!(c.contract_id, 2701);
        assert_eq!(c.strings[0], "The Arwic Obelisks");
        assert_eq!(c.strings[3], "Selwen the Explorer");
        assert_eq!(c.strings[6], "QuestObeliskSearchArwic");
        assert_eq!(c.location_npc_start.cell, CellId(0x629A_0031));
        assert_eq!(
            c.location_npc_start.frame.origin,
            Vec3::new(158.94, 3.725, 96.716)
        );
        assert_eq!(
            c.location_quest_area.frame.origin,
            Vec3::new(10.0, 20.0, 30.5)
        );
        assert_eq!(
            c.location_quest_area.frame.rotation,
            Quat::from_heading(90.0)
        );
        assert_eq!(
            c.location_npc_end.cell,
            CellId(0),
            "a place no row sets is nowhere"
        );
        assert_eq!(t.contracts[&7].strings[0], "Rat Hunt", "kept");
        assert_eq!(t.contracts[&7].strings[1], "Kill more rats.");

        t.apply_all(
            &rows("[[contract]]\nid = 7\nremove = true\n"),
            &|_, _, _| None,
        )
        .expect("taken out");
        assert!(!t.contracts.contains_key(&7));
    }

    #[test]
    fn a_row_that_does_not_apply_is_refused_and_says_why() {
        let none = |_: u32, _: f32, _: f32| None;
        for (text, said) in [
            ("[[contract]]\nid = 9\ndescription = \"x\"\n", "contract 9 is new: it needs a name"),
            ("[[contract]]\nid = 9\nremove = true\n", "no contract 9 to take out"),
            ("[[contract]]\nid = 0\nname = \"x\"\n", "1 or more"),
            (
                "[[contract]]\nid = 9\nname = \"x\"\narea_at = { cell = 1, at = [1, 2, \"ground\"] }\n",
                "has no ground under it",
            ),
        ] {
            let mut t = table();
            let e = t.apply_all(&rows(text), &none).expect_err(text);
            assert!(e.contains(said), "{e}");
        }
        for (text, said) in [
            ("[[contract]]\nid = 9\nnam = \"x\"\n", "no field \"nam\""),
            ("[[contract]]\nname = \"x\"\n", "names its id"),
            (
                "[[contract]]\nid = 9\narea_at = { cell = 1, at = [1, 2] }\n",
                "[x, y, z]",
            ),
            ("[[contract]]\nid = 9\nname = 3\n", "is text"),
        ] {
            let e = ContractRow::read_file(text).expect_err(text);
            assert!(e.contains(said), "{e}");
        }
    }
}
