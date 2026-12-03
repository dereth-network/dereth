//! Not ACE (V596): a world's own table rows, as its pack carries them. A world changes the game's
//! tables, which its clients read too, with rows in its packs' records (`[[contract]]` rows add
//! contracts); a world of layers carries each records file's table rows in its pack, in the order its
//! layers and their packs write them, and the server lays the tables they make over the ones its files
//! hold, which it then serves its clients (`empyrean_world::managers::world_starts`). The rows carried
//! are its skills, its experience table, its spells, its creature types' names, its contracts and
//! its character creation (`dereth_assets::table_rows::SERVED`).
//!
//! The rows stay as their TOML text: the server reads them with the same readers the world builder
//! compiles them with (`dereth_assets::contract_rows`).

use serde::{Deserialize, Serialize};

use crate::error::PackError;
use crate::pack::{Codec, Cursor};

/// One records file's table rows: the layer and the file that write them, and the rows as TOML
/// text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableRows {
    /// The layer whose pack holds the file.
    pub layer: String,
    /// The file, from the world's folder.
    pub file: String,
    /// The file's table rows and nothing else, as TOML.
    pub rows: String,
}

impl TableRows {
    /// Where the rows are written, as a person names it.
    #[must_use]
    pub fn item(&self) -> String {
        format!("{} ({})", self.file, self.layer)
    }

    /// Whether the record says where its rows are written.
    ///
    /// # Errors
    /// A record that names no layer or file.
    pub fn check(&self) -> Result<(), String> {
        if self.layer.trim().is_empty() || self.file.trim().is_empty() {
            return Err("a world's table rows name their layer and file".into());
        }
        Ok(())
    }
}

/// Not ACE: a world's table rows are a JSON record, as its rules are.
impl Codec for TableRows {
    fn put(&self, w: &mut Vec<u8>) {
        serde_json::to_string(self)
            .expect("table rows serialize")
            .put(w);
    }
    fn get(c: &mut Cursor<'_>) -> Result<Self, PackError> {
        let n = c.u32()? as usize;
        let v: Self = serde_json::from_slice(c.bytes(n)?)
            .map_err(|e| PackError::InvalidTableRows(e.to_string()))?;
        v.check().map_err(PackError::InvalidTableRows)?;
        Ok(v)
    }
}
