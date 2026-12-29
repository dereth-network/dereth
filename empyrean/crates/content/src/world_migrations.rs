//! Not ACE (V-layer-migrations). A layer can change a character's items, spells, training
//! or saved positions. A pack names the layers up to its own in lineage order, each with its
//! changes or none. The server applies each change once when a character enters the world. The last
//! layer is the pack's own, whose month the world plays.

mod rooms;

pub use rooms::{check_room_sources, Rooms};

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::PackError;
use crate::pack::{Codec, Cursor};

/// A thing a character may hold or learn, or a place it may have saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Held {
    Weenie(u32),
    Spell(u32),
    IndividualSkills,
    ConsolidatedSkills,
    Appraisal,
    Tinkering,
    SpecializationXp,
    SpecializationRanks,
    WithoutSalvaging,
    Salvaging,
    Rooms(Rooms),
}

impl Held {
    /// The thing in the form the world's files use.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (kind, id) = text.trim().split_once(char::is_whitespace)?;
        match (kind, id.trim()) {
            ("weenie", n) => Some(Self::Weenie(n.parse().ok()?)),
            ("spell", n) => Some(Self::Spell(n.parse().ok()?)),
            ("rooms", rest) => Some(Self::Rooms(Rooms::parse(rest)?)),
            ("skills", "individual") => Some(Self::IndividualSkills),
            ("skills", "consolidated") => Some(Self::ConsolidatedSkills),
            ("skills", "appraisal") => Some(Self::Appraisal),
            ("skills", "tinkering") => Some(Self::Tinkering),
            ("skills", "specialization-xp") => Some(Self::SpecializationXp),
            ("skills", "specialization-ranks") => Some(Self::SpecializationRanks),
            ("skills", "without-salvaging") => Some(Self::WithoutSalvaging),
            ("skills", "salvaging") => Some(Self::Salvaging),
            _ => None,
        }
    }

    /// The replacement and the feature switch that permits it in that layer.
    #[must_use]
    pub fn training_change(self) -> Option<(Self, &'static str, bool)> {
        match self {
            Self::IndividualSkills => {
                Some((Self::ConsolidatedSkills, "consolidated_weapon_skills", true))
            }
            Self::Appraisal => Some((Self::Tinkering, "tinkering", true)),
            Self::SpecializationXp => Some((
                Self::SpecializationRanks,
                "creation_skill_bonus_as_experience",
                false,
            )),
            Self::WithoutSalvaging => Some((Self::Salvaging, "salvaging", true)),
            _ => None,
        }
    }

    /// A skill change reconciles the original training once. It has no reverse
    /// operation and never pays out currency.
    ///
    /// # Errors
    /// An unsupported change of kind or direction.
    pub fn check_target(self, to: Option<Self>) -> Result<(), String> {
        match (self, to) {
            (Self::Weenie(_) | Self::Spell(_), None) => Ok(()),
            (Self::Weenie(a), Some(Self::Weenie(b))) | (Self::Spell(a), Some(Self::Spell(b)))
                if a != b =>
            {
                Ok(())
            }
            (Self::Weenie(_) | Self::Spell(_), Some(target)) => Err(format!("becomes {target}")),
            (Self::Rooms(a), Some(Self::Rooms(b))) => a.check_target(b),
            (Self::Rooms(_), _) => Err("a room move needs a destination".into()),
            (source, dest) => match source.training_change() {
                Some((target, _, _)) if dest == Some(target) => Ok(()),
                Some((target, _, _)) => Err(format!("{source} can only become {target}")),
                None => Err(format!("{source} is not an original skill set")),
            },
        }
    }
}

impl std::fmt::Display for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Weenie(class) => write!(f, "weenie {class}"),
            Self::Spell(id) => write!(f, "spell {id}"),
            Self::IndividualSkills => f.write_str("skills individual"),
            Self::ConsolidatedSkills => f.write_str("skills consolidated"),
            Self::Appraisal => f.write_str("skills appraisal"),
            Self::Tinkering => f.write_str("skills tinkering"),
            Self::SpecializationXp => f.write_str("skills specialization-xp"),
            Self::SpecializationRanks => f.write_str("skills specialization-ranks"),
            Self::WithoutSalvaging => f.write_str("skills without-salvaging"),
            Self::Salvaging => f.write_str("skills salvaging"),
            Self::Rooms(rooms) => rooms.fmt(f),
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

/// What a layer's month is called, and the day it began.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Month {
    pub title: String,
    /// `YYYY-MM-DD`.
    pub date: String,
}

/// One layer's migrations; none, for a layer that is only named as one the world has had.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerMigrations {
    /// The layer, by its id.
    pub layer: String,
    /// Its month; `None` for a base that is no month of the game's, and in a pack made before packs
    /// said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<Month>,
    pub migrations: Vec<Migration>,
    /// The quests counted for the whole server and the remembered events the layer forgets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forget: Vec<Forgotten>,
}

/// A thing the server remembers, by name in lower case.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Forgotten {
    Quest(String),
    Event(String),
}

impl Forgotten {
    /// The thing in the form the world's files use.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (kind, name) = text.trim().split_once(char::is_whitespace)?;
        let name = name.trim().to_lowercase();
        match kind {
            _ if name.is_empty() => None,
            "quest" => Some(Self::Quest(name)),
            "event" => Some(Self::Event(name)),
            _ => None,
        }
    }
}

impl LayerMigrations {
    /// Whether this is the transition to the combined weapon skills.
    #[must_use]
    pub fn consolidates_skills(&self) -> bool {
        self.migrations
            .iter()
            .any(|m| m.item == Held::IndividualSkills)
    }

    /// The last migrated layer must be unambiguous. Each training change can occur once.
    ///
    /// # Errors
    /// A repeated layer or skill change.
    pub fn check_sequence<'a>(layers: impl IntoIterator<Item = &'a Self>) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        let mut training = BTreeSet::new();
        for layer in layers {
            if !seen.insert(&layer.layer) {
                return Err(format!("{}: migrations twice", layer.layer));
            }
            for m in &layer.migrations {
                if m.item.training_change().is_some() && !training.insert(m.item) {
                    return Err(format!("{}: {} migrated twice", layer.layer, m.item));
                }
            }
        }
        Ok(())
    }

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
            m.item
                .check_target(m.to)
                .map_err(|e| format!("{}: {e}", at()))?;
            if m.to.is_some() && m.refund_pyreals != 0 {
                return Err(format!("{}: a refund goes with a thing taken away", at()));
            }
        }
        check_room_sources(self.migrations.iter().map(|m| m.item))
            .map_err(|e| format!("{}: {e}", self.layer))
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
