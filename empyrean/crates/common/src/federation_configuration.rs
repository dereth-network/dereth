//! Not ACE: `[federation]`, the Dereth Network: this world's link to the hub that connects it to
//! other worlds, for cross-world tells, friends and rooms, and, where the operator turns it on,
//! phasing: the players of other worlds shown where they stand.
//!
//! Off unless `enabled` is set; off, the world behaves as ACE does. The world's registry key is
//! never in this file: `key_file` names the file that holds it, which only the server should read.

use serde::{Deserialize, Serialize};

/// `empyrean.toml` → `[federation]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FederationConfiguration {
    /// Link to the hub and turn the network on for this world's players.
    #[serde(rename = "Enabled")]
    pub enabled: bool,
    /// The hub's address: `wss://host[:port]`, or `ws://` on loopback only.
    #[serde(rename = "HubUrl")]
    pub hub_url: String,
    /// The world's slug in the hub's registry: the world half of its characters' addresses.
    #[serde(rename = "Slug")]
    pub slug: String,
    /// The file holding the world's registry key (`drth_...`), relative to this file's folder.
    #[serde(rename = "KeyFile")]
    pub key_file: String,
    /// The TurbineChat room that carries the network's Global room (`general`, `trade`, `lfg`,
    /// `roleplay`, or empty for none) until the hub keeps one for the world: a hub that holds none
    /// is told this one, once, and keeps it; after that the hub's holds, set on its operator page
    /// or with `/dn admin global`. Not set: `roleplay`. To go in a later release.
    #[serde(rename = "GlobalRoom")]
    pub global_room: Option<String>,
    /// Where the network's records are kept (stand-in ids, characters' settings, remote friends
    /// and squelches, blocks), relative to this file's folder.
    #[serde(rename = "StorePath")]
    pub store_path: String,
    /// Seconds a character must have played before it may send to the network.
    #[serde(rename = "MinCharacterAgeSeconds")]
    pub min_character_age_seconds: u32,
    /// Show this world's players the players of other phasing worlds where they stand, and show
    /// this world's players there.
    #[serde(rename = "Phasing")]
    pub phasing: bool,
    /// How translucent a player of another world is drawn: 0, solid, to 1, unseen.
    #[serde(
        rename = "PhasingTranslucency",
        deserialize_with = "crate::json::num_f64"
    )]
    pub phasing_translucency: f64,
    /// The radar color of a player of another world, one of the radar's ten (1 to 10).
    #[serde(
        rename = "PhasingRadarColor",
        deserialize_with = "crate::json::num_u32"
    )]
    pub phasing_radar_color: u32,
    /// The most players of other worlds one player is shown at once, the nearest first.
    #[serde(rename = "PhasingMost", deserialize_with = "crate::json::num_u32")]
    pub phasing_most: u32,
    /// Blocks of the map kept out of phasing (`"0xA9B4"`): a character standing in one neither
    /// sees players of other worlds nor is seen by them.
    #[serde(rename = "PhasingOffBlocks")]
    pub phasing_off_blocks: Vec<String>,
    /// The phasing settings the file gave of the wrong kind (a word for a number, a number for a
    /// block), each left out so that the rest of the file loads: phasing stays off, and nothing
    /// else, saying which. Never written to a file.
    #[serde(skip)]
    pub phasing_wrong: Option<String>,
}

impl Default for FederationConfiguration {
    fn default() -> Self {
        Self {
            enabled: false,
            hub_url: "wss://hub.dereth.network".to_owned(),
            slug: String::new(),
            key_file: "network.key".to_owned(),
            global_room: None,
            store_path: "network.json".to_owned(),
            min_character_age_seconds: 0,
            phasing: false,
            phasing_translucency: 0.0,
            phasing_radar_color: 7,
            phasing_most: 30,
            phasing_off_blocks: Vec::new(),
            phasing_wrong: None,
        }
    }
}
