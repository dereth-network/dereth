//! What the two files hold once they are read, for the report an operator decides on; and the two
//! things changed in them before a server starts: names that became one, and stored defaults.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use empyrean_entity::enums::WeenieType;
use empyrean_entity::object_guid::ObjectGuid;
use rusqlite::{params, Connection, OptionalExtension};

use super::PlayersError;

/// Whose thing it is: what it is in, and who wears it. ACE's numbers of the two properties.
const CONTAINER: u32 = 2;
const WIELDER: u32 = 3;
const MONARCH: u32 = 26;
const HOUSE_OWNER: u32 = 32;
const HOUSE_ID: u32 = 42;
const NAME: u32 = 1;
const HOUSE_OWNER_NAME: u32 = 36;
/// Where a thing lies in the world.
const LOCATION: u32 = 1;

/// How much there is of what a player would ask after.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub accounts: u64,
    pub characters: u64,
    /// Kept in the files like the rest, but in nobody's list.
    pub deleted_characters: u64,
    /// Everything saved on its own but the characters and the corpses.
    pub items: u64,
    /// Those with an owner.
    pub houses: u64,
    pub allegiances: u64,
}

/// A character that got another name, because an older one has its own here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedCharacter {
    pub id: u32,
    pub was: String,
    pub is: String,
}

/// A server property as the shard stores it.
#[derive(Debug, Clone, PartialEq)]
pub enum Setting {
    Bool(bool),
    Long(i64),
    Double(f64),
    Text(String),
}

impl std::fmt::Display for Setting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bool(v) => v.fmt(f),
            Self::Long(v) => v.fmt(f),
            Self::Double(v) => v.fmt(f),
            Self::Text(v) => v.fmt(f),
        }
    }
}

impl Setting {
    fn table(&self) -> &'static str {
        match self {
            Self::Bool(_) => "config_properties_boolean",
            Self::Long(_) => "config_properties_long",
            Self::Double(_) => "config_properties_double",
            Self::Text(_) => "config_properties_string",
        }
    }
}

/// The files of a finished read, before a server has them.
#[derive(Debug)]
pub struct Moved {
    auth: Connection,
    shard: Connection,
}

impl Moved {
    /// Opens the two files.
    ///
    /// # Errors
    /// When either can't be opened.
    pub fn open(auth: &Path, shard: &Path) -> Result<Self, PlayersError> {
        let open = |file: &Path| -> Result<Connection, PlayersError> {
            let conn = Connection::open(file)?;
            empyrean_store::collation::register(&conn)?;
            Ok(conn)
        };
        Ok(Self {
            auth: open(auth)?,
            shard: open(shard)?,
        })
    }

    /// Counts what is there.
    ///
    /// # Errors
    /// When the files can't be read.
    pub fn totals(&self) -> Result<Totals, PlayersError> {
        let one = |conn: &Connection, sql: &str| conn.query_row(sql, [], |r| r.get::<_, u64>(0));
        let shard = |sql: &str| one(&self.shard, sql);
        Ok(Totals {
            accounts: one(&self.auth, "SELECT COUNT(*) FROM account")?,
            characters: shard("SELECT COUNT(*) FROM \"character\" WHERE is_Deleted = 0")?,
            deleted_characters: shard("SELECT COUNT(*) FROM \"character\" WHERE is_Deleted <> 0")?,
            items: shard(&format!(
                "SELECT COUNT(*) FROM biota WHERE id >= {} AND weenie_Type <> {}",
                ObjectGuid::DYNAMIC_MIN,
                WeenieType::Corpse.0
            ))?,
            houses: shard(&format!(
                "SELECT COUNT(DISTINCT n.value) FROM biota b \
                 JOIN biota_properties_i_i_d o ON o.object_Id = b.id AND o.type = {HOUSE_OWNER} AND o.value <> 0 \
                 JOIN biota_properties_d_i_d n ON n.object_Id = b.id AND n.type = {HOUSE_ID} \
                 WHERE b.weenie_Type = {}",
                WeenieType::House.0
            ))?,
            allegiances: shard(&format!(
                "SELECT COUNT(DISTINCT m.value) FROM biota_properties_i_i_d m \
                 JOIN \"character\" c ON c.id = m.object_Id AND c.is_Deleted = 0 \
                 WHERE m.type = {MONARCH} AND m.value <> 0"
            ))?,
        })
    }

    /// The characters nobody can play, as their account isn't there: each one's id and name.
    ///
    /// # Errors
    /// When the files can't be read.
    pub fn without_account(&self) -> Result<Vec<(u32, String)>, PlayersError> {
        let accounts: BTreeSet<u32> = (self.auth.prepare("SELECT accountId FROM account")?)
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut of = self.shard.prepare(
            "SELECT id, name, account_Id FROM \"character\" WHERE is_Deleted = 0 ORDER BY id",
        )?;
        let all: Vec<(u32, String, u32)> = of
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        Ok((all.into_iter())
            .filter(|(_, _, account)| !accounts.contains(account))
            .map(|(id, name, _)| (id, name))
            .collect())
    }

    /// How many things are in or on something that isn't there, and lie nowhere either.
    ///
    /// # Errors
    /// When the files can't be read.
    pub fn adrift(&self) -> Result<u64, PlayersError> {
        Ok(self.shard.query_row(
            &format!(
                "SELECT COUNT(*) FROM biota b WHERE b.id >= {} \
                 AND EXISTS (SELECT 1 FROM biota_properties_i_i_d p WHERE p.object_Id = b.id \
                             AND p.type IN ({CONTAINER}, {WIELDER}) AND p.value <> 0) \
                 AND NOT EXISTS (SELECT 1 FROM biota_properties_i_i_d p JOIN biota h ON h.id = p.value \
                                 WHERE p.object_Id = b.id AND p.type IN ({CONTAINER}, {WIELDER})) \
                 AND NOT EXISTS (SELECT 1 FROM biota_properties_position l \
                                 WHERE l.object_Id = b.id AND l.position_Type = {LOCATION})",
                ObjectGuid::DYNAMIC_MIN
            ),
            [],
            |r| r.get(0),
        )?)
    }

    /// How many things were made from each weenie.
    ///
    /// # Errors
    /// When the files can't be read.
    pub fn made_from(&self) -> Result<BTreeMap<u32, u64>, PlayersError> {
        let mut of = self.shard.prepare(
            "SELECT weenie_Class_Id, COUNT(*) FROM biota WHERE id >= ?1 GROUP BY weenie_Class_Id",
        )?;
        let found = of.query_map([ObjectGuid::DYNAMIC_MIN], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(found.collect::<Result<_, _>>()?)
    }

    /// Gives every character of a group of `same` but the oldest a name of its own: its name with
    /// II after it, or the next number nobody has.
    ///
    /// # Errors
    /// When the files can't be read or written.
    pub fn rename(
        &mut self,
        same: &[Vec<(u32, String)>],
    ) -> Result<Vec<RenamedCharacter>, PlayersError> {
        let tx = self.shard.transaction()?;
        let mut renamed = Vec::new();
        for group in same {
            let mut group = group.clone();
            group.sort_by_key(|(id, _)| *id);
            for (id, was) in group.into_iter().skip(1) {
                let mut n = 2;
                let is = loop {
                    let name = format!("{was} {}", roman(n));
                    let taken = tx
                        .query_row(
                            "SELECT 1 FROM \"character\" WHERE name = ?1",
                            [&name],
                            |_| Ok(()),
                        )
                        .optional()?;
                    if taken.is_none() {
                        break name;
                    }
                    n += 1;
                };
                tx.execute(
                    "UPDATE \"character\" SET name = ?2 WHERE id = ?1",
                    params![id, is],
                )?;
                tx.execute(
                    &format!("UPDATE biota_properties_string SET value = ?2 WHERE object_Id = ?1 AND type = {NAME}"),
                    params![id, is],
                )?;
                // A house says whose it is by name too.
                tx.execute(
                    &format!(
                        "UPDATE biota_properties_string SET value = ?2 WHERE type = {HOUSE_OWNER_NAME} \
                         AND object_Id IN (SELECT object_Id FROM biota_properties_i_i_d \
                                           WHERE type = {HOUSE_OWNER} AND value = ?1)"
                    ),
                    params![id, is],
                )?;
                renamed.push(RenamedCharacter { id, was, is });
            }
        }
        tx.commit()?;
        Ok(renamed)
    }

    /// Every server property the shard stores. ACE stores each one it has, changed or not.
    ///
    /// # Errors
    /// When the files can't be read.
    pub fn settings(&self) -> Result<BTreeMap<String, Setting>, PlayersError> {
        let mut all = BTreeMap::new();
        for like in [
            Setting::Bool(false),
            Setting::Long(0),
            Setting::Double(0.0),
            Setting::Text(String::new()),
        ] {
            let mut of =
                (self.shard).prepare(&format!("SELECT key, value FROM {}", like.table()))?;
            let mut rows = of.query([])?;
            while let Some(r) = rows.next()? {
                let value = match like {
                    Setting::Bool(_) => Setting::Bool(r.get(1)?),
                    Setting::Long(_) => Setting::Long(r.get(1)?),
                    Setting::Double(_) => Setting::Double(r.get(1)?),
                    Setting::Text(_) => Setting::Text(r.get(1)?),
                };
                all.insert(r.get(0)?, value);
            }
        }
        Ok(all)
    }

    /// Takes the stored properties `keys` out, so that each follows the server's own default.
    ///
    /// # Errors
    /// When the files can't be written.
    pub fn forget<'a>(
        &mut self,
        settings: impl IntoIterator<Item = (&'a String, &'a Setting)>,
    ) -> Result<(), PlayersError> {
        let tx = self.shard.transaction()?;
        for (key, value) in settings {
            tx.execute(
                &format!("DELETE FROM {} WHERE key = ?1", value.table()),
                [key],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

/// `n` as a name can have it, which takes no digits.
fn roman(mut n: u32) -> String {
    let mut out = String::new();
    for (value, letters) in [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ] {
        while n >= value {
            out.push_str(letters);
            n -= value;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_after_a_name_is_in_letters() {
        let said: Vec<String> = [2, 3, 4, 9, 14, 40].map(roman).to_vec();
        assert_eq!(said, ["II", "III", "IV", "IX", "XIV", "XL"]);
    }
}
