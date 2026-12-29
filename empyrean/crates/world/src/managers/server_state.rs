//! Not ACE (V-server-quests, V-remembered-events): quests counted for the whole server, and events
//! whose state outlives a restart. ACE counts every quest for each character (or fellowship) alone
//! and starts every event as its row says.
//!
//! A world marks its rows ([`empyrean_content::server_marks`]); the shard keeps the counts, the
//! claims and the states ([`empyrean_store::server_state`]), and this holds them while the server
//! runs. Everything that asks [`crate::managers::quest_manager`] for a marked quest by name sees
//! the server's count.
//!
//! A quest only the first may have is claimed: the claim is in the database before anything is
//! handed out for it, so that two characters never have it, whatever stops the server. A crash
//! after it can lose the reward, which an operator gives back ([`erase`]).

use std::collections::{BTreeMap, HashMap};

use empyrean_content::models::world::Quest;
use empyrean_content::server_marks::ServerQuest as Counting;
use empyrean_content::world_migrations::Forgotten;
use empyrean_entity::enums::GameEventState;
use empyrean_entity::ObjectGuid;
use empyrean_store::models::shard::CharacterPropertiesQuestRegistry;
use empyrean_store::server_state::{ServerEvent, ServerQuest, ServerQuestClaim, ServerStateChange};

use crate::managers::property_manager;
use crate::World;

/// What the shard keeps for the whole server, by name in lower case.
#[derive(Debug, Default)]
pub struct ServerState {
    quests: HashMap<String, ServerQuest>,
    /// Who has claimed each quest only the first may have, and when.
    claims: HashMap<String, BTreeMap<u32, u32>>,
    events: HashMap<String, ServerEvent>,
    /// The world's last layer; empty for a world without layers.
    layer: String,
    /// The objects whose script claimed something for a character, who is saved once it has ended.
    paying: Vec<(ObjectGuid, ObjectGuid)>,
}

/// A claim made, with what there was before it.
#[derive(Debug)]
pub struct Claimed {
    name: String,
    character: u32,
    quest: Option<ServerQuest>,
    claim: Option<u32>,
}

/// One quest as [`list`] tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub quest: ServerQuest,
    /// `None` for a quest this month's world doesn't mark.
    pub counting: Option<Counting>,
    pub max_solves: Option<i32>,
    /// The characters that claimed it, the first one first.
    pub claims: Vec<ServerQuestClaim>,
}

/// `(uint)Time.GetUnixTime()`.
fn unix_time_now(w: &World) -> u32 {
    use empyrean_common::dotnet::CsCast;
    w.now.unix_time.cs_cast()
}

/// Reads what the shard keeps, forgets what the world's later layers say to, and gives each
/// remembered event its state. Asked once, when the events' rows are read and before anything in
/// the world asks for one.
///
/// # Panics
/// When the shard can't be read: a server that doesn't know who was first would pay again.
pub fn load(w: &mut World) {
    let saved = w
        .shard
        .base_database()
        .server_state()
        .unwrap_or_else(|e| panic!("the server's quests and events can't be read: {e}"));
    let layers = w.content.get_world_migrations();
    // What the layers after `layer` forget; `None` when the world isn't at a month after it.
    let forgotten_after = |layer: &str| {
        let after = if layer.is_empty() {
            0
        } else {
            1 + layers.iter().position(|l| l.layer == layer)?
        };
        Some(layers[after..].iter().flat_map(|l| &l.forget))
    };
    let mut state = ServerState {
        layer: layers.last().map(|l| l.layer.clone()).unwrap_or_default(),
        ..ServerState::default()
    };
    for quest in saved.quests {
        let forget = Forgotten::Quest(quest.name.clone());
        if forgotten_after(&quest.layer).is_some_and(|mut f| f.any(|x| *x == forget)) {
            log::info!(
                "[SERVERQUEST] {}: a later month starts it again",
                quest.name
            );
            write_forget(w, ServerStateChange::ForgetQuest(quest.name));
            continue;
        }
        state.quests.insert(quest.name.clone(), quest);
    }
    for claim in saved.claims {
        if state.quests.contains_key(&claim.name) {
            state
                .claims
                .entry(claim.name)
                .or_default()
                .insert(claim.character, claim.time);
        }
    }
    let marks = w.content.get_server_marks();
    for event in saved.events {
        let Some(row) = w.event_manager.get(&event.name).map(|e| e.state) else {
            continue; // another world's, or another month's
        };
        let Some(mut forget) = forgotten_after(&event.layer) else {
            log::info!(
                "[EVENT] {}: remembered at {}, which this world doesn't have; its month's state holds",
                event.name,
                event.layer
            );
            continue;
        };
        let forgotten = forget.any(|x| *x == Forgotten::Event(event.name.clone()));
        if forgotten || row != event.row_state || !marks.remembers(&event.name) {
            log::info!(
                "[EVENT] {}: a later month sets it, and its remembered state is forgotten",
                event.name
            );
            write_forget(w, ServerStateChange::ForgetEvent(event.name));
            continue;
        }
        w.event_manager.set_state(&event.name, event.state);
        log::info!(
            "[EVENT] {}: {:?}, as it was left",
            event.name,
            GameEventState(event.state)
        );
        state.events.insert(event.name.clone(), event);
    }
    w.server_state = state;
}

/// What a later month ends. If it can't be written now, the next start says it again.
fn write_forget(w: &World, change: ServerStateChange) {
    if let Err(e) = w.shard.base_database().change_server_state(&change) {
        log::error!("[DATABASE] {change:?} was not saved: {e}");
    }
}

// ---- quests -----------------------------------------------------------------------------------

/// Whether the operator gives each character what only the first may have.
fn first_is_per_character(w: &World) -> bool {
    property_manager::get_bool(w, "first_on_server_per_character", false, true).item
}

/// How the quest is counted for the server; `None` for a quest each character does alone.
#[must_use]
pub fn counting(w: &World, quest_name: &str) -> Option<Counting> {
    match w.content.get_server_marks().quest(quest_name) {
        Some(Counting::First) if first_is_per_character(w) => None,
        counting => counting,
    }
}

/// The quest's row with the limit that holds here: one for each character, when the operator gives
/// each what only the first may have.
#[must_use]
pub fn limited(w: &World, quest: std::sync::Arc<Quest>) -> std::sync::Arc<Quest> {
    if quest.max_solves > 1
        && w.content.get_server_marks().quest(&quest.name) == Some(Counting::First)
        && first_is_per_character(w)
    {
        return std::sync::Arc::new(Quest {
            max_solves: 1,
            ..Quest::clone(&quest)
        });
    }
    quest
}

/// The server's count of a quest, as a character's registry has its own; `None` before the first.
#[must_use]
pub fn registry(w: &World, quest_name: &str) -> Option<CharacterPropertiesQuestRegistry> {
    let quest = w.server_state.quests.get(&quest_name.to_lowercase())?;
    (quest.num_times_completed != 0).then(|| CharacterPropertiesQuestRegistry {
        quest_name: quest.name.clone(),
        num_times_completed: quest.num_times_completed,
        last_time_completed: quest.last_time_completed,
        ..CharacterPropertiesQuestRegistry::default()
    })
}

/// Whether this character has claimed the quest.
#[must_use]
pub fn has_claimed(w: &World, quest_name: &str, character: u32) -> bool {
    w.server_state
        .claims
        .get(&quest_name.to_lowercase())
        .is_some_and(|c| c.contains_key(&character))
}

/// The quest one step on from what the server has of it.
fn solved(w: &World, name: &str, completions: i32) -> ServerQuest {
    ServerQuest {
        name: name.to_owned(),
        num_times_completed: completions,
        last_time_completed: unix_time_now(w),
        layer: w.server_state.layer.clone(),
    }
}

/// Counts a claim of the quest, by `character` unless a fellowship makes it, once it is in the
/// database. Whoever asks has found that it can be solved. `None` when it could not be written:
/// nothing may be handed out.
pub fn claim(w: &mut World, quest_name: &str, character: Option<u32>) -> Option<Claimed> {
    let name = quest_name.to_lowercase();
    let before = w.server_state.quests.get(&name).cloned();
    let completions = before.as_ref().map_or(0, |q| q.num_times_completed);
    let quest = solved(w, &name, completions.saturating_add(1));
    let claim = character.map(|character| ServerQuestClaim {
        name: name.clone(),
        character,
        time: quest.last_time_completed,
    });
    let who = character.map_or_else(|| "a fellowship".to_owned(), |c| format!("0x{c:08X}"));
    let change = ServerStateChange::Quest(quest.clone(), claim);
    let recorded = record_first(w, &format!("{who}'s claim of quest {name}"), |db| {
        db.change_server_state(&change).map(|()| true)
    });
    if !recorded {
        return None;
    }
    log::info!(
        "[SERVERQUEST] {who} claimed {name}: {} on this server",
        quest.num_times_completed
    );
    let time = quest.last_time_completed;
    w.server_state.quests.insert(name.clone(), quest);
    let claimed = character
        .and_then(|c| (w.server_state.claims.entry(name.clone()).or_default()).insert(c, time));
    Some(Claimed {
        name,
        character: character.unwrap_or_default(),
        quest: before,
        claim: claimed,
    })
}

/// Gives a claim back in the step that made it, when what it was for could not be handed over.
pub fn give_back(w: &mut World, claimed: Claimed) {
    let Claimed {
        name,
        character,
        quest,
        claim,
    } = claimed;
    let before = quest.unwrap_or_else(|| solved(w, &name, 0));
    let change = match claim {
        Some(time) => ServerStateChange::Quest(
            before.clone(),
            Some(ServerQuestClaim {
                name: name.clone(),
                character,
                time,
            }),
        ),
        None => ServerStateChange::Unclaim(before.clone(), character),
    };
    let written = w.shard.base_database().change_server_state(&change);
    if let Err(e) = written {
        log::error!(
            "[SERVERQUEST] 0x{character:08X}'s claim of {name} could not be given back: {e}"
        );
        return;
    }
    let claims = w.server_state.claims.entry(name.clone()).or_default();
    match claim {
        Some(time) => claims.insert(character, time),
        None => claims.remove(&character),
    };
    w.server_state.quests.insert(name, before);
}

/// Sets how often everyone together has done a quest; saved with the queued writes, so a crash can
/// lose the last few.
pub fn set_total(w: &mut World, quest_name: &str, completions: i32) {
    let name = quest_name.to_lowercase();
    let quest = solved(w, &name, completions);
    w.shard
        .change_server_state(ServerStateChange::Quest(quest.clone(), None));
    w.server_state.quests.insert(name, quest);
}

/// The quests with a count or a claim, by name.
#[must_use]
pub fn list(w: &World) -> Vec<Listed> {
    let marks = w.content.get_server_marks();
    let mut out: Vec<Listed> = w
        .server_state
        .quests
        .values()
        .filter(|q| q.num_times_completed != 0)
        .map(|q| {
            let mut claims: Vec<ServerQuestClaim> = w
                .server_state
                .claims
                .get(&q.name)
                .into_iter()
                .flatten()
                .map(|(&character, &time)| ServerQuestClaim {
                    name: q.name.clone(),
                    character,
                    time,
                })
                .collect();
            claims.sort_by_key(|c| (c.time, c.character));
            Listed {
                quest: q.clone(),
                counting: marks.quest(&q.name),
                max_solves: w.content.get_cached_quest(&q.name).map(|r| r.max_solves),
                claims,
            }
        })
        .collect();
    out.sort_by(|a, b| a.quest.name.cmp(&b.quest.name));
    out
}

/// Forgets the quest for the whole server, or one character's claim of it, and takes the stamp of
/// it off whoever's claim that was, in the world or not, so that they can do it again. Whether
/// there was anything to forget.
///
/// # Errors
/// When it can't be written; nothing is changed.
pub fn erase(
    w: &mut World,
    quest_name: &str,
    character: Option<u32>,
) -> Result<bool, empyrean_store::StoreError> {
    let name = quest_name.to_lowercase();
    let claims = w.server_state.claims.get(&name);
    let characters: Vec<u32> = match character {
        Some(c) if claims.is_some_and(|x| x.contains_key(&c)) => vec![c],
        Some(_) => return Ok(false),
        None => claims.into_iter().flat_map(|c| c.keys().copied()).collect(),
    };
    let Some(quest) = w.server_state.quests.get(&name).cloned() else {
        return Ok(false);
    };
    // A claim is written past the queue, so what ends one is too. A total has its place in it.
    let total = w.content.get_server_marks().quest(&name) == Some(Counting::Total);
    let write = |w: &World, change: ServerStateChange| {
        if total {
            w.shard.change_server_state(change);
            return Ok(());
        }
        w.shard.base_database().change_server_state(&change)
    };
    if let Some(character) = character {
        let quest = ServerQuest {
            num_times_completed: quest.num_times_completed.saturating_sub(1).max(0),
            ..quest
        };
        write(w, ServerStateChange::Unclaim(quest.clone(), character))?;
        w.server_state.quests.insert(name.clone(), quest);
        if let Some(claims) = w.server_state.claims.get_mut(&name) {
            claims.remove(&character);
        }
    } else {
        write(w, ServerStateChange::ForgetQuest(name.clone()))?;
        w.server_state.quests.remove(&name);
        w.server_state.claims.remove(&name);
    }
    for character in characters {
        let player = ObjectGuid::new(character);
        if w.objects
            .get(player)
            .is_some_and(crate::world_objects::world_object::WorldObject::is_player)
        {
            crate::managers::quest_manager::erase(
                w,
                &mut crate::managers::quest_manager::QuestOwner::Creature(player),
                &name,
            );
        } else {
            w.shard.erase_character_quest(character, name.clone());
        }
    }
    Ok(true)
}

// ---- the save after a claim -------------------------------------------------------------------

/// A claim was made for `player` by a script of `emoter`: the player is saved when it has ended,
/// as what it pays may be no item, which is saved at once, but experience or a title.
pub(crate) fn pays(w: &mut World, emoter: ObjectGuid, player: ObjectGuid) {
    if !w.server_state.paying.contains(&(emoter, player)) {
        w.server_state.paying.push((emoter, player));
    }
}

/// A script of `emoter` has ended.
pub(crate) fn script_ended(w: &mut World, emoter: ObjectGuid) {
    if w.server_state.paying.is_empty() {
        return;
    }
    let (ended, others) = std::mem::take(&mut w.server_state.paying)
        .into_iter()
        .partition(|(e, _)| *e == emoter);
    w.server_state.paying = others;
    save(w, ended);
}

/// Saves whoever a script paid that ended without a word, with the object it ran on.
pub(crate) fn tick(w: &mut World) {
    if w.server_state.paying.is_empty() {
        return;
    }
    let (ended, running) = std::mem::take(&mut w.server_state.paying)
        .into_iter()
        .partition(|(emoter, _)| {
            (w.objects.get(*emoter)).is_none_or(|o| !o.wo.world_object.emote_manager.is_busy)
        });
    w.server_state.paying = running;
    save(w, ended);
}

fn save(w: &mut World, paid: Vec<(ObjectGuid, ObjectGuid)>) {
    for (_, player) in paid {
        // One who left has been saved in leaving.
        if w.objects.contains(player) {
            crate::world_objects::player_database::save_player_to_database(w, player);
        }
    }
}

// ---- events -----------------------------------------------------------------------------------

/// Remembers an event's state, if the world marks it.
pub(crate) fn event_changed(w: &mut World, event_name: &str, state: i32) {
    if !w.content.get_server_marks().remembers(event_name) {
        return;
    }
    let Some(row) = w.content.get_cached_event(event_name) else {
        return;
    };
    let name = event_name.to_lowercase();
    let known = w.server_state.events.get(&name);
    if known.is_some_and(|e| e.state == state && e.row_state == row.state) {
        return;
    }
    let event = ServerEvent {
        name: name.clone(),
        state,
        row_state: row.state,
        layer: w.server_state.layer.clone(),
        time: unix_time_now(w),
    };
    w.shard
        .change_server_state(ServerStateChange::Event(event.clone()));
    w.server_state.events.insert(name, event);
}

/// The unix time since which the event's state is remembered; `None` for one that is as its row
/// says.
#[must_use]
pub fn remembered_since(w: &World, event_name: &str) -> Option<u32> {
    let event = w.server_state.events.get(&event_name.to_lowercase())?;
    Some(event.time)
}

/// Forgets a remembered event's state and gives it its row's again; `None` for an event the world
/// doesn't remember.
pub fn forget_event(w: &mut World, event_name: &str) -> Option<GameEventState> {
    if !w.content.get_server_marks().remembers(event_name) {
        return None;
    }
    let row = w.content.get_cached_event(event_name)?.state;
    let name = event_name.to_lowercase();
    w.server_state.events.remove(&name);
    w.shard
        .change_server_state(ServerStateChange::ForgetEvent(name));
    w.event_manager.set_state(event_name, row);
    Some(GameEventState(row))
}

// ---- what is written first --------------------------------------------------------------------

/// Writes something only the first may have, and waits for it. A queued save could let a player
/// have it before the shard recorded it. Whether it was written, and nobody had it before.
pub(crate) fn record_first(
    w: &World,
    what: &str,
    write: impl FnOnce(
        &mut dyn empyrean_store::ShardDatabase,
    ) -> Result<bool, empyrean_store::StoreError>,
) -> bool {
    match write(&mut **w.shard.base_database()) {
        Ok(recorded) => recorded,
        Err(error) => {
            log::error!("Could not record {what}, withholding it: {error}");
            false
        }
    }
}
