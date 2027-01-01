//! ACE's SQL, read as the rows of what it is about.

use std::collections::{BTreeMap, BTreeSet};

use dereth_pack::records::item_from;
use lyceum_annals::taken::{File, Remark, Taken};
use serde_json::Value as J;

use crate::content::{Piece, Schema, SqlDoc};
use crate::row_sql::RowSql;

/// Statements that change nothing of what is read, by their first word.
const PLAIN: [&str; 8] = [
    "SET", "USE", "LOCK", "UNLOCK", "START", "BEGIN", "COMMIT", "DELETE",
];

pub(super) fn read(schema: &Schema, text: &str) -> Result<File, String> {
    let doc = SqlDoc::parse(text);
    let rows = schema.rows.as_ref().and_then(J::as_object);
    let rows = rows.ok_or("the server's tools are too old for this version of Lyceum")?;
    let mut out = File::default();
    let mut read = BTreeSet::new();
    // Every table that can be read, with the one of the thing it is of.
    let mut parts = BTreeMap::new();
    for (kind, said) in rows {
        let Some(sql) = said.get("sql") else { continue };
        let own = sql["table"].as_str().unwrap_or_default();
        let tables = tables(sql);
        parts.extend(tables.iter().map(|t| (t.clone(), own.to_owned())));
        let there = doc.rows(own).len();
        if there == 0 {
            continue;
        }
        let whole = tables.len() > 1 && sql.get("group").is_none();
        read.extend(tables);
        if whole && there > 1 {
            let why = format!("the file has {there} of them. Split it into one file for each.");
            out.remarks.push(Remark::left(0, own, why));
            continue;
        }
        let form = said["item"].as_str().unwrap_or_default();
        for row in RowSql::new(schema, kind, None)?.rows(&doc)? {
            out.things.push(Taken {
                item: Some(item_from(form, &row)?),
                kind: kind.clone(),
                row,
                whole: true,
                ..Taken::default()
            });
        }
    }
    others(&doc, &read, &parts, &mut out.remarks);
    Ok(out)
}

/// Every table a kind is written in.
fn tables(sql: &J) -> Vec<String> {
    let mut out: Vec<String> = sql["table"]
        .as_str()
        .map(str::to_owned)
        .into_iter()
        .collect();
    for part in ["maps", "tables", "lists"] {
        for of in sql.get(part).and_then(J::as_object).into_iter().flatten() {
            out.extend(tables(of.1));
        }
    }
    out
}

/// Tells of the statements of `doc` that nothing was read of, the tables `read` being those that
/// were, and `parts` those that can be, with the table of the thing each is a part of.
fn others(
    doc: &SqlDoc,
    read: &BTreeSet<String>,
    parts: &BTreeMap<String, String>,
    out: &mut Vec<Remark>,
) {
    let mut line = 1;
    for piece in &doc.pieces {
        match piece {
            Piece::Insert(i) => {
                if !read.contains(&i.table) {
                    let why = match parts.get(&i.table) {
                        Some(whole) => {
                            format!("the file has no row for {whole}, so the entry is incomplete")
                        }
                        None => "this table can't be imported".to_owned(),
                    };
                    out.push(Remark::left(line, format!("INSERT INTO {}", i.table), why));
                }
                let one = SqlDoc {
                    pieces: vec![piece.clone()],
                };
                line += one.render().matches('\n').count();
            }
            Piece::Text(t) => {
                for (range, first) in crate::content::statements(t) {
                    let said: String = t[first..range.end].split_whitespace().take(3).fold(
                        String::new(),
                        |mut all, w| {
                            if !all.is_empty() {
                                all.push(' ');
                            }
                            all.push_str(w);
                            all
                        },
                    );
                    let word = said.split([' ', ';']).next().unwrap_or_default();
                    let word = word.to_ascii_uppercase();
                    if !word.is_empty() && !PLAIN.contains(&word.as_str()) {
                        let at = line + t[..first].matches('\n').count();
                        out.push(Remark::left(at, said, "this statement can't be read"));
                    }
                }
                line += t.matches('\n').count();
            }
        }
    }
}
