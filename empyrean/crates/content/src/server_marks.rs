//! Not ACE (V-server-quests, V-remembered-events). A world can mark a quest as counted for the
//! whole server, and an event as remembered over a restart. The marks are one record beside the
//! quest and event rows, by name, so the rows stay ACE's.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{ImportError, PackError};
use crate::import::mysqldump::Row;
use crate::pack::{Codec, Cursor};
use crate::records::FromRow;

/// How a quest is counted for the whole server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerQuest {
    /// The first characters to do it have it, as many as its `max_solves`.
    First,
    /// Everyone's solves add up.
    Total,
}

impl ServerQuest {
    pub const NAMES: &'static [(&'static str, Self)] =
        &[("first", Self::First), ("total", Self::Total)];
}

/// How long an event's state is remembered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RememberedEvent {
    /// Until a later month gives the event another state, or forgets it.
    UntilChanged,
    /// No later month ends it.
    ForGood,
}

impl RememberedEvent {
    pub const NAMES: &'static [(&'static str, Self)] = &[
        ("until_changed", Self::UntilChanged),
        ("for_good", Self::ForGood),
    ];
}

/// The world's marked quests and events, by name in lower case.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerMarks {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub quests: BTreeMap<String, ServerQuest>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub events: BTreeMap<String, RememberedEvent>,
}

impl ServerMarks {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.quests.is_empty() && self.events.is_empty()
    }

    /// How the quest of this name, in any case, is counted for the server.
    #[must_use]
    pub fn quest(&self, name: &str) -> Option<ServerQuest> {
        if self.quests.is_empty() {
            return None;
        }
        self.quests.get(&name.to_lowercase()).copied()
    }

    /// Whether the event of this name, in any case, is remembered.
    #[must_use]
    pub fn remembers(&self, name: &str) -> bool {
        !self.events.is_empty() && self.events.contains_key(&name.to_lowercase())
    }

    pub fn extend(&mut self, more: Self) {
        self.quests.extend(more.quests);
        self.events.extend(more.events);
    }

    /// Names are in lower case, as they are looked up.
    ///
    /// # Errors
    /// The first name that isn't, or is empty.
    pub fn check(&self) -> Result<(), String> {
        for name in self.quests.keys().chain(self.events.keys()) {
            if name.trim().is_empty() || *name != name.to_lowercase() {
                return Err(format!("{name:?} is not a marked name in lower case"));
            }
        }
        Ok(())
    }
}

/// A JSON record, as the world's rules are.
impl Codec for ServerMarks {
    fn put(&self, w: &mut Vec<u8>) {
        serde_json::to_string(self).expect("marks serialize").put(w);
    }
    fn get(c: &mut Cursor<'_>) -> Result<Self, PackError> {
        let n = c.u32()? as usize;
        let v: Self = serde_json::from_slice(c.bytes(n)?)
            .map_err(|e| PackError::InvalidServerMarks(e.to_string()))?;
        v.check().map_err(PackError::InvalidServerMarks)?;
        Ok(v)
    }
}

/// As `empyrean.sql` writes them: the JSON in `profile` of row 1 of `empyrean_server_marks`.
impl FromRow for ServerMarks {
    const TABLE: &'static str = "empyrean_server_marks";
    const COLUMNS: &'static [&'static str] = &["id", "profile"];
    fn from_row(row: &Row<'_>) -> Result<Self, ImportError> {
        if row.get::<u32>("id")? != 1 {
            return Err(ImportError::Refused(vec![
                "the world's server marks are row 1".into(),
            ]));
        }
        let text: String = row.get("profile")?;
        let v: Self =
            serde_json::from_str(&text).map_err(|e| ImportError::Refused(vec![e.to_string()]))?;
        v.check().map_err(|e| ImportError::Refused(vec![e]))?;
        Ok(v)
    }
}
