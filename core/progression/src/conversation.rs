//! What a world builder's tool asks a server to try with one of the world's characters, and what
//! the server says came of it: a player walks up, does one thing after another, and the
//! character answers as it would in the game. Nothing of it is kept. Both files are JSON.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::order::{Item, Order};

/// The version of [`Asked`] and [`Answered`] this crate reads and writes.
pub const CONVERSATION_VERSION: u32 = 1;

/// A conversation to try.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    pub version: u32,
    /// The character, by its class.
    pub with: u32,
    /// The player.
    pub player: Order,
    /// The quests the player has done, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub quests: BTreeMap<String, Done>,
    /// What the player has in the pack besides its gear.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub carries: Vec<Item>,
    /// What the player does, in order. An answer is to the question that is open by then.
    #[serde(default)]
    pub does: Vec<Deed>,
    /// What is left to chance falls the same way for the same number.
    #[serde(default)]
    pub luck: u32,
}

/// A quest a player has done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Done {
    /// How many times.
    pub times: u32,
    /// How many seconds ago the last was.
    #[serde(default)]
    pub ago: u32,
}

/// Something a player does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deed {
    /// Uses the character, as a double click does.
    Uses,
    /// Gives it something, which the player gets for it when it isn't in the pack.
    Gives(Item),
    /// Says something for all around to hear.
    Says(String),
    /// Tells it something.
    Tells(String),
    /// Answers its question.
    Answers(bool),
    /// Waits, so many seconds.
    Waits(u32),
    /// Kills it.
    Kills,
}

/// What came of a conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answered {
    pub version: u32,
    /// What the character is called.
    pub name: String,
    /// Whether it stands somewhere in the world, so that it was met there, with all that is
    /// around it; else it was made where the player starts.
    pub stands: bool,
    pub steps: Vec<Step>,
    /// What the player couldn't do.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub undone: Vec<Undone>,
    pub ended: Ended,
    /// The quests of the player that are others now.
    #[serde(default)]
    pub quests: Vec<QuestChange>,
    /// What the player has more or less of now, but for what it does have for the giving.
    #[serde(default)]
    pub items: Vec<ItemChange>,
    /// What the player earned.
    #[serde(default)]
    pub experience: i64,
    #[serde(default)]
    pub luminance: i64,
    /// The player's level before and after.
    pub level: (u32, u32),
}

/// One thing that happened: a line of someone's script that ran, or something the player was told
/// beside those.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// The seconds since the player did the first thing.
    pub at: f32,
    /// What the player had done last, by its place in [`Asked::does`].
    pub deed: usize,
    /// The line that ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<Line>,
    /// What the player was told by it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heard: Vec<Heard>,
}

/// Something the player couldn't do, by its place in [`Asked::does`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Undone {
    pub deed: usize,
    pub why: Why,
}

/// Why a player couldn't do a thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The character isn't there any more.
    Gone,
    /// No question is open.
    NotAsked,
    /// The player hasn't got the thing any more.
    NotHad,
    /// It isn't something that can be killed.
    NotAlive,
}

/// A line of a script: whose, which set it is in, and which of that set's it is, both by their
/// places in the class's own list. No set, when the class hasn't got it any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub class: u32,
    pub name: String,
    pub set: Option<usize>,
    pub action: usize,
    /// The kind of the set and of the line, by the server's numbers.
    pub category: u32,
    pub sort: u32,
}

/// Something the player was told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Heard {
    pub how: How,
    /// Who said it; empty for the game itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub who: String,
    pub text: String,
}

/// How a player is told a thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// Said aloud.
    Says,
    /// Told to the player alone.
    Tells,
    /// Acted: `The guard waves.`
    Acts,
    /// Written among the player's messages.
    Writes,
    /// In a window of its own.
    Shows,
    /// Asked, with a yes and a no.
    Asks,
    /// Refused by the game; the text is the number of the reason, and after a space whatever goes
    /// with it.
    Refuses,
}

/// How a conversation ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ended {
    /// Nothing more comes of what the player did.
    Done,
    /// The player is asked a thing and hasn't answered.
    Asked,
    /// It went on for longer than is waited for.
    Unfinished,
}

/// A quest that is another now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestChange {
    pub name: String,
    /// How many times it was done before, and is now; `None` where the player hasn't it.
    pub before: Option<u32>,
    pub after: Option<u32>,
}

/// Something the player has more or less of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemChange {
    pub class: u32,
    pub name: String,
    pub change: i64,
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the files between the world builder and its server)
    use super::*;

    #[test]
    fn what_a_player_does_is_written_by_word() {
        let deeds = vec![
            Deed::Uses,
            Deed::Gives(Item { class: 7, count: 2 }),
            Deed::Says("hail".into()),
            Deed::Answers(true),
        ];
        let text = serde_json::to_string(&deeds).unwrap();
        assert_eq!(
            text,
            r#"["uses",{"gives":{"class":7,"count":2}},{"says":"hail"},{"answers":true}]"#
        );
        assert_eq!(serde_json::from_str::<Vec<Deed>>(&text).unwrap(), deeds);
    }
}
