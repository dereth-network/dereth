//! Not ACE (V-server-quests, V-remembered-events): what a shard keeps of quests counted for all
//! its characters, and of events whose state outlives a restart. Names are in lower case.

/// How often the whole shard has done a quest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerQuest {
    pub name: String,
    pub num_times_completed: i32,
    /// Unix time.
    pub last_time_completed: u32,
    /// The layer of the world it was last done at; empty for a world without layers.
    pub layer: String,
}

/// A character that has a quest only the first may have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerQuestClaim {
    pub name: String,
    pub character: u32,
    /// Unix time.
    pub time: u32,
}

/// An event's state as the game last set it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerEvent {
    pub name: String,
    pub state: i32,
    /// What the event's row said then.
    pub row_state: i32,
    /// The layer of the world then; empty for a world without layers.
    pub layer: String,
    /// Unix time.
    pub time: u32,
}

/// All of it, as a server reads it at its start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerState {
    pub quests: Vec<ServerQuest>,
    pub claims: Vec<ServerQuestClaim>,
    pub events: Vec<ServerEvent>,
}

/// One change of it, written whole or not at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerStateChange {
    /// The quest's count, and the claim that made it, if one did.
    Quest(ServerQuest, Option<ServerQuestClaim>),
    /// The quest's count without this character's claim.
    Unclaim(ServerQuest, u32),
    /// Nothing is kept of the quest, nor of who claimed it.
    ForgetQuest(String),
    Event(ServerEvent),
    ForgetEvent(String),
}
