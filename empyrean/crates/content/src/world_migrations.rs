//! Not ACE: what becomes of characters' things a world's layers remove or rename, as its pack
//! carries it. A world of layers says, in a layer's `migrations.toml`, what a weenie characters may
//! hold or a spell they may know becomes when the layer takes it away; the pack carries every
//! layer's that says any, up to its own, in lineage order, and the server applies each once to a
//! character who hasn't had it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::PackError;
use crate::pack::{Codec, Cursor};

/// A thing a character may hold: a weenie's class, or a spell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Held {
    Weenie(u32),
    Spell(u32),
}

impl Held {
    /// The thing from the form a world's files name it in, `weenie <class>` or `spell <id>`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (kind, id) = text.trim().split_once(char::is_whitespace)?;
        let id: u32 = id.trim().parse().ok()?;
        match kind {
            "weenie" => Some(Self::Weenie(id)),
            "spell" => Some(Self::Spell(id)),
            _ => None,
        }
    }

    fn same_kind(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Weenie(_), Self::Weenie(_)) | (Self::Spell(_), Self::Spell(_))
        )
    }
}

impl std::fmt::Display for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Weenie(class) => write!(f, "weenie {class}"),
            Self::Spell(id) => write!(f, "spell {id}"),
        }
    }
}

/// What one thing becomes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Migration {
    pub item: Held,
    /// The thing it becomes, of the same kind; `None`, and it is taken away.
    pub to: Option<Held>,
    /// The pyreals given for a thing taken away.
    pub refund_pyreals: u64,
    /// Why, as the character is told.
    pub reason: String,
}

/// One layer's migrations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerMigrations {
    /// The layer, by its id.
    pub layer: String,
    pub migrations: Vec<Migration>,
}

impl LayerMigrations {
    /// Whether the record reads: it names its layer, and each thing once, saying why; a thing
    /// becomes another of its kind, or is taken away with what's given for it.
    ///
    /// # Errors
    /// The first thing wrong.
    pub fn check(&self) -> Result<(), String> {
        if self.layer.trim().is_empty() {
            return Err("a world's migrations name their layer".into());
        }
        let mut seen = BTreeSet::new();
        for m in &self.migrations {
            let at = || format!("{}: {}", self.layer, m.item);
            if !seen.insert(m.item) {
                return Err(format!("{}: migrated twice", at()));
            }
            if m.reason.trim().is_empty() {
                return Err(format!("{}: says no reason", at()));
            }
            if let Some(to) = m.to {
                if to == m.item || !to.same_kind(m.item) {
                    return Err(format!("{}: becomes {to}", at()));
                }
                if m.refund_pyreals != 0 {
                    return Err(format!("{}: a refund goes with a thing taken away", at()));
                }
            }
        }
        Ok(())
    }
}

/// Not ACE: a layer's migrations are a JSON record, as a world's table rows are.
impl Codec for LayerMigrations {
    fn put(&self, w: &mut Vec<u8>) {
        serde_json::to_string(self)
            .expect("migrations serialize")
            .put(w);
    }
    fn get(c: &mut Cursor<'_>) -> Result<Self, PackError> {
        let n = c.u32()? as usize;
        let v: Self = serde_json::from_slice(c.bytes(n)?)
            .map_err(|e| PackError::InvalidMigrations(e.to_string()))?;
        v.check().map_err(PackError::InvalidMigrations)?;
        Ok(v)
    }
}
