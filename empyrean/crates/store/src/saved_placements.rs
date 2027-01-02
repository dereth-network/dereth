//! Not ACE (V585): what a shard database holds under a world's placement guids (the static range), read
//! without changing the file, for a check before the server is pointed at another world.
//!
//! Two kinds of row name a placement by its guid and would follow the guid, not the placement, into
//! a world that numbers its placements differently:
//! - a **saved static**: a biota whose id is a placement's guid (an owned house, its slumlord, a
//!   hook or storage holding items). A landblock gives it to whichever placement has that guid.
//! - a **house permission**, keyed by the house's guid.
//!
//! Other rows that can hold a placement's guid (a corpse's killer, an enchantment's caster, the
//! house and slumlord instance ids) either change nothing when the guid goes stale or name the
//! house a saved static and a permission already name.
//!
//! A world whose newest checkpoint re-keys placements ([`WorldKeys`]) refuses a shard with such a
//! row under a guid its keys move ([`refusals`]), unless the shard is already numbered by a
//! world's keys: [`take_world_keys`] marks it so when it first passes (the `world_numbering` row),
//! and from then on its rows are under the world's own guids. A world's guids are the same across
//! its layers, whichever checkpoint keyed them.
//!
//! The other way, a shard numbered by a world's keys starting on a world that carries none (the
//! world database it played before, put back, or another world numbered as its source is) is
//! refused while a saved static's guid is no placement of that world, or one of another weenie, or
//! a house permission's house is no placement there ([`unkeyed_refusals`]): such a row would
//! follow its guid onto another placement or onto none. Once nothing is, the mark is taken off
//! ([`leave_world_keys`]), since its later saves are under that world's numbering.
//!
//! A world of the same numbering can still have lost a placement, or put something else in its
//! place. [`lost`] finds the saved statics somebody would miss there: an owned house, and its hooks
//! and storage with things in them.

use std::path::Path;

use empyrean_common::world_keys::WorldKeys;
use empyrean_entity::enums::WeenieType;
use empyrean_entity::object_guid::ObjectGuid;
use rusqlite::{Connection, OpenFlags};

use crate::sqlite_shard::SHARD_SCHEMA;
use crate::upgrade;
use crate::StoreError;

/// A biota saved under a placement's guid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedStatic {
    /// Its id: the placement's guid.
    pub guid: u32,
    /// The weenie it was made from.
    pub weenie_class_id: u32,
    /// Its weenie type.
    pub weenie_type: i32,
}

/// A saved static somebody would miss: an owned house or its slumlord, or a hook or storage of one
/// with things in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InUse {
    pub saved: SavedStatic,
    /// The house it is of, by the number its slumlord, hooks and storage share.
    pub house: u32,
    /// The house's owner by name, or by guid when the shard has no such character any more.
    pub owner: String,
    /// How many things it holds.
    pub holds: u32,
}

/// A house permission: who may enter (and, with `storage`, open the chests of) a house.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HousePermission {
    /// The house's guid.
    pub house: u32,
    /// The player's guid.
    pub player: u32,
}

/// Every row of a shard that names a placement by its guid, in guid order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SavedPlacements {
    /// The saved statics.
    pub statics: Vec<SavedStatic>,
    /// The house permissions.
    pub house_permissions: Vec<HousePermission>,
    /// The statics of owned houses that somebody would miss.
    pub in_use: Vec<InUse>,
    /// The checkpoint whose world's keys the shard is numbered by, once a server has started it on
    /// such a world ([`take_world_keys`]); `None` while it is numbered as a world database's dump.
    pub numbered_by: Option<String>,
}

/// The shard's own record of the world numbering its rows: one row, the checkpoint whose keys it
/// took.
const NUMBERING: &str = "CREATE TABLE IF NOT EXISTS world_numbering (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    checkpoint TEXT NOT NULL
)";

/// Every row of `saved` that would follow its guid elsewhere in a world keyed by `keys`, one plain
/// line each: what the row is, and what the keys do to its guid. None for a shard already numbered
/// by a world's keys.
#[must_use]
pub fn refusals(saved: &SavedPlacements, keys: &WorldKeys) -> Vec<String> {
    if saved.numbered_by.is_some() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for s in &saved.statics {
        if let Some(why) = keys.why(s.guid) {
            out.push(format!(
                "saved static 0x{:08X} (weenie {}, {}): {why}",
                s.guid,
                s.weenie_class_id,
                kind(s.weenie_type)
            ));
        }
    }
    for p in &saved.house_permissions {
        if let Some(why) = keys.why(p.house) {
            out.push(format!(
                "house permission of house 0x{:08X} for player 0x{:08X}: {why}",
                p.house, p.player
            ));
        }
    }
    out
}

/// A server starting the shard on `conn` on a world keyed by `keys`: the rows that refuse it
/// ([`refusals`]), changing nothing; else none, and the shard is marked numbered by those keys.
///
/// # Errors
/// When SQLite can't read the rows or write the mark.
pub fn take_world_keys(conn: &Connection, keys: &WorldKeys) -> Result<Vec<String>, StoreError> {
    let saved = of(conn)?;
    let refused = refusals(&saved, keys);
    if refused.is_empty() && saved.numbered_by.as_deref() != Some(keys.checkpoint.as_str()) {
        conn.execute_batch(NUMBERING)?;
        conn.execute(
            "INSERT OR REPLACE INTO world_numbering (id, checkpoint) VALUES (1, ?1)",
            [&keys.checkpoint],
        )?;
    }
    Ok(refused)
}

/// Every row of `saved`, a shard numbered by a world's keys, that would follow its guid onto
/// another placement or onto none in a world that carries no keys, whose placement under a guid is
/// `placement` (its weenie class; `None` when it has none): a saved static whose guid is no
/// placement there or one of another weenie, and a house permission whose house is no placement
/// there. One plain line each. None for a shard not numbered by a world's keys: its rows are under
/// its source's numbering, which such a world keeps.
#[must_use]
pub fn unkeyed_refusals(
    saved: &SavedPlacements,
    placement: &dyn Fn(u32) -> Option<u32>,
) -> Vec<String> {
    let Some(checkpoint) = saved.numbered_by.as_deref() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for s in &saved.statics {
        let why = match placement(s.guid) {
            Some(w) if w == s.weenie_class_id => continue,
            Some(w) => format!("this world's placement 0x{:08X} is weenie {w}", s.guid),
            None => format!("this world has no placement 0x{:08X}", s.guid),
        };
        out.push(format!(
            "saved static 0x{:08X} (weenie {}, {}), saved under {checkpoint}'s keys: {why}",
            s.guid,
            s.weenie_class_id,
            kind(s.weenie_type)
        ));
    }
    for p in &saved.house_permissions {
        if placement(p.house).is_none() {
            out.push(format!(
                "house permission of house 0x{:08X} for player 0x{:08X}, saved under {checkpoint}'s keys: this world has no placement 0x{:08X}",
                p.house, p.player, p.house
            ));
        }
    }
    out
}

/// Every static of `saved` in use that a world of the shard's own numbering doesn't have any more,
/// whose placement under a guid is `placement` (its weenie class; `None` when it has none): its
/// owner would lose the house, and what it holds would be out of reach. One plain line each.
#[must_use]
pub fn lost(saved: &SavedPlacements, placement: &dyn Fn(u32) -> Option<u32>) -> Vec<String> {
    let line = |u: &InUse| {
        let s = &u.saved;
        let why = match placement(s.guid) {
            Some(w) if w == s.weenie_class_id => return None,
            Some(w) => format!("this world has weenie {w} in its place"),
            None => "this world doesn't have it".to_owned(),
        };
        let with = match u.holds {
            0 => String::new(),
            1 => ", with 1 item in it".to_owned(),
            n => format!(", with {n} items in it"),
        };
        Some(format!(
            "saved static 0x{:08X} (weenie {}, {}) of {}{with}: {why}",
            s.guid,
            s.weenie_class_id,
            kind(s.weenie_type),
            u.owner,
        ))
    };
    saved.in_use.iter().filter_map(line).collect()
}

/// A weenie type's name, for a refusal's line.
fn kind(weenie_type: i32) -> &'static str {
    usize::try_from(weenie_type)
        .ok()
        .and_then(|t| WeenieType::NAMES.get(t))
        .copied()
        .unwrap_or("an unknown type")
}

/// A server starting the shard on `conn` on a world that carries no keys, whose placements are
/// `placement`: the rows that refuse it ([`unkeyed_refusals`]), changing nothing; else none, and a
/// shard numbered by a world's keys is numbered as its world database's dump again. The second
/// value is the checkpoint whose keys it was numbered by, when it was.
///
/// # Errors
/// When SQLite can't read the rows or take the mark off.
pub fn leave_world_keys(
    conn: &Connection,
    placement: &dyn Fn(u32) -> Option<u32>,
) -> Result<(Vec<String>, Option<String>), StoreError> {
    let saved = of(conn)?;
    let refused = unkeyed_refusals(&saved, placement);
    if refused.is_empty() && saved.numbered_by.is_some() {
        conn.execute("DELETE FROM world_numbering", [])?;
    }
    Ok((refused, saved.numbered_by))
}

/// The rows of the shard database at `path` that name a placement by its guid. The file is opened
/// read-only: it is neither upgraded nor backed up, and a server may have it open.
///
/// # Errors
/// A file that doesn't open, isn't a shard database, or a newer release wrote.
pub fn read(path: &Path) -> Result<SavedPlacements, StoreError> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    let found = upgrade::version(&conn, &SHARD_SCHEMA)?;
    let known = SHARD_SCHEMA.current();
    if found > known {
        return Err(StoreError::NewerSchema {
            database: SHARD_SCHEMA.name,
            path: Some(path.to_path_buf()),
            found,
            known,
            backup: None,
        });
    }
    if found < 1 {
        return Err(StoreError::NotAShard(path.to_path_buf()));
    }
    of(&conn)
}

/// The rows of the shard database on `conn` that name a placement by its guid.
///
/// # Errors
/// When SQLite can't read them.
pub fn of(conn: &Connection) -> Result<SavedPlacements, StoreError> {
    let mut q = conn.prepare(
        "SELECT id, weenie_Class_Id, weenie_Type FROM biota WHERE id >= ?1 AND id <= ?2 ORDER BY id",
    )?;
    let statics = q
        .query_map(
            [ObjectGuid::STATIC_OBJECT_MIN, ObjectGuid::STATIC_OBJECT_MAX],
            |r| {
                Ok(SavedStatic {
                    guid: r.get(0)?,
                    weenie_class_id: r.get(1)?,
                    weenie_type: r.get(2)?,
                })
            },
        )?
        .collect::<Result<Vec<_>, _>>()?;
    let mut q = conn.prepare(
        "SELECT house_Id, player_Guid FROM house_permission ORDER BY house_Id, player_Guid",
    )?;
    let house_permissions = q
        .query_map([], |r| {
            Ok(HousePermission {
                house: r.get(0)?,
                player: r.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    // Of the instance properties, 32 is a house's owner and 2 what a thing is in; the data property
    // 42 is the number a house shares with its slumlord, hooks and storage. An abandoned house stays
    // saved with no owner, and what was left in it, whose own owner may be out of date, is nobody's.
    let mut q = conn.prepare(
        "SELECT b.id, b.weenie_Class_Id, b.weenie_Type, o.value, c.name, IFNULL(i.held, 0), n.value
         FROM biota b
         JOIN biota_properties_d_i_d n ON n.object_Id = b.id AND n.type = 42
         JOIN (SELECT n.value AS house, MAX(o.value) AS value
               FROM biota h
               JOIN biota_properties_i_i_d o ON o.object_Id = h.id AND o.type = 32 AND o.value <> 0
               JOIN biota_properties_d_i_d n ON n.object_Id = h.id AND n.type = 42
               WHERE h.id >= ?1 AND h.id <= ?2 AND h.weenie_Type = ?3 GROUP BY n.value) o
           ON o.house = n.value
         LEFT JOIN character c ON c.id = o.value
         LEFT JOIN (SELECT value AS holder, COUNT(*) AS held FROM biota_properties_i_i_d
                    WHERE type = 2 AND value >= ?1 AND value <= ?2 GROUP BY value) i
                ON i.holder = b.id
         WHERE b.id >= ?1 AND b.id <= ?2 ORDER BY b.id",
    )?;
    let in_use = q
        .query_map(
            [
                ObjectGuid::STATIC_OBJECT_MIN,
                ObjectGuid::STATIC_OBJECT_MAX,
                WeenieType::House.0,
            ],
            |r| {
                let owner: u32 = r.get(3)?;
                let name: Option<String> = r.get(4)?;
                Ok(InUse {
                    saved: SavedStatic {
                        guid: r.get(0)?,
                        weenie_class_id: r.get(1)?,
                        weenie_type: r.get(2)?,
                    },
                    house: r.get(6)?,
                    owner: name.unwrap_or_else(|| format!("0x{owner:08X}")),
                    holds: r.get(5)?,
                })
            },
        )?
        .filter(|u| {
            u.as_ref().map_or(true, |u| {
                let kind = u32::try_from(u.saved.weenie_type).map(WeenieType);
                let house = matches!(kind, Ok(WeenieType::House | WeenieType::SlumLord));
                house || u.holds > 0
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let numbered: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'world_numbering')",
        [],
        |r| r.get(0),
    )?;
    let numbered_by = if numbered {
        conn.query_row(
            "SELECT checkpoint FROM world_numbering WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            e => Err(e),
        })?
    } else {
        None
    };
    Ok(SavedPlacements {
        statics,
        house_permissions,
        in_use,
        numbered_by,
    })
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the rows of a shard that name a world's placements, read before a cutover)

    use super::*;
    use crate::SqliteShard;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("saved-placements-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        dir
    }

    /// Saved statics are the biotas in the static range, with their class and type, and house
    /// permissions are read whole; players and dynamic objects aren't statics. The file is only
    /// read: its schema version and contents stay as they were.
    #[test]
    fn a_shards_saved_statics_and_house_permissions_are_read_without_changing_it() {
        let dir = scratch("read");
        let path = dir.join("shard.sqlite");
        {
            let shard = SqliteShard::open(&path).expect("opens");
            shard
                .connection()
                .execute_batch(
                    "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES
                       (0x50000001, 1, 10), (0x70009001, 9621, 53), (0x70009002, 9625, 55),
                       (0x80000001, 300, 1);
                     INSERT INTO house_permission (house_Id, player_Guid, storage) VALUES
                       (0x70009001, 0x50000001, 1);",
                )
                .expect("rows");
        }
        let before = std::fs::read(&path).expect("read");
        let saved = read(&path).expect("reads");
        assert_eq!(
            saved.statics,
            [
                SavedStatic {
                    guid: 0x7000_9001,
                    weenie_class_id: 9621,
                    weenie_type: 53
                },
                SavedStatic {
                    guid: 0x7000_9002,
                    weenie_class_id: 9625,
                    weenie_type: 55
                },
            ]
        );
        assert_eq!(
            saved.house_permissions,
            [HousePermission {
                house: 0x7000_9001,
                player: 0x5000_0001
            }]
        );
        assert_eq!(std::fs::read(&path).expect("read"), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that is no shard, or one a newer release wrote, is refused; a missing file too.
    #[test]
    fn a_file_that_is_no_shard_or_a_newer_ones_is_refused() {
        let dir = scratch("refused");
        let other = dir.join("other.sqlite");
        Connection::open(&other)
            .expect("opens")
            .execute_batch("CREATE TABLE t (x);")
            .expect("t");
        assert!(matches!(read(&other), Err(StoreError::NotAShard(_))));
        let newer = dir.join("newer.sqlite");
        drop(SqliteShard::open(&newer).expect("opens"));
        Connection::open(&newer)
            .expect("opens")
            .pragma_update(None, "user_version", SHARD_SCHEMA.current() + 1)
            .expect("version");
        assert!(matches!(read(&newer), Err(StoreError::NewerSchema { .. })));
        assert!(read(&dir.join("missing.sqlite")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A shard starting on a world whose checkpoint re-keys placements is refused, and left as it
    /// was, while a saved static or a house permission is under a guid the keys move or give to
    /// another placement: one plain line each. Once nothing is, it is marked numbered by the
    /// world's keys, and from then on its rows are the world's own: a house saved under the guid
    /// the keys gave it doesn't refuse it.
    #[test]
    fn a_shard_is_refused_on_a_world_that_re_keys_a_saved_house_until_it_is_numbered_by_the_world()
    {
        let dir = scratch("keys");
        let path = dir.join("shard.sqlite");
        let shard = SqliteShard::open(&path).expect("opens");
        let conn = shard.connection();
        let keys =
            WorldKeys::of("2005-02-infiltration", [(0x7000_9001, 0x7000_9005)]).expect("keys");
        conn.execute_batch(
            "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES
               (0x70009001, 9621, 53), (0x70009002, 9625, 55);
             INSERT INTO house_permission (house_Id, player_Guid, storage) VALUES
               (0x70009001, 0x50000001, 1);",
        )
        .expect("rows");
        let refused = take_world_keys(conn, &keys).expect("checks");
        assert_eq!(
            refused,
            [
                "saved static 0x70009001 (weenie 9621, House): 2005-02-infiltration's keys.toml moves its placement to 0x70009005",
                "house permission of house 0x70009001 for player 0x50000001: 2005-02-infiltration's keys.toml moves its placement to 0x70009005",
            ]
        );
        assert_eq!(of(conn).expect("reads").numbered_by, None);
        conn.execute_batch(
            "DELETE FROM house_permission; DELETE FROM biota WHERE id = 0x70009001;
             INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009005, 9686, 56);",
        )
        .expect("rows");
        let refused = take_world_keys(conn, &keys).expect("checks");
        assert_eq!(
            refused,
            ["saved static 0x70009005 (weenie 9686, Hook): 2005-02-infiltration's keys.toml gives its guid to the placement that was 0x70009001"]
        );
        conn.execute_batch("DELETE FROM biota WHERE id = 0x70009005;")
            .expect("rows");
        assert!(take_world_keys(conn, &keys).expect("checks").is_empty());
        assert_eq!(
            of(conn).expect("reads").numbered_by.as_deref(),
            Some("2005-02-infiltration")
        );
        // Saved since under the world's numbering: the house the keys moved, at its new guid.
        conn.execute_batch(
            "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009005, 9621, 53);
             INSERT INTO house_permission (house_Id, player_Guid, storage) VALUES
               (0x70009005, 0x50000001, 1);",
        )
        .expect("rows");
        assert!(take_world_keys(conn, &keys).expect("checks").is_empty());
        let later = WorldKeys::of("2014-05-may-patch", [(0x7000_9005, 0x7000_9006)]).expect("keys");
        assert!(take_world_keys(conn, &later).expect("checks").is_empty());
        assert_eq!(
            read(&path).expect("reads").numbered_by.as_deref(),
            Some("2014-05-may-patch")
        );
        drop(shard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On a world of its own numbering, a shard's owned house and what holds things are listed, with
    /// the owner's name, when the world doesn't have them or has something else in their place. An
    /// abandoned house with what was left in it, and an empty hook, are nobody's loss.
    #[test]
    fn an_owned_house_and_a_full_chest_that_a_world_lacks_are_listed_with_their_owner() {
        let dir = scratch("lost");
        let path = dir.join("shard.sqlite");
        let shard = SqliteShard::open(&path).expect("opens");
        shard
            .connection()
            .execute_batch(
                "INSERT INTO character (id, account_Id, name, is_Plussed, is_Deleted) VALUES
                   (0x50000001, 1, 'Rowan', 0, 0);
                 INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES
                   (0x70009001, 9621, 53), (0x70009002, 9625, 55), (0x70009003, 9621, 53),
                   (0x70009004, 9687, 57), (0x70009005, 9686, 56), (0x70009006, 9621, 53),
                   (0x70009007, 9687, 57),
                   (0x80000001, 300, 1), (0x80000002, 300, 1), (0x80000003, 300, 1);
                 INSERT INTO biota_properties_i_i_d (object_Id, type, value) VALUES
                   (0x70009001, 32, 0x50000001), (0x70009002, 32, 0x50000001),
                   (0x70009004, 32, 0x50000001), (0x70009005, 32, 0x50000001),
                   (0x70009006, 32, 0x50000009), (0x70009007, 32, 0x50000001),
                   (0x80000001, 2, 0x70009004), (0x80000002, 2, 0x70009004),
                   (0x80000003, 2, 0x70009007);
                 INSERT INTO biota_properties_d_i_d (object_Id, type, value) VALUES
                   (0x70009001, 42, 11), (0x70009002, 42, 11), (0x70009004, 42, 11),
                   (0x70009005, 42, 11), (0x70009003, 42, 12), (0x70009007, 42, 12),
                   (0x70009006, 42, 13);",
            )
            .expect("rows");
        let saved = of(shard.connection()).expect("reads");
        let same = |guid: u32| {
            let s = saved.statics.iter().find(|s| s.guid == guid);
            s.map(|s| s.weenie_class_id)
        };
        assert!(lost(&saved, &same).is_empty());
        let other = |guid: u32| (guid == 0x7000_9002).then_some(7);
        assert_eq!(
            lost(&saved, &other),
            [
                "saved static 0x70009001 (weenie 9621, House) of Rowan: this world doesn't have it",
                "saved static 0x70009002 (weenie 9625, SlumLord) of Rowan: this world has weenie 7 in its place",
                "saved static 0x70009004 (weenie 9687, Storage) of Rowan, with 2 items in it: this world doesn't have it",
                "saved static 0x70009006 (weenie 9621, House) of 0x50000009: this world doesn't have it",
            ]
        );
        drop(shard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A shard numbered by a world's keys, starting on a world with none (the world database it
    /// played before, put back): refused, and left as it was, while a saved static's guid is no
    /// placement there or one of another weenie, or a house permission's house is no placement
    /// there; once every row is the world's own placement, it passes and is numbered as its dump
    /// again, so a keyed world checks it by its keys once more. A shard never numbered by a
    /// world's keys passes whatever the world places.
    #[test]
    fn a_shard_numbered_by_a_worlds_keys_is_refused_on_a_world_without_them_where_its_houses_differ(
    ) {
        let dir = scratch("unkeyed");
        let path = dir.join("shard.sqlite");
        let shard = SqliteShard::open(&path).expect("opens");
        let conn = shard.connection();
        conn.execute_batch(
            "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES
               (0x70009005, 9621, 53), (0x70009006, 9686, 56);
             INSERT INTO house_permission (house_Id, player_Guid, storage) VALUES
               (0x70009005, 0x50000001, 1);",
        )
        .expect("rows");
        // Never numbered by a world's keys: nothing to check.
        let nothing = |_: u32| None;
        assert_eq!(
            leave_world_keys(conn, &nothing).expect("checks"),
            (Vec::new(), None)
        );
        let keys =
            WorldKeys::of("2005-02-infiltration", [(0x7000_9001, 0x7000_9005)]).expect("keys");
        conn.execute_batch(
            "DELETE FROM house_permission; DELETE FROM biota WHERE id = 0x70009005;",
        )
        .expect("rows");
        assert!(take_world_keys(conn, &keys).expect("checks").is_empty());
        // Saved under the world's numbering: the house the keys moved, at its new guid.
        conn.execute_batch(
            "INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009005, 9621, 53);
             INSERT INTO house_permission (house_Id, player_Guid, storage) VALUES
               (0x70009005, 0x50000001, 1);",
        )
        .expect("rows");
        // The world put back numbers that house 0x70009001, and places a hook under 0x70009005.
        let dump = |guid: u32| match guid {
            0x7000_9001 => Some(9621),
            0x7000_9005 | 0x7000_9006 => Some(9686),
            _ => None,
        };
        let (refused, was) = leave_world_keys(conn, &dump).expect("checks");
        assert_eq!(
            refused,
            ["saved static 0x70009005 (weenie 9621, House), saved under 2005-02-infiltration's keys: this world's placement 0x70009005 is weenie 9686"]
        );
        assert_eq!(was.as_deref(), Some("2005-02-infiltration"));
        assert_eq!(
            of(conn).expect("reads").numbered_by.as_deref(),
            Some("2005-02-infiltration"),
            "a refusal changes nothing"
        );
        // A world placing neither house: the house and its permission.
        let none = |guid: u32| (guid == 0x7000_9006).then_some(9686);
        assert_eq!(
            leave_world_keys(conn, &none).expect("checks").0,
            [
                "saved static 0x70009005 (weenie 9621, House), saved under 2005-02-infiltration's keys: this world has no placement 0x70009005",
                "house permission of house 0x70009005 for player 0x50000001, saved under 2005-02-infiltration's keys: this world has no placement 0x70009005",
            ]
        );
        // A world whose placements are the shard's own: it passes, and the mark comes off.
        let same = |guid: u32| match guid {
            0x7000_9005 => Some(9621),
            0x7000_9006 => Some(9686),
            _ => None,
        };
        let (refused, was) = leave_world_keys(conn, &same).expect("checks");
        assert!(refused.is_empty());
        assert_eq!(was.as_deref(), Some("2005-02-infiltration"));
        assert_eq!(of(conn).expect("reads").numbered_by, None);
        // From then on a keyed world checks it by its keys again: the house and its permission
        // are under the guid the keys give to another placement.
        assert_eq!(take_world_keys(conn, &keys).expect("checks").len(), 2);
        drop(shard);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
