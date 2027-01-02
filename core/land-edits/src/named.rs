//! What both kinds of a pack's rows share: where a row is written, and how it names a record.

use std::path::Path;

use dereth_pack::error::{Error, Loc};
use dereth_primitives::DataId;

use crate::symbol;

/// Something read from a source, and where.
#[derive(Clone, Debug)]
pub struct Located<T> {
    pub at: Loc,
    pub item: T,
}

/// A record a record names: an id, or a symbol (in full).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RecordRef {
    Id(DataId),
    Symbol(String),
}

/// `text`, the file at `path`, read as a `T`.
///
/// # Errors
/// Text that doesn't read as one, with its line.
pub fn parse_toml<T: serde::de::DeserializeOwned>(path: &Path, text: &str) -> Result<T, Error> {
    toml::from_str(text).map_err(|e| {
        let at = e
            .span()
            .map_or_else(|| Loc::new(path, 0), |s| Loc::at(path, text, s.start));
        Error::source(&at, e.message().to_owned())
    })
}

/// An id written as a TOML integer, which holds the whole `u32` range.
///
/// # Errors
/// A number that is no `u32`.
pub fn id_of(at: &Loc, v: i64, what: &str) -> Result<DataId, Error> {
    u32::try_from(v)
        .map(DataId)
        .map_err(|_| Error::source(at, format!("{what} {v:#x} is not a data id")))
}

/// The record `v` names, in a row of pack `pack`: an id, or a symbol.
///
/// # Errors
/// Neither, or a symbol that isn't one.
pub fn record_ref(at: &Loc, pack: &str, v: &toml::Value) -> Result<RecordRef, Error> {
    match v {
        toml::Value::Integer(i) => Ok(RecordRef::Id(id_of(at, *i, "the record")?)),
        toml::Value::String(s) => symbol::qualify(pack, s)
            .map(RecordRef::Symbol)
            .map_err(|why| Error::source(at, why)),
        _ => Err(Error::source(at, "a record is named by a symbol or an id")),
    }
}
