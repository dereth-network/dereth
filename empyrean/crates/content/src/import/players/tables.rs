//! ACE's tables of players and accounts, as its own schema files give them: each column with the
//! type a dump's value is read as.

use std::sync::OnceLock;

use super::value::Kind;
use crate::error::ImportError;
use crate::import::mysqldump::{scan, DumpSink, Row, TableDef};
use crate::import::sql::parse::{parse_create_table, KeyDef};

/// The database a table is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Database {
    /// `ace_auth`: the accounts.
    Auth,
    /// `ace_shard`: the characters, what they own, and the server's settings.
    Shard,
}

/// One column.
#[derive(Debug, Clone)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
    pub not_null: bool,
}

/// One table.
#[derive(Debug, Clone)]
pub struct Table {
    pub database: Database,
    pub name: String,
    /// What is stored here. ACE's generated columns are not.
    pub columns: Vec<Column>,
    /// The columns MySQL computes from the others.
    pub generated: Vec<String>,
    /// The primary key, which names a row in the report.
    pub key: Vec<String>,
}

impl Table {
    /// The statement that stores one row, its values in the order of [`Table::columns`].
    #[must_use]
    pub fn insert(&self) -> String {
        let names: Vec<String> = self
            .columns
            .iter()
            .map(|c| format!("\"{}\"", c.name))
            .collect();
        let marks = vec!["?"; names.len()];
        format!(
            "INSERT INTO \"{}\" ({}) VALUES ({})",
            self.name,
            names.join(", "),
            marks.join(", ")
        )
    }
}

struct Definitions(Vec<String>);

impl DumpSink for Definitions {
    fn create_table(&mut self, table: &TableDef) -> Result<(), ImportError> {
        self.0.push(table.sql.clone());
        Ok(())
    }

    fn row(&mut self, _row: &Row<'_>) -> Result<(), ImportError> {
        Ok(())
    }
}

fn read(database: Database, schema: &str) -> Vec<Table> {
    let mut found = Definitions(Vec::new());
    scan(schema.as_bytes(), &mut found).expect("ACE's schema reads");
    let table = |sql: &String| {
        // Only which columns are generated matters, not by what.
        let sql = sql.replace("inet6_ntoa(", "(");
        let t = parse_create_table(sql.as_bytes()).expect("ACE's table reads");
        let (generated, stored): (Vec<_>, Vec<_>) =
            t.columns.iter().partition(|c| c.generated.is_some());
        Table {
            database,
            columns: stored
                .iter()
                .map(|c| Column {
                    name: c.name.clone(),
                    kind: Kind::of(c).expect("a type ACE's schema uses"),
                    not_null: c.not_null,
                })
                .collect(),
            generated: generated.iter().map(|c| c.name.clone()).collect(),
            key: t
                .keys
                .iter()
                .find_map(|k| match k {
                    KeyDef::Primary(k) => Some(k.clone()),
                    _ => None,
                })
                .expect("ACE's tables have a primary key"),
            name: t.name,
        }
    };
    found.0.iter().map(table).collect()
}

/// Every table of `ace_auth` and `ace_shard`.
pub fn tables() -> &'static [Table] {
    static TABLES: OnceLock<Vec<Table>> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut t = read(Database::Auth, include_str!("ace_auth.sql"));
        t.extend(read(Database::Shard, include_str!("ace_shard.sql")));
        t
    })
}
