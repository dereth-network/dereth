//! Reading ACE's players: dumps of `ace_auth` and `ace_shard` into the two SQLite files the server
//! keeps accounts and characters in. Not ACE: ACE has only its MySQL.
//!
//! The files have ACE's own tables and columns ([`empyrean_store`]), so a row is carried over as it
//! is, and ids stay what they were: an item's owner, a house's place, a friend, a patron. What the
//! two databases keep differently is the form of a few values ([`value`]).
//!
//! A dump is read as a stream, a statement at a time, and may hold one database or several, of any
//! order. Nothing of it is passed over in silence. A row that can't be kept is left out, counted and
//! named in the [`Players`] the read ends with, and the read goes on. It stops only for what makes
//! the whole of it wrong: a file that isn't a plain dump, one cut short, one from an ACE too old, or
//! the same table twice.

pub mod moved;
mod tables;
mod value;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use empyrean_store::sqlite_auth::AUTH_SCHEMA;
use empyrean_store::sqlite_shard::SHARD_SCHEMA;
use empyrean_store::upgrade::{self, UpgradePolicy};
use empyrean_store::StoreError;
use rusqlite::types::Value as Stored;
use rusqlite::{ffi, params_from_iter, Connection, ErrorCode};

pub use tables::{tables, Column, Database, Table};
pub use value::{Kind, Mended};

use crate::error::ImportError;
use crate::import::mysqldump::{self, DumpSink, Row, TableDef};
use crate::import::world_rows::WORLD_TABLES;

/// How many rows left out for one reason are named; the rest are counted.
pub const NAMED: usize = 100;

/// Why no players could be read.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PlayersError {
    #[error("{dump}: {source}")]
    Dump {
        dump: String,
        #[source]
        source: ImportError,
    },
    /// The file isn't the text a dump program wrote.
    #[error("{dump}: {what}")]
    NotADump { dump: String, what: &'static str },
    /// Two databases' rows would be mixed.
    #[error("{dump}: `{table}` is in the dumps twice. Dump one shard and its accounts only")]
    Twice { dump: String, table: String },
    /// The dumps don't have all that ACE keeps of players.
    #[error("the dumps lack {}. If the database is from an old ACE, start the newest ACE on it once, with AutoApplyDatabaseUpdates on and AutoUpdateWorldDatabase off, and dump it again", .0.join(", "))]
    Lacks(Vec<String>),
    #[error("{0} is already there")]
    Exists(String),
    #[error("{0} could not be written: {1}")]
    NotWritten(String, #[source] std::io::Error),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<rusqlite::Error> for PlayersError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Store(e.into())
    }
}

/// The rows of one table.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Count {
    pub read: u64,
    pub written: u64,
}

/// Why a row was left out.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// Another row has the same key: two names MySQL held apart are one name here.
    SameKey,
    /// A column's value can't be kept.
    Value {
        column: String,
        expected: &'static str,
    },
    /// What it belongs to isn't in the dumps.
    Alone { of: String },
}

/// The rows of one table left out for one reason.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeftOut {
    pub rows: u64,
    /// The first of them ([`NAMED`] at most), each by its key.
    pub named: Vec<String>,
}

/// An account whose name is another's here, kept under a new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedAccount {
    pub id: u32,
    pub was: String,
    pub is: String,
}

/// What a read of ACE's players found and did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Players {
    /// Every table of ACE's two databases.
    pub tables: BTreeMap<String, Count>,
    /// The rows left out, by table and reason.
    pub left_out: BTreeMap<(String, Why), LeftOut>,
    /// How many values of a column were changed to be kept, by table, column and how.
    pub mended: BTreeMap<(String, String, Mended), u64>,
    pub renamed_accounts: Vec<RenamedAccount>,
    /// Accounts whose access level isn't one the dump defines; they are players' now.
    pub accounts_without_level: Vec<u32>,
    /// Characters that share a name here: each one's id and its name as it was written. All are
    /// kept. Those deleted, or waiting to be, aren't counted.
    pub same_names: Vec<Vec<(u32, String)>>,
    /// Tables of neither database nor the world's, with their rows.
    pub unknown_tables: BTreeMap<String, u64>,
    /// Columns ACE doesn't have, with how many rows had a value in them.
    pub unknown_columns: BTreeMap<(String, String), u64>,
    /// Tables of the world's, which a dump of several databases holds, with their rows.
    pub world_tables: BTreeMap<String, u64>,
    /// Statements that aren't a table or its rows (triggers, views), by kind.
    pub skipped_statements: BTreeMap<String, u64>,
    /// Dumps without the line a dump program ends a whole one with. Some are told not to write it.
    pub without_end: Vec<String>,
    /// The shard is as ACE made it before October 2021, so none of ACE's updates since ran on it.
    pub before_october_2021: bool,
}

/// A read under way, into two new files.
#[derive(Debug)]
pub struct Reader {
    auth: Connection,
    shard: Connection,
    files: [PathBuf; 2],
    /// The secondary indexes, made once the rows are in.
    indexes: Vec<(Database, String)>,
    /// Accounts whose name another has. They wait until the rest are in, so a new name is never
    /// one that an account further on has.
    held: Vec<Vec<Stored>>,
    found: Players,
    declared: BTreeSet<&'static str>,
    lacks: Vec<String>,
}

impl Reader {
    /// Starts a read into `auth` and `shard`, which must not exist.
    ///
    /// # Errors
    /// When either exists or can't be made.
    pub fn create(auth: &Path, shard: &Path) -> Result<Self, PlayersError> {
        for file in [auth, shard] {
            if file.exists() {
                return Err(PlayersError::Exists(file.display().to_string()));
            }
        }
        let files = [auth.to_owned(), shard.to_owned()];
        let policy = UpgradePolicy::default();
        let (auth, _) = upgrade::open(auth, &AUTH_SCHEMA, &policy)?;
        let (shard, _) = upgrade::open(shard, &SHARD_SCHEMA, &policy)?;
        let mut indexes = Vec::new();
        for (database, conn) in [(Database::Auth, &auth), (Database::Shard, &shard)] {
            // A file cut short by a crash is thrown away whole, so it needs no journal on disk.
            conn.execute_batch(
                "PRAGMA foreign_keys = OFF; PRAGMA journal_mode = MEMORY; \
                 PRAGMA synchronous = OFF; PRAGMA cache_size = -65536;",
            )?;
            let secondary: Vec<(String, String)> = conn
                .prepare(
                    "SELECT name, sql FROM sqlite_master WHERE type = 'index' \
                     AND sql LIKE 'CREATE INDEX %'",
                )?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            for (name, sql) in secondary {
                conn.execute_batch(&format!("DROP INDEX \"{name}\""))?;
                indexes.push((database, sql));
            }
            conn.execute_batch("BEGIN")?;
        }
        Ok(Self {
            auth,
            shard,
            files,
            indexes,
            held: Vec::new(),
            found: Players {
                tables: tables()
                    .iter()
                    .map(|t| (t.name.clone(), Count::default()))
                    .collect(),
                ..Players::default()
            },
            declared: BTreeSet::new(),
            lacks: Vec::new(),
        })
    }

    /// Reads one dump, which messages call `name`: of either database, both, or a whole server's.
    ///
    /// # Errors
    /// When it isn't a dump, breaks off, or has a table that was already read; or the files can't
    /// be written.
    pub fn read<R: Read>(&mut self, name: &str, dump: R) -> Result<(), PlayersError> {
        let mut end = Tail {
            inner: dump,
            last: Vec::new(),
        };
        let mut start = [0u8; 4];
        let mut have = 0;
        while have < start.len() {
            match end.read(&mut start[have..]) {
                Ok(0) => break,
                Ok(n) => have += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    return Err(PlayersError::Dump {
                        dump: name.to_owned(),
                        source: ImportError::Sql {
                            line: 0,
                            what: format!("read failed: {e}"),
                        },
                    })
                }
            }
        }
        let start = &start[..have];
        if let Some(what) = not_plain(start) {
            return Err(PlayersError::NotADump {
                dump: name.to_owned(),
                what,
            });
        }
        let start = start.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(start);

        let mut sink = Sink {
            of: self,
            dump: name,
            now: None,
            failed: None,
        };
        let text = BufReader::with_capacity(8 << 20, start.chain(&mut end));
        let scanned = mysqldump::scan(text, &mut sink);
        if let Some(failed) = sink.failed {
            return Err(failed);
        }
        let scanned = scanned.map_err(|source| PlayersError::Dump {
            dump: name.to_owned(),
            source,
        })?;
        self.found.before_october_2021 |=
            (scanned.old_emotes.iter()).any(|t| t == "biota_properties_emote_action");
        for (kind, skipped) in scanned.skipped {
            *self.found.skipped_statements.entry(kind).or_default() += skipped.count;
        }
        if !end
            .last
            .windows(END.len())
            .any(|w| w.eq_ignore_ascii_case(END))
        {
            self.found.without_end.push(name.to_owned());
        }
        Ok(())
    }

    fn conn(&self, database: Database) -> &Connection {
        match database {
            Database::Auth => &self.auth,
            Database::Shard => &self.shard,
        }
    }

    /// Ends the read: what belongs to nothing is taken out, the files are written, and what was
    /// found is answered. Without it, the files are not for use.
    ///
    /// # Errors
    /// When the dumps lacked a table or column of ACE's, or the files can't be written.
    pub fn finish(mut self) -> Result<Players, PlayersError> {
        let absent = tables()
            .iter()
            .filter(|t| !self.declared.contains(t.name.as_str()))
            .map(|t| format!("`{}`", t.name));
        let mut lacks: Vec<String> = absent.collect();
        lacks.append(&mut self.lacks);
        if !lacks.is_empty() {
            return Err(PlayersError::Lacks(lacks));
        }
        self.rename_held_accounts()?;
        self.take_out_what_is_alone(Database::Auth)?;
        self.take_out_what_is_alone(Database::Shard)?;
        for (database, sql) in std::mem::take(&mut self.indexes) {
            self.conn(database).execute_batch(&sql)?;
        }
        self.found.same_names = same_names(&self.shard)?;
        for t in tables() {
            let n: u64 = self.conn(t.database).query_row(
                &format!("SELECT COUNT(*) FROM \"{}\"", t.name),
                [],
                |r| r.get(0),
            )?;
            self.found.tables.entry(t.name.clone()).or_default().written = n;
        }
        for conn in [&self.auth, &self.shard] {
            conn.execute_batch("COMMIT; PRAGMA journal_mode = DELETE;")?;
        }
        for conn in [self.auth, self.shard] {
            conn.close().map_err(|(_, e)| e)?;
        }
        for file in &self.files {
            // Written without waiting for the disk until now.
            let on_disk = std::fs::OpenOptions::new().write(true).open(file);
            on_disk
                .and_then(|f| f.sync_all())
                .map_err(|e| PlayersError::NotWritten(file.display().to_string(), e))?;
        }
        Ok(self.found)
    }

    /// Keeps each account whose name was taken, under a new one.
    fn rename_held_accounts(&mut self) -> Result<(), PlayersError> {
        for mut values in std::mem::take(&mut self.held) {
            let table = table_named("account").expect("ACE has accounts");
            match rename(&self.auth, table, &mut values)? {
                Some(renamed) => self.found.renamed_accounts.push(renamed),
                None => leave_out(&mut self.found, table, Why::SameKey, || {
                    key_text(&table.key, &values)
                }),
            }
        }
        Ok(())
    }

    /// Takes out each row whose parent isn't there, and then the rows that leaves alone. MySQL
    /// keeps none while its checks are on; a database restored with them off can have some.
    fn take_out_what_is_alone(&mut self, database: Database) -> Result<(), PlayersError> {
        loop {
            let conn = self.conn(database);
            conn.execute_batch(
                "DROP TABLE IF EXISTS temp.alone; CREATE TEMP TABLE alone AS \
                 SELECT \"table\" AS child, rowid AS row, parent FROM pragma_foreign_key_check",
            )?;
            let groups: Vec<(String, String, u64)> = conn
                .prepare("SELECT child, parent, COUNT(*) FROM temp.alone GROUP BY child, parent")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<_, _>>()?;
            if groups.is_empty() {
                conn.execute_batch("DROP TABLE temp.alone")?;
                return Ok(());
            }
            let mut found = Vec::new();
            for (child, parent, rows) in groups {
                let which =
                    "rowid IN (SELECT row FROM temp.alone WHERE child = ?1 AND parent = ?2)";
                let t = tables()
                    .iter()
                    .find(|t| t.name == child)
                    .expect("a table with a parent is ACE's");
                let keys: Vec<String> = t.key.iter().map(|k| format!("\"{k}\"")).collect();
                let named: Vec<Vec<Stored>> = conn
                    .prepare(&format!(
                        "SELECT {} FROM \"{child}\" WHERE {which} ORDER BY rowid LIMIT {}",
                        keys.join(", "),
                        // An account is never left out, so each is named.
                        if child == "account" { -1 } else { NAMED as i64 },
                    ))?
                    .query_map([&child, &parent], |r| {
                        (0..keys.len()).map(|i| r.get(i)).collect()
                    })?
                    .collect::<Result<_, _>>()?;
                if child == "account" {
                    conn.execute(
                        "INSERT OR IGNORE INTO accesslevel (level, name, prefix) \
                         VALUES (0, 'Player', '')",
                        [],
                    )?;
                }
                conn.execute(
                    &if child == "account" {
                        format!("UPDATE account SET accessLevel = 0 WHERE {which}")
                    } else {
                        format!("DELETE FROM \"{child}\" WHERE {which}")
                    },
                    [&child, &parent],
                )?;
                found.push((t, parent, rows, named));
            }
            for (t, parent, rows, named) in found {
                if t.name == "account" {
                    let ids = named.iter().filter_map(|k| match k[0] {
                        Stored::Integer(id) => u32::try_from(id).ok(),
                        _ => None,
                    });
                    self.found.accounts_without_level.extend(ids);
                    continue;
                }
                let out = self
                    .found
                    .left_out
                    .entry((t.name.clone(), Why::Alone { of: parent }))
                    .or_default();
                out.rows += rows;
                let room = NAMED.saturating_sub(out.named.len());
                out.named
                    .extend(named.iter().take(room).map(|k| key_text(&t.key, k)));
            }
        }
    }
}

/// The characters that share a name, as the server compares names. One that is deleted, or waiting
/// to be, leaves its name free.
fn same_names(shard: &Connection) -> Result<Vec<Vec<(u32, String)>>, PlayersError> {
    let mut groups: Vec<Vec<(u32, String)>> = Vec::new();
    let mut of = None;
    let mut found = shard.prepare(
        "WITH living AS (SELECT id, name FROM \"character\" WHERE is_Deleted = 0 AND delete_Time = 0) \
         SELECT DENSE_RANK() OVER (ORDER BY name), id, name FROM living \
         WHERE name IN (SELECT name FROM living GROUP BY name HAVING COUNT(*) > 1) \
         ORDER BY name, id",
    )?;
    let mut rows = found.query([])?;
    while let Some(r) = rows.next()? {
        let group: i64 = r.get(0)?;
        if of != Some(group) {
            groups.push(Vec::new());
            of = Some(group);
        }
        if let Some(g) = groups.last_mut() {
            g.push((r.get(1)?, r.get(2)?));
        }
    }
    Ok(groups)
}

/// A row by its key: `object_Id 5, type 3`.
fn key_text(names: &[String], values: &[Stored]) -> String {
    let parts: Vec<String> = names
        .iter()
        .zip(values)
        .map(|(n, v)| match v {
            Stored::Integer(i) => format!("{n} {i}"),
            Stored::Text(t) => format!("{n} {t:?}"),
            _ => format!("{n} ?"),
        })
        .collect();
    parts.join(", ")
}

/// What a dump program ends a whole dump with, in a comment.
const END: &[u8] = b"-- Dump completed";

/// A reader that remembers the last of what it read.
struct Tail<R> {
    inner: R,
    last: Vec<u8>,
}

impl<R: Read> Read for Tail<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        const KEPT: usize = 256;
        let n = self.inner.read(buf)?;
        let new = &buf[n.saturating_sub(KEPT)..n];
        let keep = self.last.len().min(KEPT - new.len());
        self.last.drain(..self.last.len() - keep);
        self.last.extend_from_slice(new);
        Ok(n)
    }
}

/// Why a file that starts like this isn't a dump as its program wrote it.
fn not_plain(start: &[u8]) -> Option<&'static str> {
    match start {
        [] => Some("the file is empty"),
        [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] | [_, 0, ..] | [0, ..] => Some(
            "the file is UTF-16. PowerShell's `>` writes that, and damages what the dump holds. \
             Dump again with the program's --result-file option, or from cmd",
        ),
        [0x1F, 0x8B, ..] | [b'P', b'K', 3, 4] | [b'7', b'z', 0xBC, 0xAF] => {
            Some("the file is compressed. Unpack it first")
        }
        _ => None,
    }
}

/// The table the dump is at, as its rows are laid out.
struct Now {
    table: &'static Table,
    /// The dump's own columns, and for each the one of ACE's it is.
    columns: Vec<String>,
    from: Vec<usize>,
    /// The dump's columns ACE doesn't have.
    extra: Vec<usize>,
    insert: String,
}

struct Sink<'a> {
    of: &'a mut Reader,
    dump: &'a str,
    now: Option<Now>,
    /// Why the scan was stopped, when it was from here.
    failed: Option<PlayersError>,
}

fn table_named(name: &str) -> Option<&'static Table> {
    // MySQL on Windows writes the names of tables in lower case, as all of these are.
    tables().iter().find(|t| t.name.eq_ignore_ascii_case(name))
}

impl Sink<'_> {
    fn stop(&mut self, why: PlayersError) -> ImportError {
        self.failed = Some(why);
        ImportError::Refused(Vec::new())
    }

    fn declare(&mut self, def: &TableDef) -> Result<(), PlayersError> {
        let Some(table) = table_named(&def.name) else {
            return Ok(());
        };
        if !self.of.declared.insert(&table.name) {
            return Err(PlayersError::Twice {
                dump: self.dump.to_owned(),
                table: table.name.clone(),
            });
        }
        let has = |c: &str| def.columns.iter().any(|d| d.name.eq_ignore_ascii_case(c));
        let lacks = table.columns.iter().filter(|c| !has(&c.name));
        self.of
            .lacks
            .extend(lacks.map(|c| format!("`{}`.`{}`", table.name, c.name)));
        for c in &def.columns {
            let ours = table
                .columns
                .iter()
                .map(|c| &c.name)
                .chain(&table.generated);
            if !ours.into_iter().any(|o| o.eq_ignore_ascii_case(&c.name)) {
                self.of
                    .found
                    .unknown_columns
                    .insert((table.name.clone(), c.name.clone()), 0);
            }
        }
        if table.name == "accesslevel" {
            // The new file has ACE's own levels; the dump's take their place.
            self.of.auth.execute("DELETE FROM accesslevel", [])?;
        }
        Ok(())
    }

    /// How the dump lays out `table`'s rows; `false` when a column of ACE's isn't among them.
    fn lay_out(&mut self, table: &'static Table, row: &Row<'_>) -> bool {
        if matches!(&self.now, Some(n) if n.table.name == table.name && n.columns == row.columns())
        {
            return true;
        }
        let at = |c: &str| row.columns().iter().position(|r| r.eq_ignore_ascii_case(c));
        let from: Option<Vec<usize>> = table.columns.iter().map(|c| at(&c.name)).collect();
        let Some(from) = from else {
            return false;
        };
        let extra = (0..row.columns().len())
            .filter(|i| {
                let name = &row.columns()[*i];
                !from.contains(i) && !table.generated.iter().any(|g| g.eq_ignore_ascii_case(name))
            })
            .collect();
        self.now = Some(Now {
            table,
            columns: row.columns().to_vec(),
            from,
            extra,
            insert: table.insert(),
        });
        true
    }

    fn keep(&mut self, table: &'static Table, row: &Row<'_>) -> Result<(), PlayersError> {
        if !self.lay_out(table, row) {
            let lacks = table.columns.iter().filter(|c| {
                !row.columns()
                    .iter()
                    .any(|r| r.eq_ignore_ascii_case(&c.name))
            });
            let lacks: Vec<String> = lacks
                .map(|c| format!("`{}`.`{}`", table.name, c.name))
                .collect();
            for l in lacks {
                if !self.of.lacks.contains(&l) {
                    self.of.lacks.push(l);
                }
            }
            return Ok(());
        }
        let now = self.now.as_ref().expect("just laid out");
        let found = &mut self.of.found;
        found.tables.entry(table.name.clone()).or_default().read += 1;
        for i in &now.extra {
            if row.values()[*i].bytes().is_some() {
                *found
                    .unknown_columns
                    .entry((table.name.clone(), now.columns[*i].clone()))
                    .or_default() += 1;
            }
        }
        let mut values = Vec::with_capacity(now.from.len());
        let mut mended = Vec::new();
        let mut wrong = None;
        for (c, i) in table.columns.iter().zip(&now.from) {
            match c.kind.store(&row.values()[*i], c.not_null) {
                Ok((v, how)) => {
                    values.push(v);
                    mended.extend(how.map(|how| (&c.name, how)));
                }
                Err(expected) => {
                    wrong.get_or_insert_with(|| Why::Value {
                        column: c.name.clone(),
                        expected,
                    });
                    values.push(Stored::Null);
                }
            }
        }
        let key = |values: &[Stored]| {
            let of = |k: &String| {
                let i = table.columns.iter().position(|c| c.name == *k);
                i.map_or(Stored::Null, |i| values[i].clone())
            };
            key_text(&table.key, &table.key.iter().map(of).collect::<Vec<_>>())
        };
        if let Some(why) = wrong {
            leave_out(found, table, why, || key(&values));
            return Ok(());
        }
        let conn = match table.database {
            Database::Auth => &self.of.auth,
            Database::Shard => &self.of.shard,
        };
        let mut insert = conn.prepare_cached(&now.insert)?;
        if let Err(e) = insert.execute(params_from_iter(&values)) {
            if !is_same_key(&e) {
                return Err(e.into());
            }
            if table.name != "account" {
                leave_out(found, table, Why::SameKey, || key(&values));
                return Ok(());
            }
            self.of.held.push(values);
        }
        for (column, how) in mended {
            *found
                .mended
                .entry((table.name.clone(), column.clone(), how))
                .or_default() += 1;
        }
        Ok(())
    }
}

fn leave_out(found: &mut Players, table: &Table, why: Why, key: impl FnOnce() -> String) {
    let out = found.left_out.entry((table.name.clone(), why)).or_default();
    out.rows += 1;
    if out.named.len() < NAMED {
        out.named.push(key());
    }
}

/// Whether SQLite refused a row because another has its key.
fn is_same_key(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _)
        if f.code == ErrorCode::ConstraintViolation
            && [
                ffi::SQLITE_CONSTRAINT_UNIQUE,
                ffi::SQLITE_CONSTRAINT_PRIMARYKEY,
                ffi::SQLITE_CONSTRAINT_ROWID,
            ]
            .contains(&f.extended_code))
}

/// Stores an account whose name is taken under the first free `name-2`, `name-3`, …, so its
/// characters keep an account. `None` when it is its id that is taken.
fn rename(
    conn: &Connection,
    table: &Table,
    values: &mut [Stored],
) -> Result<Option<RenamedAccount>, PlayersError> {
    let at = |c: &str| table.columns.iter().position(|t| t.name == c);
    let (Some(id), Some(name)) = (at("accountId"), at("accountName")) else {
        return Ok(None);
    };
    let (Stored::Integer(id), Stored::Text(was)) = (&values[id], &values[name]) else {
        return Ok(None);
    };
    let (id, was) = (*id, was.clone());
    let taken = conn
        .prepare_cached("SELECT 1 FROM account WHERE accountId = ?1")?
        .exists([id])?;
    if taken {
        return Ok(None);
    }
    let mut insert = conn.prepare(&table.insert())?;
    let mut n = 2u32;
    loop {
        let is = format!("{}-{n}", was.trim_end());
        values[name] = Stored::Text(is.clone());
        match insert.execute(params_from_iter(values.iter())) {
            Ok(_) => {
                return Ok(Some(RenamedAccount {
                    id: u32::try_from(id).unwrap_or(0),
                    was,
                    is,
                }))
            }
            Err(e) if is_same_key(&e) => n += 1,
            Err(e) => return Err(e.into()),
        }
    }
}

impl DumpSink for Sink<'_> {
    fn create_table(&mut self, def: &TableDef) -> Result<(), ImportError> {
        self.now = None;
        self.declare(def).map_err(|e| self.stop(e))
    }

    fn row(&mut self, row: &Row<'_>) -> Result<(), ImportError> {
        if let Some(table) = table_named(row.table) {
            return self.keep(table, row).map_err(|e| self.stop(e));
        }
        let of = if WORLD_TABLES.contains(&row.table) {
            &mut self.of.found.world_tables
        } else {
            &mut self.of.found.unknown_tables
        };
        *of.entry(row.table.to_owned()).or_default() += 1;
        Ok(())
    }
}
