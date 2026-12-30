//! The host operations a plugin reaches through its bindings: one per API function, each checking
//! its arguments, the world's policy and the rate ceilings before it acts.

use std::collections::{BTreeMap, BTreeSet};

use dereth_client_contract::chat::interface::ChatMessage;
use dereth_client_contract::view::{GameView, SkillEntry, Vital};
use dereth_client_runtime::frame_hook::{CameraKey, HookFrame, NavKey};
use dereth_client_runtime::travel::{HandBacks, TravelAllow, TravelTarget};
use dereth_plugin_api::event;
use dereth_plugin_api::{
    ApiVersion, AutoDomain, CallError, Game, HostCalls, HostCapability, Permission, UiNode, Value,
};
use dereth_primitives::{ObjectId, Position};

use crate::observe::chat_type;
use crate::slot::{SlotState, Timer, Window};
use crate::HostConfig;

/// What a plugin asked of one of the game's panels: the plugin, whether it is hidden, and where
/// its top left is to be (screen pixels).
pub type RetailPanel = (String, Option<bool>, Option<(i64, i64)>);

/// One panel's request as [`crate::PluginHost::retail_ui`] lists it: the panel's name first.
pub type RetailRequest = (String, String, Option<bool>, Option<(i64, i64)>);

/// The game's own panels a plugin may hide or move (`retail_ui`).
pub const RETAIL_PANELS: &[&str] = &[
    "chat",
    "vitals",
    "side_vitals",
    "toolbar",
    "radar",
    "panels",
    "environment",
    "combat",
    "power_bar",
    "examination",
    "fellowship",
    "experience",
    "target",
];

/// The game's own pages a plugin may open or close (`retail_ui.open`), each interface mapping them
/// onto what it has.
pub const RETAIL_PAGES: &[&str] = &[
    "inventory",
    "character",
    "spellbook",
    "effects",
    "map",
    "social",
    "fellowship",
    "quests",
    "character_info",
    "options",
    "help",
];

/// The most local chat lines one plugin may print in one frame.
pub const PRINTS_PER_FRAME: usize = 50;

/// The shortest period of a repeating timer: the 20 Hz tick.
pub const MIN_PERIOD_MS: f64 = 50.0;

/// The most timers one plugin may have at once (a sleeping task holds one).
pub const MAX_TIMERS: usize = 256;

/// The most bytes one store scope may hold, as JSON.
pub const SCOPE_QUOTA: usize = 16 << 20;

/// What a frame's calls produce beyond one plugin's own state.
#[derive(Debug, Default)]
pub struct Shared {
    pub next_timer: i64,
    /// The received messages that bring a client just entered the world to the present, for a
    /// mirror plugin that joins late.
    pub snapshot: crate::snapshot::Snapshot,
    /// An event answering one of the player's gestures is being delivered: a window the plugin
    /// opens now is the player's.
    pub answering: bool,
    /// The interface's remembered places and sizes for the character in the world (the plugin
    /// bar's place, each window's size and place, and whether it is rolled up), by key;
    /// `layout_dirty` when it is to be saved.
    pub layout: BTreeMap<String, Value>,
    pub layout_dirty: bool,
    /// Local lines to print, in order.
    pub printed: Vec<ChatMessage>,
    /// What the host did with its plugins, kept only when asked ([`crate::PluginHost::keep_notes`]).
    pub notes: Option<Vec<crate::Note>>,
    /// This frame's chat lines to hide, by index.
    pub hidden: Vec<usize>,
    /// Every claimed verb and its plugin, to refuse a second claim.
    pub verbs: BTreeMap<String, String>,
    pub verbs_changed: bool,
    /// The character whose store scope is open.
    pub character: Option<String>,
    /// The world and the account logged in, for the store scopes.
    pub world: Option<String>,
    pub account: Option<String>,
    /// Every plugin's actions.
    pub actions: crate::actions::ActionQueue,
    /// The movement in progress.
    pub nav: crate::nav::Nav,
    /// The places and portals the frame's stores know, indexed for `nav.search`.
    pub(crate) index: crate::search::PlaceIndex,
    /// The session before and around the world.
    pub session: crate::session::Session,
    /// Messages for the other clients, sent at the end of the frame.
    pub peers_out: Vec<crate::peers::PeerMessage>,
    /// The camera controls the plugins pressed and let go of this frame, in order.
    pub camera_out: Vec<(CameraKey, bool)>,
    /// The camera controls each plugin holds, by its id: let go of when it stops.
    pub camera_held: BTreeMap<String, BTreeSet<CameraKey>>,
    /// The floor under the world's ambient light, `0xRRGGBB`, and the plugin that set it last:
    /// taken away when it stops.
    pub light_floor: Option<(String, u32)>,
    /// The sounds the plugins asked to play this frame, in order.
    pub sounds_out: Vec<dereth_client_runtime::frame_hook::HookSound>,
    /// The game's sounds the plugins have played, decoded, by id.
    pub game_sounds: BTreeMap<u32, std::sync::Arc<dereth_audio::wave::Sample>>,
    /// Requests to start at the end of the frame.
    pub net_out: Vec<(i64, crate::net::HttpRequest)>,
    /// Requests outstanding: the asking plugin, and whether the answer is an image.
    pub net_pending: BTreeMap<i64, (String, bool)>,
    pub next_marker: i64,
    pub next_image: i64,
    /// Lines and tells to send, in order, for this frame's interaction step.
    pub chat_out: Vec<Said>,
    /// The plugins that want the fellows' vitals live, by id: each until it says otherwise or
    /// stops.
    pub fellow_watchers: BTreeSet<String>,
    /// A plugin has said it wants them since the server was last asked.
    pub fellow_ask: bool,
    /// When the server was last asked for them, by the frame's local time.
    pub fellow_asked_at: Option<f64>,
    /// An attack to stop, for this frame's interaction step.
    pub abort_attack: bool,
    /// An attack to stop if the client is still attacking: an unloaded or suspended plugin's.
    pub abort_attack_if_attacking: bool,
    /// When each object's last appraisal arrived, on the frame clock, with its delivery number;
    /// and the appraisal count last looked at.
    pub appraised_at: BTreeMap<u32, (u64, f64)>,
    pub appraisals_seen: u64,
    /// The toasts showing: the plugin's name, the text, and when it goes (frame clock).
    pub toasts: Vec<(String, String, f64)>,
    pub toasts_changed: bool,
    /// The files plugins asked the player for this frame.
    pub import_requests: Vec<crate::import::Request>,
    /// What plugins asked of the game's own panels: panel to (plugin, hidden, place).
    pub retail_ui: BTreeMap<String, RetailPanel>,
    /// The game's pages the interface has, and whether each is open, as the host last said.
    pub retail_pages: BTreeMap<String, bool>,
    /// Pages plugins asked to open (true) or close since the host last took them, in order.
    pub page_requests: Vec<(String, bool)>,
    /// The game object the player carries on the pointer, as the host last said.
    pub dragging: Option<u32>,
    /// Objects plugins put on the pointer since the host last took them, by plugin.
    pub drag_requests: Vec<(String, u32)>,
    /// The plugin that started each drag in progress, by object.
    pub dragged_by: BTreeMap<u32, String>,
    /// Service calls made this frame, delivered at the next.
    pub service_calls: Vec<crate::services::ServiceCall>,
    /// Where the player's input goes among the plugins' windows of their own drawing.
    pub immediate: dereth_plugin_immediate::Router,
    /// Text plugins copied, for the clipboard, the last last.
    pub copied: Vec<String>,
    /// Calls delivered and not yet answered, by id.
    pub service_pending: BTreeMap<i64, crate::services::Pending>,
    /// Every running, active plugin's services as they stood at the frame's start: provider,
    /// service and the callers it allows.
    pub service_index: Vec<(String, String, Option<std::collections::BTreeSet<String>>)>,
    /// The status board: what each plugin publishes, and who subscribes to whom.
    pub status: crate::status::Board,
    /// When each held contract's record arrived on the game's clock, for `quests`.
    pub quests: crate::quests::Anchors,
    /// The server's quest flags and the request for them out, for `quests.flags`.
    pub quest_flags: crate::quest_flags::Reader,
    /// The player's keys as the plugins reach them, for `bindings`.
    pub bindings: crate::bindings::Bindings,
}

/// What a plugin says: a line, as typed in the chat bar, or a tell to an object by its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Line(String),
    Tell(ObjectId, String),
}

/// The most toasts one plugin shows at once, and the longest a toast shows, in seconds.
pub const TOASTS_PER_PLUGIN: usize = 3;
pub const TOAST_MAX_SECS: f64 = 30.0;

/// The least seconds between two asks for the fellows' vitals, for all plugins together.
const FELLOW_ASK_SECS: f64 = 1.0;

impl Shared {
    /// What the server is due to be asked about the fellows' vitals at `now`, where this session
    /// has it send them for the plugins or not (`live`). The client's world is new with each
    /// session, so each asks anew; besides, it asks each time a plugin says it wants them, for the
    /// server answers with the whole fellowship. An ask sooner than the last allows waits, and
    /// those waiting go as one.
    pub(crate) fn fellowship_watch_due(&mut self, live: bool, now: f64) -> Option<bool> {
        if self.fellow_watchers.is_empty() {
            return live.then_some(false);
        }
        let too_soon = self
            .fellow_asked_at
            .is_some_and(|t| (0.0..FELLOW_ASK_SECS).contains(&(now - t)));
        if too_soon || (live && !self.fellow_ask) {
            return None;
        }
        self.fellow_ask = false;
        self.fellow_asked_at = Some(now);
        Some(true)
    }

    /// Tell the player `text` in the host's own words: a line in the chat, and a note of it.
    pub fn tell(&mut self, text: &str) {
        self.note(crate::Note::Told(text.to_owned()));
        self.printed.push(crate::host_line(text));
    }

    /// Keep `note`, where notes are kept.
    pub fn note(&mut self, note: crate::Note) {
        if let Some(notes) = self.notes.as_mut() {
            notes.push(note);
        }
    }

    /// The store scopes open now: everywhere, then the world and the character once logged in.
    #[must_use]
    pub fn scope_keys(&self) -> Vec<String> {
        let mut keys = vec!["global".to_owned()];
        if let Some(w) = &self.world {
            keys.push(format!("world:{w}"));
            if let Some(c) = &self.character {
                let account = self.account.as_deref().unwrap_or("");
                keys.push(format!("character:{w}:{account}:{c}"));
            }
        }
        keys
    }
}

/// One plugin's entry into its VM: the host lends this as the plugin's [`HostCalls`].
#[derive(Debug)]
pub struct Call<'a, 'f> {
    pub slot: &'a mut SlotState,
    pub frame: Option<&'a HookFrame<'f>>,
    pub shared: &'a mut Shared,
    pub config: &'a HostConfig,
    pub prints: usize,
    /// The number of this frame's chat lines, for `chat.hide`.
    pub chat_lines: usize,
    /// The plugins' data folders.
    pub files: &'a mut dyn crate::storage::PluginFiles,
    /// The game's data files.
    pub data: &'a dyn crate::gamedata::PluginGameData,
}

/// The farthest from its target a route may end that `nav.path`'s `near` asks for, metres.
pub const MAX_NEAR: f64 = 50.0;

/// How many entries `nav.known_places` and `nav.known_portals` answer an ask that narrows nothing
/// unless its `limit` says: a page of the world's thousands, the nearest first.
pub const LIST_PAGE: usize = 100;

/// The most entries `nav.known_places` and `nav.known_portals` answer at once: a `limit` past it
/// answers this many.
pub const LIST_MOST: usize = 250;

/// The most text a plugin copies to the clipboard at once.
pub const COPY_MAX: usize = 1 << 20;

/// The most bytes one data file a plugin saves may hold, and the most files its data folder may.
pub const DATA_FILE_MAX: usize = 4 << 20;
pub const DATA_FILES_MAX: usize = 1000;

/// What a journey's `opts` allow it, and whether the host draws it. Each kind of leg is an action
/// of its own domain: a portal used, a recall item used and a recall by command are travel
/// (`nav`); a recall cast is a spell on oneself (`buff`, `may_buff`). Handing a token back cannot
/// be undone: only a plugin that says it may (`hand_backs`, off unless given) has one carried out;
/// otherwise such a journey ends at once, saying the player must agree. A drop off a ledge is taken
/// only where the character lands unhurt, unless `max_fall_health_share` (0 to 1) lets the journey's
/// drops cost, together, up to that share of the character's health now.
fn journey_allow(opts: &Value, may_buff: bool) -> Result<(TravelAllow, bool), CallError> {
    let flag = |k: &str, default: bool| match opts.get(k) {
        Value::Nil => Ok(default),
        v => v
            .as_bool()
            .ok_or_else(|| bad(format!("a journey's {k} is true or false"))),
    };
    let (portals, recalls, show) = (
        flag("portals", true)?,
        flag("recalls", true)?,
        flag("show", true)?,
    );
    let allow = TravelAllow {
        portals,
        spells: recalls && may_buff,
        items: recalls,
        commands: recalls,
        hand_backs: if flag("hand_backs", false)? {
            HandBacks::Agreed
        } else {
            HandBacks::Refused
        },
        fall_share: match opts.get("max_fall_health_share") {
            Value::Nil => 0.0,
            v => {
                #[allow(clippy::cast_possible_truncation)]
                let share = v
                    .as_f64()
                    .filter(|s| (0.0..=1.0).contains(s))
                    .ok_or_else(|| bad("a journey's max_fall_health_share is from 0 to 1"))?
                    as f32;
                share
            }
        },
    };
    Ok((allow, show))
}

// The Skills list keeps its last rebuild. Its detail view asks the
// character now, including buffs, dispels and changes in vitae.
fn current_skill(view: &dyn GameView, row: &SkillEntry) -> i32 {
    view.skill_advancement(row.id)
        .map_or(row.effective, |live| live.effective)
}

fn bad(msg: impl Into<String>) -> CallError {
    CallError::BadArgs(msg.into())
}

fn arg_str<'v>(args: &'v [Value], i: usize, what: &str) -> Result<&'v str, CallError> {
    args.get(i)
        .and_then(Value::as_str)
        .ok_or_else(|| bad(format!("{what} must be a string")))
}

/// Argument `i`, one line of chat: its ends trimmed, at most 400 characters.
fn chat_text(args: &[Value], i: usize, what: &str) -> Result<String, CallError> {
    let text = arg_str(args, i, what)?.trim();
    if text.is_empty() || text.len() > 400 || text.contains(['\n', '\r']) {
        return Err(bad("a chat line is one line of at most 400 characters"));
    }
    Ok(text.to_owned())
}

/// A duration given in milliseconds, as seconds within `min`..=`max` seconds.
fn millis(v: &Value, min: f64, max: f64, what: &str) -> Result<f64, CallError> {
    v.as_f64()
        .filter(|ms| ms.is_finite() && *ms / 1000.0 >= min && *ms / 1000.0 <= max)
        .map(|ms| ms / 1000.0)
        .ok_or_else(|| {
            bad(format!(
                "{what} is from {} to {} milliseconds",
                min * 1000.0,
                max * 1000.0
            ))
        })
}

/// The movement control a held motion names.
fn motion_key(v: &Value) -> Result<NavKey, CallError> {
    match v.as_str() {
        Some("forward") => Ok(NavKey::Forward),
        Some("backward") => Ok(NavKey::Backward),
        Some("strafe_left") => Ok(NavKey::StrafeLeft),
        Some("strafe_right") => Ok(NavKey::StrafeRight),
        Some("turn_left") => Ok(NavKey::TurnLeft),
        Some("turn_right") => Ok(NavKey::TurnRight),
        _ => Err(bad(
            "a motion is forward, backward, strafe_left, strafe_right, turn_left or turn_right",
        )),
    }
}

/// The controls a motion or a jump's direction names: one, by `one`, or two, a list of a forward or
/// backward control and a strafe, held together (a diagonal). The forward or backward one first.
fn paired_keys(
    v: &Value,
    one: impl Fn(&Value) -> Result<NavKey, CallError>,
    what: &str,
) -> Result<(NavKey, Option<NavKey>), CallError> {
    let Some(list) = v.as_list() else {
        return Ok((one(v)?, None));
    };
    let along = |k: NavKey| matches!(k, NavKey::Forward | NavKey::Backward);
    let side = |k: NavKey| matches!(k, NavKey::StrafeLeft | NavKey::StrafeRight);
    match list {
        [k] => Ok((one(k)?, None)),
        [a, b] => match (one(a)?, one(b)?) {
            (a, b) if along(a) && side(b) => Ok((a, Some(b))),
            (a, b) if side(a) && along(b) => Ok((b, Some(a))),
            _ => Err(bad(format!(
                "{what} names two controls only as forward or backward and a strafe"
            ))),
        },
        _ => Err(bad(format!("{what} names one control, or two"))),
    }
}

/// A flag that may be left out (false).
fn flag(v: &Value, what: &str) -> Result<bool, CallError> {
    match v {
        Value::Nil => Ok(false),
        v => v
            .as_bool()
            .ok_or_else(|| bad(format!("{what} is true or false"))),
    }
}

/// Argument `i` as a whole number from 0 to `u32::MAX`.
fn arg_u32(args: &[Value], i: usize, what: &str) -> Result<u32, CallError> {
    args.get(i)
        .and_then(Value::as_i64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| bad(format!("{what} is a whole number of 0 or more")))
}

fn arg_id(args: &[Value], i: usize) -> Result<ObjectId, CallError> {
    args.get(i)
        .and_then(Value::as_i64)
        .and_then(|v| u32::try_from(v).ok())
        .map(ObjectId)
        .ok_or_else(|| bad("an object id must be a whole number"))
}

impl Call<'_, '_> {
    pub(crate) fn frame(&self, op: &str) -> Result<&HookFrame<'_>, CallError> {
        self.frame.ok_or_else(|| {
            CallError::Failed(format!(
                "{op} is not available while the plugin loads outside the game"
            ))
        })
    }

    /// `text` as the client narrows it before it sends it.
    fn submitted(&self, text: &str) -> Result<String, CallError> {
        let default = dereth_client_model::HostText::default();
        let conversion = self
            .frame
            .map_or(&*default, |f| &*f.world.chat.text_conversion);
        dereth_client_runtime::frame_hook::submitted_line(conversion, text)
            .ok_or_else(|| bad("the line has characters the client cannot send"))
    }

    /// Say `said` within the plugin's chat allowance: three lines in any three seconds, a line
    /// counting until three seconds after it.
    fn say(&mut self, said: Said) -> Result<Value, CallError> {
        let now = self.now();
        let sends = &mut self.slot.chat_sends;
        while sends.front().is_some_and(|t| now - t >= 3.0) {
            sends.pop_front();
        }
        if sends.len() >= 3 {
            return Err(CallError::Failed(
                "a plugin may send three chat lines in any three seconds".into(),
            ));
        }
        sends.push_back(now);
        // A line right after a move's arrival may be a recall's command: said standing.
        self.shared.nav.act_instead(self.slot.manifest.id.as_str());
        self.shared.chat_out.push(said);
        Ok(Value::Nil)
    }

    pub(crate) fn now(&self) -> f64 {
        self.frame.map_or(0.0, |f| f.local_time)
    }

    fn player_get(&self, key: &str) -> Result<Value, CallError> {
        let f = self.frame("game.player")?;
        let view = f.view;
        let Some(id) = view.player() else {
            return Ok(Value::Nil);
        };
        let vital = |v: Vital| {
            view.vital(id, v).map_or(Value::Nil, |(cur, max)| {
                Value::map().with("current", cur).with("max", max)
            })
        };
        Ok(match key {
            "id" => Value::from(id.0),
            "name" => Value::from(view.character_name().map(str::to_owned)),
            "level" => f
                .world
                .player_qualities()
                .map_or(Value::Nil, |q| Value::from(q.inq_int(25))),
            "health" => vital(Vital::Health),
            "stamina" => vital(Vital::Stamina),
            "mana" => vital(Vital::Mana),
            "xp" => {
                crate::observe::experience(f.world).map_or(Value::Nil, |(total, unassigned)| {
                    Value::map()
                        .with("total", total)
                        .with("unassigned", unassigned)
                        .with(
                            "to_level",
                            view.experience_header()
                                .map(|h| i64::try_from(h.to_level).unwrap_or(i64::MAX)),
                        )
                })
            }
            "luminance" => {
                let (earned, max) = view.luminance();
                Value::map().with("earned", earned).with("max", max)
            }
            "burden" => Value::from(view.load()),
            "coords" => view
                .player_coords()
                .map_or(Value::Nil, |(x, y)| Value::map().with("x", x).with("y", y)),
            "heading" => f
                .places
                .player()
                .map_or(Value::from(view.player_heading()), |p| {
                    Value::from((crate::places::heading(&p) * 10.0).round() / 10.0)
                }),
            "position" => f
                .places
                .player()
                .map_or(Value::Nil, |p| crate::places::to_value(&p)),
            "autorun" => Value::from(f.places.autorun()),
            "outside" => Value::from(view.player_outside()),
            "combat_mode" => Value::from(view.combat_mode()),
            "vitae" => Value::from(view.vitae()),
            "skills" => Value::List(
                view.skills()
                    .iter()
                    .map(|s| {
                        Value::map()
                            .with("id", s.id)
                            .with("name", s.name.as_str())
                            .with(
                                "training",
                                match s.sac {
                                    2 => "trained",
                                    3 => "specialized",
                                    _ => "untrained",
                                },
                            )
                            .with("base", s.level)
                            .with("current", current_skill(view, s))
                    })
                    .collect(),
            ),
            "enchantments" => Value::List(
                view.active_effects()
                    .into_iter()
                    .map(|e| {
                        Value::map()
                            .with("spell", e.spell)
                            .with("caster", e.caster.map(|id| id.0))
                            .with("name", e.name.as_str())
                            .with("beneficial", e.beneficial)
                            .with("remaining", (!e.permanent).then_some(e.remaining))
                            .with("category", view.spell_category(e.spell))
                    })
                    .collect(),
            ),
            other => crate::character::field(f, other).unwrap_or_default(),
        })
    }

    fn object_get(&self, id: ObjectId, key: &str) -> Result<Value, CallError> {
        let f = self.frame("an object handle")?;
        let Some(w) = f.world.weenie(id) else {
            return Ok(Value::Nil);
        };
        let d = &w.pwd;
        Ok(match key {
            "id" => Value::from(id.0),
            "name" => Value::from(d.name.as_str()),
            "icon" => Value::from(d.icon_id),
            "type" => Value::from(d.obj_type),
            "wcid" => Value::from(d.wcid),
            "container" => Value::from(crate::reads::holder(d.container_id).map(|c| c.0)),
            "wielder" => Value::from(crate::reads::holder(d.wielder_id).map(|c| c.0)),
            "stack" => Value::from(d.stack_size.map(u32::from)),
            "value" => Value::from(d.value),
            "burden" => Value::from(d.burden.map(u32::from)),
            "selected" => Value::from(w.selected),
            "position" => f
                .places
                .object(id)
                .map_or(Value::Nil, |p| crate::places::to_value(&p)),
            "class" => Value::from(crate::reads::class_of(w).1),
            "class_id" => Value::from(crate::reads::class_of(w).0),
            "uses" => Value::from(d.structure.map(u32::from)),
            "max_uses" => Value::from(d.max_structure.map(u32::from)),
            // A zero timer can still be held until the server clears the
            // group, just as on the inventory icon.
            "cooldown" => Value::from(
                d.cooldown_id
                    .filter(|&id| (1..0x8000).contains(&id))
                    .and_then(|id| f.view.cooldown_held(id, f.view.now()))
                    .map(|seconds| seconds.max(0.0)),
            ),
            "max_stack" => Value::from(d.max_stack_size.map(u32::from)),
            "slot" => Value::from(crate::reads::slot(d.location)),
            "material" => Value::from(d.material_type),
            "workmanship" => Value::from(d.workmanship.map(f64::from)),
            "plural" => Value::from(d.plural_name.clone()),
            "monarch" => Value::from(d.monarch.map(|c| c.0)),
            "spells" => Value::List(
                crate::reads::spells(f.world, id)
                    .into_iter()
                    .map(Value::from)
                    .collect(),
            ),
            "armor_levels" => f
                .world
                .appraisal
                .get(id)
                .filter(|p| p.success_flag != 0)
                .and_then(|p| p.base_armor)
                .map_or(Value::Nil, |levels| {
                    Value::List(
                        levels
                            .into_iter()
                            .map(|level| Value::from(level.cast_signed()))
                            .collect(),
                    )
                }),
            "appraised" => Value::from(f.world.appraisal.get(id).is_some()),
            "appraised_at" => Value::from(
                self.shared
                    .appraised_at
                    .get(&id.0)
                    .map(|(_, t)| *t - self.slot.loaded_at),
            ),
            "open" => Value::from(crate::reads::open(f, id)),
            _ => Value::Nil,
        })
    }

    fn world_find(&self, filter: &Value) -> Result<Value, CallError> {
        let f = self.frame("game.world:find")?;
        let name = filter.get("name").as_str();
        let contains = filter.get("name_contains").as_str().map(str::to_lowercase);
        let container = filter.get("container").as_i64();
        let kind = filter.get("type").as_i64();
        let wcid = filter.get("wcid").as_i64();
        let wielder = filter.get("wielder").as_i64();
        let class = filter.get("class");
        let conditions = crate::reads::Condition::list(filter.get("where")).map_err(bad)?;
        let limit = match filter.get("limit") {
            Value::Nil => None,
            v => Some(
                v.as_i64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| bad("limit is a whole number"))?,
            ),
        };
        let nearest_first = match filter.get("sort") {
            Value::Nil => false,
            v if v.as_str() == Some("distance") => true,
            _ => {
                return Err(bad(
                    "sort is \"distance\" (nearest first), or absent (id order)",
                ))
            }
        };
        let within = match filter.get("within") {
            Value::Nil => None,
            v => Some(
                v.as_f64()
                    .filter(|d| d.is_finite() && *d >= 0.0)
                    .ok_or_else(|| bad("within is a number of metres"))?,
            ),
        };
        let monster = filter.get("monster").as_bool();
        let inventory = match filter.get("inventory") {
            Value::Nil => None,
            flag => Some(
                flag.as_bool()
                    .ok_or_else(|| bad("inventory must be true or false"))?,
            ),
        };
        for k in filter.as_map().into_iter().flatten().map(|(k, _)| k) {
            if ![
                "name",
                "name_contains",
                "container",
                "type",
                "within",
                "monster",
                "wcid",
                "wielder",
                "inventory",
                "class",
                "where",
                "limit",
                "sort",
            ]
            .contains(&k.as_str())
            {
                return Err(bad(format!("game.world:find has no filter {k:?}")));
            }
        }
        let me = f.places.player();
        let player = f.world.player;
        // A world that asks for parity: only what the radar shows, and what the player holds.
        let held = if inventory.is_some() || self.config.policy.read_parity {
            crate::observe::held_items(f)
        } else {
            Default::default()
        };
        let parity: Option<std::collections::BTreeSet<ObjectId>> =
            self.config.policy.read_parity.then(|| {
                f.view
                    .radar_objects()
                    .iter()
                    .map(|r| r.id)
                    .chain(held.keys().copied().map(ObjectId))
                    .collect()
            });
        let hidden = f.world.hidden_by_choice();
        let ids = f
            .world
            .tables
            .weenies
            .iter()
            .filter(|(id, _)| inventory.is_none_or(|wanted| held.contains_key(&id.0) == wanted))
            .filter(|(_, w)| {
                let d = &w.pwd;
                name.is_none_or(|n| d.name == n)
                    && contains
                        .as_deref()
                        .is_none_or(|c| d.name.to_lowercase().contains(c))
                    && container.is_none_or(|c| {
                        crate::reads::holder(d.container_id).map(|x| i64::from(x.0)) == Some(c)
                    })
                    && kind.is_none_or(|t| i64::from(d.obj_type) == t)
                    && wcid.is_none_or(|c| i64::from(d.wcid) == c)
                    && wielder.is_none_or(|c| {
                        crate::reads::holder(d.wielder_id).map(|x| i64::from(x.0)) == Some(c)
                    })
                    && match class {
                        Value::Nil => true,
                        Value::Str(s) => crate::reads::class_of(w).1.eq_ignore_ascii_case(s),
                        c => c.as_i64() == Some(i64::from(crate::reads::class_of(w).0)),
                    }
                    && monster.is_none_or(|m| {
                        // A creature the character can attack that is not a player: not the
                        // town's people.
                        use dereth_rules::weenie::bitfield;
                        let is = d.obj_type & dereth_rules::weenie::item_type::CREATURE != 0
                            && d.bitfield & bitfield::PLAYER == 0
                            && d.bitfield & bitfield::ATTACKABLE != 0;
                        is == m
                    })
            })
            .filter(|(k, _)| Some(*k) != player || monster.is_none())
            // What is out of the world, or what the player chose not to see, is not drawn, and is
            // not found until it stands in it, or is shown, again.
            .filter(|(k, _)| !f.places.out_of_world(*k) && !hidden.contains(*k))
            .filter(|(k, _)| parity.as_ref().is_none_or(|p| p.contains(k)))
            .map(|(k, _)| k);
        Ok(found_objects(
            ids,
            within,
            nearest_first,
            limit,
            |id| {
                me.zip(f.places.object(id))
                    .map(|(a, b)| crate::places::distance(&a, &b))
            },
            |id| conditions.iter().all(|c| c.holds(f.world, id)),
        ))
    }

    fn store_scope(&self, args: &[Value]) -> Result<String, CallError> {
        let keys = self.shared.scope_keys();
        let find = |prefix: &str| keys.iter().find(|k| k.starts_with(prefix)).cloned();
        match arg_str(args, 0, "the store scope")? {
            "global" => Ok("global".to_owned()),
            "world" => find("world:").ok_or_else(|| {
                CallError::Failed("store.world is available once a character is logged in".into())
            }),
            "character" => find("character:").ok_or_else(|| {
                CallError::Failed(
                    "store.character is available once a character is logged in".into(),
                )
            }),
            other => Err(bad(format!(
                "store.{other} is not in this version of the API"
            ))),
        }
    }

    /// Whether the world stops automation now because the character is a player killer (its
    /// policy's `pk_automation = false`).
    fn pk_blocked(&self) -> bool {
        !self.config.policy.pk_automation
            && self
                .frame
                .is_some_and(|f| f.view.pk_status() != dereth_client_contract::view::PkStatus::Npk)
    }

    /// Whether an action in `domain` may run now: `Ok(None)` to go ahead, or `Ok(Some(id))` when
    /// the world forbids it (the id of its promise, settled failed at the next frame).
    fn gate(&mut self, name: &'static str, domain: AutoDomain) -> Result<Option<i64>, CallError> {
        let interactive = self.slot.activation_until >= self.now();
        if self.config.policy.allows(domain, interactive) && (interactive || !self.pk_blocked()) {
            Ok(None)
        } else {
            let me = self.slot.manifest.id.to_string();
            Ok(Some(self.shared.actions.refuse(
                &me,
                name,
                "denied_by_world",
            )))
        }
    }

    /// A movement no gesture asked for, just after the player moved the character themselves:
    /// refused (`player_moving`), since the player's own movement comes first.
    fn yield_to_player(&mut self, name: &'static str) -> Option<i64> {
        let now = self.now();
        let interactive = self.slot.activation_until >= now;
        (!interactive && self.shared.nav.player_recently_moved(now)).then(|| {
            let me = self.slot.manifest.id.to_string();
            self.shared.actions.refuse(&me, name, "player_moving")
        })
    }

    pub(crate) fn capability(&self, op: &str, cap: HostCapability) -> Result<(), CallError> {
        if self.config.capabilities.contains(&cap) {
            Ok(())
        } else {
            Err(CallError::Failed(format!("this host has no {cap} ({op})")))
        }
    }

    /// A movement of the player's character (see [`crate::nav`]): answers its promise's id.
    fn nav(&mut self, name: &str, args: &Value) -> Result<Value, CallError> {
        if name == "nav.path" {
            return self.path(args);
        }
        if name == "nav.where" {
            return self.where_place(args);
        }
        if name == "nav.rooms" {
            return self.rooms_of(args);
        }
        self.capability(name, HostCapability::NavMoveto)?;
        let range = |d: f64| -> Result<f64, CallError> {
            match args.get("range") {
                Value::Nil => Ok(d),
                v => v
                    .as_f64()
                    .filter(|r| r.is_finite() && *r >= 0.0)
                    .ok_or_else(|| bad("a range is a number of metres")),
            }
        };
        let goal = match name {
            "nav.stop" => {
                let me = self.slot.manifest.id.to_string();
                // Given a movement, only that one is stopped.
                let only = args.get("id").as_i64();
                if only.is_some_and(|id| !self.shared.nav.is_running(&me, id)) {
                    return Ok(Value::Nil);
                }
                if let Some(s) = self.shared.nav.stop(&me) {
                    self.shared.actions.settle_later(s);
                }
                return Ok(Value::Nil);
            }
            "nav.release" => {
                // Letting go is always allowed: it touches only the motion this plugin holds.
                let me = self.slot.manifest.id.to_string();
                let key = motion_key(args.get("kind"))?;
                if let Some(s) = self.shared.nav.release(&me, key, self.now()) {
                    self.shared.actions.settle_later(s);
                }
                return Ok(Value::Nil);
            }
            "nav.autorun" => {
                let on = args
                    .get("on")
                    .as_bool()
                    .ok_or_else(|| bad("nav.autorun takes true or false"))?;
                // Letting go of the run lock is always allowed (it touches only the lock this
                // plugin set); setting it is an action like any other.
                if on {
                    if let Some(refused) = self.gate("nav.autorun", AutoDomain::Nav)? {
                        return Ok(Value::Int(refused));
                    }
                    if let Some(refused) = self.yield_to_player("nav.autorun") {
                        return Ok(Value::Int(refused));
                    }
                }
                let me = self.slot.manifest.id.to_string();
                self.shared.nav.ask_run(&me, on);
                let id = self.shared.actions.allocate();
                self.shared.actions.settle_later(crate::actions::Settled {
                    plugin: me,
                    id,
                    action: "nav.autorun",
                    result: Ok(Value::Bool(on)),
                });
                return Ok(Value::Int(id));
            }
            "nav.path_to" | "nav.plan" => return self.journey(name, args),
            "nav.move_to" => {
                let target = match (args.get("object"), args.get("position")) {
                    (o, Value::Nil) if !o.is_nil() => {
                        crate::overlay::Anchor::Object(arg_id(std::slice::from_ref(o), 0)?)
                    }
                    (Value::Nil, p) if !p.is_nil() => {
                        crate::overlay::Anchor::Place(crate::places::from_value(p)?)
                    }
                    _ => return Err(bad("nav.move_to goes to an object or a position")),
                };
                crate::nav::Goal::MoveTo {
                    target,
                    range: range(2.0)?,
                }
            }
            "nav.move_along" => {
                // The host's own steering runs it, which is there where its journeys are.
                self.capability(name, HostCapability::NavJourney)?;
                let points = crate::places::Points::of(args.get("points"), false)
                    .transpose()?
                    .filter(|p| (1..=crate::nav::PATH_POINTS).contains(&p.len()))
                    .ok_or_else(|| {
                        bad(format!(
                            "nav.move_along goes through a list of 1 to {} places",
                            crate::nav::PATH_POINTS
                        ))
                    })?;
                crate::nav::Goal::MoveAlong {
                    points: points.places()?,
                    range: range(2.0)?,
                }
            }
            "nav.follow" => crate::nav::Goal::Follow {
                object: arg_id(std::slice::from_ref(args.get("object")), 0)?,
                range: range(3.0)?,
            },
            "nav.face" => crate::nav::Goal::Face {
                heading: args
                    .get("heading")
                    .as_f64()
                    .filter(|h| h.is_finite())
                    .ok_or_else(|| bad("nav.face takes a heading in degrees"))?
                    .rem_euclid(360.0),
                at_once: flag(args.get("at_once"), "nav.face's at_once")?,
            },
            "nav.jump" => crate::nav::Goal::Jump {
                heading: match args.get("heading") {
                    Value::Nil => None,
                    v => Some(
                        v.as_f64()
                            .filter(|h| h.is_finite())
                            .ok_or_else(|| bad("a jump's heading is in degrees"))?
                            .rem_euclid(360.0),
                    ),
                },
                hold: millis(
                    args.get("ms"),
                    0.0,
                    crate::nav::JUMP_MAX_SECS,
                    "a jump's ms",
                )?,
                walk: flag(args.get("walk"), "a jump's walk")?,
                direction: match args.get("direction") {
                    Value::Nil => None,
                    v => Some(paired_keys(
                        v,
                        |v| {
                            match v.as_str() {
                            Some("forward") => Ok(NavKey::Forward),
                            Some("backward") => Ok(NavKey::Backward),
                            Some("strafe_left") => Ok(NavKey::StrafeLeft),
                            Some("strafe_right") => Ok(NavKey::StrafeRight),
                            _ => Err(bad(
                                "a jump's direction is forward, backward, strafe_left or strafe_right",
                            )),
                        }
                        },
                        "a jump's direction",
                    )?),
                },
            },
            "nav.sit" => {
                self.capability(name, HostCapability::NavSit)?;
                crate::nav::Goal::Sit
            }
            "nav.motion" => {
                let (key, also) = paired_keys(args.get("kind"), motion_key, "a motion")?;
                crate::nav::Goal::Motion {
                    key,
                    also,
                    // Left out, it is held until the plugin lets it go.
                    secs: match args.get("ms") {
                        Value::Nil => None,
                        ms => Some(millis(
                            ms,
                            0.05,
                            crate::nav::MOTION_MAX_SECS,
                            "a motion's ms",
                        )?),
                    },
                    walk: flag(args.get("walk"), "a motion's walk")?,
                }
            }
            other => return Err(CallError::Unknown(other.to_owned())),
        };
        let action = goal.action();
        if let Some(refused) = self.gate(action, AutoDomain::Nav)? {
            return Ok(Value::Int(refused));
        }
        if let Some(refused) = self.yield_to_player(action) {
            return Ok(Value::Int(refused));
        }
        let id = self.shared.actions.allocate();
        let me = self.slot.manifest.id.to_string();
        if let Some(s) = self.shared.nav.start(&me, id, goal, self.now()) {
            self.shared.actions.settle_later(s);
        }
        Ok(Value::Int(id))
    }

    /// Whether the world lets an action in `domain` run now: what a journey asks to know before
    /// it plans legs of that domain.
    fn may(&self, domain: AutoDomain) -> bool {
        let interactive = self.slot.activation_until >= self.now();
        self.config.policy.allows(domain, interactive) && (interactive || !self.pk_blocked())
    }

    /// Where a journey goes: an object, a place, a cell, or a place this world's store learned (a
    /// portal's destination by its name, or a recall's landing).
    fn travel_target(&self, args: &Value) -> Result<TravelTarget, CallError> {
        let store = self.frame.and_then(|f| f.travel_store);
        if !args.get("object").is_nil() {
            return Ok(TravelTarget::Object(arg_id(
                std::slice::from_ref(args.get("object")),
                0,
            )?));
        }
        if !args.get("position").is_nil() {
            let at = crate::places::from_value(args.get("position"))?;
            // Someone a place names (a shopkeeper behind a counter): as near as a walk gets,
            // within `near` meters.
            return match args.get("near") {
                v if v.is_nil() => Ok(TravelTarget::Place(at)),
                v => v
                    .as_f64()
                    .filter(|n| *n > 0.0 && *n <= MAX_NEAR)
                    .map(|n| {
                        #[allow(clippy::cast_possible_truncation)] // LINT-OK: metres up to 50
                        TravelTarget::Near(at, n as f32)
                    })
                    .ok_or_else(|| {
                        bad(format!(
                            "a journey's near is metres, more than 0 and at most {MAX_NEAR}"
                        ))
                    }),
            };
        }
        if let Some(cell) = args.get("cell").as_i64() {
            return u32::try_from(cell)
                .map(|c| TravelTarget::Cell(dereth_primitives::CellId(c)))
                .map_err(|_| bad("a cell is a cell id"));
        }
        if let Some(name) = args.get("portal").as_str() {
            let store = store.ok_or_else(|| bad("no world's portals are known yet"))?;
            return store
                .portals()
                .iter()
                .filter(|e| e.name.eq_ignore_ascii_case(name) && e.retired.is_none())
                // Of the portals of that name, the most trusted that knows where it sends.
                .filter_map(|e| e.to.map(|to| (e.source, e.verified, to)))
                .max_by_key(|(source, verified, _)| (*source, *verified))
                .map(|(_, _, to)| to)
                .map(TravelTarget::Place)
                .ok_or_else(|| bad(format!("no portal {name:?} with a known destination")));
        }
        if !args.get("recall").is_nil() {
            let store = store.ok_or_else(|| bad("no world's recalls are known yet"))?;
            let recall = recall_of(args.get("recall"))?;
            let character = self.character_name();
            return store
                .recall_destination(&character, recall)
                .map(TravelTarget::Place)
                .ok_or_else(|| bad(format!("{} has not been used yet", recall.word())));
        }
        Err(bad(
            "a journey goes to an object, a position, a cell, a portal's destination or a recall's",
        ))
    }

    /// The character's name, as its weenie names it (the store keys recalls by it).
    fn character_name(&self) -> String {
        self.frame
            .and_then(|f| f.world.player.and_then(|p| f.world.weenie(p)))
            .map(|w| w.pwd.name.clone())
            .unwrap_or_default()
    }

    /// The walking route to a target, planned by the client and not walked (`nav.path`): from
    /// `from` (an object or a place; the character when absent), ending within `near` metres of
    /// the target when given. Answers the promise's id. Planning moves nothing, so it needs no
    /// domain.
    fn path(&mut self, args: &Value) -> Result<Value, CallError> {
        self.capability("nav.path", HostCapability::NavPath)?;
        let target = self.travel_target(args.get("target"))?;
        let from = match args.get("from") {
            Value::Nil => None,
            v => Some(match v.as_i64().or_else(|| v.get("id").as_i64()) {
                Some(id) => {
                    let id =
                        u32::try_from(id).map_err(|_| bad("an object id is a whole number"))?;
                    self.frame("nav.path")?
                        .places
                        .object(ObjectId(id))
                        .ok_or_else(|| CallError::Failed("nav.path's from has no place".into()))?
                }
                None => crate::places::from_value(v)?,
            }),
        };
        let near = match args.get("near") {
            Value::Nil => None,
            n => {
                let n = n
                    .as_f64()
                    .filter(|n| *n > 0.0 && *n <= MAX_NEAR)
                    .ok_or_else(|| {
                        bad(format!(
                            "nav.path's near is metres, more than 0 and at most {MAX_NEAR}"
                        ))
                    })?;
                #[allow(clippy::cast_possible_truncation)] // LINT-OK: metres up to 50
                Some(n as f32)
            }
        };
        let me = self.slot.manifest.id.to_string();
        let id = self.shared.actions.allocate();
        self.shared.nav.route(&me, id, target, from, near);
        Ok(Value::Int(id))
    }

    /// What ground a place is on, and the stretch of it a walk joins (`nav.where`): answers the
    /// promise's id. It moves nothing, so it needs no domain.
    fn where_place(&mut self, args: &Value) -> Result<Value, CallError> {
        self.capability("nav.where", HostCapability::NavPath)?;
        let at = self.asked_place(args, "nav.where")?;
        let me = self.slot.manifest.id.to_string();
        let id = self.shared.actions.allocate();
        self.shared.nav.where_place(&me, id, at);
        Ok(Value::Int(id))
    }

    /// The rooms of the dungeon or building a place is in, and the ways between them
    /// (`nav.rooms`): answers the promise's id. One at a time for each plugin.
    fn rooms_of(&mut self, args: &Value) -> Result<Value, CallError> {
        self.capability("nav.rooms", HostCapability::NavPath)?;
        let at = self.asked_place(args, "nav.rooms")?;
        let me = self.slot.manifest.id.to_string();
        if self.shared.nav.rooms_waiting(&me) {
            return Err(CallError::Failed(
                "nav.rooms answers one at a time: the last one is not answered yet".into(),
            ));
        }
        let id = self.shared.actions.allocate();
        self.shared.nav.rooms_of(&me, id, at);
        Ok(Value::Int(id))
    }

    /// The object or place a query asks about (`args.place`).
    fn asked_place(&self, args: &Value, what: &str) -> Result<Position, CallError> {
        let place = args.get("place");
        let at = match place.as_i64().or_else(|| place.get("id").as_i64()) {
            Some(id) => {
                let id = u32::try_from(id).map_err(|_| bad("an object id is a whole number"))?;
                self.frame(what)?
                    .places
                    .object(ObjectId(id))
                    .ok_or_else(|| CallError::Failed(format!("{what}'s object has no place")))?
            }
            None if place.is_nil() => {
                return Err(bad(format!("{what} asks about an object or a place")));
            }
            None => crate::places::from_value(place)?,
        };
        Ok(at)
    }

    /// What a list of places is to keep, from its call's first argument: nil (a page of all of
    /// it), or a table of `name`, `kind`, `landblock`, `near`, `within` and `limit`.
    /// Measured from the character when `within` or `limit` is given without `near`, or when the
    /// ask narrows nothing.
    fn list_filter(&self, args: &[Value]) -> Result<ListFilter, CallError> {
        let character = || self.frame.and_then(|f| f.places.player());
        let Some(v) = args.first().filter(|v| !v.is_nil()) else {
            return Ok(ListFilter {
                near: character(),
                ..ListFilter::default()
            });
        };
        // An empty name keeps every entry: it narrows nothing.
        let name = v
            .get("name")
            .as_str()
            .filter(|n| !n.is_empty())
            .map(str::to_lowercase);
        let kinds = match v.get("kind") {
            k if k.is_nil() => None,
            k => match (k.as_str(), k.as_list()) {
                (Some(one), _) => Some(vec![one.to_owned()]),
                (None, Some(list)) => Some(
                    list.iter()
                        .filter_map(|k| k.as_str().map(str::to_owned))
                        .collect(),
                ),
                _ => return Err(bad("kind is a word or a list of words")),
            },
        };
        #[allow(clippy::cast_possible_truncation)]
        let within = v.get("within").as_f64().map(|w| w as f32);
        let limit = match v.get("limit").as_i64() {
            Some(n) => Some(usize::try_from(n).map_err(|_| bad("limit is a count"))?),
            None => None,
        };
        let landblock = match v.get("landblock").as_i64() {
            Some(n) => Some(u16::try_from(n).map_err(|_| bad("a landblock is 0 to 0xFFFF"))?),
            None => None,
        };
        let narrows = name.is_some() || kinds.is_some() || landblock.is_some() || within.is_some();
        let near = match v.get("near") {
            n if n.is_nil() => (within.is_some() || limit.is_some() || !narrows)
                .then(character)
                .flatten(),
            n => Some(crate::places::from_value(n)?),
        };
        Ok(ListFilter {
            name,
            kinds,
            near,
            within,
            limit,
            landblock,
            from: 0,
        })
    }

    /// A list of places' filter with the page it asks for: its `from`, counted from 1 as
    /// `magic.known`'s pages are (0 is the first too).
    fn list_page(&self, args: &[Value]) -> Result<ListFilter, CallError> {
        let mut filter = self.list_filter(args)?;
        filter.from = match args.first().map_or(&Value::Nil, |v| v.get("from")) {
            f if f.is_nil() => 0,
            f => f
                .as_i64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| bad("from is a whole number, counted from 1"))?
                .saturating_sub(1),
        };
        Ok(filter)
    }

    /// A journey (`nav.path_to`) or its plan (`nav.plan`): answers the promise's id.
    fn journey(&mut self, name: &str, args: &Value) -> Result<Value, CallError> {
        self.capability(name, HostCapability::NavJourney)?;
        let target = self.travel_target(args.get("target"))?;
        let (allow, show) = journey_allow(args.get("opts"), self.may(AutoDomain::Buff))?;
        let me = self.slot.manifest.id.to_string();
        if name == "nav.plan" {
            let id = self.shared.actions.allocate();
            self.shared.nav.plan(&me, id, target, allow);
            return Ok(Value::Int(id));
        }
        if let Some(refused) = self.gate("nav.path_to", AutoDomain::Nav)? {
            return Ok(Value::Int(refused));
        }
        if let Some(refused) = self.yield_to_player("nav.path_to") {
            return Ok(Value::Int(refused));
        }
        let id = self.shared.actions.allocate();
        for s in self.shared.nav.start_journey(&me, id, target, allow, show) {
            self.shared.actions.settle_later(s);
        }
        Ok(Value::Int(id))
    }

    /// Stop attacking: the attack being charged, sent or repeated is cancelled at once, not
    /// behind the queue, and this plugin's attacks in the queue or in flight fail as `stopped`.
    /// Answers its promise's id, settled at the next frame.
    ///
    /// Stopping its own attack is always allowed, with no gesture, permission or leave of the
    /// world: a plugin never leaves the character fighting. Cancelling an attack it did not start
    /// (the player's) is an action in combat like any other.
    fn combat_stop(&mut self) -> Result<Value, CallError> {
        self.frame("combat.stop")?;
        let me = self.slot.manifest.id.to_string();
        let stopped = self.shared.actions.stop_attacks(&me);
        let own = !stopped.is_empty() || self.shared.actions.is_last_attacker(&me);
        if !own {
            if let Some(refused) = self.gate("combat.stop", AutoDomain::Combat)? {
                return Ok(Value::Int(refused));
            }
        }
        for s in stopped {
            self.shared.actions.settle_later(s);
        }
        self.shared.abort_attack = true;
        let id = self.shared.actions.allocate();
        self.shared.actions.settle_later(crate::actions::Settled {
            plugin: me,
            id,
            action: "combat.stop",
            result: Ok(Value::Nil),
        });
        Ok(Value::Int(id))
    }

    /// A pre-game operation (see [`crate::session`]): answers its promise's id.
    fn session_op(&mut self, name: &str, args: &Value) -> Result<Value, CallError> {
        self.capability(name, HostCapability::SessionPregame)?;
        self.frame(name)?;
        let Some(frame) = self.frame else {
            return Ok(Value::Nil);
        };
        let interactive = self.slot.activation_until >= frame.local_time;
        let me = self.slot.manifest.id.to_string();
        let notice = match args.get("notice") {
            Value::Nil => None,
            v => Some(v.as_str().ok_or_else(|| bad("notice is text"))?),
        };
        let action: &'static str = match name {
            "session.select_character" => "session.select_character",
            "session.logout" => "session.logout",
            "session.quit" => "session.quit",
            other => return Err(CallError::Unknown(other.to_owned())),
        };
        if !self.config.policy.allows_session(interactive) {
            return Ok(Value::Int(self.shared.actions.refuse(
                &me,
                action,
                "denied_by_world",
            )));
        }
        let id = self.shared.actions.allocate();
        if let Some(s) = self.shared.session.request(&me, id, name, args, frame)? {
            self.shared.actions.settle_later(s);
        }
        // A host with no character screen of its own logs out without it.
        if let Some(text) = notice.filter(|_| {
            action == "session.logout"
                && self
                    .config
                    .capabilities
                    .contains(&HostCapability::SessionNotice)
        }) {
            let plugin = crate::told_name(&self.slot.manifest);
            self.shared.session.set_notice(plugin, text);
        }
        Ok(Value::Int(id))
    }

    /// A message to this plugin's copies in the other clients (see [`crate::peers`]).
    fn peers_send(&mut self, args: &[Value]) -> Result<Value, CallError> {
        self.capability("peers.send", HostCapability::PeersLocal)?;
        if self.config.policy.peers_local == Some(0) {
            return Err(CallError::Failed(
                "this world allows no coordination between clients".into(),
            ));
        }
        let channel = arg_str(args, 0, "the channel")?.to_owned();
        let data = args.get(1).cloned().unwrap_or_default().to_json();
        if data.len() > crate::peers::MAX_MESSAGE {
            return Err(CallError::Failed(format!(
                "a message is limited to {} bytes",
                crate::peers::MAX_MESSAGE
            )));
        }
        let now = self.now();
        let sends = &mut self.slot.peer_sends;
        while sends.front().is_some_and(|t| now - t >= 1.0) {
            sends.pop_front();
        }
        if sends.len() >= crate::peers::SENDS_PER_SECOND {
            return Err(CallError::Failed(format!(
                "a plugin may send at most {} messages a second",
                crate::peers::SENDS_PER_SECOND
            )));
        }
        sends.push_back(now);
        self.shared.peers_out.push(crate::peers::PeerMessage {
            from: self.shared.character.clone().unwrap_or_default(),
            plugin: self.slot.manifest.id.to_string(),
            channel,
            data,
        });
        Ok(Value::Nil)
    }

    /// A file the player picks (see [`crate::import`]): answers its promise's id.
    fn files_import(&mut self, args: &Value) -> Result<Value, CallError> {
        let extensions = match args.get("extensions") {
            Value::Nil => Vec::new(),
            v => v
                .as_list()
                .ok_or_else(|| bad("extensions is a list of file extensions"))?
                .iter()
                .filter_map(Value::as_str)
                .map(|e| e.trim_start_matches('.').to_owned())
                .collect(),
        };
        let id = self.shared.actions.allocate();
        self.shared.import_requests.push(crate::import::Request {
            plugin: self.slot.manifest.id.to_string(),
            name: self.slot.manifest.name.clone(),
            id,
            prompt: args.get("prompt").as_str().unwrap_or("a file").to_owned(),
            extensions,
        });
        Ok(Value::Int(id))
    }

    /// `bindings.capture`, `bindings.bind` or `bindings.unbind`, after the player's gesture:
    /// answers its promise's id; the host's prompt, or the client, answers it.
    fn bindings_request(&mut self, name: &'static str, a: &Value) -> Result<Value, CallError> {
        use crate::bindings::Request;
        self.capability(name, HostCapability::Bindings)?;
        if self.slot.activation_until < self.now() {
            return Err(CallError::Failed(format!(
                "{name} can only follow the player's click or command"
            )));
        }
        let me = self.slot.manifest.id.to_string();
        match name {
            "bindings.capture" => {
                let asker = format!(
                    "{} {} ({me})",
                    crate::shown::bounded(&self.slot.manifest.name, crate::shown::NAME),
                    crate::shown::bounded(
                        &self.slot.manifest.version.to_string(),
                        crate::shown::NAME
                    ),
                );
                let id = self.shared.actions.allocate();
                self.shared.bindings.capture(id, &me, asker);
                Ok(Value::Int(id))
            }
            "bindings.bind" => {
                let token = a
                    .get("token")
                    .as_i64()
                    .and_then(|t| u64::try_from(t).ok())
                    .ok_or_else(|| bad("bindings.bind takes a token from bindings.capture"))?;
                if !self.shared.bindings.holds(&me, token) {
                    return Err(CallError::Failed(
                        "that token is no key the player gave this plugin".to_owned(),
                    ));
                }
                let target = self
                    .shared
                    .bindings
                    .target(&me, a.get("target"), true)
                    .map_err(bad)?
                    .ok_or_else(|| bad("bindings.bind names what the key is given to"))?;
                let id = self.shared.actions.allocate();
                self.shared
                    .bindings
                    .request(&me, name, Request::Bind { id, target, token });
                Ok(Value::Int(id))
            }
            _ => {
                let key = a
                    .get("key")
                    .as_str()
                    .ok_or_else(|| bad("bindings.unbind names the key, as bindings.of gives it"))?
                    .to_owned();
                let target = self
                    .shared
                    .bindings
                    .target(&me, a.get("target"), false)
                    .map_err(bad)?
                    .ok_or_else(|| CallError::Failed("that command has no key".to_owned()))?;
                let id = self.shared.actions.allocate();
                self.shared
                    .bindings
                    .request(&me, name, Request::Unbind { id, target, key });
                Ok(Value::Int(id))
            }
        }
    }

    /// A call to another plugin's service (see [`crate::services`]): answers its promise's id.
    fn services_call(&mut self, args: &Value) -> Result<Value, CallError> {
        let plugin = args
            .get("plugin")
            .as_str()
            .ok_or_else(|| bad("services.call names the plugin"))?
            .to_owned();
        let service = args
            .get("service")
            .as_str()
            .ok_or_else(|| bad("services.call names the service"))?
            .to_owned();
        let payload = args.get("args").clone();
        if payload.to_json().len() > crate::services::MAX_PAYLOAD {
            return Err(CallError::Failed(format!(
                "a call's arguments are at most {} bytes",
                crate::services::MAX_PAYLOAD
            )));
        }
        let now = self.now();
        let calls = &mut self.slot.service_calls;
        while calls.front().is_some_and(|t| now - t >= 1.0) {
            calls.pop_front();
        }
        if calls.len() >= crate::services::CALLS_PER_SECOND {
            return Err(CallError::Failed(format!(
                "a plugin may call at most {} services a second",
                crate::services::CALLS_PER_SECOND
            )));
        }
        calls.push_back(now);
        let id = self.shared.actions.allocate();
        self.shared
            .service_calls
            .push(crate::services::ServiceCall {
                id,
                caller: self.slot.manifest.id.to_string(),
                provider: plugin,
                service,
                args: payload,
                gesture: self.slot.activation_until >= now,
            });
        Ok(Value::Int(id))
    }

    /// One of the status board's operations (see [`crate::status`]). Publishing needs no
    /// permission, as offering a service needs none; reading and subscribing are `plugins.call`'s,
    /// as calling a service is.
    fn status(&mut self, op: &str, args: &[Value]) -> Result<Value, CallError> {
        self.capability(op, HostCapability::Status)?;
        let me = self.slot.manifest.id.to_string();
        let refused = |r: crate::status::Refusal| CallError::Failed(r.text());
        let board = &mut self.shared.status;
        if op == "status.publish" {
            let key = arg_str(args, 0, "the key")?;
            let value = args.get(1).cloned().unwrap_or_default();
            board.publish(&me, key, value).map_err(refused)?;
            return Ok(Value::Nil);
        }
        if !self.slot.has(Permission::PluginsCall) {
            return Err(CallError::Failed(format!(
                "{op} needs the plugins.call permission"
            )));
        }
        let plugin = arg_str(args, 0, "the plugin's id")?;
        match op {
            "status.read" => {
                let key = arg_str(args, 1, "the key")?;
                Ok(board.read(plugin, key).cloned().unwrap_or_default())
            }
            "status.read_all" => Ok(board.read_all(plugin)),
            "status.subscribe" => {
                board.subscribe(&me, plugin).map_err(refused)?;
                Ok(Value::Nil)
            }
            "status.unsubscribe" => {
                board.unsubscribe(&me, plugin);
                Ok(Value::Nil)
            }
            _ => Err(CallError::Unknown(op.to_owned())),
        }
    }

    /// An HTTPS request (see [`crate::net`]): answers its promise's id. A request goes out only
    /// when the manifest names `net.http` and lists the request's domain; otherwise its promise
    /// fails, saying which is missing.
    fn net_fetch(&mut self, args: &Value) -> Result<Value, CallError> {
        self.capability("net.fetch", HostCapability::NetHttp)?;
        let (request, image) = crate::net::request_of(args)?;
        let (host, port) = crate::net::https_authority(&request.url)
            .ok_or_else(|| bad("net.fetch reaches https:// URLs only, to a host name"))?;
        let missing = if !self.slot.has(Permission::NetHttp) {
            Some("this plugin's manifest does not name net.http".to_owned())
        } else if !self.slot.manifest.admits(host, port) {
            Some(format!(
                "{host}:{port} is not among the domains this plugin's manifest lists"
            ))
        } else {
            None
        };
        if let Some(why) = missing {
            let me = self.slot.manifest.id.to_string();
            return Ok(Value::Int(self.shared.actions.refuse(
                &me,
                "net.fetch",
                &why,
            )));
        }
        if self.slot.net_in_flight >= crate::net::IN_FLIGHT {
            return Err(CallError::Failed(format!(
                "a plugin may have at most {} requests outstanding",
                crate::net::IN_FLIGHT
            )));
        }
        self.slot.net_in_flight += 1;
        let id = self.shared.actions.allocate();
        self.shared
            .net_pending
            .insert(id, (self.slot.manifest.id.to_string(), image));
        self.shared.net_out.push((id, request));
        Ok(Value::Int(id))
    }

    /// A marker (see [`crate::overlay`]): answers its id.
    fn overlay_add(&mut self, args: &[Value]) -> Result<Value, CallError> {
        let kind = crate::overlay::Kind::parse(arg_str(args, 0, "the marker kind")?)
            .ok_or_else(|| bad("a marker is world, radar, map, arrow, shape or nametags"))?;
        self.capability("markers", kind.capability())?;
        let m = crate::overlay::Marker::from_value(
            kind,
            args.get(1).unwrap_or(&Value::Nil),
            self.now(),
        )?;
        // One arrow and one nametags layer a plugin: a new one replaces the old.
        if matches!(
            kind,
            crate::overlay::Kind::Arrow | crate::overlay::Kind::Nametags
        ) {
            self.slot.markers.retain(|_, m| m.kind != kind);
        }
        if self.slot.markers.len() >= crate::overlay::MAX_MARKERS {
            return Err(CallError::Failed(format!(
                "a plugin may keep at most {} markers",
                crate::overlay::MAX_MARKERS
            )));
        }
        if let Some(style) = &m.style {
            let paths = self
                .slot
                .markers
                .values()
                .filter(|k| k.style.is_some())
                .count();
            if paths >= crate::overlay::MAX_PATHS {
                return Err(CallError::Failed(format!(
                    "a plugin may keep at most {} paths",
                    crate::overlay::MAX_PATHS
                )));
            }
            if let dereth_client_contract::overlay::PathLook::Image(name) = &style.look {
                if !self.slot.pictures.kept.contains_key(name) {
                    return Err(CallError::BadArgs(format!(
                        "the plugin has no picture {name:?} (a PNG of its package, at most {} pixels a side)",
                        crate::pictures::MAX_SIDE
                    )));
                }
            }
        }
        self.shared.next_marker += 1;
        let id = self.shared.next_marker;
        self.slot.markers.insert(id, m);
        Ok(Value::Int(id))
    }

    /// `quests.abandon`: refused at once, nothing sent, for a contract the character does not hold
    /// or on a world whose game has no contracts; otherwise an action like any other.
    fn abandon_contract(&mut self, args: &Value) -> Result<Value, CallError> {
        const NAME: &str = "quests.abandon";
        self.capability(NAME, HostCapability::Quests)?;
        let frame = self.frame(NAME)?;
        let id = args
            .get("id")
            .as_i64()
            .and_then(|i| u32::try_from(i).ok())
            .filter(|i| *i != 0)
            .ok_or_else(|| bad("quests.abandon takes a contract's number"))?;
        let interactive = self.slot.activation_until >= frame.local_time;
        if !interactive && crate::actions::gesture_only(NAME) {
            return Err(CallError::Failed(format!(
                "{NAME} can only follow the player's click or command"
            )));
        }
        let me = self.slot.manifest.id.to_string();
        let era = frame
            .view
            .era()
            .map(dereth_client_contract::EraView::features);
        if dereth_client_contract::era::EraSurface::Contracts.refused(era) {
            return Ok(Value::Int(self.shared.actions.refuse(
                &me,
                NAME,
                "unavailable (this world has no contracts)",
            )));
        }
        if !frame.world.contract_trackers().contains_key(&id) {
            return Ok(Value::Int(self.shared.actions.refuse(
                &me,
                NAME,
                "refused by the client",
            )));
        }
        self.act(NAME, args)
    }

    /// `quests.refresh_flags`: ask the server for the character's quest flags, sending
    /// [`crate::quest_flags::ASK`] and the line that bounds its answer from the plugin's own chat
    /// allowance; or join the request already out, which costs nothing. Answers the promise's id,
    /// settled with the answer.
    fn refresh_flags(&mut self) -> Result<Value, CallError> {
        const NAME: &str = "quests.refresh_flags";
        self.capability(NAME, HostCapability::QuestsFlags)?;
        let frame = self.frame(NAME)?;
        if frame.world.player.is_none() {
            return Err(CallError::Failed(format!(
                "{NAME} needs a character in the world"
            )));
        }
        let now = self.now();
        let me = self.slot.manifest.id.to_string();
        if !self.shared.quest_flags.asking() {
            let sends = &mut self.slot.chat_sends;
            while sends.front().is_some_and(|t| now - t >= 3.0) {
                sends.pop_front();
            }
            if sends.len() + crate::quest_flags::LINES > 3 {
                return Err(CallError::Failed(
                    "a plugin may send three chat lines in any three seconds, and asking for the \
                     quest flags takes two"
                        .into(),
                ));
            }
            for _ in 0..crate::quest_flags::LINES {
                sends.push_back(now);
            }
        }
        let id = self.shared.actions.allocate();
        if self.shared.quest_flags.ask(now, (me, id)) {
            self.shared.chat_out.extend(
                [crate::quest_flags::ASK, crate::quest_flags::BOUND]
                    .map(|l| Said::Line(l.to_owned())),
            );
        }
        Ok(Value::Int(id))
    }

    /// Queue the action `name` for this plugin (see [`crate::actions`]): answers its id.
    fn act(&mut self, name: &str, args: &Value) -> Result<Value, CallError> {
        let frame = self.frame(name)?;
        let now = frame.local_time;
        let interactive = self.slot.activation_until >= now;
        if !interactive && crate::actions::gesture_only(name) {
            return Err(CallError::Failed(format!(
                "{name} can only follow the player's click or command"
            )));
        }
        let plan = crate::actions::plan(name, args, frame)?;
        let me = self.slot.manifest.id.to_string();
        if interactive {
            // A gesture is behind it: the world's rule for a gesture decides, below.
        } else if let Some(d) = plan.domain {
            if !self.config.policy.allows(d, false) || self.pk_blocked() {
                let id = self
                    .shared
                    .actions
                    .refuse(&me, plan.kind.name(), "denied_by_world");
                return Ok(Value::Int(id));
            }
        }
        if let (true, Some(d)) = (interactive, plan.domain) {
            if !self.config.policy.allows(d, true) {
                let id = self
                    .shared
                    .actions
                    .refuse(&me, plan.kind.name(), "denied_by_world");
                return Ok(Value::Int(id));
            }
        }
        self.shared.actions.push(&me, plan, now).map(Value::Int)
    }

    /// What the loot matcher needs to know about the character, with the names of `item`'s
    /// spells.
    fn loot_character(
        &self,
        frame: &HookFrame<'_>,
        item: ObjectId,
        skills: &BTreeSet<u32>,
    ) -> crate::loot::Character {
        let view = frame.view;
        let mut ch = crate::loot::Character {
            level: frame
                .world
                .player_qualities()
                .map_or(0, |q| i64::from(q.inq_int(25))),
            ..crate::loot::Character::default()
        };
        if !skills.is_empty() {
            for s in view.skills().iter().filter(|s| skills.contains(&s.id)) {
                ch.skills.insert(
                    s.id,
                    (i64::from(current_skill(view, s)), i64::from(s.level)),
                );
            }
        }
        if let Some(p) = frame.world.player {
            let cap = view.items_capacity(p).unwrap_or(102);
            let used = i32::try_from(view.container_contents(p).len()).unwrap_or(i32::MAX);
            ch.main_pack_free = i64::from(cap.saturating_sub(used).max(0));
        }
        for s in crate::reads::spells(frame.world, item) {
            if let Some(e) = view.spell(s) {
                ch.spell_names.insert(s, e.name);
            }
        }
        ch
    }

    fn loot_profile(&self, args: &[Value]) -> Result<&crate::loot::LoadedProfile, CallError> {
        args.first()
            .and_then(Value::as_i64)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| self.slot.loot_profiles.get(i))
            .ok_or_else(|| bad("not a loot profile of this plugin"))
    }

    fn window_mut(&mut self, args: &[Value]) -> Result<&mut Window, CallError> {
        let id = arg_str(args, 0, "the window id")?;
        self.slot
            .windows
            .get_mut(id)
            .ok_or_else(|| bad(format!("no window {id:?}")))
    }
}

impl Call<'_, '_> {
    /// Add a line of the program's output to its log file in the plugin's data folder
    /// ([`crate::slot::PROGRAM_LOG`]): the file begun afresh with the load's first line, and no more
    /// once it holds [`crate::slot::PROGRAM_LOG_BYTES`].
    fn keep_output(&mut self, line: &str) {
        use crate::slot::{PROGRAM_LOG, PROGRAM_LOG_BYTES};
        if self.slot.program_log_full {
            return;
        }
        let mut text = format!("{line}\n");
        if self.slot.program_log_bytes + text.len() > PROGRAM_LOG_BYTES {
            text = "(the rest of the program's output is in the plugin's record only)\n".to_owned();
            self.slot.program_log_full = true;
        }
        let id = self.slot.manifest.id.to_string();
        let kept = if self.slot.program_log_bytes == 0 {
            self.files.write(&id, PROGRAM_LOG, text.as_bytes())
        } else {
            self.files.append(&id, PROGRAM_LOG, text.as_bytes())
        };
        match kept {
            Ok(()) => self.slot.program_log_bytes += text.len(),
            Err(e) => {
                tracing::warn!(target: "dereth::plugin", "{id}: its program's log: {e}");
                self.slot.program_log_full = true;
            }
        }
    }
}

impl HostCalls for Call<'_, '_> {
    #[allow(clippy::too_many_lines)]
    fn call(&mut self, op: &str, args: &[Value]) -> Result<Value, CallError> {
        // An operation newer than the contract the plugin declares answers as on an older host.
        if let Some(since) = dereth_plugin_api::schema::op_since(op) {
            if !self.config.admits(&self.slot.manifest, op, since) {
                return Err(CallError::Unknown(op.to_owned()));
            }
        }
        match op {
            "ui.immediate.frame" => {
                self.capability(op, HostCapability::UiImmediate)?;
                let data = args.get(1).and_then(Value::as_bytes).unwrap_or_default();
                let frame =
                    dereth_plugin_immediate::Frame::read(args.first().unwrap_or(&Value::Nil), data)
                        .map_err(bad)?;
                self.slot.immediate = Some(frame);
                Ok(Value::Nil)
            }
            "ui.immediate.texture" => {
                self.capability(op, HostCapability::UiImmediate)?;
                let id = arg_u32(args, 0, "the texture's id")?;
                let pixels = args.get(4).and_then(Value::as_bytes);
                let textures = &mut self.slot.immediate_textures;
                match args.get(3) {
                    None | Some(Value::Nil) => {
                        let width = arg_u32(args, 1, "the width")?;
                        let height = arg_u32(args, 2, "the height")?;
                        textures.make(id, width, height, pixels).map_err(bad)?;
                    }
                    Some(Value::List(r)) if r.len() == 4 => {
                        let n = |i: usize| arg_u32(r, i, "a region's number");
                        let region = [n(0)?, n(1)?, n(2)?, n(3)?];
                        let pixels = pixels.ok_or_else(|| bad("a region update has its pixels"))?;
                        textures.region(id, region, pixels).map_err(bad)?;
                    }
                    Some(_) => return Err(bad("a region is [x, y, width, height]")),
                }
                Ok(Value::Nil)
            }
            "ui.immediate.copy" => {
                self.capability(op, HostCapability::UiImmediateText)?;
                let text = arg_str(args, 0, "the text")?;
                let mine = self
                    .shared
                    .immediate
                    .focus()
                    .is_some_and(|t| t.plugin == self.slot.manifest.id.as_str());
                if !mine {
                    return Err(bad(
                        "text is copied only while one of the plugin's windows has the focus",
                    ));
                }
                if text.len() > COPY_MAX {
                    return Err(bad(format!(
                        "at most {} KiB is copied at once",
                        COPY_MAX >> 10
                    )));
                }
                self.shared.copied.push(text.to_owned());
                self.shared.note(crate::Note::Copied {
                    plugin: self.slot.manifest.id.to_string(),
                    text: text.to_owned(),
                });
                Ok(Value::Nil)
            }
            "ui.immediate.release" => {
                let id = arg_u32(args, 0, "the texture's id")?;
                self.slot.immediate_textures.release(id);
                Ok(Value::Nil)
            }
            // A Lua handler is handed an event's bytes as its argument; the compiled plugin's
            // engine answers this itself while it delivers.
            "events.bytes" => Ok(Value::Bytes(Vec::new())),
            "events.subscribe" => {
                let name = arg_str(args, 0, "the event name")?;
                let since = dereth_plugin_api::schema::events::def(Game::Dereth, name)
                    .map_or(ApiVersion::FIRST_RELEASED, |d| d.since);
                if !self.config.admits(&self.slot.manifest, name, since) {
                    return Err(CallError::Unknown(name.to_owned()));
                }
                if name.starts_with(event::MESSAGES_PREFIX) {
                    self.capability(op, HostCapability::Messages)?;
                    if !crate::messages::is_message_event(name) {
                        return Err(bad(format!(
                            "there is no message {name:?}: a message is named as the opcode table \
                             names it, or by its type (messages.0x02CD), or messages.any"
                        )));
                    }
                } else if !event::is_known(Game::Dereth, name) {
                    return Err(bad(format!(
                        "there is no event {name:?} in this version of the API"
                    )));
                } else if name == "map.clicked" {
                    // Heard only where the host tells the plugins of presses on its map.
                    self.capability(op, HostCapability::MapClicks)?;
                } else if name == "world.picked" {
                    // Heard only where the host has a key for picks in the world.
                    self.capability(op, HostCapability::WorldPicks)?;
                } else if name == "quests.changed" {
                    self.capability(op, HostCapability::Quests)?;
                } else if name == "quests.flags_changed" {
                    self.capability(op, HostCapability::QuestsFlags)?;
                } else if name == "toolbar.changed" {
                    self.capability(op, HostCapability::Toolbar)?;
                } else if name == crate::status::STATUS_CHANGED {
                    self.capability(op, HostCapability::Status)?;
                }
                self.slot.subscriptions.insert(name.to_owned());
                Ok(Value::Nil)
            }
            "events.unsubscribe" => {
                self.slot
                    .subscriptions
                    .remove(arg_str(args, 0, "the event name")?);
                Ok(Value::Nil)
            }
            "chat.print" => {
                let text = arg_str(args, 0, "the text")?;
                let ty = match args.get(1).and_then(Value::as_str) {
                    None => 0,
                    Some(style) => {
                        chat_type(style).ok_or_else(|| bad(format!("no chat style {style:?}")))?
                    }
                };
                if self.prints >= PRINTS_PER_FRAME {
                    return Err(CallError::Failed(format!(
                        "a plugin may print at most {PRINTS_PER_FRAME} lines a frame"
                    )));
                }
                self.prints += 1;
                self.shared.note(crate::Note::Printed {
                    plugin: self.slot.manifest.id.to_string(),
                    text: text.to_owned(),
                });
                self.shared.printed.push(ChatMessage {
                    feedback: dereth_client_contract::feedback::Feedback::LOCAL,
                    ty,
                    body: text.to_owned(),
                    prefix: None,
                    window: 0,
                });
                Ok(Value::Nil)
            }
            "chat.hide" => {
                let line = args
                    .first()
                    .and_then(Value::as_i64)
                    .and_then(|i| usize::try_from(i).ok());
                match line {
                    Some(i) if i < self.chat_lines => {
                        if !self.shared.hidden.contains(&i) {
                            self.shared.hidden.push(i);
                        }
                        Ok(Value::Nil)
                    }
                    _ => Err(bad(
                        "chat.hide takes a line of this frame (the event's line field)",
                    )),
                }
            }
            "commands.add" => {
                let name = arg_str(args, 0, "the command name")?.to_ascii_lowercase();
                if name.is_empty()
                    || name.len() > 32
                    || !name
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
                {
                    return Err(bad(format!(
                        "{name:?} is not a command name (letters, digits, _ and -)"
                    )));
                }
                if name == crate::HOST_VERB {
                    return Err(bad(format!("/{name} is the host's own command")));
                }
                if let Some(f) = self.frame {
                    if f.is_client_command(&name) {
                        return Err(bad(format!("/{name} is one of the client's own commands")));
                    }
                }
                let me = self.slot.manifest.id.to_string();
                if let Some(owner) = self.shared.verbs.get(&name) {
                    if *owner != me {
                        return Err(bad(format!("/{name} is already claimed by {owner}")));
                    }
                }
                let help = args
                    .get(1)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                self.slot.commands.insert(name.clone(), help);
                self.shared.verbs.insert(name, me);
                self.shared.verbs_changed = true;
                Ok(Value::Nil)
            }
            "commands.remove" => {
                let name = arg_str(args, 0, "the command name")?.to_ascii_lowercase();
                if self.slot.commands.remove(&name).is_some() {
                    self.shared.verbs.remove(&name);
                    self.shared.verbs_changed = true;
                }
                Ok(Value::Nil)
            }
            "task.timer" => {
                let ms = args
                    .first()
                    .and_then(Value::as_f64)
                    .filter(|m| m.is_finite() && *m >= 0.0)
                    .ok_or_else(|| bad("a timer's delay must be a number of milliseconds"))?;
                let repeat = args.get(1).and_then(Value::as_bool).unwrap_or(false);
                if self.slot.timers.len() >= MAX_TIMERS {
                    return Err(CallError::Failed(format!(
                        "a plugin may have at most {MAX_TIMERS} timers at once"
                    )));
                }
                let ms = if repeat { ms.max(MIN_PERIOD_MS) } else { ms };
                self.shared.next_timer += 1;
                let id = self.shared.next_timer;
                self.slot.timers.insert(
                    id,
                    Timer {
                        due: self.now() + ms / 1000.0,
                        every: repeat.then_some(ms / 1000.0),
                        soon: false,
                    },
                );
                Ok(Value::Int(id))
            }
            "task.soon" => {
                if self.slot.timers.len() >= MAX_TIMERS {
                    return Err(CallError::Failed(format!(
                        "a plugin may have at most {MAX_TIMERS} timers at once"
                    )));
                }
                self.shared.next_timer += 1;
                let id = self.shared.next_timer;
                self.slot.timers.insert(
                    id,
                    Timer {
                        due: self.now(),
                        every: None,
                        soon: true,
                    },
                );
                Ok(Value::Int(id))
            }
            "task.cancel" => {
                if let Some(id) = args.first().and_then(Value::as_i64) {
                    self.slot.timers.remove(&id);
                }
                Ok(Value::Nil)
            }
            "task.error" => {
                let msg = arg_str(args, 0, "the error")?;
                let line = format!("error in a task: {msg}");
                self.shared
                    .tell(&crate::error_line(&self.slot.manifest, &line, false));
                self.slot.log(line);
                let now = self.now();
                self.slot.errors.push_back(now);
                Ok(Value::Nil)
            }
            "store.get" => {
                let scope = self.store_scope(args)?;
                let key = arg_str(args, 1, "the store key")?;
                Ok(self
                    .slot
                    .stores
                    .get(&scope)
                    .and_then(|s| s.values.get(key))
                    .cloned()
                    .unwrap_or_default())
            }
            "store.set" => {
                let scope = self.store_scope(args)?;
                let key = arg_str(args, 1, "the store key")?.to_owned();
                let value = args.get(2).cloned().unwrap_or_default();
                let s = self.slot.stores.entry(scope).or_default();
                let old = s
                    .values
                    .get(&key)
                    .map_or(0, |v| crate::slot::entry_size(&key, v));
                let new = if value.is_nil() {
                    0
                } else {
                    crate::slot::entry_size(&key, &value)
                };
                let size = s.size - old + new;
                let quota = self.config.store_quota;
                if size > quota && new > old {
                    return Err(CallError::Failed(format!(
                        "the store is limited to {quota} bytes"
                    )));
                }
                if value.is_nil() {
                    s.values.remove(&key);
                } else {
                    s.values.insert(key, value);
                }
                s.size = size;
                s.dirty = true;
                Ok(Value::Nil)
            }
            "player.get" => self.player_get(arg_str(args, 0, "the field")?),
            "player.int" => {
                let key = args
                    .first()
                    .and_then(Value::as_i64)
                    .and_then(|k| u32::try_from(k).ok())
                    .ok_or_else(|| bad("an integer property's number"))?;
                Ok(Value::from(
                    self.frame(op)?
                        .world
                        .player_qualities()
                        .map(|q| q.inq_int(key)),
                ))
            }
            "object.exists" => {
                let id = arg_id(args, 0)?;
                Ok(Value::Bool(
                    self.frame("game.world:get")?.world.weenie(id).is_some(),
                ))
            }
            "object.get" => {
                let id = arg_id(args, 0)?;
                self.object_get(id, arg_str(args, 1, "the field")?)
            }
            "object.distance" => {
                let id = arg_id(args, 0)?;
                let places = self.frame(op)?.places;
                Ok(match (places.player(), places.object(id)) {
                    (Some(me), Some(at)) => {
                        Value::from((crate::places::distance(&me, &at) * 100.0).round() / 100.0)
                    }
                    _ => Value::Nil,
                })
            }
            "object.int64" | "object.did" | "object.iid" => {
                let id = arg_id(args, 0)?;
                let key = args
                    .get(1)
                    .and_then(Value::as_i64)
                    .and_then(|k| u32::try_from(k).ok())
                    .ok_or_else(|| bad("a property key must be a whole number"))?;
                let w = self.frame(op)?.world;
                Ok(match op {
                    "object.int64" => Value::from(crate::reads::int64(w, id, key)),
                    "object.did" => Value::from(crate::reads::did(w, id, key)),
                    _ => Value::from(crate::reads::iid(w, id, key)),
                })
            }
            "object.health" => {
                let id = arg_id(args, 0)?;
                let f = self.frame(op)?;
                Ok(crate::reads::health(f.world, f.view, id))
            }
            "object.int" | "object.float" | "object.string" | "object.bool" => {
                let id = arg_id(args, 0)?;
                let key = args
                    .get(1)
                    .and_then(Value::as_i64)
                    .and_then(|k| u32::try_from(k).ok())
                    .ok_or_else(|| bad("a property key must be a whole number"))?;
                let w = self.frame(op)?.world;
                Ok(match op {
                    "object.int" => Value::from(crate::reads::int(w, id, key)),
                    "object.float" => Value::from(crate::reads::float(w, id, key)),
                    "object.string" => Value::from(crate::reads::string(w, id, key)),
                    _ => Value::from(crate::reads::boolean(w, id, key)),
                })
            }
            "object.appraisal" => {
                let id = arg_id(args, 0)?;
                Ok(crate::reads::appraisal(self.frame(op)?.world, id))
            }
            "object.properties" => {
                let id = arg_id(args, 0)?;
                let only = match args.get(1) {
                    None | Some(Value::Nil) => None,
                    Some(v) => Some(
                        v.as_str()
                            .filter(|t| crate::reads::PROPERTY_TYPES.contains(t))
                            .ok_or_else(|| {
                                bad("a property type is int, int64, float, string, bool, did or iid")
                            })?,
                    ),
                };
                Ok(crate::reads::properties(self.frame(op)?.world, id, only))
            }
            "inventory.items" => {
                let f = self.frame(op)?;
                Ok(Value::List(
                    crate::observe::held_items(f)
                        .into_keys()
                        .map(Value::from)
                        .collect(),
                ))
            }
            "inventory.open_container" => {
                let w = self.frame(op)?.world;
                Ok(Value::from(
                    w.ground_object
                        .filter(|c| w.inventory(*c).is_some())
                        .map(|c| c.0),
                ))
            }
            "inventory.packs" => {
                let f = self.frame(op)?;
                let Some(p) = f.world.player else {
                    return Ok(Value::Nil);
                };
                let pack = |id: ObjectId| {
                    let used = f.view.container_contents(id).len();
                    Value::map()
                        .with("id", id.0)
                        .with(
                            "name",
                            f.world
                                .weenie(id)
                                .map(|w| w.pwd.name.clone())
                                .unwrap_or_default(),
                        )
                        .with("capacity", f.view.items_capacity(id).unwrap_or(0))
                        .with("used", i64::try_from(used).unwrap_or(i64::MAX))
                };
                let mut packs = vec![pack(p)];
                packs.extend(f.view.contained_containers(p).iter().copied().map(pack));
                Ok(Value::List(packs))
            }
            "inventory.free_slots" => {
                let f = self.frame(op)?;
                let Some(p) = f.world.player else {
                    return Ok(Value::Nil);
                };
                let cap = f.view.items_capacity(p).unwrap_or(0);
                let used = i32::try_from(f.view.container_contents(p).len()).unwrap_or(i32::MAX);
                Ok(Value::from(cap.saturating_sub(used).max(0)))
            }
            "quests.list" => {
                self.capability(op, HostCapability::Quests)?;
                Ok(self.frame.map_or(Value::List(Vec::new()), |f| {
                    crate::quests::list(f, &self.shared.quests)
                }))
            }
            "quests.flags" => {
                self.capability(op, HostCapability::QuestsFlags)?;
                Ok(self.shared.quest_flags.value())
            }
            "toolbar.get" => {
                self.capability(op, HostCapability::Toolbar)?;
                Ok(self.frame.map_or(Value::Nil, crate::toolbar::get))
            }
            "bindings.of" => {
                self.capability(op, HostCapability::Bindings)?;
                let me = self.slot.manifest.id.to_string();
                let target = args.first().cloned().unwrap_or(Value::Nil);
                self.shared.bindings.of(&me, &target).map_err(bad)
            }
            "bindings.check" => {
                self.capability(op, HostCapability::Bindings)?;
                let me = self.slot.manifest.id.to_string();
                let target = args.first().cloned().unwrap_or(Value::Nil);
                let token = args
                    .get(1)
                    .and_then(Value::as_i64)
                    .and_then(|t| u64::try_from(t).ok())
                    .ok_or_else(|| bad("bindings.check takes a token from bindings.capture"))?;
                self.shared
                    .bindings
                    .check(&me, &target, token)
                    .map_err(CallError::Failed)
            }
            "quests.get" => {
                self.capability(op, HostCapability::Quests)?;
                let id = arg_u32(args, 0, "the contract's number")?;
                Ok(self.frame.map_or(Value::Nil, |f| {
                    crate::quests::get(f, &self.shared.quests, id)
                }))
            }
            "vendor.info" => {
                let f = self.frame(op)?;
                let shop = f.view.shop();
                if !shop.open {
                    return Ok(Value::Nil);
                }
                let row = |r: &dereth_client_contract::view::ShopRow| {
                    Value::map()
                        .with("id", r.item.0)
                        .with("name", r.name.as_str())
                        .with("price", r.price)
                        .with("amount", r.amount)
                };
                let rows = |rows: &[dereth_client_contract::view::ShopRow]| {
                    Value::List(rows.iter().map(row).collect())
                };
                // The vendor's profile and each stock row's description, as the vendor's list gave them.
                let model = &f.world.shop;
                let profile = &model.profile;
                let stock = Value::List(
                    shop.stock
                        .iter()
                        .map(|r| {
                            let row = row(r);
                            let Some(p) = model.stock.iter().find(|p| p.iid == r.item) else {
                                return row;
                            };
                            let d = &p.pwd;
                            row.with("unlimited", p.amount < 0)
                                .with("wcid", d.wcid)
                                .with("icon", d.icon_id)
                                .with("type", d.obj_type)
                                .with("stack", u32::from(d.stack_size.unwrap_or(1)))
                                .with("max_stack", u32::from(d.max_stack_size.unwrap_or(1)))
                                .with("value", d.value.unwrap_or(0))
                                .with("burden", u32::from(d.burden.unwrap_or(0)))
                                .with(
                                    "pack_slot",
                                    dereth_client_model::World::stock_needs_pack_slot(d),
                                )
                        })
                        .collect(),
                );
                let limit = |v: i32| (v >= 0).then_some(v);
                let currency = model.trade_currency().map(|id| {
                    Value::map()
                        .with("wcid", id.0)
                        .with("name", profile.trade_name.as_str())
                        .with("server_count", profile.trade_num)
                });
                // What the client lets the player spend, by its own rule: the purse in pyreals, else the
                // vendor's count of its currency less what was bought there since its list came.
                let money = match model.trade_currency() {
                    None => model.total_value,
                    Some(_) => model.trade_left(),
                };
                let name = shop
                    .vendor
                    .and_then(|v| f.world.weenie(v))
                    .map(|w| w.pwd.name.as_str());
                Ok(Value::map()
                    .with("id", shop.vendor.map(|v| v.0))
                    .with("name", name)
                    .with("buy_rate", f64::from(profile.buy_price))
                    .with("sell_rate", f64::from(profile.sell_price))
                    .with("currency", currency)
                    .with("money", money)
                    .with(
                        "buys",
                        Value::map()
                            .with("types", profile.item_types)
                            .with("min_value", limit(profile.min_value))
                            .with("max_value", limit(profile.max_value))
                            .with("magic", profile.magic != 0),
                    )
                    .with("stock", stock)
                    .with("buy_list", rows(&shop.buy_list))
                    .with("sell_list", rows(&shop.sell_list)))
            }
            "trade.info" => {
                let t = self.frame(op)?.view.trade();
                if !t.open {
                    return Ok(Value::Nil);
                }
                let side = |rows: &[dereth_client_contract::view::TradeRow]| {
                    Value::List(rows.iter().map(|r| Value::from(r.item.0)).collect())
                };
                Ok(Value::map()
                    .with("partner", t.partner.map(|p| p.0))
                    .with("partner_name", t.partner_name.as_str())
                    .with("mine", side(&t.self_rows))
                    .with("theirs", side(&t.partner_rows))
                    .with("accepted", t.accepted)
                    .with("partner_accepted", t.partner_accepted))
            }
            "magic.spell" => {
                let id = args
                    .first()
                    .and_then(Value::as_i64)
                    .and_then(|i| u32::try_from(i).ok())
                    .ok_or_else(|| bad("a spell id must be a whole number"))?;
                Ok(spell_record(self.frame(op)?.view, id))
            }
            "magic.find" => {
                let name = args
                    .first()
                    .and_then(Value::as_str)
                    .ok_or_else(|| bad("a spell's name must be a string"))?;
                let view = self.frame(op)?.view;
                // Known spells first, each part in id order (the view's order, which the sort keeps).
                let mut ids = view.spells_named(name);
                ids.sort_by_key(|&id| !view.is_spell_known(id));
                Ok(Value::List(
                    ids.into_iter()
                        .map(|id| spell_record(view, id))
                        .filter(|v| !matches!(v, Value::Nil))
                        .collect(),
                ))
            }
            "magic.known" => {
                // The book itself (the character's qualities), each spell looked up in the table;
                // a page of it when asked (a character can know thousands).
                let whole = |i: usize| {
                    args.get(i)
                        .filter(|v| !matches!(v, Value::Nil))
                        .map(|v| {
                            v.as_i64()
                                .and_then(|n| usize::try_from(n).ok())
                                .ok_or_else(|| bad("from and count must be whole numbers"))
                        })
                        .transpose()
                };
                let from = whole(0)?.unwrap_or(1).max(1);
                let count = whole(1)?.unwrap_or(usize::MAX);
                let f = self.frame(op)?;
                let mut ids: Vec<u32> = f
                    .world
                    .player_qualities()
                    .and_then(|q| q.spell_book.as_ref())
                    .map(|b| b.keys().copied().collect())
                    .unwrap_or_default();
                ids.sort_unstable();
                Ok(Value::List(
                    ids.into_iter()
                        // A page's rows only are built: the ones before it are only counted.
                        .filter(|id| f.view.has_spell(*id))
                        .skip(from - 1)
                        .take(count)
                        .filter_map(|id| f.view.spell(id))
                        .map(|s| {
                            Value::map()
                                .with("id", s.id)
                                .with("name", s.name.as_str())
                                .with("school", s.school)
                                .with("level", s.level)
                                .with("category", f.view.spell_category(s.id))
                                .with("difficulty", f.view.spell_cost(s.id).map(|c| c.0))
                                .with("mana", f.view.spell_cost(s.id).map(|c| c.1))
                        })
                        .collect(),
                ))
            }
            "files.package" => {
                let path = arg_str(args, 0, "the file's path")?;
                Ok(Value::from(self.slot.package.text(path)))
            }
            "files.package_list" => Ok(Value::List(
                self.slot
                    .package
                    .files
                    .keys()
                    .map(|k| Value::from(k.as_str()))
                    .collect(),
            )),
            "act.request" => {
                let name = arg_str(args, 0, "the action")?.to_owned();
                // A name the schema lists no action under is none.
                let Some(since) = dereth_plugin_api::schema::action_since(&name) else {
                    return Err(CallError::Unknown(name));
                };
                if !self.config.admits(&self.slot.manifest, &name, since) {
                    return Err(CallError::Unknown(name));
                }
                if let Some(action) = self.config.unavailable.iter().find(|a| **a == name) {
                    let me = self.slot.manifest.id.to_string();
                    return Ok(Value::Int(self.shared.actions.refuse(
                        &me,
                        action,
                        "unavailable",
                    )));
                }
                if let Some((action, why)) =
                    self.config.unavailable_now.iter().find(|(a, _)| *a == name)
                {
                    let me = self.slot.manifest.id.to_string();
                    return Ok(Value::Int(self.shared.actions.refuse(
                        &me,
                        action,
                        &format!("unavailable ({why})"),
                    )));
                }
                let a = args.get(1).cloned().unwrap_or_else(Value::map);
                if name.starts_with("nav.") {
                    return self.nav(&name, &a);
                }
                if name.starts_with("session.") {
                    return self.session_op(&name, &a);
                }
                if name == "net.fetch" {
                    return self.net_fetch(&a);
                }
                if name == "combat.stop" {
                    return self.combat_stop();
                }
                if name == "services.call" {
                    return self.services_call(&a);
                }
                if name == "files.import" {
                    return self.files_import(&a);
                }
                if let Some(kind) = ["bindings.capture", "bindings.bind", "bindings.unbind"]
                    .into_iter()
                    .find(|k| *k == name)
                {
                    return self.bindings_request(kind, &a);
                }
                if name == "craft.recipes" {
                    self.capability(&name, HostCapability::CraftRecipes)?;
                }
                if name == "quests.abandon" {
                    return self.abandon_contract(&a);
                }
                if name == "quests.refresh_flags" {
                    return self.refresh_flags();
                }
                // A use or a cast right after a move's arrival is made standing.
                self.shared.nav.act_instead(self.slot.manifest.id.as_str());
                self.act(&name, &a)
            }
            "nav.owner" => Ok(Value::from(self.shared.nav.owner().map(str::to_owned))),
            "nav.sight" => self.sight(args),
            "nav.sights" => self.sights(args),
            "nav.ray" => self.ray(args),
            "nav.shot" => self.shot(args),
            "nav.walkable" => self.walkable(args),
            "nav.stand" => self.stand(args),
            "nav.journey" => Ok(self
                .frame
                .and_then(|f| f.travel.trip.as_ref())
                .filter(|_| self.shared.nav.owner() == Some(self.slot.manifest.id.as_str()))
                .map_or(Value::Nil, trip_value)),
            "nav.show_journey" => {
                let on = args
                    .first()
                    .and_then(Value::as_bool)
                    .ok_or_else(|| bad("nav.show_journey takes true or false"))?;
                let me = self.slot.manifest.id.to_string();
                Ok(Value::Bool(self.shared.nav.show_journey(&me, on)))
            }
            "nav.search" => {
                let text = args.first().and_then(Value::as_str).unwrap_or("");
                let opts = args.get(1).cloned().unwrap_or(Value::Nil);
                let filter = self.list_filter(std::slice::from_ref(&opts))?;
                let flag = |k: &str| match opts.get(k) {
                    Value::Nil => Ok(true),
                    v => v
                        .as_bool()
                        .ok_or_else(|| bad(format!("a search's {k} is true or false"))),
                };
                let query = crate::search::Query {
                    words: crate::search::query_words(text),
                    kinds: filter.kinds.clone(),
                    portals: flag("portals")?,
                    places: flag("places")?,
                    near: filter
                        .near
                        .or_else(|| self.frame.and_then(|f| f.places.player())),
                    within: filter.within,
                    limit: filter.limit.unwrap_or(SEARCH_LIMIT),
                };
                let frame = self.frame;
                let stores = crate::search::Stores {
                    portals: frame.and_then(|f| f.travel_store),
                    places: frame.and_then(|f| f.world_places),
                    map: frame.and_then(|f| f.map_places),
                };
                let found = self.shared.index.of(&stores).search(&query);
                let items: Vec<Value> = found
                    .items
                    .iter()
                    .enumerate()
                    .filter_map(|(k, src)| {
                        let (entry, list) = match *src {
                            crate::search::Src::Portal(i) => (
                                Entry::Portal(stores.portals?.portals().get(i as usize)?),
                                "portal",
                            ),
                            crate::search::Src::Map(i) => {
                                let p = stores.map?.get(i as usize)?;
                                let at = crate::places::from_map(p.ns, p.ew, 0.0)?;
                                (Entry::MapPlace(p, at), "place")
                            }
                            crate::search::Src::Place(i) => (
                                Entry::Place(stores.places?.places().get(i as usize)?),
                                "place",
                            ),
                            crate::search::Src::Town(m, i) => (
                                Entry::Town(
                                    stores.map?.get(m as usize)?,
                                    stores.places?.places().get(i as usize)?,
                                ),
                                "place",
                            ),
                        };
                        let item = entry.value().with("list", list);
                        Some(match found.far.get(k) {
                            Some(&far) => item.with("far", f64::from(far)),
                            None => item,
                        })
                    })
                    .collect();
                let answer = Value::map()
                    .with("total", i64::try_from(found.total).unwrap_or(i64::MAX))
                    .with("items", Value::List(items));
                Ok(match &found.from {
                    Some(from) => answer.with("from", crate::places::to_value(from)),
                    None => answer,
                })
            }
            "nav.knowledge" => {
                // How many portals and places the client knows of this world, by where each was
                // learned: what a search has to go on.
                let frame = self.frame;
                let mut portals: BTreeMap<&str, i64> = BTreeMap::new();
                for e in frame
                    .and_then(|f| f.travel_store)
                    .map_or(&[][..], |s| s.portals())
                    .iter()
                    .filter(|e| e.retired.is_none())
                {
                    *portals.entry(e.source.word()).or_default() += 1;
                }
                let mut places: BTreeMap<&str, i64> = BTreeMap::new();
                if let Some(m) = frame.and_then(|f| f.map_places) {
                    *places.entry("data").or_default() +=
                        i64::try_from(m.len()).unwrap_or(i64::MAX);
                }
                for p in frame
                    .and_then(|f| f.world_places)
                    .map_or(&[][..], |s| s.places())
                    .iter()
                    .filter(|p| p.kind != dereth_navigation::PlaceKind::Lever)
                {
                    *places.entry(p.source.word()).or_default() += 1;
                }
                let map = |m: BTreeMap<&str, i64>| {
                    m.into_iter().fold(Value::map(), |v, (k, n)| v.with(k, n))
                };
                Ok(Value::map()
                    .with("portals", map(portals))
                    .with("places", map(places)))
            }
            "nav.known_portals" => {
                let filter = self.list_page(args)?;
                let list = self
                    .frame
                    .and_then(|f| f.travel_store)
                    .map_or_else(Vec::new, portals_value);
                Ok(filter.apply(list))
            }
            "nav.known_places" => {
                let filter = self.list_page(args)?;
                let map = self.frame.and_then(|f| f.map_places).unwrap_or_default();
                let store = self.frame.and_then(|f| f.world_places);
                // A town the map marks and the world's record keeps too is listed once.
                let same = crate::places::same_towns(map, store);
                let mut list = map_places_value(map, store, &same);
                if let Some(store) = store {
                    list.extend(places_value(store, &same));
                }
                Ok(filter.apply(list))
            }
            "nav.recalls" => {
                let character = self.character_name();
                Ok(self
                    .frame
                    .and_then(|f| f.travel_store)
                    .map_or_else(|| Value::List(Vec::new()), |s| recalls_value(s, &character)))
            }
            "meta.parse" => {
                let text = arg_str(args, 0, "the meta's text")?;
                match args.get(1) {
                    None | Some(Value::Nil) => crate::metfile::parse(text),
                    Some(page) => self.slot.met_reads.page(text, page),
                }
                .map_err(CallError::Failed)
            }
            "files.data" => {
                let path = arg_str(args, 0, "the file's path")?;
                if !dereth_plugin_api::manifest::is_package_path(path) {
                    return Err(bad(format!(
                        "{path:?} is not a path inside the data folder"
                    )));
                }
                let id = self.slot.manifest.id.to_string();
                Ok(self.files.read(&id, path).map_or(Value::Nil, |b| {
                    Value::from(String::from_utf8_lossy(&b).into_owned())
                }))
            }
            "files.data_list" => {
                let id = self.slot.manifest.id.to_string();
                let mut list = self.files.list(&id);
                list.sort();
                Ok(Value::List(list.into_iter().map(Value::from).collect()))
            }
            "files.publish_data" => {
                let path = arg_str(args, 0, "the path")?;
                let text = arg_str(args, 1, "the snapshot")?;
                dereth_plugin_api::engine::check_publication(path, text)?;
                let id = self.slot.manifest.id.to_string();
                self.files
                    .publish(&id, path, text.as_bytes(), DATA_FILES_MAX)
                    .map(Value::Bool)
                    .map_err(CallError::Failed)
            }
            "files.save_data" => {
                let path = arg_str(args, 0, "the file's path")?;
                let text = arg_str(args, 1, "the file's text")?;
                if !dereth_plugin_api::manifest::is_package_path(path) {
                    return Err(bad(format!(
                        "{path:?} is not a path inside the data folder"
                    )));
                }
                if text.len() > DATA_FILE_MAX {
                    return Err(CallError::Failed(format!(
                        "a data file is at most {DATA_FILE_MAX} bytes"
                    )));
                }
                let id = self.slot.manifest.id.to_string();
                if !self.files.fits_file_limit(&id, path, DATA_FILES_MAX) {
                    return Err(CallError::Failed(format!(
                        "a data folder holds at most {DATA_FILES_MAX} files"
                    )));
                }
                self.files
                    .write(&id, path, text.as_bytes())
                    .map(|()| Value::Bool(true))
                    .map_err(CallError::Failed)
            }
            "profile.usd" => crate::usdfile::parse(arg_str(args, 0, "the profile's text")?)
                .map_err(CallError::Failed),
            "text.match" => {
                let pattern = arg_str(args, 0, "the pattern")?;
                let text = arg_str(args, 1, "the text")?;
                let ignore_case = args.get(2).and_then(Value::as_bool).unwrap_or(false);
                let re = self
                    .slot
                    .patterns
                    .get(pattern, ignore_case)
                    .map_err(CallError::Failed)?;
                Ok(crate::pattern::first_match(re, text))
            }
            "nav.parse" => crate::navfile::parse(arg_str(args, 0, "the route's text")?)
                .map_err(CallError::Failed),
            "chat.send" => {
                let text = chat_text(args, 0, "the line")?;
                // The verb as the client will read it: after the line is narrowed to the host's
                // code page (where a full-width `／` is a `/`) and with its trailing commas gone.
                let sent = self.submitted(&text)?;
                if let Some((verb, _)) = dereth_client_runtime::frame_hook::command_verb(&sent) {
                    if verb == crate::HOST_VERB || self.shared.verbs.contains_key(&verb) {
                        return Err(bad(format!(
                            "/{verb} is a plugin's command; call it directly"
                        )));
                    }
                }
                self.say(Said::Line(text))
            }
            "social.tell" => {
                let target = arg_id(args, 0)?;
                let text = chat_text(args, 1, "the text")?;
                self.submitted(&text)?;
                let world = self.frame(op)?.world;
                if world.player == Some(target) {
                    return Err(bad("the character cannot tell itself something"));
                }
                if world.weenie(target).is_none() {
                    return Err(bad(format!(
                        "the client knows no object {:#010X} to tell",
                        target.0
                    )));
                }
                self.say(Said::Tell(target, text))
            }
            "social.fellowship_watch" => {
                let on = args
                    .first()
                    .and_then(Value::as_bool)
                    .ok_or_else(|| bad("whether to watch must be true or false"))?;
                let id = self.slot.manifest.id.as_str();
                if on {
                    self.shared.fellow_watchers.insert(id.to_owned());
                    self.shared.fellow_ask = true;
                } else {
                    self.shared.fellow_watchers.remove(id);
                }
                Ok(Value::Nil)
            }
            "session.info" => Ok(crate::session::info(self.frame(op)?)),
            "peers.send" => self.peers_send(args),
            "overlay.add" => self.overlay_add(args),
            "overlay.batch" => {
                self.capability("draw.batch", HostCapability::OverlayWorld)?;
                // The player's place frames a point given as { x, y, z }; a plugin loading outside
                // the game may still draw at places on the map or in a cell.
                let frame = self.frame.and_then(|f| f.places.player());
                self.slot.batch = crate::batch::Batch::from_value(
                    args.first().unwrap_or(&Value::Nil),
                    frame.as_ref(),
                )?
                .map(std::sync::Arc::new);
                Ok(Value::Nil)
            }
            "overlay.remove" => {
                let id = args
                    .first()
                    .and_then(Value::as_i64)
                    .ok_or_else(|| bad("a marker's id"))?;
                Ok(Value::Bool(self.slot.markers.remove(&id).is_some()))
            }
            "overlay.clear" => {
                let kind = match args.first().and_then(Value::as_str) {
                    None => None,
                    Some(k) => Some(
                        crate::overlay::Kind::parse(k)
                            .ok_or_else(|| bad("a marker is world, radar, map or arrow"))?,
                    ),
                };
                self.slot
                    .markers
                    .retain(|_, m| kind.is_some_and(|k| m.kind != k));
                // The batch is shapes too.
                if kind.is_none_or(|k| k == crate::overlay::Kind::Shape) {
                    self.slot.batch = None;
                }
                Ok(Value::Nil)
            }
            "policy.info" => {
                let p = &self.config.policy;
                let mut all = Value::map();
                for d in dereth_plugin_api::AutoDomain::ALL {
                    all = all.with(d.name(), p.rule(d).name());
                }
                Ok(Value::map()
                    .with("published", p.published)
                    .with("rules", all.with("session", p.session.name()))
                    .with("peers_local", p.peers_local)
                    .with("notes", p.notes.clone()))
            }
            "loot.load" => {
                let text = arg_str(args, 0, "the profile's text")?;
                let p = crate::loot::Profile::read(text)
                    .map_err(|e| CallError::Failed(e.to_string()))?;
                if self.slot.loot_profiles.len() >= 64 {
                    return Err(CallError::Failed(
                        "a plugin may read at most 64 loot profiles".into(),
                    ));
                }
                self.slot.loot_profiles.push(p.into());
                Ok(Value::Int(
                    i64::try_from(self.slot.loot_profiles.len() - 1).unwrap_or(0),
                ))
            }
            "loot.rules" => {
                let p = self.loot_profile(args)?;
                Ok(Value::List(
                    p.profile
                        .rules
                        .iter()
                        .map(|r| {
                            let mut v = Value::map()
                                .with("name", r.name.as_str())
                                .with("action", r.action.name())
                                .with(
                                    "conditions",
                                    r.conditions()
                                        .into_iter()
                                        .map(Value::from)
                                        .collect::<Vec<_>>(),
                                );
                            if let crate::loot::LootAction::KeepUpTo(n) = r.action {
                                v = v.with("count", i64::from(n));
                            }
                            v
                        })
                        .collect(),
                ))
            }
            "loot.salvage_combine" => {
                let p = self.loot_profile(args)?;
                let ranges = |rs: &[crate::loot::WorkRange]| {
                    Value::List(
                        rs.iter()
                            .map(|(a, b)| Value::List(vec![Value::Int(*a), Value::Int(*b)]))
                            .collect(),
                    )
                };
                Ok(p.profile.salvage_combine.as_ref().map_or(Value::Nil, |s| {
                    Value::map().with("default", ranges(&s.default)).with(
                        "materials",
                        Value::List(
                            s.materials
                                .iter()
                                .map(|(m, rs)| {
                                    Value::map().with("material", *m).with("ranges", ranges(rs))
                                })
                                .collect(),
                        ),
                    )
                }))
            }
            "loot.classify" | "loot.needs_appraisal" => {
                let item = arg_id(args, 1)?;
                let f = self.frame(op)?;
                let loaded = self.loot_profile(args)?;
                let ch = self.loot_character(f, item, &loaded.skills);
                let p = &loaded.profile;
                if op == "loot.needs_appraisal" {
                    return Ok(Value::Bool(p.needs_appraisal(f.world, &ch, item)));
                }
                Ok(p.classify(f.world, &ch, item).map_or(Value::Nil, |r| {
                    let v = Value::map()
                        .with("name", r.name.as_str())
                        .with("action", r.action.name())
                        .with(
                            "keep",
                            matches!(
                                r.action,
                                crate::loot::LootAction::Keep
                                    | crate::loot::LootAction::KeepUpTo(_)
                            ),
                        );
                    match r.action {
                        crate::loot::LootAction::KeepUpTo(n) => v.with("count", n),
                        _ => v,
                    }
                }))
            }
            "permissions.activation" => {
                let now = self.now();
                Ok(Value::from((self.slot.activation_until - now).max(0.0)))
            }
            "world.find" => self.world_find(args.first().unwrap_or(&Value::Nil)),
            "world.selection" => Ok(Value::from(
                self.frame("game.selection")?.world.selected.map(|s| s.0),
            )),
            "world.light_floor" => {
                self.capability(op, HostCapability::WorldLight)?;
                let floor = args
                    .first()
                    .and_then(Value::as_i64)
                    .and_then(|f| u32::try_from(f).ok())
                    .filter(|f| *f <= 0x00FF_FFFF)
                    .ok_or_else(|| bad("a light floor is a color 0xRRGGBB, from 0 to 0xFFFFFF"))?;
                // One floor for every plugin: the last one set stands, and 0 takes it away.
                self.shared.light_floor =
                    (floor != 0).then(|| (self.slot.manifest.id.to_string(), floor));
                Ok(Value::Nil)
            }
            "audio.play" => self.audio_play(op, args),
            "world.light" => {
                self.capability(op, HostCapability::WorldLight)?;
                let floor = self.shared.light_floor.as_ref().map_or(0, |(_, f)| *f);
                Ok(self.frame.and_then(|f| f.light).map_or(Value::Nil, |l| {
                    Value::map()
                        .with("ambient", i64::from(l.ambient))
                        .with("without_floor", i64::from(l.without_floor))
                        .with("floor", i64::from(floor))
                }))
            }
            "ui.window" | "ui.hud" => {
                let (cap, kind) = if op == "ui.hud" {
                    (HostCapability::UiHud, dereth_plugin_api::NodeKind::Hud)
                } else {
                    (
                        HostCapability::UiWindow,
                        dereth_plugin_api::NodeKind::Window,
                    )
                };
                if !self.config.capabilities.contains(&cap) {
                    return Err(CallError::Failed(format!("this host has no {cap} ({op})")));
                }
                let tree = UiNode::window_from_value(args.first().unwrap_or(&Value::Nil))
                    .map_err(|e| bad(e.to_string()))?;
                if tree.kind != kind {
                    return Err(bad(format!("{op} declares a {}", kind.name())));
                }
                let id = tree.id.clone().unwrap_or_default();
                if self.slot.windows.len() >= 32 && !self.slot.windows.contains_key(&id) {
                    return Err(CallError::Failed(
                        "a plugin may declare at most 32 windows".into(),
                    ));
                }
                let revision = self.slot.windows.get(&id).map_or(1, |w| w.revision + 1);
                // A size the player gave the window stays, this session or a remembered one.
                let size = self.slot.windows.get(&id).and_then(|w| w.size).or_else(|| {
                    let v = self
                        .shared
                        .layout
                        .get(&format!("size/{}/{id}", self.slot.manifest.id))?;
                    Some((v.get("width").as_i64()?, v.get("height").as_i64()?))
                });
                let size = size
                    .filter(|_| tree.props.get("resizable").and_then(Value::as_bool) == Some(true));
                // Rolled up by the player it stays so, this session or a remembered one, while
                // the window offers its minimize button.
                let minimized = self.slot.windows.get(&id).map_or_else(
                    || {
                        self.shared
                            .layout
                            .get(&format!("minimized/{}/{id}", self.slot.manifest.id))
                            .and_then(Value::as_bool)
                            == Some(true)
                    },
                    |w| w.minimized,
                ) && tree.props.get("minimize").and_then(Value::as_bool)
                    == Some(true);
                // A window opens only when the player asks. Declared again, it stays open or
                // closed as it was (open while answering the player); declared anew, it is closed
                // unless the plugin is answering the player, or the player had it open when the
                // plugin was reloaded.
                let was = self.slot.windows.get(&id).map(|w| (w.open, w.by_player));
                let reopened = was.is_none() && self.slot.reopen.remove(&id);
                let (open, by_player) = match was {
                    Some((true, by_player)) => (true, by_player),
                    _ => {
                        // A multi-window plugin can refresh its editors in response to a
                        // click without opening every one the player closed.
                        let auto_open =
                            tree.props.get("auto_open").and_then(Value::as_bool) != Some(false);
                        let open = (self.shared.answering && auto_open) || reopened;
                        (open, open)
                    }
                };
                self.slot.windows.insert(
                    id,
                    Window {
                        tree,
                        open,
                        revision,
                        size,
                        by_player,
                        minimized,
                    },
                );
                Ok(Value::Nil)
            }
            "services.offer" => {
                let name = arg_str(args, 0, "the service's name")?;
                crate::services::check_name(name).map_err(bad)?;
                let allow = match args.get(1) {
                    None | Some(Value::Nil) => None,
                    Some(v) => Some(
                        v.as_list()
                            .ok_or_else(|| bad("allow is a list of plugin ids"))?
                            .iter()
                            .map(|p| {
                                p.as_str()
                                    .map(str::to_owned)
                                    .ok_or_else(|| bad("allow is a list of plugin ids"))
                            })
                            .collect::<Result<_, _>>()?,
                    ),
                };
                if !self.slot.services.contains_key(name)
                    && self.slot.services.len() >= crate::services::MAX_SERVICES
                {
                    return Err(CallError::Failed(format!(
                        "a plugin may offer at most {} services",
                        crate::services::MAX_SERVICES
                    )));
                }
                self.slot.services.insert(name.to_owned(), allow);
                Ok(Value::Nil)
            }
            "services.withdraw" => {
                self.slot
                    .services
                    .remove(arg_str(args, 0, "the service's name")?);
                Ok(Value::Nil)
            }
            "services.reply" => {
                let id = args
                    .first()
                    .and_then(Value::as_i64)
                    .ok_or_else(|| bad("a reply names its call's id"))?;
                let me = self.slot.manifest.id.to_string();
                let Some(p) = self.shared.service_pending.get(&id) else {
                    return Ok(Value::Bool(false));
                };
                if p.provider != me {
                    return Err(bad("a plugin answers only the calls made to it"));
                }
                let p = self.shared.service_pending.remove(&id).expect("just found");
                let result = match args.get(2).and_then(Value::as_str) {
                    Some(err) => Err(format!("{}: {err}", p.provider)),
                    None => {
                        let v = args.get(1).cloned().unwrap_or_default();
                        if v.to_json().len() > crate::services::MAX_PAYLOAD {
                            Err("the answer is over the size a service may answer".to_owned())
                        } else {
                            Ok(v)
                        }
                    }
                };
                self.shared.actions.settle_later(crate::actions::Settled {
                    plugin: p.caller,
                    id,
                    action: "services.call",
                    result,
                });
                Ok(Value::Bool(true))
            }
            "data.landblock" | "data.cell" => {
                self.capability(op, HostCapability::GameData)?;
                let id = args
                    .first()
                    .and_then(Value::as_i64)
                    .and_then(|i| u32::try_from(i).ok())
                    .ok_or_else(|| bad("a landblock or cell id"))?;
                let now = self.now();
                let answer = if op == "data.landblock" {
                    crate::gamedata::landblock_now(self.data, id, now)
                } else {
                    crate::gamedata::cell_now(self.data, id, now)
                };
                // A record still being read: the plugin asks again.
                answer.map_err(|_| CallError::Pending)
            }
            "retail_ui.set" | "retail_ui.reset" => {
                self.capability(op, HostCapability::RetailUi)?;
                let panel = arg_str(args, 0, "the panel")?;
                if !RETAIL_PANELS.contains(&panel) {
                    return Err(bad(format!("the panels are {}", RETAIL_PANELS.join(", "))));
                }
                let me = self.slot.manifest.id.to_string();
                if op == "retail_ui.reset" {
                    if self
                        .shared
                        .retail_ui
                        .get(panel)
                        .is_some_and(|(p, ..)| *p == me)
                    {
                        self.shared.retail_ui.remove(panel);
                    }
                    return Ok(Value::Nil);
                }
                let v = args.get(1).cloned().unwrap_or_default();
                let hidden = v.get("hidden").as_bool();
                let at = match (v.get("x").as_i64(), v.get("y").as_i64()) {
                    (Some(x), Some(y)) => Some((x, y)),
                    (None, None) => None,
                    _ => return Err(bad("a panel's place is both x and y")),
                };
                self.shared
                    .retail_ui
                    .insert(panel.to_owned(), (me, hidden, at));
                Ok(Value::Nil)
            }
            "retail_ui.open" | "retail_ui.close" => {
                self.capability(op, HostCapability::RetailUi)?;
                let page = arg_str(args, 0, "the page")?;
                if !RETAIL_PAGES.contains(&page) {
                    return Err(bad(format!("the pages are {}", RETAIL_PAGES.join(", "))));
                }
                let open = op == "retail_ui.open";
                // Opening one of the game's windows is a change the player sees: theirs to ask for.
                if open && self.slot.activation_until < self.now() {
                    return Err(CallError::Failed(
                        "retail_ui.open can only follow the player's click or command".into(),
                    ));
                }
                if !self.shared.retail_pages.contains_key(page) {
                    return Ok(Value::from(false));
                }
                self.shared.page_requests.push((page.to_owned(), open));
                Ok(Value::from(true))
            }
            "ui.drag" => {
                self.capability(op, HostCapability::UiDrag)?;
                let object = args
                    .first()
                    .and_then(Value::as_i64)
                    .and_then(|i| u32::try_from(i).ok())
                    .filter(|i| *i != 0)
                    .ok_or_else(|| bad("an object id"))?;
                let me = self.slot.manifest.id.to_string();
                // The player's press on one of the plugin's own windows is what starts it.
                if self.shared.immediate.held().is_none_or(|t| t.plugin != me) {
                    return Err(CallError::Failed(
                        "ui.drag can only follow a press on the plugin's own window".into(),
                    ));
                }
                self.shared.drag_requests.push((me.clone(), object));
                self.shared.dragged_by.insert(object, me);
                Ok(Value::Nil)
            }
            "retail_ui.pages" => {
                self.capability(op, HostCapability::RetailUi)?;
                let mut m = Value::map();
                for (page, open) in &self.shared.retail_pages {
                    m = m.with(page, *open);
                }
                Ok(m)
            }
            "status.publish" | "status.read" | "status.read_all" | "status.subscribe"
            | "status.unsubscribe" => self.status(op, args),
            "services.list" => {
                let me = self.slot.manifest.id.to_string();
                Ok(Value::List(
                    self.shared
                        .service_index
                        .iter()
                        .filter(|(p, _, allow)| {
                            *p != me && allow.as_ref().is_none_or(|a| a.contains(&me))
                        })
                        .map(|(p, s, _)| {
                            Value::map()
                                .with("plugin", p.as_str())
                                .with("service", s.as_str())
                        })
                        .collect(),
                ))
            }
            "ui.camera" => {
                self.capability(op, HostCapability::UiCamera)?;
                if !self.slot.has(Permission::UiCamera) {
                    return Err(CallError::Failed(
                        "ui.camera needs the ui.camera permission named in the plugin's manifest"
                            .into(),
                    ));
                }
                let name = arg_str(args, 0, "the camera control")?;
                let key = CameraKey::parse(name).ok_or_else(|| {
                    bad(format!(
                        "there is no camera control {name:?}: default, turn_left, turn_right, \
                         raise, lower, closer, farther or first_person"
                    ))
                })?;
                let pressed = args
                    .get(1)
                    .and_then(Value::as_bool)
                    .ok_or_else(|| bad("ui.camera's pressed is true or false"))?;
                let held = self
                    .shared
                    .camera_held
                    .entry(self.slot.manifest.id.to_string())
                    .or_default();
                // A press of a control held already, or a let go of one not held, changes nothing.
                let changes = if !key.held() {
                    pressed
                } else if pressed {
                    held.insert(key)
                } else {
                    held.remove(&key)
                };
                if changes {
                    self.shared.camera_out.push((key, pressed));
                }
                Ok(Value::Nil)
            }
            "ui.toast" => {
                self.capability(op, HostCapability::UiHud)?;
                let text = arg_str(args, 0, "the toast's text")?;
                if text.is_empty() || text.len() > 200 || text.contains(['\n', '\r']) {
                    return Err(bad("a toast is one line of at most 200 characters"));
                }
                let secs = args
                    .get(1)
                    .and_then(Value::as_f64)
                    .unwrap_or(5.0)
                    .clamp(1.0, TOAST_MAX_SECS);
                let name = self.slot.manifest.name.clone();
                let now = self.now();
                let mine: Vec<usize> = self
                    .shared
                    .toasts
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.0 == name)
                    .map(|(i, _)| i)
                    .collect();
                // A plugin's oldest toast gives way to its newest.
                if mine.len() >= TOASTS_PER_PLUGIN {
                    self.shared.toasts.remove(mine[0]);
                }
                self.shared.toasts.push((name, text.to_owned(), now + secs));
                self.shared.toasts_changed = true;
                Ok(Value::Nil)
            }
            "ui.status" => {
                let s = arg_str(args, 0, "the status")?;
                if !["running", "paused", "idle"].contains(&s) {
                    return Err(bad(format!(
                        "a plugin's status is running, paused or idle, not {s:?}"
                    )));
                }
                self.slot.bar_state = s.to_owned();
                Ok(Value::Nil)
            }
            "ui.get" => {
                let w = self.window_mut(args)?;
                let node = arg_str(args, 1, "the node id")?;
                let prop = arg_str(args, 2, "the property")?;
                let n = w
                    .tree
                    .find(node)
                    .ok_or_else(|| bad(format!("no node {node:?}")))?;
                Ok(match prop {
                    "id" => Value::from(node),
                    "kind" => Value::from(n.kind.name()),
                    _ => n.props.get(prop).cloned().unwrap_or_default(),
                })
            }
            "ui.set" => {
                let node = arg_str(args, 1, "the node id")?.to_owned();
                let prop = arg_str(args, 2, "the property")?.to_owned();
                let value = args.get(3).cloned().unwrap_or_default();
                let w = self.window_mut(args)?;
                w.tree
                    .set_prop(&node, &prop, value)
                    .map_err(|e| bad(e.to_string()))?;
                w.revision += 1;
                Ok(Value::Nil)
            }
            "ui.close" | "ui.show" => {
                let open = op == "ui.show";
                let answering = self.shared.answering;
                let w = self.window_mut(args)?;
                // A window opens only when the player asks: shown of the plugin's own accord (as
                // it loads, on a timer, on a game event), it stays closed.
                if w.open != open && (answering || !open) {
                    w.open = open;
                    w.by_player = open;
                    w.revision += 1;
                }
                Ok(Value::Nil)
            }
            "permissions.has" => {
                let name = arg_str(args, 0, "the permission")?;
                let p = Permission::parse(name)
                    .ok_or_else(|| bad(format!("no permission {name:?}")))?;
                Ok(Value::Bool(self.slot.has(p)))
            }
            "host.info" => Ok(Value::map()
                .with("api", self.config.api.to_string())
                .with("messages", event::MESSAGES_VERSION)
                .with("name", self.config.name.as_str())
                .with("version", self.config.version.as_str())
                .with("capabilities", self.config.backings())),
            "host.has" => {
                let name = arg_str(args, 0, "the capability")?;
                // A capability newer than the contract the plugin declares is there for it only
                // when its manifest lists it.
                Ok(Value::Bool(HostCapability::parse(name).is_some_and(|c| {
                    self.config.capabilities.contains(&c)
                        && self.config.admits(&self.slot.manifest, name, c.since())
                })))
            }
            "time.clock" => Ok(Value::Num(self.now() - self.slot.loaded_at)),
            "time.unix" => Ok(Value::Int(
                self.frame.map_or(0, |f| f.world.scroll.now_unix),
            )),
            _ => Err(CallError::Unknown(op.to_owned())),
        }
    }

    fn console(&mut self, line: &str) {
        self.slot.log(line);
        // Told in the chat under the plugin's name, within its lines a frame; past them it is in
        // the log alone.
        if self.prints < PRINTS_PER_FRAME {
            self.prints += 1;
            self.shared
                .printed
                .push(crate::printed_line(&self.slot.manifest, line));
        } else {
            tracing::info!(target: "dereth::plugin", "{}: {line}", self.slot.manifest.id);
        }
    }

    fn note(&mut self, line: &str) {
        self.slot.log(line);
    }

    fn output(&mut self, line: &str) {
        self.slot.log(line);
        self.keep_output(line);
        // A host with no chat to keep clear prints it, under the plugin's name, within the
        // plugin's lines a frame.
        if self.config.print_program_output && self.prints < PRINTS_PER_FRAME {
            self.prints += 1;
            self.shared
                .printed
                .push(crate::printed_line(&self.slot.manifest, line));
        }
    }

    fn module_source(&mut self, name: &str) -> Option<String> {
        self.slot.package.module(name)
    }

    fn snapshot(&mut self) -> Option<Vec<Vec<u8>>> {
        // Outside a frame (a plugin loaded between frames), the phase the last frame left.
        let phase = self
            .frame
            .map_or_else(|| self.shared.session.phase(), |f| f.session.phase);
        let in_world = phase == dereth_client_runtime::frame_hook::SessionPhase::InWorld;
        Some(if in_world {
            self.shared.snapshot.messages()
        } else {
            Vec::new()
        })
    }
}

/// A recall a plugin named: `"lifestone"`, `"marketplace"`, or a recall spell's id.
/// Spell `id` of the view's spell table, as `magic.spell` answers it; nil when the table has no
/// such spell.
fn spell_record(view: &dyn dereth_client_contract::GameView, id: u32) -> Value {
    view.spell(id).map_or(Value::Nil, |s| {
        Value::map()
            .with("id", id)
            .with("name", s.name.as_str())
            .with("icon", s.icon.map(|d| d.0))
            .with("known", view.is_spell_known(id))
            .with("school", s.school)
            .with("level", s.level)
            .with("category", view.spell_category(id))
            .with("description", view.spell_description(id))
            .with("difficulty", view.spell_cost(id).map(|c| c.0))
            .with("mana", view.spell_cost(id).map(|c| c.1))
            .with("range", view.spell_range(id).map(f64::from))
            .with("duration", view.spell_duration(id))
            .with(
                "beneficial",
                s.bitfield & dereth_client_model::magic::spell_index::BENEFICIAL != 0,
            )
    })
}

fn recall_of(v: &Value) -> Result<dereth_navigation::Recall, CallError> {
    use dereth_navigation::Recall;
    match (v.as_str(), v.as_i64()) {
        (Some("lifestone"), _) => Ok(Recall::Lifestone),
        (Some("marketplace"), _) => Ok(Recall::Marketplace),
        (Some("house"), _) => Ok(Recall::House),
        (Some("mansion"), _) => Ok(Recall::Mansion),
        (Some("allegiance"), _) => Ok(Recall::Allegiance),
        (_, Some(n)) => u32::try_from(n)
            .map(Recall::Spell)
            .map_err(|_| bad("a recall spell is a spell id")),
        _ => Err(bad(
            "a recall is \"lifestone\", \"marketplace\", \"house\", \"mansion\", \"allegiance\" \
             or a recall spell's id",
        )),
    }
}

/// The journey in progress as plugins read it.
fn trip_value(t: &dereth_client_runtime::travel::TripView) -> Value {
    let place = crate::places::to_value;
    let mut v = Value::map()
        .with(
            "legs",
            Value::List(t.legs.iter().map(crate::nav::leg_value).collect()),
        )
        .with("leg", i64::try_from(t.leg).unwrap_or(0) + 1)
        .with("goal", place(&t.goal))
        .with("route", Value::List(t.route.iter().map(place).collect()))
        .with("way", Value::List(t.way.iter().map(place).collect()));
    if let Some(target) = &t.target {
        v = v.with("target", place(target));
    }
    v
}

/// One entry of a list of places a plugin reads: what it is and where, for the list's filter, and
/// where its value comes from. The value is made only for an entry the filter keeps: a world's
/// lists run to thousands (the portals and places of its era), and a search keeps a few hundred.
struct Listed<'a> {
    kind: &'static str,
    name: &'a str,
    at: Option<Position>,
    of: Entry<'a>,
}

/// What a listed entry is made from.
enum Entry<'a> {
    Portal(&'a dereth_navigation::PortalEdge),
    MapPlace(&'a dereth_client_contract::panels::map::MapPlace, Position),
    Place(&'a dereth_navigation::KnownPlace),
    /// A town or landmark the map marks that the world's record keeps too: the map's name and
    /// kind, standing where the record stands it.
    Town(
        &'a dereth_client_contract::panels::map::MapPlace,
        &'a dereth_navigation::KnownPlace,
    ),
}

#[cfg(test)]
thread_local! {
    /// How many listed entries' values were made, for a test of how much a list costs.
    pub(crate) static VALUES_MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Entry<'_> {
    /// The value a plugin gets.
    fn value(&self) -> Value {
        #[cfg(test)]
        VALUES_MADE.with(|n| n.set(n.get() + 1));
        match self {
            Self::Portal(e) => portal_value(e),
            Self::MapPlace(p, at) => Value::map()
                .with("kind", p.kind.word())
                .with("name", p.name.as_str())
                .with("source", "data")
                .with("at", crate::places::to_value(at)),
            Self::Place(p) => place_value(p),
            Self::Town(m, p) => {
                let v = Value::map()
                    .with("kind", m.kind.word())
                    .with("name", m.name.as_str())
                    .with("source", "data")
                    .with("at", crate::places::to_value(&p.at))
                    .with("seen", i64::try_from(p.last_seen).unwrap_or(i64::MAX));
                match p.wcid {
                    Some(w) => v.with("class", w),
                    None => v,
                }
            }
        }
    }
}

/// Whether `name` holds `want`, already lower case, without regard to case.
fn holds(name: &str, want: &str) -> bool {
    if want.is_empty() {
        return true;
    }
    if name.is_ascii() && want.is_ascii() {
        let (h, n) = (name.as_bytes(), want.as_bytes());
        return h.len() >= n.len()
            && h.windows(n.len())
                .any(|w| w.iter().zip(n).all(|(a, b)| a.to_ascii_lowercase() == *b));
    }
    name.to_lowercase().contains(want)
}

/// How many places a search answers unless it asks for another number.
const SEARCH_LIMIT: usize = 8;

/// What a plugin asked a list of places to keep (`nav.known_places{ ... }`,
/// `nav.known_portals{ ... }`): those whose name holds `name` (without case), of `kind` (one word
/// or a list), standing in `landblock` (a portal leading into it too), within `within` meters of
/// `near` (a place; the character when left out), nearest first when measured from somewhere, at
/// most `limit` of them (no more than [`LIST_MOST`]) from the `from`th. An ask that narrows
/// nothing answers a page of [`LIST_PAGE`] unless its `limit` says, nearest the character first,
/// or in name order where there is nowhere to measure from.
#[derive(Default)]
struct ListFilter {
    name: Option<String>,
    kinds: Option<Vec<String>>,
    near: Option<Position>,
    within: Option<f32>,
    limit: Option<usize>,
    landblock: Option<u16>,
    /// The entries passed over before the page: its `from`, less one.
    from: usize,
}

/// Whether `p` stands in landblock `lb`.
fn in_landblock(p: &Position, lb: u16) -> bool {
    p.cell.0 >> 16 == u32::from(lb)
}

/// An entry a list keeps: how far it is from where the list is measured (0 where it is not), its
/// place in the list as built, and the entry.
type Kept<'a> = (f32, usize, Listed<'a>);

/// The order of a list's entries: the nearest first, then by name without regard to case, then by
/// where each stands, then as the list was built. A whole order, so a page of it neither overlaps
/// nor skips the next page of the same state.
fn list_order(a: &Kept<'_>, b: &Kept<'_>) -> std::cmp::Ordering {
    let at = |l: &Listed<'_>| {
        l.at.map(|p| {
            let o = p.frame.origin;
            (p.cell.0, o.x, o.y, o.z)
        })
    };
    let place = |x: &Listed<'_>, y: &Listed<'_>| match (at(x), at(y)) {
        (Some(p), Some(q)) => {
            p.0.cmp(&q.0)
                .then(p.1.total_cmp(&q.1))
                .then(p.2.total_cmp(&q.2))
                .then(p.3.total_cmp(&q.3))
        }
        (p, q) => p.is_none().cmp(&q.is_none()),
    };
    a.0.total_cmp(&b.0)
        .then_with(|| lower(a.2.name).cmp(lower(b.2.name)))
        .then_with(|| a.2.name.cmp(b.2.name))
        .then_with(|| place(&a.2, &b.2))
        .then(a.1.cmp(&b.1))
}

/// A name's characters without regard to case.
fn lower(name: &str) -> impl Iterator<Item = char> + '_ {
    name.chars().flat_map(char::to_lowercase)
}

/// Put `list[from..end]` in [`list_order`], each entry there the one that order puts there,
/// without ordering the rest: the entries before the page and after it are only set apart.
fn order_page(list: &mut [Kept<'_>], from: usize, end: usize) {
    if from > 0 {
        list.select_nth_unstable_by(from, list_order);
    }
    let page = &mut list[from..];
    let n = end - from;
    if n < page.len() {
        page.select_nth_unstable_by(n - 1, list_order);
    }
    page[..n].sort_unstable_by(list_order);
}

impl ListFilter {
    /// Whether the ask narrows the list (by a name, a kind, a landblock or a distance), rather
    /// than asking a page of all of it.
    fn narrows(&self) -> bool {
        self.name.is_some()
            || self.kinds.is_some()
            || self.landblock.is_some()
            || self.within.is_some()
    }

    /// The most entries the ask answers: its `limit`, no more than [`LIST_MOST`]; unless given,
    /// [`LIST_PAGE`] for an ask that narrows nothing, and every one kept for one that narrows.
    fn most(&self) -> Option<usize> {
        match self.limit {
            Some(n) => Some(n.min(LIST_MOST)),
            None => (!self.narrows()).then_some(LIST_PAGE),
        }
    }

    fn apply(&self, list: Vec<Listed<'_>>) -> Value {
        let mut kept: Vec<Kept<'_>> = list
            .into_iter()
            .enumerate()
            .filter(|(_, l)| {
                self.name.as_ref().is_none_or(|n| holds(l.name, n))
                    && self
                        .kinds
                        .as_ref()
                        .is_none_or(|k| k.iter().any(|k| k == l.kind))
                    && self.landblock.is_none_or(|lb| {
                        l.at.is_some_and(|at| in_landblock(&at, lb))
                            || matches!(l.of, Entry::Portal(e)
                                if e.to.is_some_and(|to| in_landblock(&to, lb)))
                    })
            })
            .filter_map(|(i, l)| {
                let d = match (&self.near, &l.at) {
                    (Some(near), Some(at)) => dereth_navigation::global_distance(near, at),
                    (Some(_), None) => return self.within.is_none().then_some((f32::MAX, i, l)),
                    (None, _) => 0.0,
                };
                self.within.is_none_or(|w| d <= w).then_some((d, i, l))
            })
            .collect();
        let end = self
            .most()
            .map_or(kept.len(), |n| self.from.saturating_add(n))
            .min(kept.len());
        if self.from >= end {
            return Value::List(Vec::new());
        }
        // Measured, the nearest first; a page of everything from nowhere, in name order; else as
        // the stores keep them. Only the page is put in order, and only its values are made.
        if self.near.is_some() || !self.narrows() {
            order_page(&mut kept, self.from, end);
        }
        Value::List(
            kept.drain(self.from..end)
                .map(|(_, _, l)| l.of.value())
                .collect(),
        )
    }
}

/// The portals this world's store knows, as plugins list them.
fn portals_value(store: &dereth_navigation::PortalStore) -> Vec<Listed<'_>> {
    store
        .portals()
        .iter()
        .map(|e| Listed {
            kind: "portal",
            name: &e.name,
            at: Some(e.from),
            of: Entry::Portal(e),
        })
        .collect()
}

/// A portal of the store as plugins read it.
fn portal_value(e: &dereth_navigation::PortalEdge) -> Value {
    let mut v = Value::map()
        .with("name", e.name.as_str())
        .with("source", e.source.word())
        .with("from", crate::places::to_value(&e.from))
        .with("uses", e.uses)
        .with("failures", e.failures);
    if let Some(w) = e.wcid {
        v = v.with("class", w);
    }
    if let Some(t) = &e.to {
        v = v.with("to", crate::places::to_value(t));
    }
    if let Some(l) = e.levels.0 {
        v = v.with("min_level", l);
    }
    if let Some(l) = e.levels.1 {
        v = v.with("max_level", l);
    }
    if let Some(r) = &e.retired {
        v = v.with("retired", r.as_str());
    }
    if e.verified != 0 {
        v = v.with("verified", i64::try_from(e.verified).unwrap_or(i64::MAX));
    }
    v
}

/// The places the game's data names, as plugins list them: each `{ kind, name, source = "data",
/// at }`, on the ground where the map marks it; a town or landmark the world's record keeps too
/// (paired in `same`, the map's index first) where the record stands it, with its class and when
/// it was seen.
fn map_places_value<'a>(
    places: &'a [dereth_client_contract::panels::map::MapPlace],
    store: Option<&'a dereth_navigation::PlaceStore>,
    same: &[(usize, usize)],
) -> Vec<Listed<'a>> {
    places
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let kept = same
                .binary_search_by_key(&i, |&(m, _)| m)
                .ok()
                .and_then(|k| store?.places().get(same[k].1));
            if let Some(kept) = kept {
                return Some(Listed {
                    kind: p.kind.word(),
                    name: &p.name,
                    at: Some(kept.at),
                    of: Entry::Town(p, kept),
                });
            }
            let at = crate::places::from_map(p.ns, p.ew, 0.0)?;
            Some(Listed {
                kind: p.kind.word(),
                name: &p.name,
                at: Some(at),
                of: Entry::MapPlace(p, at),
            })
        })
        .collect()
}

/// This world's learned places, as plugins list them, less those `same` pairs with the map's
/// towns (listed with the map's).
fn places_value<'a>(
    store: &'a dereth_navigation::PlaceStore,
    same: &[(usize, usize)],
) -> Vec<Listed<'a>> {
    let mut taken: Vec<usize> = same.iter().map(|&(_, s)| s).collect();
    taken.sort_unstable();
    store
        .places()
        .iter()
        .enumerate()
        // A lever is no place to go: it is what opens a door on the way.
        .filter(|(_, p)| p.kind != dereth_navigation::PlaceKind::Lever)
        .filter(|(i, _)| taken.binary_search(i).is_err())
        .map(|(_, p)| Listed {
            kind: p.kind.word(),
            name: &p.name,
            at: Some(p.at),
            of: Entry::Place(p),
        })
        .collect()
}

/// A learned place as plugins read it.
fn place_value(p: &dereth_navigation::KnownPlace) -> Value {
    let mut v = Value::map()
        .with("kind", p.kind.word())
        .with("name", p.name.as_str())
        .with("source", p.source.word())
        .with("at", crate::places::to_value(&p.at))
        .with("seen", i64::try_from(p.last_seen).unwrap_or(i64::MAX));
    if let Some(w) = p.wcid {
        v = v.with("class", w);
    }
    if let Some(o) = &p.owner {
        v = v.with("owner", o.as_str());
    }
    if let Some(t) = &p.to {
        v = v.with("to", crate::places::to_value(t));
    }
    v
}

/// Measure an object at most once, sharing its distance between the range test and
/// the ordering. Sort just the requested nearest objects, breaking ties by ID.
fn found_objects(
    ids: impl Iterator<Item = ObjectId>,
    within: Option<f64>,
    nearest_first: bool,
    limit: Option<usize>,
    mut distance: impl FnMut(ObjectId) -> Option<f64>,
    matches: impl Fn(ObjectId) -> bool,
) -> Value {
    let limit = limit.unwrap_or(usize::MAX);
    if limit == 0 {
        return Value::List(Vec::new());
    }
    let found = ids.filter_map(|id| {
        let d = if nearest_first || within.is_some() {
            distance(id)
        } else {
            None
        };
        if within.is_some_and(|r| !d.is_some_and(|d| d <= r)) || !matches(id) {
            return None;
        }
        Some((id.0, d.unwrap_or(f64::INFINITY)))
    });
    if nearest_first {
        let mut ranked: Vec<_> = found.collect();
        let order = |a: &(u32, f64), b: &(u32, f64)| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0));
        if ranked.len() > limit {
            ranked.select_nth_unstable_by(limit, order);
            ranked.truncate(limit);
        }
        ranked.sort_unstable_by(order);
        Value::List(ranked.into_iter().map(|(id, _)| Value::from(id)).collect())
    } else {
        let mut ids: Vec<_> = found.map(|(id, _)| id).collect();
        ids.sort_unstable();
        ids.truncate(limit);
        Value::List(ids.into_iter().map(Value::from).collect())
    }
}

/// Behaviour: plugins.objects.a-plugin-hears-objects-change-and-move-and-finds-them-by-their-properties
#[test]
fn a_nearest_search_measures_each_object_once_and_breaks_ties_by_id() {
    let mut reads = 0;
    let result = found_objects(
        (1..=650).rev().map(ObjectId),
        Some(5.0),
        true,
        Some(4),
        |id| {
            reads += 1;
            (id.0 != 1).then(|| f64::from(id.0 % 100))
        },
        |id| id.0 != 200,
    );
    assert_eq!(reads, 650);
    assert_eq!(
        result,
        Value::List([100_u32, 300, 400, 500].map(Value::from).into())
    );
    let by_id = found_objects(
        [ObjectId(4), ObjectId(3)].into_iter(),
        None,
        false,
        None,
        |_| panic!("an ID search needs no position"),
        |_| true,
    );
    assert_eq!(by_id, Value::List([3_u32, 4].map(Value::from).into()));
}

/// The character's learned recalls, as plugins read them.
fn recalls_value(store: &dereth_navigation::PortalStore, character: &str) -> Value {
    Value::List(
        store
            .recalls()
            .iter()
            .filter(|r| r.character == character)
            .map(|r| {
                Value::map()
                    .with("recall", r.recall.word())
                    .with("to", crate::places::to_value(&r.to))
                    .with("uses", r.uses)
                    .with("verified", i64::try_from(r.verified).unwrap_or(i64::MAX))
            })
            .collect(),
    )
}

#[cfg(test)]
mod journey_allow_tests {
    //! Behaviour: none (the host's reading of a journey's options).
    use super::*;

    #[test]
    fn a_plugins_journey_hands_a_token_back_only_when_its_options_say_it_may() {
        let none = journey_allow(&Value::Nil, true).expect("no options");
        assert_eq!(
            none.0.hand_backs,
            HandBacks::Refused,
            "not unless it says so"
        );
        assert!(none.1 && none.0.portals && none.0.spells && none.0.items && none.0.commands);
        let agreed = journey_allow(&Value::map().with("hand_backs", true), true).expect("reads");
        assert_eq!(agreed.0.hand_backs, HandBacks::Agreed);
        let off = journey_allow(&Value::map().with("hand_backs", false), true).expect("reads");
        assert_eq!(off.0.hand_backs, HandBacks::Refused);
        assert!(journey_allow(&Value::map().with("hand_backs", "yes"), true).is_err());
        // The rest as before: a recall cast only where buffs may be cast.
        let on_foot = journey_allow(
            &Value::map().with("portals", false).with("recalls", false),
            true,
        )
        .expect("reads");
        assert!(!on_foot.0.portals && !on_foot.0.items && !on_foot.0.spells);
        assert!(!journey_allow(&Value::Nil, false).expect("reads").0.spells);
    }

    #[test]
    fn a_plugins_journey_takes_a_fall_that_hurts_only_up_to_the_share_of_health_it_gives() {
        let share = |v: Value| {
            journey_allow(&Value::map().with("max_fall_health_share", v), true).map(|a| a.0)
        };
        assert_eq!(
            journey_allow(&Value::Nil, true)
                .expect("reads")
                .0
                .fall_share,
            0.0
        );
        assert_eq!(share(Value::from(0.25)).expect("reads").fall_share, 0.25);
        assert_eq!(share(Value::from(0)).expect("reads").fall_share, 0.0);
        assert_eq!(share(Value::from(1)).expect("reads").fall_share, 1.0);
        for refused in [
            Value::from(1.01),
            Value::from(-0.1),
            Value::from(f64::NAN),
            Value::from("a quarter"),
            Value::from(true),
        ] {
            assert!(share(refused.clone()).is_err(), "{refused:?}");
        }
    }
}

#[cfg(test)]
pub(crate) mod list_tests {
    //! Behaviour: none (what a list of a world's places costs a plugin that asks for it, and how
    //! it is paged).
    use super::*;
    use dereth_navigation::{
        EdgeSource, KnownPlace, PlaceKind, PlaceStore, PortalEdge, PortalStore,
    };
    use dereth_primitives::{CellId, Frame, Quat, Vec3};

    /// An outdoor place in landblock `(x, y)`.
    pub(crate) fn at(x: u32, y: u32) -> Position {
        Position::new(
            CellId((((x << 8) | y) << 16) | 1),
            Frame::new(Vec3::new(12.0, 12.0, 0.0), Quat::IDENTITY),
        )
    }

    /// How many listed entries' values this thread has made.
    pub(crate) fn made() -> usize {
        VALUES_MADE.with(std::cell::Cell::get)
    }

    /// A world's stores, generated: `portals` portals (one in 47 a Drudge Hideout) standing a
    /// landblock apart across the map, and `places` people and shops standing north of them,
    /// two people to a landblock.
    pub(crate) fn world_stores(portals: u32, places: u32) -> (PortalStore, PlaceStore) {
        let mut p = PortalStore::new("W");
        p.merge((0..portals).map(|i| PortalEdge {
            source: EdgeSource::Hint,
            wcid: Some(i),
            name: if i % 47 == 0 {
                format!("Drudge Hideout {i}")
            } else {
                format!("Portal to Place {i}")
            },
            from: at(i % 250, i / 250),
            to: Some(at((i + 7) % 250, i / 250)),
            verified: 0,
            uses: 0,
            failures: 0,
            levels: (None, None),
            retired: None,
            requires: Vec::new(),
            shape: None,
        }));
        let mut s = PlaceStore::new("W");
        s.merge((0..places).map(|i| KnownPlace {
            kind: if i % 2 == 0 {
                PlaceKind::Npc
            } else {
                PlaceKind::Vendor
            },
            source: EdgeSource::Hint,
            wcid: Some(100_000 + i),
            name: format!("Person {i}"),
            at: at((i / 2) % 250, (i / 2) / 250 + 30),
            first_seen: 0,
            last_seen: 0,
            owner: None,
            to: None,
        }));
        (p, s)
    }

    /// The portals and places of `stores` as one list.
    fn listed<'a>((p, s): &'a (PortalStore, PlaceStore)) -> Vec<Listed<'a>> {
        let mut list = portals_value(p);
        list.extend(places_value(s, &[]));
        list
    }

    /// What a list asked of `stores` answers, with how many values it made.
    fn answer(filter: &ListFilter, stores: &(PortalStore, PlaceStore)) -> (Vec<Value>, usize) {
        let before = made();
        let v = filter.apply(listed(stores));
        let list = v.as_list().expect("a list").to_vec();
        (list, made() - before)
    }

    /// A list's entry by name and where it stands, as a plugin can tell them apart.
    fn key(v: &Value) -> (String, Option<i64>) {
        let at = match v.get("at") {
            a if a.is_nil() => v.get("from"),
            a => a,
        };
        (
            v.get("name").as_str().unwrap_or_default().to_owned(),
            at.get("cell").as_i64(),
        )
    }

    /// How far an entry stands from `near`.
    fn far(v: &Value, near: &Position) -> f32 {
        let at = match v.get("at") {
            a if a.is_nil() => v.get("from"),
            a => a,
        };
        dereth_navigation::global_distance(near, &crate::places::from_value(at).expect("a place"))
    }

    /// A page of a world-sized list that narrows nothing: the nearest hundred, each value made
    /// only for those answered; the next from where it ended, until a page shorter than its
    /// limit; each entry on one page only, and every one on some page.
    #[test]
    fn a_list_that_narrows_nothing_answers_a_page_nearest_first_and_the_rest_page_by_page() {
        let stores = world_stores(4700, 12_600);
        let near = at(3, 31);
        let page = |from: usize, limit: Option<usize>| ListFilter {
            near: Some(near),
            from,
            limit,
            ..ListFilter::default()
        };
        let (first, values) = answer(&page(0, None), &stores);
        assert_eq!(first.len(), LIST_PAGE);
        assert_eq!(values, LIST_PAGE, "not the 17,300 there are");
        assert!(
            first
                .windows(2)
                .all(|w| far(&w[0], &near) <= far(&w[1], &near)),
            "the nearest first"
        );
        assert_eq!(
            far(&first[0], &near),
            0.0,
            "what stands where it is measured from"
        );
        // Every entry, page by page of the most a page may hold.
        let mut seen = std::collections::BTreeSet::new();
        let mut from = 0;
        let mut last = 0.0_f32;
        loop {
            let (got, values) = answer(&page(from, Some(LIST_MOST)), &stores);
            assert_eq!(values, got.len());
            if let Some(f) = got.first() {
                assert!(far(f, &near) >= last, "a page goes on from the last");
            }
            last = got.last().map_or(last, |l| far(l, &near));
            for v in &got {
                assert!(seen.insert(key(v)), "{v:?} on two pages");
            }
            from += got.len();
            if got.len() < LIST_MOST {
                break;
            }
        }
        assert_eq!(seen.len(), 4700 + 12_600, "every entry on some page");
        // A page past the end is empty, and makes nothing.
        let (past, values) = answer(&page(17_300, None), &stores);
        assert!(past.is_empty());
        assert_eq!(values, 0);
        // The second page is the next hundred of the same order.
        let (two, _) = answer(&page(0, Some(200)), &stores);
        let (second, _) = answer(&page(100, None), &stores);
        assert_eq!(second, two[100..].to_vec());
        assert_eq!(first, two[..100].to_vec());
    }

    /// A limit past the most a list answers answers that many, whether the ask narrows or not;
    /// one that narrows with no limit answers every match, as it always has.
    #[test]
    fn a_list_answers_at_most_its_cap_however_large_a_limit_it_asks() {
        let stores = world_stores(4700, 12_600);
        let (all, values) = answer(
            &ListFilter {
                near: Some(at(0, 0)),
                limit: Some(1000),
                ..ListFilter::default()
            },
            &stores,
        );
        assert_eq!(all.len(), LIST_MOST);
        assert_eq!(values, LIST_MOST);
        let people = |limit| ListFilter {
            kinds: Some(vec!["npc".to_owned()]),
            limit,
            ..ListFilter::default()
        };
        assert_eq!(answer(&people(Some(1000)), &stores).0.len(), LIST_MOST);
        assert_eq!(answer(&people(None), &stores).0.len(), 6300, "every match");
    }

    /// With nowhere to measure from (before the character is in the world), a list that narrows
    /// nothing is paged in name order, without regard to case; equal names by where each stands.
    #[test]
    fn a_list_with_nowhere_to_measure_from_is_paged_in_name_order() {
        let mut places = PlaceStore::new("W");
        places.merge(
            [
                ("beta", 2),
                ("Alpha", 9),
                ("alpha", 3),
                ("Gamma", 5),
                ("alpha", 1),
            ]
            .into_iter()
            .map(|(name, x)| KnownPlace {
                kind: PlaceKind::Npc,
                source: EdgeSource::Hint,
                wcid: None,
                name: name.to_owned(),
                at: at(x, 0),
                first_seen: 0,
                last_seen: 0,
                owner: None,
                to: None,
            }),
        );
        let names = |from, limit| {
            ListFilter {
                from,
                limit,
                ..ListFilter::default()
            }
            .apply(places_value(&places, &[]))
            .as_list()
            .expect("a list")
            .iter()
            .map(|v| (key(v).0, key(v).1.map(|c| c >> 24)))
            .collect::<Vec<_>>()
        };
        let n = |s: &str, x: i64| (s.to_owned(), Some(x));
        assert_eq!(
            names(0, None),
            [
                n("Alpha", 9),
                n("alpha", 1),
                n("alpha", 3),
                n("beta", 2),
                n("Gamma", 5)
            ]
        );
        assert_eq!(names(3, Some(1)), [n("beta", 2)]);
        assert_eq!(names(4, Some(5)), [n("Gamma", 5)], "the last page is short");
    }

    /// As many portals and places as the end of retail's package holds: a search over them makes
    /// the values of what it keeps, not of the whole world, so it fits a plugin's budget.
    #[test]
    fn a_search_over_a_whole_eras_places_makes_only_what_it_keeps() {
        let (portals, places) = world_stores(4700, 6600);
        assert_eq!(portals.portals().len(), 4700);
        assert_eq!(places.places().len(), 6600);
        let filter = |name: Option<&str>| ListFilter {
            name: name.map(str::to_owned),
            near: Some(at(0, 0)),
            limit: Some(200),
            ..ListFilter::default()
        };
        // A name searched for: what holds it, nearest first, up to the limit.
        let before = made();
        let found = filter(Some("hideout")).apply(portals_value(&portals));
        let found = found.as_list().expect("a list");
        assert_eq!(found.len(), 100, "every portal of that name");
        assert!(found.iter().all(|v| v
            .get("name")
            .as_str()
            .is_some_and(|n| n.contains("Hideout"))));
        assert_eq!(made() - before, 100, "values made only for those kept");
        // Nothing typed: the nearest of everything, up to the limit; the nearest first.
        let before = made();
        let mut list = portals_value(&portals);
        list.extend(places_value(&places, &[]));
        let nearest = filter(None).apply(list);
        let nearest = nearest.as_list().expect("a list");
        assert_eq!(nearest.len(), 200);
        assert_eq!(made() - before, 200, "not the 11,300 there are");
        assert_eq!(
            nearest[0].get("from").get("cell").as_i64(),
            Some(i64::from(at(0, 0).cell.0)),
            "the nearest first"
        );
        // One landblock's: the portals standing in it and those leading into it, and the places
        // standing in it, each value made only for those kept.
        let before = made();
        let mut list = portals_value(&portals);
        list.extend(places_value(&places, &[]));
        let here = ListFilter {
            landblock: Some(0x0A00),
            ..ListFilter::default()
        }
        .apply(list);
        let here = here.as_list().expect("a list");
        assert_eq!(
            made() - before,
            here.len(),
            "values made only for those kept"
        );
        let lb = |v: &Value, k: &str| {
            v.get(k)
                .get("cell")
                .as_i64()
                .map(|c| c >> 24 << 8 | (c >> 16 & 0xFF))
        };
        assert!(!here.is_empty());
        assert!(
            here.iter().all(|v| lb(v, "from") == Some(0x0A00)
                || lb(v, "to") == Some(0x0A00)
                || lb(v, "at") == Some(0x0A00)),
            "{here:?}"
        );
        assert!(
            here.iter()
                .any(|v| lb(v, "to") == Some(0x0A00) && lb(v, "from") != Some(0x0A00)),
            "a portal elsewhere that leads in"
        );
        // A name's case does not matter, nor where it falls in the name.
        assert!(holds("Portal to Drudge Hideout", "drudge hideout"));
        assert!(holds("ÆRLINTHE Portal", "ærlinthe"));
        assert!(!holds("Portal to Arwic", "hideout"));
    }
}
