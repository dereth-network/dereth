//! A world's own creature types' names: `[[creature-type]]` rows, each naming a type, adding one
//! or taking one out of the creature types' names (an [`EnumMapper`], `0x2200000E`), applied over
//! the names the files hold. The client reads the names; the server reads only the numbers. A
//! world builder compiles a world's rows into the names it writes, and a server lays the names it
//! serves from the rows a world's pack carries: both read a row and apply it here, so the two make
//! the same names of the same rows.
//!
//! ```toml
//! [[creature-type]]
//! id = 103                     # a type by its number; a number the files lack is a new type
//! name = "Fire Elemental"      # the name a player reads (the files write its spaces as `_`)
//! # or creature-type = "Olthoi" for a type by its name; remove = true takes a type out
//! ```

use std::collections::{BTreeMap, BTreeSet};

use crate::skill_rows::key_of;
use crate::tables::EnumMapper;

/// The creature types' names' record.
pub const CREATURE_TYPES: u32 = 0x2200_000E;

/// A creature type's name as the files write it: its spaces as underscores.
#[must_use]
pub fn creature_type_stored(name: &str) -> String {
    name.trim().replace(' ', "_")
}

/// A creature type's name as a player reads it: its underscores as spaces.
#[must_use]
pub fn creature_type_shown(stored: &str) -> String {
    stored.replace('_', " ")
}

/// One `[[creature-type]]` row: the type it is of (its number, or its name), its new name, and
/// whether it takes the type out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreatureTypeRow {
    pub creature_type: Option<String>,
    pub id: Option<u32>,
    pub name: Option<String>,
    pub remove: bool,
}

impl CreatureTypeRow {
    /// The row a `[[creature-type]]` table writes. Its `prov`, where it came from, is not the
    /// names'.
    ///
    /// # Errors
    /// A key a type has no field for, or a value of the wrong kind.
    pub fn from_toml(t: &toml::Table) -> Result<Self, String> {
        let mut r = Self::default();
        for (k, v) in t {
            let k = k.as_str();
            let bad = || format!("a creature type's {k} is not of its kind");
            match k {
                "creature-type" => r.creature_type = Some(v.as_str().ok_or_else(bad)?.to_owned()),
                "id" => {
                    r.id = Some(
                        v.as_integer()
                            .and_then(|i| u32::try_from(i).ok())
                            .ok_or_else(bad)?,
                    );
                }
                "name" => r.name = Some(v.as_str().ok_or_else(bad)?.to_owned()),
                "remove" => r.remove = v.as_bool().ok_or_else(bad)?,
                "prov" => {}
                _ => return Err(format!("a creature type has no field {k:?}")),
            }
        }
        Ok(r)
    }

    /// The `[[creature-type]]` rows of a records file, in the order it writes them; its other rows
    /// are other tables'.
    ///
    /// # Errors
    /// A file that is not TOML, or a row that does not read, said with its place among them.
    pub fn read_file(text: &str) -> Result<Vec<Self>, String> {
        let file: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        let Some(rows) = file.get("creature-type") else {
            return Ok(Vec::new());
        };
        let rows = rows
            .as_array()
            .ok_or("creature-type is a list of rows, [[creature-type]]")?;
        rows.iter()
            .enumerate()
            .map(|(n, r)| {
                r.as_table()
                    .ok_or_else(|| "a [[creature-type]] row is a table".to_owned())
                    .and_then(Self::from_toml)
                    .map_err(|e| format!("creature-type row {}: {e}", n + 1))
            })
            .collect()
    }
}

impl EnumMapper {
    /// The type named `name`, spaces, underscores and case aside.
    #[must_use]
    pub fn creature_type_named(&self, name: &str) -> Option<u32> {
        let want = key_of(&creature_type_shown(name));
        self.id_to_string
            .iter()
            .find(|(_, n)| key_of(&creature_type_shown(n)) == want)
            .map(|(id, _)| *id)
    }

    /// The type `row` is of, checked against the names: by its number or its name, not both; a
    /// type to take out that the names have, a name for a new type, and no empty name.
    ///
    /// # Errors
    /// What does not apply, as a sentence.
    pub fn creature_type_of_row(&self, row: &CreatureTypeRow) -> Result<u32, String> {
        let id = match (row.id, row.creature_type.as_deref()) {
            (Some(id), None) => id,
            (None, Some(name)) => self.creature_type_named(name).ok_or_else(|| {
                format!("the files have no creature type {name:?}; a new type is added by its number (id = …)")
            })?,
            _ => {
                return Err("a creature-type row names its type by its number (id) or its name (creature-type), and not both".into());
            }
        };
        let known = self.id_to_string.iter().any(|(k, _)| *k == id);
        if !known && row.remove {
            return Err(format!("the files have no creature type {id} to take out"));
        }
        if !known && !row.remove && row.name.is_none() {
            return Err(format!("creature type {id} is new: it needs a name"));
        }
        if row.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
            return Err("a creature type's name is empty".into());
        }
        Ok(id)
    }

    /// Name the types `names` gives (by number), taking out those in `gone`: a type the names
    /// have keeps its place, and the new ones follow in order of their numbers.
    pub fn set_creature_types(&mut self, names: &BTreeMap<u32, String>, gone: &BTreeSet<u32>) {
        let mut added = BTreeMap::new();
        for (id, name) in names {
            if gone.contains(id) {
                continue;
            }
            let name = creature_type_stored(name);
            match self.id_to_string.iter_mut().find(|(k, _)| k == id) {
                Some((_, n)) => *n = name,
                None => {
                    added.insert(*id, name);
                }
            }
        }
        self.id_to_string.retain(|(k, _)| !gone.contains(k));
        self.id_to_string.extend(added);
    }

    /// Check and apply `rows` as a world builder does when no two set one field otherwise: each
    /// row's type found in the names as the files hold them, the last name a row gives each type
    /// standing, those a row takes out taken out.
    ///
    /// # Errors
    /// The first row that does not apply.
    pub fn apply_creature_type_rows(&mut self, rows: &[CreatureTypeRow]) -> Result<(), String> {
        let mut names = BTreeMap::new();
        let mut gone = BTreeSet::new();
        for r in rows {
            let id = self.creature_type_of_row(r)?;
            if let Some(n) = &r.name {
                names.insert(id, n.clone());
            }
            if r.remove {
                gone.insert(id);
            }
        }
        self.set_creature_types(&names, &gone);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the creature-type rows a world builder and a server share)
    use super::*;
    use dereth_primitives::DataId;

    fn names() -> EnumMapper {
        EnumMapper {
            id: DataId(CREATURE_TYPES),
            base_emp_did: DataId(0),
            bucket_index: 0,
            id_to_string: vec![
                (1, "Olthoi".into()),
                (2, "Banderling".into()),
                (3, "Drudge".into()),
            ],
        }
    }

    #[test]
    fn rows_rename_add_and_take_out_types() {
        let mut m = names();
        let rows = CreatureTypeRow::read_file(
            "[[creature-type]]\nid = 105\nname = \"Fire Elemental\"\n\n\
             [[creature-type]]\nid = 103\nname = \"Sclavus\"\n\n\
             [[creature-type]]\ncreature-type = \"banderling\"\nname = \"Banderling Shaman\"\n\n\
             [[creature-type]]\nid = 3\nremove = true\n\n[[skill]]\nid = 1\n",
        )
        .expect("rows");
        assert_eq!(rows.len(), 4, "the skill row is another table's");
        m.apply_creature_type_rows(&rows).expect("they apply");
        assert_eq!(
            m.id_to_string,
            [
                (1, "Olthoi".into()),
                (2, "Banderling_Shaman".into()),
                (103, "Sclavus".into()),
                (105, "Fire_Elemental".into()),
            ]
        );
    }

    #[test]
    fn a_row_that_does_not_apply_is_refused_and_says_why() {
        for (text, said) in [
            (
                "[[creature-type]]\ncreature-type = \"Gromnie\"\nname = \"x\"\n",
                "no creature type \"Gromnie\"",
            ),
            (
                "[[creature-type]]\nid = 9\nremove = true\n",
                "no creature type 9 to take out",
            ),
            ("[[creature-type]]\nid = 9\n", "is new: it needs a name"),
            ("[[creature-type]]\nid = 1\nname = \" \"\n", "name is empty"),
            (
                "[[creature-type]]\nid = 1\ncreature-type = \"Olthoi\"\n",
                "and not both",
            ),
        ] {
            let e = names()
                .apply_creature_type_rows(&CreatureTypeRow::read_file(text).expect(text))
                .expect_err(text);
            assert!(e.contains(said), "{e}");
        }
        let e = CreatureTypeRow::read_file("[[creature-type]]\nid = 1\nlabel = \"x\"\n")
            .expect_err("refused");
        assert!(e.contains("no field \"label\""), "{e}");
    }
}
