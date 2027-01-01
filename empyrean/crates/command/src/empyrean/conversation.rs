//! `try-conversation`: a world builder tries what one of the world's characters says and does to
//! a player, and nothing of it is kept. Not ACE (V-tried-conversations).
//!
//! `try-conversation <asked.json> <answered.json>` (the console's alone) reads what to try and
//! writes what came of it (`dereth_progression::conversation`).
//!
//! It is tried in a second world, made for it beside the one that is played and gone when it is
//! over: the same rows, data files, era, settings and events, with an empty shard in memory. The
//! character is met where it stands, with everything around it; one that stands nowhere is made
//! in front of the player. The player is made as a playtest character is, logs in, and does what
//! is asked with the messages a client sends, so each is answered by the code that answers a
//! client. That world has a clock of its own, which runs as fast as the world does. The played
//! world waits until it is over, and never hears of it.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use dereth_primitives::num::math;
use dereth_primitives::ObjectId;
use dereth_progression::conversation::{
    Answered, Asked, Deed, Done, Ended, Heard, How, ItemChange, Line, QuestChange, Step, Undone,
    Why, CONVERSATION_VERSION,
};
use dereth_progression::order::Item;
use dereth_protocol::actions::pack_action;
use dereth_protocol::comms::{
    CharacterConfirmationRequest, CharacterConfirmationResponse, CommunicationHearDirectSpeech,
    CommunicationHearEmote, CommunicationHearRangedSpeech, CommunicationHearSoulEmote,
    CommunicationHearSpeech, CommunicationPopUpString, CommunicationTalk, CommunicationTalkDirect,
    CommunicationTextboxString, CommunicationWeenieError, CommunicationWeenieErrorWithString,
};
use dereth_protocol::events::split_ui_blob;
use dereth_protocol::items::{InventoryGiveObjectRequest, InventoryUseEvent};
use dereth_protocol::login::CharacterLoginCompleteNotification;
use dereth_protocol::Message;
use empyrean_common::clock::{Clock, ClockSnapshot, VirtualClock};
use empyrean_common::thread_safe_random::ThreadSafeRandom;
use empyrean_content::WorldDatabase;
use empyrean_dat::DatManager;
use empyrean_entity::enums::{
    AccessLevel, ChatMessageType, EmoteCategory, PositionType, PropertyInt, PropertyInt64,
};
use empyrean_entity::models::{PropertiesEmote, PropertiesPosition};
use empyrean_entity::numerics::{Quaternion, Vector3};
use empyrean_entity::{ObjectGuid, Position};
use empyrean_net::{ClientMessage, SessionId, SessionState};
use empyrean_store::models::shard::CharacterPropertiesQuestRegistry;
use empyrean_world::managers::event_manager::EventManagerState;
use empyrean_world::managers::guid_manager::{self, ShardGuidQueries};
use empyrean_world::managers::property_manager::PropertyManagerState;
use empyrean_world::managers::quest_manager::{self, QuestOwner};
use empyrean_world::managers::world_manager::{self, NoWire};
use empyrean_world::managers::{event_manager, landblock_manager, player_manager};
use empyrean_world::network::game_messages::game_message::{start_capture, take_sent};
use empyrean_world::network::managers::inbound_message_manager::handle_client_message;
use empyrean_world::physics::phys_ext;
use empyrean_world::sessions::{self, SessionData};
use empyrean_world::world_objects::managers::emote_manager::{self, Run};
use empyrean_world::world_objects::world_object::WorldObject;
use empyrean_world::world_objects::{container, creature_death, monster_combat, player_magic};
use empyrean_world::World;

use super::playtest_character::{create, pack};
use crate::command_handler_attribute::CommandHandlerAttribute;
use crate::command_handler_flag::CommandHandlerFlag;
use crate::command_handler_info::CommandHandlerInfo;
use crate::handlers::command_handler_helper::{write_output_error, write_output_info};

/// The player's session, account and name in the world a conversation is tried in.
const SESSION: SessionId = SessionId {
    client_id: 1,
    generation: 1,
};
const ACCOUNT: &str = "visitor";
const PLAYER: &str = "Visitor";

/// How far that world's clock goes with each of its ticks.
const TICK: Duration = Duration::from_millis(50);
/// How long the world is given to come up, and the player to arrive, by its own clock.
const ARRIVAL: f64 = 20.0;
/// How long what a place has is waited for, and how many places a character is looked for at.
const SETTLED: f64 = 5.0;
const PLACES: usize = 4;
/// How long nobody does a thing before nothing more is taken to come of what the player did.
const QUIET: f64 = 1.5;
/// How long what the player did goes on before it is no longer waited for.
const LONGEST: f64 = 300.0;
/// The most seconds a player waits, and the most things it does.
const WAITS: u32 = 3600;
const DEEDS: usize = 100;

/// The `try-conversation` row (a new name, added after ACE's rows).
#[must_use]
pub fn command_handlers() -> Vec<CommandHandlerInfo> {
    let (handler, handler_name) = crate::handler!(handle);
    vec![CommandHandlerInfo {
        handler,
        handler_name,
        attribute: CommandHandlerAttribute::with_count(
            "try-conversation",
            AccessLevel::Developer,
            CommandHandlerFlag::ConsoleInvoke,
            2,
            "Tries what a character says and does to a player, without anything of it being kept.",
            "<asked.json> <answered.json>",
        ),
    }]
}

/// Handles `try-conversation`, on the local console alone: it reads and writes the host's files.
pub fn handle(w: &mut World, session: Option<SessionId>, parameters: &[String]) {
    let say = |w: &mut World, e: &str| {
        let line = format!("Conversation not tried: {e}");
        write_output_error(w, session, &line, ChatMessageType::Broadcast);
    };
    if session.is_some() {
        return say(w, "it can only be tried on the console");
    }
    let [asked, answered] = parameters else {
        return say(w, "use try-conversation <asked.json> <answered.json>");
    };
    match try_files(w, Path::new(asked), Path::new(answered)) {
        Ok(()) => write_output_info(w, None, "Conversation tried.", ChatMessageType::Broadcast),
        Err(e) => say(w, &e),
    }
}

fn try_files(w: &World, asked: &Path, answered: &Path) -> Result<(), String> {
    let text = std::fs::read(asked).map_err(|e| format!("{}: {e}", asked.display()))?;
    let asked: Asked = serde_json::from_slice(&text).map_err(|e| e.to_string())?;
    let came = converse(w, asked)?;
    let text = serde_json::to_vec(&came).map_err(|e| e.to_string())?;
    std::fs::write(answered, text).map_err(|e| format!("{}: {e}", answered.display()))
}

/// What the world a conversation is tried in has of the world it is tried for.
struct Same {
    content: Arc<dyn WorldDatabase>,
    dats: Arc<DatManager>,
    era: &'static empyrean_common::era::EraRules,
    settings: PropertyManagerState,
    events: EventManagerState,
    dungeons_by_cells: bool,
    now: ClockSnapshot,
}

/// Tries `asked` in a world like `w`, which stays as it is.
///
/// # Errors
/// A player or a character there can't be, or why it wasn't tried to its end.
pub fn converse(w: &World, asked: Asked) -> Result<Answered, String> {
    if asked.version != CONVERSATION_VERSION {
        return Err(format!("version {} is not understood", asked.version));
    }
    if asked.does.len() > DEEDS {
        return Err(format!("the player does more than {DEEDS} things"));
    }
    let same = Same {
        content: Arc::clone(&w.content),
        dats: Arc::clone(&w.dats),
        era: w.era,
        settings: w.property_manager.detached(),
        events: w.event_manager.clone(),
        dungeons_by_cells: w.dungeons_by_cells,
        now: w.now,
    };
    // A thread of its own: what is drawn by chance and what is sent are kept by the thread, and
    // the played world's stay as they were.
    let trying = std::thread::Builder::new()
        .name("conversation".to_owned())
        .spawn(move || Stage::set(same, &asked)?.play(&asked))
        .map_err(|e| e.to_string())?;
    trying.join().unwrap_or_else(|why| {
        let why = why.downcast_ref::<String>().cloned();
        Err(why.unwrap_or_else(|| "the server failed at it".to_owned()))
    })
}

/// The world a conversation is tried in, with the player and the character in it.
struct Stage {
    w: World,
    clock: VirtualClock,
    player: ObjectGuid,
    them: ObjectGuid,
    stands: bool,
    stamp: u32,
}

/// What a player has that a conversation can change.
struct Has {
    quests: BTreeMap<String, u32>,
    items: BTreeMap<u32, (String, i64)>,
    experience: i64,
    luminance: i64,
    level: u32,
}

/// What was sent to the player and what ran, since the player did the first thing.
#[derive(Default)]
struct Seen {
    /// What the player had done last when each message came, and when that was.
    sent: Vec<(usize, Duration, Vec<u8>)>,
    /// The same of what ran, its messages by their places in `sent`.
    ran: Vec<(usize, Run)>,
}

impl Stage {
    /// Makes the world, the player `asked` for in it, and has them meet.
    fn set(same: Same, asked: &Asked) -> Result<Self, String> {
        let class = same.content.get_cached_weenie(asked.with);
        class.ok_or_else(|| format!("the world has no class {}", asked.with))?;
        ThreadSafeRandom::seed(u64::from(asked.luck));
        let clock = VirtualClock::new(same.now.utc);
        let ticks = same.now.portal_year_ticks;
        let mut w = World::new(ClockSnapshot::take(&clock, ticks), same.dats);
        w.timers.portal_year_ticks = ticks;
        w.era = same.era;
        w.content = same.content;
        w.property_manager = same.settings;
        w.dungeons_by_cells = same.dungeons_by_cells;
        guid_manager::initialize(&mut w, &mut NoGuids);
        player_manager::initialize(&mut w);
        world_manager::initialize(&w);
        event_manager::initialize(&mut w);
        w.event_manager = same.events;
        w.world_manager.world_active = true;
        world_manager::open(&mut w, None);

        let mut stage = Self {
            w,
            clock,
            player: ObjectGuid::INVALID,
            them: ObjectGuid::INVALID,
            stands: false,
            stamp: 0,
        };
        let there = stage.meet(asked.with);
        stage.arrive(asked, there)?;
        if !stage.stands {
            stage.make(asked.with)?;
        }
        for item in &asked.carries {
            stage.give(*item)?;
        }
        Ok(stage)
    }

    /// One tick, and the world's clock after it.
    fn tick(&mut self) {
        let now = ClockSnapshot::take(&self.clock, self.w.timers.portal_year_ticks);
        self.w.tick(now, &mut NoWire);
        self.clock.advance(TICK);
        self.w.timers.portal_year_ticks += TICK.as_secs_f64();
    }

    /// Ticks until `done`, for `secs` at most. Whether it was done.
    fn until(&mut self, secs: f64, mut done: impl FnMut(&mut Self) -> bool) -> bool {
        let end = self.clock.monotonic() + Duration::from_secs_f64(secs);
        while self.clock.monotonic() < end {
            self.tick();
            if done(self) {
                return true;
            }
        }
        false
    }

    /// Finds the character of the class `class` where the world has it, and a place to stand
    /// beside it.
    fn meet(&mut self, class: u32) -> Option<Position> {
        let mut places = self.w.content.get_landblock_instances_by_wcid(class);
        // One that another brings along isn't there from the start.
        places.sort_by_key(|p| (p.is_link_child, p.guid));
        for place in places.iter().take(PLACES) {
            let at = Vector3::new(place.origin_x, place.origin_y, place.origin_z);
            let straight = Quaternion::new(0.0, 0.0, 0.0, 1.0);
            let at = Position::from_vectors(place.obj_cell_id, at, straight);
            let block = at.landblock_id();
            landblock_manager::get_landblock(&mut self.w, block, false, false);
            let mut found = None;
            self.until(SETTLED, |s| {
                found = s.nearest(class, &at);
                found.is_some()
            });
            if let Some(them) = found {
                self.them = them;
                self.stands = true;
                return self.beside();
            }
        }
        None
    }

    /// The nearest to `at` of the class `class` that stand on its landblock.
    fn nearest(&self, class: u32, at: &Position) -> Option<ObjectGuid> {
        #[allow(clippy::cast_possible_truncation)] // the landblock is the high sixteen bits
        let block = (at.cell() >> 16) as u16;
        let all = phys_ext::get_server_objects(&self.w, block, false);
        let all = all.into_iter().filter_map(|body| {
            let guid = ObjectGuid::new(phys_ext::id(&self.w, body)?);
            let o = self.w.objects.get(guid)?;
            let far = o.location()?.squared_distance_to(at);
            (o.biota.weenie_class_id == class).then_some((guid, far))
        });
        all.min_by(|a, b| a.1.total_cmp(&b.1)).map(|a| a.0)
    }

    /// Where a player stands who is about to use the character: in front of it if that can be,
    /// else at another side of it, looking at it.
    fn beside(&mut self) -> Option<Position> {
        let at = self.w.objects.get(self.them)?.location()?;
        let body = phys_ext::physics_obj(&self.w, self.them)?;
        let reach = self.w.objects.get(self.them)?.use_radius().unwrap_or(0.6);
        let far = phys_ext::get_physics_radius(&self.w, body) + 0.3 + (reach * 0.5).clamp(0.2, 1.0);
        let probe = phys_ext::make_object(&mut self.w, 0x0200_0001, u32::MAX, true);
        let mut best = None;
        for turn in [0.0f32, 45.0, -45.0, 90.0, -90.0, 135.0, -135.0, 180.0] {
            let half = turn.to_radians() / 2.0;
            let mut side = at;
            let turned = Quaternion::new(0.0, 0.0, math::sinf(half), math::cosf(half));
            side.set_rotation(side.rotation() * turned);
            let to = side.in_front_of(f64::from(far), true);
            let to = Position::from_vectors(to.cell(), to.pos(), to.rotation());
            let asked = phys_ext::to_physics_position(&to);
            if phys_ext::place_for(&mut self.w, probe, &asked).is_some_and(|p| {
                let (a, b) = (p.frame.origin, asked.frame.origin);
                (a.x - b.x).powi(2) + (a.y - b.y).powi(2) < 0.09
            }) {
                best = Some(to);
                break;
            }
        }
        phys_ext::destroy_object(&mut self.w, probe);
        best.or_else(|| Some(at.in_front_of(f64::from(far), true)))
    }

    /// Makes the player and brings it into the world, at `there`.
    fn arrive(&mut self, asked: &Asked, there: Option<Position>) -> Result<(), String> {
        let w = &mut self.w;
        let home = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let made = w
            .auth
            .lock()
            .create_account(ACCOUNT, ACCOUNT, AccessLevel::Player, home);
        let account = made.map_err(|e| e.to_string())?;
        let made = create::make(w, ACCOUNT, PLAYER, &asked.player)?;
        self.player = ObjectGuid::new(made.id);
        let now = w.now.unix_time;
        {
            let mut db = w.shard.base_database();
            let record = db.get_character(made.id);
            let mut record = record.ok_or("the player has no record")?;
            for (name, done) in &asked.quests {
                let quests = &mut record.character_properties_quest_registry;
                quests.retain(|q| !q.quest_name.eq_ignore_ascii_case(name));
                quests.push(quest_done(made.id, name, *done, now)?);
            }
            if !db.save_character(&record) {
                return Err("the player's quests can't be kept".to_owned());
            }
        }
        if let (Some(at), Some(p)) = (there, w.player_manager.offline_players.get_mut(&made.id)) {
            let at = PropertiesPosition {
                obj_cell_id: at.cell(),
                position_x: at.position_x,
                position_y: at.position_y,
                position_z: at.position_z,
                rotation_w: at.rotation_w,
                rotation_x: at.rotation_x,
                rotation_y: at.rotation_y,
                rotation_z: at.rotation_z,
            };
            p.biota.set_property_position(PositionType::Location, at);
        }
        let character = w.shard.base_database().get_character(made.id);
        let character = character.ok_or("the player has no record")?;
        w.sessions.insert(
            SESSION,
            SessionData {
                account: Some(account.account_name),
                account_id: account.account_id,
                access_level: AccessLevel::Player,
                characters: vec![character.clone()],
                ..SessionData::default()
            },
        );
        sessions::set_state(w, SESSION, SessionState::WorldConnected);
        world_manager::player_enter_world(w, SESSION, character);
        let player = self.player;
        if !self.until(ARRIVAL, |s| s.w.objects.contains(player)) {
            return Err("the player didn't come into the world".to_owned());
        }
        // Monsters around have no part in it.
        if let Some(p) = self.w.objects.get_mut(player) {
            p.set_attackable(false);
        }
        self.send(&CharacterLoginCompleteNotification)?;
        self.until(3.0, |_| false);
        Ok(())
    }

    /// Makes the character of the class `class` in front of the player.
    fn make(&mut self, class: u32) -> Result<(), String> {
        let w = &mut self.w;
        let at = w.objects.get(self.player).and_then(|p| p.location());
        let at = at.ok_or("the player is nowhere")?.in_front_of(1.2, true);
        let made = empyrean_world::factories::world_object_factory::create_new_world_object_by_wcid_in_world(w, class);
        let mut made = made.ok_or_else(|| format!("class {class} can't be made"))?;
        made.set_location(Some(at));
        self.them = made.guid;
        w.objects
            .insert(made)
            .map_err(|_| "the character can't be made".to_owned())?;
        if !landblock_manager::add_object(w, self.them, false) {
            return Err("there is no room for the character".to_owned());
        }
        self.until(1.0, |_| false);
        Ok(())
    }

    /// Puts `item` in the player's pack.
    fn give(&mut self, item: Item) -> Result<(), String> {
        for made in pack::made(&mut self.w, item.class, item.count.max(1))? {
            let guid = made.guid;
            let kept = self.w.objects.insert(made).is_ok()
                && container::try_add_to_inventory(&mut self.w, self.player, guid, 0, false, false);
            if !kept {
                return Err(format!("the pack has no room for class {}", item.class));
            }
        }
        Ok(())
    }

    /// Sends `m` as the player's client would.
    fn send<M: Message>(&mut self, m: &M) -> Result<(), String> {
        self.stamp += 1;
        let packed = pack_action(self.stamp, m).map_err(|e| e.to_string())?;
        let message = ClientMessage::new(packed).ok_or("a message without a kind")?;
        handle_client_message(&mut self.w, message, SESSION);
        Ok(())
    }

    /// Whether `who` is in the middle of something.
    fn is_busy(&self, who: ObjectGuid) -> bool {
        self.w.objects.contains(who) && emote_manager::is_busy(&self.w, who)
    }

    /// The question that is open to the player: what sort it is and which, and its words.
    fn question(seen: &Seen, answered: usize) -> Option<(usize, CharacterConfirmationRequest)> {
        let all = seen.sent.iter().enumerate().skip(answered);
        let mut asked = all.filter_map(|(n, (.., bytes))| {
            let read = read::<CharacterConfirmationRequest>(bytes)?;
            CharacterConfirmationRequest::is_handled(read.confirmation_type).then_some((n, read))
        });
        asked.next()
    }

    /// Has the player do all that is `asked`, and tells what came of it.
    fn play(mut self, asked: &Asked) -> Result<Answered, String> {
        let name = self.name_of(self.them, asked.with);
        // What it has for the giving isn't something it got.
        let mut gifts: BTreeMap<u32, u32> = BTreeMap::new();
        for deed in &asked.does {
            if let Deed::Gives(item) = deed {
                let all = gifts.entry(item.class).or_default();
                *all = all.saturating_add(item.count.max(1));
            }
        }
        for (class, count) in gifts {
            let has = container::get_num_inventory_items_of_wcid(&self.w, self.player, class);
            let has = u32::try_from(has).unwrap_or(0);
            if has < count {
                self.give(Item {
                    class,
                    count: count - has,
                })?;
            }
        }
        let them = self.them;
        self.until(LONGEST, |s| !s.is_busy(them));
        let before = self.has();
        ThreadSafeRandom::seed(u64::from(asked.luck));
        self.w.emotes_run = Some(Vec::new());
        start_capture();
        let start = self.clock.monotonic();
        let mut seen = Seen::default();
        let mut answered = 0;
        let mut ended = Ended::Done;
        let mut undone = Vec::new();
        for (n, deed) in asked.does.iter().enumerate() {
            let open = Self::question(&seen, answered);
            match self.does(deed, open.as_ref().map(|o| &o.1))? {
                Ok(()) => {
                    if let (Deed::Answers(_), Some((at, _))) = (deed, open) {
                        answered = at + 1;
                    }
                }
                Err(why) => {
                    undone.push(Undone { deed: n, why });
                    continue;
                }
            }
            let wait = match deed {
                Deed::Waits(secs) => f64::from((*secs).min(WAITS)),
                _ => 0.0,
            };
            ended = self.come_of(&mut seen, n, wait, answered);
            if ended == Ended::Unfinished {
                break;
            }
        }
        let after = self.has();
        let mut out = Answered {
            version: CONVERSATION_VERSION,
            name,
            stands: self.stands,
            steps: self.told(&seen, start),
            undone,
            ended,
            quests: quests_changed(&before.quests, &after.quests),
            items: items_changed(&before.items, &after.items),
            experience: after.experience - before.experience,
            luminance: after.luminance - before.luminance,
            level: (before.level, after.level),
        };
        out.steps.sort_by(|a, b| a.at.total_cmp(&b.at));
        Ok(out)
    }

    /// Has the player do `deed`; `open` is the question that is open. Why it can't be done, when
    /// it can't.
    fn does(
        &mut self,
        deed: &Deed,
        open: Option<&CharacterConfirmationRequest>,
    ) -> Result<Result<(), Why>, String> {
        let them = self.them;
        let object = ObjectId(them.full());
        let needs_them = !matches!(deed, Deed::Says(_) | Deed::Answers(_) | Deed::Waits(_));
        if needs_them && !self.w.objects.contains(them) {
            return Ok(Err(Why::Gone));
        }
        match deed {
            Deed::Uses => self.send(&InventoryUseEvent { object })?,
            Deed::Gives(item) => {
                let all = container::get_inventory_items_of_wcid;
                let all = all(&self.w, self.player, item.class);
                let Some(one) = all.first() else {
                    return Ok(Err(Why::NotHad));
                };
                self.send(&InventoryGiveObjectRequest {
                    target: object,
                    item: ObjectId(one.full()),
                    amount: item.count.max(1),
                })?;
            }
            Deed::Says(text) => self.send(&CommunicationTalk {
                message: text.clone(),
            })?,
            Deed::Tells(text) => self.send(&CommunicationTalkDirect {
                message: text.clone(),
                target: object,
            })?,
            Deed::Answers(yes) => {
                let Some(asks) = open else {
                    return Ok(Err(Why::NotAsked));
                };
                self.send(&CharacterConfirmationResponse {
                    confirmation_type: asks.confirmation_type,
                    context_id: asks.context_id,
                    accepted: i32::from(*yes),
                })?;
            }
            Deed::Waits(_) => {}
            Deed::Kills => {
                let is_alive = |o: &WorldObject| o.is_creature() && !monster_combat::is_dead(o);
                if !self.w.objects.get(them).is_some_and(is_alive) {
                    return Ok(Err(Why::NotAlive));
                }
                creature_death::smite(&mut self.w, them, self.player, true);
            }
        }
        Ok(Ok(()))
    }

    /// Waits for all that comes of the deed `n`, and for `wait` seconds at least.
    fn come_of(&mut self, seen: &mut Seen, n: usize, wait: f64, answered: usize) -> Ended {
        let (mut quiet, mut waited) = (0.0, 0.0);
        let them = self.them;
        while waited < wait + LONGEST {
            self.tick();
            waited += TICK.as_secs_f64();
            quiet += TICK.as_secs_f64();
            let base = seen.sent.len();
            let now = self.w.now.monotonic;
            let sent = take_sent().into_iter();
            let mine = sent.map(|(to, _, bytes)| {
                // Another's messages keep their places, with nothing in them.
                (n, now, if to == SESSION { bytes } else { Vec::new() })
            });
            seen.sent.extend(mine);
            let ran = self.w.emotes_run.replace(Vec::new()).unwrap_or_default();
            for mut run in ran {
                run.sent = run.sent.start + base..run.sent.end + base;
                if self.has_part(&run) {
                    quiet = 0.0;
                    seen.ran.push((n, run));
                }
            }
            if waited < wait || self.is_busy(them) || self.player_is_busy() {
                quiet = 0.0;
            }
            if quiet >= QUIET {
                return match Self::question(seen, answered) {
                    Some(_) => Ended::Asked,
                    None => Ended::Done,
                };
            }
        }
        Ended::Unfinished
    }

    fn player_is_busy(&self) -> bool {
        self.w.objects.contains(self.player)
            && (player_magic::is_busy(&self.w, self.player) || self.is_busy(self.player))
    }

    /// Whether what ran is of the conversation, not something people do by themselves.
    fn has_part(&self, run: &Run) -> bool {
        run.set.category != EmoteCategory::HeartBeat
            && (run.owner == self.them
                || run.target == Some(self.player)
                || run.target == Some(self.them))
    }

    /// What `who`, one of the class `class`, is called. One that is gone by now goes by its class.
    fn name_of(&self, who: ObjectGuid, class: u32) -> String {
        let name = if self.w.objects.contains(who) {
            empyrean_world::dispatch::name::name(&self.w, who)
        } else {
            let class = self.w.content.get_cached_weenie(class);
            class.and_then(|c| c.get_name())
        };
        name.unwrap_or_default()
    }

    /// All that `who` carries, that in packs too.
    fn carried(&self, who: ObjectGuid) -> Vec<ObjectGuid> {
        let mut all = container::inventory_values(&self.w, who);
        let is_pack = |g: &ObjectGuid| {
            self.w
                .objects
                .get(*g)
                .is_some_and(|o| o.container.is_some())
        };
        let packs: Vec<ObjectGuid> = all.iter().copied().filter(is_pack).collect();
        all.extend(
            packs
                .into_iter()
                .flat_map(|p| container::inventory_values(&self.w, p)),
        );
        all
    }

    /// What the player has now.
    fn has(&self) -> Has {
        let owner = QuestOwner::Creature(self.player);
        let quests = quest_manager::get_quests(&self.w, &owner);
        let times = |n: i32| u32::try_from(n).unwrap_or(0);
        let quests = quests
            .into_iter()
            .map(|q| (q.quest_name, times(q.num_times_completed)));
        let mut items: BTreeMap<u32, (String, i64)> = BTreeMap::new();
        for g in self.carried(self.player) {
            let Some(o) = self.w.objects.get(g) else {
                continue;
            };
            let count = i64::from(o.stack_size().unwrap_or(1).max(1));
            let name = self.name_of(g, o.biota.weenie_class_id);
            items.entry(o.biota.weenie_class_id).or_insert((name, 0)).1 += count;
        }
        let player = self.w.objects.get(self.player);
        let long = |p| player.and_then(|o| o.get_property(p)).unwrap_or(0);
        let level = player.and_then(|o| o.get_property(PropertyInt::Level));
        Has {
            quests: quests.collect(),
            items,
            experience: long(PropertyInt64::TotalExperience),
            luminance: long(PropertyInt64::AvailableLuminance),
            level: level.and_then(|l| u32::try_from(l).ok()).unwrap_or(0),
        }
    }

    /// All that was `seen`, as steps: each line that ran with what the player was told by it, and
    /// what the player was told besides.
    fn told(&self, seen: &Seen, start: Duration) -> Vec<Step> {
        let since = |at: Duration| at.saturating_sub(start).as_secs_f32();
        let mut steps: Vec<Step> = Vec::new();
        // The lines, and of each message the last that began before it and hadn't ended: a set
        // that a line starts runs within that line.
        let mut by: Vec<Option<usize>> = vec![None; seen.sent.len()];
        for (deed, run) in &seen.ran {
            let sets = self.w.content.get_cached_weenie(run.owner_class);
            let sets = sets.as_ref().and_then(|c| c.properties_emote.as_ref());
            let set = sets.and_then(|s| s.iter().position(|e| is_same(e, &run.set)));
            for m in run.sent.clone() {
                if let Some(by) = by.get_mut(m) {
                    *by = Some(steps.len());
                }
            }
            let action = run.set.properties_emote_action.get(run.action);
            steps.push(Step {
                at: since(run.at),
                deed: *deed,
                line: Some(Line {
                    class: run.owner_class,
                    name: self.name_of(run.owner, run.owner_class),
                    set,
                    action: run.action,
                    category: run.set.category.0.cast_unsigned(),
                    sort: action.map_or(0, |a| a.r#type),
                }),
                heard: Vec::new(),
            });
        }
        let is_part = |who: ObjectId| who.0 == self.them.full();
        for ((deed, at, bytes), by) in seen.sent.iter().zip(by) {
            let Some((heard, who)) = heard(bytes) else {
                continue;
            };
            // Its own words, and those of people who only happen to be there.
            if who.is_some_and(|w| w.0 == self.player.full() || (by.is_none() && !is_part(w))) {
                continue;
            }
            match by.and_then(|n| steps.get_mut(n)) {
                Some(step) => step.heard.push(heard),
                None => steps.push(Step {
                    at: since(*at),
                    deed: *deed,
                    line: None,
                    heard: vec![heard],
                }),
            }
        }
        steps
    }
}

/// Whether two sets say the same in every way; of two that do, the server always runs the first.
/// (The sets a world pack has carry no ids to know them by.)
fn is_same(a: &PropertiesEmote, b: &PropertiesEmote) -> bool {
    a.category == b.category
        && a.quest == b.quest
        && a.weenie_class_id == b.weenie_class_id
        && a.probability.to_bits() == b.probability.to_bits()
        && (a.style, a.substyle, a.vendor_type) == (b.style, b.substyle, b.vendor_type)
        && (a.min_health, a.max_health) == (b.min_health, b.max_health)
        && a.properties_emote_action == b.properties_emote_action
}

/// A shard that has nothing yet, so that every object id is free.
struct NoGuids;

impl ShardGuidQueries for NoGuids {
    fn get_max_guid_found_in_range(&mut self, _min: u32, _max: u32) -> u32 {
        u32::MAX
    }

    fn get_sequence_gaps(&mut self, _min: u32, _limit: u32) -> Vec<(u32, u32)> {
        Vec::new()
    }
}

/// The record of the quest `name`, `done` as it was by `now`.
fn quest_done(
    character: u32,
    name: &str,
    done: Done,
    now: f64,
) -> Result<CharacterPropertiesQuestRegistry, String> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // seconds since 1970
    let last = (now - f64::from(done.ago)).max(0.0) as u32;
    Ok(CharacterPropertiesQuestRegistry {
        character_id: character,
        quest_name: name.to_owned(),
        last_time_completed: last,
        num_times_completed: i32::try_from(done.times).map_err(|e| e.to_string())?,
    })
}

fn quests_changed(
    before: &BTreeMap<String, u32>,
    after: &BTreeMap<String, u32>,
) -> Vec<QuestChange> {
    let mut names: Vec<&String> = before.keys().chain(after.keys()).collect();
    names.sort();
    names.dedup();
    let change = |name: &&String| {
        let (was, is) = (before.get(*name).copied(), after.get(*name).copied());
        (was != is).then(|| QuestChange {
            name: (*name).clone(),
            before: was,
            after: is,
        })
    };
    names.iter().filter_map(change).collect()
}

fn items_changed(
    before: &BTreeMap<u32, (String, i64)>,
    after: &BTreeMap<u32, (String, i64)>,
) -> Vec<ItemChange> {
    let mut all: BTreeMap<u32, (String, i64)> = after.clone();
    for (class, (name, count)) in before {
        all.entry(*class).or_insert((name.clone(), 0)).1 -= count;
    }
    let changed = all.into_iter().filter(|(_, (_, n))| *n != 0);
    let change = |(class, (name, change))| ItemChange {
        class,
        name,
        change,
    };
    changed.map(change).collect()
}

/// The message `M`, when that is what `bytes` are.
fn read<M: Message>(bytes: &[u8]) -> Option<M> {
    let mut blob = split_ui_blob(bytes).ok()?;
    (blob.sub_type == M::OPCODE).then(|| M::read(&mut blob.body).ok())?
}

/// What the player reads of a message, and who it is by, when someone says it.
fn heard(bytes: &[u8]) -> Option<(Heard, Option<ObjectId>)> {
    let tell = |how, who: String, text: String, by| Some((Heard { how, who, text }, by));
    if let Some(m) = read::<CommunicationHearSpeech>(bytes) {
        return tell(How::Says, m.sender_name, m.message, Some(m.sender_id));
    }
    if let Some(m) = read::<CommunicationHearRangedSpeech>(bytes) {
        return tell(How::Says, m.sender_name, m.message, Some(m.sender_id));
    }
    if let Some(m) = read::<CommunicationHearDirectSpeech>(bytes) {
        return tell(How::Tells, m.sender_name, m.message, Some(m.sender_id));
    }
    if let Some(m) = read::<CommunicationHearEmote>(bytes) {
        return tell(How::Acts, m.sender_name, m.text, Some(m.sender));
    }
    if let Some(m) = read::<CommunicationHearSoulEmote>(bytes) {
        return tell(How::Acts, m.sender_name, m.text, Some(m.sender));
    }
    let none = String::new();
    if let Some(m) = read::<CommunicationTextboxString>(bytes) {
        return tell(How::Writes, none, m.text, None);
    }
    if let Some(m) = read::<CommunicationPopUpString>(bytes) {
        return tell(How::Shows, none, m.message, None);
    }
    if let Some(m) = read::<CharacterConfirmationRequest>(bytes) {
        return tell(How::Asks, none, m.text, None);
    }
    if let Some(m) = read::<CommunicationWeenieError>(bytes) {
        return tell(How::Refuses, none, m.error_type.to_string(), None);
    }
    if let Some(m) = read::<CommunicationWeenieErrorWithString>(bytes) {
        let text = format!("{} {}", m.error_type, m.text);
        return tell(How::Refuses, none, text, None);
    }
    None
}
