//! The plugins' travel inside the retail client: the client runtime's own travel
//! ([`dereth_client_sdk::runtime::travel::Travel`]), kept for the world the character is in, so
//! the plugins know its places and its portals as they do in Dereth's own client.
//!
//! - **The world:** its name from the login, with the server the client's command line names,
//!   `name@host:port`, as Dereth's own client keys it.
//! - **What the character saw:** each frame, the objects the server put in the world, the uses and
//!   casts the client sent, and where the body stands, learned the travel's own way
//!   ([`Travel::learn_places`]); kept in the host's settings folder, `navigation-places-<world>.tsv`
//!   and `navigation-<world>.tsv`.
//! - **The era's place package** (`--nav-hints`, else the newest end-of-retail package the
//!   launcher built, [`launcher_hints`]): its portals and places, taken in as hints.
//! - **What the world publishes** (`--world-status`): its status read off the client's thread,
//!   and the portal table and places it names taken in.
//! - **The game's own places** (its towns, landmarks and houses): read from the data files once
//!   they are open, off the client's thread.
//! - **Plans, routes and journeys** (`nav.plan`, `nav.path`, `nav.where`, `nav.rooms`,
//!   `nav.path_to`): the plugins' requests taken up by the travel's planner over the land, made
//!   off the client's thread the first time one is asked for, with the spell table, the Training
//!   Academy's landblocks and the bodies' shapes (the requests wait until they are in,
//!   [`crate::game_data`]), with the world round the character as
//!   the server described it ([`RetailTravel::drive`]): the portals and obstacles where it says
//!   they stand, each body's shape read from the data files. A journey's steps (its movement keys
//!   and heading, its uses, casts, stance, wielding, gifts and recall commands) are handed to the
//!   host to carry out as the plugins' own ([`RetailTravel::take_commands`]); what the server
//!   says back (a fizzle, a portal's refusal, a tie that took) is heard ([`RetailTravel::heard`]).
//!   A journey never asks the player: what it would ask is answered no.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dereth_client_sdk::contract::panels::map::MapPlace;
use dereth_client_sdk::dat::RetailDatStore;
use dereth_client_sdk::model::{Request, World};
use dereth_client_sdk::physics::SetupGeometry;
use dereth_client_sdk::primitives::{EraFeatures, ObjectId, Position};
use dereth_client_sdk::protocol::actions::unpack_action;
use dereth_client_sdk::protocol::{Message, Opcode};
use dereth_client_sdk::runtime::frame_hook::Places;
use dereth_client_sdk::runtime::map_places::MapPlacesBuild;
use dereth_client_sdk::runtime::objects::ObjectStream;
use dereth_client_sdk::runtime::travel::feed::{self, Bodies};
use dereth_client_sdk::runtime::travel::{
    Answered, Fetched, ObjectUse, PlacesFrame, PublishedReading, StoreFiles, Travel, TravelCommand,
    TravelInput, TravelRequest, TravelStatus, WorldObstacle,
};
use dereth_client_sdk::world_data::land_source::DatLandSource;
use dereth_navigation::{PlaceStore, PortalStore};

/// What the travel's files are named with, as Dereth's own client names them beside its
/// preferences.
pub const FILE_PREFIX: &str = "navigation-";

/// The era the retail client plays, whose place package the launcher builds.
const ERA: &str = "eor";

/// How many times the world's status is asked for while it answers `503`, and how many seconds
/// apart: a server still gathering what it publishes answers so for a while after it starts.
const TRIES: u32 = 11;
const AGAIN: f64 = 3.0;

/// The plugins' travel, and what feeds it.
pub struct RetailTravel {
    travel: Travel,
    status: TravelStatus,
    /// The server the client connects to, `host:port`.
    server: Option<String>,
    /// The house notices already looked at.
    house_notices: u64,
    /// The client's requests since the last frame that the travel learns from: its uses, casts and
    /// recalls.
    sent: Vec<Request>,
    /// What the world publishes, as read off the client's thread, for the next frame.
    published: Arc<Mutex<Vec<String>>>,
    /// The game's own places, being read and once read.
    map_build: Option<MapPlacesBuild>,
    map_places: Option<Arc<Vec<MapPlace>>>,
    /// The world last noted, and what the travel has to say for the host's log.
    noted: Option<String>,
    told: Vec<String>,
    /// The data files, once open: what plans are made over.
    tables: Option<Arc<RetailDatStore>>,
    /// The land plans are made over, made the first time a plan is asked for; `None` inside when
    /// it does not read.
    land: Option<Option<Arc<DatLandSource>>>,
    /// The reader the land is made by, off the client's thread: the plugins' own, or one of the
    /// travel's own once the land is first asked for.
    data: Option<crate::game_data::GameData>,
    /// Whether the first plan's tables (the spell table, the Training Academy's landblocks) and
    /// the shapes of the bodies in the world then are in: until they are, the requests wait.
    ready: bool,
    /// The journey's steps for the host to carry out, since the host last took them.
    commands: Vec<TravelCommand>,
    /// The answer to what the journey asked, for the next frame: always no.
    answer: Option<bool>,
    /// The casts that fizzled, and the last portal's refusal, since the last frame.
    fizzles: usize,
    portal_refused: Option<u32>,
    /// Each door a walk went round, open or shut as last seen.
    doors: BTreeMap<ObjectId, dereth_navigation::DoorState>,
}

impl std::fmt::Debug for RetailTravel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RetailTravel")
            .field("server", &self.server)
            .field("places", &self.travel.places().places().len())
            .finish_non_exhaustive()
    }
}

impl Default for RetailTravel {
    fn default() -> Self {
        Self::new(StoreFiles::default(), None)
    }
}

impl RetailTravel {
    /// The travel keeping its files as `files` says, for worlds on `server` (`host:port`).
    #[must_use]
    pub fn new(files: StoreFiles, server: Option<String>) -> Self {
        Self {
            travel: {
                let mut travel = Travel::new(files);
                // The planner's dungeons within a bound ([`crate::game_data::PLANNER_DUNGEON_BYTES`]).
                travel.bound_regions(crate::game_data::PLANNER_DUNGEON_BYTES);
                travel
            },
            status: TravelStatus::default(),
            server,
            house_notices: 0,
            sent: Vec::new(),
            published: Arc::default(),
            map_build: None,
            map_places: None,
            noted: None,
            told: Vec::new(),
            tables: None,
            land: None,
            data: None,
            ready: false,
            commands: Vec::new(),
            answer: None,
            fizzles: 0,
            portal_refused: None,
            doors: BTreeMap::new(),
        }
    }

    /// The travel's files in the settings folder `dir` (none keeps none), with the place package
    /// `hints`.
    #[must_use]
    pub fn files(dir: Option<PathBuf>, hints: Option<PathBuf>) -> StoreFiles {
        StoreFiles {
            dir,
            prefix: FILE_PREFIX.to_owned(),
            tiles: None,
            hints,
        }
    }

    /// What the world `name` is kept under: `name@host:port`, or the name alone where the server
    /// is not known.
    #[must_use]
    pub fn world_key(&self, name: &str) -> String {
        match &self.server {
            Some(server) => format!("{name}@{server}"),
            None => name.to_owned(),
        }
    }

    /// Read the world's status at `url` off the client's thread, and what it names: each document
    /// is taken in at the frame after it comes.
    pub fn read_published(&self, url: &str) {
        let Some(reading) = PublishedReading::new(url) else {
            tracing::warn!("--world-status: {url} is not an http:// or https:// address");
            return;
        };
        let inbox = Arc::clone(&self.published);
        let spawned = std::thread::Builder::new()
            .name("dereth-retail-published".to_owned())
            .spawn(move || {
                reading.retrying(TRIES, AGAIN).read_all(
                    fetched,
                    |s| std::thread::sleep(std::time::Duration::from_secs_f64(s)),
                    |answered| match answered {
                        Answered::Document(text) => {
                            if let Ok(mut inbox) = inbox.lock() {
                                inbox.push(text);
                            }
                        }
                        Answered::StatusFailed(e) => tracing::warn!("--world-status: {e}"),
                        Answered::DocumentFailed(e) => {
                            tracing::warn!("a published document: {e}");
                        }
                    },
                );
            });
        if let Err(e) = spawned {
            tracing::warn!("--world-status: no thread to read it: {e}");
        }
    }

    /// A document the world publishes, as if read: taken in at the next frame.
    pub fn published(&self, text: &str) {
        if let Ok(mut inbox) = self.published.lock() {
            inbox.push(text.to_owned());
        }
    }

    /// Read the game's own places from `store`, off the client's thread; plans are made over the
    /// same data files.
    pub fn read_map_places(&mut self, store: Arc<RetailDatStore>) {
        self.map_build = Some(MapPlacesBuild::start(Arc::clone(&store)));
        self.tables = Some(store);
    }

    /// Make the land through `data`'s reader, off the client's thread.
    pub fn use_game_data(&mut self, data: crate::game_data::GameData) {
        self.data = Some(data);
    }

    /// A plugin's request of the travel: taken up at the next frame's [`Self::drive`].
    pub fn request(&mut self, r: TravelRequest) {
        self.travel.request(r);
    }

    /// What the server said since the last frame, as `events`, with the chat lines it made (kind
    /// and text), the body at `body` and the character named `character`, at `now`: a cast that
    /// fizzled (cast again), a portal that would not take the character (done without), and
    /// what a tie or a lifestone said took (the recall it sets, learned).
    pub fn heard(
        &mut self,
        events: &[dereth_client_sdk::net::client_session::SessionEvent],
        lines: &[(u8, &str)],
        body: Option<&Position>,
        now: f64,
        character: &str,
    ) {
        use dereth_client_sdk::runtime::frame_hook::{outcomes_of, Outcome};
        use dereth_client_sdk::runtime::travel::{portal_refusal, FIZZLED};
        let codes: Vec<u32> = outcomes_of(events)
            .iter()
            .filter_map(|o| match o {
                Outcome::WeenieError { code } => Some(*code),
                _ => None,
            })
            .collect();
        self.fizzles += codes.iter().filter(|&&c| c == FIZZLED).count();
        if let Some(&code) = codes.iter().rev().find(|&&c| portal_refusal(c).is_some()) {
            self.portal_refused = Some(code);
        }
        self.travel.server_lines(lines, body, now, character);
        self.travel.server_errors(&codes, now, character);
    }

    /// The journey's steps since the last call, for the host to carry out in order.
    pub fn take_commands(&mut self) -> Vec<TravelCommand> {
        std::mem::take(&mut self.commands)
    }

    /// A game action the client sent, whole: kept for the next frame when the travel learns from
    /// it.
    pub fn sent(&mut self, blob: &[u8]) {
        if let Some(r) = learned_from(blob) {
            self.sent.push(r);
        }
    }

    /// This frame's travel: what the world published taken in, the game's places polled, and the
    /// places of the world `world` (its name, once known) learned from `model`, where `places`
    /// says the objects and the body stand, at `now`.
    pub fn step(
        &mut self,
        world: Option<&str>,
        model: &World,
        places: &dyn Places,
        portal_space: bool,
        now: f64,
    ) {
        let published = self
            .published
            .lock()
            .map(|mut p| std::mem::take(&mut *p))
            .unwrap_or_default();
        for text in published {
            self.told.push(match self.travel.take_published(&text) {
                Ok(n) => format!("travel: the world publishes {n} of its portals or places"),
                Err(e) => format!("travel: a published document does not read: {e}"),
            });
        }
        if let Some(places) = self.map_build.as_mut().and_then(MapPlacesBuild::poll) {
            self.map_build = None;
            self.told.push(format!(
                "travel: the game's data names {} places",
                places.len()
            ));
            self.map_places = Some(places);
        }
        if let Some(name) = world {
            let key = self.world_key(name);
            self.travel.note_world(&key);
            if self.noted.as_deref() != Some(key.as_str()) {
                let known = self.travel.places().places().len();
                self.told
                    .push(format!("travel: the world {key}: {known} places known"));
                self.noted = Some(key);
            }
            if let Some(body) = places.player() {
                let at_of = |id| places.object(id);
                let frame = PlacesFrame {
                    model,
                    at_of: &at_of,
                    sent: &self.sent,
                    body,
                    portal_space,
                    now,
                };
                self.travel.learn_places(&frame, &mut self.house_notices);
            }
        }
        self.sent.clear();
        self.status = TravelStatus {
            events: self.travel.take_events(),
            trip: None,
        };
    }

    /// This frame's plans, routes and journeys, after [`Self::step`]: the requests taken up, what
    /// was planned answered, and the journey under way carried on, with the world round the
    /// character as `d` says it is; its steps are kept for [`Self::take_commands`]. Nothing is
    /// done until the data files are open and the land is made, and the requests wait; nothing is
    /// gathered while nothing is asked.
    pub fn drive(&mut self, d: &Drive<'_>) {
        let Some(store) = self.tables.clone() else {
            return;
        };
        if !self.travel.wanted() {
            // Once the travel has planned at all, a dungeon the character enters has its region
            // built off the frame, ahead of any need for it.
            self.travel.idle(d.at.as_ref());
            return;
        }
        // The land is made off the client's thread: until it is, the requests wait.
        let Some(land) = self.land(&store) else {
            return;
        };
        let model = &d.objects.world;
        // The spell table and the Academy's landblocks, then the bodies' shapes, read off the
        // client's thread: a body whose shape is not in yet is left out until it is.
        let tables = self
            .data
            .as_ref()
            .map_or(Some((None, Arc::default())), |data| {
                Some((data.spells()?, data.academies()?))
            });
        let bodies = StreamBodies {
            objects: d.objects,
            data: self.data.as_ref(),
            waiting: Cell::new(0),
        };
        let obstacles = d.at.as_ref().map(|_| feed::obstacles(model, &bodies));
        if let Some(list) = &obstacles {
            tell_doors(&mut self.doors, &mut self.told, list, d.objects);
        }
        let hand_backs = match &tables {
            Some((_, academies)) => d.at.as_ref().map_or_else(Vec::new, |at| {
                feed::hand_backs(model, at, &bodies, academies)
            }),
            None => Vec::new(),
        };
        let body = model
            .player
            .and_then(|p| Some((bodies.body(p)?.0, bodies.placed(p)?.1)))
            .map(|(g, scale)| dereth_navigation::reach::body_of(&g, scale))
            .unwrap_or_default();
        // The first plan waits for its tables and for the shapes of the bodies already in the
        // world, so it goes round them as a later one does; the requests wait meanwhile.
        if !self.ready {
            if tables.is_none() || bodies.waiting.get() > 0 {
                return;
            }
            self.ready = true;
        }
        let Some((spells, _)) = tables else {
            return;
        };
        if let (Some(at), Some(obstacles)) = (d.at.as_ref(), obstacles) {
            self.travel.set_things(feed::things(model, &bodies));
            self.travel.set_obstacles(obstacles, Some(at));
        }
        for door in &d.locked {
            self.travel.door_answered_locked(*door);
        }
        let object = |id: ObjectId| d.objects.presence(id).and_then(|p| p.position);
        let use_of = |id: ObjectId| {
            let p = d.objects.presence(id)?;
            Some(ObjectUse {
                use_radius: model.weenie(id).and_then(|w| w.pwd.use_radius),
                setup: p.setup_id.map(|s| s.0),
                scale: p.scale,
            })
        };
        let holds = |name: &str| feed::held(model, name);
        let world = d.world.map(|n| self.world_key(n));
        let commands = self.travel.use_time(&TravelInput {
            now: d.now,
            wall: d.now,
            at: d.at,
            idle: !d.portal_space,
            land: land.as_ref(),
            store: &store,
            character: dereth_navigation::CharacterState {
                jump_speed: d.jump_speed,
                ..feed::character(model, spells.as_deref(), d.features)
            },
            stance: feed::stance(model),
            portals: feed::portals(model, &bodies),
            world,
            player_input: d.player_input,
            fizzled: std::mem::take(&mut self.fizzles) > 0,
            portal_refused: self.portal_refused.take(),
            object: &object,
            use_of: &use_of,
            hand_backs,
            holds: &holds,
            cooling: &|id| feed::cooling(model, id, d.now),
            answer: self.answer.take(),
            body,
            dead: d.dead,
        });
        for c in commands {
            match c {
                // A plugin's journey never asks the player: what it would ask is answered no.
                TravelCommand::Ask(_) => self.answer = Some(false),
                c => self.commands.push(c),
            }
        }
        self.status.events.extend(self.travel.take_events());
        self.status.trip = self.travel.view();
    }

    /// The objects in the world a walk goes round, where the server says they stand, each body's
    /// shape read from the data files off the client's thread: none before the files are open,
    /// and a body whose shape is not read yet left out.
    #[must_use]
    pub fn obstacles(&self, objects: &ObjectStream) -> Vec<WorldObstacle> {
        if self.tables.is_none() {
            return Vec::new();
        }
        let bodies = StreamBodies {
            objects,
            data: self.data.as_ref(),
            waiting: Cell::new(0),
        };
        feed::obstacles(&objects.world, &bodies)
    }

    /// The land plans are made over, asked of the reader the first time (a reader of the travel's
    /// own over `store` where none was given): none while it is being made, `None` inside where it
    /// does not read.
    fn land(&mut self, store: &Arc<RetailDatStore>) -> Option<Option<Arc<DatLandSource>>> {
        if self.land.is_none() {
            if self.data.is_none() {
                match crate::game_data::GameData::start(
                    Arc::clone(store) as Arc<dyn crate::game_data::Records>
                ) {
                    Ok(data) => self.data = Some(data),
                    Err(e) => {
                        self.told.push(format!("travel: no land to plan over: {e}"));
                        self.land = Some(None);
                    }
                }
            }
            if let Some(data) = &self.data {
                match data.land()? {
                    Ok(land) => self.land = Some(Some(land)),
                    Err(e) => {
                        self.told.push(format!("travel: no land to plan over: {e}"));
                        self.land = Some(None);
                    }
                }
            }
        }
        self.land.clone()
    }

    /// Whether the first plan's land, tables and bodies' shapes are in, so the plugins' requests
    /// are taken up; until then they wait.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.ready
    }

    /// What the travel has to say for the host's log since the last call.
    pub fn take_told(&mut self) -> Vec<String> {
        std::mem::take(&mut self.told)
    }

    /// What the travel told since the last frame.
    #[must_use]
    pub fn status(&self) -> &TravelStatus {
        &self.status
    }

    /// This world's portal and recall knowledge, once a world is entered.
    #[must_use]
    pub fn store(&self) -> Option<&PortalStore> {
        let s = self.travel.store();
        (!s.world.is_empty()).then_some(s)
    }

    /// This world's places, once a world is entered.
    #[must_use]
    pub fn places(&self) -> Option<&PlaceStore> {
        let p = self.travel.places();
        (!p.world.is_empty()).then_some(p)
    }

    /// The game's own places, once read.
    #[must_use]
    pub fn map_places(&self) -> Option<&[MapPlace]> {
        self.map_places.as_deref().map(Vec::as_slice)
    }
}

/// What a frame's plans and routes are made with, beyond what the travel keeps.
#[derive(Debug)]
pub struct Drive<'a> {
    /// The world's name, once known.
    pub world: Option<&'a str>,
    /// The objects the server described, and the object model built from them.
    pub objects: &'a ObjectStream,
    /// Where the character stands, while it is in the world.
    pub at: Option<Position>,
    /// Whether the character is in portal space.
    pub portal_space: bool,
    /// The doors the server answered as locked since the last frame.
    pub locked: Vec<ObjectId>,
    /// How fast the character's full jump leaves the ground, when known.
    pub jump_speed: Option<f32>,
    /// What the world offers (its recalls).
    pub features: EraFeatures,
    /// Whether the player moved the character since the last frame.
    pub player_input: bool,
    /// Whether the character is dead.
    pub dead: bool,
    /// Seconds, on the host's clock.
    pub now: f64,
}

/// The bodies in the world as the server described them: where each stands and at what scale,
/// its shape read from the data files off the client's thread (with its parts, as Dereth's own
/// client builds a body), and whether its physics state lets everything through (as the client's
/// own body of it does, [`crate::game::Game::client_bodies`]: a door's open). A body whose shape
/// is not read yet is none, and counted in `waiting`.
struct StreamBodies<'a> {
    objects: &'a ObjectStream,
    data: Option<&'a crate::game_data::GameData>,
    waiting: Cell<usize>,
}

impl Bodies for StreamBodies<'_> {
    fn placed(&self, id: ObjectId) -> Option<(Position, f32)> {
        let p = self.objects.presence(id)?;
        // A zero or absent scale is the client's 1.0.
        let scale = if p.scale > 0.0 { p.scale } else { 1.0 };
        Some((p.position?, scale))
    }

    fn body(&self, id: ObjectId) -> Option<(Arc<SetupGeometry>, bool)> {
        /// The physics state's bit for a body everything passes through.
        const ETHEREAL: u32 = 0x4;
        let p = self.objects.presence(id)?;
        p.position?;
        let shape = match p.setup_id {
            Some(setup) => self.shape(setup.0, p.placement)?,
            // No parts: nothing to collide with, as the client builds such a body.
            None => Arc::new(SetupGeometry::default()),
        };
        let state = self
            .objects
            .world
            .tables
            .physics
            .get(id)
            .map_or(0, |b| b.state);
        Some((shape, state & ETHEREAL != 0))
    }
}

impl StreamBodies<'_> {
    /// The shape of setup `id` in `placement`, once the reader has read it.
    fn shape(&self, id: u32, placement: u32) -> Option<Arc<SetupGeometry>> {
        match self.data?.shape(id, placement) {
            Some(read) => read,
            None => {
                self.waiting.set(self.waiting.get() + 1);
                None
            }
        }
    }
}

/// Each door a walk goes round that has opened or shut since the last frame, for the host's log:
/// its physics state, and the server's state messages so far.
fn tell_doors(
    doors: &mut BTreeMap<ObjectId, dereth_navigation::DoorState>,
    told: &mut Vec<String>,
    list: &[WorldObstacle],
    objects: &ObjectStream,
) {
    use dereth_navigation::ObstacleKind;
    for o in list {
        let ObstacleKind::Door(now) = o.obstacle.kind else {
            continue;
        };
        let id = o.obstacle.id;
        if let Some(was) = doors.insert(id, now).filter(|was| *was != now) {
            let s = &objects.stats;
            told.push(format!(
                "travel: door {:08X} {now:?}, was {was:?}: its state {:#X}; the server's state \
                 messages {} applied, {} stale, {} unknown, {} without a body",
                id.0,
                objects.physics_state(id).unwrap_or(0),
                s.state_events,
                s.state_events_stale,
                s.state_events_unknown,
                s.state_events_without_physics,
            ));
        }
    }
}

/// A document of the world's: an `http://` or `https://` URL's, or a file's.
fn fetched(source: &str) -> Fetched {
    if !(source.starts_with("http://") || source.starts_with("https://")) {
        return std::fs::read_to_string(source)
            .map_or_else(|e| Fetched::Failed(e.to_string()), Fetched::Text);
    }
    let request = dereth_client_sdk::plugins::HttpRequest {
        method: "GET".into(),
        url: source.to_owned(),
        headers: Vec::new(),
        body: None,
    };
    match dereth_plugin_net::fetch(&request, crate::host::USER_AGENT, false) {
        Err(why) => Fetched::Failed(why),
        Ok(r) if r.status != 200 => Fetched::Http(r.status),
        Ok(r) => String::from_utf8(r.body)
            .map_or_else(|_| Fetched::Failed("not text".to_owned()), Fetched::Text),
    }
}

/// The request a game action the client sent is, of those the travel learns from: a use, a cast,
/// or a recall.
#[must_use]
pub fn learned_from(blob: &[u8]) -> Option<Request> {
    use dereth_client_sdk::protocol as p;
    let mut a = unpack_action(blob).ok()?;
    let body = &mut a.body;
    let r = match a.sub_type {
        Opcode::INVENTORY_USE_EVENT => {
            Request::UseEvent(p::items::InventoryUseEvent::read(body).ok()?)
        }
        Opcode::MAGIC_CAST_UNTARGETED_SPELL => {
            Request::CastUntargetedSpell(p::combat::MagicCastUntargetedSpell::read(body).ok()?)
        }
        Opcode::MAGIC_CAST_TARGETED_SPELL => {
            Request::CastTargetedSpell(p::combat::MagicCastTargetedSpell::read(body).ok()?)
        }
        Opcode::CHARACTER_TELE_TO_LIFESTONE => {
            Request::TeleToLifestone(p::combat::CharacterTeleToLifestone::read(body).ok()?)
        }
        Opcode::CHARACTER_TELE_TO_MARKETPLACE => {
            Request::TeleToMarketplace(p::combat::CharacterTeleToMarketplace::read(body).ok()?)
        }
        Opcode::HOUSE_TELE_TO_HOUSE => {
            Request::TeleToHouse(p::trade::HouseTeleToHouse::read(body).ok()?)
        }
        Opcode::HOUSE_TELE_TO_MANSION => {
            Request::TeleToMansion(p::trade::HouseTeleToMansion::read(body).ok()?)
        }
        Opcode::ALLEGIANCE_RECALL_ALLEGIANCE_HOMETOWN => Request::AllegianceRecallHometown(
            p::social::AllegianceRecallAllegianceHometown::read(body).ok()?,
        ),
        _ => return None,
    };
    Some(r)
}

/// The newest end-of-retail place package the launcher built in its data folder under
/// `local_app_data` (`Dereth\launcher\places\eor-<release>`, holding its `places.tsv`): the one
/// whose places were written last. None where there is none.
#[must_use]
pub fn launcher_hints(local_app_data: &Path) -> Option<PathBuf> {
    let root = local_app_data
        .join("Dereth")
        .join("launcher")
        .join("places");
    let prefix = format!("{ERA}-");
    std::fs::read_dir(&root)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .filter_map(|e| {
            let written = std::fs::metadata(e.path().join("places.tsv"))
                .and_then(|m| m.modified())
                .ok()?;
            Some((written, e.path()))
        })
        .max_by_key(|(written, _)| *written)
        .map(|(_, path)| path)
}

/// The landblock (`0xXXYY`) whose ground is under `p`, outdoors; none indoors, or off the land.
#[must_use]
pub fn ground_block(p: &Position) -> Option<u16> {
    ground_at(p).map(|(id, ..)| id)
}

/// The landblock the ground under `p` is on, the land cell's index in it and `p` in its frame.
fn ground_at(p: &Position) -> Option<(u16, u16, f32, f32)> {
    if (p.cell.0 & 0xFFFF) >= 0x100 {
        return None;
    }
    // The block and the cell the place falls in, wherever its offset runs.
    let (bx, by) = (
        f64::from(p.cell.0 >> 24),
        f64::from((p.cell.0 >> 16) & 0xFF),
    );
    let gx = bx * 192.0 + f64::from(p.frame.origin.x);
    let gy = by * 192.0 + f64::from(p.frame.origin.y);
    let (block_x, block_y) = ((gx / 192.0).floor(), (gy / 192.0).floor());
    if !(0.0..255.0).contains(&block_x) || !(0.0..255.0).contains(&block_y) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation)] // LINT-OK: metres within one block
    let (lx, ly) = ((gx - block_x * 192.0) as f32, (gy - block_y * 192.0) as f32);
    let ix = dereth_client_sdk::num::to_i32((lx / 24.0).floor()).clamp(0, 7);
    let iy = dereth_client_sdk::num::to_i32((ly / 24.0).floor()).clamp(0, 7);
    let index = u16::try_from(ix * 8 + iy + 1).ok()?;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0 to 254
    let id = ((block_x as u16) << 8) | block_y as u16;
    Some((id, index, lx, ly))
}

/// The height of `land`'s own ground under `p`, outdoors; none indoors, or off the land.
#[must_use]
pub fn ground(land: &DatLandSource, p: &Position) -> Option<f32> {
    use dereth_client_sdk::physics::source::LandSource as _;
    let (id, ..) = ground_at(p)?;
    let block = land.landblock(dereth_client_sdk::primitives::LandblockId(id))?;
    ground_on(&block, p)
}

/// The height of the ground of `block` under `p`, outdoors: none indoors, or where `p` is not on
/// it.
#[must_use]
pub fn ground_on(
    block: &dereth_client_sdk::physics::land::LandblockCollision,
    p: &Position,
) -> Option<f32> {
    let (id, index, lx, ly) = ground_at(p)?;
    if block.id.0 != id {
        return None;
    }
    let o = dereth_client_sdk::primitives::Vec3::new(lx, ly, 0.0);
    let poly = block.find_terrain_poly(index, o)?;
    let n = poly.plane.normal;
    (n.z.abs() > f32::EPSILON).then(|| -(poly.plane.d + n.x * o.x + n.y * o.y) / n.z)
}
