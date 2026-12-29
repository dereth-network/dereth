//! Not ACE.
//! Divergence: V-server-quests, V-remembered-events
//! Quests that only the first on the server may have, quests that everyone's solves add up for, and
//! events whose state outlives a restart: from an NPC, from the ground, over a restart, from month
//! to month and at an operator's word.
//! Fixture: a virtual-time TestServer, isolated stores and synthetic dats.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_primitives::ObjectId;
use dereth_protocol::items::InventoryPutItemInContainer;
use empyrean_command::command_manager;
use empyrean_common::clock::VirtualClock;

use empyrean_content::models::world::{Event, Quest};
use empyrean_content::server_marks::ServerQuest as Counting;
use empyrean_content::world_migrations::{Forgotten, LayerMigrations};
use empyrean_content::MemContent;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::{
    EmoteCategory, EmoteType, GameEventState, PropertyBool, PropertyDataId, PropertyInt,
    PropertyInt64, PropertyString, WeenieType,
};
use empyrean_entity::models::properties_emote::PropertiesEmote;
use empyrean_entity::models::properties_emote_action::PropertiesEmoteAction;
use empyrean_entity::ObjectGuid;
use empyrean_net::SessionId;
use empyrean_store::models::shard::{Character, CharacterPropertiesQuestRegistry};
use empyrean_store::server_state::{ServerEvent, ServerQuest, ServerQuestClaim, ServerStateChange};
use empyrean_store::{MemShard, ShardHandle, SqliteShard};
use empyrean_testkit::land::{self, TEST_SETUP};
use empyrean_testkit::{ClientId, EmptyShard, TestServer};
use empyrean_world::entity::i_player::IPlayer;
use empyrean_world::managers::player_manager::{OnlinePlayer, OrdinalIgnoreCase};
use empyrean_world::managers::quest_manager::{self, QuestOwner};
use empyrean_world::managers::{event_manager, guid_manager, property_manager, server_state};
use empyrean_world::world_objects::managers::emote_manager;
use empyrean_world::World;

use crate::inventory::player_inventory::{
    at, content as inventory_content, drop_on_ground, join, new_object, weenie, ALPHA, BRAVO,
};
use crate::support::messages::got;

const CHARLIE: u32 = 0x5000_0003;
const NPC: u32 = 90;
/// A gem that only the first may pick up.
const PRIZE: u32 = 91;

const FIRST: &str = "FirstBlade";
const TOTAL: &str = "StonesBrought";
const GATE: &str = "TheGate";
const FAIR: &str = "TheFair";
const EARLIER: &str = "2001-01-earlier";
const LATER: &str = "2001-02-later";

const YOURS: &str = "It is yours.";
const GONE: &str = "It is gone.";

fn quest(id: u32, name: &str, max_solves: i32) -> Quest {
    Quest {
        id,
        name: name.to_owned(),
        max_solves,
        message: Some(String::new()),
        ..Quest::default()
    }
}

fn event(id: u32, name: &str, state: GameEventState) -> Event {
    Event {
        id,
        name: name.to_owned(),
        start_time: -1,
        end_time: -1,
        state: state.0,
        ..Event::default()
    }
}

/// A world with a quest only the first `firsts` may have, one everyone does together, and two
/// events that are off, of which it remembers the gate's.
fn content(firsts: i32) -> MemContent {
    content_with(firsts, GameEventState::Off)
}

/// [`content`] with the gate's event in this state.
fn content_with(firsts: i32, gate: GameEventState) -> MemContent {
    inventory_content()
        .weenie(weenie(NPC, "Guard", WeenieType::Creature))
        .weenie(
            weenie(PRIZE, "Prize", WeenieType::Generic)
                .with_int(PropertyInt::EncumbranceVal, 5)
                .with_string(PropertyString::Quest, FIRST),
        )
        .quest(quest(1, FIRST, firsts))
        .server_quest(FIRST, Counting::First)
        .quest(quest(2, TOTAL, -1))
        .server_quest(TOTAL, Counting::Total)
        .event(event(1, GATE, gate))
        .remembered_event(GATE)
        .event(event(2, FAIR, GameEventState::Off))
}

/// The world after a month: `forget` is what its second layer forgets.
fn at_later(content: MemContent, forget: Vec<Forgotten>) -> MemContent {
    let layer = |layer: &str, forget| LayerMigrations {
        layer: layer.to_owned(),
        month: None,
        migrations: Vec::new(),
        forget,
    };
    content
        .migrations(layer(EARLIER, Vec::new()))
        .migrations(layer(LATER, forget))
}

fn server(content: MemContent, setup: impl FnOnce(&mut World)) -> TestServer {
    let mut ts = TestServer::with_setup(
        empyrean_testkit::dats::with_stat_tables(
            FakeDats::new().with_xp_table(empyrean_dat::fake::sample::xp_table()),
        )
        .build()
        .expect("fake dats"),
        |w| {
            w.content = Arc::new(content);
            guid_manager::initialize(w, &mut EmptyShard);
            setup(w);
        },
    );
    land::use_flat_land_with_test_setup(&mut ts.world, &[0xA9B4], 0);
    ts
}

/// A server on the shard file `db`, as it was left.
fn on_file(content: MemContent, db: &Path) -> TestServer {
    server(content, |w| w.shard = sqlite(db))
}

fn sqlite(db: &Path) -> ShardHandle<World> {
    let shard = SqliteShard::open(db).expect("a shard file");
    ShardHandle::synchronous(Box::new(shard), Arc::new(VirtualClock::default()))
}

/// A folder of the test's own, removed with it.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("server-quests")
            .join(format!("{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn shard(&self) -> PathBuf {
        self.0.join("shard.db")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One player beside the guard, by name.
struct Someone {
    id: ClientId,
    guid: ObjectGuid,
}

fn enter(ts: &mut TestServer, guid: u32) -> Someone {
    let name = name_of(guid);
    let (id, _): (_, SessionId) = join(ts, &name.to_lowercase(), guid, name, at(20.0, 20.0), 100);
    let online = OnlinePlayer {
        guid: ObjectGuid::new(guid),
        account: None,
    };
    let players = &mut ts.world.player_manager;
    players.online_players.insert(guid, online);
    let guid = ObjectGuid::new(guid);
    let known = IPlayer::Online(guid);
    (players.player_names).insert(OrdinalIgnoreCase(name.to_owned()), known);
    character(ts, guid).id = guid.full();
    Someone { id, guid }
}

fn name_of(guid: u32) -> &'static str {
    match guid {
        ALPHA => "Alpha",
        BRAVO => "Bravo",
        CHARLIE => "Charlie",
        _ => panic!("nobody"),
    }
}

fn character(ts: &mut TestServer, guid: ObjectGuid) -> &mut Character {
    let o = ts.world.objects.get_mut(guid).expect("in the world");
    let player = &mut o.player.as_mut().expect("a player").player;
    player.character.as_mut().expect("a character")
}

fn say(delay: f32, text: &str) -> PropertiesEmoteAction {
    action(EmoteType::Tell, delay, text)
}

fn action(t: EmoteType, delay: f32, message: &str) -> PropertiesEmoteAction {
    PropertiesEmoteAction {
        r#type: t.0.cast_unsigned(),
        delay,
        message: Some(message.to_owned()),
        ..PropertiesEmoteAction::default()
    }
}

fn set(
    category: EmoteCategory,
    quest: Option<&str>,
    actions: Vec<PropertiesEmoteAction>,
) -> PropertiesEmote {
    PropertiesEmote {
        category,
        probability: 1.0,
        quest: quest.map(str::to_owned),
        properties_emote_action: actions,
        ..PropertiesEmote::default()
    }
}

/// An NPC who solves `quest` for whoever uses it, and then does `pays`.
fn guard(ts: &mut TestServer, quest: &str, pays: Vec<PropertiesEmoteAction>) -> ObjectGuid {
    let g = new_object(&mut ts.world, NPC);
    let o = ts.world.objects.get_mut(g).unwrap();
    o.set_location(Some(at(20.5, 20.0)));
    o.biota.properties_emote = Some(Arc::new(vec![
        set(
            EmoteCategory::Use,
            None,
            vec![action(EmoteType::UpdateQuest, 0.0, quest)],
        ),
        set(EmoteCategory::QuestSuccess, Some(quest), pays),
        set(
            EmoteCategory::QuestFailure,
            Some(quest),
            vec![say(0.0, GONE)],
        ),
    ]));
    assert!(empyrean_world::managers::landblock_manager::add_object(
        &mut ts.world,
        g,
        false
    ));
    ts.advance(0.1);
    g
}

/// Uses the NPC, and what it tells the player until its script has ended.
fn uses(ts: &mut TestServer, who: &Someone, npc: ObjectGuid) -> Vec<String> {
    let before = ts.received_raw(who.id).len();
    emote_manager::on_use(&mut ts.world, npc, who.guid);
    ts.advance(0.3);
    assert!(
        !emote_manager::is_busy(&ts.world, npc),
        "the script is done"
    );
    tells(ts, who, before)
}

fn tells(ts: &TestServer, who: &Someone, before: usize) -> Vec<String> {
    use dereth_protocol::comms::CommunicationHearDirectSpeech;
    got(ts, who.id, before)
        .iter()
        .filter(|m| m.kind == 0x02BD)
        .map(|m| m.decode::<CommunicationHearDirectSpeech>().message)
        .collect()
}

/// The lines of the server's own that the player got since `before`.
fn lines(ts: &TestServer, who: &Someone, before: usize) -> Vec<String> {
    use dereth_protocol::comms::CommunicationTextboxString;
    got(ts, who.id, before)
        .iter()
        .filter(|m| m.kind == 0xF7E0)
        .map(|m| m.decode::<CommunicationTextboxString>().text)
        .collect()
}

/// What the shard has of a quest: its count and who claimed it.
fn kept(ts: &TestServer, quest: &str) -> (i32, Vec<u32>) {
    let state = ts.shard().server_state().expect("readable");
    let name = quest.to_lowercase();
    let count = (state.quests.iter().find(|q| q.name == name)).map_or(0, |q| q.num_times_completed);
    let mut claims: Vec<u32> = (state.claims.iter().filter(|c| c.name == name))
        .map(|c| c.character)
        .collect();
    claims.sort_unstable();
    (count, claims)
}

/// The prize on the ground, as a generator puts it there.
fn prize_at(ts: &mut TestServer, x: f32) -> ObjectGuid {
    let prize = drop_on_ground(&mut ts.world, PRIZE, at(x, 20.0));
    let o = ts.world.objects.get_mut(prize).unwrap();
    o.set_generator_id(Some(0x7000_0001));
    ts.advance(0.1);
    prize
}

fn picks_up(ts: &mut TestServer, who: &Someone, item: ObjectGuid) -> Vec<String> {
    let before = ts.received_raw(who.id).len();
    ts.send_game_action(
        who.id,
        &InventoryPutItemInContainer {
            item: ObjectId(item.full()),
            container: ObjectId(who.guid.full()),
            slot: 0,
        },
    );
    ts.advance(1.0);
    lines(ts, who, before)
}

/// Types a command at the server's console, and what it answers.
fn console(ts: &mut TestServer, command: &str, words: &[&str]) -> Vec<String> {
    command_manager::initialize(None);
    let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    command_manager::start_console_capture();
    command_manager::run_console_command(
        &mut ts.world,
        command,
        Some(command.to_owned()),
        Some(words),
    );
    command_manager::take_console_output()
}

fn on_the_ground(ts: &TestServer, item: ObjectGuid) -> bool {
    let o = ts.world.objects.get(item).expect("still an object");
    o.current_landblock.is_some()
}

fn has_stamp(ts: &TestServer, who: &Someone) -> bool {
    let o = ts.world.objects.get(who.guid).expect("in the world");
    let player = &o.player.as_ref().expect("a player").player;
    let character = player.character.as_ref().expect("a character");
    character.get_quest(FIRST).is_some()
}

// ------------------------------------------------------------------ the first

#[test]
fn only_the_first_player_gets_what_only_the_first_may_have() {
    let mut ts = server(content(1), |_| {});
    let (alpha, bravo) = (enter(&mut ts, ALPHA), enter(&mut ts, BRAVO));
    let npc = guard(&mut ts, FIRST, vec![say(0.0, YOURS)]);

    assert_eq!(uses(&mut ts, &alpha, npc), [YOURS]);
    assert_eq!(uses(&mut ts, &bravo, npc), [GONE]);
    assert_eq!(uses(&mut ts, &alpha, npc), [GONE]);
    assert_eq!(kept(&ts, FIRST), (1, vec![ALPHA]));
    assert!(has_stamp(&ts, &alpha), "the winner lists it");
    assert!(!has_stamp(&ts, &bravo));
}

#[test]
fn nobody_takes_two_of_what_the_first_few_may_have() {
    let mut ts = server(content(2), |_| {});
    let [alpha, bravo, charlie] = [ALPHA, BRAVO, CHARLIE].map(|g| enter(&mut ts, g));
    let npc = guard(&mut ts, FIRST, vec![say(0.0, YOURS)]);

    assert_eq!(uses(&mut ts, &alpha, npc), [YOURS]);
    assert_eq!(uses(&mut ts, &alpha, npc), [GONE]);
    assert_eq!(uses(&mut ts, &bravo, npc), [YOURS]);
    assert_eq!(uses(&mut ts, &charlie, npc), [GONE]);
    assert_eq!(kept(&ts, FIRST), (2, vec![ALPHA, BRAVO]));
}

#[test]
fn a_claim_is_in_the_shard_before_its_reward_and_the_player_after_it() {
    let mut ts = server(content(1), |_| {});
    let alpha = enter(&mut ts, ALPHA);
    let mut xp = action(EmoteType::AwardNoShareXP, 2.0, "");
    xp.amount_64 = Some(500);
    let npc = guard(&mut ts, FIRST, vec![xp, say(1.0, YOURS)]);
    let saved = |ts: &TestServer| {
        let biota = ts.shard().get_biota(ALPHA, false);
        biota.and_then(|b| b.get_property_int64(PropertyInt64::TotalExperience))
    };

    emote_manager::on_use(&mut ts.world, npc, alpha.guid);
    ts.advance(1.0);
    assert_eq!(kept(&ts, FIRST), (1, vec![ALPHA]), "claimed");
    assert_eq!(saved(&ts), None, "nothing paid yet");
    ts.advance(1.5);
    assert_eq!(saved(&ts), None, "paid, and the script goes on");
    ts.advance(1.0);
    assert_eq!(saved(&ts), Some(500), "saved when the script has ended");
}

#[test]
fn a_claim_the_shard_cannot_write_hands_out_nothing() {
    let shard = MemShard::new();
    let full = shard.disk_full();
    let mut ts = server(content(1), move |w| {
        w.shard = ShardHandle::synchronous(Box::new(shard), Arc::new(VirtualClock::default()));
    });
    let alpha = enter(&mut ts, ALPHA);
    let npc = guard(&mut ts, FIRST, vec![say(0.0, YOURS)]);

    full.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(uses(&mut ts, &alpha, npc), [GONE]);
    assert!(!has_stamp(&ts, &alpha));
    full.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(uses(&mut ts, &alpha, npc), [YOURS]);
}

#[test]
fn an_item_for_the_first_is_refused_to_the_next_with_a_line_of_the_servers() {
    let mut ts = server(content(1), |_| {});
    let (alpha, bravo) = (enter(&mut ts, ALPHA), enter(&mut ts, BRAVO));
    let [one, two] = [20.5, 20.6].map(|x| prize_at(&mut ts, x));

    assert!(picks_up(&mut ts, &alpha, one).is_empty());
    assert!(!on_the_ground(&ts, one));
    assert_eq!(kept(&ts, FIRST), (1, vec![ALPHA]));
    assert_eq!(
        picks_up(&mut ts, &bravo, two),
        ["Someone else on this server has already done this."]
    );
    assert_eq!(
        picks_up(&mut ts, &alpha, two),
        ["You have solved this quest too many times!"]
    );
    assert!(on_the_ground(&ts, two));
}

#[test]
fn whoever_has_one_of_the_first_few_items_is_told_so_at_the_second() {
    let mut ts = server(content(2), |_| {});
    let (alpha, bravo) = (enter(&mut ts, ALPHA), enter(&mut ts, BRAVO));
    let [one, two] = [20.5, 20.6].map(|x| prize_at(&mut ts, x));

    assert!(picks_up(&mut ts, &alpha, one).is_empty());
    assert_eq!(
        picks_up(&mut ts, &alpha, two),
        ["You have solved this quest too many times!"]
    );
    assert!(picks_up(&mut ts, &bravo, two).is_empty());
    assert_eq!(kept(&ts, FIRST), (2, vec![ALPHA, BRAVO]));
}

#[test]
fn an_item_that_does_not_fit_leaves_its_quest_to_the_next() {
    let mut ts = server(content(1), |_| {});
    let (alpha, bravo) = (enter(&mut ts, ALPHA), enter(&mut ts, BRAVO));
    let prize = prize_at(&mut ts, 20.5);

    let o = ts.world.objects.get_mut(alpha.guid).unwrap();
    o.set_property(PropertyInt::ItemsCapacity, 0);
    picks_up(&mut ts, &alpha, prize);
    ts.advance(1.5);
    assert!(on_the_ground(&ts, prize), "put back");
    assert_eq!(kept(&ts, FIRST), (0, vec![]));
    assert!(!has_stamp(&ts, &alpha));

    picks_up(&mut ts, &bravo, prize);
    assert!(!on_the_ground(&ts, prize));
    assert_eq!(kept(&ts, FIRST), (1, vec![BRAVO]));
}

#[test]
fn an_operator_can_give_each_character_what_only_the_first_may_have() {
    let mut ts = server(content(2), |_| {});
    let [alpha, bravo, charlie] = [ALPHA, BRAVO, CHARLIE].map(|g| enter(&mut ts, g));
    let npc = guard(&mut ts, FIRST, vec![say(0.0, YOURS)]);
    assert_eq!(uses(&mut ts, &alpha, npc), [YOURS]);

    let each = "first_on_server_per_character";
    assert!(property_manager::modify_bool(&ts.world, each, true));
    assert_eq!(uses(&mut ts, &alpha, npc), [GONE], "one for each");
    for next in [&bravo, &charlie] {
        assert_eq!(uses(&mut ts, next, npc), [YOURS]);
        assert_eq!(uses(&mut ts, next, npc), [GONE]);
    }
    assert_eq!(kept(&ts, FIRST), (1, vec![ALPHA]), "the server counts none");

    assert!(property_manager::modify_bool(&ts.world, each, false));
    assert_eq!(uses(&mut ts, &alpha, npc), [GONE]);
}

#[test]
fn erasing_a_characters_quest_leaves_the_servers_count() {
    let mut ts = server(content(1), |_| {});
    let (alpha, bravo) = (enter(&mut ts, ALPHA), enter(&mut ts, BRAVO));
    let npc = guard(&mut ts, FIRST, vec![say(0.0, YOURS)]);
    uses(&mut ts, &alpha, npc);

    quest_manager::erase(&mut ts.world, &mut QuestOwner::Creature(alpha.guid), FIRST);
    assert!(!has_stamp(&ts, &alpha));
    assert_eq!(kept(&ts, FIRST), (1, vec![ALPHA]));
    assert_eq!(uses(&mut ts, &alpha, npc), [GONE]);
    assert_eq!(uses(&mut ts, &bravo, npc), [GONE]);
}

// ------------------------------------------------------------------ everyone together

#[test]
fn everyones_solves_add_up() {
    let mut ts = server(content(1), |_| {});
    let (alpha, bravo) = (enter(&mut ts, ALPHA), enter(&mut ts, BRAVO));
    let npc = guard(&mut ts, TOTAL, vec![say(0.0, YOURS)]);
    for who in [&alpha, &bravo, &alpha] {
        uses(&mut ts, who, npc);
    }

    let mut owner = QuestOwner::Creature(bravo.guid);
    let solves = |ts: &TestServer, owner: &QuestOwner<'_>| {
        quest_manager::get_current_solves(&ts.world, owner, TOTAL)
    };
    assert_eq!(solves(&ts, &owner), 3);
    quest_manager::decrement(&mut ts.world, &mut owner, TOTAL, 2);
    assert_eq!(solves(&ts, &QuestOwner::Creature(alpha.guid)), 1);
    ts.advance(0.1);
    assert_eq!(kept(&ts, TOTAL), (1, vec![]));
}

// ------------------------------------------------------------------ restarts and months

fn state_of(ts: &TestServer, name: &str) -> GameEventState {
    event_manager::get_event_status(&ts.world, name)
}

#[test]
fn a_restart_keeps_the_counts_the_claims_and_the_remembered_events() {
    let folder = Folder::new("restart");
    let db = folder.shard();
    {
        let mut ts = on_file(content(1), &db);
        let alpha = enter(&mut ts, ALPHA);
        for quest in [FIRST, TOTAL] {
            let npc = guard(&mut ts, quest, vec![say(0.0, YOURS)]);
            assert_eq!(uses(&mut ts, &alpha, npc), [YOURS]);
        }
        for name in [GATE, FAIR] {
            assert!(event_manager::start_event(&mut ts.world, name, None, None));
        }
        ts.advance(0.1);
    }
    let mut ts = on_file(content(1), &db);
    assert_eq!(state_of(&ts, GATE), GameEventState::On);
    assert_eq!(state_of(&ts, FAIR), GameEventState::Off, "as its row says");
    let bravo = enter(&mut ts, BRAVO);
    let npc = guard(&mut ts, FIRST, vec![say(0.0, YOURS)]);
    assert_eq!(uses(&mut ts, &bravo, npc), [GONE]);
    assert_eq!(kept(&ts, FIRST), (1, vec![ALPHA]));
    assert_eq!(kept(&ts, TOTAL).0, 1);
}

/// A shard that was left with the first claimed by Alpha and the gate open, at `layer`.
fn left_at(w: &World, layer: &str) {
    let quest = ServerQuest {
        name: FIRST.to_lowercase(),
        num_times_completed: 1,
        last_time_completed: 5,
        layer: layer.to_owned(),
    };
    let claim = ServerQuestClaim {
        name: FIRST.to_lowercase(),
        character: ALPHA,
        time: 5,
    };
    let gate = ServerEvent {
        name: GATE.to_lowercase(),
        state: GameEventState::On.0,
        row_state: GameEventState::Off.0,
        layer: layer.to_owned(),
        time: 5,
    };
    let mut db = w.shard.base_database();
    for change in [
        ServerStateChange::Quest(quest, Some(claim)),
        ServerStateChange::Event(gate),
    ] {
        db.change_server_state(&change).expect("written");
    }
}

/// What holds at the later month's first start: the quest's count, the gate, and whether the shard
/// still has the gate's state.
fn after(content: MemContent, layer: &str) -> (i32, GameEventState, bool) {
    let ts = server(content, |w| left_at(w, layer));
    let still = !ts.shard().server_state().unwrap().events.is_empty();
    (kept(&ts, FIRST).0, state_of(&ts, GATE), still)
}

#[test]
fn a_later_month_ends_what_it_forgets_and_nothing_else() {
    let (on, off) = (GameEventState::On, GameEventState::Off);
    let forget = || {
        vec![
            Forgotten::Quest(FIRST.to_lowercase()),
            Forgotten::Event(GATE.to_lowercase()),
        ]
    };
    assert_eq!(
        after(at_later(content(1), vec![]), EARLIER),
        (1, on, true),
        "a month that says nothing"
    );
    assert_eq!(
        after(at_later(content(1), forget()), EARLIER),
        (0, off, false),
        "a month that forgets both"
    );
    assert_eq!(
        after(at_later(content(1), forget()), LATER),
        (1, on, true),
        "what was done in that month itself"
    );
    assert_eq!(
        after(at_later(content(1), forget()), "2001-03-not-here"),
        (1, off, true),
        "a world set back to an earlier month"
    );
}

#[test]
fn a_month_that_changes_the_events_row_ends_what_was_remembered() {
    let changed = content_with(1, GameEventState::Enabled);
    let (count, gate, still) = after(at_later(changed, vec![]), EARLIER);
    assert_eq!((count, still), (1, false));
    assert_eq!(gate, GameEventState::Enabled);
}

// ------------------------------------------------------------------ the operator

#[test]
fn an_operator_lists_and_erases_what_the_server_has_done_from_the_console() {
    let mut ts = server(content(2), |_| {});
    let (alpha, bravo) = (enter(&mut ts, ALPHA), enter(&mut ts, BRAVO));
    let npc = guard(&mut ts, FIRST, vec![say(0.0, YOURS)]);
    let qst = |ts: &mut TestServer, words: &[&str]| console(ts, "qst", words).join("\n");
    assert_eq!(qst(&mut ts, &["server", "list"]), "No server quests found.");
    uses(&mut ts, &alpha, npc);
    uses(&mut ts, &bravo, npc);

    let list = qst(&mut ts, &["server", "list", "first*"]);
    for part in [
        "firstblade",
        "Completions: 2 of 2 (only the first)",
        "Alpha",
        "Bravo",
    ] {
        assert!(list.contains(part), "{part} in {list}");
    }
    assert_eq!(
        qst(&mut ts, &["server", "list", "nothing*"]),
        "No server quests found with filter nothing*."
    );

    assert_eq!(
        qst(&mut ts, &["server", "erase", FIRST, "Charlie"]),
        "There is no character named Charlie."
    );
    assert_eq!(
        qst(&mut ts, &["server", "erase", FIRST, "Alpha"]),
        "You have erased Alpha's claim of FirstBlade."
    );
    assert_eq!(
        qst(&mut ts, &["server", "erase", FIRST, "Alpha"]),
        "Alpha has not claimed FirstBlade."
    );
    assert_eq!(kept(&ts, FIRST), (1, vec![BRAVO]));
    assert!(!has_stamp(&ts, &alpha));
    assert_eq!(uses(&mut ts, &alpha, npc), [YOURS], "can do it again");

    let deleted = &mut ts.world.player_manager;
    deleted.online_players.remove(&BRAVO);
    (deleted.player_names).remove(&OrdinalIgnoreCase("Bravo".to_owned()));
    let list = qst(&mut ts, &["server", "list"]);
    assert!(list.contains("a deleted character (0x50000002)"), "{list}");
    assert_eq!(
        qst(&mut ts, &["server", "erase", FIRST, "0x50000002"]),
        "You have erased 0x50000002's claim of FirstBlade."
    );
    assert_eq!(kept(&ts, FIRST), (1, vec![ALPHA]));

    assert_eq!(
        qst(&mut ts, &["server", "erase", FIRST]),
        "You have erased FirstBlade for the whole server."
    );
    assert_eq!(kept(&ts, FIRST), (0, vec![]));
    assert!(!has_stamp(&ts, &alpha) && !has_stamp(&ts, &bravo));
    assert_eq!(uses(&mut ts, &bravo, npc), [YOURS]);
}

#[test]
fn an_operator_sets_what_everyone_does_together_and_nothing_else() {
    let mut ts = server(content(1), |_| {});
    let qst = |ts: &mut TestServer, words: &[&str]| console(ts, "qst", words).join("\n");
    assert_eq!(
        qst(&mut ts, &["server", "stamp", TOTAL, "40"]),
        "You have set StonesBrought to 40 for the whole server."
    );
    assert_eq!(kept(&ts, TOTAL).0, 40);
    assert_eq!(
        qst(&mut ts, &["server", "stamp", TOTAL, "many"]),
        "qst server stamp needs the quest flag and a number."
    );
    assert_eq!(
        qst(&mut ts, &["server", "stamp", FIRST, "1"]),
        "FirstBlade is not a quest that everyone's solves add up for."
    );
    assert!(qst(&mut ts, &["server"]).starts_with("Usage: qst server"));
    assert_eq!(
        qst(&mut ts, &["list"]),
        "Only qst server works from the console."
    );
}

#[test]
fn erasing_a_claim_takes_the_stamp_off_a_character_who_is_away() {
    let mut ts = server(content(1), |w| {
        left_at(w, "");
        let account = (w.auth.lock())
            .create_account(
                "alpha",
                "pw",
                empyrean_entity::enums::AccessLevel::Player,
                std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
            )
            .expect("created");
        let mut biota = empyrean_entity::Biota {
            id: ALPHA,
            weenie_class_id: 1,
            weenie_type: WeenieType::Creature,
            ..Default::default()
        };
        biota.set_property(PropertyString::Name, "Alpha".to_owned());
        biota.set_property(PropertyDataId::Setup, TEST_SETUP);
        biota.set_property(PropertyBool::Attackable, true);
        let mut away = Character {
            id: ALPHA,
            account_id: account.account_id,
            name: "Alpha".to_owned(),
            ..Character::default()
        };
        away.character_properties_quest_registry
            .push(CharacterPropertiesQuestRegistry {
                character_id: ALPHA,
                quest_name: FIRST.to_owned(),
                num_times_completed: 1,
                last_time_completed: 5,
            });
        let mut db = w.shard.base_database();
        assert!(db.add_character_in_parallel(&mut biota, &mut [], &away));
    });
    let stamped = |ts: &TestServer| {
        let alpha = ts.shard().get_character(ALPHA).expect("kept");
        alpha.get_quest(FIRST).is_some()
    };
    assert!(stamped(&ts));
    assert_eq!(
        console(&mut ts, "qst", &["server", "erase", FIRST, "Alpha"]),
        ["You have erased Alpha's claim of FirstBlade."]
    );
    ts.advance(0.1);
    assert!(!stamped(&ts));
    assert_eq!(kept(&ts, FIRST), (0, vec![]));
}

#[test]
fn an_operator_starts_and_clears_a_remembered_event_from_the_console() {
    let mut ts = server(content(1), |_| {});
    assert_eq!(
        console(&mut ts, "event", &["start", GATE]),
        ["Event TheGate started successfully. It will stay so after a restart."]
    );
    assert_eq!(
        console(&mut ts, "event", &["start", FAIR]),
        ["Event TheFair started successfully."]
    );
    assert!(server_state::remembered_since(&ts.world, GATE).is_some());
    let status = console(&mut ts, "event", &["status", GATE]).join("");
    assert!(
        status.starts_with("Event TheGate - GameEventState.On, remembered since "),
        "{status}"
    );
    assert_eq!(
        console(&mut ts, "event", &["status", FAIR]),
        ["Event TheFair - GameEventState.On"]
    );

    assert_eq!(
        console(&mut ts, "event", &["clear", GATE]),
        ["Event TheGate is as its month has it again: GameEventState.Off"]
    );
    assert_eq!(state_of(&ts, GATE), GameEventState::Off);
    assert!(ts.shard().server_state().unwrap().events.is_empty());
    let nothing: [&str; 0] = [];
    assert_eq!(console(&mut ts, "event", &["clear", FAIR]), nothing);
    assert_eq!(state_of(&ts, FAIR), GameEventState::On);
}
