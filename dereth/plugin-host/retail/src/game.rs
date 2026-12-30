//! The game as the host knows it: Dereth's own model of the session and the world, kept from the
//! client's messages in both directions as the client handles them. `message-arrived` hands over
//! every message the server sends, whole, as the client queues it; `message-sending` every message
//! the client sends, as it goes. The session, the object stream, the HUD and the interaction are
//! the ones Dereth's own client keeps, so plugins read the same model they read in Dereth.
//!
//! The plugins' actions go through the same interaction step as Dereth's ([`Game::interact`]): its
//! queue, its checks and its locks, the power bar and the stance; what it would send comes back as
//! requests for the host to hand the client.
//!
//! What the plugins read of it each frame: the session's phase and the account's characters (the
//! pregame surface), the world's objects and the player, the chat lines the messages gave, what the
//! server said of the player's requests, and, for a plugin that asks, the messages themselves.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

use dereth_client_sdk::contract::chat::interface::ChatMessage;
use dereth_client_sdk::contract::UiRequest;
use dereth_client_sdk::dat::RetailDatStore;
use dereth_client_sdk::model::selection::SelectionSource;
use dereth_client_sdk::model::{NullSink, Request, World};
use dereth_client_sdk::net::client_session::{Session, SessionEvent};
use dereth_client_sdk::primitives::{
    IncomingMessage, LocalTime, NetBlobId, NetQueue, ObjectId, Position, Quat, RecipientId,
    ServerTime, Transport,
};
use dereth_client_sdk::protocol::Opcode;
use dereth_client_sdk::runtime::frame_hook::{
    outcomes_of, Outcome, SessionFacts, SessionPhase, StreamPlaces, WireMessage,
};
use dereth_client_sdk::runtime::hud::{Hud, HudView, NoPanels, ViewerFrame};
use dereth_client_sdk::runtime::interaction::{apply_events_at_boundary, Interaction};
use dereth_client_sdk::runtime::objects::ObjectStream;

/// `Login_SendEnterWorldRequest`: the client asks to enter the world.
const ENTER_WORLD_REQUEST: u32 = 0xF7C8;
/// `Login_ExecuteLogOff`: the client logs the character off.
const LOG_OFF: u32 = 0xF653;
/// How far, in metres, the stance toggle looks for something to fight: the radar's reach.
const RADAR_RADIUS: f32 = 25.0;
/// A game action's envelope.
const GAME_ACTION: u32 = 0xF7B1;
/// The game action that tells the server the client has placed the character.
const LOGIN_COMPLETE: u32 = 0x00A1;
/// The game actions that give an item, use one, and use one on something.
const GIVE: u32 = 0x00CD;
const USE: u32 = 0x0036;
const USE_ON: u32 = 0x0035;
/// `Fellowship_UpdateRequest`: whether the server sends the fellows' vitals as they change. The
/// client sends it as its fellowship page opens and closes.
const FELLOWSHIP_UPDATES: u32 = 0x00A6;
/// The game action that ends a trade, which the client sends as its trade window is closed.
const TRADE_CLOSE: u32 = 0x01F7;
/// The game actions that put an object in a slot of the shortcut bar and empty one
/// (`Character_AddShortCut` and `Character_RemoveShortCut`): the client sends them as the player
/// drops something on the bar or takes it off.
const ADD_SHORTCUT: u32 = 0x019C;
const REMOVE_SHORTCUT: u32 = 0x019D;
/// `Character_ConfirmationResponse`: an answer to a question the server put.
const CONFIRMATION_RESPONSE: u32 = 0x0275;
/// The questions about a plugin's own act remembered, the newest kept.
const QUESTIONS_KEPT: usize = 32;
/// The game's action map, in the data files.
const ACTION_MAP: u32 = 0x2600_0000;

/// A rotation's heading about up, in degrees clockwise from north.
#[must_use]
pub fn heading_of(q: Quat) -> f32 {
    // The turn about up a rotation makes, as `Quat::from_heading` makes it.
    let degrees = -2.0 * dereth_client_sdk::num::math::atan2f(q.z, q.w).to_degrees();
    degrees.rem_euclid(360.0)
}

/// The messages handed over, waiting for the session.
#[derive(Debug, Default)]
struct Inbox {
    waiting: VecDeque<IncomingMessage>,
}

impl Transport for Inbox {
    // The client sends its own messages; the session's go nowhere.
    fn send(&mut self, _queue: NetQueue, _ordered: bool, _payload: &[u8]) {}

    fn poll(&mut self) -> Option<IncomingMessage> {
        self.waiting.pop_front()
    }
}

/// The queue the client receives a message of `opcode` on; `None` for one it never receives.
#[must_use]
pub fn queue_of(opcode: u32) -> Option<NetQueue> {
    if opcode == dereth_client_sdk::protocol::order::OrderedEventHeader::MAGIC {
        return Some(NetQueue::UiQueue);
    }
    // The server's offer to answer recipe queries, which has no row in the opcode table, comes on
    // the data files' queue.
    if opcode == Opcode::EXTENSION_OFFER.0 {
        return Some(NetQueue::ClientCache);
    }
    Opcode(opcode).info().and_then(|i| i.recv_queue)
}

fn opcode_of(blob: &[u8]) -> Option<u32> {
    let head = blob.get(..4)?;
    Some(u32::from_le_bytes([head[0], head[1], head[2], head[3]]))
}

/// What a frame hands the plugins of the game since the last one.
#[derive(Debug, Default)]
pub struct Since {
    pub chat: Vec<ChatMessage>,
    pub outcomes: Vec<Outcome>,
    pub messages: Vec<WireMessage>,
}

/// A short account of the model, for a test to compare with the server's own.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub phase: SessionPhase,
    /// The objects the model holds.
    pub objects: usize,
    /// The player: id and name.
    pub player: Option<(u32, String)>,
    /// The cell the player is in.
    pub cell: Option<u32>,
    /// Where in it, and the heading in degrees clockwise from north.
    pub place: Option<(f32, f32, f32, f32)>,
    /// The messages taken in, received and sent.
    pub received: u64,
    pub sent: u64,
}

/// The game, from the client's messages.
#[derive(Debug)]
pub struct Game {
    session: Session<Inbox>,
    objects: ObjectStream,
    hud: Hud,
    interaction: Interaction,
    facts: SessionFacts,
    since: Since,
    /// Keep the messages for the plugins (one asks for them).
    keep_messages: bool,
    received: u64,
    sent: u64,
    now: f64,
    /// The data files being opened away from the client's thread, for the game's tables.
    tables: Option<Receiver<Result<RetailDatStore, String>>>,
    /// What became of the tables, once: for the host's log.
    tables_told: Option<String>,
    /// The game's action map, read from the same files once they are open, or why not; taken by
    /// the player's keys ([`crate::keys`]).
    action_map: Option<Result<dereth_input::ActionMap, String>>,
    /// The contracts the server sent since the last call, for the host's log.
    quests_told: Vec<String>,
    /// The server offered answers to recipe queries (Empyrean's `ExtensionOffer`, 0xF7EF, with
    /// its recipes flag), which it sends only to a client that asked for them.
    recipes_offered: bool,
    /// The game's data for the plugins, read from the same files off the client's thread, once
    /// they are open ([`crate::game_data`]); or why not.
    data: Option<Result<crate::game_data::GameData, String>>,
    /// The plugins' travel: the world's portals and places ([`crate::travel`]).
    travel: crate::travel::RetailTravel,
    /// The player's place as the client simulates it, read from the client each frame.
    body: Option<Position>,
    /// Whether the client's run lock is on.
    autorun: bool,
    /// The questions the model has held for a plugin, by kind and number, the newest last: a
    /// question answered at once is still known as a plugin's.
    plugins_questions: VecDeque<(i32, u32)>,
    /// The asks for the fellows' vitals made for the plugins and not yet seen to go out, so that
    /// one is not taken for the client's own.
    feed_asks: VecDeque<bool>,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    #[must_use]
    pub fn new() -> Self {
        Self {
            session: Session::new(Inbox::default()),
            objects: ObjectStream::new(),
            hud: Hud::new(),
            interaction: Interaction::default(),
            facts: SessionFacts::default(),
            since: Since::default(),
            keep_messages: false,
            received: 0,
            sent: 0,
            now: 0.0,
            tables: None,
            tables_told: None,
            action_map: None,
            quests_told: Vec::new(),
            recipes_offered: false,
            data: None,
            travel: crate::travel::RetailTravel::default(),
            body: None,
            autorun: false,
            plugins_questions: VecDeque::new(),
            feed_asks: VecDeque::new(),
        }
    }

    /// Open the data files in `dir` away from the client's thread; the game's tables (experience
    /// costs, vitals, skills) are read from them at the frame after.
    pub fn read_tables(&mut self, dir: PathBuf) {
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new()
            .name("dereth-retail-tables".to_owned())
            .spawn(move || {
                let store = std::panic::catch_unwind(|| {
                    RetailDatStore::open_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))
                })
                .unwrap_or_else(|_| Err("opening the data files met a fault".to_owned()));
                let _ = tx.send(store);
            });
        match spawned {
            Ok(_) => self.tables = Some(rx),
            Err(e) => self.tables_told = Some(format!("tables: no thread to read them: {e}")),
        }
    }

    /// The game's action map once the data files are read, or why it was not, once.
    pub fn take_action_map(&mut self) -> Option<Result<dereth_input::ActionMap, String>> {
        self.action_map.take()
    }

    /// The game's data for the plugins read from `records` rather than the data files, as a test's
    /// host has it.
    pub fn use_game_data(&mut self, records: std::sync::Arc<dyn crate::game_data::Records>) {
        self.data = Some(crate::game_data::GameData::start(records));
    }

    /// Whether the data files are still being opened.
    #[must_use]
    pub fn tables_pending(&self) -> bool {
        self.tables.is_some()
    }

    /// The game's data for the plugins once the data files are open, or why there is none; none
    /// before they were asked for.
    #[must_use]
    pub fn game_data(&self) -> Option<Result<&crate::game_data::GameData, &str>> {
        self.data
            .as_ref()
            .map(|d| d.as_ref().map_err(String::as_str))
    }

    /// The game's tables from `store`: what raising a skill, an attribute or a vital costs, and
    /// the vitals' maxima.
    pub fn use_tables(&mut self, store: &RetailDatStore) {
        self.hud.load_tables(store, &self.objects.world);
    }

    /// The plugins' travel, keeping its files as `files` says, for worlds on `server`.
    pub fn keep_travel(&mut self, travel: crate::travel::RetailTravel) {
        self.travel = travel;
    }

    /// The plugins' travel.
    #[must_use]
    pub fn travel(&self) -> &crate::travel::RetailTravel {
        &self.travel
    }

    /// The plugins' travel, to change.
    pub fn travel_mut(&mut self) -> &mut crate::travel::RetailTravel {
        &mut self.travel
    }

    /// What the plugins' travel has to say for the host's log.
    pub fn take_travel_told(&mut self) -> Vec<String> {
        self.travel.take_told()
    }

    /// This frame's travel, at `now`: the world's places learned from the object stream, where
    /// the body and the objects stand ([`crate::travel::RetailTravel::step`]).
    /// This frame's travel: the places learned, then the plugins' plans and routes taken up
    /// ([`crate::travel::RetailTravel::drive`]), `player_input` saying whether the player moved
    /// the character since the last frame.
    pub fn travel_step(&mut self, now: f64, player_input: bool) {
        /// The vital that is the character's health.
        const HEALTH: u32 = 2;
        let places = StreamPlaces {
            player: self.body,
            objects: &self.objects,
            autorun: self.autorun,
            sight: None,
        };
        let world = self.session.world_name();
        self.travel.step(
            world,
            &self.objects.world,
            &places,
            self.facts.portal_space,
            now,
        );
        let locked = self.objects.take_lock_answers();
        let qualities = self.hud.player_desc(&self.objects.world);
        let drive = crate::travel::Drive {
            world,
            objects: &self.objects,
            at: self.body,
            portal_space: self.facts.portal_space,
            locked,
            jump_speed: dereth_client_sdk::runtime::travel::feed::jump_speed(
                qualities,
                self.hud.skill_table.as_ref(),
                self.hud.quality_filter.as_ref(),
                &self.objects.world.world_rules,
            ),
            features: self.hud.era.features(),
            player_input,
            dead: qualities
                .and_then(|q| q.attribute_2nd(HEALTH))
                .is_some_and(|h| h.current_level == 0),
            now,
        };
        self.travel.drive(&drive);
    }

    /// The objects in the world a walk goes round, as the plugins' travel reads them.
    #[must_use]
    pub fn travel_obstacles(&self) -> Vec<dereth_client_sdk::runtime::travel::WorldObstacle> {
        self.travel.obstacles(&self.objects)
    }

    /// The steps of the plugins' journey, for the host to carry out in order.
    pub fn take_travel_commands(
        &mut self,
    ) -> Vec<dereth_client_sdk::runtime::travel::TravelCommand> {
        self.travel.take_commands()
    }

    /// The plugins' requests of the travel, taken up at the next frame.
    pub fn travel_requests(
        &mut self,
        requests: Vec<dereth_client_sdk::runtime::travel::TravelRequest>,
    ) {
        for r in requests {
            self.travel.request(r);
        }
    }

    /// What became of the tables, told once.
    pub fn take_tables_told(&mut self) -> Option<String> {
        self.tables_told.take()
    }

    /// The contracts the server sent since the last call, as the host's log tells them: the
    /// message's retail name and opcode, then each contract's number, its name where the game's
    /// data names it, and its stage.
    /// Whether the server offered answers to recipe queries in this session.
    #[must_use]
    pub fn recipes_offered(&self) -> bool {
        self.recipes_offered
    }

    pub fn take_quests_told(&mut self) -> Vec<String> {
        std::mem::take(&mut self.quests_told)
    }

    /// A contract as the host's log tells it: its number, its name where the data names it, and
    /// its stage.
    fn contract_words(&self, t: &dereth_client_sdk::protocol::social::ContractTracker) -> String {
        let name = self
            .hud
            .contract_table
            .as_ref()
            .and_then(|c| c.contracts.get(&t.contract_id))
            .map_or("(unnamed)", |c| c.strings[0].as_str());
        format!("{} {name:?} stage {}", t.contract_id, t.contract_stage)
    }

    /// The client is in stance `mode` (1 peace, 2 melee, 4 missile, 8 magic), as the model's
    /// stance.
    pub fn stance(&mut self, mode: u32) {
        let mode = dereth_client_sdk::model::combat::CombatMode::from_raw(mode);
        if mode != dereth_client_sdk::model::combat::CombatMode::Undef {
            self.objects.world.combat.combat_mode = mode;
        }
    }

    /// Whether an attack is under way in the model: its power bar charging, or its swing sent
    /// and not yet answered.
    #[must_use]
    pub fn attack_underway(&self) -> bool {
        let c = &self.objects.world.combat;
        c.build_in_progress || c.attack_server_response_pending || c.attack_when_response_received
    }

    /// The stance a toggle of the stance goes to now, as the stance key's toggle picks it (the
    /// weapon held's in peace, else peace); none, with why, when there is none to go to.
    pub fn toggled_stance(&self) -> Result<u32, String> {
        let (mode, refusal) = self.objects.world.toggle_combat_mode_target(true);
        match refusal {
            Some(why) => Err(why),
            None => Ok(mode as u32),
        }
    }

    /// The client closed the vendor it had open: the model's is closed too (its baskets emptied),
    /// as Dereth's own close leaves it.
    pub fn vendor_closed(&mut self) {
        self.objects.world.close_vendor(&mut NullSink);
    }

    /// Object `id`'s stack size and the most its stack holds (each at least one), as the model has
    /// them.
    #[must_use]
    pub fn stack_of(&self, id: ObjectId) -> Option<(u32, u32)> {
        let w = self.objects.world.weenie(id)?;
        Some((
            u32::from(w.pwd.stack_size.unwrap_or(1)),
            u32::from(w.pwd.max_stack_size.unwrap_or(1)),
        ))
    }

    /// The client has object `id` selected (zero: nothing), as the model's selection; a change was
    /// made by `by`.
    pub fn selected(&mut self, id: u32, by: SelectionSource) {
        let id = (id != 0).then_some(ObjectId(id));
        let world = &mut self.objects.world;
        world.selecting_for = by;
        world.set_selected_object(id, false, &mut NullSink);
        world.selecting_for = SelectionSource::Client;
    }

    /// The plugins' actions at `now`, each with its mark (`marks`, in the same order), through
    /// Dereth's interaction step: what it would send. A selection one makes is the plugins'.
    pub fn interact(
        &mut self,
        requests: Vec<UiRequest>,
        marks: Vec<Option<dereth_client_sdk::contract::feedback::RequestTag>>,
        now: f64,
    ) -> Vec<Request> {
        let world = &mut self.objects.world;
        if !requests.is_empty() {
            let marks = marks.into_iter().chain(std::iter::repeat(None));
            self.interaction
                .queue_marked(requests.into_iter().zip(marks));
            let _ = self.interaction.run_ui_requests_with_chat_focus(
                world,
                self.hud.player_desc_received,
                ServerTime(now),
                &mut |_| {},
            );
        }
        // An attack's power bar and a stance asked for, as Dereth's frame runs them.
        let attack_ready = world.ready_position_mode_arm(true, false);
        self.interaction
            .run_power_bar(world, attack_ready, LocalTime(now));
        let ready = world.ready_position_mode_arm(false, false);
        let phys = dereth_client_sdk::runtime::selection_geometry::SceneSelectionPhysics::new(
            None,
            &self.objects,
        );
        self.interaction.run_combat_mode_toggle(
            &mut self.objects.world,
            ready,
            &phys,
            RADAR_RADIUS,
            LocalTime(now),
        );
        let made = self.interaction.take_pending_requests();
        self.feed_asks.extend(made.iter().filter_map(|r| match r {
            Request::FellowshipUpdateRequest(m) => Some(m.on != 0),
            _ => None,
        }));
        made
    }

    /// Keep each frame's messages for the plugins, or not.
    pub fn keep_messages(&mut self, on: bool) {
        self.keep_messages = on;
    }

    /// A message the client received, whole: its type first.
    pub fn received(&mut self, blob: &[u8]) {
        let Some(opcode) = opcode_of(blob) else {
            return;
        };
        let Some(queue) = queue_of(opcode) else {
            return;
        };
        self.received += 1;
        self.session.transport.waiting.push_back(IncomingMessage {
            opcode,
            queue,
            sender: RecipientId(0),
            blob_id: NetBlobId(0),
            body: blob[4..].to_vec(),
        });
    }

    /// A message the client sent, whole: its type first. What the client received before it is
    /// applied first.
    pub fn sent(&mut self, blob: &[u8], now: f64) {
        let Some(opcode) = opcode_of(blob) else {
            return;
        };
        self.apply(now);
        self.sent += 1;
        match opcode {
            ENTER_WORLD_REQUEST if self.facts.phase != SessionPhase::Entering => {
                let account = self.session.characters().account.clone();
                self.session.enter_world(ObjectId(0), &account);
            }
            LOG_OFF
                if matches!(
                    self.facts.phase,
                    SessionPhase::Entering | SessionPhase::InWorld
                ) =>
            {
                self.session.log_off();
            }
            GAME_ACTION => {
                self.travel.sent(blob);
                self.action_sent(blob);
            }
            _ => {}
        }
        self.facts.phase = SessionPhase::of(self.session.state());
        if self.keep_messages {
            self.since.messages.push(WireMessage::sent(blob.to_vec()));
        }
    }

    /// A game action the client sent. Its give or use, whoever asked for it, is the last the
    /// client sent: a question that follows it is a plugin's only when the plugin asked for it. Its
    /// trade close is its trade window closed. Its shortcut put in a slot or taken out is the
    /// model's shortcut bar changed, as the client's own bar changed: the server says nothing back.
    /// Its fellowship page opened or closed is what the page wants of the fellows' vitals.
    fn action_sent(&mut self, blob: &[u8]) {
        use dereth_client_sdk::model::questions::Act;
        let word = |at: usize| {
            blob.get(at..at + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let world = &mut self.objects.world;
        match (word(8), word(12), word(16)) {
            (Some(LOGIN_COMPLETE), ..) => {
                self.facts.portal_space = false;
                // One the client refused to send never goes out.
                self.feed_asks.clear();
            }
            (Some(FELLOWSHIP_UPDATES), Some(on), _) => {
                let on = on != 0;
                if self.feed_asks.front() == Some(&on) {
                    self.feed_asks.pop_front();
                } else {
                    world.fellow_feed.panel = on;
                    // The page's close turned the server's one switch off: with the plugins' want
                    // no longer met, the next frame asks for it again.
                    world.fellow_feed.plugins &= on;
                }
            }
            (Some(GIVE), Some(target), _) => {
                world.plugin_questions.last_act = Some((Act::Give, ObjectId(target)));
            }
            (Some(USE), Some(object), _) => {
                world.plugin_questions.last_act = Some((Act::Use, ObjectId(object)));
            }
            (Some(USE_ON), Some(object), Some(target)) => {
                world.crafting.last_use = Some((ObjectId(object), ObjectId(target)));
                world.plugin_questions.last_act = Some((Act::Use, ObjectId(object)));
            }
            // The client answered a question put to the character from its own box: the player's
            // answer, which ends it as theirs. A plugin's answer ended it before it went, so it
            // isn't counted twice.
            (Some(CONFIRMATION_RESPONSE), Some(_), Some(context)) => {
                let yes = word(20).is_some_and(|a| a != 0);
                world.character_questions.end(
                    context,
                    dereth_client_sdk::model::questions::Ender::Player,
                    Some(yes),
                );
            }
            // The client closed its trade window (its close, or the plugins' close through it): the
            // model's window closes as Dereth's own close leaves it. A close the model made itself
            // has closed it already.
            (Some(ADD_SHORTCUT), Some(index), Some(object)) => {
                if let Ok(index) = i32::try_from(index) {
                    world.player_system.add_shortcut(
                        dereth_client_sdk::protocol::login::ShortCutData {
                            index,
                            object_id: ObjectId(object),
                            spell_id: word(20).unwrap_or(0),
                        },
                    );
                }
            }
            (Some(REMOVE_SHORTCUT), Some(index), _) => {
                if let Ok(index) = usize::try_from(index) {
                    world.player_system.remove_shortcut(index);
                }
            }
            (Some(TRADE_CLOSE), ..) if world.trade.open => {
                world.close_trade_window(
                    ServerTime(self.now),
                    &mut NullSink,
                    &mut dereth_client_sdk::model::RecordingRequests::default(),
                );
            }
            _ => {}
        }
    }

    /// The questions put to the character that a plugin answered since the last call, each its kind
    /// and number: the game's own box for each is still up, to be closed the client's own way.
    pub fn take_question_dismissals(&mut self) -> Vec<(i32, u32)> {
        self.interaction.take_question_dismissals()
    }

    /// The questions put to the character that the server took back since the last call, each its
    /// kind and number. The questions it asked since are let go with them: the client shows its
    /// own boxes, so nothing else takes them, and they would only pile up.
    pub fn take_confirmation_aborts(&mut self) -> Vec<(i32, u32)> {
        let _ = self.interaction.take_server_confirmations();
        let _ = self.interaction.take_fellowship_requests();
        let _ = self.interaction.take_swear_requests();
        self.interaction.take_confirmation_aborts()
    }

    /// Whether the server's question `context` of kind `kind` is a plugin's to answer, with every
    /// message handed over applied first at `now`: Dereth's own rule, a craft question about the
    /// plugin's own combine, or a Yes/No question right after its own give or use, which the
    /// model holds for the plugin rather than show it.
    pub fn plugins_question(&mut self, kind: u32, context: u32, now: f64) -> bool {
        self.apply(now);
        i32::try_from(kind).is_ok_and(|kind| self.plugins_questions.contains(&(kind, context)))
    }

    /// Forget the questions the model holds for the plugins: the client shows every question
    /// itself, so none is a plugin's to answer.
    pub fn forget_plugins_questions(&mut self) {
        let world = &mut self.objects.world;
        world.crafting.questions.clear();
        world.plugin_questions.questions.clear();
        self.plugins_questions.clear();
    }

    /// The questions the model holds for the plugins now, remembered by kind and number.
    fn note_plugins_questions(&mut self) {
        let world = &self.objects.world;
        let held = world
            .crafting
            .questions
            .iter()
            .map(|q| (5, q.context))
            .chain(
                world
                    .plugin_questions
                    .questions
                    .iter()
                    .map(|q| (q.confirmation_type, q.context)),
            );
        for q in held {
            if !self.plugins_questions.contains(&q) {
                self.plugins_questions.push_back(q);
            }
        }
        while self.plugins_questions.len() > QUESTIONS_KEPT {
            self.plugins_questions.pop_front();
        }
    }

    /// The messages handed over since the last call, applied in order through the session, the
    /// object stream, the HUD and the interaction, at `now` (seconds on the caller's steady
    /// clock).
    pub fn apply(&mut self, now: f64) {
        if let Some(store) = self.tables.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.tables = None;
            self.tables_told = Some(match store {
                Ok(store) => {
                    self.use_tables(&store);
                    // The game's action map, which the client reads from the same file.
                    self.action_map = Some(
                        store
                            .read_portal(dereth_client_sdk::primitives::DataId(ACTION_MAP))
                            .map_err(|e| e.to_string())
                            .and_then(|b| {
                                dereth_input::ActionMap::read(&b).map_err(|e| e.to_string())
                            }),
                    );
                    let store = std::sync::Arc::new(store);
                    // The game's data for the plugins, and the game's own places, read from the
                    // same files off the client's thread.
                    self.data = Some(crate::game_data::GameData::start(
                        std::sync::Arc::clone(&store)
                            as std::sync::Arc<dyn crate::game_data::Records>,
                    ));
                    // The travel's land is made by the same reader.
                    if let Some(Ok(data)) = &self.data {
                        self.travel.use_game_data(data.clone());
                    }
                    self.travel.read_map_places(store);
                    "tables: read from the data files".to_owned()
                }
                Err(why) => {
                    self.data = Some(Err(format!("the data files were not read: {why}")));
                    format!("tables: not read: {why}")
                }
            });
        }
        // The time of day plugins read (`os.time`, `os.date`) is the system's.
        self.objects.world.scroll.now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_secs()).ok())
            .unwrap_or(0);
        self.now = self.now.max(now);
        let at = LocalTime(self.now);
        self.session.tick(at);
        let events = self.objects.pump_session(&mut self.session, at);
        self.hud.now = at;
        let chat = self.hud.apply_events_with_combat_mode_handler(
            &events,
            &mut self.objects.world,
            &mut NoPanels,
            None,
            &mut |_, _| {},
        );
        // A question that arrives is timed by this clock against the plugins' own acts.
        self.interaction.craft_clock = self.now;
        apply_events_at_boundary(
            &mut self.interaction,
            &events,
            &mut self.objects.world,
            None,
            &mut |_, _, _| {},
        );
        for e in &events {
            match e {
                SessionEvent::CharacterSet(set) => {
                    self.facts.characters = set
                        .characters
                        .iter()
                        .map(|c| (c.gid, c.name.clone()))
                        .collect();
                }
                SessionEvent::PlayerCreated(_) => self.facts.portal_space = true,
                // The server's word that it answers recipe queries.
                SessionEvent::Ddd(
                    dereth_client_sdk::net::client_session::DddEvent::ExtensionOffer(o),
                ) => {
                    self.recipes_offered =
                        o.flags & dereth_client_sdk::protocol::admin::ExtensionOffer::RECIPES != 0;
                }
                // The contracts the server sends, as decoded from the wire, for the host's log.
                SessionEvent::UiEvent { .. } => {
                    use dereth_client_sdk::protocol::social::{
                        SocialSendClientContractTracker, SocialSendClientContractTrackerTable,
                    };
                    use dereth_client_sdk::protocol::{Message as _, Reader};
                    let Some((opcode, body)) = e.ui_body() else {
                        continue;
                    };
                    if opcode == Opcode::SOCIAL_SEND_CLIENT_CONTRACT_TRACKER_TABLE {
                        if let Ok(m) =
                            SocialSendClientContractTrackerTable::read(&mut Reader::new(body))
                        {
                            let held: Vec<String> =
                                m.0.entries
                                    .iter()
                                    .map(|(_, t)| self.contract_words(t))
                                    .collect();
                            self.quests_told.push(format!(
                                "quests: the server sent Social_SendClientContractTrackerTable (0x0314), {} contracts: {}",
                                held.len(),
                                held.join("; ")
                            ));
                        }
                    } else if opcode == Opcode::SOCIAL_SEND_CLIENT_CONTRACT_TRACKER {
                        if let Ok(m) = SocialSendClientContractTracker::read(&mut Reader::new(body))
                        {
                            self.quests_told.push(format!(
                                "quests: the server sent Social_SendClientContractTracker (0x0315): {}{}",
                                self.contract_words(&m.tracker),
                                if m.delete_contract != 0 { ", taken away" } else { "" }
                            ));
                        }
                    }
                }
                SessionEvent::WorldObject { opcode, .. }
                    if *opcode == Opcode::EFFECTS_PLAYER_TELEPORT =>
                {
                    self.facts.portal_space = true;
                }
                _ => {}
            }
        }
        self.facts.phase = SessionPhase::of(self.session.state());
        self.note_plugins_questions();
        // What the server said that the plugins' travel hears: a fizzle, a portal's refusal, a
        // tie that took.
        let said: Vec<(u8, &str)> = chat.iter().map(|l| (l.ty, l.body.as_str())).collect();
        let character = self
            .objects
            .world
            .player
            .and_then(|p| self.objects.world.weenie(p))
            .map(|w| w.pwd.name.clone())
            .unwrap_or_default();
        self.travel
            .heard(&events, &said, self.body.as_ref(), self.now, &character);
        self.since.chat.extend(chat);
        self.since.outcomes.extend(outcomes_of(&events));
        if self.keep_messages {
            self.since
                .messages
                .extend(events.iter().filter_map(WireMessage::received));
        }
    }

    /// What came since the last frame, handed over once.
    pub fn take_since(&mut self) -> Since {
        std::mem::take(&mut self.since)
    }

    /// The session as the plugins read it.
    #[must_use]
    pub fn facts(&self) -> &SessionFacts {
        &self.facts
    }

    /// The world's objects.
    #[must_use]
    pub fn world(&self) -> &World {
        &self.objects.world
    }

    /// The world's name, once the server has said it.
    #[must_use]
    pub fn world_name(&self) -> Option<&str> {
        self.session.world_name()
    }

    /// The account, once the server has said it.
    #[must_use]
    pub fn account(&self) -> Option<&str> {
        let a = self.session.characters().account.as_str();
        (!a.is_empty()).then_some(a)
    }

    /// The view the plugins read the player and the objects through.
    #[must_use]
    pub fn view(&self) -> HudView<'_> {
        self.hud.view(&self.objects)
    }

    /// Where the character stands, as the client simulates its body; none before there is one.
    #[must_use]
    pub fn places_player(&self) -> Option<Position> {
        self.body
    }

    /// Where the player and the objects are, from the object stream.
    #[must_use]
    pub fn places(&self) -> StreamPlaces<'_> {
        StreamPlaces {
            player: self.body,
            objects: &self.objects,
            autorun: self.autorun,
            sight: None,
        }
    }

    /// The player's place as the client simulates it (none before there is a body), and whether
    /// its run lock is on: what the client's movement does, which the server need not echo.
    pub fn body(&mut self, body: Option<Position>, autorun: bool) {
        self.body = body;
        self.autorun = autorun;
        // The game's data round the character, read ahead once a plugin has asked.
        if let (Some(Ok(data)), Some(p)) = (&self.data, body) {
            data.near(p.cell.0);
        }
        // The HUD's per-frame values (the coordinates, the heading, the radar's list) from where
        // the body stands, as Dereth's own client takes them from its body each frame.
        let viewer = body.map(|p| ViewerFrame {
            position: p,
            heading_degrees: dereth_client_sdk::animation::frame::get_heading(&p.frame),
        });
        self.hud.sync(&self.objects, viewer);
    }

    /// Each object's body ethereal or not as the client's own body of it is, `state_of` reading
    /// the physics state of the body the client simulates for an object (none where it holds
    /// none). The server tells a door's opening and closing by its motion alone, and the
    /// client's animation of the door makes its body ethereal and solid again: the model's state
    /// takes that from the client, so a door the client opened is open to a journey and to the
    /// plugins. An object the client holds no body for keeps the state the server described.
    pub fn client_bodies(&mut self, state_of: &dyn Fn(ObjectId) -> Option<u32>) {
        /// The physics state's bit for a body everything passes through.
        const ETHEREAL: u32 = 0x4;
        let world = &mut self.objects.world;
        let changed: Vec<(ObjectId, u32)> = world
            .tables
            .physics
            .iter()
            .filter_map(|(id, p)| {
                let ethereal = state_of(id)? & ETHEREAL;
                (p.state & ETHEREAL != ethereal).then_some((id, (p.state & !ETHEREAL) | ethereal))
            })
            .collect();
        for (id, state) in changed {
            world.set_physics_state(id, state);
        }
    }

    /// The character's options as the client keeps them, its two words of bits: the model's
    /// options are the client's own.
    pub fn options(&mut self, first: u32, second: u32) {
        let o = &mut self.objects.world.player_system.options;
        o.options = first;
        o.options2 = second;
    }

    /// The account's character named `name` (letter case aside).
    #[must_use]
    pub fn character(&self, name: &str) -> Option<ObjectId> {
        self.facts
            .characters
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(name))
            .map(|(id, _)| *id)
    }

    /// The host is entering the world as `character`, through the client's own path.
    pub fn entering(&mut self, character: ObjectId) {
        if self.facts.phase == SessionPhase::Entering {
            return;
        }
        let account = self.session.characters().account.clone();
        self.session.enter_world(character, &account);
        self.facts.phase = SessionPhase::of(self.session.state());
    }

    /// The host is logging the character off, through the client's own path.
    pub fn leaving(&mut self) {
        if matches!(
            self.facts.phase,
            SessionPhase::Entering | SessionPhase::InWorld
        ) {
            self.session.log_off();
            self.facts.phase = SessionPhase::of(self.session.state());
        }
    }

    /// A short account of the model.
    #[must_use]
    pub fn summary(&self) -> Summary {
        use dereth_client_sdk::runtime::frame_hook::Places;
        let world = &self.objects.world;
        let player = world.player.map(|id| {
            let name = world
                .weenie(id)
                .map(|w| w.pwd.name.clone())
                .unwrap_or_default();
            (id.0, name)
        });
        Summary {
            phase: self.facts.phase,
            objects: world.tables.weenies.len(),
            player,
            cell: self.places().player().map(|p| p.cell.0),
            place: self.places().player().map(|p| {
                let o = p.frame.origin;
                (o.x, o.y, o.z, heading_of(p.frame.rotation))
            }),
            received: self.received,
            sent: self.sent,
        }
    }
}
